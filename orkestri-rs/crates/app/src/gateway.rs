// Own (owner request 2026-11-24, BUGS #203): a chat bot that talks to an agent of the canvas, as OpenClaw and Hermes
// call it a gateway. A "Bot" card (kind `bot`, a module) holds the platform, its token (encrypted for this Windows user,
// DPAPI), Slack's channel, the chats allowed and those asking. It is linked to the terminal that answers.
//   Telegram  Bot API with the BotFather token: long polling of getUpdates, replies by sendMessage (4000 a message).
//   Slack     the bot token (xoxb-) and a channel id: conversations.history every 15 s, replies by chat.postMessage.
// A message from an allowed chat is typed into the linked terminal ("[Telegram · Ana] …"); the agent's next finished
// reply in its chat is sent back. Default deny (Hermes): a stranger gets a pairing code and waits for "Aprovar" on the
// card; 6 messages a minute per chat at most. The network runs on threads (the system's curl), the canvas on the frame.
//   WhatsApp  (BUGS #211) a linked device by QR, as OrkestraAI and OpenClaw: Baileys in a Node bridge
//             (whatsapp_bridge.mjs, installed once with npm into the data folder), its session in the data folder;
//             direct chats only. WhatsApp may ban a number driven this way: the card says so.
// ponytail: voice notes and pictures are not read yet.
use ork_os::NoWindow;
use crate::App;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

const PER_MINUTE: usize = 6;

/// A message come in: (chat id, who, text).
#[derive(Clone, Debug)]
pub struct Incoming {
    pub chat: String,
    pub who: String,
    pub text: String,
}

#[derive(Default)]
struct Bot {
    /// The platform and token the running thread was started with.
    key: String,
    stop: Arc<Mutex<bool>>,
    inbox: Arc<Mutex<VecDeque<Incoming>>>,
    status: Arc<Mutex<String>>,
    /// The chat waiting for the agent's reply, and the reply there when the message went in.
    waiting: Option<(String, String)>,
    sent: HashMap<String, VecDeque<std::time::Instant>>,
    /// WhatsApp's QR to scan while the device is not linked: (size, modules row by row).
    qr: Arc<Mutex<Option<(usize, Vec<bool>)>>>,
}

/// The stdin of each card's WhatsApp bridge, by card id.
static PIPES: Mutex<Vec<(String, std::process::ChildStdin)>> = Mutex::new(Vec::new());

pub fn qr_of(node: &str) -> Option<(usize, Vec<bool>)> {
    BOTS.with_borrow(|b| b.get(node).and_then(|bot| bot.qr.lock().unwrap().clone()))
}

/// A reply out: WhatsApp's through its bridge, the others by their web API (on a thread).
fn send_out(node: &str, platform: &str, token: &str, channel: &str, chat: &str, text: &str) {
    if platform == "whatsapp" {
        use std::io::Write;
        let mut pipes = PIPES.lock().unwrap();
        if let Some((_, pipe)) = pipes.iter_mut().find(|(n, _)| n == node) {
            for part in chunks(text, 4000) {
                let _ = writeln!(pipe, "{}", json!({ "type": "send", "chat": chat, "text": part }));
            }
            let _ = pipe.flush();
        }
        return;
    }
    let (p, t, c, chat, text) = (platform.to_owned(), token.to_owned(), channel.to_owned(), chat.to_owned(), text.to_owned());
    std::thread::spawn(move || send(&p, &t, &c, &chat, &text));
}

/// WhatsApp's thread: the bridge installed once, then run (again after a crash) until told to stop.
fn whatsapp(node: String, inbox: Arc<Mutex<VecDeque<Incoming>>>, status: Arc<Mutex<String>>, qr: Arc<Mutex<Option<(usize, Vec<bool>)>>>, stop: Arc<Mutex<bool>>, ctx: eframe::egui::Context) {
    use std::io::BufRead;
    std::thread::spawn(move || {
        let say = |s: &str| {
            *status.lock().unwrap() = s.to_owned();
            ctx.request_repaint();
        };
        let data = std::env::var_os("ORKESTRI_DATA_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("whatsapp");
        let bridge = data.join("bridge");
        let session = data.join("sessions").join(&node);
        let _ = std::fs::create_dir_all(&bridge);
        let _ = std::fs::create_dir_all(&session);
        if std::process::Command::new("node").arg("--version").no_window().output().map_or(true, |o| !o.status.success()) {
            return say("Precisa do Node.js instalado (nodejs.org)");
        }
        let _ = std::fs::write(bridge.join("whatsapp_bridge.mjs"), include_str!("whatsapp_bridge.mjs"));
        if !bridge.join("node_modules").join("baileys").exists() {
            say("Instalando o WhatsApp (só na primeira vez)…");
            let _ = std::fs::write(bridge.join("package.json"), r#"{ "private": true, "type": "module" }"#);
            let ok = std::process::Command::new("cmd").args(["/c", "npm", "install", "baileys@7.0.0-rc14", "qrcode@1.5.4", "--no-audit", "--no-fund", "--loglevel=error"])
                .current_dir(&bridge).no_window().output().is_ok_and(|o| o.status.success());
            if !ok {
                return say("Não consegui instalar o WhatsApp (npm)");
            }
        }
        while !*stop.lock().unwrap() {
            say("Iniciando o WhatsApp…");
            let child = std::process::Command::new("node").arg(bridge.join("whatsapp_bridge.mjs")).arg(&session).current_dir(&bridge)
                .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).no_window().spawn();
            let Ok(mut child) = child else { return say("Não consegui iniciar o WhatsApp") };
            if let Some(stdin) = child.stdin.take() {
                let mut pipes = PIPES.lock().unwrap();
                pipes.retain(|(n, _)| *n != node);
                pipes.push((node.clone(), stdin));
            }
            let lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
            let child = Arc::new(Mutex::new(child));
            // The stop flag ends the bridge (the reader below then ends too).
            let (watch, flag) = (child.clone(), stop.clone());
            std::thread::spawn(move || {
                while !*flag.lock().unwrap() {
                    if watch.lock().unwrap().try_wait().ok().flatten().is_some() { return; }
                    std::thread::sleep(std::time::Duration::from_millis(400));
                }
                let _ = watch.lock().unwrap().kill();
            });
            let mut logged_out = false;
            for line in lines.map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                match v["type"].as_str() {
                    Some("qr") => {
                        let size = v["size"].as_u64().unwrap_or(0) as usize;
                        *qr.lock().unwrap() = Some((size, v["bits"].as_str().unwrap_or_default().bytes().map(|b| b == b'1').collect()));
                        say("Escaneie o QR no WhatsApp do celular");
                    }
                    Some("ready") => {
                        *qr.lock().unwrap() = None;
                        say(&format!("Conectado como +{}", v["me"].as_str().unwrap_or("?")));
                    }
                    Some("message") => {
                        let get = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
                        inbox.lock().unwrap().push_back(Incoming { chat: get("chat"), who: get("who"), text: get("text") });
                        ctx.request_repaint();
                    }
                    Some("closed") => logged_out = true,
                    _ => {}
                }
            }
            PIPES.lock().unwrap().retain(|(n, _)| *n != node);
            if logged_out {
                // The phone unlinked it: the session is gone, a new QR next time.
                let _ = std::fs::remove_dir_all(&session);
                let _ = std::fs::create_dir_all(&session);
                say("Desvinculado no celular: escaneie de novo");
            }
            for _ in 0..10 {
                if *stop.lock().unwrap() { break; }
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        }
    });
}

thread_local! {
    static BOTS: std::cell::RefCell<HashMap<String, Bot>> = Default::default();
}

// ---- the token, encrypted for this Windows user ------------------------------------------------------------------

/// Own (owner request 2026-11-27, BUGS #353): Linux: the token kept in the desktop's keyring (`secret-tool`, the
/// Secret Service) under an id of its own, `keyring:<id>`; without a keyring, in a file only this user may read
/// (`<person's home>/.local/share/orkestri/secrets/<id>`, 0600), `file:<id>`.
#[cfg(unix)]
pub fn seal(text: &str) -> Option<String> {
    use std::io::Write;
    let id = format!("{:016x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as u64 ^ std::process::id() as u64);
    let stored = std::process::Command::new("secret-tool").args(["store", "--label=Orkestri bot token", "orkestri-bot", &id])
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()
        .ok().and_then(|mut c| { c.stdin.take()?.write_all(text.as_bytes()).ok()?; c.wait().ok() }).is_some_and(|s| s.success());
    if stored {
        return Some(format!("keyring:{id}"));
    }
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let dir = secrets_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(dir.join(&id)).ok()?;
    f.write_all(text.as_bytes()).ok()?;
    Some(format!("file:{id}"))
}

#[cfg(unix)]
fn secrets_dir() -> std::path::PathBuf {
    std::path::Path::new(&crate::app_bridge::user_profile()).join(".local/share/orkestri/secrets")
}

#[cfg(unix)]
fn unseal(sealed: &str) -> Option<String> {
    if let Some(id) = sealed.strip_prefix("keyring:") {
        let out = std::process::Command::new("secret-tool").args(["lookup", "orkestri-bot", id]).stdin(std::process::Stdio::null()).output().ok()?;
        return out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let id = sealed.strip_prefix("file:")?;
    if !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    std::fs::read_to_string(secrets_dir().join(id)).ok()
}

#[cfg(windows)]
pub fn seal(text: &str) -> Option<String> {
    use base64::Engine;
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData};
    let mut bytes = text.as_bytes().to_vec();
    let input = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_mut_ptr() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptProtectData(&input, windows::core::w!("orkestri-bot"), None, None, None, 0, &mut out) }.ok()?;
    let sealed = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(out.pbData.cast()))); }
    Some(base64::engine::general_purpose::STANDARD.encode(sealed))
}

/// Own (BUGS #319): what `sealed` holds, opened once per run: cards and Settings ask for it every frame, and each
/// opening is a call into the system's DPAPI (measured on the owner's logs: frames of 40 to 140 ms while a calendar or
/// Settings was shown).
pub fn open(sealed: &str) -> Option<String> {
    static OPENED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, Option<String>>>> = std::sync::LazyLock::new(Default::default);
    if let Some(known) = OPENED.lock().unwrap().get(sealed) {
        return known.clone();
    }
    let text = unseal(sealed);
    OPENED.lock().unwrap().insert(sealed.to_owned(), text.clone());
    text
}

#[cfg(windows)]
fn unseal(sealed: &str) -> Option<String> {
    use base64::Engine;
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptUnprotectData};
    let mut bytes = base64::engine::general_purpose::STANDARD.decode(sealed).ok()?;
    let input = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_mut_ptr() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptUnprotectData(&input, None, None, None, None, 0, &mut out) }.ok()?;
    let text = String::from_utf8(unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec()).ok();
    unsafe { let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(out.pbData.cast()))); }
    text
}

// ---- HTTP through the system's curl --------------------------------------------------------------------------------

fn curl(args: &[&str], body: Option<&str>) -> Result<Value, String> {
    let exe = ork_os::system_tool("curl");
    let mut c = std::process::Command::new(exe);
    c.no_window().args(["-sS", "--max-time", "40"]).args(args);
    if body.is_some() {
        c.args(["-H", "Content-Type: application/json; charset=utf-8", "--data-binary", "@-"]);
    }
    c.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    if let (Some(b), Some(mut stdin)) = (body, child.stdin.take()) {
        use std::io::Write;
        let _ = stdin.write_all(b.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    serde_json::from_slice(&out.stdout).map_err(|_| String::from_utf8_lossy(&out.stderr).trim().to_owned())
}

/// Text cut in pieces of at most `max` characters, at a line or a space when there is one.
pub fn chunks(text: &str, max: usize) -> Vec<String> {
    let mut out = vec![];
    let mut rest: Vec<char> = text.chars().collect();
    while rest.len() > max {
        let cut = rest[..max].iter().rposition(|c| *c == '\n').or_else(|| rest[..max].iter().rposition(|c| *c == ' ')).filter(|p| *p > max / 2).unwrap_or(max);
        out.push(rest[..cut].iter().collect::<String>().trim_end().to_owned());
        rest = rest[cut..].to_vec();
    }
    let last: String = rest.into_iter().collect();
    if !last.trim().is_empty() {
        out.push(last.trim().to_owned());
    }
    out
}

fn send(platform: &str, token: &str, channel: &str, chat: &str, text: &str) {
    for part in chunks(text, if platform == "telegram" { 4000 } else { 3500 }) {
        let _ = match platform {
            "telegram" => curl(&[&format!("https://api.telegram.org/bot{token}/sendMessage")], Some(&json!({ "chat_id": chat, "text": part }).to_string())),
            _ => curl(&["-H", &format!("Authorization: Bearer {token}"), "https://slack.com/api/chat.postMessage"], Some(&json!({ "channel": if chat.is_empty() { channel } else { chat }, "text": part }).to_string())),
        };
    }
}

/// The thread that listens on the platform until told to stop.
fn listen(platform: String, token: String, channel: String, inbox: Arc<Mutex<VecDeque<Incoming>>>, status: Arc<Mutex<String>>, stop: Arc<Mutex<bool>>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        if platform == "whatsapp" {
            return;
        }
        let say = |s: String| {
            *status.lock().unwrap() = s;
            ctx.request_repaint();
        };
        if platform == "telegram" {
            match curl(&[&format!("https://api.telegram.org/bot{token}/getMe")], None) {
                Ok(v) if v["ok"] == true => say(format!("Conectado como @{}", v["result"]["username"].as_str().unwrap_or("?"))),
                Ok(v) => return say(format!("Token recusado: {}", v["description"].as_str().unwrap_or("erro"))),
                Err(e) => return say(format!("Sem conexão: {e}")),
            }
            let mut offset = 0i64;
            while !*stop.lock().unwrap() {
                let Ok(v) = curl(&[&format!("https://api.telegram.org/bot{token}/getUpdates?timeout=20&offset={offset}")], None) else {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    continue;
                };
                for u in v["result"].as_array().into_iter().flatten() {
                    offset = offset.max(u["update_id"].as_i64().unwrap_or(0) + 1);
                    let m = &u["message"];
                    let (Some(text), Some(chat)) = (m["text"].as_str(), m["chat"]["id"].as_i64()) else { continue };
                    let who = m["from"]["first_name"].as_str().or(m["from"]["username"].as_str()).unwrap_or("?").to_owned();
                    inbox.lock().unwrap().push_back(Incoming { chat: chat.to_string(), who, text: text.to_owned() });
                    ctx.request_repaint();
                }
            }
        } else {
            let auth = format!("Authorization: Bearer {token}");
            match curl(&["-H", &auth, "https://slack.com/api/auth.test"], None) {
                Ok(v) if v["ok"] == true => say(format!("Conectado como {}", v["user"].as_str().unwrap_or("?"))),
                Ok(v) => return say(format!("Token recusado: {}", v["error"].as_str().unwrap_or("erro"))),
                Err(e) => return say(format!("Sem conexão: {e}")),
            }
            let mut oldest = format!("{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()));
            while !*stop.lock().unwrap() {
                if let Ok(v) = curl(&["-H", &auth, &format!("https://slack.com/api/conversations.history?channel={channel}&oldest={oldest}&limit=20")], None) {
                    if v["ok"] != true {
                        say(format!("Slack: {}", v["error"].as_str().unwrap_or("erro")));
                    }
                    let mut msgs: Vec<&Value> = v["messages"].as_array().into_iter().flatten().filter(|m| m["bot_id"].is_null() && m["subtype"].is_null()).collect();
                    msgs.sort_by(|a, b| a["ts"].as_str().cmp(&b["ts"].as_str()));
                    for m in msgs {
                        if let (Some(text), Some(ts)) = (m["text"].as_str(), m["ts"].as_str()) {
                            oldest = ts.to_owned();
                            inbox.lock().unwrap().push_back(Incoming { chat: m["user"].as_str().unwrap_or("?").to_owned(), who: m["user"].as_str().unwrap_or("?").to_owned(), text: text.to_owned() });
                        }
                    }
                    ctx.request_repaint();
                }
                for _ in 0..15 {
                    if *stop.lock().unwrap() { break; }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            }
        }
    });
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "bot", "patch": fields } })]);
}

/// The terminal (its terminal id) linked to the bot card.
fn executor(ws: &Value, node: &str) -> Option<String> {
    let nodes = ws["nodes"].as_array()?;
    ws["terminalLinks"].as_array()?.iter().filter(|l| l["targetId"] == node).find_map(|l| {
        let t = l["terminalId"].as_str()?;
        nodes.iter().find(|n| n["id"] == t || n["content"]["terminal"]["id"] == t).and_then(|n| n["content"]["terminal"]["id"].as_str()).map(str::to_owned)
    })
}

fn last_reply(app: &mut App, workspace: &str, terminal: &str) -> (String, bool) {
    let chat = app.store.call("chat.read", vec![json!(workspace), json!(terminal)]).unwrap_or_default();
    let last = chat["messages"].as_array().and_then(|m| m.iter().rev().find(|x| x["role"] == "agent")).and_then(|x| x["text"].as_str()).unwrap_or_default().to_owned();
    (last, chat["working"] == true)
}

pub fn status_of(node: &str) -> Option<String> {
    BOTS.with_borrow(|b| b.get(node).map(|bot| bot.status.lock().unwrap().clone()))
}

/// Each frame: every bot card of every workspace listens (its thread started or stopped as its card changes), and what
/// came in is delivered, what the agent answered is sent back.
pub fn frame(app: &mut App, ctx: &eframe::egui::Context) {
    let cards: Vec<(String, Value, Value)> = app.store.state.workspaces.iter().flat_map(|w| {
        w["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] == "bot").map(move |n| (w["id"].as_str().unwrap_or_default().to_owned(), n.clone(), w.clone()))
    }).collect();
    let alive: Vec<String> = cards.iter().map(|(_, n, _)| n["id"].as_str().unwrap_or_default().to_owned()).collect();
    BOTS.with_borrow_mut(|bots| bots.retain(|id, bot| {
        let keep = alive.contains(id);
        if !keep { *bot.stop.lock().unwrap() = true; }
        keep
    }));
    if !app.modules.kind_on("bot") {
        BOTS.with_borrow_mut(|bots| { for b in bots.values() { *b.stop.lock().unwrap() = true; } bots.clear(); });
        return;
    }
    for (workspace, node, ws) in cards {
        let id = node["id"].as_str().unwrap_or_default().to_owned();
        let f = &node["content"]["bot"];
        let platform = f["platform"].as_str().unwrap_or("telegram").to_owned();
        let token = f["secret"].as_str().and_then(open).unwrap_or_default();
        let channel = f["channel"].as_str().unwrap_or_default().to_owned();
        // Own (owner request 2026-11-25, BUGS #236): WhatsApp installs its bridge (npm) only after the person agreed on the card.
        let on = f["enabled"] != false && (platform == "whatsapp" && f["whatsappConsent"] == true || !token.is_empty() && (platform == "telegram" || !channel.is_empty()));
        let key = format!("{platform}\u{1}{}\u{1}{channel}\u{1}{on}", f["secret"].as_str().unwrap_or_default());
        let mut incoming = vec![];
        BOTS.with_borrow_mut(|bots| {
            let bot = bots.entry(id.clone()).or_default();
            if bot.key != key {
                *bot.stop.lock().unwrap() = true;
                *bot = Bot { key: key.clone(), ..Default::default() };
                if on && platform == "whatsapp" {
                    whatsapp(id.clone(), bot.inbox.clone(), bot.status.clone(), bot.qr.clone(), bot.stop.clone(), ctx.clone());
                } else if on {
                    listen(platform.clone(), token.clone(), channel.clone(), bot.inbox.clone(), bot.status.clone(), bot.stop.clone(), ctx.clone());
                } else {
                    *bot.status.lock().unwrap() = String::new();
                }
            }
            incoming.extend(bot.inbox.lock().unwrap().drain(..));
        });
        let allowed: Vec<String> = f["allowed"].as_array().into_iter().flatten().filter_map(|a| a["chat"].as_str().map(str::to_owned)).collect();
        let mut asking: Vec<Value> = f["asking"].as_array().cloned().unwrap_or_default();
        let mut changed = false;
        let terminal = executor(&ws, &id);
        for m in incoming {
            if !allowed.contains(&m.chat) {
                // A stranger: a pairing code, asked once, approved on the card.
                if !asking.iter().any(|a| a["chat"] == m.chat.as_str()) {
                    let code = format!("{:06}", (ork_core::random_uuid().bytes().fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64))) % 1_000_000);
                    asking.push(json!({ "chat": m.chat, "who": m.who, "code": code }));
                    changed = true;
                    send_out(&id, &platform, &token, &channel, &m.chat, &format!("Olá! Para conversar com este agente, peça ao dono para aprovar o código {code} no Orkestri."));
                }
                continue;
            }
            let Some(terminal) = terminal.clone() else { continue };
            // 6 a minute per chat.
            let recent = BOTS.with_borrow_mut(|bots| {
                let q = bots.get_mut(&id).map(|b| b.sent.entry(m.chat.clone()).or_default());
                q.map_or(0, |q| { q.retain(|t| t.elapsed().as_secs() < 60); q.push_back(std::time::Instant::now()); q.len() })
            });
            if recent > PER_MINUTE {
                continue;
            }
            let name = match platform.as_str() { "telegram" => "Telegram", "whatsapp" => "WhatsApp", _ => "Slack" };
            let text = format!("[{name} · {}] {}", m.who, m.text);
            let (before, _) = last_reply(app, &workspace, &terminal);
            if app.store.call("prompter.deliver", vec![json!(terminal), json!(text), json!([{ "kind": "text", "text": text }])]).is_ok() {
                BOTS.with_borrow_mut(|bots| if let Some(b) = bots.get_mut(&id) { b.waiting = Some((m.chat.clone(), before)) });
            }
        }
        // The agent's reply, once it stopped working, goes back to the chat it answers.
        let waiting = BOTS.with_borrow(|bots| bots.get(&id).and_then(|b| b.waiting.clone()));
        if let (Some((chat, before)), Some(terminal)) = (waiting, terminal) {
            let key = eframe::egui::Id::NULL.with(("bot-asked", &id));
            let now = ctx.input(|i| i.time);
            if ctx.data(|d| d.get_temp::<f64>(key)).is_none_or(|at| now - at > 2.0) {
                ctx.data_mut(|d| d.insert_temp(key, now));
                let (reply, working) = last_reply(app, &workspace, &terminal);
                if !working && !reply.is_empty() && reply != before {
                    BOTS.with_borrow_mut(|bots| if let Some(b) = bots.get_mut(&id) { b.waiting = None });
                    send_out(&id, &platform, &token, &channel, &chat, &reply);
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
        if changed {
            patch(app, &workspace, &id, json!({ "asking": asking }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_replies_are_cut_at_lines_and_the_token_is_sealed_for_this_user() {
        let text = format!("{}\n{}", "a".repeat(30), "b".repeat(30));
        assert_eq!(chunks(&text, 40), vec!["a".repeat(30), "b".repeat(30)]);
        assert_eq!(chunks("curto", 40), vec!["curto"]);
        assert_eq!(chunks(&"x".repeat(90), 40).len(), 3);
        let sealed = seal("123:ABC").unwrap();
        assert!(!sealed.contains("123:ABC"));
        assert_eq!(open(&sealed).as_deref(), Some("123:ABC"));
        assert_eq!(open("bm9wZQ=="), None);
    }

    // BUGS #319: an opened secret is not opened through DPAPI again (it was, every frame).
    #[test]
    fn a_sealed_secret_is_opened_once() {
        let sealed = seal("token-319").unwrap();
        let t = std::time::Instant::now();
        for _ in 0..50 {
            assert_eq!(unseal(&sealed).as_deref(), Some("token-319"));
        }
        let each = t.elapsed() / 50;
        assert_eq!(open(&sealed).as_deref(), Some("token-319"));
        let t = std::time::Instant::now();
        for _ in 0..50 {
            assert_eq!(open(&sealed).as_deref(), Some("token-319"));
        }
        let cached = t.elapsed() / 50;
        eprintln!("DPAPI open {each:?} each, cached {cached:?}");
        assert!(cached * 10 < each, "cached {cached:?} vs {each:?}");
    }
}
