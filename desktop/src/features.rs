use super::*;
use crate::{
    reader::Reader,
    uploads::{self, AttachmentDraft},
};
use anyhow::{bail, Context};
use base64::Engine;
use std::collections::HashSet;

pub(super) enum FeatureEvent {
    Reply(u64, String, Result<Value>),
    Upload(u64, String, Result<Vec<AttachmentDraft>>),
    Reader(String, Value),
    Image(u64, String, Result<String>),
    Dictation(u64, String, Result<String>),
    Notification(u64, Option<String>),
}
#[derive(Default)]
pub(super) struct Features {
    pub auth_mode: String,
    pub code: String,
    pub display_name: String,
    pub code_due: Option<Instant>,
    pub attachments: HashMap<String, Vec<AttachmentDraft>>,
    pub uploading: bool,
    pub creating: bool,
    pub share_open: bool,
    pub share_agent: Option<String>,
    pub share_file: Option<String>,
    pub share_device: String,
    pub share_path: String,
    pub share_days: i32,
    pub share_link: String,
    pub shares: Vec<Value>,
    pub share_busy: bool,
    pub keys: Vec<Value>,
    pub key_name: String,
    pub key_days: i32,
    pub new_secret: String,
    pub inbox: Vec<Value>,
    pub inbox_open: bool,
    pub unread: u64,
    pub notify: bool,
    pub last_inbox: Option<Instant>,
    pub seen: HashSet<String>,
    pub inbox_initialized: bool,
    pub directories: Vec<Value>,
    pub directory_catalog: Vec<Value>,
    pub catalog_due: Option<Instant>,
    pub directory_open: bool,
    pub listing: Value,
    pub directory_path: String,
    pub directory_loading: bool,
    pub directory_ticket: u64,
    pub file_open: bool,
    pub file_device: String,
    pub devices_open: bool,
    pub inbox_more: bool,
    pub inbox_cursor: String,
    pub file_path: String,
    pub chat_rect: Option<egui::Rect>,
    pub preview_rect: Option<egui::Rect>,
    pub chat_payload: Value,
    pub preview_payload: Value,
    pub chat_reader: Option<Reader>,
    pub preview_reader: Option<Reader>,
    pub image_data: HashMap<String, String>,
    pub rich_failed: bool,
    pub voice: Option<crate::voice::VoiceCapture>,
    pub voice_agent: String,
    pub transcribing: bool,
    pub tray: Option<tray_icon::TrayIcon>,
    pub reopen: Option<tray_icon::menu::MenuId>,
    pub quit: Option<tray_icon::menu::MenuId>,
    pub quitting: bool,
    pub fetching_images: HashSet<String>,
}
impl Features {
    pub(super) fn new() -> Self {
        let mut f = Self::default();
        f.key_days = 90;
        f
    }
}
impl Drop for Features {
    fn drop(&mut self) {
        self.new_secret.zeroize();
    }
}
impl App {
    pub(super) fn feature_request(&self, key: &str, path: String, body: Option<Value>) {
        let Some(api) = self.api.clone() else { return };
        let tx = self.tx.clone();
        let gen = self.generation;
        let key = if matches!(key, "shares" | "share-created" | "share-revoked") {
            format!("{key}|{}", self.share_signature())
        } else {
            key.to_string()
        };
        self.runtime.spawn(async move {
            let result = if let Some(body) = body {
                api.post(&path, body).await
            } else {
                api.get(&path).await
            };
            let _ = tx.send(Event::Feature(FeatureEvent::Reply(gen, key, result)));
        });
    }
    pub(super) fn feature_event(&mut self, event: FeatureEvent, ctx: &egui::Context) {
        match event {
            FeatureEvent::Reply(gen, key, result) if gen == self.generation => {
                let (key, context) = key.split_once('|').unwrap_or((&key, ""));
                if matches!(key, "shares" | "share-created" | "share-revoked")
                    && context != self.share_signature()
                {
                    return;
                }
                if key == "directory"
                    && context.parse::<u64>().ok() != Some(self.features.directory_ticket)
                {
                    return;
                }
                match result {
                    Ok(value) => match key {
                        "inbox" => {
                            let rows = value["notifications"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            for row in &rows {
                                let id = row["id"].as_str().unwrap_or("").to_string();
                                if self.features.inbox_initialized
                                    && self.features.notify
                                    && row["read_at"].is_null()
                                    && !self.features.seen.contains(&id)
                                {
                                    let tx = self.tx.clone();
                                    let gen = self.generation;
                                    let agent = row["agent_id"].as_str().map(str::to_owned);
                                    std::thread::spawn(move || {
                                        let _ = mac_notification_sys::set_application(
                                            "com.chaojibot.relay.mac",
                                        );
                                        let result = mac_notification_sys::Notification::new()
                                            .title("Relay")
                                            .message("Agent 发来一条通知，打开 Relay 查看。")
                                            .wait_for_click(true)
                                            .send();
                                        if matches!(result,Ok(mac_notification_sys::NotificationResponse::Click|mac_notification_sys::NotificationResponse::ActionButton(_))){let _=tx.send(Event::Feature(FeatureEvent::Notification(gen,agent)));}
                                    });
                                }
                                self.features.seen.insert(id);
                            }
                            self.features.inbox_initialized = true;
                            self.features.unread = value["unread"].as_u64().unwrap_or(0);
                            self.features.inbox_more = value["has_more"].as_bool().unwrap_or(false);
                            self.features.inbox_cursor =
                                value["next_cursor"].as_str().unwrap_or("").into();
                            let mut rows = rows;
                            if self.features.inbox_open {
                                for old in &self.features.inbox {
                                    if !rows.iter().any(|r| r["id"] == old["id"]) {
                                        rows.push(old.clone());
                                    }
                                }
                            }
                            self.features.inbox = rows;
                            self.save_notification_preferences();
                        }
                        "inbox-older" => {
                            self.features.inbox_more = value["has_more"].as_bool().unwrap_or(false);
                            self.features.inbox_cursor =
                                value["next_cursor"].as_str().unwrap_or("").into();
                            for item in value["notifications"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default()
                            {
                                if !self
                                    .features
                                    .inbox
                                    .iter()
                                    .any(|row| row["id"] == item["id"])
                                {
                                    self.features.inbox.push(item);
                                }
                            }
                        }
                        "keys" => {
                            self.features.keys =
                                value["keys"].as_array().cloned().unwrap_or_default()
                        }
                        "key-created" => {
                            self.features.new_secret =
                                value["secret"].as_str().unwrap_or("").to_string();
                            self.feature_request("keys", "/api/agent/keys".into(), None);
                        }
                        "key-revoked" => {
                            self.feature_request("keys", "/api/agent/keys".into(), None)
                        }
                        "shares" => {
                            self.features.shares =
                                value["shares"].as_array().cloned().unwrap_or_default()
                        }
                        "share-created" => {
                            self.features.share_busy = false;
                            self.features.share_link =
                                format!("{}{}", self.server, value["path"].as_str().unwrap_or(""));
                            self.load_shares();
                        }
                        "share-revoked" => self.load_shares(),
                        "directory-catalog" => {
                            self.features.directory_catalog =
                                value["directories"].as_array().cloned().unwrap_or_default();
                        }
                        "directories" => {
                            self.features.directories =
                                value["directories"].as_array().cloned().unwrap_or_default()
                        }
                        "directory" => {
                            self.features.directory_loading = false;
                            self.features.directory_path =
                                value["path"].as_str().unwrap_or("").into();
                            self.features.listing = value;
                        }
                        "email-code" => self.status = "验证码已发送，请检查邮箱".into(),
                        "password-reset" => {
                            self.connecting = false;
                            self.features.auth_mode.clear();
                            self.password.zeroize();
                            self.status = "密码已重置，请重新登录".into();
                        }
                        "read-notification" => {
                            self.feature_request("inbox", "/api/notifications".into(), None)
                        }
                        _ => {}
                    },
                    Err(e) => {
                        self.connecting = false;
                        self.features.share_busy = false;
                        self.features.directory_loading = false;
                        self.error = e.to_string();
                    }
                }
            }
            FeatureEvent::Upload(gen, agent, result) if gen == self.generation => {
                self.features.uploading = false;
                match result {
                    Ok(files) => self
                        .features
                        .attachments
                        .entry(agent)
                        .or_default()
                        .extend(files),
                    Err(e) => self.error = e.to_string(),
                }
            }
            FeatureEvent::Reader(which, value) => match value["type"].as_str().unwrap_or("") {
                "ready" => {
                    let reader = if which == "chat" {
                        self.features.chat_reader.as_mut()
                    } else {
                        self.features.preview_reader.as_mut()
                    };
                    if let Some(reader) = reader {
                        reader.ready();
                        for (id, data) in &self.features.image_data {
                            reader.image(id, data);
                        }
                    }
                }
                "copy" => {
                    if let Some(text) = value["text"].as_str() {
                        ctx.copy_text(text.into());
                    }
                }
                "older" => self.older(),
                "link" => {
                    let Some(agent) = self.current().cloned() else {
                        return;
                    };
                    let href = value["href"].as_str().unwrap_or("");
                    let (device, base, current) = if which == "preview" {
                        let Some(p) = &self.preview else { return };
                        (
                            p.device.id.clone(),
                            PathBuf::from(&p.link.path)
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                            Some(p.link.path.clone()),
                        )
                    } else {
                        (agent.device_id, agent.cwd, None)
                    };
                    if let Some(link) = local::file_link(href, &base, current.as_deref()) {
                        self.open_preview(&device, link);
                    } else if let Err(e) = local::open_web(href) {
                        self.error = e.to_string();
                    }
                }
                "image" => {
                    if let Some(id) = value["id"].as_str() {
                        self.fetch_image(id);
                    }
                }
                "attachment" => {
                    if let Some(id) = value["id"].as_str() {
                        let att = self
                            .history
                            .messages
                            .values()
                            .flat_map(|m| m.files.iter().chain(m.images.iter()))
                            .find(|f| f.id == id)
                            .cloned();
                        if let Some(att) = att {
                            self.open_artifact(&att);
                        }
                    }
                }
                "share" => {
                    if let Some(id) = value["id"].as_str() {
                        self.open_file_share(Some(id.into()), String::new(), String::new());
                    }
                }
                _ => {}
            },
            FeatureEvent::Image(gen, id, result) if gen == self.generation => {
                self.features.fetching_images.remove(&id);
                if let Ok(data) = result {
                    if let Some(r) = &self.features.chat_reader {
                        r.image(&id, &data);
                    }
                    self.features.image_data.insert(id, data);
                }
            }
            FeatureEvent::Notification(gen, agent)
                if gen == self.generation && self.features.notify =>
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                if let Some(agent) = agent {
                    self.filter = Filter::default();
                    self.select(agent);
                } else {
                    self.features.inbox_open = true;
                }
            }
            FeatureEvent::Dictation(gen, agent, result) if gen == self.generation => {
                self.features.transcribing = false;
                match result {
                    Ok(text) => {
                        let draft = self.drafts.entry(agent).or_default();
                        if text.is_empty() {
                            return;
                        }
                        if !draft.is_empty() {
                            draft.push('\n');
                        }
                        draft.push_str(&text);
                    }
                    Err(e) => self.error = e.to_string(),
                }
            }
            _ => {}
        }
    }
    pub(super) fn feature_tick(&mut self, ctx: &egui::Context) {
        self.features.chat_rect = None;
        self.features.preview_rect = None;
        self.desktop_lifecycle(ctx);
        if self.api.is_some()
            && self
                .features
                .catalog_due
                .is_none_or(|t| t.elapsed() > Duration::from_secs(30))
        {
            self.features.catalog_due = Some(Instant::now());
            self.feature_request(
                "directory-catalog",
                "/api/state?view=web&organization=directory".into(),
                None,
            );
        }

        if !self.demo
            && self.api.is_some()
            && self
                .features
                .last_inbox
                .is_none_or(|t| t.elapsed() > Duration::from_secs(10))
        {
            self.features.last_inbox = Some(Instant::now());
            self.feature_request("inbox", "/api/notifications".into(), None);
        }
        let paths = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        if !paths.is_empty() {
            self.upload_paths(paths);
        }
    }
    pub(super) fn fetch_image(&mut self, id: &str) {
        if self.features.image_data.contains_key(id)
            || !self.features.fetching_images.insert(id.into())
        {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let id = id.to_string();
        let gen = self.generation;
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = async {
                let (_, data) = api.file_bytes(&id).await?;
                Ok(format!(
                    "data:image/{};base64,{}",
                    if data.starts_with(b"\x89PNG") {
                        "png"
                    } else {
                        "jpeg"
                    },
                    base64::engine::general_purpose::STANDARD.encode(data)
                ))
            }
            .await;
            let _ = tx.send(Event::Feature(FeatureEvent::Image(gen, id, result)));
        });
    }
    pub(super) fn upload_paths(&mut self, paths: Vec<PathBuf>) {
        if self.features.uploading || self.sending || self.selected.is_empty() {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let images = paths.iter().filter(|p| uploads::is_image(p)).count();
        let bytes = paths
            .iter()
            .filter_map(|p| p.metadata().ok())
            .map(|m| {
                if m.len() > 16 * 1024 * 1024 {
                    u64::MAX / 100
                } else {
                    m.len()
                }
            })
            .sum();
        if let Err(e) = self.validate_attachments(paths.len(), images, bytes) {
            self.error = e.to_string();
            return;
        }
        self.features.uploading = true;
        let agent = self.selected.clone();
        let gen = self.generation;
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = async {
                let mut out = Vec::new();
                for path in paths {
                    out.push(uploads::upload_file(&api, &path).await?);
                }
                Ok(out)
            }
            .await;
            let _ = tx.send(Event::Feature(FeatureEvent::Upload(gen, agent, result)));
        });
    }
    pub(super) fn pick_attachments(&mut self) {
        if let Some(paths) = rfd::FileDialog::new().pick_files() {
            self.upload_paths(paths);
        }
    }
    pub(super) fn open_agent_share(&mut self) {
        self.features.share_open = true;
        self.features.share_agent = Some(self.selected.clone());
        self.features.share_file = None;
        self.features.share_link.clear();
        self.features.shares.clear();
        self.features.share_days = 7;
        self.load_shares();
    }
    pub(super) fn open_file_share(&mut self, file: Option<String>, device: String, path: String) {
        self.features.share_open = true;
        self.features.share_agent = None;
        self.features.share_file = file;
        self.features.share_device = device;
        self.features.share_path = path;
        self.features.share_link.clear();
        self.features.shares.clear();
        self.features.share_days = 7;
        self.load_shares();
    }
    pub(super) fn load_shares(&self) {
        if let Some(agent) = &self.features.share_agent {
            self.feature_request(
                "shares",
                format!("/api/agents/{}/shares", crate::api::segment(agent)),
                None,
            );
        } else if let Some(file) = &self.features.share_file {
            self.feature_request(
                "shares",
                format!("/api/file-shares?file={}", crate::api::segment(file)),
                None,
            );
        }
    }
    fn share_signature(&self) -> String {
        format!(
            "{:?}:{:?}:{}:{}",
            self.features.share_agent,
            self.features.share_file,
            self.features.share_device,
            self.features.share_path
        )
    }
    pub(super) fn create_share(&mut self) {
        let Some(api) = self.api.clone() else { return };
        let gen = self.generation;
        let tx = self.tx.clone();
        let agent = self.features.share_agent.clone();
        let file = self.features.share_file.clone();
        let device = self.features.share_device.clone();
        let path = self.features.share_path.clone();
        let share_context = self.share_signature();
        let seconds = if self.features.share_days == 0 {
            3600
        } else {
            self.features.share_days.max(1) as u64 * 86400
        };
        self.features.share_busy = true;
        self.runtime.spawn(async move {
            let result = async {
                if let Some(agent) = agent {
                    api.post(
                        &format!("/api/agents/{}/shares", crate::api::segment(&agent)),
                        json!({"expiresIn":seconds}),
                    )
                    .await
                } else {
                    let id = if let Some(id) = file {
                        id
                    } else {
                        preview::export_file(&api, &device, &path).await?
                    };
                    api.post("/api/file-shares", json!({"file":id,"expiresIn":seconds}))
                        .await
                }
            }
            .await;
            let _ = tx.send(Event::Feature(FeatureEvent::Reply(
                gen,
                format!("share-created|{share_context}"),
                result,
            )));
        });
    }
    pub(super) fn browse_directory(&mut self, path: String, after: String) {
        let Some(device) = self
            .snapshot
            .devices
            .iter()
            .find(|d| d.id == self.new_device)
            .cloned()
        else {
            return;
        };
        self.features.directory_open = true;
        self.features.directory_loading = true;
        self.features.directory_ticket += 1;
        let request = self.features.directory_ticket;
        let previous = if after.is_empty() {
            Vec::new()
        } else {
            self.features.listing["entries"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        };
        let tx = self.tx.clone();
        let gen = self.generation;
        let machine = self.machine.clone();
        let api = self.api.clone();
        self.runtime.spawn(async move{let result=async{
            if local::is_local(&device,machine.as_deref()){
                let local=LocalFiles{machine:machine.unwrap(),home:local::home()?};let dir=local.path(&device,&path)?.canonicalize()?;let mut entries=std::fs::read_dir(&dir)?.filter_map(|e|e.ok()).filter(|e|e.path().is_dir()).map(|e|e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();entries.sort();Ok(json!({"path":dir,"parent":dir.parent(),"entries":entries,"next_cursor":""}))
            }else{let api=api.context("尚未登录")?;let mut job:Job=api.post("/api/jobs",json!({"kind":"directory_list","device":device.id,"path":path,"after":after})).await?;let deadline=Instant::now()+Duration::from_secs(30);
                while !job.terminal(){if Instant::now()>deadline{let _:Result<Value>=api.post(&format!("/api/jobs/{}/cancel",job.id),json!({})).await;bail!("目录读取超时")}tokio::time::sleep(Duration::from_millis(400)).await;job=api.get(&format!("/api/jobs/{}",job.id)).await?;}
                if job.status!="succeeded"{bail!("{}",job.error.unwrap_or("目录读取失败".into()))}Ok(serde_json::from_str(&job.output)?)
            }
        }.await;let result=result.map(|mut value:Value|{if !previous.is_empty(){let mut entries=previous;entries.extend(value["entries"].as_array().cloned().unwrap_or_default());value["entries"]=entries.into();}value});let _=tx.send(Event::Feature(FeatureEvent::Reply(gen,format!("directory|{request}"),result)));});
    }
    pub(super) fn readers(&mut self, frame: &eframe::Frame) {
        let modal = self.settings
            || self.new_dialog
            || self.rename_dialog
            || self.features.share_open
            || self.features.inbox_open
            || self.features.directory_open
            || self.features.file_open
            || self.features.devices_open;
        for which in ["chat", "preview"] {
            let rect = if which == "chat" {
                self.features.chat_rect
            } else {
                self.features.preview_rect
            };
            let holder = if which == "chat" {
                &mut self.features.chat_reader
            } else {
                &mut self.features.preview_reader
            };
            if let Some(rect) = rect.filter(|_| !modal) {
                if holder.is_none() {
                    let tx = self.tx.clone();
                    let name = which.to_string();
                    match Reader::new(frame, move |v| {
                        let _ = tx.send(Event::Feature(FeatureEvent::Reader(name.clone(), v)));
                    }) {
                        Ok(r) => *holder = Some(r),
                        Err(e) => {
                            self.features.rich_failed = true;
                            self.error = format!("文档渲染器：{e}");
                        }
                    }
                }
                if let Some(reader) = holder {
                    if self.demo
                        && self.frames == 20
                        && std::env::var_os("RELAY_VERIFY_READER").is_some()
                    {
                        reader.inspect();
                        if let Some(base) = std::env::var_os("RELAY_READER_SNAPSHOTS") {
                            let base = PathBuf::from(base);
                            reader.screenshot(&base.join(format!("{which}.png")));
                            let p = self.tx.context.pixels_per_point();
                            let _=std::fs::write(base.join(format!("{which}.json")),json!({"x":rect.left()*p,"y":rect.top()*p,"width":rect.width()*p,"height":rect.height()*p}).to_string());
                        }
                    }
                    let payload = if which == "chat" {
                        &self.features.chat_payload
                    } else {
                        &self.features.preview_payload
                    };
                    if let Err(e) = reader.show(rect, payload, self.tx.context.pixels_per_point()) {
                        self.error = e.to_string();
                    }
                }
            } else if let Some(reader) = holder {
                reader.hide();
            }
        }
    }
}
impl App {
    pub(super) fn feature_dialogs(&mut self, ctx: &egui::Context) {
        if self.features.share_open {
            let mut open = true;
            egui::Window::new("分享")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(430.)
                .show(ctx, |ui| {
                    ui.label("持有链接的人无需登录即可查看，链接到期或撤销后失效。");
                    if self.features.share_agent.is_none() && self.features.share_file.is_none() {
                        ui.label("创建分享时会将这份本机文件上传到 OSS；正常预览仍直接读取本机。");
                    }
                    ui.horizontal(|ui| {
                        ui.label("有效期");
                        egui::ComboBox::from_id_salt("share-expiry")
                            .selected_text(if self.features.share_days == 0 {
                                "1 小时".into()
                            } else {
                                format!("{} 天", self.features.share_days)
                            })
                            .show_ui(ui, |ui| {
                                for days in [0, 1, 7, 30] {
                                    ui.selectable_value(
                                        &mut self.features.share_days,
                                        days,
                                        if days == 0 {
                                            "1 小时".into()
                                        } else {
                                            format!("{days} 天")
                                        },
                                    );
                                }
                            });
                        if ui
                            .add_enabled(
                                !self.features.share_busy,
                                egui::Button::new(if self.features.share_busy {
                                    "创建中…"
                                } else {
                                    "创建链接"
                                }),
                            )
                            .clicked()
                        {
                            self.create_share();
                        }
                    });
                    if !self.features.share_link.is_empty() {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.features.share_link)
                                .desired_width(410.),
                        );
                        if ui.button("复制链接").clicked() {
                            ctx.copy_text(self.features.share_link.clone());
                        }
                    }
                    ui.separator();
                    ui.label("有效分享");
                    for share in self.features.shares.clone() {
                        ui.horizontal(|ui| {
                            ui.label(share["title"].as_str().unwrap_or("分享"));
                            if ui.small_button("撤销").clicked() {
                                self.feature_request(
                                    "share-revoked",
                                    format!(
                                        "/api/shares/{}/revoke",
                                        share["id"].as_str().unwrap_or("")
                                    ),
                                    Some(json!({})),
                                );
                            }
                        });
                    }
                    if !self.error.is_empty() {
                        ui.colored_label(Color32::DARK_RED, &self.error);
                    }
                });
            self.features.share_open = open;
        }
        if self.features.inbox_open {
            let mut open = true;
            egui::Window::new("通知")
                .open(&mut open)
                .default_width(450.)
                .show(ctx, |ui| {
                    if ui
                        .checkbox(
                            &mut self.features.notify,
                            "显示系统通知（仅 Agent 主动调用时）",
                        )
                        .changed()
                    {
                        self.save_notification_preferences();
                    }
                    ui.label(
                        RichText::new("开启后关闭窗口仍在菜单栏接收；完全退出后停止接收。")
                            .small()
                            .color(MUTED),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(500.)
                        .show(ui, |ui| {
                            for item in self.features.inbox.clone() {
                                ui.add_space(10.);
                                ui.strong(item["title"].as_str().unwrap_or("通知"));
                                ui.label(item["body"].as_str().unwrap_or(""));
                                ui.horizontal(|ui| {
                                    if let Some(agent) = item["agent_id"].as_str() {
                                        if ui.button("打开会话").clicked() {
                                            self.filter.device.clear();
                                            self.select(agent.into());
                                            self.features.inbox_open = false;
                                        }
                                    }
                                    if item["read_at"].is_null()
                                        && ui.small_button("标记已读").clicked()
                                    {
                                        self.feature_request(
                                            "read-notification",
                                            format!(
                                                "/api/notifications/{}/read",
                                                item["id"].as_str().unwrap_or("")
                                            ),
                                            Some(json!({})),
                                        );
                                    }
                                });
                                ui.separator();
                            }
                        });
                    if self.features.inbox_more && ui.button("加载更多通知").clicked() {
                        self.feature_request(
                            "inbox-older",
                            format!(
                                "/api/notifications?before={}",
                                crate::api::segment(&self.features.inbox_cursor)
                            ),
                            None,
                        );
                    }
                });
            self.features.inbox_open &= open;
        }
        if self.features.directory_open {
            let mut open = true;
            egui::Window::new("选择工作目录")
                .open(&mut open)
                .default_width(520.)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.features.directory_path)
                                .desired_width(370.),
                        );
                        if ui.button("前往").clicked() {
                            self.browse_directory(
                                self.features.directory_path.clone(),
                                String::new(),
                            );
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("上一级").clicked() {
                            self.browse_directory(
                                self.features.listing["parent"]
                                    .as_str()
                                    .unwrap_or("/")
                                    .into(),
                                String::new(),
                            );
                        }
                        if ui.button("使用此目录").clicked() {
                            self.new_cwd = self.features.directory_path.clone();
                            self.features.directory_open = false;
                        }
                    });
                    if self.features.directory_loading {
                        ui.spinner();
                    }
                    egui::ScrollArea::vertical()
                        .max_height(420.)
                        .show(ui, |ui| {
                            for name in self.features.listing["entries"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default()
                            {
                                if let Some(name) = name.as_str() {
                                    if ui.button(format!("▸ {name}")).clicked() {
                                        let path = format!(
                                            "{}/{}",
                                            self.features.directory_path.trim_end_matches('/'),
                                            name
                                        );
                                        self.browse_directory(path, String::new());
                                    }
                                }
                            }
                        });
                    let next = self.features.listing["next_cursor"]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    if !next.is_empty() && ui.button("更多目录").clicked() {
                        self.browse_directory(self.features.directory_path.clone(), next);
                    }
                    if !self.error.is_empty() {
                        ui.colored_label(Color32::DARK_RED, &self.error);
                    }
                });
            self.features.directory_open &= open;
        }
        if self.features.file_open {
            let mut open = true;
            egui::Window::new("文件")
                .open(&mut open)
                .default_width(520.)
                .show(ctx, |ui| {
                    egui::ComboBox::from_id_salt("file-device")
                        .selected_text(
                            self.snapshot
                                .devices
                                .iter()
                                .find(|d| d.id == self.features.file_device)
                                .map_or("选择设备", |d| d.name.as_str()),
                        )
                        .show_ui(ui, |ui| {
                            for device in &self.snapshot.devices {
                                ui.selectable_value(
                                    &mut self.features.file_device,
                                    device.id.clone(),
                                    &device.name,
                                );
                            }
                        });
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.features.file_path)
                                .hint_text("文件路径")
                                .desired_width(390.),
                        );
                        if ui.button("打开").clicked() {
                            let base = self
                                .current()
                                .filter(|a| a.device_id == self.features.file_device)
                                .map_or("~", |a| a.cwd.as_str());
                            if let Some(link) =
                                local::file_link(&self.features.file_path, base, None)
                            {
                                let device = self.features.file_device.clone();
                                self.open_preview(&device, link);
                                self.features.file_open = false;
                            }
                        }
                    });
                    ui.label(
                        RichText::new("本机直接读取；远程通过 OSS 取回。单文件最大 16 MiB。")
                            .small()
                            .color(MUTED),
                    );
                    ui.separator();
                    ui.strong("最近取回的文件");
                    egui::ScrollArea::vertical()
                        .max_height(360.)
                        .show(ui, |ui| {
                            for item in self.snapshot.artifacts.clone() {
                                ui.horizontal(|ui| {
                                    if ui.link(item["name"].as_str().unwrap_or("文件")).clicked()
                                    {
                                        self.open_library_artifact(&item);
                                        self.features.file_open = false;
                                    }
                                    ui.weak(size(item["size"].as_u64().unwrap_or(0)));
                                    if ui.small_button("分享").clicked() {
                                        self.open_file_share(
                                            item["id"].as_str().map(str::to_owned),
                                            String::new(),
                                            String::new(),
                                        );
                                    }
                                });
                            }
                        });
                });
            self.features.file_open &= open;
        }
        if self.features.devices_open {
            let mut open = true;
            egui::Window::new("设备").open(&mut open).default_width(520.).show(ctx,|ui|{
                for device in self.snapshot.devices.clone(){
                    ui.horizontal(|ui|{
                        ui.strong(&device.name);ui.label(if device.online {"在线"}else{"离线"});
                        if local::is_local(&device,self.machine.as_deref()){ui.colored_label(ACCENT,"当前 Mac");}
                        if ui.button("查看会话").clicked(){self.filter.device=device.id.clone();self.filter.cwd.clear();self.filter.directory_device.clear();self.filter_changed();self.features.devices_open=false;}
                    });
                    ui.weak(format!("{} · {}",if device.capabilities["discovery_scope"]=="user"{"整机发现"}else{"目录发现"},if device.capabilities["access_scope"]=="user"{"当前用户可访问的目录"}else{"设备配置的目录"}));ui.separator();
                }
                ui.collapsing("连接另一台设备",|ui|{
                    let instruction=format!("请阅读 {}/docs/ ，为这台电脑安装 Relay CLI、配置服务端和 SK，并安装后台进程。",self.server);
                    ui.label(&instruction);if ui.button("复制给 Agent").clicked(){ui.ctx().copy_text(instruction);}
                    if ui.link("完整安装文档").clicked(){let _=local::open_web(&format!("{}/docs/",self.server));}
                });
                ui.collapsing("安装 Agent 协作 skill",|ui|{ui.monospace("relayctl skill install --target both");if ui.button("复制命令").clicked(){ui.ctx().copy_text("relayctl skill install --target both".into());}});
            });
            self.features.devices_open &= open;
        }
    }
    pub(super) fn account_content(&mut self, ui: &mut egui::Ui) {
        ui.label(self.user["email"].as_str().unwrap_or(""));
        ui.label(&self.server);
        ui.label("已确认属于本机的文件会直接读取，不经过服务端。");
        ui.add_space(12.);
        ui.horizontal(|ui| {
            if ui.button("通知").clicked() {
                self.features.inbox_open = true;
                self.settings = false;
            }
            if ui.button("退出登录").clicked() {
                self.logout();
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("SK 密钥");
            if ui.button("加载 / 刷新").clicked() {
                self.feature_request("keys", "/api/agent/keys".into(), None);
            }
        });
        ui.label(
            RichText::new("所有 SK 均可读写。使用 SK 登录时，请改用账号密码登录后管理密钥。")
                .small()
                .color(MUTED),
        );
        ui.horizontal(|ui|{ui.add(egui::TextEdit::singleline(&mut self.features.key_name).hint_text("密钥名称"));ui.add(egui::DragValue::new(&mut self.features.key_days).range(1..=365).suffix(" 天"));if ui.button("创建 SK").clicked(){self.feature_request("key-created","/api/agent/keys".into(),Some(json!({"name":self.features.key_name,"expiresInDays":self.features.key_days.max(1)})));}});
        if !self.features.new_secret.is_empty() {
            ui.label("请现在复制，关闭后不再显示完整密钥。");
            ui.add(egui::TextEdit::singleline(&mut self.features.new_secret).password(true));
            if ui.button("复制 SK").clicked() {
                ui.ctx().copy_text(self.features.new_secret.clone());
            }
        }
        for key in self.features.keys.clone() {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} · {}",
                    key["name"].as_str().unwrap_or("SK"),
                    key["prefix"].as_str().unwrap_or("")
                ));
                if key["revoked_at"].is_null() {
                    if ui.small_button("撤销").clicked() {
                        self.feature_request(
                            "key-revoked",
                            format!(
                                "/api/agent/keys/{}/revoke",
                                key["id"].as_str().unwrap_or("")
                            ),
                            Some(json!({})),
                        );
                    }
                } else {
                    ui.weak("已撤销");
                }
            });
        }
        if !self.error.is_empty() {
            ui.colored_label(Color32::DARK_RED, &self.error);
        }
    }
    pub(super) fn auth_extra(&mut self, ui: &mut egui::Ui) {
        if self.sk_mode {
            return;
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.features.auth_mode, String::new(), "登录");
            ui.selectable_value(&mut self.features.auth_mode, "register".into(), "注册");
            ui.selectable_value(&mut self.features.auth_mode, "reset".into(), "重置密码");
        });
        if self.features.auth_mode == "register" {
            ui.add(
                egui::TextEdit::singleline(&mut self.features.display_name)
                    .hint_text("显示名称（可选）")
                    .desired_width(f32::INFINITY),
            );
        }
        if !self.features.auth_mode.is_empty() {
            ui.horizontal(|ui|{ui.add(egui::TextEdit::singleline(&mut self.features.code).hint_text("6 位验证码").desired_width(190.));let enabled=self.features.code_due.is_none_or(|t|Instant::now()>=t);if ui.add_enabled(enabled,egui::Button::new("发送验证码")).clicked(){self.features.code_due=Some(Instant::now()+Duration::from_secs(60));let server=self.server.clone();let body=json!({"email":self.email,"purpose":if self.features.auth_mode=="register"{"register"}else{"reset"}});let tx=self.tx.clone();let gen=self.generation;self.runtime.spawn(async move{let result=Api::public_auth(&server,"email-code",body).await;let _=tx.send(Event::Feature(FeatureEvent::Reply(gen,"email-code".into(),result)));});}});
        }
        if !self.status.is_empty() {
            ui.label(RichText::new(&self.status).small().color(ACCENT));
        }
    }
    pub(super) fn feature_auth_submit(&mut self) -> bool {
        if self.sk_mode || self.features.auth_mode.is_empty() {
            return false;
        }
        if self.features.auth_mode == "register" {
            self.connecting = true;
            self.generation += 1;
            let gen = self.generation;
            let tx = self.tx.clone();
            let server = self.server.clone();
            let remember = self.remember;
            let mut body =
                json!({"email":self.email,"password":self.password,"code":self.features.code});
            if !self.features.display_name.trim().is_empty() {
                body["displayName"] = self.features.display_name.clone().into();
            }
            self.password.zeroize();
            self.runtime.spawn(async move {
                let result = Api::authenticate(&server, "register", body).await;
                let mut warning = None;
                let result = result.map(|(api, credential, user)| {
                    if remember {
                        warning = local::save_credential(&server, &credential)
                            .err()
                            .map(|e| e.to_string());
                    }
                    (api, user)
                });
                let _ = tx.send(Event::Connected(gen, result, warning));
            });
        } else {
            self.connecting = true;
            let server = self.server.clone();
            let body =
                json!({"email":self.email,"password":self.password,"code":self.features.code});
            self.password.zeroize();
            let tx = self.tx.clone();
            let gen = self.generation;
            self.runtime.spawn(async move {
                let result = Api::public_auth(&server, "reset-password", body).await;
                let _ = tx.send(Event::Feature(FeatureEvent::Reply(
                    gen,
                    "password-reset".into(),
                    result,
                )));
            });
        }
        true
    }
    pub(super) fn rich_conversation(&mut self, ui: &mut egui::Ui, agent: &Agent) -> bool {
        if self.features.rich_failed {
            return false;
        }
        let rows=self.history.timeline().into_iter().map(|row|json!({"key":format!("{}:{}",row.message.id,row.part),"role":row.message.role,"text":row.text,"status":if row.last{row.message.status}else{None},"error":if row.last{row.message.error}else{None},"diagnostics":if row.last{row.message.diagnostics}else{None},"files":row.message.files.iter().filter(|_|row.last).map(|f|json!({"id":f.id,"name":f.name})).collect::<Vec<_>>(),"images":row.message.images.iter().filter(|_|row.last).map(|f|json!({"id":f.id,"name":f.name})).collect::<Vec<_>>() })).collect::<Vec<_>>();
        self.features.chat_payload = json!({"kind":"conversation","agent":agent.id,"agent_kind":agent.kind,"device":agent.device_id,"base":agent.cwd,"rows":rows,"has_more":self.history.has_more});
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, egui::Sense::hover());
        self.features.chat_rect = Some(rect);
        true
    }
    pub(super) fn rich_preview(
        &mut self,
        ui: &mut egui::Ui,
        file: &FileData,
        path: &str,
        line: usize,
        device: &str,
    ) -> bool {
        if self.features.rich_failed {
            return false;
        }
        let Some(text) = local::preview_text(&file.bytes) else {
            return false;
        };
        let ext = PathBuf::from(&file.name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let kind = match ext.as_str() {
            "html" | "htm" => "html",
            "md" | "markdown" => "markdown",
            _ => "text",
        };
        // HTML is rendered in a sandboxed iframe with inline scripts only.
        let text = if kind == "html" {
            String::from_utf8_lossy(&file.bytes).into_owned()
        } else {
            text
        };
        self.features.preview_payload =
            json!({"kind":kind,"text":text,"device":device,"path":path,"line":line});
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, egui::Sense::hover());
        self.features.preview_rect = Some(rect);
        true
    }
}

impl App {
    pub(super) fn load_recent_directories(&self) {
        self.feature_request(
            "directories",
            format!(
                "/api/directories?device={}",
                crate::api::segment(&self.new_device)
            ),
            None,
        );
    }
    pub(super) fn directory_filter_ui(&mut self, ui: &mut egui::Ui) {
        if self.filter.favorites {
            return;
        }
        let previous = (
            self.filter.directory_device.clone(),
            self.filter.cwd.clone(),
        );
        let selected = if self.filter.cwd.is_empty() {
            "全部目录".to_string()
        } else {
            short(&self.filter.cwd, 26)
        };
        egui::ComboBox::from_id_salt("work-directory")
            .selected_text(selected)
            .width(ui.available_width() - 8.)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(self.filter.cwd.is_empty(), "全部目录")
                    .clicked()
                {
                    self.filter.cwd.clear();
                    self.filter.directory_device.clear();
                }
                for directory in &self.features.directory_catalog {
                    let device = directory["device_id"].as_str().unwrap_or("");
                    let cwd = directory["cwd"].as_str().unwrap_or("");
                    if !self.filter.device.is_empty() && device != self.filter.device {
                        continue;
                    }
                    let name = self
                        .snapshot
                        .devices
                        .iter()
                        .find(|d| d.id == device)
                        .map_or("", |d| d.name.as_str());
                    if ui
                        .selectable_label(
                            self.filter.directory_device == device && self.filter.cwd == cwd,
                            format!("{} · {}", short(name, 12), cwd),
                        )
                        .clicked()
                    {
                        self.filter.directory_device = device.into();
                        self.filter.cwd = cwd.into();
                    }
                }
            });
        if previous
            != (
                self.filter.directory_device.clone(),
                self.filter.cwd.clone(),
            )
        {
            self.filter_changed();
        }
    }
    pub(super) fn attachment_chips(&mut self, ui: &mut egui::Ui, agent: &str) {
        let mut remove = None;
        if let Some(files) = self.features.attachments.get(agent) {
            ui.horizontal_wrapped(|ui| {
                for (i, file) in files.iter().enumerate() {
                    if ui
                        .button(format!(
                            "{} {}  ×",
                            if file.image { "图片" } else { "文件" },
                            short(&file.name, 24)
                        ))
                        .on_hover_text(format!("{} · {}", file.name, size(file.size)))
                        .clicked()
                    {
                        remove = Some(i);
                    }
                }
            });
        }
        if let Some(index) = remove {
            self.features
                .attachments
                .get_mut(agent)
                .unwrap()
                .remove(index);
        }
    }
    pub(super) fn voice_button(&mut self, ui: &mut egui::Ui, agent: &str) {
        let active = self.features.voice.is_some();
        let response = ui.add_enabled(
            !self.features.transcribing,
            egui::Button::new(if active {
                "松手结束"
            } else if self.features.transcribing {
                "识别中…"
            } else {
                "按住说话"
            })
            .sense(egui::Sense::click_and_drag()),
        );
        if !active && !self.features.transcribing && response.is_pointer_button_down_on() {
            match crate::voice::VoiceCapture::start() {
                Ok(capture) => {
                    self.features.voice = Some(capture);
                    self.features.voice_agent = agent.into();
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        if self.features.voice.is_some()
            && (!ui.input(|i| i.pointer.primary_down()) || self.features.voice_agent != agent)
        {
            let capture = self.features.voice.take().unwrap();
            let target = std::mem::take(&mut self.features.voice_agent);
            let gen = self.generation;
            let tx = self.tx.clone();
            self.features.transcribing = true;
            self.runtime.spawn_blocking(move || {
                let result = capture.finish();
                let _ = tx.send(Event::Feature(FeatureEvent::Dictation(gen, target, result)));
            });
        }
    }
    pub(super) fn open_document(&mut self, file: FileData, device: Device, line: usize) {
        if let Err(e) = crate::document::open(file, device, line) {
            self.error = e.to_string();
        }
    }
    pub(super) fn notification_preferences_path(&self) -> Option<PathBuf> {
        let id = self.user["id"].as_str()?;
        Some(
            local::home()
                .ok()?
                .join("Library/Application Support/Relay")
                .join(format!(
                    "notifications-{}.json",
                    local::sha256(format!("{}:{id}", self.server).as_bytes())
                )),
        )
    }
    pub(super) fn restore_notification_preferences(&mut self) {
        if let Some(path) = self.notification_preferences_path() {
            if let Ok(bytes) = std::fs::read(path) {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    self.features.notify = v["enabled"].as_bool().unwrap_or(false);
                    if let Some(ids) = v["seen"].as_array() {
                        self.features.seen = ids
                            .iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect();
                    }
                    // Always prime once on launch, so old inbox entries cannot surprise the user.
                }
            }
        }
    }
    pub(super) fn save_notification_preferences(&self) {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let Some(path) = self.notification_preferences_path() else {
            return;
        };
        let Some(parent) = path.parent() else { return };
        let _ = std::fs::create_dir_all(parent);
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
        {
            let _=file.write_all(json!({"enabled":self.features.notify,"seen":self.features.seen.iter().take(500).collect::<Vec<_>>()} ).to_string().as_bytes());
        }
    }
}

impl App {
    pub(super) fn desktop_lifecycle(&mut self, ctx: &egui::Context) {
        use tray_icon::{
            menu::{Menu, MenuEvent, MenuItem},
            TrayIconBuilder,
        };
        if self.features.notify && self.features.tray.is_none() && !self.demo {
            let menu = Menu::new();
            let reopen = MenuItem::new("打开 Relay", true, None);
            let quit = MenuItem::new("退出 Relay", true, None);
            let _ = menu.append_items(&[&reopen, &quit]);
            let mut bytes = vec![0_u8; 18 * 18 * 4];
            for y in 2..16 {
                for x in 2..16 {
                    if x < 5
                        || y < 5
                        || (y > 8 && y < 11)
                        || (x > 10 && y < 10)
                        || (x > 8 && y > 8 && x - y < 3 && x >= y)
                    {
                        let i = (y * 18 + x) * 4;
                        bytes[i + 3] = 255;
                    }
                }
            }
            if let Ok(icon) = tray_icon::Icon::from_rgba(bytes, 18, 18) {
                match TrayIconBuilder::new()
                    .with_menu(Box::new(menu))
                    .with_tooltip("Relay · Agent 通知")
                    .with_icon(icon)
                    .with_icon_as_template(true)
                    .build()
                {
                    Ok(tray) => {
                        self.features.reopen = Some(reopen.id().clone());
                        self.features.quit = Some(quit.id().clone());
                        self.features.tray = Some(tray);
                    }
                    Err(e) => self.error = format!("菜单栏初始化失败：{e}"),
                }
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if self.features.reopen.as_ref() == Some(&event.id) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            if self.features.quit.as_ref() == Some(&event.id) {
                self.features.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if !self.features.notify {
            self.features.tray = None;
        }
        if ctx.input(|i| i.viewport().close_requested())
            && self.features.tray.is_some()
            && !self.features.quitting
            && self.screenshot.is_none()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if self.features.tray.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }
    pub(super) fn paste_image(&mut self) {
        if self.api.is_none() || self.selected.is_empty() || self.features.uploading || self.sending
        {
            return;
        }
        let image = arboard::Clipboard::new().and_then(|mut c| {
            c.get_image().map(|i| arboard::ImageData {
                width: i.width,
                height: i.height,
                bytes: std::borrow::Cow::Owned(i.bytes.into_owned()),
            })
        });
        if let Ok(image) = image {
            let Some(rgba) = image::RgbaImage::from_raw(
                image.width as u32,
                image.height as u32,
                image.bytes.into_owned(),
            ) else {
                return;
            };
            if let Ok((bytes, mime)) = uploads::compress_rgba(rgba) {
                if let Err(e) = self.validate_attachments(1, 1, bytes.len() as u64) {
                    self.error = e.to_string();
                    return;
                }
                let api = self.api.clone().unwrap();
                let tx = self.tx.clone();
                let gen = self.generation;
                let agent = self.selected.clone();
                self.features.uploading = true;
                self.runtime.spawn(async move {
                    let result = async {
                        let value = api
                            .upload_bytes(
                                if mime == "image/png" {
                                    "粘贴图片.png"
                                } else {
                                    "粘贴图片.jpg"
                                },
                                &mime,
                                bytes,
                                true,
                            )
                            .await?;
                        Ok(vec![AttachmentDraft::from_value(value, true)?])
                    }
                    .await;
                    let _ = tx.send(Event::Feature(FeatureEvent::Upload(gen, agent, result)));
                });
            }
        }
    }
    pub(super) fn validate_attachments(
        &self,
        count: usize,
        images: usize,
        bytes: u64,
    ) -> Result<()> {
        let files = self.features.attachments.get(&self.selected);
        if files.map_or(0, Vec::len) + count > 8 {
            bail!("每条消息最多 8 个附件")
        }
        if files.map_or(0, |fs| fs.iter().filter(|f| f.image).count()) + images > 4 {
            bail!("每条消息最多 4 张图片")
        }
        if files.map_or(0, |fs| fs.iter().map(|f| f.size).sum::<u64>()) + bytes > 32 * 1024 * 1024 {
            bail!("附件总大小不能超过 32 MiB")
        }
        Ok(())
    }
}

impl App {
    pub(super) fn prepare_files(&mut self) {
        self.features.file_device = self
            .current()
            .map(|a| a.device_id.clone())
            .or_else(|| self.snapshot.devices.first().map(|d| d.id.clone()))
            .unwrap_or_default();
        self.features.file_open = true;
    }
    pub(super) fn open_library_artifact(&mut self, item: &Value) {
        let device_id = self
            .snapshot
            .jobs
            .iter()
            .find(|j| j["id"] == item["job_id"])
            .and_then(|j| j["device_id"].as_str());
        let Some(device) = self
            .snapshot
            .devices
            .iter()
            .find(|d| Some(d.id.as_str()) == device_id)
            .or_else(|| self.snapshot.devices.first())
            .cloned()
        else {
            return;
        };
        let Some(api) = self.api.clone() else { return };
        let Some(artifact) = item["id"].as_str().map(str::to_owned) else {
            return;
        };
        self.preview_counter += 1;
        let id = self.preview_counter;
        let tx = self.tx.clone();
        self.preview = Some(Preview {
            id,
            device,
            link: FileLink {
                path: item["name"].as_str().unwrap_or("file").into(),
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
                let (meta, bytes) = api.file_bytes(&artifact).await?;
                Ok(FileData {
                    name: meta.name.clone(),
                    path: meta.name,
                    bytes: Arc::new(bytes),
                    sha256: meta.sha256,
                    local: false,
                })
            }
            .await;
            let _ = tx.send(Event::File(id, result));
        });
    }
}
