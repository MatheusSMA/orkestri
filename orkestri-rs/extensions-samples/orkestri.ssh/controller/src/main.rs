//! SSH in Orkestri (the package README): the controller of the SSH card, which Orkestri draws itself (kind `ssh`). One
//! remote computer per card, reached through Windows' own OpenSSH client.
//!
//! `ssh-panel stdio`: kept alive by Orkestri, one JSON line each way per op: `{ id, op, args }` → `{ id, ok, text |
//! error }`, each op on its own thread. The card's connection comes as the first argument,
//! `{ address | host, alias, user, port, key }`. Ops: `config` (the hosts of `~/.ssh/config` and the default key),
//! `probe <conn> <lang>` (connect and read the computer's state), and the agents' `info`, `run`, `put`, `get`.
//!
//! Key login only (BatchMode): no password is ever asked for or kept.
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

/// CREATE_NO_WINDOW: ssh.exe is a console program and this one has no console.
const NO_WINDOW: u32 = 0x0800_0000;

fn main() {
    if std::env::args().nth(1).as_deref() != Some("stdio") {
        eprintln!("Usage: ssh-panel stdio (Orkestri runs it for its SSH cards)");
        std::process::exit(1);
    }
    let out = Arc::new(Mutex::new(std::io::stdout()));
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        let out = out.clone();
        std::thread::spawn(move || {
            let a = answer(&v);
            let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
            let _ = writeln!(o, "{a}").and_then(|_| o.flush());
        });
    }
}

/// The answer line of request `v`.
fn answer(v: &Value) -> Value {
    let args = v["args"].as_array().cloned().unwrap_or_default();
    match op(v["op"].as_str().unwrap_or_default(), &args) {
        Ok(text) => json!({ "id": v["id"], "ok": true, "text": text }),
        Err(e) => json!({ "id": v["id"], "ok": false, "error": e }),
    }
}

// ---- the connection ------------------------------------------------------------------------------------------------

/// A host of `~/.ssh/config`, with what its own block says of its address.
#[derive(Clone, Debug, PartialEq)]
struct Host {
    name: String,
    host: String,
    user: String,
    port: u16,
}

/// A host name this program passes to ssh: no pattern, no option, no path.
fn safe(n: &str) -> bool {
    (1..=64).contains(&n.len()) && !n.starts_with('-') && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// The `Host` entries of an ssh config, with what each one's own block says of its address (`HostName`, `User`,
/// `Port`; the first value wins, as in ssh). ponytail: `Include` and `Match` blocks are not followed; ssh itself still
/// resolves them when it connects, only the address shown may then differ.
fn config_hosts(text: &str) -> Vec<Host> {
    let mut out: Vec<Host> = vec![];
    let mut block: Vec<usize> = vec![];
    let mut set: Vec<[bool; 3]> = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let Some(at) = line.find(|c: char| c.is_whitespace() || c == '=') else { continue };
        let (key, value) = (line[..at].to_ascii_lowercase(), line[at..].trim_start_matches(|c: char| c.is_whitespace() || c == '=').trim().trim_matches('"'));
        match key.as_str() {
            "host" => {
                block.clear();
                for n in value.split_whitespace().filter(|n| safe(n)) {
                    if !out.iter().any(|h| h.name == n) {
                        out.push(Host { name: n.into(), host: n.into(), user: String::new(), port: 22 });
                        set.push([false; 3]);
                        block.push(out.len() - 1);
                    }
                }
            }
            "match" => block.clear(),
            k @ ("hostname" | "user" | "port") => {
                let which = ["hostname", "user", "port"].iter().position(|x| *x == k).unwrap();
                for &i in &block {
                    if set[i][which] {
                        continue;
                    }
                    set[i][which] = true;
                    match which {
                        0 => out[i].host = value.into(),
                        1 => out[i].user = value.into(),
                        _ => out[i].port = value.parse().unwrap_or(22),
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The person's own profile folder (Orkestri runs its programs with its profile's USERPROFILE; ssh.exe itself reads
/// the real one, so this one must too).
fn home() -> PathBuf {
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const PROFILE: Guid = Guid(0x5E6C_858F, 0x0E22, 0x4760, [0x9A, 0xFE, 0xEA, 0x33, 0x17, 0xB6, 0x71, 0x73]);
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: isize, path: *mut *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(p: *mut std::ffi::c_void);
    }
    unsafe {
        let mut p = std::ptr::null_mut();
        if SHGetKnownFolderPath(&PROFILE, 0, 0, &mut p) != 0 || p.is_null() {
            return std::env::var("USERPROFILE").unwrap_or_default().into();
        }
        let len = (0..).take_while(|&i| *p.add(i) != 0).count();
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
        CoTaskMemFree(p.cast());
        path.into()
    }
}

fn config() -> Vec<Host> {
    config_hosts(&std::fs::read_to_string(home().join(".ssh").join("config")).unwrap_or_default())
}

/// One remote computer: a host of `~/.ssh/config` by its name (`alias`, ssh reads the rest there), or an address.
#[derive(Clone, Debug, Default, PartialEq)]
struct Conn {
    alias: String,
    host: String,
    user: String,
    port: u16,
    key: String,
}

/// The card's connection `v` checked and made whole: its `address` (`user@host:port`, `host:port`, `host`, `[v6]:port`;
/// what it says wins over `user` and `port`), or a config host's name; `~` of the key the person's own folder.
/// Nothing ssh would read as an option gets through.
fn conn_of(v: &Value, home: &Path, config: &[Host]) -> R<Conn> {
    let s = |k: &str| v[k].as_str().unwrap_or_default().trim().to_owned();
    let mut address = s("address");
    if address.is_empty() {
        address = s("host");
    }
    let alias = s("alias");
    if !alias.is_empty() || (!address.contains(['@', ':']) && config.iter().any(|h| h.name == address)) {
        let name = if alias.is_empty() { address } else { alias };
        return if safe(&name) { Ok(Conn { alias: name, port: 22, ..Conn::default() }) } else { Err(format!("invalid host name {name:?}")) };
    }
    let (user, rest) = address.rsplit_once('@').map_or((s("user"), address.as_str()), |(u, r)| (u.to_owned(), r));
    let (host, port) = match rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((v6, tail)) => (v6.to_owned(), tail.strip_prefix(':').map(str::to_owned)),
        // One colon: host:port; more is an IPv6 address on its own.
        None => match rest.split_once(':') {
            Some((h, p)) if !p.contains(':') => (h.to_owned(), Some(p.to_owned())),
            _ => (rest.to_owned(), None),
        },
    };
    let port = match port {
        Some(p) => p,
        None => v["port"].as_u64().map_or_else(|| s("port"), |p| p.to_string()),
    };
    let port: u16 = if port.is_empty() { 22 } else { port.parse().ok().filter(|p| *p > 0).ok_or("Porta de 1 a 65535 / Port from 1 to 65535")? };
    let bad = |t: &str, more: &str| t.starts_with('-') || t.contains(|c: char| c.is_whitespace() || c.is_control() || "\"'".contains(c) || more.contains(c));
    if host.is_empty() || bad(&host, "@/\\") {
        return Err("Endereço inválido / Invalid address".into());
    }
    if bad(&user, "@:/\\") {
        return Err("Usuário inválido / Invalid user".into());
    }
    let mut key = s("key");
    if let Some(rest) = key.strip_prefix("~/").or_else(|| key.strip_prefix("~\\")) {
        key = home.join(rest.replace('/', "\\")).to_string_lossy().into_owned();
    }
    if key.starts_with('-') || key.contains(['"', '\n', '\r']) {
        return Err("Arquivo de chave inválido / Invalid key file".into());
    }
    Ok(Conn { alias: String::new(), host, user, port, key })
}

/// What the card is called: the config host's name, else `user@host` (`:port` when not 22).
fn title(c: &Conn) -> String {
    if !c.alias.is_empty() {
        return c.alias.clone();
    }
    let at = if c.user.is_empty() { c.host.clone() } else { format!("{}@{}", c.user, c.host) };
    if c.port == 22 { at } else { format!("{at}:{}", c.port) }
}

/// Where it goes: `user@host:port`, a config host's as its block says.
fn address(c: &Conn, config: &[Host]) -> String {
    let (user, host, port) = match config.iter().find(|h| !c.alias.is_empty() && h.name == c.alias) {
        Some(h) => (h.user.as_str(), h.host.as_str(), h.port),
        None if !c.alias.is_empty() => return c.alias.clone(),
        None => (c.user.as_str(), c.host.as_str(), c.port),
    };
    if user.is_empty() { format!("{host}:{port}") } else { format!("{user}@{host}:{port}") }
}

/// What names it for ssh (`-p`, `-i`, `user@host`; a config host by its name). `port` is `-p` for ssh, `-P` for scp.
fn target(c: &Conn, port: &str) -> (Vec<String>, String) {
    if !c.alias.is_empty() {
        return (vec![], c.alias.clone());
    }
    let mut a = vec![port.to_owned(), c.port.to_string()];
    if !c.key.is_empty() {
        a.extend(["-i".to_owned(), c.key.clone()]);
    }
    (a, if c.user.is_empty() { c.host.clone() } else { format!("{}@{}", c.user, c.host) })
}

/// Key login only, a new host's key taken on first sight (as `ssh` asks the person to).
fn base(timeout: u32) -> Vec<String> {
    ["BatchMode=yes", "StrictHostKeyChecking=accept-new", &format!("ConnectTimeout={timeout}")].iter().flat_map(|o| ["-o".to_owned(), o.to_string()]).collect()
}

/// Windows' own OpenSSH client (System32\OpenSSH), else whatever PATH has.
fn tool(name: &str) -> String {
    let own = Path::new(&std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32\\OpenSSH").join(name);
    if own.is_file() { own.to_string_lossy().into_owned() } else { name.to_owned() }
}

struct Done {
    /// None: stopped at its time limit.
    code: Option<i32>,
    out: String,
    err: String,
}

fn exec(exe: &str, args: &[String], limit: Duration) -> R<Done> {
    let mut child = Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(NO_WINDOW)
        .spawn().map_err(|e| format!("{exe}: {e} (Windows' OpenSSH client: Settings > Optional features > OpenSSH Client)"))?;
    let read = |mut r: Box<dyn Read + Send>| std::thread::spawn(move || {
        let mut b = vec![];
        let _ = r.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    });
    let (out, err) = (read(Box::new(child.stdout.take().unwrap())), read(Box::new(child.stderr.take().unwrap())));
    let until = Instant::now() + limit;
    let code = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s.code();
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    Ok(Done { code, out: out.join().unwrap_or_default(), err: err.join().unwrap_or_default() })
}

/// The last line of an error, without the `C:\…\scp.exe: ` it starts with.
fn last_line(t: &str) -> String {
    let l = t.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("no answer");
    l.split_once(".exe: ").map_or(l, |(_, rest)| rest).to_owned()
}

// ---- state of a computer -------------------------------------------------------------------------------------------

/// One ssh call: a POSIX sh probe. `p=2` says sh ran it (a Windows host's cmd or PowerShell echoes something else, or
/// has no sh: it is then only "online").
const PROBE: &str = r#"sh -c 'echo p=$((1+1)); (. /etc/os-release && echo "os=$PRETTY_NAME") 2>/dev/null; echo "kernel=$(uname -srm)"; echo "up=$(cat /proc/uptime 2>/dev/null)"; echo "load=$(cat /proc/loadavg 2>/dev/null)"; grep -E "^(MemTotal|MemAvailable):" /proc/meminfo 2>/dev/null; df -Pk / 2>/dev/null | tail -n 1 | sed "s/^/disk=/"'"#;

#[derive(Debug, Default, PartialEq)]
struct Probe {
    os: String,
    kernel: String,
    up: Option<u64>,
    load: String,
    /// Total and available, kB.
    mem: Option<(u64, u64)>,
    /// Size and used, kB, and the use in percent.
    disk: Option<(u64, u64, String)>,
}

fn parse_probe(out: &str) -> Option<Probe> {
    let lines: Vec<&str> = out.lines().map(|l| l.trim_end_matches('\r')).collect();
    if !lines.iter().any(|l| l.trim() == "p=2") {
        return None;
    }
    let kb = |v: &str| v.split_whitespace().next().and_then(|n| n.parse::<u64>().ok());
    let (mut p, mut total, mut avail) = (Probe::default(), None, None);
    for l in lines {
        if let Some(v) = l.strip_prefix("os=") {
            p.os = v.trim().into();
        } else if let Some(v) = l.strip_prefix("kernel=") {
            p.kernel = v.trim().into();
        } else if let Some(v) = l.strip_prefix("up=") {
            p.up = v.split_whitespace().next().and_then(|s| s.parse::<f64>().ok()).map(|s| s as u64);
        } else if let Some(v) = l.strip_prefix("load=") {
            p.load = v.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
        } else if let Some(v) = l.strip_prefix("MemTotal:") {
            total = kb(v);
        } else if let Some(v) = l.strip_prefix("MemAvailable:") {
            avail = kb(v);
        } else if let Some(v) = l.strip_prefix("disk=") {
            let f: Vec<&str> = v.split_whitespace().collect();
            if f.len() >= 5 {
                p.disk = f[1].parse().ok().zip(f[2].parse().ok()).map(|(s, u)| (s, u, f[4].to_owned()));
            }
        }
    }
    p.mem = total.zip(avail);
    Some(p)
}

#[derive(Debug, PartialEq)]
enum State {
    Online,
    Offline,
    /// It answers but takes no key login (BatchMode): it would ask for a password.
    Refused,
    /// Its key is not the one known_hosts holds.
    HostKey,
}

struct Status {
    state: State,
    said: String,
    probe: Option<Probe>,
    ms: u64,
}

fn classify(code: Option<i32>, out: &str, err: &str, ms: u64) -> Status {
    let (state, said) = match code {
        // ssh's own failure is 255; anything else is the remote command's answer.
        Some(c) if c != 255 => (State::Online, String::new()),
        None => (State::Offline, "timeout".into()),
        _ if err.contains("Permission denied") => (State::Refused, last_line(err)),
        _ if err.contains("Host key verification failed") || err.contains("IDENTIFICATION HAS CHANGED") => (State::HostKey, last_line(err)),
        _ => (State::Offline, last_line(err)),
    };
    let probe = if state == State::Online { parse_probe(out) } else { None };
    Status { state, said, probe, ms }
}

/// Connects to `c` and reads its state (12 s at most).
fn status(c: &Conn) -> Status {
    let (mut a, dest) = target(c, "-p");
    a.splice(0..0, base(5));
    a.extend([dest, PROBE.to_owned()]);
    let started = Instant::now();
    let d = exec(&tool("ssh.exe"), &a, Duration::from_secs(12)).unwrap_or_else(|e| Done { code: Some(255), out: String::new(), err: e });
    classify(d.code, &d.out, &d.err, started.elapsed().as_millis() as u64)
}

fn tr(en: bool, pt: &'static str, english: &'static str) -> &'static str {
    if en { english } else { pt }
}

fn gb(kb: u64) -> String {
    format!("{:.1}", kb as f64 / 1_048_576.0)
}

fn uptime(s: u64) -> String {
    let (d, h, m) = (s / 86_400, s % 86_400 / 3600, s % 3600 / 60);
    if d > 0 { format!("{d} d {h} h") } else if h > 0 { format!("{h} h {m} min") } else { format!("{m} min") }
}

/// The state in one line.
fn head(s: &Status, en: bool) -> String {
    match s.state {
        State::Online if s.probe.is_none() => format!("Online · {} ms · {}", s.ms, tr(en, "sem shell POSIX: sem detalhes", "not a POSIX shell: no details")),
        State::Online => format!("Online · {} ms", s.ms),
        State::Offline => format!("Offline: {}", s.said),
        State::Refused => tr(en, "Não aceita login por chave", "It takes no key login").into(),
        State::HostKey => tr(en, "A chave do host mudou", "The host's key changed").into(),
    }
}

/// The card's table: `{ label, value, frac? }` (memory and disk with their use, for a bar).
fn rows(p: &Probe, en: bool) -> Vec<Value> {
    let mut out = vec![];
    let os = if p.os.is_empty() { &p.kernel } else { &p.os };
    if !os.is_empty() {
        out.push(json!({ "label": tr(en, "Sistema", "System"), "value": os }));
    }
    if !p.os.is_empty() && !p.kernel.is_empty() {
        out.push(json!({ "label": "Kernel", "value": p.kernel }));
    }
    if let Some(u) = p.up {
        out.push(json!({ "label": tr(en, "Ligado há", "Up"), "value": uptime(u) }));
    }
    if !p.load.is_empty() {
        out.push(json!({ "label": tr(en, "Carga", "Load"), "value": p.load }));
    }
    let of = tr(en, "de", "of");
    if let Some((total, avail)) = p.mem.filter(|m| m.0 > 0) {
        let used = total.saturating_sub(avail);
        out.push(json!({ "label": tr(en, "Memória", "Memory"), "value": format!("{} {of} {} GB", gb(used), gb(total)), "frac": used as f64 / total as f64 }));
    }
    if let Some((size, used, pct)) = p.disk.as_ref().filter(|d| d.0 > 0) {
        out.push(json!({ "label": tr(en, "Disco (/)", "Disk (/)"), "value": format!("{} {of} {} GB · {pct}", gb(*used), gb(*size)), "frac": *used as f64 / *size as f64 }));
    }
    out
}

/// What the person does about a refused key login or a changed host key (PowerShell lines; empty otherwise).
fn hint(c: &Conn, s: &State, home: &Path, config: &[Host], en: bool) -> String {
    match s {
        State::Refused => {
            let key = if c.key.is_empty() { home.join(".ssh").join("id_ed25519").to_string_lossy().into_owned() } else { c.key.clone() };
            let (a, dest) = target(&Conn { key: String::new(), ..c.clone() }, "-p");
            let port = a.get(1).filter(|p| *p != "22").map_or(String::new(), |p| format!("-p {p} "));
            format!("{}\n\nssh-keygen -t ed25519 -f \"{key}\"\ntype \"{key}.pub\" | ssh {port}{dest} \"mkdir -p ~/.ssh && cat >> ~/.ssh/authorized_keys\"\n\n{}",
                tr(en, "Este computador não aceita login por chave. Num terminal PowerShell, crie uma chave (uma vez; se ela já existe, pule a primeira linha) e entregue a parte pública a ele (ele pede a senha só desta vez):",
                    "This computer takes no key login. In a PowerShell terminal, make a key (once; skip the first line if it exists) and give it the public part (it asks for the password this one time):"),
                tr(en, "Depois, Testar. O Orkestri nunca pede nem guarda senhas.", "Then Test. Orkestri never asks for or keeps passwords."))
        }
        State::HostKey => {
            let at = address(c, config);
            let (host, port) = at.rsplit_once(':').unwrap_or((&at, "22"));
            let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
            let known = if port == "22" { host.to_owned() } else { format!("[{host}]:{port}") };
            format!("{}\n\nssh-keygen -R \"{known}\"", tr(en, "A chave deste computador não é a do ~/.ssh/known_hosts. Se ele foi reinstalado, apague a linha antiga e Testar:",
                "This computer's key is not the one in ~/.ssh/known_hosts. If it was reinstalled, remove its old line, then Test:"))
        }
        _ => String::new(),
    }
}

// ---- the ops -------------------------------------------------------------------------------------------------------

fn op(name: &str, args: &[Value]) -> R<String> {
    let (home, config) = (home(), config());
    if name == "config" {
        let key = home.join(".ssh").join("id_ed25519");
        let hosts: Vec<Value> = config.iter().map(|h| json!({ "name": h.name, "address": address(&Conn { alias: h.name.clone(), ..Conn::default() }, &config) })).collect();
        return Ok(json!({ "hosts": hosts, "key": if key.is_file() { key.to_string_lossy().into_owned() } else { String::new() } }).to_string());
    }
    let c = conn_of(args.first().ok_or(format!("Usage: {name} <connection> …"))?, &home, &config)?;
    let words: Vec<String> = args[1..].iter().map(|a| a.as_str().map_or_else(|| a.to_string(), str::to_owned)).collect();
    match name {
        "probe" => {
            let en = words.first().is_some_and(|l| l.starts_with("en"));
            let s = status(&c);
            let state = match s.state { State::Online => "online", State::Offline => "offline", State::Refused => "refused", State::HostKey => "hostkey" };
            let conn = json!({ "alias": c.alias, "host": c.host, "user": c.user, "port": c.port, "key": c.key });
            Ok(json!({ "conn": conn, "name": title(&c), "address": address(&c, &config), "state": state, "head": head(&s, en),
                "rows": s.probe.as_ref().map_or_else(Vec::new, |p| rows(p, en)), "hint": hint(&c, &s.state, &home, &config, en) }).to_string())
        }
        "info" => {
            let s = status(&c);
            let mut out = vec![title(&c), head(&s, true)];
            if address(&c, &config) != title(&c) {
                out.push(address(&c, &config));
            }
            out.extend(s.probe.as_ref().map_or_else(Vec::new, |p| rows(p, true)).iter().map(|r| format!("{}: {}", r["label"].as_str().unwrap_or_default(), r["value"].as_str().unwrap_or_default())));
            let h = hint(&c, &s.state, &home, &config, true);
            if !h.is_empty() {
                out.extend(["".into(), h]);
            }
            Ok(out.join("\n"))
        }
        "run" => {
            let line = words.join(" ");
            if line.trim().is_empty() {
                return Err("Usage: run <command…>".into());
            }
            let (mut a, dest) = target(&c, "-p");
            a.splice(0..0, base(10));
            a.extend(["-n".to_owned(), dest, line]);
            let d = exec(&tool("ssh.exe"), &a, Duration::from_secs(25))?;
            if d.code == Some(255) {
                return Err(failed(&c, &d.err));
            }
            let mut all = d.out;
            if !d.err.is_empty() {
                if !all.is_empty() && !all.ends_with('\n') {
                    all.push('\n');
                }
                all += &d.err;
            }
            Ok(cut(&all, 200) + &match d.code {
                Some(c) => format!("\nexit {c}"),
                None => "\nstopped after 25 s (an op has 30 s): start long jobs in the background (nohup … > log 2>&1 &) and read the log".into(),
            })
        }
        "put" | "get" => {
            let [cwd, from, to] = &words[..] else { return Err(format!("Usage: {name} {}", if name == "put" { "<local path> <remote path>" } else { "<remote path> <local path>" })) };
            let local = |p: &str| if Path::new(p).is_absolute() || cwd.is_empty() { PathBuf::from(p) } else { Path::new(cwd).join(p) };
            let (mut a, dest) = target(&c, "-P");
            a.splice(0..0, base(10));
            let (here, there) = if name == "put" { (local(from), to) } else { (local(to), from) };
            if name == "get" || here.is_dir() {
                a.push("-r".into());
            }
            let remote = format!("{dest}:{there}");
            let shown = format!("{}:{there}", title(&c));
            if name == "put" {
                a.extend([here.to_string_lossy().into_owned(), remote]);
            } else {
                a.extend([remote, here.to_string_lossy().into_owned()]);
            }
            let d = exec(&tool("scp.exe"), &a, Duration::from_secs(25))?;
            match d.code {
                Some(0) => {
                    let size = std::fs::metadata(&here).ok().filter(|m| m.is_file()).map_or(String::new(), |m| format!(" ({} bytes)", m.len()));
                    Ok(if name == "put" { format!("copied {} to {shown}{size}", here.display()) } else { format!("copied {shown} to {}{size}", here.display()) })
                }
                None => Err("stopped after 25 s: copy large files with scp in your terminal".into()),
                _ => Err(failed(&c, &d.err)),
            }
        }
        _ => Err(format!("{name} is not offered: info, run <command>, put <local> <remote>, get <remote> <local>")),
    }
}

fn failed(c: &Conn, err: &str) -> String {
    let why = last_line(err);
    if err.contains("Permission denied") {
        return format!("{}: {why}: it takes no key login; tell the person (the SSH card shows how to set up a key)", title(c));
    }
    format!("{}: {why}", title(c))
}

/// The last `n` lines of `t`, saying how many were left out.
fn cut(t: &str, n: usize) -> String {
    let all: Vec<&str> = t.trim_end().lines().collect();
    let skip = all.len().saturating_sub(n);
    let head = if skip > 0 { format!("({skip} earlier lines cut)\n") } else { String::new() };
    head + &all[skip..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    // The config's named hosts (no pattern), each with its own block's first HostName, User and Port.
    #[test]
    fn config_is_read() {
        let config = "# mine\nHost docker-wsl\n  HostName 127.0.0.1\n  Port 2222\n  User root\n  Port 9\nHost *.lan !x web web2\n  User=deploy\nHost *\n  User nobody\nMatch host x\n  User y\nHost -bad\n";
        let h = config_hosts(config);
        assert_eq!(h.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["docker-wsl", "web", "web2"]);
        assert_eq!((h[0].host.as_str(), h[0].user.as_str(), h[0].port), ("127.0.0.1", "root", 2222));
        assert_eq!((h[1].host.as_str(), h[1].user.as_str(), h[1].port), ("web", "deploy", 22));
        let alias = Conn { alias: "docker-wsl".into(), ..Conn::default() };
        assert_eq!(address(&alias, &h), "root@127.0.0.1:2222");
        assert_eq!(target(&alias, "-p"), (vec![], "docker-wsl".to_owned()));
        assert!(safe("my.host_1") && !safe("*.lan") && !safe("-oProxyCommand=x") && !safe("a b"));
    }

    // A typed address: its own user and port win over the fields; a config host's name is that host; nothing that
    // ssh would take as an option.
    #[test]
    fn a_typed_address_becomes_a_connection() {
        let home = Path::new("C:\\Users\\me");
        let config = config_hosts("Host docker-wsl\n  HostName 127.0.0.1\n");
        let of = |v: Value| conn_of(&v, home, &config);
        let c = of(json!({ "address": "root@127.0.0.1", "user": "x", "port": "2222", "key": "~/.ssh/docker_wsl" })).unwrap();
        assert_eq!(c, Conn { alias: String::new(), host: "127.0.0.1".into(), user: "root".into(), port: 2222, key: "C:\\Users\\me\\.ssh\\docker_wsl".into() });
        assert_eq!(title(&c), "root@127.0.0.1:2222");
        assert_eq!(target(&c, "-P").0, ["-P", "2222", "-i", "C:\\Users\\me\\.ssh\\docker_wsl"]);
        let c = of(json!({ "address": "pi.lan:2200", "user": "me", "port": 22 })).unwrap();
        assert_eq!((c.user.as_str(), c.host.as_str(), c.port, title(&c).as_str()), ("me", "pi.lan", 2200, "me@pi.lan:2200"));
        assert_eq!(of(json!({ "address": "box" })).unwrap().port, 22);
        assert_eq!(of(json!({ "address": "[fe80::1]:23" })).unwrap().host, "fe80::1");
        assert_eq!(of(json!({ "address": "fe80::1" })).unwrap().host, "fe80::1");
        assert_eq!(of(json!({ "address": "docker-wsl" })).unwrap().alias, "docker-wsl");
        assert_eq!(of(json!({ "alias": "docker-wsl", "host": "ignored" })).unwrap().alias, "docker-wsl");
        for bad in [json!({ "address": "-oProxyCommand=calc" }), json!({ "address": "" }), json!({ "address": "a b" }), json!({ "address": "x", "user": "-l" }),
            json!({ "address": "x", "port": "99999" }), json!({ "address": "x:0" }), json!({ "address": "x", "key": "-oX" }), json!({ "alias": "*" })] {
            assert!(of(bad.clone()).is_err(), "{bad}");
        }
    }

    // The probe's answer read back into the card's table; a Windows host (no `p=2`) is only online; the hints.
    #[test]
    fn probe_and_hints_are_read() {
        let out = "p=2\r\nos=Ubuntu 24.04.5 LTS\nkernel=Linux 6.6.87 x86_64\nup=273931.52 1000.1\nload=0.08 0.03 0.01 1/400 999\nMemTotal:       16303492 kB\nMemAvailable:   12000000 kB\ndisk=/dev/sdc 1055762868 42131160 959928236 5% /\n";
        let p = parse_probe(out).unwrap();
        assert_eq!(p, Probe { os: "Ubuntu 24.04.5 LTS".into(), kernel: "Linux 6.6.87 x86_64".into(), up: Some(273931), load: "0.08 0.03 0.01".into(),
            mem: Some((16303492, 12000000)), disk: Some((1055762868, 42131160, "5%".into())) });
        let s = classify(Some(0), out, "", 120);
        assert_eq!(head(&s, false), "Online · 120 ms");
        let r = rows(s.probe.as_ref().unwrap(), false);
        assert_eq!(r.iter().map(|r| r["value"].as_str().unwrap()).collect::<Vec<_>>(), ["Ubuntu 24.04.5 LTS", "Linux 6.6.87 x86_64", "3 d 4 h", "0.08 0.03 0.01",
            "4.1 de 15.5 GB", "40.2 de 1006.9 GB · 5%"]);
        assert!((r[4]["frac"].as_f64().unwrap() - 0.264).abs() < 0.01);
        assert_eq!(parse_probe("p=$((1+1))\r\n"), None);
        let win = classify(Some(1), "'sh' is not recognized", "", 90);
        assert!(win.state == State::Online && win.probe.is_none() && head(&win, true).contains("no details"));
        let refused = classify(Some(255), "", "root@x: Permission denied (publickey).\r\n", 0);
        assert_eq!(refused.state, State::Refused);
        assert_eq!(classify(Some(255), "", "ssh: connect to host x port 22: Connection refused\n", 0).said, "ssh: connect to host x port 22: Connection refused");
        assert_eq!(classify(None, "", "", 0).state, State::Offline);
        let home = Path::new("C:\\Users\\me");
        let c = Conn { host: "10.0.0.5".into(), user: "pi".into(), port: 2222, ..Conn::default() };
        let h = hint(&c, &State::Refused, home, &[], true);
        assert!(h.contains("ssh-keygen -t ed25519 -f \"C:\\Users\\me\\.ssh\\id_ed25519\"") && h.contains("type \"C:\\Users\\me\\.ssh\\id_ed25519.pub\" | ssh -p 2222 pi@10.0.0.5 \"mkdir"), "{h}");
        assert!(hint(&c, &State::HostKey, home, &[], false).ends_with("ssh-keygen -R \"[10.0.0.5]:2222\""));
        assert!(hint(&c, &State::Online, home, &[], false).is_empty());
        assert_eq!(cut("a\nb\nc\n", 2), "(1 earlier lines cut)\nb\nc");
    }

    // One line each way, the request's id in its answer; a bad op or connection answers its error.
    #[test]
    fn an_op_answers_with_its_id() {
        let a = answer(&json!({ "id": 7, "op": "nope", "args": [{ "address": "box" }] }));
        assert_eq!((a["id"].as_u64(), a["ok"].as_bool()), (Some(7), Some(false)));
        assert!(a["error"].as_str().unwrap().contains("not offered"));
        let a = answer(&json!({ "id": 8, "op": "run", "args": [{ "address": "-oProxyCommand=calc" }, "id"] }));
        assert!(a["error"].as_str().unwrap().contains("Invalid address"));
        let a = answer(&json!({ "id": 9, "op": "config", "args": [] }));
        assert!(a["ok"] == true && serde_json::from_str::<Value>(a["text"].as_str().unwrap()).unwrap()["hosts"].is_array());
    }
}
