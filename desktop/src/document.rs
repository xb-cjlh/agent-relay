//! Separate document process: receives file bytes through stdin, never account credentials.
use crate::{
    local::{self, FileData, FileLink, LocalFiles},
    model::Device,
    reader::Reader,
};
use anyhow::{Context, Result};
use base64::Engine;
use eframe::egui;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};

pub fn open(file: FileData, device: Device, line: usize) -> Result<()> {
    let value = json!({"name":file.name,"path":file.path,"local":file.local,"bytes":base64::engine::general_purpose::STANDARD.encode(file.bytes.as_slice()),"device":{"id":device.id,"name":device.name,"machine_id":device.machine_id},"line":line});
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--document")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // This payload contains the requested document only. The child does not import Relay settings.
    let bytes = serde_json::to_vec(&value)?;
    std::thread::spawn(move || {
        if let Some(mut pipe) = child.stdin.take() {
            let _ = pipe.write_all(&bytes);
        }
        let _ = child.wait();
    });
    Ok(())
}
pub fn run() -> Result<()> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .take(24 * 1024 * 1024)
        .read_to_end(&mut bytes)?;
    let value: Value = serde_json::from_slice(&bytes)?;
    let data = base64::engine::general_purpose::STANDARD
        .decode(value["bytes"].as_str().context("文件内容缺失")?)?;
    anyhow::ensure!(data.len() <= local::MAX_FILE, "文件过大");
    let file = FileData {
        name: value["name"].as_str().context("名称缺失")?.into(),
        path: value["path"].as_str().context("路径缺失")?.into(),
        local: value["local"].as_bool().unwrap_or(false),
        sha256: local::sha256(&data),
        bytes: Arc::new(data),
    };
    let device: Device = serde_json::from_value(value["device"].clone())?;
    let line = value["line"].as_u64().unwrap_or(0) as usize;
    let title = format!("{} — Relay", file.name);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&title)
            .with_inner_size([1050., 800.]),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            super::app::configure(&cc.egui_ctx);
            let (tx, rx) = mpsc::channel();
            let cancel = Arc::new(AtomicBool::new(false));
            if file.local && local::is_local(&device, local::machine_id().ok().as_deref()) {
                let sender = tx.clone();
                let ctx = cc.egui_ctx.clone();
                let done = cancel.clone();
                let d = device.clone();
                let path = file.path.clone();
                std::thread::spawn(move || {
                    let Ok(machine) = local::machine_id() else {
                        return;
                    };
                    let Ok(home) = local::home() else { return };
                    let _ = LocalFiles { machine, home }.watch(d, path, done, move |update| {
                        let _ = sender.send(DocumentEvent::File(update));
                        ctx.request_repaint();
                    });
                });
            }
            Ok(Box::new(Document {
                file,
                device,
                line,
                reader: None,
                tx,
                rx,
                cancel,
                error: String::new(),
                texture: None,
                source: false,
            }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
enum DocumentEvent {
    File(Result<FileData>),
    Reader(Value),
}
struct Document {
    file: FileData,
    device: Device,
    line: usize,
    reader: Option<Reader>,
    tx: mpsc::Sender<DocumentEvent>,
    rx: mpsc::Receiver<DocumentEvent>,
    cancel: Arc<AtomicBool>,
    error: String,
    texture: Option<egui::TextureHandle>,
    source: bool,
}
impl Drop for Document {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl eframe::App for Document {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                DocumentEvent::File(result) => match result {
                    Ok(data) => {
                        self.file = data;
                        self.texture = None;
                        self.error.clear();
                    }
                    Err(e) => self.error = e.to_string(),
                },
                DocumentEvent::Reader(value) => match value["type"].as_str().unwrap_or("") {
                    "ready" => {
                        if let Some(reader) = &mut self.reader {
                            reader.ready();
                        }
                    }
                    "copy" => ctx.copy_text(value["text"].as_str().unwrap_or("").into()),
                    "link" => {
                        let href = value["href"].as_str().unwrap_or("");
                        if let Some(FileLink { path, line }) = local::file_link(
                            href,
                            std::path::Path::new(&self.file.path)
                                .parent()
                                .and_then(|p| p.to_str())
                                .unwrap_or("/"),
                            Some(&self.file.path),
                        ) {
                            if self.file.local {
                                if let (Ok(machine), Ok(home)) =
                                    (local::machine_id(), local::home())
                                {
                                    match (LocalFiles { machine, home }).read(&self.device, &path) {
                                        Ok(data) => {
                                            let _ = open(data, self.device.clone(), line);
                                        }
                                        Err(e) => self.error = e.to_string(),
                                    }
                                }
                            } else {
                                self.error = "请回到主窗口打开远程文件链接".into();
                            }
                        } else {
                            let _ = local::open_web(href);
                        }
                    }
                    _ => {}
                },
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(&self.file.name);
                ui.label(if self.file.local {
                    "本机直读"
                } else {
                    "远程快照"
                });
                if ui.button("另存为…").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name(&self.file.name)
                        .save_file()
                    {
                        if let Err(e) = std::fs::write(path, self.file.bytes.as_slice()) {
                            self.error = e.to_string();
                        }
                    }
                }
                ui.checkbox(&mut self.source, "源码");
            });
            if !self.error.is_empty() {
                ui.colored_label(egui::Color32::DARK_RED, &self.error);
            }
            ui.separator();
            let rect = ui.available_rect_before_wrap();
            if let Some(text) = local::preview_text(&self.file.bytes) {
                if self.reader.is_none() {
                    let tx = self.tx.clone();
                    let c = ctx.clone();
                    match Reader::new(frame, move |v| {
                        let _ = tx.send(DocumentEvent::Reader(v));
                        c.request_repaint();
                    }) {
                        Ok(r) => self.reader = Some(r),
                        Err(e) => self.error = e.to_string(),
                    }
                }
                let ext = std::path::Path::new(&self.file.name)
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let kind = if self.source {
                    "text"
                } else {
                    match ext.as_str() {
                        "html" | "htm" => "html",
                        "md" | "markdown" => "markdown",
                        _ => "text",
                    }
                };
                let text = if kind == "html" {
                    String::from_utf8_lossy(&self.file.bytes).into_owned()
                } else {
                    text
                };
                if let Some(reader) = &mut self.reader {
                    let _ = reader.show(
                        rect,
                        &json!({"kind":kind,"text":text,"path":self.file.path,"line":self.line}),
                        ctx.pixels_per_point(),
                    );
                }
            } else {
                if let Some(reader) = &self.reader {
                    reader.hide();
                }
                if self.texture.is_none() {
                    if let Ok(image) = image::load_from_memory(&self.file.bytes) {
                        let image = image.into_rgba8();
                        self.texture = Some(ctx.load_texture(
                            "image",
                            egui::ColorImage::from_rgba_unmultiplied(
                                [image.width() as usize, image.height() as usize],
                                &image,
                            ),
                            Default::default(),
                        ));
                    }
                }
                if let Some(texture) = &self.texture {
                    ui.add(
                        egui::Image::new(texture)
                            .max_size(rect.size())
                            .fit_to_original_size(1.),
                    );
                } else {
                    ui.label("请保存文件后使用系统应用打开。");
                }
            }
        });
    }
}
