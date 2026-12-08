use crate::model::*;
use anyhow::{anyhow, bail, Context, Result};
use reqwest::{header, Client, Method, Response};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use url::Url;
use zeroize::Zeroize;

#[derive(Clone, Serialize, Deserialize)]
pub enum Credential {
    Sk(String),
    Session(String),
}
impl Drop for Credential {
    fn drop(&mut self) {
        match self {
            Self::Sk(s) | Self::Session(s) => s.zeroize(),
        }
    }
}

#[derive(Clone)]
pub struct Api {
    pub server: String,
    credential: Credential,
    client: Client,
    transfer: Client,
    cache: Option<crate::cache::Cache>,
}
pub fn normalize_server(value: &str) -> Result<String> {
    let u = Url::parse(value.trim()).context("请输入完整的服务端 HTTPS 地址")?;
    let local = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || u.path() != "/"
        || (u.scheme() != "https" && !(u.scheme() == "http" && local))
    {
        bail!("请输入不带路径的 HTTPS 服务地址；本机开发可使用 http://127.0.0.1:端口")
    }
    Ok(u.as_str().trim_end_matches('/').to_string())
}
fn client(timeout: u64) -> Result<Client> {
    Ok(Client::builder()
        .timeout(Duration::from_secs(timeout))
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Relay-Mac/", env!("CARGO_PKG_VERSION")))
        .build()?)
}
pub async fn bounded_bytes(mut r: Response, limit: usize) -> Result<Vec<u8>> {
    if r.content_length().unwrap_or(0) > limit as u64 {
        bail!("响应超过大小限制")
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = r
        .chunk()
        .await
        .map_err(|_| anyhow!("读取响应失败，请重试"))?
    {
        if bytes.len() + chunk.len() > limit {
            bail!("响应超过大小限制")
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
impl Api {
    pub fn new(server: &str, credential: Credential) -> Result<Self> {
        let mut scope = match &credential {
            Credential::Sk(s) | Credential::Session(s) => {
                format!("{}:{s}", normalize_server(server)?)
            }
        };
        let cache = crate::cache::Cache::new(&scope);
        scope.zeroize();
        Ok(Self {
            cache,
            server: normalize_server(server)?,
            credential,
            client: client(20)?,
            transfer: client(60)?,
        })
    }
    fn request(&self, method: Method, path: &str) -> Result<reqwest::RequestBuilder> {
        if !path.starts_with("/api/") || path.contains('#') {
            bail!("接口路径无效")
        }
        let mut r = self
            .client
            .request(method, format!("{}{path}", self.server))
            .header("X-Relay-Request", "1");
        r = match &self.credential {
            Credential::Sk(s) => r.bearer_auth(s),
            Credential::Session(s) => r.header(header::COOKIE, format!("relay_session={s}")),
        };
        Ok(r)
    }
    pub async fn json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T> {
        let mut request = self.request(method, path)?;
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request
            .send()
            .await
            .map_err(|_| anyhow!("无法连接服务端，请检查网络"))?;
        let status = response.status();
        let bytes = bounded_bytes(response, 16 * 1024 * 1024).await?;
        if !status.is_success() {
            let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
            bail!(
                "{}",
                body["error"]
                    .as_str()
                    .or(body["message"].as_str())
                    .unwrap_or(if status.as_u16() == 401 {
                        "登录已失效，请重新登录"
                    } else {
                        "请求失败，请稍后重试"
                    })
            );
        }
        serde_json::from_slice(&bytes).context("服务端返回格式无效")
    }
    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.json(Method::GET, path, None).await
    }
    pub async fn post<T: DeserializeOwned>(&self, path: &str, body: Value) -> Result<T> {
        self.json(Method::POST, path, Some(body)).await
    }
    pub async fn identity(&self) -> Result<Value> {
        let value: Value = self.get("/api/auth/session").await?;
        if value["authenticated"] != true {
            bail!("登录已失效，请重新登录")
        }
        Ok(value["user"].clone())
    }
    pub async fn login(
        server: &str,
        email: &str,
        password: &str,
    ) -> Result<(Self, Credential, Value)> {
        Self::authenticate(server, "login", json!({"email":email,"password":password})).await
    }
    pub async fn authenticate(
        server: &str,
        action: &str,
        body: Value,
    ) -> Result<(Self, Credential, Value)> {
        if !matches!(action, "login" | "register") {
            bail!("登录操作无效")
        }
        let server = normalize_server(server)?;
        let response = client(20)?
            .post(format!("{server}/api/auth/{action}"))
            .header("X-Relay-Request", "1")
            .json(&body)
            .send()
            .await
            .map_err(|_| anyhow!("无法连接服务端"))?;
        let status = response.status();
        let cookie = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|s| s.to_str().ok())
            .find_map(|s| {
                s.split(';')
                    .next()?
                    .strip_prefix("relay_session=")
                    .map(str::to_owned)
            });
        let bytes = bounded_bytes(response, 1024 * 1024).await?;
        let value: Value = serde_json::from_slice(&bytes).context("登录响应无效")?;
        if !status.is_success() {
            bail!("{}", value["error"].as_str().unwrap_or("邮箱或密码错误"))
        }
        let cookie = cookie
            .filter(|s| {
                s.len() == 43
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            })
            .context("登录会话无效")?;
        let credential = Credential::Session(cookie);
        Ok((
            Self::new(&server, credential.clone())?,
            credential,
            value["user"].clone(),
        ))
    }
    pub async fn public_auth(server: &str, action: &str, body: Value) -> Result<Value> {
        if !matches!(action, "email-code" | "reset-password") {
            bail!("账号操作无效")
        }
        let response = client(20)?
            .post(format!("{}/api/auth/{action}", normalize_server(server)?))
            .header("X-Relay-Request", "1")
            .json(&body)
            .send()
            .await
            .map_err(|_| anyhow!("账号服务连接失败"))?;
        let status = response.status();
        let value: Value = serde_json::from_slice(&bounded_bytes(response, 1024 * 1024).await?)?;
        if !status.is_success() {
            bail!("{}", value["error"].as_str().unwrap_or("请求失败"))
        }
        Ok(value)
    }
    pub async fn upload_bytes(
        &self,
        name: &str,
        mime: &str,
        bytes: Vec<u8>,
        image: bool,
    ) -> Result<Value> {
        use base64::Engine;
        use md5::{Digest, Md5};
        let kind = if image { "images" } else { "attachments" };
        let body = json!({"name":name,"mime":mime,"size":bytes.len(),"sha256":crate::local::sha256(&bytes),"md5":base64::engine::general_purpose::STANDARD.encode(Md5::digest(&bytes))});
        let ticket: Value = self.post(&format!("/api/{kind}/uploads"), body).await?;
        let url = Url::parse(ticket["url"].as_str().context("上传地址无效")?)?;
        if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
            bail!("上传地址必须使用 HTTPS")
        }
        let mut request = self.transfer.put(url);
        for (k, v) in ticket["headers"].as_object().context("上传请求头无效")? {
            request = request.header(k, v.as_str().context("上传请求头无效")?);
        }
        let result = request
            .body(bytes)
            .send()
            .await
            .map_err(|_| anyhow!("文件上传失败，请重试"))?;
        if !result.status().is_success() {
            bail!("文件存储拒绝上传")
        }
        self.post(
            &format!(
                "/api/{kind}/uploads/{}/complete",
                segment(ticket["uploadId"].as_str().context("上传标识无效")?)
            ),
            json!({}),
        )
        .await
    }
    pub async fn conversation(&self, id: &str, before: Option<&str>) -> Result<Conversation> {
        let mut path = format!("/api/agents/{}/messages", segment(id));
        if let Some(before) = before {
            path.push_str(&format!("?before={}", segment(before)));
        }
        self.get(&path).await
    }
    pub fn clear_cache(&self) {
        if let Some(cache) = &self.cache {
            cache.clear();
        }
    }
    pub async fn file_bytes(&self, id: &str) -> Result<(FileMetadata, Vec<u8>)> {
        if let Some(data) = self.cache.as_ref().and_then(|c| c.get(id)) {
            return Ok(data);
        }
        let grant: FileGrant = self
            .get(&format!("/api/file-preview/{}", segment(id)))
            .await?;
        let response = if grant.storage == "oss" {
            let u = Url::parse(&grant.url).context("文件地址无效")?;
            if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() {
                bail!("文件存储地址无效")
            }
            // This client never carries the Relay cookie or SK, even to a redirect.
            self.transfer
                .get(u)
                .send()
                .await
                .map_err(|_| anyhow!("文件存储连接失败"))?
        } else {
            self.request(Method::GET, &format!("/api/files/{}", segment(id)))?
                .send()
                .await
                .map_err(|_| anyhow!("读取文件失败"))?
        };
        if !response.status().is_success() {
            bail!("缓存文件暂不可用")
        }
        let bytes = bounded_bytes(response, crate::local::MAX_FILE).await?;
        if bytes.len() as u64 != grant.file.size
            || crate::local::sha256(&bytes) != grant.file.sha256
        {
            bail!("文件校验失败")
        }
        if let Some(cache) = &self.cache {
            cache.put(&grant.file, &bytes);
        }
        Ok((grant.file, bytes))
    }
}
pub fn segment(s: &str) -> String {
    const ESCAPE: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'_')
        .remove(b'-')
        .remove(b'.')
        .remove(b'~');
    percent_encoding::utf8_percent_encode(s, ESCAPE).to_string()
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub device: String,
    pub query: String,
    pub favorites: bool,
    pub directory_device: String,
    pub cwd: String,
    pub through: Option<String>,
    pub selected: String,
}
impl Filter {
    pub fn path(&self) -> String {
        let mut p = url::form_urlencoded::Serializer::new(String::from("/api/state?"));
        p.append_pair("view", "web");
        if !self.device.is_empty() {
            p.append_pair("device", &self.device);
        }
        if !self.query.is_empty() {
            p.append_pair("q", &self.query);
        }
        if self.favorites {
            p.append_pair("organization", "favorites");
        } else if !self.cwd.is_empty() {
            p.append_pair("organization", "directory");
        }
        if !self.favorites && !self.cwd.is_empty() {
            p.append_pair("directory_device", &self.directory_device);
            p.append_pair("cwd", &self.cwd);
        }
        if let Some(v) = &self.through {
            p.append_pair("through", v);
        }
        if !self.selected.is_empty() {
            p.append_pair("selected", &self.selected);
        }
        p.finish()
    }
    pub fn more_path(&self, cursor: &str) -> String {
        self.path().replace("/api/state?", "/api/agents?") + "&before=" + &segment(cursor)
    }
}
