//! Workspaces of one data root, in the layout the current data already has: manifest.json lists
//! them, each lives in workspaces/<id>/ with workspace.json (schemaVersion 2) and the folders files,
//! notes, snapshots, terminals. Documents keep every field they came with.
use crate::envelope::{envelope, write_atomic, Envelope, Root};
use crate::{js_absolute, owned_path, Result, StoreError};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

const FOLDERS: [&str; 4] = ["files", "notes", "snapshots", "terminals"];
const NOTE_TYPES: [&str; 2] = ["md", "txt"]; // what a note moved out of the app may be saved as

// Floors: the cards, links and strokes of the ground floor are the lists of the file itself; every
// other floor is an entry of `floors` with lists of its own, and `activeFloorId` names the one that
// is shown (absent for the ground floor). "The workspace" everywhere else is the workspace with the
// lists and the camera of the shown floor in the place of the ground floor's.
const FLOOR_LISTS: [&str; 8] = ["nodes", "connections", "noteConnections", "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "drawings", "groups"];
const FLOOR_CAMERA: [&str; 2] = ["canvasOrigin", "canvasZoom"];

fn shown_floor(payload: &Value) -> Option<usize> {
    payload["floors"].as_array()?.iter().position(|f| f.get("id") == payload.get("activeFloorId"))
}

fn to_view(payload: &Value, floor: usize) -> Value {
    let floor = &payload["floors"][floor];
    let mut view = payload.clone();
    for list in FLOOR_LISTS {
        view[list] = floor.get(list).filter(|v| !v.is_null()).cloned().unwrap_or(json!([]));
    }
    for field in FLOOR_CAMERA {
        if let Some(v) = floor.get(field).filter(|v| !v.is_null()) {
            view[field] = v.clone();
        }
    }
    view
}

fn from_view(payload: &mut Value, floor: usize, view: Value) {
    let Value::Object(view) = view else { return };
    let f = payload["floors"][floor].as_object_mut().unwrap();
    for list in FLOOR_LISTS {
        let used = match view.get(list) {
            Some(Value::Array(a)) => !a.is_empty(),
            Some(Value::String(s)) => !s.is_empty(),
            _ => false,
        };
        if used || f.contains_key(list) {
            f.insert(list.into(), view.get(list).filter(|v| !v.is_null()).cloned().unwrap_or(json!([])));
        }
    }
    for field in FLOOR_CAMERA {
        match view.get(field) {
            Some(v) => f.insert(field.into(), v.clone()),
            None => f.shift_remove(field),
        };
    }
    for (key, value) in view {
        // `floors` is not copied back: the view is a copy taken before the change, which wrote the floor lists itself.
        if !FLOOR_LISTS.contains(&key.as_str()) && !FLOOR_CAMERA.contains(&key.as_str()) && key != "floors" {
            payload[key] = value;
        }
    }
}

// A terminal of the workspace, on whichever of its floors it stands: (floor index, node index).
fn terminal_at(payload: &Value, terminal_id: &str) -> Option<(Option<usize>, usize)> {
    let floors = payload["floors"].as_array().into_iter().flatten().enumerate().map(|(i, f)| (Some(i), &f["nodes"]));
    std::iter::once((None, &payload["nodes"])).chain(floors).find_map(|(fi, nodes)| {
        nodes.as_array()?.iter().position(|n| n["content"]["terminal"]["_0"]["id"] == terminal_id).map(|ni| (fi, ni))
    })
}

fn terminal_of<'a>(payload: &'a Value, terminal_id: &str) -> Option<&'a Value> {
    let (fi, ni) = terminal_at(payload, terminal_id)?;
    let nodes = match fi {
        None => &payload["nodes"],
        Some(i) => &payload["floors"][i]["nodes"],
    };
    Some(&nodes[ni]["content"]["terminal"]["_0"])
}

fn terminal_mut<'a>(payload: &'a mut Value, terminal_id: &str) -> &'a mut Map<String, Value> {
    let (fi, ni) = terminal_at(payload, terminal_id).expect("terminal checked before the commit");
    let nodes = match fi {
        None => &mut payload["nodes"],
        Some(i) => &mut payload["floors"][i]["nodes"],
    };
    nodes[ni]["content"]["terminal"]["_0"].as_object_mut().unwrap()
}

/// `Workspaces::start_modes` on one floor (or a workspace without floors).
fn automatic_modes(place: &mut Value) {
    let terminal = |n: &Value| n["content"]["terminal"]["_0"].clone();
    let leads: Vec<Value> = place["nodes"].as_array().into_iter().flatten().map(terminal).filter(|t| t["isManager"] == true).map(|t| t["id"].clone()).collect();
    let links: Vec<(Value, Value)> = place["connections"].as_array().into_iter().flatten().map(|l| (l["terminalIdA"].clone(), l["terminalIdB"].clone())).collect();
    for node in place["nodes"].as_array_mut().into_iter().flatten() {
        let Some(t) = node.pointer_mut("/content/terminal/_0").and_then(Value::as_object_mut) else { continue };
        let id = t.get("id").cloned().unwrap_or_default();
        let called = t.get("recruitedBy").is_some_and(|v| !v.is_null()) || links.iter().any(|(a, b)| (*a == id && leads.contains(b)) || (*b == id && leads.contains(a)));
        if !called && t.get("isManager") != Some(&json!(true)) {
            t.insert("isManager".into(), json!(true));
        }
    }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn store(code: &str, detail: impl Into<Option<String>>) -> StoreError {
    StoreError::store(code, detail)
}

struct Slot {
    payload: Value, // Null: forgotten (removed, or its files replaced); read again on next use
    revision: u64,
}

pub struct Workspaces {
    root: PathBuf,
    manifest: Envelope,
    app_state: Envelope,
    loaded: HashMap<String, Slot>,
    launched: HashSet<String>, // terminals started in this run
    /// Replaceable so tests are deterministic.
    pub now: Box<dyn Fn() -> String>,
    pub new_id: Box<dyn FnMut() -> String>,
}

impl Workspaces {
    pub fn open(root: &Root) -> Result<Self> {
        if root.app_state.state()?.is_none() {
            root.app_state.set(json!({ "cleanShutdown": false }))?;
        }
        Ok(Workspaces {
            root: root.root.clone(),
            manifest: root.manifest.clone(),
            app_state: root.app_state.clone(),
            loaded: HashMap::new(),
            launched: HashSet::new(),
            now: Box::new(crate::iso_now),
            new_id: Box::new(crate::uuid),
        })
    }

    fn entries(&self) -> Result<Vec<Value>> {
        Ok(self.manifest.get()?.get("workspaces").and_then(Value::as_array).cloned().unwrap_or_default())
    }

    fn folder(&self, id: &str) -> Result<PathBuf> {
        let safe = (1..=100).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !safe {
            return Err(store("invalid-workspace-id", None));
        }
        owned_path(&self.root, &["workspaces", id]) // refuses a link at the root, at workspaces/ or at the folder
    }

    fn document(&self, id: &str) -> Result<Envelope> {
        self.folder(id)?;
        let name = Path::new("workspaces").join(id).join("workspace.json");
        Ok(envelope(&self.root, &name.to_string_lossy(), Some("workspace"), 2))
    }

    fn load(&mut self, id: &str) -> Result<&mut Slot> {
        if !self.entries()?.iter().any(|e| e["id"] == id) {
            self.folder(id)?;
            return Err(store("unknown-workspace", id.to_string()));
        }
        // A forgotten payload is read again and keeps its revision, so a generation handed out
        // before is never current again.
        if self.loaded.get(id).is_none_or(|s| s.payload.is_null()) {
            let file = self.document(id)?;
            if let Some(r) = file.state()? {
                return Err(store("read-only", r.to_string()));
            }
            let revision = self.loaded.get(id).map_or(0, |s| s.revision);
            self.loaded.insert(id.into(), Slot { payload: Value::Object(file.get()?), revision });
        }
        Ok(self.loaded.get_mut(id).unwrap())
    }

    fn payload(&mut self, id: &str) -> Result<&Value> {
        Ok(&self.load(id)?.payload)
    }

    /// Names the workspace as well as the revision, so a token of one workspace never fits another.
    fn generation(&mut self, id: &str) -> Result<String> {
        Ok(format!("{id}@{}", self.load(id)?.revision))
    }

    /// `{ generation, workspace }`: the workspace as it is shown, with the cards of the shown floor.
    pub fn get(&mut self, id: &str) -> Result<Value> {
        let generation = self.generation(id)?;
        let p = self.payload(id)?;
        let workspace = match shown_floor(p) {
            Some(f) => to_view(p, f),
            None => p.clone(),
        };
        Ok(json!({ "generation": generation, "workspace": workspace }))
    }

    /// The file as it is, every floor in it.
    pub fn raw(&mut self, id: &str) -> Result<Value> {
        let generation = self.generation(id)?;
        Ok(json!({ "generation": generation, "workspace": self.payload(id)?.clone() }))
    }

    pub fn assert_current(&mut self, id: &str, expected: &str) -> Result<()> {
        if expected != self.generation(id)? {
            return Err(store("stale", id.to_string()));
        }
        Ok(())
    }

    // Applies `change` to a copy and commits it; the loaded state moves only after the file did.
    fn commit_raw(&mut self, id: &str, change: impl FnOnce(&mut Value) -> Result<()>, bump: bool) -> Result<Value> {
        let mut draft = self.load(id)?.payload.clone();
        change(&mut draft)?;
        let saved = self.document(id)?.replace(draft)?; // the whole document: a removed field is gone
        let slot = self.loaded.get_mut(id).unwrap();
        slot.payload = Value::Object(saved);
        if bump {
            slot.revision += 1;
        }
        self.get(id)
    }

    // The same for a change made on the workspace as it is shown: it lands on the shown floor.
    fn commit(&mut self, id: &str, change: impl FnOnce(&mut Value) -> Result<()>, bump: bool) -> Result<Value> {
        self.commit_raw(id, |draft| match shown_floor(draft) {
            None => change(draft),
            Some(f) => {
                let mut view = to_view(draft, f);
                change(&mut view)?;
                from_view(draft, f, view);
                Ok(())
            }
        }, bump)
    }

    /// A change of the file itself, floors and all, against the current state.
    pub fn mutate_raw(&mut self, id: &str, expected: &str, change: impl FnOnce(&mut Value) -> Result<()>) -> Result<Value> {
        self.assert_current(id, expected)?;
        self.commit_raw(id, change, true)
    }

    /// A change requested by the page: refused unless made against the current state of this workspace.
    pub fn mutate(&mut self, id: &str, expected: &str, change: impl FnOnce(&mut Value) -> Result<()>) -> Result<Value> {
        self.assert_current(id, expected)?;
        self.commit(id, change, true)
    }

    /// In manifest order. A workspace whose file cannot be read is listed as such, not dropped.
    pub fn list(&mut self) -> Result<Vec<Value>> {
        self.entries()?.iter().map(|entry| {
            let id = entry["id"].as_str().ok_or_else(|| store("invalid-workspace-id", None))?;
            match self.get(id) {
                Err(e) if e.code == "read-only" => Ok(json!({ "id": entry["id"], "name": entry["name"], "readOnly": true })),
                other => other,
            }
        }).collect()
    }

    /// Own (owner request 2026-12-29, BUGS #670: "todos começam auto, a não ser os criados por outros terminais"): once per
    /// profile, the terminals from before that rule get it: automatic, but not one another terminal opened (`recruitedBy`;
    /// from before that was kept, one linked to a Maestro). A workspace that cannot be changed is left as it is.
    pub fn start_modes(&mut self) -> Result<()> {
        if self.app_state.get()?.get("terminalModesStarted") == Some(&json!(true)) {
            return Ok(());
        }
        for entry in self.entries()? {
            let Some(id) = entry["id"].as_str() else { continue };
            let changed = self.raw(id).and_then(|w| {
                let mut next = w["workspace"].clone();
                automatic_modes(&mut next);
                for floor in next["floors"].as_array_mut().into_iter().flatten() {
                    automatic_modes(floor);
                }
                if next != w["workspace"] {
                    self.commit_raw(id, |draft| { *draft = next; Ok(()) }, true)?;
                }
                Ok(())
            });
            if let Err(e) = changed {
                eprintln!("the terminals of workspace {id} keep their modes: {e}");
            }
        }
        self.app_state.set(json!({ "terminalModesStarted": true }))?;
        Ok(())
    }

    pub fn active_id(&self) -> Result<Option<String>> {
        let state = self.app_state.get()?;
        let Some(id) = state.get("activeWorkspaceId").and_then(Value::as_str) else { return Ok(None) };
        Ok(self.entries()?.iter().any(|e| e["id"] == id).then(|| id.to_string()))
    }

    /// `input` holds name, icon, color, workingDirectory, locationType; an absent one stays absent.
    pub fn create(&mut self, input: &Value) -> Result<Value> {
        let (id, at) = ((self.new_id)(), (self.now)());
        self.folder(&id)?;
        for sub in FOLDERS {
            std::fs::create_dir_all(owned_path(&self.root, &["workspaces", &id, sub])?)?;
        }
        let mut doc = Map::new();
        doc.insert("id".into(), id.clone().into());
        for key in ["name", "icon", "color", "workingDirectory", "locationType"] {
            if let Some(v) = input.get(key) {
                doc.insert(key.into(), v.clone());
            }
        }
        let Value::Object(rest) = json!({ "createdAt": at, "lastOpenedAt": at, "isPinned": false, "canvasOrigin": [0, 0], "canvasZoom": 1,
            "nodes": [], "connections": [], "noteConnections": [], "noteToNoteConnections": [], "portalConnections": [], "portalToPortalConnections": [], "drawings": [] }) else { unreachable!() };
        doc.extend(rest);
        // The file first: a crash in between leaves an unlisted folder, never a listed workspace without a file.
        let saved = self.document(&id)?.set(Value::Object(doc))?;
        self.loaded.insert(id.clone(), Slot { payload: Value::Object(saved), revision: 0 });
        let mut entry = Map::new();
        entry.insert("id".into(), id.clone().into());
        if let Some(name) = input.get("name") {
            entry.insert("name".into(), name.clone());
        }
        entry.insert("path".into(), format!("workspaces/{id}").into());
        let mut all = self.entries()?;
        all.push(Value::Object(entry));
        self.manifest.set(json!({ "workspaces": all }))?;
        self.get(&id)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<Value> {
        let result = self.commit(id, |d| {
            d["name"] = name.into();
            Ok(())
        }, true)?;
        let entries: Vec<Value> = self.entries()?.into_iter().map(|mut e| {
            if e["id"] == id {
                e["name"] = name.into();
            }
            e
        }).collect();
        self.manifest.set(json!({ "workspaces": entries }))?;
        Ok(result)
    }

    pub fn switch_to(&mut self, id: &str) -> Result<Value> {
        let result = self.get(id)?;
        self.app_state.set(json!({ "activeWorkspaceId": id }))?;
        Ok(result)
    }

    /// The IDE chosen for this workspace, by the name the chooser shows. No card changes.
    pub fn set_preferred_ide(&mut self, id: &str, name: &str) -> Result<()> {
        self.commit(id, |d| {
            d["preferredIDE"] = name.into();
            Ok(())
        }, false)?;
        Ok(())
    }

    // simple: Own (owner request 2026-11-19): the mode and the tabs and splits of the view without the canvas (app
    // simple/), kept with the workspace as its own key. No card changes, so the generation stays, as for the camera.
    pub fn set_simple_view(&mut self, id: &str, view: &Value) -> Result<()> {
        if !view.is_object() {
            return Err(store("invalid-simple-view", None));
        }
        self.commit(id, |d| {
            d["simpleView"] = view.clone();
            Ok(())
        }, false)?;
        Ok(())
    }

    /// Where the canvas is looked at. No card changes, so the generation stays.
    pub fn set_camera(&mut self, id: &str, origin: &Value, zoom: &Value) -> Result<()> {
        let (x, y, z) = (origin.get("x").and_then(Value::as_f64), origin.get("y").and_then(Value::as_f64), zoom.as_f64());
        if x.is_none() || y.is_none() || z.is_none_or(|z| !(0.1..=8.0).contains(&z)) {
            return Err(store("invalid-camera", None));
        }
        self.commit(id, |d| {
            d["canvasOrigin"] = json!([origin["x"], origin["y"]]);
            d["canvasZoom"] = zoom.clone();
            Ok(())
        }, false)?;
        Ok(())
    }

    /// Checks the folder is an owned path before anything changes, unlists, then removes that folder.
    pub fn remove(&mut self, id: &str) -> Result<()> {
        let target = self.folder(id)?;
        self.load(id)?;
        let rest: Vec<Value> = self.entries()?.into_iter().filter(|e| e["id"] != id).collect();
        self.manifest.set(json!({ "workspaces": rest }))?;
        if self.app_state.get()?.get("activeWorkspaceId").is_some_and(|a| a == id) {
            let next = rest.first().and_then(|e| e.get("id")).cloned().unwrap_or(Value::Null);
            self.app_state.set(json!({ "activeWorkspaceId": next }))?;
        }
        let slot = self.loaded.get_mut(id).unwrap();
        slot.payload = Value::Null;
        slot.revision += 1;
        match std::fs::remove_dir_all(&target) {
            Err(e) if !crate::is_enoent(&e) => Err(e.into()),
            _ => Ok(()),
        }
    }

    // ---- notes ----

    /// Where the file of a note is: the managed file, or the place its card says it was moved to.
    pub fn note_location(&mut self, id: &str, file_name: &str) -> Result<PathBuf> {
        self.note_path(id, file_name)
    }

    pub fn read_note(&mut self, id: &str, file_name: &str) -> Result<Option<String>> {
        match std::fs::read(self.note_path(id, file_name)?) {
            Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
            Err(e) if crate::is_enoent(&e) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn write_note(&mut self, id: &str, file_name: &str, text: &str) -> Result<()> {
        write_atomic(&self.note_path(id, file_name)?, text.as_bytes())
    }

    /// The managed file of a note gets another name inside notes/. `commit` stores the new name in the card.
    /// The icon of a workspace (the picture chosen for it when it was made).
    pub fn set_icon(&mut self, id: &str, icon: &str) -> Result<Value> {
        self.commit(id, |d| {
            d["icon"] = icon.into();
            Ok(())
        }, true)
    }

    pub fn rename_note<T>(&mut self, id: &str, file_name: &str, next: &str, commit: impl FnOnce(&mut Self, &Path) -> Result<T>) -> Result<T> {
        let from = self.managed_note(id, file_name)?;
        let to = self.managed_note(id, next)?;
        self.relocate(&from, &to, commit, false)
    }

    /// The managed file of a note goes to `target`, a path outside this app that the person chose.
    pub fn move_note_out<T>(&mut self, id: &str, file_name: &str, target: &str, commit: impl FnOnce(&mut Self, &Path) -> Result<T>) -> Result<T> {
        let from = self.managed_note(id, file_name)?;
        let to = self.external_note(&Value::from(target))?;
        self.relocate(&from, &to, commit, false)
    }

    /// A note that lives outside the app gets a managed file again: a copy in notes/ under `next`. The file outside stays.
    pub fn save_note_in<T>(&mut self, id: &str, file_name: &str, next: &str, commit: impl FnOnce(&mut Self, &Path) -> Result<T>) -> Result<T> {
        let from = self.note_path(id, file_name)?;
        let to = self.managed_note(id, next)?;
        self.relocate(&from, &to, commit, true)
    }

    // The managed file of a note: the file name its node carries, inside notes/ and nowhere else.
    fn managed_note(&mut self, id: &str, file_name: &str) -> Result<PathBuf> {
        self.load(id)?;
        if file_name.is_empty() || utf16_len(file_name) > 255 || file_name == "." || file_name == ".."
            || file_name.chars().any(|c| "\\/:*?\"<>|".contains(c) || c < '\u{20}') {
            return Err(store("invalid-note-name", None));
        }
        owned_path(&self.root, &["workspaces", id, "notes", file_name])
    }

    // A note is addressed by the file name its node carries: the managed file, unless the card of that
    // name says it was moved out; then the path that card stores.
    // ponytail: found by file name, so two cards with one name share a file, as they already did inside notes/.
    fn note_path(&mut self, id: &str, file_name: &str) -> Result<PathBuf> {
        let managed = self.managed_note(id, file_name)?;
        let stored = self.payload(id)?;
        let floors = stored["floors"].as_array().into_iter().flatten();
        let external = std::iter::once(stored).chain(floors).flat_map(|f| f["nodes"].as_array().into_iter().flatten())
            .map(|n| &n["content"]["stickyNote"]["_0"])
            .find(|note| note["fileName"] == file_name)
            .map(|note| note["storageMode"]["external"].clone());
        match external {
            Some(ext) if !matches!(ext, Value::Null | Value::Bool(false)) && ext != json!(0) && ext != json!("") => self.external_note(&ext["originalPath"]),
            _ => Ok(managed),
        }
    }

    // A note file outside the folders of this app: an absolute path on a local drive, of a text type,
    // outside the data root, with no link or junction anywhere on the way (the file itself included).
    fn external_note(&self, target: &Value) -> Result<PathBuf> {
        let bad = || store("invalid-note-target", None);
        let t = target.as_str().ok_or_else(bad)?;
        let ext = Path::new(t).extension().map(|e| e.to_string_lossy().to_lowercase());
        if utf16_len(t) > 4096 || !js_absolute(t) || t.starts_with(['\\', '/']) && t[1..].starts_with(['\\', '/'])
            || t.chars().any(|c| c < '\u{20}') || !ext.is_some_and(|e| NOTE_TYPES.contains(&e.as_str())) {
            return Err(bad());
        }
        let resolved = crate::resolve(Path::new(t))?;
        if crate::below(&self.root, &resolved).is_some_and(|rel| !rel.first().is_some_and(|p| p.starts_with(".."))) {
            return Err(bad());
        }
        let drive = resolved.ancestors().last().unwrap().to_path_buf();
        owned_path(drive, &[&resolved.to_string_lossy()])
    }

    // Writes the bytes where nothing is (never over a file), runs `commit`, and only after it removes
    // `from`. A failure before the end of `commit` removes the copy made here and leaves `from` as it
    // was. With `keep` the first file is a copy's source: it must be there, and it stays.
    fn relocate<T>(&mut self, from: &Path, to: &Path, commit: impl FnOnce(&mut Self, &Path) -> Result<T>, keep: bool) -> Result<T> {
        let bytes = match std::fs::read(from) {
            Ok(b) => b,
            Err(e) if !crate::is_enoent(&e) => return Err(e.into()),
            Err(_) if keep => return Err(store("note-file-missing", from.display().to_string())),
            Err(_) => Vec::new(), // a managed note never written has no file yet
        };
        let mut file = match std::fs::OpenOptions::new().write(true).create_new(true).open(to) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(store("note-target-exists", to.display().to_string())),
            Err(e) => return Err(e.into()),
        };
        let result = (|| {
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            if std::fs::read(to)? != bytes {
                return Err(store("note-copy-differs", to.display().to_string()));
            }
            commit(self, to)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(to);
            return result;
        }
        // The card already names the copy: a first file that cannot be removed now loses nothing.
        if !keep {
            let _ = std::fs::remove_file(from);
        }
        result
    }

    // ---- conversations of terminals (what desktop/resume/session-resume-source.cjs calls) ----

    pub fn note_terminal_launch(&mut self, terminal_id: &str) -> bool {
        self.launched.insert(terminal_id.into())
    }

    /// What is known about the conversation of a terminal, read without using anything up:
    /// `command` the stored command that resumes it; `running` the command it was resumed with in its
    /// last start; `unresolved` true when it had a conversation that no quit could identify.
    pub fn terminal_resume(&mut self, id: &str, terminal_id: &str) -> Result<Value> {
        let t = terminal_of(self.payload(id)?, terminal_id).cloned().unwrap_or(Value::Null);
        let text = |v: &Value| if v.is_string() { v.clone() } else { Value::Null };
        Ok(json!({ "command": text(&t["resumeCommand"]), "running": text(&t["runningResumeCommand"]), "unresolved": t["resumeUnresolved"] == true }))
    }

    pub fn consume_terminal_resume_command(&mut self, id: &str, terminal_id: &str) -> Result<Option<String>> {
        let Some(command) = terminal_of(self.payload(id)?, terminal_id).and_then(|t| t["resumeCommand"].as_str()).map(str::to_owned) else { return Ok(None) };
        self.commit_raw(id, |d| {
            terminal_mut(d, terminal_id).shift_remove("resumeCommand");
            Ok(())
        }, false)?;
        Ok(Some(command))
    }

    /// The conversation that ran in a terminal when the previous run ended, for its first start in this one. Own (owner
    /// report 2026-12-18, BUGS #621): after a clean quit too: Windows shutting down ends the terminals before the quit
    /// can harvest them, and the quit is still recorded as clean. An agent the person left has it forgotten.
    pub fn crash_resume_command(&mut self, id: &str, terminal_id: &str, first: bool) -> Result<Option<String>> {
        if !first {
            return Ok(None);
        }
        Ok(terminal_of(self.payload(id)?, terminal_id).and_then(|t| t["runningResumeCommand"].as_str()).map(str::to_owned))
    }

    pub fn set_terminal_running_resume_command(&mut self, id: &str, terminal_id: &str, running: Option<&str>) -> Result<()> {
        let Some(t) = terminal_of(self.payload(id)?, terminal_id) else { return Ok(()) };
        let stored = t.get("runningResumeCommand").filter(|v| !v.is_null());
        if stored.map(|v| v.as_str()) == running.map(Some) {
            return Ok(());
        }
        self.commit_raw(id, |d| {
            let target = terminal_mut(d, terminal_id);
            match running {
                None => target.shift_remove("runningResumeCommand"),
                Some(r) => target.insert("runningResumeCommand".into(), r.into()),
            };
            Ok(())
        }, false)?;
        Ok(())
    }

    /// The command harvested for a terminal when the app quits, or None to forget it. True when stored.
    /// A stored command replaces the unresolved mark: the conversation is identified now.
    pub fn set_terminal_resume_command(&mut self, id: &str, terminal_id: &str, command: Option<&str>) -> Result<bool> {
        if let Some(c) = command
            && (c.trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}').is_empty() || utf16_len(c) > 4096 || c.chars().any(|ch| ch < '\u{20}' || ch == '\u{7f}')) {
                return Err(store("invalid-resume-command", None));
            }
        let Some(t) = terminal_of(self.payload(id)?, terminal_id) else { return Ok(false) };
        let stored = t.get("resumeCommand").filter(|v| !v.is_null());
        let same = match (stored, command) {
            (None, None) => true,
            (Some(s), Some(c)) => s == c,
            _ => false,
        };
        if same && !(command.is_some() && t["resumeUnresolved"] == true) {
            return Ok(true);
        }
        self.commit_raw(id, |d| {
            let target = terminal_mut(d, terminal_id);
            match command {
                None => {
                    target.shift_remove("resumeCommand");
                }
                Some(c) => {
                    target.insert("resumeCommand".into(), c.into());
                    target.shift_remove("resumeUnresolved");
                }
            }
            Ok(())
        }, false)?;
        Ok(true)
    }

    /// Marks a terminal whose conversation no quit could identify, or removes the mark. True when stored.
    pub fn set_terminal_resume_unresolved(&mut self, id: &str, terminal_id: &str, unresolved: bool) -> Result<bool> {
        let Some(t) = terminal_of(self.payload(id)?, terminal_id) else { return Ok(false) };
        if (t["resumeUnresolved"] == true) == unresolved {
            return Ok(true);
        }
        self.commit_raw(id, |d| {
            let target = terminal_mut(d, terminal_id);
            if unresolved {
                target.insert("resumeUnresolved".into(), true.into());
            } else {
                target.shift_remove("resumeUnresolved");
            }
            Ok(())
        }, false)?;
        Ok(true)
    }

    /// The files of the root were replaced (backup restored, all data deleted): every workspace is
    /// read again on its next use, under a new generation.
    pub fn reload(&mut self) {
        for slot in self.loaded.values_mut() {
            slot.payload = Value::Null;
            slot.revision += 1;
        }
    }

    pub fn mark_clean_shutdown(&self) -> Result<()> {
        self.app_state.set(json!({ "cleanShutdown": true }))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::open_root;
    use crate::testutil::*;

    const W: &str = "c8b9a939-eb13-4adc-afc3-3d2ea1b62f73";
    const OTHER: &str = "005e4a3e-b163-4de3-b0b0-c6fad326b2fa";
    const T1: &str = "11111111-1111-4111-8111-111111111111";
    const T2: &str = "22222222-2222-4222-8222-222222222222";
    const N1: &str = "33333333-3333-4333-8333-333333333333";
    const AT: &str = "2026-11-15T10:00:00.000Z";

    fn input() -> Value {
        json!({ "name": "Projeto", "icon": "terminal", "color": "purple", "workingDirectory": "C:\\work", "locationType": "local" })
    }
    fn rope() -> Value {
        (0..21).map(|i| json!([i * 10, i * 5])).collect()
    }
    fn terminal(id: &str, extra: Value) -> Value {
        let mut fields = json!({ "id": id, "name": "Shell", "agentType": "genericShell", "command": "", "color": "purple", "fontSize": 13, "isManager": false, "isUnloaded": false,
            "chatThreads": ["a"], "activeChatThread": 0, "scrollbackFile": format!("{id}.log"), "scrollbackLineCount": 12, "shellPath": "powershell.exe", "status": "idle",
            "workingDirectory": "C:\\work", "futureTerminalField": { "keep": true } });
        fields.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        json!({ "id": id, "zIndex": 2, "isLocked": false, "isRedacted": false, "createdAt": AT, "lastModifiedAt": AT, "frame": [[320, 40], [640, 440]],
            "content": { "terminal": { "_0": fields } } })
    }
    // Synthetic document in the shape of the sampled workspace.json, plus fields this code does not know.
    fn fixture() -> Value {
        json!({ "schemaVersion": 2, "type": "workspace", "futureEnvelopeField": "kept", "payload": {
            "id": W, "name": "Amostra", "icon": "terminal", "color": "purple", "createdAt": AT, "lastOpenedAt": AT, "isPinned": false, "locationType": "local",
            "workingDirectory": "C:\\work", "canvasOrigin": [120, -72], "canvasZoom": 1.1, "futurePayloadField": [1, 2, 3],
            "nodes": [
                { "id": N1, "zIndex": 1, "isLocked": false, "isRedacted": false, "createdAt": AT, "lastModifiedAt": AT, "frame": [[30, 40], [260, 220]],
                  "content": { "stickyNote": { "_0": { "color": "yellow", "fileName": "orkestri-local-core.md", "fontSize": 14, "hasCustomName": false, "isContentLocked": false,
                    "isPreviewing": true, "storageMode": { "managed": {} } } } } },
                terminal(T1, json!({ "resumeCommand": "codex resume 12345678-abcd" })), terminal(T2, json!({})),
            ],
            "connections": [{ "id": "c1", "createdAt": AT, "terminalIdA": T1, "terminalIdB": T2, "ropePoints": rope() }],
            "noteConnections": [{ "id": "nc1", "createdAt": AT, "noteNodeId": N1, "terminalId": T1, "ropePoints": rope() }],
            "noteToNoteConnections": [{ "id": "nn1", "createdAt": AT, "opaque": { "a": N1, "b": N1 } }],
            "drawings": [{ "id": "d1", "opaque": [[0, 0], [4, 4]] }],
        } })
    }

    fn seeded(clean_shutdown: Option<bool>) -> Tmp {
        let t = Tmp::new("ork-workspaces-");
        let dir = t.path();
        for name in FOLDERS {
            std::fs::create_dir_all(dir.join("workspaces").join(W).join(name)).unwrap();
        }
        std::fs::write(dir.join("workspaces").join(W).join("workspace.json"), fixture().to_string()).unwrap();
        std::fs::write(dir.join("workspaces").join(W).join("notes").join("orkestri-local-core.md"), "synthetic note").unwrap();
        std::fs::write(dir.join("manifest.json"), json!({ "schemaVersion": 1, "app": "kept", "workspaces": [{ "id": W, "name": "Amostra", "path": format!("workspaces/{W}") }] }).to_string()).unwrap();
        if let Some(c) = clean_shutdown {
            std::fs::write(dir.join("app-state.json"), json!({ "schemaVersion": 1, "type": "appState", "payload": { "cleanShutdown": c } }).to_string()).unwrap();
        }
        t
    }
    // One "run" of the app on a root; dropping it without `close(true)` is a crash.
    fn run(dir: &Path) -> (Root, Workspaces) {
        let root = open_root(dir.to_str().unwrap(), Map::new()).unwrap();
        let store = Workspaces::open(&root).unwrap();
        (root, store)
    }
    fn fixed(store: &mut Workspaces, ids: &[&str]) {
        let mut ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
        store.now = Box::new(|| AT.into());
        store.new_id = Box::new(move || ids.remove(0));
    }
    fn close((mut root, store): (Root, Workspaces), clean: bool) {
        if clean {
            store.mark_clean_shutdown().unwrap();
        }
        root.release();
    }
    fn disk(dir: &Path, id: &str) -> Value {
        json(dir.join("workspaces").join(id).join("workspace.json"))
    }
    fn err<T: std::fmt::Debug>(r: Result<T>) -> String {
        r.unwrap_err().code
    }
    fn generation_of(v: &Value) -> String {
        v["generation"].as_str().unwrap().to_string()
    }
    fn ok(_: &mut Value) -> Result<()> {
        Ok(())
    }

    #[test]
    fn create_rename_switch_and_delete_persist_and_are_restored_by_a_new_instance() {
        let t = Tmp::new("ork-workspaces-");
        let dir = t.path();
        let (first_root, mut first) = run(dir);
        fixed(&mut first, &["aaaaaaaa-0000-4000-8000-000000000001", "aaaaaaaa-0000-4000-8000-000000000002"]);
        assert!(first.list().unwrap().is_empty());
        let a = first.create(&input()).unwrap()["workspace"].clone();
        let mut second_input = input();
        second_input["name"] = "Segundo".into();
        let b = first.create(&second_input).unwrap()["workspace"].clone();
        let (a_id, b_id) = (a["id"].as_str().unwrap(), b["id"].as_str().unwrap());
        assert_eq!(a_id, "aaaaaaaa-0000-4000-8000-000000000001");
        assert_eq!(names(dir.join("workspaces").join(a_id)), ["files", "notes", "snapshots", "terminals", "workspace.json"]);
        assert_eq!((&disk(dir, a_id)["schemaVersion"], &disk(dir, a_id)["type"]), (&json!(2), &json!("workspace")));
        assert_eq!(Value::Object(first_root.manifest.get().unwrap())["workspaces"],
            json!([{ "id": a_id, "name": "Projeto", "path": format!("workspaces/{a_id}") }, { "id": b_id, "name": "Segundo", "path": format!("workspaces/{b_id}") }]));
        first.rename(b_id, "Renomeado").unwrap();
        first.set_icon(b_id, "picture:x.png").unwrap();
        first.switch_to(b_id).unwrap();
        first.remove(a_id).unwrap();
        close((first_root, first), false);

        let (root, mut second) = run(dir);
        let listed: Vec<(Value, Value)> = second.list().unwrap().iter().map(|i| (i["workspace"]["id"].clone(), i["workspace"]["name"].clone())).collect();
        assert_eq!(listed, [(json!(b_id), json!("Renomeado"))]);
        assert_eq!(second.active_id().unwrap().as_deref(), Some(b_id));
        assert_eq!(root.manifest.get().unwrap()["workspaces"][0]["name"], "Renomeado");
        let mut renamed = b.clone();
        renamed["name"] = "Renomeado".into();
        renamed["icon"] = "picture:x.png".into();
        assert_eq!(second.get(b_id).unwrap()["workspace"], renamed);
        assert!(!dir.join("workspaces").join(a_id).exists());
        second.remove(b_id).unwrap();
        assert_eq!(second.active_id().unwrap(), None);
        assert!(second.list().unwrap().is_empty());
    }

    #[test]
    fn nodes_the_three_connection_kinds_drawings_and_unknown_fields_survive_a_write_unchanged() {
        let t = seeded(None);
        let dir = t.path();
        let first = run(dir);
        let (root, mut store) = first;
        let before = store.get(W).unwrap();
        assert_eq!(before["workspace"], fixture()["payload"]);
        store.mutate(W, &generation_of(&before), |d| {
            d["canvasZoom"] = json!(1.5);
            Ok(())
        }).unwrap();
        let mut expected = fixture();
        expected["payload"]["canvasZoom"] = json!(1.5);
        assert_eq!(disk(dir, W), expected);
        // Byte-for-byte: the envelope keeps its key order and the layout of JSON.stringify(_, null, 2).
        assert_eq!(read(dir.join("workspaces").join(W).join("workspace.json")), format!("{}\n", crate::pretty(&expected)));
        close((root, store), false);
        assert_eq!(run(dir).1.get(W).unwrap()["workspace"], expected["payload"]);
    }

    #[test]
    fn a_note_keeps_the_file_name_its_node_carries_and_stays_inside_the_notes_folder() {
        let t = seeded(None);
        let dir = t.path();
        let (_root, mut store) = run(dir);
        assert_eq!(store.read_note(W, "orkestri-local-core.md").unwrap().as_deref(), Some("synthetic note"));
        store.write_note(W, "orkestri-local-core.md", "edited note").unwrap();
        assert_eq!(read(dir.join("workspaces").join(W).join("notes").join("orkestri-local-core.md")), "edited note");
        assert_eq!(names(dir.join("workspaces").join(W).join("notes")), ["orkestri-local-core.md"]);
        assert_eq!(store.get(W).unwrap()["workspace"]["nodes"][0]["content"]["stickyNote"]["_0"]["fileName"], "orkestri-local-core.md");
        assert_eq!(store.read_note(W, "absent.md").unwrap(), None);
        for name in ["../workspace.json", "..", "sub/note.md", "C:evil.md", ""] {
            assert_eq!(err(store.write_note(W, name, "x")), "invalid-note-name", "{name}");
        }
        assert_eq!(disk(dir, W), fixture());
    }

    // BUGS #670: once, every terminal turns automatic but the ones another terminal opened; a mode chosen later stays.
    #[test]
    fn terminals_from_before_the_modes_start_automatic_once_except_recruits() {
        let t = seeded(None);
        let (root, mut store) = run(&t.0);
        let g = generation_of(&store.raw(W).unwrap());
        let node = |id: &str, more: Value| {
            let mut fields = json!({ "id": id, "isManager": false });
            fields.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            json!({ "id": id, "content": { "terminal": { "_0": fields } } })
        };
        store.mutate_raw(W, &g, |d| {
            d["nodes"] = json!([node("lead", json!({ "isManager": true })), node("old recruit", json!({})), node("recruit", json!({ "recruitedBy": "gone" })), node("mine", json!({})),
                { "id": "note", "content": { "stickyNote": { "_0": { "name": "n" } } } }]);
            d["connections"] = json!([{ "terminalIdA": "lead", "terminalIdB": "old recruit" }, { "terminalIdA": "mine", "terminalIdB": "recruit" }]);
            d["floors"] = json!([{ "id": "f", "nodes": [node("upstairs", json!({}))] }]);
            Ok(())
        }).unwrap();
        let modes = |w: &Value| w["nodes"].as_array().unwrap().iter().map(|n| n["content"]["terminal"]["_0"]["isManager"].clone()).collect::<Vec<_>>();
        store.start_modes().unwrap();
        let w = store.raw(W).unwrap()["workspace"].clone();
        assert_eq!(modes(&w), [json!(true), json!(false), json!(false), json!(true), Value::Null]);
        assert_eq!(modes(&w["floors"][0]), [json!(true)]);
        assert!(w["nodes"][4]["content"]["stickyNote"]["_0"].get("isManager").is_none());
        let g = generation_of(&store.raw(W).unwrap());
        store.mutate_raw(W, &g, |d| { d["nodes"][3]["content"]["terminal"]["_0"]["isManager"] = json!(false); Ok(()) }).unwrap();
        close((root, store), true);
        let (_root, mut store) = run(&t.0);
        store.start_modes().unwrap();
        assert_eq!(modes(&store.raw(W).unwrap()["workspace"])[3], false, "a mode the person chose since stays");
    }

    #[test]
    fn a_change_made_against_an_outdated_state_or_another_workspace_is_rejected_as_stale() {
        let t = seeded(None);
        let dir = t.path();
        let (_root, mut store) = run(dir);
        fixed(&mut store, &[OTHER]);
        let other = store.create(&input()).unwrap();
        let before = store.get(W).unwrap();
        let zoom = |z: f64| move |d: &mut Value| {
            d["canvasZoom"] = json!(z);
            Ok(())
        };
        let after = store.mutate(W, &generation_of(&before), zoom(2.0)).unwrap();
        assert_ne!(generation_of(&after), generation_of(&before));
        let committed = std::fs::read(dir.join("workspaces").join(W).join("workspace.json")).unwrap();
        assert_eq!(err(store.mutate(W, &generation_of(&before), zoom(3.0))), "stale");
        assert_eq!(err(store.mutate(W, &generation_of(&other), zoom(3.0))), "stale");
        assert_eq!(err(store.mutate(OTHER, &generation_of(&after), |d| {
            d["name"] = "Hijacked".into();
            Ok(())
        })), "stale");
        assert_eq!(err(store.assert_current(W, &generation_of(&before))), "stale");
        assert_eq!(std::fs::read(dir.join("workspaces").join(W).join("workspace.json")).unwrap(), committed);
        assert_eq!(disk(dir, OTHER)["payload"]["name"], "Projeto");
        assert!(store.assert_current(W, &generation_of(&after)).is_ok());
        assert_eq!(store.mutate(W, &generation_of(&after), zoom(4.0)).unwrap()["workspace"]["canvasZoom"].as_f64(), Some(4.0));
    }

    #[test]
    fn an_unreadable_workspace_is_listed_as_read_only_refuses_changes_and_keeps_its_bytes_ids_cannot_leave_the_root() {
        let t = seeded(None);
        let dir = t.path();
        let file = dir.join("workspaces").join(W).join("workspace.json");
        let broken = r#"{"schemaVersion":2,"type":"workspace","payload":{"nod"#;
        std::fs::write(&file, broken).unwrap();
        let (_root, mut store) = run(dir);
        assert_eq!(store.list().unwrap(), [json!({ "id": W, "name": "Amostra", "readOnly": true })]);
        assert_eq!(err(store.mutate(W, &format!("{W}@0"), |d| {
            d["name"] = "x".into();
            Ok(())
        })), "read-only");
        assert_eq!(err(store.rename(W, "x")), "read-only");
        assert_eq!(read(&file), broken);
        assert_eq!(err(store.remove("..")), "invalid-workspace-id");
        assert_eq!(err(store.get("../../etc")), "invalid-workspace-id");
        assert_eq!(err(store.get(OTHER)), "unknown-workspace");
        assert!(dir.join("workspaces").join(W).exists());
    }

    // What desktop/resume/session-resume-source.cjs `launchResume` does with the store, with the
    // preference resumeSessionsOnRelaunch on and the merge of core/resume.cjs for these commands.
    fn launch_resume(store: &mut Workspaces, workspace: &str, id: &str, original: Option<&str>, consume: bool) -> Option<String> {
        let first = store.note_terminal_launch(id);
        let (mut command, mut running) = (original.map(str::to_owned), None);
        let consumed = if consume { store.consume_terminal_resume_command(workspace, id).unwrap() } else { None };
        let hint = match consumed {
            Some(h) => Some(h),
            None => store.crash_resume_command(workspace, id, first).unwrap(),
        };
        if let Some(hint) = hint {
            let program = hint.split(' ').next().unwrap().to_string();
            let base = original.filter(|o| !o.trim().is_empty()).map(str::to_owned)
                .or_else(|| match program.as_str() { "codex" => Some("codex --no-daemon".into()), "claude" => Some("claude".into()), _ => None });
            if let Some(base) = base {
                let rest = &base[program.len()..];
                command = Some(format!("{hint}{rest}"));
                running = Some(hint);
            }
        }
        store.set_terminal_running_resume_command(workspace, id, running.as_deref()).unwrap();
        command
    }
    fn stored(dir: &Path, id: &str) -> Value {
        let d = disk(dir, W);
        d["payload"]["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap()["content"]["terminal"]["_0"].clone()
    }

    #[test]
    fn the_stored_conversation_is_resumed_once_after_a_clean_quit_through_the_real_resume_glue() {
        let t = seeded(Some(true));
        let dir = t.path();
        let (root, mut store) = run(dir);
        assert_eq!(launch_resume(&mut store, W, T1, None, true).as_deref(), Some("codex resume 12345678-abcd --no-daemon"));
        assert_eq!(stored(dir, T1).get("resumeCommand"), None);
        assert_eq!(stored(dir, T1)["runningResumeCommand"], "codex resume 12345678-abcd");
        assert_eq!(stored(dir, T1)["futureTerminalField"]["keep"], true);
        assert_eq!(store.consume_terminal_resume_command(W, T1).unwrap(), None);
        assert_eq!(launch_resume(&mut store, W, T2, None, true), None);
        assert_eq!(stored(dir, T2).get("runningResumeCommand"), None);
        close((root, store), true);
        // BUGS #621: a clean quit that harvested nothing (Windows shut down): what was running is resumed.
        let (root, mut next) = run(dir);
        assert_eq!(launch_resume(&mut next, W, T1, None, true).as_deref(), Some("codex resume 12345678-abcd --no-daemon"));
        // Forgotten (the agent was left), nothing is.
        next.set_terminal_running_resume_command(W, T1, None).unwrap();
        close((root, next), true);
        let (_root, mut last) = run(dir);
        assert_eq!(launch_resume(&mut last, W, T1, None, true), None);
    }

    #[test]
    fn after_a_crash_the_first_launch_of_a_terminal_resumes_the_conversation_that_was_running() {
        let t = seeded(Some(true));
        let dir = t.path();
        let (root, mut crashed) = run(dir);
        assert_eq!(launch_resume(&mut crashed, W, T1, None, true).as_deref(), Some("codex resume 12345678-abcd --no-daemon"));
        close((root, crashed), false);
        let (_root, mut store) = run(dir);
        assert_eq!(store.crash_resume_command(W, T2, true).unwrap(), None);
        assert_eq!(launch_resume(&mut store, W, T1, None, true).as_deref(), Some("codex resume 12345678-abcd --no-daemon"));
        assert!(!store.note_terminal_launch(T1));
        assert_eq!(store.crash_resume_command(W, T1, false).unwrap(), None);
        assert_eq!(stored(dir, T1)["runningResumeCommand"], "codex resume 12345678-abcd");
    }

    #[test]
    fn a_harvested_command_is_stored_for_its_terminal_only_replaces_the_previous_one_and_can_be_forgotten() {
        let t = seeded(Some(true));
        let dir = t.path();
        let (_root, mut store) = run(dir);
        assert!(store.set_terminal_resume_command(W, T2, Some("claude --resume abcdef12-3456")).unwrap());
        assert_eq!(stored(dir, T2)["resumeCommand"], "claude --resume abcdef12-3456");
        assert_eq!(stored(dir, T1)["resumeCommand"], "codex resume 12345678-abcd");
        assert_eq!(stored(dir, T2)["futureTerminalField"]["keep"], true);
        assert!(store.set_terminal_resume_command(W, T1, Some("codex resume 99999999-ffff")).unwrap());
        assert_eq!(stored(dir, T1)["resumeCommand"], "codex resume 99999999-ffff");
        assert!(store.set_terminal_resume_command(W, T1, None).unwrap());
        assert_eq!(stored(dir, T1).get("resumeCommand"), None);
        assert!(!store.set_terminal_resume_command(W, N1, Some("codex resume 12345678-abcd")).unwrap(), "a note is not a terminal");
        let long = "x".repeat(4097);
        for bad in ["", "   ", "two\nlines", long.as_str()] {
            assert_eq!(err(store.set_terminal_resume_command(W, T1, Some(bad))), "invalid-resume-command");
        }
        assert_eq!(stored(dir, T1).get("resumeCommand"), None);
    }

    #[test]
    fn what_is_known_about_a_conversation_is_read_without_being_used_up_and_an_unresolved_terminal_stays_marked_until_a_command_is_stored() {
        let t = seeded(Some(true));
        let dir = t.path();
        let (_root, mut store) = run(dir);
        let known = json!({ "command": "codex resume 12345678-abcd", "running": null, "unresolved": false });
        assert_eq!(store.terminal_resume(W, T1).unwrap(), known);
        assert_eq!(store.terminal_resume(W, T1).unwrap(), known, "reading it uses nothing up");
        assert_eq!(stored(dir, T1)["resumeCommand"], "codex resume 12345678-abcd");
        assert_eq!(store.terminal_resume(W, T2).unwrap(), json!({ "command": null, "running": null, "unresolved": false }));
        assert_eq!(store.terminal_resume(W, N1).unwrap(), json!({ "command": null, "running": null, "unresolved": false }), "a note has no conversation");

        store.set_terminal_running_resume_command(W, T2, Some("claude --resume abcdef12-3456")).unwrap();
        assert!(store.set_terminal_resume_unresolved(W, T2, true).unwrap());
        assert_eq!(store.terminal_resume(W, T2).unwrap(), json!({ "command": null, "running": "claude --resume abcdef12-3456", "unresolved": true }));
        assert_eq!(stored(dir, T2)["resumeUnresolved"], true);
        assert_eq!(stored(dir, T2)["futureTerminalField"]["keep"], true);
        assert!(store.set_terminal_resume_unresolved(W, T2, false).unwrap());
        assert_eq!(stored(dir, T2).get("resumeUnresolved"), None);
        assert!(!store.set_terminal_resume_unresolved(W, N1, true).unwrap(), "a note is not a terminal");

        // A stored command replaces the mark, also when that very command was already stored.
        store.set_terminal_resume_unresolved(W, T1, true).unwrap();
        assert!(store.set_terminal_resume_command(W, T1, Some("codex resume 12345678-abcd")).unwrap());
        assert_eq!((stored(dir, T1)["resumeCommand"].clone(), stored(dir, T1).get("resumeUnresolved")), (json!("codex resume 12345678-abcd"), None));
        // Forgetting a command does not remove a mark.
        store.set_terminal_resume_unresolved(W, T2, true).unwrap();
        store.set_terminal_resume_command(W, T2, None).unwrap();
        assert_eq!(stored(dir, T2)["resumeUnresolved"], true);
    }

    // A junction already present under the data root must not move a read, a write or a delete outside it.
    fn probe(t: &Tmp) -> (PathBuf, Root, Workspaces) {
        let dir = t.path().join("root");
        let (root, mut store) = run(&dir);
        fixed(&mut store, &["w1"]);
        store.create(&json!({ "name": "w", "icon": "x", "color": "c", "workingDirectory": t.path(), "locationType": "local" })).unwrap();
        store.switch_to("w1").unwrap();
        (dir, root, store)
    }
    const LINKED: &str = crate::owned_path::LINKED;

    #[test]
    fn a_junction_in_place_of_notes_moves_no_note_read_or_write_outside_the_root() {
        let t = Tmp::new("ork-links-");
        let base = t.path();
        let (dir, _root, mut store) = probe(&t);
        let notes = dir.join("workspaces").join("w1").join("notes");
        let outside = base.join("outside");
        // Baseline: with the real folder the same calls work.
        store.write_note("w1", "own.md", "inside").unwrap();
        assert_eq!(store.read_note("w1", "own.md").unwrap().as_deref(), Some("inside"));
        std::fs::remove_dir_all(&notes).unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("secret.md"), "OUTSIDE-SECRET").unwrap();
        std::fs::write(outside.join("sentinel.txt"), "must survive").unwrap();
        junction(&outside, &notes);
        assert_eq!(err(store.read_note("w1", "secret.md")), LINKED);
        assert_eq!(err(store.write_note("w1", "planted.md", "WRITTEN-THROUGH-JUNCTION")), LINKED);
        assert_eq!(err(store.write_note("w1", "secret.md", "OVERWRITTEN")), LINKED);
        assert_eq!(names(&outside), ["secret.md", "sentinel.txt"]);
        assert_eq!(read(outside.join("secret.md")), "OUTSIDE-SECRET");
        // Removing the workspace unlinks the junction and leaves what it pointed to.
        store.remove("w1").unwrap();
        assert!(!dir.join("workspaces").join("w1").exists());
        assert_eq!(names(&outside), ["secret.md", "sentinel.txt"]);
    }

    #[test]
    fn a_junction_in_place_of_workspaces_makes_delete_and_write_refuse_before_anything_changes() {
        // Baseline: on a real folder the same delete removes the workspace and unlists it.
        let plain_t = Tmp::new("ork-links-");
        let (plain_dir, plain_root, mut plain) = probe(&plain_t);
        plain.remove("w1").unwrap();
        assert!(!plain_dir.join("workspaces").join("w1").exists());
        assert_eq!(plain_root.manifest.get().unwrap()["workspaces"], json!([]));

        let t = Tmp::new("ork-links-");
        let base = t.path();
        let (dir, root, mut store) = probe(&t);
        let outside = base.join("outside-ws");
        let loaded = store.get("w1").unwrap();
        std::fs::rename(dir.join("workspaces"), &outside).unwrap();
        junction(&outside, &dir.join("workspaces"));
        std::fs::write(outside.join("w1").join("notes").join("sentinel.md"), "outside data").unwrap();
        let document = std::fs::read(outside.join("w1").join("workspace.json")).unwrap();
        let manifest = std::fs::read(dir.join("manifest.json")).unwrap();
        let app_state = std::fs::read(dir.join("app-state.json")).unwrap();

        assert_eq!(err(store.remove("w1")), LINKED);
        assert_eq!(names(outside.join("w1")), ["files", "notes", "snapshots", "terminals", "workspace.json"]);
        assert_eq!(read(outside.join("w1").join("notes").join("sentinel.md")), "outside data");
        assert_eq!(std::fs::read(dir.join("manifest.json")).unwrap(), manifest);
        assert_eq!(std::fs::read(dir.join("app-state.json")).unwrap(), app_state);
        assert_eq!(root.manifest.get().unwrap()["workspaces"][0]["id"], "w1");
        assert_eq!(store.active_id().unwrap().as_deref(), Some("w1"));

        assert_eq!(err(store.mutate("w1", &generation_of(&loaded), |d| {
            d["name"] = "through the link".into();
            Ok(())
        })), LINKED);
        assert_eq!(err(store.rename("w1", "through the link")), LINKED);
        assert_eq!(err(store.read_note("w1", "sentinel.md")), LINKED);
        store.new_id = Box::new(|| "w2".into());
        assert_eq!(err(store.create(&json!({ "name": "n", "icon": "x", "color": "c", "workingDirectory": base, "locationType": "local" }))), LINKED);
        assert_eq!(std::fs::read(outside.join("w1").join("workspace.json")).unwrap(), document);
        assert_eq!(names(&outside), ["w1"]);
    }

    #[test]
    fn a_junction_in_place_of_a_workspace_folder_or_of_a_note_file_is_refused_the_same_way() {
        let t = Tmp::new("ork-links-");
        let base = t.path();
        let (dir, _root, mut store) = probe(&t);
        let outside = base.join("outside-leaf");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("kept.txt"), "kept").unwrap();
        junction(&outside, &dir.join("workspaces").join("w1").join("notes").join("linked.md"));
        assert_eq!(err(store.write_note("w1", "linked.md", "x")), LINKED);
        assert_eq!(err(store.read_note("w1", "linked.md")), LINKED);
        // Baseline: its neighbour in the same folder is an ordinary note.
        store.write_note("w1", "plain.md", "x").unwrap();
        assert_eq!(store.read_note("w1", "plain.md").unwrap().as_deref(), Some("x"));

        let (folder, moved) = (dir.join("workspaces").join("w1"), base.join("moved-w1"));
        let manifest = std::fs::read(dir.join("manifest.json")).unwrap();
        std::fs::rename(&folder, &moved).unwrap();
        junction(&moved, &folder);
        assert_eq!(err(store.remove("w1")), LINKED);
        assert_eq!(err(store.write_note("w1", "plain.md", "y")), LINKED);
        assert_eq!(read(moved.join("notes").join("plain.md")), "x");
        assert!(moved.join("workspace.json").exists());
        assert_eq!(std::fs::read(dir.join("manifest.json")).unwrap(), manifest);
        assert_eq!(names(&outside), ["kept.txt"]);
    }

    #[test]
    fn the_view_of_a_canvas_is_stored_without_making_a_prepared_change_stale() {
        let t = seeded(None);
        let dir = t.path();
        let (_root, mut store) = run(dir);
        let before = generation_of(&store.get(W).unwrap());
        store.set_camera(W, &json!({ "x": 300, "y": -40 }), &json!(1.5)).unwrap();
        assert_eq!((&disk(dir, W)["payload"]["canvasOrigin"], &disk(dir, W)["payload"]["canvasZoom"]), (&json!([300, -40]), &json!(1.5)));
        assert_eq!(generation_of(&store.get(W).unwrap()), before);
        assert_eq!(disk(dir, W)["payload"]["futurePayloadField"], json!([1, 2, 3]));
        for (origin, zoom) in [(json!({ "x": null, "y": 0 }), json!(1)), (json!({ "x": 0, "y": 0 }), json!(0)), (json!({ "x": 0 }), json!(1)), (json!({ "x": 0, "y": 0 }), json!(99))] {
            assert_eq!(err(store.set_camera(W, &origin, &zoom)), "invalid-camera");
        }
        assert_eq!((&disk(dir, W)["payload"]["canvasOrigin"], &disk(dir, W)["payload"]["canvasZoom"]), (&json!([300, -40]), &json!(1.5)));
    }

    // simple: the simple view's mode and layout are kept with the workspace like its camera: no stale change.
    #[test]
    fn the_simple_view_is_stored_without_making_a_prepared_change_stale() {
        let t = seeded(None);
        let dir = t.path();
        let (_root, mut store) = run(dir);
        let before = generation_of(&store.get(W).unwrap());
        let view = json!({ "mode": "simple", "tabs": ["a", "b"], "panes": ["b"], "focus": 0 });
        store.set_simple_view(W, &view).unwrap();
        assert_eq!(disk(dir, W)["payload"]["simpleView"], view);
        assert_eq!(generation_of(&store.get(W).unwrap()), before);
        assert_eq!(err(store.set_simple_view(W, &json!("simple"))), "invalid-simple-view");
        assert_eq!(disk(dir, W)["payload"]["simpleView"], view);
    }

    #[test]
    fn after_its_files_are_replaced_a_workspace_is_read_again_and_an_older_generation_is_stale() {
        let t = Tmp::new("ork-workspaces-");
        let dir = t.path();
        let (_root, mut store) = run(dir);
        let created = store.create(&input()).unwrap();
        let (id, generation) = (created["workspace"]["id"].as_str().unwrap().to_string(), generation_of(&created));
        let file = dir.join("workspaces").join(&id).join("workspace.json");
        let mut on_disk = json(&file);
        on_disk["payload"]["name"] = "Restored".into();
        std::fs::write(&file, on_disk.to_string()).unwrap();
        assert_eq!(store.get(&id).unwrap()["workspace"]["name"], "Projeto"); // still the loaded state
        store.reload();
        let again = store.get(&id).unwrap();
        assert_eq!(again["workspace"]["name"], "Restored");
        assert_ne!(generation_of(&again), generation);
        assert_eq!(err(store.assert_current(&id, &generation)), "stale");
        store.remove(&id).unwrap();
        assert_eq!(err(store.get(&id)), "unknown-workspace");
    }

    #[test]
    fn the_reference_file_with_a_floor_is_shown_left_and_written_back_byte_for_byte() {
        // desktop/fixtures: a workspace.json the measured app wrote itself, floors and all.
        let fixture = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/workspace-with-floors.reference.json")).unwrap();
        let t = Tmp::new("ork-workspaces-");
        let dir = t.path();
        let id = "c8b9a939-eb13-4adc-afc3-3d2ea1b62f73";
        let doc: Value = serde_json::from_str(&fixture).unwrap();
        let id = doc["payload"]["id"].as_str().unwrap_or(id).to_string();
        std::fs::create_dir_all(dir.join("workspaces").join(&id)).unwrap();
        std::fs::write(dir.join("workspaces").join(&id).join("workspace.json"), &fixture).unwrap();
        std::fs::write(dir.join("manifest.json"), json!({ "schemaVersion": 1, "workspaces": [{ "id": id, "name": "x", "path": format!("workspaces/{id}") }] }).to_string()).unwrap();
        let (_root, mut store) = run(dir);
        let floor = doc["payload"]["floors"][0]["id"].clone();
        let g = generation_of(&store.get(&id).unwrap());
        let shown = store.mutate_raw(&id, &g, |d| {
            d["activeFloorId"] = floor.clone();
            Ok(())
        }).unwrap();
        assert_eq!(shown["workspace"]["nodes"], doc["payload"]["floors"][0]["nodes"]);
        store.mutate(&id, &generation_of(&shown), ok).unwrap();
        let g = generation_of(&store.get(&id).unwrap());
        let back = store.mutate_raw(&id, &g, |d| {
            d.as_object_mut().unwrap().shift_remove("activeFloorId");
            Ok(())
        }).unwrap();
        assert_eq!(back["workspace"]["nodes"], doc["payload"]["nodes"]);
        let written = read(dir.join("workspaces").join(&id).join("workspace.json"));
        assert_eq!(written.trim_end(), fixture.trim_end());
    }
}
