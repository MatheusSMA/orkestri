//! Port of orkestri/desktop: the bridge contract and its call envelope, every bridge method that does not
//! belong to the terminals or the core, and the handler table main.cjs builds, as one `Desktop`.
//! What needs the terminals, the core or the system UI comes in through `Options` as closures.
#![recursion_limit = "256"]
use ork_os::NoWindow;
use ork_store::{StoreError, Workspaces};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub mod contract;
mod ipc;
pub mod bands;
pub mod note_stacks;
pub mod card_groups;
pub mod sidebar_folders;
pub mod drawings;
pub mod attachments;
pub mod files;
pub mod partituras;
pub mod routines;
pub mod floors;
pub mod floor_isolation;
pub mod chat;
pub mod transcript;
pub mod data;
pub mod roles;
pub mod ides;
pub mod portal;
pub mod system;
pub mod updates;
pub mod workspace_menu;

pub type R<T> = Result<T, StoreError>;
type Fetch = std::sync::Arc<dyn Fn(&str) -> Result<Box<dyn std::io::Read + Send>, updates::FetchError> + Send + Sync>;

/// What the desktop needs from the rest of the app. Every closure has a default: the ones that reach the
/// terminals, the core or a dialog answer `not-wired:<what>` until the app fills them.
pub struct Options {
    /// `new Date().toISOString()`, `Date.now()` and `randomUUID`; replaceable so tests are deterministic.
    pub now: Box<dyn Fn() -> String + Send>,
    pub clock: Box<dyn Fn() -> i64 + Send>,
    pub new_id: Box<dyn FnMut() -> String + Send>,
    /// The terminal service: answers terminal.write, getScrollback, kill, processList, processStop, sessionState,
    /// resize and start exactly as desktop/pty/terminal-service.cjs does. `terminal.kill` is also how the desktop
    /// stops a terminal itself (floors, roles, deletions, unload) and `terminal.start` how it starts one.
    pub terminal: Box<dyn FnMut(&str, &[Value]) -> Result<Value, String> + Send>,
    pub is_running: Box<dyn FnMut(&str) -> bool + Send>,
    /// Whether a terminal takes a pasted block of several lines (bracketed paste).
    pub bracketed: Box<dyn FnMut(&str) -> bool + Send>,
    /// facade.deliver: types a prompt into a terminal as the composer does; an Err when it could not.
    pub deliver: Box<dyn FnMut(&str, &str) -> Result<(), String> + Send>,
    /// The methods the core answers (core-host/facade.cjs and local-agents.cjs): savedPrompts.*, prompter.serialize,
    /// agentUsage.*, accounts.providers, gitHosts.*, skills.sync, profiles.*.
    pub core: Box<dyn FnMut(&str, &[Value]) -> Result<Value, String> + Send>,
    /// facade.sync() after a change of workspaces, nodes or connections; facade.syncSettings() after preferences.set.
    pub core_sync: Box<dyn FnMut() + Send>,
    pub core_settings: Box<dyn FnMut() + Send>,
    /// service.startStored(): the stored terminals of the floor shown start (after floor.create, floor.switch, an import).
    pub start_stored: Box<dyn FnMut() + Send>,
    /// activity.of(terminalId).state: 'working', 'idle' or 'unknown'; with whether a chat message to that terminal still
    /// waits for its answer (`chat_awaits`, state of this desktop).
    pub activity_of: Box<dyn FnMut(&str, bool) -> String + Send>,
    /// "Mostrar na Pasta", Abrir Arquivo, an address in the browser of the system.
    pub reveal: Box<dyn FnMut(&Path) -> Result<(), String> + Send>,
    pub open_path: Box<dyn FnMut(&Path) -> Result<(), String> + Send>,
    pub open_url: Box<dyn FnMut(&str) -> Result<(), String> + Send>,
    /// shell.trashItem: one entry to the recycle bin of the system.
    pub trash: Box<dyn FnMut(&Path) -> Result<(), String> + Send>,
    /// A program started detached, with an argument list and no shell: (file, args, extra environment).
    pub spawn: Box<dyn FnMut(&Path, &[String], &[(String, String)]) -> Result<(), String> + Send>,
    /// The environment the IDEs are searched in (PATH, PATHEXT, LOCALAPPDATA, ProgramFiles).
    pub env: Box<dyn Fn() -> Vec<(String, String)> + Send>,
    /// Electron's showSaveDialog / showOpenDialog with the same options object: the chosen path or None; the chosen paths or none.
    pub save_dialog: Box<dyn FnMut(&Value) -> Result<Option<String>, String> + Send>,
    pub open_dialog: Box<dyn FnMut(&Value) -> Result<Vec<String>, String> + Send>,
    pub clipboard_text: Box<dyn FnMut() -> Result<String, String> + Send>,
    /// A PNG to the clipboard of the system.
    pub clipboard_image: Box<dyn FnMut(&[u8]) -> Result<(), String> + Send>,
    /// The picture of a portal page: (web contents id, area in page pixels or None for the visible page) -> (PNG laid on
    /// white, width, height). Refuses with `not-a-portal-page` unless the id is a webview hosted by the app window.
    pub capture: Box<dyn FnMut(u64, Option<&Value>) -> Result<(Vec<u8>, f64, f64), String> + Send>,
    /// Clears the storage of one portal partition (session.fromPartition(name).clearStorageData()).
    pub portal_storage: Box<dyn FnMut(&str) -> Result<(), String> + Send>,
    /// A notification of the system for a routine: { title, subtitle, body }.
    pub notify: Box<dyn FnMut(&Value) -> Result<(), String> + Send>,
    /// Keeps the display awake (true) or lets it sleep (false).
    pub keep_awake: Box<dyn FnMut(bool) + Send>,
    /// Ends the app so the staged release is applied by the next start.
    pub quit: Box<dyn FnMut() -> Result<(), String> + Send>,
    /// The install an update replaces (an `orkestri-next` folder) and the version running. None: no updates.* method.
    pub install_dir: Option<PathBuf>,
    pub version: String,
    /// One GET of the update feed: the body, or why not. Default: curl.exe of the system.
    pub fetch: Fetch,
    /// Where a storage move records the data root of the next start (storage-location.json of the profile).
    pub pointer_file: Option<PathBuf>,
    /// The routine timer and the 15 s sleep check of the worker thread. Off in tests, which move time themselves.
    pub timers: bool,
}

pub fn not_wired<T>(what: &str) -> Result<T, String> {
    Err(format!("not-wired:{what}"))
}

impl Default for Options {
    fn default() -> Self {
        Options {
            now: Box::new(ork_store::iso_now),
            clock: Box::new(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64),
            new_id: Box::new(|| uuid::Uuid::new_v4().to_string()),
            terminal: Box::new(|_, _| not_wired("terminal")),
            is_running: Box::new(|_| false),
            bracketed: Box::new(|_| false),
            deliver: Box::new(|_, _| not_wired("deliver")),
            core: Box::new(|_, _| not_wired("core")),
            core_sync: Box::new(|| {}),
            core_settings: Box::new(|| {}),
            start_stored: Box::new(|| {}),
            activity_of: Box::new(|_, _| "unknown".into()),
            reveal: Box::new(|p| reveal(p)),
            open_path: Box::new(|p| ork_os::open(&p.display().to_string()).map_err(|e| e.to_string())),
            open_url: Box::new(|u| ork_os::open(u).map_err(|e| e.to_string())),
            trash: Box::new(|_| not_wired("trash")),
            spawn: Box::new(|file, args, env| run(std::process::Command::new(file).no_window().args(args).envs(env.iter().map(|(k, v)| (k, v))))),
            env: Box::new(|| std::env::vars().collect()),
            save_dialog: Box::new(|_| not_wired("dialog")),
            open_dialog: Box::new(|_| not_wired("dialog")),
            clipboard_text: Box::new(|| not_wired("clipboard")),
            clipboard_image: Box::new(|_| not_wired("clipboard")),
            capture: Box::new(|_, _| not_wired("portal")),
            portal_storage: Box::new(|_| not_wired("portal")),
            notify: Box::new(|_| not_wired("notify")),
            keep_awake: Box::new(system::keep_awake),
            quit: Box::new(|| not_wired("quit")),
            install_dir: None,
            version: "0.0.0".into(),
            fetch: std::sync::Arc::new(updates::curl),
            pointer_file: None,
            timers: true,
        }
    }
}

/// A file shown in the system's file manager: selected in Explorer on Windows, its folder opened on Linux.
fn reveal(p: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    return run(std::os::windows::process::CommandExt::raw_arg(&mut std::process::Command::new("explorer.exe"), format!("/select,\"{}\"", p.display())));
    #[cfg(unix)]
    return ork_os::open(&p.parent().unwrap_or(p).display().to_string()).map_err(|e| e.to_string());
}

fn run(command: &mut std::process::Command) -> Result<(), String> {
    command.detached().spawn().map(drop).map_err(|e| e.to_string()) // no window, detached
}

/// What the closures need between calls: ids and times.
pub struct Tools {
    pub now: Box<dyn Fn() -> String + Send>,
    pub clock: Box<dyn Fn() -> i64 + Send>,
    pub new_id: Box<dyn FnMut() -> String + Send>,
}
impl Tools {
    pub fn id(&mut self) -> String {
        (self.new_id)()
    }
}

/// Everything of one open data root. Lives on the worker thread of `Desktop`; tests use it directly.
pub struct Inner {
    pub root: ork_store::Root,
    pub ws: Workspaces,
    pub t: Tools,
    pub o: Options,
    events: Sender<(String, Value)>,
    chosen: std::collections::HashMap<String, Vec<PathBuf>>, // files.cjs: folders chosen in the folder dialog this run
    chats: std::collections::HashMap<String, chat::State>,
    captures: std::collections::HashMap<String, (String, Vec<u8>)>,
    firing: std::collections::HashSet<String>,
    awake: bool,
    pub updates: Option<updates::Engine>,
    /// The git of isolated floors (floor-isolation.cjs); `iso.git` is replaceable for tests.
    pub iso: floor_isolation::Isolation,
    jobs: Option<Sender<Job>>,
    stop: bool,
}

type Job = Box<dyn FnOnce(&mut Inner) + Send>;

impl Inner {
    /// main.cjs: the data root a storage move recorded, else the one given; one instance per root.
    pub fn open(data_root: &Path, mut o: Options, events: Sender<(String, Value)>) -> Result<Inner, String> {
        let root_path = match &o.pointer_file {
            Some(pointer) => data::storage_root(pointer, data_root).map_err(|e| e.to_string())?,
            None => data_root.to_path_buf(),
        };
        let root = ork_store::open_root(&root_path.to_string_lossy(), ork_store::preference_defaults::preference_defaults()).map_err(|e| e.to_string())?;
        let mut ws = Workspaces::open(&root).map_err(|e| e.to_string())?;
        if let Err(e) = ws.start_modes() {
            eprintln!("the terminals keep their modes: {e}");
        }
        let updates = match &o.install_dir {
            Some(dir) => match updates::Engine::new(dir, &o.version) {
                Ok(engine) => Some(engine),
                Err(e) => {
                    eprintln!("updates unavailable: {e}");
                    None
                }
            },
            None => None,
        };
        let t = Tools {
            now: std::mem::replace(&mut o.now, Box::new(String::new)),
            clock: std::mem::replace(&mut o.clock, Box::new(|| 0)),
            new_id: std::mem::replace(&mut o.new_id, Box::new(String::new)),
        };
        Ok(Inner { iso: floor_isolation::Isolation::new(&root.root), root, ws, t, o, events, chosen: Default::default(), chats: Default::default(), captures: Default::default(), firing: Default::default(), awake: false, updates, jobs: None, stop: false })
    }

    /// Only events the contract names reach the page.
    pub fn emit(&self, name: &str, payload: Value) {
        if contract::EVENTS.contains(&name) {
            let _ = self.events.send((name.into(), payload));
        }
    }

    /// One call of the page, as main.cjs onCall answers it: the contract first, then the generation of a change.
    pub fn call(&mut self, method: &str, args: Vec<Value>, generation: Option<String>) -> Result<Value, String> {
        self.invoke(method, args, generation).map_err(|e| {
            // An fs error reads as Node writes it, its code first ("EEXIST: ..."), so the page can tell it.
            let text = e.to_string();
            let node = e.name == "Error" && e.code.len() > 1 && e.code.starts_with('E') && e.code.bytes().all(|b| b.is_ascii_uppercase()) && !text.starts_with(&e.code);
            if node { format!("{}: {text}", e.code) } else { text }
        })
    }

    /// The same call with the error as the JS throws it (its `code` kept).
    pub fn invoke(&mut self, method: &str, args: Vec<Value>, generation: Option<String>) -> R<Value> {
        let m = contract::validate(method, &args)?;
        let g = if m.mutates {
            match generation {
                Some(g) if g.encode_utf16().count() <= 400 => g,
                _ => return Err(bridge("generation-required", method)),
            }
        } else {
            String::new()
        };
        self.dispatch(method, &args, &g)
    }

    fn told(&mut self, method: &str, args: &[Value], result: &Value) {
        (self.o.core_sync)();
        if let Some(id) = result.get("id").and_then(Value::as_str) {
            self.emit("workspace.onChanged", json!({ "workspaceId": id, "generation": result["generation"] }));
        } else if method == "workspace.delete" {
            self.emit("workspace.onChanged", json!({ "workspaceId": args[0], "generation": null }));
        }
    }

    // ---- routines and the sleep guard, ticked by the worker ----

    pub fn agents_working(&mut self) -> bool {
        let Ok(list) = self.ws.list() else { return false };
        list.iter().filter(|item| item["readOnly"] != true).any(|item| {
            item["workspace"]["nodes"].as_array().into_iter().flatten().any(|node| {
                let t = &node["content"]["terminal"]["_0"];
                t.is_object() && t["command"].as_str().is_some_and(|c| !c.trim().is_empty()) && t["id"].as_str().is_some_and(|id| (self.o.is_running)(id))
            })
        })
    }

    /// The folder a terminal starts in when it is not its own working folder (main.cjs cwdOf): the floor it stands on,
    /// then its role; None otherwise. For the terminal service.
    pub fn cwd_of(&mut self, workspace_id: &str, terminal: &Value) -> Option<PathBuf> {
        self.directory_for(workspace_id, terminal).or_else(|| self.role_cwd_of(workspace_id, terminal))
    }

    /// system.cjs createSleepGuard().apply().
    pub fn sleep_apply(&mut self) -> bool {
        let mode = self.root.preferences_get().ok().and_then(|p| p.get("sleepPrevention").cloned()).unwrap_or(Value::Null);
        let wanted = mode == "whileAppIsOpen" || (mode == "whileAgentsWork" && self.agents_working());
        if wanted != self.awake {
            (self.o.keep_awake)(wanted);
            self.awake = wanted;
        }
        self.awake
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if self.awake {
            (self.o.keep_awake)(false);
        }
        if let Err(e) = self.ws.mark_clean_shutdown()
            && self.root.root.exists() {
                eprintln!("Clean shutdown not recorded: {e}");
            }
        self.root.release();
    }
}

pub(crate) fn bridge(code: &str, detail: &str) -> StoreError {
    refuse("Orkestri bridge", code, detail)
}

/// An error of a JS module: `<prefix>: <code> (<detail>)` with its `code`.
pub(crate) fn refuse(prefix: &str, code: &str, detail: impl AsRef<str>) -> StoreError {
    let d = detail.as_ref();
    let message = if d.is_empty() { format!("{prefix}: {code}") } else { format!("{prefix}: {code} ({d})") };
    StoreError::new("Error", code, Some(message))
}

/// `new StoreError(code, detail)` of the JS.
pub(crate) fn store(code: &str, detail: impl AsRef<str>) -> StoreError {
    StoreError::store(code, Some(detail.as_ref().to_string()))
}

/// An error a closure of the app answered, with its text as the message.
pub(crate) fn foreign(message: String) -> StoreError {
    let code = match message.split_once(": ") {
        Some((_, rest)) => rest.split(' ').next(),
        None => message.split([':', ' ']).next(),
    }.filter(|c| !c.is_empty()).unwrap_or("failed").to_string();
    StoreError::new("Error", &code, Some(message))
}

// ---- JS helpers ----

/// A JS number as JSON: whole numbers are written as integers, as JSON.stringify does.
pub(crate) fn num(f: f64) -> Value {
    if f.fract() == 0.0 && f.abs() < 9.007_199_254_740_992e15 { Value::from(f as i64) } else { Value::from(f) }
}
pub(crate) fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
pub(crate) fn st(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
/// `Math.round`.
pub(crate) fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}
pub(crate) fn utf16(s: &str) -> usize {
    s.encode_utf16().count()
}
/// The kind of a stored card: the first key of its content.
pub(crate) fn kind_of(node: &Value) -> &str {
    node["content"].as_object().and_then(|m| m.keys().next()).map_or("", String::as_str)
}
/// JS truthiness of a JSON value (absent is Null).
pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
/// `draft[key] ??= []`, answered as the list.
pub(crate) fn list<'a>(v: &'a mut Value, key: &str) -> &'a mut Vec<Value> {
    if !v[key].is_array() {
        v[key] = json!([]);
    }
    v[key].as_array_mut().unwrap()
}
pub(crate) fn nodes(draft: &Value) -> &[Value] {
    draft["nodes"].as_array().map_or(&[], Vec::as_slice)
}
pub(crate) fn node_at(draft: &Value, id: &str) -> Option<usize> {
    nodes(draft).iter().position(|n| n["id"] == id)
}
pub(crate) fn top_z(items: &[Value]) -> f64 {
    items.iter().map(|n| n["zIndex"].as_f64().unwrap_or(0.0)).fold(0.0, f64::max)
}
pub(crate) fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}
/// `path.extname` of a file name.
pub(crate) fn extname(name: &str) -> &str {
    let base = name.rsplit(['\\', '/']).next().unwrap_or(name);
    match base.rfind('.') {
        Some(i) if i > 0 => &base[i..],
        _ => "",
    }
}
/// `path.basename(name, extension)`.
pub(crate) fn basename<'a>(name: &'a str, extension: &str) -> &'a str {
    let base = name.rsplit(['\\', '/']).next().unwrap_or(name);
    if !extension.is_empty() && base != extension { base.strip_suffix(extension).unwrap_or(base) } else { base }
}
/// `name.replace(/-\d+$/, '')` and `/ #\d+$/`.
pub(crate) fn strip_number<'a>(name: &'a str, sep: &str) -> &'a str {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && name[..name.len() - digits].ends_with(sep) { &name[..name.len() - digits - sep.len()] } else { name }
}
/// `String.prototype.localeCompare` for names. ponytail: case-insensitive code-point order, then case; ICU collation would also weigh accents and punctuation.
pub(crate) fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| b.cmp(a))
}
/// `Date.parse` of the forms this app writes: an ISO date and time (UTC when it names no offset, as stored),
/// or a date alone (UTC midnight).
pub(crate) fn date_parse(s: &str) -> Option<i64> {
    use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone};
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d.timestamp_millis());
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
        if let Ok(d) = NaiveDateTime::parse_from_str(s, format) {
            return chrono::Local.from_local_datetime(&d).earliest().map(|d| d.timestamp_millis());
        }
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis())
}
pub(crate) fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}
/// `path.resolve` of an absolute path, without touching the disk.
pub(crate) fn resolve(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).components().collect()
}
/// `path.isAbsolute` on win32.
pub(crate) fn absolute(s: &str) -> bool {
    let b = s.as_bytes();
    b.first().is_some_and(|c| *c == b'\\' || *c == b'/') || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
}
/// `path.relative(base, target)` reduced to "is it base or inside it": the parts below, case-insensitive.
pub(crate) fn below(base: &Path, target: &Path) -> Option<Vec<String>> {
    let low = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
    let (b, t) = (low(base), low(target));
    (t.len() >= b.len() && t[..b.len()] == b[..]).then(|| target.components().skip(b.len()).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect())
}
pub(crate) fn is_dir(p: impl AsRef<Path>) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_dir())
}
pub(crate) fn is_file(p: impl AsRef<Path>) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file())
}
pub(crate) fn exists(p: impl AsRef<Path>) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}
/// `fs.writeFileSync(draft); fs.renameSync(draft, target)` of the JS modules that keep a JSON file of their own.
pub(crate) fn save_json(target: &Path, value: &Value, id: &str) -> R<()> {
    std::fs::create_dir_all(target.parent().unwrap())?;
    let draft = PathBuf::from(format!("{}.{id}.tmp", target.display()));
    std::fs::write(&draft, format!("{}\n", ork_store::pretty(value)))?;
    std::fs::rename(&draft, target)?;
    Ok(())
}

// ---- the desktop of the app ----

/// The desktop of one run: the stores and every handler on a worker thread of their own.
#[derive(Clone)]
pub struct Desktop {
    jobs: Sender<Job>,
    alive: std::sync::Arc<()>,
}

impl Desktop {
    pub fn open(data_root: &Path, options: Options, events: Sender<(String, Value)>) -> Result<Desktop, String> {
        let (jobs, rx) = std::sync::mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let data_root = data_root.to_path_buf();
        let worker_jobs = jobs.clone();
        std::thread::Builder::new().name("orkestri-desktop".into()).spawn(move || {
            let mut inner = match Inner::open(&data_root, options, events) {
                Ok(inner) => inner,
                Err(e) => return drop(ready_tx.send(Err(e))),
            };
            inner.jobs = Some(worker_jobs);
            let _ = ready_tx.send(Ok(()));
            worker(inner, rx);
        }).map_err(|e| e.to_string())?;
        ready_rx.recv().map_err(|e| e.to_string())??;
        Ok(Desktop { jobs, alive: std::sync::Arc::new(()) })
    }

    /// Runs `f` on the worker with the stores, and answers what it answered. A panic is carried to the caller.
    pub fn with<T: Send + 'static>(&self, f: impl FnOnce(&mut Inner) -> T + Send + 'static) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        let job: Job = Box::new(move |inner| {
            let _ = tx.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(inner))));
        });
        self.jobs.send(job).expect("the desktop thread ended");
        match rx.recv().expect("the desktop thread ended") {
            Ok(v) => v,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }

    /// One bridge call. The error is the text the page sees (`reply.error`).
    pub fn call(&self, method: &str, args: Vec<Value>, generation: Option<String>) -> Result<Value, String> {
        let method = method.to_string();
        self.with(move |inner| inner.call(&method, args, generation))
    }
}

/// Own (owner request 2026-11-19): the preference `modules.routines` (crates/app modules.rs); off, no routine timer.
fn routines_on(inner: &Inner) -> bool {
    inner.root.preferences_get().map_or(true, |p| p.get("modules").and_then(|m| m.get("routines")) != Some(&Value::Bool(false)))
}

fn worker(mut inner: Inner, rx: Receiver<Job>) {
    let timers = inner.o.timers;
    let mut routines = timers && routines_on(&inner);
    if routines {
        inner.routines_start();
    }
    if timers {
        inner.sleep_apply();
    }
    // As routines.cjs start(): the first look a moment after the start, then every second; the sleep guard every 15 s.
    // The routine timer runs while the module is on: it is looked at on each tick and, while off, with the sleep guard.
    let (mut routine_at, mut sleep_at) = (Instant::now() + Duration::from_secs(2), Instant::now() + Duration::from_secs(15));
    loop {
        let next = if routines { routine_at.min(sleep_at) } else { sleep_at };
        let wait = if timers { next.saturating_duration_since(Instant::now()) } else { Duration::from_secs(3600) };
        match rx.recv_timeout(wait) {
            Ok(job) => job(&mut inner),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) if timers => {
                if routines && Instant::now() >= routine_at {
                    routines = routines_on(&inner);
                    if routines && let Err(e) = inner.routines_tick() {
                        eprintln!("routine tick failed: {e}");
                    }
                    routine_at = Instant::now() + Duration::from_secs(1);
                }
                if Instant::now() >= sleep_at {
                    inner.sleep_apply();
                    if !routines && routines_on(&inner) {
                        routines = true;
                        inner.routines_start();
                        routine_at = Instant::now();
                    }
                    sleep_at = Instant::now() + Duration::from_secs(15);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if inner.stop {
            break;
        }
    }
}

// The worker keeps a sender of its own (an update download posts back through it), so the end of the last
// Desktop is said in so many words.
impl Drop for Desktop {
    fn drop(&mut self) {
        if std::sync::Arc::strong_count(&self.alive) == 1 {
            let _ = self.jobs.send(Box::new(|inner| inner.stop = true));
        }
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;
    pub struct Tmp(pub PathBuf);
    impl Tmp {
        pub fn new(prefix: &str) -> Tmp {
            let dir = std::env::temp_dir().join(format!("{prefix}{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Tmp(std::fs::canonicalize(&dir).map(|p| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap())
        }
        pub fn path(&self) -> &Path {
            &self.0
        }
        pub fn join(&self, p: impl AsRef<Path>) -> PathBuf {
            self.0.join(p.as_ref().to_string_lossy().replace('/', "\\"))
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    pub fn junction(target: &Path, link: &Path) {
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).stdout(std::process::Stdio::null()).status().unwrap().success();
        assert!(ok, "mklink /J {}", link.display());
    }
    pub fn read(p: impl AsRef<Path>) -> String {
        std::fs::read_to_string(p).unwrap()
    }
    pub fn json_of(p: impl AsRef<Path>) -> Value {
        serde_json::from_str(&read(p)).unwrap()
    }
    pub fn names(dir: impl AsRef<Path>) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
    pub fn write(p: impl AsRef<Path>, text: impl AsRef<[u8]>) {
        std::fs::create_dir_all(p.as_ref().parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    /// Deterministic options: ids `<prefix>-0000-4000-8000-<n>`, a fixed time, no timers.
    pub fn options(at: &'static str) -> Options {
        let mut n = 0;
        Options { now: Box::new(move || at.into()), new_id: Box::new(move || { n += 1; format!("aaaaaaaa-0000-4000-8000-{n:012}") }), timers: false, ..Options::default() }
    }
    /// A desktop on <tmp>/data, and the events it sent.
    pub fn open(tmp: &Tmp, o: Options) -> (Inner, Receiver<(String, Value)>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (Inner::open(&tmp.join("data"), o, tx).unwrap(), rx)
    }
    pub fn create_workspace(i: &mut Inner, folder: &str) -> String {
        i.ws.create(&json!({ "name": "w", "icon": "x", "color": "c", "workingDirectory": folder, "locationType": "local" })).unwrap()["workspace"]["id"].as_str().unwrap().into()
    }
    pub fn generation(i: &mut Inner, id: &str) -> String {
        i.ws.get(id).unwrap()["generation"].as_str().unwrap().into()
    }
    /// A call with the generation of now for a change.
    pub fn call(i: &mut Inner, method: &str, args: Value) -> R<Value> {
        let a = args.as_array().unwrap().clone();
        let g = contract::method(method).filter(|m| m.mutates).map(|_| generation(i, a[0].as_str().unwrap()));
        i.invoke(method, a, g)
    }
    pub fn ok(i: &mut Inner, method: &str, args: Value) -> Value {
        call(i, method, args).unwrap_or_else(|e| panic!("{method}: {e}"))
    }
    /// The code of a refusal: what the page sees, reduced to its code.
    pub fn code_of(message: &str) -> String {
        let after = message.split_once(": ").map_or(message, |(_, rest)| rest);
        after.split([' ']).next().unwrap().to_string()
    }
    pub trait Coded {
        fn coded(&self) -> String;
    }
    impl Coded for StoreError {
        fn coded(&self) -> String {
            self.code.clone()
        }
    }
    impl Coded for String {
        fn coded(&self) -> String {
            code_of(self)
        }
    }
    pub fn refused<E: Coded>(r: Result<Value, E>) -> String {
        match r {
            Ok(v) => panic!("refused, but answered {v}"),
            Err(e) => e.coded(),
        }
    }
    /// Sets fields of the stored file directly, as a test fixture.
    pub fn seed(i: &mut Inner, id: &str, change: impl FnOnce(&mut Value)) {
        let g = generation(i, id);
        i.ws.mutate_raw(id, &g, |d| { change(d); Ok(()) }).unwrap();
    }
    pub fn file(i: &Inner, id: &str) -> Value {
        json_of(i.root.root.join("workspaces").join(id).join("workspace.json"))["payload"].clone()
    }
}
