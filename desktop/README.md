# Relay for Mac

[English](README.en.md)

使用 macOS WebKit 加载现有 Relay 网页，界面和操作方式与浏览器一致。Rust 核心只为文件预览增加本机读取和局域网直传；会话、审批、附件、分享和账号功能继续使用网页。

![现有网页界面与本机文件预览，使用测试数据](screenshots/web-preview.png)

## 安装与登录

[下载安装包](https://relay.chaojibot.com/downloads/mac)。网页登录页、侧栏以及[安装文档](https://relay.chaojibot.com/docs/)也提供相同入口，无需登录即可下载。

打开 `Relay-0.3.2-universal.dmg`，将 Relay 拖到 Applications。支持 Apple Silicon、Intel 和 macOS 13+。预览版使用本地签名，尚未经过 Apple 公证；首次被拦截时，在“系统设置 → 隐私与安全性”选择“仍要打开”。

使用原有 Relay 邮箱和密码登录，登录状态保存在系统 WebKit 存储中。旧客户端中保存的有效网页登录会话会尝试迁移；只保存过 SK 的用户需要网页登录，SK 不会被转换成权限更高的网页登录会话。在登录页填写「服务地址」并点击「连接」，或通过菜单栏「Relay → 服务地址…」（⌘,）和托盘菜单设置自建服务地址，保存后立即切换并持久保存。初次启动优先读取已有客户端设置，其次为 CLI 配置，默认 `https://relay.chaojibot.com`。`open -a Relay --args --server https://relay.example.com` 仍可临时指定地址。切换时关闭旧服务的文件窗口、释放本机预览，不迁移账号或登录凭据；各服务分别登录，设备守护进程的服务地址不受影响。

## 文件如何获取

点击消息中的文件链接，自动按以下顺序读取，无需选择传输模式：

| 来源 | 路径 | 变化检测 |
| --- | --- | --- |
| 当前 Mac | Rust 直接读取本机文件，不上传服务器或 OSS | 文件系统事件，辅以元数据检查 |
| 同一局域网的设备 | 自动识别同一 IPv4 子网，通过固定证书的 HTTPS 直传 | 每 2 秒检查文件元数据，仅变化后传输内容 |
| 其他设备，或直连不可用 | 原有云端任务、OSS 缓存和预签名下载 | 原有设备监听及回退检查 |

预览信息栏显示“本机直读”或“局域网直传”。直传断开后保留已显示内容，并自动尝试原有云端读取。大小上限仍为 16 MiB；下载保留完整文件，文本预览沿用网页的长度限制。本机文件不存在或权限不足会直接显示错误。

本机识别使用服务端设备记录与本机 `IOPlatformUUID + uid` 的身份摘要比对，不按名称或目录猜测。本机预览无需升级守护进程。局域网直传需服务端支持，以及来源设备的 **Relay CLI 0.7.3+**；升级后在设备任务结束时运行 `relayctl daemon restart`。现有注册身份不变。首次连接时请允许 macOS 的本地网络访问，并允许来源设备的防火墙接受 Relay 连接。IPv6-only 或跨子网网络目前使用云端回退。

直传端口自动分配，地址和证书通过已登录的服务端设备记录获取。客户端只探测同子网的私有地址，不广播扫描其他主机；传输固定该设备证书。服务端签发 5 分钟、绑定设备和文件路径的访问凭证；文件内容不经过服务端。TLS 服务拒绝浏览器跨域请求，文件访问仍受来源设备系统用户权限限制。

本机及局域网文件仅保留在客户端内存中，不进入网页的持久缓存；关闭最后一个预览窗口即释放读取句柄。全屏预览、独立窗口、原文件下载和内容变化更新继续可用。用户主动点击分享时，才通过原有云端导出流程创建可分享的文件副本。原有附件 ID 使用原有 OSS 路径。

网页 HTML 预览仍允许内联脚本，禁止外部脚本、网络请求及 `eval`；其 iframe 无法调用本机桥接。浏览器权限和 WebKit 能力继续决定语音、通知等网页功能的可用性，本客户端不另外实现系统语音或系统推送服务。

## 构建与验证

需要 macOS 13+、Rust 1.87+、Xcode Command Line Tools、Go，以及 Python。普通测试不会连接真实账号或发送任务：

```bash
cd desktop
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --bin relay-core
python3 tests/bridge.py
python3 tests/lan.py
python3 macos/package.py --debug --no-dmg
python3 tests/native.py ../dist/desktop/0.3.2/Relay.app
```

`tests/native.py` 启动本地 HTTP 测试站点，加载仓库中的现有网页，在实际签名应用内验证本机文件预览，并断言没有云端文件任务。`tests/lan.py` 验证真实 Go TLS 服务与 Rust 客户端之间的证书固定、授权和文件更新，需本机存在私有 IPv4 网卡。

浏览器桥接交互测试：

```bash
python3 -m pip install playwright
python3 -m playwright install chromium
python3 tests/accelerator_browser.py
```

构建通用安装包：

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
python3 macos/package.py --universal
```

产物位于 `dist/desktop/<version>/`，包含 `.app`、DMG 和 SHA-256 校验和。`--install --replace-installed` 升级 `~/Applications/Relay.app`，保留 `Relay.previous.app`。打包与安装不会修改服务端或重启设备守护进程。

通用发布构建同时将 DMG、校验清单和当前版本清单准备到 `dist/downloads/desktop/`。自建服务端将该目录复制到 `relay.downloads` 配置目录下的 `desktop/`，`/downloads/mac` 会转向当前版本；版本目录不可覆盖，后续版本只更新 `current.json`。已有安装包可运行 `python3 macos/stage_downloads.py ../dist/desktop/0.3.2` 准备下载目录。

## 结构

- `native/Sources/`：AppKit 窗口、WebKit、文件选择/保存面板和 Cookie 同步。
- `web/accelerator.js`：在已配置源的顶层会话页和文件页接入文件加速，不修改普通浏览器界面。
- `src/core.rs`：应用私有 Rust 子进程，处理身份校验、文件读取和监听。
- `src/direct.rs`：同子网检测、证书固定、短期授权和直传。
- `internal/relay/direct_files.go`：Go 守护进程的 TLS 文件端点。
- `server/.../DirectFiles.java`：校验设备归属并签发路径凭证，无数据库迁移。

原生桥只允许文件相关操作，校验配置的源、页面路径及顶层 frame。退出客户端只结束自身 Rust 子进程，不影响现有 Relay 守护进程。
