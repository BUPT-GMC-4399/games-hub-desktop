const test = require('node:test')
const assert = require('node:assert/strict')
const { readFileSync } = require('node:fs')
const { runInNewContext } = require('node:vm')
const { once } = require('node:events')
const { createSocket } = require('node:dgram')
const { randomUUID } = require('node:crypto')

const source = readFileSync(require.resolve('./games-hub.js'), 'utf8')
const pose = { x: 1, y: 2, z: -3, yaw: 90 }

test('sandbox sends only a finite pose to the game host, throttles and can stop', () => {
  const sent = []
  const window = { parent: { postMessage: (...args) => sent.push(args) } }
  let clock = 0
  runInNewContext(source, { window, performance: { now: () => clock } })
  const api = window.GamesHubVoice
  assert.equal(api.setPosition({ x: NaN, z: 1 }), false)
  assert.equal(api.setPosition({ ...pose, extra: 'ignored' }), true)
  assert.equal(api.setPosition(pose), false)
  assert.deepEqual(JSON.parse(JSON.stringify(sent)), [[
    { type: 'games-hub:desktop-pose', ...pose }, 'https://games.luty.tech'
  ]])
  clock = 50
  assert.equal(api.setPosition({ x: 1, z: 2 }), true)
  api.close()
  clock = 100
  assert.equal(api.setPosition(pose), false)
})

test('standalone HTML and an EXE without launch credentials can run offline', () => {
  const window = {}
  window.parent = window
  runInNewContext(source, { window, performance })
  assert.equal(window.GamesHubVoice.setPosition(pose), false)
  const mod = {}
  runInNewContext(source, { module: mod, process: { env: {} }, performance })
  assert.equal(mod.exports.setPosition(pose), false)
})

test('native sends to loopback using the launch token and a stable port', { timeout: 3000 }, async t => {
  const server = createSocket('udp4')
  t.after(() => server.close())
  server.bind(0, '127.0.0.1')
  await once(server, 'listening')
  const token = randomUUID()
  const env = { GAMES_HUB_PORT: String(server.address().port), GAMES_HUB_TOKEN: token }
  const mod = {}
  let clock = 0
  runInNewContext(source, { module: mod, process: { env }, performance: { now: () => clock }, require })
  const api = mod.exports
  t.after(api.close)
  let port
  for (const seq of [1, 2]) {
    const next = once(server, 'message')
    assert.equal(api.setPosition(pose), true)
    const [msg, from] = await next
    assert.deepEqual(JSON.parse(msg), { token, input: { pose, seq } })
    assert.equal(from.address, '127.0.0.1')
    port ??= from.port
    assert.equal(from.port, port)
    clock += 50
  }
})
