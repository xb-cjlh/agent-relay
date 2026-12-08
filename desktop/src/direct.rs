//! Local-subnet discovery using authenticated device advertisements. The TLS
//! certificate is pinned before a path-scoped grant is sent to a peer.
use crate::{
    api::{bounded_bytes, segment, Api},
    local::{sha256, FileData, MAX_FILE},
    model::Device,
};
use anyhow::{bail, Context, Result};
use reqwest::{Certificate, Client};
use serde_json::{json, Value};
use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn private(ip: Ipv4Addr) -> bool {
    ip.is_private() && !ip.is_loopback() && !ip.is_unspecified()
}
pub fn routes() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let mut result = Vec::new();
    unsafe {
        let mut first = std::ptr::null_mut();
        if libc::getifaddrs(&mut first) != 0 {
            return result;
        }
        let mut current = first;
        while !current.is_null() {
            let entry = &*current;
            if !entry.ifa_addr.is_null()
                && !entry.ifa_netmask.is_null()
                && (*entry.ifa_addr).sa_family as i32 == libc::AF_INET
                && entry.ifa_flags & libc::IFF_UP as u32 != 0
            {
                let addr = &*(entry.ifa_addr as *const libc::sockaddr_in);
                let mask = &*(entry.ifa_netmask as *const libc::sockaddr_in);
                let ip = Ipv4Addr::from(addr.sin_addr.s_addr.to_ne_bytes());
                let mask = Ipv4Addr::from(mask.sin_addr.s_addr.to_ne_bytes());
                if private(ip) {
                    result.push((ip, mask));
                }
            }
            current = entry.ifa_next;
        }
        libc::freeifaddrs(first);
    }
    result
}
pub fn nearby(ip: Ipv4Addr, routes: &[(Ipv4Addr, Ipv4Addr)]) -> bool {
    private(ip)
        && routes.iter().any(|(local, mask)| {
            let mask = u32::from(*mask);
            mask != 0 && u32::from(ip) & mask == u32::from(*local) & mask
        })
}
pub struct Peer {
    api: Api,
    client: Client,
    base: String,
    device: String,
    path: String,
    ticket: String,
    expires: u64,
}
impl Peer {
    pub async fn discover(api: Api, device: &Device, path: &str) -> Option<Self> {
        let caps = &device.capabilities["direct_files"];
        if caps["version"] != 1 {
            return None;
        }
        let certificate = caps["certificate"].as_str()?;
        if certificate.len() > 16384 {
            return None;
        }
        let port = u16::try_from(caps["port"].as_u64()?).ok()?;
        if port == 0 {
            return None;
        }
        let routes = routes();
        let mut probes = tokio::task::JoinSet::new();
        for address in caps["addresses"].as_array()?.iter().take(12) {
            let Some(ip) = address.as_str().and_then(|s| s.parse::<Ipv4Addr>().ok()) else {
                continue;
            };
            if !nearby(ip, &routes) {
                continue;
            }
            let client = Client::builder()
                .no_proxy()
                .tls_built_in_root_certs(false)
                .add_root_certificate(Certificate::from_pem(certificate.as_bytes()).ok()?)
                .resolve("relay-direct.local", SocketAddr::new(ip.into(), port))
                .connect_timeout(Duration::from_millis(500))
                .timeout(Duration::from_secs(5))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .ok()?;
            let expected = device.id.clone();
            let base = format!("https://relay-direct.local:{port}");
            probes.spawn(async move {
                let response = client
                    .get(format!("{base}/v1/hello"))
                    .timeout(Duration::from_millis(900))
                    .send()
                    .await
                    .ok()?;
                let bytes = bounded_bytes(response, 4096).await.ok()?;
                let hello: Value = serde_json::from_slice(&bytes).ok()?;
                if hello["device"] != expected || hello["version"] != 1 {
                    return None;
                }
                Some((client, base))
            });
        }
        while let Some(result) = probes.join_next().await {
            if let Ok(Some((client, base))) = result {
                probes.abort_all();
                return Some(Self {
                    api,
                    client,
                    base,
                    device: device.id.clone(),
                    path: path.into(),
                    ticket: String::new(),
                    expires: 0,
                });
            }
        }
        None
    }
    async fn authorize(&mut self) -> Result<()> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        if self.expires > now + 15 {
            return Ok(());
        }
        let grant: Value = self
            .api
            .post(
                &format!("/api/devices/{}/direct-file", segment(&self.device)),
                json!({"path":self.path}),
            )
            .await?;
        self.ticket = grant["ticket"].as_str().context("局域网凭证无效")?.into();
        self.expires = grant["expires_at"]
            .as_u64()
            .context("局域网凭证有效期无效")?;
        Ok(())
    }
    pub async fn stat(&mut self) -> Result<String> {
        self.authorize().await?;
        let response = self
            .client
            .get(format!("{}/v1/stat", self.base))
            .bearer_auth(&self.ticket)
            .send()
            .await?;
        if !response.status().is_success() {
            bail!("局域网设备暂不可用")
        }
        let bytes = bounded_bytes(response, 4096).await?;
        let value: Value = serde_json::from_slice(&bytes)?;
        Ok(value["stamp"].as_str().context("文件状态无效")?.into())
    }
    pub async fn read(&mut self) -> Result<(FileData, String)> {
        self.authorize().await?;
        let response = self
            .client
            .get(format!("{}/v1/file", self.base))
            .bearer_auth(&self.ticket)
            .send()
            .await?;
        if !response.status().is_success() {
            bail!("局域网文件读取失败")
        }
        let headers = response.headers();
        let expected = headers
            .get("X-Relay-SHA256")
            .and_then(|h| h.to_str().ok())
            .context("缺少文件校验值")?
            .to_owned();
        let stamp = headers
            .get("X-Relay-Stamp")
            .and_then(|h| h.to_str().ok())
            .context("缺少文件状态")?
            .to_owned();
        let name = headers
            .get("X-Relay-Name")
            .and_then(|h| h.to_str().ok())
            .context("缺少文件名")?
            .to_owned();
        let name = percent_encoding::percent_decode_str(&name)
            .decode_utf8()?
            .into_owned();
        let bytes = bounded_bytes(response, MAX_FILE).await?;
        if sha256(&bytes) != expected {
            bail!("局域网文件校验失败")
        }
        Ok((
            FileData {
                name,
                path: self.path.clone(),
                bytes: Arc::new(bytes),
                sha256: expected,
                local: false,
            },
            stamp,
        ))
    }
    pub async fn watch(
        mut self,
        mut stamp: String,
        cancel: Arc<AtomicBool>,
        mut update: impl FnMut(Result<FileData>),
    ) {
        let mut failures = 0;
        while !cancel.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            match self.stat().await {
                Ok(next) if next != stamp => match self.read().await {
                    Ok((file, next)) => {
                        stamp = next;
                        failures = 0;
                        update(Ok(file));
                    }
                    Err(e) => {
                        failures += 1;
                        if failures >= 3 {
                            update(Err(e));
                            return;
                        }
                    }
                },
                Ok(_) => failures = 0,
                Err(e) => {
                    failures += 1;
                    if failures >= 3 {
                        update(Err(e));
                        return;
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovery_requires_private_matching_subnet() {
        let routes = vec![(
            Ipv4Addr::new(192, 168, 1, 10),
            Ipv4Addr::new(255, 255, 255, 0),
        )];
        assert!(nearby(Ipv4Addr::new(192, 168, 1, 20), &routes));
        for ip in [
            Ipv4Addr::new(192, 168, 2, 20),
            Ipv4Addr::new(127, 0, 0, 1),
            Ipv4Addr::new(169, 254, 169, 254),
            Ipv4Addr::new(8, 8, 8, 8),
        ] {
            assert!(!nearby(ip, &routes));
        }
    }
}
