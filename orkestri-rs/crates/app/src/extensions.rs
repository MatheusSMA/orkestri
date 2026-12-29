// Own (owner request 2026-11-19, ROADMAP item 3): extensions (docs/store.md). The store, Loja (the sidebar's row, BUGS
// #62, or Ctrl+Shift+X; a panel of the sidebar since BUGS #70): Orkestri Essentials (the switches of modules.rs), what
// is installed under `<profile>\extensions\` (enable, disable, uninstall, install a zip) and what an index offers (a
// path or an address of an `index.json`). An installed extension acts through what exists: a theme is one of the theme
// center's ("Usar tema" sets `appTheme`, the one choice: `use_theme`), terminal presets go into `agentPresets` (ids
// `ext:<id>:`), prompts are saved as prompts (and deleted again when it is disabled), and an app is a local program
// shown in a portal card (`crate::cards::portal`, whose page is `crate::webview`) once it answers on its port; an app
// that is a program's own window (`ork_ext::is_window`, VSCodium) is shown in an app-window card
// (`crate::cards::app_window`, whose window is `crate::native_window`), its program first fetched as its manifest pins
// it (`ork_ext::fetch`). The files, the manifest rules, the package checks and the program's job object are `ork_ext`.
use crate::App;
use crate::cards::tools::pick;
use crate::settings::controls::{self, Flow, Out};
use crate::draw;
use crate::texts::Texts;
use eframe::egui::{self, Align2, Color32, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

// The app's version (orkestri-rs/version.json), not this crate's: `minAppVersion` must refuse a package the build lacks.
use crate::settings::about::version;

#[derive(Default)]
pub struct Extensions {
    /// The sidebar shows the store instead of the workspaces (own, BUGS #70).
    pub open: bool,
    /// Own (orkestri-releases#1, "colocar uma loja de temas e uma de extensões"): the store shows the themes, not the rest.
    themes: bool,
    available: bool,
    loaded: bool,
    list: Vec<(String, Result<Value, String>)>,
    state: Value,
    source: String,
    index: Option<Result<Value, String>>,
    /// Own (owner request 2026-11-19, BUGS #70): the index being read and the package being fetched and checked (its
    /// id; empty for a file), each on a thread while the store shows a spinner; the search and the entry shown whole.
    loading: Option<Receiver<Result<Value, String>>>,
    installing: Option<(String, Receiver<Result<(ork_ext::Staged, bool), String>>)>,
    filter: String,
    expanded: Option<String>,
    /// The apps whose program runs, by `<extension>/<app>`.
    running: HashMap<String, ork_ext::Running>,
    /// Apps starting: key, the workspace to show them in, where (the canvas menu's point), and the answer of the thread
    /// that waits for the port.
    starting: Vec<(String, String, Option<(f64, f64)>, Receiver<Result<ork_ext::Running, String>>)>,
    asking: Option<(ork_ext::Staged, bool)>,
    /// Own (owner request 2026-11-30, BUGS #419): the index entries "Atualizar todas" still has to install, one at a
    /// time, and the extension whose Desinstalar waits for the person's yes.
    queue: Vec<Value>,
    /// Own (BUGS #648): the index is being read, or `queue` installed, by the check of each start: nothing is asked and
    /// no failure is told; what cannot go in by itself stays in the store as before.
    quiet: bool,
    removing: Option<String>,
    message: Option<(bool, String)>,
    /// Own (item 59): the apps that are a program's window, by card (BUGS #67: one program per card).
    pub(crate) windows: HashMap<String, AppWindow>,
    /// Own (BUGS #65): apps being prepared (download, setup) since their extension was installed or enabled, by
    /// `<extension>/<app>`; a failure stays to be shown.
    preparing: HashMap<String, Prep>,
    /// Own (owner request 2026-11-19, BUGS #83): the portal cards of web apps (`content.portal.app`): card -> app, and
    /// the workspace and floor it was last seen on. A web app runs while a card of it exists (`follow_web`).
    web_cards: HashMap<String, (String, String, Value)>,
    /// Own (owner request 2026-11-19, BUGS #88): the extensions whose update waits for Orkestri to start again (their
    /// old folder was held, `ork_ext::commit`).
    pending: Vec<String>,
    /// Own (owner request 2026-11-20, BUGS #102): the services (`"service": true`) started this session: one that
    /// failed or was stopped (Parar) stays off until its Abrir or an item card's Ligar.
    tried: Vec<String>,
}

/// One app's (or card's) preparation (`ork_ext::prepare`) on a thread: what it prepares, how far it is (a card
/// waiting for it shares it), what the store says once all of its extension is ready (own, BUGS #88: "Instalada: <id>"
/// only then), and why it failed.
pub struct Prep {
    spec: Value,
    progress: Arc<ork_ext::Progress>,
    done_text: Option<String>,
    answer: Option<Receiver<Result<(), String>>>,
    failed: Option<String>,
}

/// A window app (VSCodium) of one card: its program fetched and started on a thread, then running with its window.
pub struct AppWindow {
    /// The app (`<extension>/<app>`), the card it shows in, and the workspace and floor that card was last painted on.
    pub app: String,
    pub node: String,
    seen: Option<(String, Value)>,
    /// Own (BUGS #88): the preparation of its app it waits for before it starts (its progress shows in the card), or
    /// one already done.
    pub progress: Arc<ork_ext::Progress>,
    answer: Option<Receiver<Result<(ork_ext::Running, crate::native_window::Host), String>>>,
    pub running: Option<(ork_ext::Running, crate::native_window::Host)>,
    pub failed: Option<String>,
}

impl AppWindow {
    pub fn starting(&self) -> bool {
        self.answer.is_some()
    }
    pub fn alive(&self) -> bool {
        self.running.as_ref().is_some_and(|(r, _)| r.alive())
    }
}

impl Drop for AppWindow {
    fn drop(&mut self) {
        crate::app_bridge::forget(&self.node);
    }
}

fn root() -> PathBuf {
    PathBuf::from(std::env::var_os("ORKESTRI_PROFILE").unwrap_or_default()).join("extensions")
}

/// Where the programs window apps download live: `<profile>\apps\<app>\<version>`.
fn apps_root() -> PathBuf {
    PathBuf::from(std::env::var_os("ORKESTRI_PROFILE").unwrap_or_default()).join("apps")
}

fn data_of(id: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("ORKESTRI_PROFILE").unwrap_or_default()).join("extensions-data").join(id)
}

impl Extensions {
    fn enabled(&self, id: &str) -> bool {
        !self.state["disabled"].as_array().is_some_and(|d| d.iter().any(|x| x == id))
    }
    fn manifest(&self, id: &str) -> Option<&Value> {
        self.list.iter().find(|(name, _)| name == id).and_then(|(_, m)| m.as_ref().ok())
    }
    fn reload(&mut self) {
        let root = root();
        self.list = ork_ext::installed(&root, version());
        self.pending = ork_ext::pending(&root);
        self.state = ork_ext::state(&root);
        if !self.loaded {
            // The public registry unless another index was loaded (a local one, for tests).
            self.source = self.state["index"].as_str().unwrap_or(ork_ext::REGISTRY_INDEX).to_owned();
        }
        self.loaded = true;
    }
    fn save(&mut self) {
        if let Err(e) = ork_ext::save_state(&root(), &self.state) {
            self.message = Some((true, e));
        }
    }
    fn stop(&mut self, id: &str) {
        self.running.retain(|key, _| !key.starts_with(&format!("{id}/")));
        self.windows.retain(|_, w| !w.app.starts_with(&format!("{id}/")));
        self.preparing.retain(|key, _| !key.starts_with(&format!("{id}/")));
        // Own (BUGS #87): its web cards are seen afresh, so an update or a new enable starts it again for them.
        self.web_cards.retain(|_, (key, ..)| !key.starts_with(&format!("{id}/")));
        // Own (BUGS #102): and its service.
        self.tried.retain(|key| !key.starts_with(&format!("{id}/")));
        // Own (owner verdict 2026-11-26): the SSH card's controller, so its program file is free to go.
        crate::cards::ssh::stop(&root().join(id));
    }
    /// The program of card `node`, when it was opened.
    pub fn window(&self, node: &str) -> Option<&AppWindow> {
        self.windows.get(node)
    }
    /// The windows of the running window apps by card (native_window.rs places them each frame).
    pub fn hosts(&self) -> impl Iterator<Item = (&String, &crate::native_window::Host)> {
        self.windows.iter().filter_map(|(k, w)| w.running.as_ref().map(|(_, h)| (k, h)))
    }
}

/// Own (owner request 2026-11-19, BUGS #71): the theme in use is one choice, the preference `appTheme` the theme center
/// keeps and applies (`light`, `dark`, `<extension>/<theme>`, `own:<id>`); `None` gives the app back to Aparência.
pub(crate) fn use_theme(app: &mut App, key: Option<&str>) {
    let _ = app.store.set_preferences(json!({ "appTheme": key }));
}

/// The app `key` (`<extension>/<app>`) of an installed and enabled extension.
pub(crate) fn enabled_spec(app: &App, key: &str) -> Option<Value> {
    key.split_once('/').filter(|(ext, _)| app.extensions.enabled(ext)).and_then(|_| app_spec(app, key))
}

/// Starts the program of window app `key` for card `node` (the card's own button, or Abrir), in that card's own folder
/// with the address of its bridge (BUGS #66/#67: one program per card, app_bridge.rs), its window caught. Running or
/// starting there: nothing. Own (owner request 2026-11-19, BUGS #88): a card never downloads: it waits for its app's
/// preparation if one is going (its progress in the card), then only checks it is done (`ork_ext::prepared`); not
/// done, the card offers Preparar (`prepare_card`).
pub(crate) fn start_window(app: &mut App, key: &str, node: &str) {
    if app.extensions.windows.get(node).is_some_and(|w| w.starting() || w.alive()) {
        return;
    }
    let Some(mut spec) = enabled_spec(app, key) else { return };
    // The one that failed goes first: dropped later, it would take the new bridge address with it.
    app.extensions.windows.remove(node);
    let ext = key.split_once('/').map_or("", |(e, _)| e).to_owned();
    let (dir, data, apps, card) = (root().join(&ext), data_of(&ext), apps_root(), node.to_owned());
    // Own (owner request 2026-11-19, BUGS #72): `${folder}` in its arguments is the card's folder (BUGS #93): its
    // workspace's working folder unless its sub-bar chose another.
    let folder = card_folder(app, node);
    fill_folder(&mut spec, &folder);
    // Own (BUGS #393): `${file}`, the file an agent opened the card on (`orkestri app "App" file`); none: the argument goes.
    let file = app.store.state.workspaces.iter().flat_map(|w| w["nodes"].as_array().into_iter().flatten()).find(|n| n["id"] == node)
        .and_then(|n| n["content"]["appWindow"]["file"].as_str()).unwrap_or_default().to_owned();
    if let Some(args) = spec["args"].as_array_mut() {
        args.retain(|a| a != "${file}" || !file.is_empty());
        for a in args.iter_mut().filter(|a| a.as_str().is_some_and(|s| s.contains("${file}"))) {
            *a = json!(a.as_str().unwrap_or_default().replace("${file}", &file));
        }
    }
    let vars = [("${extensionPath}", dir.clone()), ("${dataPath}", data.clone()), ("${instancePath}", data.join("instances").join(node))];
    let mut vars: Vec<(String, String)> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned())).collect();
    vars.extend([("${instance}".to_owned(), node.to_owned()), ("${folder}".to_owned(), folder.clone())]);
    crate::app_bridge::plain(node, &spec, &dir, vars);
    let progress = preparation(app, key);
    let bridge = crate::app_bridge::address(node);
    // Own (owner request 2026-11-20, BUGS #97): a terminal's program and the shell in it get what a native terminal's
    // shell gets (pty service `launch`): the core's pipe, the card as the terminal, its workspace, the `orkestri`
    // command (whose folder leads Orkestri's own PATH, which they inherit), so `orkestri` inside it is that card.
    let mut env = vec![];
    if spec["kind"] == "terminal" {
        let workspace = app.store.state.workspaces.iter().find(|w| w["nodes"].as_array().is_some_and(|n| n.iter().any(|n| n["id"] == node))).and_then(|w| w["id"].as_str()).unwrap_or_default();
        env.extend(crate::bridge::core_env());
        env.extend([("ORKESTRI_TERMINAL_ID".to_owned(), node.to_owned()), ("ORKESTRI_WORKSPACE_ID".to_owned(), workspace.to_owned()), ("ORKESTRI_FOLDER".to_owned(), folder.clone())]);
    }
    // Own (owner report 2026-12-02, BUGS #490): a Craft app's own Open/Import box expanded `%USERPROFILE%\Desktop` with the
    // profile's home ("...\profiles\orkestri-next\home\Desktop não está disponível"): it gets the person's home (as
    // the app's own box, BUGS #150); its AppData and temp stay the profile's.
    if spec["env"]["CRAFT_SUITE_DIR"].is_string() {
        env.extend(crate::desktop_host::person_homes().into_iter().filter(|(k, _)| matches!(*k, "USERPROFILE" | "HOME" | "HOMEDRIVE" | "HOMEPATH")).map(|(k, v)| (k.to_owned(), v)));
    }
    let (tell, answer) = std::sync::mpsc::channel();
    let waited = progress.clone();
    std::thread::spawn(move || {
        let started = (|| {
            while !waited.done.load(Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let program = ork_ext::prepared(&dir, &data, &apps, &spec)?;
            env.push(("ORKESTRI_BRIDGE".into(), bridge?));
            let running = ork_ext::start(&dir, &data, &spec, &Value::Null, program.as_deref(), Some(&card), &env)?;
            // At once: the hook must be there before the program makes its window.
            let host = crate::native_window::Host::new(running.pid(), &card);
            // Own (BUGS #393): its control port and token, for its controller (a Craft app's `--control`).
            let known = if running.port > 0 { vec![("${port}", running.port.to_string()), ("${token}", running.token.clone())] } else { vec![] };
            crate::app_bridge::started(&card, &program.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), running.pid(), &known);
            Ok((running, host))
        })();
        let _ = tell.send(started);
    });
    let w = AppWindow { app: key.to_owned(), node: node.to_owned(), seen: None, progress, answer: Some(answer), running: None, failed: None };
    app.extensions.windows.insert(node.to_owned(), w);
}

/// `${folder}` of app `spec` (its `args`, and since BUGS #101 its `env` and `cwd`: Warp takes its first folder from a
/// variable) made `folder`.
fn fill_folder(spec: &mut Value, folder: &str) {
    for k in ["args", "env", "cwd"] {
        let texts: Vec<&mut Value> = match spec.get_mut(k) {
            Some(Value::Array(a)) => a.iter_mut().collect(),
            Some(Value::Object(o)) => o.values_mut().collect(),
            other => other.into_iter().collect(),
        };
        for text in texts {
            *text = json!(text.as_str().unwrap_or_default().replace("${folder}", folder));
        }
    }
}

/// Own (BUGS #88): the progress of app `key`'s preparation going on, or one already ended (nothing to wait for).
fn preparation(app: &App, key: &str) -> Arc<ork_ext::Progress> {
    let going = app.extensions.preparing.get(key).filter(|p| p.answer.is_some());
    going.map_or_else(|| Arc::new(ork_ext::Progress { done: true.into(), ..Default::default() }), |p| p.progress.clone())
}

/// Own (owner request 2026-11-19, BUGS #65): an extension just installed or enabled prepares the programs of its apps
/// at once (download with its progress in the store, then their setup), not at the first card.
/// Own (owner decision 2026-11-19, BUGS #86): and what the built-in cards it unlocks run on (`contributes.cards`:
/// Jupyter's Python with ipykernel): the notebook cells get its folder when it ends (`notebook::prepared`).
/// Own (owner request 2026-11-19, BUGS #88): also each time Orkestri starts (at once when it is done; an install it
/// was closed in the middle of goes on) and with the store's or a card's Tentar de novo / Preparar (`retry`), each one
/// resuming where it stopped; apps side by side.
fn prepare_apps(app: &mut App, id: &str) {
    let Some(m) = app.extensions.manifest(id).cloned() else { return };
    let apps = m["contributes"]["apps"].as_array().into_iter().flatten().filter(|a| !ork_ext::downloads(a).is_empty() || a["setup"].is_array());
    let cards = m["contributes"]["cards"].as_array().into_iter().flatten().filter(|c| ork_ext::for_this_os(c)).filter(|c| c["kind"] == "notebookCell"
        || c["kind"] == "ssh" // Own (owner verdict 2026-11-26): the SSH card's controller, in its package
        || c["kind"] == "dictation" // Own (BUGS #359): Handy, downloaded into Orkestri's own folder
        || c["kind"] == "portalEngine"); // Own (BUGS #537): Servo's program, in its package
    // Own (owner report 2026-12-16, BUGS #564): a card by where it is listed, not by a `kind`: an app has one too (Warp's
    // "terminal"), and Warp, prepared after Jupyter, took the cells' Python ("O Jupyter não está pronto").
    for (spec, card) in apps.map(|a| (a, false)).chain(cards.map(|c| (c, true))) {
        let key = format!("{id}/{}", spec["id"].as_str().unwrap_or_default());
        if app.extensions.preparing.get(&key).is_some_and(|p| p.answer.is_some()) {
            continue;
        }
        let ssh = spec["kind"] == "ssh";
        let dictation = spec["kind"] == "dictation";
        let servo = spec["kind"] == "portalEngine";
        let (dir, data, apps, spec) = (root().join(id), data_of(id), apps_root(), spec.clone());
        if card && !ssh && !dictation && !servo {
            crate::notebook::preparing(data.clone());
        }
        // Own (BUGS #94): the kernels are spoken to through the extension's own controller (its `kernel.py`).
        let controller = (dir.clone(), spec.clone());
        let progress = Arc::new(ork_ext::Progress::default());
        let (tell, answer) = std::sync::mpsc::channel();
        let (p, prepared) = (progress.clone(), spec.clone());
        std::thread::spawn(move || {
            // Own (BUGS #90): a card's `path` is a folder of the package that holds it all (nothing to prepare).
            let done = packaged(&dir, &spec, card).unwrap_or_else(|| ork_ext::prepare(&dir, &data, &apps, &spec, &p));
            if dictation {
                crate::voice::handy_prepared(done.clone().ok().flatten(), controller);
            } else if servo {
                crate::servo_view::prepared(done.clone().ok().flatten(), controller);
            } else if ssh {
                crate::cards::ssh::prepared(done.clone().and_then(|p| p.ok_or_else(|| "it has no folder".to_owned())), controller);
            } else if card {
                crate::notebook::prepared(done.clone().and_then(|p| p.ok_or_else(|| "it has no download".to_owned())), controller);
            }
            p.done.store(true, Relaxed);
            drop(tell.send(done.map(drop)))
        });
        app.extensions.preparing.insert(key, Prep { spec: prepared, progress, done_text: None, answer: Some(answer), failed: None });
    }
}

/// Own (BUGS #88): the store's Tentar de novo: extension `id`'s preparation again, from where it failed.
fn retry(app: &mut App, id: &str) {
    app.extensions.preparing.retain(|k, p| !(k.starts_with(&format!("{id}/")) && p.failed.is_some()));
    app.extensions.message = None;
    prepare_apps(app, id);
}

/// Own (BUGS #88): a card's Preparar: its extension's preparation (the store's, its progress in the card too), then
/// the card's program.
pub(crate) fn prepare_card(app: &mut App, key: &str, node: &str) {
    retry(app, key.split_once('/').map_or("", |(e, _)| e));
    app.extensions.windows.remove(node);
    start_window(app, key, node);
}

/// Own (owner request 2026-11-19, BUGS #88): the one line of an app's preparation, for the store and a card waiting
/// for it: each file of its download ("Baixando Zed (1 / 2)… 12 / 63 MB", with the fraction for a bar), then each
/// setup step ("Preparando Zed: passo 1 de 2…").
pub(crate) fn progress_line(texts: Texts, name: &str, spec: &Value, p: &ork_ext::Progress) -> (String, Option<f32>) {
    let (got, total, step) = (p.got.load(Relaxed), ork_ext::download_size(spec), p.step.load(Relaxed));
    let files = ork_ext::downloads(spec).len();
    if step == 0 && got < total {
        let mb = |b: u64| format!("{:.0}", b as f64 / 1048576.0);
        let what = if files > 1 { format!("{name} ({} / {files})", p.file.load(Relaxed).max(1)) } else { name.to_owned() };
        return (texts.call("apps.downloading", &[&what, &mb(got), &mb(total)]), Some(got as f32 / total as f32));
    }
    let steps = spec["setup"].as_array().map_or(0, Vec::len);
    match step {
        0 => (texts.call("apps.preparing", &[name]), None),
        _ => (texts.call("apps.step", &[name, &step.to_string(), &steps.to_string()]), None),
    }
}

/// Own (BUGS #88): one preparation's line on its entry: its progress, or why it failed (and that it did).
fn prep_line(texts: Texts, name: &str, p: &Prep) -> (String, bool) {
    match &p.failed {
        Some(e) => (texts.call("apps.prepareFailed", &[name, e]), true),
        None => (progress_line(texts, name, &p.spec, &p.progress).0, false),
    }
}

/// Own (BUGS #88): what the entry of extension `id` (named `fallback`) says of its preparation, in both tabs: each
/// app's progress (a spinner beside it) or why it failed, and an update waiting for a restart; then whether one failed
/// and whether one is going.
fn prep_status(app: &App, id: &str, fallback: &str) -> (Vec<(String, Color32, bool)>, bool, bool) {
    let t = app.theme;
    let (mut lines, mut failed, mut going) = (vec![], false, false);
    for (_, p) in app.extensions.preparing.iter().filter(|(k, _)| k.starts_with(&format!("{id}/"))) {
        // A card's (BUGS #86) goes by its extension's name.
        let (line, broke) = prep_line(app.texts, p.spec["name"].as_str().unwrap_or(fallback), p);
        (failed, going) = (failed || broke, going || !broke);
        lines.push((line, if broke { t.destructive } else { t.fg_muted }, !broke));
    }
    if app.extensions.pending.iter().any(|p| p == id) {
        lines.push((app.texts.get("store.restartNeeded").to_owned(), t.warning, false));
    }
    (lines, failed, going)
}

/// Own (BUGS #88): an entry's Tentar de novo (its failed preparation, resumed where it stopped) and Reiniciar Orkestri
/// (its update waiting for the next start: the quit sequence, then Orkestri again, as an update of Orkestri does).
/// Answers whether one was pressed.
fn fix_buttons(app: &mut App, ui: &egui::Ui, line: &mut Line, id: &str, failed: bool) -> bool {
    if failed && button(app, ui, line, app.texts.get("apps.retry"), false, Id::unique(("ork-ext-retry", id))) {
        retry(app, id);
        return true;
    }
    if app.extensions.pending.iter().any(|p| p == id) && button(app, ui, line, app.texts.get("store.restart"), false, Id::unique(("ork-ext-restart", id))) {
        crate::bridge::restart(ui.ctx());
        return true;
    }
    false
}

/// Own (BUGS #90): the folder of the package that holds what a card (an entry of `contributes.cards`, `card`) runs on,
/// when its `path` names one; None for anything else, as a web app's `path` is the address its card opens (n8n's).
fn packaged(dir: &std::path::Path, spec: &Value, card: bool) -> Option<Result<Option<PathBuf>, String>> {
    let path = spec["path"].as_str().filter(|_| card)?;
    Some(if dir.join(path).is_dir() { Ok(Some(dir.join(path))) } else { Err(format!("the package has no folder {path}")) })
}

/// Own (owner request 2026-11-29, BUGS #397): "o visual interno deles seguir o Orkestri". The ArtCraft apps read their
/// themes from a folder (`CRAFT_SUITE_DIR`: `library/<id>.json`, `selection.json`) and watch it, so each package names
/// one in its app's `env` and Orkestri writes its own theme there, "Orkestri", picked for both modes: the apps take the
/// canvas's colours and follow every change of theme at once. Checked every frame against the last colours written.
pub(crate) fn sync_craft_themes(app: &App) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let t = &app.theme;
    let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
    let mix = |a: Color32, b: Color32, k: f32| Color32::from_rgb((a.r() as f32 * (1.0 - k) + b.r() as f32 * k) as u8, (a.g() as f32 * (1.0 - k) + b.g() as f32 * k) as u8, (a.b() as f32 * (1.0 - k) + b.b() as f32 * k) as u8);
    let on_accent = if 0.299 * t.accent.r() as f32 + 0.587 * t.accent.g() as f32 + 0.114 * t.accent.b() as f32 > 150.0 { Color32::from_rgb(0x14, 0x14, 0x18) } else { Color32::WHITE };
    let colors = json!({ "accent.solid": hex(t.accent), "line.border": hex(t.border), "line.focus": hex(t.accent), "state.selected": hex(mix(t.bg, t.accent, 0.25)),
        "surface.background": hex(t.background), "surface.panel": hex(t.bg), "surface.raised": hex(t.bg_elevated), "text.muted": hex(t.fg_muted), "text.normal": hex(t.fg), "text.on_accent": hex(on_accent) });
    let dirs: Vec<PathBuf> = app.extensions.list.iter().filter(|(id, _)| app.extensions.enabled(id)).filter_map(|(id, m)| {
        let m = m.as_ref().ok()?;
        let dir = m["contributes"]["apps"].as_array()?.iter().find_map(|a| a["env"]["CRAFT_SUITE_DIR"].as_str())?;
        Some(PathBuf::from(dir.replace("${dataPath}", &data_of(id).to_string_lossy())))
    }).collect();
    let key = format!("{colors}{}{dirs:?}", t.dark);
    if dirs.is_empty() || *LAST.lock().unwrap() == key {
        return;
    }
    *LAST.lock().unwrap() = key;
    let theme = json!({ "schema": "craft-design-theme", "schema_version": 1, "id": "orkestri", "name": "Orkestri", "version": 1, "variants": "both", "contrast_intent": "standard",
        "seeds": { "accent": hex(t.accent), "neutral": hex(t.bg), "status": { "bad": hex(t.destructive), "good": hex(t.success), "info": hex(t.accent), "warn": hex(t.warning) } },
        "shape": null, "light": colors, "dark": colors });
    for dir in dirs {
        let _ = std::fs::create_dir_all(dir.join("library"));
        let _ = std::fs::write(dir.join("library").join("orkestri.json"), serde_json::to_string_pretty(&theme).unwrap_or_default());
        // The selection: Orkestri's theme in both slots, the mode of the canvas; a revision past the last one.
        let file = dir.join("selection.json");
        let old: Value = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let revision = old["revision"].as_u64().unwrap_or(0) + 1;
        let library = old["library_revision"].as_u64().unwrap_or(0) + 1;
        let selection = json!({ "schema_version": 2, "revision": revision, "library_revision": library, "written_by": "orkestri",
            "suite": { "theme_light": "orkestri", "theme_dark": "orkestri", "mode": if t.dark { "dark" } else { "light" } } });
        let _ = std::fs::write(&file, serde_json::to_string_pretty(&selection).unwrap_or_default());
        // Their own update offer stays quiet: the store updates them. An entry the apps cannot read is "managed by the
        // launcher" for them (craft-update `pins`), read from `CRAFT_VERSIONS_FILE` beside the themes.
        if let Some(data) = dir.parent() {
            let apps: serde_json::Map<String, Value> = ["figcraft", "photocraft", "anicraft", "filmcraft", "vectorcraft", "gridcraft", "wordcraft", "deckcraft", "soundcraft"]
                .iter().map(|a| (a.to_string(), json!("orkestri"))).collect();
            let _ = std::fs::write(data.join("versions.json"), json!({ "apps": apps }).to_string());
        }
    }
}

/// Own (BUGS #86): whether an installed, enabled extension unlocks the built-in card `kind` (`contributes.cards`).
pub(crate) fn unlocks(app: &App, kind: &str) -> bool {
    let e = &app.extensions;
    // Own (BUGS #422): Design is on while FigCraft is installed and enabled.
    if kind == "design" {
        return e.enabled(DESIGN) && e.manifest(DESIGN).is_some();
    }
    e.list.iter().any(|(id, m)| e.enabled(id) && m.as_ref().is_ok_and(|m| m["contributes"]["cards"].as_array().is_some_and(|c| c.iter().any(|c| c["kind"] == kind && ork_ext::for_this_os(c)))))
}

/// Own (owner request 2026-11-26): the installed, enabled extension's folder and `contributes.cards` entry that unlocks
/// `kind` (the Docker card's controller is spoken to through it).
pub(crate) fn card_of(app: &App, kind: &str) -> Option<(PathBuf, Value)> {
    let e = &app.extensions;
    e.list.iter().filter(|(id, _)| e.enabled(id)).find_map(|(id, m)| {
        let card = m.as_ref().ok()?["contributes"]["cards"].as_array()?.iter().find(|c| c["kind"] == kind && ork_ext::for_this_os(c))?.clone();
        Some((root().join(id), card))
    })
}

/// Own (BUGS #86): the store, opened in the sidebar (a card whose extension is missing asks for it there).
pub(crate) fn show_store(app: &mut App, ui: &mut egui::Ui) {
    app.extensions.open = true;
    if !app.shell.open {
        crate::shell::toggle_sidebar(app, ui);
    }
}

/// Own (owner request 2026-11-20, BUGS #120): package `id` as the store knows it (installed, or in the index it has
/// already read; nothing is fetched for this): its name, with its icon painted in `icon`.
pub(crate) fn known(app: &mut App, ui: &egui::Ui, id: &str, icon: Rect) -> Option<String> {
    let e = &app.extensions;
    let (m, pic) = match e.manifest(id) {
        Some(m) => (m.clone(), icon_of(id, m)),
        None => {
            let entry = e.index.as_ref()?.as_ref().ok()?["extensions"].as_array()?.iter().find(|x| x["id"] == id)?.clone();
            let pic = entry_icon(&entry);
            (entry, pic)
        }
    };
    paint_icon(app, ui, icon, &pic);
    Some(m["name"].as_str().unwrap_or(id).to_owned())
}

/// Own (BUGS #120): the store in the sidebar at package `id`: searched for and expanded, on the tab that lists it.
pub(crate) fn reveal(app: &mut App, ui: &egui::Ui, id: &str) {
    let installed = app.extensions.manifest(id).is_some();
    let e = &mut app.extensions;
    (e.open, e.available, e.filter, e.expanded) = (true, !installed, id.to_owned(), Some(id.to_owned()));
    if !app.shell.open {
        crate::shell::toggle_sidebar(app, ui);
    }
}

/// Own (owner request 2026-11-29, BUGS #415): what a page app's chat said (`postMessage('orkestri:say:<text>')`), by card,
/// typed into its linked terminal on the next frame (`say_heard`).
static HEARD: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn heard(node: &str, text: &str) {
    HEARD.lock().unwrap_or_else(|e| e.into_inner()).push((node.to_owned(), text.to_owned()));
}

/// Own (BUGS #415): each text a page app's chat said goes to the first terminal linked to its card, with where to answer:
/// `<folder>/.orkestri/cards/<card>.md`, which the page reads (its `files=`). With no terminal the page is told.
pub(crate) fn say_heard(app: &mut App) {
    let said = std::mem::take(&mut *HEARD.lock().unwrap_or_else(|e| e.into_inner()));
    for (node, text) in said {
        let Some(ws) = app.store.state.workspaces.iter().find(|w| w["nodes"].as_array().is_some_and(|n| n.iter().any(|n| n["id"] == node.as_str()))).cloned() else { continue };
        let nodes = ws["nodes"].as_array().cloned().unwrap_or_default();
        let name = nodes.iter().find(|n| n["id"] == node.as_str()).and_then(|n| n["content"]["portal"]["name"].as_str()).unwrap_or("card").to_owned();
        // A portal's rope (`portalConnections`) or a generic link (`terminalLinks`).
        let ropes = ws["portalConnections"].as_array().into_iter().flatten().filter(|l| l["portalNodeId"] == node.as_str());
        let links = ws["terminalLinks"].as_array().into_iter().flatten().filter(|l| l["targetId"] == node.as_str());
        let terminal = ropes.chain(links).find_map(|l| {
            nodes.iter().find(|n| n["id"] == l["terminalId"] || n["content"]["terminal"]["id"] == l["terminalId"])?["content"]["terminal"]["id"].as_str().map(str::to_owned)
        });
        let reply = working_folder(app, ws["id"].as_str().unwrap_or_default()).map(|f| std::path::Path::new(&f).join(".orkestri").join("cards").join(format!("{node}.md")));
        let sent = match (terminal, reply) {
            (Some(terminal), Some(reply)) => {
                let _ = std::fs::create_dir_all(reply.parent().unwrap_or(&reply));
                // One line: a terminal without bracketed paste (a shell) refuses a multi-line prompt.
                let said = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let prompt = format!("[{name}] {said} (Asked in the \"{name}\" card. Answer there, short, in the language of the person: write your reply to {}, replacing what it had.)", reply.display());
                app.store.call("prompter.deliver", vec![json!(terminal), json!(prompt), json!([{ "kind": "text", "text": prompt }])]).map(|_| ()).map_err(|e| e.to_string())
            }
            (None, _) => Err(pick(app, "Ligue um terminal com um agente a este card para conversar.", "Link a terminal with an agent to this card to talk.").to_owned()),
            (_, None) => Err(pick(app, "A área de trabalho não tem pasta.", "The workspace has no folder.").to_owned()),
        };
        if let Err(e) = sent {
            crate::webview::call(&node, "Runtime.evaluate", json!({ "expression": format!("window.ork && ork.heard && ork.heard({})", json!(e)) }), |_| {});
        }
    }
}

/// The working folder of `workspace` when it is a folder on disk (`~` is the profile's home, as for its terminals).
pub(crate) fn working_folder(app: &App, workspace: &str) -> Option<String> {
    let folder = app.store.state.workspaces.iter().find(|w| w["id"] == workspace)?["workingDirectory"].as_str()?.to_owned();
    let folder = match folder.strip_prefix('~') {
        Some(rest) => format!("{}{rest}", std::env::var("USERPROFILE").unwrap_or_default()),
        None => folder,
    };
    std::path::Path::new(&folder).is_dir().then_some(folder)
}

/// Own (owner request 2026-11-19, BUGS #93): whether app `spec` takes a folder (`${folder}` in its arguments): an editor
/// or a terminal, whose card opens the workspace's folder and whose sub-bar changes it.
/// Own (owner request 2026-11-20, BUGS #101): every terminal does (it starts again on the folder chosen), and `${folder}`
/// may be in its `env` or `cwd` too.
pub(crate) fn takes_folder(spec: &Value) -> bool {
    spec["kind"] == "terminal" || spec.to_string().contains("${folder}")
}

/// Own (BUGS #93): the folder window-app card `node` opens: the one its sub-bar's "Mudar pasta" chose (kept in the card,
/// while it exists), else its workspace's working folder, else the profile's home.
pub(crate) fn card_folder(app: &App, node: &str) -> String {
    let ws = app.store.state.workspaces.iter().find(|w| w["nodes"].as_array().is_some_and(|n| n.iter().any(|n| n["id"] == node)));
    let card = ws.and_then(|w| w["nodes"].as_array()?.iter().find(|n| n["id"] == node));
    let chosen = card.and_then(|n| n["content"]["appWindow"]["folder"].as_str()).filter(|f| std::path::Path::new(f).is_dir()).map(str::to_owned);
    chosen.or_else(|| ws.and_then(|w| w["id"].as_str()).and_then(|w| working_folder(app, w))).unwrap_or_else(|| std::env::var("USERPROFILE").unwrap_or_default())
}

/// Own (BUGS #93): card `node` opens `folder` from now on: kept in the card, then its running program opens it (its
/// app's `openFolder` arguments: VSCodium in the same window) or starts again on it.
pub(crate) fn change_folder(app: &mut App, workspace: &str, node: &str, folder: &str) {
    if let Err(e) = app.store.change("node.patch", workspace, vec![json!(node), json!({ "content": { "kind": "appWindow", "patch": { "folder": folder } } })]) {
        app.extensions.message = Some((true, e));
        return;
    }
    let Some(key) = app.extensions.windows.get(node).map(|w| w.app.clone()) else { return };
    let Some(spec) = enabled_spec(app, &key) else { return };
    match app.extensions.windows.get(node).and_then(|w| w.running.as_ref()).filter(|(r, _)| r.alive() && spec["openFolder"].is_array()) {
        Some((running, _)) => {
            let args: Vec<String> = spec["openFolder"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|a| a.replace("${folder}", folder)).collect();
            if let Err(e) = running.also(&args) {
                app.extensions.message = Some((true, e));
            }
        }
        None => {
            app.extensions.windows.remove(node);
            start_window(app, &key, node);
        }
    }
}

/// The window apps: answers of their threads, programs that ended, cards that were deleted (the program ends with it).
fn follow_windows(app: &mut App) {
    let mut ready = vec![];
    for (key, p) in app.extensions.preparing.iter_mut() {
        match p.answer.as_ref().map(Receiver::try_recv) {
            Some(Ok(done)) => {
                if let (true, Some(text)) = (done.is_ok(), p.done_text.take()) {
                    ready.push((key.split_once('/').map_or("", |(e, _)| e).to_owned(), text));
                }
                (p.failed, p.answer) = (done.err(), None);
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => p.answer = None,
            _ => {}
        }
    }
    app.extensions.preparing.retain(|_, p| p.answer.is_some() || p.failed.is_some());
    // Own (BUGS #88): "Instalada: <id>" once the last of its preparations has ended well.
    for (ext, text) in ready {
        if !app.extensions.preparing.keys().any(|k| k.starts_with(&format!("{ext}/"))) {
            app.extensions.message = Some((false, text));
        }
    }
    if app.extensions.windows.is_empty() {
        return;
    }
    let workspaces = &app.store.state.workspaces;
    let mut gone = vec![];
    for (key, w) in app.extensions.windows.iter_mut() {
        if let Some(answer) = &w.answer {
            match answer.try_recv() {
                Ok(Ok(running)) => (w.running, w.answer) = (Some(running), None),
                Ok(Err(e)) => (w.failed, w.answer) = (Some(e), None),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => w.answer = None,
            }
        }
        if w.running.as_ref().is_some_and(|(r, _)| !r.alive()) {
            w.running = None;
        }
        // Deleted: its workspace is gone, or shows the same floor without it. (Another floor's cards are not loaded.)
        if let Some((ws, floor)) = &w.seen {
            let deleted = match workspaces.iter().find(|x| x["id"] == ws.as_str()) {
                None => true,
                // Own (BUGS #435, #666): resting, its programs end too, whoever put it to rest (this window, the phone, another
                // computer).
                Some(x) if x["isUnloaded"] == true => true,
                Some(x) => x["activeFloorId"] == *floor && !x["nodes"].as_array().is_some_and(|n| n.iter().any(|n| n["id"] == w.node.as_str())),
            };
            if deleted {
                gone.push(key.clone());
            }
        }
    }
    for key in gone {
        app.extensions.windows.remove(&key);
    }
}

/// Card `node` of a window app was painted in `workspace` (on its floor shown now).
pub(crate) fn seen(app: &mut App, node: &str, workspace: &str) {
    let floor = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).map_or(Value::Null, |w| w["activeFloorId"].clone());
    if let Some(w) = app.extensions.windows.get_mut(node) {
        w.seen = Some((workspace.to_owned(), floor));
    }
}

/// Each frame, right after the preferences are followed: the threads' answers (apps, index, package) and the box that
/// asks before an install.
pub fn frame(app: &mut App, ui: &mut egui::Ui) {
    if !app.extensions.loaded {
        ork_ext::take_later(&root());
        app.extensions.reload();
        // Own (BUGS #648): new versions reached only who opened the store and pressed Atualizar: looked for at each start.
        if !cfg!(test) && !app.extensions.list.is_empty() {
            load(app);
            app.extensions.quiet = true;
        }
        // Own (BUGS #71): the store's own theme choice of before (`state.json` "theme") becomes `appTheme`, once.
        if let Some(old) = app.extensions.state.as_object_mut().and_then(|s| s.remove("theme")) {
            if let Some(key) = old.as_str().filter(|_| app.store.state.preferences["appTheme"].is_null()) {
                use_theme(app, Some(key));
            }
            app.extensions.save();
        }
        // Own (BUGS #86, #88): what the enabled extensions' apps and cards run on, found again (at once when it is
        // ready), or prepared on from where it stopped.
        let enabled: Vec<String> = app.extensions.list.iter().filter(|(id, m)| m.is_ok() && app.extensions.enabled(id)).map(|(id, _)| id.clone()).collect();
        for id in enabled {
            prepare_apps(app, &id);
        }
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::X)) {
        app.extensions.open = !app.extensions.open;
        if app.extensions.open && !app.shell.open {
            crate::shell::toggle_sidebar(app, ui);
        }
    }
    match app.extensions.loading.as_ref().map(Receiver::try_recv) {
        Some(Ok(index)) => {
            // Offline at the start: the store reads it again when it is opened.
            app.extensions.index = Some(index).filter(|i| i.is_ok() || !app.extensions.quiet);
            app.extensions.loading = None;
            if app.extensions.quiet {
                app.extensions.queue = waiting_updates(app);
            }
        }
        Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => app.extensions.loading = None,
        _ => {}
    }
    match app.extensions.installing.as_ref().map(|(_, r)| r.try_recv()) {
        Some(Ok(got)) => {
            app.extensions.installing = None;
            let signed = got.as_ref().is_ok_and(|(_, signed)| *signed);
            offer(app, got.map(|(staged, _)| staged), signed);
        }
        Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => app.extensions.installing = None,
        _ => {}
    }
    // "Atualizar todas": the next one once the one before is in (or waits for the person's yes).
    if app.extensions.installing.is_none() && app.extensions.asking.is_none() && !app.extensions.queue.is_empty() {
        let entry = app.extensions.queue.remove(0);
        install_entry(app, &entry);
    } else if app.extensions.loading.is_none() && app.extensions.installing.is_none() && app.extensions.queue.is_empty() {
        app.extensions.quiet = false;
    }
    let starting = std::mem::take(&mut app.extensions.starting);
    for (key, workspace, at, answer) in starting {
        match answer.try_recv() {
            Ok(Ok(running)) => {
                app.extensions.state["apps"][&key] = json!({ "port": running.port, "token": running.token });
                app.extensions.save();
                let name = app_spec(app, &key).map(|a| a["name"].as_str().unwrap_or_default().to_owned()).unwrap_or_default();
                if workspace.is_empty() {
                    // Own (BUGS #83): started for the cards it already has (`follow_web`): they load it again.
                    let cards: Vec<(String, String)> = app.extensions.web_cards.iter().filter(|(_, (k, ..))| *k == key).map(|(n, (_, w, _))| (n.clone(), w.clone())).collect();
                    if cards.is_empty() && !is_service(app, &key) {
                        continue; // its last card went while it started: it ends here
                    }
                    for (node, ws) in cards {
                        let url = page_url(app, &running.url, &ws, &node);
                        if !crate::webview::act(&node, crate::webview::Act::Load(url.clone())) {
                            let _ = app.store.change("node.patch", &ws, vec![json!(node), json!({ "content": { "kind": "portal", "patch": { "url": url } } })]);
                        }
                    }
                } else {
                    card(app, &workspace, &key, &name, running.port, &running.url, at);
                }
                app.extensions.running.insert(key, running);
            }
            Ok(Err(e)) => app.extensions.message = Some((true, e)),
            Err(std::sync::mpsc::TryRecvError::Empty) => app.extensions.starting.push((key, workspace, at, answer)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }
    follow_windows(app);
    follow_web(app);
    follow_services(app);
    let waiting = app.extensions.windows.values().any(|w| w.starting() || w.running.as_ref().is_some_and(|(_, h)| !h.found()))
        || app.extensions.preparing.values().any(|p| p.answer.is_some())
        || app.extensions.loading.is_some() || app.extensions.installing.is_some() || !app.extensions.queue.is_empty();
    if !app.extensions.starting.is_empty() || waiting {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    }
    ask(app, ui);
}

pub(crate) fn app_spec(app: &App, key: &str) -> Option<Value> {
    let (ext, id) = key.split_once('/')?;
    app.extensions.manifest(ext)?["contributes"]["apps"].as_array()?.iter().find(|a| a["id"] == id).cloned()
}

/// The top left of a new card `size` of an app: centred where the canvas menu was opened (own, BUGS #64), or near the
/// top left of the view; `reveal` then brings it to the middle and selects it.
fn place(ws: &Value, at: Option<(f64, f64)>, (width, height): (f64, f64)) -> (f64, f64) {
    let zoom = ws["canvasZoom"].as_f64().unwrap_or(1.0).max(0.1);
    at.map_or((ws["canvasOrigin"]["x"].as_f64().unwrap_or(0.0) + 80.0 / zoom, ws["canvasOrigin"]["y"].as_f64().unwrap_or(0.0) + 80.0 / zoom), |(x, y)| (x - width / 2.0, y - height / 2.0))
}

/// The portal card of running app `key` in `workspace`: the one already showing it, or a new one, marked as its card
/// (own, BUGS #83: `app`, which `follow_web` and `orkestri code` go by).
/// Own (BUGS #102): `url` is where it goes (an item card opens its item's own page there).
fn card(app: &mut App, workspace: &str, key: &str, name: &str, port: u16, url: &str, at: Option<(f64, f64)>) {
    let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).cloned() else { return };
    let prefix = format!("http://127.0.0.1:{port}");
    let nodes = ws["nodes"].as_array().cloned().unwrap_or_default();
    // Own (BUGS #117): a page per card is never shared: each Abrir or Adicionar makes a new card.
    let own = url.contains("${card}");
    let shown = nodes.iter().find(|n| !own && (n["content"]["portal"]["app"] == key || n["content"]["portal"]["url"].as_str().is_some_and(|u| u.starts_with(&prefix))));
    if let Some(node) = shown {
        let id = node["id"].as_str().unwrap_or_default().to_owned();
        // Its page may show the error of a start before this one: it loads the address again.
        if !crate::webview::act(&id, crate::webview::Act::Load(url.to_owned())) {
            let _ = app.store.change("node.patch", workspace, vec![json!(id), json!({ "content": { "kind": "portal", "patch": { "url": url } } })]);
        }
        app.canvas.reveal = Some(id);
        return;
    }
    let id = ork_ext::new_id();
    let url = page_url(app, url, workspace, &id);
    let ((width, height), mut fields) = crate::cards::portal::create(&app.store.state.preferences, &json!({ "id": id, "name": name, "url": url }));
    fields["app"] = json!(key);
    // Own (owner request 2026-12-17, BUGS #617): a page made per card (`${card}`) is the app's own screen, as a page app's:
    // no address bar (it only showed the local address and its token) and a page app's size.
    let (width, height) = if own {
        fields["chromeHidden"] = json!(true);
        (width.max(1000.0), height.max(680.0))
    } else {
        (width, height)
    };
    let (x, y) = place(&ws, at, (width, height));
    let z = nodes.iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
    let at = ork_store::iso_now();
    let node = json!({ "id": id, "frame": { "x": x, "y": y, "width": width, "height": height }, "zIndex": z, "isLocked": false, "isRedacted": false,
        "groupId": null, "createdAt": at, "lastModifiedAt": at, "content": { "kind": "portal", "portal": fields } });
    if app.store.change("node.create", workspace, vec![node]).is_ok() {
        app.canvas.reveal = Some(id);
    }
}

/// Own (owner request 2026-11-20, BUGS #117: draw.io, a diagram per card): the address of card `node` of `workspace`
/// for a web app whose `path` names `${card}` (its page is that card's own): the card's id, `${folder}` its workspace's
/// folder (BUGS #93; the profile's home without one) and `${theme}` the app's (`light` or `dark`). Other addresses as
/// they are.
fn page_url(app: &App, url: &str, workspace: &str, node: &str) -> String {
    if !url.contains("${card}") {
        return url.to_owned();
    }
    let folder = working_folder(app, workspace).unwrap_or_else(|| std::env::var("USERPROFILE").unwrap_or_default());
    per_card(url, node, &folder, app.theme.dark)
}

fn per_card(url: &str, node: &str, folder: &str, dark: bool) -> String {
    let folder: String = folder.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    url.replace("${card}", node).replace("${folder}", &folder).replace("${theme}", if dark { "dark" } else { "light" })
}

/// The app-window card of window app `key` in `workspace`: one already there whose program is not open (brought to the
/// middle), or a new one (`place`): each card runs its own program (BUGS #67). Its id, unless the store refused it.
fn window_card(app: &mut App, workspace: &str, key: &str, name: &str, at: Option<(f64, f64)>) -> Option<String> {
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).cloned()?;
    let nodes = ws["nodes"].as_array().cloned().unwrap_or_default();
    let open = |n: &Value| app.extensions.windows.get(n["id"].as_str().unwrap_or_default()).is_some_and(|w| w.starting() || w.alive());
    // Own (owner request 2026-11-20, BUGS #102): an item card (an n8n workflow) runs nothing: each is a new one.
    let item = app_spec(app, key).and_then(|s| s["item"].as_str().map(|i| format!("{}/{i}", key.split_once('/').map_or("", |(e, _)| e))));
    if let Some(node) = nodes.iter().find(|n| n["content"]["appWindow"]["app"] == key && !open(n) && item.is_none()) {
        let id = node["id"].as_str().unwrap_or_default().to_owned();
        app.canvas.reveal = Some(id.clone());
        return Some(id);
    }
    let id = ork_ext::new_id();
    // 900 × 600 + the 28 px header: room for an editor at zoom 1.
    let (width, height) = if item.is_some() { (360.0, 188.0) } else { (900.0, 628.0) };
    let (x, y) = place(&ws, at, (width, height));
    let z = nodes.iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
    let stamp = ork_store::iso_now();
    let mut content = json!({ "app": key, "name": name });
    // Own (BUGS #97): a terminal's card is a terminal for the core (its id the card's: `terminal_of`).
    if app_spec(app, key).is_some_and(|s| s["kind"] == "terminal") {
        content.as_object_mut().unwrap().extend(terminal_fields(&id));
    }
    if let Some(service) = item {
        content["service"] = json!(service);
    }
    let node = json!({ "id": id, "frame": { "x": x, "y": y, "width": width, "height": height }, "zIndex": z, "isLocked": false, "isRedacted": false,
        "groupId": null, "createdAt": stamp, "lastModifiedAt": stamp, "content": { "kind": "appWindow", "appWindow": content } });
    app.store.change("node.create", workspace, vec![node]).ok()?;
    app.canvas.reveal = Some(id.clone());
    Some(id)
}

/// Own (owner request 2026-11-20, BUGS #97): what makes a window card of a terminal app a terminal for the core: the mark,
/// its terminal id (the card's own) and its agent type (`extension`: what runs in it is the person's choice; a message
/// is typed into it as into an agent's prompt).
pub(crate) fn terminal_fields(card: &str) -> serde_json::Map<String, Value> {
    json!({ "terminal": true, "id": card, "agentType": "extension" }).as_object().unwrap().clone()
}

/// What an extension adds to the app's own lists, put in or taken out: its terminal presets (`agentPresets`) and its
/// prompts (saved prompts; one the person changed since stays).
fn contribute(app: &mut App, id: &str, on: bool) {
    let manifest = app.extensions.manifest(id).cloned().unwrap_or_default();
    let tag = format!("ext:{id}:");
    let mut presets = app.store.state.preferences["agentPresets"].as_array().cloned().unwrap_or_default();
    let before = presets.len();
    presets.retain(|p| !p["id"].as_str().unwrap_or_default().starts_with(&tag));
    let adding: Vec<Value> = if on { manifest["contributes"]["terminalPresets"].as_array().cloned().unwrap_or_default() } else { vec![] };
    if presets.len() != before || !adding.is_empty() {
        for p in adding {
            presets.push(json!({ "id": format!("{tag}{}", p["id"].as_str().unwrap_or_default()), "name": p["name"], "command": p["command"],
                "icon": p["icon"].as_str().unwrap_or("terminal"), "agentType": "genericShell", "isActive": true, "maestroMode": false,
                "startInChatMode": false, "codexDaemonMigration": "untouched" }));
        }
        let _ = app.store.set_preferences(json!({ "agentPresets": presets }));
    }
    let saved = app.extensions.state["contributed"][id]["prompts"].as_array().cloned().unwrap_or_default();
    for prompt in saved {
        let _ = app.store.call("savedPrompts.delete", vec![prompt]);
    }
    let mut kept = vec![];
    if on {
        let dir = root().join(id);
        for p in manifest["contributes"]["prompts"].as_array().into_iter().flatten() {
            let text = std::fs::read_to_string(dir.join(p["file"].as_str().unwrap_or_default())).unwrap_or_default();
            let draft = json!({ "name": p["name"], "description": p["description"].as_str().unwrap_or_default(), "text": text, "workspaceId": null, "extraFrontmatter": [] });
            match app.store.call("savedPrompts.save", vec![draft, Value::Null]) {
                Ok(r) if r["prompt"].is_object() => kept.push(r["prompt"].clone()),
                Ok(r) => app.extensions.message = Some((true, format!("{}: {}", p["name"].as_str().unwrap_or_default(), r["code"].as_str().unwrap_or("?")))),
                Err(e) => app.extensions.message = Some((true, e)),
            }
        }
    }
    app.extensions.state["contributed"][id] = json!({ "prompts": kept });
    app.extensions.save();
    if on {
        prepare_apps(app, id);
    }
    // Own (BUGS #63): the agents' skill gets (or loses) its manual.
    let _ = app.store.call("skills.sync", vec![]);
    // Own (BUGS #71): its themes come and go in the theme center.
    crate::themes::refresh(app);
}

fn set_enabled(app: &mut App, id: &str, on: bool) {
    let mut disabled: Vec<Value> = app.extensions.state["disabled"].as_array().cloned().unwrap_or_default();
    disabled.retain(|x| x != id);
    if !on {
        disabled.push(id.into());
        app.extensions.stop(id);
    }
    app.extensions.state["disabled"] = disabled.into();
    contribute(app, id, on);
    app.extensions.reload();
}

fn uninstall(app: &mut App, id: &str) {
    contribute(app, id, false);
    app.extensions.stop(id);
    if app.store.state.preferences["appTheme"].as_str().is_some_and(|t| t.starts_with(&format!("{id}/"))) {
        use_theme(app, None);
    }
    if let Some(c) = app.extensions.state["contributed"].as_object_mut() {
        c.remove(id);
    }
    app.extensions.save();
    let result = ork_ext::uninstall(&root(), id);
    let _ = app.store.call("skills.sync", vec![]);
    // A held folder (BUGS #88) is gone from the list now and from the disk at the next start.
    app.extensions.message = Some(match result {
        Ok(_) => (false, format!("{} {id}", pick(app, "Desinstalada:", "Uninstalled:"))),
        Err(e) => (true, e),
    });
    app.extensions.reload();
}

/// Installs a checked package: what the older version added is taken out, the new one's put in. Own (owner request
/// 2026-11-19, BUGS #88): its apps and cards are prepared then, and "Instalada" said once they are ready; an old
/// folder still held waits for the next start, the entry saying so with "Reiniciar Orkestri".
fn commit(app: &mut App, staged: ork_ext::Staged) {
    let id = staged.manifest["id"].as_str().unwrap_or_default().to_owned();
    let update = app.extensions.manifest(&id).is_some();
    if update {
        contribute(app, &id, false);
        app.extensions.stop(&id);
    }
    match ork_ext::commit(&root(), staged) {
        Ok(true) => {
            app.extensions.reload();
            if app.extensions.enabled(&id) {
                contribute(app, &id, true);
            }
            if update {
                reload_pages(app, &id);
            }
            let done = if update { pick(app, "Atualizada:", "Updated:") } else { pick(app, "Instalada:", "Installed:") };
            let text = format!("{done} {id}");
            let going: Vec<&mut Prep> = app.extensions.preparing.iter_mut().filter(|(k, p)| k.starts_with(&format!("{id}/")) && p.answer.is_some()).map(|(_, p)| p).collect();
            if going.is_empty() {
                app.extensions.message = Some((false, text));
            } else {
                going.into_iter().for_each(|p| p.done_text = Some(text.clone()));
            }
        }
        // The old version stays in use until the restart: what it adds goes back in.
        Ok(false) => {
            app.extensions.message = None;
            if update && app.extensions.enabled(&id) {
                contribute(app, &id, true);
            }
        }
        Err(e) => app.extensions.message = Some((true, e)),
    }
    app.extensions.reload();
}

/// A staged package is installed at once when it is signed and asks for nothing new (an update of one asking only what
/// the installed version had: owner request 2026-11-30, BUGS #419, "não precisa de confirmação pra atualizar");
/// otherwise the person is asked.
fn offer(app: &mut App, staged: Result<ork_ext::Staged, String>, signed: bool) {
    let had: Vec<Value> = staged.as_ref().ok().and_then(|s| app.extensions.manifest(s.manifest["id"].as_str().unwrap_or_default()))
        .and_then(|m| m["permissions"].as_array().cloned()).unwrap_or_default();
    if app.extensions.quiet && let Ok(s) = &staged && busy(app, s.manifest["id"].as_str().unwrap_or_default()) {
        if let Ok(s) = staged && signed && had_all(&s, &had) {
            let _ = ork_ext::later(&root(), s);
            app.extensions.pending = ork_ext::pending(&root());
        }
        return;
    }
    match staged {
        Ok(s) if signed && had_all(&s, &had) => commit(app, s),
        _ if app.extensions.quiet => {}
        Ok(s) => app.extensions.asking = Some((s, signed)),
        Err(e) => app.extensions.message = Some((true, e)),
    }
}

/// Whether a package asks only for what its installed version already had.
fn had_all(s: &ork_ext::Staged, had: &[Value]) -> bool {
    s.manifest["permissions"].as_array().is_none_or(|p| p.iter().all(|x| had.contains(x)))
}

/// Own (BUGS #648): whether something of extension `id` runs now, or may (a card's kernel is not in these lists).
fn busy(app: &App, id: &str) -> bool {
    let (e, of) = (&app.extensions, format!("{id}/"));
    e.running.keys().chain(e.preparing.keys()).chain(e.starting.iter().map(|s| &s.0)).any(|k| k.starts_with(&of))
        || e.windows.values().any(|w| w.app.starts_with(&of))
        || e.manifest(id).is_some_and(|m| m["contributes"]["cards"].as_array().is_some_and(|c| !c.is_empty()))
}

/// Own (BUGS #648): the open cards of extension `id`'s pages show its new version. A card's address is the page's file,
/// or, once opened on Windows, the https name its folder is served by (`webview::local_page`).
fn reload_pages(app: &App, id: &str) {
    let Some(apps) = app.extensions.manifest(id).and_then(|m| m["contributes"]["apps"].as_array()) else { return };
    let pages: Vec<String> = apps.iter().filter_map(|a| a["page"].as_str()).flat_map(|p| {
        let file = format!("file:///{}", root().join(id).join(p).to_string_lossy().replace('\\', "/"));
        [crate::webview::local_page(&file), file.replace("file:////", "file:///")]
    }).collect();
    for n in app.store.state.workspaces.iter().filter_map(|w| w["nodes"].as_array()).flatten() {
        // Linux: a file's address is made with four slashes and read back with three.
        let url = n["content"]["portal"]["url"].as_str().unwrap_or_default().split('?').next().unwrap_or_default().replace("file:////", "file:///");
        if let (true, Some(card)) = (pages.contains(&url), n["id"].as_str()) {
            crate::webview::act(card, crate::webview::Act::Reload);
        }
    }
}

/// `f` on a thread of its own; its answer is read each frame (`try_recv`).
fn on_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tell, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || drop(tell.send(f())));
    answer
}

/// Own (BUGS #70): the index read off the window's thread, the store showing a spinner meanwhile.
fn load(app: &mut App) {
    let source = app.extensions.source.trim().to_owned();
    if !source.is_empty() {
        (app.extensions.index, app.extensions.message) = (None, None);
        app.extensions.loading = Some(on_thread(move || ork_ext::load_index(&source)));
    }
}

fn install_file(app: &mut App) {
    let picked = crate::desktop_host::os::open_dialog(&json!({ "properties": ["openFile"] }));
    let Some(file) = picked.ok().and_then(|f| f.into_iter().next()) else { return };
    let root = root();
    app.extensions.message = None;
    app.extensions.installing = Some((String::new(), on_thread(move || Ok((ork_ext::stage(&root, std::path::Path::new(&file), version())?, false)))));
}

/// Own (BUGS #70): fetched and checked on a thread, the entry showing a spinner; then installed or asked (`frame`).
fn install_entry(app: &mut App, entry: &Value) {
    let Some(Ok(index)) = app.extensions.index.clone() else { return };
    let (root, source, entry) = (root(), app.extensions.source.clone(), entry.clone());
    let id = entry["id"].as_str().unwrap_or_default().to_owned();
    app.extensions.message = None;
    app.extensions.installing = Some((id, on_thread(move || {
        // Own (BUGS #88): the package stays kept by its sha256 (`ork_ext::download`): installing it again fetches nothing.
        let (file, signed) = ork_ext::download(&root, &index, &source, &entry)?;
        let staged = ork_ext::stage(&root, &file, version())?;
        ork_ext::matches_entry(&staged.manifest, &entry)?;
        Ok((staged, signed))
    })));
}

fn open_app(app: &mut App, ext: &str, spec: &Value, at: Option<(f64, f64)>) {
    let key = format!("{ext}/{}", spec["id"].as_str().unwrap_or_default());
    let Some(workspace) = app.active_id().map(str::to_owned) else {
        app.extensions.message = Some((true, pick(app, "Abra uma área de trabalho primeiro.", "Open a workspace first.").into()));
        return;
    };
    // Own (owner request 2026-11-29, BUGS #396): a page app is a portal on the package's page (a local page), its card id
    // in the address so the page keeps each card's own work.
    if let Some(page) = spec["page"].as_str() {
        let id = ork_core::random_uuid();
        let file = root().join(ext).join(page);
        // Own (BUGS #399): the workspace's folder goes along (`files=`), served to the page by its own name.
        let files = working_folder(app, &workspace).map_or(String::new(), |f| format!("&files=file:///{}/", f.replace('\\', "/").replace(' ', "%20")));
        let url = format!("file:///{}?card={id}{files}", file.to_string_lossy().replace('\\', "/"));
        let ((w, h), mut fields) = crate::cards::portal::create(&app.store.state.preferences, &json!({ "id": id, "name": spec["name"], "url": url, "storageScope": "global" }));
        // No address bar: the page is the app's, as if it were Orkestri's own.
        fields["chromeHidden"] = json!(true);
        let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"] == workspace.as_str()).cloned() else { return };
        let (x, y) = place(&ws, at, (w, h));
        let z = ws["nodes"].as_array().into_iter().flatten().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
        let stamp = ork_store::iso_now();
        let node = json!({ "id": id, "frame": { "x": x, "y": y, "width": w.max(1000.0), "height": h.max(680.0) }, "zIndex": z, "isLocked": false, "isRedacted": false,
            "groupId": null, "createdAt": stamp, "lastModifiedAt": stamp, "content": { "kind": "portal", "portal": fields } });
        if app.store.change("node.create", &workspace, vec![node]).is_ok() {
            app.canvas.reveal = Some(id);
        }
        return;
    }
    // Own (owner request 2026-11-20, BUGS #102): an item card runs nothing of its own (its service is already on).
    if spec["item"].is_string() {
        window_card(app, &workspace, &key, spec["name"].as_str().unwrap_or_default(), at);
        return;
    }
    if ork_ext::is_window(spec) {
        if let Some(node) = window_card(app, &workspace, &key, spec["name"].as_str().unwrap_or_default(), at) {
            start_window(app, &key, &node);
        }
        return;
    }
    if let Some(running) = app.extensions.running.remove(&key)
        && running.alive() {
            card(app, &workspace, &key, spec["name"].as_str().unwrap_or_default(), running.port, &running.url, at);
            app.extensions.running.insert(key, running);
            return;
        }
    start_web(app, &key, spec, workspace, at);
}

/// Starts web app `key` on a thread: once its preparation is done (own, BUGS #83: its runtime, download, setup; BUGS
/// #88: waited for if it is going, never done here), started with the address of Orkestri's bridge (app_bridge.rs: its
/// program answers `orkestri code` for all its cards), ready when it answers on its port. Then a card in `workspace`,
/// or (`""`) its cards load it again.
fn start_web(app: &mut App, key: &str, spec: &Value, workspace: String, at: Option<(f64, f64)>) {
    // Own (BUGS #102): a service starting with Orkestri gets the card an Abrir asks for meanwhile.
    if let Some(going) = app.extensions.starting.iter_mut().find(|(k, ..)| k == key) {
        if going.1.is_empty() {
            (going.1, going.2) = (workspace, at);
        }
        return;
    }
    if !app.extensions.tried.iter().any(|k| k == key) {
        app.extensions.tried.push(key.to_owned());
    }
    let ext = key.split_once('/').map_or("", |(e, _)| e);
    let (dir, data, apps, spec) = (root().join(ext), data_of(ext), apps_root(), spec.clone());
    let last = app.extensions.state["apps"][key].clone();
    let progress = preparation(app, key);
    let bridge = crate::app_bridge::address(key);
    // Own (BUGS #94): its controller, run per op, is told the app's folders, port and token.
    let vars = [("${extensionPath}", &dir), ("${dataPath}", &data)].map(|(k, v)| (k.to_owned(), v.to_string_lossy().into_owned()));
    crate::app_bridge::plain(key, &spec, &dir, vars.to_vec());
    // Own (BUGS #102): the app's language, for the words its item cards show.
    let lang = app.store.state.preferences["appLanguage"].as_str().unwrap_or("pt-BR").to_owned();
    let (tell, answer) = std::sync::mpsc::channel();
    let card = key.to_owned();
    std::thread::spawn(move || drop(tell.send((|| {
        while !progress.done.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let program = ork_ext::prepared(&dir, &data, &apps, &spec)?;
        let running = ork_ext::start(&dir, &data, &spec, &last, program.as_deref(), None, &[("ORKESTRI_BRIDGE".into(), bridge?), ("ORKESTRI_LANG".into(), lang)])?;
        let app_path = program.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        crate::app_bridge::started(&card, &app_path, running.pid(), &[("${port}", running.port.to_string()), ("${token}", running.token.clone())]);
        Ok(running)
    })())));
    app.extensions.starting.push((key.to_owned(), workspace, at, answer));
}

/// Own (owner request 2026-11-19, BUGS #83): a web app runs while a card of it exists (n8n keeps its editor and its
/// agents' API there): the first time a card of an installed, enabled app is seen (opened, or there when Orkestri
/// starts) the app starts, and when its last card is deleted it stops (its job ends the whole tree).
fn follow_web(app: &mut App) {
    let mut seen = vec![];
    for ws in &app.store.state.workspaces {
        for n in ws["nodes"].as_array().into_iter().flatten() {
            if let (Some(key), Some(id)) = (n["content"]["portal"]["app"].as_str(), n["id"].as_str()) {
                seen.push((id.to_owned(), (key.to_owned(), ws["id"].as_str().unwrap_or_default().to_owned(), ws["activeFloorId"].clone())));
            }
        }
    }
    let mut fresh = vec![];
    for (node, card) in seen {
        let key = card.0.clone();
        if app.extensions.web_cards.insert(node, card).is_none() {
            fresh.push(key);
        }
    }
    // Deleted: its workspace is gone, or shows the same floor without it. (Another floor's cards are not loaded.)
    let workspaces = &app.store.state.workspaces;
    let mut gone = vec![];
    app.extensions.web_cards.retain(|node, (key, ws, floor)| {
        let kept = workspaces.iter().find(|w| w["id"] == ws.as_str())
            .is_some_and(|w| w["activeFloorId"] != *floor || w["nodes"].as_array().is_some_and(|n| n.iter().any(|n| n["id"] == node.as_str())));
        if !kept {
            gone.push(key.clone());
        }
        kept
    });
    for key in gone {
        if !app.extensions.web_cards.values().any(|(k, ..)| *k == key) && !is_service(app, &key) {
            app.extensions.running.remove(&key);
        }
    }
    for key in fresh {
        let running = app.extensions.running.get(&key).is_some_and(ork_ext::Running::alive);
        if let Some(spec) = enabled_spec(app, &key).filter(|s| !running && !ork_ext::is_window(s)) {
            start_web(app, &key, &spec, String::new(), None);
        }
    }
}

/// Own (owner request 2026-11-20, BUGS #102): app `key` is a service (`"service": true`): it runs while its extension
/// is on, whatever cards there are.
fn is_service(app: &App, key: &str) -> bool {
    enabled_spec(app, key).is_some_and(|s| s["service"] == true)
}

/// Own (BUGS #102): "um núcleo que você liga uma vez": each service of an installed, enabled extension starts once per
/// session (with Orkestri, or when its extension is installed or switched on) and stays on, warm for every card and agent
/// that uses it; one that failed or was stopped stays off until its Abrir or an item card's Ligar (`start_service`).
fn follow_services(app: &mut App) {
    let e = &app.extensions;
    let mut due = vec![];
    for (id, m) in e.list.iter().filter(|(id, m)| m.is_ok() && e.enabled(id)) {
        for spec in m.as_ref().unwrap()["contributes"]["apps"].as_array().into_iter().flatten().filter(|a| a["service"] == true) {
            let key = format!("{id}/{}", spec["id"].as_str().unwrap_or_default());
            if !e.tried.contains(&key) && !e.running.get(&key).is_some_and(ork_ext::Running::alive) {
                due.push((key, spec.clone()));
            }
        }
    }
    for (key, spec) in due {
        app.extensions.tried.push(key.clone());
        start_web(app, &key, &spec, String::new(), None);
    }
}

/// Own (BUGS #102): what an item card says of its service `key`: running, starting, or off.
pub(crate) enum Service {
    On,
    Starting,
    Off,
}

pub(crate) fn service(app: &App, key: &str) -> Service {
    match app.extensions.running.get(key).filter(|r| r.alive()) {
        // Its page answers at once; its program connects to Orkestri once it is ready (n8n: about 7 s later).
        Some(_) if crate::app_bridge::connected(key) => Service::On,
        Some(_) => Service::Starting,
        None if app.extensions.starting.iter().any(|(k, ..)| k == key) || app.extensions.preparing.get(key).is_some_and(|p| p.answer.is_some()) => Service::Starting,
        None => Service::Off,
    }
}

/// Own (owner request 2026-11-20, BUGS #110): the service whose blocks the canvas makes (`contributes.cards` of kind
/// `serviceBlock` of an installed, enabled extension): `<extension>/<service app>`.
pub(crate) fn block_service(app: &App) -> Option<String> {
    let e = &app.extensions;
    e.list.iter().filter(|(id, m)| m.is_ok() && e.enabled(id)).find_map(|(id, m)| {
        let card = m.as_ref().ok()?["contributes"]["cards"].as_array()?.iter().find(|c| c["kind"] == "serviceBlock")?.clone();
        Some(format!("{id}/{}", card["service"].as_str()?))
    })
}

/// Own (BUGS #102): an item card's Ligar: its service started again.
pub(crate) fn start_service(app: &mut App, key: &str) {
    if let Some(spec) = enabled_spec(app, key) {
        start_web(app, key, &spec, String::new(), None);
    }
}

/// Own (BUGS #102): a page `path` of running service `key` (an item's own page, `${token}` its sign-in) in its portal
/// card of `workspace`: the one already showing it, or a new one beside `at`.
pub(crate) fn open_service_page(app: &mut App, workspace: &str, key: &str, path: &str, at: (f64, f64)) {
    let Some(r) = app.extensions.running.get(key).filter(|r| r.alive()) else { return };
    let (url, port) = (format!("http://127.0.0.1:{}{}", r.port, path.replace("${token}", &r.token)), r.port);
    let name = app_spec(app, key).map(|a| a["name"].as_str().unwrap_or_default().to_owned()).unwrap_or_default();
    card(app, workspace, key, &name, port, &url, Some(at));
}

/// Own (owner request 2026-11-19, BUGS #64): the apps of the installed, enabled extensions, for the canvas's Adicionar
/// menu: key (`<extension>/<app>`), name and glyph (the app's own, else its extension's, else a box).
/// Own (owner request 2026-11-20, BUGS #97): `terminals` the terminal apps (`kind: "terminal"`), for the menus' Terminais
/// group beside the native terminal; otherwise the others.
/// Own (owner request 2026-11-29, BUGS #407: "transformar o Excalidraw em nativo e não portal"): the glyph of the page
/// app whose page `url` is (a portal card on an installed package's page), so its card looks like the app's own.
pub(crate) fn page_app(app: &App, url: &str) -> Option<&'static str> {
    // The address is the page's `file:///…` as made, or the https name it is served by once it went there.
    let url = url.split(['?', '#']).next()?.replace("%20", " ").to_ascii_lowercase();
    let e = &app.extensions;
    e.list.iter().filter(|(id, _)| e.enabled(id)).find_map(|(id, m)| {
        let m = m.as_ref().ok()?;
        m["contributes"]["apps"].as_array()?.iter().find_map(|a| {
            let page = root().join(id).join(a["page"].as_str()?);
            let (folder, name) = (page.parent()?.to_string_lossy().replace('/', "\\"), page.file_name()?.to_string_lossy().to_ascii_lowercase());
            let file = format!("file:///{}/{name}", folder.replace('\\', "/")).to_ascii_lowercase();
            let served = format!("https://p{}.local-page.orkestri/{name}", &ork_ext::sha256_hex(folder.to_lowercase().as_bytes())[..12]);
            (url == file || url == served).then(|| [&a["icon"], &m["icon"]].into_iter().find_map(|i| i.as_str().and_then(crate::glyph::known)).unwrap_or("box"))
        })
    })
}

pub(crate) fn usable(app: &App, terminals: bool) -> Vec<(String, String, &'static str)> {
    let e = &app.extensions;
    let mut out = vec![];
    for (id, m) in e.list.iter().filter(|(id, _)| e.enabled(id) && *id != DESIGN) {
        let Ok(m) = m else { continue };
        for a in m["contributes"]["apps"].as_array().into_iter().flatten().filter(|a| (a["kind"] == "terminal") == terminals) {
            let glyph = [&a["icon"], &m["icon"]].into_iter().find_map(|i| i.as_str().and_then(crate::glyph::known)).unwrap_or("box");
            out.push((format!("{id}/{}", a["id"].as_str().unwrap_or_default()), a["name"].as_str().unwrap_or_default().to_owned(), glyph));
        }
    }
    out
}

/// Own (owner request 2026-11-30, BUGS #422: "deixa o fig na loja mesmo, mas quando vc instalar ele parece nativo"):
/// FigCraft is installed from the store like any extension; once it is, the tool bar's Design and the Adicionar row
/// open its card (the old built-in Design card is gone). Its app is not listed again among the extensions' apps.
pub(crate) const DESIGN: &str = "orkestri.figcraft";
pub(crate) fn open_design(app: &mut App, at: Option<(f64, f64)>) {
    if let Some(spec) = enabled_spec(app, &format!("{DESIGN}/figcraft")) {
        open_app(app, DESIGN, &spec, at);
    }
}

/// Opens app `key` from the canvas menu, its card centred at `at`.
pub(crate) fn open_at(app: &mut App, key: &str, at: (f64, f64)) {
    if let Some(spec) = enabled_spec(app, key) {
        open_app(app, key.split_once('/').map_or("", |(e, _)| e), &spec, Some(at));
    }
}

fn permission_text(app: &App, p: &str) -> &'static str {
    match p {
        "process" => pick(app, "executar programas neste computador", "run programs on this computer"),
        "localhost" => pick(app, "abrir um servidor local (127.0.0.1)", "open a local server (127.0.0.1)"),
        "network" => pick(app, "acessar a internet", "reach the internet"),
        _ => pick(app, "ler e gravar arquivos fora da própria pasta", "read and write files outside its folder"),
    }
}

/// Its author, then what it brings.
fn what_of(app: &App, m: &Value) -> String {
    let c = &m["contributes"];
    let parts: Vec<&str> = [("themes", pick(app, "Tema", "Theme")), ("terminalPresets", pick(app, "Presets de terminal", "Terminal presets")),
        ("prompts", "Prompts"), ("apps", "App")].into_iter().filter(|(k, _)| c[*k].as_array().is_some_and(|a| !a.is_empty())).map(|(_, l)| l).collect();
    let kinds: Vec<&str> = m["kinds"].as_array().into_iter().flatten().map(|k| if k == "app" { "App" } else { pick(app, "Contribuições", "Contributions") }).collect();
    let what = if parts.is_empty() { kinds.join(", ") } else { parts.join(", ") };
    // Own (owner request 2026-11-19, BUGS #77): the content's `author` when it names one, else its publisher.
    let by = m["author"].as_str().or(m["publisher"].as_str()).map(|p| app.texts.call("store.by", &[p])).unwrap_or_default();
    [by, what].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// Own (orkestri-releases#1): a theme pack, shown in the store's Temas: an installed manifest that brings themes and no
/// app; an index entry (it carries no `contributes`) that is not an app.
/// ponytail: an index entry that brings only prompts or terminal presets is filed as a theme; add `contributes` keys to
/// the index entries (ext-pack) when the registry has one.
fn is_theme(m: &Value) -> bool {
    let c = &m["contributes"];
    if c.is_object() {
        return c["themes"].as_array().is_some_and(|a| !a.is_empty()) && !c["apps"].as_array().is_some_and(|a| !a.is_empty());
    }
    !m["kinds"].as_array().is_some_and(|k| k.iter().any(|k| k == "app"))
}

/// Own (owner request 2026-11-19, BUGS #62): what a store entry shows as its icon.
enum Icon {
    Glyph(&'static str),
    /// A PNG or SVG file of an installed extension, a `data:` address of an index entry, Orkestri's own picture.
    File(PathBuf),
    Data(String),
    Orkestri,
}

/// The icon of an installed extension: its manifest's `icon` (a package made before that field has its `icon.png`).
fn icon_of(id: &str, m: &Value) -> Icon {
    let named = m["icon"].as_str().unwrap_or("icon.png");
    let file = root().join(id).join(named);
    match crate::glyph::known(named) {
        Some(glyph) => Icon::Glyph(glyph),
        None if file.is_file() => Icon::File(file),
        None => Icon::Glyph("box"),
    }
}

/// The icon of an index entry: a glyph name, or a `data:` address the signed index carries.
fn entry_icon(entry: &Value) -> Icon {
    match entry["icon"].as_str() {
        Some(data) if data.starts_with("data:image/") => Icon::Data(data.to_owned()),
        named => Icon::Glyph(named.and_then(crate::glyph::known).unwrap_or("box")),
    }
}

/// A PNG or SVG as an image of at most 128 px (an icon is painted at 36: sharp up to 3.5 screen pixels per point).
fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    if bytes.starts_with(b"\x89PNG") {
        let img = image::load_from_memory(bytes).ok()?.thumbnail(128, 128).to_rgba8();
        return Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()));
    }
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    let scale = 128.0 / tree.size().width().max(tree.size().height());
    let (w, h) = ((tree.size().width() * scale).ceil() as u32, (tree.size().height() * scale).ceil() as u32);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data()))
}

/// The icon in its 36 px square: the picture with rounded corners, or the glyph on a tile.
fn paint_icon(app: &mut App, ui: &egui::Ui, rect: Rect, icon: &Icon) {
    use base64::Engine as _;
    let key = match icon {
        Icon::Glyph(_) => None,
        Icon::File(p) => Some(p.to_string_lossy().into_owned()),
        Icon::Data(d) => Some(d.clone()),
        Icon::Orkestri => Some("orkestri".to_owned()),
    };
    let texture = key.and_then(|key| {
        let id = Id::NULL.with(("ork-ext-icon", &key));
        if let Some(known) = ui.ctx().data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
            return known;
        }
        let bytes = match icon {
            Icon::File(p) => std::fs::read(p).ok(),
            Icon::Data(d) => d.split_once(";base64,").and_then(|(_, b)| base64::engine::general_purpose::STANDARD.decode(b).ok()),
            _ => Some(include_bytes!("../assets/orkestri-taskbar.png").to_vec()),
        };
        let texture = bytes.as_deref().and_then(decode).map(|img| ui.ctx().load_texture("ork-ext-icon", img, egui::TextureOptions::LINEAR));
        ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    let t = app.theme;
    match texture {
        Some(tex) => {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            ui.painter().add(egui::epaint::RectShape::filled(rect, draw::radius_of(8.0), Color32::WHITE).with_texture(tex.id(), uv));
        }
        None => {
            draw::rounded(ui, rect, 8.0, t.bg_elevated, Stroke::new(1.0, t.border));
            let glyph = if let Icon::Glyph(g) = icon { g } else { "box" };
            app.glyphs.paint(ui, glyph, rect.center() - Vec2::splat(9.0), 18.0, 2.0, t.fg_muted);
        }
    }
}

/// The square of an entry's icon, the gap between its buttons.
const ICON: f32 = 32.0;
const GAP: f32 = 6.0;

/// Where the text and the buttons of an entry whose left is `x` start.
fn column(x: f32) -> f32 {
    x + 8.0 + ICON + 10.0
}

/// Buttons laid in a row from `left`, wrapping before `right` (the sidebar is narrow).
struct Line {
    left: f32,
    right: f32,
    x: f32,
    y: f32,
}

impl Line {
    fn new(left: f32, right: f32, y: f32) -> Line {
        Line { left, right, x: left, y }
    }
    /// The top left of the next control, `w` wide and 23 tall.
    fn next(&mut self, w: f32) -> Pos2 {
        if self.x > self.left && self.x + w > self.right {
            (self.x, self.y) = (self.left, self.y + 23.0 + GAP);
        }
        self.x += w + GAP;
        Pos2::new(self.x - w - GAP, self.y)
    }
    /// The bottom of the last row, or the top less the gap when nothing was placed.
    fn bottom(&self) -> f32 {
        if self.x > self.left { self.y + 23.0 } else { self.y - GAP }
    }
}

/// A settings button (`.ork-settings-button`), next on `line`; answers whether it was pressed.
fn button(app: &App, ui: &egui::Ui, line: &mut Line, text: &str, disabled: bool, id: Id) -> bool {
    let w = draw::width(ui, text, draw::sans(11.0, 600.0)) + 20.0;
    controls::button(app, ui, Rect::from_min_size(line.next(w), Vec2::new(w, 23.0)), text, disabled, id)
}

/// What the entry may do (its permissions), in plain words.
fn can(app: &App, m: &Value) -> Option<String> {
    let asks: Vec<&str> = m["permissions"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|p| permission_text(app, p)).collect();
    (!asks.is_empty()).then(|| format!("{}: {}", pick(app, "Pode", "Can"), asks.join("; ")))
}

/// Whether entry `m` holds what was typed in the store's search (its name, id, author or description).
fn matches(typed: &str, m: &Value) -> bool {
    let typed = typed.trim().to_lowercase();
    typed.is_empty() || ["name", "id", "publisher", "author", "description"].iter().any(|k| m[*k].as_str().is_some_and(|s| s.to_lowercase().contains(&typed)))
}

/// Paints the paper of entry `key` into `slot` (taken before the entry was drawn, so it lies under it): the sidebar's
/// hover paper, kept while it is the entry expanded.
fn paper(app: &App, ui: &egui::Ui, slot: egui::layers::ShapeIdx, rect: Rect, key: &str) {
    let open = app.extensions.expanded.as_deref() == Some(key);
    let hover = ui.ctx().animate_bool_with_time_and_easing(Id::unique(("ork-store-hover", key)), open || ui.rect_contains_pointer(rect), crate::ui::motion::DURATION, crate::ui::motion::ease);
    ui.painter().set(slot, egui::epaint::RectShape::filled(rect, draw::radius_of(6.125), app.theme.sidebar_hover.gamma_multiply(hover)));
}

/// An entry's icon and text from `top` across `x..x + w`: name and version (a chevron says it opens), author and what
/// it brings, its description (one line; whole when it is the entry expanded, with `more` under it), then `status`
/// (a spinner before a line still going on). A press on it expands or folds it. Answers its bottom.
#[allow(clippy::too_many_arguments)]
fn block(app: &mut App, ui: &egui::Ui, x: f32, top: f32, w: f32, key: &str, m: &Value, icon: &Icon, more: &[(String, Color32)], status: &[(String, Color32, bool)]) -> f32 {
    let t = app.theme;
    let open = app.extensions.expanded.as_deref() == Some(key);
    paint_icon(app, ui, Rect::from_min_size(Pos2::new(x + 8.0, top + 8.0), Vec2::splat(ICON)), icon);
    let (left, right) = (column(x), x + w - 8.0);
    let ((font, line), small, chevron) = (crate::ui::type_::BODY_MEDIUM, crate::ui::type_::SMALL.0, crate::ui::icon::SMALL);
    let at = Pos2::new(right - chevron, top + 8.0 + (line - chevron) / 2.0);
    crate::ui::glyph(app, ui, if open { "chevron-down" } else { "chevron-right" }, at, chevron, t.fg_muted);
    let version = m["version"].as_str().unwrap_or_default();
    let room = at.x - 6.0 - left - if version.is_empty() { 0.0 } else { draw::width(ui, version, small) + 6.0 };
    let name = draw::text(ui, left, top + 8.0, line, m["name"].as_str().unwrap_or_default(), font, t.fg, Align2::LEFT_TOP, Some(room.max(0.0)));
    draw::text(ui, left + name + 6.0, top + 10.0, 15.4, version, small, t.fg_muted, Align2::LEFT_TOP, None);
    let width = right - left;
    let mut y = top + 8.0 + line;
    draw::text(ui, left, y, 15.4, &what_of(app, m), small, t.fg_muted, Align2::LEFT_TOP, Some(width));
    y += 15.4;
    if let Some(d) = m["description"].as_str().filter(|d| !d.is_empty()) {
        y += if open {
            crate::ui::lines(ui, left, y, width, 15.4, d, small, t.fg)
        } else {
            draw::text(ui, left, y, 15.4, d, small, t.fg, Align2::LEFT_TOP, Some(width));
            15.4
        };
    }
    // Own (BUGS #77): an entry credited to its author says, expanded, who published (signed) it, and where the author is.
    if let (true, Some(_), Some(p)) = (open, m["author"].as_str(), m["publisher"].as_str()) {
        for line in [app.texts.call("store.publishedBy", &[p]), m["authorUrl"].as_str().unwrap_or_default().to_owned()].into_iter().filter(|l| !l.is_empty()) {
            y += crate::ui::lines(ui, left, y, width, 15.4, &line, small, t.fg_muted);
        }
    }
    for (text, ink) in more.iter().filter(|_| open) {
        y += crate::ui::lines(ui, left, y, width, 15.4, text, small, *ink);
    }
    for (text, ink, spin) in status {
        let indent = if *spin { 16.0 } else { 0.0 };
        if *spin {
            crate::ui::spinner(ui, Pos2::new(left + 6.0, y + 7.7), 12.0, *ink);
        }
        y += crate::ui::lines(ui, left + indent, y, width - indent, 15.4, text, small, *ink);
    }
    let bottom = y.max(top + 8.0 + ICON);
    if ui.interact(Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + w, bottom)), Id::unique(("ork-store-entry", key)), Sense::click()).clicked() {
        app.extensions.expanded = if open { None } else { Some(key.to_owned()) };
    }
    bottom
}

/// Own (owner request 2026-11-19, BUGS #70): the whole store as the sidebar's content while it is open, the canvas
/// beside it (as VS Code's Extensions view): back to the workspaces, the search, install from a file, the two tabs and
/// the list, an entry expanding in place for its details. The index and the packages are read on threads, a spinner
/// showing meanwhile.
pub fn sidebar(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let t = app.theme;
    let tx = app.texts;
    // As the workspaces' top (shell.rs): a row of 32.5 at 12, 9.75 in from the sides, the heading 16 under it.
    let (left, right, row_top) = (rect.left() + 9.75, rect.right() - 9.75, rect.top() + 12.0);
    let back = Rect::from_min_size(Pos2::new(left, row_top), Vec2::splat(32.5));
    if crate::shell::icon_button(app, ui, back, "arrow-left", crate::ui::icon::TOOL, t.icon_softer, tx.get("store.back")).clicked() {
        app.extensions.open = false;
    }
    let file = Rect::from_min_size(Pos2::new(right - 32.5, row_top), Vec2::splat(32.5));
    if crate::shell::icon_button(app, ui, file, "file-archive", crate::ui::icon::TOOL, t.icon_softer, tx.get("store.fromFile")).clicked() && app.extensions.installing.is_none() {
        install_file(app);
    }
    let mut typed = std::mem::take(&mut app.extensions.filter);
    let field = Rect::from_min_max(Pos2::new(back.right() + 6.5, row_top), Pos2::new(file.left() - 6.5, row_top + 32.5));
    crate::shell::search(app, ui, field, &mut typed, tx.get("store.search"), Id::unique("ork-store-search"));
    app.extensions.filter = typed;
    let heading = row_top + 32.5 + 16.0;
    let (font, line) = crate::ui::type_::SIDEBAR_HEADING;
    draw::text(ui, left + 3.25, heading, line, &tx.get("store.title").to_uppercase(), font, t.fg_muted, Align2::LEFT_TOP, None);
    let stores = Rect::from_min_size(Pos2::new(rect.left() + 4.875, heading + line + 8.0), Vec2::new(rect.width() - 9.75, 28.0));
    let names = [pick(app, "Extensões", "Extensions"), pick(app, "Temas", "Themes")];
    if let Some(tab) = crate::ui::tabs(app, ui, Id::unique("ork-store-kind"), stores, &names, app.extensions.themes as usize) {
        app.extensions.themes = tab == 1;
    }
    let tabs = stores.translate(Vec2::new(0.0, 28.0 + 6.0));
    let themes = app.extensions.themes;
    let mine = app.extensions.list.iter().filter(|(_, m)| m.as_ref().is_ok_and(is_theme) == themes).count();
    let count = tx.call("store.installed", &[&mine.to_string()]);
    if let Some(tab) = crate::ui::tabs(app, ui, Id::unique("ork-store-tabs"), tabs, &[count.as_str(), tx.get("store.available")], app.extensions.available as usize) {
        app.extensions.available = tab == 1;
    }
    // Read at once: Disponíveis is ready when chosen, or shows that it is loading.
    if app.extensions.index.is_none() && app.extensions.loading.is_none() {
        load(app);
    }
    let list = Rect::from_min_max(Pos2::new(rect.left() + 4.875, tabs.bottom() + 8.0), Pos2::new(rect.right() - 4.875, rect.bottom()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list).id_salt("ork-store-list"));
    child.set_clip_rect(list.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().id_salt(("ork-store-scroll", app.extensions.available, themes)).auto_shrink(false).show(&mut child, |ui| {
        let origin = ui.cursor().min;
        let (x, w) = (origin.x, list.width());
        let mut y = origin.y;
        if let Some((failure, text)) = app.extensions.message.clone() {
            let ink = if failure { t.destructive } else { t.fg_muted };
            y += crate::ui::lines(ui, x + 8.0, y, w - 16.0, 15.4, &text, crate::ui::type_::SMALL.0, ink) + 8.0;
        }
        update_all(app, ui, x, w, &mut y);
        let shown = if app.extensions.available { available(app, ui, x, w, &mut y) } else { installed(app, ui, x, w, &mut y) };
        if !shown {
            y += crate::ui::lines(ui, x + 8.0, y + 4.0, w - 16.0, 18.2, tx.get("store.noMatch"), crate::ui::type_::BODY.0, t.fg_muted) + 8.0;
        }
        ui.advance_cursor_after_rect(Rect::from_min_max(origin, Pos2::new(origin.x + w, y + 8.0)));
    });
}

/// The index entries newer than what is installed (extensions and themes).
fn updates(app: &App) -> Vec<Value> {
    let Some(Ok(index)) = &app.extensions.index else { return vec![] };
    index["extensions"].as_array().into_iter().flatten().filter(|e| {
        let have = app.extensions.manifest(e["id"].as_str().unwrap_or_default()).and_then(|m| m["version"].as_str());
        have.is_some_and(|v| ork_ext::newer(e["version"].as_str().unwrap_or_default(), v))
    }).cloned().collect()
}

/// Those of `updates` not already waiting for the next start.
fn waiting_updates(app: &App) -> Vec<Value> {
    updates(app).into_iter().filter(|e| !app.extensions.pending.iter().any(|p| e["id"] == p.as_str())).collect()
}

/// Own (owner request 2026-11-30, BUGS #419: "botão de atualizar todas as extensões pra não fazer manualmente"): over
/// both tabs while any update waits, each installed in turn without asking (`offer`).
fn update_all(app: &mut App, ui: &mut egui::Ui, x: f32, w: f32, y: &mut f32) {
    let busy = app.extensions.installing.is_some() || !app.extensions.queue.is_empty();
    let waiting = waiting_updates(app);
    if waiting.is_empty() && !busy {
        return;
    }
    let label = if busy {
        format!("{} ({})", pick(app, "Atualizando…", "Updating…"), app.extensions.queue.len() + 1)
    } else {
        format!("{} ({})", pick(app, "Atualizar todas", "Update all"), waiting.len())
    };
    let r = Rect::from_min_size(Pos2::new(x + 8.0, *y), Vec2::new(w - 16.0, 26.0));
    if controls::button(app, ui, r, &label, busy, Id::unique("ork-ext-update-all")) && !busy {
        app.extensions.message = None;
        app.extensions.queue = waiting;
    }
    *y += 26.0 + 10.0;
}

/// A package that asks for permissions, or is unsigned, waits for the person's yes.
fn ask(app: &mut App, ui: &mut egui::Ui) {
    // Own (BUGS #419): Desinstalar asks first.
    if let Some(id) = app.extensions.removing.clone() {
        let name = app.extensions.manifest(&id).and_then(|m| m["name"].as_str().map(str::to_owned)).unwrap_or_else(|| id.clone());
        let title = format!("{} {name}?", pick(app, "Desinstalar", "Uninstall"));
        let body = pick(app, "O que ela adicionou sai do Orkestri.", "What it added leaves Orkestri.");
        let (go, cancel) = (pick(app, "Desinstalar", "Uninstall"), pick(app, "Cancelar", "Cancel"));
        match crate::ui::confirm(app, ui, Id::unique("ork-extensions-remove"), &title, body, go, cancel) {
            Some(true) => {
                app.extensions.removing = None;
                uninstall(app, &id);
            }
            Some(false) => app.extensions.removing = None,
            None => {}
        }
        return;
    }
    let Some((staged, signed)) = &app.extensions.asking else { return };
    let m = &staged.manifest;
    let asks: Vec<&str> = m["permissions"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|p| permission_text(app, p)).collect();
    let mut body = if asks.is_empty() { String::new() } else { format!("{} {}. ", pick(app, "Esta extensão pode", "This extension can"), asks.join("; ")) };
    body += &if *signed {
        format!("{} {}.", pick(app, "Assinada por", "Signed by"), m["publisher"].as_str().unwrap_or_default())
    } else {
        pick(app, "Pacote sem assinatura: instale só se confiar em quem o enviou.", "Unsigned package: install it only if you trust who sent it.").to_owned()
    };
    let title = format!("{} {} {}?", pick(app, "Instalar", "Install"), m["name"].as_str().unwrap_or_default(), m["version"].as_str().unwrap_or_default());
    let (go, cancel) = (pick(app, "Instalar", "Install"), pick(app, "Cancelar", "Cancel"));
    match crate::ui::confirm(app, ui, Id::unique("ork-extensions-ask"), &title, &body, go, cancel) {
        Some(true) => {
            let (staged, _) = app.extensions.asking.take().unwrap();
            commit(app, staged);
        }
        Some(false) => app.extensions.asking = None,
        None => {}
    }
}

/// Own (owner request 2026-11-19, BUGS #62): Orkestri's own features as the first entry, Orkestri Essentials: the
/// essentials always on and, expanded, a switch per optional module (modules.rs `switches`).
fn essentials(app: &mut App, ui: &mut egui::Ui, x: f32, w: f32, y: &mut f32) -> bool {
    let tx = app.texts;
    let always: Vec<&str> = crate::modules::ESSENTIALS.iter().map(|id| tx.get(&format!("modules.{id}"))).collect();
    let m = json!({ "name": tx.get("store.essentials"), "publisher": "Orkestri", "description": tx.call("store.essentialsAbout", &[&always.join(", ")]) });
    if !matches(&app.extensions.filter, &m) {
        return false;
    }
    let (slot, top) = (ui.painter().add(egui::Shape::Noop), *y);
    let mut bottom = block(app, ui, x, top, w, "orkestri", &m, &Icon::Orkestri, &[], &[]);
    if app.extensions.expanded.as_deref() == Some("orkestri") {
        let mut f = Flow::new(x + 8.0, x + w - 8.0, bottom + GAP);
        crate::modules::switches(app, ui, &mut f);
        voice_pack(app, ui, &mut f);
        bottom = f.y;
    }
    *y = bottom + 8.0;
    paper(app, ui, slot, Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + w, *y)), "orkestri");
    *y += 2.0;
    true
}

/// Own (owner request 2026-11-24, BUGS #223): the voice pack (dictation and spoken replies, voice.rs) as an entry of the
/// essentials: its size on disk, Remover; or Baixar while it is not there (the microphone downloads it too).
fn voice_pack(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    use crate::ui::{Ctl, Out, row};
    let english = app.texts.english;
    // The size is read once every few seconds (a walk of its folder).
    let key = egui::Id::NULL.with("ork-voice-size");
    let now = ui.input(|i| i.time);
    let size = match ui.data(|d| d.get_temp::<(f64, u64)>(key)) {
        Some((at, size)) if now - at < 5.0 => size,
        _ => {
            let size = crate::voice::size_on_disk();
            ui.data_mut(|d| d.insert_temp(key, (now, size)));
            size
        }
    };
    let ready = crate::voice::ready();
    let label = if english { "Voice pack (dictation and spoken replies)" } else { "Pacote de voz (ditado e leitura em voz alta)" };
    let hint = if ready {
        format!("{} {} MB", if english { "Installed:" } else { "Instalado:" }, size / 1_000_000)
    } else if size > 0 {
        format!("{} {} MB", if english { "Incomplete:" } else { "Incompleto:" }, size / 1_000_000)
    } else {
        format!("{} {} MB {}", if english { "Not installed: about" } else { "Não instalado: cerca de" }, crate::voice::SIZE_MB, if english { "when the microphone is first used" } else { "quando o microfone for usado" })
    };
    let (text, removing) = if size > 0 { (if english { "Remove" } else { "Remover" }, true) } else { (if english { "Download" } else { "Baixar" }, false) };
    if let Some(Out::Click) = row(app, ui, f, label, Some(&hint), false, vec![Ctl::Button { text, disabled: false }]).pop() {
        if removing {
            let _ = crate::voice::remove();
        } else {
            crate::voice::download(ui.ctx());
        }
        ui.data_mut(|d| d.remove::<(f64, u64)>(key));
    }
}

/// Own (owner request 2026-11-19, BUGS #71): the theme center (themes.rs) as an entry of Orkestri's, with its Abrir.
fn theme_center(app: &mut App, ui: &mut egui::Ui, x: f32, w: f32, y: &mut f32) -> bool {
    let tx = app.texts;
    let m = json!({ "name": tx.get("themes.center"), "publisher": "Orkestri", "description": tx.get("themes.centerHint") });
    if !matches(&app.extensions.filter, &m) {
        return false;
    }
    let (slot, top) = (ui.painter().add(egui::Shape::Noop), *y);
    let bottom = block(app, ui, x, top, w, "orkestri.themes", &m, &Icon::Glyph("palette"), &[], &[]);
    let mut line = Line::new(column(x), x + w - 8.0, bottom + GAP);
    if button(app, ui, &mut line, tx.get("themes.open"), false, Id::unique("ork-store-themes")) {
        crate::themes::open(app);
    }
    *y = line.bottom() + 8.0;
    paper(app, ui, slot, Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + w, *y)), "orkestri.themes");
    *y += 2.0;
    true
}

/// Tab Instaladas: Orkestri Essentials, the theme center, then each extension under `<profile>\extensions\` with its
/// switch and the actions of what it brings (expanded: Desinstalar). Answers whether it listed anything.
fn installed(app: &mut App, ui: &mut egui::Ui, x: f32, w: f32, y: &mut f32) -> bool {
    let t = app.theme;
    let themes = app.extensions.themes;
    let mut shown = if themes { theme_center(app, ui, x, w, y) } else { essentials(app, ui, x, w, y) };
    let mine: Vec<_> = app.extensions.list.iter().filter(|(_, m)| m.as_ref().is_ok_and(is_theme) == themes).cloned().collect();
    if mine.is_empty() && app.extensions.filter.trim().is_empty() {
        let none = if themes { pick(app, "Nenhum tema instalado. Veja os disponíveis.", "No theme installed. See the available ones.") } else { pick(app, "Nenhuma extensão instalada. Veja as disponíveis.", "No extension installed. See the available ones.") };
        *y += crate::ui::lines(ui, x + 8.0, *y + 4.0, w - 16.0, 18.2, none, crate::ui::type_::BODY.0, t.fg_muted) + 12.0;
    }
    let theme_now = app.store.state.preferences["appTheme"].as_str().unwrap_or_default().to_owned();
    for (name, manifest) in mine {
        let (m, broken) = match manifest {
            Ok(m) => (m, None),
            Err(e) => (json!({ "id": name, "name": name }), Some(e)),
        };
        if !matches(&app.extensions.filter, &m) {
            continue;
        }
        shown = true;
        let on = app.extensions.enabled(&name);
        let mut status: Vec<(String, Color32, bool)> = broken.iter().map(|e| (e.clone(), t.destructive, false)).collect();
        // Own (BUGS #65, #88): its programs being prepared (each download, each setup step), or why that failed.
        let (prep, failed, _) = prep_status(app, &name, m["name"].as_str().unwrap_or_default());
        status.extend(prep);
        let more: Vec<(String, Color32)> = can(app, &m).map(|c| (c, t.warning)).into_iter().collect();
        let (slot, top) = (ui.painter().add(egui::Shape::Noop), *y);
        let bottom = block(app, ui, x, top, w, &name, &m, &icon_of(&name, &m), &more, &status);
        let open = app.extensions.expanded.as_deref() == Some(name.as_str());
        let mut line = Line::new(column(x), x + w - 8.0, bottom + GAP);
        if broken.is_none() {
            let at = line.next(38.0) + Vec2::new(0.0, 0.5);
            if let Out::Toggle(v) = controls::switch(app, ui, Rect::from_min_size(at, Vec2::new(38.0, 22.0)), on, false, Id::unique(("ork-ext-on", &name))) {
                set_enabled(app, &name, v);
                return true;
            }
        }
        if fix_buttons(app, ui, &mut line, &name, failed) {
            return true;
        }
        if on && broken.is_none() {
            // The actions of what it brings: use a theme, open an app (and stop it).
            for th in m["contributes"]["themes"].as_array().cloned().unwrap_or_default() {
                let key = format!("{name}/{}", th["id"].as_str().unwrap_or_default());
                let using = theme_now == key;
                let label = if using { format!("{} ✓", pick(app, "Tema em uso", "Theme in use")) } else { format!("{} {}", pick(app, "Usar tema", "Use theme"), th["label"].as_str().unwrap_or_default()) };
                if button(app, ui, &mut line, &label, false, Id::unique(("ork-ext-theme", &key))) {
                    use_theme(app, (!using).then_some(key.as_str()));
                }
            }
            // Own (owner request 2026-12-16, BUGS #565): a .ipynb is imported here, on Jupyter's entry, not from the canvas's menu.
            let cells = m["contributes"]["cards"].as_array().is_some_and(|c| c.iter().any(|c| c["kind"] == "notebookCell"));
            if cells && button(app, ui, &mut line, app.texts.get("notebook.import"), false, Id::unique(("ork-ext-ipynb", &name))) {
                match app.active_id().map(str::to_owned).and_then(|id| app.store.state.workspaces.iter().find(|w| w["id"] == id.as_str()).cloned()) {
                    Some(ws) => {
                        let (x, y) = place(&ws, None, (0.0, 0.0));
                        crate::cards::notebook_cell::import(app, ui, ws["id"].as_str().unwrap_or_default(), (x + 260.0, y + 160.0));
                    }
                    None => app.extensions.message = Some((true, pick(app, "Abra uma área de trabalho primeiro.", "Open a workspace first.").into())),
                }
            }
            for spec in m["contributes"]["apps"].as_array().cloned().unwrap_or_default() {
                let key = format!("{name}/{}", spec["id"].as_str().unwrap_or_default());
                let mut windows = app.extensions.windows.values().filter(|w| w.app == key);
                let starting = app.extensions.starting.iter().any(|(k, ..)| *k == key) || windows.clone().any(AppWindow::starting);
                let running = app.extensions.running.get(&key).is_some_and(ork_ext::Running::alive) || windows.any(AppWindow::alive);
                let label = if starting { pick(app, "Iniciando…", "Starting…").to_owned() } else { format!("{} {}", pick(app, "Abrir", "Open"), spec["name"].as_str().unwrap_or_default()) };
                if button(app, ui, &mut line, &label, starting, Id::unique(("ork-ext-open", &key))) {
                    open_app(app, &name, &spec, None);
                }
                if running && button(app, ui, &mut line, pick(app, "Parar", "Stop"), false, Id::unique(("ork-ext-stop", &key))) {
                    app.extensions.running.remove(&key);
                    app.extensions.windows.retain(|_, w| w.app != key);
                }
            }
        }
        if (open || broken.is_some()) && button(app, ui, &mut line, pick(app, "Desinstalar", "Uninstall"), false, Id::unique(("ork-ext-remove", &name))) {
            app.extensions.removing = Some(name.clone());
            return true;
        }
        *y = line.bottom() + 8.0;
        paper(app, ui, slot, Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + w, *y)), &name);
        *y += 2.0;
    }
    shown
}

/// Tab Disponíveis: what the index offers (Instalar / Atualizar, a spinner while one installs), a spinner while the
/// index is read, then the index itself (a path or an address; the public registry by default). Answers whether it
/// listed anything.
fn available(app: &mut App, ui: &mut egui::Ui, x: f32, w: f32, y: &mut f32) -> bool {
    let t = app.theme;
    let (small, body) = (crate::ui::type_::SMALL.0, crate::ui::type_::BODY);
    let mut shown = true;
    match app.extensions.index.clone() {
        _ if app.extensions.loading.is_some() => {
            crate::ui::spinner(ui, Pos2::new(x + 16.0, *y + 8.0 + body.1 / 2.0), 16.0, t.fg_muted);
            draw::text(ui, x + 32.0, *y + 8.0, body.1, app.texts.get("store.loading"), body.0, t.fg_muted, Align2::LEFT_TOP, None);
            *y += 8.0 + body.1 + 8.0;
        }
        Some(Err(e)) => *y += crate::ui::lines(ui, x + 8.0, *y, w - 16.0, 15.4, &e, small, t.destructive) + 8.0,
        Some(Ok(index)) => {
            shown = false;
            let busy = app.extensions.installing.as_ref().map(|(id, _)| id.clone());
            for entry in index["extensions"].as_array().cloned().unwrap_or_default() {
                // Own (BUGS #401): FigCraft is Orkestri's Design, not an extension to pick.
                if !matches(&app.extensions.filter, &entry) || is_theme(&entry) != app.extensions.themes {
                    continue;
                }
                shown = true;
                let id = entry["id"].as_str().unwrap_or_default().to_owned();
                let have = app.extensions.manifest(&id).map(|m| m["version"].as_str().unwrap_or_default().to_owned());
                let action = match &have {
                    None => Some(pick(app, "Instalar", "Install")),
                    Some(v) if ork_ext::newer(entry["version"].as_str().unwrap_or_default(), v) => Some(pick(app, "Atualizar", "Update")),
                    Some(_) => None,
                };
                let signed = index["publishers"][entry["publisher"].as_str().unwrap_or_default()]["key"].is_string();
                let mut more: Vec<(String, Color32)> = can(app, &entry).map(|c| (c, t.warning)).into_iter().collect();
                more.push(if signed { (pick(app, "Assinada pelo publicador", "Signed by its publisher").into(), t.success) } else { (pick(app, "Sem assinatura", "Unsigned").into(), t.warning) });
                let installing = busy.as_deref() == Some(id.as_str());
                // Own (BUGS #88): one progress on the entry: the package, then its apps' preparation; "Instalada" only
                // once that has ended well (Tentar de novo when it failed, Reiniciar Orkestri when its update waits).
                let (prep, failed, going) = prep_status(app, &id, entry["name"].as_str().unwrap_or_default());
                let status = if installing { vec![(app.texts.get("store.installing").to_owned(), t.fg_muted, true)] } else { prep };
                let (slot, top) = (ui.painter().add(egui::Shape::Noop), *y);
                let bottom = block(app, ui, x, top, w, &id, &entry, &entry_icon(&entry), &more, &status);
                let mut line = Line::new(column(x), x + w - 8.0, bottom + GAP);
                if fix_buttons(app, ui, &mut line, &id, failed) {
                    return true;
                }
                let waits = failed || going || app.extensions.pending.contains(&id);
                match action {
                    _ if waits => {}
                    Some(label) if !installing => {
                        if button(app, ui, &mut line, label, busy.is_some(), Id::unique(("ork-ext-install", &id))) {
                            install_entry(app, &entry);
                        }
                    }
                    Some(_) => {}
                    None => {
                        let label = pick(app, "Instalada", "Installed");
                        let at = line.next(draw::width(ui, label, small));
                        draw::text(ui, at.x, at.y + 3.8, 15.4, label, small, t.fg_muted, Align2::LEFT_TOP, None);
                    }
                }
                *y = line.bottom() + 8.0;
                paper(app, ui, slot, Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + w, *y)), &id);
                *y += 2.0;
            }
        }
        None => {}
    }
    // The index: a path or an address, read again with Carregar (or Enter).
    *y += 8.0;
    let (font, line) = crate::ui::type_::SECTION;
    draw::text(ui, x + 8.0, *y, line, &app.texts.get("store.index").to_uppercase(), font, t.fg_muted, Align2::LEFT_TOP, None);
    *y += line + 6.0;
    let label = pick(app, "Carregar", "Load");
    let bw = draw::width(ui, label, draw::sans(11.0, 600.0)) + 20.0;
    let field = Rect::from_min_size(Pos2::new(x + 8.0, *y), Vec2::new(w - 16.0 - bw - GAP, 26.0));
    let placeholder = pick(app, "Caminho ou endereço de um index.json", "Path or address of an index.json");
    let mut source = std::mem::take(&mut app.extensions.source);
    let typed = controls::input(app, ui, field, &mut source, placeholder, Id::unique("ork-ext-source"), 2000);
    app.extensions.source = source;
    let enter = typed.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    let off = app.extensions.source.trim().is_empty() || app.extensions.loading.is_some();
    let load_at = Rect::from_min_size(Pos2::new(field.right() + GAP, *y + 1.5), Vec2::new(bw, 23.0));
    if (controls::button(app, ui, load_at, label, off, Id::unique("ork-ext-load")) || enter) && !off {
        app.extensions.state["index"] = json!(app.extensions.source.trim());
        app.extensions.save();
        load(app);
    }
    *y += 26.0;
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_themes_store_takes_theme_packs_only() {
        assert!(is_theme(&json!({ "kinds": ["contributions"], "contributes": { "themes": [{ "id": "a" }] } })));
        assert!(!is_theme(&json!({ "kinds": ["contributions"], "contributes": { "prompts": [{ "id": "p" }] } })));
        assert!(!is_theme(&json!({ "kinds": ["app", "contributions"], "contributes": { "themes": [{}], "apps": [{}] } })));
        assert!(is_theme(&json!({ "id": "orkestri.sepia", "kinds": ["contributions"] })), "an index entry");
        assert!(!is_theme(&json!({ "id": "orkestri.zed", "kinds": ["app"] })));
    }

    // BUGS #101: Warp opened in Orkestri's folder while the workspace was C:/_Formify: a terminal takes the workspace's
    // folder, by its arguments, a variable or its working folder, and every terminal's sub-bar can change it.
    #[test]
    fn a_terminal_starts_on_the_workspaces_folder() {
        let mut warp = json!({ "kind": "terminal", "command": "${appPath}/warp-oss.exe",
            "env": { "WARP_DATA_ROOT": "${instancePath}/warp", "WARP_INITIAL_WORKING_DIR": "${folder}" } });
        let mut other = json!({ "kind": "terminal", "args": ["--working-directory", "${folder}"], "cwd": "${folder}\\src" });
        fill_folder(&mut warp, "C:/_Formify");
        fill_folder(&mut other, "C:/_Formify");
        assert_eq!(warp["env"], json!({ "WARP_DATA_ROOT": "${instancePath}/warp", "WARP_INITIAL_WORKING_DIR": "C:/_Formify" }));
        assert_eq!((other["args"].clone(), other["cwd"].clone()), (json!(["--working-directory", "C:/_Formify"]), json!("C:/_Formify\\src")));
        assert!(takes_folder(&json!({ "kind": "terminal", "command": "x.exe" })), "Mudar pasta on every terminal");
        assert!(takes_folder(&json!({ "env": { "START": "${folder}" } })) && !takes_folder(&json!({ "command": "x.exe" })));
    }

    // BUGS #117: a web app whose path names `${card}` (draw.io) gets an address per card: its id, its folder encoded
    // for a URL, the app's theme; any other address (n8n's) is left as it is.
    #[test]
    fn a_page_per_card_carries_the_card_its_folder_and_the_theme() {
        let url = "http://127.0.0.1:5000/orkestri/open?t=abc&card=${card}&folder=${folder}&theme=${theme}";
        assert_eq!(per_card(url, "n-1", "C:\\Meus projetos\\ação", true),
            "http://127.0.0.1:5000/orkestri/open?t=abc&card=n-1&folder=C%3A%5CMeus%20projetos%5Ca%C3%A7%C3%A3o&theme=dark");
        assert!(per_card(url, "n-1", "C:/x", false).ends_with("folder=C%3A%2Fx&theme=light"));
        assert_eq!(per_card("http://127.0.0.1:5000/orkestri/login?token=abc", "n-1", "C:/x", true), "http://127.0.0.1:5000/orkestri/login?token=abc");
    }

    // BUGS #90: only a card's `path` is a folder of the package; a web app's is the address its card opens (n8n's).
    #[test]
    fn only_a_cards_path_is_a_folder_of_the_package() {
        let dir = std::env::temp_dir().join(format!("ork-packaged-{}", ork_core::random_uuid()));
        std::fs::create_dir_all(dir.join("python")).unwrap();
        let n8n = json!({ "id": "n8n", "command": "${appPath}/node.exe", "path": "/orkestri/login?token=${token}" });
        assert!(packaged(&dir, &n8n, false).is_none(), "a web app is prepared as before");
        assert_eq!(packaged(&dir, &json!({ "id": "k", "kind": "notebookCell", "path": "python" }), true), Some(Ok(Some(dir.join("python")))));
        assert!(packaged(&dir, &json!({ "id": "k", "kind": "notebookCell", "path": "gone" }), true).is_some_and(|r| r.is_err()));
        assert!(packaged(&dir, &json!({ "id": "k", "kind": "notebookCell" }), true).is_none(), "a card with a download");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // BUGS #88: every state the store and a card say of a preparation has its text, in both languages (a missing or
    // unported text panics): going (each download, unpacking, each step), failed (a reason holding `${`, as npm's
    // output may), missing (the card's Preparar), and an update waiting for a restart.
    #[test]
    fn every_preparation_state_has_its_text() {
        let spec = json!({ "name": "Zed", "download": [{ "size": 60 << 20 }, { "size": 4 << 20 }], "setup": [{}, {}] });
        for texts in [Texts { english: false }, Texts { english: true }] {
            let prep = |failed: Option<&str>| Prep { spec: spec.clone(), progress: Default::default(), done_text: None, answer: None, failed: failed.map(str::to_owned) };
            let going = prep(None);
            going.progress.got.store(12 << 20, Relaxed);
            going.progress.file.store(1, Relaxed);
            let (line, bar) = progress_line(texts, "Zed", &spec, &going.progress);
            assert!(line.contains("Zed (1 / 2)") && line.contains("12 / 64 MB") && bar.is_some(), "{line}");
            going.progress.got.store(64 << 20, Relaxed);
            assert!(prep_line(texts, "Zed", &going).0.contains("Zed…"), "unpacking");
            going.progress.step.store(2, Relaxed);
            let (line, failed) = prep_line(texts, "Zed", &going);
            assert!(line.contains("2") && !failed && progress_line(texts, "Zed", &spec, &going.progress).1.is_none(), "{line}");
            let (line, failed) = prep_line(texts, "n8n", &prep(Some("npm ERR! ${x} missing")));
            assert!(failed && line.contains("n8n") && line.ends_with("npm ERR! ${x} missing"), "{line}");
            assert!(texts.call("apps.unprepared", &["WezTerm"]).starts_with("WezTerm "));
            for key in ["apps.prepare", "apps.retry", "store.restartNeeded", "store.restart", "store.installing"] {
                assert!(!texts.get(key).is_empty(), "{key}");
            }
        }
    }
}
