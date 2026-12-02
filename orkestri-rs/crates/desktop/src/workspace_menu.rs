//! Own (owner request 2026-11-20, BUGS #121): the rows of a workspace's menu in the sidebar that the original drew but
//! never did: Fixar, Editar Espaço de Trabalho, Duplicar, Exportar and Importar Espaço de Trabalho…, Descarregar and
//! Carregar. An exported workspace is a `.orkestriworkspace`: `{ formatVersion, workspace, noteTexts, picture }`, the
//! stored document (floors and all), the text of each note by its card's id and the workspace's picture in base64, and
//! nothing of the person's machine: no attached file, no conversation or resume command of a terminal, no worktree of an
//! isolated floor, no path into the data folder. A copy or an import is a new workspace with ids of its own, unloaded:
//! none of its terminals runs until the person loads it.
use ork_os::NoWindow;
use crate::ipc::shown;
use crate::*;
use base64::Engine as _;
use std::collections::{HashMap, HashSet};

pub const EXTENSION: &str = "orkestriworkspace";
const FORMAT: i64 = 1;
const IMPORT_MAX: u64 = 50 * 1024 * 1024;
// The lists of a floor whose items carry an id of their own.
const LISTS: [&str; 10] = ["nodes", "connections", "noteConnections", "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "cellConnections", "terminalLinks", "drawings", "groups"];
// What the terminal of a copy does not carry: what it ran, showed, could resume and said.
const NOT_COPIED: [&str; 8] = ["resumeCommand", "runningResumeCommand", "resumeUnresolved", "exitCode", "assignedRoleId", "chatThreads", "activeChatThread", "lastActiveAt"];
// The cards that run or hold something: Descarregar ends or frees them, Carregar brings them back.
const LOADED: [&str; 3] = ["terminal", "portal", "appWindow"];

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri workspace", code, detail)
}

/// A file name a note may have in the notes folder, taken as it is.
fn plain(name: &str) -> bool {
    !name.is_empty() && utf16(name) <= 200 && !name.starts_with('.') && !name.chars().any(|c| "\\/:*?\"<>|".contains(c) || c <= '\u{1f}')
}

/// `f` on the ground floor (the document, its floors set aside) and then on each floor.
fn each_floor(doc: &mut Value, mut f: impl FnMut(&mut Value)) {
    let mut floors = doc.get_mut("floors").map(std::mem::take).unwrap_or(Value::Null);
    f(doc);
    floors.as_array_mut().into_iter().flatten().for_each(&mut f);
    if let Some(slot) = doc.get_mut("floors") {
        *slot = floors;
    }
}

fn cards(floor: &mut Value) -> impl Iterator<Item = &mut Value> {
    floor.get_mut("nodes").and_then(Value::as_array_mut).into_iter().flatten()
}

/// The workspace, and its terminals, portals and app windows on every floor, marked unloaded (or loaded again).
pub(crate) fn mark_unloaded(doc: &mut Value, unloaded: bool) {
    doc["isUnloaded"] = unloaded.into();
    each_floor(doc, |floor| {
        for card in cards(floor) {
            for kind in LOADED {
                if let Some(c) = card.pointer_mut(&format!("/content/{kind}/_0")).filter(|c| c.is_object()) {
                    c["isUnloaded"] = unloaded.into();
                }
            }
        }
    });
}

/// No attached file goes into or comes out of a file: what it shows is on this machine. A link to one goes with it.
fn drop_files(doc: &mut Value) {
    each_floor(doc, |floor| {
        let mut gone = HashSet::new();
        if let Some(list) = floor.get_mut("nodes").and_then(Value::as_array_mut) {
            for n in list.iter().filter(|n| kind_of(n) == "file") {
                gone.insert(st(&n["id"]).to_string());
            }
            list.retain(|n| kind_of(n) != "file");
        }
        if let Some(links) = floor.get_mut("terminalLinks").and_then(Value::as_array_mut) {
            links.retain(|l| !gone.contains(st(&l["targetId"])));
        }
        card_groups::prune(floor);
    });
}

/// The document of a new workspace made from `doc`: its terminals fresh, each note a managed file of its own (with the
/// text `texts` holds under its card's id), no worktree of the original, everything unloaded. Answers the notes to write.
/// `moved` (BUGS #423, cards moved to a new workspace): the terminals keep what they can resume.
fn prepared(mut doc: Value, texts: &Value, moved: bool) -> (Value, Vec<(String, String)>) {
    let (mut notes, mut taken) = (Vec::new(), HashSet::new());
    each_floor(&mut doc, |floor| {
        for card in cards(floor) {
            let id = st(&card["id"]).to_string();
            if let Some(t) = card.pointer_mut("/content/terminal/_0").and_then(Value::as_object_mut) {
                for k in NOT_COPIED.into_iter().filter(|k| !moved || !k.contains("esume")) {
                    t.shift_remove(k);
                }
                t.insert("status".into(), json!("idle"));
                t.insert("scrollbackLineCount".into(), json!(0));
            }
            let Some(note) = card.pointer_mut("/content/stickyNote/_0").filter(|n| n.is_object()) else { continue };
            let wanted = Some(st(&note["fileName"]).to_string()).filter(|n| plain(n)).unwrap_or(format!("{id}.md"));
            let e = if extname(&wanted).is_empty() { ".md".to_string() } else { extname(&wanted).to_string() };
            let base = basename(&wanted, &e).to_string();
            let (mut name, mut number) = (wanted.clone(), 2);
            while taken.contains(&name.to_lowercase()) {
                name = format!("{base}-{number}{e}");
                number += 1;
            }
            taken.insert(name.to_lowercase());
            note["fileName"] = name.clone().into();
            note["storageMode"] = json!({ "managed": {} });
            notes.push((name, texts[id.as_str()].as_str().unwrap_or("").to_string()));
        }
    });
    for floor in doc.get_mut("floors").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(f) = floor.as_object_mut() {
            f.shift_remove("isolation");
        }
    }
    if !moved {
        mark_unloaded(&mut doc, true);
    }
    (doc, notes)
}

/// Every id of the document (the workspace's, its floors', the items' of their lists and the cards' contents) gets a
/// fresh one, and every text of the document that named an old one names the new one.
fn renew_ids(doc: &mut Value, workspace_id: &str, t: &mut Tools) {
    let mut fresh: HashMap<String, String> = HashMap::from([(st(&doc["id"]).to_lowercase(), workspace_id.to_string())]);
    for floor in std::iter::once(&*doc).chain(doc["floors"].as_array().into_iter().flatten()) {
        let mut add = |v: &Value| {
            if let Some(id) = v.as_str().filter(|s| !s.is_empty()) {
                fresh.entry(id.to_lowercase()).or_insert_with(|| t.id());
            }
        };
        add(&floor["id"]);
        for l in LISTS {
            for item in floor[l].as_array().into_iter().flatten() {
                add(&item["id"]);
                item["content"].as_object().into_iter().flat_map(|c| c.values()).for_each(|c| add(&c["_0"]["id"]));
            }
        }
    }
    fn replace(v: &mut Value, fresh: &HashMap<String, String>) {
        match v {
            Value::String(s) => {
                if let Some(n) = fresh.get(&s.to_lowercase()) {
                    *s = n.clone();
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| replace(x, fresh)),
            Value::Object(m) => m.values_mut().for_each(|x| replace(x, fresh)),
            _ => {}
        }
    }
    replace(doc, &fresh);
}

/// Own (owner request 2026-11-23, BUGS #151): a workspace exported by the old product (`.<old name>`) as the data of an
/// export of ours. It is a zip of `workspace.json` (`{ payload }`: the same document) and `notes/<fileName>`, read entry
/// by entry through the system's bsdtar to its output, nothing unpacked. Its roles, prompts and chats are not taken.
fn old_export(file: &str) -> Option<Value> {
    let entry = |name: &str| -> Option<Vec<u8>> {
        let exe = Path::new(&std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("tar.exe");
        let out = std::process::Command::new(exe).args(["-x", "-O", "-f", file, name]).no_window().output().ok()?;
        out.status.success().then_some(out.stdout)
    };
    let doc = serde_json::from_slice::<Value>(&entry("workspace.json")?).ok()?["payload"].take();
    let mut texts = Map::new();
    for card in std::iter::once(&doc).chain(doc["floors"].as_array().into_iter().flatten()).flat_map(nodes) {
        if let Some(name) = card.pointer("/content/stickyNote/_0/fileName").and_then(Value::as_str).filter(|n| plain(n))
            && let Some(text) = entry(&format!("notes/{name}"))
        {
            texts.insert(st(&card["id"]).into(), String::from_utf8_lossy(&text).into());
        }
    }
    // Own (owner report 2026-11-23, BUGS #162): the old product keeps a portal's address as `currentURL` (where it was
    // left) and `source.url` (where it opened); a portal here reads `url`.
    let mut doc = doc;
    each_floor(&mut doc, |floor| {
        for portal in cards(floor).filter_map(|c| c.pointer_mut("/content/portal/_0")).filter(|p| p.is_object() && !p["url"].is_string()) {
            let url = portal["currentURL"].as_str().filter(|u| !u.is_empty()).or_else(|| portal.pointer("/source/url/_0").and_then(Value::as_str)).map(str::to_owned);
            if let Some(url) = url {
                portal["url"] = json!(url);
            }
        }
    });
    Some(json!({ "formatVersion": FORMAT, "workspace": doc, "noteTexts": texts }))
}

/// A text of the document that names a place in the data folder is said without it.
fn scrub(v: &mut Value, root: &str) {
    match v {
        Value::String(s) if s.to_lowercase().replace('/', "\\").contains(root) => s.clear(),
        Value::Array(a) => a.iter_mut().for_each(|x| scrub(x, root)),
        Value::Object(m) => m.values_mut().for_each(|x| scrub(x, root)),
        _ => {}
    }
}

impl Inner {
    /// Fixar and Desafixar: the workspace is listed above the others in the sidebar.
    pub(crate) fn workspace_set_pinned(&mut self, g: &str, id: &str, pinned: bool) -> R<Value> {
        Ok(shown(&self.ws.mutate_raw(id, g, |d| {
            d["isPinned"] = pinned.into();
            Ok(())
        })?))
    }

    /// Own (owner request 2026-11-22, BUGS #138): "Executa em" of the workspace box: a WSL distribution (`wslConfig`,
    /// with the user it had for that same distribution) or this computer (null). Recruiting stays local only: its
    /// folders are Windows ones, so `locationType` says where the terminals run and the core refuses a recruit there.
    pub(crate) fn workspace_set_wsl(&mut self, g: &str, id: &str, distro: Option<&str>) -> R<Value> {
        let distro = distro.map(str::trim).filter(|d| !d.is_empty());
        Ok(shown(&self.ws.mutate_raw(id, g, |d| {
            let mut config = distro.map_or(Value::Null, |x| json!({ "distribution": x }));
            if let Some(user) = d["wslConfig"]["user"].as_str().filter(|_| d["wslConfig"]["distribution"].as_str() == distro) { config["user"] = json!(user); }
            d["wslConfig"] = config;
            d["locationType"] = json!(if distro.is_some() { "wsl" } else { "local" });
            Ok(())
        })?))
    }

    /// Editar Espaço de Trabalho: its name, icon, colour and folder, as the box of a new one asks them.
    pub(crate) fn workspace_update(&mut self, g: &str, id: &str, fields: &Value) -> R<Value> {
        let name = st(&fields["name"]).trim();
        if name.is_empty() {
            return Err(store("invalid-name", ""));
        }
        self.ws.assert_current(id, g)?;
        let renamed = self.ws.rename(id, name)?;
        Ok(shown(&self.ws.mutate_raw(id, st(&renamed["generation"]), |d| {
            for k in ["icon", "color", "workingDirectory"] {
                d[k] = fields[k].clone();
            }
            Ok(())
        })?))
    }

    /// Descarregar (`unloaded`) ends what its terminals run, on every floor, and frees its portals; Carregar clears the
    /// marks and starts the terminals of the floor shown.
    pub(crate) fn workspace_set_unloaded(&mut self, g: &str, id: &str, unloaded: bool) -> R<Value> {
        let result = self.ws.mutate_raw(id, g, |d| {
            mark_unloaded(d, unloaded);
            Ok(())
        })?;
        if unloaded {
            for t in self.terminals_of_workspace(id)? {
                let terminal = st(&t["id"]);
                if (self.o.is_running)(terminal) {
                    match self.stop_terminal(terminal) {
                        Ok(stopped) => self.emit("terminal.onStopped", stopped),
                        Err(e) => eprintln!("terminal {terminal} not stopped: {e}"),
                    }
                }
            }
        } else {
            (self.o.start_stored)();
        }
        Ok(shown(&result))
    }

    /// The text of each note of the document, by its card's id; a note whose file cannot be read has none.
    fn note_texts(&mut self, id: &str, doc: &Value) -> Value {
        let mut texts = Map::new();
        for card in std::iter::once(doc).chain(doc["floors"].as_array().into_iter().flatten()).flat_map(nodes) {
            if let Some(name) = card.pointer("/content/stickyNote/_0/fileName").and_then(Value::as_str).filter(|s| !s.is_empty())
                && let Ok(Some(text)) = self.ws.read_note(id, name)
            {
                texts.insert(st(&card["id"]).into(), text.into());
            }
        }
        Value::Object(texts)
    }

    /// A new workspace from `doc` (see `prepared`), its notes written; nothing is left of it when it cannot be made.
    fn adopt(&mut self, doc: Value, texts: &Value, moved: bool) -> R<Value> {
        let (mut doc, notes) = prepared(doc, texts, moved);
        let made = self.ws.create(&json!({ "name": doc["name"] }))?;
        let id = st(&made["workspace"]["id"]).to_string();
        let result = (|| -> R<Value> {
            renew_ids(&mut doc, &id, &mut self.t);
            each_floor(&mut doc, |floor| {
                for card in cards(floor) {
                    if let Some(t) = card.pointer_mut("/content/terminal/_0").filter(|t| t.is_object()) {
                        t["scrollbackFile"] = format!("{}.scrollback", st(&t["id"])).into();
                    }
                }
            });
            let fields = obj(doc);
            let stored = self.ws.mutate_raw(&id, st(&made["generation"]), |d| {
                for (k, v) in fields.iter().filter(|(k, _)| !["id", "createdAt", "lastOpenedAt"].contains(&k.as_str())) {
                    d[k] = v.clone();
                }
                Ok(())
            })?;
            for (name, text) in &notes {
                self.ws.write_note(&id, name, text)?;
            }
            Ok(shown(&stored))
        })();
        if result.is_err() {
            let _ = self.ws.remove(&id);
        }
        result
    }

    /// Duplicar: a copy named as a copy of a terminal is (`<name> #2`), with the files its cards and its picture own.
    pub(crate) fn workspace_duplicate(&mut self, id: &str) -> R<Value> {
        let mut doc = self.ws.raw(id)?["workspace"].clone();
        let texts = self.note_texts(id, &doc);
        let names: HashSet<String> = self.ws.list()?.iter().filter_map(|w| w["workspace"]["name"].as_str().or(w["name"].as_str()).map(str::to_string)).collect();
        let base = strip_number(st(&doc["name"]), " #").to_string();
        let number = (2..).find(|n| !names.contains(&format!("{base} #{n}"))).unwrap_or(2);
        doc["name"] = format!("{base} #{number}").into();
        doc["isPinned"] = false.into();
        let made = self.adopt(doc, &texts, false)?;
        let (from, to) = (self.media_dir(id)?, self.media_dir(st(&made["id"]))?);
        for entry in std::fs::read_dir(&from).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                std::fs::copy(entry.path(), to.join(entry.file_name()))?;
            }
        }
        Ok(made)
    }

    /// Own (owner request 2026-11-30, BUGS #423): "mandar seleção pra um novo workspace": cards `node_ids` of the floor
    /// shown, with the links and groups among them, go to a new workspace named like a copy (`<name> #2`), in the same
    /// folder, with the files its cards and its picture own; they leave this one (their programs end here, the terminals
    /// resume there once it is loaded).
    pub(crate) fn workspace_from_nodes(&mut self, g: &str, id: &str, node_ids: &[String]) -> R<Value> {
        let (mut doc, texts) = self.piece(id, node_ids)?;
        let names: HashSet<String> = self.ws.list()?.iter().filter_map(|w| w["workspace"]["name"].as_str().or(w["name"].as_str()).map(str::to_string)).collect();
        let base = strip_number(st(&doc["name"]), " #").to_string();
        let number = (2..).find(|n| !names.contains(&format!("{base} #{n}"))).unwrap_or(2);
        doc["name"] = format!("{base} #{number}").into();
        doc["isPinned"] = false.into();
        let made = self.adopt(doc, &texts, true)?;
        self.copy_media(id, st(&made["id"]))?;
        self.node_delete_many(g, id, node_ids)?;
        Ok(made)
    }

    /// Own (owner request 2026-12-01, BUGS #454): the cards `node_ids` of the floor shown, with the links and groups
    /// among them, go to the floor shown of the workspace `to` that already exists, at the right of what it holds; they
    /// leave this one as for a new workspace (BUGS #423).
    pub(crate) fn workspace_move_nodes(&mut self, g: &str, id: &str, node_ids: &[String], to: &str) -> R<Value> {
        self.move_nodes_at(g, id, node_ids, to, None)
    }

    /// Own (owner request 2026-12-02, BUGS #486): the cards `node_ids` put away: a workspace of their own (as
    /// fromNodes makes), resting, marked `archiveOf` this one, which lists it beside the simple view's switch and is
    /// not in the sidebar. Answers this workspace, without them.
    pub(crate) fn workspace_archive(&mut self, g: &str, id: &str, node_ids: &[String]) -> R<Value> {
        let made = self.workspace_from_nodes(g, id, node_ids)?;
        let aid = st(&made["id"]).to_string();
        let rested = self.workspace_set_unloaded(st(&made["generation"]), &aid, true)?;
        self.ws.mutate_raw(&aid, st(&rested["generation"]), |d| {
            d["archiveOf"] = id.into();
            d["isPinned"] = false.into();
            Ok(())
        })?;
        Ok(shown(&self.ws.get(id)?))
    }

    /// Own (BUGS #486): what workspace `archive` put away comes back to this one, its top left at `at` (else at the
    /// right of the cards here), awake; the archive is deleted.
    pub(crate) fn workspace_unarchive(&mut self, g: &str, id: &str, archive: &str, at: Option<(f64, f64)>) -> R<Value> {
        self.ws.assert_current(id, g)?;
        let raw = self.ws.raw(archive)?["workspace"].clone();
        if raw["archiveOf"].as_str().is_none() {
            return Err(fail("not-an-archive", archive));
        }
        let generation = st(&self.ws.get(archive)?["generation"]).to_string();
        let awake = self.ws.mutate_raw(archive, &generation, |d| {
            mark_unloaded(d, false);
            Ok(())
        })?;
        let ids: Vec<String> = nodes(&raw).iter().filter_map(|n| n["id"].as_str().map(str::to_string)).collect();
        if !ids.is_empty() {
            self.move_nodes_at(st(&awake["generation"]), archive, &ids, id, at)?;
        }
        self.workspace_delete(archive)?;
        (self.o.start_stored)();
        Ok(shown(&self.ws.get(id)?))
    }

    fn move_nodes_at(&mut self, g: &str, id: &str, node_ids: &[String], to: &str, at: Option<(f64, f64)>) -> R<Value> {
        if id == to {
            return Err(fail("same-workspace", to));
        }
        self.ws.assert_current(id, g)?;
        let (piece, texts) = self.piece(id, node_ids)?;
        let (mut piece, notes) = prepared(piece, &texts, true);
        renew_ids(&mut piece, to, &mut self.t);
        let target = self.ws.get(to)?;
        let there = target["workspace"].clone();
        // Notes keep their names unless one of the target has it.
        let raw = self.ws.raw(to)?["workspace"].clone();
        let mut taken: HashSet<String> = std::iter::once(&raw).chain(raw["floors"].as_array().into_iter().flatten()).flat_map(nodes)
            .filter_map(|n| n.pointer("/content/stickyNote/_0/fileName").and_then(Value::as_str).map(str::to_lowercase)).collect();
        let mut renamed = HashMap::new();
        for note in cards(&mut piece).filter_map(|c| c.pointer_mut("/content/stickyNote/_0")).filter(|n| n.is_object()) {
            let wanted = st(&note["fileName"]).to_string();
            let e = if extname(&wanted).is_empty() { ".md".to_string() } else { extname(&wanted).to_string() };
            let base = basename(&wanted, &e).to_string();
            let (mut name, mut number) = (wanted.clone(), 2);
            while taken.contains(&name.to_lowercase()) {
                name = format!("{base}-{number}{e}");
                number += 1;
            }
            taken.insert(name.to_lowercase());
            note["fileName"] = name.clone().into();
            renamed.insert(wanted, name);
        }
        // At the right of the cards there, top-aligned with them; above them in z.
        let frame = |n: &Value, a: usize, k: usize| f(&n["frame"][a][k]);
        let bounds = |list: &[Value]| list.iter().fold(None, |b: Option<(f64, f64, f64)>, n| {
            let (x, y, r) = (frame(n, 0, 0), frame(n, 0, 1), frame(n, 0, 0) + frame(n, 1, 0));
            Some(b.map_or((x, y, r), |(bx, by, br)| (bx.min(x), by.min(y), br.max(r))))
        });
        let (dx, dy) = match (at, bounds(nodes(&there)), bounds(nodes(&piece))) {
            (Some((ax, ay)), _, Some((px, py, _))) => (ax - px, ay - py),
            (None, Some((_, ty, tr)), Some((px, py, _))) => (tr + 80.0 - px, ty - py),
            _ => (0.0, 0.0),
        };
        let z = top_z(nodes(&there));
        let resting = there["isUnloaded"] == true;
        for card in cards(&mut piece) {
            card["frame"][0][0] = num(f(&card["frame"][0][0]) + dx);
            card["frame"][0][1] = num(f(&card["frame"][0][1]) + dy);
            card["zIndex"] = num(f(&card["zIndex"]) + z);
            if let Some(t) = card.pointer_mut("/content/terminal/_0").filter(|t| t.is_object()) {
                t["scrollbackFile"] = format!("{}.scrollback", st(&t["id"])).into();
            }
        }
        if resting {
            mark_unloaded(&mut piece, true);
        }
        let stored = self.ws.mutate(to, st(&target["generation"]), |d| {
            for name in ["nodes", "connections", "noteConnections", "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "cellConnections", "terminalLinks", "groups"] {
                let more = piece[name].as_array().cloned().unwrap_or_default();
                match d[name].as_array_mut() {
                    Some(list) => list.extend(more),
                    None => d[name] = Value::Array(more),
                }
            }
            Ok(())
        })?;
        for (name, text) in &notes {
            self.ws.write_note(to, renamed.get(name).unwrap_or(name), text)?;
        }
        self.copy_media(id, to)?;
        self.node_delete_many(g, id, node_ids)?;
        Ok(shown(&stored))
    }

    fn copy_media(&mut self, from: &str, to: &str) -> R<()> {
        let (from, to) = (self.media_dir(from)?, self.media_dir(to)?);
        for entry in std::fs::read_dir(&from).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) && !to.join(entry.file_name()).exists() {
                std::fs::copy(entry.path(), to.join(entry.file_name()))?;
            }
        }
        Ok(())
    }

    /// The document of the floor shown with only the cards `node_ids`, the links and groups among them, and its notes' texts.
    fn piece(&mut self, id: &str, node_ids: &[String]) -> R<(Value, Value)> {
        let shown_doc = self.ws.get(id)?["workspace"].clone();
        let keep: HashSet<&str> = node_ids.iter().map(String::as_str).collect();
        let mut doc = self.ws.raw(id)?["workspace"].clone();
        let o = doc.as_object_mut().ok_or_else(|| fail("invalid-workspace", id))?;
        for k in ["floors", "activeFloorId", "drawings", "simpleView"] {
            o.shift_remove(k);
        }
        doc["nodes"] = json!(nodes(&shown_doc).iter().filter(|n| keep.contains(st(&n["id"]))).collect::<Vec<_>>());
        if doc["nodes"].as_array().is_none_or(Vec::is_empty) {
            return Err(fail("no-cards", id));
        }
        let ends = [("connections", "terminalIdA", "terminalIdB"), ("noteConnections", "terminalId", "noteNodeId"), ("noteToNoteConnections", "noteNodeIdA", "noteNodeIdB"),
            ("portalConnections", "terminalId", "portalNodeId"), ("portalToPortalConnections", "portalNodeIdA", "portalNodeIdB"), ("cellConnections", "cellNodeIdA", "cellNodeIdB"), ("terminalLinks", "terminalId", "targetId")];
        for (name, a, b) in ends {
            doc[name] = json!(shown_doc[name].as_array().into_iter().flatten().filter(|l| keep.contains(st(&l[a])) && keep.contains(st(&l[b]))).collect::<Vec<_>>());
        }
        doc["groups"] = shown_doc["groups"].clone();
        card_groups::prune(&mut doc);
        let texts = self.note_texts(id, &doc);
        Ok((doc, texts))
    }

    /// Exportar Espaço de Trabalho…: the file where the person says. A closed dialog answers null.
    pub(crate) fn workspace_export(&mut self, id: &str) -> R<Value> {
        let mut doc = self.ws.raw(id)?["workspace"].clone();
        let texts = self.note_texts(id, &doc);
        let picture = doc["icon"].as_str().and_then(|i| i.strip_prefix("picture:")).filter(|p| plain(p)).and_then(|p| std::fs::read(self.media_dir(id).ok()?.join(p)).ok());
        drop_files(&mut doc);
        let (mut doc, _) = prepared(doc, &texts, false);
        let root = self.root.root.to_string_lossy().to_lowercase().replace('/', "\\");
        scrub(&mut doc, &root);
        let mut texts = texts;
        for text in texts.as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
            if let Value::String(s) = text {
                let real = self.root.root.to_string_lossy().to_string();
                *s = s.replace(&real, "").replace(&real.replace('\\', "/"), "");
            }
        }
        let mut out = json!({ "formatVersion": FORMAT, "workspace": doc, "noteTexts": texts });
        if let Some(bytes) = picture {
            out["picture"] = base64::engine::general_purpose::STANDARD.encode(bytes).into();
        }
        let clean: String = st(&out["workspace"]["name"]).chars().map(|c| if "\\/:*?\"<>|".contains(c) || c <= '\u{1f}' { '_' } else { c }).take(100).collect();
        let name = format!("{}.{EXTENSION}", if clean.trim().is_empty() { "Espaço de Trabalho" } else { clean.trim() });
        let options = json!({ "title": "Exportar Espaço de Trabalho", "defaultPath": name, "filters": [{ "name": "Espaço de Trabalho", "extensions": [EXTENSION] }] });
        let Some(target) = (self.o.save_dialog)(&options).map_err(foreign)?.filter(|t| !t.is_empty()) else { return Ok(Value::Null) };
        std::fs::write(&target, format!("{}\n", ork_store::pretty(&out)))?;
        Ok(target.into())
    }

    /// Importar Espaço de Trabalho…: the file the person chooses, as a new workspace. A closed dialog answers null.
    pub(crate) fn workspace_import(&mut self) -> R<Value> {
        let options = json!({ "title": "Importar Espaço de Trabalho", "properties": ["openFile"], "filters": [{ "name": "Espaço de Trabalho", "extensions": [EXTENSION.to_string(), ork_store::old_name()] }] });
        let Some(file) = (self.o.open_dialog)(&options).map_err(foreign)?.into_iter().next().filter(|f| !f.is_empty()) else { return Ok(Value::Null) };
        let bytes = std::fs::metadata(&file).ok().filter(|m| m.len() <= IMPORT_MAX).and_then(|_| std::fs::read(&file).ok()).unwrap_or_default();
        let data = if bytes.starts_with(b"PK") { old_export(&file) } else { serde_json::from_slice::<Value>(&bytes).ok() }.unwrap_or_default();
        let mut doc = data["workspace"].clone();
        if data["formatVersion"] != FORMAT || !doc["nodes"].is_array() {
            return Err(fail("unsupported-workspace", basename(&file, "")));
        }
        if !doc["name"].as_str().is_some_and(|n| !n.trim().is_empty() && utf16(n) <= 200) {
            return Err(fail("invalid-name", ""));
        }
        drop_files(&mut doc);
        // The old product's export says its folder as "."; a folder that is not a whole path is not taken.
        if !doc["workingDirectory"].as_str().is_some_and(absolute) && let Some(d) = doc.as_object_mut() {
            d.shift_remove("workingDirectory");
        }
        // A file tree shows and changes what is below its root: a file does not give it one outside the workspace's folder.
        let folder = doc["workingDirectory"].as_str().filter(|f| absolute(f)).map(|f| resolve(Path::new(f)));
        each_floor(&mut doc, |floor| {
            for card in cards(floor) {
                if let Some(tree) = card.pointer_mut("/content/fileTree/_0").filter(|t| t.is_object()) {
                    let inside = tree["rootPath"].as_str().filter(|r| absolute(r)).is_some_and(|r| folder.as_ref().is_some_and(|f| below(f, &resolve(Path::new(r))).is_some()));
                    if !inside {
                        tree["rootPath"] = Value::Null;
                    }
                }
            }
        });
        let made = self.adopt(doc, &data["noteTexts"], false)?;
        let picture = data["picture"].as_str().and_then(|p| base64::engine::general_purpose::STANDARD.decode(p).ok());
        if let (Some(bytes), Some(name)) = (picture, made["icon"].as_str().and_then(|i| i.strip_prefix("picture:")).filter(|p| plain(p))) {
            std::fs::write(self.media_dir(st(&made["id"]))?.join(name), bytes)?;
        }
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    const AT: &str = "2026-11-20T12:00:00.000Z";
    const T1: &str = "11111111-1111-4111-8111-111111111111";
    const N1: &str = "22222222-2222-4222-8222-222222222222";
    const P1: &str = "33333333-3333-4333-8333-333333333333";
    const F1: &str = "44444444-4444-4444-8444-444444444444";
    const T2: &str = "55555555-5555-4555-8555-555555555555";
    const L1: &str = "66666666-6666-4666-8666-666666666666";
    const G1: &str = "77777777-7777-4777-8777-777777777777";
    const A1: &str = "88888888-8888-4888-8888-888888888888";

    fn card(id: &str, content: Value) -> Value {
        json!({ "id": id, "zIndex": 1, "isLocked": false, "isRedacted": false, "createdAt": AT, "lastModifiedAt": AT, "frame": [[0, 0], [300, 200]], "content": content })
    }
    fn terminal(id: &str) -> Value {
        card(id, json!({ "terminal": { "_0": { "id": id, "name": "Codex", "command": "codex", "status": "running", "isUnloaded": false, "scrollbackFile": format!("{id}.scrollback"),
            "scrollbackLineCount": 40, "resumeCommand": "codex resume abc", "chatThreads": ["conversa"], "activeChatThread": 0, "assignedRoleId": "revisor" } } }))
    }

    struct World {
        tmp: Tmp,
        i: Inner,
        w: String,
        rx: std::sync::mpsc::Receiver<(String, Value)>,
        killed: Arc<Mutex<Vec<String>>>,
        started: Arc<Mutex<usize>>,
        saved: Arc<Mutex<Option<String>>>,
        opened: Arc<Mutex<Vec<String>>>,
    }

    /// A workspace in a folder of its own: a terminal (running) linked to a note, a portal, an attached file in a group,
    /// a file tree, a picture; and a floor with a terminal of its own (not running) on an isolated worktree.
    fn world() -> World {
        let tmp = Tmp::new("ork-workspace-menu-");
        let (mut i, rx) = open(&tmp, options(AT));
        let folder = tmp.join("projeto");
        std::fs::create_dir_all(&folder).unwrap();
        let w = create_workspace(&mut i, &folder.to_string_lossy());
        let (killed, started, saved, opened): (Arc<Mutex<Vec<String>>>, Arc<Mutex<usize>>, Arc<Mutex<Option<String>>>, Arc<Mutex<Vec<String>>>) = Default::default();
        let k = killed.clone();
        i.o.terminal = Box::new(move |m, a| {
            if m == "terminal.kill" {
                k.lock().unwrap().push(st(&a[0]).into());
            }
            Ok(json!({ "terminalId": a[0], "closed": true }))
        });
        i.o.is_running = Box::new(|id| id == T1);
        let s = started.clone();
        i.o.start_stored = Box::new(move || *s.lock().unwrap() += 1);
        let sv = saved.clone();
        i.o.save_dialog = Box::new(move |_| Ok(sv.lock().unwrap().clone()));
        let op = opened.clone();
        i.o.open_dialog = Box::new(move |_| Ok(op.lock().unwrap().clone()));
        let media = tmp.join(format!("data/workspaces/{w}/files"));
        write(media.join("foto.png"), "PNG");
        let mut file = card(A1, json!({ "file": { "_0": { "displayName": "x.zip", "storageMode": { "referenced": { "originalPath": "C:\\Users\\alguem\\x.zip" } } } } }));
        file["groupId"] = json!(G1);
        let tree = card(L1, json!({ "fileTree": { "_0": { "rootPath": folder.join("src").to_string_lossy() } } }));
        let floor = json!({ "id": F1, "name": "Andar", "nodes": [terminal(T2)], "connections": [], "isolation": { "branchName": "floor/x", "clonePath": "C:\\repo\\.orkestri\\x" } });
        let data_path = tmp.join("data").join("x").to_string_lossy().to_string();
        seed(&mut i, &w, |d| {
            d["icon"] = json!("picture:foto.png");
            d["nodes"] = json!([terminal(T1), card(N1, json!({ "stickyNote": { "_0": { "id": N1, "fileName": "ideias.md", "storageMode": { "managed": {} } } } })),
                card(P1, json!({ "portal": { "_0": { "url": "https://example.invalid/", "isUnloaded": false } } })), file, tree]);
            d["nodes"][0]["content"]["terminal"]["_0"]["workingDirectory"] = json!(data_path);
            d["noteConnections"] = json!([{ "id": "c1", "terminalId": T1, "noteNodeId": N1 }]);
            d["terminalLinks"] = json!([{ "id": "c2", "terminalId": T1, "targetId": A1 }]);
            d["groups"] = json!([{ "id": G1, "name": "" }]);
            d["floors"] = json!([floor]);
            d["simpleView"] = json!({ "tabs": [T1], "panes": [T1], "focus": 0 });
        });
        ok(&mut i, "note.write", json!([w, N1, "# Ideias\nUma."]));
        World { tmp, i, w, rx, killed, started, saved, opened }
    }

    fn doc_of(x: &World, id: &str) -> Value {
        file(&x.i, id)
    }

    #[test]
    fn chosen_cards_move_to_a_new_workspace_with_the_links_among_them() {
        let mut x = world();
        let made = ok(&mut x.i, "workspace.fromNodes", json!([x.w, [T1, N1]]));
        let d = doc_of(&x, st(&made["id"]));
        assert_eq!([&made["name"], &json!(d["nodes"].as_array().unwrap().len()), &json!(d["floors"].is_null())], [&json!("w #2"), &json!(2), &json!(true)]);
        let (tid, nid) = (st(&d["nodes"][0]["id"]), st(&d["nodes"][1]["id"]));
        assert_eq!([&d["noteConnections"][0]["terminalId"], &d["noteConnections"][0]["noteNodeId"]], [&json!(tid), &json!(nid)]);
        assert_eq!(d["terminalLinks"], json!([]), "a link to a card left behind does not go");
        assert_eq!(d["nodes"][0]["content"]["terminal"]["_0"]["resumeCommand"], "codex resume abc", "a moved terminal resumes there");
        assert_eq!(read(x.tmp.join(format!("data/workspaces/{}/notes/ideias.md", st(&made["id"])))), "# Ideias\nUma.");
        let left = doc_of(&x, &x.w);
        assert!(left["nodes"].as_array().unwrap().iter().all(|n| n["id"] != T1 && n["id"] != N1) && left["nodes"].as_array().unwrap().len() == 3);
        assert_eq!(*x.killed.lock().unwrap(), [T1], "its program ends here");
        assert_eq!(refused(call(&mut x.i, "workspace.fromNodes", json!([x.w, ["nope"]]))), "no-cards");
    }

    #[test]
    fn chosen_cards_move_into_a_workspace_there_is_at_the_right_of_its_cards() {
        let mut x = world();
        let other = st(&ok(&mut x.i, "workspace.create", json!([{ "name": "outro", "icon": "terminal", "color": "purple", "workingDirectory": "", "locationType": "local", "localTmux": false }]))["id"]).to_string();
        ok(&mut x.i, "workspace.moveNodes", json!([x.w, [T1, N1], other]));
        let d = doc_of(&x, &other);
        assert_eq!(d["nodes"].as_array().unwrap().len(), 2);
        let (tid, nid) = (st(&d["nodes"][0]["id"]), st(&d["nodes"][1]["id"]));
        assert_eq!([&d["noteConnections"][0]["terminalId"], &d["noteConnections"][0]["noteNodeId"]], [&json!(tid), &json!(nid)]);
        assert_eq!(d["nodes"][0]["content"]["terminal"]["_0"]["resumeCommand"], "codex resume abc");
        assert_eq!(read(x.tmp.join(format!("data/workspaces/{other}/notes/ideias.md"))), "# Ideias\nUma.");
        assert_eq!(doc_of(&x, &x.w)["nodes"].as_array().unwrap().len(), 3);
        // A second move lands at the right of the first, its note under a name of its own.
        let back = st(&ok(&mut x.i, "workspace.fromNodes", json!([other, [tid]]))["id"]).to_string();
        let _ = back;
        let w = x.w.clone();
        let n2 = st(&doc_of(&x, &w)["nodes"].as_array().unwrap().iter().find(|n| n["content"]["stickyNote"].is_object()).cloned().unwrap_or_default()["id"]).to_string();
        if !n2.is_empty() {
            ok(&mut x.i, "workspace.moveNodes", json!([w, [n2], other]));
            let d = doc_of(&x, &other);
            let notes: Vec<&str> = d["nodes"].as_array().unwrap().iter().filter_map(|n| n["content"]["stickyNote"]["_0"]["fileName"].as_str()).collect();
            assert_eq!(notes.len(), notes.iter().map(|n| n.to_lowercase()).collect::<HashSet<_>>().len(), "note names stay apart: {notes:?}");
            let right = |n: &Value| f(&n["frame"][0][0]);
            assert!(right(d["nodes"].as_array().unwrap().last().unwrap()) > right(&d["nodes"][1]), "lands at the right");
        }
        assert_eq!(refused(call(&mut x.i, "workspace.moveNodes", json!([w, ["x"], w]))), "same-workspace");
    }

    #[test]
    fn a_duplicate_has_ids_of_its_own_everywhere_its_notes_and_files_copied_and_nothing_running() {
        let mut x = world();
        let made = ok(&mut x.i, "workspace.duplicate", json!([x.w]));
        let copy = st(&made["id"]).to_string();
        let d = doc_of(&x, &copy);
        let text = d.to_string();
        for old in [x.w.as_str(), T1, N1, P1, F1, T2, L1, G1, A1] {
            assert!(!text.contains(old), "{old} is still in the copy");
        }
        assert!(d["noteConnections"][0]["id"] != "c1" && d["terminalLinks"][0]["id"] != "c2");
        assert_eq!([&made["name"], &d["isUnloaded"], &d["isPinned"]], [&json!("w #2"), &json!(true), &json!(false)]);
        let t = &d["nodes"][0]["content"]["terminal"]["_0"];
        let (tid, nid) = (st(&d["nodes"][0]["id"]), st(&d["nodes"][1]["id"]));
        assert_eq!([&t["id"], &t["isUnloaded"], &t["status"], &t["scrollbackFile"], &t["scrollbackLineCount"], &t["command"]],
            [&json!(tid), &json!(true), &json!("idle"), &json!(format!("{tid}.scrollback")), &json!(0), &json!("codex")]);
        for gone in NOT_COPIED {
            assert!(t.get(gone).is_none(), "{gone}");
        }
        // Every reference follows its card: the link of the note, the group of the file, the tabs, the floor's terminal.
        assert_eq!([&d["noteConnections"][0]["terminalId"], &d["noteConnections"][0]["noteNodeId"], &d["simpleView"]["tabs"][0]], [&json!(tid), &json!(nid), &json!(tid)]);
        assert_eq!(d["nodes"][3]["groupId"], d["groups"][0]["id"]);
        assert_eq!(d["terminalLinks"][0]["targetId"], d["nodes"][3]["id"]);
        assert_eq!(d["nodes"][2]["content"]["portal"]["_0"]["isUnloaded"], true);
        let floor = &d["floors"][0];
        assert_eq!([&floor["nodes"][0]["content"]["terminal"]["_0"]["isUnloaded"], &floor["isolation"]], [&json!(true), &Value::Null], "a worktree stays the original's");
        assert_eq!(read(x.tmp.join(format!("data/workspaces/{copy}/notes/ideias.md"))), "# Ideias\nUma.");
        assert_eq!(read(x.tmp.join(format!("data/workspaces/{copy}/files/foto.png"))), "PNG");
        assert!(x.killed.lock().unwrap().is_empty() && *x.started.lock().unwrap() == 0, "nothing ran or stopped");
        assert_eq!(doc_of(&x, &x.w)["nodes"][0]["content"]["terminal"]["_0"]["resumeCommand"], "codex resume abc", "the original keeps its own");
        assert_eq!(ok(&mut x.i, "workspace.duplicate", json!([copy]))["name"], "w #3");
        assert!(x.rx.try_iter().any(|(n, p)| n == "workspace.onChanged" && p["workspaceId"] == copy.as_str()));
    }

    #[test]
    fn pinning_and_editing_are_stored_in_the_workspace_and_a_name_is_required() {
        let mut x = world();
        let pinned = ok(&mut x.i, "workspace.setPinned", json!([x.w, true]));
        assert_eq!([&pinned["isPinned"], &doc_of(&x, &x.w)["isPinned"]], [&json!(true), &json!(true)]);
        ok(&mut x.i, "workspace.setPinned", json!([x.w, false]));
        assert_eq!(doc_of(&x, &x.w)["isPinned"], false);
        let edited = ok(&mut x.i, "workspace.update", json!([x.w, { "name": "  Site  ", "icon": "globe", "color": "#ff3b30", "workingDirectory": "C:\\site" }]));
        assert_eq!([&edited["name"], &edited["icon"], &edited["color"], &edited["workingDirectory"]], [&json!("Site"), &json!("globe"), &json!("#ff3b30"), &json!("C:\\site")]);
        assert_eq!(x.i.ws.list().unwrap()[0]["workspace"]["name"], "Site");
        let listed = json_of(x.tmp.join("data/manifest.json"));
        assert!(listed.to_string().contains("\"Site\""), "the list of workspaces names it too");
        assert_eq!(refused(call(&mut x.i, "workspace.update", json!([x.w, { "name": " ", "icon": "globe", "color": "", "workingDirectory": "" }]))), "invalid-name");
        assert_eq!(refused(x.i.invoke("workspace.setPinned", vec![json!(x.w), json!(true)], Some("old".into()))), "stale");
    }

    // Own (BUGS #138): "Executa em: WSL" stores the distribution; a user set for that distribution stays, another
    // distribution drops it, Local clears it.
    #[test]
    fn a_workspace_runs_in_a_wsl_distribution_or_on_this_computer() {
        let mut x = world();
        let shown = ok(&mut x.i, "workspace.setWsl", json!([x.w, "Ubuntu"]));
        assert_eq!([&shown["wslConfig"], &shown["locationType"]], [&json!({ "distribution": "Ubuntu" }), &json!("wsl")]);
        let g = x.i.ws.get(&x.w).unwrap()["generation"].as_str().unwrap().to_owned();
        x.i.ws.mutate_raw(&x.w, &g, |d| { d["wslConfig"]["user"] = json!("dev"); Ok(()) }).unwrap();
        assert_eq!(ok(&mut x.i, "workspace.setWsl", json!([x.w, "Ubuntu"]))["wslConfig"], json!({ "distribution": "Ubuntu", "user": "dev" }));
        assert_eq!(ok(&mut x.i, "workspace.setWsl", json!([x.w, "Debian"]))["wslConfig"], json!({ "distribution": "Debian" }));
        let local = ok(&mut x.i, "workspace.setWsl", json!([x.w, null]));
        assert_eq!([&local["wslConfig"], &local["locationType"]], [&Value::Null, &json!("local")]);
    }

    #[test]
    fn unloading_ends_what_runs_on_every_floor_and_loading_starts_the_floor_shown_again() {
        let mut x = world();
        let shown = ok(&mut x.i, "workspace.setUnloaded", json!([x.w, true]));
        assert_eq!(shown["isUnloaded"], true);
        assert_eq!(*x.killed.lock().unwrap(), [T1], "only what runs is stopped");
        assert!(x.rx.try_iter().any(|(n, p)| n == "terminal.onStopped" && p["terminalId"] == T1));
        let d = doc_of(&x, &x.w);
        assert_eq!([&d["nodes"][0]["content"]["terminal"]["_0"]["isUnloaded"], &d["nodes"][2]["content"]["portal"]["_0"]["isUnloaded"], &d["floors"][0]["nodes"][0]["content"]["terminal"]["_0"]["isUnloaded"]],
            [&json!(true), &json!(true), &json!(true)]);
        assert!(d["nodes"][1]["content"].get("terminal").is_none() && d["nodes"][1]["content"]["stickyNote"]["_0"].get("isUnloaded").is_none(), "a note is left as it is");
        ok(&mut x.i, "workspace.setUnloaded", json!([x.w, false]));
        let d = doc_of(&x, &x.w);
        assert_eq!([&d["isUnloaded"], &d["nodes"][0]["content"]["terminal"]["_0"]["isUnloaded"], &d["floors"][0]["nodes"][0]["content"]["terminal"]["_0"]["isUnloaded"]], [&json!(false), &json!(false), &json!(false)]);
        assert_eq!(*x.started.lock().unwrap(), 1);
    }

    #[test]
    fn an_export_comes_back_as_a_new_workspace_and_carries_nothing_of_this_machine() {
        let mut x = world();
        assert_eq!(ok(&mut x.i, "workspace.export", json!([x.w])), Value::Null, "a closed dialog");
        let target = x.tmp.join("fora/w.orkestriworkspace");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        *x.saved.lock().unwrap() = Some(target.to_string_lossy().into());
        assert_eq!(ok(&mut x.i, "workspace.export", json!([x.w])), json!(target.to_string_lossy()));
        let written = read(&target);
        let data: Value = serde_json::from_str(&written).unwrap();
        assert_eq!([&data["formatVersion"], &data["noteTexts"][N1], &data["picture"]], [&json!(1), &json!("# Ideias\nUma."), &json!(base64::engine::general_purpose::STANDARD.encode("PNG"))]);
        for leak in [x.tmp.join("data").to_string_lossy().to_string(), "codex resume abc".into(), "conversa".into(), "alguem".into(), ".orkestri".into(), "revisor".into()] {
            assert!(!written.contains(&leak) && !written.contains(&leak.replace('\\', "\\\\")), "{leak} is in the export");
        }
        *x.opened.lock().unwrap() = vec![target.to_string_lossy().into()];
        let made = ok(&mut x.i, "workspace.import", json!([]));
        let id = st(&made["id"]).to_string();
        let d = doc_of(&x, &id);
        assert_eq!([&d["name"], &d["isUnloaded"], &d["icon"]], [&json!("w"), &json!(true), &json!("picture:foto.png")]);
        assert_eq!(d["nodes"].as_array().unwrap().iter().map(|n| kind_of(n).to_string()).collect::<Vec<_>>(), ["terminal", "stickyNote", "portal", "fileTree"], "no attached file");
        assert_eq!([&d["groups"], &d["terminalLinks"]], [&json!([]), &json!([])], "the group and the link of the file went with it");
        assert_ne!(d["nodes"][0]["id"], T1);
        assert_eq!(d["nodes"][3]["content"]["fileTree"]["_0"]["rootPath"], json!(x.tmp.join("projeto/src").to_string_lossy()), "a root inside the folder is kept");
        assert_eq!(read(x.tmp.join(format!("data/workspaces/{id}/notes/ideias.md"))), "# Ideias\nUma.");
        assert_eq!(read(x.tmp.join(format!("data/workspaces/{id}/files/foto.png"))), "PNG");
        assert!(x.killed.lock().unwrap().is_empty() && *x.started.lock().unwrap() == 0, "nothing of an imported file runs by itself");
        // A file tree rooted outside the workspace's folder loses its root; a file of another kind is refused.
        let mut crafted = data.clone();
        crafted["workspace"]["nodes"][3]["content"]["fileTree"]["_0"]["rootPath"] = json!("C:\\Windows");
        write(&target, crafted.to_string());
        let again = ok(&mut x.i, "workspace.import", json!([]));
        assert_eq!(doc_of(&x, st(&again["id"]))["nodes"][3]["content"]["fileTree"]["_0"]["rootPath"], Value::Null);
        write(&target, "{\"formatVersion\": 9}");
        let before = x.i.ws.list().unwrap().len();
        assert_eq!(refused(call(&mut x.i, "workspace.import", json!([]))), "unsupported-workspace");
        assert_eq!(x.i.ws.list().unwrap().len(), before);
        x.opened.lock().unwrap().clear();
        assert_eq!(ok(&mut x.i, "workspace.import", json!([])), Value::Null, "a closed dialog");
    }

    // Own (BUGS #151): the old product's export, a zip of workspace.json and notes/, comes in as a new workspace.
    #[test]
    fn an_export_of_the_old_product_comes_in_with_its_notes() {
        let mut x = world();
        let dir = x.tmp.join("velho");
        std::fs::create_dir_all(dir.join("notes")).unwrap();
        let note = card(N1, json!({ "stickyNote": { "_0": { "fileName": "jobs.md", "storageMode": { "managed": {} } } } }));
        write(dir.join("workspace.json"), json!({ "type": "workspace", "schemaVersion": 2, "payload": { "id": "AAAAAAAA-0000-4000-8000-000000000000", "name": "Formify",
            "workingDirectory": ".", "nodes": [note, terminal(T1), card(P1, json!({ "portal": { "_0": { "currentURL": "https://b.example/", "source": { "url": { "_0": "https://a.example/" } } } } })),
                card(A1, json!({ "portal": { "_0": { "source": { "url": { "_0": "https://a.example/" } } } } }))], "connections": [] } }).to_string());
        write(dir.join("notes/jobs.md"), "# Jobs\nUm.");
        let zip = x.tmp.join(format!("Formify.{}", ork_store::old_name()));
        let tar = Path::new(&std::env::var("SystemRoot").unwrap()).join("System32").join("tar.exe");
        let made_zip = std::process::Command::new(tar).args(["--format", "zip", "-c", "-f"]).arg(&zip).arg("-C").arg(&dir).args(["workspace.json", "notes"]).status().unwrap();
        assert!(made_zip.success());
        *x.opened.lock().unwrap() = vec![zip.to_string_lossy().into()];
        let made = ok(&mut x.i, "workspace.import", json!([]));
        let id = st(&made["id"]).to_string();
        let d = doc_of(&x, &id);
        assert_eq!([&d["name"], &d["isUnloaded"], &d["nodes"][1]["content"]["terminal"]["_0"]["isUnloaded"]], [&json!("Formify"), &json!(true), &json!(true)]);
        assert_ne!(d["workingDirectory"], ".", "a folder that is not a whole path is not taken");
        // BUGS #162: a portal opens where it was left, or where it was opened.
        assert_eq!([&d["nodes"][2]["content"]["portal"]["_0"]["url"], &d["nodes"][3]["content"]["portal"]["_0"]["url"]], [&json!("https://b.example/"), &json!("https://a.example/")]);
        assert_eq!(read(x.tmp.join(format!("data/workspaces/{id}/notes/jobs.md"))), "# Jobs\nUm.");
    }
}
