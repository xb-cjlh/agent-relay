use crate::{
    api::{segment, Api},
    local::{FileData, LocalFiles},
    model::{Device, FileMetadata, Job},
};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

/// The local branch never receives an API client. It cannot create server jobs or uploads.
pub fn watch_local(
    files: LocalFiles,
    device: Device,
    path: String,
    cancel: Arc<AtomicBool>,
    notify: impl FnMut(Result<FileData>),
) -> Result<()> {
    files.watch(device, path, cancel, notify)
}
async fn download(api: &Api, id: &str, path: &str) -> Result<FileData> {
    let (meta, bytes) = api.file_bytes(id).await?;
    Ok(FileData {
        name: meta.name,
        path: path.into(),
        sha256: meta.sha256,
        bytes: Arc::new(bytes),
        local: false,
    })
}
async fn refresh(
    api: &Api,
    device: &str,
    path: &str,
    previous: Option<&str>,
    cancel: &AtomicBool,
) -> Result<String> {
    let mut body = json!({"kind":"file_read","device":device,"path":path});
    if let Some(id) = previous {
        body["cached_artifact"] = id.into();
    }
    let mut job: Job = api.post("/api/jobs", body).await?;
    let deadline = Instant::now() + Duration::from_secs(60);
    while !job.terminal() {
        if cancel.load(Ordering::Relaxed) || Instant::now() > deadline {
            let _: Result<Value> = api
                .post(&format!("/api/jobs/{}/cancel", segment(&job.id)), json!({}))
                .await;
            bail!("取回已取消或超时")
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
        job = api.get(&format!("/api/jobs/{}", segment(&job.id))).await?;
    }
    job.artifact_id
        .filter(|_| job.status == "succeeded")
        .ok_or_else(|| anyhow!(job.error.unwrap_or("无法取回远程文件".into())))
}
pub async fn export_file(api: &Api, device: &str, path: &str) -> Result<String> {
    refresh(api, device, path, None, &AtomicBool::new(false)).await
}
pub async fn watch_remote(
    api: Api,
    device: Device,
    path: String,
    cancel: Arc<AtomicBool>,
    mut notify: impl FnMut(Result<FileData>),
) {
    let mut last_id = None;
    let mut last_hash = String::new();
    if let Ok(value) = api
        .get::<Value>(&format!(
            "/api/files/cache?device={}&path={}",
            segment(&device.id),
            segment(&path)
        ))
        .await
    {
        if let Ok(meta) = serde_json::from_value::<FileMetadata>(value["file"].clone()) {
            if let Ok(data) = download(&api, &meta.id, &path).await {
                last_id = Some(meta.id);
                last_hash = data.sha256.clone();
                notify(Ok(data));
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    if device.online {
        match refresh(&api, &device.id, &path, last_id.as_deref(), &cancel).await {
            Ok(id) if last_id.as_deref() == Some(&id) => {}
            Ok(id) => match download(&api, &id, &path).await {
                Ok(data) => {
                    last_id = Some(id);
                    last_hash = data.sha256.clone();
                    notify(Ok(data));
                }
                Err(e) => notify(Err(e)),
            },
            Err(e) => notify(Err(e)),
        }
    } else if last_id.is_none() {
        notify(Err(anyhow!("设备离线，且没有缓存文件")));
    }
    let watch_id = format!(
        "fw_{}",
        &crate::local::sha256(format!("{}:{path}:{:?}", device.id, Instant::now()).as_bytes())
            [..32]
    );
    let supports = device.capabilities["file_watch"].as_bool().unwrap_or(false);
    let mut next = Instant::now();
    while !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if Instant::now() < next {
            continue;
        }
        if supports {
            next = Instant::now() + Duration::from_secs(2);
            match api
                .post::<Value>(
                    "/api/files/watch",
                    json!({"id":watch_id,"device":device.id,"path":path}),
                )
                .await
            {
                Ok(value) => {
                    if let Ok(meta) = serde_json::from_value::<FileMetadata>(value["file"].clone())
                    {
                        if last_id.as_deref() != Some(&meta.id) {
                            if meta.sha256 != last_hash {
                                match download(&api, &meta.id, &path).await {
                                    Ok(data) => {
                                        last_hash = data.sha256.clone();
                                        notify(Ok(data));
                                        last_id = Some(meta.id.clone());
                                    }
                                    Err(e) => notify(Err(e)),
                                }
                            }
                            if meta.sha256 == last_hash {
                                last_id = Some(meta.id);
                            }
                        }
                    }
                }
                Err(e) => {
                    notify(Err(e));
                    next = Instant::now() + Duration::from_secs(10);
                }
            }
        } else {
            next = Instant::now() + Duration::from_secs(15);
            match refresh(&api, &device.id, &path, last_id.as_deref(), &cancel).await {
                Ok(id) => {
                    if last_id.as_deref() != Some(&id) {
                        match download(&api, &id, &path).await {
                            Ok(data) => {
                                last_hash = data.sha256.clone();
                                notify(Ok(data));
                                last_id = Some(id);
                            }
                            Err(e) => notify(Err(e)),
                        }
                    }
                }
                Err(e) => notify(Err(e)),
            }
        }
    }
    if supports {
        let _: Result<Value> = api
            .post(
                "/api/files/watch",
                json!({"id":watch_id,"device":device.id,"path":path,"stop":true}),
            )
            .await;
    }
}
