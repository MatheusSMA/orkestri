// Own (owner request 2026-11-19, BUGS #66/#67): Orkestri's side of a window app's bridge (VSCodium's `bridge.vsix`,
// extensions-samples/orkestri.vscodium/bridge). One listener on 127.0.0.1 for every card; a card's program is started
// with ORKESTRI_BRIDGE=<port>:<token>, its bridge connects and says the token, which names the card. Orkestri then asks,
// one JSON line each way ({ id, op, args } -> { id, ok, text | error }): the canvas zoom, and what a linked terminal asks
// (`orkestri code`, the core's `codeOp`, desktop_host.rs).
// Own (BUGS #72): a program with no bridge (Zed) is driven as its manifest says (`plain`): its zoom written into a
// settings file it reads live. Own (BUGS #94): its agents' ops answered by its package's controller (`control`), or
// typed into its window (`typeRun`).
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

struct Conn {
    write: TcpStream,
    read: BufReader<TcpStream>,
}

#[derive(Default)]
struct Zoom {
    want: f64,
    sent: Option<(f64, u64)>,
    busy: bool,
}

#[derive(Default)]
struct State {
    port: u16,
    /// Token -> card.
    tokens: HashMap<String, String>,
    /// Card -> its bridges, oldest first: the first one answers (a refused second window connects too, then closes).
    conns: HashMap<String, Vec<Arc<Mutex<Conn>>>>,
    /// Card -> how many bridges connected so far (a new one gets the zoom again).
    connected: HashMap<String, u64>,
    zoom: HashMap<String, Zoom>,
    next: u64,
    /// Own (owner request 2026-11-19, BUGS #72): card -> what its manifest says of a program with no bridge (Zed).
    plain: HashMap<String, Plain>,
}

/// A program driven without a bridge: its content zoom written into a settings file it reads live (the file and the
/// manifest's `zoom`: sizes at zoom 1, a percent), where it was started from and its pid once it runs.
#[derive(Clone, Default)]
struct Plain {
    settings: Option<(std::path::PathBuf, Value)>,
    program: Option<(String, u32)>,
    /// Own (BUGS #82): `run` types the line into its window (manifest `typeRun`, Alacritty: no API on Windows).
    type_run: bool,
    /// Own (owner request 2026-11-19, BUGS #94): the package's own program that answers the agents' ops (manifest
    /// `controller`), run once per op: the package's folder, the app's manifest entry, and the placeholders known so far.
    controller: Option<(std::path::PathBuf, Value, Vec<(String, String)>)>,
    /// Own (owner request 2026-11-20, BUGS #97): a terminal (manifest `kind: "terminal"`): the core asks it as any
    /// terminal (`terminal_*`), since when its program runs, and what was typed for it short of an Enter (`typeRun`).
    terminal: bool,
    since: Option<std::time::Instant>,
    typed: String,
}

/// Card `card`'s program, started from `spec` (the app of the package in `dir`), is driven as its manifest says when it
/// has no bridge (`zoom`, `typeRun`, `controller`). `vars` are the placeholders of its start
/// (`${instancePath}`, `${folder}`, ...): its zoom file is in its `${instancePath}`.
pub fn plain(card: &str, spec: &Value, dir: &std::path::Path, vars: Vec<(String, String)>) {
    let instance = vars.iter().find(|(k, _)| k == "${instancePath}").map(|(_, v)| std::path::PathBuf::from(v));
    let settings = spec["zoom"]["file"].as_str().zip(instance).map(|(f, i)| (i.join(f), spec["zoom"].clone()));
    let type_run = spec["typeRun"] == true;
    let controller = spec["controller"].is_object().then(|| (dir.to_path_buf(), spec.clone(), vars));
    let terminal = spec["kind"] == "terminal";
    if settings.is_some() || type_run || controller.is_some() || terminal {
        state().plain.insert(card.to_owned(), Plain { settings, program: None, type_run, controller, terminal, since: None, typed: String::new() });
    }
}

/// Own (BUGS #407): the app's manifest entry card `card`'s program was started from (its `views`).
pub fn spec(card: &str) -> Option<Value> {
    state().plain.get(card)?.controller.as_ref().map(|c| c.1.clone())
}

/// Own (BUGS #407): placeholder `name` (`${instancePath}`, ...) of card `card`'s program, as it was started.
pub fn var(card: &str, name: &str) -> Option<String> {
    state().plain.get(card)?.controller.as_ref()?.2.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
}

/// Own (BUGS #78): card `card`'s program runs: from `app_path` (`${appPath}`), as process `pid` (`${pid}`); `more`
/// are the placeholders known once it started (a web app's `${port}` and `${token}`).
pub fn started(card: &str, app_path: &str, pid: u32, more: &[(&str, String)]) {
    if let Some(p) = state().plain.get_mut(card) {
        p.program = Some((app_path.to_owned(), pid));
        p.since = Some(std::time::Instant::now());
        if let Some((_, _, vars)) = p.controller.as_mut() {
            vars.extend([("${appPath}".to_owned(), app_path.to_owned()), ("${pid}".to_owned(), pid.to_string())]);
            vars.extend(more.iter().map(|(k, v)| (k.to_string(), v.clone())));
        }
    }
}

/// Own (owner request 2026-11-20, BUGS #97): whether card `card` is an extension's terminal whose program was started.
pub fn is_terminal(card: &str) -> bool {
    state().plain.get(card).is_some_and(|p| p.terminal)
}

/// Its program runs with its window in the card (what the core calls running).
pub fn terminal_running(card: &str) -> bool {
    is_terminal(card) && crate::native_window::window_of(card) != 0
}

/// Its program is being started (prepared, then waited for until its window is caught; a minute at most).
pub fn terminal_starting(card: &str) -> bool {
    !terminal_running(card) && state().plain.get(card).is_some_and(|p| p.terminal && p.since.is_none_or(|s| s.elapsed() < Duration::from_secs(60)))
}

/// How long its shell is given to start before anything is typed into it: a line typed sooner is lost (measured with
/// Alacritty and PowerShell: 4 s lost, 10 s fine). ponytail: one wait for all; a sign from the package if one ever has it.
const SETTLE: Duration = Duration::from_secs(10);

/// It takes typed input: running, and started SETTLE ago. No program here shows it is at a prompt (a native terminal's
/// agent turns bracketed paste on), so this is the readiness an extension's terminal reports.
pub fn terminal_ready(card: &str) -> bool {
    terminal_running(card) && state().plain.get(card).and_then(|p| p.since).is_some_and(|s| s.elapsed() >= SETTLE)
}

/// What the core writes into it (a message's text, its Enter, an agent's raw input): its controller's `write` (WezTerm:
/// `wezterm cli send-text`), else typed into its window (`typeRun`), which types whole lines: what comes before an Enter
/// (`\r`) waits for it, so a message and its Enter go as one line.
pub fn terminal_write(card: &str, data: &str) -> Result<(), String> {
    let p = state().plain.get(card).cloned().ok_or("not an extension's terminal")?;
    if p.controller.is_some() {
        return control(card, card, &p, "write", &[json!(data)], "", Duration::from_secs(10)).map(drop);
    }
    if !p.type_run {
        return Err("its package offers no way to type into it".into());
    }
    let lines: Vec<String> = {
        let mut s = state();
        let typed = &mut s.plain.get_mut(card).ok_or("gone")?.typed;
        typed.push_str(data);
        let mut done = vec![];
        while let Some(at) = typed.find(['\r', '\n']) {
            done.push(typed[..at].to_owned());
            typed.drain(..=at);
        }
        done
    };
    lines.iter().try_for_each(|l| crate::native_window::type_line(card, l, true))
}

/// Own (owner request 2026-11-20, BUGS #105): `text` put into its input with no Enter (a mention chosen in the card's
/// `@` picker, cards/terminal/mention.rs): its controller's `write` (as given), else typed (`typeRun`).
pub fn terminal_insert(card: &str, text: &str) -> Result<(), String> {
    let p = state().plain.get(card).cloned().ok_or("not an extension's terminal")?;
    if p.controller.is_some() {
        return control(card, card, &p, "write", &[json!(text)], "", Duration::from_secs(10)).map(drop);
    }
    if !p.type_run {
        return Err("its package offers no way to type into it".into());
    }
    crate::native_window::type_line(card, text, false)
}

/// The last `lines` lines of its screen, where its package reads it (its controller's `read`); empty otherwise.
pub fn terminal_screen(card: &str, lines: usize) -> String {
    let p = state().plain.get(card).cloned();
    let screen = p.filter(|p| p.controller.is_some()).and_then(|p| control(card, card, &p, "read", &[], "", Duration::from_secs(10)).ok()).unwrap_or_default();
    let all: Vec<&str> = screen.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Own (owner request 2026-11-19, BUGS #94): what a controller is told of its card, by the placeholder it comes from
/// (docs/store.md "Controllers"); ORKESTRI_CARD, ORKESTRI_CWD and ORKESTRI_WINDOW are added per op.
const CONTEXT: [(&str, &str); 8] = [("ORKESTRI_INSTANCE", "${instancePath}"), ("ORKESTRI_FOLDER", "${folder}"), ("ORKESTRI_EXTENSION", "${extensionPath}"),
    ("ORKESTRI_DATA", "${dataPath}"), ("ORKESTRI_APP", "${appPath}"), ("ORKESTRI_PID", "${pid}"), ("ORKESTRI_PORT", "${port}"), ("ORKESTRI_TOKEN", "${token}")];

/// Own (BUGS #94): op `op` of card `node` answered by its package's controller, run once with the card's context
/// (`CONTEXT`, the folder `cwd` the agent asked from, the program's window); what it printed or why it failed.
fn control(card: &str, node: &str, p: &Plain, op: &str, args: &[Value], cwd: &str, wait: Duration) -> Result<String, String> {
    let (dir, spec, vars) = p.controller.as_ref().ok_or("no controller")?;
    if p.program.is_none() {
        return Err("its program is still starting".into());
    }
    let home = user_profile();
    let fill = |t: &str| vars.iter().fold(t.replace("${userProfile}", &home), |t, (k, v)| t.replace(k, v));
    let mut env: Vec<(String, String)> = CONTEXT.iter().map(|(name, var)| (name.to_string(), fill(var))).filter(|(_, v)| !v.starts_with("${")).collect();
    env.extend([("ORKESTRI_CARD".into(), node.to_owned()), ("ORKESTRI_CWD".into(), cwd.to_owned()), ("ORKESTRI_WINDOW".into(), crate::native_window::window_of(card).to_string())]);
    let args: Vec<String> = args.iter().map(|a| a.as_str().map_or_else(|| a.to_string(), str::to_owned)).collect();
    ork_ext::ask(ork_ext::controller(dir, spec, &fill, &env)?, op, &args, wait)
}

/// The person's own Windows profile folder (the known folder: Orkestri points USERPROFILE at its profile's home, a
/// program like WezTerm keeps its sockets in the real one).
/// Own (BUGS #353): Linux: the person's home from the system's account (Orkestri points HOME at its profile's).
#[cfg(unix)]
pub(crate) fn user_profile() -> String {
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_dir.is_null() {
            return std::env::var("HOME").unwrap_or_default();
        }
        std::ffi::CStr::from_ptr((*pw).pw_dir).to_string_lossy().into_owned()
    }
}

#[cfg(windows)]
pub(crate) fn user_profile() -> String {
    unsafe {
        use windows::Win32::UI::Shell::{FOLDERID_Profile, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath};
        let Ok(path) = SHGetKnownFolderPath(&FOLDERID_Profile, KNOWN_FOLDER_FLAG(0), None) else { return String::new() };
        let text = path.to_string().unwrap_or_default();
        windows::Win32::System::Com::CoTaskMemFree(Some(path.0 as *const _));
        text
    }
}

/// The sizes of a `zoom` written into its settings file at zoom level `level` (each × 1.2^level, to half a point), the
/// rest of the file kept. A file that is not plain JSON (the person wrote comments in it) is left alone.
/// Own (owner request 2026-11-20, BUGS #104): `percent` names the program's whole-UI zoom, written as a whole percent
/// (100 × 1.2^level): Warp's tab bar, buttons and prompt chips do not follow its font size, so its window looked
/// gigantic in a card zoomed out (`appearance.window.zoom_level`, which it reloads live and which refuses a fraction).
fn write_sizes(file: &std::path::Path, zoom: &Value, level: f64) -> Result<(), String> {
    let scale = 1.2f64.powf(level);
    let mut values: Vec<(String, Value)> = zoom["sizes"].as_object().into_iter().flatten()
        .map(|(name, base)| (name.clone(), json!((base.as_f64().unwrap_or(14.0) * scale * 2.0).round() / 2.0))).collect();
    values.extend(zoom["percent"].as_str().map(|name| (name.to_owned(), json!((100.0 * scale).round() as i64))));
    // Own (owner request 2026-11-24, BUGS #218): `fixed` settings written with the sizes (Warp's tab bar only on hover:
    // the card's own header is the window's bar).
    values.extend(zoom["fixed"].as_object().into_iter().flatten().map(|(name, value)| (name.clone(), value.clone())));
    // Own (BUGS #82, #74c): in a TOML file (Alacritty's imported one, Warp's own settings.toml) only the sizes change,
    // every other line is kept: `section.key` is `key` under `[section]`, its line replaced, or added at the end of the
    // section (the section added at the end of the file). ponytail: a key written as a dotted key or an inline table
    // by the person is not found and gets a second line.
    if file.extension().is_some_and(|e| e == "toml") {
        let mut lines: Vec<String> = std::fs::read_to_string(file).unwrap_or_default().lines().map(str::to_owned).collect();
        for (name, value) in &values {
            let (section, key) = name.rsplit_once('.').unwrap_or(("", name));
            let line = format!("{key} = {value}");
            let start = if section.is_empty() { Some(0) } else { lines.iter().position(|l| l.trim() == format!("[{section}]")).map(|i| i + 1) };
            let Some(start) = start else {
                lines.extend([format!("[{section}]"), line]);
                continue;
            };
            let end = lines[start..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |e| start + e);
            match lines[start..end].iter().position(|l| l.split('=').next().is_some_and(|k| k.trim() == key)) {
                Some(i) => lines[start + i] = line,
                None => lines.insert(end, line),
            }
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        return std::fs::write(file, lines.join("\n") + "\n").map_err(|e| e.to_string());
    }
    let mut settings: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap_or_else(|_| "{}".into())).map_err(|e| e.to_string())?;
    if !settings.is_object() {
        return Err("not an object".into());
    }
    for (name, value) in values {
        settings[name] = value;
    }
    std::fs::write(file, serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn state() -> std::sync::MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The ORKESTRI_BRIDGE value for the program of card `card` (the listener starts with the first one).
pub fn address(card: &str) -> Result<String, String> {
    let mut s = state();
    if s.port == 0 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
        s.port = listener.local_addr().map_err(|e| e.to_string())?.port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || hello(stream));
            }
        });
    }
    let token = ork_ext::new_id().replace('-', "");
    s.tokens.retain(|_, c| c != card);
    s.tokens.insert(token.clone(), card.to_owned());
    Ok(format!("{}:{token}", s.port))
}

/// A bridge's first line names its card by the token; anything else is dropped.
fn hello(stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let Ok(write) = stream.try_clone() else { return };
    let mut read = BufReader::new(stream);
    let mut line = String::new();
    if read.read_line(&mut line).is_err() {
        return;
    }
    let token = serde_json::from_str::<Value>(&line).ok().and_then(|v| v["token"].as_str().map(str::to_owned)).unwrap_or_default();
    let mut s = state();
    let Some(card) = s.tokens.get(&token).cloned() else { return };
    s.conns.entry(card.clone()).or_default().push(Arc::new(Mutex::new(Conn { write, read })));
    *s.connected.entry(card).or_default() += 1;
}

/// Own (BUGS #110): how many times the program of card `card` connected so far (a new start of a service is a new one).
pub fn connections(card: &str) -> u64 {
    if connected(card) { state().connected.get(card).copied().unwrap_or(0) } else { 0 }
}

/// Whether the program of card `card` has a bridge connected (own, BUGS #102: a service answers its item cards then).
pub fn connected(card: &str) -> bool {
    state().conns.get(card).is_some_and(|c| !c.is_empty())
}

/// Asks the program of card `card` (`node`, the card an agent asked, for a web app's one program) to do `op`, `cwd`
/// the folder the agent asked from; the text it answers. Blocks up to `wait`: never on the window's thread.
pub fn call(card: &str, node: &str, op: &str, args: &[Value], cwd: &str, wait: Duration) -> Result<String, String> {
    // Own (BUGS #94): its package's controller answers, when it has one.
    if let Some(p) = state().plain.get(card).cloned().filter(|p| p.controller.is_some()) {
        return control(card, node, &p, op, args, cwd, wait);
    }
    // Own (BUGS #82): a program with no API (Alacritty, Warp): `run` types the line and Enter into its window, the one
    // primitive Orkestri offers from its manifest (`typeRun`).
    if state().plain.get(card).is_some_and(|p| p.type_run) {
        let text = args.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
        return match op {
            "run" if !text.is_empty() => crate::native_window::type_line(card, &text, true).map(|_| format!("sent: {text}")),
            _ => Err(format!("{op} is not offered by this program: only run <command line>")),
        };
    }
    bridge(card, op, args, cwd, wait)
}

/// Own (BUGS #94): op `op` asked of the program of card `card` through its bridge (`{ id, op, args, cwd }`).
fn bridge(card: &str, op: &str, args: &[Value], cwd: &str, wait: Duration) -> Result<String, String> {
    loop {
        let (conn, id) = {
            let mut s = state();
            s.next += 1;
            let conn = s.conns.get(card).and_then(|c| c.first().cloned());
            (conn.ok_or("its program is not connected to Orkestri (not open, or still starting)")?, s.next)
        };
        let answer = (|| {
            let mut c = conn.lock().unwrap_or_else(|e| e.into_inner());
            c.read.get_ref().set_read_timeout(Some(wait))?;
            writeln!(c.write, "{}", json!({ "id": id, "op": op, "args": args, "cwd": cwd }))?;
            loop {
                let mut line = String::new();
                if c.read.read_line(&mut line)? == 0 {
                    return Err(ErrorKind::UnexpectedEof.into());
                }
                // A late answer to an earlier request that timed out is skipped.
                let v: Value = serde_json::from_str(&line).unwrap_or_default();
                if v["id"] == id {
                    return Ok::<Value, std::io::Error>(v);
                }
            }
        })();
        match answer {
            Ok(v) if v["ok"] == true => return Ok(v["text"].as_str().unwrap_or_default().to_owned()),
            Ok(v) => return Err(v["error"].as_str().unwrap_or("refused").to_owned()),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Err("its program did not answer in time".into()),
            // That bridge is gone (its window closed or reloaded): the next one answers.
            Err(_) => {
                if let Some(c) = state().conns.get_mut(card) {
                    c.retain(|x| !Arc::ptr_eq(x, &conn));
                }
            }
        }
    }
}

/// The program of card `card` ended: its token and bridges go.
pub fn forget(card: &str) {
    let mut s = state();
    s.tokens.retain(|_, c| c != card);
    s.conns.remove(card);
    s.zoom.remove(card);
    s.plain.remove(card);
}

/// Own (owner request 2026-11-19, BUGS #69): the smallest zoom level the content gets (1.2^-2 = 69 % of the monitor's
/// scale; VS Code's own floor, -8, is unreadable): below it the window keeps this size of text and shows less.
pub const FLOOR: f64 = -2.0;

/// VS Code's zoom level (`window.zoomLevel`: 1.2 to the level, FLOOR..8) that makes the content of a window drawn at the
/// monitor's scale `native` look as Orkestri draws its canvas: `ppp` (Orkestri's scale) times the canvas `zoom`.
pub fn level(zoom: f32, ppp: f32, native: f32) -> f64 {
    ((ppp as f64 * zoom as f64 / native as f64).ln() / 1.2f64.ln()).clamp(FLOOR, 8.0)
}

/// The zoom of card `card`'s program: sent when it changed or a new bridge connected, one at a time and the latest
/// value last (a zoom gesture writes VS Code's settings a few times, not every frame). Cheap: call it every frame.
pub fn zoom(card: &str, level: f64) {
    let level = (level * 100.0).round() / 100.0;
    let mut s = state();
    // Own (BUGS #72): a settings file is always there to write to.
    let file = s.plain.get(card).and_then(|p| p.settings.clone());
    let connected = if file.is_some() { 1 } else { s.connected.get(card).copied().unwrap_or(0) };
    if connected == 0 {
        return;
    }
    let z = s.zoom.entry(card.to_owned()).or_default();
    z.want = level;
    if z.busy || z.sent == Some((level, connected)) {
        return;
    }
    z.busy = true;
    let card = card.to_owned();
    std::thread::spawn(move || loop {
        let (want, connected) = {
            let s = state();
            (s.zoom.get(&card).map_or(level, |z| z.want), if file.is_some() { 1 } else { s.connected.get(&card).copied().unwrap_or(0) })
        };
        // A failure is not retried until the zoom changes (a dead bridge would be asked every frame).
        match &file {
            // At most one write in 150 ms: the program reloads its settings at each.
            Some((path, spec)) => {
                let _ = write_sizes(path, spec, want);
                std::thread::sleep(Duration::from_millis(150));
            }
            None => drop(bridge(&card, "zoom", &[json!(want)], "", Duration::from_secs(5))),
        }
        let mut s = state();
        let Some(z) = s.zoom.get_mut(&card) else { return };
        z.sent = Some((want, connected));
        if z.want == want {
            z.busy = false;
            return;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // Items 66/67: a bridge that says its card's token answers by id (a late answer is skipped); a wrong token is
    // dropped; the zoom goes out once per value; a closed bridge leaves the card unconnected.
    #[test]
    fn a_bridge_answers_its_card_by_token() {
        let card = format!("card-{}", ork_ext::new_id());
        let at = address(&card).unwrap();
        let (port, token) = at.split_once(':').unwrap();
        let stranger = TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
        writeln!(&stranger, "{}", json!({ "token": "nope" })).unwrap();
        let bridge = TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
        writeln!(&bridge, "{}", json!({ "token": token })).unwrap();
        for _ in 0..100 {
            if connected(&card) { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(connected(&card));
        let seen = Arc::new(Mutex::new(vec![]));
        let log = seen.clone();
        let fake = std::thread::spawn(move || {
            let mut read = BufReader::new(bridge.try_clone().unwrap());
            let mut line = String::new();
            while read.read_line(&mut line).unwrap_or(0) > 0 {
                let v: Value = serde_json::from_str(&line).unwrap();
                log.lock().unwrap().push(v["op"].as_str().unwrap().to_owned());
                // A stray line first, then the answer.
                writeln!(&bridge, "{}", json!({ "id": -1, "ok": true, "text": "late" })).unwrap();
                let reply = if v["op"] == "editors" { json!({ "id": v["id"], "ok": true, "text": "* a.rs" }) } else { json!({ "id": v["id"], "ok": false, "error": "no" }) };
                writeln!(&bridge, "{reply}").unwrap();
                line.clear();
            }
        });
        assert_eq!(call(&card, &card, "editors", &[], "", Duration::from_secs(5)).unwrap(), "* a.rs");
        assert_eq!(call(&card, &card, "read", &[], "", Duration::from_secs(5)).unwrap_err(), "no");
        zoom(&card, 0.5);
        zoom(&card, 0.5);
        for _ in 0..100 {
            if !state().zoom[&card].busy { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        zoom(&card, 0.5);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(*seen.lock().unwrap(), ["editors", "read", "zoom"]);
        forget(&card);
        assert!(!connected(&card) && call(&card, &card, "read", &[], "", Duration::from_secs(1)).is_err());
        drop(fake);
        assert!(level(1.0, 1.5, 1.5).abs() < 1e-5 && (level(1.2, 1.0, 1.0) - 1.0).abs() < 1e-5 && level(0.01, 1.0, 1.0) == FLOOR);
    }

    // Item 72: a program with no bridge (Zed): its zoom is its font sizes in its settings file (the rest kept, a file
    // with comments left alone).
    #[test]
    fn a_program_without_a_bridge_zooms_by_its_settings_file() {
        let dir = std::env::temp_dir().join(format!("ork-plain-{}", ork_ext::new_id()));
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let file = dir.join("config/settings.json");
        std::fs::write(&file, r#"{ "auto_update": false, "ui_font_size": 16 }"#).unwrap();
        let card = format!("card-{}", ork_ext::new_id());
        let spec = json!({ "zoom": { "file": "config/settings.json", "sizes": { "ui_font_size": 16, "buffer_font_size": 15 } } });
        plain(&card, &spec, &dir, vec![("${instancePath}".into(), dir.to_string_lossy().into_owned())]);
        zoom(&card, -2.0);
        let read = || serde_json::from_str::<Value>(&std::fs::read_to_string(&file).unwrap()).unwrap();
        for _ in 0..100 {
            if read()["buffer_font_size"] == 10.5 { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(read(), json!({ "auto_update": false, "ui_font_size": 11.0, "buffer_font_size": 10.5 }));
        std::fs::write(&file, "{ // mine\n }").unwrap();
        assert!(write_sizes(&file, &spec["zoom"], 0.0).is_err() && std::fs::read_to_string(&file).unwrap().contains("mine"));
        // Item 82: a TOML file (Alacritty imports it): a `section.key` under its section.
        let toml = dir.join("orkestri.toml");
        write_sizes(&toml, &json!({ "sizes": { "font.size": 11, "scale": 10, "font.offset": 4 } }), -1.0).unwrap();
        assert_eq!(std::fs::read_to_string(&toml).unwrap(), "scale = 8.5\n[font]\nsize = 9.0\noffset = 3.5\n");
        // Item 74c: Warp's own settings.toml: only the size changes, the person's other settings stay.
        let warp = dir.join("config").join("settings.toml");
        let _ = std::fs::create_dir_all(warp.parent().unwrap());
        std::fs::write(&warp, "theme = \"dark\"\n\n[appearance.text]\nfont_name = \"Hack\"\nfont_size = 13.0\n\n[terminal]\nbell = false\n").unwrap();
        write_sizes(&warp, &json!({ "sizes": { "appearance.text.font_size": 13 } }), 1.0).unwrap();
        assert_eq!(std::fs::read_to_string(&warp).unwrap(), "theme = \"dark\"\n\n[appearance.text]\nfont_name = \"Hack\"\nfont_size = 15.5\n\n[terminal]\nbell = false\n");
        std::fs::write(&warp, "[terminal]\nbell = false\n").unwrap();
        write_sizes(&warp, &json!({ "sizes": { "appearance.text.font_size": 13 } }), 0.0).unwrap();
        assert_eq!(std::fs::read_to_string(&warp).unwrap(), "[terminal]\nbell = false\n[appearance.text]\nfont_size = 13.0\n");
        // BUGS #104: Warp's whole UI (tab bar, buttons, chips) follows its `zoom_level`, a whole percent (a fraction is an
        // error in its settings file): at the readable floor 69, at canvas 120 % 120; the font size the person's.
        let ui = json!({ "percent": "appearance.window.zoom_level" });
        write_sizes(&warp, &ui, FLOOR).unwrap();
        assert_eq!(std::fs::read_to_string(&warp).unwrap(), "[terminal]\nbell = false\n[appearance.text]\nfont_size = 13.0\n[appearance.window]\nzoom_level = 69\n");
        write_sizes(&warp, &ui, level(1.2, 1.5, 1.5)).unwrap();
        assert!(std::fs::read_to_string(&warp).unwrap().ends_with("[appearance.window]\nzoom_level = 120\n"));
        // BUGS #218: a fixed setting is written with the sizes (Warp's tab bar only on hover).
        write_sizes(&warp, &json!({ "fixed": { "appearance.tabs.workspace_decoration_visibility": "on_hover" } }), 0.0).unwrap();
        assert!(std::fs::read_to_string(&warp).unwrap().ends_with("[appearance.tabs]\nworkspace_decoration_visibility = \"on_hover\"\n"));
        forget(&card);
        assert!(!state().plain.contains_key(&card));
        let _ = std::fs::remove_dir_all(dir);
    }

    // Item 82: a program with no API (`typeRun`): only `run`, and not before its window is there.
    #[test]
    fn a_program_typed_into_offers_only_run() {
        let card = format!("card-{}", ork_ext::new_id());
        plain(&card, &json!({ "typeRun": true }), std::path::Path::new("."), vec![]);
        assert!(call(&card, &card, "run", &[json!("dir")], "", Duration::from_secs(1)).unwrap_err().contains("not open"));
        assert_eq!(call(&card, &card, "read", &[], "", Duration::from_secs(1)).unwrap_err(), "read is not offered by this program: only run <command line>");
        assert!(user_profile().len() > 3);
        forget(&card);
    }

    // BUGS #97: an extension's terminal: starting until its window is there, never ready before; what is typed into it
    // goes in whole lines (a message, then its Enter); its screen is its controller's `read`, empty without one.
    #[test]
    fn an_extension_terminal_types_whole_lines_and_reads_through_its_controller() {
        let card = format!("card-{}", ork_ext::new_id());
        plain(&card, &json!({ "kind": "terminal", "typeRun": true }), std::path::Path::new("."), vec![]);
        assert!(is_terminal(&card) && !terminal_running(&card) && terminal_starting(&card) && !terminal_ready(&card));
        assert_eq!(terminal_write(&card, "Alpha: oi"), Ok(()), "held until its Enter");
        assert!(terminal_write(&card, "\r").unwrap_err().contains("not open"), "the line typed with the Enter");
        assert_eq!(state().plain[&card].typed, "");
        assert_eq!(terminal_screen(&card, 40), "");
        forget(&card);
        let card = format!("card-{}", ork_ext::new_id());
        let spec = json!({ "kind": "terminal", "controller": { "command": "cmd.exe", "args": ["/d", "/c", "echo a& echo b& echo c& rem"] } });
        plain(&card, &spec, std::path::Path::new("."), vec![]);
        started(&card, "C:\\app", 1, &[]);
        assert_eq!(terminal_screen(&card, 2), "b\nc");
        assert!(!is_terminal("nope") && !terminal_starting("nope"));
        forget(&card);
    }

    // Item 94: a package's controller answers the ops, told its card's context; nothing before its program started.
    #[test]
    fn a_controller_answers_with_its_cards_context() {
        let card = format!("card-{}", ork_ext::new_id());
        let line = "echo %ORKESTRI_CARD%,%ORKESTRI_CWD%,%ORKESTRI_FOLDER%,%ORKESTRI_PID%,%SEEN%,%ORKESTRI_PORT%& rem";
        let spec = json!({ "controller": { "command": "cmd.exe", "args": ["/d", "/c", line], "env": { "SEEN": "${appPath}" } } });
        plain(&card, &spec, std::path::Path::new("."), vec![("${folder}".into(), "C:\\proj".into())]);
        assert!(call(&card, "node-1", "open", &[json!("a.rs")], "C:\\here", Duration::from_secs(10)).unwrap_err().contains("starting"));
        started(&card, "C:\\app", 4242, &[]);
        assert_eq!(call(&card, "node-1", "open", &[json!("a.rs")], "C:\\here", Duration::from_secs(10)).unwrap(), "node-1,C:\\here,C:\\proj,4242,C:\\app,%ORKESTRI_PORT%");
        forget(&card);
    }
}
