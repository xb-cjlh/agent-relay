//! Account-credential scoped, verified disk cache. Local reads never enter this cache.
use crate::{
    local::{self, MAX_FILE},
    model::FileMetadata,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const MAX_AGE: u64 = 30 * 24 * 60 * 60;
#[derive(Serialize, Deserialize)]
struct Entry {
    file: FileMetadata,
    created: u64,
}
#[derive(Clone)]
pub struct Cache {
    root: PathBuf,
}
impl Cache {
    pub fn new(scope: &str) -> Option<Self> {
        Some(Self {
            root: local::home()
                .ok()?
                .join("Library/Caches/com.chaojibot.relay")
                .join(local::sha256(scope.as_bytes())),
        })
    }
    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }
    fn paths(&self, id: &str) -> (PathBuf, PathBuf) {
        let key = local::sha256(id.as_bytes());
        (
            self.root.join(format!("{key}.json")),
            self.root.join(format!("{key}.data")),
        )
    }
    pub fn get(&self, id: &str) -> Option<(FileMetadata, Vec<u8>)> {
        let (meta, data) = self.paths(id);
        let entry: Entry = serde_json::from_slice(&fs::read(&meta).ok()?).ok()?;
        if entry.file.id != id || now().saturating_sub(entry.created) > MAX_AGE {
            return None;
        }
        if fs::metadata(&data).ok()?.len() > MAX_FILE as u64 {
            return None;
        }
        let bytes = fs::read(data).ok()?;
        if bytes.len() as u64 != entry.file.size || local::sha256(&bytes) != entry.file.sha256 {
            return None;
        }
        Some((entry.file, bytes))
    }
    pub fn put(&self, file: &FileMetadata, bytes: &[u8]) {
        if bytes.len() > MAX_FILE || local::sha256(bytes) != file.sha256 {
            return;
        }
        let _ = self.write(file, bytes);
    }
    fn write(&self, file: &FileMetadata, bytes: &[u8]) -> anyhow::Result<()> {
        fs::create_dir_all(&self.root)?;
        fs::set_permissions(&self.root, fs::Permissions::from_mode(0o700))?;
        let (meta, data) = self.paths(&file.id);
        atomic(&data, bytes)?;
        atomic(
            &meta,
            &serde_json::to_vec(&Entry {
                file: file.clone(),
                created: now(),
            })?,
        )?;
        self.prune();
        Ok(())
    }
    fn prune(&self) {
        let Ok(files) = fs::read_dir(&self.root) else {
            return;
        };
        let mut entries = files
            .filter_map(Result::ok)
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect::<Vec<_>>();
        entries.sort_by_key(|e| e.0);
        let mut size: u64 = entries
            .iter()
            .filter_map(|(_, p)| fs::metadata(p).ok())
            .map(|m| m.len())
            .sum();
        for (time, path) in entries {
            let age = SystemTime::now()
                .duration_since(time)
                .unwrap_or_default()
                .as_secs();
            if age > MAX_AGE || size > 500 * 1024 * 1024 {
                let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                let _ = fs::remove_file(path);
                size = size.saturating_sub(len);
            }
        }
    }
    pub fn clear(&self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let temp = path.with_extension(format!(
        "tmp-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    if let Err(e) = file
        .write_all(bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&temp, path))
    {
        let _ = fs::remove_file(temp);
        return Err(e.into());
    }
    Ok(())
}
