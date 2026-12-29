// desktop/main.cjs and desktop/launch.cjs: the profile and its homes, the stores (ork-desktop), the own core (ork-core
// in-process), the terminals (ork-pty) and the closures of the system, wired as main.cjs wires them, and the quit sequence.
//
// Threads. The stores live on the desktop's worker thread; everything else reaches them through `Desktop::with`. A
// closure the worker calls (terminal.start, facade.sync, startStored, a delivery) may need the stores itself, so it never
// does that work on the worker: it is handed to a thread of its own and the worker goes on. Only `terminal.kill` (the
// manager's checked stop, which needs no store) runs on the worker. The window's thread only calls the desktop, whose
// handlers are short; terminal output reaches the window as events plus a repaint.
use ork_os::NoWindow;
use ork_core::host::{Desktop as CoreDesktop, facade::Facade, management::Management};
use ork_core::{CoreError, Supervisor};
use ork_desktop::{Desktop, Inner, Options, contract, not_wired};
use ork_pty::activity::Activity;
use ork_pty::{Host, ServiceOptions, SpawnFn, TerminalResume, TerminalService};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// Where this run keeps everything (launch.cjs buildEnv): the profile, its home and the data root.
pub struct Layout {
    pub profile: PathBuf,
    pub home: PathBuf,
    pub data: PathBuf,
    /// The `orkestri` command a terminal runs: `bin\orkestri.exe` beside Orkestri.exe (the same name as the app's own
    /// executable but for case, so it cannot sit in the same folder).
    pub cli: PathBuf,
    /// main.cjs STORAGE_POINTER: where a storage move records the data root of the next start.
    pub pointer: PathBuf,
    /// The install an update replaces: only an `orkestri-next` folder.
    pub install: Option<PathBuf>,
}

#[derive(Default)]
pub struct Quit {
    /// The person (or a restart to install an update) asked for the end.
    pub asked: AtomicBool,
    pub started: AtomicBool,
    pub done: AtomicBool,
    /// Start the app again after the end (updates.restartAndInstall).
    pub restart: AtomicBool,
}

pub struct Wiring {
    desktop: Mutex<Option<Desktop>>,
    pub sup: Supervisor,
    service: OnceLock<Arc<TerminalService>>,
    facade: OnceLock<Arc<Facade>>,
    syncs: OnceLock<Sender<bool>>,
    activity: Mutex<Activity>,
    events: Sender<(String, Value)>,
    /// Gone when the stores have closed (the worker dropped them): the quit waits for it.
    closed: Mutex<Option<Receiver<()>>>,
    /// Pictures of portal pages asked by the stores' thread; only the window's thread holds the web views.
    captures: (Sender<Capture>, Mutex<Receiver<Capture>>),
    /// Own (owner report 51/52): the steps of agents on portal pages (portal_ops.rs), served on the window's thread too.
    steps: (Sender<PageStep>, Mutex<Receiver<PageStep>>),
    home_lock: Mutex<Option<ork_store::Lock>>,
    pub layout: Layout,
    pub ctx: OnceLock<eframe::egui::Context>,
    pub quit: Quit,
}

const CLOSED: &str = "Orkestri bridge: closed";

type Picture = Result<(Vec<u8>, f64, f64), String>;
type Capture = (u64, Option<Value>, Sender<Picture>);
type PageStep = (String, crate::portal_ops::Step, Sender<Result<Value, String>>);

// The window's thread is woken for the steps by a message of its own, not only by a repaint: egui ignores the repaints
// asked while one is pending, and a window that gets no paint (off screen) then stalls for seconds (measured, bug 51).
#[cfg(windows)]
const WM_ORK_SERVE: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 0x51;
#[cfg(windows)]
static HOOKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
unsafe extern "system" fn hooked(hwnd: windows_sys::Win32::Foundation::HWND, msg: u32, wp: usize, lp: isize, _: usize, _: usize) -> isize {
    if msg == WM_ORK_SERVE {
        crate::bridge::serve_window();
        return 0;
    }
    // Own (owner request 2026-12-01, BUGS #450: "quando vc vai desligar o windows ... e aí salva?"): Windows shutting
    // down or signing out ends Orkestri as a quit does (the conversations kept); its screen names Orkestri with the
    // reason while that runs.
    use windows_sys::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};
    if msg == WM_QUERYENDSESSION {
        let reason: Vec<u16> = "Orkestri está salvando as conversas…\0".encode_utf16().collect();
        unsafe { ShutdownBlockReasonCreate(hwnd, reason.as_ptr()) };
        crate::bridge::end_session(None);
        return 1;
    }
    if msg == WM_ENDSESSION && wp != 0 {
        crate::bridge::end_session(Some(Duration::from_secs(60)));
        unsafe { ShutdownBlockReasonDestroy(hwnd) };
        return 0;
    }
    unsafe { windows_sys::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wp, lp) }
}
/// On the window's thread, once its window exists: the wake message is heard from then on.
#[cfg(windows)]
pub fn hook_window() {
    let hwnd = crate::bridge::WINDOW.load(Ordering::Relaxed);
    if hwnd != 0 && !HOOKED.swap(true, Ordering::SeqCst) {
        unsafe { windows_sys::Win32::UI::Shell::SetWindowSubclass(hwnd as _, Some(hooked), 0x4F52_4B53, 0) };
    }
}
// Own (BUGS #353): Linux: the window's thread is woken by a repaint (winit's event loop wakes for it).
#[cfg(unix)]
pub fn hook_window() {}
#[cfg(unix)]
fn wake_window() {
    crate::bridge::repaint();
}
#[cfg(windows)]
fn wake_window() {
    let hwnd = crate::bridge::WINDOW.load(Ordering::Relaxed);
    if hwnd != 0 && HOOKED.load(Ordering::SeqCst) {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(hwnd as _, WM_ORK_SERVE, 0, 0) };
    }
}

/// Waits for what the window's thread answers, asking it for a frame again every 100 ms. Measured (bug 51): a repaint
/// asked from another thread while a frame runs can be dropped by eframe (its pass number moved on), and an idle window
/// then answered a portal step only 10-25 s later, at its next timer.
/// Own (BUGS #131): a page step's answer, or, when none comes in `limit` (a page that hangs, waits on a dialog or a
/// window that is gone), the error that says the step may have run.
fn step_answer(ctx: Option<&eframe::egui::Context>, answer: &Receiver<Result<Value, String>>, limit: Duration) -> Result<Value, String> {
    until_answered(ctx, answer, limit).unwrap_or_else(|| Err(crate::portal_ops::NOT_RESPONDING.into()))
}

fn until_answered<T>(ctx: Option<&eframe::egui::Context>, answer: &Receiver<T>, limit: Duration) -> Option<T> {
    let end = std::time::Instant::now() + limit;
    loop {
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
        wake_window();
        match answer.recv_timeout(Duration::from_millis(100)) {
            Ok(v) => return Some(v),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if std::time::Instant::now() < end => {}
            Err(_) => return None,
        }
    }
}

/// Own (owner report 52, 2026-11-19), the canvas's side of `orkestri see`: where the canvas of which workspace is on
/// screen. THE CANVAS CALLS `canvas_view(workspace id, origin, zoom, canvas rect)` ONCE A FRAME (canvas::ui, with the
/// `main` rect and the camera it painted with); a picture of a linked drawing, group or region is cut from the window's
/// own screenshot by it. Until it is called, `see` answers those links in words only.
static CANVAS_VIEW: Mutex<Option<(String, (f64, f64), f64, eframe::egui::Rect)>> = Mutex::new(None);
pub fn canvas_view(workspace_id: &str, origin: (f64, f64), zoom: f64, rect: eframe::egui::Rect) {
    *CANVAS_VIEW.lock().unwrap() = Some((workspace_id.to_owned(), origin, zoom, rect));
}
/// Where an area of the canvas [x, y, width, height] is on screen (egui points), when its workspace is the one shown and
/// the area is wholly in view.
fn on_screen(workspace_id: &str, area: [f64; 4]) -> Result<eframe::egui::Rect, String> {
    let Some((ws, origin, zoom, rect)) = CANVAS_VIEW.lock().unwrap().clone() else { return Err("the canvas cannot be pictured in this build".into()) };
    if ws != workspace_id { return Err("its workspace is not the one on screen".into()); }
    let at = |x: f64, y: f64| eframe::egui::pos2(rect.min.x + ((x - origin.0) * zoom) as f32, rect.min.y + ((y - origin.1) * zoom) as f32);
    let shown = eframe::egui::Rect::from_two_pos(at(area[0], area[1]), at(area[0] + area[2], area[1] + area[3]));
    if !rect.contains_rect(shown) { return Err("it is not wholly on screen: bring it into view".into()); }
    Ok(shown)
}

fn later(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(f);
}

fn pty_error(e: ork_store::StoreError) -> ork_pty::Error {
    ork_pty::Error { code: e.code.clone(), message: e.to_string() }
}

fn closed_error() -> ork_pty::Error {
    ork_pty::Error { code: "closed".into(), message: CLOSED.into() }
}

impl Wiring {
    fn desktop(&self) -> Option<Desktop> {
        self.desktop.lock().unwrap().clone()
    }

    /// Runs `f` with the stores, on their thread. None once they are closed.
    fn store<T: Send + 'static>(&self, f: impl FnOnce(&mut Inner) -> T + Send + 'static) -> Option<T> {
        self.desktop().map(|d| d.with(f))
    }

    fn stored<T: Send + 'static>(&self, f: impl FnOnce(&mut Inner) -> ork_store::Result<T> + Send + 'static) -> Result<T, ork_pty::Error> {
        self.store(f).ok_or_else(closed_error)?.map_err(pty_error)
    }

    pub fn service(&self) -> Option<&Arc<TerminalService>> {
        self.service.get()
    }

    /// One bridge call of the page.
    pub fn call(&self, method: &str, args: Vec<Value>, generation: Option<String>) -> Result<Value, String> {
        self.desktop().ok_or(CLOSED)?.call(method, args, generation)
    }

    /// Answers the pictures asked for since the last look. On the window's thread only (the web views live there).
    pub fn serve_captures(&self) {
        let asked: Vec<Capture> = self.captures.1.lock().unwrap().try_iter().collect();
        // Own (BUGS #131): asked of the pages, answered whenever they answer; this thread never waits for a page.
        for (id, area, answer) in asked {
            crate::webview::capture(id, area.as_ref(), move |picture| drop(answer.send(picture)));
        }
        let steps: Vec<PageStep> = self.steps.1.lock().unwrap().try_iter().collect();
        for (node, step, answer) in steps {
            crate::portal_ops::serve(&node, step, move |done| drop(answer.send(done)));
        }
    }

    /// One step of an agent (or, through coop, of someone on another computer) on a portal page, on the window's thread (woken for it); STALL at most.
    pub(crate) fn page_step(&self, node: &str, step: crate::portal_ops::Step) -> Result<Value, String> {
        let (answer, done) = channel();
        self.steps.0.send((node.to_owned(), step, answer)).map_err(|e| e.to_string())?;
        step_answer(self.ctx.get(), &done, crate::webview::STALL)
    }

    /// main.cjs emit: only events the contract names reach the window.
    pub fn send_event(&self, name: &str, payload: Value) {
        crate::coop::heard(name, &payload); // Own (BUGS #627)
        if contract::EVENTS.contains(&name) {
            let _ = self.events.send((name.into(), payload));
        }
    }

    /// Own (BUGS #674): "working", "idle" or "stopped", as this app can tell (activity.rs).
    pub fn doing(&self, terminal_id: &str) -> &'static str {
        let still = self.service().and_then(|s| s.manager().still_ms(terminal_id));
        match self.activity.lock().unwrap().of(terminal_id, still, false).0 { "working" => "working", _ if still.is_some() => "idle", _ => "stopped" }
    }
    /// Own (BUGS #674): `text` typed into a terminal once it takes input, as a message of another terminal is: { delivered, error }.
    pub fn deliver(&self, terminal_id: &str, text: &str) -> Value {
        self.facade.get().map_or(json!({ "delivered": false, "error": CLOSED }), |f| f.deliver_when_ready(&json!(terminal_id), text))
    }
    /// Own (BUGS #674): a notification of the app and of the system.
    pub fn notify(&self, title: &str, body: &str) {
        let note = json!({ "title": title, "subtitle": "", "body": body });
        let _ = self.events.send(("ork.notification".into(), note.clone()));
        let _ = os::notify(&note);
        if let Some(ctx) = self.ctx.get() { ctx.request_repaint(); }
    }

    fn told(&self, workspace_id: &str) {
        let id = workspace_id.to_owned();
        if let Some(Ok(item)) = self.store(move |i| i.ws.get(&id)) {
            self.send_event("workspace.onChanged", json!({ "workspaceId": workspace_id, "generation": item["generation"] }));
        }
    }

    /// local-agents.cjs syncSkills: the skill files follow the preference `skillBases`.
    /// Everything linked to terminal `terminal_id`, as `orkestri list` names it (the composer's `@` menu).
    pub fn reachable(&self, terminal_id: &str) -> Result<Value, String> {
        self.facade.get().ok_or_else(|| CLOSED.to_owned())?.reachable(terminal_id).map_err(|e| e.message)
    }

    /// Own (BUGS #75): the fields of a notebook cell kept in its card from a thread of its own, against the generation of
    /// now (once more when the workspace moved on meanwhile).
    /// Own (BUGS #110): of a block too (`kind`).
    fn keep_cell(&self, kind: &str, workspace: &str, node: &str, fields: Value) {
        for _ in 0..3 {
            let id = workspace.to_owned();
            let Some(Ok(item)) = self.store(move |i| i.ws.get(&id)) else { return };
            let patch = json!({ "content": { "kind": kind, "patch": fields.clone() } });
            match self.call("node.patch", vec![json!(workspace), json!(node), patch], item["generation"].as_str().map(str::to_owned)) {
                Err(e) if e.contains("stale") => continue,
                Err(e) => return eprintln!("cell outputs not kept: {e}"),
                Ok(_) => return,
            }
        }
    }

    pub fn sync_skills(&self) -> Result<Value, String> {
        let bases = self.store(|i| i.root.preferences_get().map(|p| p.get("skillBases").cloned().unwrap_or(Value::Null))).ok_or(CLOSED)?.map_err(|e| e.to_string())?;
        let rows: Vec<Value> = bases.as_array().into_iter().flatten().map(|r| json!({ "path": r["path"].as_str().unwrap_or_default(), "enabled": r["enabled"] == true })).collect();
        let (profile, home) = (&self.layout.profile, &self.layout.home);
        let result = ork_core::skills::sync(Some(profile), Some(home), Some(&json!(rows)))?;
        let names: Vec<&str> = ork_core::skills::skills("orkestri")?.into_iter().map(|(name, _)| name).collect();
        let home_text = home.to_string_lossy();
        let left = rows.iter().filter(|r| r["enabled"] != true && r["path"] != "").flat_map(|r| {
            let base = ork_core::win_resolve(&home_text, r["path"].as_str().unwrap_or_default());
            names.iter().map(move |name| Path::new(&base).join(name).join("SKILL.md"))
        }).filter(|f| f.exists()).map(|f| json!(f));
        let preserved: Vec<Value> = result["kept"].as_array().cloned().unwrap_or_default().into_iter().chain(left).collect();
        // Own (owner report 2026-11-25, BUGS #260): the terminals run with this process's home (the person's), not the
        // profile's, so an agent there never saw the Orkestri skill (it took Maestri's, `maestri: command not found`). The
        // same skills go there too, in each enabled base: written when absent or when the file there is ours (an earlier
        // copy); a file of the person's of the same name is left alone.
        let terminals_home = std::env::var("USERPROFILE").unwrap_or_default();
        if !cfg!(test) && !terminals_home.is_empty() && !terminals_home.eq_ignore_ascii_case(&home_text) { // a test never writes the real home
            let mut own = ork_core::skills::skills("orkestri")?;
            own[0].1 += &ork_core::skills::extension_manuals(profile);
            for r in rows.iter().filter(|r| r["enabled"] == true) {
                let base = ork_core::win_resolve(&terminals_home, r["path"].as_str().unwrap_or_default());
                if !Path::new(&base).starts_with(&terminals_home) {
                    continue;
                }
                for (name, text) in &own {
                    let file = Path::new(&base).join(name).join("SKILL.md");
                    let ours = std::fs::read_to_string(&file).map_or(true, |t| t.contains(&format!("name: {name}\n")) && t.contains("orkestri"));
                    if ours && std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
                        let _ = std::fs::create_dir_all(file.parent().unwrap_or(Path::new(&base)));
                        let _ = std::fs::write(&file, text);
                    }
                }
            }
        }
        Ok(json!({ "written": result["written"], "removed": result["removed"], "preserved": preserved, "skipped": result["skipped"], "refused": result.get("refused").cloned().unwrap_or(Value::Null) }))
    }

    /// main.cjs shutdown: the conversations of the running agents harvested, the terminals ended, the core stopped, the
    /// stores closed (clean shutdown recorded, root released). Blocks: never on the window's thread.
    pub fn shutdown(&self) {
        os::remove_tray();
        self.send_event("app.onQuitting", json!({}));
        if let Some(service) = self.service() {
            let (harvested, stopped) = service.quit();
            eprintln!("sessions harvested: {}", serde_json::to_string(&harvested).unwrap_or_default());
            eprintln!("terminals stopped: {}", Value::Array(stopped.iter().map(|r| r.json()).collect()));
        }
        eprintln!("core stopped: {}", self.sup.stop());
        let desktop = self.desktop.lock().unwrap().take();
        if let Some(d) = desktop {
            d.with(|_| ()); // what was queued is done first
        }
        if let Some(closed) = self.closed.lock().unwrap().take() {
            let _ = closed.recv_timeout(Duration::from_secs(5));
        }
        if let Some(mut lock) = self.home_lock.lock().unwrap().take() {
            lock.release();
        }
        self.quit.done.store(true, Ordering::SeqCst);
        if let Some(ctx) = self.ctx.get() {
            ctx.request_repaint();
        }
    }
}

/// The Orkestri that holds the data lock of `data`, when another one: its window ("Orkestri") is shown and brought to
/// the front. False when no other one runs.
/// Own (BUGS #353): Linux: the other Orkestri's window brought up by its title (wmctrl), when it runs.
#[cfg(unix)]
fn show_running(data: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(data.join(".orkestri.lock")) else { return false };
    let Some(pid) = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["pid"].as_u64()).map(|p| p as u32) else { return false };
    if pid == std::process::id() || !Path::new(&format!("/proc/{pid}")).exists() {
        return false;
    }
    let _ = std::process::Command::new("wmctrl").args(["-a", "Orkestri"]).status();
    true
}

#[cfg(windows)]
fn show_running(data: &Path) -> bool {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, GetWindowThreadProcessId, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow, IsIconic};
    let Ok(text) = std::fs::read_to_string(data.join(".orkestri.lock")) else { return false };
    let Some(pid) = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["pid"].as_u64()).map(|p| p as u32) else { return false };
    if pid == std::process::id() {
        return false;
    }
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> i32 {
        let found = unsafe { &mut *(found as *mut (u32, HWND)) };
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(h, &mut owner) };
        let mut title = [0u16; 16];
        let n = unsafe { GetWindowTextW(h, title.as_mut_ptr(), 16) } as usize;
        if owner == found.0 && String::from_utf16_lossy(&title[..n]) == "Orkestri" {
            found.1 = h;
            return 0;
        }
        1
    }
    let mut found: (u32, HWND) = (pid, std::ptr::null_mut());
    unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
    if found.1.is_null() {
        return false;
    }
    unsafe {
        ShowWindow(found.1, if IsIconic(found.1) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(found.1);
    }
    true
}

/// Own (owner report 2026-11-24, BUGS #216): the person's own folders. This process runs with its profile's (USERPROFILE,
/// APPDATA, ...), and a program started with them is not the person's: Firefox finds none of its profiles there and opens
/// an empty one.
pub fn person_homes() -> Vec<(&'static str, String)> {
    let person = crate::app_bridge::user_profile();
    if person.is_empty() {
        return vec![];
    }
    // Own (BUGS #353): Linux: the home alone (its programs find the rest from it).
    if cfg!(unix) {
        return vec![("HOME", person.clone()), ("TMPDIR", std::env::temp_dir().display().to_string())];
    }
    let drive = person.get(..2).unwrap_or_default().to_owned();
    let local = format!("{person}\\AppData\\Local");
    vec![("USERPROFILE", person.clone()), ("HOME", person.clone()), ("HOMEDRIVE", drive.clone()), ("HOMEPATH", person[drive.len()..].to_owned()),
        ("APPDATA", format!("{person}\\AppData\\Roaming")), ("TEMP", format!("{local}\\Temp")), ("TMP", format!("{local}\\Temp")), ("LOCALAPPDATA", local)]
}

/// A link or a file opened by its program of the system (the browser), with the person's own folders.
pub fn open_as_person(target: &str) -> Result<(), String> {
    if cfg!(unix) {
        return std::process::Command::new("xdg-open").arg(target).envs(person_homes()).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null()).detached().spawn().map(drop).map_err(|e| e.to_string());
    }
    std::process::Command::new("rundll32.exe").arg("url.dll,FileProtocolHandler").arg(target).envs(person_homes())
        .detached().spawn().map(drop).map_err(|e| e.to_string())
}

/// Own (owner report 2026-11-24): the conversation an agent below a terminal runs, from its own files under `home`
/// (the agents' home of the terminals): Claude Code writes `.claude/sessions/*.json` ({ pid, sessionId }), a Codex
/// process holds `.codex/thread-writer-locks/<thread>.lock` open (Windows' Restart Manager names who holds a file), and
/// Antigravity keeps the last conversation of each folder in `.gemini/antigravity-cli/cache/last_conversations.json`.
fn agent_session(home: &Path, program: &str, pids: &[u32], cwd: impl FnOnce() -> Option<String>) -> Option<String> {
    let files = |dir: PathBuf, ext: &str| -> Vec<PathBuf> {
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == ext)).collect()
    };
    match program {
        // Own (owner report 2026-11-24): only a conversation that has its file (a session with nothing said has none:
        // "No conversation found with session ID" when resumed).
        "claude" => files(home.join(".claude").join("sessions"), "json").into_iter().find_map(|f| {
            let v: Value = serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()?;
            let pid = v["pid"].as_u64()? as u32;
            let id = v["sessionId"].as_str()?.to_owned();
            let kept = std::fs::read_dir(home.join(".claude").join("projects")).into_iter().flatten().flatten().any(|d| d.path().join(format!("{id}.jsonl")).is_file());
            (pids.contains(&pid) && kept).then(|| format!("claude --resume {id}"))
        }),
        "codex" => files(home.join(".codex").join("thread-writer-locks"), "lock").into_iter().find_map(|f| {
            let thread = f.file_stem()?.to_string_lossy().into_owned();
            if thread.starts_with('.') { return None; } // its own .coordination.lock
            let kept = || codex_rollout_exists(&home.join(".codex").join("sessions"), &thread);
            (file_holders(&f).iter().any(|p| pids.contains(p)) && kept()).then(|| format!("codex resume {thread}"))
        }),
        "agy" => {
            let path = home.join(".gemini").join("antigravity-cli").join("cache").join("last_conversations.json");
            let map: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
            let norm = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
            let cwd = norm(&cwd()?);
            let id = map.as_object()?.iter().find(|(k, _)| norm(k) == cwd)?.1;
            let id = id.as_str().or_else(|| id["id"].as_str()).or_else(|| id["conversationId"].as_str())?;
            Some(format!("agy --conversation {id}"))
        }
        _ => None,
    }
}

/// Own (BUGS #621): Claude Code runs as one of `pids` with nothing said to it: its session has no transcript yet.
fn claude_unused(home: &Path, pids: &[u32]) -> bool {
    let sessions = std::fs::read_dir(home.join(".claude").join("sessions")).into_iter().flatten().flatten();
    sessions.filter_map(|f| serde_json::from_slice::<Value>(&std::fs::read(f.path()).ok()?).ok())
        .any(|v| v["sessionId"].is_string() && v["pid"].as_u64().is_some_and(|p| pids.contains(&(p as u32)))) && agent_session(home, "claude", pids, || None).is_none()
}

/// Codex's rollout of thread `thread` is written (`sessions/<y>/<m>/<d>/rollout-…-<thread>.jsonl`).
fn codex_rollout_exists(sessions: &Path, thread: &str) -> bool {
    let end = format!("-{thread}.jsonl");
    let dirs = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>();
    dirs(sessions).iter().flat_map(|y| dirs(y)).flat_map(|m| dirs(&m)).any(|d| {
        std::fs::read_dir(d).into_iter().flatten().flatten().any(|f| f.file_name().to_string_lossy().ends_with(&end))
    })
}

/// The processes that hold `file` open (Windows' Restart Manager); none when it cannot tell.
/// Own (BUGS #353): Linux: the processes with a descriptor open on `file`, from /proc.
#[cfg(unix)]
fn file_holders(file: &Path) -> Vec<u32> {
    let Ok(target) = file.canonicalize() else { return vec![] };
    let Ok(list) = std::fs::read_dir("/proc") else { return vec![] };
    list.flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()).filter(|pid| {
        std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|l| l == target))
    }).collect()
}

#[cfg(windows)]
fn file_holders(file: &Path) -> Vec<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::RestartManager::{CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources, RmStartSession};
    let wide: Vec<u16> = file.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut out = vec![];
    unsafe {
        let (mut session, mut key) = (0u32, [0u16; CCH_RM_SESSION_KEY as usize + 1]);
        if RmStartSession(&mut session, 0, key.as_mut_ptr()) != 0 {
            return out;
        }
        let names = [wide.as_ptr()];
        if RmRegisterResources(session, 1, names.as_ptr(), 0, std::ptr::null(), 0, std::ptr::null()) == 0 {
            let mut infos: Vec<RM_PROCESS_INFO> = vec![std::mem::zeroed(); 32];
            let (mut needed, mut count, mut reasons) = (0u32, infos.len() as u32, 0u32);
            if RmGetList(session, &mut needed, &mut count, infos.as_mut_ptr(), &mut reasons) == 0 {
                out = infos[..count as usize].iter().map(|i| i.Process.dwProcessId).collect();
            }
        }
        RmEndSession(session);
    }
    out
}

// ---- what the terminals need (ork-pty Host) ----

impl Host for Wiring {
    fn core_state(&self) -> String {
        self.sup.state()
    }
    fn core_address(&self) -> Option<String> {
        self.sup.address()
    }
    fn core_send(&self, kind: &str, payload: Value) -> Result<(), String> {
        self.sup.send(kind, payload, None).map_err(|e| e.message)
    }
    fn core_request(&self, kind: &str, payload: Value) -> Result<Value, ork_pty::Error> {
        self.sup.request(kind, payload).map_err(|e| ork_pty::Error { code: e.code, message: e.message })
    }
    fn preferences(&self) -> Value {
        self.store(|i| i.root.preferences_get().map(Value::Object).unwrap_or_default()).unwrap_or_default()
    }
    fn workspaces(&self) -> Vec<Value> {
        self.store(|i| i.ws.list().unwrap_or_default()).unwrap_or_default()
    }
    fn workspace(&self, id: &str) -> Result<Value, ork_pty::Error> {
        let id = id.to_owned();
        self.stored(move |i| i.ws.get(&id))
    }
    fn note_terminal_launch(&self, terminal_id: &str) -> bool {
        let id = terminal_id.to_owned();
        self.store(move |i| i.ws.note_terminal_launch(&id)).unwrap_or(false)
    }
    fn terminal_resume(&self, workspace_id: &str, terminal_id: &str) -> Result<TerminalResume, ork_pty::Error> {
        let (w, t) = (workspace_id.to_owned(), terminal_id.to_owned());
        let v = self.stored(move |i| i.ws.terminal_resume(&w, &t))?;
        Ok(TerminalResume { command: v["command"].as_str().map(str::to_owned), running: v["running"].as_str().map(str::to_owned), unresolved: v["unresolved"] == true })
    }
    fn consume_terminal_resume_command(&self, workspace_id: &str, terminal_id: &str) -> Result<Option<String>, ork_pty::Error> {
        let (w, t) = (workspace_id.to_owned(), terminal_id.to_owned());
        self.stored(move |i| i.ws.consume_terminal_resume_command(&w, &t))
    }
    fn crash_resume_command(&self, workspace_id: &str, terminal_id: &str, first: bool) -> Result<Option<String>, ork_pty::Error> {
        let (w, t) = (workspace_id.to_owned(), terminal_id.to_owned());
        self.stored(move |i| i.ws.crash_resume_command(&w, &t, first))
    }
    fn set_terminal_running_resume_command(&self, workspace_id: &str, terminal_id: &str, running: Option<&str>) -> Result<(), ork_pty::Error> {
        let (w, t, r) = (workspace_id.to_owned(), terminal_id.to_owned(), running.map(str::to_owned));
        self.stored(move |i| i.ws.set_terminal_running_resume_command(&w, &t, r.as_deref()))
    }
    fn set_terminal_resume_command(&self, workspace_id: &str, terminal_id: &str, command: Option<&str>) -> Result<bool, ork_pty::Error> {
        let (w, t, c) = (workspace_id.to_owned(), terminal_id.to_owned(), command.map(str::to_owned));
        self.stored(move |i| i.ws.set_terminal_resume_command(&w, &t, c.as_deref()))
    }
    fn set_terminal_resume_unresolved(&self, workspace_id: &str, terminal_id: &str, unresolved: bool) -> Result<bool, ork_pty::Error> {
        let (w, t) = (workspace_id.to_owned(), terminal_id.to_owned());
        self.stored(move |i| i.ws.set_terminal_resume_unresolved(&w, &t, unresolved))
    }
    fn agent_session(&self, workspace_id: &str, terminal_id: &str, program: &str, pids: &[u32]) -> Option<String> {
        let site = || {
            let w = <Self as Host>::workspace(self, workspace_id).ok()?["workspace"].clone();
            let t = w["nodes"].as_array()?.iter().map(|n| &n["content"]["terminal"]["_0"]).find(|t| t["id"] == terminal_id)?.clone();
            Some((w, t))
        };
        // Own (a friend's report 2026-11-29): Claude Code in a WSL terminal keeps its sessions in the distro's home.
        if program == "claude" && <Self as Host>::preferences(self)["wslEnabled"] != false
            && let Some((distro, user)) = site().and_then(|(w, t)| ork_pty::wsl::place(&w, &t))
            && let Some(id) = ork_pty::wsl::claude_session(&distro, user.as_deref(), terminal_id) {
            return Some(format!("claude --resume {id}"));
        }
        // Own (owner report 2026-11-30, BUGS #430: "wsl ainda n retomou a conversa, no ubuntu 24.04"): the distro's
        // `claude` may be Windows' own (npm's `claude` on the Windows Path WSL appends): it keeps its sessions in the
        // Windows home and runs as a child of the terminal's wsl.exe (checked: a Windows program started in the distro is
        // under that wsl.exe), so it is found as a local terminal's is.
        let cwd = || {
            let (_, t) = site()?;
            t["workingDirectory"].as_str().filter(|s| !s.is_empty()).map(str::to_owned).or_else(|| self.cwd_of(workspace_id, &t))
        };
        agent_session(&self.layout.home, program, pids, cwd)
    }
    fn agent_unused(&self, program: &str, pids: &[u32]) -> bool {
        program == "claude" && claude_unused(&self.layout.home, pids)
    }
    fn session_ending(&self) -> bool {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
            unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
        }
        #[cfg(unix)]
        false
    }
    fn cwd_of(&self, workspace_id: &str, terminal: &Value) -> Option<String> {
        let (w, t) = (workspace_id.to_owned(), terminal.clone());
        self.store(move |i| i.cwd_of(&w, &t)).flatten().map(|p| p.to_string_lossy().into_owned())
    }
    fn role_dir(&self, workspace_id: &str, terminal: &Value) -> Option<String> {
        let (w, t) = (workspace_id.to_owned(), terminal.clone());
        self.store(move |i| i.role_cwd_of(&w, &t)).flatten().map(|p| p.to_string_lossy().into_owned())
    }
    fn emit(&self, event: &str, payload: Value) {
        self.send_event(event, payload);
    }
    fn log(&self, line: &str) {
        eprintln!("{line}");
    }
    fn prepare_wsl(&self, distro: &str) {
        ork_pty::wsl::install_shim(distro);
        // On a thread: three runs of wsl.exe should not hold the terminal's start.
        let distro = distro.to_owned();
        std::thread::spawn(move || if let Ok(skills) = ork_core::skills::skills("orkestri") { ork_pty::wsl::install_skills(&distro, &skills) });
    }
}

// ---- what the core host needs (ork-core host::Desktop) ----

impl CoreDesktop for Wiring {
    fn workspaces(&self) -> Vec<Value> {
        self.store(|i| i.ws.list().unwrap_or_default()).unwrap_or_default()
    }
    fn mutate(&self, workspace_id: &str, generation: &Value, apply: &mut dyn FnMut(&mut Value)) -> Result<(), String> {
        // `apply` cannot travel to the stores' thread: it is applied here to the document as it is, and that document is
        // stored against the same generation (refused as stale when it moved on meanwhile).
        let (id, g) = (workspace_id.to_owned(), generation.as_str().unwrap_or_default().to_owned());
        let read = id.clone();
        let current = self.store(move |i| i.ws.get(&read)).ok_or(CLOSED)?.map_err(|e| e.to_string())?;
        if current["generation"] != *generation {
            return Err("stale".into());
        }
        let mut doc = current["workspace"].clone();
        apply(&mut doc);
        match self.store(move |i| i.ws.mutate(&id, &g, |d| { *d = doc; Ok(()) })).ok_or(CLOSED)? {
            Ok(_) => Ok(()),
            Err(e) if e.code == "stale" => Err("stale".into()),
            Err(e) => Err(e.to_string()),
        }
    }
    fn preferences(&self) -> Value {
        self.store(|i| i.root.preferences_get().map(Value::Object).unwrap_or_default()).unwrap_or_default()
    }
    fn set_preferences(&self, patch: Value) {
        // Own (BUGS #581): a role's prompt changed by its agent: the role's files follow and the app sees it now.
        let roles = patch.get("rolePresets").is_some();
        if let Some(Err(e)) = self.store(move |i| i.root.preferences_set(patch).map(|result| {
            if roles {
                i.roles_follow();
            }
            i.emit("preferences.onChanged", Value::Object(result));
        })) {
            eprintln!("preferences not kept: {e}");
        }
    }
    fn read_note(&self, workspace_id: &str, file_name: &str) -> Option<String> {
        let (w, f) = (workspace_id.to_owned(), file_name.to_owned());
        self.store(move |i| i.ws.read_note(&w, &f)).and_then(Result::ok).flatten()
    }
    fn write_note(&self, workspace_id: &str, file_name: &str, text: &str) -> Result<(), String> {
        let (w, f, t) = (workspace_id.to_owned(), file_name.to_owned(), text.to_owned());
        self.store(move |i| i.ws.write_note(&w, &f, &t)).ok_or(CLOSED)?.map_err(|e| e.to_string())
    }
    // Own (owner request 2026-11-20, BUGS #97): an extension's terminal (a window card) answers for itself
    // (app_bridge.rs `terminal_*`): running once its window is in the card, starting before.
    fn is_running(&self, terminal_id: &str) -> bool {
        self.service().is_some_and(|s| s.manager().is_running(terminal_id)) || crate::app_bridge::terminal_running(terminal_id)
    }
    fn is_starting(&self, terminal_id: &str) -> bool {
        self.service().is_some_and(|s| s.starting(terminal_id)) || crate::app_bridge::terminal_starting(terminal_id)
    }
    fn portal_op(&self, workspace_id: &str, node_id: &str, op: &str, args: &[Value]) -> Result<String, String> {
        // Own (owner request 2026-11-24, BUGS #195): the card's "Controle do agente": manual (paused by the person), read
        // only, or read and interact (the default); and whether an agent may drive it while it is not on the canvas.
        let (w, n) = (workspace_id.to_owned(), node_id.to_owned());
        let portal = self.store(move |i| i.ws.get(&w).ok().and_then(|r| r["workspace"]["nodes"].as_array()?.iter().find(|x| x["id"] == n.as_str()).map(|x| x["content"]["portal"]["_0"].clone()))).flatten().unwrap_or_default();
        match portal["agentControl"].as_str() {
            Some("manual") => return Err("Portal control is paused by the person (manual control on its card); ask them to give it back".into()),
            Some("read") if !["info", "text", "snapshot", "screenshot", "html", "logs", "wait"].contains(&op) => {
                return Err(format!("This portal is read-only for agents ({op} refused); info, text, snapshot, screenshot, html, logs and wait work"));
            }
            _ => {}
        }
        if portal["allowBackground"] == false && !crate::webview::shown(node_id) {
            return Err("Open this portal on the canvas, or allow background control on its card".into());
        }
        // Own (owner report 2026-12-08, BUGS #521): a page not open (its card off screen) is opened: the canvas brings the
        // card on screen and the step is tried again, 10 s at most (nothing ran on a page that was not there).
        let attempt = || crate::portal_ops::run(op, args, &|step| self.page_step(node_id, step));
        let end = std::time::Instant::now() + Duration::from_secs(10);
        let mut result = attempt();
        while result.as_ref().is_err_and(|e| e == crate::portal_ops::GONE) && std::time::Instant::now() < end {
            *crate::portal_ops::REVEAL.lock().unwrap() = Some(node_id.to_owned());
            if let Some(ctx) = self.ctx.get() { ctx.request_repaint(); }
            std::thread::sleep(Duration::from_millis(500));
            result = attempt();
        }
        result
    }
    // Own (BUGS #66): `orkestri code`, answered by the card's program through its bridge (app_bridge.rs); own (BUGS #94):
    // or by its package's controller.
    fn code_op(&self, workspace_id: &str, node_id: &str, op: &str, args: &[Value], cwd: &str) -> Result<String, String> {
        // Own (BUGS #83): a web app's portal card (n8n) is answered by that app's program, one for all its cards.
        let (w, n) = (workspace_id.to_owned(), node_id.to_owned());
        let content = self.store(move |i| i.ws.get(&w).ok().and_then(|r| r["workspace"]["nodes"].as_array()?.iter().find(|x| x["id"] == n.as_str()).map(|x| x["content"].clone()))).flatten().unwrap_or_default();
        let item = &content["appWindow"]["_0"];
        // Own (owner request 2026-11-20, BUGS #110): a block of a service (an n8n node) is Orkestri's to drive (its card,
        // its links, its chain's run); a service's card makes blocks (`block`, `blocks`).
        let words: Vec<String> = args.iter().map(|a| a.as_str().map_or_else(|| a.to_string(), str::to_owned)).collect();
        let doc = || { let id = workspace_id.to_owned(); self.store(move |i| i.ws.get(&id).ok().map(|r| r["workspace"].clone())).flatten().unwrap_or_default() };
        let change = |name: &str, more: Vec<Value>| -> Result<Value, String> {
            for _ in 0..3 {
                let id = workspace_id.to_owned();
                let generation = self.store(move |i| i.ws.get(&id).ok().and_then(|r| r["generation"].as_str().map(str::to_owned))).flatten();
                match self.call(name, std::iter::once(json!(workspace_id)).chain(more.iter().cloned()).collect(), generation) {
                    Err(e) if e.contains("stale") => continue,
                    other => return other,
                }
            }
            Err("the workspace kept changing; run the command again".into())
        };
        let canvas = crate::blocks::Canvas { doc: &doc, change: &change };
        if content["serviceBlock"]["_0"].is_object() {
            return crate::blocks::agent(&canvas, workspace_id, node_id, op, &words);
        }
        // Own (owner request 2026-11-26): the Docker card, answered by its extension's controller.
        // Own (owner request 2026-11-27, BUGS #377, #386): the music card, on its provider (YouTube Music here, Spotify,
        // the system's media).
        if content["music"]["_0"].is_object() {
            return crate::music::agent(&CoreDesktop::preferences(self), &content["music"]["_0"], op, &words);
        }
        if content["docker"]["_0"].is_object() {
            return crate::cards::docker::agent(op, &words);
        }
        // Own (owner verdict 2026-11-26): a remote computer, through the SSH card's controller with its connection.
        if content["ssh"]["_0"].is_object() {
            return crate::cards::ssh::agent(&content["ssh"]["_0"], op, &words, cwd);
        }
        // Own (owner 2026-11-29, BUGS #407): `view result|tools`: the card's result-only switch, as the person's.
        if op == "view" && item.is_object() {
            let views = crate::app_bridge::spec(node_id).map(|s| s["views"].clone()).filter(|v| v["result"].is_array()).ok_or("this app has no result-only view")?;
            let result = match words.first().map(String::as_str) {
                Some("result") => true,
                Some("tools") => false,
                _ => return Err("view result | view tools".into()),
            };
            if !crate::cards::app_window::put_view(node_id, &views, result) {
                return Err("its program did not take it (still starting?): try again in a moment".into());
            }
            crate::cards::app_window::mark_applied(node_id);
            change("node.patch", vec![json!(node_id), json!({ "content": { "kind": "appWindow", "patch": { "resultView": result } } })])?;
            return Ok(if result { "showing the result only".into() } else { "showing the tools".into() });
        }
        if let Some(service) = item["service"].as_str().or(content["portal"]["_0"]["app"].as_str())
            && let Some(answer) = crate::blocks::agent_on_card(&canvas, service, node_id, op, &words, item["item"].as_str())
        {
            return answer;
        }
        // Own (owner request 2026-11-20, BUGS #102): an item card (an n8n workflow) is answered by its service, the
        // card's item the op's first argument.
        if let Some(service) = item["service"].as_str() {
            let it = item["item"].as_str().ok_or("this card has no item yet: choose one in it")?;
            let args: Vec<Value> = std::iter::once(Value::from(it)).chain(args.iter().cloned()).collect();
            return crate::app_bridge::call(service, node_id, op, &args, cwd, std::time::Duration::from_secs(30));
        }
        let app = content["portal"]["_0"]["app"].as_str();
        crate::app_bridge::call(app.unwrap_or(node_id), node_id, op, args, cwd, std::time::Duration::from_secs(30))
    }
    // Own (BUGS #75): `orkestri cell run`, on the cells' kernels (notebook.rs); it waits for the outputs.
    fn cell_op(&self, workspace_id: &str, node_id: &str, op: &str) -> Result<String, String> {
        let id = workspace_id.to_owned();
        let doc = self.store(move |i| i.ws.get(&id)).ok_or(CLOSED)?.map_err(|e| e.to_string())?["workspace"].clone();
        let chain = ork_core::cells::chain_of(&doc, node_id);
        let ids = if op == "pipeline" { chain.clone() } else { vec![node_id.to_owned()] };
        let run = crate::notebook::run_of(&doc, chain, &ids, |_, f| f["code"].as_str().unwrap_or_default().to_owned());
        crate::notebook::run(run).recv_timeout(Duration::from_secs(290)).map_err(|_| "Still running after 290 s: its card shows it; `orkestri cell read` later".to_string())?
    }
    // Own (owner request 2026-12-28, BUGS #669): a terminal in manual mode asks to open another (recruits.rs).
    fn allow_recruit(&self, workspace_id: &str, terminal: &Value, what: &Value) -> Result<(), String> {
        use crate::recruits::{Answer, wait};
        let english = CoreDesktop::preferences(self)["appLanguage"].as_str().is_some_and(|l| l.starts_with("en"));
        let id = terminal["id"].as_str().unwrap_or_default();
        let answer = wait(id, what.clone(), Duration::from_secs(290), || {
            let note = json!({ "title": terminal["name"], "subtitle": what["name"], "body": if english { "Wants to open this terminal" } else { "Quer abrir este terminal" }, "workspaceId": workspace_id, "terminalId": id });
            let _ = self.events.send(("ork.notification".into(), note.clone()));
            let _ = os::notify(&note);
            if let Some(ctx) = self.ctx.get() { ctx.request_repaint(); }
        });
        match answer {
            Some(Answer::Open) => Ok(()),
            Some(Answer::No) => Err("The person refused to open this terminal. Nothing was opened. Do not ask again: go on alone, or ask them in your answer.".into()),
            None => Err("Nobody answered within 5 minutes. Nothing was opened. Say what you need in your answer; the person can put this terminal in automatic mode.".into()),
            Some(Answer::Always) => {
                let automatic = json!({ "content": { "kind": "terminal", "patch": { "isManager": true } } });
                for _ in 0..3 {
                    let w = workspace_id.to_owned();
                    let Some(Ok(now)) = self.store(move |i| i.ws.get(&w)) else { break };
                    let Some(card) = now["workspace"]["nodes"].as_array().into_iter().flatten().find(|n| n["content"]["terminal"]["_0"]["id"] == id) else { break };
                    match self.call("node.patch", vec![json!(workspace_id), card["id"].clone(), automatic.clone()], now["generation"].as_str().map(str::to_owned)) {
                        Err(e) if e.contains("stale") => continue,
                        Err(e) => eprintln!("automatic mode not kept: {e}"),
                        Ok(_) => {}
                    }
                    break;
                }
                Ok(())
            }
        }
    }
    // Own (BUGS #86): the cells exist while the Jupyter extension is installed and enabled.
    fn cells_on(&self) -> bool {
        crate::notebook::on()
    }
    // Own (BUGS #116): a drawing board's SVG checked and rasterised (cards/board.rs).
    fn svg_picture(&self, svg: &str) -> Result<String, String> {
        crate::cards::board::picture(svg)
    }
    fn attached_path(&self, workspace_id: &str, node_id: &str) -> Option<String> {
        let (w, n) = (workspace_id.to_owned(), node_id.to_owned());
        self.store(move |i| i.attached(&w, &n)).and_then(Result::ok).map(|p| p.to_string_lossy().into_owned())
    }
    // Own (BUGS #115): `orkestri open` makes its card as the page does (node.create: a file linked or copied), against
    // the generation of now (once more when the workspace moved on meanwhile).
    fn create_node(&self, workspace_id: &str, node: &Value) -> Result<(), String> {
        for _ in 0..3 {
            let id = workspace_id.to_owned();
            let generation = self.store(move |i| i.ws.get(&id).ok().and_then(|r| r["generation"].as_str().map(str::to_owned))).flatten();
            match self.call("node.create", vec![json!(workspace_id), node.clone()], generation) {
                Err(e) if e.contains("stale") => continue,
                other => return other.map(drop),
            }
        }
        Err("the workspace kept changing; run the command again".into())
    }
    // Own (BUGS #115): `orkestri shot`, a PNG of the whole screen in the workspace's media folder (the card's own copy).
    fn screen_picture(&self, workspace_id: &str) -> Result<String, String> {
        let dir = PathBuf::from(self.call("note.mediaDir", vec![json!(workspace_id)], None)?.as_str().ok_or("no media folder")?);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stamp = ork_core::iso(ork_core::now_ms()).unwrap_or_default();
        let path = dir.join(format!("screen-{}.png", stamp.get(..19).unwrap_or_default().replace([':', 'T'], "-")));
        os::screen_png(&path)?;
        Ok(path.to_string_lossy().into_owned())
    }
    // The window's own screenshot of the next frame, cut to where that area of the canvas is (portal pages, which are
    // windows of their own, are not in it).
    fn canvas_picture(&self, workspace_id: &str, area: [f64; 4]) -> Result<String, String> {
        let shown = on_screen(workspace_id, area)?;
        let ctx = self.ctx.get().ok_or("the window is not up")?.clone();
        let (tx, rx) = channel();
        ctx.request_screenshot(move |image| { let _ = tx.send(image); });
        let image = until_answered(Some(&ctx), &rx, Duration::from_secs(10)).ok_or("the window gave no picture")?;
        let scale = image.size[0] as f32 / ctx.content_rect().width().max(1.0);
        let px = |v: f32, max: usize| ((v * scale).round().max(0.0) as usize).min(max);
        let (x0, y0, x1, y1) = (px(shown.min.x, image.size[0]), px(shown.min.y, image.size[1]), px(shown.max.x, image.size[0]), px(shown.max.y, image.size[1]));
        if x1 <= x0 || y1 <= y0 { return Err("nothing of it is on screen".into()); }
        let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
        for y in y0..y1 { for x in x0..x1 { rgba.extend_from_slice(&image.pixels[y * image.size[0] + x].to_array()); } }
        let dir = std::env::temp_dir().join("orkestri-shots");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("canvas-{}.png", ork_core::now_ms() as u64));
        image::save_buffer(&path, &rgba, (x1 - x0) as u32, (y1 - y0) as u32, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    }
    // Own (owner report 51): the screen's last lines as plain text, not the raw output with its escape sequences.
    fn visible_text(&self, terminal_id: &str, lines: usize) -> String {
        if crate::app_bridge::is_terminal(terminal_id) {
            return crate::app_bridge::terminal_screen(terminal_id, lines);
        }
        self.service().map(|s| s.screen_text(terminal_id, lines)).unwrap_or_default()
    }
    fn quiet_ms(&self, terminal_id: &str) -> Option<u64> {
        self.service()?.manager().quiet_ms(terminal_id)
    }
    fn bracketed_paste(&self, terminal_id: &str) -> bool {
        self.service().is_some_and(|s| s.bracketed_paste(terminal_id))
    }
    fn takes_input(&self, terminal_id: &str) -> bool {
        if crate::app_bridge::is_terminal(terminal_id) {
            return crate::app_bridge::terminal_ready(terminal_id);
        }
        self.bracketed_paste(terminal_id)
    }
    fn write(&self, terminal_id: &str, data: &str) {
        if crate::app_bridge::is_terminal(terminal_id) {
            if let Err(e) = crate::app_bridge::terminal_write(terminal_id, data) {
                eprintln!("terminal {terminal_id}: {e}");
            }
            return;
        }
        if let Some(Err(e)) = self.service().map(|s| s.write(terminal_id, data)) {
            eprintln!("{e}");
        }
    }
    fn start_terminal(&self, workspace_id: &str, fields: &Value) -> Result<(), String> {
        self.service().ok_or(CLOSED)?.start(workspace_id, fields).map(drop).map_err(|e| e.message)
    }
    fn stop_terminal(&self, terminal_id: &str) -> Result<Value, String> {
        Ok(self.service().ok_or(CLOSED)?.kill(terminal_id).json())
    }
    fn emit(&self, event: &str, payload: Value) {
        // activity.cjs: the core's list of unanswered messages is heard on its way to the page.
        if event == "core.asksInFlight" {
            self.activity.lock().unwrap().core_says(&payload);
        }
        self.send_event(event, payload);
        // Own (BUGS #113): a link in use is painted at once, on an idle canvas too.
        if event == "core.transferActive" && let Some(ctx) = self.ctx.get() {
            ctx.request_repaint();
        }
    }
    fn changed(&self, workspace_id: &str) {
        self.told(workspace_id);
    }
    fn log(&self, line: &str) {
        eprintln!("{line}");
    }
    fn chat_say(&self, workspace_id: &str, terminal_id: &str, text: &str, progress: bool, thread: Option<&str>) -> Option<Result<String, String>> {
        let (w, t, x, th) = (workspace_id.to_owned(), terminal_id.to_owned(), json!(text), thread.map(str::to_owned));
        let said = self.store(move |i| i.chat_say(&w, &t, &x, progress, th.as_deref()));
        Some(said.ok_or(CLOSED.to_owned()).and_then(|r| r.map(|v| v["thread"].as_str().unwrap_or_default().to_owned()).map_err(|e| e.to_string())))
    }
    fn chat_recall(&self, workspace_id: &str, terminal_id: &str, thread: &str, turns: f64) -> Option<Result<Vec<Value>, String>> {
        let (w, t, th) = (workspace_id.to_owned(), terminal_id.to_owned(), thread.to_owned());
        let turns = turns.is_finite().then_some(turns as i64);
        let read = self.store(move |i| i.chat_recall(&w, &t, &th, turns));
        Some(read.ok_or(CLOSED.to_owned()).and_then(|r| r.map(|v| v.as_array().cloned().unwrap_or_default()).map_err(|e| e.to_string())))
    }
    fn has_roles(&self) -> bool {
        true
    }
    fn assign_role(&self, generation: &Value, terminal_id: &str, role_id: &str) -> Result<Value, String> {
        let (g, t, r) = (generation.as_str().unwrap_or_default().to_owned(), terminal_id.to_owned(), role_id.to_owned());
        match self.store(move |i| i.invoke("agent.assignRole", vec![json!(t), json!(r)], Some(g))).ok_or(CLOSED)? {
            Err(e) if e.code == "stale" => Err("stale".into()),
            other => other.map_err(|e| e.to_string()),
        }
    }
}

// ---- the closures of ork-desktop (main.cjs handlers that reach the terminals, the core and the system) ----

fn options(w: &Arc<Wiring>, closed: Sender<()>) -> Options {
    let (t, r, b, d, c, s, st, a, q) = (w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), w.clone(), w.clone());
    let (s2, cap, nt) = (w.clone(), w.clone(), w.clone());
    let data = w.layout.data.clone();
    let webview = w.layout.profile.join("WebView2");
    crate::webview::forget_pending(&webview); // before any page exists
    let package = include_str!("../../../version.json");
    let version = package.split("\"version\"").nth(1).and_then(|rest| rest.split('"').nth(1)).unwrap_or("0.0.0").to_owned();
    Options {
        terminal: Box::new(move |m, args| {
            let Some(service) = t.service().cloned() else { return not_wired("terminal") };
            let text = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default().to_owned();
            let number = |i: usize| args.get(i).and_then(Value::as_f64).unwrap_or(0.0);
            let message = |e: ork_pty::Error| e.message;
            match m {
                // Started on a thread of its own: the start reads the stores, which are busy with this very call.
                "terminal.start" => {
                    let (workspace, id) = (text(0), text(1));
                    let info = service.info(&id);
                    later(move || if let Err(e) = service.start_card(&workspace, &id) { eprintln!("terminal {id} not started: {e}") });
                    Ok(info)
                }
                "terminal.kill" => Ok(service.kill(&text(0)).json()),
                "terminal.write" => service.write(&text(0), &text(1)).map(Value::from).map_err(message),
                "terminal.getScrollback" => Ok(service.get_scrollback(&text(0)).into()),
                "terminal.resize" => service.resize(&text(0), number(1) as i64, number(2) as i64).map(Value::from).map_err(message),
                "terminal.sessionState" => Ok(service.info(&text(0))),
                "terminal.processList" => service.process_list(&text(0)).map_err(message),
                "terminal.processStop" => service.process_stop(&text(0), number(1) as u32, &text(2)).map_err(message),
                _ => not_wired(m),
            }
        }),
        is_running: Box::new(move |id| r.service().is_some_and(|s| s.manager().is_running(id))),
        bracketed: Box::new(move |id| b.service().is_some_and(|s| s.bracketed_paste(id))),
        // facade.deliver, checked here and typed on a thread of its own: it waits between its writes and reads the stores.
        deliver: Box::new(move |id, prompt| {
            let Some(facade) = d.facade.get().cloned() else { return not_wired("deliver") };
            // Own (BUGS #112): an extension's terminal (Warp) runs as the core sees it, its window in the card.
            if !CoreDesktop::is_running(&*d, id) {
                return Err(CoreError::new("terminal-not-running", id).message);
            }
            if d.sup.state() != "ready" {
                return Err(CoreError::new("not-ready", "promptDeliveryPlan").message);
            }
            let (id, prompt) = (json!(id), prompt.to_owned());
            later(move || if let Err(e) = facade.deliver(&id, &prompt) { eprintln!("delivery failed: {}", e.message) });
            Ok(())
        }),
        core: Box::new(move |m, args| match m {
            // Reached here only from preferences.set (the page's own call is answered by the bridge): it reads the stores.
            "skills.sync" => {
                let w = c.clone();
                later(move || if let Err(e) = w.sync_skills() { eprintln!("skills not synced: {e}") });
                Ok(Value::Null)
            }
            m if m.starts_with("profiles.") => {
                let a = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
                let request = match m {
                    "profiles.list" => json!({ "operation": "list" }),
                    "profiles.create" => json!({ "operation": "create", "name": a(0) }),
                    "profiles.rename" => json!({ "operation": "rename", "id": a(0), "name": a(1) }),
                    "profiles.select" => json!({ "operation": "select", "id": a(0) }),
                    _ => json!({ "operation": "delete", "id": a(0) }),
                };
                let answer = ork_core::profiles::ProfileStore::new(&data)?.handle(&request);
                if answer["ok"] == true { Ok(answer["result"].clone()) } else { Err(format!("Orkestri profiles: {}", answer["result"]["error"].as_str().unwrap_or("failed"))) }
            }
            _ => match c.facade.get() {
                Some(facade) => facade.invoke(m, args).unwrap_or_else(|| Err(CoreError::new("not-implemented", m))).map_err(|e| e.message),
                None => not_wired("core"),
            },
        }),
        core_sync: Box::new(move || { let _ = s.syncs.get().map(|tx| tx.send(false)); }),
        core_settings: Box::new(move || { let _ = s2.syncs.get().map(|tx| tx.send(true)); }),
        start_stored: Box::new(move || {
            if let Some(service) = st.service().cloned() {
                later(move || service.start_stored());
            }
        }),
        // activity.cjs of: output, the core's messages and a chat message waiting for its answer (told by the desktop).
        activity_of: Box::new(move |id, chat_awaits| {
            let quiet = a.service().and_then(|s| s.manager().still_ms(id));
            a.activity.lock().unwrap().of(id, quiet, chat_awaits).0.to_owned()
        }),
        trash: Box::new(os::trash),
        save_dialog: Box::new(os::save_dialog),
        open_dialog: Box::new(os::open_dialog),
        clipboard_text: Box::new(os::clipboard_text),
        clipboard_image: Box::new(os::clipboard_png),
        // webview: the picture is taken on the window's thread, which answers it in its frame (or while it waits for the
        // portal.capture / portal.copyScreenshot call that asked it: bridge.rs).
        capture: Box::new(move |id, area| {
            let (answer, picture) = channel();
            cap.captures.0.send((id, area.cloned(), answer)).map_err(|e| e.to_string())?;
            until_answered(cap.ctx.get(), &picture, crate::webview::STALL).ok_or_else(|| crate::portal_ops::NOT_RESPONDING.to_string())?
        }),
        // webview: a partition is a WebView2 profile `portal-<scope>` of the environment webview.rs opens; its folder goes
        // (at the next start when a page still holds it).
        portal_storage: Box::new(move |partition| crate::webview::forget_folder(&webview, partition)),
        // Own (owner request 2026-11-19): every notification is also kept in the app's list (notifications.rs).
        notify: Box::new(move |note| {
            let _ = nt.events.send(("ork.notification".into(), note.clone()));
            os::notify(note)
        }),
        // The stores close with this closure: the quit waits for `closed` to hang up.
        keep_awake: Box::new(move |on| {
            let _held = &closed;
            ork_desktop::system::keep_awake(on)
        }),
        // updates.restartAndInstall: the window runs the quit sequence and the app starts again.
        quit: Box::new(move || {
            q.quit.restart.store(true, Ordering::SeqCst);
            q.quit.asked.store(true, Ordering::SeqCst);
            if let Some(ctx) = q.ctx.get() {
                ctx.request_repaint();
            }
            Ok(())
        }),
        install_dir: w.layout.install.clone(),
        version,
        pointer_file: Some(w.layout.pointer.clone()),
        // Own (owner report 2026-11-24, BUGS #216): links and files open with the person's own folders.
        open_url: Box::new(open_as_person),
        open_path: Box::new(|p| open_as_person(&p.to_string_lossy())),
        ..Options::default()
    }
}

/// Everything main.cjs makes before the window, on `layout`. `spawn` replaces ConPTY (tests); `sup` is the core's
/// supervisor, not started. Answers the wiring and the events for the window.
pub fn wire(layout: Layout, sup: Supervisor, spawn: Option<SpawnFn>, provider: bool) -> Result<(Arc<Wiring>, Receiver<(String, Value)>), String> {
    let (events, raw) = channel();
    let (closed_tx, closed_rx) = channel();
    let w = Arc::new(Wiring {
        desktop: Mutex::new(None), sup, service: OnceLock::new(), facade: OnceLock::new(), syncs: OnceLock::new(), activity: Mutex::default(), events: events.clone(),
        closed: Mutex::new(Some(closed_rx)), captures: { let (tx, rx) = channel(); (tx, Mutex::new(rx)) }, steps: { let (tx, rx) = channel(); (tx, Mutex::new(rx)) }, home_lock: Mutex::new(None), layout, ctx: OnceLock::new(), quit: Quit::default(),
    });
    // Own (BUGS #627): what the desktop says goes by coop on its way to the window, which may be hidden and not listening.
    let (said, says) = channel::<(String, Value)>();
    std::thread::Builder::new().name("orkestri-events".into()).spawn(move || for (name, payload) in says {
        crate::coop::heard(&name, &payload);
        if events.send((name, payload)).is_err() {
            return;
        }
    }).map_err(|e| e.to_string())?;
    let desktop = Desktop::open(&w.layout.data, options(&w, closed_tx), said).map_err(|e| format!("Orkestri cannot open its data: {e}"))?;
    *w.desktop.lock().unwrap() = Some(desktop);
    if let Err(e) = w.sync_skills() {
        eprintln!("skills not synced: {e}");
    }
    // The core host: the management routes, the facade, and the core's registry following the stores.
    let home = w.layout.home.to_string_lossy().into_owned();
    let management = Arc::new(Management::new(w.sup.clone(), w.clone(), &home));
    let facade = Facade::new(w.sup.clone(), w.clone(), &w.layout.data.to_string_lossy(), Some(management));
    let _ = w.facade.set(facade.clone());
    // Own (BUGS #75): a notebook cell's outputs are kept in its card when it ends.
    let keeper = Arc::downgrade(&w);
    crate::notebook::persist_with(Box::new(move |ws, node, fields| if let Some(w) = keeper.upgrade() { w.keep_cell(ork_core::cells::KIND, ws, node, fields) }));
    // Own (BUGS #110): and a block's output and workflow.
    let keeper = Arc::downgrade(&w);
    crate::blocks::persist_with(Box::new(move |ws, node, fields| if let Some(w) = keeper.upgrade() { w.keep_cell(ork_core::cells::BLOCK, ws, node, fields) }));
    let (syncs, asked) = channel::<bool>();
    let follower = facade.clone();
    std::thread::Builder::new().name("orkestri-core-sync".into()).spawn(move || {
        while let Ok(mut settings) = asked.recv() {
            while let Ok(more) = asked.try_recv() {
                settings |= more;
            }
            follower.sync();
            if settings {
                follower.sync_settings();
            }
        }
    }).map_err(|e| e.to_string())?;
    let _ = w.syncs.set(syncs);
    // The terminals: the process helper is the only way a process is force-ended.
    let helper = provider.then(|| Arc::new(ork_proc::Helper) as Arc<dyn ork_proc::Provider>);
    let service = TerminalService::new(w.clone(), ServiceOptions { core_exe: w.layout.cli.to_string_lossy().into_owned(), provider: helper.clone(), processes: helper, spawn, ..ServiceOptions::default() });
    service.track_sessions(); // Own (owner report 2026-11-24): conversations survive a crash
    let _ = w.service.set(service);
    // The window repaints when anything arrives for it (terminal output included).
    let (to_window, window) = channel();
    let pump = w.clone();
    std::thread::Builder::new().name("orkestri-events".into()).spawn(move || {
        for event in raw {
            if to_window.send(event).is_err() {
                break;
            }
            if let Some(ctx) = pump.ctx.get() {
                ctx.request_repaint();
            }
        }
    }).map_err(|e| e.to_string())?;
    Ok((w, window))
}

/// main.cjs whenReady after the stores: the core started with its boot frames, the stored terminals started.
pub fn start(w: &Arc<Wiring>) {
    let facade = w.facade.get().unwrap().clone();
    facade.sync();
    let (frames, states) = (w.clone(), w.clone());
    let started = w.sup.start(Arc::new(move |frame| frames.facade.get().unwrap().on_frame(frame)), Arc::new(move |state, detail| {
        // A core that has just become ready holds no message yet; in any other state what it held is not known.
        if state == "ready" { states.activity.lock().unwrap().core_says(&json!({ "asks": {} })) } else { states.activity.lock().unwrap().core_gone() }
        eprintln!("core {state}{}", if detail.is_null() { String::new() } else { format!(" {detail}") });
    }));
    if let Err(e) = started {
        eprintln!("core not started: {e}");
    }
    let service = w.service().unwrap().clone();
    later(move || service.start_stored());
    watch_work(Arc::downgrade(w));
    crate::lead_agent::start(w); // Own (BUGS #674)
    watch_chats(Arc::downgrade(w));
}

/// Own (owner request 2026-11-20, BUGS #103): the chat of a terminal in chat mode shows what its Claude Code or Codex
/// says, read from the agent's own transcript (ork_desktop::transcript), and a message of the chat is typed into it as
/// it is. Any other program keeps the framed prompt and `orkestri say`. A transcript is followed while its agent runs
/// and the chat is shown, looked at every second; the chat shows the session the agent is in, from its start (a new
/// one, after /clear or /new, starts the chat over).
fn watch_chats(w: std::sync::Weak<Wiring>) {
    use ork_desktop::transcript::{self, Agent, Tail};
    use std::time::SystemTime;
    struct Watch { agent: (u32, String), tail: Option<Tail>, told: Option<bool>, looked: Option<std::time::Instant>, chat: bool }
    let _ = std::thread::Builder::new().name("orkestri-chat-watch".into()).spawn(move || {
        // The agents' folders of the terminals: those of this run's environment, then the person's own.
        let folders = |var: &str, name: &str| {
            let mut found: Vec<PathBuf> = std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from).into_iter().collect();
            for home in [std::env::var("USERPROFILE").unwrap_or_default(), crate::app_bridge::user_profile()].iter().filter(|h| !h.is_empty()) {
                let folder = Path::new(home).join(name);
                if !found.contains(&folder) { found.push(folder); }
            }
            found
        };
        let (claude_dirs, codex_homes) = (folders("CLAUDE_CONFIG_DIR", ".claude"), folders("CODEX_HOME", ".codex"));
        let mut watches: std::collections::HashMap<String, Watch> = Default::default();
        // BUGS #532: what the WSL distro of each terminal said last, and when: its Claude's Linux pid and transcript.
        let mut in_wsl: std::collections::HashMap<String, (std::time::Instant, Option<(u32, String)>)> = Default::default();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let Some(w) = w.upgrade() else { return };
            let Some(service) = w.service().cloned() else { continue };
            watches.retain(|id, _| service.manager().is_running(id));
            let shown: Vec<(String, u32, Value, Value)> = CoreDesktop::workspaces(&*w).iter().flat_map(|row| {
                let ws = row["workspace"]["id"].as_str().unwrap_or_default().to_owned();
                let wsl = json!({ "wslConfig": row["workspace"]["wslConfig"] });
                // Own (BUGS #395, #468, #224): an agent's terminal is read for the meter, the tasks it leaves running and its
                // chat. BUGS #493: every terminal, its process tree telling whether an agent runs in it: one typed into a
                // plain shell (`claude` in PowerShell) has no agentType and was never read, so its tasks never showed.
                let terminals = row["workspace"]["nodes"].as_array().into_iter().flatten().map(|n| &n["content"]["terminal"]["_0"]);
                terminals.filter_map(|t| Some((ws.clone(), service.manager().pid(t["id"].as_str()?)?, t.clone(), wsl.clone()))).collect::<Vec<_>>()
            }).collect();
            // A chat switched off forgets its watch: switched on again it reads the conversation as it is then.
            watches.retain(|id, _| shown.iter().any(|s| s.2["id"] == id.as_str()));
            in_wsl.retain(|id, _| shown.iter().any(|s| s.2["id"] == id.as_str()));
            if shown.is_empty() { continue; }
            let Some(trees) = ork_proc::trees(&shown.iter().map(|s| s.1).collect::<Vec<_>>()) else { continue };
            for (ws, pid, t, wsl) in shown {
                let id = t["id"].as_str().unwrap_or_default().to_owned();
                // The agent nearest the shell: the tree is breadth first, the shell itself first.
                let tree = trees.iter().find(|tree| tree.0 == pid).map(|tree| &tree.2);
                let windows = tree.and_then(|ps| ps.iter().skip(1).find_map(|p| transcript::agent_of(&p.exe, p.pid, &claude_dirs).map(|kind| (kind, (p.pid, p.creation_time.clone()), None))));
                // Own (owner report 2026-12-08, BUGS #532): a Claude Code installed in the WSL distro of a terminal that runs
                // wsl.exe is no Windows process: it is asked of the distro, every 5 s, with the transcript it writes there.
                let runs_wsl = tree.is_some_and(|ps| ps.iter().any(|p| p.exe.rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case("wsl.exe"))));
                let linux = if windows.is_some() || !runs_wsl { in_wsl.remove(&id); None } else {
                    if in_wsl.get(&id).is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(5)) {
                        let shell = t["shellPath"].as_str().filter(|s| !s.is_empty()).map(str::to_owned).unwrap_or_else(|| CoreDesktop::preferences(&*w)["preferredShellPath"].as_str().unwrap_or_default().to_owned());
                        // Its workspace's or its own distro, the one its shell or command names, else (`wsl` typed in it) the default.
                        let distro = ork_pty::wsl::place(&wsl, &t).or_else(|| ork_pty::wsl::runs_wsl(&shell, t["command"].as_str()).map(|d| (d, None)))
                            .or_else(|| ork_pty::wsl::distros().into_iter().next().map(|d| (d, None)));
                        let claude = distro.and_then(|(d, user)| ork_pty::wsl::claude_transcript(&d, user.as_deref(), &id));
                        in_wsl.insert(id.clone(), (std::time::Instant::now(), claude));
                    }
                    in_wsl[&id].1.clone().map(|(pid, path)| (Agent::Claude, (pid, "wsl".to_owned()), Some(PathBuf::from(path))))
                };
                let Some((kind, agent, linux_path)) = windows.or(linux) else {
                    crate::tasks::forget(&id);
                    // Own (owner report 2026-12-02, BUGS #479): the agent left (an error, an exit): a chat that waited on it
                    // is told, with the last lines of its screen, and stops waiting.
                    if watches.remove(&id).is_some() {
                        let lines: Vec<String> = crate::terminal_view::View::screen_text(&id, service.manager()).into_iter().map(|l| l.trim_end().to_owned()).filter(|l| !l.is_empty()).collect();
                        let last = lines[lines.len().saturating_sub(12)..].join("
");
                        w.store(move |i| {
                            let mut said = vec![];
                            if i.chat_awaits(&id) && !last.is_empty() { said.push(transcript::Heard::Agent(format!("```
{last}
```"))); }
                            said.push(transcript::Heard::Done);
                            i.chat_heard(&ws, &id, false, said)
                        });
                    }
                    continue;
                };
                let taken: Vec<PathBuf> = watches.iter().filter(|(other, _)| **other != id).filter_map(|(_, w)| Some(w.tail.as_ref()?.path.clone())).collect();
                let watch = watches.entry(id.clone()).or_insert_with(|| Watch { agent: agent.clone(), tail: None, told: None, looked: None, chat: false });
                if watch.agent != agent { *watch = Watch { agent: agent.clone(), tail: None, told: None, looked: None, chat: false }; }
                // Own (owner report 2026-12-02, BUGS #478): while the chat is not shown its transcript is read for the meter
                // and the tasks only; the chat shown again reads it from its start, so what was said in the terminal is
                // there (what the chat holds already is not kept twice).
                let chat = t["prefersChatMode"] == true || crate::voice::speaking(&id);
                if chat && !watch.chat { (watch.tail, watch.looked) = (None, None); }
                watch.chat = chat;
                let path = match kind {
                    Agent::Claude => linux_path.or_else(|| transcript::claude_transcript(&claude_dirs, agent.0, &agent.1)),
                    // Own (owner request 2026-11-24): looked for again every 5 s, so that a `/new` is followed.
                    Agent::Codex if watch.looked.is_none_or(|at| at.elapsed() >= Duration::from_secs(5)) => {
                        watch.looked = Some(std::time::Instant::now());
                        let started = agent.1.parse::<u64>().map_or(0, |ft| (ft / 10_000).saturating_sub(11_644_473_600_000));
                        let cwd = Host::cwd_of(&*w, &ws, &t).or_else(|| t["workingDirectory"].as_str().map(str::to_owned));
                        transcript::codex_rollout(&codex_homes, started, cwd.as_deref(), &taken)
                    }
                    Agent::Codex => None,
                };
                // Own (owner request 2026-11-24): the chat shows the agent's conversation as it is: a session taken up (the chat
                // switched on, /clear, /new, a session resumed) is read from its start; another conversation (BUGS #517)
                // empties the chat's topic.
                let mut heard = vec![];
                if let Some(path) = path.filter(|p| watch.tail.as_ref().is_none_or(|t| t.path != *p)) {
                    heard.push(transcript::Heard::Cleared(path.display().to_string()));
                    watch.tail = Some(Tail::new(path, kind, SystemTime::UNIX_EPOCH));
                }
                heard.extend(watch.tail.as_mut().map(Tail::read).unwrap_or_default());
                crate::tasks::heard(&id, watch.tail.as_ref().map(|t| t.path.as_path()), &heard);
                // Own (BUGS #395): the tokens go to the meter; a terminal followed only for it gives its chat nothing.
                for h in &heard {
                    match h {
                        transcript::Heard::Cleared(_) => crate::meter::clear(&id),
                        transcript::Heard::Tokens(tokens) => crate::meter::record(&id, tokens),
                        _ => {}
                    }
                }
                if !chat {
                    continue;
                }
                // A Claude whose session file names no transcript of its own is read nowhere: it keeps the framed prompt.
                let native = kind == Agent::Codex || watch.tail.is_some();
                if !heard.is_empty() || watch.told != Some(native) {
                    watch.told = Some(native);
                    w.store(move |i| i.chat_heard(&ws, &id, native, heard));
                }
            }
        }
    });
}

/// Own (owner request 2026-11-19): "Monitorar Atividade" of a terminal ("avisa quando o trabalho termina"): a terminal
/// with it on that worked (activity.rs `working`) for 10 s or more and then went quiet is told, as a notification of the
/// system and of the app's list. ponytail: activity is output and messages, not the agent's own "done"; a long-running
/// silent program reads as done. Read every 2 s while the app runs.
fn watch_work(w: std::sync::Weak<Wiring>) {
    let _ = std::thread::Builder::new().name("orkestri-work-watch".into()).spawn(move || {
        let mut since: std::collections::HashMap<String, std::time::Instant> = Default::default();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let Some(w) = w.upgrade() else { return };
            let Some(service) = w.service().cloned() else { continue };
            let english = CoreDesktop::preferences(&*w)["appLanguage"].as_str().is_some_and(|l| l.starts_with("en"));
            for row in CoreDesktop::workspaces(&*w) {
                let ws = &row["workspace"];
                for node in ws["nodes"].as_array().into_iter().flatten() {
                    let t = &node["content"]["terminal"]["_0"];
                    let Some(id) = t["id"].as_str().filter(|_| t["monitorWithOmbro"] != false) else { continue };
                    let quiet = service.manager().still_ms(id);
                    let state = w.activity.lock().unwrap().of(id, quiet, false).0;
                    match (state, since.get(id)) {
                        ("working", None) => { since.insert(id.to_owned(), std::time::Instant::now()); }
                        ("working", Some(_)) => {}
                        (_, Some(start)) => {
                            if state == "idle" && start.elapsed() >= Duration::from_secs(20) {
                                let note = json!({ "title": t["name"], "subtitle": ws["name"], "body": if english { "Finished working" } else { "Terminou o trabalho" },
                                    "workspaceId": ws["id"], "terminalId": id });
                                let _ = w.events.send(("ork.notification".into(), note.clone()));
                                if os::TURN.load(std::sync::atomic::Ordering::Relaxed) {
                                    let _ = os::notify(&note);
                                }
                            }
                            since.remove(id);
                        }
                        _ => {}
                    }
                }
            }
        }
    });
}

// ---- launch.cjs: the profile, its homes and the environment of everything this run starts ----

/// Own (owner report 2026-11-20, BUGS #102): the folders Windows gives every profile, in the home every program of this
/// run gets as USERPROFILE. Without `AppData\Local` NVIDIA's OpenGL/Vulkan driver, at a program's first GPU start,
/// walked all of C:\Program Files on that program's window thread (measured: Warp OSS answered nothing for more than
/// 5 minutes, its card stuck on "Iniciando"; with the folder, its GPU start took 1 s), and Zed panicked (BUGS #72).
fn windows_folders(home: &Path) -> std::io::Result<()> {
    if cfg!(unix) {
        return Ok(());
    }
    ["AppData\\Local", "AppData\\LocalLow", "AppData\\Roaming"].iter().try_for_each(|d| std::fs::create_dir_all(home.join(d)))
}

/// Variables of the launching shell that are not passed on, by name only.
fn not_inherited(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    n.starts_with("ORKESTRI_") || n.starts_with(&ork_store::old_name().to_ascii_uppercase()) || n.starts_with("AZURE_OPENAI_") && (n.contains("KEY") || n.contains("TOKEN"))
        || ["CODEX_HOME", "CLAUDE_CONFIG_DIR", "CLAUDE_SECURESTORAGE_CONFIG_DIR", "OPENAI_API_KEY", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN", "CODEX_API_KEY", "GH_TOKEN", "GITHUB_TOKEN", "NODE_OPTIONS", "NODE_PATH", "ELECTRON_RUN_AS_NODE"].contains(&n.as_str())
        // Own (benchmark 2026-11-20): the session of a Claude Code that started this app is not its terminals' session:
        // its marker turns transcript saving off in every Claude of the app, its socket and token are that session's.
        || ["CLAUDECODE", "CLAUDE_PID", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_CHILD_NOTES_DIR", "CLAUDE_CODE_BRIDGE_SESSION_ID",
            "CLAUDE_CODE_MESSAGING_SOCKET", "CLAUDE_CODE_MESSAGING_TOKEN", "CLAUDE_CODE_SESSION_ATTENDED", "CLAUDE_CODE_SSE_PORT"].contains(&n.as_str())
}

/// The search path without any folder of an installed copy of the old product: its command (named after it) would talk
/// to that app, not to this one. Own (owner request 2026-11-18).
fn without_old_cli(search: &str) -> String {
    let old = ork_store::old_name();
    let programs = format!("\\programs\\{old}");
    let theirs = |dir: &str| {
        let lower = dir.trim_end_matches(['\\', '/']).to_ascii_lowercase();
        lower.contains(&format!("{programs}\\")) || lower.ends_with(&programs)
            || ["", ".cmd", ".exe", ".ps1", ".bat"].iter().any(|ext| !dir.is_empty() && Path::new(dir).join(format!("{old}{ext}")).is_file())
    };
    let sep = if cfg!(windows) { ";" } else { ":" };
    search.split(sep).filter(|d| !theirs(d)).collect::<Vec<_>>().join(sep)
}

/// Own (owner request 2026-11-20, BUGS #100): the terminals of profile home `home` are signed in with the Claude Code and
/// Codex logins of the person's own profile folder `person`, when they have them, and keep the profile's own settings,
/// skills and history. Claude Code reads its login from CLAUDE_SECURESTORAGE_CONFIG_DIR (2.1.x; not in its docs), its
/// settings from CLAUDE_CONFIG_DIR. Codex has no such variable, but reads and writes its auth.json through a link (it
/// resolves it before its atomic replace); Claude Code refuses a linked login file. Nothing secret is copied into the
/// profile. Answers the variables to set.
fn share_logins(home: &Path, person: &Path) -> Vec<(&'static str, String)> {
    if home.canonicalize().ok() == person.canonicalize().ok() {
        return vec![];
    }
    let mut env = vec![];
    if person.join(".claude").join(".credentials.json").is_file() {
        env.push(("CLAUDE_SECURESTORAGE_CONFIG_DIR", person.join(".claude").to_string_lossy().into_owned()));
    }
    let (theirs, ours) = (person.join(".codex").join("auth.json"), home.join(".codex").join("auth.json"));
    if theirs.is_file() && std::fs::read_link(&ours).ok().as_ref() != Some(&theirs) {
        // Made beside it, then put in its place: a link that cannot be made (no Developer Mode) leaves the profile's own.
        let link = ours.with_extension("json.link");
        let _ = std::fs::remove_file(&link);
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&theirs, &link);
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&theirs, &link);
        if let Err(e) = linked.and_then(|_| std::fs::rename(&link, &ours)) {
            eprintln!("Codex login not shared with the terminals: {e}");
        }
    }
    env
}

const SKILLS_BEGIN: &str = "# orkestri: begin (the old product's skills, off in these terminals; rewritten at each start)";
const SKILLS_END: &str = "# orkestri: end";

/// Own (owner report 2026-11-23, BUGS #146): Codex reads the skills of `~/.agents/skills` of the person's real home (it asks
/// Windows for that folder, so the profile's USERPROFILE does not move it), and among them the old product's, which name a
/// command that is not here: the agent read one, tried it, failed, and only then found `orkestri`. The profile's Codex
/// config turns them off for the profile's terminals, in a block of lines Orkestri owns and rewrites at each start (what
/// is outside it is the person's and Codex's); no block when there are none. The person's own folders are not touched.
fn hide_old_skills(home: &Path, person: &Path) {
    if home.canonicalize().ok() == person.canonicalize().ok() {
        return;
    }
    let old = ork_store::old_name().to_ascii_lowercase();
    let mut paths: Vec<String> = std::fs::read_dir(person.join(".agents").join("skills")).into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().starts_with(&old))
        .map(|e| e.path().join("SKILL.md")).filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned()).filter(|p| !p.contains(['\'', '\n'])).collect();
    paths.sort();
    let file = home.join(".codex").join("config.toml");
    let before = std::fs::read_to_string(&file).unwrap_or_default();
    let kept = match (before.find(SKILLS_BEGIN), before.find(SKILLS_END)) {
        (Some(a), Some(b)) if a < b => format!("{}{}", &before[..a], before[b + SKILLS_END.len()..].trim_start_matches(['\r', '\n'])),
        _ => before.clone(),
    };
    let mut next = kept.trim_end().to_owned();
    if !paths.is_empty() {
        if !next.is_empty() {
            next.push_str("\n\n");
        }
        next.push_str(SKILLS_BEGIN);
        next.push('\n');
        for path in paths {
            // A literal string: a Windows path needs no escaping in it.
            next.push_str(&format!("[[skills.config]]\npath = '{path}'\nenabled = false\n\n"));
        }
        next.push_str(SKILLS_END);
    }
    if !next.is_empty() {
        next.push('\n');
    }
    if next != before {
        let tmp = file.with_extension("toml.tmp");
        if let Err(e) = std::fs::write(&tmp, &next).and_then(|_| std::fs::rename(&tmp, &file)) {
            eprintln!("Codex skills of the old product not turned off: {e}");
        }
    }
}

/// The page's own `<input type="file" multiple>` (Canvas.jsx, the attach tool): the files chosen in the system's box.
pub fn pick_files() -> Result<serde_json::Value, String> {
    os::open_dialog(&serde_json::json!({ "properties": ["openFile", "multiSelections"] })).map(serde_json::Value::from)
}

/// The profile of this run: `ORK_DATA` names a data root (a test copy; its profile is `<data>-profile` beside it),
/// otherwise the day-to-day profile beside the install (`<install>\..\profiles\orkestri-next`, data in its `data`).
/// Every home of the process points inside the profile; `--use-existing-home <folder>` uses that home under its lock.
/// Must run before any thread exists: it changes the environment of this process.
pub fn layout(args: &[String]) -> Result<(Layout, Option<ork_store::Lock>), (i32, String)> {
    let fail = |e: String| (1, e);
    let exe = std::env::current_exe().map_err(|e| fail(e.to_string()))?;
    let install = exe.parent().unwrap().to_path_buf();
    let (profile, data) = match std::env::var("ORK_DATA").ok().filter(|d| !d.is_empty()) {
        Some(d) => {
            let data = std::path::absolute(&d).map_err(|e| fail(e.to_string()))?;
            (PathBuf::from(format!("{}-profile", data.display())), data)
        }
        None => {
            let profile = if cfg!(unix) {
                let base = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(crate::app_bridge::user_profile()).join(".local").join("share"));
                base.join("orkestri").join("profiles").join("orkestri-next")
            } else {
                install.parent().unwrap_or(&install).join("profiles").join("orkestri-next")
            };
            (profile.clone(), profile.join("data"))
        }
    };
    let flag = args.iter().position(|a| a == "--use-existing-home").map(|i| args.get(i + 1).cloned().unwrap_or_default())
        .or_else(|| args.iter().find_map(|a| a.strip_prefix("--use-existing-home=").map(str::to_owned)));
    // Own (BUGS #153): starts without the flag (the installer's "Open Orkestri", the crash guard, a shortcut the
    // installer rewrote) keep the home of the last flagged start; a test copy (ORK_DATA) never does.
    let remembered = profile.join("existing-home.txt");
    let from_file = flag.is_none() && std::env::var_os("ORK_DATA").is_none();
    let existing = match &flag {
        Some(h) => { let _ = std::fs::create_dir_all(&profile).and_then(|_| std::fs::write(&remembered, h)); flag.clone() }
        None if from_file => std::fs::read_to_string(&remembered).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        None => None,
    };
    // The name alone is not enough: each folder of the profile must be a real folder, never a link to another one.
    let parent = profile.parent().unwrap().to_path_buf();
    let name = profile.file_name().unwrap().to_string_lossy().into_owned();
    let mut paths = vec![];
    for part in ["home", "roaming", "local", "temp", "electron"] {
        let owned = ork_store::owned_path(&parent, &[&name, part]).map_err(|e| fail(format!("Refused: {e}")))?;
        std::fs::create_dir_all(&owned).map_err(|e| fail(e.to_string()))?;
        paths.push(owned);
    }
    std::fs::create_dir_all(&data).map_err(|e| fail(e.to_string()))?;
    let mut lock = None;
    let home = match existing {
        None => paths[0].clone(),
        Some(home) => {
            use ork_store::home_lock;
            let repo = install.parent().unwrap_or(&install);
            let taken = home_lock::take(&home, repo, false, &|r| home_lock::old_guard_present(r, &home_lock::read_file), &|r| home_lock::old_app_running(r, &home_lock::orkestri_images), &ork_store::LockAs::me());
            match taken {
                Ok(l) => { lock = Some(l); PathBuf::from(home) }
                // A remembered home that cannot be taken: the profile's own, as before the flag.
                Err(_) if flag.is_none() => paths[0].clone(),
                Err(e) => return Err((2, format!("Refused: {e}. Without the flag Orkestri starts with its own empty home."))),
            }
        }
    };
    // CODEX_HOME must exist: Codex refuses to start ("CODEX_HOME points to ..., but that path does not exist") and never
    // makes it itself, while Claude makes its CLAUDE_CONFIG_DIR. launch.cjs leaves it to chance; an empty home has none.
    std::fs::create_dir_all(home.join(".codex")).map_err(|e| fail(e.to_string()))?;
    windows_folders(&home).map_err(|e| fail(e.to_string()))?;
    let pointer = paths[4].join("storage-location.json");
    let data = ork_desktop::data::storage_root(&pointer, &data).map_err(|e| fail(format!("Orkestri cannot open its data: {e}")))?;
    let cli = install.join("bin").join(ork_os::exe("orkestri"));
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let home_text = text(&home);
    let drive = home_text.get(..2).unwrap_or_default().to_owned();
    let search = without_old_cli(&std::env::var("Path").or_else(|_| std::env::var("PATH")).unwrap_or_default());
    let mut set: Vec<(&str, String)> = vec![
        ("USERPROFILE", home_text.clone()), ("HOME", home_text.clone()), ("HOMEDRIVE", drive.clone()), ("HOMEPATH", home_text[drive.len()..].to_owned()),
        ("APPDATA", text(&paths[1])), ("LOCALAPPDATA", text(&paths[2])), ("TEMP", text(&paths[3])), ("TMP", text(&paths[3])),
        ("CODEX_HOME", text(&home.join(".codex"))), ("CLAUDE_CONFIG_DIR", text(&home.join(".claude"))),
        ("ORKESTRI_DATA_DIR", text(&data)), ("ORKESTRI_PROFILE", text(&profile)),
        // The folder of the `orkestri` command leads the search path, so a terminal finds it by name.
        (if cfg!(windows) { "Path" } else { "PATH" }, format!("{}{}{search}", text(&install.join("bin")), if cfg!(windows) { ";" } else { ":" })),
    ];
    // Own (benchmark 2026-11-20): a home of the person's own is theirs whole: its app data, temp and agent folders stay
    // where they are. A CLAUDE_CONFIG_DIR, even at its default place, moves Claude Code's `.claude.json` (login, MCP
    // servers, trusted folders) inside `.claude`, and a LOCALAPPDATA of the profile hides what the person installed
    // (Playwright's browsers), so the agents of these terminals would not be the person's.
    if lock.is_some() { set.retain(|(name, _)| !["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "CODEX_HOME", "CLAUDE_CONFIG_DIR"].contains(name)); }
    // Own (owner request 2026-11-20, BUGS #100): the profile's terminals use the person's own logins. A test copy
    // (ORK_DATA) never reaches them: only the home ORK_USER_HOME names (a fake one, in tests).
    let person = std::env::var_os("ORK_USER_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("ORK_DATA").is_none().then(|| PathBuf::from(crate::app_bridge::user_profile())));
    if let (None, Some(person)) = (&lock, person.filter(|p| p.is_absolute())) {
        set.extend(share_logins(&home, &person));
        hide_old_skills(&home, &person);
    }
    // SAFETY: called first thing in main, before any thread of this process exists.
    unsafe {
        for (name, _) in std::env::vars_os().filter(|(n, _)| not_inherited(&n.to_string_lossy())).collect::<Vec<_>>() {
            std::env::remove_var(name);
        }
        for (name, value) in &set {
            std::env::set_var(name, value);
        }
    }
    // Own (owner report 2026-12-16, BUGS #573): the programs Orkestri starts without a folder of their own (Handy) took
    // its folder, the install, and held it: an update could not replace it ("the install stayed in use"). They start
    // in the profile now.
    let _ = std::fs::create_dir_all(&profile).and_then(|_| std::env::set_current_dir(&profile));
    // Own (BUGS #353): on Linux what updates is the AppImage file itself.
    let install_dir = if cfg!(unix) { std::env::var_os("APPIMAGE").map(PathBuf::from) } else { (install.file_name().is_some_and(|n| n == "orkestri-next")).then(|| install.clone()) };
    Ok((Layout { profile, home, data, cli, pointer, install: install_dir }, lock))
}

/// The whole start of main.cjs for the window: layout, stores, core and terminals. Exits the process with the
/// launcher's code when something refuses.
pub fn boot() -> (Arc<Wiring>, Receiver<(String, Value)>) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let refuse = |(code, text): (i32, String)| -> ! {
        eprintln!("{text}");
        std::process::exit(code)
    };
    let (layout, lock) = layout(&args).unwrap_or_else(|e| refuse(e));
    // Own (owner report 2026-11-24, BUGS #217): opened again while it runs (hidden in the tray, or behind other
    // windows), the running one shows its window instead of this start leaving without a word.
    if show_running(&layout.data) {
        std::process::exit(0);
    }
    crate::crashlog::start(&layout.profile); // Own (BUGS #220): this start's log, panics and crashes in it
    os::app_id();
    // Own (owner request 2026-11-18): Claude Code of this profile reports its plan limits through the app's status line
    // (statusline.rs); a home of the person's own (--use-existing-home) is left as it is.
    if layout.home.starts_with(&layout.profile) && layout.cli.is_file() {
        if let Err(e) = ork_core::statusline::install(&layout.home, &layout.cli) { eprintln!("Claude usage status line not installed: {e}"); }
        if let Err(e) = ork_core::statusline::install_antigravity(&layout.home, &layout.cli) { eprintln!("Antigravity usage status line not installed: {e}"); }
    }
    let env: ork_core::daemon::Env = std::env::vars().collect();
    let provider = || Some(ork_core::process_provider::create(
        |roots| {
            let roots: Vec<u32> = roots.iter().map(|r| *r as u32).collect();
            let trees = ork_proc::trees(&roots).ok_or_else(|| "Process helper refused the snapshot".to_string())?;
            Ok(json!({ "ok": true, "roots": trees.into_iter().map(|(pid, partial, list)| json!({ "pid": pid, "partial": partial, "processes": list.iter().map(ork_proc::Process::json).collect::<Vec<_>>() })).collect::<Vec<_>>() }))
        },
        |root, root_time, pid, time, exe| {
            let (Ok(root_time), Ok(time)) = (root_time.parse(), time.parse()) else { return Ok(json!({ "ok": false })) };
            Ok(json!({ "ok": true, "stopped": ork_proc::stop(root as u32, root_time, pid as u32, time, exe).is_ok() }))
        },
    ));
    let sup = Supervisor::new(env, provider, |line| eprintln!("{line}")).unwrap_or_else(|e| refuse((1, e.message)));
    let (w, events) = wire(layout, sup, None, true).unwrap_or_else(|e| refuse((1, e)));
    *w.home_lock.lock().unwrap() = lock;
    start(&w);
    (w, events)
}

// ---- the system: dialogs, clipboard, recycle bin, notifications ----

#[cfg(unix)]
#[path = "desktop_os_unix.rs"]
pub(crate) mod os;

#[cfg(windows)]
pub(crate) mod os {
    use serde_json::Value;
    use std::path::Path;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// shell.trashItem: one entry to the recycle bin.
    pub fn trash(path: &Path) -> Result<(), String> {
        use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW};
        let from: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0, 0]).collect();
        let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
        op.wFunc = FO_DELETE;
        op.pFrom = from.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16;
        let code = unsafe { SHFileOperationW(&mut op) };
        if code != 0 || op.fAnyOperationsAborted != 0 { Err(format!("Failed to move item to trash ({code})")) } else { Ok(()) }
    }

    /// Electron's showSaveDialog / showOpenDialog with the same options: the common item dialog of the system, on a
    /// thread of its own (its COM apartment), modal over the app window as Electron's (the window's thread does not wait
    /// for it: store.rs `post`).
    fn dialog(options: &Value, save: bool) -> Result<Vec<String>, String> {
        // For runs driven off screen (tools/shot.sh): the paths to answer, `|` apart, instead of the system's box.
        if let Ok(answer) = std::env::var("ORK_DIALOG_ANSWER") {
            return Ok(answer.split('|').filter(|p| !p.is_empty()).map(str::to_owned).collect());
        }
        let owner = crate::bridge::WINDOW.load(std::sync::atomic::Ordering::Relaxed);
        // Own (owner report 2026-11-23, BUGS #150): this process's USERPROFILE is the profile's home, and the box expands
        // the person's folders (`%USERPROFILE%\Desktop`) with it: "...\profiles\orkestri-next\home\Desktop não está
        // disponível". So the box opens in a run of this exe with the person's own homes (`--dialog`, see `child`).
        let person = crate::app_bridge::user_profile();
        if !person.is_empty() && let Ok(exe) = std::env::current_exe() {
            let homes = crate::desktop_host::person_homes();
            let out = std::process::Command::new(exe).args(["--dialog", if save { "save" } else { "open" }, &options.to_string(), &owner.to_string()])
                .envs(homes).stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
            return serde_json::from_slice(&out.stdout).map_err(|_| format!("dialog failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        let options = options.clone();
        std::thread::spawn(move || unsafe { show(&options, save, owner) }).join().map_err(|_| "dialog failed".to_string())?.map_err(|e| e.message())
    }

    /// `Orkestri.exe --dialog open|save <options> <owner window>`: the box alone, the paths chosen written out as JSON.
    pub fn child(args: &[String]) -> ! {
        let options: Value = args.get(1).and_then(|o| serde_json::from_str(o).ok()).unwrap_or_default();
        let owner = args.get(2).and_then(|o| o.parse().ok()).unwrap_or(0);
        match unsafe { show(&options, args.first().is_some_and(|a| a == "save"), owner) } {
            Ok(paths) => {
                println!("{}", Value::from(paths));
                std::process::exit(0)
            }
            Err(e) => {
                eprintln!("{}", e.message());
                std::process::exit(1)
            }
        }
    }

    unsafe fn show(options: &Value, save: bool, owner: isize) -> windows::core::Result<Vec<String>> {
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
        use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
        use windows::Win32::UI::Shell::*;
        use windows::core::PCWSTR;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let dialog: IFileDialog = if save { CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?.into() } else { CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?.into() };
            let properties: Vec<&str> = options["properties"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let mut flags = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
            if properties.contains(&"openDirectory") { flags |= FOS_PICKFOLDERS; }
            if properties.contains(&"multiSelections") { flags |= FOS_ALLOWMULTISELECT; }
            if save { flags |= FOS_OVERWRITEPROMPT; }
            dialog.SetOptions(flags)?;
            if let Some(title) = options["title"].as_str() {
                dialog.SetTitle(PCWSTR(wide(title).as_ptr()))?;
            }
            // The texts live until Show returns.
            let filters: Vec<(Vec<u16>, Vec<u16>)> = options["filters"].as_array().into_iter().flatten().map(|f| {
                let spec = f["extensions"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|e| if e == "*" { "*.*".to_owned() } else { format!("*.{e}") }).collect::<Vec<_>>().join(";");
                (wide(f["name"].as_str().unwrap_or_default()), wide(&spec))
            }).collect();
            if !filters.is_empty() {
                let specs: Vec<COMDLG_FILTERSPEC> = filters.iter().map(|(n, s)| COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }).collect();
                dialog.SetFileTypes(&specs)?;
            }
            if let Some(start) = options["defaultPath"].as_str().filter(|p| !p.is_empty()) {
                let path = Path::new(start);
                let (folder, name) = if path.is_dir() { (Some(path), None) } else { (path.parent().filter(|p| p.is_dir()), path.file_name()) };
                if let Some(folder) = folder && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide(&folder.to_string_lossy()).as_ptr()), None) {
                    dialog.SetFolder(&item)?;
                }
                if let Some(name) = name {
                    dialog.SetFileName(PCWSTR(wide(&name.to_string_lossy()).as_ptr()))?;
                }
            }
            if dialog.Show((owner != 0).then_some(windows::Win32::Foundation::HWND(owner as _))).is_err() {
                return Ok(vec![]); // closed or cancelled
            }
            let path = |item: IShellItem| -> windows::core::Result<String> {
                let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                Ok(s)
            };
            if save {
                return Ok(vec![path(dialog.GetResult()?)?]);
            }
            let open: IFileOpenDialog = windows::core::Interface::cast(&dialog)?;
            let items = open.GetResults()?;
            (0..items.GetCount()?).map(|i| path(items.GetItemAt(i)?)).collect()
        }
    }

    pub fn save_dialog(options: &Value) -> Result<Option<String>, String> {
        dialog(options, true).map(|paths| paths.into_iter().next())
    }

    pub fn open_dialog(options: &Value) -> Result<Vec<String>, String> {
        dialog(options, false)
    }

    fn opened<T>(work: impl FnOnce() -> T) -> Result<T, String> {
        use windows_sys::Win32::System::DataExchange::{CloseClipboard, OpenClipboard};
        // Another program may hold the clipboard for a moment.
        for _ in 0..10 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                let result = work();
                unsafe { CloseClipboard() };
                return Ok(result);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err("clipboard busy".into())
    }

    /// The files copied in the file manager (CF_HDROP); none when the clipboard holds no files.
    pub fn clipboard_files() -> Vec<String> {
        use windows_sys::Win32::System::DataExchange::GetClipboardData;
        use windows_sys::Win32::UI::Shell::{DragQueryFileW, HDROP};
        const CF_HDROP: u32 = 15;
        opened(|| unsafe {
            let drop = GetClipboardData(CF_HDROP) as HDROP;
            if drop.is_null() {
                return vec![];
            }
            (0..DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0)).map(|i| {
                let mut buf = vec![0u16; DragQueryFileW(drop, i, std::ptr::null_mut(), 0) as usize + 1];
                let n = DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32) as usize;
                String::from_utf16_lossy(&buf[..n])
            }).collect()
        }).unwrap_or_default()
    }

    /// Ctrl and V are both down now (the keyboard, whatever window has it: the caller checks its window is focused).
    pub fn paste_keys_down() -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_V};
        unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 && GetAsyncKeyState(VK_V.0 as i32) < 0 }
    }

    pub fn clipboard_text() -> Result<String, String> {
        use windows_sys::Win32::System::DataExchange::GetClipboardData;
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        const CF_UNICODETEXT: u32 = 13;
        opened(|| unsafe {
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                return String::new();
            }
            let p = GlobalLock(handle) as *const u16;
            if p.is_null() {
                return String::new();
            }
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            GlobalUnlock(handle);
            text
        })
    }

    /// A PNG to the clipboard, under the registered "PNG" format browsers and editors read.
    /// ponytail: no CF_DIB copy; programs that read only bitmaps do not see it.
    pub fn clipboard_png(png: &[u8]) -> Result<(), String> {
        use windows_sys::Win32::System::DataExchange::{EmptyClipboard, RegisterClipboardFormatW, SetClipboardData};
        use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
        let format = unsafe { RegisterClipboardFormatW(wide("PNG").as_ptr()) };
        opened(|| unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, png.len());
            if memory.is_null() {
                return Err("clipboard memory".to_owned());
            }
            std::ptr::copy_nonoverlapping(png.as_ptr(), GlobalLock(memory) as *mut u8, png.len());
            GlobalUnlock(memory);
            EmptyClipboard();
            if SetClipboardData(format, memory).is_null() { Err("clipboard refused the image".to_owned()) } else { Ok(()) }
        })?
    }

    /// Own (owner request 2026-11-25, BUGS #293): a picture to the clipboard as a PNG (browsers, editors) and as a bitmap
    /// (CF_DIB: Paint, Office, chat apps), from its RGBA pixels.
    pub fn clipboard_picture(png: &[u8], width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
        use windows_sys::Win32::System::DataExchange::{EmptyClipboard, RegisterClipboardFormatW, SetClipboardData};
        use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
        // BITMAPINFOHEADER (40 bytes, 32 bits, bottom-up), then the rows from the last, BGRA.
        let mut dib = Vec::with_capacity(40 + rgba.len());
        for v in [40u32, width, height] { dib.extend(v.to_le_bytes()); }
        dib.extend(1u16.to_le_bytes());
        dib.extend(32u16.to_le_bytes());
        for v in [0u32, width * height * 4, 0, 0, 0, 0] { dib.extend(v.to_le_bytes()); }
        for row in rgba.chunks_exact(width as usize * 4).rev() {
            dib.extend(row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
        }
        let format = unsafe { RegisterClipboardFormatW(wide("PNG").as_ptr()) };
        opened(|| unsafe {
            EmptyClipboard();
            for (kind, bytes) in [(8u32, dib.as_slice()), (format, png)] {
                let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
                if memory.is_null() {
                    return Err("clipboard memory".to_owned());
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(memory) as *mut u8, bytes.len());
                GlobalUnlock(memory);
                if SetClipboardData(kind, memory).is_null() {
                    return Err("clipboard refused the image".to_owned());
                }
            }
            Ok(())
        })?
    }

    /// Own (owner request 2026-11-20, BUGS #115): the whole screen (every monitor) as PNG file `path`.
    pub fn screen_png(path: &Path) -> Result<(), String> {
        use windows_sys::Win32::Graphics::Gdi::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};
        let (x, y, w, h) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
        if w <= 0 || h <= 0 {
            return Err("no screen to picture".into());
        }
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        let read = unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(dc, bitmap);
            let copied = BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT) != 0;
            SelectObject(dc, old);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            (info.bmiHeader.biWidth, info.bmiHeader.biHeight, info.bmiHeader.biPlanes, info.bmiHeader.biBitCount) = (w, -h, 1, 32); // top-down
            let rows = GetDIBits(dc, bitmap, 0, h as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), screen);
            copied && rows == h
        };
        if !read {
            return Err("the screen could not be read".into());
        }
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2); // BGRA to RGBA, opaque
            p[3] = 255;
        }
        image::save_buffer(path, &pixels, w as u32, h as u32, image::ColorType::Rgba8).map_err(|e| e.to_string())
    }

    /// main.cjs app.setAppUserModelId: the process runs under Orkestri's id, and that id is named "Orkestri" for the
    /// system (an unpackaged app's toasts show under the DisplayName of HKCU\Software\Classes\AppUserModelId\<id>).
    pub const APP_ID: &str = "br.matheus.orkestri.next";
    pub fn app_id() {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
        use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        let name = wide("Orkestri");
        unsafe {
            SetCurrentProcessExplicitAppUserModelID(wide(APP_ID).as_ptr());
            let key = wide(&format!("Software\\Classes\\AppUserModelId\\{APP_ID}"));
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), wide("DisplayName").as_ptr(), REG_SZ, name.as_ptr() as _, (name.len() * 2) as u32);
        }
    }

    /// A notification of the system: { title, subtitle, body }, as Electron's Notification shows it (the title, then
    /// subtitle and body joined by " · "), under Orkestri's id.
    /// Own (BUGS #300): the preferences `systemNotifications` and `notifyTurn` (main.rs keeps them here each frame).
    pub static SYSTEM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
    pub static TURN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

    pub fn notify(note: &Value) -> Result<(), String> {
        // A run driven off screen (tools/shot.sh) shows no notification of the system: the person at the machine gets none.
        if std::env::var_os("ORK_OFFSCREEN").is_some() || !SYSTEM.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
        use windows::core::HSTRING;
        let body = [&note["subtitle"], &note["body"]].iter().filter_map(|v| v.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        let show = || -> windows::core::Result<()> {
            let doc = XmlDocument::new()?;
            doc.LoadXml(&HSTRING::from("<toast><visual><binding template=\"ToastGeneric\"><text/><text/></binding></visual></toast>"))?;
            let texts = doc.GetElementsByTagName(&HSTRING::from("text"))?;
            for (i, text) in [note["title"].as_str().unwrap_or("Orkestri"), &body].into_iter().enumerate() {
                texts.Item(i as u32)?.AppendChild(&doc.CreateTextNode(&HSTRING::from(text))?)?;
            }
            let toast = ToastNotification::CreateToastNotification(&doc)?;
            // Own (owner checklist 2026-11-26, BUGS #324): a click on a terminal's notification brings Orkestri up on
            // that terminal, its keyboard taken (main.rs reads CLICKED). The toast is kept while it may still be
            // clicked: its handler lives with it.
            if let (Some(ws), Some(terminal)) = (note["workspaceId"].as_str(), note["terminalId"].as_str()) {
                let target = (ws.to_owned(), terminal.to_owned());
                toast.Activated(&windows::Foundation::TypedEventHandler::new(move |_, _| {
                    *CLICKED.lock().unwrap() = Some(target.clone());
                    raise(crate::bridge::WINDOW.load(std::sync::atomic::Ordering::Relaxed));
                    Ok(())
                }))?;
                let mut kept = SHOWN.lock().unwrap();
                kept.push(toast.clone());
                let extra = kept.len().saturating_sub(20);
                kept.drain(..extra);
            }
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
        };
        show().map_err(|e| e.message())
    }

    /// The terminal (workspace id, terminal id) whose notification was clicked, until the window's thread takes it.
    pub static CLICKED: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);
    static SHOWN: std::sync::Mutex<Vec<windows::UI::Notifications::ToastNotification>> = std::sync::Mutex::new(Vec::new());

    /// The window shown in front: restored when minimised, shown when hidden (in the tray).
    pub fn raise(window: isize) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow};
        if window == 0 {
            return;
        }
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_MENU, keybd_event};
        unsafe {
            ShowWindow(window as _, if IsIconic(window as _) != 0 { SW_RESTORE } else { SW_SHOW });
            // Windows lets a process take the front only after input of its own: refused, an Alt pressed and let go
            // here is that input, and it is asked again.
            if SetForegroundWindow(window as _) == 0 {
                keybd_event(VK_MENU as u8, 0, 0, 0);
                keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
                SetForegroundWindow(window as _);
            }
        }
        crate::bridge::repaint();
    }

    /// main.cjs onClose: dialog.showMessageBox(window, system.quitQuestion) as Electron draws it on Windows, a task
    /// dialog owned by the window with the question's buttons and its "don't ask again" box. Answers (end, box checked).
    pub fn confirm(question: &Value, owner: isize) -> (bool, bool) {
        use windows_sys::Win32::UI::Controls::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{IDI_QUESTION, LoadIconW};
        let text = |key: &str| wide(question[key].as_str().unwrap_or_default());
        let (title, message, detail, check) = (text("title"), text("message"), text("detail"), text("checkboxLabel"));
        let labels: Vec<Vec<u16>> = question["buttons"].as_array().into_iter().flatten().map(|b| wide(b.as_str().unwrap_or_default())).collect();
        let buttons: Vec<TASKDIALOG_BUTTON> = labels.iter().enumerate().map(|(i, l)| TASKDIALOG_BUTTON { nButtonID: 100 + i as i32, pszButtonText: l.as_ptr() }).collect();
        let id = |key: &str| 100 + question[key].as_i64().unwrap_or(0) as i32;
        let mut config = TASKDIALOGCONFIG { cbSize: size_of::<TASKDIALOGCONFIG>() as u32, hwndParent: owner as _, ..Default::default() };
        config.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_USE_HICON_MAIN | TDF_POSITION_RELATIVE_TO_WINDOW;
        config.pszWindowTitle = title.as_ptr();
        config.Anonymous1.hMainIcon = unsafe { LoadIconW(std::ptr::null_mut(), IDI_QUESTION) };
        config.pszMainInstruction = message.as_ptr();
        config.pszContent = detail.as_ptr();
        config.cButtons = buttons.len() as u32;
        config.pButtons = buttons.as_ptr();
        config.nDefaultButton = id("defaultId");
        config.pszVerificationText = check.as_ptr();
        let (mut pressed, mut checked) = (0, 0);
        let shown = unsafe { TaskDialogIndirect(&config, &mut pressed, std::ptr::null_mut(), &mut checked) } == 0;
        (shown && pressed >= 100 && pressed != id("cancelId"), checked != 0)
    }

    /// The tray icon: the app window it shows again, the menu's texts, what "Encerrar" does; the hidden window of the
    /// icon once it exists.
    struct Tray {
        window: isize,
        open: Vec<u16>,
        quit: Vec<u16>,
        on_quit: Box<dyn Fn() + Send + Sync>,
    }
    static TRAY: std::sync::OnceLock<Tray> = std::sync::OnceLock::new();
    static TRAY_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
    const TRAY_MESSAGE: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 1;

    /// main.cjs hideToTray: the window hides; the tray icon, made the first time it is needed, shows it again (a click,
    /// "Abrir o Orkestri") or ends the app ("Encerrar"). Nothing ends while it is hidden.
    pub fn hide_to_tray(window: isize, texts: &Value, on_quit: impl Fn() + Send + Sync + 'static) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        let tray = Tray { window, open: wide(texts["open"].as_str().unwrap_or_default()), quit: wide(texts["quit"].as_str().unwrap_or_default()), on_quit: Box::new(on_quit) };
        if TRAY.set(tray).is_ok() {
            std::thread::Builder::new().name("orkestri-tray".into()).spawn(tray_thread).ok();
        }
        unsafe { ShowWindow(window as _, SW_HIDE) };
    }

    fn icon_data(hwnd: isize) -> windows_sys::Win32::UI::Shell::NOTIFYICONDATAW {
        let mut data: windows_sys::Win32::UI::Shell::NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = size_of_val(&data) as u32;
        data.hWnd = hwnd as _;
        data.uID = 1;
        data
    }

    fn tray_thread() {
        use windows_sys::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, Shell_NotifyIconW};
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let class = wide("OrkestriTray");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(tray_proc);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            TRAY_WINDOW.store(hwnd as isize, std::sync::atomic::Ordering::SeqCst);
            let mut data = icon_data(hwnd as isize);
            data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            data.uCallbackMessage = TRAY_MESSAGE;
            // main.cjs ICON: orkestri-taskbar.png, at the size of a small icon.
            let png = include_bytes!("../assets/orkestri-taskbar.png");
            let size = GetSystemMetrics(SM_CXSMICON);
            data.hIcon = CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x0003_0000, size, size, LR_DEFAULTCOLOR);
            for (slot, c) in data.szTip.iter_mut().zip("Orkestri".encode_utf16()) {
                *slot = c;
            }
            if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
                eprintln!("tray icon not added");
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    pub fn show_window(window: isize) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOW, SetForegroundWindow, ShowWindow};
        unsafe {
            ShowWindow(window as _, SW_SHOW);
            SetForegroundWindow(window as _);
        }
    }

    unsafe extern "system" fn tray_proc(hwnd: windows_sys::Win32::Foundation::HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let Some(tray) = TRAY.get().filter(|_| msg == TRAY_MESSAGE) else { return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) } };
        match lparam as u32 {
            WM_LBUTTONUP => show_window(tray.window),
            WM_RBUTTONUP => unsafe {
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, 1, tray.open.as_ptr());
                AppendMenuW(menu, MF_STRING, 2, tray.quit.as_ptr());
                let mut at = POINT { x: 0, y: 0 };
                GetCursorPos(&mut at);
                // The menu goes away on a press elsewhere only while its window is in front.
                SetForegroundWindow(hwnd);
                let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, 0, hwnd, std::ptr::null());
                PostMessageW(hwnd, WM_NULL, 0, 0);
                DestroyMenu(menu);
                match chosen {
                    1 => show_window(tray.window),
                    2 => (tray.on_quit)(),
                    _ => {}
                }
            },
            _ => {}
        }
        0
    }

    /// shutdown: tray?.destroy().
    pub fn remove_tray() {
        let hwnd = TRAY_WINDOW.swap(0, std::sync::atomic::Ordering::SeqCst);
        if hwnd != 0 {
            unsafe { windows_sys::Win32::UI::Shell::Shell_NotifyIconW(windows_sys::Win32::UI::Shell::NIM_DELETE, &icon_data(hwnd)) };
        }
    }
}

pub use os::{confirm, hide_to_tray, show_window};

/// The files copied in the file manager when they were pasted as `text`: Linux's hand over their paths as text too.
pub fn copied_files(text: &str) -> Vec<String> {
    if cfg!(unix) && (text.starts_with('/') || text.starts_with("file://")) { os::clipboard_files() } else { vec![] }
}

/// Own (BUGS #640): the files of the file manager let go over `area`, taken out of the input. The system holds the pointer
/// while it drags them, so egui does not know where it is.
pub fn dropped_in(ctx: &eframe::egui::Context, area: eframe::egui::Rect) -> Vec<String> {
    let files: Vec<String> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_string_lossy().into_owned()).filter(|p| !p.is_empty()).collect());
    if files.is_empty() || !dropped_at(ctx).is_none_or(|p| area.contains(p)) { return vec![]; }
    ctx.input_mut(|i| i.raw.dropped_files.clear());
    files
}
#[cfg(test)]
mod dropped {
    #[derive(Debug)]
    struct File(std::path::PathBuf);
    impl eframe::egui::DroppedFile for File {
        fn path(&self) -> &std::path::Path { &self.0 }
        fn bytes(&self) -> Result<Vec<u8>, String> { Err("not read".into()) }
    }
    /// BUGS #640: files let go on the window are of the card under them, once.
    #[test]
    fn files_go_to_the_card_they_are_let_go_on() {
        use eframe::egui::{self, Event, Pos2, RawInput, Rect, Vec2};
        let ctx = egui::Context::default();
        let card = |x: f32| Rect::from_min_size(Pos2::new(x, 0.0), Vec2::splat(100.0));
        let input = RawInput { events: vec![Event::PointerMoved(Pos2::new(150.0, 50.0))], dropped_files: vec![std::sync::Arc::new(File("C:/a.png".into()))], ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            assert!(super::dropped_in(ui.ctx(), card(0.0)).is_empty(), "not under the pointer");
            assert_eq!(super::dropped_in(ui.ctx(), card(100.0)), ["C:/a.png"]);
            assert!(super::dropped_in(ui.ctx(), card(100.0)).is_empty(), "taken once");
        });
        out.textures_delta.clear();
    }
}
/// Where they were let go.
pub fn dropped_at(ctx: &eframe::egui::Context) -> Option<eframe::egui::Pos2> { crate::focus::hook::pointer(ctx.pixels_per_point()).or_else(|| ctx.pointer_latest_pos()) }

#[cfg(test)]
mod tests {
    use super::*;
    use ork_pty::{Pty, Sink, Spawn};

    // Own (owner report 2026-11-24): the quit finds each agent's conversation in the agent's own files.
    #[test]
    fn an_agents_conversation_is_read_from_its_own_files() {
        let home = std::env::temp_dir().join(format!("ork-agent-session-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let sessions = home.join(".claude").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(sessions.join("10.json"), r#"{"pid":10,"sessionId":"e45b4c0b-29d6-4f88-a7dd-2e5ee08ee4cc"}"#).unwrap();
        std::fs::write(sessions.join("11.json"), r#"{"pid":11,"sessionId":"aaaaaaaa-0000-0000-0000-000000000011"}"#).unwrap();
        std::fs::write(sessions.join("12.json"), r#"{"pid":12,"sessionId":"bbbbbbbb-0000-0000-0000-000000000012"}"#).unwrap();
        let project = home.join(".claude").join("projects").join("C--work");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("e45b4c0b-29d6-4f88-a7dd-2e5ee08ee4cc.jsonl"), "{}").unwrap();
        assert_eq!(agent_session(&home, "claude", &[3, 10], || None).as_deref(), Some("claude --resume e45b4c0b-29d6-4f88-a7dd-2e5ee08ee4cc"));
        assert_eq!(agent_session(&home, "claude", &[3], || None), None, "no process of its own: not another terminal's");
        assert_eq!(agent_session(&home, "claude", &[12], || None), None, "a session with nothing said is not resumed");
        assert_eq!([&[12][..], &[3, 10], &[3]].map(|pids| claude_unused(&home, pids)), [true, false, false], "nothing said; a conversation; no Claude there");
        let locks = home.join(".codex").join("thread-writer-locks");
        std::fs::create_dir_all(&locks).unwrap();
        std::fs::write(locks.join("01a20eec-6621-7ca2-b6fa-e555c5b2fff0.lock"), "").unwrap();
        let held = std::fs::File::open(locks.join("01a20eec-6621-7ca2-b6fa-e555c5b2fff0.lock")).unwrap();
        std::fs::write(locks.join("01a20eec-0000-0000-0000-000000000000.lock"), "").unwrap();
        let day = home.join(".codex").join("sessions").join("2026").join("11").join("24");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(day.join("rollout-2026-11-24T15-58-23-01a20eec-6621-7ca2-b6fa-e555c5b2fff0.jsonl"), "{}").unwrap();
        assert_eq!(agent_session(&home, "codex", &[std::process::id()], || None).as_deref(), Some("codex resume 01a20eec-6621-7ca2-b6fa-e555c5b2fff0"));
        assert_eq!(agent_session(&home, "codex", &[1], || None), None);
        drop(held);
        let cache = home.join(".gemini").join("antigravity-cli").join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("last_conversations.json"), r#"{"C:/Work/App":"a1b2c3d4-e5f6-7890-abcd-ef1234567890"}"#).unwrap();
        assert_eq!(agent_session(&home, "agy", &[], || Some(r"c:\work\app\".into())).as_deref(), Some("agy --conversation a1b2c3d4-e5f6-7890-abcd-ef1234567890"));
        let _ = std::fs::remove_dir_all(&home);
    }

    // BUGS #131: a page step nobody answers (the page hangs) ends at its limit with the error that says it may have run;
    // an answer is passed on as it is.
    #[test]
    fn a_page_step_left_unanswered_ends_with_not_responding() {
        let (tx, rx) = channel::<Result<Value, String>>();
        let started = std::time::Instant::now();
        assert_eq!(step_answer(None, &rx, Duration::from_millis(300)), Err(crate::portal_ops::NOT_RESPONDING.into()));
        assert!(started.elapsed() < Duration::from_secs(2));
        tx.send(Ok(json!(7))).unwrap();
        assert_eq!(step_answer(None, &rx, Duration::from_millis(300)), Ok(json!(7)));
    }

    // BUGS #102: a new profile's home has Windows' own folders before any program starts (a GPU program's first start
    // hung for minutes without AppData\Local); a home that has them keeps what is in them.
    #[test]
    fn a_home_has_the_folders_windows_gives_a_profile() {
        let home = std::env::temp_dir().join(format!("ork-home-{}", ork_ext::new_id()));
        windows_folders(&home).unwrap();
        std::fs::write(home.join("AppData\\Local\\kept.txt"), "x").unwrap();
        windows_folders(&home).unwrap();
        assert!(["Local", "LocalLow", "Roaming"].iter().all(|d| home.join("AppData").join(d).is_dir()));
        assert!(home.join("AppData\\Local\\kept.txt").is_file());
        let _ = std::fs::remove_dir_all(home);
    }

    struct Quiet(Mutex<Option<Sink>>);
    impl Pty for Quiet {
        fn write(&self, _: &str) {}
        fn resize(&self, _: u16, _: u16) {}
        fn kill(&self) {
            if let Some(sink) = self.0.lock().unwrap().take() {
                sink.exit(Some(0));
            }
        }
    }

    // The hazard of this wiring: node.create starts a terminal and node.deleteMany stops one from inside a handler of the
    // desktop's worker, while starting reads the stores on that same worker. Neither may wait for the other.
    #[test]
    fn a_terminal_started_and_killed_from_inside_a_desktop_handler_does_not_deadlock() {
        let root = std::env::temp_dir().join(format!("ork-wiring-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("home")).unwrap();
        let layout = Layout { profile: root.clone(), home: root.join("home"), data: root.join("data"), cli: root.join("bin").join("orkestri.exe"), pointer: root.join("pointer.json"), install: None };
        let sup = Supervisor::stand_in(|_, _| Ok(json!({})), |_| {});
        let spawned = Arc::new(Mutex::new(0));
        let count = spawned.clone();
        let spawn: SpawnFn = Box::new(move |_: &Spawn, sink: Sink| {
            *count.lock().unwrap() += 1;
            Ok((4242, Arc::new(Quiet(Mutex::new(Some(sink)))) as Arc<dyn Pty>))
        });
        let (w, _events) = wire(layout, sup, Some(spawn), false).unwrap();
        let (done, finished) = channel();
        let world = w.clone();
        let folder = root.to_string_lossy().into_owned();
        std::thread::spawn(move || {
            let created = world.call("workspace.create", vec![json!({ "name": "w", "icon": "x", "color": "c", "workingDirectory": folder, "locationType": "local", "localTmux": false })], None).unwrap();
            let id = created["id"].as_str().unwrap().to_owned();
            let terminal = "aaaaaaaa-0000-4000-8000-000000000001";
            let node = json!({ "id": terminal, "frame": { "x": 40, "y": 40, "width": 640, "height": 420 }, "zIndex": 1, "isLocked": false, "isRedacted": false, "groupId": null,
                "createdAt": "2026-11-16T12:00:00.000Z", "lastModifiedAt": "2026-11-16T12:00:00.000Z",
                "content": { "kind": "terminal", "terminal": { "id": terminal, "name": "Shell", "agentType": "genericShell", "command": "", "shellPath": "cmd.exe", "workingDirectory": folder,
                    "fontSize": 13, "status": "idle", "isUnloaded": false, "scrollbackFile": format!("{terminal}.scrollback"), "scrollbackLineCount": 0, "color": "blue", "isManager": false } } });
            let shown = world.call("node.create", vec![json!(id), node], Some(created["generation"].as_str().unwrap().to_owned())).unwrap();
            let manager = world.service().unwrap().manager().clone();
            for _ in 0..200 {
                if manager.is_running(terminal) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            let started = manager.is_running(terminal);
            world.call("node.deleteMany", vec![json!(id), json!([terminal])], Some(shown["generation"].as_str().unwrap().to_owned())).unwrap();
            done.send((started, manager.is_running(terminal))).unwrap();
        });
        let (started, still) = finished.recv_timeout(Duration::from_secs(20)).expect("a desktop handler waited for itself");
        assert!(started, "node.create started the terminal");
        assert!(!still, "node.deleteMany stopped it");
        assert_eq!(*spawned.lock().unwrap(), 1);
        w.shutdown();
        let _ = std::fs::remove_dir_all(&root);
    }

    // Bug 30: a terminal must never find the command of an installed copy of the old product, nor inherit its variables.
    #[test]
    fn the_search_path_of_terminals_drops_every_folder_of_the_old_products_command() {
        let old = ork_store::old_name();
        let cli = std::env::temp_dir().join(format!("ork-old-cli-{}", std::process::id()));
        std::fs::create_dir_all(&cli).unwrap();
        std::fs::write(cli.join(format!("{old}.cmd")), "").unwrap();
        let search = format!(r"C:\Windows;{};C:\Users\x\AppData\Local\Programs\{}\resources\cli;C:\src\{old}-pessoal\bin", cli.display(), old.to_uppercase());
        assert_eq!(super::without_old_cli(&search), format!(r"C:\Windows;C:\src\{old}-pessoal\bin"));
        std::fs::remove_dir_all(cli).unwrap();
        assert!(super::not_inherited(&format!("{}_PIPE", old.to_uppercase())) && super::not_inherited("orkestri_pipe") && !super::not_inherited("PATH"));
        // A Claude Code session that started the app keeps its marker to itself; a person's own Claude settings pass.
        assert!(super::not_inherited("CLAUDE_CODE_CHILD_SESSION") && super::not_inherited("CLAUDECODE") && !super::not_inherited("CLAUDE_CODE_MAX_OUTPUT_TOKENS"));
    }

    // BUGS #100: the profile's terminals were asked to sign in to Claude Code and Codex: their CLAUDE_CONFIG_DIR and
    // CODEX_HOME are the profile's, which holds no login. Fake logins in a fake home of the person.
    #[test]
    fn the_terminals_use_the_persons_own_logins_without_a_copy_in_the_profile() {
        let root = std::env::temp_dir().join(format!("ork-logins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (home, person) = (root.join("profile").join("home"), root.join("person"));
        for dir in [home.join(".codex"), person.join(".claude"), person.join(".codex")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        assert!(super::share_logins(&home, &person).is_empty(), "a person with no login: nothing shared");
        std::fs::write(home.join(".codex").join("auth.json"), "profile's own").unwrap();
        std::fs::write(person.join(".claude").join(".credentials.json"), "fake claude").unwrap();
        std::fs::write(person.join(".codex").join("auth.json"), "fake codex").unwrap();
        for _ in 0..2 {
            let env = super::share_logins(&home, &person);
            assert_eq!(env, vec![("CLAUDE_SECURESTORAGE_CONFIG_DIR", person.join(".claude").to_string_lossy().into_owned())]);
            let ours = home.join(".codex").join("auth.json");
            assert!(std::fs::symlink_metadata(&ours).unwrap().file_type().is_symlink(), "a link, not a copy");
            assert_eq!(std::fs::read_to_string(&ours).unwrap(), "fake codex");
        }
        assert!(!home.join(".claude").join(".credentials.json").exists());
        assert_eq!(std::fs::read_dir(home.join(".codex")).unwrap().count(), 1, "no stray file beside it");
        assert!(super::share_logins(&person, &person).is_empty(), "the person's own home is left as it is");
        assert_eq!(std::fs::read_to_string(person.join(".codex").join("auth.json")).unwrap(), "fake codex");
        let _ = std::fs::remove_dir_all(&root);
    }

    // BUGS #146: Codex reads the skills of the person's real home, the old product's among them; the profile's config
    // turns them off in a block of its own, rewritten at each start, and leaves the rest of the file alone.
    #[test]
    fn the_old_products_skills_are_off_for_codex_in_a_block_of_the_profiles_config() {
        let root = std::env::temp_dir().join(format!("ork-skills-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (home, person) = (root.join("profile").join("home"), root.join("person"));
        let old = ork_store::old_name();
        let skills = person.join(".agents").join("skills");
        for name in [old.clone(), format!("{old}-chat"), "caveman".to_owned()] {
            std::fs::create_dir_all(skills.join(&name)).unwrap();
            std::fs::write(skills.join(&name).join("SKILL.md"), "x").unwrap();
        }
        std::fs::create_dir_all(skills.join(format!("{old}-empty"))).unwrap();
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        let file = home.join(".codex").join("config.toml");
        std::fs::write(&file, "[tui]\nscreen_reader_detection_done = true\n").unwrap();
        let mut text = String::new();
        for _ in 0..2 {
            super::hide_old_skills(&home, &person);
            let now = std::fs::read_to_string(&file).unwrap();
            assert!(text.is_empty() || now == text, "the same file at the next start");
            text = now;
        }
        assert!(text.starts_with("[tui]\nscreen_reader_detection_done = true\n\n# orkestri: begin"), "the person's lines first, untouched: {text}");
        assert_eq!(text.matches("[[skills.config]]").count(), 2, "the old product's two skills, not caveman nor the empty folder");
        assert!(text.contains(&format!("path = '{}'", skills.join(&old).join("SKILL.md").display())) && text.contains("enabled = false") && !text.contains("caveman"));
        // Gone from the person's folder: the block goes, the rest stays.
        std::fs::remove_dir_all(skills.join(&old)).unwrap();
        std::fs::remove_dir_all(skills.join(format!("{old}-chat"))).unwrap();
        super::hide_old_skills(&home, &person);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "[tui]\nscreen_reader_detection_done = true\n");
        // No config of the profile's and nothing to hide: none is made; the person's own home is left as it is.
        std::fs::remove_file(&file).unwrap();
        super::hide_old_skills(&home, &person);
        assert!(!file.exists());
        super::hide_old_skills(&person, &person);
        let _ = std::fs::remove_dir_all(&root);
    }
}
