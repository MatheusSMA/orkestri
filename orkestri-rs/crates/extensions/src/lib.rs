//! Own (owner request 2026-11-19, ROADMAP item 3): extensions as `docs/store.md` designs them. The manifest rules,
//! what is installed under `<profile>\extensions\<id>\`, a package (zip) checked against its index entry and installed,
//! and the local program of an "app" extension: started in a job object (its whole tree ends with it, or with Orkestri),
//! ready once its port answers HTTP.
use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey, Verifier, VerifyingKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

pub const MANIFEST: &str = "orkestri-extension.json";
/// A package bigger than this is refused before it is opened; one that unpacks to more than `MAX_UNPACKED` too.
pub const MAX_PACKAGE: u64 = 50 << 20;
pub const MAX_UNPACKED: u64 = 200 << 20;
/// An agent manual (`agents.manual`) is short: every agent gets it in its skill.
pub const MAX_MANUAL: usize = 4096;
pub const KINDS: [&str; 3] = ["contributions", "app", "plugin"];
pub const PERMISSIONS: [&str; 4] = ["process", "localhost", "network", "files"];
/// Own (owner decision 2026-11-19, BUGS #86): the built-in card kinds an extension unlocks (`contributes.cards`): Orkestri
/// draws them, the extension brings what they run on (the notebook cells: a Python with ipykernel).
/// Own (owner request 2026-11-20, BUGS #110): and the blocks of a service (n8n's nodes).
pub const CARDS: &[&str] = &[
    "notebookCell",
    "serviceBlock",
    // Own (owner request 2026-11-26): Docker's containers in a card the app draws (orkestri.docker 2.0.0), its controller
    // the package's.
    "docker",
    // Own (owner verdict 2026-11-26 on SSH 1.0.0): a remote computer, typed by its address (orkestri.ssh 2.0.0).
    "ssh",
    // Own (owner request 2026-11-27, BUGS #359): dictation by another program (orkestri.handy): its `controller` is the
    // program the microphone button toggles.
    "dictation",
    // Own (owner request 2026-11-27, BUGS #370): music players (orkestri.music): Orkestri's own, nothing to run.
    "music",
    // Own (owner request 2026-11-29, BUGS #395): the token meter over each terminal (orkestri.token-meter).
    "tokenMeter",
    // Own (owner request 2026-11-29, BUGS #403: "uptime é extensão, não nativo"): the Uptime card (orkestri.uptime).
    "uptime",
    // Own (owner request 2026-12-09, BUGS #537): Servo as a portal's engine (orkestri.servo): its `controller` is the
    // program that draws the pages (servo-host).
    "portalEngine",
];
/// The colour tokens a theme may set: the fields of the app's `Theme` (DESIGN.md, "Colours").
pub const THEME_TOKENS: &[&str] = &[
    "background", "canvas_bg", "grid_line", "bg", "bg_elevated", "bg_hover", "bg_active", "fg", "fg_muted", "fg_subtle", "border",
    "border_strong", "accent", "accent_soft", "accent_text", "destructive", "warning", "success", "sidebar_bg", "sidebar_fg",
    "sidebar_hover", "sidebar_active", "sidebar_border", "rope", "link_active", "terminal_paper", "card_rim", "note_paper",
    "note_ink", "glass_rgb", "glass_highlight", "icon", "icon_soft", "icon_softer", "paper",
];
/// Own (owner request 2026-11-20, BUGS #118): the animated backdrops the app draws itself, by the id a theme names
/// (`backdrop: { "template": id }`); the app's crates/app/src/backdrop/templates.rs draws each.
/// Own (BUGS #134): smoke and fog are drawn as a small texture (the app's backdrop/smoke.rs).
pub const BACKDROP_TEMPLATES: [&str; 11] = ["drift", "bokeh", "aurora", "stars", "rain", "waves", "pulse", "ripples", "glow", "smoke", "fog"];
/// The files a theme's backdrop may be, and how large one may be.
pub const BACKDROP_FILES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "mp4"];
pub const MAX_BACKDROP: u64 = 20 << 20;

type R<T> = Result<T, String>;

/// A new id (a v4 uuid), for a card made for an app.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn version(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.split('.').map(|p| p.parse::<u64>().ok());
    let out = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(out)
}

/// Whether version `a` is newer than `b` (both x.y.z; anything else is never newer).
pub fn newer(a: &str, b: &str) -> bool {
    matches!((version(a), version(b)), (Some(a), Some(b)) if a > b)
}

fn word(w: &str) -> bool {
    !w.is_empty() && w.len() <= 40 && !w.starts_with('-') && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// An extension id: `publisher.name`, each part lower case letters, digits and dashes.
pub fn valid_id(id: &str) -> bool {
    id.split_once('.').is_some_and(|(p, n)| word(p) && word(n))
}

fn color(c: &str) -> bool {
    c.strip_prefix('#').is_some_and(|h| [3, 4, 6, 8].contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A path written in a manifest: relative, inside the extension's folder.
fn inside(dir: &Path, rel: &str) -> R<PathBuf> {
    let p = Path::new(rel);
    if rel.is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("path {rel:?} must stay inside the extension"));
    }
    Ok(dir.join(p))
}

/// Own (owner request 2026-11-20, BUGS #118): a theme's backdrop, `{ template | file, fit, dim, blur, grid }`: a
/// template the app draws, or a picture or video of the package (BACKDROP_FILES, MAX_BACKDROP at most).
fn backdrop(dir: &Path, b: &Value) -> R<()> {
    let o = b.as_object().ok_or("must be an object")?;
    if let Some(k) = o.keys().find(|k| !["template", "file", "fit", "dim", "blur", "grid"].contains(&k.as_str())) {
        return Err(format!("unknown key {k:?}"));
    }
    match (o.get("template"), o.get("file")) {
        (Some(t), None) if t.as_str().is_some_and(|t| BACKDROP_TEMPLATES.contains(&t)) => {}
        (Some(t), None) => return Err(format!("unknown template {t} (one of {})", BACKDROP_TEMPLATES.join(", "))),
        (None, Some(f)) => {
            let rel = f.as_str().ok_or("file must be a text")?;
            let ext = Path::new(rel).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !BACKDROP_FILES.contains(&ext.as_str()) {
                return Err(format!("file must be one of {}", BACKDROP_FILES.join(", ")));
            }
            let size = fs::metadata(inside(dir, rel)?).map_err(|_| format!("{rel} is missing"))?.len();
            if size > MAX_BACKDROP {
                return Err(format!("{rel} is larger than {} MB", MAX_BACKDROP >> 20));
            }
        }
        _ => return Err("needs a template or a file, not both".into()),
    }
    if o.get("fit").is_some_and(|f| !["cover", "contain", "stretch"].contains(&f.as_str().unwrap_or_default())) {
        return Err("fit must be cover, contain or stretch".into());
    }
    for (k, max) in [("dim", 1.0), ("blur", 40.0)] {
        if o.get(k).is_some_and(|v| !v.as_f64().is_some_and(|v| (0.0..=max).contains(&v))) {
            return Err(format!("{k} must be a number from 0 to {max}"));
        }
    }
    if o.get("grid").is_some_and(|g| !g.is_boolean()) {
        return Err("grid must be true or false".into());
    }
    Ok(())
}

/// Own (owner request 2026-11-22, BUGS #144): how a theme's connections move: the way, the curve and the time, each optional.
fn link_animation(a: &Value) -> R<()> {
    let o = a.as_object().ok_or("must be an object")?;
    if let Some(k) = o.keys().find(|k| !["style", "curve", "ms"].contains(&k.as_str())) {
        return Err(format!("unknown key {k:?}"));
    }
    for (k, ok) in [("style", ["pulse", "dot", "glow", "normal"].as_slice()), ("curve", ["ease", "out", "linear"].as_slice())] {
        if o.get(k).is_some_and(|v| !ok.contains(&v.as_str().unwrap_or_default())) {
            return Err(format!("{k} must be one of {}", ok.join(", ")));
        }
    }
    if o.get("ms").is_some_and(|v| !v.as_f64().is_some_and(|v| (200.0..=3000.0).contains(&v))) {
        return Err("ms must be a number from 200 to 3000".into());
    }
    Ok(())
}

/// The manifest rules (the registry's CI runs the same ones). `dir` is the unpacked extension (files it names must exist).
pub fn validate(m: &Value, app_version: &str, dir: &Path) -> R<()> {
    let s = |k: &str| m[k].as_str().unwrap_or_default();
    let id = s("id");
    let Some((publisher, _)) = id.split_once('.').filter(|_| valid_id(id)) else { return Err(format!("invalid id {id:?} (publisher.name)")) };
    if s("publisher") != publisher {
        return Err("publisher must be the first part of the id".into());
    }
    if s("name").trim().is_empty() || s("name").len() > 100 {
        return Err("name must have 1 to 100 characters".into());
    }
    version(s("version")).ok_or("version must be x.y.z")?;
    if let Some(min) = m.get("minAppVersion") {
        let min = min.as_str().filter(|v| version(v).is_some()).ok_or("minAppVersion must be x.y.z")?;
        if newer(min, app_version) {
            return Err(format!("needs Orkestri {min} or later"));
        }
    }
    // Own (owner request 2026-11-19, BUGS #77): who made the content (a theme's colours, a port of someone's work), shown
    // as its author; the publisher still signs it.
    if m.get("author").is_some_and(|a| !a.as_str().is_some_and(|a| !a.trim().is_empty() && a.len() <= 100)) {
        return Err("author must have 1 to 100 characters".into());
    }
    if m.get("authorUrl").is_some_and(|u| !u.as_str().is_some_and(|u| u.starts_with("https://") && u.len() <= 2000)) {
        return Err("authorUrl must be an https address".into());
    }
    let list = |k: &str, allowed: &[&str]| -> R<Vec<String>> {
        let items = m.get(k).map_or(Some(vec![]), |v| v.as_array().map(|a| a.iter().map(|i| i.as_str().unwrap_or("?").to_owned()).collect()));
        let items = items.ok_or(format!("{k} must be a list"))?;
        match items.iter().find(|i| !allowed.contains(&i.as_str())) {
            Some(bad) => Err(format!("unknown {k} entry {bad:?}")),
            None => Ok(items),
        }
    };
    // Own (owner request 2026-11-19, BUGS #63): whether it works with the agents (false), and if it does, the manual
    // they are given (a file of the extension, `skills.rs` appends it to the agents' skill). The registry requires the key.
    match m.get("agents") {
        None | Some(Value::Bool(false)) => {}
        Some(a) if a.as_object().is_some_and(|o| o.len() == 1) && a["manual"].is_string() => {
            let text = fs::read(inside(dir, a["manual"].as_str().unwrap())?).map_err(|_| "agents.manual is missing".to_owned())?;
            if text.len() > MAX_MANUAL || String::from_utf8(text).is_err() {
                return Err(format!("agents.manual must be UTF-8 text up to {MAX_MANUAL} bytes"));
            }
        }
        Some(_) => return Err("agents must be false or { \"manual\": \"<file>\" }".into()),
    }
    let kinds = list("kinds", &KINDS)?;
    let permissions = list("permissions", &PERMISSIONS)?;
    if kinds.is_empty() {
        return Err("kinds must name at least one kind".into());
    }
    if kinds.iter().any(|k| k == "plugin") {
        return Err("plugin extensions (WebAssembly) are not supported by this version".into());
    }
    // Own (owner request 2026-11-19, BUGS #64): optional here, so a package made before it stays valid; the registry
    // requires it.
    if let Some(icon) = m.get("icon") {
        icon_file(dir, icon.as_str().ok_or("icon must be a text")?)?;
    }
    let contributes = m.get("contributes").map_or(Some(&serde_json::Map::new()), Value::as_object).ok_or("contributes must be an object")?.clone();
    for (key, items) in &contributes {
        if !["themes", "terminalPresets", "prompts", "apps", "cards"].contains(&key.as_str()) {
            return Err(format!("contributes.{key} is not supported by this version"));
        }
        let items = items.as_array().ok_or(format!("contributes.{key} must be a list"))?;
        let kind = if key == "apps" || key == "cards" { "app" } else { "contributions" };
        if !kinds.iter().any(|k| k == kind) {
            return Err(format!("contributes.{key} needs the kind {kind:?}"));
        }
        for item in items {
            let t = |k: &str| item[k].as_str().unwrap_or_default();
            let short = |k: &str, max: usize| if t(k).trim().is_empty() || t(k).len() > max { Err(format!("contributes.{key}: {k} must have 1 to {max} characters")) } else { Ok(()) };
            let named = |k: &str| if word(t(k)) { Ok(()) } else { Err(format!("contributes.{key}: invalid {k} {:?}", t(k))) };
            let has = |p: &str| permissions.iter().any(|x| x == p);
            match key.as_str() {
                "themes" => {
                    named("id")?;
                    short("label", 100)?;
                    if !["light", "dark"].contains(&t("base")) {
                        return Err("contributes.themes: base must be light or dark".into());
                    }
                    let colors = item["colors"].as_object().ok_or("contributes.themes: colors must be an object")?;
                    for (token, value) in colors {
                        if !THEME_TOKENS.contains(&token.as_str()) {
                            return Err(format!("contributes.themes: unknown token {token:?}"));
                        }
                        if !value.as_str().is_some_and(color) {
                            return Err(format!("contributes.themes: {token} must be #rgb, #rgba, #rrggbb or #rrggbbaa"));
                        }
                    }
                    for key in ["backdrop", "terminalBackdrop"] {
                        if let Some(b) = item.get(key) {
                            backdrop(dir, b).map_err(|e| format!("contributes.themes: {key}: {e}"))?;
                        }
                    }
                    if let Some(a) = item.get("linkAnimation") {
                        link_animation(a).map_err(|e| format!("contributes.themes: linkAnimation: {e}"))?;
                    }
                }
                "terminalPresets" => {
                    named("id")?;
                    short("name", 200)?;
                    if !item["command"].is_string() || t("command").len() > 2000 {
                        return Err("contributes.terminalPresets: command must be a text".into());
                    }
                }
                "prompts" => {
                    short("name", 200)?;
                    let file = inside(dir, t("file"))?;
                    let text = fs::read(&file).map_err(|_| format!("contributes.prompts: {} is missing", t("file")))?;
                    if text.len() > 256 << 10 || String::from_utf8(text).is_err() {
                        return Err(format!("contributes.prompts: {} must be UTF-8 text up to 256 KB", t("file")));
                    }
                }
                // Own (owner request 2026-11-20, BUGS #102): an item card, drawn by Orkestri, of one thing a service app
                // of the same package holds (an n8n workflow); its data and actions are that service's controller's.
                "apps" if item.get("item").is_some() => {
                    named("id")?;
                    short("name", 100)?;
                    let service = items.iter().any(|a| a["id"] == item["item"] && a["service"] == true);
                    if !service || item.as_object().is_some_and(|o| o.keys().any(|k| !["id", "name", "icon", "item"].contains(&k.as_str()))) {
                        return Err("contributes.apps: item names a service app of the package (\"service\": true); an item app is { id, name, icon, item }".into());
                    }
                    if !item["icon"].as_str().is_some_and(word) {
                        return Err("contributes.apps: icon must be a glyph name".into());
                    }
                }
                // Own (owner request 2026-11-29, BUGS #396): a web page of the package (Excalidraw) shown in a portal card,
                // read from the package's folder as a local page: no program, no server.
                "apps" if item.get("page").is_some() => {
                    named("id")?;
                    short("name", 100)?;
                    if item.as_object().is_some_and(|o| o.keys().any(|k| !["id", "name", "icon", "page"].contains(&k.as_str()))) {
                        return Err("contributes.apps: a page app is { id, name, icon, page }".into());
                    }
                    if !item["icon"].as_str().is_some_and(word) {
                        return Err("contributes.apps: icon must be a glyph name".into());
                    }
                    let page = item["page"].as_str().unwrap_or_default();
                    if !page.ends_with(".html") || !inside(dir, page)?.is_file() {
                        return Err("contributes.apps: page must be an .html file of the package".into());
                    }
                }
                "apps" => {
                    named("id")?;
                    short("name", 100)?;
                    short("command", 2000)?;
                    let window = match item.get("window") {
                        None => false,
                        Some(Value::Bool(b)) => *b,
                        Some(_) => return Err("contributes.apps: window must be true or false".into()),
                    };
                    if window && !has("process") {
                        return Err("a window app needs the permission \"process\"".into());
                    }
                    if !window && (!has("process") || !has("localhost")) {
                        return Err("an app needs the permissions \"process\" and \"localhost\"".into());
                    }
                    download_rule(key, item, has("network"))?;
                    // Own (owner request 2026-11-19, BUGS #83): an interpreter the computer may already have (Node.js
                    // for n8n): `files` are its folder's files, the first its program; `version` the start of what that
                    // program's `--version` answers. Its `download` is fetched only when PATH has no such folder.
                    if let Some(r) = item.get("runtime") {
                        let files = r["files"].as_array().filter(|f| (1..=4).contains(&f.len()) && f.iter().all(|f| f.as_str().is_some_and(|f| inside(dir, f).is_ok())));
                        let version = r["version"].as_str().filter(|v| (1..=40).contains(&v.len()));
                        if r.as_object().is_none_or(|o| o.len() != 2) || files.is_none() || version.is_none() || item.get("download").is_none() {
                            return Err("contributes.apps: runtime must be { files (1 to 4 relative paths), version (the start of what --version answers) } of an app with a download".into());
                        }
                    }
                    if item.get("icon").is_some_and(|i| !i.as_str().is_some_and(word)) {
                        return Err("contributes.apps: icon must be a glyph name".into());
                    }
                    if let Some(i) = item.get("installed") {
                        let ok = i.as_array().is_some_and(|i| (1..=8).contains(&i.len()) && i.iter().all(|p| p.as_str().is_some_and(|p| {
                            ["{LocalAppData}", "{ProgramFiles}"].iter().any(|k| p == *k || p.starts_with(&format!("{k}\\"))) && p.len() <= 260 && !p.split(['\\', '/']).any(|c| c == "..")
                        })));
                        if !ok || !t("command").starts_with("${appPath}") || item.get("download").is_none() {
                            return Err("contributes.apps: installed must be 1 to 8 folders under {LocalAppData}\\ or {ProgramFiles}\\ of an app with a download whose command is under ${appPath}".into());
                        }
                    }
                    if let Some(d) = item.get("defaults")
                        && !inside(dir, d.as_str().unwrap_or_default())?.is_dir() {
                            return Err("contributes.apps: defaults must be a folder of the extension".into());
                        }
                    for k in ["args", "openFolder"] {
                        if !item.get(k).is_none_or(|a| a.as_array().is_some_and(|a| a.iter().all(Value::is_string))) {
                            return Err(format!("contributes.apps: {k} must be a list of texts"));
                        }
                    }
                    if !item.get("env").is_none_or(|e| e.as_object().is_some_and(|e| e.values().all(Value::is_string))) {
                        return Err("contributes.apps: env must map names to texts".into());
                    }
                    let port = &item["port"];
                    if !(port.is_null() || port == "auto" || port.as_u64().is_some_and(|p| (1024..=65535).contains(&p))) {
                        return Err("contributes.apps: port must be \"auto\" or 1024..65535".into());
                    }
                    for k in ["health", "path"] {
                        if !item.get(k).is_none_or(|p| p.as_str().is_some_and(|p| p.starts_with('/'))) {
                            return Err(format!("contributes.apps: {k} must start with /"));
                        }
                    }
                    if item.get("startTimeoutMs").is_some_and(|t| !t.as_u64().is_some_and(|t| t <= 300_000)) {
                        return Err("contributes.apps: startTimeoutMs must be at most 300000".into());
                    }
                    setup_rule(key, item)?;
                    // Own (owner request 2026-11-19, BUGS #72): a window app with no bridge (Zed). `zoom`: the settings
                    // file of the card's folder it reads live, and the font sizes there at zoom 1 (Orkestri scales them
                    // with the canvas).
                    // Own (owner request 2026-11-20, BUGS #104): or `percent`, the key of the program's whole-UI zoom,
                    // written as a whole percent (Warp's tab bar and buttons do not follow its font size).
                    if let Some(z) = item.get("zoom") {
                        let key = |k: &str| k.split('.').all(|p| word(&p.replace('_', "-")));
                        let file = z["file"].as_str().filter(|f| !f.contains(':') && !f.starts_with(['/', '\\']) && !f.split(['/', '\\']).any(|p| p.is_empty() || p == "." || p == ".."));
                        let sizes = z["sizes"].as_object().filter(|s| (1..=8).contains(&s.len()) && s.iter().all(|(k, v)| key(k) && v.as_f64().is_some_and(|v| (4.0..=100.0).contains(&v))));
                        let percent = z["percent"].as_str().filter(|k| key(k));
                        // Own (owner request 2026-11-24, BUGS #218): `fixed`, up to 8 settings written with the sizes as
                        // they are (a short text, a number or a switch): Warp's tab bar only on hover.
                        let fixed = z["fixed"].as_object().filter(|s| (1..=8).contains(&s.len()) && s.iter().all(|(k, v)| key(k) && (v.is_number() || v.is_boolean() || v.as_str().is_some_and(|t| t.len() <= 64 && !t.contains(['"', '\\', '\n'])))));
                        let known = z.as_object().is_some_and(|o| o.keys().all(|k| ["file", "sizes", "percent", "fixed"].contains(&k.as_str())));
                        if !window || !known || file.is_none() || (z.get("sizes").is_some() && sizes.is_none()) || (z.get("percent").is_some() && percent.is_none()) || (z.get("fixed").is_some() && fixed.is_none()) || (sizes.is_none() && percent.is_none()) {
                            return Err("contributes.apps: zoom must be { file (a relative path), sizes (1 to 8 names to sizes 4..100) and/or percent (a name), fixed (1 to 8 names to plain values) } of a window app".into());
                        }
                    }
                    // Own (owner request 2026-11-19, BUGS #94): what answers its agents' ops is the package's: its
                    // controller, or (`"bridge"`) its own program connected to ORKESTRI_BRIDGE.
                    if item.get("controller").is_some_and(|c| c != "bridge" && !command_line(c)) {
                        return Err("contributes.apps: controller must be \"bridge\" or { command, args, env }".into());
                    }
                    // Own (BUGS #82): `run` types the line into its window (Alacritty: no API on Windows).
                    if item.get("typeRun").is_some_and(|t| t != &Value::Bool(true) || !window) {
                        return Err("contributes.apps: typeRun must be true, of a window app".into());
                    }
                    // Own (owner request 2026-11-20, BUGS #97): a terminal: its card is a full Orkestri terminal (linked,
                    // listed, asked), so an ask must have a way in: its controller's `write`, or typed (`typeRun`).
                    if item.get("kind").is_some_and(|k| k != "terminal" || !window || (item.get("controller").is_none() && item["typeRun"] != true)) {
                        return Err("contributes.apps: kind must be \"terminal\", of a window app with a controller or typeRun (how an ask reaches it)".into());
                    }
                    // Own (BUGS #102): a service runs while its extension is on, whatever cards there are.
                    if item.get("service").is_some_and(|s| s != &Value::Bool(true) || window) {
                        return Err("contributes.apps: service must be true, of a web app".into());
                    }
                }
                // Own (owner decision 2026-11-19, BUGS #86): a built-in card kind the extension unlocks, and what its
                // card runs on, prepared as an app's program is (`prepare`: its download, then its setup).
                // Own (owner request 2026-11-20, BUGS #110): blocks of a service app of the package (n8n's nodes): the
                // service's controller answers everything they need; nothing of their own to run or prepare.
                "cards" if item["kind"] == "serviceBlock" => {
                    named("id")?;
                    let apps = contributes.get("apps").and_then(Value::as_array).cloned().unwrap_or_default();
                    let service = apps.iter().any(|a| a["id"] == item["service"] && a["service"] == true);
                    if !service || item.as_object().is_some_and(|o| o.keys().any(|k| !["id", "kind", "service"].contains(&k.as_str()))) {
                        return Err("contributes.cards: a serviceBlock card is { id, kind, service }, service a service app of the package".into());
                    }
                }
                "cards" => {
                    named("id")?;
                    if !CARDS.contains(&t("kind")) {
                        return Err(format!("contributes.cards: kind must be one of {CARDS:?}"));
                    }
                    if item.as_object().is_none_or(|o| o.keys().any(|k| !["id", "kind", "download", "setup", "path", "controller", "os"].contains(&k.as_str()))) {
                        return Err("contributes.cards: an entry is { id, kind, download, setup, controller } or { id, kind, path, controller }".into());
                    }
                    // Own (owner request 2026-11-27, BUGS #360): an entry for one system only (Handy's MSI, its AppImage).
                    if item.get("os").is_some_and(|o| !matches!(o.as_str(), Some("windows" | "linux"))) {
                        return Err("contributes.cards: os must be \"windows\" or \"linux\"".into());
                    }
                    // Own (BUGS #94): what the card talks to (Jupyter's kernel, through the package's script), kept alive.
                    if item.get("controller").is_some_and(|c| !command_line(c)) {
                        return Err("contributes.cards: controller must be { command, args, env }".into());
                    }
                    // Own (BUGS #370): a card that only unlocks (music) runs nothing of its own.
                    let runs = ["controller", "download", "setup", "path"].iter().any(|k| item.get(*k).is_some());
                    if runs && !has("process") {
                        return Err("a card that runs a program needs the permission \"process\"".into());
                    }
                    // Own (owner request 2026-11-19, BUGS #90): or a folder of the package holding it (Jupyter's Python
                    // with ipykernel, shipped inside): nothing to fetch or set up. Whether it is there is the registry's
                    // check of the zip and the app's when the card needs it.
                    if let Some(path) = item.get("path") {
                        inside(dir, path.as_str().ok_or("contributes.cards: path must be a text")?)?;
                        if item.get("download").is_some() || item.get("setup").is_some() {
                            return Err("contributes.cards: path is instead of download and setup".into());
                        }
                    }
                    download_rule(key, item, has("network"))?;
                    setup_rule(key, item)?;
                }
                _ => unreachable!(),
            }
        }
    }
    Ok(())
}

/// Own (BUGS #360): whether a `contributes.cards` entry is for the system Orkestri runs on (no `os`: every one).
pub fn for_this_os(card: &Value) -> bool {
    card.get("os").is_none_or(|o| o == if cfg!(windows) { "windows" } else { "linux" })
}

/// An app's (or a card's) `download`: one pinned file, or (BUGS #72) a list of up to 4 whose first names the version.
fn download_rule(key: &str, item: &Value, network: bool) -> R<()> {
    let Some(d) = item.get("download") else { return Ok(()) };
    let list = d.as_array().map_or_else(|| vec![d], |l| l.iter().collect());
    if !(1..=4).contains(&list.len()) || !list.iter().all(|d| valid_download(d)) {
        return Err(format!("contributes.{key}: download needs url (https, ending in a file name), sha256 (64 lower-case hex digits), size and version, or a list of up to 4 of them"));
    }
    if !network {
        return Err("a download needs the permission \"network\"".into());
    }
    Ok(())
}

/// A command line of the manifest: `{ command, args, env }` (a setup step, a controller).
fn command_line(c: &Value) -> bool {
    c.as_object().is_some_and(|o| o.keys().all(|k| ["command", "args", "env"].contains(&k.as_str())))
        && c["command"].as_str().is_some_and(|t| !t.trim().is_empty() && t.len() <= 2000)
        && c.get("args").is_none_or(|a| a.as_array().is_some_and(|a| a.iter().all(Value::is_string)))
        && c.get("env").is_none_or(|e| e.as_object().is_some_and(|e| e.values().all(Value::is_string)))
}

/// Own (BUGS #65): an app's (or a card's) `setup`, commands run once when it is installed, after its download (`prepare`).
fn setup_rule(key: &str, item: &Value) -> R<()> {
    if !item.get("setup").is_none_or(|s| s.as_array().is_some_and(|s| s.iter().all(command_line))) {
        return Err(format!("contributes.{key}: setup must be a list of {{ command, args, env }}"));
    }
    Ok(())
}

/// The largest icon file a manifest may name: the index carries it, signed with the rest.
pub const MAX_ICON: usize = 64 << 10;

/// Own (owner request 2026-11-19, BUGS #64): an extension's `icon`, a Lucide glyph name (None) or a PNG or SVG file of
/// the extension (its bytes and whether it is an SVG).
pub fn icon_file(dir: &Path, icon: &str) -> R<Option<(Vec<u8>, bool)>> {
    if word(icon) {
        return Ok(None);
    }
    let bytes = fs::read(inside(dir, icon)?).map_err(|_| format!("icon: {icon} is missing"))?;
    let svg = icon.to_ascii_lowercase().ends_with(".svg");
    let kind = if svg { std::str::from_utf8(&bytes).is_ok_and(|s| s.contains("<svg")) } else { icon.to_ascii_lowercase().ends_with(".png") && bytes.starts_with(b"\x89PNG\r\n\x1a\n") };
    if !kind || bytes.len() > MAX_ICON {
        return Err("icon must be a glyph name, or a PNG or SVG file of the extension up to 64 KB".into());
    }
    Ok(Some((bytes, svg)))
}

/// What an index entry carries of a manifest's `icon`: a glyph name as is, a file as a `data:` address (so the index's
/// signature covers it).
pub fn index_icon(dir: &Path, m: &Value) -> Option<String> {
    let icon = m["icon"].as_str()?;
    Some(match icon_file(dir, icon).ok()? {
        None => icon.to_owned(),
        Some((bytes, svg)) => format!("data:image/{};base64,{}", if svg { "svg+xml" } else { "png" }, base64::engine::general_purpose::STANDARD.encode(bytes)),
    })
}

/// A file of an app's `download`: pinned (https, sha256, size), a plain file name at the end of its address, named by a
/// version that becomes a folder name.
fn valid_download(d: &Value) -> bool {
    let version = d["version"].as_str().unwrap_or_default();
    d["url"].as_str().is_some_and(|u| u.starts_with("https://") && u.len() <= 2000 && file_name(u).is_some())
        && d["sha256"].as_str().is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        && d["size"].as_u64().is_some_and(|s| s > 0)
        && (1..=40).contains(&version.len()) && !version.starts_with('.') && version.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        // Own (BUGS #78): `strip` drops that many leading folders of an archive's paths (WezTerm's zip wraps all of it
        // in one folder; its program fails to start from a path of 171 characters or more).
        && d.get("strip").is_none_or(|n| n.as_u64().is_some_and(|n| n <= 3))
}

fn read_manifest(dir: &Path) -> R<Value> {
    let text = fs::read_to_string(dir.join(MANIFEST)).map_err(|_| format!("{MANIFEST} is missing"))?;
    serde_json::from_str(&text).map_err(|e| format!("{MANIFEST}: {e}"))
}

/// Own (owner request 2026-11-19, BUGS #88): what waits for the folder of extension `id` to be let go (`commit`,
/// `uninstall`): a folder, its new version; a file, its removal.
fn pending_of(root: &Path, id: &str) -> PathBuf {
    root.join(format!(".pending-{id}"))
}

/// The extensions whose update waits for Orkestri to start again (their old folder was held, or `later`).
pub fn pending(root: &Path) -> Vec<String> {
    let dirs = fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
    dirs.filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.strip_prefix(".pending-").or_else(|| name.strip_prefix(".next-")).map(str::to_owned)
    }).collect()
}

/// Own (BUGS #648): an update found while a program of the extension runs: it waits as `.next-<id>` for the next start
/// (`take_later`), so nothing the person is using stops. `.pending-` would go in at the next `installed`.
pub fn later(root: &Path, staged: Staged) -> R<()> {
    let next = root.join(format!(".next-{}", staged.manifest["id"].as_str().unwrap_or_default()));
    let _ = fs::remove_dir_all(&next);
    fs::rename(&staged.dir, &next).map_err(|e| e.to_string())
}

/// At the start, before anything runs: what `later` kept goes in with the `installed` that follows. One whose
/// extension has gone meanwhile is dropped.
pub fn take_later(root: &Path) {
    for e in fs::read_dir(root).into_iter().flatten().flatten() {
        let Some(id) = e.file_name().to_string_lossy().strip_prefix(".next-").map(str::to_owned) else { continue };
        let pending = pending_of(root, &id);
        if !root.join(&id).is_dir() || pending.exists() || fs::rename(e.path(), &pending).is_err() {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

/// Renames `from` to `to`, waiting half a second at most while something holds `from`: a program of it that has just
/// been ended (Windows keeps a folder that is a process's working folder until that process is gone).
fn rename_soon(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..10 {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    fs::rename(from, to)
}

/// The installed extensions, by folder name: each manifest, or why it cannot be used. What waited for a folder to be
/// let go (BUGS #88: an update or an uninstall while a program held it) is finished first, now that it can be.
pub fn installed(root: &Path, app_version: &str) -> Vec<(String, R<Value>)> {
    for e in fs::read_dir(root).into_iter().flatten().flatten() {
        let Some(id) = e.file_name().to_string_lossy().strip_prefix(".pending-").map(str::to_owned) else { continue };
        let old = root.join(format!(".old-{}", uuid::Uuid::new_v4()));
        if root.join(&id).exists() && fs::rename(root.join(&id), &old).is_err() {
            continue; // still held
        }
        let _ = if e.path().is_dir() { fs::rename(e.path(), root.join(&id)) } else { fs::remove_file(e.path()) };
        let _ = fs::remove_dir_all(&old);
    }
    let mut out: Vec<(String, R<Value>)> = fs::read_dir(root).into_iter().flatten().flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !e.file_name().to_string_lossy().starts_with('.')
            && !pending_of(root, &e.file_name().to_string_lossy()).is_file())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let m = read_manifest(&e.path()).and_then(|m| {
                validate(&m, app_version, &e.path())?;
                if m["id"] != name.as_str() { Err("the folder is not named after the id".into()) } else { Ok(m) }
            });
            (name, m)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// `<root>/state.json`: what the person chose (disabled ids, the theme in use, the index) and what was contributed.
pub fn state(root: &Path) -> Value {
    fs::read_to_string(root.join("state.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

pub fn save_state(root: &Path, state: &Value) -> R<()> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let tmp = root.join(format!(".state-{}.json", uuid::Uuid::new_v4()));
    fs::write(&tmp, serde_json::to_string_pretty(state).unwrap()).map_err(|e| e.to_string())?;
    fs::rename(&tmp, root.join("state.json")).map_err(|e| e.to_string())
}

/// Every process this crate starts (curl, tar, an app and its setup steps). Own (owner request 2026-11-19, BUGS #70):
/// CREATE_NO_WINDOW, as Orkestri is a GUI program with no console: without it each console program gets a console
/// window of its own (the two that flashed when the store loaded its index: curl for `index.json` and its `.sig`).
fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    ork_os::NoWindow::no_window(&mut c);
    // Own (BUGS #353): Linux: a process group of its own, which the job ends as one.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    c
}

/// Own (BUGS #353): a program of the system: Windows' own (System32, by absolute path), or the one on PATH on Linux.
fn system_tool(name: &str) -> PathBuf {
    if cfg!(windows) {
        Path::new(&std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join(format!("{name}.exe"))
    } else {
        PathBuf::from(name)
    }
}

/// The system's bsdtar by absolute path (a GNU tar earlier in PATH reads "C:" as a host). Its defaults refuse entries
/// with `..`, absolute paths and writes through links (no `-P`).
fn tar(args: &[&std::ffi::OsStr]) -> R<()> {
    let exe = system_tool("tar");
    let out = quiet(exe).args(args).stdin(Stdio::null()).output().map_err(|e| format!("tar: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(format!("tar: {}", String::from_utf8_lossy(&out.stderr).trim())) }
}

/// The bytes under `dir`; a link (which could point out of the package) is refused.
fn size_of(dir: &Path) -> R<u64> {
    let mut total = 0;
    for e in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let t = e.file_type().map_err(|e| e.to_string())?;
        total += if t.is_symlink() {
            return Err(format!("the package holds a link: {}", e.file_name().to_string_lossy()));
        } else if t.is_dir() {
            size_of(&e.path())?
        } else {
            e.metadata().map_or(0, |m| m.len())
        };
    }
    Ok(total)
}

/// A package unpacked beside the installed ones, checked, not yet installed; removed when dropped.
pub struct Staged {
    pub dir: PathBuf,
    pub manifest: Value,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Unpacks the zip at `package` and checks its manifest (at the zip's root).
pub fn stage(root: &Path, package: &Path, app_version: &str) -> R<Staged> {
    if fs::metadata(package).map_err(|e| format!("{}: {e}", package.display()))?.len() > MAX_PACKAGE {
        return Err(format!("the package is bigger than {} MB", MAX_PACKAGE >> 20));
    }
    let mut staged = Staged { dir: root.join(format!(".staging-{}", uuid::Uuid::new_v4())), manifest: Value::Null };
    fs::create_dir_all(&staged.dir).map_err(|e| e.to_string())?;
    tar(&["-xf".as_ref(), package.as_os_str(), "-C".as_ref(), staged.dir.as_os_str()])?;
    if size_of(&staged.dir)? > MAX_UNPACKED {
        return Err(format!("the package unpacks to more than {} MB", MAX_UNPACKED >> 20));
    }
    staged.manifest = read_manifest(&staged.dir)?;
    validate(&staged.manifest, app_version, &staged.dir)?;
    Ok(staged)
}

/// The package of the extension in `dir` (checked first): `<out>/<id>-<version>.zip`, the folder's files at its root.
pub fn pack(dir: &Path, out: &Path, app_version: &str) -> R<(PathBuf, Value)> {
    let manifest = read_manifest(dir)?;
    validate(&manifest, app_version, dir)?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let zip = out.join(format!("{}-{}.zip", manifest["id"].as_str().unwrap(), manifest["version"].as_str().unwrap()));
    let _ = fs::remove_file(&zip);
    tar(&["-a".as_ref(), "-cf".as_ref(), zip.as_os_str(), "-C".as_ref(), dir.as_os_str(), ".".as_ref()])?;
    Ok((zip, manifest))
}

/// Puts a staged package in place of the extension's folder (an update replaces the old version). Answers whether it is
/// in place now: own (BUGS #88), an old folder still held waits with it as `.pending-<id>` for the next `installed`.
pub fn commit(root: &Path, staged: Staged) -> R<bool> {
    let id = staged.manifest["id"].as_str().unwrap_or_default().to_owned();
    let (target, pending) = (root.join(&id), pending_of(root, &id));
    let _ = fs::remove_dir_all(&pending).or_else(|_| fs::remove_file(&pending));
    let old = root.join(format!(".old-{}", uuid::Uuid::new_v4()));
    if target.exists() && rename_soon(&target, &old).is_err() {
        fs::rename(&staged.dir, &pending).map_err(|e| e.to_string())?;
        return Ok(false);
    }
    if let Err(e) = fs::rename(&staged.dir, &target) {
        let _ = fs::rename(&old, &target);
        return Err(e.to_string());
    }
    let _ = fs::remove_dir_all(&old);
    Ok(true)
}

/// Removes the extension's folder. Answers whether it is gone now: own (BUGS #88), a folder still held is no longer
/// listed (`installed` skips it) and goes at the next `installed` that can remove it.
pub fn uninstall(root: &Path, id: &str) -> R<bool> {
    if !valid_id(id) {
        return Err(format!("invalid id {id:?}"));
    }
    let (target, pending) = (root.join(id), pending_of(root, id));
    let _ = fs::remove_dir_all(&pending);
    let old = root.join(format!(".old-{}", uuid::Uuid::new_v4()));
    if !target.is_dir() {
        return Err(format!("{id} is not installed"));
    }
    if rename_soon(&target, &old).is_err() {
        fs::write(&pending, "").map_err(|e| e.to_string())?;
        return Ok(false);
    }
    let _ = fs::remove_dir_all(&old);
    Ok(true)
}

fn is_url(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

/// The bytes at a path or an address: https, or http only to this machine (tests, a local registry).
pub fn read(source: &str) -> R<Vec<u8>> {
    if !is_url(source) {
        return fs::read(source).map_err(|e| format!("{source}: {e}"));
    }
    let local = ["http://127.0.0.1:", "http://127.0.0.1/", "http://localhost:", "http://localhost/"].iter().any(|p| source.starts_with(p));
    if !source.starts_with("https://") && !local {
        return Err("an index or package address must be https".into());
    }
    let exe = system_tool("curl");
    let out = quiet(exe)
        .args(["--silent", "--show-error", "--fail", "--location", "--proto", "=http,https", "--proto-redir", "=https", "--max-filesize", &MAX_PACKAGE.to_string(), "--connect-timeout", "10", "--"])
        .arg(source).stdin(Stdio::null()).output().map_err(|e| format!("curl: {e}"))?;
    if out.status.success() { Ok(out.stdout) } else { Err(format!("{source}: {}", String::from_utf8_lossy(&out.stderr).trim())) }
}

/// Where an index entry's `package` is: an address or a path as written, or relative to the index.
pub fn resolve(index_source: &str, package: &str) -> String {
    if is_url(package) || Path::new(package).is_absolute() {
        package.to_owned()
    } else if is_url(index_source) {
        format!("{}/{package}", index_source.rsplit_once('/').map_or(index_source, |(base, _)| base))
    } else {
        Path::new(index_source).parent().unwrap_or(Path::new("")).join(package).to_string_lossy().into_owned()
    }
}

/// Own (owner request 2026-11-19): the public registry (github.com/MatheusSMA/orkestri-extensions), the index the
/// Disponíveis tab opens with, and the public half of the registry key its `index.json.sig` must verify with (the
/// private half stays off every repository).
pub const REGISTRY_INDEX: &str = "https://raw.githubusercontent.com/MatheusSMA/orkestri-extensions/main/index.json";
pub const REGISTRY_KEY: &str = include_str!("../registry-public.txt");

/// An index and `<source>.sig` beside it, the registry key's signature of its bytes. The registry's own index must
/// verify; another one without a signature (a local index of tests) vouches for no publisher key, so its packages
/// install as unsigned, the person asked each time. A signature that does not verify is refused wherever it is.
pub fn load_index(source: &str) -> R<Value> {
    load_index_with(source, REGISTRY_KEY.trim())
}

fn load_index_with(source: &str, registry_key: &str) -> R<Value> {
    let bytes = read(source)?;
    let mut index: Value = serde_json::from_slice(&bytes).map_err(|e| format!("index: {e}"))?;
    if !index["extensions"].is_array() {
        return Err("index: extensions must be a list".into());
    }
    match read(&format!("{source}.sig")) {
        Ok(sig) => verify(registry_key, String::from_utf8_lossy(&sig).trim(), &bytes).map_err(|_| "index: its signature does not verify with the registry key".to_owned())?,
        Err(e) if source == REGISTRY_INDEX => return Err(format!("index: no signature ({e})")),
        Err(_) => drop(index.as_object_mut().and_then(|o| o.remove("publishers"))),
    }
    Ok(index)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The publisher's signature of a package (ed25519 over the zip's bytes), base64; the key is 32 raw bytes, base64.
pub fn sign(secret: &[u8; 32], bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(SigningKey::from_bytes(secret).sign(bytes).to_bytes())
}

pub fn public_key(secret: &[u8; 32]) -> String {
    base64::engine::general_purpose::STANDARD.encode(SigningKey::from_bytes(secret).verifying_key().as_bytes())
}

pub fn verify(key: &str, signature: &str, bytes: &[u8]) -> R<()> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let key = b64.decode(key).ok().and_then(|k| VerifyingKey::from_bytes(&k.try_into().ok()?).ok()).ok_or("the publisher's key is not valid")?;
    let signature = b64.decode(signature).ok().and_then(|s| ed25519_dalek::Signature::from_slice(&s).ok()).ok_or("the package has no valid signature")?;
    key.verify(bytes, &signature).map_err(|_| "the package signature does not verify".into())
}

/// Fetches the package of index `entry`, checks its size, sha256 and (when the index knows the publisher's key) its
/// signature, and keeps it as `<root>/.downloads/<sha256>.zip`. Answers the file and whether it was signed. Own (BUGS
/// #88): a package kept there is not fetched again (installing it again, after an uninstall).
pub fn download(root: &Path, index: &Value, index_source: &str, entry: &Value) -> R<(PathBuf, bool)> {
    entry["id"].as_str().filter(|id| valid_id(id)).ok_or("the index entry has no valid id")?;
    let sha = entry["sha256"].as_str().map(str::to_ascii_lowercase).filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("the index entry has no sha256")?;
    let file = root.join(".downloads").join(format!("{sha}.zip"));
    let bytes = match fs::read(&file).ok().filter(|b| sha256_hex(b) == sha) {
        Some(kept) => kept,
        None => read(&resolve(index_source, entry["package"].as_str().ok_or("the index entry has no package")?))?,
    };
    if bytes.len() as u64 > MAX_PACKAGE {
        return Err(format!("the package is bigger than {} MB", MAX_PACKAGE >> 20));
    }
    if sha256_hex(&bytes) != sha {
        return Err("the package does not match its index entry (sha256)".into());
    }
    let key = index["publishers"][entry["publisher"].as_str().unwrap_or_default()]["key"].as_str();
    if let Some(key) = key {
        verify(key, entry["signature"].as_str().unwrap_or_default(), &bytes)?;
    }
    fs::create_dir_all(root.join(".downloads")).map_err(|e| e.to_string())?;
    fs::write(&file, bytes).map_err(|e| e.to_string())?;
    Ok((file, key.is_some()))
}

/// A staged package is the one its index entry describes.
pub fn matches_entry(manifest: &Value, entry: &Value) -> R<()> {
    if manifest["id"] != entry["id"] || manifest["version"] != entry["version"] {
        return Err("the package is not the version its index entry names".into());
    }
    Ok(())
}

// ---- app extensions: a local program shown in a card ----------------------------------------------------------------

#[cfg(windows)]
mod job {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::*;

    /// A job object that ends every process in it when its handle closes (`Drop`, or Orkestri ending in any way).
    pub struct Job(HANDLE);
    // SAFETY: a kernel handle, usable from any thread.
    unsafe impl Send for Job {}

    impl Job {
        pub fn new() -> Result<Job, String> {
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let job = Job(handle);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of_val(&limits) as u32;
            if unsafe { SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &limits as *const _ as *const _, size) } == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(job)
        }
        pub fn assign(&self, child: &std::process::Child) -> Result<(), String> {
            use std::os::windows::io::AsRawHandle;
            if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) } == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(())
        }
        /// Ends every process of the tree now.
        pub fn end(&self) {
            unsafe { TerminateJobObject(self.0, 1) };
        }
        /// How many processes of the tree are still running.
        pub fn active(&self) -> u32 {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            let size = std::mem::size_of_val(&info) as u32;
            let ok = unsafe { QueryInformationJobObject(self.0, JobObjectBasicAccountingInformation, &mut info as *mut _ as *mut _, size, std::ptr::null_mut()) };
            if ok == 0 { 0 } else { info.ActiveProcesses }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
}

// Own (BUGS #353): Linux: the job is the process groups of its programs (each started in a group of its own by
// `quiet`); ending it signals the whole groups, and so does dropping it, as a job object closing does.
#[cfg(unix)]
mod job {
    pub struct Job(std::sync::Mutex<Vec<i32>>);

    impl Job {
        pub fn new() -> Result<Job, String> {
            Ok(Job(std::sync::Mutex::new(vec![])))
        }
        pub fn assign(&self, child: &std::process::Child) -> Result<(), String> {
            self.0.lock().unwrap().push(child.id() as i32);
            Ok(())
        }
        pub fn end(&self) {
            for &group in self.0.lock().unwrap().iter() {
                unsafe { libc::kill(-group, libc::SIGKILL) };
            }
        }
        pub fn active(&self) -> u32 {
            self.0.lock().unwrap().iter().filter(|&&group| unsafe { libc::kill(-group, 0) } == 0).count() as u32
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            self.end();
        }
    }
}

/// A started app: its program tree (ended when this is dropped) and the address its card shows (none for a window app).
pub struct Running {
    pub port: u16,
    pub token: String,
    pub url: String,
    job: job::Job,
    child: std::process::Child,
    /// The program, its working folder and its environment, for `also`.
    launch: (String, PathBuf, Vec<(String, String)>),
}

impl Running {
    pub fn alive(&self) -> bool {
        self.job.active() > 0
    }
    /// The process the app's command started: a window app's main window is this process's.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    /// The app's command again with `args`, in the same tree (a program that keeps one instance, as VSCodium does,
    /// hands them to the running one and ends).
    pub fn also(&self, args: &[String]) -> R<()> {
        let (program, cwd, env) = &self.launch;
        let child = quiet(program).args(args).current_dir(cwd).envs(env.iter().cloned())
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("{program}: {e}"))?;
        self.job.assign(&child)
    }
}

/// Own (owner request 2026-11-19, item 59): an app that is a program's own window, shown in an app-window card (kind (b)
/// of docs/store.md, "Native windows in a card"): no port, no health check.
pub fn is_window(app: &Value) -> bool {
    app["window"] == true
}

/// An app's `download`: one pinned file, or (own, owner request 2026-11-19, BUGS #72) a list of them that make its
/// program together (Zed: its installer and the unpacker that opens it), all into one folder.
pub fn downloads(app: &Value) -> Vec<&Value> {
    match &app["download"] {
        Value::Array(list) => list.iter().collect(),
        Value::Null => vec![],
        one => vec![one],
    }
}

/// The bytes all of an app's `download` holds (its progress bar's end).
pub fn download_size(app: &Value) -> u64 {
    downloads(app).iter().filter_map(|d| d["size"].as_u64()).sum()
}

/// Own (owner request 2026-11-19, BUGS #88): how far a preparation (`prepare`) is, for the store's one progress and a
/// card waiting for it: the bytes of the app's `download` so far (a file already kept counts at once), the file of the
/// list and the `setup` step being done (both from 1; 0 before), and whether it has ended (set by whoever runs it).
#[derive(Default)]
pub struct Progress {
    pub got: AtomicU64,
    pub file: AtomicUsize,
    pub step: AtomicUsize,
    pub done: AtomicBool,
}

/// The start of what `prepared` answers for an app whose preparation is missing or did not end (its card then offers
/// to prepare it).
pub const UNPREPARED: &str = "not prepared";

/// The program an app's `download` pins, unpacked once into `<root>/<app id>/<version>` (the first file's version):
/// each file fetched, its size and sha256 checked, an archive unpacked by bsdtar, any other file put there under its
/// name, and the folder moved into place. A folder there is used only when its marker holds the pinned sha256s (another
/// extension's app of the same id and version is not trusted). Own (BUGS #88): each file is kept as
/// `<root>/.cache/<sha256>` once checked, and checked again before each use, so the same file is never fetched twice
/// (a retry, an update that pins it again, a reinstall); without `progress` nothing is fetched or unpacked (`prepared`).
/// Blocks: call it off the window's thread.
pub fn fetch(root: &Path, app: &Value, progress: Option<&Progress>) -> R<PathBuf> {
    let list = downloads(app);
    if list.is_empty() || !list.iter().all(|d| valid_download(d)) {
        return Err("the app has no valid download".into());
    }
    let mark = list.iter().map(|d| d["sha256"].as_str().unwrap()).collect::<Vec<_>>().join("\n");
    let base = root.join(app["id"].as_str().filter(|i| word(i)).ok_or("invalid app id")?);
    let dir = base.join(list[0]["version"].as_str().unwrap());
    if fs::read_to_string(dir.join(MARKER)).is_ok_and(|m| m.trim() == mark) {
        if let Some(p) = progress { p.got.store(download_size(app), Relaxed) }
        return Ok(dir);
    }
    let p = progress.ok_or(format!("{UNPREPARED}: its program is not downloaded"))?;
    let cache = root.join(".cache");
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let exe = system_tool("curl");
    let (mut before, mut kept) = (0, vec![]);
    for (i, d) in list.iter().enumerate() {
        let (source, size, file) = (d["url"].as_str().unwrap(), d["size"].as_u64().unwrap(), cache.join(d["sha256"].as_str().unwrap()));
        p.file.store(i + 1, Relaxed);
        if file.exists() && check(d, &file).is_err() {
            let _ = fs::remove_file(&file);
        }
        if !file.exists() {
            let part = cache.join(format!(".part-{}", uuid::Uuid::new_v4()));
            let fetched = (|| {
                let mut curl = quiet(&exe)
                    .args(["--silent", "--show-error", "--fail", "--location", "--proto", "=https", "--proto-redir", "=https", "--max-filesize", &size.to_string(), "--connect-timeout", "20", "--output"])
                    .arg(&part).arg("--").arg(source).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| format!("curl: {e}"))?;
                let status = loop {
                    if let Some(status) = curl.try_wait().map_err(|e| e.to_string())? {
                        break status;
                    }
                    p.got.store(before + fs::metadata(&part).map_or(0, |m| m.len()), Relaxed);
                    std::thread::sleep(Duration::from_millis(200));
                };
                if !status.success() {
                    let mut why = String::new();
                    let _ = curl.stderr.take().map(|mut e| e.read_to_string(&mut why));
                    return Err(format!("{source}: {}", why.trim()));
                }
                check(d, &part)?;
                fs::rename(&part, &file).map_err(|e| e.to_string())
            })();
            let _ = fs::remove_file(&part);
            fetched?;
        }
        before += size;
        p.got.store(before, Relaxed);
        kept.push(file);
    }
    install(&list.iter().copied().zip(kept.iter().map(PathBuf::as_path)).collect::<Vec<_>>(), &dir)?;
    // Own (owner report 2026-11-30, BUGS #421: "algo do Orkestri está fazendo lixo no meu pc"): once unpacked, the
    // downloads and the app's other versions go (each update had kept them all: 2.7 GB on the owner's PC). One still
    // running stays until the next update.
    // ponytail: two extensions pinning one app id at different versions would take turns fetching it.
    for e in fs::read_dir(&base).into_iter().flatten().flatten().filter(|e| e.path() != dir) {
        let _ = if e.path().is_dir() { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) };
    }
    for file in &kept {
        let _ = fs::remove_file(file);
    }
    Ok(dir)
}

const MARKER: &str = ".orkestri-sha256";

/// Own (owner request 2026-11-19, BUGS #83): the folder of `path` (a PATH value) holding all of a runtime's `files`
/// whose program (the first) answers `--version` with a text starting with `version` (Node.js answers `v24.22.3`).
fn on_path(files: &[&str], version: &str, path: Option<std::ffi::OsString>) -> Option<PathBuf> {
    std::env::split_paths(&path?).filter(|d| !files.is_empty() && files.iter().all(|f| d.join(f).is_file())).find(|d| {
        quiet(d.join(files[0])).arg("--version").stdin(Stdio::null()).output().is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim().starts_with(version))
    })
}

/// Own (orkestri-releases#1, "integrar o app caso o user já tenha instalado, tipo draw.io e Zed"): an app's `installed`,
/// the folders that stand for `${appPath}` when the person installed the program themselves; `{LocalAppData}` and
/// `{ProgramFiles}` are the person's own known folders (Windows answers them whatever the profile's environment says).
/// The first that holds the file its command names is used: nothing is downloaded.
fn own_install(app: &Value) -> Option<PathBuf> {
    let file = app["command"].as_str()?.strip_prefix("${appPath}")?.trim_start_matches(['/', '\\']).to_owned();
    app["installed"].as_array()?.iter().filter_map(Value::as_str).map(expand_known).find(|d| d.join(&file).is_file())
}

#[cfg(windows)]
fn expand_known(path: &str) -> PathBuf {
    use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_ProgramFiles, SHGetKnownFolderPath};
    let known = |id: &windows_sys::core::GUID| unsafe {
        let mut p = std::ptr::null_mut();
        if SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p) != 0 {
            return String::new();
        }
        let n = (0..).take_while(|&i| *p.add(i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        windows_sys::Win32::System::Com::CoTaskMemFree(p as *const _);
        text
    };
    PathBuf::from(path.replace("{LocalAppData}", &known(&FOLDERID_LocalAppData)).replace("{ProgramFiles}", &known(&FOLDERID_ProgramFiles)))
}

/// Own (BUGS #353): Linux: `{LocalAppData}` is ~/.local/share and `{ProgramFiles}` /opt.
#[cfg(unix)]
fn expand_known(path: &str) -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(path.replace("{LocalAppData}", &format!("{home}/.local/share")).replace("{ProgramFiles}", "/opt"))
}

/// The folder of a downloaded runtime: the download's own folder, or the one folder in it (Node.js's zip wraps its
/// files in `node-v<version>-win-x64`), that holds all of `files`.
fn holding(dir: &Path, files: &[&str]) -> Option<PathBuf> {
    let inner = fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path());
    std::iter::once(dir.to_path_buf()).chain(inner).find(|d| files.iter().all(|f| d.join(f).is_file()))
}

/// The name a downloaded file keeps when it is not an archive: the last part of its address, a plain file name (own,
/// BUGS #86: `+` and `%` too, as in `cpython-3.12.16%2B20261110-…`; the name is kept as written, never decoded, and
/// has no `..` nor a dot at its end, which Windows drops).
fn file_name(url: &str) -> Option<&str> {
    let name = url.split(['?', '#']).next()?.rsplit('/').next()?;
    (!name.is_empty() && !name.starts_with('.') && !name.ends_with('.') && !name.contains("..") && name.len() <= 100
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+%".contains(&b))).then_some(name)
}

fn archive(url: &str) -> bool {
    let name = file_name(url).unwrap_or_default().to_ascii_lowercase();
    // Own (BUGS #117): a `.war` is a zip (draw.io's static web app is released only as `draw.war`).
    [".zip", ".war", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".tar.bz2"].iter().any(|x| name.ends_with(x))
}

/// A downloaded file is the one its `download` entry pins: its size and sha256.
fn check(d: &Value, file: &Path) -> R<()> {
    let (sha, size) = (d["sha256"].as_str().unwrap_or_default(), d["size"].as_u64().unwrap_or_default());
    let len = fs::metadata(file).map_err(|e| e.to_string())?.len();
    if len != size {
        return Err(format!("the download has {len} bytes, its extension pins {size}"));
    }
    let mut hash = Sha256::new();
    std::io::copy(&mut fs::File::open(file).map_err(|e| e.to_string())?, &mut hash).map_err(|e| e.to_string())?;
    if hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() != sha {
        return Err("the download does not match the sha256 its extension pins".into());
    }
    Ok(())
}

/// Makes `dir` of checked downloaded files (`check`), replacing what was there: an archive unpacked, any other file
/// under its name.
fn install(files: &[(&Value, &Path)], dir: &Path) -> R<()> {
    let staging = dir.with_file_name(format!(".staging-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let mark = files.iter().map(|(d, _)| d["sha256"].as_str().unwrap_or_default()).collect::<Vec<_>>().join("\n");
    let unpacked = files.iter().try_for_each(|(d, file)| {
        let url = d["url"].as_str().unwrap_or_default();
        if archive(url) {
            let strip = d["strip"].as_u64().unwrap_or(0).to_string();
            tar(&["-xf".as_ref(), file.as_os_str(), "--strip-components".as_ref(), strip.as_ref(), "-C".as_ref(), staging.as_os_str()])
        } else {
            fs::copy(file, staging.join(file_name(url).ok_or("invalid download name")?)).map(drop).map_err(|e| e.to_string())
        }
    })
    .and_then(|_| fs::write(staging.join(MARKER), &mark).map_err(|e| e.to_string()))
    .and_then(|_| {
        let _ = fs::remove_dir_all(dir);
        fs::rename(&staging, dir).map_err(|e| e.to_string())
    });
    if unpacked.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    unpacked
}

/// Copies the files under `from` into `to` where `to` has none yet: an app's `defaults` (the person's changes stay).
fn seed(from: &Path, to: &Path) -> R<()> {
    for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let target = to.join(e.file_name());
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            seed(&e.path(), &target)?;
        } else if !target.exists() {
            fs::copy(e.path(), &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn free_port(preferred: Option<u16>) -> R<u16> {
    for p in preferred.into_iter().chain([0]) {
        if let Ok(l) = TcpListener::bind(("127.0.0.1", p)) {
            return l.local_addr().map(|a| a.port()).map_err(|e| e.to_string());
        }
    }
    Err("no free port".into())
}

/// Whether something answers HTTP on the port with a status under 500 (a 403 without a token, or a 405, is an answer).
fn answers(port: u16, path: &str) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    // HEAD: no body is left unread when the connection closes (a server logs that as a reset).
    if write!(s, "HEAD {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\n\r\n").is_err() {
        return false;
    }
    let mut head = [0u8; 12];
    s.read_exact(&mut head).is_ok() && head.starts_with(b"HTTP/1.")
        && std::str::from_utf8(&head[9..12]).ok().and_then(|c| c.parse::<u16>().ok()).is_some_and(|c| (100..500).contains(&c))
}

fn tail(file: &Path) -> String {
    let bytes = fs::read(file).unwrap_or_default();
    String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(400)..]).trim().to_owned()
}

/// Own (owner request 2026-11-19, BUGS #65): all an app needs before its first start, done when its extension is
/// installed or enabled: its program fetched (`fetch`), then its `setup` commands run in order (no console window; each
/// must succeed; `${extensionPath}`, `${dataPath}`, `${appPath}`), recorded in `<data>/.setup-<app>` so they run again
/// only when they, the program or the extension's version change. Answers `${appPath}`. Blocks: off the window's thread.
/// Own (BUGS #88): `progress` follows it (the store's one progress); a retry resumes after the steps that succeeded.
pub fn prepare(dir: &Path, data: &Path, apps: &Path, app: &Value, progress: &Progress) -> R<Option<PathBuf>> {
    prepare_or_check(dir, data, apps, app, Some(progress))
}

/// Own (owner request 2026-11-19, BUGS #88): `${appPath}` of an app whose preparation is done, or why it is not
/// (`UNPREPARED`): nothing is fetched and nothing is run, so opening a card never downloads.
pub fn prepared(dir: &Path, data: &Path, apps: &Path, app: &Value) -> R<Option<PathBuf>> {
    prepare_or_check(dir, data, apps, app, None)
}

fn prepare_or_check(dir: &Path, data: &Path, apps: &Path, app: &Value, progress: Option<&Progress>) -> R<Option<PathBuf>> {
    let id = app["id"].as_str().filter(|i| word(i)).ok_or("invalid app id")?;
    // One preparation of an app at a time (a check waits for it); different apps side by side (BUGS #88: one lock for
    // all had a terminal's card wait, "Baixando… 0 / 6 MB", behind n8n's npm install).
    let lock = {
        static LOCKS: std::sync::Mutex<Vec<(PathBuf, std::sync::Arc<std::sync::Mutex<()>>)>> = std::sync::Mutex::new(Vec::new());
        let mut all = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
        let key = data.join(id);
        if !all.iter().any(|(k, _)| *k == key) {
            all.push((key.clone(), Default::default()));
        }
        all.iter().find(|(k, _)| *k == key).unwrap().1.clone()
    };
    let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
    // Own (BUGS #83): a `runtime` found on PATH stands for the download; a downloaded one is its folder holding it.
    let runtime = app.get("runtime").map(|r| r["files"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>());
    let own = own_install(app);
    let found = own.clone().or_else(|| runtime.as_ref().and_then(|files| on_path(files, app["runtime"]["version"].as_str().unwrap_or("?"), std::env::var_os("PATH"))));
    let program = match found {
        Some(found) => {
            if let Some(p) = progress { p.got.store(download_size(app), Relaxed) }
            Some(found)
        }
        None if downloads(app).is_empty() => None,
        None => {
            let unpacked = fetch(apps, app, progress)?;
            Some(match &runtime {
                Some(files) => holding(&unpacked, files).ok_or("the download does not hold the files its runtime names")?,
                None => unpacked,
            })
        }
    };
    // The person's own install: a step whose program came with the download (Zed's unpacker) is not run; one of the
    // program itself (VSCodium's, installing its bridge) runs it from their install.
    let missing = |s: &Value| own.as_ref().is_some_and(|own| s["command"].as_str().unwrap_or_default().strip_prefix("${appPath}")
        .is_some_and(|rest| !own.join(rest.trim_start_matches(['/', '\\'])).is_file()));
    let steps: Vec<Value> = app["setup"].as_array().into_iter().flatten().filter(|s| !missing(s)).cloned().collect();
    if steps.is_empty() {
        return Ok(program);
    }
    let steps = &steps;
    let done = data.join(format!(".setup-{id}"));
    // One download: its sha256 (the key it always had); a list: all of it. The person's install is its folder.
    let pinned = match &own {
        Some(own) => json!(own),
        None => app["download"].get("sha256").cloned().unwrap_or_else(|| app["download"].clone()),
    };
    let key = sha256_hex(json!([steps, pinned, read_manifest(dir)?["version"]]).to_string().as_bytes());
    // Own (BUGS #88): the key, then how many steps succeeded; the key alone (as written before) is all of them.
    let from = fs::read_to_string(&done).ok().and_then(|t| {
        let (k, n) = t.split_once('\n').map_or((t.as_str(), steps.len()), |(k, n)| (k, n.trim().parse().unwrap_or(0)));
        (k == key).then_some(n)
    });
    let from = from.unwrap_or(0);
    if from >= steps.len() {
        return Ok(program);
    }
    let p = progress.ok_or(format!("{UNPREPARED}: its setup did not run"))?;
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let vars = [("${extensionPath}", dir.to_string_lossy().into_owned()), ("${dataPath}", data.to_string_lossy().into_owned()),
        ("${appPath}", program.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default())];
    let fill = |t: &str| vars.iter().fold(t.to_owned(), |t, (k, v)| t.replace(k, v));
    for (i, step) in steps.iter().enumerate().skip(from) {
        p.step.store(i + 1, Relaxed);
        let command = fill(step["command"].as_str().unwrap_or_default());
        let child = quiet(&command).args(step["args"].as_array().into_iter().flatten().filter_map(Value::as_str).map(fill))
            .envs(step["env"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), fill(v.as_str().unwrap_or_default()))))
            .current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("{command}: {e}"))?;
        // Own (BUGS #83): in a job, so a long step (n8n's npm install) ends with Orkestri instead of running on alone.
        let (job, mut child) = (job::Job::new()?, child);
        if let Err(e) = job.assign(&child) {
            let _ = child.kill();
            return Err(e);
        }
        let out = child.wait_with_output().map_err(|e| format!("{command}: {e}"))?;
        drop(job);
        if !out.status.success() {
            let said = String::from_utf8_lossy(&[out.stderr, out.stdout].concat()).trim().chars().rev().take(400).collect::<String>().chars().rev().collect::<String>();
            return Err(format!("setup ({command}) failed: {said}"));
        }
        fs::write(&done, format!("{key}\n{}", i + 1)).map_err(|e| e.to_string())?;
    }
    Ok(program)
}

/// Starts app `app` (an entry of `contributes.apps`) of the extension in `dir`, its own files in `data`, and waits
/// until it answers on its port. `last` is `{ port, token }` of its last start: "auto" keeps that port when it is free
/// and the token is kept, so a card made then (and the cookie its page holds) still works. `program` is where its
/// `download` was unpacked (`${appPath}`). A window app (`is_window`) is not waited for. Blocks: call it off the
/// window's thread.
/// Own (BUGS #67): `instance` (a card's id) gives that start a folder of its own, `${instancePath}` =
/// `<data>\instances\<instance>`, which its `defaults` seed (one program per card: VSCodium keys its single instance on
/// it); `env` is added to the manifest's (Orkestri's side of the card, ORKESTRI_BRIDGE).
pub fn start(dir: &Path, data: &Path, app: &Value, last: &Value, program: Option<&Path>, instance: Option<&str>, env: &[(String, String)]) -> R<Running> {
    let s = |k: &str| app[k].as_str().unwrap_or_default();
    let window = is_window(app);
    let port = match app["port"].as_u64() {
        // Own (owner request 2026-11-29, BUGS #393): a window app with `"port": "auto"` (the Craft apps' `--control`)
        // gets one too: its controller reaches the program there, the person only sees its window in the card.
        _ if window && app["port"] != "auto" => 0,
        Some(p) if TcpListener::bind(("127.0.0.1", p as u16)).is_err() => return Err(format!("port {p} is in use")),
        Some(p) => p as u16,
        None => free_port(last["port"].as_u64().map(|p| p as u16))?,
    };
    // `${token}`: a secret for a server that takes one (its card's address carries it).
    // Own (BUGS #393): 64 hex characters (FilmCraft's control token must be; the others take any length).
    let token = last["token"].as_str().filter(|t| t.len() == 32 || t.len() == 64).map_or_else(|| format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()), str::to_owned);
    let program = program.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let own = match instance {
        None => data.to_path_buf(),
        Some(i) if !i.is_empty() && i.len() <= 64 && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') => data.join("instances").join(i),
        Some(i) => return Err(format!("invalid instance {i:?}")),
    };
    let fill = |t: &str| t.replace("${port}", &port.to_string()).replace("${extensionPath}", &dir.to_string_lossy()).replace("${dataPath}", &data.to_string_lossy())
        .replace("${token}", &token).replace("${appPath}", &program).replace("${instancePath}", &own.to_string_lossy())
        // Own (BUGS #74c): the card's id itself (Warp names its single-instance lock after it).
        .replace("${instance}", instance.unwrap_or_default());
    fs::create_dir_all(&own).map_err(|e| e.to_string())?;
    if let Some(defaults) = app["defaults"].as_str() {
        seed(&inside(dir, defaults)?, &own)?;
    }
    let log_file = own.join(format!("{}.log", s("id")));
    let log = fs::File::create(&log_file).map_err(|e| e.to_string())?;
    let launch = (fill(s("command")), dir.join(fill(app["cwd"].as_str().unwrap_or("."))),
        app["env"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), fill(v.as_str().unwrap_or_default()))).chain(env.iter().cloned()).collect::<Vec<_>>());
    let mut command = quiet(&launch.0);
    command.args(app["args"].as_array().into_iter().flatten().filter_map(Value::as_str).map(fill))
        .current_dir(&launch.1).envs(launch.2.iter().cloned())
        .stdin(Stdio::null()).stdout(log.try_clone().map_err(|e| e.to_string())?).stderr(log);
    let job = job::Job::new()?;
    // ponytail: a process the program starts in its first instants, before it is put in the job, escapes it; start
    // suspended (CreateProcess by hand) if that is ever seen.
    let mut child = command.spawn().map_err(|e| format!("{}: {e}", s("command")))?;
    if let Err(e) = job.assign(&child) {
        let _ = child.kill();
        return Err(e);
    }
    let url = if window { String::new() } else { format!("http://127.0.0.1:{port}{}", fill(app["path"].as_str().unwrap_or("/"))) };
    let running = Running { port, url, token: token.clone(), job, child, launch };
    if window {
        return Ok(running);
    }
    let deadline = Instant::now() + Duration::from_millis(app["startTimeoutMs"].as_u64().unwrap_or(20_000));
    let health = app["health"].as_str().unwrap_or("/");
    loop {
        if answers(port, health) {
            return Ok(running);
        }
        // A launcher may end once it has started the real program (code.cmd does): the job tells whether any is left.
        if !running.alive() {
            let mut running = running;
            let code = running.child.try_wait().ok().flatten().map_or(String::new(), |s| format!(" ({s})"));
            return Err(format!("{} ended{code} before answering: {}", s("command"), tail(&log_file)));
        }
        if Instant::now() > deadline {
            return Err(format!("{} did not answer on port {port}: {}", s("command"), tail(&log_file)));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Own (owner request 2026-11-19, BUGS #94): the program of a package that speaks for its app or card to Orkestri
/// (`controller`, docs/store.md "Controllers"): its command line with `fill` applied (the app's placeholders), the card's
/// context in `env`, started in the package folder `dir`, with no console window. What runs it decides how: once per op
/// (`ask`) or kept alive (`keep`).
pub fn controller(dir: &Path, spec: &Value, fill: &dyn Fn(&str) -> String, env: &[(String, String)]) -> R<Command> {
    let c = spec.get("controller").filter(|c| c.is_object()).ok_or("it has no controller")?;
    let mut cmd = quiet(fill(c["command"].as_str().unwrap_or_default()));
    cmd.args(c["args"].as_array().into_iter().flatten().filter_map(Value::as_str).map(fill))
        .envs(c["env"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), fill(v.as_str().unwrap_or_default()))))
        .envs(env.iter().cloned()).current_dir(dir);
    Ok(cmd)
}

/// A controller run for one op: `op` and its arguments after its own; what it printed, or (exit code not 0) why it
/// failed. Its tree is ended after `wait`.
pub fn ask(mut cmd: Command, op: &str, args: &[String], wait: Duration) -> R<String> {
    let child = cmd.arg(op).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("its controller did not start: {e}"))?;
    let job = job::Job::new()?;
    job.assign(&child)?;
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || drop(tell.send(child.wait_with_output())));
    let out = match told.recv_timeout(wait) {
        Ok(out) => out.map_err(|e| e.to_string())?,
        // The job ends the tree (kill on close), which lets the thread go.
        Err(_) => return Err("its controller did not answer in time".into()),
    };
    let said = |b: &[u8]| String::from_utf8_lossy(b).trim_end().to_owned();
    match out.status.success() {
        true => Ok(said(&out.stdout)),
        false => Err(Some(said(&out.stderr)).filter(|e| !e.trim().is_empty()).unwrap_or_else(|| said(&out.stdout))),
    }
}

/// A controller kept alive (a card's kernel): its tree in a job, ended when this is dropped.
pub struct Kept {
    job: job::Job,
    pub child: std::process::Child,
}

impl Kept {
    pub fn alive(&self) -> bool {
        self.job.active() > 0
    }
    /// Ends its tree now (it is ended anyway when this is dropped).
    pub fn end(&self) {
        self.job.end();
    }
}

/// Starts a controller to keep: its stdin and stdout piped (one JSON line each way per op), its errors to `log`.
pub fn keep(mut cmd: Command, log: &Path) -> R<Kept> {
    let err = fs::File::create(log).map_err(|e| e.to_string())?;
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(err).spawn().map_err(|e| format!("its controller did not start: {e}"))?;
    let job = job::Job::new()?;
    if let Err(e) = job.assign(&child) {
        let _ = child.kill();
        return Err(e);
    }
    Ok(Kept { job, child })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BUGS #359: orkestri.handy's card prepares Handy for real (downloads 31 MB, unpacks the MSI): its controller is
    /// there afterwards. Ignored: network and msiexec.
    #[test]
    #[ignore]
    fn handy_is_prepared_into_its_own_folder() {
        let t = Tmp::new();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions-samples/orkestri.handy");
        let m: Value = serde_json::from_slice(&fs::read(dir.join("orkestri-extension.json")).unwrap()).unwrap();
        validate(&m, "0.1.82", &dir).unwrap();
        let card = m["contributes"]["cards"].as_array().unwrap().iter().find(|c| for_this_os(c)).unwrap();
        let app = prepare(&dir, &t.0.join("data"), &t.0.join("apps"), card, &Progress::default()).unwrap().unwrap();
        let exe = card["controller"]["command"].as_str().unwrap().replace("${appPath}", &app.to_string_lossy());
        assert!(Path::new(&exe).is_file(), "{exe}");
    }

    struct Tmp(PathBuf);
    impl Tmp {
        fn new() -> Tmp {
            let p = std::env::temp_dir().join(format!("ork-ext-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn every_process_is_started_without_a_console_window() {
        // BUGS #70: a `Command::new` outside `quiet` would flash a console over the app.
        let code = include_str!("lib.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        assert_eq!(code.matches("Command::new(").count(), 1, "only quiet() makes a Command");
    }

    fn theme_manifest(version: &str) -> Value {
        json!({ "id": "orkestri.sepia", "name": "Orkestri Sépia", "version": version, "publisher": "orkestri", "kinds": ["contributions"],
            "contributes": { "themes": [{ "id": "sepia", "label": "Sépia", "base": "light", "colors": { "background": "#f4ecd8", "accent": "#a0522d" } }],
                "terminalPresets": [{ "id": "py", "name": "Python", "command": "python" }], "prompts": [{ "name": "Revisar", "file": "prompts/review.md" }] } })
    }

    /// A zip of `manifest` (and a prompt file), made with the system's tar as a publisher would.
    fn package(dir: &Path, manifest: &Value) -> PathBuf {
        let src = dir.join(format!("src-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(src.join("prompts")).unwrap();
        fs::write(src.join(MANIFEST), manifest.to_string()).unwrap();
        fs::write(src.join("prompts/review.md"), "Revise o diff.").unwrap();
        let zip = dir.join(format!("{}.zip", uuid::Uuid::new_v4()));
        tar(&["-a".as_ref(), "-cf".as_ref(), zip.as_os_str(), "-C".as_ref(), src.as_os_str(), MANIFEST.as_ref(), "prompts".as_ref()]).unwrap();
        zip
    }

    #[test]
    fn manifest_rules() {
        let t = Tmp::new();
        fs::create_dir_all(t.0.join("prompts")).unwrap();
        fs::write(t.0.join("prompts/review.md"), "x").unwrap();
        let good = theme_manifest("1.0.0");
        validate(&good, "0.1.0", &t.0).unwrap();
        let app = json!({ "id": "orkestri.files", "name": "Arquivos", "version": "0.1.0", "publisher": "orkestri", "kinds": ["app"], "permissions": ["process", "localhost"],
            "contributes": { "apps": [{ "id": "server", "name": "Servidor", "command": "python", "args": ["-m", "http.server", "${port}"], "port": "auto", "health": "/" }] } });
        validate(&app, "0.1.0", &t.0).unwrap();
        let bad = |patch: Value, base: &Value| {
            let mut m = base.clone();
            for (k, v) in patch.as_object().unwrap() {
                m[k] = v.clone();
            }
            validate(&m, "0.1.0", &t.0).unwrap_err()
        };
        assert!(bad(json!({ "id": "Sepia" }), &good).contains("invalid id"));
        assert!(bad(json!({ "publisher": "other" }), &good).contains("publisher"));
        assert!(bad(json!({ "version": "1.0" }), &good).contains("x.y.z"));
        assert!(bad(json!({ "minAppVersion": "9.0.0" }), &good).contains("needs Orkestri 9.0.0"));
        // Item 77: the author of the content, shown in the publisher's place.
        let mut credited = good.clone();
        (credited["author"], credited["authorUrl"]) = (json!("Marcos Gabriel"), json!("https://marketplace.visualstudio.com/items?itemName=MarcosGabriel.lucid-volcano"));
        validate(&credited, "0.1.0", &t.0).unwrap();
        for author in [json!(""), json!(" "), json!(7), json!("x".repeat(101))] {
            assert!(bad(json!({ "author": author }), &good).contains("author must"));
        }
        for url in ["http://example.com", "example.com"] {
            assert!(bad(json!({ "authorUrl": url }), &good).contains("authorUrl"));
        }
        assert!(bad(json!({ "permissions": ["everything"] }), &good).contains("unknown permissions"));
        assert!(bad(json!({ "kinds": ["plugin"] }), &good).contains("not supported"));
        assert!(bad(json!({ "kinds": ["app"] }), &good).contains("needs the kind"));
        assert!(bad(json!({ "contributes": { "themes": [{ "id": "x", "label": "X", "base": "light", "colors": { "font": "#fff" } }] } }), &good).contains("unknown token"));
        assert!(bad(json!({ "contributes": { "themes": [{ "id": "x", "label": "X", "base": "light", "colors": { "fg": "red" } }] } }), &good).contains("#rgb"));
        // BUGS #118: a theme's backdrop is a template of the app or a picture or video of the package.
        fs::create_dir_all(t.0.join("media")).unwrap();
        fs::write(t.0.join("media/sea.mp4"), b"mp4").unwrap();
        let themed = |b: Value| json!({ "contributes": { "themes": [{ "id": "x", "label": "X", "base": "dark", "colors": {}, "backdrop": b }] } });
        for b in [json!({ "template": "aurora", "dim": 0.4, "grid": false }), json!({ "file": "media/sea.mp4", "fit": "contain", "blur": 0 })] {
            let mut m = good.clone();
            m["contributes"] = themed(b)["contributes"].clone();
            validate(&m, "0.1.0", &t.0).unwrap();
        }
        for (b, says) in [(json!({ "template": "sunset" }), "unknown template"), (json!({ "file": "media/gone.png" }), "missing"), (json!({ "file": "../x.png" }), "inside"),
            (json!({ "file": "run.exe" }), "must be one of"), (json!({ "template": "rain", "file": "media/sea.mp4" }), "not both"), (json!({ "template": "rain", "dim": 2 }), "dim"),
            (json!({ "template": "rain", "fit": "tile" }), "fit"), (json!({ "template": "rain", "sound": true }), "unknown key"), (json!("rain"), "object")] {
            assert!(bad(themed(b.clone()), &good).contains(says), "{b}: {says}");
        }
        // BUGS #144: and how its connections move: the way, the curve and the time, each optional.
        let moving = |a: Value| json!({ "contributes": { "themes": [{ "id": "x", "label": "X", "base": "dark", "colors": {}, "linkAnimation": a }] } });
        for a in [json!({}), json!({ "style": "glow" }), json!({ "style": "dot", "curve": "out", "ms": 900 })] {
            let mut m = good.clone();
            m["contributes"] = moving(a)["contributes"].clone();
            validate(&m, "0.1.0", &t.0).unwrap();
        }
        for (a, says) in [(json!({ "style": "spin" }), "style must be"), (json!({ "curve": "bounce" }), "curve must be"), (json!({ "ms": 50 }), "ms must be"),
            (json!({ "ms": "slow" }), "ms must be"), (json!({ "speed": 1 }), "unknown key"), (json!("glow"), "object")] {
            assert!(bad(moving(a.clone()), &good).contains(says), "{a}: {says}");
        }
        assert!(bad(json!({ "contributes": { "prompts": [{ "name": "X", "file": "../secret.md" }] } }), &good).contains("inside"));
        assert!(bad(json!({ "contributes": { "prompts": [{ "name": "X", "file": "C:/secret.md" }] } }), &good).contains("inside"));
        assert!(bad(json!({ "contributes": { "roles": [] } }), &good).contains("not supported"));
        // BUGS #64: the icon is a glyph name or a PNG/SVG file of the extension, up to 64 KB; the index carries it.
        fs::write(t.0.join("icon.png"), b"\x89PNG\r\n\x1a\nrest").unwrap();
        fs::write(t.0.join("logo.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
        fs::write(t.0.join("big.png"), [b"\x89PNG\r\n\x1a\n".as_slice(), &[0; MAX_ICON]].concat()).unwrap();
        for icon in ["code", "icon.png", "logo.svg"] {
            let mut m = good.clone();
            m["icon"] = json!(icon);
            validate(&m, "0.1.0", &t.0).unwrap();
        }
        for icon in [json!("missing.png"), json!("prompts/review.md"), json!("big.png"), json!("../icon.png"), json!(3)] {
            assert!(bad(json!({ "icon": icon }), &good).contains("icon"), "{icon}");
        }
        assert_eq!(index_icon(&t.0, &json!({ "icon": "code" })).unwrap(), "code");
        assert_eq!(index_icon(&t.0, &json!({ "icon": "icon.png" })).unwrap(), "data:image/png;base64,iVBORw0KGgpyZXN0");
        assert!(index_icon(&t.0, &json!({ "icon": "logo.svg" })).unwrap().starts_with("data:image/svg+xml;base64,"));
        assert!(index_icon(&t.0, &json!({})).is_none());
        assert!(bad(json!({ "permissions": ["process"] }), &app).contains("\"localhost\""));
        assert!(bad(json!({ "contributes": { "apps": [{ "id": "s", "name": "S", "command": "x", "port": 80 }] } }), &app).contains("port"));
        // Item 59: a window app (VSCodium) needs no local server; its download is pinned and needs the network.
        fs::create_dir_all(t.0.join("defaults")).unwrap();
        let sha = "a".repeat(64);
        let editor = json!({ "id": "editor", "name": "VSCodium", "command": "${appPath}/VSCodium.exe", "window": true, "icon": "code", "defaults": "defaults",
            "download": { "url": "https://example.invalid/v.zip", "sha256": sha, "size": 10, "version": "1.143.17232" } });
        let window = json!({ "id": "orkestri.vscodium", "name": "VSCodium", "version": "1.0.0", "publisher": "orkestri", "kinds": ["app"],
            "permissions": ["process", "network", "files"], "contributes": { "apps": [editor] } });
        validate(&window, "0.1.0", &t.0).unwrap();
        let with = |patch: Value| {
            let mut m = window.clone();
            for (k, v) in patch.as_object().unwrap() {
                m["contributes"]["apps"][0][k] = v.clone();
            }
            validate(&m, "0.1.0", &t.0)
        };
        assert!(with(json!({ "window": "yes" })).unwrap_err().contains("true or false"));
        assert!(with(json!({ "window": false })).unwrap_err().contains("\"localhost\""));
        assert!(with(json!({ "download": { "url": "http://x/v.zip", "sha256": sha, "size": 10, "version": "1" } })).unwrap_err().contains("download"));
        assert!(with(json!({ "download": { "url": "https://x/v.zip", "sha256": "A".repeat(64), "size": 10, "version": "1" } })).unwrap_err().contains("download"));
        assert!(with(json!({ "download": { "url": "https://x/v.zip", "sha256": sha, "size": 10, "version": "../1" } })).unwrap_err().contains("download"));
        assert!(with(json!({ "icon": "Code!" })).unwrap_err().contains("icon"));
        assert!(with(json!({ "defaults": "../x" })).unwrap_err().contains("inside"));
        assert!(with(json!({ "defaults": "missing" })).unwrap_err().contains("folder"));
        let mut offline = window.clone();
        offline["permissions"] = json!(["process"]);
        assert!(validate(&offline, "0.1.0", &t.0).unwrap_err().contains("\"network\""));
        offline["permissions"] = json!([]);
        assert!(validate(&offline, "0.1.0", &t.0).unwrap_err().contains("\"process\""));
        // orkestri-releases#1: the person's own install stands for the download: folders under their known folders.
        assert!(with(json!({ "installed": ["{LocalAppData}\\Programs\\VSCodium", "{ProgramFiles}"] })).is_ok());
        for bad in [json!([]), json!(["C:\\Tools"]), json!(["{ProgramFiles}\\..\\x"]), json!(["{ProgramFilesX}"]), json!("x")] {
            assert!(with(json!({ "installed": bad })).unwrap_err().contains("installed"), "{bad}");
        }
        let mine = t.0.join("mine");
        fs::create_dir_all(mine.join("zed")).unwrap();
        let zed = |dirs: Value| json!({ "command": "${appPath}/zed/Zed.exe", "installed": dirs });
        assert_eq!(own_install(&zed(json!([mine]))), None, "not there yet");
        fs::write(mine.join("zed").join("Zed.exe"), "").unwrap();
        assert_eq!(own_install(&zed(json!(["C:\\nowhere", mine]))), Some(mine.clone()));
        assert!(expand_known("{LocalAppData}\\Programs").is_absolute() && !expand_known("{LocalAppData}").to_string_lossy().contains('{'));
        // Item 65: setup steps are { command, args, env } only.
        assert!(with(json!({ "setup": [{ "command": "${appPath}/x.exe", "args": ["--y"], "env": { "A": "1" } }] })).is_ok());
        assert!(with(json!({ "setup": [{ "command": "x", "cwd": "/" }] })).unwrap_err().contains("setup"));
        assert!(with(json!({ "setup": [{ "args": ["x"] }] })).unwrap_err().contains("setup"));
        // Item 72: a list of downloads; the zoom of a settings file.
        let file = |name: &str| json!({ "url": format!("https://x/{name}"), "sha256": sha, "size": 10, "version": "1.0.0" });
        assert!(with(json!({ "download": [file("Zed.exe"), file("unpack.zip")] })).is_ok());
        assert!(with(json!({ "download": [] })).unwrap_err().contains("download"));
        assert!(with(json!({ "download": [file("a.zip"), file("b.zip"), file("c.zip"), file("d.zip"), file("e.zip")] })).unwrap_err().contains("download"));
        assert!(with(json!({ "download": [file("Zed.exe"), file("")] })).unwrap_err().contains("download"));
        assert!(with(json!({ "zoom": { "file": "config/settings.json", "sizes": { "ui_font_size": 16, "buffer_font_size": 15 } } })).is_ok());
        for bad in [json!({ "file": "../settings.json", "sizes": { "a": 16 } }), json!({ "file": "C:/s.json", "sizes": { "a": 16 } }), json!({ "file": "s.json", "sizes": {} }),
            json!({ "file": "s.json", "sizes": { "a": 2 } }), json!({ "file": "s.json", "sizes": { "a": 16 }, "x": 1 })] {
            assert!(with(json!({ "zoom": bad })).unwrap_err().contains("zoom"), "{bad}");
        }
        // Item 82: Alacritty: `run` typed, its font size a `section.key` of a TOML file.
        assert!(with(json!({ "typeRun": true, "zoom": { "file": "orkestri.toml", "sizes": { "font.size": 11 } } })).is_ok());
        assert!(with(json!({ "typeRun": "yes" })).unwrap_err().contains("typeRun"));
        assert!(with(json!({ "zoom": { "file": "o.toml", "sizes": { "font..size": 11 } } })).unwrap_err().contains("zoom"));
        // BUGS #104: Warp: its whole UI zoomed by a percent key (its font size stays the person's).
        assert!(with(json!({ "zoom": { "file": "warp/config/settings.toml", "percent": "appearance.window.zoom_level" } })).is_ok());
        for bad in [json!({ "file": "s.toml" }), json!({ "file": "s.toml", "percent": "a..b" }), json!({ "file": "s.toml", "percent": 100 })] {
            assert!(with(json!({ "zoom": bad })).unwrap_err().contains("zoom"), "{bad}");
        }
        // Item 94: the package's controller, or its own program over the bridge.
        assert!(with(json!({ "controller": { "command": "${extensionPath}/controller.exe", "args": ["x"], "env": { "A": "${pid}" } } })).is_ok());
        assert!(with(json!({ "controller": "bridge" })).is_ok());
        // BUGS #97: a terminal, with its way in for an ask.
        assert!(with(json!({ "kind": "terminal", "typeRun": true })).is_ok());
        assert!(with(json!({ "kind": "terminal", "controller": { "command": "x" } })).is_ok());
        for bad in [json!({ "kind": "terminal" }), json!({ "kind": "editor", "typeRun": true })] {
            assert!(with(bad.clone()).unwrap_err().contains("kind must be"), "{bad}");
        }
        for bad in [json!("cli"), json!({ "args": ["x"] }), json!({ "command": "x", "keep": true }), json!({ "command": "x", "env": { "A": 1 } })] {
            assert!(with(json!({ "controller": bad })).unwrap_err().contains("controller"), "{bad}");
        }
        // BUGS #110: the blocks of a service (n8n's nodes) name it, nothing else.
        let blocks = |card: Value| {
            let mut m = app.clone();
            m["contributes"]["apps"] = json!([{ "id": "n8n", "name": "n8n", "command": "node", "port": "auto", "controller": "bridge", "service": true }]);
            m["contributes"]["cards"] = json!([card]);
            validate(&m, "0.1.0", &t.0)
        };
        assert!(blocks(json!({ "id": "block", "kind": "serviceBlock", "service": "n8n" })).is_ok());
        for bad in [json!({ "id": "block", "kind": "serviceBlock", "service": "nope" }), json!({ "id": "block", "kind": "serviceBlock", "service": "n8n", "controller": { "command": "x" } })] {
            assert!(blocks(bad.clone()).unwrap_err().contains("serviceBlock"), "{bad}");
        }
        // BUGS #102: a service (a web app kept on) and the item cards of what it holds.
        assert!(with(json!({ "service": true })).unwrap_err().contains("service must be"), "not of a window app");
        let server = json!({ "id": "n8n", "name": "n8n", "command": "node", "icon": "zap", "port": "auto", "controller": "bridge", "service": true });
        let services = |apps: Value| {
            let mut m = app.clone();
            m["contributes"]["apps"] = apps;
            validate(&m, "0.1.0", &t.0)
        };
        let flow = json!({ "id": "workflow", "name": "Workflow", "icon": "zap", "item": "n8n" });
        assert!(services(json!([server, flow])).is_ok());
        let mut off = server.clone();
        off["service"] = json!("yes");
        assert!(services(json!([off, flow])).unwrap_err().contains("service must be"));
        off.as_object_mut().unwrap().remove("service");
        assert!(services(json!([off, flow])).unwrap_err().contains("item names a service"));
        for bad in [json!({ "item": "nope" }), json!({ "command": "x" }), json!({ "icon": "Zap!" })] {
            let mut f = flow.clone();
            f.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
            assert!(services(json!([server, f])).is_err(), "{bad}");
        }
        // Item 63: false, or a manual of the extension the agents get; nothing else.
        fs::write(t.0.join("AGENTS.md"), "`orkestri code \"X\" read`").unwrap();
        let agents = |a: Value| {
            let mut m = window.clone();
            m["agents"] = a;
            validate(&m, "0.1.0", &t.0)
        };
        assert!(agents(json!(false)).is_ok() && agents(json!({ "manual": "AGENTS.md" })).is_ok());
        for bad in [json!(true), json!({}), json!({ "manual": "AGENTS.md", "extra": 1 }), json!("AGENTS.md")] {
            assert!(agents(bad).unwrap_err().contains("agents must be"));
        }
        assert!(agents(json!({ "manual": "../AGENTS.md" })).unwrap_err().contains("inside"));
        assert!(agents(json!({ "manual": "missing.md" })).unwrap_err().contains("missing"));
        fs::write(t.0.join("long.md"), "x".repeat(MAX_MANUAL + 1)).unwrap();
        assert!(agents(json!({ "manual": "long.md" })).unwrap_err().contains("4096"));
        // BUGS #86: an extension unlocks a built-in card kind and brings what it runs on (a download, its setup).
        let python = json!({ "url": "https://x/cpython-3.12.16%2B20261110-install_only.tar.gz", "sha256": sha, "size": 10, "version": "3.12.16", "strip": 1 });
        let cards = json!({ "id": "orkestri.jupyter", "name": "Jupyter", "version": "1.0.0", "publisher": "orkestri", "kinds": ["app"], "permissions": ["process", "network"],
            "contributes": { "cards": [{ "id": "kernel", "kind": "notebookCell", "download": python, "setup": [{ "command": "${appPath}/python.exe", "args": ["-m", "pip"] }] }] } });
        validate(&cards, "0.1.0", &t.0).unwrap();
        let card = |patch: Value| {
            let mut m = cards.clone();
            for (k, v) in patch.as_object().unwrap() {
                m["contributes"]["cards"][0][k] = v.clone();
            }
            validate(&m, "0.1.0", &t.0)
        };
        assert!(card(json!({ "kind": "terminal" })).unwrap_err().contains("kind must be one of"));
        assert!(card(json!({ "command": "x" })).unwrap_err().contains("{ id, kind, download, setup, controller }"));
        // BUGS #94: the card's controller (Jupyter's kernel.py on its Python), a command line.
        assert!(card(json!({ "controller": { "command": "${appPath}/python.exe", "args": ["${extensionPath}/kernel.py"] } })).is_ok());
        assert!(card(json!({ "controller": "bridge" })).unwrap_err().contains("contributes.cards: controller"));
        assert!(card(json!({ "setup": [{ "args": ["x"] }] })).unwrap_err().contains("contributes.cards: setup"));
        assert!(card(json!({ "download": { "url": "https://x/a b.zip", "sha256": sha, "size": 10, "version": "1" } })).unwrap_err().contains("contributes.cards: download"));
        let mut plain = cards.clone();
        plain["kinds"] = json!(["contributions"]);
        assert!(validate(&plain, "0.1.0", &t.0).unwrap_err().contains("needs the kind \"app\""));
        plain = cards.clone();
        plain["permissions"] = json!(["network"]);
        assert!(validate(&plain, "0.1.0", &t.0).unwrap_err().contains("\"process\""));
        plain["permissions"] = json!(["process"]);
        assert!(validate(&plain, "0.1.0", &t.0).unwrap_err().contains("\"network\""));
        // BUGS #90: or a folder of the package that holds what it runs on.
        let inside_it = |entry: Value| {
            let mut m = cards.clone();
            m["contributes"]["cards"] = json!([entry]);
            validate(&m, "0.1.0", &t.0)
        };
        assert!(inside_it(json!({ "id": "kernel", "kind": "notebookCell", "path": "python" })).is_ok());
        assert!(inside_it(json!({ "id": "kernel", "kind": "notebookCell", "path": "../python" })).unwrap_err().contains("inside"));
        assert!(inside_it(json!({ "id": "kernel", "kind": "notebookCell", "path": "python", "download": python })).unwrap_err().contains("instead of"));
        // Own (2026-11-26): the Docker card: only its controller (the package's program), nothing to unpack or fetch.
        let docker = json!({ "id": "docker", "kind": "docker", "controller": { "command": "${extensionPath}/docker-panel.exe", "args": ["stdio"] } });
        assert!(inside_it(docker).is_ok());
        assert!(inside_it(json!({ "id": "docker", "kind": "dockerish", "controller": { "command": "x" } })).unwrap_err().contains("kind must be one of"));
        // Owner verdict 2026-11-26: the SSH card, Orkestri's own, its controller in a folder of the package.
        let ssh = json!({ "id": "ssh", "kind": "ssh", "path": "bin", "controller": { "command": "${appPath}/ssh-panel.exe", "args": ["stdio"] } });
        assert!(inside_it(ssh.clone()).is_ok());
        let mut no_process = cards.clone();
        (no_process["contributes"]["cards"], no_process["permissions"]) = (json!([ssh]), json!(["network", "files"]));
        assert!(validate(&no_process, "0.1.0", &t.0).unwrap_err().contains("\"process\""));
    }

    // Items 63/67: the samples are valid and say whether they work with the agents; VSCodium's bridge.vsix is exactly
    // its bridge/ sources (rebuilt as its README says).
    #[test]
    fn samples_are_valid_and_the_bridge_package_is_its_sources() {
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions-samples");
        // A package's folder is named after its id; others (`craft-control`, the Craft packages' shared controller) are not.
        for e in fs::read_dir(&samples).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains('.')) {
            let m = read_manifest(&e.path()).unwrap();
            validate(&m, "99.0.0", &e.path()).unwrap();
            assert!(m.get("agents").is_some(), "{} says whether it works with the agents", e.path().display());
        }
        let t = Tmp::new();
        let x = samples.join("orkestri.vscodium");
        // VSCodium needs the app that has its bridge, setup and per-card folders (0.1.2); BUGS #93/#94: its folder and
        // `"controller": "bridge"`, 0.1.8.
        let m = read_manifest(&x).unwrap();
        assert_eq!(validate(&m, "0.1.7", &x).unwrap_err(), "needs Orkestri 0.1.8 or later");
        validate(&m, "0.1.8", &x).unwrap();
        // Item 72: Zed needs the app with download lists, `zoom` and `${folder}`; BUGS #94: its controller, 0.1.8.
        let zed = samples.join("orkestri.zed");
        assert_eq!(validate(&read_manifest(&zed).unwrap(), "0.1.7", &zed).unwrap_err(), "needs Orkestri 0.1.8 or later");
        // Item 78: WezTerm; BUGS #94: its controller (0.1.8); BUGS #97: a terminal, 0.1.9.
        let wez = samples.join("orkestri.wezterm");
        assert_eq!(validate(&read_manifest(&wez).unwrap(), "0.1.8", &wez).unwrap_err(), "needs Orkestri 0.1.9 or later");
        // Item 83: n8n needs the app with `runtime`, web apps prepared and bridged, and `code` on their cards (0.1.5);
        // BUGS #94: `"controller": "bridge"`, any op passed on, 0.1.8; BUGS #102: a service with its workflow cards, 0.1.11.
        let n8n = samples.join("orkestri.n8n");
        assert_eq!(validate(&read_manifest(&n8n).unwrap(), "0.1.10", &n8n).unwrap_err(), "needs Orkestri 0.1.11 or later");
        // BUGS #102: no package's script runs taskkill (a tree by a process id reaches programs whose dead parent had it).
        fn scripts(dir: &Path, out: &mut Vec<PathBuf>) {
            for e in fs::read_dir(dir).unwrap().flatten() {
                match e.path() {
                    // Jupyter's bundled Python is not a script of ours.
                    p if p.is_dir() && !p.ends_with("python") => scripts(&p, out),
                    p if p.extension().is_some_and(|x| ["js", "py", "ps1", "cmd", "lua", "rs"].contains(&x.to_str().unwrap_or_default())) => out.push(p),
                    _ => {}
                }
            }
        }
        let mut found = vec![];
        scripts(&samples, &mut found);
        for f in found {
            let text = fs::read_to_string(&f).unwrap_or_default();
            assert!(!text.contains("'taskkill'") && !text.contains("\"taskkill\""), "{} runs taskkill", f.display());
        }
        // BUGS #86/#90: Jupyter needs `contributes.cards` with `path` (its Python inside); BUGS #94: its kernel's
        // controller, 0.1.8.
        // Owner verdict 2026-11-26: SSH 2.0.0 is the native card (`contributes.cards` kind `ssh`), 0.1.70.
        let ssh = samples.join("orkestri.ssh");
        assert_eq!(validate(&read_manifest(&ssh).unwrap(), "0.1.69", &ssh).unwrap_err(), "needs Orkestri 0.1.70 or later");
        assert!(ssh.join("bin").join("ssh-panel.exe").is_file(), "the SSH card's controller is in its package");
        let jupyter = samples.join("orkestri.jupyter");
        assert_eq!(validate(&read_manifest(&jupyter).unwrap(), "0.1.7", &jupyter).unwrap_err(), "needs Orkestri 0.1.8 or later");
        tar(&["-xf".as_ref(), x.join("bridge.vsix").as_os_str(), "-C".as_ref(), t.0.as_os_str()]).unwrap();
        for f in ["package.json", "extension.js"] {
            assert_eq!(fs::read(t.0.join("extension").join(f)).unwrap(), fs::read(x.join("bridge").join(f)).unwrap(), "{f}");
        }
    }

    // Item 83: an interpreter on PATH of the version asked (and holding the files asked) stands for the download; a
    // downloaded one is found in the folder its zip wraps it in.
    #[test]
    fn a_runtime_on_path_stands_for_its_download() {
        let t = Tmp::new();
        let sys = t.0.join("sys");
        fs::create_dir_all(sys.join("lib")).unwrap();
        fs::write(sys.join("prog.cmd"), "@echo v24.22.3").unwrap();
        fs::write(sys.join("lib/npm.js"), "").unwrap();
        let path = |dirs: &[&Path]| Some(std::env::join_paths(dirs).unwrap());
        let files = ["prog.cmd", "lib/npm.js"];
        assert_eq!(on_path(&files, "v24.", path(&[&t.0.join("nowhere"), &sys])), Some(sys.clone()));
        assert_eq!(on_path(&files, "v26.", path(&[&sys])), None, "another version");
        assert_eq!(on_path(&["prog.cmd", "lib/other.js"], "v24.", path(&[&sys])), None, "a file missing");
        assert_eq!(holding(&t.0, &files), Some(sys.clone()), "the folder in the download");
        assert_eq!(holding(&sys, &files), Some(sys.clone()));
        assert_eq!(holding(&t.0, &["x.exe"]), None);
        let sha = "a".repeat(64);
        let m = |runtime: Value, download: bool| {
            let mut app = json!({ "id": "n8n", "name": "n8n", "icon": "zap", "command": "${appPath}/node.exe", "port": "auto", "runtime": runtime });
            if download {
                app["download"] = json!({ "url": "https://x/node.zip", "sha256": sha, "size": 10, "version": "24.22.3" });
            }
            validate(&json!({ "id": "orkestri.n8n", "name": "n8n", "version": "1.0.0", "publisher": "orkestri", "kinds": ["app"],
                "permissions": ["process", "localhost", "network"], "contributes": { "apps": [app] } }), "0.1.0", &t.0)
        };
        m(json!({ "files": ["node.exe", "node_modules/npm/bin/npm-cli.js"], "version": "v24." }), true).unwrap();
        assert!(m(json!({ "files": ["node.exe"], "version": "v24." }), false).unwrap_err().contains("runtime"), "no download to fall back on");
        for bad in [json!({ "files": [], "version": "v24." }), json!({ "files": ["../node.exe"], "version": "v24." }), json!({ "files": ["node.exe"] }),
            json!({ "files": ["node.exe"], "version": "" }), json!({ "files": ["node.exe"], "version": "v24.", "x": 1 }), json!("node")] {
            assert!(m(bad.clone(), true).unwrap_err().contains("runtime"), "{bad}");
        }
    }

    // Item 65: an app is prepared once (download, then its setup commands); again only when its setup changes. BUGS #88:
    // `prepared` only checks (it runs nothing); a retry resumes after the steps that succeeded.
    #[test]
    fn setup_runs_once_after_the_download() {
        let t = Tmp::new();
        fs::write(t.0.join(MANIFEST), json!({ "version": "1.0.0" }).to_string()).unwrap();
        let (data, apps) = (t.0.join("data"), t.0.join("apps"));
        let ran = || fs::read_to_string(data.join("ran.txt")).unwrap().split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let app = |text: &str| json!({ "id": "editor", "setup": [{ "command": "cmd.exe", "args": ["/c", format!("echo {text}>>${{dataPath}}\\ran.txt")] }] });
        let p = Progress::default();
        assert!(prepared(&t.0, &data, &apps, &app("one")).unwrap_err().starts_with(UNPREPARED));
        assert!(!data.join("ran.txt").exists(), "a check runs nothing");
        assert_eq!(prepare(&t.0, &data, &apps, &app("one"), &p).unwrap(), None);
        prepare(&t.0, &data, &apps, &app("one"), &p).unwrap();
        assert_eq!(ran(), ["one"], "done once");
        assert_eq!(prepared(&t.0, &data, &apps, &app("one")).unwrap(), None);
        prepare(&t.0, &data, &apps, &app("two"), &p).unwrap();
        assert_eq!(ran(), ["one", "two"]);
        let fails = json!({ "id": "editor", "setup": [{ "command": "cmd.exe", "args": ["/c", "echo nope & exit 4"] }] });
        assert!(prepare(&t.0, &data, &apps, &fails, &p).unwrap_err().contains("nope"));
        // Three steps, the second failing until a file exists: the retry runs the second and the third only.
        let flag = t.0.join("flag");
        let step = |line: String| json!({ "command": "cmd.exe", "args": ["/c", line] });
        let three = json!({ "id": "editor", "setup": [step("echo a>>${dataPath}\\ran.txt".into()), step(format!("if not exist {} exit 5", flag.display())),
            step("echo c>>${dataPath}\\ran.txt".into())] });
        fs::write(data.join("ran.txt"), "").unwrap();
        assert!(prepare(&t.0, &data, &apps, &three, &p).unwrap_err().contains("failed"));
        assert_eq!((ran(), p.step.load(Relaxed)), (vec!["a".to_owned()], 2), "stopped at the second");
        assert!(prepared(&t.0, &data, &apps, &three).unwrap_err().starts_with(UNPREPARED));
        fs::write(&flag, "").unwrap();
        prepare(&t.0, &data, &apps, &three, &p).unwrap();
        assert_eq!(ran(), ["a", "c"], "the first step is not run again");
        assert_eq!(prepared(&t.0, &data, &apps, &three).unwrap(), None);
        // The key alone, as it was written before the steps were counted, is all of them.
        let key = fs::read_to_string(data.join(".setup-editor")).unwrap().lines().next().unwrap().to_owned();
        fs::write(data.join(".setup-editor"), key).unwrap();
        assert_eq!(prepared(&t.0, &data, &apps, &three).unwrap(), None);
    }

    #[test]
    fn a_download_is_used_only_as_pinned() {
        let t = Tmp::new();
        let src = t.0.join("src");
        fs::create_dir_all(src.join("bin")).unwrap();
        fs::write(src.join("Program.exe"), "not really").unwrap();
        let zip = t.0.join("program.zip");
        tar(&["-a".as_ref(), "-cf".as_ref(), zip.as_os_str(), "-C".as_ref(), src.as_os_str(), ".".as_ref()]).unwrap();
        let bytes = fs::read(&zip).unwrap();
        let (sha, size) = (sha256_hex(&bytes), bytes.len() as u64);
        let dir = t.0.join("apps/editor/1.0.0");
        let pin = |sha: &str, size: u64| json!({ "url": "https://example.invalid/program.zip", "sha256": sha, "size": size, "version": "1.0.0" });
        assert!(check(&pin(&sha256_hex(b"other"), size), &zip).unwrap_err().contains("sha256"));
        assert!(check(&pin(&sha, size + 1), &zip).unwrap_err().contains("bytes"));
        // BUGS #88: a kept file that is not the one pinned is dropped and fetched again (here the address fails), and
        // nothing is left of it; a check (no progress) fetches nothing.
        let p = Progress::default();
        let app = json!({ "id": "editor", "download": pin(&sha, size) });
        let cache = t.0.join("apps/.cache");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join(&sha), "broken").unwrap();
        assert!(fetch(&t.0.join("apps"), &app, Some(&p)).unwrap_err().contains("example.invalid"));
        assert!(!dir.exists() && fs::read_dir(&cache).unwrap().count() == 0, "nothing is left of a refused download");
        assert!(fetch(&t.0.join("apps"), &app, None).unwrap_err().starts_with(UNPREPARED));
        // Kept by its sha256: unpacked from there, the address never reached.
        fs::copy(&zip, cache.join(&sha)).unwrap();
        fs::create_dir_all(t.0.join("apps/editor/0.9.0")).unwrap();
        assert_eq!(fetch(&t.0.join("apps"), &app, Some(&p)).unwrap(), dir);
        assert!(dir.join("Program.exe").is_file() && dir.join("bin").is_dir());
        assert_eq!(p.got.load(Relaxed), size);
        // BUGS #421: no staging folder, no older version, no kept download left.
        assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 1, "only the version unpacked is left");
        assert!(!cache.join(&sha).exists(), "the download goes once unpacked");
        // Unpacked and marked: nothing fetched nor read again (the kept file is not even needed).
        assert_eq!(fetch(&t.0.join("apps"), &app, None).unwrap(), dir);
        // A folder of the same id and version with another marker is not used.
        fs::write(dir.join(MARKER), sha256_hex(b"other")).unwrap();
        assert!(fetch(&t.0.join("apps"), &app, None).is_err());
        // Item 72: a list (Zed's installer and its unpacker): the archive unpacked, the other file kept by its name, the
        // marker all of their sha256s, the progress all of their bytes.
        let exe = t.0.join("Setup.exe");
        fs::write(&exe, "an installer").unwrap();
        let setup = json!({ "url": "https://example.invalid/v1/Setup.exe?x=1", "sha256": sha256_hex(b"an installer"), "size": 12, "version": "2.0.0" });
        let both = t.0.join("apps/editor/2.0.0");
        install(&[(&setup, &exe), (&pin(&sha, size), &zip)], &both).unwrap();
        assert_eq!(fs::read_to_string(both.join("Setup.exe")).unwrap(), "an installer");
        assert!(both.join("Program.exe").is_file());
        let app = json!({ "id": "editor", "download": [setup, pin(&sha, size)] });
        assert_eq!(fetch(&t.0.join("apps"), &app, Some(&p)).unwrap(), both);
        assert_eq!(p.got.load(Relaxed), 12 + size);
        assert_eq!(download_size(&app), 12 + size);
        assert_eq!(file_name("https://x/a/b.tar.gz#y"), Some("b.tar.gz"));
        assert!(file_name("https://x/a/").is_none() && file_name("https://x/.hidden").is_none() && file_name("https://x/a%2F..").is_none());
        assert_eq!(file_name("https://x/cpython-3.12.16%2B20261110-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"), Some("cpython-3.12.16%2B20261110-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"));
        assert!(file_name("https://x/a..b").is_none() && file_name("https://x/a.").is_none());
        assert!(archive("https://x/Setup.ZIP") && !archive("https://x/Setup.exe") && archive("https://x/v1/draw.war"));
        // Item 78: `strip` unpacks an archive that wraps everything in one folder without that folder.
        fs::create_dir_all(t.0.join("wrapped/Tool-1.0")).unwrap();
        fs::write(t.0.join("wrapped/Tool-1.0/tool.exe"), "tool").unwrap();
        let wrapped = t.0.join("tool.zip");
        tar(&["-a".as_ref(), "-cf".as_ref(), wrapped.as_os_str(), "-C".as_ref(), t.0.join("wrapped").as_os_str(), "Tool-1.0".as_ref()]).unwrap();
        let bytes = fs::read(&wrapped).unwrap();
        let entry = json!({ "url": "https://x/tool.zip", "sha256": sha256_hex(&bytes), "size": bytes.len(), "version": "1.0", "strip": 1 });
        let tool = t.0.join("apps/tool/1.0");
        install(&[(&entry, &wrapped)], &tool).unwrap();
        assert_eq!(fs::read_to_string(tool.join("tool.exe")).unwrap(), "tool");
        assert!(valid_download(&entry) && !valid_download(&json!({ "url": "https://x/t.zip", "sha256": sha, "size": 1, "version": "1", "strip": 4 })));
    }

    #[test]
    fn a_window_app_starts_at_once_in_its_job_with_its_defaults() {
        let t = Tmp::new();
        fs::create_dir_all(t.0.join("defaults/user")).unwrap();
        fs::write(t.0.join("defaults/user/settings.json"), "{}").unwrap();
        let data = t.0.join("data");
        fs::create_dir_all(data.join("user")).unwrap();
        fs::write(data.join("user/kept.json"), "mine").unwrap();
        // A program that stays (a window app is not waited for), started from `${appPath}`.
        let program = t.0.join("program");
        fs::create_dir_all(&program).unwrap();
        let app = json!({ "id": "editor", "window": true, "command": "cmd.exe", "args": ["/c", "ping -n 30 127.0.0.1 >nul & rem ${appPath}"], "defaults": "defaults" });
        let running = start(&t.0, &data, &app, &Value::Null, Some(&program), None, &[]).unwrap();
        assert!(running.alive() && running.pid() > 0 && running.url.is_empty());
        assert_eq!(fs::read_to_string(data.join("user/settings.json")).unwrap(), "{}");
        assert_eq!(fs::read_to_string(data.join("user/kept.json")).unwrap(), "mine", "the person's files stay");
        // `also` runs the command again in the same tree.
        running.also(&["/c".into(), "ping -n 30 127.0.0.1 >nul".into()]).unwrap();
        assert!(running.job.active() >= 2);
        drop(running);
        // Item 67: a card's own start: its folder, seeded, named by `${instancePath}`, and Orkestri's env added.
        let app = json!({ "id": "editor", "window": true, "command": "cmd.exe", "args": ["/c", "echo %ORKESTRI_BRIDGE% ${instancePath} ${instance}>%HERE%\\said.txt"],
            "env": { "HERE": "${instancePath}" }, "defaults": "defaults" });
        let card = start(&t.0, &data, &app, &Value::Null, None, Some("card-1"), &[("ORKESTRI_BRIDGE".into(), "1:x".into())]).unwrap();
        let own = data.join("instances").join("card-1");
        assert!(own.join("user/settings.json").is_file());
        for _ in 0..50 {
            if fs::read_to_string(own.join("said.txt")).is_ok_and(|s| !s.is_empty()) { break; }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(fs::read_to_string(own.join("said.txt")).unwrap().trim(), format!("1:x {} card-1", own.display()));
        drop(card);
        assert!(start(&t.0, &data, &app, &Value::Null, None, Some("../x"), &[]).err().unwrap().contains("invalid instance"));
    }

    // Item 94: a controller gets the op after its own arguments and the card's context; its output is the answer, its
    // error output (exit code not 0) the refusal; one that hangs is ended; a kept one talks over its stdin and stdout.
    #[test]
    fn a_controller_answers_an_op_with_its_output_or_its_error() {
        let t = Tmp::new();
        let spec = |line: &str| json!({ "controller": { "command": "cmd.exe", "args": ["/d", "/c", line], "env": { "SEEN": "${pid}" } } });
        let fill = |s: &str| s.replace("${pid}", "42");
        let env = [("ORKESTRI_CARD".to_owned(), "card-1".to_owned())];
        let run = |line: &str, args: &[&str], wait: u64| ask(controller(&t.0, &spec(line), &fill, &env).unwrap(), "op", &args.iter().map(|a| a.to_string()).collect::<Vec<_>>(), Duration::from_secs(wait));
        assert_eq!(run("echo %SEEN% %ORKESTRI_CARD% & rem", &["x"], 10).unwrap(), "42 card-1");
        assert_eq!(run("echo why 1>&2 & exit /b 3 & rem", &[], 10).unwrap_err(), "why");
        assert_eq!(run("echo only out & exit /b 1 & rem", &[], 10).unwrap_err(), "only out");
        let started = Instant::now();
        assert!(run("ping -n 30 127.0.0.1 >nul & rem", &[], 1).unwrap_err().contains("in time") && started.elapsed() < Duration::from_secs(5));
        assert!(controller(&t.0, &json!({}), &fill, &env).is_err());
        // Kept: a line in, the same line back (findstr echoes what matches), until its stdin closes.
        let mut kept = keep(controller(&t.0, &json!({ "controller": { "command": "findstr.exe", "args": ["x"] } }), &fill, &env).unwrap(), &t.0.join("k.log")).unwrap();
        let mut stdin = kept.child.stdin.take().unwrap();
        writeln!(stdin, "{{\"x\":1}}").unwrap();
        drop(stdin);
        let mut said = String::new();
        kept.child.stdout.take().unwrap().read_to_string(&mut said).unwrap();
        assert_eq!(said.trim(), "{\"x\":1}");
        drop(kept);
    }

    #[test]
    fn install_update_uninstall() {
        let t = Tmp::new();
        let root = t.0.join("extensions");
        let staged = stage(&root, &package(&t.0, &theme_manifest("1.0.0")), "0.1.0").unwrap();
        assert!(commit(&root, staged).unwrap(), "in place at once");
        let list = installed(&root, "0.1.0");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].1.as_ref().unwrap()["version"], "1.0.0");
        assert!(root.join("orkestri.sepia/prompts/review.md").is_file());
        // An update replaces the folder; nothing is left beside it.
        let staged = stage(&root, &package(&t.0, &theme_manifest("1.1.0")), "0.1.0").unwrap();
        commit(&root, staged).unwrap();
        assert_eq!(installed(&root, "0.1.0")[0].1.as_ref().unwrap()["version"], "1.1.0");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        // A refused package leaves nothing behind.
        let mut broken = theme_manifest("2.0.0");
        broken["permissions"] = json!(["root"]);
        assert!(stage(&root, &package(&t.0, &broken), "0.1.0").is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert!(uninstall(&root, "orkestri.sepia").unwrap());
        assert!(installed(&root, "0.1.0").is_empty());
        assert!(uninstall(&root, "..").is_err());
        assert!(uninstall(&root, "orkestri.sepia").is_err(), "not installed");
    }

    // BUGS #648: an update found by itself while the extension runs waits for the next start, whatever is reloaded
    // meanwhile; one whose extension was removed is dropped.
    #[test]
    fn an_update_kept_for_later_goes_in_at_the_next_start() {
        let t = Tmp::new();
        let root = t.0.join("extensions");
        commit(&root, stage(&root, &package(&t.0, &theme_manifest("1.0.0")), "0.1.0").unwrap()).unwrap();
        later(&root, stage(&root, &package(&t.0, &theme_manifest("1.1.0")), "0.1.0").unwrap()).unwrap();
        let version = || installed(&root, "0.1.0").first().map(|(_, m)| m.as_ref().unwrap()["version"].clone());
        assert_eq!((version(), pending(&root)), (Some(json!("1.0.0")), vec!["orkestri.sepia".to_owned()]));
        take_later(&root);
        assert_eq!(version(), Some(json!("1.1.0")));
        assert!(pending(&root).is_empty());
        later(&root, stage(&root, &package(&t.0, &theme_manifest("1.2.0")), "0.1.0").unwrap()).unwrap();
        uninstall(&root, "orkestri.sepia").unwrap();
        take_later(&root);
        assert!(version().is_none() && pending(&root).is_empty());
    }

    // BUGS #88: a folder a program still works in cannot be replaced or removed: the update waits as `.pending-<id>`
    // (the uninstall as a mark, the extension gone from the list at once), and an `installed` finishes it once let go.
    #[test]
    fn an_update_of_a_held_folder_waits_for_it() {
        let t = Tmp::new();
        let root = t.0.join("extensions");
        commit(&root, stage(&root, &package(&t.0, &theme_manifest("1.0.0")), "0.1.0").unwrap()).unwrap();
        let hold = || {
            let holder = quiet("ping.exe").args(["-n", "30", "127.0.0.1"]).current_dir(root.join("orkestri.sepia")).stdout(Stdio::null()).spawn().unwrap();
            std::thread::sleep(Duration::from_millis(500)); // the child opens its working folder as it starts
            holder
        };
        let version = || installed(&root, "0.1.0").first().map(|(_, m)| m.as_ref().unwrap()["version"].clone());
        let mut holder = hold();
        assert!(!commit(&root, stage(&root, &package(&t.0, &theme_manifest("1.1.0")), "0.1.0").unwrap()).unwrap(), "held: it waits");
        assert_eq!(pending(&root), ["orkestri.sepia"]);
        assert_eq!(version(), Some(json!("1.0.0")), "the old one meanwhile");
        holder.kill().unwrap();
        holder.wait().unwrap();
        assert_eq!(version(), Some(json!("1.1.0")), "put in place once let go");
        assert!(pending(&root).is_empty());
        let mut holder = hold();
        assert!(!uninstall(&root, "orkestri.sepia").unwrap(), "held: removed later");
        assert_eq!(version(), None, "gone from the list at once");
        holder.kill().unwrap();
        holder.wait().unwrap();
        installed(&root, "0.1.0");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0, "its folder and its mark removed");
    }

    #[test]
    fn download_checks_sha_and_signature() {
        let t = Tmp::new();
        let root = t.0.join("extensions");
        let zip = package(&t.0, &theme_manifest("1.0.0"));
        let bytes = fs::read(&zip).unwrap();
        let secret = [7u8; 32];
        let entry = json!({ "id": "orkestri.sepia", "version": "1.0.0", "publisher": "orkestri", "package": zip.file_name().unwrap().to_str().unwrap(),
            "sha256": sha256_hex(&bytes), "signature": sign(&secret, &bytes) });
        let index = json!({ "publishers": { "orkestri": { "key": public_key(&secret) } }, "extensions": [entry] }).to_string();
        let source = t.0.join("index.json");
        fs::write(&source, &index).unwrap();
        let source = source.to_string_lossy().into_owned();
        // The registry key signs the index: it verifies, another key's signature is refused, none vouches for no key.
        let registry = [9u8; 32];
        let sig = format!("{source}.sig");
        fs::write(&sig, sign(&registry, index.as_bytes())).unwrap();
        let index = load_index_with(&source, &public_key(&registry)).unwrap();
        assert!(index["publishers"]["orkestri"]["key"].is_string());
        assert!(load_index_with(&source, &public_key(&[8u8; 32])).unwrap_err().contains("does not verify"));
        assert!(load_index(&source).unwrap_err().contains("does not verify"), "the built-in key is not the test key");
        fs::remove_file(&sig).unwrap();
        assert!(load_index_with(&source, &public_key(&registry)).unwrap()["publishers"].is_null());
        assert!(verify(REGISTRY_KEY.trim(), "", b"").unwrap_err().contains("no valid signature"), "the built-in registry key is a key");
        let (file, signed) = download(&root, &index, &source, &entry).unwrap();
        assert!(signed);
        let staged = stage(&root, &file, "0.1.0").unwrap();
        matches_entry(&staged.manifest, &entry).unwrap();
        // Another key, a changed package, an unknown publisher (unsigned).
        let other = json!({ "publishers": { "orkestri": { "key": public_key(&[8u8; 32]) } } });
        assert!(download(&root, &other, &source, &entry).unwrap_err().contains("does not verify"));
        let mut changed = entry.clone();
        changed["sha256"] = json!(sha256_hex(b"other"));
        assert!(download(&root, &index, &source, &changed).unwrap_err().contains("sha256"));
        assert!(!download(&root, &json!({}), &source, &entry).unwrap().1);
        let mut newer_entry = entry.clone();
        newer_entry["version"] = json!("1.0.1");
        assert!(matches_entry(&staged.manifest, &newer_entry).is_err());
        // BUGS #88: kept by its sha256, a package is not fetched again (gone from its address here, it still installs).
        fs::remove_file(&zip).unwrap();
        assert_eq!(download(&root, &index, &source, &entry).unwrap(), (file, true));
        assert!(read("http://example.com/index.json").unwrap_err().contains("https"));
        assert_eq!(resolve("https://x.dev/reg/index.json", "p/a.zip"), "https://x.dev/reg/p/a.zip");
    }

    #[test]
    fn an_app_answers_on_its_port_and_ends_with_its_job() {
        let t = Tmp::new();
        // A program that ends at once is refused with what it wrote.
        let quits = json!({ "id": "quits", "command": "cmd.exe", "args": ["/c", "echo boom & exit 3"], "port": "auto" });
        let e = start(&t.0, &t.0.join("data"), &quits, &Value::Null, None, None, &[]).err().unwrap();
        assert!(e.contains("ended") && e.contains("boom"), "{e}");
        if Command::new("python").arg("--version").output().is_err() {
            return; // python is the stand-in server of this test
        }
        // socketserver, not `-m http.server`: HTTPServer looks its host name up first, seconds on Windows.
        let serve = "import sys, socketserver, http.server as h; socketserver.TCPServer(('127.0.0.1', int(sys.argv[1])), h.SimpleHTTPRequestHandler).serve_forever()";
        let server = json!({ "id": "server", "command": "python", "args": ["-c", serve, "${port}"], "port": "auto", "health": "/" });
        let running = start(&t.0, &t.0.join("data"), &server, &Value::Null, None, None, &[]).unwrap();
        assert!(running.alive() && answers(running.port, "/"));
        let (port, token) = (running.port, running.token.clone());
        drop(running);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!answers(port, "/"), "the job ended the server");
        // Started again with what the last start had: the same port and token.
        let again = start(&t.0, &t.0.join("data"), &server, &json!({ "port": port, "token": token }), None, None, &[]).unwrap();
        assert_eq!((again.port, again.token.as_str()), (port, token.as_str()));
    }
}
