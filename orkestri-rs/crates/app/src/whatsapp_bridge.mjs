// Own (owner request 2026-11-24, BUGS #211): Orkestri's WhatsApp bridge, as OrkestraAI, OpenClaw and Hermes link one:
// a linked device by QR (Baileys), run by the app (gateway.rs) with `node whatsapp_bridge.mjs <session folder>`.
// stdout, one JSON a line: { type: "qr", size, bits } | { type: "ready", me } | { type: "message", chat, who, text }
//   | { type: "closed", reason } | { type: "error", message }.
// stdin, one JSON a line: { type: "send", chat, text }.
// Only direct chats: groups, status and channels are left alone.
import makeWASocket, { useMultiFileAuthState, DisconnectReason } from 'baileys'
import QRCode from 'qrcode'
import readline from 'node:readline'

const folder = process.argv[2]
const out = (o) => process.stdout.write(JSON.stringify(o) + '\n')
const quiet = { level: 'silent', child() { return quiet }, trace() {}, debug() {}, info() {}, warn() {}, error() {}, fatal() {} }
let sock

async function start() {
  const { state, saveCreds } = await useMultiFileAuthState(folder)
  sock = makeWASocket({ auth: state, logger: quiet, markOnlineOnConnect: false, syncFullHistory: false, browser: ['Orkestri', 'Desktop', '1.0'] })
  sock.ev.on('creds.update', saveCreds)
  sock.ev.on('connection.update', (u) => {
    if (u.qr) {
      const q = QRCode.create(u.qr, { errorCorrectionLevel: 'L' })
      out({ type: 'qr', size: q.modules.size, bits: Array.from(q.modules.data, (b) => (b ? '1' : '0')).join('') })
    }
    if (u.connection === 'open') out({ type: 'ready', me: (sock.user?.id ?? '').split(':')[0].split('@')[0] })
    if (u.connection === 'close') {
      const code = u.lastDisconnect?.error?.output?.statusCode
      if (code === DisconnectReason.loggedOut) {
        out({ type: 'closed', reason: 'loggedOut' })
        process.exit(0)
      }
      setTimeout(start, 2000)
    }
  })
  sock.ev.on('messages.upsert', ({ type, messages }) => {
    if (type !== 'notify') return
    for (const m of messages) {
      const text = m.message?.conversation || m.message?.extendedTextMessage?.text
      const chat = m.key.remoteJid
      if (!text || m.key.fromMe || !chat || chat.endsWith('@g.us') || chat === 'status@broadcast' || chat.endsWith('@newsletter')) continue
      out({ type: 'message', chat, who: m.pushName || chat.split('@')[0], text })
    }
  })
}

readline.createInterface({ input: process.stdin }).on('line', async (line) => {
  try {
    const c = JSON.parse(line)
    if (c.type === 'send' && sock) {
      await sock.sendPresenceUpdate('composing', c.chat).catch(() => {})
      await sock.sendMessage(c.chat, { text: c.text })
    }
  } catch (e) {
    out({ type: 'error', message: String(e) })
  }
})
process.stdin.on('end', () => process.exit(0))
start().catch((e) => { out({ type: 'error', message: String(e) }); process.exit(1) })
