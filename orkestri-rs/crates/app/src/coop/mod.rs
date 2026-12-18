//! Own (owner request 2026-12-18, BUGS #627: "faz um orkestri coop"): a workspace of this Orkestri opened in another one,
//! and the other way round. The rules and the connection are in `crates/coop`; here it meets the desktop (`Side`), the
//! window's calls (`route`), the port Wire answers on (`serve`) and the screen (ui.rs).
pub mod ui;

use crate::desktop_host::Wiring;
use ork_coop::channel::Secret;
use ork_coop::guest::{Guest, Known, Seat};
use ork_coop::host::{Desk, Host};
use ork_coop::members::{Book, Door, Scope};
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
    /// The remote workspace the window shows, if it shows one.
    active: Mutex<Option<String>>,
    window: std::thread::ThreadId,
}

/// This Orkestri, as the host and the guest need it.
struct Side { w: Arc<Wiring>, pages: Mutex<std::collections::HashMap<String, (f64, f64)>>, kept: Mutex<Kept>, log: Mutex<()>, notices: Mutex<Vec<(String, String)>> }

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
    /// The page of portal `card` as it is now, when it is open here; its size is what a press on it is measured by.
    fn page(&self, card: &str) -> Option<Vec<u8>> {
        use base64::Engine;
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
    fn computer(&self) -> String {
        std::env::var("COMPUTERNAME").ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok()).map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Orkestri".into())
    }
    fn version(&self) -> String {
        include_str!("../../../../version.json").split("\"version\"").nth(1).and_then(|r| r.split('"').nth(1)).unwrap_or_default().to_owned()
    }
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
    fn name(&self) -> String { self.computer() }
    fn version(&self) -> String { Side::version(self) }
    fn addresses(&self) -> Vec<String> { addresses() }
    fn keep(&self, book: &Book) { self.edit(|k| k.book = book.clone()); }
    fn picture(&self, document: &Value, card: &str, index: usize) -> Option<Vec<u8>> {
        let node = document["nodes"].as_array()?.iter().find(|n| n["id"] == card)?;
        if node["content"]["kind"] == "portal" { return self.page(card); }
        let file = match node["content"]["kind"].as_str()? {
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
        } else if what.get("interrupt").is_some() { crate::notebook::interrupt(&chain()); }
        else if what.get("restart").is_some() { crate::notebook::restart(&chain()); }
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
    fn cells(&self, document: &Value) -> Value {
        document["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] == "notebookCell" && !ork_coop::policy::hidden(n)).filter_map(|n| {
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
    fn name(&self) -> String { self.computer() }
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
    let side = Arc::new(Side { w: w.clone(), pages: Mutex::default(), kept: Mutex::new(kept), log: Mutex::default(), notices: Mutex::default() });
    let host = Host::new(side.clone(), book);
    let guests = hosts.into_iter().map(|h| Guest::start(side.clone(), h)).collect();
    let _ = COOP.set(Coop { side, host, guests: Mutex::new(guests), active: Mutex::default(), window: std::thread::current().id() });
    // For runs driven off screen: a pairing link written to a file, or entered from one, so the clipboard is left alone.
    #[cfg(feature = "inspection")]
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let Some(c) = get() else { return };
        if std::env::var_os("ORK_COOP_INVITE").is_some() { c.invite(Scope::Computer); }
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
    pub fn invite(&self, scope: Scope) -> String {
        if self.side.kept.lock().unwrap().beacon.is_empty() { self.side.edit(|k| k.beacon = ork_core::hex(&ork_core::random_bytes(16))); }
        let (id, secret): (String, Secret) = self.host.invite(scope);
        let link = Door { id, secret, host: self.side.computer(), addresses: addresses(), beacon: beacon_key() }.link();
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

    /// Forgets a host: its workspaces are gone from here.
    pub fn forget(&self, key: &str) {
        let gone = { let mut g = self.guests.lock().unwrap(); let i = g.iter().position(|g| g.known().key == key); i.map(|i| g.remove(i)) };
        if let Some(g) = gone { g.leave(); g.stop(); }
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

/// Whether workspace `w` (as the window has it) runs on another computer, and that computer's name.
pub fn remote(w: &Value) -> Option<&str> { w["coop"]["host"].as_str() }
