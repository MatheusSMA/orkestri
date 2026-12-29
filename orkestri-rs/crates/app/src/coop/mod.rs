//! Own (owner request 2026-12-18, BUGS #627: "faz um orkestri coop"): a workspace of this Orkestri opened in another one,
//! and the other way round. The rules and the connection are in `crates/coop`; here it meets the desktop (`Side`), the
//! window's calls (`route`), the port Wire answers on (`serve`) and the screen (ui.rs).
pub mod roles;
pub mod ui;

use crate::desktop_host::Wiring;
use ork_coop::channel::Secret;
use ork_coop::guest::{Guest, Known, Seat};
use ork_coop::host::{Desk, Host};
use ork_coop::members::{Book, Door, Scope};
use ork_coop::near;
use ork_pty::Manager;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// What is kept between runs, sealed for this person of this computer (DPAPI; a file only they read elsewhere): never in
/// the preferences, which agents and extensions read.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept { book: Book, hosts: Vec<Known>, beacon: String }

pub struct Coop {
    side: Arc<Side>,
    pub host: Arc<Host>,
    guests: Mutex<Vec<Arc<Guest>>>,
    /// The Orkestris seen on the network while the Computers box is open.
    seen: Arc<Mutex<Vec<near::Seen>>>,
    /// The remote workspace the window shows, if it shows one.
    active: Mutex<Option<String>>,
    window: std::thread::ThreadId,
}

/// This Orkestri, as the host and the guest need it.
struct Side { w: Arc<Wiring>, landed: Mutex<Vec<Landed>>, looked: Mutex<std::collections::HashMap<String, std::time::Instant>>, pages: Mutex<std::collections::HashMap<String, (f64, f64)>>, kept: Mutex<Kept>, log: Mutex<()>, notices: Mutex<Vec<(String, String)>> }

/// The portals someone on another computer looks at: seen in the last minute (so a look at another workspace and back
/// does not load the page again).
pub fn looked_at() -> Vec<String> {
    let Some(c) = get() else { return vec![] };
    let mut looked = c.side.looked.lock().unwrap();
    looked.retain(|_, at| at.elapsed().as_secs() < 60);
    looked.keys().cloned().collect()
}

static COOP: OnceLock<Coop> = OnceLock::new();
pub fn get() -> Option<&'static Coop> { COOP.get() }

fn folder(w: &Wiring) -> PathBuf { w.layout.profile.join("coop") }

#[cfg(windows)]
fn write_sealed(file: &PathBuf, text: &str) -> Option<()> {
    let part = file.with_extension("part");
    std::fs::write(&part, crate::gateway::seal(text)?).ok()?;
    std::fs::rename(part, file).ok()
}
#[cfg(windows)]
fn read_sealed(file: &PathBuf) -> Option<String> { crate::gateway::open(&std::fs::read_to_string(file).ok()?) }
#[cfg(unix)]
fn write_sealed(file: &PathBuf, text: &str) -> Option<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let part = file.with_extension("part");
    let _ = std::fs::remove_file(&part);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part).ok()?.write_all(text.as_bytes()).ok()?;
    std::fs::rename(part, file).ok()
}
#[cfg(unix)]
fn read_sealed(file: &PathBuf) -> Option<String> { std::fs::read_to_string(file).ok() }

/// A picture at most 1600 px on a side, as JPEG (PNG when it can be seen through).
fn small(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut image = image::load_from_memory(bytes).ok()?;
    if image.width().max(image.height()) > 1600 { image = image.thumbnail(1600, 1600); }
    let mut out = std::io::Cursor::new(vec![]);
    if image.color().has_alpha() { image.write_to(&mut out, image::ImageFormat::Png).ok()?; } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&image.to_rgb8()).ok()?;
    }
    Some(out.into_inner())
}

impl Side {
    /// The page of portal `card` as it is now; its size is what a press on it is measured by. None while it opens: it is
    /// marked as looked at, and the window opens it behind (`looked_at`) when its card is not on this screen.
    fn page(&self, card: &str) -> Option<Vec<u8>> {
        use base64::Engine;
        self.looked.lock().unwrap().insert(card.into(), std::time::Instant::now());
        let step = |s| self.w.page_step(card, s).ok();
        let size = step(crate::portal_ops::Step::Eval("[innerWidth, innerHeight]".into()))?;
        self.pages.lock().unwrap().insert(card.into(), (size[0].as_f64()?, size[1].as_f64()?));
        let shot = step(crate::portal_ops::Step::Cdp("Page.captureScreenshot", json!({ "format": "jpeg", "quality": 60 })))?;
        base64::engine::general_purpose::STANDARD.decode(shot["data"].as_str()?).ok()
    }
    fn edit(&self, change: impl FnOnce(&mut Kept)) {
        let mut kept = self.kept.lock().unwrap();
        change(&mut kept);
        let dir = folder(&self.w);
        let _ = std::fs::create_dir_all(&dir);
        if serde_json::to_string(&*kept).ok().and_then(|t| write_sealed(&dir.join("coop.sealed"), &t)).is_none() { eprintln!("coop: not kept"); }
    }
    fn wake(&self) { if let Some(ctx) = self.w.ctx.get() { ctx.request_repaint(); } }
    fn hostname(&self) -> String { hostname() }
    fn version(&self) -> String {
        include_str!("../../../../version.json").split("\"version\"").nth(1).and_then(|r| r.split('"').nth(1)).unwrap_or_default().to_owned()
    }
}

/// This computer's name.
pub fn hostname() -> String {
    std::env::var("COMPUTERNAME").ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok()).map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Orkestri".into())
}

/// What is selected on a page, a password never.
const SELECTED: &str = "(()=>{const a=document.activeElement;if(a&&/^(INPUT|TEXTAREA)$/.test(a.tagName)){if(a.type==='password')return '';return a.selectionStart==null?'':a.value.slice(a.selectionStart,a.selectionEnd)}return String(getSelection())})()";

/// The name a file of another computer takes here: a new one, with what is harmless of its own.
fn put_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let kept: String = last.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' }).collect();
    let kept = kept.trim_matches(['.', '-']);
    let from = kept.char_indices().rev().nth(79).map_or(0, |(i, _)| i); // its end, which has the extension
    format!("{}-{}", &ork_core::random_uuid()[..8], if kept.is_empty() { "arquivo" } else { &kept[from..] })
}

/// A file handed over to the other computer: for what (`to`: a composer's terminal, or a workspace's canvas), its place
/// there, its place on the canvas and the file here.
pub struct Landed { pub to: String, pub path: String, pub at: (f64, f64), pub from: String }

/// The largest file handed over (a message holds 32 MB, a third of it lost to base64).
const MOST: u64 = 20 << 20;

const NOT_SENT: &str = "coop: not-sent";
fn name_of(file: &str) -> String { std::path::Path::new(file).file_name().unwrap_or_default().to_string_lossy().into_owned() }
/// Hands `file` over to `card` of `workspace` and waits for the path it has there.
fn hand_one(guest: &Guest, workspace: &str, card: &str, file: &str) -> Result<String, String> {
    use base64::Engine;
    if std::fs::metadata(file).ok().filter(|m| m.is_file()).is_none_or(|m| m.len() > MOST) { return Err(NOT_SENT.into()); }
    let bytes = std::fs::read(file).map_err(|_| NOT_SENT)?;
    let path = guest.ask(workspace, card, json!({ "put": [name_of(file), base64::engine::general_purpose::STANDARD.encode(bytes)] }))?;
    path.as_str().map(str::to_owned).ok_or_else(|| NOT_SENT.into())
}
/// `file` of this computer handed over to terminal `id` of another, for the phone (BUGS #658): waits, so never on the
/// window's thread. None: the terminal is of this computer.
pub fn hand_file(id: &str, file: &str) -> Option<Result<String, String>> {
    let guest = of(id)?;
    Some(guest.workspace_of(id).ok_or_else(|| "coop: offline".to_owned()).and_then(|w| hand_one(&guest, &w, id, file)))
}

/// Hands `files` of this computer over to the computer of `id` (a terminal or a workspace), on a thread; `then` gets the
/// paths they have there.
fn hand(id: &str, card: &str, files: Vec<String>, then: impl FnOnce(Vec<(String, String)>) + Send + 'static) {
    let (Some(guest), Some((workspace, _)), Some(c)) = (of(id), place(""), get()) else { return };
    let (side, card) = (c.side.clone(), card.to_owned());
    std::thread::spawn(move || {
        let mut there = vec![];
        for f in files {
            match hand_one(&guest, &workspace, &card, &f) {
                Ok(path) => there.push((f, path)),
                Err(e) if e == NOT_SENT => Seat::notice(&*side, "not-sent", &name_of(&f)),
                Err(_) => {} // a refusal is said by the guest as any other
            }
        }
        if !there.is_empty() { then(there); side.wake(); }
    });
}

/// Files of this computer pasted in terminal `id` of another: handed over, then their paths there typed as a paste.
pub fn paste_files(id: &str, manager: &Manager, files: Vec<String>) {
    let (to, manager) = (id.to_owned(), manager.clone());
    hand(id, id, files, move |there| {
        let quoted: Vec<String> = there.iter().map(|(_, p)| crate::terminal_view::quoted(p)).collect();
        let bracketed = manager.with_screen(&to, |term| term.mode().contains(ork_pty::alacritty_terminal::term::TermMode::BRACKETED_PASTE)).unwrap_or(false);
        let _ = manager.write(&to, &crate::terminal_view::paste_bytes(&quoted.join(" "), bracketed));
    });
}
/// The same for a composer (`to` its terminal) or the canvas (`to` its workspace, each file 24 lower): `landed` has them.
pub fn hand_to(to: &str, canvas: bool, files: Vec<String>, at: (f64, f64)) {
    let (Some(c), name) = (get(), to.to_owned()) else { return };
    let side = c.side.clone();
    hand(to, if canvas { "" } else { to }, files, move |there| side.landed.lock().unwrap().extend(there.into_iter().enumerate()
        .map(|(i, (from, path))| Landed { to: name.clone(), path, at: (at.0 + i as f64 * 24.0, at.1 + i as f64 * 24.0), from })));
}
pub fn landed(to: &str) -> Vec<Landed> {
    let Some(c) = get() else { return vec![] };
    let mut all = c.side.landed.lock().unwrap();
    let (mine, rest) = std::mem::take(&mut *all).into_iter().partition(|l| l.to == to);
    *all = rest;
    mine
}
/// The terminals of this computer sized by who uses them from another (BUGS #635): the last one to use it sizes it.
static SIZED: Mutex<std::collections::BTreeSet<String>> = Mutex::new(std::collections::BTreeSet::new());
/// Whether terminal `id` keeps the size someone elsewhere gave it: until they stop watching it.
pub fn sized(id: &str, manager: &Manager) -> bool {
    let mut sized = SIZED.lock().unwrap();
    sized.contains(id) && (manager.watched(id) || !sized.remove(id))
}
/// It is used here again: its card sizes it.
pub fn unsize(id: &str) { SIZED.lock().unwrap().remove(id); }
/// Terminal `id` of another computer sized to where it is shown here.
pub fn size(id: &str, cols: usize, rows: usize) {
    if let (Some(guest), Some((workspace, _))) = (of(id), place("")) { guest.act(&workspace, id, json!({ "size": [cols, rows] })); }
}

/// What terminal `id` of another computer reaches, as `orkestri list` there says it (BUGS #636): the last that came, asked
/// for again 2 s after. None: a terminal of this computer.
pub fn targets(id: &str) -> Option<Value> {
    static LAST: Mutex<Option<(String, Option<std::time::Instant>, Value)>> = Mutex::new(None);
    let guest = of(id)?;
    let (workspace, _) = place("")?;
    let mut last = LAST.lock().unwrap();
    if last.as_ref().is_none_or(|l| l.0 != id) { *last = Some((id.to_owned(), Some(std::time::Instant::now() - std::time::Duration::from_secs(3)), Value::Null)); }
    let l = last.as_mut()?;
    // None while it is asked for, and for good once refused (an older Orkestri there).
    if l.1.is_some_and(|at| at.elapsed().as_secs() >= 2) {
        l.1 = None;
        let id = id.to_owned();
        std::thread::spawn(move || {
            let answer = guest.ask(&workspace, &id, json!({ "targets": true }));
            if let Some(l) = LAST.lock().unwrap().as_mut().filter(|l| l.0 == id) {
                match answer {
                    Ok(v) => (l.1, l.2) = (Some(std::time::Instant::now()), v),
                    Err(e) if e.starts_with("coop: ") => l.1 = Some(std::time::Instant::now()),
                    Err(_) => {}
                }
            }
            if let Some(c) = get() { c.side.wake(); }
        });
    }
    Some(l.2.clone())
}
/// What a terminal reaches, for another computer: names and ids, nothing of a blurred card.
fn names_only(reach: Value, document: &Value) -> Value {
    let blurred: Vec<&Value> = document["nodes"].as_array().into_iter().flatten().filter(|n| n["isRedacted"] == true).flat_map(|n| [&n["id"], &n["content"]["terminal"]["id"]]).filter(|i| i.is_string()).collect();
    let rows = |k: &str| reach[k].as_array().into_iter().flatten().filter(|r| !blurred.contains(&&r["id"]) && !blurred.contains(&&r["target"]))
        .map(|r| json!({ "id": r["id"], "name": r["name"], "kind": r["kind"], "target": r["target"], "members": if blurred.is_empty() { r["members"].clone() } else { Value::Null } })).collect::<Vec<_>>();
    json!({ "terminals": rows("terminals"), "notes": rows("notes"), "portals": rows("portals"), "links": rows("links") })
}

/// The pictures of notes of another computer that came (BUGS #640): workspace and place there, and the file here.
static BROUGHT: Mutex<std::collections::BTreeMap<(String, String), String>> = Mutex::new(std::collections::BTreeMap::new());
pub fn brought(path: &str) -> Option<String> { BROUGHT.lock().unwrap().get(&(place("")?.0, path.to_owned())).cloned() }
/// How often a picture that is not there yet is asked for: its note may not be written there when it is first asked.
pub const AGAIN: std::time::Duration = std::time::Duration::from_secs(2);
/// Asks for the picture at `path` of note `card`; true once it came.
pub fn bring(card: &str, path: &str) -> bool {
    let (Some(guest), Some((workspace, _))) = (of(card), place("")) else { return false };
    let Some(bytes) = guest.picture(&workspace, &format!("{card}/{}", place_key(path)), Some(AGAIN)) else { return false };
    let (dir, kind) = (waiting_room(), if bytes.starts_with(b"\x89PNG") { "png" } else { "jpg" });
    let file = dir.join(format!("note-{:08x}-{:08x}.{kind}", place_key(&workspace), place_key(path)));
    let written = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, &*bytes)).is_ok();
    if written { BROUGHT.lock().unwrap().insert((workspace, path.to_owned()), file.to_string_lossy().into_owned()); }
    written
}
/// The number a picture of a note is asked for by (FNV-1a of its place): the same in every version, on both computers.
fn place_key(path: &str) -> u32 { path.bytes().fold(0x811c9dc5, |h, b| (h ^ b as u32).wrapping_mul(0x01000193)) }
/// The place in a note's `text` that `key` stands for.
fn place_of(text: &str, key: usize) -> Option<&str> { text.lines().filter_map(crate::editor::image_target).find(|p| place_key(p) as usize == key) }

/// Where a pasted picture is written before it is handed over.
pub fn waiting_room() -> PathBuf { std::env::temp_dir().join("orkestri-coop") }

/// What is selected on page `card` goes to this computer's clipboard.
pub fn copy(ctx: &eframe::egui::Context, workspace: &str, card: &str, cut: bool) {
    let Some(guest) = of(workspace) else { return };
    let (ctx, workspace, card) = (ctx.clone(), workspace.to_owned(), card.to_owned());
    std::thread::spawn(move || if let Ok(text) = guest.ask(&workspace, &card, json!({ if cut { "cut" } else { "copy" }: true }))
        && let Some(text) = text.as_str().filter(|t| !t.is_empty()) { ctx.copy_text(text.to_owned()); ctx.request_repaint(); });
}

impl Desk for Side {
    fn workspaces(&self) -> Vec<Value> { self.w.call("workspace.list", vec![], None).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default() }
    fn call(&self, method: &str, args: Vec<Value>, generation: Option<String>) -> Result<Value, String> {
        let written = (method == "note.write" && args.len() > 1).then(|| (args[0].clone(), args[1].clone()));
        let result = self.w.call(method, args, generation);
        // The window reads a note's words again only when told, as when an agent writes it.
        if let Some((w, note)) = written.filter(|_| result.is_ok()) {
            let file = self.workspace(w.as_str().unwrap_or("")).and_then(|d| d["nodes"].as_array()?.iter().find(|n| n["id"] == note).map(|n| n["content"]["stickyNote"]["fileName"].clone()));
            self.w.send_event("note.onChanged", json!({ "workspaceId": w, "fileName": file }));
            self.wake();
        }
        result
    }
    fn terminals(&self) -> Option<Manager> { self.w.service().map(|s| s.manager().clone()) }
    fn roles(&self) -> Vec<Value> { ork_core::host::Desktop::preferences(&*self.w)["rolePresets"].as_array().cloned().unwrap_or_default() }
    fn name(&self) -> String { self.hostname() }
    fn version(&self) -> String { Side::version(self) }
    fn addresses(&self) -> Vec<String> { addresses() }
    fn computer(&self) -> String { ork_coop::guest::computer_of(&self.kept.lock().unwrap().beacon) }
    fn link(&self) -> String { get().map(|c| { let (id, secret) = c.invite(Scope::Computer); c.link(&id, secret) }).unwrap_or_default() }
    fn linked(&self) -> Vec<String> {
        let Some(c) = get() else { return vec![] };
        let there = c.guests().iter().filter(|g| g.status() == ork_coop::guest::Status::Online).map(|g| g.known().host).collect::<Vec<_>>();
        let all: std::collections::BTreeSet<String> = there.into_iter().chain(c.host.present().into_iter().map(|p| p.name)).collect();
        all.into_iter().collect()
    }
    // A run driven off screen comes from this computer itself, which has no address of its own in `from`.
    fn beside(&self, from: &str) -> bool { from.parse::<std::net::Ipv4Addr>().is_ok_and(|v| v.is_private()) || (from.is_empty() && crate::wire::local_only()) }
    fn keep(&self, book: &Book) { self.edit(|k| k.book = book.clone()); }
    fn picture(&self, document: &Value, card: &str, index: usize) -> Option<Vec<u8>> {
        let node = document["nodes"].as_array()?.iter().find(|n| n["id"] == card)?;
        if node["content"]["kind"] == "portal" { return self.page(card); }
        let file = match node["content"]["kind"].as_str()? {
            // Only what lies in the workspace's own folder: whoever writes in the note could name any file.
            "stickyNote" => {
                let text = self.w.call("note.read", vec![document["id"].clone(), json!(card)], None).ok()?;
                let named = place_of(text.as_str()?, index).filter(|p| !ork_coop::policy::far(p))?;
                let dir = std::fs::canonicalize(self.w.call("note.mediaDir", vec![document["id"].clone()], None).ok()?.as_str()?).ok()?;
                std::fs::canonicalize(named).ok().filter(|f| f.starts_with(&dir))?
            }
            "album" => {
                let named = PathBuf::from(node["content"]["album"]["images"][index].as_str()?);
                if named.is_absolute() { named } else { PathBuf::from(self.w.call("note.mediaDir", vec![document["id"].clone()], None).ok()?.as_str()?).join(named) }
            }
            _ => PathBuf::from(ork_core::host::Desktop::attached_path(&*self.w, document["id"].as_str()?, card)?),
        };
        if std::fs::metadata(&file).ok()?.len() > 60 << 20 { return None; }
        let bytes = std::fs::read(file).ok()?;
        std::panic::catch_unwind(|| small(&bytes)).ok().flatten() // a broken picture is no picture
    }
    fn act(&self, document: &Value, card: &str, what: &Value) {
        use crate::portal_ops::Step::Cdp;
        let chain = || ork_core::cells::chain_of(document, card);
        if let Some(ids) = what["run"].as_array() {
            let chain = chain();
            // Only cells of that notebook, in the order asked.
            let ids: Vec<String> = ids.iter().filter_map(|i| i.as_str().map(str::to_owned)).filter(|i| chain.contains(i)).collect();
            drop(crate::notebook::run(crate::notebook::run_of(document, chain, &ids, |_, f| f["code"].as_str().unwrap_or_default().to_owned())));
        } else if let Some(said) = what.get("recruit") { crate::recruits::told(card, said); self.wake(); }
        else if what.get("interrupt").is_some() { crate::notebook::interrupt(&chain()); }
        else if what.get("restart").is_some() { crate::notebook::restart(&chain()); }
        else if let Some([cols, rows]) = what["size"].as_array().and_then(|s| <&[Value; 2]>::try_from(s.as_slice()).ok()) {
            let (Some(m), Some(cols), Some(rows)) = (Desk::terminals(self), cols.as_i64(), rows.as_i64()) else { return };
            if m.resize(card, cols, rows).is_ok() { SIZED.lock().unwrap().insert(card.to_owned()); self.wake(); }
        }
        else if what["wake"] == true {
            let awake = json!({ "content": { "kind": "portal", "patch": { "isUnloaded": false, "status": "idle" } } });
            let _ = self.w.call("node.patch", vec![document["id"].clone(), json!(card), awake], document["generation"].as_str().map(str::to_owned));
            self.wake();
        }
        else if let Some(text) = what["text"].as_str() { let _ = self.w.page_step(card, Cdp("Input.insertText", json!({ "text": text }))); }
        else if let Some(key) = what["key"].as_str() {
            // The same keys an agent may press on a page.
            let _ = crate::portal_ops::run("key", &[json!(key)], &|step| self.w.page_step(card, step));
        } else if let Some([kind, x, y, dx, dy]) = what["mouse"].as_array().and_then(|m| <&[Value; 5]>::try_from(m.as_slice()).ok()) {
            let Some((w, h)) = self.pages.lock().unwrap().get(card).copied() else { return };
            let n = |v: &Value| v.as_f64().filter(|v| v.is_finite()).unwrap_or(0.0);
            let (x, y) = (n(x).clamp(0.0, 1.0) * w, n(y).clamp(0.0, 1.0) * h);
            let send = |params: Value| drop(self.w.page_step(card, Cdp("Input.dispatchMouseEvent", params)));
            match kind.as_str() {
                Some("move") => send(json!({ "type": "mouseMoved", "x": x, "y": y })),
                Some("down") => send(json!({ "type": "mousePressed", "x": x, "y": y, "button": "left", "buttons": 1, "clickCount": 1 })),
                Some("up") => send(json!({ "type": "mouseReleased", "x": x, "y": y, "button": "left", "clickCount": 1 })),
                Some("wheel") => send(json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": n(dx), "deltaY": n(dy) })),
                _ => {}
            }
        }
    }
    fn ask(&self, document: &Value, card: &str, what: &Value) -> Result<Value, String> {
        use base64::Engine;
        if let Some([name, data]) = what["put"].as_array().and_then(|p| <&[Value; 2]>::try_from(p.as_slice()).ok()) {
            let bytes = base64::engine::general_purpose::STANDARD.decode(data.as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
            let dir = PathBuf::from(self.w.call("note.mediaDir", vec![document["id"].clone()], None)?.as_str().ok_or("no folder")?);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = dir.join(put_name(name.as_str().unwrap_or_default()));
            std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
            return Ok(json!(file.to_string_lossy()));
        }
        // Own (BUGS #673): of the computer itself, whatever the workspace.
        if card.is_empty() {
            if what["lead"].is_object() { return crate::lead_desk::answer(&self.w, &what["lead"]); } // Own (BUGS #674)
            if what["roles"] == true { return Ok(json!(Desk::roles(self))); }
            if what["role"].is_object() { return self.take_role(&what["role"]); }
            if let Some([id, name]) = what["mod"].as_array().and_then(|m| <&[Value; 2]>::try_from(m.as_slice()).ok()) { return self.choose_mod(id, name); }
        }
        if what["targets"] == true { return Ok(names_only(self.w.reachable(card)?, document)); }
        let text = self.w.page_step(card, crate::portal_ops::Step::Eval(SELECTED.into()))?;
        if what.get("cut").is_some() && text.as_str().is_some_and(|t| !t.is_empty()) { let _ = crate::portal_ops::run("key", &[json!("Delete")], &|step| self.w.page_step(card, step)); }
        Ok(text)
    }
    fn cells(&self, document: &Value) -> Value {
        document["nodes"].as_array().into_iter().flatten().filter(|n| !ork_coop::policy::hidden(n)).filter_map(|n| {
            // Own (BUGS #669): what a terminal in manual mode asks to open, answered here or there.
            if n["content"]["kind"] == "terminal" {
                let id = n["content"]["terminal"]["id"].as_str()?;
                return Some((id.to_owned(), json!({ "recruit": crate::recruits::shared(id)? })));
            }
            if n["content"]["kind"] != "notebookCell" { return None; }
            let id = n["id"].as_str()?;
            let l = crate::notebook::live(id).filter(|l| l.running || l.queued)?;
            Some((id.to_owned(), json!({ "outputs": l.outputs, "count": l.count, "running": l.running, "queued": l.queued })))
        }).collect::<serde_json::Map<_, _>>().into()
    }
    /// Who did what, a file a month at most 2 MB.
    fn log(&self, member: &str, what: &str) {
        let _one = self.log.lock().unwrap();
        let file = folder(&self.w).join("log.txt");
        if std::fs::metadata(&file).is_ok_and(|m| m.len() > 2 << 20) { let _ = std::fs::rename(&file, file.with_extension("old.txt")); }
        let line = format!("{}\t{}\t{}\n", ork_store::iso_now(), member.replace(['\t', '\n'], " "), what.replace(['\t', '\n'], " "));
        use std::io::Write;
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut f| f.write_all(line.as_bytes()));
    }
    fn changed(&self) { self.wake(); }
}

impl Seat for Side {
    fn changed(&self, workspace: Option<(&str, &str)>) {
        let (id, generation) = workspace.map_or((Value::Null, Value::Null), |(w, g)| (json!(w), json!(g)));
        self.w.send_event("workspace.onChanged", json!({ "workspaceId": id, "generation": generation }));
        self.wake();
    }
    fn note(&self, workspace: &str, file: &str) { self.w.send_event("note.onChanged", json!({ "workspaceId": workspace, "fileName": file })); self.wake(); }
    fn moved(&self) { self.wake(); }
    fn notice(&self, code: &str, detail: &str) { self.notices.lock().unwrap().push((code.into(), detail.into())); self.wake(); }
    fn terminals(&self) -> Option<Manager> { Desk::terminals(self) }
    fn ended(&self, terminal: &str, code: Option<i64>) { self.w.send_event("terminal.onExit", json!({ "terminalId": terminal, "exitCode": code })); }
    fn keep(&self, host: &Known) {
        self.edit(|k| match k.hosts.iter_mut().find(|h| h.key == host.key) { Some(h) => *h = host.clone(), None => k.hosts.push(host.clone()) });
    }
    fn name(&self) -> String { self.hostname() }
    fn computer(&self) -> String { Desk::computer(self) }
    fn version(&self) -> String { Side::version(self) }
    fn find(&self, beacon: &str) -> Option<String> { crate::wire::heard_on(beacon) }
}

/// Where this computer can be reached now: the home network, an overlay's, the tunnel.
fn addresses() -> Vec<String> {
    let port = crate::wire::port();
    let ips = if crate::wire::local_only() { [Some("127.0.0.1".into()), None] } else { [crate::wire::local_address(), crate::wire::overlay_address()] };
    let near = ips.into_iter().flatten().map(|ip| format!("{ip}:{port}"));
    near.chain(crate::wire::external().ok().flatten()).collect()
}

/// As the window's bridge is made, on the window's thread.
pub fn open(w: &Arc<Wiring>) {
    let kept: Kept = read_sealed(&folder(w).join("coop.sealed")).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let (book, hosts) = (kept.book.clone(), kept.hosts.clone());
    let side = Arc::new(Side { w: w.clone(), landed: Mutex::default(), looked: Mutex::default(), pages: Mutex::default(), kept: Mutex::new(kept), log: Mutex::default(), notices: Mutex::default() });
    // Made once: it says which computer this is, and finds its address from away.
    if side.kept.lock().unwrap().beacon.is_empty() { side.edit(|k| k.beacon = ork_core::hex(&ork_core::random_bytes(16))); }
    let host = Host::new(side.clone(), book);
    let guests = hosts.into_iter().map(|h| Guest::start(side.clone(), h)).collect();
    let _ = COOP.set(Coop { side, host, guests: Mutex::new(guests), seen: Arc::default(), active: Mutex::default(), window: std::thread::current().id() });
    // For runs driven off screen: a pairing link written to a file, or entered from one, so the clipboard is left alone.
    #[cfg(feature = "inspection")]
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let Some(c) = get() else { return };
        if std::env::var_os("ORK_COOP_INVITE").is_some() { Desk::link(&*c.side); }
        if let Some(link) = std::env::var_os("ORK_COOP_ENTER").and_then(|f| std::fs::read_to_string(f).ok()) { c.enter(&link); }
    });
}

/// Someone may come in from another computer: the port is open and the tunnel up.
pub fn is_open() -> bool { get().is_some_and(|c| c.host.is_open()) }
/// The key the tunnel's new address is posted under for them.
pub fn beacon_key() -> String { get().map(|c| c.side.kept.lock().unwrap().beacon.clone()).unwrap_or_default() }

/// A request for `/coop` (wire.rs read its headers): answered and served until it ends.
pub fn serve(mut stream: std::net::TcpStream, key: &str, from: &str) {
    use std::io::Write;
    let Some(c) = get().filter(|c| c.host.is_open()) else { return };
    if stream.write_all(ork_coop::link::upgrade(key).as_bytes()).is_ok() { c.host.serve(stream, vec![], from); }
}

/// An event on its way to the window: what others see of it.
pub fn heard(name: &str, payload: &Value) {
    let Some(c) = get() else { return };
    match name {
        "workspace.onChanged" | "note.onChanged" => if let Some(id) = payload["workspaceId"].as_str() { c.host.told(id); },
        "preferences.onChanged" => c.host.told_roles(),
        "terminal.onSessionState" if payload["running"] == true => if let Some(id) = payload["terminalId"].as_str() { c.host.started(id); },
        _ => {}
    }
}

/// Orkestri closes.
pub fn stop() {
    if let Some(c) = get() {
        c.host.stop();
        for g in c.guests.lock().unwrap().iter() { g.stop(); }
    }
}

impl Coop {
    pub fn guests(&self) -> Vec<Arc<Guest>> { self.guests.lock().unwrap().clone() }
    fn of(&self, id: &str) -> Option<Arc<Guest>> { self.guests.lock().unwrap().iter().find(|g| g.has(id)).cloned() }
    /// What was said to the person since the last look.
    fn notices(&self) -> Vec<(String, String)> { std::mem::take(&mut *self.side.notices.lock().unwrap()) }

    /// A link for someone (or this person's other computer) to come in with.
    pub fn invite(&self, scope: Scope) -> (String, Secret) { self.host.invite(scope) }
    /// That invite as a link, with where this computer can be reached now.
    pub fn link(&self, id: &str, secret: Secret) -> String {
        crate::wire::ready();
        let link = Door { id: id.into(), secret, host: self.side.hostname(), addresses: addresses(), beacon: beacon_key() }.link();
        #[cfg(feature = "inspection")]
        if let Some(file) = std::env::var_os("ORK_COOP_INVITE") { let _ = std::fs::write(file, &link); }
        link
    }

    /// Enters by `link`: true when it is one.
    pub fn enter(&self, link: &str) -> bool {
        let Some(door) = Door::read(link) else { return false };
        let known = Known::new(&door);
        self.side.edit(|k| k.hosts.push(known.clone()));
        self.guests.lock().unwrap().push(Guest::start(self.side.clone(), known));
        true
    }

    /// Enters by the link of a computer just paired: it takes the place of what was here of the same computer.
    pub fn enter_paired(&self, link: &str) {
        let Some(new) = Door::read(link).map(|d| Known::new(&d).computer()) else { return };
        let old: Vec<Known> = self.guests().iter().map(|g| g.known()).filter(|k| k.computer() == new).collect();
        for k in &old { self.forget(&k.key); }
        self.enter(link);
    }

    /// The Computers box is open: this one shows itself on the network and looks for others, until it closes.
    pub fn look(&self, on: bool) {
        if self.host.near.is_open() == on { return; }
        self.host.near.open(on);
        if !on { return; }
        crate::wire::ready();
        let (host, side, seen) = (self.host.clone(), self.side.clone(), self.seen.clone());
        std::thread::spawn(move || {
            let me = || (side.hostname(), Desk::computer(&*side), crate::wire::port(), if crate::wire::local_only() { None } else { crate::wire::local_address().and_then(|a| a.parse().ok()) });
            near::look(&|| host.near.is_open(), &me, &seen, &|| {
                // Own (BUGS #659): one already connected before is not paired again: it comes back with what it has.
                let there = seen.lock().unwrap().clone();
                for g in get().map(Coop::guests).unwrap_or_default() { for s in &there { g.near(&s.computer, &s.address); } }
                side.wake();
            });
        });
    }
    /// Who is there, never this computer itself.
    pub fn seen(&self) -> Vec<near::Seen> { let me = Desk::computer(&*self.side); self.seen.lock().unwrap().iter().filter(|s| s.computer != me).cloned().collect() }
    pub fn name(&self) -> String { self.side.hostname() }

    /// Forgets a host: its workspaces are gone from here.
    pub fn forget(&self, key: &str) {
        let gone = { let mut g = self.guests.lock().unwrap(); let i = g.iter().position(|g| g.known().key == key); i.map(|i| g.remove(i)) };
        if let Some(g) = gone { g.quit(); g.stop(); }
        self.side.edit(|k| k.hosts.retain(|h| h.key != key));
        Seat::changed(&*self.side, None);
    }
}

/// The window's call `method`, when it is of a remote workspace or lists them; None: it is the desktop's alone.
pub fn route(method: &str, args: &[Value], local: &dyn Fn(Vec<Value>) -> Result<Value, String>) -> Option<Result<Value, String>> {
    let c = get()?;
    let first = args.first().and_then(Value::as_str).unwrap_or_default();
    match method {
        "workspace.list" => {
            let mut all = match local(vec![]) { Ok(v) => v, e => return Some(e) };
            if let Some(list) = all.as_array_mut() { for g in c.guests() { list.extend(g.workspaces()); } }
            Some(Ok(all))
        }
        "workspace.getActiveId" => {
            let was = c.active.lock().unwrap().clone();
            let active = was.clone().filter(|id| c.guests().iter().any(|g| g.workspaces().iter().any(|w| w["id"] == id.as_str())));
            // Its computer was left: the window goes back to one of this computer.
            if was.is_some() && active.is_none() { *c.active.lock().unwrap() = None; }
            active.map(|id| Ok(json!(id)))
        }
        "workspace.switch" => {
            let guest = c.of(first);
            for g in c.guests() { if !guest.as_ref().is_some_and(|x| Arc::ptr_eq(x, &g)) { g.leave(); } }
            *c.active.lock().unwrap() = guest.as_ref().map(|_| first.to_owned());
            guest.map(|g| g.call(method, args.to_vec(), false))
        }
        // Only words put together: the same here as there.
        "prompter.serialize" if c.of(first).is_some() => { let mut a = args.to_vec(); a[0] = json!("remote"); Some(local(a)) }
        _ if first.is_empty() => None,
        _ => c.of(first).map(|g| g.call(method, args.to_vec(), std::thread::current().id() != c.window)),
    }
}

/// The host of workspace or card `id`, when it is of another computer.
pub fn of(id: &str) -> Option<Arc<Guest>> { if id.is_empty() { None } else { get()?.of(id) } }

/// The phone looks at workspace `id`: one of another computer is opened for it, whatever the window shows (BUGS #658).
pub fn look(id: &str) { if let Some(g) = of(id) { g.look(id); } }
/// Whether what is held of workspace `w` is as it is now: it is of this computer, or open here.
pub fn current(w: &Value) -> bool { w["id"].as_str().and_then(|id| of(id).map(|g| g.shows(id))).unwrap_or(true) }
/// The page of portal `id` of another computer as it is now, as JPEG: waits for it, so never on the window's thread.
/// None: it is of this computer.
pub fn page(id: &str) -> Option<Option<Arc<Vec<u8>>>> {
    let guest = of(id)?;
    let Some(workspace) = guest.workspace_of(id) else { return Some(None) };
    let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
    loop {
        let page = guest.picture(&workspace, id, Some(AGAIN));
        if page.is_some() || std::time::Instant::now() >= until { return Some(page); }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
/// Why another computer did not do what the phone asked, in words; what this one says is left as it is.
pub fn in_words(error: String) -> String {
    match error.as_str() {
        "coop: not-sent" => "o arquivo não foi para o outro computador (até 20 MB)".into(),
        "coop: offline" => "o outro computador está fora do ar".into(),
        "coop: not-allowed" | "not-allowed" => "você não tem permissão para isso neste workspace".into(),
        "coop: not-here" => "isso só pode ser feito no próprio computador".into(),
        _ => error,
    }
}

/// Whether the window shows a workspace of another computer: what it says is not this person's.
pub fn showing() -> bool { get().is_some_and(|c| c.active.lock().unwrap().is_some()) }

/// The remote workspace shown and `card`, for what names only a card.
pub fn place(card: &str) -> Option<(String, String)> { Some((get()?.active.lock().unwrap().clone()?, card.to_owned())) }

/// A remote cell while it runs, as `notebook::live` says it of one that runs here.
pub fn cell(id: &str) -> Option<crate::notebook::Live> {
    let c = of(id)?.cell(id)?;
    Some(crate::notebook::Live { outputs: c["outputs"].as_array().cloned().unwrap_or_default(), count: c["count"].as_i64(), running: c["running"] == true, queued: c["queued"] == true,
        since: (c["running"] == true).then(std::time::Instant::now) })
}

/// Own (BUGS #669): what the terminals of the workspaces open here ask to open on their computers.
pub fn recruits() -> Vec<(String, Value)> { get().map_or(vec![], |c| c.guests().iter().flat_map(|g| g.asked("recruit")).collect()) }

/// Whether workspace `w` (as the window has it) runs on another computer, and that computer's name.
pub fn remote(w: &Value) -> Option<&str> { w["coop"]["host"].as_str() }
/// Which computer that is, whatever it is called (BUGS #641).
pub fn computer(w: &Value) -> Option<&str> { w["coop"]["computer"].as_str() }
/// What computer `id` is called among `all`: what this person named it (`names`, the preference `coopNames`), else its
/// own name, with a number when another before it has the same.
pub fn called(names: &Value, all: &[Value], id: &str) -> String {
    if let Some(name) = names[id].as_str().filter(|n| !n.is_empty()) { return name.to_owned(); }
    let mut seen: Vec<(&str, &str)> = vec![];
    for one in all.iter().filter_map(|w| Some((computer(w)?, remote(w)?))) { if !seen.iter().any(|s| s.0 == one.0) { seen.push(one); } }
    let Some(at) = seen.iter().position(|s| s.0 == id) else { return String::new() };
    match seen[..at].iter().filter(|s| s.1 == seen[at].1).count() { 0 => seen[at].1.to_owned(), n => format!("{} ({})", seen[at].1, n + 1) }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    /// BUGS #641: computers are told apart by what they are, not by their name.
    #[test]
    fn two_computers_of_one_name_are_two() {
        let w = |computer: &str, host: &str| serde_json::json!({ "coop": { "computer": computer, "host": host } });
        let all = [serde_json::json!({ "id": "local" }), w("a", "PC"), w("b", "PC"), w("a", "PC"), w("c", "Note")];
        let called = |names: serde_json::Value| ["a", "b", "c", "gone"].map(|id| super::called(&names, &all, id));
        assert_eq!(called(serde_json::Value::Null), ["PC", "PC (2)", "Note", ""]);
        assert_eq!(called(serde_json::json!({ "b": "Sala", "c": "" })), ["PC", "Sala", "Note", ""], "the person's own name (BUGS #642)");
    }

    /// BUGS #640: a picture of a note is found by its place's number, whatever stands around it.
    #[test]
    fn a_note_picture_is_asked_for_by_its_place() {
        let text = "# T\n![a.png|300](<C:/m/a.png>)\ntexto\n![b](/m/b.png)";
        assert_eq!(super::place_of(text, super::place_key("/m/b.png") as usize), Some("/m/b.png"));
        assert_eq!(super::place_of(text, super::place_key("C:/m/a.png") as usize), Some("C:/m/a.png"));
        assert_eq!(super::place_of(text, 1), None);
        assert_eq!(super::place_key("a"), 0xe40c292c, "FNV-1a, for good");
    }

    /// BUGS #636: the @ list of a terminal goes to the other computer without its commands, paths and blurred cards.
    #[test]
    fn what_a_terminal_reaches_goes_as_names() {
        let document = json!({ "nodes": [{ "id": "n1", "isRedacted": true, "content": { "terminal": { "id": "t1" } } }, { "id": "n2" }] });
        let reach = json!({ "self": { "command": "x" }, "terminals": [{ "id": "t1", "name": "Segredo" }, { "id": "t2", "name": "Dev", "command": "claude --token x" }], "notes": [],
            "portals": [], "links": [{ "id": "l", "target": "n1", "name": "a" }, { "id": "m", "target": "n2", "name": "b", "path": "C:/x" }] });
        let got = super::names_only(reach, &document).to_string();
        assert!(got.contains("Dev") && got.contains("\"n2\""), "{got}");
        assert!(["Segredo", "token", "C:/x", "n1"].iter().all(|s| !got.contains(s)), "{got}");
    }

    /// A file handed over never leaves its folder: only a plain name is kept of what the guest calls it.
    #[test]
    fn a_file_of_another_computer_takes_a_plain_name() {
        for (name, end) in [("foto da praça.png", "foto-da-praça.png"), (r"..\..\Startup\a.bat", "a.bat"), ("../../x:y.txt", "x-y.txt"), ("..", "arquivo"), ("", "arquivo")] {
            let got = super::put_name(name);
            assert_eq!(&got[9..], end, "{name}");
        }
        assert!(super::put_name(&format!("{}.png", "é".repeat(300))).ends_with("é.png") && super::put_name(&"a".repeat(300)).len() == 89);
    }
}
