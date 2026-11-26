#[path = "features.rs"]
mod features;
use crate::{
    api::{Api, Credential, Filter},
    local::{self, FileData, FileLink, LocalFiles},
    model::*,
    preview,
};
use anyhow::{anyhow, Result};
use eframe::egui::{self, Color32, FontId, RichText, Vec2};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use features::{FeatureEvent, Features};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use tokio::runtime::Handle;
use zeroize::Zeroize;

const INK: Color32 = Color32::from_rgb(39, 43, 50);
const MUTED: Color32 = Color32::from_rgb(120, 125, 134);
const ACCENT: Color32 = Color32::from_rgb(45, 105, 94);
const LINE: Color32 = Color32::from_rgb(230, 232, 231);

enum Event {
    Connected(u64, Result<(Api, Value)>, Option<String>),
    Poll(u64, u64, Box<Result<(Snapshot, Option<Conversation>)>>),
    Older(u64, String, Result<Conversation>),
    More(u64, u64, Result<AgentPage>),
    Sent(u64, String, String, Result<Job>),
    Action(u64, Result<()>),
    Created(u64, Result<Agent>),
    File(u64, Result<FileData>),
    Downloaded(Result<()>),
    Feature(FeatureEvent),
}
#[derive(Clone)]
struct UiSender {
    sender: mpsc::Sender<Event>,
    context: egui::Context,
}
impl UiSender {
    fn send(&self, event: Event) -> bool {
        let result = self.sender.send(event).is_ok();
        self.context.request_repaint();
        result
    }
}
struct Preview {
    id: u64,
    device: Device,
    link: FileLink,
    cancel: Arc<AtomicBool>,
    data: Option<FileData>,
    error: String,
    texture: Option<egui::TextureHandle>,
    full: bool,
    artifact: Option<String>,
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct App {
    features: Features,
    runtime: Handle,
    tx: UiSender,
    rx: mpsc::Receiver<Event>,
    api: Option<Api>,
    user: Value,
    generation: u64,
    ticket: u64,
    filter_revision: u64,
    polling: bool,
    next_poll: Instant,
    server: String,
    email: String,
    password: String,
    sk: String,
    sk_mode: bool,
    remember: bool,
    connecting: bool,
    restoring: bool,
    machine: Option<String>,
    snapshot: Snapshot,
    filter: Filter,
    selected: String,
    history: History,
    drafts: HashMap<String, String>,
    sending: bool,
    error: String,
    status: String,
    older_loading: bool,
    more_loading: bool,
    markdown: CommonMarkCache,
    preview: Option<Preview>,
    preview_counter: u64,
    new_dialog: bool,
    new_name: String,
    new_cwd: String,
    new_kind: String,
    new_device: String,
    rename_dialog: bool,
    rename_text: String,
    permission: String,
    settings: bool,
    stick_bottom: bool,
    screenshot: Option<PathBuf>,
    frames: u32,
    screenshot_requested: bool,
    demo: bool,
}
impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        runtime: Handle,
        demo: bool,
        screenshot: Option<PathBuf>,
    ) -> Self {
        configure(&cc.egui_ctx);
        let (sender, rx) = mpsc::channel();
        let tx = UiSender {
            sender,
            context: cc.egui_ctx.clone(),
        };
        let prefs = if demo {
            Preferences {
                server: "https://relay.chaojibot.com".into(),
                selected: String::new(),
            }
        } else {
            local::read_preferences()
        };
        let machine = local::machine_id().ok();
        let mut app = Self {
            features: Features::new(),
            runtime,
            tx,
            rx,
            api: None,
            user: Value::Null,
            generation: 0,
            ticket: 0,
            filter_revision: 0,
            polling: false,
            next_poll: Instant::now(),
            server: prefs.server,
            email: String::new(),
            password: String::new(),
            sk: String::new(),
            sk_mode: false,
            remember: true,
            connecting: false,
            restoring: false,
            machine,
            snapshot: Snapshot::default(),
            filter: Filter::default(),
            selected: prefs.selected,
            history: History::default(),
            drafts: HashMap::new(),
            sending: false,
            error: String::new(),
            status: String::new(),
            older_loading: false,
            more_loading: false,
            markdown: CommonMarkCache::default(),
            preview: None,
            preview_counter: 0,
            new_dialog: false,
            new_name: String::new(),
            new_cwd: String::new(),
            new_kind: "codex".into(),
            new_device: String::new(),
            rename_dialog: false,
            rename_text: String::new(),
            permission: "full".into(),
            settings: false,
            stick_bottom: true,
            screenshot,
            frames: 0,
            screenshot_requested: false,
            demo,
        };
        if demo {
            app.demo_data();
        } else if let Some(credential) = local::load_credential(&app.server) {
            app.restoring = true;
            app.connect_credential(app.server.clone(), credential, false);
        } else if let Ok((server, credential)) = local::import_cli() {
            app.restoring = true;
            app.server = server.clone();
            app.connect_credential(server, credential, false);
        }
        app
    }
    fn connect_credential(&mut self, server: String, credential: Credential, save: bool) {
        self.connecting = true;
        self.error.clear();
        self.generation += 1;
        let gen = self.generation;
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = async {
                let api = Api::new(&server, credential.clone())?;
                let user = api.identity().await?;
                Ok((api, user))
            }
            .await;
            let warning = if result.is_ok() && save {
                local::save_credential(&server, &credential)
                    .err()
                    .map(|e| e.to_string())
            } else {
                None
            };
            let _ = tx.send(Event::Connected(gen, result, warning));
        });
    }
    fn login(&mut self) {
        if self.connecting {
            return;
        }
        if self.sk_mode {
            let credential = Credential::Sk(std::mem::take(&mut self.sk));
            self.connect_credential(self.server.clone(), credential, self.remember);
            return;
        }
        if self.feature_auth_submit() {
            return;
        }
        self.connecting = true;
        self.error.clear();
        self.generation += 1;
        let (server, email, mut password, remember) = (
            self.server.clone(),
            self.email.clone(),
            std::mem::take(&mut self.password),
            self.remember,
        );
        let gen = self.generation;
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = Api::login(&server, &email, &password).await;
            password.zeroize();
            let mut warning = None;
            let result = result.map(|(api, credential, user)| {
                if remember {
                    warning = local::save_credential(&api.server, &credential)
                        .err()
                        .map(|e| e.to_string());
                }
                (api, user)
            });
            let _ = tx.send(Event::Connected(gen, result, warning));
        });
    }
    fn logout(&mut self) {
        if let Some(api) = &self.api {
            api.clear_cache();
        }
        local::delete_credential(&self.server);
        self.generation += 1;
        self.ticket += 1;
        self.api = None;
        self.user = Value::Null;
        self.snapshot = Snapshot::default();
        self.history = History::default();
        self.preview = None;
        self.selected.clear();
        self.filter = Filter::default();
        self.drafts.clear();
        self.password.zeroize();
        self.sk.zeroize();
        self.connecting = false;
        self.restoring = false;
        self.sending = false;
        self.polling = false;
        self.settings = false;
        self.markdown = CommonMarkCache::default();
        self.features = Features::new();
        self.error.clear();
        self.status.clear();
    }
    fn save_prefs(&self) {
        if !self.demo {
            let _ = local::save_preferences(&Preferences {
                server: self.server.clone(),
                selected: self.selected.clone(),
            });
        }
    }
    fn poll_now(&mut self) {
        self.next_poll = Instant::now();
    }
    fn poll(&mut self) {
        if self.demo || self.polling || Instant::now() < self.next_poll {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.polling = true;
        self.ticket += 1;
        let ticket = self.ticket;
        let gen = self.generation;
        let tx = self.tx.clone();
        let mut filter = self.filter.clone();
        filter.selected = self.selected.clone();
        self.runtime.spawn(async move {
            let result = async {
                let snapshot = api.get::<Snapshot>(&filter.path()).await?;
                let present = snapshot.agents.iter().any(|a| a.id == filter.selected)
                    || snapshot
                        .selected_agent
                        .as_ref()
                        .is_some_and(|a| a.id == filter.selected);
                let conversation = if present {
                    Some(api.conversation(&filter.selected, None).await?)
                } else {
                    None
                };
                Ok((snapshot, conversation))
            }
            .await;
            let _ = tx.send(Event::Poll(gen, ticket, Box::new(result)));
        });
    }
    fn select(&mut self, id: String) {
        if self.selected == id {
            return;
        }
        self.features.voice = None;
        self.features.image_data.clear();
        self.features.fetching_images.clear();
        self.selected = id;
        self.history = History::default();
        self.preview = None;
        self.permission = "full".into();
        self.ticket += 1;
        self.polling = false;
        self.older_loading = false;
        self.poll_now();
        self.save_prefs();
        self.stick_bottom = true;
        self.markdown = CommonMarkCache::default();
    }
    fn filter_changed(&mut self) {
        self.filter.through = None;
        self.ticket += 1;
        self.filter_revision += 1;
        self.polling = false;
        self.more_loading = false;
        self.snapshot.agents.clear();
        self.poll_now();
    }
    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Feature(event) => self.feature_event(event, ctx),
                Event::Connected(gen, result, warning) if gen == self.generation => {
                    self.connecting = false;
                    self.restoring = false;
                    match result {
                        Ok((api, user)) => {
                            self.server = api.server.clone();
                            self.api = Some(api);
                            self.user = user;
                            self.restore_notification_preferences();
                            self.error = warning.unwrap_or_default();
                            self.poll_now();
                            self.save_prefs();
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                }
                Event::Poll(gen, ticket, result)
                    if gen == self.generation && ticket == self.ticket =>
                {
                    self.polling = false;
                    self.next_poll = Instant::now() + Duration::from_secs(2);
                    match *result {
                        Ok((snapshot, conversation)) => {
                            self.snapshot = snapshot;
                            self.status = "已连接".into();
                            if let Some(c) = conversation {
                                self.history.merge(c, false);
                            }
                            if self.current().is_none() {
                                if let Some(a) = self.snapshot.agents.first() {
                                    self.select(a.id.clone());
                                }
                            }
                        }
                        Err(e) => {
                            self.status = "连接中断，正在重试".into();
                            self.error = e.to_string();
                            self.next_poll = Instant::now() + Duration::from_secs(5);
                        }
                    }
                }
                Event::Older(gen, id, result) if gen == self.generation && id == self.selected => {
                    self.older_loading = false;
                    match result {
                        Ok(c) => self.history.merge(c, true),
                        Err(e) => self.error = e.to_string(),
                    }
                }
                Event::More(gen, revision, result)
                    if gen == self.generation && revision == self.filter_revision =>
                {
                    self.more_loading = false;
                    match result {
                        Ok(page) => {
                            for a in page.agents {
                                if !self.snapshot.agents.iter().any(|v| v.id == a.id) {
                                    self.snapshot.agents.push(a);
                                }
                            }
                            self.snapshot.has_more = page.has_more;
                            self.snapshot.next_cursor = page.next_cursor.clone();
                            self.filter.through = self
                                .snapshot
                                .agents
                                .last()
                                .map(|a| format!("{}|{}", a.last_activity, a.id));
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                }
                Event::Sent(gen, id, prompt, result) if gen == self.generation => {
                    self.sending = false;
                    match result {
                        Ok(_) => {
                            self.features.attachments.remove(&id);
                            self.poll_now();
                            self.stick_bottom = true;
                        }
                        Err(e) => {
                            let draft = self.drafts.entry(id).or_default();
                            if draft.is_empty() {
                                *draft = prompt
                            } else {
                                *draft = format!("{prompt}\n\n{draft}")
                            };
                            self.error = e.to_string();
                        }
                    }
                }
                Event::Action(gen, result) if gen == self.generation => match result {
                    Ok(()) => self.poll_now(),
                    Err(e) => self.error = e.to_string(),
                },
                Event::Created(gen, result) if gen == self.generation => {
                    self.features.creating = false;
                    match result {
                        Ok(a) => {
                            self.new_dialog = false;
                            self.select(a.id);
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                }
                Event::File(id, result) => {
                    if let Some(p) = self.preview.as_mut().filter(|p| p.id == id) {
                        match result {
                            Ok(data) => {
                                p.error.clear();
                                p.texture = None;
                                if let Ok(img) = decode_image(&data) {
                                    p.texture = Some(ctx.load_texture(
                                        format!("preview-{id}"),
                                        img,
                                        egui::TextureOptions::LINEAR,
                                    ));
                                }
                                p.data = Some(data);
                            }
                            Err(e) => p.error = e.to_string(),
                        }
                    }
                }
                Event::Downloaded(result) => match result {
                    Ok(()) => self.status = "文件已保存".into(),
                    Err(e) => self.error = e.to_string(),
                },
                _ => {}
            }
        }
    }
    fn current(&self) -> Option<&Agent> {
        self.snapshot
            .agents
            .iter()
            .chain(self.snapshot.selected_agent.iter())
            .find(|a| a.id == self.selected)
    }
    fn open_preview(&mut self, device_id: &str, link: FileLink) {
        let Some(device) = self
            .snapshot
            .devices
            .iter()
            .find(|d| d.id == device_id)
            .cloned()
        else {
            return;
        };
        self.preview_counter += 1;
        let id = self.preview_counter;
        let cancel = Arc::new(AtomicBool::new(false));
        let tx = self.tx.clone();
        self.preview = Some(Preview {
            id,
            device: device.clone(),
            link: link.clone(),
            cancel: cancel.clone(),
            data: None,
            error: String::new(),
            texture: None,
            full: false,
            artifact: None,
        });
        if local::is_local(&device, self.machine.as_deref()) {
            let files = LocalFiles {
                machine: self.machine.clone().unwrap(),
                home: match local::home() {
                    Ok(h) => h,
                    Err(e) => {
                        self.error = e.to_string();
                        return;
                    }
                },
            };
            self.runtime.spawn_blocking(move || {
                let callback_tx = tx.clone();
                let result = preview::watch_local(files, device, link.path, cancel, move |r| {
                    let _ = callback_tx.send(Event::File(id, r));
                });
                if let Err(e) = result {
                    let _ = tx.send(Event::File(id, Err(e)));
                }
            });
        } else if let Some(api) = self.api.clone() {
            self.runtime.spawn(async move {
                preview::watch_remote(api, device, link.path, cancel, move |r| {
                    let _ = tx.send(Event::File(id, r));
                })
                .await;
            });
        }
    }
    fn open_artifact(&mut self, attachment: &Attachment) {
        let Some(api) = self.api.clone() else { return };
        let Some(a) = self.current() else { return };
        let Some(device) = self
            .snapshot
            .devices
            .iter()
            .find(|d| d.id == a.device_id)
            .cloned()
        else {
            return;
        };
        self.preview_counter += 1;
        let id = self.preview_counter;
        let tx = self.tx.clone();
        let artifact = attachment.id.clone();
        self.preview = Some(Preview {
            id,
            device,
            link: FileLink {
                path: attachment.name.clone(),
                line: 0,
            },
            cancel: Arc::new(AtomicBool::new(false)),
            data: None,
            error: String::new(),
            texture: None,
            full: false,
            artifact: Some(artifact.clone()),
        });
        self.runtime.spawn(async move {
            let result = async {
                let (m, b) = api.file_bytes(&artifact).await?;
                Ok(FileData {
                    name: m.name.clone(),
                    path: m.name,
                    bytes: Arc::new(b),
                    sha256: m.sha256,
                    local: false,
                })
            }
            .await;
            let _ = tx.send(Event::File(id, result));
        });
    }
    fn send(&mut self) {
        if self.sending
            || self.features.uploading
            || self.features.voice.is_some()
            || self.features.transcribing
        {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let id = self.selected.clone();
        let prompt = self.drafts.remove(&id).unwrap_or_default();
        let files = self
            .features
            .attachments
            .get(&id)
            .cloned()
            .unwrap_or_default();
        if prompt.trim().is_empty() && files.is_empty() {
            return;
        }
        self.sending = true;
        self.error.clear();
        let gen = self.generation;
        let tx = self.tx.clone();
        let capable = self
            .current()
            .and_then(|a| {
                self.snapshot
                    .devices
                    .iter()
                    .find(|d| d.id == a.device_id)
                    .map(|d| {
                        d.capabilities[format!("{}_permissions", a.kind)]
                            .as_bool()
                            .unwrap_or(false)
                            && d.capabilities["writable"].as_bool().unwrap_or(false)
                    })
            })
            .unwrap_or(false);
        let mode = if capable {
            self.permission.clone()
        } else {
            "device".into()
        };
        let images = files
            .iter()
            .filter(|f| f.image)
            .map(|f| f.id.clone())
            .collect::<Vec<_>>();
        let attachments = files
            .iter()
            .filter(|f| !f.image)
            .map(|f| f.id.clone())
            .collect::<Vec<_>>();
        self.runtime.spawn(async move{let result=api.post("/api/jobs",json!({"kind":"prompt","agent":id,"prompt":prompt,"images":images,"files":attachments,"timeout":0,"permission_mode":mode})).await;let _=tx.send(Event::Sent(gen,id,prompt,result));});
    }
    fn post_action(&mut self, path: String, body: Value) {
        let Some(api) = self.api.clone() else { return };
        let tx = self.tx.clone();
        let gen = self.generation;
        self.runtime.spawn(async move {
            let result = api.post::<Value>(&path, body).await.map(|_| ());
            let _ = tx.send(Event::Action(gen, result));
        });
    }
    fn older(&mut self) {
        if self.older_loading {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let Some(cursor) = self.history.cursor() else {
            return;
        };
        self.older_loading = true;
        let id = self.selected.clone();
        let tx = self.tx.clone();
        let gen = self.generation;
        self.runtime.spawn(async move {
            let result = api.conversation(&id, Some(&cursor)).await;
            let _ = tx.send(Event::Older(gen, id, result));
        });
    }
    fn more(&mut self) {
        if self.more_loading {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let Some(cursor) = self.snapshot.next_cursor.clone() else {
            return;
        };
        self.more_loading = true;
        let path = self.filter.more_path(&cursor);
        let tx = self.tx.clone();
        let gen = self.generation;
        let revision = self.filter_revision;
        self.runtime.spawn(async move {
            let result = api.get(&path).await;
            let _ = tx.send(Event::More(gen, revision, result));
        });
    }
    fn markdown(
        &mut self,
        ui: &mut egui::Ui,
        text: &str,
        device: &str,
        base: &str,
        current: Option<&str>,
    ) {
        CommonMarkViewer::new().show(ui, &mut self.markdown, text);
        let mut links = Vec::new();
        ui.ctx().output_mut(|o| {
            o.commands.retain(|cmd| {
                if let egui::OutputCommand::OpenUrl(url) = cmd {
                    links.push(url.url.clone());
                    false
                } else {
                    true
                }
            })
        });
        for href in links {
            if let Some(link) = local::file_link(&href, base, current) {
                self.open_preview(device, link);
            } else if let Err(e) = local::open_web(&href) {
                self.error = e.to_string();
            }
        }
    }
    fn download(&mut self, data: FileData) {
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            if let Some(file) = rfd::AsyncFileDialog::new()
                .set_file_name(&data.name)
                .save_file()
                .await
            {
                let result = file.write(&data.bytes).await.map_err(|e| anyhow!(e));
                let _ = tx.send(Event::Downloaded(result));
            }
        });
    }
    fn login_ui(&mut self, ctx: &egui::Context) {
        if self.restoring {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.35);
                    ui.heading("Relay");
                    ui.add_space(14.);
                    ui.spinner();
                    ui.label("正在恢复连接…");
                });
            });
            return;
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.15).max(20.));
                ui.heading(RichText::new("Relay").size(34.).color(ACCENT));
                ui.add_space(6.);
                ui.label(RichText::new("让每台电脑上的 Agent，都在手边。").color(MUTED));
                ui.add_space(26.);
                ui.allocate_ui(Vec2::new(360., 400.), |ui| {
                    ui.label("服务端");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.server).desired_width(f32::INFINITY),
                    );
                    ui.add_space(14.);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.sk_mode, false, "账号登录");
                        ui.selectable_value(&mut self.sk_mode, true, "使用 SK");
                    });
                    ui.add_space(12.);
                    if self.sk_mode {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.sk)
                                .password(true)
                                .hint_text("sk-relay_…")
                                .desired_width(f32::INFINITY),
                        );
                    } else {
                        ui.label("邮箱");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.email)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(8.);
                        ui.label("密码");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.password)
                                .password(true)
                                .desired_width(f32::INFINITY),
                        );
                    }
                    self.auth_extra(ui);
                    ui.add_space(10.);
                    ui.checkbox(&mut self.remember, "使用 macOS 钥匙串记住登录");
                    ui.add_space(12.);
                    if ui
                        .add_enabled(
                            !self.connecting,
                            egui::Button::new(if self.connecting {
                                "正在连接…"
                            } else {
                                match self.features.auth_mode.as_str() {
                                    "register" => "注册并登录",
                                    "reset" => "重置密码",
                                    _ => "登录",
                                }
                            })
                            .fill(ACCENT)
                            .min_size(Vec2::new(360., 36.)),
                        )
                        .clicked()
                    {
                        self.login();
                    }
                    ui.add_space(8.);
                    if ui
                        .add_enabled(
                            !self.connecting,
                            egui::Button::new("使用本机 Relay 配置").min_size(Vec2::new(360., 32.)),
                        )
                        .clicked()
                    {
                        match local::import_cli() {
                            Ok((s, c)) => {
                                self.server = s.clone();
                                self.connect_credential(s, c, self.remember);
                            }
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                    ui.add_space(10.);

                    if !self.error.is_empty() {
                        ui.add_space(10.);
                        ui.colored_label(Color32::DARK_RED, &self.error);
                    }
                });
            });
        });
    }
    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("sessions")
            .default_width(272.)
            .width_range(220.0..=400.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(245, 246, 243))
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("Relay").color(ACCENT).size(24.));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("＋").on_hover_text("新建会话").clicked() {
                            self.prepare_create();
                        }
                    });
                });
                ui.add_space(14.);
                let previous = self.filter.device.clone();
                let device_name = self
                    .snapshot
                    .devices
                    .iter()
                    .find(|d| d.id == self.filter.device)
                    .map(|d| d.name.as_str())
                    .unwrap_or("全部设备");
                egui::ComboBox::from_id_salt("device")
                    .selected_text(device_name)
                    .width(ui.available_width() - 8.)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.filter.device, String::new(), "全部设备");
                        for d in &self.snapshot.devices {
                            let suffix = if local::is_local(d, self.machine.as_deref()) {
                                " · 本机"
                            } else if !d.online {
                                " · 离线"
                            } else {
                                ""
                            };
                            ui.selectable_value(
                                &mut self.filter.device,
                                d.id.clone(),
                                format!("{}{suffix}", d.name),
                            );
                        }
                    });
                if previous != self.filter.device {
                    self.filter.cwd.clear();
                    self.filter.directory_device.clear();
                    self.filter_changed();
                }
                ui.add_space(10.);
                let changed = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.filter.query)
                            .hint_text("搜索会话或目录")
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                if changed {
                    self.filter_changed();
                    self.next_poll = Instant::now() + Duration::from_millis(350);
                }
                ui.add_space(10.);
                let old = self.filter.favorites;
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.filter.favorites, false, "全部会话");
                    ui.selectable_value(&mut self.filter.favorites, true, "收藏");
                });
                if old != self.filter.favorites {
                    self.filter_changed();
                }
                self.directory_filter_ui(ui);
                ui.add_space(12.);
                egui::TopBottomPanel::bottom("account")
                    .frame(egui::Frame::new().inner_margin(0))
                    .show_inside(ui, |ui| {
                        ui.add_space(10.);
                        ui.separator();
                        ui.add_space(6.);
                        ui.horizontal(|ui| {
                            if ui.button("设备").clicked() {
                                self.features.devices_open = true;
                            }
                            if ui.button("文件").clicked() {
                                self.prepare_files();
                            }
                        });
                        ui.horizontal(|ui| {
                            let name = self.user["display_name"].as_str().unwrap_or("账号");
                            if ui.button(name).clicked() {
                                self.settings = true;
                            }
                            if ui
                                .button(format!("通知 {}", self.features.unread))
                                .clicked()
                            {
                                self.features.inbox_open = true;
                            }
                            ui.label(RichText::new(&self.status).size(11.).color(MUTED));
                        });
                    });
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let agents = self.snapshot.agents.clone();
                        let mut previous_dir = String::new();
                        if agents.is_empty() {
                            ui.add_space(20.);
                            ui.label(
                                RichText::new(if self.polling {
                                    "正在加载…"
                                } else {
                                    "这里还没有会话"
                                })
                                .color(MUTED),
                            );
                        }
                        for a in agents {
                            let folder = PathBuf::from(&a.cwd)
                                .file_name()
                                .map(|v| v.to_string_lossy().into_owned())
                                .unwrap_or(a.cwd.clone());
                            let dir_key = format!("{}:{}", a.device_id, a.cwd);
                            if dir_key != previous_dir {
                                ui.add_space(10.);
                                ui.label(RichText::new(&folder).size(11.).color(MUTED));
                                previous_dir = dir_key;
                            }
                            let selected = a.id == self.selected;
                            let (rect, response) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 66.),
                                egui::Sense::click(),
                            );
                            let fill = if selected {
                                Color32::from_rgb(224, 234, 227)
                            } else if response.hovered() {
                                Color32::from_rgb(234, 237, 232)
                            } else {
                                Color32::TRANSPARENT
                            };
                            ui.painter().rect_filled(rect, 8, fill);
                            let x = rect.left() + 10.;
                            ui.painter().text(
                                egui::pos2(x, rect.top() + 13.),
                                egui::Align2::LEFT_TOP,
                                short(a.title(), 25),
                                FontId::proportional(14.),
                                INK,
                            );
                            let device = self.snapshot.devices.iter().find(|d| d.id == a.device_id);
                            let name = device
                                .map(|d| {
                                    if local::is_local(d, self.machine.as_deref()) {
                                        "本机"
                                    } else {
                                        d.name.as_str()
                                    }
                                })
                                .unwrap_or("");
                            let meta = format!(
                                "{}  ·  {}{}",
                                if a.kind == "claude" {
                                    "Claude"
                                } else {
                                    "Codex"
                                },
                                short(name, 14),
                                if a.busy { "  ·  运行中" } else { "" }
                            );
                            ui.painter().text(
                                egui::pos2(x, rect.top() + 38.),
                                egui::Align2::LEFT_TOP,
                                meta,
                                FontId::proportional(11.),
                                MUTED,
                            );
                            if response
                                .on_hover_text(format!("{}\n{}", a.title(), a.cwd))
                                .clicked()
                            {
                                self.select(a.id);
                            }
                        }
                        if self.snapshot.has_more
                            && ui
                                .add_enabled(
                                    !self.more_loading,
                                    egui::Button::new(if self.more_loading {
                                        "加载中…"
                                    } else {
                                        "加载更多"
                                    }),
                                )
                                .clicked()
                        {
                            self.more();
                        }
                    });
            });
    }
    fn conversation_ui(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(24))
            .show(ctx, |ui| {
                let Some(agent) = self.current().cloned() else {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("选择一个会话，继续工作。")
                                .size(20.)
                                .color(MUTED),
                        )
                    });
                    return;
                };
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Label::new(RichText::new(agent.title()).size(19.).strong())
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text("点击重命名")
                        .clicked()
                    {
                        self.rename_text = agent.custom_title.clone().unwrap_or_default();
                        self.rename_dialog = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("分享").clicked() {
                            self.open_agent_share();
                        }
                        if ui.button("打开文件").clicked() {
                            self.prepare_files();
                        }
                        if ui
                            .button(if agent.favorite { "★" } else { "☆" })
                            .on_hover_text("收藏会话")
                            .clicked()
                        {
                            self.post_action(
                                format!("/api/agents/{}/settings", crate::api::segment(&agent.id)),
                                json!({"favorite":!agent.favorite}),
                            );
                        }
                    });
                });
                ui.label(
                    RichText::new(format!(
                        "{}  ·  {}",
                        if agent.kind == "claude" {
                            "Claude Code"
                        } else {
                            "Codex"
                        },
                        agent.cwd
                    ))
                    .size(12.)
                    .color(MUTED),
                );
                ui.add_space(14.);
                ui.separator();
                egui::TopBottomPanel::bottom("composer")
                    .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 12)))
                    .show_inside(ui, |ui| {
                        for approval in self.history.approvals.clone() {
                            egui::Frame::new()
                                .fill(Color32::from_rgb(253, 244, 224))
                                .inner_margin(12)
                                .corner_radius(8)
                                .show(ui, |ui| {
                                    ui.strong("Agent 请求操作权限");
                                    ui.label(
                                        approval.details["command"]
                                            .as_str()
                                            .or(approval.details["tool_name"].as_str())
                                            .unwrap_or(&approval.method),
                                    );
                                    egui::CollapsingHeader::new("查看详情")
                                        .id_salt(&approval.id)
                                        .show(ui, |ui| {
                                            ui.monospace(
                                                serde_json::to_string_pretty(&approval.details)
                                                    .unwrap_or_default(),
                                            );
                                        });
                                    ui.horizontal(|ui| {
                                        for (label, decision) in
                                            [("拒绝", "decline"), ("允许此次操作", "accept")]
                                        {
                                            if ui.button(label).clicked() {
                                                self.post_action(
                                                    format!(
                                                        "/api/jobs/{}/approvals/{}",
                                                        approval.job_id, approval.id
                                                    ),
                                                    json!({"decision":decision}),
                                                );
                                            }
                                        }
                                    });
                                });
                        }
                        if !self.error.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(Color32::DARK_RED, &self.error);
                                if ui.small_button("×").clicked() {
                                    self.error.clear();
                                }
                            });
                        }
                        self.attachment_chips(ui, &agent.id);
                        let draft = self.drafts.entry(agent.id.clone()).or_default();
                        let response = ui.add_enabled(
                            agent.controllable,
                            egui::TextEdit::multiline(draft)
                                .hint_text("发送消息…")
                                .desired_width(f32::INFINITY)
                                .desired_rows(3)
                                .id_salt(("prompt", &agent.id)),
                        );
                        let send_shortcut = response.has_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
                        let has_text = !draft.trim().is_empty()
                            || self
                                .features
                                .attachments
                                .get(&agent.id)
                                .is_some_and(|files| !files.is_empty());
                        let mut send = false;
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    !self.features.uploading && !self.sending && agent.controllable,
                                    egui::Button::new(if self.features.uploading {
                                        "上传中…"
                                    } else {
                                        "附件"
                                    }),
                                )
                                .clicked()
                            {
                                self.pick_attachments();
                            }
                            if ui.small_button("粘贴图片").clicked() {
                                self.paste_image();
                            }
                            self.voice_button(ui, &agent.id);
                            egui::ComboBox::from_id_salt("permission")
                                .selected_text(match self.permission.as_str() {
                                    "ask" => "按需审批",
                                    "device" => "设备默认",
                                    _ => "完全访问",
                                })
                                .width(100.)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.permission,
                                        "full".into(),
                                        "完全访问",
                                    );
                                    ui.selectable_value(
                                        &mut self.permission,
                                        "ask".into(),
                                        "按需审批",
                                    );
                                    ui.selectable_value(
                                        &mut self.permission,
                                        "device".into(),
                                        "设备默认",
                                    );
                                });
                            ui.label(RichText::new("⌘ Enter 发送").size(11.).color(MUTED));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    send = ui
                                        .add_enabled(
                                            !self.sending
                                                && !self.features.uploading
                                                && has_text
                                                && agent.controllable,
                                            egui::Button::new("发送")
                                                .fill(Color32::from_rgb(218, 235, 227))
                                                .min_size(Vec2::new(62., 30.)),
                                        )
                                        .clicked();
                                    if !self.history.jobs.is_empty() && ui.button("停止").clicked()
                                    {
                                        for job in self.history.jobs.clone() {
                                            self.post_action(
                                                format!("/api/jobs/{}/cancel", job.id),
                                                json!({}),
                                            );
                                        }
                                    }
                                },
                            );
                        });
                        if send || send_shortcut {
                            self.send();
                        }
                    });
                if self.rich_conversation(ui, &agent) {
                    return;
                }
                let rows = self.history.timeline();
                egui::ScrollArea::vertical()
                    .id_salt(("conversation", &agent.id))
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if self.history.has_more {
                            ui.vertical_centered(|ui| {
                                if ui
                                    .add_enabled(
                                        !self.older_loading,
                                        egui::Button::new(if self.older_loading {
                                            "加载中…"
                                        } else {
                                            "加载更早消息"
                                        }),
                                    )
                                    .clicked()
                                {
                                    self.older();
                                }
                            });
                        }
                        if rows.is_empty() {
                            ui.add_space(30.);
                            ui.label(
                                RichText::new(if self.polling {
                                    "正在加载会话…"
                                } else {
                                    "发送第一条消息，开始这个会话。"
                                })
                                .color(MUTED),
                            );
                        }
                        for row in rows {
                            ui.push_id((&row.message.id, row.part), |ui| {
                                ui.add_space(18.);
                                ui.label(
                                    RichText::new(if row.message.role == "user" {
                                        "你"
                                    } else if agent.kind == "claude" {
                                        "Claude"
                                    } else {
                                        "Codex"
                                    })
                                    .size(12.)
                                    .color(if row.message.role == "user" {
                                        MUTED
                                    } else {
                                        ACCENT
                                    })
                                    .strong(),
                                );
                                ui.add_space(6.);
                                if row.message.role == "user" {
                                    egui::Frame::new()
                                        .fill(Color32::from_rgb(245, 247, 245))
                                        .corner_radius(8)
                                        .inner_margin(12)
                                        .show(ui, |ui| {
                                            ui.add(egui::Label::new(&row.text).wrap());
                                        });
                                } else {
                                    self.markdown(
                                        ui,
                                        &row.text,
                                        &agent.device_id,
                                        &agent.cwd,
                                        None,
                                    );
                                }
                                for att in row.message.images.iter().chain(row.message.files.iter())
                                {
                                    if ui
                                        .link(format!("↗ {} · {}", att.name, size(att.size)))
                                        .clicked()
                                    {
                                        self.open_artifact(att);
                                    }
                                }
                                if row.last {
                                    if let Some(error) =
                                        row.message.error.as_deref().filter(|s| !s.is_empty())
                                    {
                                        ui.colored_label(Color32::DARK_RED, error);
                                    }
                                    if row
                                        .message
                                        .status
                                        .as_deref()
                                        .is_some_and(|s| s == "running" || s == "cancelling")
                                    {
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(
                                                RichText::new("正在执行…").color(MUTED).size(11.),
                                            );
                                        });
                                    }
                                    if let Some(log) =
                                        row.message.diagnostics.as_deref().filter(|s| !s.is_empty())
                                    {
                                        egui::CollapsingHeader::new("执行日志").show(ui, |ui| {
                                            ui.monospace(log);
                                        });
                                    }
                                }
                            });
                        }
                        ui.add_space(24.);
                        if self.stick_bottom {
                            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                            self.stick_bottom = false;
                        }
                    });
            });
    }
    fn preview_ui(&mut self, ui: &mut egui::Ui) {
        let Some(p) = self.preview.as_ref() else {
            return;
        };
        let (id, name, path, device, data, error, texture, full, line) = (
            p.id,
            p.data.as_ref().map(|f| f.name.clone()).unwrap_or_else(|| {
                PathBuf::from(&p.link.path)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            }),
            p.link.path.clone(),
            p.device.clone(),
            p.data.clone(),
            p.error.clone(),
            p.texture.clone(),
            p.full,
            p.link.line,
        );
        let mut close = false;
        let mut toggle = false;
        ui.horizontal(|ui| {
            ui.strong(&name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = ui.button("×").clicked();
                toggle = ui.button(if full { "收起" } else { "全屏" }).clicked();
            });
        });
        let direct = data
            .as_ref()
            .map(|d| d.local)
            .unwrap_or_else(|| local::is_local(&device, self.machine.as_deref()));
        let source = if self.preview.as_ref().is_some_and(|p| p.artifact.is_some()) {
            "附件 / 文件副本"
        } else if direct {
            "本机直读"
        } else {
            "远程文件"
        };
        ui.label(
            RichText::new(format!("{source} · {}", device.name))
                .size(12.)
                .color(ACCENT),
        );
        ui.add(egui::Label::new(RichText::new(&path).size(11.).color(MUTED)).wrap());
        if line > 0 {
            ui.label(
                RichText::new(format!("链接位置：第 {line} 行"))
                    .size(11.)
                    .color(MUTED),
            );
        }
        ui.add_space(8.);
        if let Some(file) = &data {
            ui.horizontal(|ui| {
                if ui.button("另存为…").clicked() {
                    self.download(file.clone());
                }
                if ui.button("分享").clicked() {
                    let artifact = self.preview.as_ref().and_then(|p| p.artifact.clone());
                    self.open_file_share(artifact, device.id.clone(), path.clone());
                }
                if ui.button("独立窗口").clicked() {
                    self.open_document(file.clone(), device.clone(), line);
                }
                if file.local && ui.button("在 Finder 中显示").clicked() {
                    let resolved = LocalFiles {
                        machine: self.machine.clone().unwrap_or_default(),
                        home: local::home().unwrap_or_default(),
                    }
                    .path(&device, &file.path);
                    if let Ok(path) = resolved {
                        let _ = local::reveal(&path.to_string_lossy());
                    }
                }
                ui.label(
                    RichText::new(size(file.bytes.len() as u64))
                        .size(11.)
                        .color(MUTED),
                );
            });
        }
        ui.separator();
        ui.add_space(8.);
        if !error.is_empty() {
            ui.colored_label(Color32::DARK_RED, &error);
            if data.is_some() {
                ui.label(
                    RichText::new("保留最近一次成功读取的内容")
                        .size(11.)
                        .color(MUTED),
                );
            }
        }
        let rich = data
            .as_ref()
            .is_some_and(|file| self.rich_preview(ui, file, &path, line, &device.id));
        if !rich {
            egui::ScrollArea::both()
                .id_salt(("file", id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some(file) = &data {
                        if let Some(texture) = texture {
                            ui.add(
                                egui::Image::new(&texture)
                                    .fit_to_original_size(1.)
                                    .max_width(ui.available_width()),
                            );
                        } else if let Some(text) = local::preview_text(&file.bytes) {
                            if file.name.ends_with(".md") || file.name.ends_with(".markdown") {
                                let base = PathBuf::from(&path)
                                    .parent()
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                self.markdown(ui, &text, &device.id, &base, Some(&path));
                            } else {
                                ui.add(
                                    egui::Label::new(RichText::new(&text).monospace())
                                        .selectable(true),
                                );
                            }
                            if file.bytes.len() > 256 * 1024 {
                                ui.label(
                                    RichText::new("预览已截断，另存为可取得完整原文件。")
                                        .color(MUTED),
                                );
                            }
                        } else {
                            ui.add_space(30.);
                            ui.label("此文件可保存后使用系统应用打开。");
                        }
                    } else if error.is_empty() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("正在读取文件…");
                        });
                    }
                });
        }
        if close {
            self.preview = None
        } else if toggle {
            if let Some(p) = self.preview.as_mut() {
                p.full = !p.full;
            }
        }
    }
    fn prepare_create(&mut self) {
        self.new_device = if !self.filter.device.is_empty() {
            self.filter.device.clone()
        } else {
            self.current()
                .map(|a| a.device_id.clone())
                .or_else(|| self.snapshot.devices.first().map(|d| d.id.clone()))
                .unwrap_or_default()
        };
        self.new_cwd = self
            .current()
            .filter(|a| a.device_id == self.new_device)
            .map(|a| a.cwd.clone())
            .unwrap_or_else(|| "~".into());
        self.new_name.clear();
        self.new_dialog = true;
        self.load_recent_directories();
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.settings {
            let mut open = true;
            egui::Window::new("账号")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    self.account_content(ui);
                });
            self.settings &= open;
            if !self.settings {
                self.features.new_secret.zeroize();
            }
        }
        if self.rename_dialog {
            let mut open = true;
            egui::Window::new("会话名称")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.rename_text)
                            .hint_text("留空恢复 Agent 原生名称")
                            .desired_width(340.),
                    );
                    if ui.button("保存").clicked() {
                        self.post_action(
                            format!("/api/agents/{}/settings", self.selected),
                            json!({"custom_title":self.rename_text.trim()}),
                        );
                        self.rename_dialog = false;
                    }
                });
            self.rename_dialog &= open;
        }
        if self.new_dialog {
            let mut open = true;
            let previous_device = self.new_device.clone();
            egui::Window::new("新建会话").open(&mut open).collapsible(false).resizable(false).default_width(440.).show(ctx,|ui|{
                egui::ComboBox::from_id_salt("new-device").selected_text(self.snapshot.devices.iter().find(|d|d.id==self.new_device).map(|d|d.name.as_str()).unwrap_or("选择设备")).show_ui(ui,|ui|{for d in &self.snapshot.devices{ui.selectable_value(&mut self.new_device,d.id.clone(),&d.name);}});
                ui.add_space(12.);ui.horizontal(|ui|{ui.selectable_value(&mut self.new_kind,"codex".into(),"Codex");ui.selectable_value(&mut self.new_kind,"claude".into(),"Claude Code");});
                ui.add_space(12.);ui.label("工作目录");ui.horizontal(|ui|{
                    ui.add(egui::TextEdit::singleline(&mut self.new_cwd).desired_width(300.));
                    if ui.button("选择…").clicked(){self.browse_directory(if self.new_cwd.is_empty(){"~".into()}else{self.new_cwd.clone()},String::new());}
                });
                egui::ComboBox::from_id_salt("recent-folders").selected_text("最近使用的目录").width(390.).show_ui(ui,|ui|{
                    for item in &self.features.directories { if let Some(dir)=item["cwd"].as_str() {ui.selectable_value(&mut self.new_cwd,dir.to_owned(),dir);}}
                });
                ui.add_space(12.);ui.label("名称（可选）");ui.add(egui::TextEdit::singleline(&mut self.new_name).desired_width(390.));
                ui.add_space(16.);if ui.add_enabled(!self.features.creating && !self.new_cwd.is_empty() && !self.new_device.is_empty(),egui::Button::new("创建")).clicked(){
                    if let Some(api)=self.api.clone(){let gen=self.generation;let tx=self.tx.clone();let name=if self.new_name.trim().is_empty(){format!("{}-{}",self.new_kind,std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs())}else{self.new_name.trim().to_string()};
                        self.features.creating=true;let body=json!({"device":self.new_device,"kind":self.new_kind,"name":name,"cwd":self.new_cwd});self.runtime.spawn(async move{let result=api.post("/api/agents",body).await;let _=tx.send(Event::Created(gen,result));});
                    }
                }
                if !self.error.is_empty(){ui.colored_label(Color32::DARK_RED,&self.error);}
            });
            if previous_device != self.new_device {
                self.new_cwd.clear();
                self.load_recent_directories();
            }
            self.new_dialog &= open;
        }
    }
    fn demo_data(&mut self) {
        self.user = json!({"display_name":"本地演示","email":"demo@example.invalid"});
        self.status = "原生客户端".into();
        self.snapshot=serde_json::from_value(json!({"devices":[{"id":"local","name":"MacBook Pro","machine_id":self.machine,"online":true,"capabilities":{}},{"id":"remote","name":"Home Mac","machine_id":"remote","online":true}],"agents":[{"id":"demo","device_id":"local","name":"文件预览性能优化","kind":"codex","cwd":"/Users/demo/projects/relay","controllable":true,"favorite":true},{"id":"two","device_id":"remote","name":"整理项目文档","kind":"claude","cwd":"/Users/demo/projects/docs","controllable":true}],"has_more":false})).unwrap();
        self.selected = "demo".into();
        for (id,role,text,time) in [("1","user","本机文件可以直接读取吗？",1.),("2","assistant","可以。确认会话属于这台 Mac 后，直接读取本机文件。\n\n### 文件读取路径\n\n| 来源 | 读取方式 |\n| --- | --- |\n| 本机 | 直接读取 + 监听变化 |\n| 远程设备 | OSS 直传 + 自动更新 |\n\n打开 [实现说明](docs/native-client.md)，可在右侧预览。\n\n```rust\nif is_local(device, machine_id) {\n    read_local_file(path)\n}\n```",2.)]{self.history.messages.insert(id.into(),Message{id:id.into(),role:role.into(),content:Some(text.into()),created_at:time,..Default::default()});}
        if std::env::args().any(|a| a == "--demo-preview") {
            let data=FileData{name:"native-client.md".into(),path:"/Users/demo/projects/relay/docs/native-client.md".into(),bytes:Arc::new(b"# Relay for Mac\n\nA native Rust client.\n\n- Local files stay local\n- Live conversations across devices\n- Automatic preview updates\n\n## Formulas\n\n$$E=mc^2$$\n\n## Flowchart\n\n```mermaid\nflowchart LR\n A[Open link] --> B{Current Mac?}\n B -->|Yes| C[Read file directly]\n B -->|No| D[Fetch from OSS]\n```\n".to_vec()),sha256:String::new(),local:true};
            self.preview = Some(Preview {
                id: 1,
                device: self.snapshot.devices[0].clone(),
                link: FileLink {
                    path: data.path.clone(),
                    line: 0,
                },
                cancel: Arc::new(AtomicBool::new(false)),
                data: Some(data),
                error: String::new(),
                texture: None,
                full: false,
                artifact: None,
            });
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.receive(ctx);
        self.feature_tick(ctx);
        self.poll();
        let full = self.preview.as_ref().is_some_and(|p| p.full);
        if self.api.is_none() && !self.demo {
            self.login_ui(ctx);
        } else {
            if !full {
                self.sidebar(ctx);
            }
            if self.preview.is_some() {
                if full {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().inner_margin(24))
                        .show(ctx, |ui| self.preview_ui(ui));
                } else {
                    egui::SidePanel::right("preview")
                        .default_width(440.)
                        .width_range(300.0..=900.0)
                        .frame(egui::Frame::new().inner_margin(20).fill(Color32::WHITE))
                        .show(ctx, |ui| self.preview_ui(ui));
                }
            }
            if !full {
                self.conversation_ui(ctx);
            }
            self.dialogs(ctx);
            self.feature_dialogs(ctx);
        }
        self.readers(frame);
        self.frames += 1;
        if self.demo && std::env::var_os("RELAY_VERIFY_READER").is_some() && self.frames < 40 {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let ready = self.demo || !self.history.messages.is_empty() || self.frames > 100;
        if self.frames
            >= (if std::env::var_os("RELAY_VERIFY_READER").is_some() {
                30
            } else {
                8
            })
            && self.screenshot.is_some()
            && !self.screenshot_requested
            && ready
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.screenshot_requested = true;
        }
        if let Some(path) = &self.screenshot {
            for event in ctx.input(|i| i.events.clone()) {
                if let egui::Event::Screenshot { image, .. } = event {
                    let bytes = image
                        .pixels
                        .iter()
                        .flat_map(|c| c.to_array())
                        .collect::<Vec<_>>();
                    let _ = image::save_buffer(
                        path,
                        &bytes,
                        image.width() as u32,
                        image.height() as u32,
                        image::ColorType::Rgba8,
                    );
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if self.screenshot.is_some() && !self.screenshot_requested {
            ctx.request_repaint_after(Duration::from_millis(200));
        } else if self.api.is_some() && !self.demo && !self.polling {
            ctx.request_repaint_after(self.next_poll.saturating_duration_since(Instant::now()));
        }
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.preview = None;
        self.features.voice = None;
        self.save_prefs();
    }
}
pub(crate) fn configure(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Light);
    let mut fonts = egui::FontDefinitions::default();
    if let Some(bytes) = [
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
    ]
    .iter()
    .find_map(|p| std::fs::read(p).ok())
    {
        fonts.font_data.insert(
            "chinese".into(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        fonts
            .families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .push("chinese".into());
        fonts
            .families
            .get_mut(&egui::FontFamily::Monospace)
            .unwrap()
            .push("chinese".into());
    }
    ctx.set_fonts(fonts);
    ctx.set_visuals(egui::Visuals::light());
    let mut style = (*ctx.style()).clone();
    style.visuals.override_text_color = Some(INK);
    style.visuals.panel_fill = Color32::WHITE;
    style.visuals.widgets.noninteractive.bg_stroke.color = LINE;
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(240, 243, 240);
    style.visuals.selection.bg_fill = Color32::from_rgb(200, 225, 214);
    style.visuals.hyperlink_color = ACCENT;
    style.spacing.item_spacing = Vec2::new(8., 7.);
    style.spacing.button_padding = Vec2::new(10., 6.);
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(14.));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(13.));
    ctx.set_style(style);
}
fn short(s: &str, n: usize) -> String {
    let mut c = s.chars();
    let value = c.by_ref().take(n).collect::<String>();
    if c.next().is_some() {
        value + "…"
    } else {
        value
    }
}
fn size(n: u64) -> String {
    if n >= 1048576 {
        format!("{:.1} MB", n as f64 / 1048576.)
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}
fn decode_image(data: &FileData) -> Result<egui::ColorImage> {
    let reader = image::ImageReader::new(std::io::Cursor::new(data.bytes.as_slice()))
        .with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let mut reader = reader;
    reader.limits(limits);
    let img = reader.decode()?.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}
