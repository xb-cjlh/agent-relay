//! Private JSON-lines bridge for the WebKit app. Credentials and local IO stay in Rust.
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use relay_desktop::{
    api::{Api, Credential, Filter},
    direct,
    local::{self, FileData, LocalFiles},
    model::{Conversation, Device, History, Job, Preferences, Snapshot},
    preview, uploads,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use zeroize::Zeroize;

#[derive(Clone)]
struct Output(Arc<Mutex<io::Stdout>>);
impl Output {
    fn send(&self, v: Value) {
        if let Ok(mut out) = self.0.lock() {
            if let Ok(bytes) = serde_json::to_vec(&v) {
                let _ = out.write_all(&bytes);
                let _ = out.write_all(b"\n");
                let _ = out.flush();
            }
        }
    }
}
struct Watch {
    cancel: Arc<AtomicBool>,
    data: Arc<Mutex<Option<FileData>>>,
    source: Option<(String, String, String)>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
#[derive(Default)]
struct State {
    api: Option<Api>,
    devices: Vec<Device>,
    history: HashMap<String, History>,
    files: HashMap<String, Watch>,
    generation: u64,
}
#[derive(Clone)]
struct Core {
    state: Arc<Mutex<State>>,
    out: Output,
    machine: Option<String>,
}
impl Core {
    fn api(&self) -> Result<Api> {
        self.state.lock().unwrap().api.clone().context("请先登录")
    }
    fn device(&self, id: &str) -> Result<Device> {
        self.state
            .lock()
            .unwrap()
            .devices
            .iter()
            .find(|d| d.id == id)
            .cloned()
            .context("找不到来源设备，请刷新设备列表")
    }
    fn generation(&self) -> u64 {
        self.state.lock().unwrap().generation
    }
    fn current(&self, generation: u64) -> bool {
        self.generation() == generation
    }
    async fn connect(&self, server: &str, credential: Credential, remember: bool) -> Result<Value> {
        let api = Api::new(server, credential.clone())?;
        let user = api.identity().await?;
        let warning = if remember {
            local::save_credential(server, &credential)
                .err()
                .map(|e| e.to_string())
        } else {
            None
        };
        {
            let mut state = self.state.lock().unwrap();
            state.generation += 1;
            state.files.clear();
            state.history.clear();
            state.api = Some(api.clone());
        }
        Ok(json!({"authenticated":true,"server":api.server,"user":user,"warning":warning}))
    }
    async fn call(&self, method: &str, args: Value) -> Result<Value> {
        match method {
            "web_settings" => {
                let prefs = local::read_preferences();
                let mut server = prefs.server;
                if server.is_empty() {
                    server = local::import_cli()
                        .map(|(server, _)| server)
                        .unwrap_or("https://relay.chaojibot.com".into());
                }
                let cookie = match local::load_credential(&server) {
                    Some(Credential::Session(ref value)) => Some(value.clone()),
                    _ => None,
                };
                Ok(json!({"server":server,"cookie":cookie}))
            }
            "web_server" => {
                let server = relay_desktop::api::normalize_server(string(&args, "server")?)?;
                local::save_preferences(&Preferences {
                    server: server.clone(),
                    selected: String::new(),
                })?;
                let mut state = self.state.lock().unwrap();
                state.generation += 1;
                state.api = None;
                state.devices.clear();
                state.history.clear();
                state.files.clear();
                Ok(json!({"server":server}))
            }
            "web_session" => {
                let cookie = args["cookie"].as_str().unwrap_or("");
                if cookie.is_empty() {
                    let mut state = self.state.lock().unwrap();
                    state.api = None;
                    state.generation += 1;
                    state.files.clear();
                    state.devices.clear();
                    return Ok(json!({"authenticated":false}));
                }
                if cookie.len() != 43
                    || !cookie
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                {
                    bail!("登录会话无效")
                }
                let result = self
                    .connect(
                        string(&args, "server")?,
                        Credential::Session(cookie.into()),
                        false,
                    )
                    .await?;
                let snapshot: Snapshot = self.api()?.get("/api/state?view=web").await?;
                self.state.lock().unwrap().devices = snapshot.devices;
                Ok(result)
            }
            "fast_file" => {
                let id = string(&args, "id")?.to_owned();
                let device_id = string(&args, "device")?;
                if self.device(device_id).is_err() {
                    let snapshot: Snapshot = self.api()?.get("/api/state?view=web").await?;
                    self.state.lock().unwrap().devices = snapshot.devices;
                }
                let device = self.device(device_id)?;
                let path = string(&args, "path")?.to_owned();
                let generation = self.generation();
                let (file, peer, stamp, route) =
                    if local::is_local(&device, self.machine.as_deref()) {
                        let files = LocalFiles {
                            machine: self.machine.clone().unwrap(),
                            home: local::home()?,
                        };
                        let value = files
                            .read(&device, &path)
                            .map_err(|e| anyhow!("本机读取失败：{e}"))?;
                        (value, None, String::new(), "local")
                    } else {
                        // Peer endpoints rotate on daemon restart; get a current, authenticated advertisement.
                        let api = self.api()?;
                        let snapshot: Snapshot = api.get("/api/state?view=web").await?;
                        let Some(peer_device) = snapshot.devices.iter().find(|d| d.id == device_id)
                        else {
                            return Ok(Value::Null);
                        };
                        let Some(mut peer) = direct::Peer::discover(api, peer_device, &path).await
                        else {
                            return Ok(Value::Null);
                        };
                        match peer.read().await {
                            Ok((file, stamp)) => (file, Some(peer), stamp, "lan"),
                            Err(_) => return Ok(Value::Null),
                        }
                    };
                if !self.current(generation) {
                    bail!("账号已切换")
                }
                let cancel = Arc::new(AtomicBool::new(false));
                let data = Arc::new(Mutex::new(Some(file.clone())));
                self.state.lock().unwrap().files.insert(
                    id.clone(),
                    Watch {
                        cancel: cancel.clone(),
                        data: data.clone(),
                        source: Some((device.id.clone(), path.clone(), route.into())),
                    },
                );
                let core = self.clone();
                let event_id = id.clone();
                let guard = cancel.clone();
                let callback = move |result: Result<FileData>| {
                    if guard.load(Ordering::Relaxed) || !core.current(generation) {
                        return;
                    }
                    match result {
                        Ok(file)=>{let mut stored=data.lock().unwrap();if stored.as_ref().is_some_and(|old|old.sha256==file.sha256){return}*stored=Some(file);core.out.send(json!({"event":"fast_file","data":{"id":event_id}}));},
                        Err(e)=>core.out.send(json!({"event":"fast_file_error","data":{"id":event_id,"error":e.to_string()}}))
                    }
                };
                if let Some(peer) = peer {
                    tokio::spawn(async move {
                        peer.watch(stamp, cancel, callback).await;
                    });
                } else {
                    let files = LocalFiles {
                        machine: self.machine.clone().unwrap(),
                        home: local::home()?,
                    };
                    tokio::task::spawn_blocking(move || {
                        let _ = preview::watch_local(files, device, path, cancel, callback);
                    });
                }
                Ok(web_file(&id, &file, route))
            }
            "native_file" => {
                let id = string(&args, "id")?;
                let file = self.file(id)?;
                let state = self.state.lock().unwrap();
                let source = state.files[id].source.as_ref().context("不是快速文件")?;
                Ok(web_file(id, &file, &source.2))
            }
            "native_share" => {
                let source = self
                    .state
                    .lock()
                    .unwrap()
                    .files
                    .get(string(&args, "id")?)
                    .and_then(|f| f.source.clone())
                    .context("预览已关闭")?;
                let artifact = preview::export_file(&self.api()?, &source.0, &source.1).await?;
                Ok(json!({"id":artifact}))
            }
            "resolve_link" => {
                let link = local::file_link(
                    string(&args, "href")?,
                    args["base"].as_str().unwrap_or(""),
                    args["path"].as_str(),
                );
                Ok(link
                    .map(|l| json!({"path":l.path,"line":l.line}))
                    .unwrap_or(Value::Null))
            }
            "bootstrap" => {
                let prefs = local::read_preferences();
                let creds = local::load_credential(&prefs.server)
                    .map(|c| (prefs.server.clone(), c))
                    .or_else(|| local::import_cli().ok());
                let mut value = if let Some((server, credential)) = creds {
                    match self.connect(&server, credential, false).await {
                        Ok(v) => v,
                        Err(e) => {
                            json!({"authenticated":false,"server":server,"error":e.to_string()})
                        }
                    }
                } else {
                    json!({"authenticated":false,"server":prefs.server})
                };
                value["selected"] = prefs.selected.into();
                Ok(value)
            }
            "login" => {
                let server = string(&args, "server")?;
                if let Some(sk) = args["sk"].as_str() {
                    return self
                        .connect(server, Credential::Sk(sk.into()), args["remember"] == true)
                        .await;
                }
                let action = args["action"].as_str().unwrap_or("login");
                let (api, credential, user) =
                    Api::authenticate(server, action, args["body"].clone()).await?;
                let warning = if args["remember"] == true {
                    local::save_credential(&api.server, &credential)
                        .err()
                        .map(|e| e.to_string())
                } else {
                    None
                };
                let reply =
                    json!({"authenticated":true,"server":api.server,"user":user,"warning":warning});
                let mut state = self.state.lock().unwrap();
                state.generation += 1;
                state.api = Some(api);
                state.files.clear();
                state.history.clear();
                Ok(reply)
            }
            "auth" => {
                Api::public_auth(
                    string(&args, "server")?,
                    string(&args, "action")?,
                    args["body"].clone(),
                )
                .await
            }
            "logout" => {
                let mut state = self.state.lock().unwrap();
                state.generation += 1;
                if let Some(api) = state.api.take() {
                    local::delete_credential(&api.server);
                    api.clear_cache();
                }
                state.devices.clear();
                state.history.clear();
                state.files.clear();
                Ok(json!({"ok":true}))
            }
            "preferences" => {
                local::save_preferences(&serde_json::from_value::<Preferences>(args)?)?;
                Ok(json!({"ok":true}))
            }
            "request" => {
                let api = self.api()?;
                let generation = self.generation();
                let result = if args.get("body").is_some() {
                    api.post::<Value>(string(&args, "path")?, args["body"].clone())
                        .await
                } else {
                    api.get::<Value>(string(&args, "path")?).await
                };
                if !self.current(generation) {
                    bail!("账号已切换")
                }
                result
            }
            "state" => {
                let generation = self.generation();
                let filter: Filter = serde_json::from_value(args).unwrap_or_default();
                let snapshot: Snapshot = self.api()?.get(&filter.path()).await?;
                if !self.current(generation) {
                    bail!("账号已切换")
                }
                self.state.lock().unwrap().devices = snapshot.devices.clone();
                let mut value = serde_json::to_value(snapshot)?;
                if let Some(devices) = value["devices"].as_array_mut() {
                    for d in devices {
                        let device: Device = serde_json::from_value(d.clone())?;
                        d["is_local"] = local::is_local(&device, self.machine.as_deref()).into();
                    }
                }
                Ok(value)
            }
            "more_sessions" => {
                let generation = self.generation();
                let mut filter: Filter = serde_json::from_value(args.clone()).unwrap_or_default();
                filter.through = None;
                let value = self
                    .api()?
                    .get::<Value>(&filter.more_path(string(&args, "cursor")?))
                    .await?;
                if !self.current(generation) {
                    bail!("账号已切换")
                }
                Ok(value)
            }
            "conversation" => {
                let id = string(&args, "agent")?;
                let generation = self.generation();
                let before = args["before"].as_str();
                let page: Conversation = self.api()?.conversation(id, before).await?;
                if !self.current(generation) {
                    bail!("账号已切换")
                }
                let agent = page.agent.clone();
                let mut state = self.state.lock().unwrap();
                if args["reset"] == true {
                    state.history.remove(id);
                }
                let history = state.history.entry(id.into()).or_default();
                history.merge(page, before.is_some());
                let rows=history.timeline().into_iter().map(|r|json!({"key":format!("{}:{}",r.message.id,r.part),"role":r.message.role,"text":r.text,"status":if r.last{r.message.status}else{None},"error":if r.last{r.message.error}else{None},"diagnostics":if r.last{r.message.diagnostics}else{None},"files":if r.last{r.message.files}else{vec![]},"images":if r.last{r.message.images}else{vec![]}})).collect::<Vec<_>>();
                Ok(
                    json!({"agent":agent,"rows":rows,"has_more":history.has_more,"cursor":history.cursor(),"jobs":history.jobs,"approvals":history.approvals}),
                )
            }
            "open_file" => {
                let id = string(&args, "id")?.to_string();
                let device = self.device(string(&args, "device")?)?;
                let path = string(&args, "path")?.to_string();
                let cancel = Arc::new(AtomicBool::new(false));
                let data = Arc::new(Mutex::new(None));
                self.state.lock().unwrap().files.insert(
                    id.clone(),
                    Watch {
                        cancel: cancel.clone(),
                        data: data.clone(),
                        source: None,
                    },
                );
                let out = self.out.clone();
                let gen = self.generation();
                let core = self.clone();
                let name = id.clone();
                let callback = move |result: Result<FileData>| {
                    if cancel.load(Ordering::Relaxed) || !core.current(gen) {
                        return;
                    }
                    match result {
                        Ok(file) => {
                            let v = file_value(&name, &file);
                            *data.lock().unwrap() = Some(file);
                            out.send(json!({"event":"file","data":v}));
                        }
                        Err(e) => out.send(
                            json!({"event":"file_error","data":{"id":name,"error":e.to_string()}}),
                        ),
                    }
                };
                let cancel = self.state.lock().unwrap().files[&id].cancel.clone();
                if local::is_local(&device, self.machine.as_deref()) {
                    let files = LocalFiles {
                        machine: self.machine.clone().unwrap(),
                        home: local::home()?,
                    };
                    let errors = self.out.clone();
                    let error_id = id.clone();
                    tokio::task::spawn_blocking(move || {
                        if let Err(e) = preview::watch_local(files, device, path, cancel, callback)
                        {
                            errors.send(json!({"event":"file_error","data":{"id":error_id,"error":e.to_string()}}));
                        }
                    });
                } else {
                    let api = self.api()?;
                    tokio::spawn(async move {
                        preview::watch_remote(api, device, path, cancel, callback).await;
                    });
                }
                Ok(
                    json!({"id":id,"local":local::is_local(&self.device(string(&args,"device")?)?,self.machine.as_deref())}),
                )
            }
            "open_artifact" => {
                let id = string(&args, "id")?;
                let generation = self.generation();
                let (meta, bytes) = self.api()?.file_bytes(string(&args, "artifact")?).await?;
                if !self.current(generation) {
                    bail!("账号已切换")
                }
                let file = FileData {
                    name: meta.name.clone(),
                    path: meta.name,
                    bytes: Arc::new(bytes),
                    sha256: meta.sha256,
                    local: false,
                };
                self.state.lock().unwrap().files.insert(
                    id.into(),
                    Watch {
                        cancel: Arc::new(AtomicBool::new(false)),
                        data: Arc::new(Mutex::new(Some(file.clone()))),
                        source: None,
                    },
                );
                Ok(file_value(id, &file))
            }
            "close_file" => {
                self.state
                    .lock()
                    .unwrap()
                    .files
                    .remove(string(&args, "id")?);
                Ok(json!({"ok":true}))
            }
            "save_file" => {
                let file = self.file(string(&args, "id")?)?;
                let dest = PathBuf::from(string(&args, "destination")?);
                std::fs::write(dest, file.bytes.as_slice())?;
                Ok(json!({"ok":true}))
            }
            "file_bytes" => {
                let (meta, bytes) = self.api()?.file_bytes(string(&args, "artifact")?).await?;
                Ok(
                    json!({"name":meta.name,"base64":base64::engine::general_purpose::STANDARD.encode(bytes)}),
                )
            }
            "share_file" => {
                let artifact = if let Some(artifact) = args["artifact"].as_str() {
                    artifact.into()
                } else {
                    let device = string(&args, "device")?;
                    let path = string(&args, "path")?;
                    preview::export_file(&self.api()?, device, path).await?
                };
                self.api()?.post("/api/file-shares",json!({"file":artifact,"expiresIn":args["expiresIn"].as_u64().unwrap_or(604800)})).await
            }
            "upload" => {
                let api = self.api()?;
                let paths = args["paths"].as_array().cloned().unwrap_or_default();
                if paths.len() + args["existing_count"].as_u64().unwrap_or(0) as usize > 8 {
                    bail!("每条消息最多 8 个附件")
                }
                let mut image_count = args["existing_images"].as_u64().unwrap_or(0);
                let mut estimated_size = args["existing_bytes"].as_u64().unwrap_or(0);
                for path in &paths {
                    let path = PathBuf::from(path.as_str().context("附件路径无效")?);
                    let metadata = std::fs::metadata(&path)?;
                    if !metadata.is_file() || metadata.len() > local::MAX_FILE as u64 {
                        bail!("请选择不超过 16 MiB 的普通文件")
                    }
                    if uploads::is_image(&path) {
                        image_count += 1;
                        estimated_size += metadata.len().min(1024 * 1024);
                    } else {
                        estimated_size += metadata.len();
                    }
                }
                if image_count > 4 || estimated_size > 32 * 1024 * 1024 {
                    bail!("每条消息最多 4 张图片，附件总计不超过 32 MiB")
                }
                let mut output = Vec::new();
                let mut total = 0;
                for path in paths {
                    let path = path.as_str().context("附件路径无效")?;
                    let file = uploads::upload_file(&api, &PathBuf::from(path)).await?;
                    total += file.size;
                    output.push(
                        json!({"id":file.id,"name":file.name,"size":file.size,"image":file.image}),
                    );
                }
                if total > 32 * 1024 * 1024
                    || output.iter().filter(|f| f["image"] == true).count() > 4
                {
                    bail!("每条消息最多 4 张图片，附件总计不超过 32 MiB")
                }
                Ok(json!({"attachments":output}))
            }
            "upload_image" => {
                if args["existing_count"].as_u64().unwrap_or(0) >= 8
                    || args["existing_images"].as_u64().unwrap_or(0) >= 4
                    || args["existing_bytes"].as_u64().unwrap_or(0) + 1024 * 1024 > 32 * 1024 * 1024
                {
                    bail!("每条消息最多 8 个附件、4 张图片，附件总计不超过 32 MiB")
                }
                let data =
                    base64::engine::general_purpose::STANDARD.decode(string(&args, "base64")?)?;
                if data.len() > 32 * 1024 * 1024 {
                    bail!("图片过大")
                }
                let (bytes, mime) = uploads::compress_image(&data)?;
                let mut file = self
                    .api()?
                    .upload_bytes(
                        if mime == "image/png" {
                            "图片.png"
                        } else {
                            "图片.jpg"
                        },
                        &mime,
                        bytes,
                        true,
                    )
                    .await?;
                file["image"] = true.into();
                Ok(json!({"attachments":[file]}))
            }
            "directory" => {
                let device = self.device(string(&args, "device")?)?;
                let path = string(&args, "path")?;
                if local::is_local(&device, self.machine.as_deref()) {
                    let files = LocalFiles {
                        machine: self.machine.clone().unwrap(),
                        home: local::home()?,
                    };
                    let dir = files.path(&device, path)?.canonicalize()?;
                    let mut names = std::fs::read_dir(&dir)?
                        .filter_map(|e| e.ok())
                        .filter(|e| e.path().is_dir())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect::<Vec<_>>();
                    names.sort();
                    let after = args["after"].as_str().unwrap_or("");
                    let names: Vec<_> = names.into_iter().filter(|n| n.as_str() > after).collect();
                    let next = if names.len() > 200 {
                        names[199].clone()
                    } else {
                        String::new()
                    };
                    Ok(
                        json!({"path":dir,"parent":dir.parent(),"entries":names.into_iter().take(200).collect::<Vec<_>>(),"next_cursor":next}),
                    )
                } else {
                    let api = self.api()?;
                    let mut job:Job=api.post("/api/jobs",json!({"kind":"directory_list","device":device.id,"path":path,"after":args["after"].as_str().unwrap_or("")})).await?;
                    let end = Instant::now() + Duration::from_secs(30);
                    while !job.terminal() {
                        if Instant::now() > end {
                            let _: Result<Value> = api
                                .post(&format!("/api/jobs/{}/cancel", job.id), json!({}))
                                .await;
                            bail!("目录读取超时")
                        }
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        job = api.get(&format!("/api/jobs/{}", job.id)).await?;
                    }
                    if job.status != "succeeded" {
                        bail!("{}", job.error.unwrap_or("目录读取失败".into()))
                    }
                    Ok(serde_json::from_str(&job.output)?)
                }
            }
            _ => bail!("未知操作"),
        }
    }
    fn file(&self, id: &str) -> Result<FileData> {
        self.state
            .lock()
            .unwrap()
            .files
            .get(id)
            .context("预览已关闭")?
            .data
            .lock()
            .unwrap()
            .clone()
            .context("文件还在读取中")
    }
}
fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("参数 {key} 无效"))
}
fn file_value(id: &str, file: &FileData) -> Value {
    let ext = PathBuf::from(&file.name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let text = local::preview_text(&file.bytes);
    let image = matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    );
    let kind = if image {
        "image"
    } else if text.is_some() {
        match ext.as_str() {
            "html" | "htm" => "html",
            "md" | "markdown" => "markdown",
            _ => "text",
        }
    } else {
        "binary"
    };
    json!({"id":id,"name":file.name,"path":file.path,"local":file.local,"sha256":file.sha256,"size":file.bytes.len(),"kind":kind,"text":if kind=="html"{Some(String::from_utf8_lossy(&file.bytes).into_owned())}else{text},"base64":if image{Some(base64::engine::general_purpose::STANDARD.encode(file.bytes.as_slice()))}else{None},"truncated":kind=="text"&&file.bytes.len()>256*1024})
}
fn web_file(id: &str, file: &FileData, route: &str) -> Value {
    json!({"id":id,"name":file.name,"size":file.bytes.len(),"sha256":file.sha256,"route":route,"base64":base64::engine::general_purpose::STANDARD.encode(file.bytes.as_slice())})
}
#[tokio::main]
async fn main() {
    let out = Output(Arc::new(Mutex::new(io::stdout())));
    let core = Core {
        state: Arc::new(Mutex::new(State::default())),
        out: out.clone(),
        machine: local::machine_id().ok(),
    };
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.len() > 48 * 1024 * 1024 {
            continue;
        }
        let Ok(mut request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let id = request["id"].clone();
        let method = request["method"].as_str().unwrap_or("").to_string();
        let args = request["args"].take();
        let core = core.clone();
        tokio::spawn(async move {
            let result = core.call(&method, args).await;
            let response = match result {
                Ok(v) => json!({"id":id,"result":v}),
                Err(e) => json!({"id":id,"error":e.to_string()}),
            };
            core.out.send(response);
        });
        let mut line = line;
        line.zeroize();
    }
    core.state.lock().unwrap().files.clear();
}
