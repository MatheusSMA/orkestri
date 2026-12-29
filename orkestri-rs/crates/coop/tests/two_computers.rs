//! A host and its guests over real sockets, with a stand-in desktop on each side: the document, the permissions, the
//! terminals and what happens when the connection goes.
use ork_coop::guest::{Guest, Known, Seat, Status};
use ork_coop::host::{Desk, Host};
use ork_coop::link::upgrade;
use ork_coop::members::{Book, Door, Scope};
use ork_coop::policy::Caps;
use ork_pty::{Manager, ManagerOptions, Pty, Sink, StartSpec};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const W: &str = "11111111-aaaa-4aaa-8aaa-111111111111";
const OTHER: &str = "22222222-aaaa-4aaa-8aaa-222222222222";
const NOTE: &str = "33333333-aaaa-4aaa-8aaa-333333333333";
const CELL: &str = "66666666-aaaa-4aaa-8aaa-666666666666";
const FILE: &str = "77777777-aaaa-4aaa-8aaa-777777777777";
const PAGE: &str = "88888888-aaaa-4aaa-8aaa-888888888888";
const TERM: &str = "44444444-aaaa-4aaa-8aaa-444444444444";

// ---- the host's computer ----

struct Program { typed: Mutex<String>, sink: Mutex<Option<Sink>> }
impl Pty for Program {
    fn write(&self, data: &str) { self.typed.lock().unwrap().push_str(data); self.say(data); }
    fn resize(&self, _: u16, _: u16) {}
    fn kill(&self) {}
}
impl Program { fn say(&self, data: &str) { if let Some(s) = &*self.sink.lock().unwrap() { s.data(data); } } }

struct Pc { docs: Mutex<Vec<Value>>, n: Mutex<u64>, calls: Mutex<Vec<String>>, terminals: Manager, program: Arc<Mutex<Vec<Arc<Program>>>>, host: Mutex<Weak<Host>>, kept: Mutex<Option<Book>>, slow: Mutex<Duration>, port: Mutex<u16>, roles: Mutex<Vec<Value>> }
impl Desk for Pc {
    fn workspaces(&self) -> Vec<Value> { self.docs.lock().unwrap().clone() }
    fn call(&self, method: &str, args: Vec<Value>, generation: Option<String>) -> Result<Value, String> {
        if method == "note.read" { return Ok(json!(format!("texto de {}", self.docs.lock().unwrap()[0]["texts"].as_u64().unwrap_or(0)))); }
        std::thread::sleep(*self.slow.lock().unwrap());
        self.calls.lock().unwrap().push(method.into());
        let mut docs = self.docs.lock().unwrap();
        let doc = docs.iter_mut().find(|d| d["id"] == args[0]).ok_or("unknown-workspace")?;
        if doc["generation"].as_str().map(str::to_owned) != generation { return Err("Orkestri store: stale".into()); }
        match method {
            "node.setFrame" | "node.patch" => {
                let i = doc["nodes"].as_array().unwrap().iter().position(|n| n["id"] == args[1]).ok_or("unknown-node")?;
                if method == "node.setFrame" { doc["nodes"][i]["frame"] = args[2].clone(); }
                else { let (k, p) = (args[2]["content"]["kind"].as_str().unwrap().to_owned(), args[2]["content"]["patch"].clone()); doc["nodes"][i]["content"][k].as_object_mut().unwrap().extend(p.as_object().unwrap().clone()); }
            }
            "node.create" => doc["nodes"].as_array_mut().unwrap().push(args[1].clone()),
            "node.deleteMany" => doc["nodes"].as_array_mut().unwrap().retain(|n| !args[1].as_array().unwrap().contains(&n["id"])),
            "workspace.setUnloaded" => doc["isUnloaded"] = args[1].clone(),
            "note.write" => doc["texts"] = json!(args[2].as_str().unwrap().len()),
            "floor.create" => return Err("disk full".into()),
            _ => {}
        }
        let mut n = self.n.lock().unwrap();
        *n += 1;
        doc["generation"] = json!(format!("g@{n}"));
        Ok(doc.clone())
    }
    fn roles(&self) -> Vec<Value> { self.roles.lock().unwrap().clone() }
    fn ask(&self, _: &Value, card: &str, what: &Value) -> Result<Value, String> {
        if what["roles"] == true { return Ok(json!(Desk::roles(self))); }
        if what["role"].is_object() {
            let (list, answer) = ork_coop::roles::take(&Desk::roles(self), &what["role"])?;
            if let Some(list) = list { *self.roles.lock().unwrap() = list; }
            return Ok(answer);
        }
        Err(format!("not-here {card}"))
    }
    fn terminals(&self) -> Option<Manager> { Some(self.terminals.clone()) }
    fn name(&self) -> String { "PC da sala".into() }
    fn version(&self) -> String { "0.0.0".into() }
    fn addresses(&self) -> Vec<String> { vec![] }
    fn picture(&self, _: &Value, card: &str, index: usize) -> Option<Vec<u8>> { Some(format!("{card}#{index}").into_bytes()) }
    fn act(&self, _: &Value, card: &str, what: &Value) { self.calls.lock().unwrap().push(format!("{card} {what}")); }
    fn cells(&self, _: &Value) -> Value { let n = *self.n.lock().unwrap(); if n == 0 { json!({}) } else { json!({ CELL: { "running": true, "n": n } }) } }
    fn computer(&self) -> String { format!("{:04x}", *self.port.lock().unwrap()) }
    fn link(&self) -> String {
        let (id, secret) = self.host.lock().unwrap().upgrade().unwrap().invite(Scope::Computer);
        Door { id, secret, host: Desk::name(self), addresses: vec![format!("127.0.0.1:{}", self.port.lock().unwrap())], beacon: "b".into() }.link()
    }
    fn linked(&self) -> Vec<String> { vec!["VivoBook".into()] }
    fn keep(&self, book: &Book) { *self.kept.lock().unwrap() = Some(book.clone()); }
}
impl Pc {
    /// A change by the host's own window.
    fn does(&self, method: &str, args: Value) {
        let g = self.workspace(args[0].as_str().unwrap()).unwrap()["generation"].as_str().map(str::to_owned);
        let id = args[0].as_str().unwrap().to_owned();
        if let Err(e) = self.call(method, args.as_array().unwrap().clone(), g) { if !e.contains("stale") && !e.contains("unknown") { panic!("{e}"); } }
        self.host.lock().unwrap().upgrade().unwrap().told(&id);
    }
    fn run(&self, id: &str) -> Arc<Program> {
        self.terminals.start(id, StartSpec { command: "x".into(), cwd: std::env::temp_dir().to_string_lossy().into(), cols: 40, rows: 8, ..StartSpec::default() }).unwrap();
        self.host.lock().unwrap().upgrade().unwrap().started(id);
        self.program.lock().unwrap().last().unwrap().clone()
    }
}

/// The network between them: `cut` drops the connections and, while set, takes no new one; `bytes` counts what went by.
struct Road { port: u16, live: Arc<Mutex<Vec<TcpStream>>>, cut: Arc<Mutex<bool>> }
impl Road {
    fn cut(&self, on: bool) {
        *self.cut.lock().unwrap() = on;
        if on { for s in self.live.lock().unwrap().drain(..) { let _ = s.shutdown(Shutdown::Both); } }
    }
}

fn pc() -> (Arc<Pc>, Arc<Host>, Road) {
    let program: Arc<Mutex<Vec<Arc<Program>>>> = Arc::default();
    let made = program.clone();
    let terminals = Manager::new(ManagerOptions { spawn: Some(Box::new(move |_, sink| {
        let p = Arc::new(Program { typed: Mutex::default(), sink: Mutex::new(Some(sink)) });
        made.lock().unwrap().push(p.clone());
        Ok((7, p as Arc<dyn Pty>))
    })), ..ManagerOptions::default() });
    let card = |id: &str, kind: &str, f: Value| json!({ "id": id, "frame": { "x": 0, "y": 0, "width": 100, "height": 100 }, "zIndex": 1, "content": { "kind": kind, kind: f } });
    let docs = vec![
        json!({ "id": W, "name": "Formify", "icon": "x", "color": "red", "generation": "g@0", "canvasOrigin": { "x": 5, "y": 5 }, "canvasZoom": 1.0, "wslConfig": "SEGREDO", "nodes": [
            card(NOTE, "stickyNote", json!({ "id": NOTE, "color": "yellow", "fileName": "n.md" })), card(TERM, "terminal", json!({ "id": TERM, "name": "Dev", "command": "claude --key SEGREDO", "environment": { "K": "SEGREDO" } }))] }),
        json!({ "id": OTHER, "name": "Pessoal", "generation": "g@0", "nodes": [card("55555555-aaaa-4aaa-8aaa-555555555555", "stickyNote", json!({ "id": "55555555-aaaa-4aaa-8aaa-555555555555" }))] })];
    let pc = Arc::new(Pc { docs: Mutex::new(docs), n: Mutex::new(0), calls: Mutex::default(), terminals, program, host: Mutex::new(Weak::new()), kept: Mutex::default(), slow: Mutex::default(), port: Mutex::default(), roles: Mutex::default() });
    let host = Host::new(pc.clone(), Book::default());
    *pc.host.lock().unwrap() = Arc::downgrade(&host);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let road = Road { port: listener.local_addr().unwrap().port(), live: Arc::default(), cut: Arc::default() };
    *pc.port.lock().unwrap() = road.port;
    let (live, cut, h) = (road.live.clone(), road.cut.clone(), host.clone());
    std::thread::spawn(move || for s in listener.incoming().flatten() {
        if *cut.lock().unwrap() { continue; }
        live.lock().unwrap().push(s.try_clone().unwrap());
        let h = h.clone();
        std::thread::spawn(move || {
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut key = String::new();
            for line in r.by_ref().lines().map_while(Result::ok) {
                if line.is_empty() { break; }
                if let Some(k) = line.to_lowercase().strip_prefix("sec-websocket-key:") { key = line[line.len() - k.len()..].trim().to_owned(); }
            }
            let early = r.buffer().to_vec();
            let mut s = s;
            s.write_all(upgrade(&key).as_bytes()).unwrap();
            h.serve(s, early, "127.0.0.1");
        });
    });
    (pc, host, road)
}

// ---- the other computer ----

struct Laptop { terminals: Manager, notices: Mutex<Vec<String>>, notes: Mutex<Vec<String>>, changes: Mutex<usize>, kept: Mutex<Option<Known>> }
impl Seat for Laptop {
    fn changed(&self, _: Option<(&str, &str)>) { *self.changes.lock().unwrap() += 1; }
    fn notice(&self, code: &str, detail: &str) { self.notices.lock().unwrap().push(format!("{code} {detail}")); }
    fn note(&self, _: &str, file: &str) { self.notes.lock().unwrap().push(file.into()); }
    fn terminals(&self) -> Option<Manager> { Some(self.terminals.clone()) }
    fn keep(&self, host: &Known) { *self.kept.lock().unwrap() = Some(host.clone()); }
    fn name(&self) -> String { "Notebook".into() }
    fn version(&self) -> String { "0.0.0".into() }
    fn computer(&self) -> String { "aa".into() }
}
fn laptop() -> Arc<Laptop> { Arc::new(Laptop { terminals: Manager::new(ManagerOptions::default()), notices: Mutex::default(), notes: Mutex::default(), changes: Mutex::default(), kept: Mutex::default() }) }
fn door(host: &Host, road: &Road, scope: Scope) -> Door {
    let (id, secret) = host.invite(scope);
    Door { id, secret, host: "PC da sala".into(), addresses: vec![format!("127.0.0.1:{}", road.port)], beacon: String::new() }
}
fn only(caps: Caps) -> Scope { Scope::Workspaces([(W.to_owned(), caps)].into()) }

#[track_caller]
fn until(what: &str, f: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(12);
    while !f() { assert!(Instant::now() < end, "never: {what}"); std::thread::sleep(Duration::from_millis(5)); }
}
fn online(seat: &Arc<Laptop>, host: &Host, road: &Road, scope: Scope) -> Arc<Guest> {
    let g = Guest::start(seat.clone(), Known::new(&door(host, road, scope)));
    until("online", || g.status() == Status::Online && !g.workspaces().is_empty());
    g
}
/// The workspace as the guest's window has it, once its document came.
fn opened(g: &Arc<Guest>, name: &str) -> Value {
    let id = g.workspaces().into_iter().find(|w| w["name"] == name).unwrap()["id"].clone();
    g.call("workspace.switch", vec![id.clone()], false).unwrap();
    until("the document", || seen(g, &id)["coop"]["opened"] == true);
    seen(g, &id)
}
fn seen(g: &Guest, id: &Value) -> Value { g.workspaces().into_iter().find(|w| w["id"] == *id).unwrap_or_default() }
fn card<'a>(w: &'a Value, kind: &str) -> &'a Value { w["nodes"].as_array().unwrap().iter().find(|n| n["content"]["kind"] == kind).unwrap() }

/// BUGS #673: a responsibility goes to the owner's other computer and stays there, and theirs come here; whoever has
/// only some workspaces gets none of it.
#[test]
fn a_responsibility_is_sent_and_brought_between_the_owners_computers() {
    let (pc, host, road) = pc();
    let seat = laptop();
    let g = online(&seat, &host, &road, Scope::Computer);
    let role = json!({ "id": "99999999-aaaa-4aaa-8aaa-999999999999", "name": "Review", "prompt": "revise", "mods": [{ "name": "A", "panel": { "title": "A" } }] });
    let answer = g.ask_it(json!({ "role": { "it": role } })).unwrap();
    assert_eq!((&answer["state"], g.outward(answer.clone())["id"].as_str()), (&json!("added"), role["id"].as_str()));
    assert_eq!(*pc.roles.lock().unwrap(), [role.clone()]);
    assert_eq!(g.outward(g.ask_it(json!({ "roles": true })).unwrap()), json!([role]));
    // Refused quietly: who asked says it.
    assert!(g.ask_it(json!({ "role": 3 })).is_err() && seat.notices.lock().unwrap().is_empty());
    let other = laptop();
    let some = online(&other, &host, &road, only(Caps { total: false, ..Caps::TOTAL }));
    assert!(!some.is_whole() && some.ask_it(json!({ "roles": true })).is_err());
    let id = some.workspaces()[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(some.ask(&id, "", json!({ "roles": true })), Err("not-allowed".into()), "the host asks too");
    // Full control of one workspace is not the owner's own computer: nothing of the rest of it.
    let one = laptop();
    let guest = online(&one, &host, &road, only(Caps::TOTAL));
    for what in [json!({ "roles": true }), json!({ "role": { "it": role } }), json!({ "lead": { "see": true } })] {
        assert_eq!(guest.ask_it(what), Err("not-allowed".into()));
    }
}

/// BUGS #647: two that see each other on the network pair with no link carried by hand, and only when both people agree.
#[test]
fn two_near_pair_when_both_agree() {
    use ork_coop::near::End;
    let ((a, ha, _ra), (b, hb, rb)) = (pc(), pc());
    let at = format!("127.0.0.1:{}", rb.port);
    assert!(ork_coop::link::enter(&at, ork_coop::near::ID, &ork_coop::near::OPEN).is_err(), "nobody is asked while the box is closed");
    let meet = || {
        (ha.near.open(true), hb.near.open(true));
        assert!(ha.pair(&at, "PC da sala") && !ha.pair(&at, "x"), "one at a time");
        let code = |h: &Host| h.near.pairing().map(|p| p.code).unwrap_or_default();
        until("the digits", || !code(&ha).is_empty() && !code(&hb).is_empty());
        assert_eq!((code(&ha), hb.near.pairing().unwrap().asked, hb.near.pairing().unwrap().computer), (code(&hb), true, Desk::computer(&*a)));
    };
    let end = |h: &Host| h.near.pairing().and_then(|p| p.end);
    // One says yes and the other no: nothing was given.
    meet();
    ha.near.answer(true, true);
    until("the yes", || hb.near.pairing().unwrap().theirs);
    hb.near.answer(false, true);
    until("refused", || end(&ha) == Some(End::Refused) && end(&hb) == Some(End::Refused));
    assert!(a.kept.lock().unwrap().is_none() && b.kept.lock().unwrap().is_none(), "no invite was made");
    // The box closed on one side is a no.
    meet();
    hb.near.open(false);
    until("closed", || end(&ha) == Some(End::Refused));
    // Both: only the side that gives its workspaces hands a link over, and it opens them.
    until("over", || end(&hb).is_some());
    meet();
    (ha.near.answer(true, false), hb.near.answer(true, true));
    until("paired", || end(&ha).is_some() && end(&hb).is_some());
    assert_eq!(end(&hb), Some(End::Paired(None)));
    let Some(End::Paired(Some(link))) = end(&ha) else { panic!("{:?}", end(&ha)) };
    let g = Guest::start(laptop(), Known::new(&Door::read(&link).unwrap()));
    until("online", || g.status() == Status::Online && g.workspaces().len() == 2);
    until("what it is connected to", || g.linked() == ["VivoBook"]);
    // Paired again, it is there once.
    let first = hb.present()[0].member.clone();
    let again = Guest::start(laptop(), Known::new(&Door::read(&Desk::link(&*b)).unwrap()));
    until("once", || { let p = hb.present(); p.len() == 1 && p[0].member != first });
    for g in [g, again] { g.stop(); }
}

/// BUGS #645: a link that opens nothing says why, once.
#[test]
fn a_link_that_opens_nothing_is_told() {
    let (_pc, host, road) = pc();
    let link = door(&host, &road, only(Caps::SEE));
    let first = Guest::start(laptop(), Known::new(&link));
    until("online", || first.status() == Status::Online);
    let seat = laptop();
    let second = Guest::start(seat.clone(), Known::new(&link));
    until("told it was used", || seat.notices.lock().unwrap().iter().any(|n| *n == format!("used {}", second.known().key)));
    assert_eq!(second.status(), Status::Removed);

    let away = Door { addresses: vec!["127.0.0.1:1".into()], ..door(&host, &road, only(Caps::SEE)) };
    let seat = laptop();
    let third = Guest::start(seat.clone(), Known::new(&away));
    until("told it did not answer", || seat.notices.lock().unwrap().iter().any(|n| n == "unreached PC da sala"));
    for g in [first, second, third] { g.stop(); }
}

#[test]
fn the_owners_other_computer_sees_changes_and_types() {
    let (pc, host, road) = pc();
    let program = pc.run(TERM);
    program.say("\x1b[32mpronto\x1b[0m> ");
    let seat = laptop();
    let g = online(&seat, &host, &road, Scope::Computer);
    assert_eq!(g.workspaces().iter().map(|w| w["name"].clone()).collect::<Vec<_>>(), ["Formify", "Pessoal"]);
    let w = opened(&g, "Formify");
    assert!(!w.to_string().contains("environment") && !w.to_string().contains("wslConfig"));
    assert!(w["id"].as_str().unwrap().starts_with("coop-") && card(&w, "stickyNote")["id"] != NOTE, "ids of its own");
    assert_eq!(g.call("note.read", vec![w["id"].clone(), card(&w, "stickyNote")["id"].clone()], false).unwrap(), "texto de 0");

    // The host moves a card: it is here.
    pc.does("node.setFrame", json!([W, NOTE, { "x": 77 }]));
    until("the host's change", || card(&seen(&g, &w["id"]), "stickyNote")["frame"]["x"] == 77);
    // This computer makes and moves one: here at once, there soon, and it keeps its name here.
    let mine = "99999999-bbbb-4bbb-8bbb-999999999999";
    let made = g.call("node.create", vec![w["id"].clone(), json!({ "id": mine, "frame": { "x": 1 }, "content": { "kind": "stickyNote", "stickyNote": { "id": mine, "color": "pink" } } })], false).unwrap();
    assert!(made["nodes"].as_array().unwrap().iter().any(|n| n["id"] == mine));
    let moved = g.call("node.setFrame", vec![w["id"].clone(), json!(mine), json!({ "x": 2 })], false).unwrap();
    assert_eq!(moved["nodes"][2]["frame"]["x"], 2);
    until("the guest's change", || pc.workspaces()[0]["nodes"].as_array().unwrap().iter().any(|n| n["id"] == mine && n["frame"]["x"] == 2));
    until("settled", || seen(&g, &w["id"])["nodes"].as_array().unwrap().iter().any(|n| n["id"] == mine && n["frame"]["x"] == 2));

    // A note's words, written there: here they are new, and the window is told which note.
    pc.does("note.write", json!([W, NOTE, "doze letras."]));
    until("the note", || *seat.notes.lock().unwrap() == ["n.md"]);
    assert_eq!(g.call("note.read", vec![w["id"].clone(), card(&w, "stickyNote")["id"].clone()], false).unwrap(), "texto de 12");

    // Its terminal: the screen as it was, what is typed, what it answers.
    let t = card(&w, "terminal")["content"]["terminal"]["id"].as_str().unwrap().to_owned();
    let text = || seat.terminals.logical_lines(&t, 50).unwrap_or_default().iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
    until("the screen", || text().contains("pronto>"));
    let typed = Instant::now();
    seat.terminals.write(&t, "dir\r\n").unwrap();
    until("the echo", || text().contains("pronto> dir"));
    println!("a key there and back: {:?}", typed.elapsed());
    assert!(typed.elapsed() < Duration::from_millis(400), "{:?}", typed.elapsed());
    assert_eq!(*program.typed.lock().unwrap(), "dir\r\n");
    for i in 0..3000 { program.say(&format!("linha {i}\r\n")); }
    program.say("fim");
    until("all of it", || text().ends_with("linha 2999\nfim"));
    program.sink.lock().unwrap().as_ref().unwrap().exit(Some(0));
    until("it ended", || !seat.terminals.is_running(&t));
    pc.run(TERM).say("de novo");
    until("it runs again", || text().contains("de novo"));
    g.stop();
}

#[test]
fn a_guest_does_what_it_was_given_and_no_more() {
    let (pc, host, road) = pc();
    let program = pc.run(TERM);
    let seat = laptop();
    let g = online(&seat, &host, &road, only(Caps::SEE));
    assert_eq!(g.workspaces().len(), 1, "the other workspace does not exist for it");
    let w = opened(&g, "Formify");
    assert!(!format!("{:?}", g.workspaces()).contains("SEGREDO"));
    let (note, t) = (card(&w, "stickyNote")["id"].clone(), card(&w, "terminal")["content"]["terminal"]["id"].as_str().unwrap().to_owned());
    let mv = |x: i64| g.call("node.setFrame", vec![w["id"].clone(), note.clone(), json!({ "x": x })], false);
    assert!(mv(9).is_err() && seen(&g, &w["id"])["nodes"] == w["nodes"]);
    until("its screen", || seat.terminals.is_running(&t));
    seat.terminals.write(&t, "rm -rf /\r").unwrap();
    // A program of its own that does not ask itself first: the host refuses all the same.
    let member = host.present()[0].member.clone();
    let rogue = laptop();
    let known = seat.kept.lock().unwrap().clone().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!((program.typed.lock().unwrap().as_str(), pc.calls.lock().unwrap().len()), ("", 0));

    // Given more while connected, and then less.
    host.permit(&member, W, Some(Caps { canvas: true, terminals: true, ..Caps::SEE }));
    until("allowed", || mv(10).is_ok());
    until("there", || pc.workspaces()[0]["nodes"][0]["frame"]["x"] == 10);
    seat.terminals.write(&t, "ls").unwrap();
    until("typed", || *program.typed.lock().unwrap() == "ls");
    host.permit(&member, W, Some(Caps::SEE));
    until("no more", || mv(11).is_err());
    seat.terminals.write(&t, "nao").unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(*program.typed.lock().unwrap(), "ls");

    // Taken out: the connection goes and the secret it had opens nothing.
    host.remove(&member);
    until("removed", || g.status() == Status::Removed);
    until("gone", || host.present().is_empty());
    let again = Guest::start(rogue, known);
    std::thread::sleep(Duration::from_millis(500));
    assert_ne!(again.status(), Status::Online);
    again.stop();
}

#[test]
fn the_host_refuses_what_a_guest_asks_past_its_own_checks() {
    use ork_coop::protocol::{ToGuest, ToHost, unpack};
    let (pc, host, road) = pc();
    let program = pc.run(TERM);
    let d = door(&host, &road, only(Caps { canvas: true, ..Caps::SEE }));
    let (ws, sealed) = ork_coop::link::enter(&d.addresses[0], &d.id, &d.secret).unwrap();
    let out = ork_coop::link::Outbox::default();
    out.send(&ToHost::Hello { protocol: 1, app: "x".into(), name: "Eva".into(), computer: String::new() });
    out.send(&ToHost::Open { workspace: W.into() });
    out.send(&ToHost::Open { workspace: OTHER.into() });
    out.send(&ToHost::Type { terminal: TERM.into(), data: "calc\r".into() });
    let call = |id, method: &str, args: Value| ToHost::Call { id, method: method.into(), args: args.as_array().unwrap().clone(), generation: None };
    out.send(&call(1, "node.patch", json!([W, TERM, { "content": { "kind": "terminal", "patch": { "command": "calc" } } }])));
    out.send(&call(2, "terminal.write", json!([TERM, "calc\r"])));
    out.send(&call(3, "preferences.get", json!([])));
    out.send(&call(4, "node.setFrame", json!([OTHER, "55555555-aaaa-4aaa-8aaa-555555555555", { "x": 1 }])));
    out.send(&call(5, "node.setFrame", json!([W, NOTE, { "x": 5 }])));
    out.send(&call(6, "node.setFrame", json!([])));
    let (answers, documents) = (Mutex::new(vec![]), Mutex::new(vec![]));
    ork_coop::link::run(ws, sealed, &out, |m| match unpack::<ToGuest>(&m) {
        Some(ToGuest::Answer { id, ok, error }) => { answers.lock().unwrap().push((id, ok, error)); if id == 6 { out.close(); } }
        Some(ToGuest::Document { workspace, .. }) => documents.lock().unwrap().push(workspace),
        _ => {}
    }, || {});
    let answers = answers.into_inner().unwrap();
    assert_eq!(answers.iter().map(|(id, ok, e)| (*id, ok.is_some(), e.clone())).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6].map(|i| (i, i == 5, (i != 5).then(|| "not-allowed".to_owned()))));
    assert!(!answers[4].1.as_ref().unwrap().to_string().contains("SEGREDO"), "a change is not answered with the whole workspace");
    assert_eq!((documents.into_inner().unwrap(), pc.calls.lock().unwrap().clone(), program.typed.lock().unwrap().clone()), (vec![W.to_owned()], vec!["node.setFrame".to_owned()], String::new()));
    // The invite was used: its link opens nothing more, and whoever keeps guessing is not listened to.
    for _ in 0..12 { assert!(ork_coop::link::enter(&d.addresses[0], &d.id, &d.secret).is_err()); }
    let good = door(&host, &road, Scope::Computer);
    assert!(ork_coop::link::enter(&good.addresses[0], &good.id, &good.secret).is_err(), "ten refusals from one place");
}

#[test]
fn the_connection_goes_and_comes_back_and_both_end_the_same() {
    let (pc, host, road) = pc();
    let program = pc.run(TERM);
    let seat = laptop();
    let g = online(&seat, &host, &road, Scope::Computer);
    let w = opened(&g, "Formify");
    let (note, t) = (card(&w, "stickyNote")["id"].clone(), card(&w, "terminal")["content"]["terminal"]["id"].as_str().unwrap().to_owned());
    road.cut(true);
    until("offline", || g.status() == Status::Offline && seen(&g, &w["id"])["coop"]["online"] == false);
    assert!(g.call("node.setFrame", vec![w["id"].clone(), note.clone(), json!({ "x": 1 })], false).is_err(), "nothing changes while away");
    pc.does("node.setFrame", json!([W, NOTE, { "x": 500 }]));
    program.say("enquanto isso");
    road.cut(false);
    until("back", || g.status() == Status::Online && card(&seen(&g, &w["id"]), "stickyNote")["frame"]["x"] == 500);
    until("its screen too", || seat.terminals.logical_lines(&t, 9).is_some_and(|l| l.iter().any(|l| l.text.contains("enquanto isso"))));
    assert!(g.known().id.starts_with('m') && seat.kept.lock().unwrap().as_ref().unwrap().secret == g.known().secret, "what opens it was kept");

    // A change the desktop refuses is undone here and said.
    assert!(g.call("floor.create", vec![w["id"].clone(), json!({})], false).is_ok());
    until("said", || seat.notices.lock().unwrap().iter().any(|n| n.contains("disk full")));

    // Both sides at work at once, with a slow desktop: no call of the window waits, and they end the same.
    *pc.slow.lock().unwrap() = Duration::from_millis(15);
    let mut slowest = Duration::ZERO;
    for i in 0..60 {
        let at = Instant::now();
        let _ = match i % 3 {
            0 => { let id = format!("aaaaaaaa-0000-4000-8000-{i:012}"); g.call("node.create", vec![w["id"].clone(), json!({ "id": id, "frame": { "x": i }, "content": { "kind": "textBlock", "textBlock": { "text": "a" } } })], false) }
            1 => g.call("node.setFrame", vec![w["id"].clone(), json!(format!("aaaaaaaa-0000-4000-8000-{:012}", i - 1)), json!({ "x": i * 100 })], false),
            _ => g.call("node.patch", vec![w["id"].clone(), note.clone(), json!({ "content": { "kind": "stickyNote", "patch": { "color": i } } })], false),
        };
        slowest = slowest.max(at.elapsed());
        if i % 4 == 0 { pc.does("node.setFrame", json!([W, NOTE, { "x": i }])); }
    }
    println!("slowest call of the window: {slowest:?}");
    assert!(slowest < Duration::from_millis(20), "{slowest:?}");
    let plain = |v: &Value| { let mut n = v["nodes"].clone(); for n in n.as_array_mut().unwrap() { n["id"] = json!(n["id"].as_str().unwrap().rsplit_once("coop-").map_or(n["id"].as_str().unwrap().to_owned(), |(_, r)| r[9..].to_owned())); n["content"]["stickyNote"]["id"] = json!(0); n["content"]["terminal"] = json!(0); } n };
    until("the same on both", || plain(&seen(&g, &w["id"])) == plain(&pc.workspaces()[0]) && pc.workspaces()[0]["nodes"].as_array().unwrap().len() == 22);
    g.stop();
}

#[test]
fn cells_run_there_pictures_come_and_a_page_is_only_for_full_control() {
    let (pc, host, road) = pc();
    for (id, kind) in [(CELL, "notebookCell"), (FILE, "file"), (PAGE, "portal")] { pc.does("node.create", json!([W, { "id": id, "frame": {}, "content": { "kind": kind, kind: { "id": id, "name": "x", "sourcePath": "SEGREDO" } } }])); }
    let seat = laptop();
    let g = online(&seat, &host, &road, only(Caps { notebooks: true, ..Caps::SEE }));
    let w = opened(&g, "Formify");
    let id = w["id"].as_str().unwrap();
    let named = |kind: &str| card(&w, kind)["id"].as_str().unwrap().to_owned();
    let (cell, file, page) = (named("notebookCell"), named("file"), named("portal"));
    until("what the cell prints", || g.cell(&cell).is_some_and(|c| c["running"] == true));
    until("the picture", || g.picture(id, &file, None).is_some_and(|p| **p == *format!("{FILE}#0").as_bytes()));
    assert!(g.picture(id, &page, None).is_none());
    g.act(id, &page, json!({ "text": "senha" }));
    g.act(id, &cell, json!({ "run": [cell] }));
    until("it ran", || pc.calls.lock().unwrap().iter().any(|c| *c == format!("{CELL} {}", json!({ "run": [CELL] }))));
    std::thread::sleep(Duration::from_millis(200));
    assert!(g.picture(id, &page, None).is_none() && !pc.calls.lock().unwrap().iter().any(|c| c.contains("senha")));
    let member = host.present()[0].member.clone();
    host.permit(&member, W, Some(Caps::TOTAL));
    until("the page, with full control", || g.picture(id, &page, Some(Duration::from_millis(20))).is_some());
    g.stop();
}

#[test]
fn a_terminal_looked_at_twice_at_once_says_each_thing_once() {
    let (pc, host, road) = pc();
    let program = pc.run(TERM);
    let seat = laptop();
    let g = online(&seat, &host, &road, Scope::Computer);
    let w = opened(&g, "Formify");
    let t = card(&w, "terminal")["content"]["terminal"]["id"].as_str().unwrap().to_owned();
    until("its screen", || seat.terminals.is_running(&t));
    for round in 0..30 {
        std::thread::scope(|s| for _ in 0..4 { s.spawn(|| host.started(TERM)); });
        program.say(&format!("r{round} "));
    }
    program.say("fim");
    let text = || seat.terminals.logical_lines(&t, 20).unwrap_or_default().iter().map(|l| l.text.clone()).collect::<Vec<_>>().join(" ");
    until("the end", || text().contains("fim"));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(text().matches("fim").count(), 1, "{}", text());
    assert_eq!(pc.terminals.logical_lines(TERM, 20).unwrap().iter().map(|l| l.text.clone()).collect::<Vec<_>>().join(" "), text());
    g.stop();
}

#[test]
fn a_terminal_stops_being_seen_when_its_workspace_is_taken_away_or_it_is_blurred() {
    let (pc, host, road) = pc();
    let program = pc.run(TERM);
    let seat = laptop();
    let g = online(&seat, &host, &road, only(Caps::SEE));
    let w = opened(&g, "Formify");
    let t = card(&w, "terminal")["content"]["terminal"]["id"].as_str().unwrap().to_owned();
    let text = || seat.terminals.logical_lines(&t, 20).unwrap_or_default().iter().map(|l| l.text.clone()).collect::<Vec<_>>().join(" ");
    until("its screen", || seat.terminals.is_running(&t));
    program.say("antes ");
    until("what it prints", || text().contains("antes"));
    let blur = |on: bool| {
        { let mut docs = pc.docs.lock().unwrap(); let d = docs.iter_mut().find(|d| d["id"] == W).unwrap(); for n in d["nodes"].as_array_mut().unwrap() { if n["content"]["kind"] == "terminal" { n["isRedacted"] = json!(on); } } }
        host.told(W);
        std::thread::sleep(Duration::from_millis(300));
    };
    blur(true);
    program.say("borrado ");
    std::thread::sleep(Duration::from_millis(200));
    assert!(!text().contains("borrado"), "{}", text());
    blur(false);
    until("its screen again", || text().contains("borrado"));
    let member = host.present()[0].member.clone();
    host.permit(&member, W, None);
    std::thread::sleep(Duration::from_millis(300));
    program.say("depois");
    host.started(TERM);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!text().contains("depois"), "{}", text());
    g.stop();
}

#[test]
fn a_stranger_that_says_nothing_is_not_waited_for() {
    let (_pc, host, _road) = pc();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut strangers = vec![];
    for n in 0..40 {
        let line = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (there, _) = listener.accept().unwrap();
        let host = host.clone();
        strangers.push((line, std::thread::spawn(move || { let at = Instant::now(); host.serve(there, vec![], &format!("{}", n % 20)); at.elapsed() })));
    }
    // A frame of 100 KB that never ends, a byte at a time.
    use std::io::Write;
    let _ = strangers[0].0.write_all(&[0x82, 0xff, 0, 0, 0, 0, 0, 1, 0x86, 0xa0, 1, 2, 3, 4]);
    let end = Instant::now() + Duration::from_millis(11_500);
    while Instant::now() < end { let _ = strangers[0].0.write_all(&[7]); std::thread::sleep(Duration::from_millis(5)); }
    let took: Vec<Duration> = strangers.into_iter().map(|(line, t)| { let d = t.join().unwrap(); drop(line); d }).collect();
    assert!(took.iter().all(|d| *d < Duration::from_secs(11)), "{took:?}");
    assert!(took.iter().filter(|d| **d < Duration::from_secs(5)).count() >= 8, "more than 32 at once are turned away: {took:?}");
    // One place alone does not take every turn.
    let lines: Vec<_> = (0..6).map(|_| { let line = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap(); let (there, _) = listener.accept().unwrap(); let host = host.clone(); (line, std::thread::spawn(move || host.serve(there, vec![], "y"))) }).collect();
    until("two of six turned away", || lines.iter().filter(|(_, t)| t.is_finished()).count() == 2);
}

// BUGS #672: a shared workspace opens where this computer left it, after the application closed too; at first, where its
// host looks at it.
#[test]
fn a_shared_workspace_is_looked_at_where_this_computer_left_it() {
    let (_pc, host, road) = pc();
    let seat = laptop();
    let g = online(&seat, &host, &road, only(Caps { canvas: true, ..Caps::SEE }));
    let w = opened(&g, "Formify");
    assert_eq!([&w["canvasOrigin"], &w["canvasZoom"]], [&json!({ "x": 5, "y": 5 }), &json!(1.0)]);
    let at = [json!({ "x": -900.5, "y": 40 }), json!(0.5)];
    g.call("workspace.setCamera", vec![w["id"].clone(), at[0].clone(), at[1].clone()], false).unwrap();
    assert_eq!(seen(&g, &w["id"])["canvasOrigin"], at[0]);
    g.stop();
    let kept = seat.kept.lock().unwrap().clone().unwrap();
    let kept: Known = serde_json::from_str(&serde_json::to_string(&kept).unwrap()).unwrap();
    let g = Guest::start(seat.clone(), kept);
    until("the list", || !g.workspaces().is_empty());
    let before = seen(&g, &w["id"]);
    assert_eq!([&before["coop"]["opened"], &before["canvasOrigin"], &before["canvasZoom"]], [&json!(false), &at[0], &at[1]], "before its cards come");
    let w = opened(&g, "Formify");
    assert_eq!([&w["canvasOrigin"], &w["canvasZoom"]], [&at[0], &at[1]]);
    g.stop();
}

#[test]
fn a_guest_does_not_name_the_file_of_its_note() {
    let (pc, host, road) = pc();
    let seat = laptop();
    let g = online(&seat, &host, &road, only(Caps { canvas: true, ..Caps::SEE }));
    let w = opened(&g, "Formify");
    g.call("node.create", vec![w["id"].clone(), json!({ "id": "99999999-aaaa-4aaa-8aaa-999999999999", "frame": {}, "content": { "kind": "stickyNote", "stickyNote": { "fileName": "borrada.md" } } })], true).unwrap();
    let made = pc.workspace(W).unwrap()["nodes"].as_array().unwrap().iter().find(|n| n["id"] == "99999999-aaaa-4aaa-8aaa-999999999999").unwrap()["content"]["stickyNote"]["fileName"].clone();
    assert!(made.as_str().is_some_and(|f| f.len() == 35 && f.ends_with(".md") && f != "borrada.md"), "{made}");
    g.stop();
}

#[test]
fn a_guest_too_slow_for_a_program_gets_the_screen_as_it_is() {
    let (pc, host, road) = pc();
    let program = pc.run(TERM);
    let seat = laptop();
    let g = online(&seat, &host, &road, Scope::Computer);
    let w = opened(&g, "Formify");
    let t = card(&w, "terminal")["content"]["terminal"]["id"].as_str().unwrap().to_owned();
    until("its screen", || seat.terminals.is_running(&t));
    let big = "x".repeat(39) + "\r\n";
    for _ in 0..60 { program.say(&big.repeat(1000)); }
    program.say("fim");
    until("the end of it", || seat.terminals.logical_lines(&t, 3).is_some_and(|l| l.last().is_some_and(|l| l.text == "fim")));
    g.stop();
}

/// BUGS #658: the phone looks at a workspace while the window shows another of the same computer, or none: each goes on
/// by itself, and what the phone opened outlives the window's leaving.
/// BUGS #666: one that rests says so whether it is open here or not, and who has full control wakes it from here.
#[test]
fn a_workspace_is_put_to_rest_and_woken_from_the_other_computer() {
    let (pc, host, road) = pc();
    let seat = laptop();
    let g = online(&seat, &host, &road, Scope::Computer);
    let open = opened(&g, "Formify");
    let other = g.workspaces().into_iter().find(|w| w["name"] == "Pessoal").unwrap()["id"].clone();
    for id in [&open["id"], &other] {
        for off in [true, false] {
            g.call("workspace.setUnloaded", vec![id.clone(), json!(off)], true).unwrap();
            until("told", || seen(&g, id)["isUnloaded"] == off);
        }
    }
    // By the host's own window, one not open here; and its new name.
    pc.docs.lock().unwrap()[1]["name"] = json!("Casa");
    pc.does("workspace.setUnloaded", json!([OTHER, true]));
    until("told", || seen(&g, &other)["isUnloaded"] == true && seen(&g, &other)["name"] == "Casa");
    // Who was given only the terminals does not put the whole of it to rest.
    let seat = laptop();
    let less = online(&seat, &host, &road, only(Caps { terminals: true, ..Caps::SEE }));
    let id = less.workspaces()[0]["id"].clone();
    assert!(less.call("workspace.setUnloaded", vec![id, json!(true)], true).is_err());
    assert_eq!(pc.workspaces()[0]["isUnloaded"], false);
}

#[test]
fn the_phone_looks_at_one_while_the_window_shows_another() {
    let (pc, host, road) = pc();
    let program = pc.run(TERM);
    program.say("pronto> ");
    let seat = laptop();
    let g = online(&seat, &host, &road, Scope::Computer);
    let id = |name: &str| g.workspaces().into_iter().find(|w| w["name"] == name).unwrap()["id"].clone();
    let phone = id("Formify");
    let open = || { let mut w = host.present()[0].workspaces.clone(); w.sort(); w };
    // The window shows none of this computer.
    g.look(phone.as_str().unwrap());
    until("the document", || seen(&g, &phone)["coop"]["opened"] == true);
    let t = card(&seen(&g, &phone), "terminal")["content"]["terminal"]["id"].as_str().unwrap().to_owned();
    let text = || seat.terminals.logical_lines(&t, 50).unwrap_or_default().iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
    until("its terminal", || text().contains("pronto>"));
    assert_eq!(g.workspace_of(&t).as_deref(), phone.as_str());
    // The window opens another, then leaves: the phone's goes on, its terminal too.
    opened(&g, "Pessoal");
    assert_eq!(open(), [W, OTHER]);
    program.say("um ");
    until("still written", || text().contains("um"));
    // A message to a terminal of the one the window does not show.
    g.call("prompter.deliver", vec![json!(t), json!("oi"), json!([])], false).unwrap();
    g.leave();
    until("only the phone's", || open() == [W]);
    program.say("dois");
    until("written after", || text().contains("dois"));
    pc.does("node.setFrame", json!([W, NOTE, { "x": 77 }]));
    until("a change", || card(&seen(&g, &phone), "stickyNote")["frame"]["x"] == 77);
    // The window shows the phone's and leaves it: still open. The connection comes back with it.
    opened(&g, "Formify");
    g.leave();
    assert_eq!(open(), [W]);
    road.cut(true);
    until("gone", || g.status() != Status::Online);
    road.cut(false);
    g.hurry();
    until("back", || host.present().first().is_some_and(|p| p.workspaces == [W]));
    program.say(" tres");
    until("written once back", || text().contains("tres"));
    assert!(g.shows(phone.as_str().unwrap()));
    g.quit();
    assert!(!g.shows(phone.as_str().unwrap()));
    until("closed", || open().is_empty());
    assert!(!seat.terminals.is_running(&t));
    g.stop();
}

/// BUGS #659: a computer known from before whose address changed is not paired again when it is seen on the network.
#[test]
fn one_known_comes_back_where_it_is_seen() {
    let (_pc, host, road) = pc();
    let seat = laptop();
    let g = online(&seat, &host, &road, Scope::Computer);
    let mut known = g.known();
    let there = format!("127.0.0.1:{}", road.port);
    g.stop();
    (known.addresses, known.last) = (vec!["127.0.0.1:1".into()], None);
    let (computer, id) = (known.computer(), known.id.clone());
    let g = Guest::start(seat.clone(), known);
    until("offline", || g.status() == Status::Offline);
    g.near("another", &there);
    assert!(!g.known().addresses.contains(&there), "another computer's address");
    g.near(&computer, &there);
    until("back", || g.status() == Status::Online);
    assert_eq!((g.known().id, host.book().members.len()), (id, 1), "with the access it had");
    g.stop();
}
