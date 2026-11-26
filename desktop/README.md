# Relay for Mac

[English](README.en.md)

Rust 编写的 macOS 客户端，连接现有 Relay 服务端。导航、账号、输入、文件访问与后台同步由原生程序控制；消息和文档使用系统 WebKit 渲染，不加载托管版网页，也不启动本机 HTTP 服务。

![原生客户端，使用演示数据](screenshots/mac.png)

## 安装和登录

打开 `Relay-0.1.0-universal.dmg`，将 Relay 拖到 Applications。支持 Apple Silicon、Intel 和 macOS 11+。预览版使用本地签名，未通过 Apple 公证；首次被系统拦截时可在“系统设置 → 隐私与安全性”中选择“仍要打开”。

启动后，客户端依次尝试恢复钥匙串中的登录、读取本机 `~/.config/agent-manager/config.json` 的服务端和 SK。也可以在原生登录页面使用邮箱密码或 SK；注册、邮件验证码和重置密码均可直接操作。勾选“记住登录”时凭据只存入 macOS 钥匙串，不写入配置文件。

原有 Go 守护进程继续发现会话和执行任务。**不用重新注册设备，也不用重启守护进程。** 新设备的 CLI 和 skill 安装可从“设备”入口查看，完整步骤见[主项目文档](../README.md)。

## 功能

| 功能 | Mac 客户端 |
| --- | --- |
| 设备与会话 | 切换设备、搜索、按完整工作目录筛选、收藏、原生标题、手动重命名 |
| 实时对话 | 持续更新、加载更早消息和更多会话、保留各会话草稿、执行中追加指令、手动停止 |
| 新建会话 | Codex / Claude Code、最近目录、本机或远程目录浏览、可选名称 |
| 权限 | 默认完全访问、按需审批、设备默认；支持服务端现有 Codex 和 Claude 审批卡片 |
| 附件 | 任意文件选择和拖入、粘贴剪贴板图片、图片压缩、附件预览和下载 |
| 文档 | Markdown、表格、代码复制、公式、Mermaid 平移/缩放/适应/全屏、HTML 内联脚本 |
| 文件 | 消息内链接取回、右侧预览、全屏、独立窗口、另存原文件、本机 Finder 定位 |
| 分享 | 会话快照和文件分享、1 小时/1 天/7 天/30 天有效期、查看并撤销已有分享 |
| 账号 | 注册、登录、密码重置、SK 创建/列表/撤销，所有 SK 均为读写 |
| 语音 | 按住录音、松手识别，将文字放入原会话草稿，编辑后再发送 |
| 通知 | 通知中心、已读、历史分页；仅 Agent 主动调用时弹出系统通知 |

附件上限沿用服务端：每条最多 8 个，其中图片最多 4 张，普通文件每个最大 16 MiB、附件合计最大 32 MiB。图片发送前压缩到最长边不超过 2048 像素、约 1 MiB 以内，再使用 OSS 预签名 URL 直传。

语音使用 macOS 系统语音识别。首次使用需允许麦克风和语音识别权限；系统支持时优先在设备上识别，否则遵循系统识别服务。录音不上传 Relay。开发时直接运行二进制受系统权限策略影响，语音请使用完整 `.app` 测试。

在“通知”中启用系统通知后，关闭窗口会留在菜单栏继续同步，可从菜单栏重新打开或彻底退出。彻底退出应用或 Mac 休眠期间不实时投递；重新打开不会把历史未读内容批量弹出。托管版的 Web Push 可继续独立使用。不会根据任务完成自动发送通知。

## 本机文件与缓存

客户端用与 Go 守护进程相同的物理设备身份算法比对：

```text
SHA-256("relay-machine-v1:" + IOPlatformUUID + ":" + uid + ":physical")
```

只有服务端设备身份与本机匹配时，才直接读取本机路径；不根据设备名或工作目录猜测。此分支没有 API 客户端，不创建服务端文件任务、不传 OSS。保存和原子替换由文件系统事件触发刷新，辅以轻量元数据检查；关闭预览即停止监听。读取失败直接显示错误，不自动转为远程传输。

远程文件沿用服务端缓存、OSS 预签名下载与设备文件监听。校验大小和 SHA-256 后，保存到按服务端与登录凭据隔离的本地缓存，保留最多 30 天、每个缓存空间最多约 500 MiB；目录权限为 `0700`、文件为 `0600`，退出登录清理当前登录的缓存。远程文件变化仍会自动取回新版本。

本机正常预览只在内存中保存内容。用户主动创建本机文件分享时，才通过原有文件导出接口将副本上传 OSS。消息中已上传的附件按附件 ID 读取，不按同名路径推测本机文件。

预览最大 16 MiB；普通文本显示前 256 KiB / 5,000 行，另存保留完整原文件。HTML 可执行内联脚本，但隔离于原生桥接和账号状态；外部脚本、网络请求、表单提交与 `eval` 被限制。独立窗口中的本机文件继续监听，远程文件作为打开时的快照。

## 构建与验证

需要 macOS、Rust 1.87+ 和 Xcode Command Line Tools：

```bash
cd desktop
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run --locked
```

使用演示数据验证原生界面与 WebKit 文档，不连接服务端：

```bash
RELAY_VERIFY_READER=1 cargo run --locked -- --demo-preview
```

文档交互测试（需 Python Playwright 和 Chromium 或本机 Chrome）：

```bash
python3 -m pip install playwright
python3 -m playwright install chromium
python3 tests/reader_browser.py
```

线上只读检查，使用现有 CLI 配置，不提交消息、通知或文件任务：

```bash
cargo run --locked --example verify_live
```

构建通用安装包：

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
python3 macos/package.py --universal
```

产物位于 `dist/desktop/<version>/`，包含 `.app`、DMG 和 SHA-256 校验和。`--install` 安装到 `~/Applications`；加 `--replace-installed` 可升级同一 Bundle ID 的现有客户端，并保留 `Relay.previous.app`。打包不会修改服务端或重启设备守护进程。正式分发可另外使用 Developer ID 签名和 Apple 公证。
