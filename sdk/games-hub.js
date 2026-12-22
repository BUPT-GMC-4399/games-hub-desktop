// Load in a Games Hub HTML game, or require from a desktop game's Node main process.
(function () {
  'use strict'
  const web = typeof window !== 'undefined'
  const native = !web && typeof module !== 'undefined' && typeof process !== 'undefined'
  let socket
  let closed = false
  let last = -Infinity
  let seq = 0

  function setPosition({ x, y = 0, z, yaw = 0 } = {}) {
    if (closed || ![x, y, z, yaw].every(n => Number.isFinite(n) && Math.abs(n) < 1e6)) return false
    const now = performance.now()
    if (now - last < 34) return false
    const pose = { x, y, z, yaw }
    if (web) {
      if (window.parent === window) return false
      window.parent.postMessage({ type: 'games-hub:desktop-pose', ...pose }, 'https://games.luty.tech')
    } else if (native) {
      const port = Number(process.env.GAMES_HUB_PORT)
      const token = process.env.GAMES_HUB_TOKEN
      if (!Number.isInteger(port) || port < 1 || port > 65535 || !token) return false
      // Keep a single source port for the lifetime of this game.
      if (!socket) {
        socket = require('node:dgram').createSocket('udp4')
        socket.on('error', close)
        socket.unref()
      }
      seq = (seq + 1) >>> 0
      socket.send(JSON.stringify({ token, input: { pose, seq } }), port, '127.0.0.1')
    } else {
      return false
    }
    last = now
    return true
  }

  function close() {
    closed = true
    socket?.close()
    socket = undefined
  }

  const api = Object.freeze({ setPosition, close })
  if (web) window.GamesHubVoice = api
  if (native) module.exports = api
})()
