<img src="assets/mark.svg" width="68" alt="Games Hub 频道手柄图标">

# Games Hub Desktop

面向小型游戏社区的 Windows 客户端。登录后进入游戏库，左侧常驻服务器、文字频道和语音频道，展开游戏时可收起。开发者可以在同一个房间发测试版、约玩家联机，再按构建版本收集 Bug。

[快速开始](docs/QUICKSTART.md) · [构建与打包](#构建与打包) · [联机步骤](#一起玩) · [开发者接入](#空间语音与-mcp) · [Games Hub 网站](https://games.luty.tech/)

![深色游戏库，左侧是服务器和频道，右侧为选中的游戏和已同步的封面](docs/screenshots/library.png)

[登录](docs/screenshots/login.png) · [注册](docs/screenshots/register.png) · [浏览器授权](docs/screenshots/github.png) · [浅色游戏库](docs/screenshots/light.png) · [语音频道](docs/screenshots/voice.png) · [文字频道](docs/screenshots/chat.png) · [联机大厅](docs/screenshots/lobby.png) · [创作中心](docs/screenshots/studio.png) · [设置](docs/screenshots/settings.png)

## 第一次使用

在 Windows x64 上解压便携包，运行 `GamesHub.exe`。启动前请确认网络可用，并安装 Microsoft Edge WebView2 Runtime。

**桌面端必须登录。** 使用已有 Games Hub 账号，点击「注册账号」新建账号，或选「使用 GitHub 继续」。客户端会向原站验证会话，成功后才加载游戏库、频道和设置。下次启动时会自动验证已保存的会话。没有有效会话时，本机 EXE、P2P 联机和 MCP 也不可用。

**使用 GitHub**　登录和注册页共用同一入口。客户端检查站点是否支持桌面授权，然后打开系统默认浏览器。可以使用浏览器已登录的 GitHub 账号，在同一台电脑确认后自动回到游戏库。若浏览器未打开，可在等待页点「重新打开浏览器」。点击「取消授权」或等待 10 分钟后，本次请求失效。

此功能需要 [Games Hub 后端的桌面授权接口](https://github.com/BUPT-GMC-4399/games-hub/pull/55)。当 `/api/auth/config` 返回 `desktop_github_enabled: true` 时，客户端会打开浏览器。旧版站点仍可使用账号密码登录。浏览器授权经过原站 GitHub 回调，随后将一次性授权码发送到桌面端临时监听的 `127.0.0.1` 随机端口。桌面端通过 `POST /api/auth/desktop/exchange` 提交授权码和 PKCE 验证值，获取独立会话。无需读取系统浏览器的 Cookie。

- **玩家** 在游戏库里搜索、收藏或筛选最近玩过的作品。点击封面后用「开始游戏」进入网页游戏，或用「添加游戏」选择本机 EXE。客户端会记录本机游戏时长。
- **开发者** 在「创作中心」导入独立 EXE 后，可上传站点草稿或分享给房间成员。「上传游戏」也支持 HTML 和 ZIP。通过「作品与反馈看板」管理草稿、版本和反馈。
- **管理员** 登录后可从「创作中心 → 站点管理」进入原站后台，管理用户权限与 GitHub 设置。实际权限由 Games Hub 后端判定。

通过「设置 → 账户与外观」管理账号或退出登录。频道使用 Games Hub 显示名。客户端每 30 秒向服务端复核会话，退出登录、会话失效或验证失败都会返回登录页并关闭联机、语音和 MCP。网络恢复后可重试验证。已在 Windows 中运行的独立游戏会继续运行。

本机游戏库、设置和自建服务器历史仍保存在当前 Windows 用户的数据目录中，同一 Windows 用户下的不同 Games Hub 账号共用这些本机数据。

## 桌面游玩面板

在游戏库选中网页游戏并点「开始游戏」。客户端保留服务器和频道，右侧由 GPUI 绘制工具栏，WebView2 只承载游戏和运行时控制台。需要 [Games Hub v0.5.2](https://github.com/BUPT-GMC-4399/games-hub/pull/58) 的独立入口。Windows 游戏会启动自己的进程和窗口。

- 点「游戏库」或文字频道可以暂时离开游戏，点「继续游戏」回到同一局。游戏在后台仍可能运行。点「结束游戏」关闭面板，启动另一款网页游戏也会结束上一局。
- 「展开画面」收起侧栏，「显示频道」恢复。顶部提供重开和控制台。重开前请先保存。
- 同时有网页和 Windows 版本时可点「在线游玩」或「下载 Windows 版」。下载后两种入口都会保留。

## 一起玩

1. 房主选择一个本地服务器，也可点最左列的加号创建服务器。文字和语音分组旁的加号用于创建频道。
2. 房主点「邀请队友」，私下发送复制出的 `gh1.` 邀请码。队友点最左列加号，粘贴并加入。
3. 在文字频道按 Enter 发送消息。点击同一个语音频道启用麦克风，点左下角「退出语音」或再点一次当前频道即可退出。展开游戏时，退出按钮移到顶部。左下角可关闭麦克风或同时静音输入和输出。
4. 玩支持指定 UDP 服务器地址的游戏时，在「联机大厅」开启转发。只填游戏实际使用的端口，房间成员可以向该端口发送数据。

例如，房主的游戏服务器监听本机 UDP 7777，队友在自己机器上选择空闲端口 17777。

| 操作 | 房主 | 队友 |
| --- | --- | --- |
| 在游戏里准备 | 启动 UDP 服务器 | 进入手动连接界面 |
| 在联机大厅输入端口并开启转发 | `7777` | `17777` |
| 在游戏里连接 | 保持服务器运行 | `127.0.0.1:17777` |

转发使用 IPv4 回环地址，端口范围为 1024–65535，单个数据报最多 1100 字节。每名队友的本机转发绑定第一个发包的游戏地址。游戏更换源端口后应重启转发。当前不提供 TCP 转发、局域网广播或虚拟网卡。

**联机范围**　每个房间由一位在线玩家主持，最多接入 16 位队友。客户端用 [iroh](https://github.com/n0-computer/iroh) 建立 QUIC 连接，尝试直接连接，并使用 n0 的地址发现和中继服务。队友之间的消息、同频道语音和下载经房主转发，房主能接触这些内容。房主结束联机、退出或切换服务器后，本次邀请失效。

**隐私**　邀请码包含连接地址和入房凭据。请仅分享给信任的队友。成员显示名由客户端提供，不能用于核验账号身份。新成员可以看到房主保留的最近 100 条文字消息，所有频道合计保存 100 条。

## 回声湾 · 2–8 人联机基准

[回声湾](examples/echo/README.md) 用 JavaScript、Canvas 和 Web Audio 实现。Windows 版和网页版共用[同一份游戏代码](examples/echo/index.html)。在桌面端加入同一房间，导入包内同一份 `EchoBay.exe`，在启动确认页加入同一语音频道。进入游戏后点「启用音效」，用耳机听队友说话和发送声呐。按 Q / E 转身，或用 WASD 靠近队友，比较左右声道与音量。两人分站 A、B 圆环保持 2 秒即可过关。

![回声湾网页版在测试站点的八人房间，双声标已同步，右侧显示玩家距离和音频控制](docs/screenshots/echo.png)

图中使用 8 个隔离的测试会话。网页端使用站点房间码，桌面端按 P2P 房间和 EXE 的 SHA-256 匹配。两个房间独立。双击独立文件可单人练习，联机请先入房再从游戏库启动。

## 发布和下载 Windows 作品

在支持 EXE 分发的 Games Hub 上，创作者可以上传单个不超过 80 MiB 的 Windows EXE。在「创作中心」点击「上传草稿」，再到「作品与反馈看板」补充介绍和封面并发布。玩家登录后，可在[站点作品页](docs/screenshots/native.png)下载，或在[桌面游戏库](docs/screenshots/windows.png)选中游戏，点「下载到本机」。下载完成后点「开始游戏」，在[启动确认页](docs/screenshots/launch.png)核对来源和指纹，按需加入频道。加入频道会启用麦克风。

站点通过 `/api/native/{id}/{sha256}` 提供当前已发布版本。旧版站点仍可使用本机导入和房间分享。任意 EXE 都可配合频道通话，游戏内的距离、朝向和位置同步需要游戏接入[本机位置接口](#空间语音与-mcp)或[启动时的游戏接口](examples/echo/README.md)。

## 分发测试版与反馈 Bug

1. 在「创作中心」填写版本号，点「导入 EXE」。省略版本号时使用 `1.0.0`。支持单个独立运行的 Windows EXE，最大 8 GiB。依赖外置 DLL 或资源目录的游戏需要先由开发者打包成独立文件。
2. 点「发布至房间」。每名成员最多同时共享 16 个构建。文件保留在发布者电脑上，有人下载时按需传输。接收端在「联机大厅 → 房间共享的游戏」点「P2P 下载」。下载期间房主和发布者都需要在线。
3. 接收端校验文件长度、SHA-256 和 Windows PE 文件头，通过后才把文件加入游戏库。下载目录需要支持 Windows 来源标记，建议使用 NTFS。发布者可以停止分享，移除游戏库条目会保留磁盘文件。
4. 在游戏库点「反馈问题」。EXE 反馈会带上游戏名、版本和哈希前缀，发到当前服务器的「Bug 反馈」频道。网页游戏的反馈由已登录玩家手动选择截图并提交到原站开发者看板。

**运行前核对来源**　下载不会自动启动游戏。请从可信渠道核对发布者和完整 SHA-256，再点「信任并运行」。哈希校验只能发现文件变化。程序将以当前 Windows 用户权限运行，没有额外沙箱。

## 空间语音与 MCP

普通频道通话无需接入 SDK。需要角色定位时，可使用零依赖的 [JavaScript SDK](sdk/games-hub.js)，或直接发送网页消息和本机 UDP 数据。[接入文档](sdk/VOICE.md) 包含坐标约定和示例。这两种方式都无需开启 MCP。

语音使用 Windows 默认输入输出设备，目前要求设备支持 F32 混音。客户端按 20 ms 分帧传输 16 kHz 单声道 PCM，在接收端按相对朝向和距离混成立体声。没有游戏坐标时可以正常通话。

在「设置 → 开发者集成」开启本机服务，点击「复制访问令牌」。[Poem](https://github.com/poem-web/poem) 服务默认关闭，仅监听 `127.0.0.1:47631`。每次开启生成新令牌。两个接口都要求 `Authorization: Bearer <令牌>`，并拒绝带有 `Origin` 的请求。请只向可信的本机程序提供令牌。

| 接口 | 用途 |
| --- | --- |
| `POST /position` | 游戏上报自己的坐标和朝向，成功返回 HTTP 204。 |
| `POST /mcp` | 无状态 Streamable HTTP，使用 MCP 2025-06-18 和 JSON-RPC。提供只读工具 `list_library`、`room_status`、`list_builds`。 |

各玩家的游戏应使用同一套坐标单位，随移动更新自身位置。回声湾采用右手坐标系，`yaw` 单位为度，0 面向 −Z，90 面向 −X。相距 6 个单位时音量增益减半。位置随语音帧发送。关闭空间音频会停用本机的方位和距离混音。

以下 PowerShell 示例假定当前进程已设置临时环境变量 `GAMES_HUB_TOKEN`。

```powershell
$headers = @{ Authorization = "Bearer $env:GAMES_HUB_TOKEN" }
$base = 'http://127.0.0.1:47631'
Invoke-RestMethod -Uri "$base/position" -Method Post -Headers $headers -ContentType 'application/json' -Body '{"x":2.5,"y":0,"z":3,"yaw":90}'
Invoke-RestMethod -Uri "$base/mcp" -Method Post -Headers $headers -ContentType 'application/json' -Body '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"room_status","arguments":{}}}'
```

MCP 客户端可使用 `http://127.0.0.1:47631/mcp`，配置相同的 Bearer 请求头。工具不提供启动程序、读取游戏路径或获取登录凭据的操作。

## 数据与架构

| 模块 | 实现 |
| --- | --- |
| 桌面窗口 | Rust 和 GPUI 绘制游戏库、频道、设置和版本管理。构建时从 [SVG](assets/mark.svg) 生成多尺寸 Windows 图标。 |
| 站点 | [Games Hub 后端](https://github.com/BUPT-GMC-4399/games-hub) 提供目录、账号、GitHub OAuth、网页作品、站点反馈和后台管理。原站会话保存在独立 WebView2 配置中。 |
| 玩家联机 | [房间](src/room.rs) 管理邀请、频道和下载，[语音](src/voice.rs) 处理采集与混音，[UDP](src/tunnel.rs) 转发游戏数据。[游戏接口](src/spatial.rs)传递玩家坐标和声呐事件。EXE 可从站点下载或由房间分发。 |
| 本机 | `%LOCALAPPDATA%\GamesHubDesktop` 下的 `library.json` 保存本机路径、收藏、最近游玩、偏好和自建服务器历史。默认下载目录为 `Games`，网页配置目录为 `WebProfile`。 |

## 构建与打包

使用 Windows x64、rustup、Visual Studio C++ 构建工具及 Windows SDK。仓库通过 [rust-toolchain.toml](rust-toolchain.toml) 指定 Rust 1.100.0，使用 MSVC 工具链。

```powershell
git clone https://github.com/BUPT-GMC-4399/games-hub-desktop.git
Set-Location games-hub-desktop
rustup component add rustfmt clippy
cargo fmt --check
cargo clippy --all-features --all-targets --locked -- -D warnings
cargo test --locked
node --test sdk/games-hub.test.cjs
.\tools\package.ps1
```

[打包脚本](tools/package.ps1) 生成 `dist/GamesHub.exe`、`dist/GamesHub.exe.sha256` 和 `dist/GamesHub-win-x64.zip`。便携包包含桌面程序、`EchoBay.exe`、`EchoBay.html`、两个 EXE 的校验文件、快速开始和 GPUI 许可。

测试使用本机独立节点、合成语音帧和无窗口 EXE 样例。带 `capture` 功能的隐藏窗口测试使用临时 WebView2 配置和本机 Poem 测试账号服务，验证错误密码、登录、注册、退出与服务端撤销会话。测试通过独立 HTTP 客户端模拟系统浏览器的授权返回。截图使用测试账号、原站公开游戏目录和本机模拟的 Windows 作品。发布包不包含该测试服务。

## 参考

频道交互参考 [Gravecord](https://github.com/LoreanXavier/gravecord)，游戏库操作参考 [SteamInRust](https://github.com/madonchik123/SteamInRust)。客户端连接 Games Hub 和玩家房间，不要求 Discord 或 Steam 账号。[输入控件](src/input.rs) 改编自 GPUI 0.3.0 的 input 示例，遵循 [Apache 2.0 许可](docs/GPUI-LICENSE)。截图中的游戏名称及封面来自 Games Hub 公开目录。
