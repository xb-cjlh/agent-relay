use crate::{
    api::{normalize_server, Credential},
    model::{Device, Preferences},
};
use anyhow::{anyhow, bail, Context, Result};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use sha2::{Digest, Sha256};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::{
    fs::{self, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

pub const MAX_FILE: usize = 16 * 1024 * 1024;
const KEYCHAIN_SERVICE: &str = "com.chaojibot.relay.mac";
pub fn sha256(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn identity_hash(hardware: &str, uid: u32) -> String {
    sha256(format!("relay-machine-v1:{hardware}:{uid}:physical").as_bytes())
}
pub fn machine_id() -> Result<String> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("/usr/sbin/ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()?;
        let text = String::from_utf8(output.stdout)?;
        let line = text
            .lines()
            .find(|l| l.contains("\"IOPlatformUUID\""))
            .context("无法读取本机标识")?;
        let raw = line
            .split('=')
            .nth(1)
            .context("本机标识格式无效")?
            .trim()
            .trim_matches('"');
        if raw.is_empty() {
            bail!("本机标识为空")
        }
        // Same hardware + OS user identity as the Go daemon. Never use a device name.
        Ok(identity_hash(raw, unsafe { libc::getuid() }))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(identity_hash(
            fs::read_to_string("/etc/machine-id")?.trim(),
            unsafe { libc::getuid() },
        ))
    }
}
pub fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .context("无法读取用户主目录")
}
pub fn is_local(device: &Device, machine: Option<&str>) -> bool {
    machine
        .filter(|s| s.len() == 64)
        .is_some_and(|m| device.machine_id.as_deref() == Some(m))
}

#[derive(Clone)]
pub struct LocalFiles {
    pub machine: String,
    pub home: PathBuf,
}
#[derive(Clone, Debug)]
pub struct FileData {
    pub name: String,
    pub path: String,
    pub bytes: Arc<Vec<u8>>,
    pub sha256: String,
    pub local: bool,
}
impl LocalFiles {
    pub fn path(&self, device: &Device, value: &str) -> Result<PathBuf> {
        if !is_local(device, Some(&self.machine)) {
            bail!("此文件属于远程设备")
        }
        if value.is_empty() || value.as_bytes().contains(&0) {
            bail!("文件路径无效")
        }
        let p = if value == "~" {
            self.home.clone()
        } else if let Some(s) = value.strip_prefix("~/") {
            self.home.join(s)
        } else if Path::new(value).is_absolute() {
            PathBuf::from(value)
        } else {
            self.home.join(value)
        };
        Ok(p)
    }
    pub fn read(&self, device: &Device, value: &str) -> Result<FileData> {
        let path = self.path(device, value)?;
        // O_NONBLOCK makes FIFOs fail validation instead of hanging the read thread.
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&path)
            .map_err(|e| anyhow!("无法读取本机文件：{e}"))?;
        let before = file.metadata()?;
        if !before.is_file() {
            bail!("只能预览普通文件")
        }
        if before.len() > MAX_FILE as u64 {
            bail!("文件超过 16 MiB 限制")
        }
        let mut bytes = Vec::new();
        (&mut file)
            .take(MAX_FILE as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_FILE {
            bail!("文件超过 16 MiB 限制")
        }
        if stamp(&before) != stamp(&file.metadata()?) {
            bail!("文件正在写入，稍后自动重试")
        }
        Ok(FileData {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path: value.into(),
            sha256: sha256(&bytes),
            bytes: Arc::new(bytes),
            local: true,
        })
    }
    pub fn watch(
        &self,
        device: Device,
        value: String,
        cancel: Arc<AtomicBool>,
        mut update: impl FnMut(Result<FileData>),
    ) -> Result<()> {
        let original = self.path(&device, &value)?;
        let (tx, rx) = mpsc::channel();
        let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |event| {
            let _ = tx.send(event);
        })?;
        let mut watched: Vec<PathBuf> = Vec::new();
        let mut previous = None;
        let mut previous_hash = String::new();
        let mut previous_error = String::new();
        let mut dirty = true;
        let mut due = Instant::now();
        let mut last_stat = Instant::now() - Duration::from_secs(3);
        while !cancel.load(Ordering::Relaxed) {
            // Keep both link parent and target parent watched across atomic replacements.
            let mut parents = vec![original.parent().unwrap_or(Path::new("/")).to_path_buf()];
            if let Ok(target) = original.canonicalize() {
                if let Some(parent) = target.parent() {
                    parents.push(parent.to_path_buf());
                }
            }
            parents.sort();
            parents.dedup();
            if parents != watched {
                for p in &watched {
                    let _ = watcher.unwatch(p);
                }
                for p in &parents {
                    let _ = watcher.watch(p, RecursiveMode::NonRecursive);
                }
                watched = parents;
            }
            if last_stat.elapsed() >= Duration::from_secs(2) {
                let current = fs::metadata(&original).ok().map(|m| stamp(&m));
                if current != previous {
                    dirty = true;
                    due = Instant::now();
                }
                last_stat = Instant::now();
            }
            if dirty && Instant::now() >= due {
                let before_read = fs::metadata(&original).ok().map(|m| stamp(&m));
                match self.read(&device, &value) {
                    Ok(data) => {
                        previous = before_read;
                        if previous_hash != data.sha256 || !previous_error.is_empty() {
                            previous_hash = data.sha256.clone();
                            update(Ok(data));
                        }
                        previous_error.clear();
                        dirty = false;
                    }
                    Err(e) => {
                        let message = e.to_string();
                        if previous_error != message {
                            update(Err(e));
                            previous_error = message;
                        }
                        due = Instant::now() + Duration::from_secs(1);
                    }
                }
            }
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(Ok(event)) => {
                    let target = original.canonicalize().ok();
                    if event.paths.iter().any(|p| {
                        p == &original || Some(p) == target.as_ref() || watched.contains(p)
                    }) {
                        if !dirty {
                            due = Instant::now() + Duration::from_millis(180);
                        }
                        dirty = true;
                    }
                }
                Ok(Err(_)) => {
                    dirty = true;
                    due = Instant::now() + Duration::from_millis(180);
                }
                _ => {}
            }
        }
        Ok(())
    }
}
fn stamp(m: &fs::Metadata) -> (u64, u64, u64, i64, i64, i64, i64) {
    (
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileLink {
    pub path: String,
    pub line: usize,
}
pub fn file_link(href: &str, base: &str, current: Option<&str>) -> Option<FileLink> {
    if href.chars().any(char::is_control) {
        return None;
    }
    let (source, fragment) = href.split_once('#').unwrap_or((href, ""));
    let source = if source.is_empty() { current? } else { source };
    let raw = if source.starts_with("file:") {
        UrlPath::parse(source)?
    } else {
        if source.starts_with("//")
            || source.split('/').next()?.contains(':')
                && !source.starts_with('/')
                && !source.starts_with("~/")
                && source
                    .rsplit_once(':')
                    .is_none_or(|(_, suffix)| suffix.parse::<usize>().is_err())
        {
            return None;
        }
        source.split('?').next()?.to_string()
    };
    let mut value = percent_encoding::percent_decode_str(&raw)
        .decode_utf8()
        .ok()?
        .into_owned();
    if value.contains('\\') || value.chars().any(char::is_control) || value.starts_with("//") {
        return None;
    }
    let fragment_line = fragment
        .strip_prefix('L')
        .unwrap_or(fragment)
        .split(['-', 'C'])
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut line = 0;
    if let Some((path, suffix)) = value.rsplit_once(':') {
        if let Ok(number) = suffix.parse::<usize>() {
            let (path, number) = path
                .rsplit_once(':')
                .and_then(|(p, l)| l.parse::<usize>().ok().map(|n| (p, n)))
                .unwrap_or((path, number));
            line = number;
            value = path.to_string();
        }
    }
    if fragment_line > 0 {
        line = fragment_line;
    }
    if !value.starts_with('/') && !value.starts_with("~/") {
        if base.is_empty() {
            return None;
        }
        value = format!("{}/{value}", base.trim_end_matches('/'));
    }
    Some(FileLink { path: value, line })
}
struct UrlPath;
impl UrlPath {
    fn parse(source: &str) -> Option<String> {
        let u = url::Url::parse(source).ok()?;
        if u.scheme() != "file" || u.host_str().is_some_and(|h| h != "localhost") {
            return None;
        }
        Some(u.path().to_string())
    }
}
pub fn preview_text(bytes: &[u8]) -> Option<String> {
    let raw = &bytes[..bytes.len().min(256 * 1024)];
    let text = if raw.starts_with(&[0xff, 0xfe]) || raw.starts_with(&[0xfe, 0xff]) {
        let le = raw[0] == 0xff;
        let words = raw[2..]
            .chunks_exact(2)
            .map(|b| {
                if le {
                    u16::from_le_bytes([b[0], b[1]])
                } else {
                    u16::from_be_bytes([b[0], b[1]])
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&words).ok()?
    } else {
        match std::str::from_utf8(raw) {
            Ok(s) => s.into(),
            Err(e) if bytes.len() > raw.len() && e.error_len().is_none() => {
                std::str::from_utf8(&raw[..e.valid_up_to()]).ok()?.into()
            }
            Err(_) => return None,
        }
    };
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return None;
    }
    Some(text.lines().take(5000).collect::<Vec<_>>().join("\n"))
}

fn settings_dir() -> Result<PathBuf> {
    Ok(home()?.join("Library/Application Support/Relay"))
}
pub fn read_preferences() -> Preferences {
    settings_dir()
        .ok()
        .and_then(|p| fs::read(p.join("preferences.json")).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Preferences {
            server: "https://relay.chaojibot.com".into(),
            selected: String::new(),
        })
}
pub fn save_preferences(p: &Preferences) -> Result<()> {
    let dir = settings_dir()?;
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    let tmp = dir.join("preferences.tmp");
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    std::io::Write::write_all(&mut f, &serde_json::to_vec_pretty(p)?)?;
    f.sync_all()?;
    fs::rename(tmp, dir.join("preferences.json"))?;
    Ok(())
}
pub fn import_cli() -> Result<(String, Credential)> {
    let path = match std::env::var_os("AM_CONFIG_DIR") {
        Some(p) => PathBuf::from(p),
        None => home()?.join(".config/agent-manager"),
    }
    .join("config.json");
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(path).context("未找到本机 Relay CLI 配置")?)?;
    let server = normalize_server(value["server"].as_str().context("CLI 未配置服务端")?)?;
    let token = value["token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("CLI 未配置 SK")?;
    Ok((server, Credential::Sk(token.into())))
}
pub fn save_credential(server: &str, c: &Credential) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        security_framework::passwords::set_generic_password(
            KEYCHAIN_SERVICE,
            server,
            &serde_json::to_vec(c)?,
        )
        .context("无法保存到 macOS 钥匙串")?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (server, c);
        bail!("仅 macOS 支持钥匙串保存")
    }
}
pub fn load_credential(server: &str) -> Option<Credential> {
    #[cfg(target_os = "macos")]
    {
        security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, server)
            .ok()
            .and_then(|mut b| {
                let c = serde_json::from_slice(&b).ok();
                use zeroize::Zeroize;
                b.zeroize();
                c
            })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = server;
        None
    }
}
pub fn delete_credential(server: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = security_framework::passwords::delete_generic_password(KEYCHAIN_SERVICE, server);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = server;
    }
}

/// Open only explicit HTTP(S) links; markdown can never launch a shell or file URL.
pub fn open_web(href: &str) -> Result<()> {
    let u = url::Url::parse(href)?;
    if !matches!(u.scheme(), "https" | "http") || u.host_str().is_none() {
        bail!("只允许打开网页链接")
    }
    std::process::Command::new("/usr/bin/open")
        .arg(u.as_str())
        .spawn()?;
    Ok(())
}
pub fn reveal(path: &str) -> Result<()> {
    std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .spawn()?;
    Ok(())
}
