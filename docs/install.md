# Relay 安装与使用

服务端：https://relay.chaojibot.com 。所有安装脚本、二进制和 skill 均由此服务端提供；用户无需拉取项目源码。

## Mac 客户端

[下载 Relay for Mac](https://relay.chaojibot.com/downloads/mac)（macOS 13+，Apple Silicon / Intel 通用版）。打开 DMG，将 Relay 拖入「应用程序」，再使用原有邮箱账号登录。自建用户可在登录页填写「服务地址」并点击「连接」，也可从菜单栏「Relay → 服务地址…」（⌘,）或托盘菜单修改。地址保存后立即切换，下次启动继续使用；切换服务需在对应实例登录，不会修改设备后台进程的配置。预览版尚未经过 Apple 公证；首次启动如被拦截，可在「系统设置 → 隐私与安全性」选择「仍要打开」。

客户端沿用网页界面，增加本机文件直接读取及同一局域网的自动检测、加密直传；直连不可用时自动使用云端。首次连接局域网设备时，允许 Relay 访问本地网络。局域网直传需要来源设备的 CLI 0.7.3+，更新后等待任务结束再运行 `relayctl daemon restart`。客户端不代替用于发现会话和执行任务的设备守护进程，首次接入仍按下文安装。

## 1. 准备

支持 macOS（Apple Silicon / Intel）和 Linux（arm64 / amd64），需要 bash、curl 和 SHA-256 工具（系统通常自带）。不需要 Go、Java、Python 或 sudo。Windows 暂不支持。

要远程继续 Codex / Claude Code 对话，需要在执行任务的设备上安装、登录对应 CLI：

```bash
codex --version
claude --version
```

只安装自己使用的工具即可。登录步骤参见各自官方文档：

- Codex：https://developers.openai.com/codex/cli/
- Claude Code：https://code.claude.com/docs/en/setup

Relay 不代装模型 CLI，不复制登录凭据，安装验收不会调用模型。还需在 Relay 网页注册自己的邮箱账号，并在「账号与 SK」创建一个 SK，供 CLI 和 Agent 使用。SK 统一为读写权限，只访问所属账号的数据；可设置 1–365 天有效期，随时撤销，完整密钥只显示一次。设备接入后自动发现当前用户各目录的会话，允许远程续聊和读取当前系统用户可访问的文件，无需配置目录白名单。

## 选择模型

在新建会话时选择模型，也可以在会话输入框旁切换。选择保存在该会话中，刷新页面或换浏览器登录后仍然保留。「默认模型」沿用 Agent 自身设置。

需要目标设备上的 Relay CLI 0.7.5+，升级后等待任务结束再重启守护进程。模型列表来自该设备的 Codex / Claude Code 原生 CLI，并定期更新；不同设备的账号或模型服务配置可能提供不同选项。切换只影响之后的消息，正在回复中追加的消息仍使用当前轮次的模型，下一轮再使用新选择。

## 查看执行过程

会话输入框上方的「执行过程」显示工具名、命令或文件路径、近期输出和完成状态；执行时自动展开，可以手动收起。查看旧记录时停止自动滚动，点击「回到最新」继续跟随。支持 Codex、Claude Code 和本机发现的会话，需来源设备 CLI 0.7.8+ 并重启守护进程。

面板显示最近最多 60 次调用，单次输出最多保留约 4000 字符，总记录有大小上限；不是完整终端历史。部分工具只在完成时返回输出，执行期间仍显示工具名与运行状态。记录按账号保存，不加入会话分享，不收集模型思考内容。

## 注册登录

Relay 使用独立账号体系，与知屿等应用的账号无关。注册需邮箱验证码（10 分钟有效、最多尝试 5 次），密码至少 8 字符且不超过 72 个 UTF-8 字节。浏览器和 Mac 客户端使用 HttpOnly Cookie 登录，每次登录有效期为 30 天，无需在网页保存 SK。忘记密码可用邮箱验证码重置；重置后旧登录会话和 SK 失效，设备身份继续保留。

登录后在「账号与 SK」创建密钥，再用这个 SK 配置 CLI 并注册设备。每台设备首次接入就会自动发现当前系统用户已有的 Codex / Claude Code 会话。

## 2. 让 Agent 一句话安装

CLI 0.6.3 会过滤 Codex 自动注入的 AGENTS.md 指令和环境上下文；0.6.2 起也会过滤 Codex 的上下文压缩摘要和 Claude 的内部续聊摘要。旧设备更新后重启后台进程：

```bash
curl -fsSL https://relay.chaojibot.com/install.sh | bash -s -- --server https://relay.chaojibot.com --cli-only
"$HOME/.local/bin/relayctl" daemon restart
```

更新保留设备身份、会话和原有访问设置；重启前等待当前 Relay 任务执行完成。

在目标设备的 Codex 或 Claude Code 中发送：

> 请阅读 https://relay.chaojibot.com/install-agent.md，帮我安装并连接 Relay CLI 和 agent-bridge skill，设置后台自启并同步整机会话，令牌优先复用本机已有配置，没有则提示我在终端隐藏输入。

只想让本机 Agent 管理其他设备时，补充“只安装控制端，不注册本机后台进程”。安装说明公开可读，不包含令牌，登录后网页也可复制这句话。

## 3. 安装命令

仅安装 CLI 和两个工具的 skill：

```bash
curl -fsSL https://relay.chaojibot.com/install.sh | bash -s -- --server https://relay.chaojibot.com
```

完整接入并设置后台自启：

```bash
curl -fsSL https://relay.chaojibot.com/install.sh | bash -s -- --server https://relay.chaojibot.com --setup
```

上述安装默认让模型只读。如果需要网页中的 Claude 执行 Python、运行命令或修改文件，首次安装使用：

```bash
curl -fsSL https://relay.chaojibot.com/install.sh | bash -s -- --server https://relay.chaojibot.com --setup --allow-agent-writes
```

已有只读后台服务先执行 `relayctl daemon uninstall`，再用该命令安装；身份和会话保留。只更新 CLI 或 `daemon restart` 不会改变原来的读写设置。

接入后可以继续当前用户任意可用工作目录的会话，并读取该用户有权限访问的文件。首次运行会在有交互终端时隐藏读取令牌，已配置同一服务端则复用。

无人值守安装使用已有私有令牌文件，先把文件权限设为 `0600`：

```bash
curl -fsSL https://relay.chaojibot.com/install.sh | bash -s -- \
  --setup --token-file "$HOME/.secrets/relay-token"
```

令牌不应放在 `--token` 参数或聊天消息里。也可通过受控进程环境提供 `AM_TOKEN`。脚本不会将令牌加到下载请求、安装 URL 或日志中。

常用选项：

| 选项 | 作用 |
| --- | --- |
| `--server URL` | 指定下载和连接的服务端；默认本站 |
| `--bin-dir PATH` | 默认 `~/.local/bin`；需绝对路径 |
| `--setup` | 配置认证并安装后台自启服务 |
| `--setup --no-daemon` | 只配控制端，不注册本机 |
| `--setup --allow-agent-writes` | 允许模型执行命令和修改文件 |
| `--name NAME` | 可选的设备名称，默认主机名 |
| `--token-file PATH` | 从私有文件读取令牌 |
| `--skill-target codex` | 只装 Codex skill；也可 `claude` 或默认 `both` |
| `--force-skill` | 先备份旧 skill，再更新为当前版本 |
| `--cli-only` | 仅下载 CLI，不装 skill、不连接 |

安装器识别系统与 CPU，从 `/downloads/current.json` 读取版本，下载该版本对应文件及 `SHA256SUMS`，校验成功后原子替换 CLI。校验失败不安装。它不修改 shell 配置；若 `relayctl` 不在 PATH，始终可用 `~/.local/bin/relayctl`。

将下面一行加到实际使用的 shell 配置（zsh 为 `~/.zshrc`，bash 通常为 `~/.bashrc` 或登录配置），重新打开终端即可：

```bash
export PATH="$HOME/.local/bin:$PATH"
```

## 4. 分步安装、配置和连接

适合需要逐步检查，或已经手动下载二进制的情况：

```bash
# 只安装 CLI
curl -fsSL https://relay.chaojibot.com/install.sh | bash -s -- --server https://relay.chaojibot.com --cli-only
export PATH="$HOME/.local/bin:$PATH"

# 配置连接：隐藏输入，或在命令末尾增加 --token-file /private/file
relayctl configure --server https://relay.chaojibot.com

# 安装 skill，both 为默认值
relayctl skill install --target both

# 在前台运行，确认设备在线（按 Ctrl-C 停止）
relayctl daemon run

# 停止前台进程后，安装后台自启
relayctl daemon install
```

macOS 使用当前用户 LaunchAgent，Linux 使用 `systemd --user`。Linux 必须有可用的用户 systemd 会话；SSH/容器环境若不可用，可先用 `daemon run`。Linux 退出登录后继续运行需管理员按系统策略启用该用户 linger；安装器不会改系统设置。

Relay 0.3 起已取消 `--root` 目录限制。旧后台服务中残留的参数会由新版 CLI 兼容忽略；升级后无需重新注册设备。

设备按机器、系统用户及服务端识别，换目录或名称不会创建新设备。不要删除身份文件或给同一机器反复指定不同 `--state-dir`。现有前台进程必须先正常停止后再安装自启。

CLI 0.6.9 起，网页附件按钮支持任意文件，可选择、粘贴或拖入，与图片混合发送。每条最多 8 个附件（其中图片最多 4 张），普通文件单个最大 1 GiB，合计最大 2 GiB。普通文件保留原始内容，消息中可下载原件；浏览器和设备均通过短期签名直连私有 OSS。文件保存到目标设备配置目录的 `devices/<设备标识>/attachments/<附件 ID>/<文件名>`，回复结束和后台进程重启后仍可供 agent 读取。发送大于 16 MiB 的文件需将目标设备升级至 CLI 0.7.9+ 并重启；无需重新注册。校验与上传显示进度，可取消；设备端流式接收并校验 SHA-256，失败后可重试。超过 16 MiB 的附件只提供直接下载，不自动加载在线预览。

CLI 0.5 起支持网页发送图片。选择图片、粘贴截图或拖入输入框后可预览和移除，发送后图片保留在本条消息中，Codex / Claude Code 会收到原生图片输入。浏览器在上传前将长边缩至最多 2048 像素，目标每张不超过 1 MiB；不放大小图，较小的 PNG 保持无损，其他图片按需转换为 JPEG。无法读取的 HEIC 等图片会作为原文件发送（需 CLI 0.6.9）。每条消息最多 4 张，服务端与设备端保留每张 5 MiB、合计 12 MiB 的校验上限。

图片通过短期预签名 PUT 从浏览器直传私有 OSS，上传签名绑定大小、类型、MD5 和图片摘要，禁止覆盖；服务端核验完成后才可发送。页面预览和大图经 Relay 校验账号归属、取得 5 分钟有效的 OSS GET 地址后直接加载，图片内容直达浏览器；点击图片查看大图，签名过期时自动重新获取。设备取图按目标设备隔离。存储配置与 CORS 维护见 [OSS 图片上传与预览](https://relay.chaojibot.com/docs/images.md)。原有图片功能继续兼容已支持图片的设备 CLI，普通文件需 CLI 0.6.9。

需要在后续轮次继续查看或裁剪原图时，请升级目标设备到 CLI 0.5.3 或更新版本并重启后台进程。原图保存在设备配置目录的 `devices/<设备标识>/images/` 下，不再随单轮回复结束删除，也不会因后台进程重启而消失。此前已被删除的临时原图需要重新发送。

旧设备需升级 CLI 并重启后台进程，即可使用附件按钮的全部文件功能。已安装旧 skill 时更新：

```bash
curl -fsSL https://relay.chaojibot.com/install.sh | bash -s -- --server https://relay.chaojibot.com --force-skill
relayctl daemon restart
```

若使用 `daemon run`，先正常停止旧 Relay，再用原身份目录启动。无需退出 Codex 或重新注册设备。

## 5. 安装 skill

CLI 内嵌完整 skill，不依赖网络安装第二份内容：

```bash
relayctl skill install --target codex
relayctl skill install --target claude
# 两者一起安装
relayctl skill install --target both
# 更新已有的不同版本，原文件先备份
relayctl skill install --target both --force
```

默认位置：

- Codex：`~/.codex/skills/agent-bridge/SKILL.md`，支持 `CODEX_HOME`。
- Claude Code：`~/.claude/skills/agent-bridge/SKILL.md`，支持 `CLAUDE_CONFIG_DIR`。
- 自定义 skill 父目录：`relayctl skill install --path /absolute/skills`。

安装后重新打开相应 Agent 会话。可以直接说“使用 agent-bridge，列出设备和可用会话”，或者“把家里电脑的 XX 文件取回当前目录”。原始 skill 可从 `/skills/agent-bridge/SKILL.md` 下载，不包含任何用户令牌。

## 6. 检查安装与使用

```bash
relayctl version
relayctl devices
relayctl agents list
relayctl daemon status
```

等待数秒，网页中应出现一个在线设备，并陆续看到当前用户各项目的已有会话。全新设备没有历史会话属于正常情况。`daemon status` 的 `running` 表示本地进程存在，云端是否在线以 `devices` 为准；只安装控制端无需本机后台进程。

多台设备接入后，用侧栏顶部「切换设备」查看指定设备的会话，或选「全部设备」；选项显示会话数与在线状态。每条会话显示简短的设备与 Agent 标记，长名称省略，悬停可看完整信息。设备弹窗也提供「查看会话」。切换会恢复该设备上次查看的会话，刷新后保留设备选择，新建会话和取文件默认使用当前设备。搜索仅在当前选择的设备范围内生效。

侧栏可切换「按目录 / 收藏」，默认使用目录视图。目录按设备和完整工作路径归类，同一目录内的 Codex、Claude 会话放在一起；不同设备、同名但不同路径的目录分别显示。目录按最近活跃时间排序，显示会话总数；点击目录展开会话，继续滚动或点击「加载更多」读取较早会话。搜索覆盖当前设备范围的所有会话，目录数量随搜索结果更新。刷新保留组织方式和当前目录，在目录视图中新建会话默认使用当前目录。

打开会话后，点击顶部名称可重命名，点击右上角星标可收藏或取消收藏。「收藏」列表只显示收藏的会话，各设备会话按最新活跃时间混排，支持设备筛选、搜索和滚动加载。手动名称优先于 Agent 原生标题，留空保存后恢复原生标题；原生标题后续仍会同步，CLI 会话名称和 ID 不变。名称与收藏保存在服务端，换浏览器、服务重启后仍保留，这两项功能无需升级设备端守护进程。

新建会话时可手动输入路径，也可点击工作目录旁的「浏览」，在目标设备上选择文件夹，支持上一级、主目录和分页加载。弹窗显示该设备最近活跃的 8 个目录，点击即可使用；目录记录来自服务端的会话活动，新建会话和继续对话都会更新排序，换浏览器也能使用。浏览目录需要目标设备 CLI 0.6.8 或更新版本并重启后台进程；旧版或离线设备仍可选择最近目录、手动输入路径。目录访问遵循目标设备的系统用户权限，不调用模型。

CLI 0.6.6 起，列表和会话页优先显示 Codex / Claude 保存的会话标题，原客户端重命名后会自动同步；支持 Claude 自动标题、手动标题和旧版会话索引。标题可搜索、长标题省略显示并可悬停查看，未命名会话保留原有名称。标题独立保存，同名会话不合并，CLI 原会话名称和 ID 保持不变。升级每台来源设备的 CLI 后重启其后台进程即可同步，已有会话无需重新注册：

```bash
curl -fsSL https://relay.chaojibot.com/install.sh | bash -s -- --server https://relay.chaojibot.com --cli-only
~/.local/bin/relayctl daemon restart
```

CLI 0.6.8 起，由 Relay 创建的未命名会话在执行指令时自动生成 AI 标题。Claude Code 使用原生 `generate_session_title` 控制接口并保存原生标题；Codex 目前只有原生命名接口，Relay 使用不保留记录的只读临时 Codex 会话生成标题，再通过 `thread/name/set` 保存到原会话。标题生成使用设备上已有的模型配置，会产生一次额外模型请求；失败不影响正常回复，下次发送时可重试。生成过程不会作为消息显示，已有标题或手动命名会保留。

重启会停止该设备当前由 Relay 执行的任务，请在任务完成后运行；单独更新 CLI 文件不影响已经运行的后台进程。

常用操作（先通过列表取得真实 ID）：

```bash
relayctl send AGENT_ID '阅读 README，说明如何启动项目' --wait
relayctl jobs show JOB_ID
relayctl jobs wait JOB_ID --timeout 600
relayctl jobs cancel JOB_ID
relayctl files pull --device DEVICE_ID --path 'XX.pdf' --output './XX.pdf'
relayctl agents create --device DEVICE_ID --kind codex --name project-codex --cwd /absolute/project
```

任务会调用设备上已登录的模型工具。CLI 0.6.7 起，支持共享服务的 Codex 会话在执行中也能接收补充消息，包括本机 GUI 会话和由 Relay 启动的会话；消息按发送顺序投递，Codex 确认接收即完成这次投递，回复继续出现在原会话中。执行中追加消息沿用当前轮次的权限，不会停止任务或重设权限；空闲时发送的新一轮使用页面选定的权限。旧设备、旧版 Codex 的独立执行进程及 Claude 仍按顺序等待上一轮结束。升级来源设备并重启后台进程后生效，无需重新注册。

会话按单条消息的时间排列，执行中发送的补充指令会穿插在前后的回复之间。同一轮任务的后续回复不再固定显示在最初问题下面；原生记录尚未同步的流式内容先使用服务端首次接收时间，刷新后保持一致。「正在回复」和执行日志只显示在该任务最后一段回复处。

原生会话通过原 session ID 续接。离线时任务排队。文件经服务端中转，最大 16 MiB，校验 SHA-256，不覆盖已有本地文件。相对文件路径基于远端系统用户主目录，也支持 `~/` 和绝对路径。

会话回复中的 Markdown 文件链接可直接点击取回，在右侧预览并「下载原文件」，手机上显示全屏预览。支持绝对路径、`file:///`、`~/` 和相对路径，例如 `[说明](docs/README.md)`、`[代码](src/main.go#L20)`；这里的相对路径基于该会话的工作目录，预览文档内的相对链接则基于文档所在目录，始终从原设备取回。Markdown、UTF-8 / UTF-16 文本和代码、常见图片可预览；其他格式可下载查看。文本最多预览前 256 KiB / 5000 行，下载保留完整原文件。设备离线时等待上线，失败时可重试；关闭未完成的预览会取消取回。普通网页链接仍在新标签页打开。此功能无需更新设备端 CLI。

电脑端预览右上角可切换「全屏预览 / 退出全屏」，全屏时仍可下载原文件、跟随文档内的文件链接。按 Esc 先退出全屏，再按一次关闭预览；手机端默认铺满页面。

成功取回的原文件缓存到服务端配置的私有 OSS 桶中，按账号、设备和路径隔离，最后成功校验后保留 30 天，并自动清理过期文件。换浏览器、换电脑或源设备离线时仍可读取缓存；预览和下载通过 5 分钟有效的预签名地址直接从 OSS 获取，文件内容不经过 Relay 服务端。浏览器 IndexedDB 保留本地副本以加速重复查看（最多 100 个文件 / 128 MiB），退出登录只清除本地副本，不删除云端缓存。未配置 OSS 的自部署环境仍使用服务器本地文件存储。

打开预览时先显示缓存，再自动检测源文件变化。CLI 0.7.2 起，守护进程只监听正在预览的文件：保存和原子替换会触发检查，短时间连续写入合并后再读取；变化后直接上传 OSS，并立即报告完成，网页通过现有状态轮询更新内容。未变化时不重复上传、下载或创建轮询读取任务。多个浏览器可以同时预览同一文件；关闭预览或页面进入后台时停止续租，异常断开的监听最多 45 秒后自动过期，回到页面后自动补查。监听是临时状态，服务端重启后由打开的预览重新订阅，无需保存目录监控配置。

右侧预览和独立文件窗口的文本、Markdown 和 HTML 更新使用开源 [Idiomorph](https://github.com/bigskysoftware/idiomorph) 做 DOM 局部更新，不清空整个预览。保留阅读位置、未变化的文字选择和图表，以及 HTML 中的输入框和展开状态。HTML 修改脚本时会先在后台初始化新页面，恢复页面与内部容器的滚动位置、输入内容和展开状态，再切换显示，避免空白闪烁和回到顶部；脚本内部变量会重新初始化。这个优化针对显示过程；变化文件仍按原有校验和传输流程取回，无需升级守护进程或 Mac 客户端。

支持文件监听的设备通过系统文件事件发现变化，再由现有 SSE 连接推送到网页。网页约每 30 秒续期监听，这只是保活，不会触发文件读取或哈希；关闭预览、切到后台后停止订阅。设备端的兜底检查仅查看修改时间、大小和文件标识，实际变化后才读取内容并计算 SHA-256；保留哈希用于内容去重和传输校验，不以修改时间替代内容校验。不支持监听的设备继续使用自适应轮询。

未升级设备仍支持自动检查：支持条件读取的设备在刚打开或文件变化后每 2.5 秒检查，持续 1 分钟未变化后每 5 秒，3 分钟后每 15 秒，10 分钟后每 30 秒；失败会退避重试，后台页面暂停。更早的不支持条件读取的设备维持每 60 秒检查。内容变化后自动更新预览与下载，离线或检查失败时继续显示缓存。CLI 0.6.4 起按 SHA-256 检查完整内容，未变化时不上传原文件；0.6.5 起通过预签名地址直接上传 OSS，0.7.2 起读取完成后立即回传。主动监听和立即回传需更新设备 CLI 并在当前任务结束后重启后台进程；单独更新服务端即可使用自适应检查。

Markdown 文档预览和会话回复支持 `mermaid` 代码块，可直接绘制流程图、时序图等。图表按需加载，保留「复制源码」和「查看源码」；宽图在图表区域内横向滚动，语法有误时自动显示源码，原文件下载仍保留 Markdown 内容。

图表在接近可见区域时绘制，同一页面共用一个隔离的渲染引擎。常用流程图和时序图合并为一个轻量资源包，其他图表类型按需加载。相同源码的图表在页面内复用绘制结果，流式回复追加文字时保留已绘制的图。资源包使用带版本号的浏览器长期缓存；图表结果只暂存在内存，退出登录时清除。

Relay 0.4 起，仍在本机 Codex 共享服务中打开的会话会通过原服务接续，保留原会话 ID；等待当前回复结束后再执行，不再启动第二个会话写入进程。本轮使用 Relay 的模型写权限设置，提交后立即恢复本机会话后续轮次的原权限。共享服务需支持独立更新后续轮次设置，已验证 Codex 0.166 / 0.167。若旧版 Codex 或独立进程未提供共享服务，需先在本机退出这个会话，再从 Relay 继续；无需关闭其他会话。升级 CLI 后重启 Relay 后台进程才会生效。

不同目录的会话可以直接续聊。工作目录已删除、无法访问或缺少对应 CLI 时仍显示历史和新消息，页面提示当前不可执行。默认模型只读；远程访问可用目录不改变模型写权限。需要执行代码或写文件时，在设备端使用 `relayctl daemon install --allow-agent-writes`（前台为 `relayctl daemon run --allow-agent-writes`）。已有只读自启服务先 `relayctl daemon uninstall` 再安装，配置、设备身份和会话保留；仅重启仍沿用原设置。

CLI 0.6.0 起，Codex 与 Claude Code 会话的输入框旁可选择「设备默认」「按需审批」「完全访问」。后两项需升级目标设备 CLI、执行 `relayctl daemon restart`，并在设备端启用 `--allow-agent-writes`；旧设备或只读设备上不可选择。权限从下一条发送的消息生效，已提交消息的权限不会变化。

支持权限选择且已启用可写时，网页默认选择「完全访问」；手动选择会在当前浏览器标签页中按会话记住。旧设备或只读设备仍使用「设备默认」，CLI 的默认权限不变。

按需审批时，Codex 使用项目读写沙箱，在申请额外权限时由网页确认；Claude 遵循本机权限规则，需要确认的工具调用显示为审批卡片。查看命令、路径或工具参数后选择允许此次操作或拒绝。刷新页面可继续处理待审批，允许不创建永久规则；取消、超时、失联或请求撤回后不可再批准。CLI 0.6.1 起默认无固定时限，直到完成或手动停止。显式通过 `relayctl send --timeout 600` 设置时限时，等待审批也计入该时限。只处理 Relay 发起的轮次，原生客户端的审批仍留在原客户端；Claude `AskUserQuestion` 等填写答案的交互暂不支持。

完全访问对应 Codex `danger-full-access` / Claude `bypassPermissions`，允许以设备用户权限执行命令、访问文件和网络；本机或组织强制规则仍可能限制操作。请仅对信任的任务使用。需要操作系统隔离时使用独立用户或容器。

CLI 0.6.1 起，网页和 `relayctl send` 默认不设执行时限，Codex 和 Claude Code 均执行到完成或手动停止；可使用 `--timeout 600` 设置 1–1800 秒上限，`--timeout 0` 表示不限。`send --wait` 默认一直等待；`jobs wait --timeout` 仅影响本次等待，不取消任务。内部日志放在网页可展开的「执行日志」，与助手回复分开；设备失联和手动取消保护保留。旧设备需升级并执行 `relayctl daemon restart`，否则网页会提示升级，防止继续沿用旧的 5 分钟限制。

CLI 0.5.2 起，开启写入后 Claude 使用完整内置工具并加载本机 settings、skills 和 MCP 配置。常用读写和 Bash 工具自动允许，本机禁止规则仍然生效；其他需要确认的工具按本机已有允许规则执行。默认只读模式仍仅开放文件读取工具。此选项不构成完整的操作系统沙箱。

## 7. 配置、更新和卸载

配置与身份保存在 `~/.config/agent-manager/`，可用 `AM_CONFIG_DIR` 指定其他目录。配置和身份文件为 `0600`，保存令牌，勿公开分享。守护进程保留安装时的 PATH、`CODEX_HOME` 和 `CLAUDE_CONFIG_DIR`。

- 重启已有服务：`relayctl daemon restart`，保留安装参数和身份。
- 查看本地状态：`relayctl daemon status`。
- 更新 CLI / skill：重新运行安装器，已有 skill 内容不同则加 `--force-skill`；已安装后台服务的用户随后执行 `relayctl daemon restart` 使新二进制生效。首次安装和更新均不删除身份。
- 修改安装参数：`relayctl daemon uninstall`，再使用完整的新参数运行 `daemon install`。卸载仅停止 Relay 自己的服务，保留云端历史和本地身份。
- macOS 日志：`~/.config/agent-manager/logs/`（或自定义配置目录）。
- Linux 日志：`journalctl --user -u 'dev.relay.agent-*'`。

卸载后台服务和命令：

```bash
relayctl daemon uninstall
rm "$HOME/.local/bin/relayctl"
```

如需删除 skill，先检查 `agent-bridge/SKILL.md` 的实际路径和备份，再手动删除对应 `agent-bridge` 目录。安装器不自动删除配置、身份、历史或其他 skill。

## 8. 排查

- `command not found`：使用 `~/.local/bin/relayctl`，按前文配置 PATH。
- `401 / 访问令牌无效`：核对服务端，重新 `configure`，请使用在网页创建的 SK，不要把设备自己的令牌用于管理 CLI。
- 未显示当前设备：确认不是只装了 CLI，执行 `daemon status`，检查服务日志及 HTTPS 连接。
- 已连接但没有会话：先在对应 CLI 正常创建会话，核对其 `CODEX_HOME` / `CLAUDE_CONFIG_DIR` 与守护进程是否一致；记录约 5 秒扫描一次并分批同步。
- 提示本机已有进程：用 `daemon status` 确认身份，正常停止旧前台 Relay 进程，或重启已有服务，不再次注册。
- skill 内容冲突：使用 `--force`（CLI）或 `--force-skill`（安装器）备份后更新。
- 服务安装设置不同：使用 `daemon restart` 沿用原设置，或卸载再以新参数安装。
- Linux 用户服务不可用：在真实登录用户会话下安装；受限容器可先前台运行。
- 校验失败 / 下载中断：重新下载，安装器保留原可执行文件；不要跳过校验。
- `already has an active writer`：原会话由本机 Codex 持有。先更新设备端 Relay 到 0.4 或更新版本，再执行 `relayctl daemon restart`；若后台以 `daemon run` 运行，正常停止后重新启动。Codex 未提供本机共享服务时，先在本机退出该会话后再发送。历史失败指令不会自动重发。
- 模型未登录：在目标设备按工具官方流程登录，Relay 不代替模型认证。

公共下载版本清单：`/downloads/current.json`；每个版本在 `/downloads/VERSION/` 提供四个平台的 `relayctl` 与 `SHA256SUMS`。网页 `/docs/` 展示直接下载链接。

## 服务端邮件设置

注册和密码重置依赖 SMTP。部署者在 Relay 独立配置中设置 `relay.mail.from`、`spring.mail.host`、`spring.mail.port`、`spring.mail.username`、`spring.mail.password`，以及 `spring.mail.properties.mail.smtp.auth/starttls.enable/starttls.required/ssl.enable`。HTTPS 部署还需设置 `relay.auth.public-origin=https://relay.chaojibot.com` 和 `relay.auth.secure-cookie=true`。邮件主题为 Relay，不读取或复用其他应用的用户表、验证码、Cookie 或 SK。


## 会话分享

会话右上角点击「分享会话」，选择「整个会话」或「选择消息」。选择消息时可逐条勾选问答，展开全文确认内容，也可加载更早消息后继续勾选；「全选已加载」只选择当前已加载的消息。只有勾选消息及其图片、文件附件会进入分享，未勾选的消息与附件不会公开。

选择 1 小时、1 天、7 天（默认）或 30 天有效期后，生成并复制免登录分享链接。分享是只读快照，后续新增消息不会公开；正在生成的回复只包含勾选时已有的内容。如果原消息已被修改，会提示重新选择，避免分享内容悄悄变化。可在同一弹窗中撤销已有链接，需要更新内容时重新生成。旧分享链接的内容不受选择功能影响。

接收方可在电脑或手机浏览器直接打开，支持 Markdown、Mermaid 图表、图片查看和附件下载，长会话可加载更早消息；不能发送指令、审批操作或访问其他会话。回复中指向设备本地文件的 Markdown 链接不包含在会话分享中，可打开文件预览后单独分享文件。

文件预览工具栏、已取回文件列表、已发送附件卡片和图片查看窗口均提供「分享」。文件分享沿用相同有效期和撤销方式，只公开该文件创建分享时的版本，不包含会话、设备路径或其他文件。接收方可预览 Markdown（含 Mermaid）、HTML、文本和常见图片，任意格式均可下载原文件；文件中的本地链接不会开放其他文件。图片和文件内容由浏览器直接从 OSS 获取，不经过 Relay 服务端。文件变更后需重新取回并生成新链接，已有链接仍指向旧版本。

文件预览工具栏的「新页面打开」可在独立标签页查看当前版本；已取回文件列表中的文件名和已发送附件卡片上的「预览」也可直接打开独立页面。普通文件需要当前账号登录，打开预览不会创建公开分享；分享文件的新页面继续使用原分享 token，其有效期和撤销规则保持一致。独立页面可刷新、下载原文件，不需要源设备在线。

`.html` / `.htm` 文件会渲染为网页，支持文件内的 CSS、内联 `<script>`（含不依赖外部文件的内联模块）、点击事件和内嵌图片。外部脚本和样式不会加载，交互代码请写在 HTML 文件内。HTML 在隔离的 iframe 中运行，不能读取 Relay 页面、登录信息或调用管理接口；网络请求和同目录资源不会自动加载。内嵌预览、独立页面和分享预览使用相同规则。带行号的 HTML 链接仍按源码定位。HTML 按完整文件渲染，不受文本预览前 256 KiB / 5000 行的截断限制，原有 16 MiB 文件大小上限仍适用。

文件分享需要配置 OSS；取回文件的缓存上限为 16 MiB，已发送的附件可分享至 1 GiB；未发送的草稿附件需先发送再分享，避免草稿清理导致失效。文件缓存会至少保留到分享有效期结束，源设备离线也可访问。

链接中的分享 token 是此份快照的访问凭据，请仅发送给预期接收者。有效期结束或撤销后停止访问与签发附件地址；已经取得的 OSS 地址最多还能使用 5 分钟，并且不超过分享的到期时间，已下载的内容无法收回。完整 token 仅在生成时显示，服务端只保存 SHA-256 摘要；链接使用 `/share#shr-relay_...`，浏览器通过请求头提交 token，不将其放入请求路径或查询参数，分享页面不被搜索引擎索引。

分享数据与账号隔离，服务重启后仍有效。会话和文件分享合计每个账号最多 50 个有效分享、64 MiB 快照元数据（原文件不计入）；单份会话最多 5000 条消息、8 MiB，超限时会提示而不会静默丢弃旧消息。撤销会清空快照及附件引用，到期快照在该账号下次生成分享时清理。本功能只需更新服务端，无需升级设备端 CLI。

## 浏览器通知（Web Push）

在网页侧栏打开「通知」，点击「开启本设备通知」，并允许系统权限。每个浏览器、每台设备分别开启；退出登录后停止推送，重新登录会重新绑定仍存在的订阅。通知列表按账号保存，即使没有开启系统推送也可查看。

iPhone / iPad 需要 iOS 16.4+：先在 Safari 点分享 →「添加到主屏幕」，再从主屏幕打开 Relay、登录并开启通知。无需 Apple 开发者账号。桌面 Chrome、Firefox 和支持 Web Push 的 Safari 可直接开启。权限被拒绝后，需要在浏览器或系统设置中重新允许。

通知仅在 Agent 主动调用 `relayctl notify` 或通知 API 时发送；任务完成、失败、停止和审批请求均不会自动通知。开启通知前的历史记录不会补发。系统推送只显示通用提醒，点击后登录查看详情或进入对应会话。推送依赖浏览器厂商服务及网络，不保证即时送达；后台会重试临时故障，24 小时后不再发送旧提醒。

CLI 0.7.0+ 支持让 Agent 主动通知你，更新后重新安装 skill：

```bash
curl -fsSL https://relay.chaojibot.com/install.sh | bash -s -- --server https://relay.chaojibot.com
relayctl skill install --target both --force
relayctl notify --title '报告已生成' --body '可以查看结果了。' --agent AGENT_ID --idempotency-key report-JOB_ID
relayctl notifications list
relayctl notifications read NOTIFICATION_ID
```

`--agent`、`--job` 和 `--idempotency-key` 可选；重试同一条通知复用幂等键及内容。标题最多 120 字、正文最多 2000 字，每账号每小时最多 60 条主动通知；`--body -` 从标准输入读取正文。`push_queued` 代表排队数，不代表已经送达。服务端自建配置参见 [自建指南](https://github.com/xb-cjlh/agent-relay/blob/main/deploy/README.md)。

## 语音输入

按住输入框右侧的麦克风说话，松手结束；键盘也可聚焦麦克风按钮后按住空格或 Enter。首次使用需要允许浏览器使用麦克风及语音识别；如果授权时已经松手，授权完成后重新按住即可。优先识别中文，也可识别中文里的英文词句。识别提示与实时文字显示在输入框上方，确认的文字插入光标处并保存为该会话草稿，可修改后点击发送；识别期间发送按钮暂不可用，不会自动发送。

语音识别需要 HTTPS 和支持 Web Speech 的浏览器，例如部分版本的 Chrome、Safari；浏览器提供接口仍可能因系统设置、网络或厂商服务而不可用。iPhone 可能需要允许 Safari 的麦克风和系统语音识别权限。浏览器或主屏幕应用不支持时，可使用系统键盘上的麦克风听写。

切换会话、退出登录或页面进入后台会停止语音输入，已确认的文字保留为原会话草稿（退出登录会清除草稿）。音频由浏览器及其语音识别服务处理，可能发送给浏览器厂商；Relay 不上传或保存录音，只在你点击发送后将文字发送给 Agent。此功能不需要升级设备守护进程。
