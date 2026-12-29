// Own (owner request 2026-11-26, BUGS #314, #315): Wire, Orkestri from the phone, at home or away. With the switch on
// (Settings › Wire, preference `wireEnabled`) Orkestri answers on port 7787 to the home network (private addresses), an
// overlay network (100.64.0.0/10: Tailscale) and this computer, and only with the access code (preference `wireCode`,
// in the QR codes Settings show; then kept in a cookie). Away from home, always while it is on (BUGS #332), a Cloudflare quick tunnel
// (cloudflared, no account) gives a public https address that reaches Orkestri through this computer, the code still
// asked; wrong codes past 20 in 10 minutes are refused for a while. The phone gets one page (wire.html): the terminals with their
// state, each one's screen and a field to write to it; the Lead (its Maestros marked, its rounds and the AI's answer);
// the canvas as a picture refreshed each second, a tap a click there, text typed into what has the keyboard (BUGS #335:
// the page draws the canvas itself now; the picture, the tap and the typing stay as endpoints).
// The server's threads only parse and wait: what needs the app is queued for the window's thread (`frame`), which
// answers it in the next frame (woken at once).
// Own (owner request 2026-11-26, BUGS #335): the phone app. The page keeps its own copy of a workspace's canvas
// (`/api/workspace`: the cards, their content and links, with an etag so an unchanged canvas answers "unchanged"),
// changes it at once and sends the changes after (`/api/ops`), each one the same store call the desktop canvas makes
// for it (node.create, node.setFrame, node.deleteMany, node.duplicate, ends::connect, connection.delete, note.rename,
// node.patch, note.write). A kind the page has no drawing for shows as a card with its own fields as text
// (docs/wire-app.md).
use crate::App;
use eframe::egui;
use serde_json::{Value, json};
use sha2::Digest;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The ports to answer on, the first that opens (0: any the system gives); ORK_WIRE_PORT says those of a
/// second Orkestri, as a test one, with commas between.
fn ports() -> Vec<u16> {
    match std::env::var("ORK_WIRE_PORT").ok().map(|p| p.split(',').filter_map(|p| p.trim().parse().ok()).collect::<Vec<u16>>()).filter(|p| !p.is_empty()) {
        Some(p) => p,
        None => ork_coop::link::PORTS.into_iter().chain([0]).collect(),
    }
}
/// The port it answers on; while closed, the first it would try.
pub fn port() -> u16 {
    match OPENED.load(Relaxed) { 0 => ports()[0], p => p }
}
static OPENED: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);

/// The first of `ports` that opens, or why the first one did not.
fn listen(host: &str, ports: &[u16]) -> Result<TcpListener, String> {
    let mut why = None;
    for port in ports {
        match TcpListener::bind((host, *port)) { Ok(l) => return Ok(l), Err(e) => { why.get_or_insert(format!("port {port}: {e}")); } }
    }
    Err(why.unwrap_or_default())
}

/// Opens the port now, not at the next frame: a link says which one it is (BUGS #643).
pub fn ready() {
    if RUNNING.lock().unwrap().is_none() { start(); }
}

/// Why the server could not start, and when (tried again 5 s later).
static START_ERROR: Mutex<Option<(Instant, String)>> = Mutex::new(None);

/// Why Wire is not answering, while it is not.
pub fn start_error() -> Option<String> {
    START_ERROR.lock().unwrap().as_ref().map(|(_, e)| e.clone())
}
const PAGE: &str = include_str!("wire.html");

/// An answer: status, content type, body.
type Reply = (u16, &'static str, Vec<u8>);

/// What the window's thread is asked: a path and its JSON body.
struct Job {
    path: String,
    query: String,
    body: Value,
    reply: Sender<Reply>,
}

static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());
static CODE: Mutex<String> = Mutex::new(String::new());
/// Own (BUGS #551): preference `wireBeaconKey`, made once and kept through new codes.
static BEACON_KEY: Mutex<String> = Mutex::new(String::new());
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();
/// The server running: its stop flag.
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// Own (BUGS #627): the phone access is on; off, only another Orkestri is answered.
static PHONE: AtomicBool = AtomicBool::new(false);
/// Screenshots asked for, waiting for the next picture; the last picture (JPEG) and when.
static SHOTS: Mutex<Vec<Sender<Reply>>> = Mutex::new(Vec::new());
/// Own (owner request 2026-11-27, BUGS #378): pictures of portal pages asked for (card id, who waits).
static PORTAL_SHOTS: Mutex<Vec<(String, Sender<Reply>)>> = Mutex::new(Vec::new());
static LAST_SHOT: Mutex<Option<(Instant, Vec<u8>)>> = Mutex::new(None);
static SHOT_ASKED: AtomicBool = AtomicBool::new(false);

/// Whether `ip` may reach Wire: the home network (a private address), an overlay network's (100.64.0.0/10), or this
/// computer (the tunnel's own connections come from it).
pub fn allowed(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_loopback() || v.is_private() || (v.octets()[0] == 100 && (64..128).contains(&v.octets()[1])),
        IpAddr::V6(v) => v.is_loopback(),
    }
}

/// This computer's address on the home network: the one its way out to the internet goes from.
pub fn local_address() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("1.1.1.1:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string()).filter(|ip| ip.parse::<IpAddr>().is_ok_and(|a| !a.is_loopback()))
}

/// The tunnel: its process and the public address it printed (once it did).
static TUNNEL: Mutex<Option<(std::process::Child, Arc<Mutex<Option<String>>>)>> = Mutex::new(None);
static TUNNEL_ERROR: Mutex<Option<String>> = Mutex::new(None);
static TUNNEL_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Own (owner request 2026-12-09, BUGS #538): this computer's address on an overlay network (NetBird, Tailscale:
/// 100.64.0.0/10), the phone app's last way in when neither home nor the tunnel answers. Read off `ipconfig` (`ip -4 -o
/// addr` elsewhere) at most once a minute.
pub fn overlay_address() -> Option<String> {
    static SEEN: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap();
    if let Some((at, ip)) = seen.as_ref() && at.elapsed() < Duration::from_secs(60) {
        return ip.clone();
    }
    let mut c = std::process::Command::new(if cfg!(windows) { "ipconfig" } else { "ip" });
    if !cfg!(windows) {
        c.args(["-4", "-o", "addr"]);
    }
    #[cfg(windows)]
    ork_os::NoWindow::no_window(&mut c);
    let text = c.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let ip = overlay_in(&text);
    *seen = Some((Instant::now(), ip.clone()));
    ip
}

fn overlay_in(text: &str) -> Option<String> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|w| w.parse::<std::net::Ipv4Addr>().ok())
        .find(|v| v.octets()[0] == 100 && (64..128).contains(&v.octets()[1])).map(|v| v.to_string())
}

/// cloudflared: on PATH, where its installer puts it, or the copy Orkestri downloaded itself.
fn cloudflared() -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).map(|d| d.join(ork_os::exe("cloudflared")))
        .chain([r"C:\Program Files (x86)\cloudflared\cloudflared.exe", r"C:\Program Files\cloudflared\cloudflared.exe", "/usr/local/bin/cloudflared", "/usr/bin/cloudflared"].map(std::path::PathBuf::from))
        .chain(std::iter::once(own_cloudflared()))
        .find(|p| p.is_file())
}

fn own_cloudflared() -> std::path::PathBuf {
    wire_folder().join(ork_os::exe("cloudflared"))
}

/// Own (owner report 2026-12-17, BUGS #598: a friend's phone never reached his PC away from home; the app had no tunnel
/// address at all): a computer without cloudflared stayed home-only until the person installed it by hand. Settings ›
/// Wire asks first (owner 2026-12-17: "fala q precisa instalar isso entao e pede permissao"); its Instalar downloads
/// Cloudflare's own build into the Wire folder. A failed download says so, and the button tries again.
/// ponytail: x86-64 builds only; ARM computers still install it by hand.
static FETCHING: AtomicBool = AtomicBool::new(false);

pub fn install_cloudflared() {
    if FETCHING.swap(true, Relaxed) {
        return;
    }
    *TUNNEL_ERROR.lock().unwrap() = None;
    std::thread::spawn(|| {
        let asset = if cfg!(windows) { "cloudflared-windows-amd64.exe" } else { "cloudflared-linux-amd64" };
        let to = own_cloudflared();
        let part = to.with_extension("part");
        let _ = std::fs::create_dir_all(to.parent().unwrap_or(&to));
        let mut c = std::process::Command::new("curl");
        c.args(["-s", "-f", "-L", "-m", "600", "-o"]).arg(&part).arg(format!("https://github.com/cloudflare/cloudflared/releases/latest/download/{asset}"))
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        c.arg("--ssl-no-revoke");
        #[cfg(windows)]
        ork_os::NoWindow::no_window(&mut c);
        let ok = c.status().is_ok_and(|s| s.success()) && std::fs::rename(&part, &to).is_ok();
        #[cfg(unix)]
        if ok {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755));
        }
        if !ok {
            let _ = std::fs::remove_file(&part);
            *TUNNEL_ERROR.lock().unwrap() = Some("cloudflared-failed".into());
        }
        FETCHING.store(false, Relaxed);
        wake();
    });
}

/// The public address away from home: Ok(Some) once the tunnel answers, Ok(None) while it starts, Err why it cannot.
pub fn external() -> Result<Option<String>, String> {
    if let Some(e) = TUNNEL_ERROR.lock().unwrap().clone() {
        return Err(e);
    }
    Ok(TUNNEL.lock().unwrap().as_ref().and_then(|(_, url)| url.lock().unwrap().clone()))
}

/// Own (BUGS #627): for runs driven off screen (`ORK_LOCAL_ONLY`): only this computer reaches the port, and no tunnel
/// (`tunnel`: but the tunnel).
pub fn local_only() -> bool {
    std::env::var_os("ORK_LOCAL_ONLY").is_some()
}

fn tunnel(on: bool) {
    let on = on && std::env::var_os("ORK_LOCAL_ONLY").is_none_or(|v| v == "tunnel");
    let mut t = TUNNEL.lock().unwrap();
    if !on {
        if let Some((mut child, _)) = t.take() {
            let _ = child.kill();
        }
        *TUNNEL_ERROR.lock().unwrap() = None;
        return;
    }
    // Own (owner report 2026-12-09, BUGS #538): a cloudflared that ended (the network gone long enough) was never started
    // again: away from home the phone could not come back until Orkestri restarted. It starts again, at most every 30 s;
    // its new address goes out on the beacon.
    let ended = t.as_mut().is_some_and(|(child, _)| child.try_wait().is_ok_and(|s| s.is_some()));
    if ended && TUNNEL_AT.lock().unwrap().is_none_or(|at| at.elapsed() >= Duration::from_secs(30)) {
        *t = None;
    }
    if t.is_some() || TUNNEL_ERROR.lock().unwrap().is_some() {
        return;
    }
    let Some(exe) = cloudflared() else {
        if !FETCHING.load(Relaxed) {
            *TUNNEL_ERROR.lock().unwrap() = Some("cloudflared".into());
        }
        return;
    };
    *TUNNEL_AT.lock().unwrap() = Some(Instant::now());
    let mut c = std::process::Command::new(exe);
    c.args(["tunnel", "--no-autoupdate", "--url", &format!("http://127.0.0.1:{}", port())]).stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    ork_os::NoWindow::no_window(&mut c);
    match c.spawn() {
        Ok(mut child) => {
            let url = Arc::new(Mutex::new(None));
            let (found, err) = (url.clone(), child.stderr.take());
            // It prints its address among its log lines.
            std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(err.into_iter().next().unwrap()).lines().map_while(Result::ok) {
                    if let Some(at) = line.split("metrics server on ").nth(1).and_then(|a| a.split('/').next()) { tend(at.trim().to_owned(), found.clone()); }
                    if let Some(address) = tunnel_in(&line).filter(|_| found.lock().unwrap().is_none()) {
                        *found.lock().unwrap() = Some(address.clone());
                        beacon(address);
                        wake();
                    }
                }
            });
            *t = Some((child, url));
        }
        Err(e) => *TUNNEL_ERROR.lock().unwrap() = Some(e.to_string()),
    }
}

/// Own (BUGS #662): the address of a quick tunnel that `line` names, without what follows it: cloudflared also logs each
/// request that failed with its whole address (`dest=https://<name>.trycloudflare.com/api/terminals`), and Cloudflare's
/// own when no tunnel was given (`https://api.trycloudflare.com/tunnel`).
fn tunnel_in(line: &str) -> Option<String> {
    line.split("https://").skip(1).filter_map(|at| at.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.')).next())
        .find(|host| host.strip_suffix(".trycloudflare.com").is_some_and(|name| !name.is_empty() && name != "api")).map(|host| format!("https://{host}"))
}

/// Own (BUGS #659): a quick tunnel Cloudflare let go of (a long outage) goes on running and answers nobody. Asked every
/// 30 s at `ready`, its own `/ready`; after 3 minutes of no it is ended, and `tunnel` starts another.
fn tend(ready: String, of: Arc<Mutex<Option<String>>>) {
    std::thread::spawn(move || {
        let mut bad = 0;
        while bad < 6 {
            std::thread::sleep(Duration::from_secs(30));
            if !TUNNEL.lock().unwrap().as_ref().is_some_and(|(_, url)| Arc::ptr_eq(url, &of)) { return; }
            bad = if is_ready(&ready) { 0 } else { bad + 1 };
        }
        if let Some((child, _)) = TUNNEL.lock().unwrap().as_mut().filter(|(_, url)| Arc::ptr_eq(url, &of)) { let _ = child.kill(); }
        wake();
    });
}

fn is_ready(at: &str) -> bool {
    let Some(mut s) = at.parse().ok().and_then(|a| TcpStream::connect_timeout(&a, Duration::from_secs(5)).ok()) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let mut said = String::new();
    let _ = (s.write_all(b"GET /ready HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"), s.read_to_string(&mut said));
    said.split(' ').nth(1) == Some("200")
}

/// Own (owner request 2026-11-29, BUGS #417): the tunnel's address is new at each start, and a phone away from home
/// could not learn it after the computer restarted. Each new address is posted to ntfy.sh (public, no account), on a
/// topic and sealed (AES-256-GCM) with keys made from the access code: only a phone that has the code finds and reads it.
/// ntfy keeps a message 12 hours, so it is posted again every 6 while the tunnel keeps that address.
pub fn beacon_topic(code: &str) -> String {
    format!("orkestri-wire-{}", &ork_core::hex(&sha2::Sha256::digest(format!("orkestri-wire-topic:{}", code.to_uppercase())))[..32])
}

pub fn seal(code: &str, text: &str) -> String {
    use aes_gcm::aead::{Aead, KeyInit};
    use base64::Engine;
    let key = sha2::Sha256::digest(format!("orkestri-wire-key:{}", code.to_uppercase()));
    let nonce = ork_core::random_bytes(12);
    let sealed = aes_gcm::Aes256Gcm::new(&key).encrypt(aes_gcm::Nonce::from_slice(&nonce), text.as_bytes()).unwrap_or_default();
    base64::engine::general_purpose::STANDARD.encode([nonce, sealed].concat())
}

/// Own (BUGS #627): the last address posted under `secret`: where the tunnel of another computer is now.
pub fn heard_on(secret: &str) -> Option<String> {
    use aes_gcm::aead::{Aead, KeyInit};
    use base64::Engine;
    if secret.is_empty() {
        return None;
    }
    let mut c = std::process::Command::new("curl");
    c.args(["-s", "-f", "-m", "15", &format!("https://ntfy.sh/{}/json?poll=1&since=12h", beacon_topic(secret))]).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    c.arg("--ssl-no-revoke");
    #[cfg(windows)]
    ork_os::NoWindow::no_window(&mut c);
    let out = c.output().ok()?;
    let last = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v["event"] == "message").last()?;
    let sealed = base64::engine::general_purpose::STANDARD.decode(last["message"].as_str()?).ok()?;
    let (nonce, body) = sealed.split_at_checked(12)?;
    let key = sha2::Sha256::digest(format!("orkestri-wire-key:{}", secret.to_uppercase()));
    let plain = aes_gcm::Aes256Gcm::new(&key).decrypt(aes_gcm::Nonce::from_slice(nonce), body).ok()?;
    tunnel_in(&String::from_utf8(plain).ok()?) // one before #662 may post more than the address
}

fn beacon(address: String) {
    std::thread::spawn(move || loop {
        let code = CODE.lock().unwrap().clone();
        // Own (owner report 2026-12-11, BUGS #548): the post right after the computer started failed and was never tried
        // again, so ntfy had no address and the phone away from home lost the PC until the next start. It is tried again
        // every 30 s until ntfy takes it (`-f`: an HTTP error is a failure too).
        // Own (owner request 2026-12-11, BUGS #551): also under the PC's beacon key, which a new code does not change: a
        // device paired once (it learns the key from /api/ping) finds the PC with it even after the code changed.
        let key = BEACON_KEY.lock().unwrap().clone();
        let (code, key) = if PHONE.load(Relaxed) { (code, key) } else { Default::default() };
        let mut posted = true;
        for secret in [code, key, crate::coop::beacon_key()].into_iter().filter(|s| !s.is_empty()) {
            let mut c = std::process::Command::new("curl");
            c.args(["-s", "-f", "-m", "20", "-d", &seal(&secret, &address), &format!("https://ntfy.sh/{}", beacon_topic(&secret))])
                .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            // Windows' curl checks the certificate's revocation, which fails while the network is still coming up.
            #[cfg(windows)]
            c.arg("--ssl-no-revoke");
            #[cfg(windows)]
            ork_os::NoWindow::no_window(&mut c);
            posted &= c.status().is_ok_and(|s| s.success());
        }
        std::thread::sleep(Duration::from_secs(if posted { 6 * 3600 } else { 30 }));
        // ponytail: the address is posted again only while the tunnel still has it.
        let current = TUNNEL.lock().unwrap().as_ref().and_then(|(_, u)| u.lock().unwrap().clone());
        if current.as_deref() != Some(address.as_str()) {
            return;
        }
    });
}

/// Own (owner request 2026-11-29, BUGS #417): Orkestri opens when the person signs in to the computer, so Wire answers
/// again after a restart. Windows: the `Run` key of the user; Linux: `~/.config/autostart/orkestri.desktop`.
#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

pub fn starts_with_computer() -> bool {
    #[cfg(windows)]
    {
        let mut c = std::process::Command::new("reg");
        c.args(["query", RUN_KEY, "/v", "Orkestri"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        ork_os::NoWindow::no_window(&mut c);
        c.status().is_ok_and(|s| s.success())
    }
    #[cfg(not(windows))]
    autostart_file().is_some_and(|f| f.is_file())
}

#[cfg(not(windows))]
fn autostart_file() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".config/autostart/orkestri.desktop"))
}

pub fn start_with_computer(on: bool) -> Result<(), String> {
    // An AppImage runs from a temporary mount: the file itself is what starts again.
    let exe = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).map_or_else(std::env::current_exe, Ok).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        let mut c = std::process::Command::new("reg");
        let value = format!("\"{}\"", exe.display());
        if on { c.args(["add", RUN_KEY, "/v", "Orkestri", "/t", "REG_SZ", "/d", &value, "/f"]); } else { c.args(["delete", RUN_KEY, "/v", "Orkestri", "/f"]); }
        c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        ork_os::NoWindow::no_window(&mut c);
        c.status().map_err(|e| e.to_string()).and_then(|s| if s.success() { Ok(()) } else { Err(format!("reg {s}")) })
    }
    #[cfg(not(windows))]
    {
        let file = autostart_file().ok_or("no HOME")?;
        if !on { return std::fs::remove_file(&file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(|e| e.to_string()); }
        std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&file, format!("[Desktop Entry]\nType=Application\nName=Orkestri\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\n", exe.display())).map_err(|e| e.to_string())
    }
}

/// Own (BUGS #316): the one QR code's address: the public one, the home one inside it (`lan`) for the phone app to try
/// first when it is home.
pub fn pairing(public: &str, lan: Option<&str>, code: &str) -> String {
    match lan {
        Some(lan) => format!("{public}/?k={code}&lan={lan}"),
        None => format!("{public}/?k={code}"),
    }
}

/// As Orkestri closes: the tunnel ends with it.
pub fn stop() {
    tunnel(false);
}

/// Paints a QR code of `text` filling `rect` (square), dark on white with its quiet margin.
pub fn qr(ui: &egui::Ui, rect: egui::Rect, text: &str) {
    let Ok(code) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else { return };
    let n = code.size();
    let cell = rect.width() / (n + 8) as f32;
    ui.painter().rect_filled(rect, 6.0, egui::Color32::WHITE);
    for y in 0..n {
        for x in 0..n {
            if code.get_module(x, y) {
                let at = rect.min + egui::vec2((x + 4) as f32 * cell, (y + 4) as f32 * cell);
                ui.painter().rect_filled(egui::Rect::from_min_size(at, egui::vec2(cell + 0.5, cell + 0.5)), 0.0, egui::Color32::BLACK);
            }
        }
    }
}

/// Wrong codes lately (from where, when), to refuse guessing. Own (owner request 2026-11-27, BUGS #366): by address
/// (away from home the tunnel's `CF-Connecting-IP`), so one guesser does not lock out the person's own new device.
static FAILS: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

/// Own (owner request 2026-11-27, BUGS #366): the devices let in, each by a token of its own (its sha256 kept in
/// preference `wireDevices`, at most `MAX_DEVICES`); the code only pairs a new one. Mirrored here each frame.
static DEVICES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
pub const MAX_DEVICES: usize = 4; // Own (owner 2026-12-11, BUGS #550): phone, tablet and two more.

/// What a device is called in Settings › Wire, from its browser's User-Agent: the Android model, iPhone or iPad, or
/// the system.
pub fn device_name(ua: &str) -> String {
    if let Some(rest) = ua.split("Android").nth(1) {
        let model = rest.split(';').nth(1).map(|m| m.split([')']).next().unwrap_or(m).split(" Build").next().unwrap_or(m).trim()).filter(|m| !m.is_empty() && *m != "K" && !m.starts_with("wv"));
        return model.map_or("Android".to_owned(), |m| format!("Android · {m}"));
    }
    ["iPad", "iPhone", "Windows", "Mac OS", "Linux"].iter().find(|s| ua.contains(*s)).map_or("Navegador".to_owned(), |s| s.replace("Mac OS", "Mac").to_string())
}

/// A new access code: 10 letters and digits.
pub fn new_code() -> String {
    ork_ext::new_id().replace('-', "").chars().take(10).collect::<String>().to_uppercase()
}

/// Each frame: the server follows the switch; the queued asks are answered; a picture asked for is taken.
pub fn frame(app: &mut App, ui: &egui::Ui) {
    let _ = CONTEXT.set(ui.ctx().clone());
    let p = &app.store.state.preferences;
    // Own (BUGS #627): the port and the tunnel serve the phone and the workspaces shared with other computers.
    let phone = p["wireEnabled"] == true;
    let on = phone || crate::coop::is_open();
    PHONE.store(phone, Relaxed);
    *CODE.lock().unwrap() = p["wireCode"].as_str().unwrap_or_default().to_owned();
    match p["wireBeaconKey"].as_str().filter(|k| !k.is_empty()) {
        Some(k) => *BEACON_KEY.lock().unwrap() = k.to_owned(),
        None if phone => {
            let _ = app.store.set_preferences(json!({ "wireBeaconKey": ork_ext::new_id().replace('-', "") }));
            return;
        }
        None => {}
    }
    let p = &app.store.state.preferences;
    // Own (BUGS #538): a device's last tokens (one per address of this PC it reached) all let it in.
    *DEVICES.lock().unwrap() = p["wireDevices"].as_array().into_iter().flatten().flat_map(|d| {
        let id = d["id"].as_str().unwrap_or_default();
        d["hashes"].as_array().cloned().unwrap_or_else(|| vec![d["hash"].clone()]).into_iter()
            .filter_map(move |h| Some((id.to_owned(), h.as_str()?.to_owned())))
    }).collect();
    let running = RUNNING.lock().unwrap().is_some();
    if on && !running {
        start();
    } else if !on && running
        && let Some(stop) = RUNNING.lock().unwrap().take() {
            stop.store(true, Relaxed);
        }
    // After the port: the tunnel is told which one.
    tunnel(on && RUNNING.lock().unwrap().is_some());
    let jobs = std::mem::take(&mut *JOBS.lock().unwrap());
    for job in jobs {
        let answer = answer(app, ui, &job);
        let _ = job.reply.send(answer);
    }
    shoot(ui);
    for (id, tell) in std::mem::take(&mut *PORTAL_SHOTS.lock().unwrap()) {
        let path = std::env::temp_dir().join(format!("ork-wire-portal-{}.png", ork_ext::new_id()));
        crate::portal_ops::serve(&id, crate::portal_ops::Step::Shot(path.clone()), move |r| {
            let reply = match r {
                Ok(_) => std::fs::read(&path).map(|b| (200, "image/png", b)).unwrap_or((500, "text/plain", b"no picture".to_vec())),
                Err(e) => (404, "text/plain", e.into_bytes()),
            };
            let _ = std::fs::remove_file(&path);
            let _ = tell.send(reply);
        });
    }
}

/// The picture: asked of the window once someone waits for one; it goes to everyone waiting, as JPEG.
fn shoot(ui: &egui::Ui) {
    if SHOTS.lock().unwrap().is_empty() || SHOT_ASKED.swap(true, Relaxed) {
        return;
    }
    let taken = egui::ScreenshotCallback::new(|image| {
        let [w, h] = image.size;
        let rgb: Vec<u8> = image.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
        let mut jpeg = vec![];
        if let Some(img) = image::RgbImage::from_raw(w as u32, h as u32, rgb) {
            let img = if w > 1600 { image::imageops::resize(&img, 1600, (h * 1600 / w) as u32, image::imageops::FilterType::Triangle) } else { img };
            let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 70).encode_image(&img);
        }
        *LAST_SHOT.lock().unwrap() = Some((Instant::now(), jpeg.clone()));
        for waiting in std::mem::take(&mut *SHOTS.lock().unwrap()) {
            let _ = waiting.send((200, "image/jpeg", jpeg.clone()));
        }
        SHOT_ASKED.store(false, Relaxed);
    });
    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(taken));
    ui.ctx().request_repaint();
}

fn ok(v: Value) -> Reply {
    (200, "application/json", v.to_string().into_bytes())
}

/// An ask answered on the window's thread.
fn answer(app: &mut App, ui: &egui::Ui, job: &Job) -> Reply {
    use crate::simple::agents::status;
    let query = |k: &str| job.query.split('&').find_map(|kv| kv.strip_prefix(&format!("{k}="))).map(decode).unwrap_or_default();
    match job.path.as_str() {
        "/api/terminals" => {
            // Own (BUGS #658): the workspace the phone is on stays open on its computer while only its terminals are shown.
            crate::coop::look(&query("ws"));
            let mut out = vec![];
            // One of another computer only while it is open: closed, its terminals would read as stopped, and so as done.
            for w in app.store.state.workspaces.iter().filter(|w| crate::coop::current(w)) {
                let links = crate::canvas::links_of(w);
                for n in w["nodes"].as_array().into_iter().flatten() {
                    let t = &n["content"]["terminal"];
                    if t["id"].as_str().is_none() {
                        continue;
                    }
                    let mut row = terminal_of(app, ui, t);
                    row["workspace"] = w["name"].clone();
                    row["workspaceId"] = w["id"].clone();
                    row["card"] = n["id"].clone();
                    row["by"] = json!(caller_of(w, &links, t));
                    out.push(row);
                }
            }
            ok(json!(out))
        }
        // Own (BUGS #335): the workspaces, the card kinds the phone can make (with their size, for its own copy) and the version.
        "/api/workspaces" => {
            // Own (BUGS #658): one of another computer with that computer's name, as the PC's list calls it.
            let all = &app.store.state.workspaces;
            let host = |w: &Value| crate::coop::computer(w).map(|c| crate::coop::called(&app.store.state.preferences["coopNames"], all, c));
            let list: Vec<Value> = all.iter().filter(|w| w["readOnly"] != true).map(|w| json!({ "id": w["id"], "name": w["name"],
                "active": w["id"].as_str() == app.active_id(), "cards": w["nodes"].as_array().map_or(0, Vec::len), "host": host(w), "offline": w["coop"]["online"] == false, "off": w["isUnloaded"] == true })).collect();
            let kinds: Vec<Value> = PHONE_KINDS.iter().filter_map(|(kind, name)| {
                let ((w, h), _) = crate::cards::create(app, kind, &json!({ "id": "" }))?;
                Some(json!({ "kind": kind, "name": name, "w": w, "h": h }))
            }).collect();
            // Own (owner request 2026-11-27, BUGS #336): a terminal made on the phone starts from one of the presets the
            // desktop's dialog offers (an agent or the shell).
            let presets: Vec<Value> = presets(app).iter().map(|p| json!({ "id": p["id"], "name": p["name"], "agent": agent_of(p) })).collect();
            ok(json!({ "workspaces": list, "kinds": kinds, "presets": presets, "version": crate::settings::about::version() }))
        }
        "/api/workspace" => {
            let id = query("id");
            let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"] == id.as_str() && w["readOnly"] != true).cloned() else {
                return (404, "text/plain", b"no workspace".to_vec());
            };
            // Own (BUGS #658): one of another computer comes when it is looked at: until then there is nothing to show.
            crate::coop::look(&id);
            if ws["coop"]["opened"] == false {
                return ok(json!({ "opening": true }));
            }
            let snap = snapshot(&ws, &mut |n| live(app, ui, &id, n));
            if snap["etag"] == query("etag").as_str() {
                return ok(json!({ "unchanged": true, "etag": snap["etag"] }));
            }
            ok(snap)
        }
        // Own (BUGS #366): a device paired by the code: a token of its own, unless two are in already.
        // Own (owner report 2026-11-30, BUGS #444: from 5G to Wi-Fi the app asked for the QR again): the phone app names
        // itself (`client`, its own id); the same app pairing again (another address of this PC, the tunnel's new one,
        // a lost cookie) is the same device, its token replaced, not one more of the two.
        "/internal/pair" => {
            let mut list = app.store.state.preferences["wireDevices"].as_array().cloned().unwrap_or_default();
            let client = job.body["client"].as_str().unwrap_or_default();
            let name = device_name(job.body["ua"].as_str().unwrap_or_default());
            // A pairing made before the app named itself (no client, or the address it came from: BUGS #538, the app's id
            // was never read), from this same model, is taken over (it was this phone).
            let legacy = |d: &Value| d["client"].as_str().is_none_or(|c| c.parse::<IpAddr>().is_ok());
            let same = (!client.is_empty()).then(|| list.iter().position(|d| d["client"] == client)
                .or_else(|| list.iter().position(|d| legacy(d) && d["name"] == name.as_str()))).flatten();
            if same.is_none() && list.len() >= MAX_DEVICES {
                return (409, "text/plain", b"full".to_vec());
            }
            let token = format!("{}{}", ork_ext::new_id().replace('-', ""), ork_ext::new_id().replace('-', ""));
            let hash = ork_ext::sha256_hex(token.as_bytes());
            let id = match same {
                Some(i) => {
                    // Own (BUGS #538): its tokens of the other addresses (home, tunnel, overlay) stay good: the last 4.
                    let mut hashes = list[i]["hashes"].as_array().cloned().unwrap_or_else(|| vec![list[i]["hash"].clone()]);
                    hashes.push(json!(hash));
                    list[i]["hashes"] = json!(hashes[hashes.len().saturating_sub(4)..]);
                    list[i]["hash"] = json!(hash);
                    list[i]["at"] = json!(ork_store::iso_now());
                    list[i]["client"] = json!(client);
                    list[i]["id"].as_str().unwrap_or_default().to_owned()
                }
                None => {
                    let id = ork_ext::new_id();
                    list.push(json!({ "id": id, "hash": hash, "name": name, "at": ork_store::iso_now(), "client": client }));
                    id
                }
            };
            let _ = app.store.set_preferences(json!({ "wireDevices": list }));
            DEVICES.lock().unwrap().push((id, hash));
            ok(json!({ "token": token }))
        }
        // Own (BUGS #378): the portal's page loaded again on the PC.
        "/api/portal-reload" => {
            let id = job.body["id"].as_str().unwrap_or_default();
            if crate::webview::act(id, crate::webview::Act::Reload) { ok(json!({ "ok": true })) } else { (404, "text/plain", b"the portal's page is not open on the PC".to_vec()) }
        }
        "/internal/forget" => {
            let id = job.body["id"].as_str().unwrap_or_default();
            let list: Vec<Value> = app.store.state.preferences["wireDevices"].as_array().into_iter().flatten().filter(|d| d["id"] != id).cloned().collect();
            let _ = app.store.set_preferences(json!({ "wireDevices": list }));
            DEVICES.lock().unwrap().retain(|(d, _)| d != id);
            ok(json!({ "ok": true }))
        }
        // Own (owner request 2026-11-27, BUGS #364): the phone's groups are the canvas's (Agrupar): read from every
        // workspace, written back with `group.restore`.
        "/api/groups" => match job.body.as_array() {
            None => ok(canvas_groups(app)),
            Some(list) => match save_groups(app, list) {
                Ok(()) => ok(canvas_groups(app)),
                Err(e) => (400, "text/plain", e.into_bytes()),
            },
        },
        "/api/ops" => {
            let ws_id = job.body["workspace"].as_str().unwrap_or_default().to_owned();
            if !app.store.state.workspaces.iter().any(|w| w["id"] == ws_id.as_str() && w["readOnly"] != true) {
                return (404, "text/plain", b"no workspace".to_vec());
            }
            let (mut ids, mut errors) = (serde_json::Map::new(), vec![]);
            for (i, raw) in job.body["ops"].as_array().into_iter().flatten().take(200).enumerate() {
                // The workspace as the ops before this one left it.
                let ws = app.store.state.workspaces.iter().find(|w| w["id"] == ws_id.as_str()).cloned().unwrap_or_default();
                let done = check(raw, &ws).and_then(|op| apply(app, &ws, op, &mut ids));
                if let Err(e) = done.map_err(crate::coop::in_words) {
                    errors.push(json!({ "at": i, "error": e }));
                }
            }
            let ws = app.store.state.workspaces.iter().find(|w| w["id"] == ws_id.as_str()).cloned().unwrap_or_default();
            ok(json!({ "ids": ids, "errors": errors, "snapshot": snapshot(&ws, &mut |n| live(app, ui, &ws_id, n)) }))
        }
        "/api/screen" => {
            let id = query("id");
            let lines: Vec<String> = app.terminals.manager.as_ref().and_then(|g| g.logical_lines(&id, 300)).unwrap_or_default()
                .into_iter().map(|l| l.text.trim_end().to_owned()).collect();
            // Own (owner report 2026-11-27, BUGS #337): the agent's own input box (Claude Code's suggestion in it, Codex's
            // field) is not the conversation: cut as the docked bar covers it.
            let mut lines = lines;
            if let Some((top, bottom)) = crate::terminal_view::agent_input_rows(&lines, &program_of(app, &id)) {
                lines.drain(top..=bottom);
            }
            let start = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
            // Own (BUGS #317): whether it works now, for the page's "pensando…".
            let working = status(app, ui.ctx(), &id) == crate::simple::agents::Mark::Working;
            // Own (BUGS #330): the question it waits on, as buttons.
            let menu = menu_of(app, &id).map(|m| json!({ "question": m.question, "at": m.at,
                "choices": m.choices.iter().map(|c| json!({ "label": c.0, "detail": c.1 })).collect::<Vec<_>>() }));
            // Own (BUGS #665): the panel its agent keeps over it (`orkestri mod`).
            let panel = app.store.state.workspaces.iter().find_map(|w| {
                let t = w["nodes"].as_array()?.iter().map(|n| &n["content"]["terminal"]).find(|t| t["id"] == id.as_str())?;
                Some(panel(app, w["id"].as_str()?, t))
            });
            // Own (BUGS #489): its sub-agents and background shells, as the desktop's tasks tab lists them.
            ok(json!({ "lines": lines[start..], "working": working, "menu": menu, "tasks": crate::tasks::for_phone(&id), "mod": panel }))
        }
        // Own (owner request 2026-12-02, BUGS #491): a sub-agent or background shell stopped from the phone.
        "/api/task-stop" => {
            let (id, task) = (job.body["id"].as_str().unwrap_or_default(), job.body["task"].as_str().unwrap_or_default());
            if crate::tasks::stop_by_id(app, id, task) { ok(json!({ "ok": true })) } else { (404, "text/plain", b"no such task".to_vec()) }
        }
        "/api/choose" => {
            let (id, pick) = (job.body["id"].as_str().unwrap_or_default(), job.body["pick"].as_u64().unwrap_or(u64::MAX) as usize);
            if let Some(p) = recruit_of(app, id) {
                return match crate::recruits::Answer::ALL.get(pick) {
                    Some(a) => { p.answer(*a); ok(json!({ "ok": true })) }
                    None => (409, "text/plain", b"no question".to_vec()),
                };
            }
            match (menu_of(app, id), app.terminals.manager.as_ref()) {
                (Some(m), Some(manager)) if pick < m.choices.len() => {
                    crate::terminal_view::choose(manager, id, m.at, pick, job.body["text"].as_str().map(str::to_owned));
                    ok(json!({ "ok": true }))
                }
                _ => (409, "text/plain", b"no question".to_vec()),
            }
        }
        "/api/send" => {
            let (id, text) = (job.body["id"].as_str().unwrap_or_default(), job.body["text"].as_str().unwrap_or_default());
            let prompt = match job.body["parts"].as_array() {
                Some(parts) => match delivery(parts) {
                    Ok(d) => d,
                    Err(e) => return (400, "text/plain", e.into_bytes()),
                },
                None => text.to_owned(),
            };
            if prompt.trim().is_empty() {
                return (400, "text/plain", b"empty".to_vec());
            }
            match app.store.call("prompter.deliver", vec![json!(id), json!(prompt), json!([{ "kind": "text", "text": prompt }])]) {
                Ok(_) => ok(json!({ "ok": true })),
                Err(e) => (500, "text/plain", crate::coop::in_words(e).into_bytes()),
            }
        }
        // Own (BUGS #341): the Lead's `@` tree: workspaces, their terminals, what each is connected to.
        "/api/tree" => ok(crate::lead::tree(app)),
        // Own (owner request 2026-11-28, BUGS #383): the PC's themes, for the phone's own choice in Ajustes.
        "/api/themes" => ok(crate::themes::for_phone(app)),
        // Own (BUGS #674): 24/7 on or off, a note taken off, and the answer to what the Lead wants to do.
        "/api/lead/state" => {
            let mut c = crate::lead_ai::Choice::of(&app.store.state.preferences);
            if let Some(on) = job.body["always"].as_bool() {
                c.always = on;
                if let Err(e) = app.store.call("preferences.set", vec![json!({ "leadAi": c.json() })]) { return (500, "text/plain", e.into_bytes()); }
            }
            if let Some(i) = job.body["drop"].as_u64() { crate::lead_agent::drop_note(i as usize); }
            if let Some(n) = job.body["act"].as_u64() { crate::lead_agent::settle(n, job.body["yes"] == true); }
            ok(json!({ "always": c.always, "by": c.by(), "notes": crate::lead_agent::notes() }))
        }
        "/api/lead" if !job.body.is_null() => {
            let list = crate::lead::maestros(&app.store.state.workspaces);
            let picked: Vec<String> = job.body["to"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
            let marks: Vec<usize> = (0..list.len()).filter(|&i| picked.contains(&list[i].terminal)).collect();
            // BUGS #331: the phone's chips are what the Lead looks at; it sends only when asked to.
            let text = crate::lead::with_marks(job.body["text"].as_str().unwrap_or_default(), &list, &marks);
            if text.trim().is_empty() || list.is_empty() {
                return (400, "text/plain", b"empty".to_vec());
            }
            crate::lead::send(app, &list, &text);
            ok(json!({ "ok": true }))
        }
        "/api/lead" => {
            use crate::lead_agent::{Phase, Stand};
            let english = app.texts.english;
            let out: Vec<Value> = crate::lead_agent::rounds().iter().map(|r| {
                let (phase, text) = match &r.phase {
                    Phase::Off => ("off", ""),
                    Phase::Thinking => ("summing", ""),
                    Phase::Done(t) => ("done", t.as_str()),
                    Phase::Failed(e) => ("failed", e.as_str()),
                };
                // Own (BUGS #674): what it did or wants to do, in words; `asks`: the phone may answer too.
                let acts: Vec<Value> = r.acts.iter().map(|a| json!({ "n": a.n, "words": crate::lead::in_words(english, a), "text": a.text, "asks": a.stand == Stand::Asks, "bad": matches!(a.stand, Stand::Failed(_)) })).collect();
                json!({ "n": r.n, "asked": r.asked, "names": r.names, "by": r.by, "phase": phase, "answer": text, "acts": acts })
            }).collect();
            ok(json!(out))
        }
        // A tap: a click at that fraction of the window.
        "/api/tap" => {
            let size = ui.ctx().content_rect().size();
            let (fx, fy) = (job.body["x"].as_f64().unwrap_or(-1.0) as f32, job.body["y"].as_f64().unwrap_or(-1.0) as f32);
            if !(0.0..=1.0).contains(&fx) || !(0.0..=1.0).contains(&fy) {
                return (400, "text/plain", b"outside".to_vec());
            }
            let pos = egui::pos2(fx * size.x, fy * size.y);
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            crate::native_window::inject(vec![egui::Event::PointerMoved(pos), button(true), button(false)]);
            ok(json!({ "ok": true }))
        }
        // Text typed into what has the keyboard, then Enter when asked.
        "/api/type" => {
            let mut events = vec![egui::Event::Text(job.body["text"].as_str().unwrap_or_default().to_owned())];
            if job.body["enter"] == true {
                let key = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
                events.extend([key(true), key(false)]);
            }
            crate::native_window::inject(events);
            ok(json!({ "ok": true }))
        }
        _ => (404, "text/plain", b"not found".to_vec()),
    }
}

/// Own (BUGS #335): the kinds the phone's "Criar" makes, named as the canvas's menus name them (an off module's are left
/// out by `cards::create`). Not here: a file and a program's window (picked on the computer), a service's block.
pub(crate) const PHONE_KINDS: [(&str, &str); 16] = [("terminal", "Terminal"), ("stickyNote", "Nota"), ("checklist", "Checklist"), ("tasks", "Tarefas"),
    ("calendar", "Calendário"), ("portal", "Portal"), ("textBlock", "Texto"), ("board", "Desenho"), ("fileTree", "Pasta"), ("notebookCell", "Notebook"),
    ("git", "Git"), ("apiClient", "API"), ("imageFlow", "Imagens"), ("sketch", "Esboço"), ("bot", "Bot"), ("device", "Celular")];

/// Own (BUGS #335): a terminal as the phone lists it: its state ("ask" while a question waits on its screen), that state in
/// words, and the last lines of its screen with words.
fn terminal_of(app: &App, ui: &egui::Ui, t: &Value) -> Value {
    use crate::simple::agents::{label, status};
    let id = t["id"].as_str().unwrap_or_default();
    let mark = status(app, ui.ctx(), id);
    let menu = menu_of(app, id);
    let state = if menu.is_some() { "ask".to_owned() } else { format!("{mark:?}").to_lowercase() };
    let lines: Vec<String> = app.terminals.manager.as_ref().and_then(|g| g.logical_lines(id, 60)).unwrap_or_default().into_iter()
        .map(|l| l.text.trim_end().to_owned()).filter(|l| !l.trim().is_empty()).collect();
    // Own (owner request 2026-11-27, BUGS #379): enough for the conversation the phone's canvas shows in the card.
    let tail = &lines[lines.len().saturating_sub(40)..];
    // Own (BUGS #336): which agent runs in it (its icon on the phone): Claude Code, Codex, or a shell.
    let agent = agent_of(t);
    json!({ "id": id, "name": t["name"], "maestro": t["isManager"] == true, "off": t["isUnloaded"] == true, "state": state, "label": label(app, mark), "tail": tail, "agent": agent, "color": t["color"],
        // Own (BUGS #339): the choices, as the Android app's notification buttons.
        "choices": menu.as_ref().map(|m| m.choices.iter().map(|c| c.0.clone()).collect::<Vec<_>>()),
        "question": menu.and_then(|m| m.question.iter().rev().find(|l| !l.trim().is_empty()).cloned()) })
}

/// Own (owner request 2026-12-28, BUGS #668: "os terminais recrutados aparecem colapsados dentro do que manda"): the
/// terminal that called `t` and is still linked to it. One called before that was kept (`recruitedBy`) is under the only
/// Maestro it is linked to.
fn caller_of(ws: &Value, links: &[(String, String, String)], t: &Value) -> Option<String> {
    let id = t["id"].as_str()?;
    let terminal = |id: &str| ws["nodes"].as_array().into_iter().flatten().map(|n| &n["content"]["terminal"]).find(|t| t["id"] == id);
    let near: Vec<&Value> = links.iter().filter_map(|(_, a, b)| if a == id { Some(b) } else if b == id { Some(a) } else { None }).filter(|o| *o != id).filter_map(|o| terminal(o)).collect();
    if let Some(by) = t["recruitedBy"].as_str() {
        return near.iter().any(|n| n["id"] == by).then(|| by.to_owned());
    }
    let mut leads = near.iter().filter(|n| n["isManager"] == true && t["isManager"] != true).filter_map(|n| n["id"].as_str());
    let first = leads.next()?;
    leads.all(|l| l == first).then(|| first.to_owned())
}

/// Own (owner request 2026-12-28, BUGS #665: "mods funcionando no celular tbm"): the panel terminal `t` shows (its own or
/// its role's), for the phone's page to draw; `shown`: whether the PC shows it now or the person put it away there.
fn panel(app: &App, ws: &str, t: &Value) -> Value {
    let panel = crate::cards::terminal::panel_of(app, ws, t);
    if !panel.is_object() {
        return Value::Null;
    }
    let mut out = crate::mod_view::for_phone(&panel);
    out["shown"] = json!(t["modHidden"] != true);
    out
}

/// Own (BUGS #335): what the phone's copy of card `n` holds that its node does not: a terminal's state and screen, a
/// note's text (the desktop's editor's while it is open there, else its file).
fn live(app: &mut App, ui: &egui::Ui, ws: &str, n: &Value) -> Value {
    match n["content"]["kind"].as_str() {
        Some("terminal") => {
            let mut term = terminal_of(app, ui, &n["content"]["terminal"]);
            term["chat"] = recent_chat(app, ws, n["content"]["terminal"]["id"].as_str().unwrap_or_default());
            term["mod"] = panel(app, ws, &n["content"]["terminal"]);
            json!({ "term": term })
        }
        Some("stickyNote") => {
            let id = n["id"].as_str().unwrap_or_default();
            if let Some(e) = app.editors.open.get(id).filter(|e| e.loaded) {
                return json!({ "text": e.text });
            }
            // Own (BUGS #336): a big canvas froze the PC for seconds a poll (each note.read parses the whole workspace):
            // the texts are kept here, a few read again per poll (`READS`), each at most every 30 s, and one an agent
            // wrote is forgotten at once (`forget`, from note.onChanged).
            // ponytail: a stale text may show up to 30 s after a desktop edit closes; a per-note file watch is the upgrade.
            let mut cache = NOTES.lock().unwrap();
            let fresh = cache.get(id).filter(|(at, _)| at.elapsed() < Duration::from_secs(30)).map(|(_, t)| t.clone());
            let text = match fresh {
                Some(t) => t,
                None if READS.load(Relaxed) > 0 => {
                    READS.fetch_sub(1, Relaxed);
                    let t = app.store.call("note.read", vec![json!(ws), json!(id)]).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                    cache.insert(id.to_owned(), (Instant::now(), t.clone()));
                    t
                }
                None => cache.get(id).map(|(_, t)| t.clone()).unwrap_or_default(),
            };
            json!({ "text": text })
        }
        _ => json!({}),
    }
}

/// Own (owner request 2026-12-09, BUGS #540): a terminal's last messages as its chat mode shows them (`chat.read`: the
/// agent's own transcript and the chat's), for its card on the phone's canvas. Read again at most every 5 s, and at most
/// `CHAT_READS` terminals a snapshot (a chat file holds the whole history).
fn recent_chat(app: &mut App, ws: &str, id: &str) -> Value {
    // One of another computer (BUGS #658): the window does not wait for it, and the phone reads its screen instead.
    if crate::coop::of(id).is_some() {
        return Value::Null;
    }
    let mut cache = CHATS.lock().unwrap();
    let kept = cache.get(id).map(|(at, v)| (at.elapsed() < Duration::from_secs(5), v.clone()));
    if let Some((true, v)) = kept {
        return v;
    }
    if CHAT_READS.load(Relaxed) == 0 {
        return kept.map_or(Value::Null, |(_, v)| v);
    }
    CHAT_READS.fetch_sub(1, Relaxed);
    let messages = app.store.call("chat.read", vec![json!(ws), json!(id)]).ok().and_then(|c| c["messages"].as_array().cloned()).unwrap_or_default();
    let last = json!(messages[messages.len().saturating_sub(16)..].iter()
        .map(|m| json!({ "role": m["role"], "text": m["text"].as_str().unwrap_or_default().chars().take(800).collect::<String>() })).collect::<Vec<_>>());
    cache.insert(id.to_owned(), (Instant::now(), last.clone()));
    last
}

static CHATS: Mutex<std::collections::BTreeMap<String, (Instant, Value)>> = Mutex::new(std::collections::BTreeMap::new());
static CHAT_READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The notes' texts as last read (when), and how many more this snapshot may read.
static NOTES: Mutex<std::collections::BTreeMap<String, (Instant, String)>> = Mutex::new(std::collections::BTreeMap::new());
static READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Own (BUGS #336): notes whose file changed: read again next time.
pub fn forget(ids: &[String]) {
    let mut cache = NOTES.lock().unwrap();
    ids.iter().for_each(|id| drop(cache.remove(id)));
}

/// Own (BUGS #335): the phone's copy of workspace `ws`: the cards the canvas shows (not a stack's pages or a band's
/// members), each with its frame, title and what the phone shows of it (`card`, `live`), the links between two of them,
/// and an etag of it all.
fn snapshot(ws: &Value, live: &mut dyn FnMut(&Value) -> Value) -> Value {
    READS.store(4, Relaxed);
    CHAT_READS.store(3, Relaxed);
    let nodes = ws["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let held: Vec<&Value> = nodes.iter().filter(|n| matches!(n["content"]["kind"].as_str(), Some("band" | "noteStack")))
        .flat_map(|h| h["content"][h["content"]["kind"].as_str().unwrap_or_default()]["memberNodeIds"].as_array().into_iter().flatten()).collect();
    let shown: Vec<&Value> = nodes.iter().filter(|n| !held.contains(&&n["id"])).collect();
    let cards: Vec<Value> = shown.iter().map(|n| {
        let mut c = card(n);
        if let (Some(c), Value::Object(more)) = (c.as_object_mut(), live(n)) {
            c.extend(more);
        }
        c
    }).collect();
    // A link's ends as the cards' ids (a terminal's link names its terminal's id); one to a group, a drawing or an area is
    // not shown.
    let card_id = |x: &str| shown.iter().find(|n| n["id"] == x || n["content"]["terminal"]["id"] == x).and_then(|n| n["id"].as_str());
    let links: Vec<Value> = crate::canvas::links_of(ws).into_iter().filter_map(|(id, a, b)| Some(json!({ "id": id, "a": card_id(&a)?, "b": card_id(&b)? }))).collect();
    // Own (owner request 2026-11-27, BUGS #380): the drawings, as the phone draws them (a line through its points scaled to
    // its box; a shape as its box).
    let drawings: Vec<Value> = ws["drawings"].as_array().into_iter().flatten().map(|d| json!({ "id": d["id"], "tool": d["tool"], "color": d["color"],
        "w": d["lineWidth"], "o": d["origin"], "s": d["size"], "os": d["originalSize"], "p": d["points"], "a": d["opacity"], "r": d["rotation"], "z": d["zIndex"] })).collect();
    let mut out = json!({ "id": ws["id"], "name": ws["name"], "generation": ws["generation"], "cards": cards, "links": links, "drawings": drawings });
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    out.to_string().hash(&mut h);
    out["etag"] = json!(format!("{:016x}", h.finish()));
    out
}

/// Own (BUGS #335): card `n` as the phone draws it: kind, frame, title and its content in words; a kind the phone does not
/// know (an extension's) by its own fields (`body_of`).
fn card(n: &Value) -> Value {
    let kind = n["content"]["kind"].as_str().unwrap_or_default();
    let (f, frame) = (&n["content"][kind], crate::canvas::Frame::of(&n["frame"]));
    let mut c = json!({ "id": n["id"], "kind": kind, "title": crate::cards::title_of(n), "x": frame.x, "y": frame.y, "w": frame.width, "h": frame.height, "z": n["zIndex"] });
    match kind {
        "terminal" | "stickyNote" => {}
        // Own (owner request 2026-12-09, BUGS #539): with its files (paths on this PC), which the phone may then fetch.
        "checklist" => c["items"] = f["items"].as_array().into_iter().flatten().map(|i| {
            let files = i["files"].as_array().cloned().unwrap_or_default();
            SHOWN_FILES.lock().unwrap().extend(files.iter().filter_map(|p| p.as_str().map(str::to_owned)));
            json!({ "id": i["id"], "text": i["text"], "done": i["done"] == true, "files": files })
        }).collect(),
        "textBlock" => c["text"] = f["text"].clone(),
        "portal" => c["text"] = f["url"].clone(),
        "fileTree" => c["text"] = f["rootPath"].clone(),
        _ => c["text"] = json!(body_of(f)),
    }
    c
}

/// Own (BUGS #335): the text of a card the phone has no drawing for: its fields that read as words (text, numbers, the
/// size of a list), "name: value" a line, 600 characters at most.
fn body_of(f: &Value) -> String {
    let mut out = String::new();
    for (k, v) in f.as_object().into_iter().flatten() {
        let v = match v {
            Value::String(s) if k != "id" && !s.trim().is_empty() && !s.starts_with(['<', '{']) && !s.starts_with("data:") => s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect(),
            Value::Number(x) => x.to_string(),
            Value::Array(a) if !a.is_empty() => format!("{} itens", a.len()),
            _ => continue,
        };
        out.push_str(&format!("{k}: {v}\n"));
    }
    out.trim_end().chars().take(600).collect()
}

/// Own (BUGS #335): a change the phone sends, checked (`check`) before it is made (`apply`).
#[derive(Debug, PartialEq)]
enum Op {
    /// `preset`: a new terminal's (BUGS #336), one of `presets`.
    Create { id: String, kind: String, x: f64, y: f64, preset: Option<String> },
    Move { id: String, x: f64, y: f64 },
    /// Own (BUGS #367): two fingers on the chosen card.
    Resize { id: String, w: f64, h: f64 },
    Delete { id: String },
    /// `temp`: the id the phone gave its copy; the answer maps it to the new card's.
    Duplicate { id: String, temp: String, x: f64, y: f64 },
    Link { a: String, b: String },
    Unlink { a: String, b: String },
    Rename { id: String, name: String },
    Note { id: String, text: String },
    Items { id: String, items: Vec<Value> },
    /// Own (owner request 2026-11-27, BUGS #380): a pen stroke drawn with a finger (canvas points), `temp` the phone's id.
    Draw { temp: String, points: Vec<[f64; 2]>, color: String, width: f64 },
    Undraw { ids: Vec<String> },
    /// Own (owner request 2026-12-28, BUGS #666): terminal `terminal` (its own id) turned on or off; none: the workspace.
    Power { terminal: Option<String>, on: bool },
    /// Own (BUGS #669): whether a terminal opens others on its own, or asks first.
    Mode { id: String, auto: bool },
}

fn is_uuid(s: &str) -> bool {
    s.len() == 36 && s.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

/// The ids of the groups folded on the phone (its own view; the canvas has no fold).
fn folded() -> Vec<String> {
    std::fs::read(wire_folder().join("grupos-fechados.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Own (BUGS #364): every workspace's canvas groups that hold a terminal, as the phone lists them: { id, name, ws,
/// terms (terminal ids), open }.
fn canvas_groups(app: &App) -> Value {
    let closed = folded();
    let mut out = vec![];
    for w in app.store.state.workspaces.iter().filter(|w| w["readOnly"] != true) {
        let nodes = w["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
        for g in w["groups"].as_array().into_iter().flatten() {
            let terms: Vec<&Value> = nodes.iter().filter(|n| n["groupId"] == g["id"] && n["content"]["kind"] == "terminal").map(|n| &n["id"]).collect();
            if terms.is_empty() {
                continue;
            }
            let id = g["id"].as_str().unwrap_or_default();
            out.push(json!({ "id": id, "name": g["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Grupo"), "ws": w["id"], "terms": terms,
                "open": !closed.iter().any(|c| c == id), "color": g["colorHex"] }));
        }
    }
    json!(out)
}

/// Own (BUGS #364): the phone's groups put on the canvases: in each workspace, each terminal in the group the phone has
/// it in (or none), names from the phone, groups it made added; other cards keep theirs. Folds kept apart.
fn save_groups(app: &mut App, list: &[Value]) -> Result<(), String> {
    if list.len() > 200 {
        return Err("too many groups".into());
    }
    let word = |v: &Value, max: usize| v.as_str().filter(|s| !s.is_empty() && s.chars().count() <= max).map(str::to_owned);
    let mut phone: Vec<(String, String, Vec<String>)> = vec![];
    for g in list {
        let (Some(id), Some(name)) = (word(&g["id"], 64), word(&g["name"], 60)) else { return Err("bad group".into()) };
        let terms: Vec<String> = g["terms"].as_array().into_iter().flatten().filter_map(|t| word(t, 100)).take(200).collect();
        phone.push((id, name.trim().to_owned(), terms));
    }
    let closed: Vec<&str> = list.iter().filter(|g| g["open"] == false).filter_map(|g| g["id"].as_str()).collect();
    let _ = std::fs::create_dir_all(wire_folder()).and_then(|_| std::fs::write(wire_folder().join("grupos-fechados.json"), json!(closed).to_string()));
    let workspaces: Vec<Value> = app.store.state.workspaces.iter().filter(|w| w["readOnly"] != true).cloned().collect();
    for w in workspaces {
        let nodes = w["nodes"].as_array().cloned().unwrap_or_default();
        let terminals: Vec<&str> = nodes.iter().filter(|n| n["content"]["kind"] == "terminal").filter_map(|n| n["id"].as_str()).collect();
        let mut groups = w["groups"].as_array().cloned().unwrap_or_default();
        let mut members = serde_json::Map::new();
        // A card keeps its group unless it is a terminal of a group the phone knows (the phone placed it, or took it
        // out): a group made on the PC after the phone last read them is left as it is.
        let known = |g: &str| phone.iter().any(|(id, ..)| id == g);
        for n in &nodes {
            if let (Some(id), Some(g)) = (n["id"].as_str(), n["groupId"].as_str()) {
                if !terminals.contains(&id) || !known(g) {
                    members.insert(id.to_owned(), json!(g));
                }
            }
        }
        let mut changed = false;
        for (id, name, terms) in &phone {
            let here: Vec<&String> = terms.iter().filter(|t| terminals.contains(&t.as_str())).collect();
            match groups.iter_mut().find(|g| g["id"] == id.as_str()) {
                Some(g) => {
                    let shown = g["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Grupo");
                    if shown != name {
                        g["name"] = json!(name);
                        changed = true;
                    }
                }
                None if !here.is_empty() => {
                    groups.push(json!({ "id": id, "name": name, "colorHex": null, "createdAt": ork_store::iso_now() }));
                    changed = true;
                }
                None => continue,
            }
            for t in here {
                members.insert(t.clone(), json!(id));
            }
        }
        let before: Vec<(&str, Option<&str>)> = nodes.iter().filter(|n| n["content"]["kind"] == "terminal").map(|n| (n["id"].as_str().unwrap_or_default(), n["groupId"].as_str())).collect();
        let moved = before.iter().any(|(id, g)| members.get(*id).and_then(Value::as_str) != *g);
        if changed || moved {
            let id = w["id"].as_str().unwrap_or_default().to_owned();
            app.store.change("group.restore", &id, vec![json!({ "groups": groups, "members": members })])?;
        }
    }
    Ok(())
}

/// Own (BUGS #335): op `op` of the phone against workspace `ws` as it is now: only the ops of the list, on cards that
/// exist (a new card's id a free UUID, its kind one of `PHONE_KINDS`), with places that are numbers and texts of bounded size.
fn check(op: &Value, ws: &Value) -> Result<Op, String> {
    let nodes = ws["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let kind_of = |id: &str| nodes.iter().find(|n| n["id"] == id).map(|n| n["content"]["kind"].as_str().unwrap_or_default().to_owned());
    let word = |k: &str, max: usize| op[k].as_str().filter(|s| !s.trim().is_empty() && s.chars().count() <= max).map(str::to_owned).ok_or(format!("bad {k}"));
    let card = |k: &str| word(k, 100).and_then(|id| kind_of(&id).map(|kind| (id, kind)).ok_or(format!("no card {k}")));
    let at = |k: &str| op[k].as_f64().filter(|v| v.is_finite() && v.abs() <= 1e7).ok_or(format!("bad {k}"));
    let only = |kind: &str, want: &str| if kind == want { Ok(()) } else { Err(format!("not a {want}")) };
    Ok(match op["op"].as_str().unwrap_or_default() {
        "create" => {
            let (id, kind) = (word("id", 36)?, word("kind", 40)?);
            if !is_uuid(&id) || kind_of(&id).is_some() {
                return Err("bad id".into());
            }
            if !PHONE_KINDS.iter().any(|(k, _)| *k == kind) {
                return Err(format!("kind {kind}"));
            }
            let preset = op["preset"].as_str().filter(|_| kind == "terminal").map(str::to_owned).filter(|p| p.len() <= 100);
            Op::Create { id, kind, x: at("x")?, y: at("y")?, preset }
        }
        "move" => Op::Move { id: card("id")?.0, x: at("x")?, y: at("y")? },
        "resize" => {
            let (w, h) = (at("w")?, at("h")?);
            if !(40.0..=8000.0).contains(&w) || !(40.0..=8000.0).contains(&h) {
                return Err("bad size".into());
            }
            Op::Resize { id: card("id")?.0, w, h }
        }
        "delete" => Op::Delete { id: card("id")?.0 },
        "duplicate" => Op::Duplicate { id: card("id")?.0, temp: word("temp", 100)?, x: at("x")?, y: at("y")? },
        name @ ("link" | "unlink") => {
            let (a, b) = (card("a")?.0, card("b")?.0);
            if a == b {
                return Err("same card".into());
            }
            if name == "link" { Op::Link { a, b } } else { Op::Unlink { a, b } }
        }
        "rename" => {
            let (id, kind) = card("id")?;
            if kind == "textBlock" {
                return Err("a text is named by its words".into());
            }
            Op::Rename { id, name: word("name", 200)?.trim().to_owned() }
        }
        "note" => {
            let (id, kind) = card("id")?;
            only(&kind, "stickyNote")?;
            Op::Note { id, text: op["text"].as_str().ok_or("bad text")?.to_owned() }
        }
        "items" => {
            let (id, kind) = card("id")?;
            only(&kind, "checklist")?;
            let list = op["items"].as_array().filter(|l| l.len() <= 500).ok_or("bad items")?;
            let had = nodes.iter().find(|n| n["id"] == id.as_str()).and_then(|n| n["content"]["checklist"]["items"].as_array()).cloned().unwrap_or_default();
            // Own (BUGS #539): an item's files are kept (a phone page without them keeps the PC's); a new one only from
            // what the phone sent to this PC.
            let files = |i: &Value| -> Result<Value, String> {
                let before = had.iter().find(|h| h["id"] == i["id"]).map_or(json!([]), |h| h["files"].clone());
                let Some(asked) = i["files"].as_array() else { return Ok(before) };
                let old: Vec<&Value> = had.iter().flat_map(|h| h["files"].as_array().into_iter().flatten()).collect();
                if asked.len() > 20 || !asked.iter().all(|f| old.contains(&f) || f.as_str().is_some_and(phone_file)) {
                    return Err("bad file".into());
                }
                Ok(json!(asked))
            };
            let items = list.iter().map(|i| match (i["id"].as_str(), i["text"].as_str()) {
                (Some(id), Some(text)) if !id.is_empty() && id.len() <= 100 && text.chars().count() <= 2000 => Ok(json!({ "id": id, "text": text, "done": i["done"] == true, "files": files(i)? })),
                _ => Err("bad item".to_owned()),
            }).collect::<Result<Vec<_>, _>>()?;
            Op::Items { id, items }
        }
        "draw" => {
            let points: Vec<[f64; 2]> = op["points"].as_array().filter(|l| (2..=4000).contains(&l.len())).ok_or("bad points")?.iter()
                .map(|p| match (p[0].as_f64(), p[1].as_f64()) { (Some(x), Some(y)) if x.abs() <= 1e7 && y.abs() <= 1e7 => Ok([x, y]), _ => Err("bad point".to_owned()) })
                .collect::<Result<_, _>>()?;
            let color = word("color", 7)?;
            if !color.starts_with('#') || color.len() != 7 || !color[1..].chars().all(|c| c.is_ascii_hexdigit()) {
                return Err("bad color".into());
            }
            let width = at("width")?;
            if !(1.0..=40.0).contains(&width) {
                return Err("bad width".into());
            }
            Op::Draw { temp: word("temp", 100)?, points, color, width }
        }
        "undraw" => {
            let ids: Vec<String> = op["ids"].as_array().filter(|l| !l.is_empty() && l.len() <= 500).ok_or("bad ids")?.iter().filter_map(|i| i.as_str().map(str::to_owned)).collect();
            if ids.iter().any(|id| !ws["drawings"].as_array().into_iter().flatten().any(|d| d["id"] == id.as_str())) {
                return Err("no drawing".into());
            }
            Op::Undraw { ids }
        }
        "power" => {
            let terminal = if op["id"].is_null() { None } else {
                let (id, kind) = card("id")?;
                only(&kind, "terminal")?;
                Some(nodes.iter().find(|n| n["id"] == id.as_str()).and_then(|n| n["content"]["terminal"]["id"].as_str().map(str::to_owned)).ok_or("no terminal")?)
            };
            Op::Power { terminal, on: op["on"].as_bool().ok_or("bad on")? }
        }
        "mode" => {
            let (id, kind) = card("id")?;
            only(&kind, "terminal")?;
            Op::Mode { id, auto: op["auto"].as_bool().ok_or("bad auto")? }
        }
        other => return Err(format!("unknown op {other}")),
    })
}

/// Own (BUGS #335): op `op` made in workspace `ws` by the store call the desktop canvas makes for it.
fn apply(app: &mut App, ws: &Value, op: Op, ids: &mut serde_json::Map<String, Value>) -> Result<(), String> {
    let w = ws["id"].as_str().unwrap_or_default().to_owned();
    let nodes = ws["nodes"].as_array().cloned().unwrap_or_default();
    let node = |id: &str| nodes.iter().find(|n| n["id"] == id).cloned().unwrap_or_default();
    let kind = |n: &Value| n["content"]["kind"].as_str().unwrap_or_default().to_owned();
    let patch = |n: &Value, fields: Value| json!({ "content": { "kind": kind(n), "patch": fields } });
    match op {
        // As the canvas's `create`: the kind's own fields with the node's id (a terminal's id is its node's), over every card.
        Op::Create { id, kind, x, y, preset } => {
            // A terminal from its preset: its name (free in the workspace), command, agent, color and icon, as the dialog makes it.
            let mut asked = json!({ "id": id });
            if let Some(p) = preset.and_then(|p| presets(app).into_iter().find(|x| x["id"] == p.as_str())) {
                let taken: Vec<String> = nodes.iter().filter_map(|n| n["content"]["terminal"]["name"].as_str().map(str::to_owned)).collect();
                asked = json!({ "id": id, "name": crate::cards::terminal::free_name(p["name"].as_str().unwrap_or("Terminal"), &taken), "command": p["command"],
                    "agentType": p["agentType"], "color": p["color"], "icon": p["icon"] });
            }
            let ((width, height), mut fields) = crate::cards::create(app, &kind, &asked).ok_or("kind is off")?;
            if fields.get("id").is_some() {
                fields["id"] = json!(id);
            }
            let z = nodes.iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
            let (stamp, k) = (ork_store::iso_now(), kind.as_str());
            let frame = crate::canvas::Frame { x: x.round(), y: y.round(), width, height }.json();
            let node = json!({ "id": id, "frame": frame, "zIndex": z, "isLocked": false, "isRedacted": false, "groupId": null,
                "createdAt": stamp, "lastModifiedAt": stamp, "content": { "kind": k, k: fields } });
            app.store.change("node.create", &w, vec![node])?;
        }
        Op::Move { id, x, y } => {
            let f = crate::canvas::Frame::of(&node(&id)["frame"]);
            app.store.change("node.setFrame", &w, vec![json!(id), crate::canvas::Frame { x: x.round(), y: y.round(), ..f }.json()])?;
        }
        Op::Resize { id, w: width, h: height } => {
            let f = crate::canvas::Frame::of(&node(&id)["frame"]);
            app.store.change("node.setFrame", &w, vec![json!(id), crate::canvas::Frame { width: width.round(), height: height.round(), ..f }.json()])?;
        }
        Op::Delete { id } => drop(app.store.change("node.deleteMany", &w, vec![json!([id])])?),
        Op::Duplicate { id, temp, x, y } => {
            app.store.change("node.duplicate", &w, vec![json!(id), json!({ "x": x.round() as i64, "y": y.round() as i64 })])?;
            let now = app.store.state.workspaces.iter().find(|x| x["id"] == w.as_str()).cloned().unwrap_or_default();
            if let Some(made) = now["nodes"].as_array().into_iter().flatten().find(|n| !nodes.iter().any(|o| o["id"] == n["id"])) {
                ids.insert(temp, made["id"].clone());
            }
        }
        Op::Link { a, b } => drop(crate::canvas::ends::connect(app, ws, &a, &b).ok_or("these two cards do not link")??),
        Op::Unlink { a, b } => {
            // The ends as links name them: a card's id, or its terminal's.
            let names = |id: &str| { let n = node(id); [n["id"].clone(), n["content"]["terminal"]["id"].clone()] };
            let (na, nb) = (names(&a), names(&b));
            let link = crate::canvas::links_of(ws).into_iter().find(|(_, x, y)| (na.contains(&json!(x)) && nb.contains(&json!(y))) || (nb.contains(&json!(x)) && na.contains(&json!(y))));
            let (link, _, _) = link.ok_or("not linked")?;
            app.store.change("connection.delete", &w, vec![json!(link)])?;
        }
        Op::Rename { id, name } => {
            let n = node(&id);
            if kind(&n) == "stickyNote" {
                app.store.change("note.rename", &w, vec![json!(id), json!(name)])?;
            } else {
                // A terminal's name is how the others call it: one taken gets a number, as on the desktop.
                let name = if kind(&n) == "terminal" { crate::cards::terminal::free_name(&name, &crate::cards::terminal::taken_names(ws, &id)) } else { name };
                app.store.change("node.patch", &w, vec![json!(id), patch(&n, json!({ "name": name }))])?;
            }
        }
        Op::Note { id, text } => {
            app.store.change("note.write", &w, vec![json!(id), json!(text)])?;
            NOTES.lock().unwrap().insert(id.clone(), (Instant::now(), text.clone()));
            // Its name from its text, as the card keeps it once a text is stored (it may not be painted on the PC).
            let n = node(&id);
            if n["content"]["stickyNote"]["hasCustomName"] != true {
                let _ = app.store.change("node.patch", &w, vec![json!(id), patch(&n, json!({ "autoName": crate::cards::sticky_note::auto_name(&text) }))]);
            }
            // The desktop's open editor of the note reads it again, as for an agent's write (unless it is typed in).
            let file = n["content"]["stickyNote"]["fileName"].clone();
            crate::cards::sticky_note::on_event(app, "note.onChanged", &json!({ "workspaceId": w, "fileName": file }));
        }
        Op::Items { id, items } => drop(app.store.change("node.patch", &w, vec![json!(id), patch(&node(&id), json!({ "items": items }))])?),
        // As the desktop's pen (drawing::model::item_from_stroke): the points relative to their box.
        Op::Draw { temp, points, color, width } => {
            let item = pen_item(&points, &color, width).ok_or("a stroke needs two points apart")?;
            app.store.change("drawing.create", &w, vec![item])?;
            let now = app.store.state.workspaces.iter().find(|x| x["id"] == w.as_str()).cloned().unwrap_or_default();
            if let Some(made) = now["drawings"].as_array().and_then(|l| l.last()) {
                ids.insert(temp, made["id"].clone());
            }
        }
        Op::Undraw { ids: list } => drop(app.store.change("drawing.deleteMany", &w, vec![json!(list)])?),
        Op::Mode { id, auto } => drop(app.store.change("node.patch", &w, vec![json!(id), patch(&node(&id), json!({ "isManager": auto }))])?),
        Op::Power { terminal, on } => {
            let (method, args) = match terminal {
                Some(t) => (if on { "terminal.reload" } else { "terminal.unload" }, vec![json!(t)]),
                None => ("workspace.setUnloaded", vec![json!(!on)]),
            };
            // One of another computer answers later: what it would refuse is said now.
            if crate::coop::remote(ws).is_some() {
                if ws["coop"]["online"] != true { return Err("coop: offline".into()); }
                let caps = serde_json::from_value(ws["coop"]["caps"].clone()).unwrap_or_default();
                ork_coop::policy::check(method, &[vec![json!(w)], args.clone()].concat(), ws, caps)?;
            }
            // It takes seconds, so it runs apart: the phone sees it done as it sees the rest.
            match app.store.change(method, &w, args) { Err(e) if e != crate::store::PENDING => return Err(e), _ => {} }
        }
    }
    Ok(())
}

/// Own (BUGS #380): a pen stroke through `points` as the desktop's draw tool stores it.
fn pen_item(points: &[[f64; 2]], color: &str, width: f64) -> Option<Value> {
    let all: Vec<[f64; 2]> = points.iter().map(|p| [p[0].round(), p[1].round()]).collect();
    if all.len() < 2 || all.iter().all(|p| *p == all[0]) {
        return None;
    }
    let min = |i: usize| all.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
    let max = |i: usize| all.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max);
    let origin = [min(0), min(1)];
    let size = [(max(0) - origin[0]).max(1.0), (max(1) - origin[1]).max(1.0)];
    Some(json!({ "tool": "pen", "color": color, "lineWidth": width, "opacity": 1, "origin": origin, "size": size, "originalSize": size,
        "points": all.iter().map(|p| [p[0] - origin[0], p[1] - origin[1]]).collect::<Vec<_>>(), "rotation": 0, "strokePattern": "solid", "textFontSize": 20, "isLocked": false }))
}

/// Whether `path` is a file the phone sent here (`upload`).
fn sent_file(path: &str) -> bool {
    std::path::Path::new(path).parent().is_some_and(|d| d == wire_folder().join("arquivos")) && !path.contains(['\r', '\n', '\x1b', '\''])
}

/// Own (BUGS #658): the files of a message to a terminal of another computer handed over to it, each part with its path
/// `there`. On the request's own thread: it waits for the other computer.
fn hand_files(body: &mut Value) -> Result<(), String> {
    let id = body["id"].as_str().unwrap_or_default().to_owned();
    for p in body["parts"].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        p.remove("there"); // said here, never by the phone
        let Some(path) = p.get("path").and_then(Value::as_str).filter(|f| sent_file(f)) else { continue };
        if let Some(there) = crate::coop::hand_file(&id, path) {
            let there = there?;
            p.insert("there".into(), json!(there));
        }
    }
    Ok(())
}

/// Own (owner request 2026-11-27, BUGS #336): the phone's message as the desktop composer delivers it (core
/// `serialize`): text; a mention of a linked card as its tag (`<orkestri-canvas-note name="X" />`); a file sent from the
/// phone (only from its folder) by its quoted path, a picture too: `prompter.deliver` refuses any part that is not text
/// (BUGS #661), as the desktop composer knows.
fn delivery(parts: &[Value]) -> Result<String, String> {
    let xml = |s: &str| s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;");
    let mut prompt = String::new();
    for p in parts.iter().take(200) {
        let piece = match p["kind"].as_str().unwrap_or_default() {
            "text" => p["text"].as_str().ok_or("bad text")?.to_owned(),
            k @ ("agent" | "note" | "portal" | "item" | "group") => {
                let name = p["name"].as_str().filter(|n| !n.trim().is_empty() && n.len() <= 200).ok_or("bad mention")?;
                format!("<orkestri-canvas-{k} name=\"{}\" />", xml(name))
            }
            "image" | "file" => {
                let path = p["path"].as_str().ok_or("bad path")?;
                if !sent_file(path) {
                    return Err("not a file sent from the phone".into());
                }
                // Own (BUGS #658): its path on the computer the terminal is of (`hand_files`).
                format!("'{}'", p["there"].as_str().unwrap_or(path))
            }
            other => return Err(format!("part {other}")),
        };
        prompt.push_str(&piece);
    }
    Ok(prompt)
}

/// Own (BUGS #336): the presets a new terminal starts from, as the desktop's dialog lists them (the active ones), the
/// plain shell last when none is one.
fn presets(app: &App) -> Vec<Value> {
    let mut list: Vec<Value> = app.store.state.preferences["agentPresets"].as_array().into_iter().flatten()
        .filter(|p| p["isActive"] != false && p["name"].is_string() && p["id"].is_string()).cloned().collect();
    if !list.iter().any(|p| p["agentType"] == "genericShell" || p["command"].as_str().is_some_and(|c| c.trim().is_empty())) {
        list.push(json!({ "id": "shell", "name": ork_store::preference_defaults::PLAIN, "command": "", "icon": "terminal", "agentType": "genericShell" }));
    }
    list
}

/// The program terminal `id` runs ("claude", "codex", ...), by its card's command.
fn program_of(app: &App, id: &str) -> String {
    let t = app.store.state.workspaces.iter().flat_map(|w| w["nodes"].as_array().into_iter().flatten())
        .map(|n| &n["content"]["terminal"]).find(|t| t["id"] == id);
    let t = t.cloned().unwrap_or_default();
    match crate::cards::terminal::dialog::program_of(t["command"].as_str().unwrap_or_default()).as_str() {
        "" if t["agentType"] == "claudeCode" => "claude".into(),
        "" if t["agentType"] == "codex" => "codex".into(),
        p => p.to_owned(),
    }
}

/// Own (owner request 2026-11-27, BUGS #336): where the phone's files land: the profile's `wire` folder.
fn wire_folder() -> std::path::PathBuf {
    crate::voice::folder().parent().map(|p| p.join("wire")).unwrap_or_else(|| std::env::temp_dir().join("orkestri-wire"))
}

/// A file name the phone gave, kept to letters, digits, `.`, `-` and `_` (80 at most), never a path.
fn safe_name(name: &str) -> String {
    let s: String = name.rsplit(['/', '\\']).next().unwrap_or_default().chars()
        .map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
    let s = s.trim_start_matches('.').chars().rev().take(80).collect::<String>().chars().rev().collect::<String>();
    if s.is_empty() { "arquivo".into() } else { s }
}

fn stamp() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Own (BUGS #539): the files of checklist items the phone was shown, which it may fetch (`/api/img`).
static SHOWN_FILES: Mutex<std::collections::BTreeSet<String>> = Mutex::new(std::collections::BTreeSet::new());

/// Own (BUGS #539): a picture the phone put in a checklist (`/api/upload?keep=1`): kept, never pruned.
fn phone_file(path: &str) -> bool {
    !path.contains("..") && std::path::Path::new(path).starts_with(wire_folder().join("imagens"))
}

/// Own (BUGS #539): a checklist item's picture, for the phone: only one it was shown or sent.
fn picture(query: &str) -> Reply {
    let path = query.split('&').find_map(|kv| kv.strip_prefix("path=")).map(decode).unwrap_or_default();
    if !SHOWN_FILES.lock().unwrap().contains(&path) && !phone_file(&path) {
        return (403, "text/plain", b"not shown".to_vec());
    }
    let kind = match path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    };
    match std::fs::metadata(&path) {
        Ok(m) if m.len() <= 30 << 20 => std::fs::read(&path).map_or((404, "text/plain", b"gone".to_vec()), |b| (200, kind, b)),
        _ => (404, "text/plain", b"gone".to_vec()),
    }
}

/// Own (BUGS #336): a photo or file sent from the phone, saved on this computer; its path goes into the message.
fn upload(query: &str, body: &[u8]) -> Reply {
    if body.is_empty() {
        return (400, "text/plain", b"empty".to_vec());
    }
    let name = query.split('&').find_map(|kv| kv.strip_prefix("name=")).map(decode).unwrap_or_default();
    let keep = query.split('&').any(|kv| kv == "keep=1");
    let dir = wire_folder().join(if keep { "imagens" } else { "arquivos" });
    let path = dir.join(format!("{}-{}", stamp(), safe_name(&name)));
    match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, body)) {
        Ok(()) => {
            if !keep {
                prune(&dir, std::time::SystemTime::now(), Some(&path));
            }
            ok(json!({ "path": path.display().to_string() }))
        }
        Err(e) => (500, "text/plain", e.to_string().into_bytes()),
    }
}

/// Own (owner request 2026-11-27, BUGS #351): what the phone sends does not pile up: a file older than 7 days goes,
/// then the oldest go while the folder holds more than 300 MB; `keep` (the one just sent) stays. Run on each upload and
/// as Wire starts.
pub(crate) fn prune(dir: &std::path::Path, now: std::time::SystemTime, keep: Option<&std::path::Path>) {
    const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
    const MOST: u64 = 300 << 20;
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, std::path::PathBuf)> = read.flatten()
        .filter_map(|e| { let m = e.metadata().ok()?; m.is_file().then(|| (m.modified().unwrap_or(now), m.len(), e.path())) }).collect();
    files.sort_by_key(|f| f.0);
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (at, len, path) in files {
        if Some(path.as_path()) == keep {
            continue;
        }
        let old = now.duration_since(at).is_ok_and(|age| age > WEEK);
        if old || total > MOST {
            if std::fs::remove_file(&path).is_ok() {
                total -= len;
            }
        }
    }
}

/// Own (BUGS #336): a recording from the phone (WAV, 16 kHz mono, made by the page) heard by the desktop's own dictation.
fn hear(body: &[u8]) -> Reply {
    if !body.starts_with(b"RIFF") {
        return (400, "text/plain", b"not a wav".to_vec());
    }
    if !crate::voice::can_hear() {
        return (409, "text/plain", "A voz não está baixada no PC (Configurações › Geral › Voz).".as_bytes().to_vec());
    }
    let wav = wire_folder().join(format!("ditado-{}.wav", stamp()));
    let heard = std::fs::create_dir_all(wire_folder()).map_err(|e| e.to_string()).and_then(|_| std::fs::write(&wav, body).map_err(|e| e.to_string()))
        .and_then(|_| crate::voice::transcribe(&wav))
        .map(|t| crate::voice::with_words(&t, &std::fs::read_to_string(crate::voice::words_file()).unwrap_or_default()));
    let _ = std::fs::remove_file(&wav);
    match heard {
        Ok(text) => ok(json!({ "text": text.trim() })),
        Err(e) => (500, "text/plain", e.into_bytes()),
    }
}


fn menu_of(app: &App, id: &str) -> Option<crate::terminal_view::Menu> {
    // Own (BUGS #669): a terminal it asks to open comes before what its screen asks.
    if let Some(p) = recruit_of(app, id) {
        let (runs, more) = p.details(app);
        return Some(crate::terminal_view::Menu { question: [runs, more, p.title(app)].into_iter().filter(|l| !l.is_empty()).collect(),
            choices: crate::recruits::Answer::ALL.iter().map(|a| (a.label(app).to_owned(), String::new())).collect(), at: 0, tab: None });
    }
    crate::terminal_view::menu_on_screen(&crate::terminal_view::View::screen_text(id, app.terminals.manager.as_ref()?))
}

fn recruit_of(app: &App, id: &str) -> Option<crate::recruits::Pending> { crate::recruits::pending(app).into_iter().find(|p| p.terminal == id) }

/// `%xx` and `+` of a query value.
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() && let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) => {
                out.push(b);
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn start() {
    prune(&wire_folder().join("arquivos"), std::time::SystemTime::now(), None);
    // ponytail: every address (an overlay's may come and go); `allowed` turns away anyone outside the overlay.
    if START_ERROR.lock().unwrap().as_ref().is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(5)) {
        return;
    }
    // Own (owner report 2026-12-23, BUGS #643): a computer whose 7787 did not open gave links nobody could enter by, and
    // said nothing.
    let listener = match listen(if local_only() { "127.0.0.1" } else { "0.0.0.0" }, &ports()) {
        Ok(l) => l,
        Err(e) => {
            *START_ERROR.lock().unwrap() = Some((Instant::now(), e));
            return;
        }
    };
    OPENED.store(listener.local_addr().map_or(0, |a| a.port()), Relaxed);
    *START_ERROR.lock().unwrap() = None;
    let _ = listener.set_nonblocking(true);
    let stop = Arc::new(AtomicBool::new(false));
    *RUNNING.lock().unwrap() = Some(stop.clone());
    std::thread::spawn(move || {
        let mut broken = 0;
        while !stop.load(Relaxed) {
            match listener.accept() {
                Ok((stream, peer)) if allowed(peer.ip()) => {
                    // Own (BUGS #627): from the internet anyone may knock: more than this at once are turned away.
                    static OPEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                    if OPEN.fetch_add(1, Relaxed) >= 256 {
                        OPEN.fetch_sub(1, Relaxed);
                        continue;
                    }
                    std::thread::spawn(move || {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(stream, peer.ip())));
                        OPEN.fetch_sub(1, Relaxed);
                    });
                }
                Ok(_) => {}
                Err(e) => {
                    // A port that broke (the network's driver went) is let go, and the next frame opens one again.
                    broken = if e.kind() == std::io::ErrorKind::WouldBlock { 0 } else { broken + 1 };
                    if broken >= 50 {
                        let mut running = RUNNING.lock().unwrap();
                        if running.as_ref().is_some_and(|r| Arc::ptr_eq(r, &stop)) { *running = None; }
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    });
}

/// One request: read, checked, answered; the connection closes after it.
/// The window's thread's answer to an internal ask (pairing, forgetting a device).
fn ask_app(path: &str, body: Value) -> Reply {
    let (tell, told) = channel();
    JOBS.lock().unwrap().push(Job { path: path.to_owned(), query: String::new(), body, reply: tell });
    wake();
    told.recv_timeout(Duration::from_secs(10)).unwrap_or((503, "text/plain", b"busy".to_vec()))
}

fn serve(mut stream: TcpStream, peer: IpAddr) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Some((method, target, headers, body)) = read(&mut stream) else { return };
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let code = CODE.lock().unwrap().clone();
    let cookie = headers.iter().find(|(k, _)| k == "cookie").map(|(_, v)| v.as_str()).unwrap_or_default();
    let given = query.split('&').find_map(|kv| kv.strip_prefix("k=")).map(decode);
    // BUGS #444: the phone app's own id (`d=`), the same whichever address of this PC it reaches.
    // Own (owner report 2026-12-09, BUGS #538): it was shadowed by the address below and never reached the pairing.
    let app_id = query.split('&').find_map(|kv| kv.strip_prefix("d=")).map(decode)
        .filter(|d| (8..=64).contains(&d.len()) && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).unwrap_or_default();
    let header = |name: &str| headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or_default();
    // Away from home every request comes through cloudflared on this computer: the address is the one it names.
    let client = if peer.is_loopback() { header("cf-connecting-ip").chars().take(64).collect::<String>() } else { peer.to_string() };
    // Own (BUGS #627): another Orkestri: its own channel, whatever the phone's code is. With the phone access off, nothing
    // else is here.
    if path == "/coop" && header("upgrade").eq_ignore_ascii_case("websocket") {
        return crate::coop::serve(stream, &header("sec-websocket-key"), &client);
    }
    if !PHONE.load(Relaxed) {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let cookie_of = |name: &str| cookie.split(';').find_map(|c| c.trim().strip_prefix(&format!("{name}=")).map(str::to_owned));
    // BUGS #366: a device is let in by its own token; the code pairs a new device (from its browser) or answers the
    // phone app's search for this PC (`/api/ping`), and nothing else.
    let device = cookie_of("ork_dev").and_then(|t| {
        let hash = ork_ext::sha256_hex(t.as_bytes());
        DEVICES.lock().unwrap().iter().find(|(_, h)| *h == hash).map(|(id, _)| id.clone())
    });
    let guessing = {
        let mut fails = FAILS.lock().unwrap();
        fails.retain(|(_, at)| at.elapsed() < Duration::from_secs(600));
        fails.iter().filter(|(from, _)| *from == client).count() >= 10
    };
    let code_ok = !guessing && !code.is_empty() && (given.as_deref() == Some(code.as_str()) || cookie_of("ork_wire").as_deref() == Some(code.as_str()));
    if given.as_deref().is_some_and(|g| g != code) {
        FAILS.lock().unwrap().push((client.clone(), Instant::now()));
    }
    let browser = header("user-agent").contains("Mozilla");
    let (mut known, mut full, mut set_cookie) = (device.is_some(), false, String::new());
    if !known && code_ok {
        if browser {
            let (status, _, body) = ask_app("/internal/pair", json!({ "ua": header("user-agent"), "client": if app_id.is_empty() { &client } else { &app_id } }));
            match serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["token"].as_str().map(str::to_owned)) {
                Some(token) if status == 200 => {
                    set_cookie = format!("Set-Cookie: ork_dev={token}; Max-Age=31536000; HttpOnly; SameSite=Strict\r\nSet-Cookie: ork_wire=; Max-Age=0; HttpOnly; SameSite=Strict\r\n");
                    known = true;
                }
                _ => full = status == 409,
            }
        } else {
            known = path == "/api/ping";
        }
    }
    // Own (BUGS #335): "Desconectar deste PC": the device is forgotten (its cookie is out of the page's reach).
    if (method.as_str(), path) == ("POST", "/api/logout") {
        if let Some(id) = &device {
            ask_app("/internal/forget", json!({ "id": id }));
        }
        set_cookie = "Set-Cookie: ork_dev=; Max-Age=0; HttpOnly; SameSite=Strict\r\nSet-Cookie: ork_wire=; Max-Age=0; HttpOnly; SameSite=Strict\r\n".into();
    }
    let reply: Reply = match (method.as_str(), path) {
        ("GET", "/") => (200, "text/html; charset=utf-8", PAGE.as_bytes().to_vec()),
        // Own (BUGS #315): installable as an app (Add to Home screen).
        ("GET", "/manifest.json") => (200, "application/manifest+json", json!({ "name": "Orkestri Wire", "short_name": "Orkestri", "start_url": "/",
            "display": "standalone", "background_color": "#14061a", "theme_color": "#14061a", "icons": [{ "src": "/icon.png", "sizes": "512x512", "type": "image/png" }] }).to_string().into_bytes()),
        ("GET", "/icon.png") => (200, "image/png", include_bytes!("../assets/orkestri-pet.png").to_vec()),
        ("POST", "/api/logout") => ok(json!({ "ok": true })),
        _ if full => (409, "text/plain", b"full".to_vec()),
        _ if !known => (401, "text/plain", b"code".to_vec()),
        // Own (BUGS #339): the tunnel's address, new each time Orkestri starts: the Android app learns it while home.
        // Own (BUGS #538): and its overlay network's (NetBird), tried last.
        // Own (BUGS #551): and the beacon key, to a paired device only (not to a code alone).
        ("GET", "/api/ping") => ok(json!({ "ok": true, "public": external().ok().flatten(), "overlay": overlay_address().map(|ip| format!("{ip}:{}", port())),
            "beacon": device.is_some().then(|| BEACON_KEY.lock().unwrap().clone()).filter(|k| !k.is_empty()) })),
        ("POST", "/api/upload") => upload(query, &body),
        ("GET", "/api/img") => picture(query),
        // Own (BUGS #352): the phone's last touches before a frozen canvas, kept for reading (200 KB at most).
        ("POST", "/api/diag") => {
            let path = wire_folder().join("diag.log");
            let mut text = std::fs::read_to_string(&path).unwrap_or_default();
            if text.len() > 200_000 { text.clear(); }
            text.push_str(&format!("{}\n", String::from_utf8_lossy(&body)));
            let _ = std::fs::create_dir_all(wire_folder()).and_then(|_| std::fs::write(&path, text));
            ok(json!({ "ok": true }))
        }
        ("POST", "/api/voice") => hear(&body),
        // Own (owner request 2026-11-27, BUGS #378): a portal's page as it is now on the PC.
        ("GET", "/api/portal-shot") => {
            let id = query.split('&').find_map(|kv| kv.strip_prefix("id=")).map(decode).unwrap_or_default();
            // Own (BUGS #658): of another computer: asked of it.
            let page = match crate::coop::page(&id) {
                Some(page) => page.map(|p| (200, "image/jpeg", p.to_vec())),
                None => {
                    let (tell, told) = channel();
                    PORTAL_SHOTS.lock().unwrap().push((id, tell));
                    wake();
                    told.recv_timeout(Duration::from_secs(8)).ok()
                }
            };
            page.unwrap_or((503, "text/plain", b"no picture".to_vec()))
        }
        ("GET", "/api/shot") => {
            let fresh = LAST_SHOT.lock().unwrap().as_ref().filter(|(at, _)| at.elapsed() < Duration::from_millis(400)).map(|(_, j)| j.clone());
            match fresh {
                Some(jpeg) => (200, "image/jpeg", jpeg),
                None => {
                    let (tell, told) = channel();
                    SHOTS.lock().unwrap().push(tell);
                    wake();
                    told.recv_timeout(Duration::from_secs(5)).unwrap_or((503, "text/plain", b"no picture".to_vec()))
                }
            }
        }
        (_, p) if p.starts_with("/api/") => {
            let (tell, told) = channel();
            let mut body = if method == "POST" { serde_json::from_slice(&body).unwrap_or(Value::Null) } else { Value::Null };
            match if p == "/api/send" { hand_files(&mut body) } else { Ok(()) } {
                Err(e) => (400, "text/plain", crate::coop::in_words(e).into_bytes()),
                Ok(()) => {
                    JOBS.lock().unwrap().push(Job { path: p.to_owned(), query: query.to_owned(), body, reply: tell });
                    wake();
                    told.recv_timeout(Duration::from_secs(10)).unwrap_or((503, "text/plain", b"busy".to_vec()))
                }
            }
        }
        _ => (404, "text/plain", b"not found".to_vec()),
    };
    let (status, kind, body) = reply;
    let head = format!("HTTP/1.1 {status} {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{set_cookie}Connection: close\r\n\r\n",
        if status == 200 { "OK" } else { "Error" }, body.len());
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
}

fn wake() {
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

/// The request: method, target, headers (names lowercase), body (at most 64 KB).
fn read(stream: &mut TcpStream) -> Option<(String, String, Vec<(String, String)>, Vec<u8>)> {
    let mut buf = vec![];
    let mut chunk = [0u8; 4096];
    let end = loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if buf.len() > 16 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_owned())).collect();
    // Own (BUGS #336): a photo, a file or a recording from the phone may be big (30 MB); anything else 64 KB.
    let max = if target.starts_with("/api/upload") || target.starts_with("/api/voice") { 30 << 20 } else { 64 << 10 };
    let length = headers.iter().find(|(k, _)| k == "content-length").and_then(|(_, v)| v.parse::<usize>().ok()).unwrap_or(0).min(max);
    let mut body = buf[end + 4..].to_vec();
    let mut chunk = vec![0u8; 64 * 1024];
    while body.len() < length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    Some((method, target, headers, body))
}

/// Own (owner request 2026-11-27, BUGS #361): which agent a terminal or a preset runs, as the phone draws it: the same
/// logos the desktop shows (`brand_of`), else a shell.
fn agent_of(t: &Value) -> &'static str {
    match crate::cards::terminal::brand_of(t) {
        Some("agent-claude") => "claude",
        Some("agent-codex") => "codex",
        Some("agent-antigravity") => "antigravity",
        _ => "shell",
    }
}

#[cfg(test)]
mod tests {
    /// BUGS #643: a port that does not open gives its place to the next; none, and the first one's reason is told.
    #[test]
    fn a_port_that_is_taken_gives_way_to_the_next() {
        let taken = super::listen("127.0.0.1", &[0]).unwrap();
        let port = taken.local_addr().unwrap().port();
        let next = super::listen("127.0.0.1", &[port, 0]).unwrap();
        assert_ne!(next.local_addr().unwrap().port(), port);
        assert!(super::listen("127.0.0.1", &[port]).unwrap_err().starts_with(&format!("port {port}: ")));
    }

    use serde_json::json;
    // BUGS #417: the sealed address opens with the code's key (as the phone app opens it) and the topic is the code's;
    // the vectors are the ones Wire.java is checked against.
    #[test]
    fn a_tunnel_that_answers_nobody_is_not_ready() {
        for (says, ready) in [("HTTP/1.1 200 OK\r\n\r\n{}", true), ("HTTP/1.1 503 Service Unavailable\r\n\r\n{}", false)] {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let at = l.local_addr().unwrap().to_string();
            std::thread::spawn(move || { let mut s = l.accept().unwrap().0; let mut b = [0; 256]; let _ = (std::io::Read::read(&mut s, &mut b), std::io::Write::write_all(&mut s, says.as_bytes())); });
            assert_eq!(super::is_ready(&at), ready);
        }
        assert!(!super::is_ready("127.0.0.1:1"));
    }
    /// BUGS #662: a request that failed was taken for a new address, and who was away knocked at the wrong place.
    #[test]
    fn only_the_tunnels_own_address_is_read_off_cloudflared() {
        let own = Some("https://a-b-c.trycloudflare.com".to_owned());
        assert_eq!(super::tunnel_in("2026-12-28T12:17:55Z INF |  https://a-b-c.trycloudflare.com                    |"), own);
        assert_eq!(super::tunnel_in(r#"ERR Request failed error="context canceled" dest=https://a-b-c.trycloudflare.com/api/terminals event=0"#), own);
        assert_eq!(super::tunnel_in(r#"failed to request quick Tunnel: Post "https://api.trycloudflare.com/tunnel": dial tcp"#), None);
        assert_eq!(super::tunnel_in("INF see https://developers.cloudflare.com/cloudflare-one"), None);
    }
    #[test]
    fn beacon_seals_with_the_code() {
        use aes_gcm::aead::{Aead, KeyInit};
        use base64::Engine;
        use sha2::Digest;
        assert_eq!(super::beacon_topic("k1"), super::beacon_topic("K1"));
        assert_eq!(super::beacon_topic("ABC123XYZ9"), "orkestri-wire-e59916a914ec6d91a7d55f8c43322934");
        let bytes = base64::engine::general_purpose::STANDARD.decode(super::seal("ABC123XYZ9", "https://a.trycloudflare.com")).unwrap();
        let key = sha2::Sha256::digest("orkestri-wire-key:ABC123XYZ9");
        let open = aes_gcm::Aes256Gcm::new(&key).decrypt(aes_gcm::Nonce::from_slice(&bytes[..12]), &bytes[12..]).unwrap();
        assert_eq!(open, b"https://a.trycloudflare.com");
    }
    // BUGS #351: the phone's files older than a week go; the one just sent stays.
    #[test]
    fn old_files_from_the_phone_are_cleared() {
        let dir = std::env::temp_dir().join(format!("ork-wire-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a", "b", "c"] {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(8 * 24 * 3600);
        super::prune(&dir, later, Some(&dir.join("b")));
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["b"]);
        super::prune(&dir, std::time::SystemTime::now(), None);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "a fresh file stays");
        let _ = std::fs::remove_dir_all(&dir);
    }
    // BUGS #314: only an overlay network's addresses and this computer reach Wire; a query is decoded.
    #[test]
    fn only_the_overlay_reaches_wire() {
        for (ip, ok) in [("100.97.96.26", true), ("100.64.0.1", true), ("100.127.255.255", true), ("100.128.0.1", false), ("100.63.0.1", false),
            ("8.8.8.8", false), ("127.0.0.1", true), ("::1", true)] {
            assert_eq!(super::allowed(ip.parse().unwrap()), ok, "{ip}");
        }
        assert_eq!(super::decode("a%20b+c%C3%A9"), "a b cé");
        assert_eq!(super::new_code().len(), 10);
        assert_eq!(super::pairing("https://a.trycloudflare.com", Some("192.168.0.5:7787"), "K1"), "https://a.trycloudflare.com/?k=K1&lan=192.168.0.5:7787");
        // BUGS #315: the home network too; the internet only through the tunnel (from this computer).
        for (ip, ok) in [("192.168.52.114", true), ("10.0.0.5", true), ("172.20.1.1", true), ("172.40.1.1", false)] {
            assert_eq!(super::allowed(ip.parse().unwrap()), ok, "{ip}");
        }
    }

    // BUGS #538: the overlay's address read off ipconfig (Portuguese) and `ip -4 -o addr`; not a home or a mask.
    #[test]
    fn the_overlay_address_is_found() {
        let win = "Adaptador Ethernet Ethernet:\r\n   Endereço IPv4. . . . . . . .  . . . . . . . : 192.168.0.12\r\n   Máscara de Sub-rede . . . . . . . . . . . . : 255.255.255.0\r\n\r\nAdaptador desconhecido wt0:\r\n   Endereço IPv4. . . . . . . .  . . . . . . . : 100.97.96.26\r\n   Máscara de Sub-rede . . . . . . . . . . . . : 255.255.0.0\r\n";
        assert_eq!(super::overlay_in(win).as_deref(), Some("100.97.96.26"));
        assert_eq!(super::overlay_in("2: wt0    inet 100.64.3.4/16 brd 100.64.255.255 scope global wt0").as_deref(), Some("100.64.3.4"));
        assert_eq!(super::overlay_in("inet 192.168.1.5/24\ninet 100.128.0.1/16"), None);
    }

    fn workspace() -> serde_json::Value {
        let f = |x: i64| json!({ "x": x, "y": 10, "width": 300, "height": 200 });
        json!({ "id": "W", "name": "Casa", "generation": "W@3", "nodes": [
            { "id": "T", "frame": f(0), "zIndex": 4, "content": { "kind": "terminal", "terminal": { "id": "T1", "name": "Claude" } } },
            { "id": "N", "frame": f(400), "content": { "kind": "stickyNote", "stickyNote": { "fileName": "plano.md", "hasCustomName": true } } },
            { "id": "C", "frame": f(800), "content": { "kind": "checklist", "checklist": { "name": "Release", "items": [{ "id": "i1", "text": "Testar", "done": true, "x": 1 }] } } },
            { "id": "D", "frame": f(1200), "content": { "kind": "docker", "docker": { "id": "x", "name": "web", "image": "nginx:1.27", "port": 8080, "env": ["A=1"], "on": true, "svg": "<svg/>" } } },
            { "id": "S", "frame": f(1600), "content": { "kind": "noteStack", "noteStack": { "memberNodeIds": ["P"] } } },
            { "id": "P", "frame": f(1600), "content": { "kind": "stickyNote", "stickyNote": {} } },
        ], "noteConnections": [{ "id": "L1", "terminalId": "T1", "noteNodeId": "N" }],
            "terminalLinks": [{ "id": "L2", "terminalId": "T1", "targetId": "C" }, { "id": "L3", "terminalId": "T1", "region": { "x": 0, "y": 0, "width": 9, "height": 9 } }] })
    }

    #[test]
    fn a_device_is_named_by_its_browser() {
        let tab = "Mozilla/5.0 (Linux; Android 14; SM-X710 Build/UP1A.231005.007; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/131 Safari/537.36";
        assert_eq!(super::device_name(tab), "Android · SM-X710");
        assert_eq!(super::device_name("Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36"), "Android");
        assert_eq!(super::device_name("Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)"), "iPhone");
        assert_eq!(super::device_name("curl/8"), "Navegador");
    }

    // BUGS #335: the phone's copy of a workspace: the cards the canvas shows with what the phone draws of each (an unknown
    // kind by its fields), the links between two cards by the cards' ids, and an etag that changes with any of it.
    #[test]
    fn the_phone_gets_the_canvas_as_it_is() {

        let ws = workspace();
        let snap = super::snapshot(&ws, &mut |n| if n["id"] == "N" { json!({ "text": "oi" }) } else { json!({}) });
        let ids: Vec<&str> = snap["cards"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["T", "N", "C", "D", "S"], "a stack's page is the stack's");
        let card = |id: &str| snap["cards"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap().clone();
        assert_eq!((card("T")["title"].clone(), card("T")["x"].clone(), card("T")["w"].clone()), (json!("Claude"), json!(0.0), json!(300.0)));
        assert_eq!((card("N")["title"].clone(), card("N")["text"].clone()), (json!("plano"), json!("oi")));
        assert_eq!(card("C")["items"], json!([{ "id": "i1", "text": "Testar", "done": true, "files": [] }]));
        assert_eq!(card("D")["text"], "name: web\nimage: nginx:1.27\nport: 8080\nenv: 1 itens");
        assert_eq!(snap["links"], json!([{ "id": "L1", "a": "T", "b": "N" }, { "id": "L2", "a": "T", "b": "C" }]), "an area's link is not drawn");
        let again = super::snapshot(&ws, &mut |n| if n["id"] == "N" { json!({ "text": "oi" }) } else { json!({}) });
        let edited = super::snapshot(&ws, &mut |n| if n["id"] == "N" { json!({ "text": "olá" }) } else { json!({}) });
        assert_eq!(snap["etag"], again["etag"]);
        assert_ne!(snap["etag"], edited["etag"]);
    }

    // BUGS #335: only the listed ops pass, on cards that exist, with numbers for places and bounded texts.
    #[test]
    fn the_phone_ops_are_checked() {
        use super::{Op, check};
        let ws = workspace();
        let new = "0b5c3a52-8f1e-4c7a-9d2e-1f0a2b3c4d5e";
        assert_eq!(check(&json!({ "op": "create", "id": new, "kind": "stickyNote", "x": 10.4, "y": -3 }), &ws), Ok(Op::Create { id: new.into(), kind: "stickyNote".into(), x: 10.4, y: -3.0, preset: None }));
        assert_eq!(check(&json!({ "op": "create", "id": new, "kind": "terminal", "x": 0, "y": 0, "preset": "codex" }), &ws), Ok(Op::Create { id: new.into(), kind: "terminal".into(), x: 0.0, y: 0.0, preset: Some("codex".into()) }));
        assert_eq!(super::safe_name(r"..\..\evil/foto final.jpg"), "foto_final.jpg");
        assert_eq!(super::safe_name(""), "arquivo");
        // BUGS #336: a phone message as the composer's parts: a mention as its tag, a sent picture as its path.
        let pic = super::wire_folder().join("arquivos").join("1-foto.jpg").display().to_string();
        let prompt = super::delivery(&[json!({ "kind": "text", "text": "leia " }), json!({ "kind": "note", "name": "Plano \"A\"" }), json!({ "kind": "image", "path": pic })]).unwrap();
        assert_eq!(prompt, format!("leia <orkestri-canvas-note name=\"Plano &quot;A&quot;\" />'{pic}'"));
        assert!(super::delivery(&[json!({ "kind": "file", "path": r"C:\Windows\win.ini" })]).is_err(), "only a file the phone sent");
        assert!(super::delivery(&[json!({ "kind": "maestro" })]).is_err());
        assert!(check(&json!({ "op": "create", "id": "T", "kind": "stickyNote", "x": 1, "y": 1 }), &ws).is_err(), "an id not a UUID");
        assert!(check(&json!({ "op": "create", "id": new, "kind": "band", "x": 1, "y": 1 }), &ws).is_err(), "a kind the phone does not make");
        assert!(check(&json!({ "op": "create", "id": new, "kind": "terminal", "x": "1", "y": 1 }), &ws).is_err(), "a place not a number");
        assert_eq!(check(&json!({ "op": "move", "id": "N", "x": 5, "y": 6 }), &ws), Ok(Op::Move { id: "N".into(), x: 5.0, y: 6.0 }));
        assert!(check(&json!({ "op": "move", "id": "nope", "x": 5, "y": 6 }), &ws).is_err(), "no such card");
        assert!(check(&json!({ "op": "move", "id": "N", "x": 1e12, "y": 6 }), &ws).is_err(), "far off");
        assert_eq!(check(&json!({ "op": "link", "a": "T", "b": "C" }), &ws), Ok(Op::Link { a: "T".into(), b: "C".into() }));
        assert!(check(&json!({ "op": "link", "a": "T", "b": "T" }), &ws).is_err());
        assert_eq!(check(&json!({ "op": "rename", "id": "C", "name": " Lista " }), &ws), Ok(Op::Rename { id: "C".into(), name: "Lista".into() }));
        assert!(check(&json!({ "op": "rename", "id": "C", "name": "x".repeat(201) }), &ws).is_err());
        assert!(check(&json!({ "op": "note", "id": "C", "text": "a" }), &ws).is_err(), "a checklist has no note text");
        assert_eq!(check(&json!({ "op": "note", "id": "N", "text": "" }), &ws), Ok(Op::Note { id: "N".into(), text: "".into() }), "a note may be emptied");
        assert_eq!(check(&json!({ "op": "items", "id": "C", "items": [{ "id": "a", "text": "b", "done": 1, "evil": 2 }] }), &ws),
            Ok(Op::Items { id: "C".into(), items: vec![json!({ "id": "a", "text": "b", "done": false, "files": [] })] }));
        assert!(check(&json!({ "op": "items", "id": "C", "items": [{ "text": "b" }] }), &ws).is_err(), "an item without its id");
        // BUGS #539: an item's files: the PC's kept when the phone sends none; a new one only a picture the phone sent.
        let mut ws = ws;
        ws["nodes"][2]["content"]["checklist"]["items"][0]["files"] = json!([r"C:\fotos\a.png"]);
        let sent = super::wire_folder().join("imagens").join("1-foto.jpg").display().to_string();
        assert_eq!(check(&json!({ "op": "items", "id": "C", "items": [{ "id": "i1", "text": "Testar", "done": true }] }), &ws),
            Ok(Op::Items { id: "C".into(), items: vec![json!({ "id": "i1", "text": "Testar", "done": true, "files": [r"C:\fotos\a.png"] })] }));
        assert_eq!(check(&json!({ "op": "items", "id": "C", "items": [{ "id": "i2", "text": "", "files": [r"C:\fotos\a.png", sent] }] }), &ws),
            Ok(Op::Items { id: "C".into(), items: vec![json!({ "id": "i2", "text": "", "done": false, "files": [r"C:\fotos\a.png", sent] })] }));
        assert!(check(&json!({ "op": "items", "id": "C", "items": [{ "id": "i1", "text": "x", "files": [r"C:\Windows\win.ini"] }] }), &ws).is_err(), "a file of the PC's own");
        let escape = super::wire_folder().join("imagens").join("..").join("..").join("x.png").display().to_string();
        assert!(!super::phone_file(&escape), "out of the folder");
        assert!(check(&json!({ "op": "drop", "id": "C" }), &ws).is_err(), "not an op of the list");
        // BUGS #666: a terminal by its card, the workspace by none.
        assert_eq!(check(&json!({ "op": "power", "id": "T", "on": false }), &ws), Ok(Op::Power { terminal: Some("T1".into()), on: false }));
        assert_eq!(check(&json!({ "op": "power", "on": true }), &ws), Ok(Op::Power { terminal: None, on: true }));
        assert!(check(&json!({ "op": "power", "id": "N", "on": true }), &ws).is_err(), "a note is not turned on");
        assert!(check(&json!({ "op": "delete" }), &ws).is_err());
        assert!(check(&json!({ "op": "power", "id": "T" }), &ws).is_err());
        // BUGS #669: automatic or manual, a terminal's only.
        assert_eq!(check(&json!({ "op": "mode", "id": "T", "auto": true }), &ws), Ok(Op::Mode { id: "T".into(), auto: true }));
        assert!(check(&json!({ "op": "mode", "id": "N", "auto": true }), &ws).is_err() && check(&json!({ "op": "mode", "id": "T" }), &ws).is_err());
    }

    /// BUGS #668.
    #[test]
    fn a_recruit_is_listed_under_who_called_it() {
        let nodes: Vec<serde_json::Value> = [("m", true, None), ("a", false, Some("m")), ("b", false, Some("a")), ("old", false, None), ("cut", false, Some("m")), ("two", false, None), ("m2", true, None)].iter()
            .map(|(id, lead, by)| json!({ "id": id, "content": { "kind": "terminal", "terminal": { "id": id, "isManager": lead, "recruitedBy": by } } })).collect();
        let links: Vec<serde_json::Value> = [("m", "a"), ("a", "b"), ("old", "m"), ("m", "two"), ("m2", "two"), ("m", "m2")].iter().map(|(a, b)| json!({ "id": "l", "terminalIdA": a, "terminalIdB": b })).collect();
        let ws = json!({ "nodes": nodes, "connections": links });
        let links = crate::canvas::links_of(&ws);
        let by: Vec<Option<String>> = ws["nodes"].as_array().unwrap().iter().map(|n| super::caller_of(&ws, &links, &n["content"]["terminal"])).collect();
        let is = |s: &str| Some(s.to_owned());
        assert_eq!(by, [None, is("m"), is("a"), is("m"), None, None, None], "one whose link was cut, or of two Maestros, stands alone");
    }
}
