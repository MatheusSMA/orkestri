//! The other computer: a copy of the host's workspaces, kept by what the host sends, and changed here at once by what the
//! person does, before the host has answered. The window reads and changes the copy and never waits for the network.
use crate::channel::Secret;
use crate::link::{Ending, Outbox, PING, enter, run};
use crate::members::Door;
use crate::protocol::{PROTOCOL, ToGuest, ToHost, unpack};
use crate::diff;
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use ork_pty::watch::{Feed, Seen};
use ork_pty::{Manager, Pty};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The app, as the guest needs it. Called from the connection's thread.
pub trait Seat: Send + Sync + 'static {
    /// A remote workspace changed (its id here and its new generation), or the list of them did (`None`).
    fn changed(&self, workspace: Option<(&str, &str)>);
    /// The words of the note in `file` of a workspace changed.
    fn note(&self, _workspace: &str, _file: &str) {}
    /// A pointer moved or a picture came: only drawn again.
    fn moved(&self) {}
    /// Something the person should know: "refused", "dropped".
    fn notice(&self, code: &str, detail: &str);
    fn terminals(&self) -> Option<Manager>;
    fn ended(&self, _terminal: &str, _code: Option<i64>) {}
    /// What opens this host was learnt or changed: it is kept.
    fn keep(&self, host: &Known);
    fn name(&self) -> String;
    /// Which computer this is (`Known::computer`).
    fn computer(&self) -> String { String::new() }
    fn version(&self) -> String;
    /// The address the host's tunnel has now, from its beacon.
    fn find(&self, _beacon: &str) -> Option<String> { None }
}

/// A host this computer may enter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known { pub key: String, pub id: String, pub secret: Secret, pub host: String, pub addresses: Vec<String>, pub beacon: String, #[serde(default)] pub last: Option<String>,
    /// The simple view of each of its workspaces (the host's id), as this computer left it: never the host's own.
    #[serde(default)] pub views: HashMap<String, Value>,
    /// Where this computer left the canvas of each of its workspaces, `[origin, zoom]` (BUGS #672).
    #[serde(default)] pub cameras: HashMap<String, Value> }

impl Known {
    pub fn new(door: &Door) -> Known {
        Known { key: crate::random::<4>().iter().map(|b| format!("{b:02x}")).collect(), id: door.id.clone(), secret: door.secret, host: door.host.clone(), addresses: door.addresses.clone(), beacon: door.beacon.clone(), last: None, views: HashMap::new(), cameras: HashMap::new() }
    }
    /// What every id of this host starts with here, so it never meets one of this computer (a copied profile has them).
    fn prefix(&self) -> String { format!("coop-{}-", self.key) }
    /// Which computer it is: two may have one name, and one may have given a link for each workspace. Not the beacon
    /// itself, which finds its address.
    pub fn computer(&self) -> String {
        let of = if self.beacon.is_empty() { &self.key } else { &self.beacon };
        computer_of(of)
    }
}
/// Which computer has beacon `beacon`.
pub fn computer_of(beacon: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(beacon.as_bytes())[..6].iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Connecting,
    Online,
    /// Not reached: tried again by itself.
    Offline,
    /// The host took this computer out, or the link was used or is too old.
    Removed,
    /// Its protocol is another: "host" or "guest" must update.
    Outdated(String),
}

/// Another person's pointer on a workspace.
#[derive(Clone, Debug, PartialEq)]
pub struct Pointer { pub workspace: String, pub member: String, pub name: String, pub at: (f32, f32) }

struct Copy {
    /// The document as the host last sent it, with the host's ids.
    base: Value,
    /// What was done here and the host has not answered, in order.
    ahead: Vec<(u64, String, Vec<Value>)>,
    /// What the window sees: `base` with `ahead` made on it, in this computer's ids.
    view: Value,
}

#[derive(Default)]
struct State {
    status: Option<Status>,
    /// The computers its own is connected to, by name.
    linked: Vec<String>,
    list: Vec<Value>,
    copies: HashMap<String, Copy>,
    active: Option<String>,
    /// The workspaces the phone looks at (Wire), whatever the window shows, and when it last did.
    also: HashMap<String, Instant>,
    /// Ids made here: they keep the name the window knows them by.
    native: HashSet<String>,
    out: Option<Outbox>,
    answers: HashMap<u64, Sender<Result<Value, String>>>,
    /// Those whose refusal is told by who asked.
    quiet: HashSet<u64>,
    feeds: HashMap<String, Feed>,
    pointers: HashMap<String, Pointer>,
    pictures: HashMap<(String, String), Arc<Vec<u8>>>,
    /// When each picture was asked for, and whether it came.
    asked: HashMap<(String, String), (Instant, bool)>,
    /// What running cells print, by workspace, by card (as it is named here).
    cells: HashMap<String, HashMap<String, Value>>,
    /// The files of the notes whose words changed since the window was last told.
    words: Vec<(String, String)>,
}

/// How long a workspace the phone looked at stays open after its last look.
const LOOKED: Duration = Duration::from_secs(60);

impl State {
    fn is_open(&self, id: &str) -> bool { self.active.as_deref() == Some(id) || self.also.contains_key(id) }
    /// The workspace of card or terminal `id` (as it is named here): the one shown first.
    fn place(&self, id: &str) -> Option<String> {
        let holds = |w: &&String| self.copies.get(*w).is_some_and(|c| c.view["nodes"].as_array().into_iter().flatten().any(|n| n["id"] == id || n["content"]["terminal"]["id"] == id));
        self.active.iter().chain(self.also.keys()).chain(self.copies.keys()).find(holds).cloned()
    }
}

pub struct Guest {
    seat: Arc<dyn Seat>,
    known: Mutex<Known>,
    prefix: String,
    state: Mutex<State>,
    next: AtomicU64,
    stopped: AtomicBool,
    hurry: AtomicBool,
}

/// Long enough to be an id made by a program and not a word of a note.
fn an_id(s: &str) -> bool { s.len() >= 16 }

fn each_string(v: &mut Value, f: &mut impl FnMut(&mut String)) {
    match v {
        Value::String(s) => f(s),
        Value::Array(items) => items.iter_mut().for_each(|i| each_string(i, f)),
        Value::Object(map) => map.values_mut().for_each(|i| each_string(i, f)),
        _ => {}
    }
}
fn ids_in(v: &Value, out: &mut HashSet<String>) {
    match v {
        Value::Array(items) => items.iter().for_each(|i| ids_in(i, out)),
        Value::Object(map) => {
            for k in ["id", "target"] { if let Some(id) = map.get(k).and_then(Value::as_str).filter(|s| an_id(s)) { out.insert(id.into()); } }
            map.values().for_each(|i| ids_in(i, out));
        }
        _ => {}
    }
}

/// What `method` does to a document as far as it shows at once, the same for the window's ids and the host's. A method
/// not here shows when the host answers.
pub(crate) fn ahead(doc: &mut Value, method: &str, args: &[Value]) -> bool {
    let arg = |i: usize| args.get(i).unwrap_or(&Value::Null);
    let Some(nodes) = doc["nodes"].as_array_mut() else { return false };
    let at = |nodes: &Vec<Value>, id: &Value| nodes.iter().position(|n| n["id"] == *id);
    match method {
        "node.create" if arg(1)["id"].is_string() && at(nodes, &arg(1)["id"]).is_none() => nodes.push(arg(1).clone()),
        "node.setFrame" => { let Some(i) = at(nodes, arg(1)) else { return false }; nodes[i]["frame"] = arg(2).clone(); }
        "node.patch" => {
            let Some(i) = at(nodes, arg(1)) else { return false };
            let (Some(kind), Some(fields)) = (arg(2)["content"]["kind"].as_str(), arg(2)["content"]["patch"].as_object()) else { return false };
            let Some(card) = nodes[i]["content"][kind].as_object_mut() else { return false };
            card.extend(fields.clone());
        }
        "node.setFlags" => {
            let Some(i) = at(nodes, arg(1)) else { return false };
            for (k, v) in arg(2).as_object().into_iter().flatten() { nodes[i][k.as_str()] = v.clone(); }
        }
        "node.raise" => {
            let Some(i) = at(nodes, arg(1)) else { return false };
            let top = nodes.iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0);
            nodes[i]["zIndex"] = json!(top + 1);
        }
        "node.deleteMany" => {
            let gone: Vec<Value> = arg(1).as_array().cloned().unwrap_or_default();
            nodes.retain(|n| !gone.contains(&n["id"]));
            for key in ["connections", "noteConnections", "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "cellConnections", "terminalLinks"] {
                if let Some(links) = doc[key].as_array_mut() { links.retain(|l| !l.as_object().into_iter().flatten().any(|(k, v)| k != "id" && gone.contains(v))); }
            }
        }
        "note.write" => {
            let Some(texts) = doc["noteTexts"].as_array_mut() else { return false };
            match texts.iter_mut().find(|t| t["id"] == *arg(1)) { Some(t) => t["text"] = arg(2).clone(), None => texts.push(json!({ "id": arg(1), "text": arg(2) })) }
        }
        "connection.delete" => for key in ["connections", "noteConnections", "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "cellConnections", "terminalLinks"] {
            if let Some(links) = doc[key].as_array_mut() { links.retain(|l| l["id"] != *arg(1)); }
        },
        _ => return false,
    }
    true
}

/// The files of the notes of `now` whose words are not those of `was`.
fn changed_words(was: &Value, now: &Value) -> Vec<String> {
    let of = |v: &Value, id: &Value| v["noteTexts"].as_array().into_iter().flatten().find(|t| t["id"] == *id).map(|t| t["text"].clone());
    now["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] == "stickyNote" && of(was, &n["id"]).is_some_and(|w| Some(w) != of(now, &n["id"])))
        .filter_map(|n| n["content"]["stickyNote"]["fileName"].as_str().map(str::to_owned)).collect()
}

/// What a terminal of the host is typed through.
struct Keys { guest: std::sync::Weak<Guest>, terminal: String }
impl Pty for Keys {
    fn write(&self, data: &str) {
        if let Some(g) = self.guest.upgrade() { g.say(&ToHost::Type { terminal: self.terminal.clone(), data: data.into() }); }
    }
    fn resize(&self, _: u16, _: u16) {} // the host's card says its size
    fn kill(&self) {}
}

impl Guest {
    /// Starts connecting to `known`, and again whenever the connection ends, until `stop`.
    pub fn start(seat: Arc<dyn Seat>, known: Known) -> Arc<Guest> {
        let g = Arc::new(Guest { seat, prefix: known.prefix(), known: Mutex::new(known), state: Mutex::new(State { status: Some(Status::Connecting), ..State::default() }), next: AtomicU64::new(1), stopped: AtomicBool::new(false), hurry: AtomicBool::new(false) });
        let guest = g.clone();
        std::thread::Builder::new().name("coop-host".into()).spawn(move || guest.live()).expect("a thread");
        g
    }
    pub fn stop(&self) {
        self.stopped.store(true, SeqCst);
        if let Some(out) = &self.state.lock().unwrap().out { out.close(); }
    }
    /// Tries now, not at the next turn.
    pub fn hurry(&self) { self.hurry.store(true, SeqCst); }
    /// Computer `computer` was seen on this network at `address` (BUGS #659): when it is this host, away, it is tried
    /// there at once, with the access it already has. Only the secret lets in, so a false address opens nothing.
    pub fn near(&self, computer: &str, address: &str) {
        if self.status() != Status::Offline { return; }
        let mut k = self.known.lock().unwrap();
        if k.computer() != computer { return; }
        if !k.addresses.iter().any(|a| a == address) { k.addresses.insert(0, address.to_owned()); }
        drop(k);
        self.hurry();
    }

    pub fn known(&self) -> Known { self.known.lock().unwrap().clone() }
    pub fn status(&self) -> Status { self.state.lock().unwrap().status.clone().unwrap_or(Status::Offline) }
    /// The computers its own is connected to, as it said last.
    pub fn linked(&self) -> Vec<String> { self.state.lock().unwrap().linked.clone() }
    pub fn pointers(&self) -> Vec<Pointer> { self.state.lock().unwrap().pointers.values().cloned().collect() }
    /// Whether `id` (a workspace, a card or a terminal as this computer names it) is of this host.
    pub fn has(&self, id: &str) -> bool {
        if id.starts_with(&self.prefix) { return true; }
        let s = self.state.lock().unwrap();
        s.native.contains(id)
    }

    fn say(&self, message: &ToHost) -> bool {
        let s = self.state.lock().unwrap();
        if s.status != Some(Status::Online) { return false; }
        s.out.as_ref().map(|o| o.send(message)).is_some()
    }

    // ---- ids ----

    /// `v` with the ids its own computer knows.
    pub fn outward(&self, mut v: Value) -> Value {
        each_string(&mut v, &mut |s| if let Some(rest) = s.strip_prefix(&self.prefix) { *s = rest.to_owned(); });
        v
    }
    fn plain(&self, id: &str) -> String { id.strip_prefix(&self.prefix).unwrap_or(id).to_owned() }
    fn named(&self, id: &str, native: &HashSet<String>) -> String { if native.contains(id) { id.into() } else { format!("{}{id}", self.prefix) } }
    fn inward(&self, mut v: Value, native: &HashSet<String>) -> Value {
        let mut ids = HashSet::new();
        ids_in(&v, &mut ids);
        each_string(&mut v, &mut |s| if ids.contains(s.as_str()) && !native.contains(s.as_str()) { *s = format!("{}{s}", self.prefix); });
        v
    }

    // ---- what the window asks ----

    /// The workspaces of this host as the window lists them: the ones opened whole, the others by name.
    pub fn workspaces(&self) -> Vec<Value> {
        let s = self.state.lock().unwrap();
        s.list.iter().map(|w| self.shown(&s, w)).collect()
    }
    fn shown(&self, s: &State, listed: &Value) -> Value {
        let id = listed["id"].as_str().unwrap_or_default();
        let mut w = match s.copies.get(id) {
            Some(c) => c.view.clone(),
            None => json!({ "id": format!("{}{id}", self.prefix), "name": listed["name"], "icon": listed["icon"], "color": listed["color"], "generation": "coop@0", "nodes": [], "canvasOrigin": { "x": 0, "y": 0 }, "canvasZoom": 1 }),
        };
        // Own (BUGS #666): one not open here is as the list says it, not as it was when it was last open.
        if !s.is_open(id) { for k in ["name", "icon", "color", "isUnloaded"] { w[k] = listed[k].clone(); } }
        let online = s.status == Some(Status::Online);
        let known = self.known();
        w["coop"] = json!({ "host": known.host, "computer": known.computer(), "key": known.key, "online": online, "opened": s.copies.contains_key(id), "caps": listed["caps"] });
        if let Some(view) = known.views.get(id) { w["simpleView"] = view.clone(); }
        if let Some(at) = known.cameras.get(id) { (w["canvasOrigin"], w["canvasZoom"]) = (at[0].clone(), at[1].clone()); }
        w
    }

    /// A call of the window that names something of this host. `wait`: it was made off the window's thread and may wait
    /// for the host's answer.
    pub fn call(self: &Arc<Self>, method: &str, args: Vec<Value>, wait: bool) -> Result<Value, String> {
        let first = args.first().and_then(Value::as_str).unwrap_or_default().to_owned();
        let mine = args.clone();
        let args: Vec<Value> = args.into_iter().map(|a| self.outward(a)).collect();
        let id = self.plain(&first);
        match method {
            "workspace.switch" => { self.open(&id); return self.one(&id); }
            "workspace.setCamera" => {
                let known = { let mut k = self.known.lock().unwrap(); k.cameras.insert(id, json!([args[1], args[2]])); k.clone() };
                self.seat.keep(&known);
                return Ok(json!(true));
            }
            "workspace.setSimpleView" => {
                let known = { let mut k = self.known.lock().unwrap(); k.views.insert(id, mine.get(1).cloned().unwrap_or_default()); k.clone() };
                self.seat.keep(&known);
                return Ok(json!(true));
            }
            "note.read" => {
                let s = self.state.lock().unwrap();
                let texts = s.copies.get(&id).and_then(|c| c.view["noteTexts"].as_array());
                let note = args.get(1).and_then(Value::as_str).unwrap_or_default();
                return Ok(texts.into_iter().flatten().find(|t| self.plain(t["id"].as_str().unwrap_or("")) == note).map_or(json!(""), |t| t["text"].clone()));
            }
            "terminal.sessionState" => return Ok(json!({ "terminalId": first, "running": self.seat.terminals().is_some_and(|m| m.is_running(&first)), "state": "none", "reason": null })),
            "terminal.write" => { self.say(&ToHost::Type { terminal: id, data: args[1].as_str().unwrap_or_default().into() }); return Ok(json!(true)); }
            "terminal.resize" => return Ok(json!(false)),
            _ => {}
        }
        let Some(place) = crate::policy::place(method) else { return Err("coop: not-here".into()) };
        let workspace = match place {
            crate::policy::Place::Workspace => id,
            crate::policy::Place::Terminal => { let s = self.state.lock().unwrap(); s.place(&first).or_else(|| s.active.clone()).unwrap_or_default() }
        };
        let ask = self.next.fetch_add(1, SeqCst);
        // A folder or a file opened in a tree of the host is the one thing the window waits for, a moment.
        let file = matches!(method, "file.list" | "file.read" | "file.search" | "file.write" | "file.delete");
        let most = Duration::from_millis(if wait { 30_000 } else { 2_500 });
        let wait = wait || file;
        let told = {
            let mut s = self.state.lock().unwrap();
            if s.status != Some(Status::Online) { return Err("coop: offline".into()); }
            let caps = s.list.iter().find(|w| w["id"] == workspace.as_str()).and_then(|w| serde_json::from_value(w["caps"].clone()).ok()).unwrap_or_default();
            if let Some(c) = s.copies.get(&workspace) {
                // The same question the host asks: a button that should not have been there says so at once.
                crate::policy::check(method, &mine, &c.view, caps).map_err(|e| format!("coop: {e}"))?;
            }
            if method == "node.create" { let mut made = HashSet::new(); ids_in(&args[1], &mut made); s.native.extend(made); }
            if let Some(c) = s.copies.get_mut(&workspace) {
                // Made on what the window sees in place: a drag does not copy the whole document at each step.
                ahead(&mut c.view, method, &mine);
                c.view["generation"] = json!(format!("coop@{ask}"));
                c.ahead.push((ask, method.into(), args.clone()));
            }
            let told = wait.then(|| { let (tell, told) = channel(); s.answers.insert(ask, tell); told });
            if let Some(out) = &s.out { out.send(&ToHost::Call { id: ask, method: method.into(), args, generation: None }); }
            told
        };
        match told {
            Some(told) => {
                let answer = told.recv_timeout(most).unwrap_or_else(|_| Err("coop: no answer".into()))?;
                if answer.get("generation").is_some() { self.one(&workspace) } else { Ok(answer) }
            }
            None => self.one(&workspace),
        }
    }

    fn one(&self, id: &str) -> Result<Value, String> {
        let s = self.state.lock().unwrap();
        s.list.iter().find(|w| w["id"] == id).map(|w| self.shown(&s, w)).ok_or_else(|| "coop: unknown-workspace".into())
    }

    /// The window shows workspace `id` (the host's id): its document comes, and its terminals.
    fn open(&self, id: &str) {
        let before = { let mut s = self.state.lock().unwrap(); if s.active.as_deref() == Some(id) && s.copies.contains_key(id) { return; } s.active.replace(id.into()) };
        if let Some(old) = before.filter(|b| b != id) { self.shut(&old); }
        self.say(&ToHost::Open { workspace: id.into() });
    }
    /// The window shows none of this host's workspaces.
    pub fn leave(&self) {
        let before = self.state.lock().unwrap().active.take();
        if let Some(old) = before { self.shut(&old); }
    }
    /// This host is forgotten here: nothing of it stays open.
    pub fn quit(&self) {
        let also: Vec<String> = self.state.lock().unwrap().also.drain().map(|a| a.0).collect();
        self.leave();
        for id in also { self.shut(&id); }
    }
    /// The phone looks at workspace `id` (as it is named here): open beside what the window shows, until `LOOKED` after
    /// the last look.
    pub fn look(&self, id: &str) {
        let id = self.plain(id);
        let new = { let mut s = self.state.lock().unwrap(); let shown = s.active.as_deref() == Some(id.as_str()); s.also.insert(id.clone(), Instant::now()).is_none() && !shown };
        if new { self.say(&ToHost::Open { workspace: id }); }
    }
    /// Whether workspace `id` (as it is named here) is open here, on the window or the phone: what is held of another is old.
    pub fn shows(&self, id: &str) -> bool { self.state.lock().unwrap().is_open(&self.plain(id)) }
    /// What the phone no longer looks at is closed.
    fn unlook(&self) {
        let old: Vec<String> = { let mut s = self.state.lock().unwrap(); let old: Vec<String> = s.also.iter().filter(|(_, at)| at.elapsed() >= LOOKED).map(|a| a.0.clone()).collect(); for id in &old { s.also.remove(id); } old };
        for id in old { self.shut(&id); }
    }
    /// Closes workspace `id`, unless the window or the phone still looks at it.
    fn shut(&self, id: &str) {
        {
            let mut s = self.state.lock().unwrap();
            if s.is_open(id) { return; }
            let named = format!("{}{id}", self.prefix);
            s.pointers.retain(|_, p| p.workspace != named);
        }
        self.say(&ToHost::Close { workspace: id.into() });
        self.unwatch();
    }
    /// The terminals that run in the workspaces open here.
    fn wanted(s: &State) -> HashSet<String> {
        s.copies.iter().filter(|(id, _)| s.is_open(id)).flat_map(|(_, c)| c.view["nodes"].as_array().into_iter().flatten())
            .filter(|n| n["content"]["kind"] == "terminal" && n["content"]["terminal"]["isUnloaded"] != true)
            .filter_map(|n| n["content"]["terminal"]["id"].as_str().map(str::to_owned)).collect()
    }
    /// The terminals of no workspace open here are watched no more.
    fn unwatch(&self) {
        let gone: Vec<String> = { let mut s = self.state.lock().unwrap(); let wanted = Self::wanted(&s); let gone: Vec<String> = s.feeds.keys().filter(|t| !wanted.contains(*t)).cloned().collect(); for t in &gone { s.feeds.remove(t); } gone };
        for t in gone {
            self.say(&ToHost::Unwatch { terminal: self.plain(&t) });
            if let Some(m) = self.seat.terminals() { m.detach(&t); }
        }
    }
    /// The workspace of card or terminal `id`, both as they are named here.
    pub fn workspace_of(&self, id: &str) -> Option<String> { self.state.lock().unwrap().place(id).map(|w| format!("{}{w}", self.prefix)) }

    /// Where this computer's pointer is on workspace `id` (as it is named here).
    pub fn point(&self, id: &str, at: Option<(f32, f32)>) {
        self.say(&ToHost::Pointer { workspace: self.plain(id), at });
    }

    /// Picture `name` (a card, or `<card>/<n>`) of workspace `id`, the last that came. Asked for once, or again `every`
    /// so long after the one before came (a page as it is now).
    pub fn picture(&self, id: &str, name: &str, every: Option<Duration>) -> Option<Arc<Vec<u8>>> {
        let key = (self.plain(id), self.plain(name));
        let (last, ask) = {
            let mut s = self.state.lock().unwrap();
            let ask = s.status == Some(Status::Online) && s.asked.get(&key).is_none_or(|(at, came)| if *came { every.is_some_and(|e| at.elapsed() >= e) } else { at.elapsed() >= Duration::from_secs(10) });
            if ask { s.asked.insert(key.clone(), (Instant::now(), false)); }
            (s.pictures.get(&key).cloned(), ask)
        };
        if ask { self.say(&ToHost::Picture { workspace: key.0, name: key.1 }); }
        last
    }
    /// `what` done to card `card` of workspace `id`.
    pub fn act(&self, id: &str, card: &str, what: Value) { self.say(&ToHost::Act { workspace: self.plain(id), card: self.plain(card), what: self.outward(what) }); }
    /// The same, and its answer: waits for it, so never on the window's thread.
    pub fn ask(&self, id: &str, card: &str, what: Value) -> Result<Value, String> { self.ask_as(id, card, what, false) }
    /// Own (BUGS #673): `what` asked of the computer itself, which only one that gave this one all of it answers. A
    /// refusal is only returned: the person is told by who asked.
    pub fn ask_it(&self, what: Value) -> Result<Value, String> {
        let whole = self.whole().ok_or("coop: offline")?;
        self.ask_as(&whole, "", what, true)
    }
    /// A workspace of this host that this computer has full control of, while it is connected.
    fn whole(&self) -> Option<String> {
        let s = self.state.lock().unwrap();
        if s.status != Some(Status::Online) { return None; }
        s.list.iter().find(|w| w["caps"]["total"] == true).and_then(|w| w["id"].as_str().map(str::to_owned))
    }
    /// Whether this host is reached now and gave this computer all of it.
    pub fn is_whole(&self) -> bool { self.whole().is_some() }
    fn ask_as(&self, id: &str, card: &str, what: Value, quiet: bool) -> Result<Value, String> {
        let ask = self.next.fetch_add(1, SeqCst);
        let (tell, told) = channel();
        { let mut s = self.state.lock().unwrap(); s.answers.insert(ask, tell); if quiet { s.quiet.insert(ask); } }
        if !self.say(&ToHost::Ask { id: ask, workspace: self.plain(id), card: self.plain(card), what }) {
            let mut s = self.state.lock().unwrap();
            s.answers.remove(&ask);
            s.quiet.remove(&ask);
            return Err("coop: offline".into());
        }
        let answer = told.recv_timeout(Duration::from_secs(120)).unwrap_or_else(|_| Err("coop: no answer".into()));
        let mut s = self.state.lock().unwrap();
        s.answers.remove(&ask);
        s.quiet.remove(&ask);
        answer.map(|v| self.inward(v, &s.native))
    }
    /// What cell `card` prints while it runs there.
    pub fn cell(&self, card: &str) -> Option<Value> { self.state.lock().unwrap().cells.values().find_map(|c| c.get(card)).cloned() }

    /// Every card of the open workspaces that says `key` there, and what it says.
    pub fn asked(&self, key: &str) -> Vec<(String, Value)> {
        self.state.lock().unwrap().cells.values().flatten().filter(|(_, v)| !v[key].is_null()).map(|(id, v)| (id.clone(), v[key].clone())).collect()
    }

    // ---- the copy ----

    /// `id`'s view made again from what the host sent and what it has not answered.
    fn redraw(&self, s: &mut State, id: &str) -> Option<String> {
        let native = std::mem::take(&mut s.native);
        let generation = s.copies.get_mut(id).map(|c| {
            let mut view = self.inward(crate::policy::harmless(&c.base_now()), &native);
            let generation = format!("coop@{}", self.next.fetch_add(1, SeqCst));
            view["generation"] = json!(generation);
            let was = std::mem::replace(&mut c.view, view);
            let words = changed_words(&was, &c.view);
            (generation, words)
        });
        s.native = native;
        let generation = generation.map(|(g, words)| { s.words.extend(words.into_iter().map(|f| (id.to_owned(), f))); g });
        generation
    }
    fn say_changed(&self, id: &str, generation: Option<String>) {
        if let Some(g) = generation { self.seat.changed(Some((&format!("{}{id}", self.prefix), &g))); }
        let words = std::mem::take(&mut self.state.lock().unwrap().words);
        for (w, file) in words { self.seat.note(&format!("{}{w}", self.prefix), &file); }
    }

    /// The terminals of the workspaces open here are watched; those gone from them are not.
    fn follow(self: &Arc<Self>) {
        let Some(m) = self.seat.terminals() else { return };
        self.unwatch();
        let new: Vec<String> = { let s = self.state.lock().unwrap(); Self::wanted(&s).into_iter().filter(|t| !s.feeds.contains_key(t)).collect() };
        for t in new { self.attach(&m, &t); self.say(&ToHost::Watch { terminal: self.plain(&t) }); }
    }
    fn attach(self: &Arc<Self>, m: &Manager, t: &str) {
        m.detach(t);
        if let Ok(feed) = m.attach(t, Arc::new(Keys { guest: Arc::downgrade(self), terminal: self.plain(t) })) { self.state.lock().unwrap().feeds.insert(t.into(), feed); }
    }
    fn feed(self: &Arc<Self>, terminal: &str, seen: Seen) {
        let Some(m) = self.seat.terminals() else { return };
        let t = { let s = self.state.lock().unwrap(); self.named(terminal, &s.native) };
        // It ended and runs again: a new screen for it.
        if !m.is_running(&t) && matches!(seen, Seen::Screen { .. }) && self.state.lock().unwrap().feeds.contains_key(&t) { self.attach(&m, &t); }
        let ended = if let Seen::Ended(code) = &seen { Some(*code) } else { None };
        if let Some(f) = self.state.lock().unwrap().feeds.get(&t) { f.tell(seen); }
        if let Some(code) = ended { self.seat.ended(&t, code); }
    }

    // ---- the connection ----

    fn live(self: Arc<Self>) {
        let mut turn = 0;
        while !self.stopped.load(SeqCst) {
            // Own (BUGS #659): a turn that breaks is one that did not reach; this thread is the only way back to that host.
            let reached = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.once())).unwrap_or_else(|_| { self.status_is(Status::Offline); false });
            // The first turn of a link just pasted is told (BUGS #645): it said "connecting" and then nothing.
            let invited = turn == 0 && !reached && self.known().id.starts_with('i');
            if matches!(self.status(), Status::Removed) {
                if invited { self.seat.notice("used", &self.known().key); }
                return;
            }
            if invited && self.status() == Status::Offline { self.seat.notice("unreached", &self.known().host); }
            if reached { turn = 0; }
            let wait = [1, 2, 4, 8, 15][turn.min(4)];
            turn += 1;
            let until = Instant::now() + Duration::from_secs(wait);
            while Instant::now() < until && !self.stopped.load(SeqCst) && !self.hurry.swap(false, SeqCst) { std::thread::sleep(Duration::from_millis(100)); }
        }
    }

    fn status_is(&self, status: Status) {
        self.state.lock().unwrap().status = Some(status);
        self.seat.changed(None);
    }

    /// One turn: every address in its order until one lets in, and the connection until it ends. Whether one did.
    fn once(self: &Arc<Self>) -> bool {
        let known = self.known();
        let home = |a: &&String| !a.starts_with("https://");
        let mut ways: Vec<String> = known.addresses.iter().filter(home).chain(known.last.iter()).chain(known.addresses.iter().filter(|a| !home(a))).cloned().collect();
        let mut refused = false;
        let mut found = false;
        let mut i = 0;
        loop {
            if i == ways.len() {
                // None of those it knew: the tunnel may have another address now.
                if found { break; }
                found = true;
                let near: Vec<String> = known.addresses.iter().filter(home).cloned().collect();
                ways.extend(crate::link::elsewhere(&near).into_iter().chain(self.seat.find(&known.beacon)));
                if i == ways.len() { break; }
            }
            let way = ways[i].clone();
            i += 1;
            if ways[..i - 1].contains(&way) || self.stopped.load(SeqCst) { continue; }
            match enter(&way, &known.id, &known.secret) {
                Ok((ws, sealed)) => {
                    if known.last.as_ref() != Some(&way) { let k = { let mut k = self.known.lock().unwrap(); k.last = Some(way); k.clone() }; self.seat.keep(&k); }
                    self.talk(ws, sealed);
                    return true;
                }
                Err(Ending::Refused) => refused = true,
                Err(_) => {}
            }
        }
        // Another Orkestri may answer at the same address of another network: only the host itself says "removed".
        // An invite that is refused is over, though: nothing else will ever open it.
        self.status_is(if refused && known.id.starts_with('i') { Status::Removed } else { Status::Offline });
        false
    }

    fn talk(self: &Arc<Self>, ws: tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>, sealed: crate::channel::Sealed) {
        let out = Outbox::default();
        out.send(&ToHost::Hello { protocol: PROTOCOL, app: self.seat.version(), name: self.seat.name(), computer: self.seat.computer() });
        let mut pinged = Instant::now();
        run(ws, sealed, &out, |bytes| if let Some(m) = unpack::<ToGuest>(&bytes) { self.heard(m, &out) }, || {
            if pinged.elapsed() >= PING { pinged = Instant::now(); out.send(&ToHost::Ping); }
            self.unlook();
        });
        let dropped = {
            let mut s = self.state.lock().unwrap();
            s.out = None;
            s.pointers.clear();
            s.asked.clear();
            s.cells.clear();
            for (_, tell) in s.answers.drain() { let _ = tell.send(Err("coop: offline".into())); }
            if s.status == Some(Status::Online) { s.status = Some(Status::Offline); }
            let ids: Vec<String> = s.copies.iter().filter(|(_, c)| !c.ahead.is_empty()).map(|(id, _)| id.clone()).collect();
            for c in s.copies.values_mut() { c.ahead.clear(); }
            ids.into_iter().map(|id| (id.clone(), self.redraw(&mut s, &id))).collect::<Vec<_>>()
        };
        for (id, g) in dropped { self.say_changed(&id, g); self.seat.notice("dropped", ""); }
        self.seat.changed(None);
    }

    fn heard(self: &Arc<Self>, message: ToGuest, out: &Outbox) {
        match message {
            ToGuest::Welcome { host, member, secret, addresses, .. } => {
                let k = {
                    let mut k = self.known.lock().unwrap();
                    (k.id, k.host, k.addresses) = (member, host, addresses);
                    if let Some(s) = secret.and_then(|s| B64.decode(s).ok()).and_then(|s| s.try_into().ok()) { k.secret = s; }
                    k.clone()
                };
                self.seat.keep(&k);
                let open: HashSet<String> = { let mut s = self.state.lock().unwrap(); s.out = Some(out.clone()); s.status = Some(Status::Online); s.active.iter().chain(s.also.keys()).cloned().collect() };
                for id in open { self.say(&ToHost::Open { workspace: id }); }
                self.seat.changed(None);
            }
            ToGuest::Outdated { older } => self.status_is(Status::Outdated(older)),
            ToGuest::Removed => self.status_is(Status::Removed),
            ToGuest::Workspaces { list } => {
                { let mut s = self.state.lock().unwrap(); s.copies.retain(|id, _| list.iter().any(|w| w["id"] == id.as_str())); s.list = list; }
                self.seat.changed(None);
            }
            ToGuest::Document { workspace, document, .. } => {
                let (generation, shown, first) = {
                    let mut s = self.state.lock().unwrap();
                    // The first time the window opens it, it is looked at where the host looks at it; from then on it stays
                    // where this computer leaves it, wherever the host goes (BUGS #672).
                    let mut known = self.known.lock().unwrap();
                    let at = json!([document["canvasOrigin"], document["canvasZoom"]]);
                    let first = s.active.as_ref() == Some(&workspace) && at[0].is_object() && !known.cameras.contains_key(&workspace);
                    if first { known.cameras.insert(workspace.clone(), at); }
                    let first = first.then(|| known.clone());
                    drop(known);
                    s.copies.insert(workspace.clone(), Copy { base: document, ahead: vec![], view: Value::Null });
                    let generation = self.redraw(&mut s, &workspace);
                    // Its terminals are asked for again: the connection, or its being open, is new. Those of another
                    // workspace open here go on as they are.
                    let shown: Vec<String> = s.feeds.keys().filter(|t| s.place(t).as_ref() == Some(&workspace)).cloned().collect();
                    for t in &shown { s.feeds.remove(t); }
                    (generation, shown, first)
                };
                if let Some(known) = first { self.seat.keep(&known); }
                if let Some(m) = self.seat.terminals() { for t in shown { m.detach(&t); } }
                self.follow();
                self.say_changed(&workspace, generation);
            }
            ToGuest::Changed { workspace, from, change, .. } => {
                let (fits, generation) = {
                    let mut s = self.state.lock().unwrap();
                    let Some(c) = s.copies.get_mut(&workspace) else { return };
                    let fits = c.base["generation"] == from.as_str() && diff::apply(&mut c.base, &change);
                    (fits, if fits { self.redraw(&mut s, &workspace) } else { None })
                };
                if !fits { out.send(&ToHost::Open { workspace }); return; }
                self.follow();
                self.say_changed(&workspace, generation);
            }
            ToGuest::Answer { id, ok, error } => {
                let answer = match error { Some(e) => Err(e), None => Ok(ok.unwrap_or(Value::Null)) };
                let (tell, redrawn, quiet) = {
                    let mut s = self.state.lock().unwrap();
                    let of = s.copies.iter().find(|(_, c)| c.ahead.iter().any(|a| a.0 == id)).map(|(w, _)| w.clone());
                    let redrawn = of.and_then(|w| { s.copies.get_mut(&w).unwrap().ahead.retain(|a| a.0 != id); self.redraw(&mut s, &w).map(|g| (w, g)) });
                    (s.answers.remove(&id), redrawn, s.quiet.contains(&id))
                };
                if let Some((w, g)) = redrawn { self.say_changed(&w, Some(g)); }
                if let (Err(e), false) = (&answer, quiet) { self.seat.notice("refused", e); }
                if let Some(tell) = tell { let _ = tell.send(answer); }
            }
            ToGuest::Screen { terminal, cols, rows, data } => self.feed(&terminal, Seen::Screen { cols, rows, data }),
            ToGuest::Output { terminal, data } => self.feed(&terminal, Seen::Output(data)),
            ToGuest::Ended { terminal, code } => self.feed(&terminal, Seen::Ended(code)),
            ToGuest::Pointer { workspace, member, name, at } => {
                let mut s = self.state.lock().unwrap();
                match at { Some(at) => drop(s.pointers.insert(member.clone(), Pointer { workspace: format!("{}{workspace}", self.prefix), member, name, at })), None => drop(s.pointers.remove(&member)) }
                drop(s);
                self.seat.moved();
            }
            ToGuest::Picture { workspace, name, data } => {
                {
                    let mut s = self.state.lock().unwrap();
                    let key = (workspace, name);
                    if let Some(a) = s.asked.get_mut(&key) { a.1 = true; }
                    match data.and_then(|d| B64.decode(d).ok()) { Some(p) => drop(s.pictures.insert(key, Arc::new(p))), None => drop(s.pictures.remove(&key)) }
                }
                self.seat.moved();
            }
            ToGuest::Event { name, payload } if name == "cells" => {
                {
                    let mut s = self.state.lock().unwrap();
                    let cells = payload["cells"].as_object().into_iter().flatten().map(|(id, v)| (self.named(id, &s.native), v.clone())).collect();
                    s.cells.insert(payload["workspace"].as_str().unwrap_or_default().to_owned(), cells);
                }
                self.seat.moved();
            }
            ToGuest::Event { name, payload } if name == "linked" => {
                self.state.lock().unwrap().linked = payload.as_array().into_iter().flatten().filter_map(|n| n.as_str().map(str::to_owned)).take(20).collect();
                self.seat.moved();
            }
            ToGuest::Event { .. } | ToGuest::Pong => {}
        }
    }
}

impl Copy {
    /// The document with what was done here already made on it, in the host's ids.
    fn base_now(&self) -> Value {
        let mut doc = self.base.clone();
        for (_, method, args) in &self.ahead { ahead(&mut doc, method, args); }
        doc
    }
}
