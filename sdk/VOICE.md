# Games Hub Desktop 空间语音

玩家在左侧加入同一个语音频道就能通话。游戏需要距离衰减和方向感时，才需要传入自己角色的位置。麦克风授权、采集、静音、退出和队友声音的混音都由客户端处理。游戏本身的音效仍由游戏播放。

## 网页游戏

把 `games-hub.js` 放进游戏 ZIP，或者把脚本内容内联到单文件 HTML。以下示例在游戏运行期间每 66 毫秒读取一次本地角色，替换 `localPlayer` 为你游戏中的玩家对象。

```html
<script src="./games-hub.js"></script>
<script>
  const timer = setInterval(() => {
    const { x, y, z, yaw } = localPlayer
    GamesHubVoice.setPosition({ x, y, z, yaw })
  }, 66)
  window.addEventListener('pagehide', () => clearInterval(timer))
</script>
```

也可以直接从游戏 iframe 给父窗口发送一条消息，省去 SDK。

```js
parent.postMessage({ type: 'games-hub:desktop-pose', x: 2, y: 0, z: 3, yaw: 90 }, 'https://games.luty.tech')
```

玩家从桌面游戏库打开游戏并加入语音频道后生效。只有当前游戏的沙箱可以上报，切回游戏库、结束游戏或退出频道会立即清除该游戏的位置。已有网页游戏发送的 `games-hub:voice` 消息若包含 `spatial.listener.position` 和 `forward` 也能直接使用。站点语音房和桌面频道独立，请只开启一套通话。

## Windows 游戏

由桌面端启动游戏。对 Node.js 或 Electron 的 CommonJS 主进程，用同一个文件即可。使用 ES 模块的工程可将文件改名为 `games-hub.cjs` 并默认导入。请把脚本打包进 EXE。

```js
const voice = require('./games-hub.js')
// 在游戏自己的更新循环里调用
voice.setPosition({ x: 2, y: 0, z: 3, yaw: 90 })
// 游戏结束时释放套接字
voice.close()
```

C#、C++、Rust 等可以直接实现 UDP 协议。读取本次进程的 `GAMES_HUB_PORT` 和 `GAMES_HUB_TOKEN`，使用同一套接字向 `127.0.0.1` 的指定端口发送 UTF-8 JSON。把下面的占位符替换为启动令牌。请将令牌留在本机主进程，避免写入日志、存档或网页。

```json
{"token":"<GAMES_HUB_TOKEN>","input":{"pose":{"x":2,"y":0,"z":3,"yaw":90},"seq":1}}
```

单包上限 768 字节，间隔至少 30 毫秒。回包包含 `voice`、`muted`、`deaf`、`spatial` 及同一构建的玩家列表。房主按 EXE 文件指纹匹配，最多 8 名角色。换房后请重新启动游戏。需要读取回包时可参考[回声湾示例](https://github.com/BUPT-GMC-4399/games-hub-desktop/tree/main/examples/echo)。

## 坐标和测试

- 所有人使用相同的游戏坐标。+X 向右，+Y 向上，朝向角 `yaw` 用度数，0 面向 −Z，90 面向 −X。水平游戏可省略 `y` 和 `yaw`，默认均为 0。各值必须有限且绝对值小于一百万。距离 6 个单位时音量增益减半。
- 建议每秒更新 10–20 次，静止时也要更新。约 3 秒未更新会释放位置。原生 EXE 持续上报期间优先使用其坐标。
- `setPosition` 返回值只表示是否已提交发送。更新过快、数据无效、独立打开游戏或调用 `close()` 后返回 `false`。游戏应允许脱离客户端运行。
- 两名玩家加入同一服务器和同一语音频道，打开「空间音频」。让一人说话，另一人转身或靠近，听左右声道和音量变化。点「退出语音」即可断开通话并继续游戏。
