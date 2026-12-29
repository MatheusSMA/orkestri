//! The computer where the workspace lives. Each guest has a thread for its connection and one that runs what it asks, in
//! order; one more thread tells everyone what changed in a document. Nothing here draws or stores: the app is a `Desk`.
use crate::channel::Secret;
use crate::link::{Ending, Outbox, run, welcome};
use crate::members::{Book, Scope};
use crate::near::{self, Near};
use crate::policy::{self, Caps};
use crate::protocol::{PROTOCOL, ToGuest, ToHost, unpack};
use crate::{diff, now_ms};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use ork_pty::Manager;
use ork_pty::watch::Seen;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::net::TcpStream;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// The app, as the host needs it. Every method may be called from any thread.
pub trait Desk: Send + Sync + 'static {
    /// The workspaces in the window's shape, each with its `generation`.
    fn workspaces(&self) -> Vec<Value>;
    fn workspace(&self, id: &str) -> Option<Value> { self.workspaces().into_iter().find(|w| w["id"] == id) }
    /// A method of the contract, as the window calls it.
    fn call(&self, method: &str, args: Vec<Value>, generation: Option<String>) -> Result<Value, String>;
    fn terminals(&self) -> Option<Manager>;
    /// The roles this computer has (`rolePresets`).
    fn roles(&self) -> Vec<Value> { vec![] }
    /// This computer's name, the app's version and the addresses it can be reached at now.
    fn name(&self) -> String;
    fn version(&self) -> String;
    fn addresses(&self) -> Vec<String>;
    /// Which computer this is (`Known::computer`), and a new link to all of it for a computer paired by hand (near.rs).
    fn computer(&self) -> String { String::new() }
    fn link(&self) -> String { String::new() }
    /// The computers this one is connected to, either way, by name: told to the owner's other computers.
    fn linked(&self) -> Vec<String> { vec![] }
    /// The book changed: it is kept.
    fn keep(&self, book: &Book);
    /// The picture of card `card` of workspace `document` (JPEG or PNG), `index` the n-th of an album. May take a while.
    fn picture(&self, _document: &Value, _card: &str, _index: usize) -> Option<Vec<u8>> { None }
    /// `what` (allowed already, `policy::act`) done to a card.
    fn act(&self, _document: &Value, _card: &str, _what: &Value) {}
    /// `what` (allowed already, `policy::ask`; `card` empty: the canvas) and its answer.
    fn ask(&self, _document: &Value, _card: &str, _what: &Value) -> Result<Value, String> { Err("not-here".into()) }
    /// What the notebook cells of a workspace print while they run, by card.
    fn cells(&self, _document: &Value) -> Value { json!({}) }
    /// Whether an address of a connection is on this computer's own network, not the tunnel's.
    fn beside(&self, from: &str) -> bool { from.parse::<std::net::Ipv4Addr>().is_ok_and(|v| v.is_private() || v.is_loopback()) }
    /// One line of the log: who, and what.
    fn log(&self, _member: &str, _what: &str) {}
    /// Who is connected, or where a pointer is, changed: the window draws again.
    fn changed(&self) {}
}

/// A terminal's output waits this long, so a fast program sends a few large messages and not thousands.
const GROUPED: Duration = Duration::from_millis(30);
/// A guest this far behind gets the screen as it is later, not everything that went by.
const BEHIND: usize = 1 << 20;

#[derive(Default)]
struct Terminal { key: Option<u64>, screen: Option<Seen>, text: String, ended: Option<Option<i64>>, lost: bool }

struct Guest {
    member: String,
    out: Outbox,
    /// The workspaces it has open, as it was last sent each.
    open: Mutex<HashMap<String, Value>>,
    /// What the cells of a workspace were last said to print.
    cells: Mutex<HashMap<String, Value>>,
    /// The terminals it wants to see, running or not.
    watched: Mutex<HashMap<String, Arc<Mutex<Terminal>>>>,
    /// Pictures asked for and not sent yet.
    pictures: AtomicUsize,
    /// One look at a time: two at once would each leave a watcher, and everything be said twice.
    looking: Mutex<()>,
    /// The computers it was last told this one is connected to.
    linked: Mutex<Option<Vec<String>>>,
    /// The workspaces it was last told of.
    listed: Mutex<Vec<Value>>,
    /// Where its pointer is: the workspace and the place.
    pointer: Mutex<Option<(String, (f32, f32))>>,
}

/// One connected guest, for the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Present { pub member: String, pub name: String, pub workspaces: Vec<String>, pub pointer: Option<(String, (f32, f32))> }

pub struct Host {
    me: Weak<Host>,
    pub near: Near,
    desk: Arc<dyn Desk>,
    book: Mutex<Book>,
    keeping: Mutex<()>,
    guests: Mutex<Vec<Arc<Guest>>>,
    /// The workspaces as they were when last looked at: what a key typed is checked against.
    seen: Mutex<HashMap<String, Arc<Value>>>,
    changed: Mutex<Sender<String>>,
    failed: Mutex<Vec<(String, Instant)>>,
    /// Connections that have not said who they are yet.
    knocking: Mutex<Vec<String>>,
}

impl Host {
    pub fn new(desk: Arc<dyn Desk>, book: Book) -> Arc<Host> {
        let (changed, changes) = channel::<String>();
        let host = Arc::new_cyclic(|me| Host { me: me.clone(), near: Near::default(), desk, book: Mutex::new(book), keeping: Mutex::default(), guests: Mutex::default(), seen: Mutex::default(), changed: Mutex::new(changed), failed: Mutex::default(), knocking: Mutex::default() });
        let me = host.me.clone();
        std::thread::Builder::new().name("coop-changes".into()).spawn(move || {
            while let Ok(first) = changes.recv() {
                // A drag or an agent at work changes it many times: they go together.
                std::thread::sleep(Duration::from_millis(20));
                let ids: HashSet<String> = std::iter::once(first).chain(changes.try_iter()).collect();
                let Some(host) = me.upgrade() else { return };
                for id in ids { host.refresh(&id, None); }
            }
        }).expect("a thread");
        let me = host.me.clone();
        std::thread::Builder::new().name("coop-cells".into()).spawn(move || { let mut turn = 0u32; loop {
            std::thread::sleep(Duration::from_millis(250));
            let Some(host) = me.upgrade() else { return };
            host.say_cells();
            turn += 1;
            if turn % 8 == 0 { host.say_linked(); }
        } }).expect("a thread");
        host
    }

    /// Which computers this one is connected to, to the owner's other ones, when it changed.
    fn say_linked(&self) {
        let own: Vec<Arc<Guest>> = { let b = self.book.lock().unwrap(); self.of(None).into_iter().filter(|g| b.members.get(&g.member).is_some_and(|m| m.scope == Scope::Computer)).collect() };
        if own.is_empty() { return; }
        let now = self.desk.linked();
        for g in own {
            if g.linked.lock().unwrap().replace(now.clone()).as_ref() == Some(&now) { continue; }
            g.out.send(&ToGuest::Event { name: "linked".into(), payload: json!(now) });
        }
    }

    /// What running cells print, to who has their workspace open, when it changed.
    fn say_cells(&self) {
        for g in self.of(None).iter().filter(|g| g.out.waiting() < BEHIND) {
            let open: Vec<String> = g.open.lock().unwrap().keys().cloned().collect();
            for id in open {
                let Some(w) = self.seen.lock().unwrap().get(&id).cloned() else { continue };
                let now = self.desk.cells(&w);
                let mut cells = g.cells.lock().unwrap();
                if *cells.get(&id).unwrap_or(&json!({})) == now { continue; }
                g.out.send(&ToGuest::Event { name: "cells".into(), payload: json!({ "workspace": id, "cells": now }) });
                cells.insert(id, now);
            }
        }
    }

    // ---- what the window asks ----

    pub fn book(&self) -> Book { self.book.lock().unwrap().clone() }
    /// Someone may come in, so the port is open.
    pub fn is_open(&self) -> bool { self.near.is_open() || !self.book.lock().unwrap().is_empty(now_ms()) }

    pub fn invite(&self, scope: Scope) -> (String, Secret) {
        self.edit(|b| b.invite(now_ms(), scope))
    }
    /// Asks the Orkestri at `address` to pair, on a thread; `near` says how it goes. False: another pairing is on its way.
    pub fn pair(self: &Arc<Self>, address: &str, name: &str) -> bool {
        if !self.near.begin(name, false) { return false; }
        let (host, address) = (self.clone(), address.to_owned());
        std::thread::spawn(move || {
            match crate::link::enter(&address, near::ID, &near::OPEN) {
                Ok((ws, sealed)) => host.meet(ws, sealed, true),
                Err(_) => host.near.finish(near::End::Gone),
            }
            host.desk.changed();
        });
        true
    }
    fn meet<S: crate::link::Carrier>(&self, ws: tungstenite::WebSocket<S>, sealed: crate::channel::Sealed, asker: bool) {
        let me = near::Me { name: self.desk.name(), computer: self.desk.computer(), link: &|| self.desk.link() };
        self.near.talk(ws, sealed, asker, me, &|| self.desk.changed());
    }
    /// An invite nobody was given is over.
    pub fn revoke(&self, invite: &str) { self.edit(|b| b.revoke(invite)); }
    fn edit<T>(&self, change: impl FnOnce(&mut Book) -> T) -> T {
        let _one = self.keeping.lock().unwrap(); // kept in the order they were made
        let (out, book) = { let mut b = self.book.lock().unwrap(); let out = change(&mut b); (out, b.clone()) };
        self.desk.keep(&book);
        self.desk.changed();
        out
    }

    /// Takes a member out: its connection ends now and its secret opens nothing.
    pub fn remove(&self, member: &str) {
        self.edit(|b| b.remove(member));
        for g in self.guests.lock().unwrap().iter().filter(|g| g.member == member) {
            g.out.send(&ToGuest::Removed);
            g.out.close();
        }
    }

    /// What `member` may do in `workspace` from now on; None: it no longer sees it. Not for the owner's own computers.
    pub fn permit(&self, member: &str, workspace: &str, caps: Option<Caps>) {
        self.edit(|b| if let Some(Scope::Workspaces(list)) = b.members.get_mut(member).map(|m| &mut m.scope) {
            match caps { Some(c) => drop(list.insert(workspace.into(), c)), None => drop(list.remove(workspace)) }
        });
        for g in self.of(Some(member)) { self.list_to(&g); }
        self.told(workspace);
    }

    pub fn present(&self) -> Vec<Present> {
        let book = self.book();
        self.of(None).iter().map(|g| Present { member: g.member.clone(), name: book.members.get(&g.member).map(|m| m.name.clone()).unwrap_or_default(),
            workspaces: g.open.lock().unwrap().keys().cloned().collect(), pointer: g.pointer.lock().unwrap().clone() }).collect()
    }

    /// Every connection ends (Orkestri closes).
    pub fn stop(&self) { for g in self.guests.lock().unwrap().iter() { g.out.close(); } }

    /// Where the host's own pointer is, for who has that workspace open.
    pub fn point(&self, workspace: &str, at: Option<(f32, f32)>) { self.point_from("host", &self.desk.name(), workspace, at); }
    fn point_from(&self, member: &str, name: &str, workspace: &str, at: Option<(f32, f32)>) {
        for g in self.of(None).iter().filter(|g| g.member != member && g.out.waiting() < BEHIND && g.open.lock().unwrap().contains_key(workspace)) {
            g.out.send(&ToGuest::Pointer { workspace: workspace.into(), member: member.into(), name: name.into(), at });
        }
    }

    // ---- what the desktop tells ----

    /// Workspace `id` changed.
    pub fn told(&self, id: &str) {
        if !self.guests.lock().unwrap().is_empty() { let _ = self.changed.lock().unwrap().send(id.into()); }
    }
    /// The roles may have changed: every workspace someone has open is looked at again.
    pub fn told_roles(&self) {
        let open: HashSet<String> = self.of(None).iter().flat_map(|g| g.open.lock().unwrap().keys().cloned().collect::<Vec<_>>()).collect();
        for id in open { self.told(&id); }
    }
    /// Terminal `id` started: who waits for it sees it.
    pub fn started(&self, id: &str) {
        for g in self.of(None) {
            let t = g.watched.lock().unwrap().get(id).cloned();
            if let Some(t) = t { self.look(&g, id, &t); }
        }
    }

    // ---- guests ----

    fn of(&self, member: Option<&str>) -> Vec<Arc<Guest>> { self.guests.lock().unwrap().iter().filter(|g| member.is_none_or(|m| g.member == m)).cloned().collect() }
    fn caps(&self, member: &str, workspace: &str) -> Option<Caps> { self.book.lock().unwrap().members.get(member)?.caps(workspace) }
    /// The workspace of terminal `terminal` among those last looked at.
    fn place(&self, terminal: &str) -> Option<Arc<Value>> {
        self.seen.lock().unwrap().values().find(|w| w["nodes"].as_array().into_iter().flatten().any(|n| n["content"]["kind"] == "terminal" && n["content"]["terminal"]["id"] == terminal)).cloned()
    }

    /// Whether `g` sees what terminal `id` prints: its workspace is open to it and the card is not blurred.
    fn sees(&self, g: &Guest, id: &str) -> bool {
        self.place(id).is_some_and(|w| self.caps(&g.member, w["id"].as_str().unwrap_or("")).is_some()
            && !w["nodes"].as_array().into_iter().flatten().any(|n| n["content"]["terminal"]["id"] == id && policy::hidden(n)))
    }
    /// The terminals it watches are the ones it may see now, after a permission or a card changed.
    fn settle(&self, g: &Arc<Guest>) {
        let watched: Vec<(String, Arc<Mutex<Terminal>>)> = g.watched.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (id, t) in watched {
            let on = t.lock().unwrap().key.is_some();
            if on != self.sees(g, &id) { self.look(g, &id, &t); }
        }
    }

    /// Workspace `w` in the list of `g`; None: it does not see it.
    fn listed(&self, g: &Guest, w: &Value) -> Option<Value> {
        if !w["archiveOf"].is_null() || w["readOnly"] == true { return None; }
        let caps = self.caps(&g.member, w["id"].as_str()?)?;
        Some(json!({ "id": w["id"], "name": w["name"], "icon": w["icon"], "color": w["color"], "isUnloaded": w["isUnloaded"] == true, "caps": caps }))
    }
    fn list_to(&self, g: &Guest) {
        let list: Vec<Value> = self.desk.workspaces().iter().filter_map(|w| self.listed(g, w)).collect();
        *g.listed.lock().unwrap() = list.clone();
        g.out.send(&ToGuest::Workspaces { list });
    }

    /// The words of each note: its file is on this computer, so they travel with the document.
    fn texts(&self, w: &Value) -> Vec<Value> {
        w["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] == "stickyNote" && n["isRedacted"] != true)
            .filter_map(|n| Some(json!({ "id": n["id"], "text": self.desk.call("note.read", vec![w["id"].clone(), n["id"].clone()], None).ok()? }))).collect()
    }

    /// Workspace `id` as it is now, to who has it open (`only` one guest, or all).
    fn refresh(&self, id: &str, only: Option<&Arc<Guest>>) {
        let now = self.desk.workspace(id).map(Arc::new);
        match &now { Some(w) => drop(self.seen.lock().unwrap().insert(id.into(), w.clone())), None => drop(self.seen.lock().unwrap().remove(id)) }
        let texts = now.as_ref().map(|w| self.texts(w)).unwrap_or_default();
        let roles = self.desk.roles();
        for g in self.of(None).iter().filter(|g| only.is_none_or(|o| Arc::ptr_eq(o, g))) {
            self.settle(g);
            // Own (owner request 2026-12-28, BUGS #666): put to rest, named or made since, open there or not: it is told.
            let is = now.as_ref().and_then(|w| self.listed(g, w));
            if is.as_ref() != g.listed.lock().unwrap().iter().find(|w| w["id"] == id) { self.list_to(g); }
            let mut open = g.open.lock().unwrap();
            let Some(before) = open.get_mut(id) else { continue };
            let Some((w, caps)) = now.as_ref().zip(self.caps(&g.member, id)) else {
                open.remove(id);
                drop(open);
                self.list_to(g);
                continue;
            };
            let shown = with_more(policy::shown(w, caps), &texts, &roles);
            let change = diff::between(before, &shown);
            if change.as_object().is_some_and(|c| c.is_empty()) { continue; }
            let of = |v: &Value| v["generation"].as_str().unwrap_or_default().to_owned();
            g.out.send(&ToGuest::Changed { workspace: id.into(), from: of(before), generation: of(&shown), change });
            *before = shown;
        }
    }

    /// Terminal `id` shown to `g` from now on, its screen first; nothing while it does not run.
    fn look(&self, g: &Arc<Guest>, id: &str, t: &Arc<Mutex<Terminal>>) {
        let Some(m) = self.desk.terminals() else { return };
        let _one = g.looking.lock().unwrap();
        // It left, or stopped looking, in between.
        if !g.watched.lock().unwrap().get(id).is_some_and(|w| Arc::ptr_eq(w, t)) { return; }
        let old = { let mut t = t.lock().unwrap(); (t.lost, t.ended) = (false, None); t.text.clear(); t.key.take() };
        if let Some(key) = old { m.unwatch(id, key); }
        if !self.sees(g, id) { t.lock().unwrap().screen = None; return; }
        let (kept, out) = (t.clone(), g.out.clone());
        // Called under the terminal's lock: it only puts by what is to be sent.
        let key = m.watch(id, Box::new(move |seen| {
            let mut t = kept.lock().unwrap();
            match seen {
                Seen::Output(text) => {
                    if t.lost { return; }
                    t.text.push_str(&text);
                    if t.text.len() + out.waiting() > BEHIND { t.lost = true; t.text.clear(); t.screen = None; }
                }
                Seen::Ended(code) => t.ended = Some(code),
                screen => { t.text.clear(); t.screen = Some(screen); }
            }
        }));
        t.lock().unwrap().key = key;
    }

    /// What the terminals of `g` have to say since the last time.
    fn flush(&self, g: &Arc<Guest>) {
        let watched: Vec<(String, Arc<Mutex<Terminal>>)> = g.watched.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (id, t) in watched {
            let (screen, text, ended, again) = {
                let mut t = t.lock().unwrap();
                let ended = t.ended.take();
                if ended.is_some() { t.key = None; }
                (t.screen.take(), std::mem::take(&mut t.text), ended, t.lost && g.out.waiting() < BEHIND / 4)
            };
            if let Some(Seen::Screen { cols, rows, data }) = screen { g.out.send(&ToGuest::Screen { terminal: id.clone(), cols, rows, data }); }
            if !text.is_empty() { g.out.send(&ToGuest::Output { terminal: id.clone(), data: text }); }
            if let Some(code) = ended { g.out.send(&ToGuest::Ended { terminal: id.clone(), code }); }
            if again && ended.is_none() { self.look(g, &id, &t); }
        }
    }

    /// Ten refusals in ten minutes from one place: it is not listened to until some are old enough.
    fn guessing(&self, from: &str) -> bool {
        let mut f = self.failed.lock().unwrap();
        f.retain(|(_, at)| at.elapsed() < Duration::from_secs(600));
        f.iter().filter(|(who, _)| who == from).count() >= 10
    }

    /// A connection whose request for `/coop` was read and answered (`link::upgrade`), on a thread of its own until it
    /// ends. `from`: where it comes from, as the refusals count it.
    pub fn serve(self: &Arc<Self>, stream: TcpStream, early: Vec<u8>, from: &str) -> Ending {
        if self.guessing(from) {
            let _ = stream.shutdown(std::net::Shutdown::Both);
            return Ending::Refused;
        }
        // Strangers are few at a time, and each has the time it takes to say who it is.
        let full = {
            let mut k = self.knocking.lock().unwrap();
            let full = k.len() >= 32 || k.iter().filter(|who| *who == from).count() >= 4;
            if !full { k.push(from.into()); }
            full
        };
        if full {
            let _ = stream.shutdown(std::net::Shutdown::Both);
            return Ending::Gone;
        }
        // Who is only near is let in to be paired, while the person here has the box open, and never through the tunnel.
        let near = self.near.is_open() && self.desk.beside(from);
        let entered = welcome(stream, early, |id| if id == near::ID { near.then_some(near::OPEN) } else { self.book.lock().unwrap().secret_of(id, now_ms()) });
        { let mut k = self.knocking.lock().unwrap(); if let Some(i) = k.iter().position(|who| who == from) { k.swap_remove(i); } }
        let (ws, sealed, id) = match entered {
            Ok(it) => it,
            Err(e) => {
                if e == Ending::Refused { self.failed.lock().unwrap().push((from.into(), Instant::now())); }
                return e;
            }
        };
        if id == near::ID {
            if self.near.begin("", true) { self.meet(ws, sealed, false); }
            return Ending::Closed;
        }
        let out = Outbox::default();
        let guest: Mutex<Option<(Arc<Guest>, Sender<ToHost>)>> = Mutex::new(None);
        let mut flushed = Instant::now();
        let ending = run(ws, sealed, &out, |bytes| {
            let Some(message) = unpack::<ToHost>(&bytes) else { return };
            let mut guest = guest.lock().unwrap();
            match (&*guest, message) {
                (None, ToHost::Hello { protocol, name, computer, .. }) => *guest = self.enter(&id, protocol, &name, &computer, &out),
                (None, _) => out.close(), // nothing before its name
                (Some((g, _)), ToHost::Type { terminal, data }) => self.typed(g, &terminal, data),
                (Some(_), ToHost::Ping) => out.send(&ToGuest::Pong),
                (Some((g, _)), ToHost::Pointer { workspace, at }) => self.pointed(g, workspace, at),
                (Some((_, asks)), ask) => drop(asks.send(ask)),
            }
        }, || if flushed.elapsed() >= GROUPED {
            flushed = Instant::now();
            if let Some((g, _)) = &*guest.lock().unwrap() { self.flush(g); }
        });
        if let Some((g, _)) = guest.into_inner().unwrap() { self.leave(&g); }
        ending
    }

    fn enter(self: &Arc<Self>, id: &str, protocol: u32, name: &str, computer: &str, out: &Outbox) -> Option<(Arc<Guest>, Sender<ToHost>)> {
        if protocol != PROTOCOL {
            out.send(&ToGuest::Outdated { older: if protocol < PROTOCOL { "guest" } else { "host" }.into() });
            out.close();
            return None;
        }
        let Some((member, secret)) = self.edit(|b| b.enter(id, name, computer, now_ms())) else {
            out.send(&ToGuest::Removed);
            out.close();
            return None;
        };
        let invited = secret.is_some();
        let g = Arc::new(Guest { member: member.clone(), out: out.clone(), open: Mutex::default(), cells: Mutex::default(), watched: Mutex::default(), looking: Mutex::default(), pictures: AtomicUsize::new(0), linked: Mutex::default(), listed: Mutex::default(), pointer: Mutex::default() });
        out.send(&ToGuest::Welcome { protocol: PROTOCOL, app: self.desk.version(), host: self.desk.name(), name: name.into(), member, secret: secret.map(|s| B64.encode(s)), addresses: self.desk.addresses() });
        self.list_to(&g);
        self.guests.lock().unwrap().push(g.clone());
        self.desk.log(name, "entrou");
        if invited { let old = self.book.lock().unwrap().before(&g.member); for m in old { self.remove(&m); } }
        let (asks, asked) = channel();
        let (host, guest) = (self.me.clone(), g.clone());
        // Pictures one after the other, on a thread of their own: a page may take seconds, and the rest does not wait.
        let (pictures, wanted) = channel::<(String, String)>();
        let (me, g2) = (self.me.clone(), g.clone());
        std::thread::Builder::new().name("coop-picture".into()).spawn(move || for (workspace, name) in wanted {
            let Some(host) = me.upgrade() else { return };
            let (card, index) = name.split_once('/').map_or((name.as_str(), 0), |(c, i)| (c, i.parse().unwrap_or(0)));
            let data = host.card_of(&g2, &workspace, card, policy::picture).and_then(|w| host.desk.picture(&w, card, index)).filter(|p| p.len() < 12 << 20);
            g2.out.send(&ToGuest::Picture { workspace, name: name.clone(), data: data.map(|d| B64.encode(d)) });
            g2.pictures.fetch_sub(1, SeqCst);
        }).ok()?;
        std::thread::Builder::new().name("coop-guest".into()).spawn(move || for ask in asked {
            let Some(host) = host.upgrade() else { return };
            match ask {
                // One that finds too many waiting is not answered: the guest asks again later.
                ToHost::Picture { workspace, name } => if guest.pictures.load(SeqCst) < 64 { guest.pictures.fetch_add(1, SeqCst); let _ = pictures.send((workspace, name)); },
                ask => host.asked(&guest, ask),
            }
        }).ok()?;
        self.desk.changed();
        Some((g, asks))
    }

    fn leave(&self, g: &Arc<Guest>) {
        self.guests.lock().unwrap().retain(|x| !Arc::ptr_eq(x, g));
        let one = g.looking.lock().unwrap();
        if let Some(m) = self.desk.terminals() {
            // No lock of a terminal is held while the manager's is asked for: its output comes the other way round.
            let watched: Vec<_> = g.watched.lock().unwrap().drain().collect();
            for (id, t) in watched {
                let key = t.lock().unwrap().key.take();
                if let Some(key) = key { m.unwatch(&id, key); }
            }
        }
        drop(one);
        let pointed = g.pointer.lock().unwrap().take();
        if let Some((workspace, _)) = pointed { self.point_from(&g.member, "", &workspace, None); }
        self.desk.changed();
    }

    /// Whether `g` may run `method` on `document`.
    fn may(&self, g: &Guest, method: &str, args: &[Value], document: &Value) -> Result<(), String> {
        let caps = self.caps(&g.member, document["id"].as_str().unwrap_or("")).ok_or("not-allowed")?;
        policy::check(method, args, document, caps).map_err(str::to_owned)
    }

    fn typed(&self, g: &Guest, terminal: &str, data: String) {
        let allowed = self.place(terminal).is_some_and(|w| self.may(g, "terminal.write", &[json!(terminal), json!(data)], &w).is_ok());
        if let Some(m) = self.desk.terminals().filter(|_| allowed) { let _ = m.write(terminal, &data); }
    }

    fn pointed(&self, g: &Guest, workspace: String, at: Option<(f32, f32)>) {
        let at = at.filter(|(x, y)| x.is_finite() && y.is_finite());
        if !g.open.lock().unwrap().contains_key(&workspace) { return; }
        let name = self.book.lock().unwrap().members.get(&g.member).map(|m| m.name.clone()).unwrap_or_default();
        *g.pointer.lock().unwrap() = at.map(|p| (workspace.clone(), p));
        self.point_from(&g.member, &name, &workspace, at);
        self.desk.changed();
    }

    fn asked(&self, g: &Arc<Guest>, ask: ToHost) {
        match ask {
            ToHost::Open { workspace } => {
                let Some((w, caps)) = self.desk.workspace(&workspace).zip(self.caps(&g.member, &workspace)) else { return self.list_to(g) };
                let shown = with_more(policy::shown(&w, caps), &self.texts(&w), &self.desk.roles());
                self.seen.lock().unwrap().insert(workspace.clone(), Arc::new(w));
                let mut open = g.open.lock().unwrap();
                g.out.send(&ToGuest::Document { workspace: workspace.clone(), generation: shown["generation"].as_str().unwrap_or_default().into(), document: shown.clone() });
                open.insert(workspace, shown);
                drop(open);
                self.desk.changed();
            }
            ToHost::Close { workspace } => { g.open.lock().unwrap().remove(&workspace); self.desk.changed(); }
            ToHost::Call { id, method, args, .. } => {
                let answer = self.called(g, &method, args);
                let (ok, error) = match answer { Ok(v) => (Some(v), None), Err(e) => (None, Some(e)) };
                g.out.send(&ToGuest::Answer { id, ok, error });
            }
            ToHost::Act { workspace, card, what } => {
                let Some(w) = self.card_of(g, &workspace, &card, |kind| policy::act(kind, &what)) else { return };
                let name = self.book.lock().unwrap().members.get(&g.member).map(|m| m.name.clone()).unwrap_or_default();
                // Presses and keys are not written down one by one, and what is typed never is.
                if let Some(k) = what.as_object().and_then(|o| o.keys().next()).filter(|k| !matches!(k.as_str(), "mouse" | "key" | "text" | "size")) { self.desk.log(&name, &format!("{k} {card}")); }
                self.desk.act(&w, &card, &what);
            }
            ToHost::Ask { id, workspace, card, what } => {
                let w = if card.is_empty() { self.caps(&g.member, &workspace).filter(|c| policy::allows(*c, policy::ask("", &what)))
                        .filter(|_| !policy::of_the_computer(&what) || self.book.lock().unwrap().members.get(&g.member).is_some_and(|m| m.scope == Scope::Computer))
                        .and_then(|_| self.desk.workspace(&workspace)) }
                    else { self.card_of(g, &workspace, &card, |kind| policy::ask(kind, &what)) };
                let answer = w.ok_or_else(|| "not-allowed".to_owned()).and_then(|w| {
                    let name = self.book.lock().unwrap().members.get(&g.member).map(|m| m.name.clone()).unwrap_or_default();
                    if let Some(k) = what.as_object().and_then(|o| o.keys().next()).filter(|k| *k != "targets" && !what["lead"]["see"].is_boolean()) { self.desk.log(&name, &format!("{k} {card}")); }
                    Ok(w)
                });
                let (desk, out, apart) = (self.desk.clone(), g.out.clone(), what["lead"].is_object());
                let work = move || {
                    let (ok, error) = match answer.and_then(|w| desk.ask(&w, &card, &what)) { Ok(v) => (Some(v), None), Err(e) => (None, Some(e)) };
                    out.send(&ToGuest::Answer { id, ok, error });
                };
                // Own (BUGS #674): the Lead's may wait for a terminal to start; what else this guest does goes on meanwhile.
                if apart { std::thread::spawn(work); } else { work(); }
            }
            ToHost::Watch { terminal } => {
                if !self.place(&terminal).is_some_and(|w| self.caps(&g.member, w["id"].as_str().unwrap_or("")).is_some()) { return; }
                let t: Arc<Mutex<Terminal>> = g.watched.lock().unwrap().entry(terminal.clone()).or_default().clone();
                self.look(g, &terminal, &t);
            }
            ToHost::Unwatch { terminal } => {
                let _one = g.looking.lock().unwrap();
                let t = g.watched.lock().unwrap().remove(&terminal);
                if let Some((key, m)) = t.and_then(|t| t.lock().unwrap().key.take()).zip(self.desk.terminals()) { m.unwatch(&terminal, key); }
            }
            _ => {}
        }
    }

    /// The workspace of card `card` as it is now, when `g` may do to it what `need` says of its kind.
    fn card_of(&self, g: &Guest, workspace: &str, card: &str, need: impl Fn(&str) -> Option<policy::Need>) -> Option<Value> {
        let caps = self.caps(&g.member, workspace)?;
        let w = self.desk.workspace(workspace)?;
        let node = w["nodes"].as_array()?.iter().find(|n| (n["id"] == card || n["content"]["terminal"]["id"] == card) && n["isRedacted"] != true)?;
        policy::allows(caps, need(node["content"]["kind"].as_str()?)).then_some(w)
    }

    /// A method asked by a guest: checked against the workspace as it is now and run as the window runs it. What a guest
    /// changes is made over the latest document: the last one to change a card wins.
    fn called(&self, g: &Arc<Guest>, method: &str, mut args: Vec<Value>) -> Result<Value, String> {
        let first = args.first().and_then(Value::as_str).unwrap_or_default().to_owned();
        let id = match policy::place(method) {
            Some(policy::Place::Workspace) => first,
            Some(policy::Place::Terminal) => self.place(&first).and_then(|w| w["id"].as_str().map(str::to_owned)).ok_or("not-allowed")?,
            None => return Err("not-allowed".into()),
        };
        // Its note gets a file of its own: one named by the guest could be the file of a note it may not see.
        if method == "node.create" && !self.caps(&g.member, &id).is_some_and(|c| c.total) && let Some(note) = args.get_mut(1).and_then(|n| n["content"]["stickyNote"].as_object_mut()) {
            note.insert("fileName".into(), json!(format!("{}.md", crate::random::<16>().iter().map(|b| format!("{b:02x}")).collect::<String>())));
        }
        let mut result = Err("stale".to_owned());
        // The host's own window may change it in between: asked again over what it left, so nobody's card is lost.
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            let mut w = self.desk.workspace(&id).ok_or("not-allowed")?;
            if method == "note.write" { w["noteTexts"] = self.texts(&w).into(); }
            self.may(g, method, &args, &w)?;
            result = self.desk.call(method, args.clone(), w["generation"].as_str().map(str::to_owned));
            if !result.as_ref().is_err_and(|e| e.contains("stale")) { break; }
        }
        let name = self.book.lock().unwrap().members.get(&g.member).map(|m| m.name.clone()).unwrap_or_default();
        if !matches!(method, "note.read" | "file.list" | "file.read" | "file.search" | "chat.read" | "terminal.sessionState" | "terminal.processList") {
            self.desk.log(&name, &format!("{method} {}{}", args.get(1).and_then(Value::as_str).unwrap_or(""), if result.is_err() { " (recusado)" } else { "" }));
        }
        // It hears of its own change before the answer, so nothing flickers back in between.
        self.refresh(&id, Some(g));
        self.told(&id);
        if method == "agent.assignRole" { return result.map(|_| Value::Null); } // it answers with the terminal as it is stored
        // The whole workspace a change answers with stays here: what it may see of it was just sent.
        result.map(|v| if v.get("nodes").is_some() { json!({ "generation": v["generation"] }) } else { v })
    }
}

/// What is not in the document itself: the words of its notes and the roles of its terminals.
fn with_more(mut shown: Value, texts: &[Value], roles: &[Value]) -> Value {
    shown["roles"] = policy::roles(&shown, roles).into();
    shown["noteTexts"] = texts.into();
    shown
}
