//! Port of desktop/floors.cjs: the floors of a workspace. A floor is a canvas of its own inside the workspace, stored as
//! the current app stores it: floors: [{ id, name, cloneKind: 'worktree', canvasOrigin, canvasZoom, createdAt, nodes,
//! connections, noteConnections, drawings, dockMemoryNodeIds }], activeFloorId (absent for the ground floor).
use crate::floor_isolation::{Isolation, Refusal};
use crate::*;

const LINKS: [(&str, &str, &str); 5] = [("connections", "terminalIdA", "terminalIdB"), ("noteConnections", "terminalId", "noteNodeId"), ("noteToNoteConnections", "noteNodeIdA", "noteNodeIdB"),
    ("portalConnections", "terminalId", "portalNodeId"), ("portalToPortalConnections", "portalNodeIdA", "portalNodeIdB")];
const NOT_COPIED: [&str; 6] = ["resumeCommand", "runningResumeCommand", "resumeUnresolved", "exitCode", "chatThreads", "lastActiveAt"];

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri floor", code, detail)
}
fn floor_index(draft: &Value, floor_id: &str) -> R<usize> {
    draft["floors"].as_array().and_then(|fs| fs.iter().position(|x| x["id"] == floor_id)).ok_or_else(|| fail("unknown-floor", floor_id))
}
fn named(name: &Value) -> R<String> {
    match name.as_str() {
        Some(n) if !n.trim().is_empty() && utf16(n) <= 200 => Ok(n.trim().into()),
        _ => Err(fail("invalid-name", "")),
    }
}
fn every_node(w: &Value) -> Vec<Value> {
    std::iter::once(w).chain(w["floors"].as_array().into_iter().flatten()).flat_map(|fl| nodes(fl).to_vec()).collect()
}
fn terminals_of(floor: &Value) -> Vec<Value> {
    nodes(floor).iter().map(|n| n["content"]["terminal"]["_0"].clone()).filter(Value::is_object).collect()
}
fn linked(workspace_id: &str, floor: &Value) -> Option<Value> {
    truthy(&floor["isolation"]).then(|| json!({ "workspaceId": workspace_id, "floorId": floor["id"], "isolation": floor["isolation"] }))
}
fn r(e: Refusal) -> StoreError {
    e.0
}

impl Inner {
    fn raw(&mut self, workspace_id: &str) -> R<Value> {
        Ok(self.ws.raw(workspace_id)?["workspace"].clone())
    }

    // Copies of the ground floor's cards for a new floor: new ids, the links between them, a file of its own for each note.
    fn copy_of_ground(&mut self, workspace_id: &str, draft: &Value) -> R<Map<String, Value>> {
        let fresh: Vec<(Value, String)> = nodes(draft).iter().map(|n| (n["id"].clone(), self.t.id())).collect();
        let fresh_of = |v: &Value| fresh.iter().find(|(k, _)| k == v).map(|(_, x)| x.clone());
        let stamp = self.now();
        let groups: Vec<(Value, Value)> = draft["groups"].as_array().into_iter().flatten().map(|g| {
            let mut c = g.clone();
            c["id"] = self.t.id().into();
            c["createdAt"] = stamp.clone().into();
            (g["id"].clone(), c)
        }).collect();
        let all = every_node(draft);
        let mut names: Vec<String> = all.iter().filter_map(|n| n["content"]["terminal"]["_0"]["name"].as_str()).filter(|s| !s.is_empty()).map(str::to_string).collect();
        let mut files: Vec<String> = all.iter().filter_map(|n| n["content"]["stickyNote"]["_0"]["fileName"].as_str()).filter(|s| !s.is_empty()).map(str::to_lowercase).collect();
        let mut out_nodes = Vec::new();
        for source in nodes(draft) {
            let mut node = source.clone();
            let kind = kind_of(&node).to_string();
            let id = fresh_of(&source["id"]).unwrap();
            for (k, v) in [("id", json!(id)), ("createdAt", json!(stamp)), ("lastModifiedAt", json!(stamp))] {
                node[k] = v;
            }
            // A copied card is in the copy of its group, not in the group of the card it was copied from.
            match groups.iter().find(|(old, _)| *old == node["groupId"] && !old.is_null()) {
                Some((_, g)) => node["groupId"] = g["id"].clone(),
                None => { node.as_object_mut().unwrap().shift_remove("groupId"); }
            }
            if kind == "terminal" {
                let fields = &mut node["content"]["terminal"]["_0"];
                let base = strip_number(&crate::ipc::js_text(&fields["name"]), " #").to_string();
                let mut number = 2;
                while names.contains(&format!("{base} #{number}")) {
                    number += 1;
                }
                names.push(format!("{base} #{number}"));
                for (k, v) in [("id", json!(id)), ("name", json!(format!("{base} #{number}"))), ("status", json!("restored")), ("scrollbackFile", json!(format!("{id}.scrollback"))), ("scrollbackLineCount", json!(0))] {
                    fields[k] = v;
                }
                for k in NOT_COPIED {
                    fields.as_object_mut().unwrap().shift_remove(k);
                }
            }
            if let Some(from) = (kind == "stickyNote").then(|| node["content"]["stickyNote"]["_0"]["fileName"].as_str().filter(|s| !s.is_empty()).map(str::to_string)).flatten() {
                let e = if extname(&from).is_empty() { ".md" } else { extname(&from) }.to_string();
                let base = strip_number(basename(&from, &e), "-").to_string();
                let mut number = 2;
                let name = loop {
                    if number > 500 {
                        return Err(fail("note-name-taken", &from));
                    }
                    let candidate = format!("{base}-{number}{e}");
                    if !files.contains(&candidate.to_lowercase()) && self.ws.read_note(workspace_id, &candidate)?.is_none() {
                        break candidate;
                    }
                    number += 1;
                };
                files.push(name.to_lowercase());
                let text = self.ws.read_note(workspace_id, &from)?.unwrap_or_default();
                self.ws.write_note(workspace_id, &name, &text)?;
                let fields = &mut node["content"]["stickyNote"]["_0"];
                fields["fileName"] = name.into();
                fields["storageMode"] = json!({ "managed": {} });
            }
            if kind == "band" {
                let b = &mut node["content"]["band"]["_0"];
                b["memberNodeIds"] = b["memberNodeIds"].as_array().into_iter().flatten().filter_map(&fresh_of).collect();
                b["selectedMemberId"] = fresh_of(&b["selectedMemberId"]).map_or(Value::Null, Value::from);
            }
            out_nodes.push(node);
        }
        let mut content = Map::new();
        content.insert("nodes".into(), out_nodes.clone().into());
        for (name, a, b) in LINKS {
            let links: Vec<Value> = draft[name].as_array().into_iter().flatten().filter_map(|l| {
                let (x, y) = (fresh_of(&l[a])?, fresh_of(&l[b])?);
                let mut c = l.clone();
                for (k, v) in [("id", json!(self.t.id())), ("createdAt", json!(stamp)), (a, json!(x)), (b, json!(y))] {
                    c[k] = v;
                }
                Some(c)
            }).collect();
            content.insert(name.into(), links.into());
        }
        let drawings: Vec<Value> = draft["drawings"].as_array().into_iter().flatten().map(|x| { let mut c = x.clone(); c["id"] = self.t.id().into(); c }).collect();
        content.insert("drawings".into(), drawings.into());
        let kept: Vec<Value> = groups.into_iter().map(|(_, g)| g).filter(|g| out_nodes.iter().any(|n| n["groupId"] == g["id"])).collect();
        if !kept.is_empty() {
            content.insert("groups".into(), kept.into());
        }
        Ok(content)
    }

    /// The folder a terminal starts in when it stands on an isolated floor (or a floor on a folder of its own): that
    /// folder, at the same place the terminal had inside the folder of the workspace. None when it keeps its own.
    pub fn directory_for(&mut self, workspace_id: &str, terminal: &Value) -> Option<PathBuf> {
        let raw = self.raw(workspace_id).ok()?;
        let floor = raw["floors"].as_array().into_iter().flatten().find(|fl| terminals_of(fl).iter().any(|t| t["id"] == terminal["id"]))?.clone();
        // The checkout of the floor first, then the folder chosen for it.
        let base = (truthy(&floor["isolation"])).then(|| Isolation::directory_of(&floor["isolation"])).flatten().or_else(|| floor["folderPath"].as_str().filter(|s| !s.is_empty()).map(PathBuf::from))?;
        let home = raw["workingDirectory"].as_str().filter(|s| !s.is_empty()).map(|s| resolve(Path::new(s)));
        let own = terminal["workingDirectory"].as_str().filter(|s| !s.is_empty()).map(|s| resolve(Path::new(s)));
        let (Some(own), Some(home)) = (own, home) else { return Some(base) };
        if own.to_string_lossy().to_lowercase() == home.to_string_lossy().to_lowercase() {
            return Some(base);
        }
        let inside = below(&home, &own)?;
        let twin = inside.iter().fold(base.clone(), |p, part| p.join(part));
        Some(if is_dir(&twin) { twin } else { base })
    }

    /// Every terminal of a workspace, on whichever floor.
    pub fn terminals_of_workspace(&mut self, workspace_id: &str) -> R<Vec<Value>> {
        Ok(every_node(&self.raw(workspace_id)?).iter().map(|n| n["content"]["terminal"]["_0"].clone()).filter(Value::is_object).collect())
    }

    fn stop_floor_terminals(&mut self, floor: &Value) {
        for t in terminals_of(floor) {
            if let Err(e) = self.stop_terminal(st(&t["id"])) {
                eprintln!("terminal {} not stopped: {e}", t["id"]);
            }
        }
    }

    // The floor goes out of its workspace: its record and every card on it. The app is on the ground floor after.
    fn drop_floor(&mut self, g: &str, workspace_id: &str, floor_id: &str) -> R<Value> {
        let r = self.ws.mutate_raw(workspace_id, g, |d| {
            floor_index(d, floor_id)?;
            let floors = list(d, "floors");
            floors.retain(|x| x["id"] != floor_id);
            let empty = floors.is_empty();
            let m = d.as_object_mut().unwrap();
            if empty {
                m.shift_remove("floors");
            }
            if empty || m.get("activeFloorId").is_some_and(|a| a == floor_id) {
                m.shift_remove("activeFloorId");
            }
            Ok(())
        })?;
        Ok(crate::ipc::shown(&r))
    }

    /// Novo Andar: the floor is made and shown at once; with `cloneGround` it holds copies of the ground floor's cards;
    /// with `isolate` it gets a checkout of its own, made BEFORE the floor is written and taken back if it could not be.
    pub(crate) fn floor_create(&mut self, g: &str, workspace_id: &str, input: &Value) -> R<Value> {
        let name = named(&input["name"])?;
        let id = self.t.id();
        self.ws.assert_current(workspace_id, g)?;
        let picked = &input["folderPath"];
        if !picked.is_null() && (input["isolate"] == true || !picked.as_str().is_some_and(|p| absolute(p) && is_dir(p))) {
            return Err(fail("invalid-folder", crate::ipc::js_text(picked)));
        }
        let raw = self.raw(workspace_id)?;
        let made = if input["isolate"] == true {
            let (iso_id, now) = (self.t.id(), self.now());
            Some(self.iso.provision(workspace_id, &id, &raw["workingDirectory"], &name, input["branch"].as_str(), input["existingBranch"] == true, &iso_id, &now).map_err(r)?)
        } else {
            None
        };
        let written = (|| -> R<Value> {
            let mut floor = obj(json!({ "id": id, "name": name, "cloneKind": "worktree", "canvasOrigin": raw["canvasOrigin"], "canvasZoom": if raw["canvasZoom"].is_null() { json!(1) } else { raw["canvasZoom"].clone() }, "createdAt": self.now() }));
            if input["cloneGround"] == true {
                floor.extend(self.copy_of_ground(workspace_id, &raw)?);
            } else {
                floor.extend(obj(json!({ "nodes": [], "connections": [], "noteConnections": [], "drawings": [] })));
            }
            floor.insert("dockMemoryNodeIds".into(), json!([]));
            if let Some((_, isolation)) = &made {
                floor.insert("isolation".into(), isolation.clone());
            }
            if let Some(folder) = picked.as_str() {
                floor.insert("folderPath".into(), resolve(Path::new(folder)).to_string_lossy().into());
                floor.insert("isFolderPicked".into(), true.into());
            }
            self.ws.mutate_raw(workspace_id, g, |d| {
                list(d, "floors").push(Value::Object(floor));
                d["activeFloorId"] = id.clone().into();
                Ok(())
            })
        })();
        let result = match written {
            Ok(result) => result,
            Err(e) => {
                if let Some((descriptor, _)) = &made {
                    self.iso.undo(descriptor);
                }
                return Err(e);
            }
        };
        if let Some((descriptor, _)) = &made {
            self.iso.settle(descriptor)?;
        }
        // The list of floors of that workspace is open in the sidebar, as that app stores it.
        if let Ok(layout) = self.root.sidebar_layout.get() {
            let mut open: Vec<Value> = layout.get("expandedFloorLists").and_then(Value::as_array).cloned().unwrap_or_default();
            if !open.contains(&json!(workspace_id)) {
                open.push(workspace_id.into());
            }
            let or = |k: &str| layout.get(k).filter(|v| !v.is_null()).cloned().unwrap_or(json!([]));
            let _ = self.root.sidebar_layout.set(json!({ "groups": or("groups"), "topLevelItems": or("topLevelItems"), "expandedFloorLists": open }));
        }
        Ok(crate::ipc::shown(&result))
    }

    /// The floor that is shown: an id, or None for the ground floor. Nothing is started or stopped.
    pub(crate) fn floor_switch(&mut self, g: &str, workspace_id: &str, floor_id: Option<&str>) -> R<Value> {
        let r = self.ws.mutate_raw(workspace_id, g, |d| {
            match floor_id {
                None => { d.as_object_mut().unwrap().shift_remove("activeFloorId"); }
                Some(fid) => { floor_index(d, fid)?; d["activeFloorId"] = fid.into(); }
            }
            Ok(())
        })?;
        Ok(crate::ipc::shown(&r))
    }

    /// Definir Status… of a floor: `status: { state, text }`; null clears it. Other fields of a status are kept.
    pub(crate) fn floor_set_status(&mut self, g: &str, workspace_id: &str, floor_id: &str, status: &Value) -> R<Value> {
        let r = self.ws.mutate_raw(workspace_id, g, |d| {
            let i = floor_index(d, floor_id)?;
            let floor = &mut d["floors"][i];
            if status.is_null() {
                floor.as_object_mut().unwrap().shift_remove("status");
                return Ok(());
            }
            if !["working", "blocked", "review", "done"].contains(&st(&status["state"])) {
                return Err(fail("invalid-status", st(&status["state"])));
            }
            if !floor["status"].is_object() {
                floor["status"] = json!({});
            }
            floor["status"]["state"] = status["state"].clone();
            floor["status"]["text"] = st(&status["text"]).trim().into();
            Ok(())
        })?;
        Ok(crate::ipc::shown(&r))
    }

    pub(crate) fn floor_rename(&mut self, g: &str, workspace_id: &str, floor_id: &str, name: &Value) -> R<Value> {
        let r = self.ws.mutate_raw(workspace_id, g, |d| {
            let i = floor_index(d, floor_id)?;
            d["floors"][i]["name"] = named(name)?.into();
            Ok(())
        })?;
        Ok(crate::ipc::shown(&r))
    }

    /// Excluir Andar: the floor and everything on it; its terminals are ended first. The files of its notes stay. The
    /// plain delete never removes an isolated floor: that takes the choices of the person (floor.deleteIsolated).
    pub(crate) fn floor_delete(&mut self, g: &str, workspace_id: &str, floor_id: &str) -> R<Value> {
        self.ws.assert_current(workspace_id, g)?;
        let raw = self.raw(workspace_id)?;
        let floor = raw["floors"][floor_index(&raw, floor_id)?].clone();
        if truthy(&floor["isolation"]) {
            return Err(fail("isolated-floor", "its checkout needs the choices of the person: floor.deleteIsolated"));
        }
        self.stop_floor_terminals(&floor);
        self.drop_floor(g, workspace_id, floor_id)
    }

    /// `options`: keepFolder, discardChanges (true itself), confirmed (the stamp floor.inspect answered), removeBranch,
    /// forgetCheckout (the floor leaves the workspace and nothing on disk or in git is touched).
    pub(crate) fn floor_delete_isolated(&mut self, g: &str, workspace_id: &str, floor_id: &str, options: &Value) -> R<Value> {
        self.ws.assert_current(workspace_id, g)?;
        let raw = self.raw(workspace_id)?;
        let floor = raw["floors"][floor_index(&raw, floor_id)?].clone();
        if !truthy(&floor["isolation"]) {
            return Err(fail("not-isolated", floor_id));
        }
        let own = if options["forgetCheckout"] == true { None } else { linked(workspace_id, &floor) };
        let choice = json!({ "keepFolder": options["keepFolder"] == true, "discardChanges": options["discardChanges"] == true, "confirmed": options["confirmed"],
            "removeBranch": if options["removeBranch"].is_null() { json!("no") } else { options["removeBranch"].clone() } });
        if let Some(own) = &own {
            self.iso.may_remove(own, &choice).map_err(r)?; // refused here, nothing has been touched
        }
        self.stop_floor_terminals(&floor);
        // A terminal that stops may write in the folder: `remove` reads it AGAIN and judges the same choice again.
        let removal = match &own {
            Some(own) => Some(self.iso.remove(own, &choice).map_err(r)?),
            None => None,
        };
        let mut result = self.drop_floor(g, workspace_id, floor_id)?;
        if let Some(removal) = removal {
            result["removal"] = removal;
        }
        Ok(result)
    }

    /// Pousar Andar: the branch of the floor is merged into `target`. Without `keepFloor` the floor then goes, and whether
    /// it may (it holds no ignored entry, or the person chose to lose them) is settled FIRST, before anything is merged.
    pub(crate) fn floor_land(&mut self, g: &str, workspace_id: &str, floor_id: &str, options: &Value) -> R<Value> {
        self.ws.assert_current(workspace_id, g)?;
        let raw = self.raw(workspace_id)?;
        let floor = raw["floors"][floor_index(&raw, floor_id)?].clone();
        let own = linked(workspace_id, &floor).ok_or_else(|| fail("not-isolated", floor_id))?;
        let choice = json!({ "discardIgnored": options["discardIgnored"] == true, "confirmed": options["confirmed"], "removeBranch": if options["removeBranch"] == true { "ifMerged" } else { "no" } });
        if options["keepFloor"] != true {
            self.iso.may_remove(&own, &choice).map_err(r)?;
        }
        let landing = self.iso.land(&own, &options["target"]).map_err(r)?;
        let with = |mut shown: Value, extra: Vec<(&str, Value)>| { for (k, v) in extra { shown[k] = v; } shown };
        if landing["status"] != "landed" || options["keepFloor"] == true {
            let r = self.ws.raw(workspace_id)?;
            return Ok(with(crate::ipc::shown(&r), vec![("landing", landing)]));
        }
        self.stop_floor_terminals(&floor);
        // The merge stays done. If the folder gained anything meanwhile, the floor and its folder are KEPT and that is answered.
        match self.iso.remove(&own, &choice) {
            Ok(removal) => Ok(with(self.drop_floor(g, workspace_id, floor_id)?, vec![("landing", landing), ("removal", removal)])),
            Err(Refusal(e, held)) => {
                let mut removal = json!({ "folder": "kept", "branch": "kept", "because": if e.code.is_empty() { "unknown".to_string() } else { e.code.clone() } });
                removal.as_object_mut().unwrap().extend(obj(held.unwrap_or(json!({}))));
                let r = self.ws.raw(workspace_id)?;
                Ok(with(crate::ipc::shown(&r), vec![("landing", landing), ("removal", removal)]))
            }
        }
    }

    /// Whether a floor of this workspace could be isolated: { possible, repoRoot, branch } or { possible: false, reason }.
    pub(crate) fn floor_can_isolate(&mut self, workspace_id: &str) -> R<Value> {
        let raw = self.raw(workspace_id)?;
        Ok(match self.iso.repository_of(&raw["workingDirectory"]) {
            Ok(repo) => {
                let root = st(&repo["repoRoot"]).to_string();
                let branch = self.iso.checkouts(&root).into_iter().find(|c| st(&c["path"]).to_lowercase() == root.to_lowercase()).map_or(Value::Null, |c| c["branch"].clone());
                json!({ "possible": true, "repoRoot": root, "branch": branch })
            }
            Err(Refusal(e, _)) => json!({ "possible": false, "reason": if e.code.is_empty() { "unknown".into() } else { e.code } }),
        })
    }

    /// What the boxes of an isolated floor show. Reads only.
    pub(crate) fn floor_inspect(&mut self, workspace_id: &str, floor_id: &str, target: Option<&str>) -> R<Value> {
        let raw = self.raw(workspace_id)?;
        let floor = raw["floors"][floor_index(&raw, floor_id)?].clone();
        let Some(own) = linked(workspace_id, &floor) else { return Ok(json!({ "isolated": false })) };
        let mut out = json!({ "isolated": true });
        out.as_object_mut().unwrap().extend(obj(self.iso.describe(&own, target).map_err(r)?));
        Ok(out)
    }

    /// Descarregar of a floor: what its terminals run is ended; nothing is stored. Answers how many.
    pub(crate) fn floor_unload(&mut self, workspace_id: &str, floor_id: Option<&str>) -> R<Value> {
        let raw = self.raw(workspace_id)?;
        let floor = match floor_id {
            None => raw.clone(),
            Some(fid) => raw["floors"][floor_index(&raw, fid)?].clone(),
        };
        let count = terminals_of(&floor).len();
        self.stop_floor_terminals(&floor);
        Ok(json!(count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::floor_isolation::tests::{branches, commit, git_in, init, test_git};
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    const AT: &str = "2026-11-17T12:00:00.000Z";
    const N: &str = "11111111-1111-4111-8111-111111111111";
    const T: &str = "22222222-2222-4222-8222-222222222222";
    const X: &str = "33333333-3333-4333-8333-333333333333";

    fn base(id: &str, x: i64) -> Value {
        json!({ "id": id, "frame": { "x": x, "y": 100, "width": 260, "height": 220 }, "zIndex": 1, "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": AT, "lastModifiedAt": AT })
    }
    fn with(mut a: Value, b: Value) -> Value {
        a.as_object_mut().unwrap().extend(obj(b));
        a
    }
    fn note(id: &str, x: i64, name: &str) -> Value {
        with(base(id, x), json!({ "content": { "kind": "stickyNote", "stickyNote": { "id": id, "fileName": name, "text": "", "color": "yellow", "hasCustomName": false, "storageMode": { "kind": "managed" } } } }))
    }
    fn terminal(id: &str, name: &str) -> Value {
        with(base(id, 500), json!({ "content": { "kind": "terminal", "terminal": { "id": id, "name": name, "agentType": "genericShell", "command": "x", "shellPath": "cmd.exe", "workingDirectory": "", "fontSize": 13, "status": "running",
            "isUnloaded": false, "scrollbackFile": format!("{id}.scrollback"), "scrollbackLineCount": 9, "color": "blue", "isManager": false, "resumeCommand": "resume abc" } } }))
    }
    type Stopped = Arc<Mutex<Vec<String>>>;
    fn desk(tmp: &Tmp, folder: &str) -> (Inner, String, Stopped) {
        let (mut i, _) = open(tmp, options(AT));
        let stopped: Stopped = Default::default();
        let s = stopped.clone();
        i.o.terminal = Box::new(move |m, a| { if m == "terminal.kill" { s.lock().unwrap().push(st(&a[0]).into()); } Ok(Value::Null) });
        let w = create_workspace(&mut i, folder);
        (i, w, stopped)
    }
    fn world() -> (Tmp, Inner, String, Stopped) {
        let tmp = Tmp::new("ork-floors-");
        let (mut i, w, stopped) = desk(&tmp, "");
        ok(&mut i, "node.create", json!([w, note(N, 100, "nota-terreo.md")]));
        ok(&mut i, "node.create", json!([w, terminal(T, "UAT")]));
        ok(&mut i, "note.write", json!([w, N, "texto do térreo"]));
        ok(&mut i, "connection.createNoteConnection", json!([w, T, N]));
        stopped.lock().unwrap().clear();
        (tmp, i, w, stopped)
    }
    fn ids(v: &Value) -> Vec<Value> {
        v.as_array().unwrap().iter().map(|n| n["id"].clone()).collect()
    }

    #[test]
    fn a_new_floor_is_empty_stored_as_the_reference_stores_it_and_shown_at_once() {
        let (_t, mut i, w, _) = world();
        let shown = ok(&mut i, "floor.create", json!([w, { "name": "  Andar UAT " }]));
        let stored = file(&i, &w);
        assert_eq!(stored["floors"], json!([{ "id": stored["activeFloorId"], "name": "Andar UAT", "cloneKind": "worktree", "canvasOrigin": stored["canvasOrigin"], "canvasZoom": 1, "createdAt": AT, "nodes": [], "connections": [], "noteConnections": [], "drawings": [], "dockMemoryNodeIds": [] }]));
        assert_eq!([json!(ids(&stored["nodes"])), json!(stored["noteConnections"].as_array().unwrap().len())], [json!([N, T]), json!(1)]);
        assert_eq!([&shown["nodes"], &shown["noteConnections"], &shown["activeFloorId"], &shown["floors"]], [&json!([]), &json!([]), &stored["activeFloorId"], &json!([{ "id": stored["activeFloorId"], "name": "Andar UAT", "createdAt": AT, "cards": 0, "status": null, "folderPath": null, "isolation": null }])]);
        assert_eq!(shown["generation"], json!(generation(&mut i, &w)));
        assert_eq!(i.root.sidebar_layout.get().unwrap()["expandedFloorLists"], json!([w]));
    }

    #[test]
    fn what_is_done_to_cards_lands_on_the_floor_that_is_shown_each_floor_keeps_its_own_cards_links_and_camera() {
        let (_t, mut i, w, _) = world();
        let floor_id = ok(&mut i, "floor.create", json!([w, { "name": "Andar" }]))["activeFloorId"].clone();
        ok(&mut i, "node.create", json!([w, note(X, 300, "nota-do-andar.md")]));
        ok(&mut i, "workspace.setCamera", json!([w, { "x": 500, "y": 600 }, 2]));
        let fl = file(&i, &w);
        assert_eq!([json!(ids(&fl["floors"][0]["nodes"])), json!(ids(&fl["nodes"])), fl["floors"][0]["canvasOrigin"].clone(), fl["floors"][0]["canvasZoom"].clone(), fl["canvasZoom"].clone()], [json!([X]), json!([N, T]), json!([500, 600]), json!(2), json!(1)]);
        assert_eq!(refused(call(&mut i, "node.setFrame", json!([w, N, { "x": 0, "y": 0, "width": 100, "height": 100 }]))), "unknown-node");
        let shown = ok(&mut i, "floor.switch", json!([w, null]));
        assert_eq!([json!(ids(&shown["nodes"])), shown["activeFloorId"].clone(), json!(file(&i, &w).get("activeFloorId").is_some())], [json!([N, T]), Value::Null, json!(false)]);
        ok(&mut i, "node.deleteMany", json!([w, [N]]));
        let fl = file(&i, &w);
        assert_eq!([json!(ids(&fl["nodes"])), json!(ids(&fl["floors"][0]["nodes"])), fl["noteConnections"].clone()], [json!([T]), json!([X]), json!([])]);
        let shown = ok(&mut i, "floor.switch", json!([w, floor_id]));
        assert_eq!([json!(ids(&shown["nodes"])), shown["canvasOrigin"].clone(), shown["canvasZoom"].clone()], [json!([X]), json!({ "x": 500, "y": 600 }), json!(2)]);
        assert_eq!(refused(call(&mut i, "floor.switch", json!([w, "nope"]))), "unknown-floor");
        assert_eq!(refused(i.call("floor.switch", vec![json!(w), Value::Null], Some("old".into()))), "stale");
    }

    #[test]
    fn clonar_layout_do_terreo_copies_with_new_ids_the_terminal_named_2_with_none_of_its_past_the_note_in_a_file_of_its_own_the_link_between_the_copies() {
        let (_t, mut i, w, _) = world();
        let shown = ok(&mut i, "floor.create", json!([w, { "name": "Andar Clone", "cloneGround": true }]));
        let find = |s: &Value, k: &str| s["nodes"].as_array().unwrap().iter().find(|n| n["content"]["kind"] == k).unwrap().clone();
        let (cn, ct) = (find(&shown, "stickyNote"), find(&shown, "terminal"));
        assert!(![N, T].contains(&st(&cn["id"])) && ![N, T].contains(&st(&ct["id"])));
        assert_eq!([&cn["frame"], &ct["frame"]], [&json!({ "x": 100, "y": 100, "width": 260, "height": 220 }), &json!({ "x": 500, "y": 100, "width": 260, "height": 220 })]);
        let f = &ct["content"]["terminal"];
        assert_eq!([&f["name"], &f["id"], &f["status"], &f["scrollbackFile"], &f["scrollbackLineCount"], &f["resumeCommand"], &f["command"]], [&json!("UAT #2"), &ct["id"], &json!("restored"), &json!(format!("{}.scrollback", st(&ct["id"]))), &json!(0), &Value::Null, &json!("x")]);
        assert_eq!(cn["content"]["stickyNote"]["fileName"], "nota-terreo-2.md");
        assert_eq!([i.ws.read_note(&w, "nota-terreo-2.md").unwrap().unwrap(), i.ws.read_note(&w, "nota-terreo.md").unwrap().unwrap()], ["texto do térreo", "texto do térreo"]);
        assert_eq!([&shown["noteConnections"][0]["terminalId"], &shown["noteConnections"][0]["noteNodeId"]], [&ct["id"], &cn["id"]]);
        assert_eq!(ids(&file(&i, &w)["nodes"]), [json!(N), json!(T)]);
        ok(&mut i, "floor.switch", json!([w, null]));
        let second = ok(&mut i, "floor.create", json!([w, { "name": "Outro", "cloneGround": true }]));
        assert_eq!([find(&second, "terminal")["content"]["terminal"]["name"].clone(), find(&second, "stickyNote")["content"]["stickyNote"]["fileName"].clone()], [json!("UAT #3"), json!("nota-terreo-3.md")]);
        assert_eq!(i.terminals_of_workspace(&w).unwrap().len(), 3);
    }

    #[test]
    fn a_floor_is_renamed_unloading_it_ends_its_terminals_and_stores_nothing_deleting_it_ends_them_removes_it_and_shows_the_ground_floor() {
        let (_t, mut i, w, stopped) = world();
        let floor_id = ok(&mut i, "floor.create", json!([w, { "name": "Andar", "cloneGround": true }]))["activeFloorId"].clone();
        let copy_id = file(&i, &w)["floors"][0]["nodes"].as_array().unwrap().iter().find(|n| n["content"]["terminal"].is_object()).unwrap()["id"].as_str().unwrap().to_string();
        assert_eq!(ok(&mut i, "floor.rename", json!([w, floor_id, "Andar Dois"]))["floors"][0]["name"], "Andar Dois");
        assert_eq!(refused(call(&mut i, "floor.rename", json!([w, floor_id, "  "]))), "invalid-name");
        let before = file(&i, &w);
        assert_eq!(ok(&mut i, "floor.unload", json!([w, floor_id])), json!(1));
        assert_eq!([json!(*stopped.lock().unwrap()), file(&i, &w)], [json!([copy_id]), before]);
        assert_eq!(ok(&mut i, "floor.unload", json!([w, null])), json!(1));
        assert_eq!(*stopped.lock().unwrap(), [copy_id.clone(), T.into()]);
        let shown = ok(&mut i, "floor.delete", json!([w, floor_id]));
        assert_eq!(*stopped.lock().unwrap(), [copy_id.clone(), T.into(), copy_id]);
        assert_eq!([json!(ids(&shown["nodes"])), json!(shown.get("activeFloorId").is_some()), json!(file(&i, &w).get("floors").is_some()), json!(file(&i, &w).get("activeFloorId").is_some())], [json!([N, T]), json!(false), json!(false), json!(false)]);
        assert_eq!(i.ws.read_note(&w, "nota-terreo-2.md").unwrap().unwrap(), "texto do térreo");
        assert_eq!(refused(call(&mut i, "floor.delete", json!([w, floor_id]))), "unknown-floor");
    }

    #[test]
    fn the_resume_state_of_a_terminal_is_kept_on_whichever_floor_it_stands_also_while_another_floor_is_shown() {
        let (_t, mut i, w, _) = world();
        ok(&mut i, "floor.create", json!([w, { "name": "Andar" }]));
        assert_eq!(i.ws.terminal_resume(&w, T).unwrap(), json!({ "command": "resume abc", "running": null, "unresolved": false }));
        assert!(i.ws.set_terminal_resume_command(&w, T, Some("resume def")).unwrap());
        assert_eq!(file(&i, &w)["nodes"][1]["content"]["terminal"]["_0"]["resumeCommand"], "resume def");
        assert_eq!(i.ws.consume_terminal_resume_command(&w, T).unwrap().as_deref(), Some("resume def"));
        assert_eq!(file(&i, &w)["nodes"][1]["content"]["terminal"]["_0"]["resumeCommand"], Value::Null);
        assert_eq!(file(&i, &w)["floors"][0]["nodes"], json!([]));
    }

    #[test]
    fn after_the_store_is_opened_again_the_same_floor_is_shown_with_its_cards() {
        let (_t, mut i, w, _) = world();
        let floor_id = ok(&mut i, "floor.create", json!([w, { "name": "Andar" }]))["activeFloorId"].clone();
        ok(&mut i, "node.create", json!([w, note(X, 300, "nota-do-andar.md")]));
        i.ws.reload();
        let again = i.ws.get(&w).unwrap()["workspace"].clone();
        assert_eq!([again["activeFloorId"].clone(), json!(ids(&again["nodes"])), again["floors"][0]["name"].clone()], [floor_id, json!([X]), json!("Andar")]);
    }

    #[test]
    fn the_status_of_a_floor_is_stored_as_state_text_shown_with_the_floor_and_cleared() {
        let (_t, mut i, w, _) = world();
        let floor_id = ok(&mut i, "floor.create", json!([w, { "name": "Andar" }]))["activeFloorId"].clone();
        let shown = ok(&mut i, "floor.setStatus", json!([w, floor_id, { "state": "blocked", "text": "  Esperando revisão do UAT " }]));
        assert_eq!([file(&i, &w)["floors"][0]["status"].clone(), shown["floors"][0]["status"].clone()], [json!({ "state": "blocked", "text": "Esperando revisão do UAT" }), json!({ "state": "blocked", "text": "Esperando revisão do UAT" })]);
        assert_eq!(refused(call(&mut i, "floor.setStatus", json!([w, floor_id, { "state": "sleeping", "text": "" }]))), "invalid-status");
        assert_eq!(refused(call(&mut i, "floor.setStatus", json!([w, "nope", null]))), "unknown-floor");
        for state in ["working", "review", "done"] {
            assert_eq!(ok(&mut i, "floor.setStatus", json!([w, floor_id, { "state": state, "text": "" }]))["floors"][0]["status"]["state"], state);
        }
        assert_eq!(refused(call(&mut i, "floor.setStatus", json!([w, floor_id, { "state": "readyForReview", "text": "" }]))), "invalid-status");
        ok(&mut i, "floor.setStatus", json!([w, floor_id, null]));
        assert!(file(&i, &w)["floors"][0].get("status").is_none());
    }

    #[test]
    fn a_workspace_file_with_a_floor_written_by_the_reference_is_read_its_floor_shown_and_left_and_the_file_comes_back_as_it_was() {
        let fixture = json_of(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/workspace-with-floors.reference.json"));
        let written = fixture["payload"].clone();
        let (w, fl) = (st(&written["id"]).to_string(), written["floors"][0]["id"].clone());
        let tmp = Tmp::new("ork-floors-ref-");
        write(tmp.join("data/manifest.json"), json!({ "schemaVersion": 1, "workspaces": [{ "id": w, "name": written["name"], "path": format!("workspaces/{w}") }] }).to_string());
        write(tmp.join(format!("data/workspaces/{w}/workspace.json")), fixture.to_string());
        // The modes of its terminals were started before (BUGS #670), so opening it changes nothing.
        write(tmp.join("data/app-state.json"), json!({ "schemaVersion": 1, "type": "appState", "payload": { "terminalModesStarted": true } }).to_string());
        let (mut i, _) = open(&tmp, options(AT));
        let names = |s: &Value| s["nodes"].as_array().unwrap().iter().map(|n| { let k = st(&n["content"]["kind"]); let f = &n["content"][k]; if f["name"].is_null() { f["fileName"].clone() } else { f["name"].clone() } }).collect::<Vec<_>>();
        let ground = i.ws.get(&w).unwrap();
        assert_eq!([ground["workspace"]["activeFloorId"].clone(), json!(ids(&ground["workspace"]["nodes"]))], [Value::Null, json!(ids(&written["nodes"]))]);
        let on = ok(&mut i, "floor.switch", json!([w, fl]));
        assert_eq!([on["activeFloorId"].clone(), json!(names(&on)), on["floors"].as_array().unwrap().iter().map(|f| json!([f["name"], f["cards"]])).collect()], [fl, json!(["UAT #2", "nota-terreo-b-2.md"]), json!([[written["floors"][0]["name"], 2]])]);
        assert_eq!(file(&i, &w)["floors"][0], written["floors"][0]);
        let mut keys: Vec<String> = file(&i, &w).as_object().unwrap().keys().cloned().collect();
        keys.sort();
        let mut expected: Vec<String> = written.as_object().unwrap().keys().cloned().chain(["activeFloorId".to_string()]).collect();
        expected.sort();
        assert_eq!(keys, expected);
        let back = ok(&mut i, "floor.switch", json!([w, null]));
        assert_eq!(names(&back), [json!("UAT"), json!("nota-terreo-b.md")]);
        assert_eq!(file(&i, &w), written, "back on the ground floor the file holds exactly what that app wrote");
    }

    #[test]
    fn a_group_made_on_a_floor_is_that_floors_own() {
        let (_t, mut i, w, _) = world();
        ok(&mut i, "group.create", json!([w, [N, T]]));
        let floor_id = ok(&mut i, "floor.create", json!([w, { "name": "Andar" }]))["activeFloorId"].clone();
        assert_eq!(i.ws.get(&w).unwrap()["workspace"]["groups"], json!([]), "a new floor has no group");
        let y = "44444444-4444-4444-8444-444444444444";
        ok(&mut i, "node.create", json!([w, note(X, 300, "nota-do-andar.md")]));
        ok(&mut i, "node.create", json!([w, note(y, 600, "outra-do-andar.md")]));
        ok(&mut i, "group.create", json!([w, [X, y]]));
        let fl = file(&i, &w);
        let g0 = &fl["groups"][0]["id"];
        let g1 = &fl["floors"][0]["groups"][0]["id"];
        assert_eq!(fl["groups"].as_array().unwrap().len(), 1);
        assert!(fl["nodes"].as_array().unwrap().iter().all(|n| n["groupId"] == *g0));
        assert_eq!(fl["floors"][0]["groups"].as_array().unwrap().len(), 1);
        assert!(fl["floors"][0]["nodes"].as_array().unwrap().iter().all(|n| n["groupId"] == *g1));
        assert_ne!(g0, g1);
        ok(&mut i, "floor.switch", json!([w, null]));
        assert_eq!(i.ws.get(&w).unwrap()["workspace"]["groups"].as_array().unwrap().iter().map(|g| g["id"].clone()).collect::<Vec<_>>(), [g0.clone()]);
        assert_eq!(floor_id, fl["activeFloorId"]);
    }

    #[test]
    fn a_floor_cloned_from_the_ground_floor_gets_groups_of_its_own() {
        let (_t, mut i, w, _) = world();
        ok(&mut i, "group.create", json!([w, [N, T]]));
        ok(&mut i, "floor.create", json!([w, { "name": "Clone", "cloneGround": true }]));
        let fl = file(&i, &w);
        let floor = &fl["floors"][0];
        assert_eq!(floor["groups"].as_array().unwrap().len(), 1);
        assert_ne!(floor["groups"][0]["id"], fl["groups"][0]["id"]);
        assert_eq!(floor["nodes"].as_array().unwrap().iter().map(|n| n["groupId"].clone()).collect::<Vec<_>>(), [floor["groups"][0]["id"].clone(), floor["groups"][0]["id"].clone()]);
        assert_eq!(fl["nodes"].as_array().unwrap().iter().map(|n| n["groupId"].clone()).collect::<Vec<_>>(), [fl["groups"][0]["id"].clone(), fl["groups"][0]["id"].clone()]);
    }

    // ---- floors-isolated.test.cjs ----

    fn iso_terminal(id: &str, folder: &Path) -> Value {
        json!({ "id": id, "frame": { "x": 100, "y": 100, "width": 480, "height": 300 }, "zIndex": 1, "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": AT, "lastModifiedAt": AT,
            "content": { "kind": "terminal", "terminal": { "id": id, "name": "Shell", "agentType": "genericShell", "command": "", "shellPath": "cmd.exe", "workingDirectory": folder.to_string_lossy(), "fontSize": 13, "status": "idle", "isUnloaded": false, "scrollbackFile": format!("{id}.scrollback"), "scrollbackLineCount": 0, "color": "blue", "isManager": false } } })
    }
    fn iso_world() -> (Tmp, Inner, String, Stopped, PathBuf) {
        let tmp = Tmp::new("ork-floors-iso-");
        let repo = tmp.join("projeto");
        init(&repo);
        commit(&repo, "web/a.txt", "térreo\n", "primeiro");
        let (mut i, w, stopped) = desk(&tmp, &repo.to_string_lossy());
        i.iso.git = Box::new(test_git);
        (tmp, i, w, stopped, repo)
    }
    fn fl(i: &Inner, w: &str, n: usize) -> Value {
        file(i, w)["floors"][n].clone()
    }
    fn clone_of(i: &Inner, w: &str, n: usize) -> PathBuf {
        PathBuf::from(st(&fl(i, w, n)["isolation"]["clonePath"]))
    }

    #[test]
    fn an_isolated_floor_is_made_with_its_checkout_and_shown_its_terminals_start_in_that_checkout() {
        let (tmp, mut i, w, _, repo) = iso_world();
        let shown = ok(&mut i, "floor.create", json!([w, { "name": "Nova Tela", "isolate": true }]));
        let folder = tmp.join(".orkestri/floors/projeto--floor-nova-tela");
        let stored = fl(&i, &w, 0);
        assert_eq!([shown["activeFloorId"].clone(), shown["floors"][0]["isolation"].clone()], [stored["id"].clone(), json!({ "branchName": "floor/nova-tela", "clonePath": folder.to_string_lossy(), "cloneKind": "worktree", "seeding": "checkout" })]);
        let mut keys: Vec<&String> = stored["isolation"].as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["branchName", "cloneKind", "clonePath", "id", "seeding", "workingSubdirectory"]);
        assert_eq!(read(folder.join("web/a.txt")), "térreo\n");
        assert_eq!(json_of(tmp.join("data/floors").join(&w).join(st(&stored["id"])).join("floor.json"))["state"], "ready");
        let (t1, t2, t3, g) = ("bbbbbbbb-0000-4000-8000-000000000001", "bbbbbbbb-0000-4000-8000-000000000002", "bbbbbbbb-0000-4000-8000-000000000003", "bbbbbbbb-0000-4000-8000-000000000004");
        ok(&mut i, "node.create", json!([w, iso_terminal(t1, &repo)]));
        ok(&mut i, "node.create", json!([w, iso_terminal(t2, &repo.join("web"))]));
        ok(&mut i, "node.create", json!([w, iso_terminal(t3, tmp.path())]));
        let fields = |i: &Inner, id: &str| fl(i, &w, 0)["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap()["content"]["terminal"]["_0"].clone();
        let (f1, f2, f3) = (fields(&i, t1), fields(&i, t2), fields(&i, t3));
        assert_eq!([i.directory_for(&w, &f1), i.directory_for(&w, &f2), i.directory_for(&w, &f3)], [Some(folder.clone()), Some(folder.join("web")), None]);
        ok(&mut i, "floor.switch", json!([w, null]));
        ok(&mut i, "node.create", json!([w, iso_terminal(g, &repo)]));
        let ground = file(&i, &w)["nodes"][0]["content"]["terminal"]["_0"].clone();
        assert_eq!(i.directory_for(&w, &ground), None);
        ok(&mut i, "floor.create", json!([w, { "name": "Simples" }]));
        assert_eq!([fl(&i, &w, 1)["isolation"].clone(), json!(branches(&repo))], [Value::Null, json!(["floor/nova-tela", "main"])]);
    }

    #[test]
    fn a_floor_that_could_not_be_given_its_checkout_is_not_made_at_all_and_one_whose_record_could_not_be_written_loses_its_checkout_again() {
        let (tmp, mut i, w, _, repo) = iso_world();
        git_in(&repo, &["branch", "floor/ocupada"]);
        assert_eq!(refused(call(&mut i, "floor.create", json!([w, { "name": "Ocupada", "isolate": true }]))), "branch-exists");
        assert_eq!([file(&i, &w)["floors"].clone(), json!(tmp.join(".orkestri").exists())], [Value::Null, json!(false)]);
        let stale = generation(&mut i, &w);
        i.ws.rename(&w, "outro nome").unwrap();
        assert_eq!(refused(i.call("floor.create", vec![json!(w), json!({ "name": "Tarde", "isolate": true })], Some(stale))), "stale");
        assert_eq!([json!(branches(&repo)), json!(tmp.join(".orkestri/floors/projeto--floor-tarde").exists()), json!(tmp.join("data/floors").join(&w).exists())], [json!(["floor/ocupada", "main"]), json!(false), json!(false)]);
    }

    #[test]
    fn excluir_andar_of_an_isolated_floor_refused_while_it_holds_what_is_not_committed_then_by_the_choice_of_the_person() {
        let (tmp, mut i, w, stopped, repo) = iso_world();
        let floor_id = ok(&mut i, "floor.create", json!([w, { "name": "Trabalho", "isolate": true }]))["activeFloorId"].clone();
        let folder = clone_of(&i, &w, 0);
        ok(&mut i, "node.create", json!([w, iso_terminal("bbbbbbbb-0000-4000-8000-000000000001", &repo)]));
        write(folder.join("rascunho.txt"), "não rastreado");
        assert_eq!(refused(call(&mut i, "floor.delete", json!([w, floor_id]))), "isolated-floor");
        assert_eq!(refused(call(&mut i, "floor.deleteIsolated", json!([w, floor_id, {}]))), "floor-has-changes");
        assert!(stopped.lock().unwrap().is_empty());
        assert_eq!(read(folder.join("rascunho.txt")), "não rastreado");
        let stamp = ok(&mut i, "floor.inspect", json!([w, floor_id, null]))["stamp"].clone();
        let gone = ok(&mut i, "floor.deleteIsolated", json!([w, floor_id, { "discardChanges": true, "confirmed": stamp, "removeBranch": "ifMerged" }]));
        assert_eq!([gone["removal"].clone(), json!(gone.get("floors").is_some()), json!(stopped.lock().unwrap().len()), json!(folder.exists()), json!(branches(&repo))], [json!({ "folder": "removed", "branch": "removed" }), json!(false), json!(1), json!(false), json!(["main"])]);
        let kept = ok(&mut i, "floor.create", json!([w, { "name": "Guardado", "isolate": true }]))["activeFloorId"].clone();
        let kept_folder = clone_of(&i, &w, 0);
        write(kept_folder.join("meu.txt"), "fica");
        assert_eq!(ok(&mut i, "floor.deleteIsolated", json!([w, kept, { "keepFolder": true }]))["removal"], json!({ "folder": "kept", "branch": "kept" }));
        assert_eq!([json!(read(kept_folder.join("meu.txt"))), json!(branches(&repo))], [json!("fica"), json!(["floor/guardado", "main"])]);
        let lost = ok(&mut i, "floor.create", json!([w, { "name": "Sem registro", "isolate": true }]))["activeFloorId"].clone();
        let lost_folder = clone_of(&i, &w, 0);
        std::fs::remove_dir_all(tmp.join("data/floors").join(&w).join(st(&lost))).unwrap();
        assert_eq!(refused(call(&mut i, "floor.deleteIsolated", json!([w, lost, { "discardChanges": true }]))), "no-record");
        let forgotten = ok(&mut i, "floor.deleteIsolated", json!([w, lost, { "forgetCheckout": true }]));
        assert_eq!([forgotten.get("removal").cloned().unwrap_or(Value::Null), json!(forgotten.get("floors").is_some()), json!(lost_folder.exists()), json!(branches(&repo).contains(&"floor/sem-registro".into()))], [Value::Null, json!(false), json!(true), json!(true)]);
    }

    #[test]
    fn pousar_andar_the_work_is_merged_the_floor_is_kept_or_goes_as_chosen_and_a_landing_that_did_not_happen_removes_nothing() {
        let (_tmp, mut i, w, stopped, repo) = iso_world();
        let first = ok(&mut i, "floor.create", json!([w, { "name": "Primeiro", "isolate": true }]))["activeFloorId"].clone();
        let folder = clone_of(&i, &w, 0);
        commit(&folder, "b.txt", "feito no andar\n", "muda b.txt");
        let seen = ok(&mut i, "floor.inspect", json!([w, first, "main"]));
        assert_eq!([&seen["isolated"], &seen["branchName"], &seen["groundBranch"], &seen["targets"], &seen["changed"], &seen["untracked"], &seen["commits"], &seen["files"]],
            [&json!(true), &json!("floor/primeiro"), &json!("main"), &json!(["main"]), &json!(0), &json!(0), &json!(1), &json!([{ "name": "b.txt", "additions": 1, "deletions": 0 }])]);
        let kept = ok(&mut i, "floor.land", json!([w, first, { "target": "main", "keepFloor": true }]));
        assert_eq!([kept["landing"]["status"].clone(), kept.get("removal").cloned().unwrap_or(Value::Null), json!(kept["floors"].as_array().unwrap().len()), json!(read(repo.join("b.txt"))), json!(folder.exists())], [json!("landed"), Value::Null, json!(1), json!("feito no andar\n"), json!(true)]);
        commit(&folder, "web/a.txt", "do andar\n", "muda a");
        commit(&repo, "web/a.txt", "do térreo\n", "muda a");
        let blocked = ok(&mut i, "floor.land", json!([w, first, { "target": "main", "removeBranch": true }]));
        assert_eq!([blocked["landing"].clone(), blocked.get("removal").cloned().unwrap_or(Value::Null), json!(blocked["floors"].as_array().unwrap().len()), json!(folder.exists()), json!(stopped.lock().unwrap().len())], [json!({ "status": "conflicts", "files": ["web/a.txt"] }), Value::Null, json!(1), json!(true), json!(0)]);
        ok(&mut i, "floor.switch", json!([w, null]));
        let second = ok(&mut i, "floor.create", json!([w, { "name": "Segundo", "isolate": true }]))["activeFloorId"].clone();
        let second_folder = clone_of(&i, &w, 1);
        commit(&second_folder, "c.txt", "outro trabalho\n", "muda c");
        let done = ok(&mut i, "floor.land", json!([w, second, { "target": "main", "removeBranch": true }]));
        assert_eq!([done["landing"]["status"].clone(), done["removal"].clone(), done["floors"].as_array().unwrap().iter().map(|f| f["name"].clone()).collect(), json!(second_folder.exists()), json!(branches(&repo)), json!(read(repo.join("c.txt")))],
            [json!("landed"), json!({ "folder": "removed", "branch": "removed" }), json!(["Primeiro"]), json!(false), json!(["floor/primeiro", "main"]), json!("outro trabalho\n")]);
        let plain = ok(&mut i, "floor.create", json!([w, { "name": "Simples" }]))["activeFloorId"].clone();
        assert_eq!(refused(call(&mut i, "floor.land", json!([w, plain, { "target": "main" }]))), "not-isolated");
        assert_eq!(ok(&mut i, "floor.inspect", json!([w, plain, null])), json!({ "isolated": false }));
    }

    #[test]
    fn a_floor_on_an_existing_folder_its_terminals_start_there_nothing_is_made_in_git_and_removing_the_floor_leaves_the_folder_alone() {
        let (tmp, mut i, w, _, repo) = iso_world();
        let chosen = tmp.join("outra pasta");
        std::fs::create_dir_all(chosen.join("sub")).unwrap();
        write(chosen.join("meu.txt"), "da pessoa");
        let shown = ok(&mut i, "floor.create", json!([w, { "name": "Em outra pasta", "folderPath": chosen.to_string_lossy() }]));
        let stored = fl(&i, &w, 0);
        assert_eq!([stored["folderPath"].clone(), stored["isFolderPicked"].clone(), stored["isolation"].clone(), shown["floors"][0]["folderPath"].clone(), json!(branches(&repo)), json!(tmp.join(".orkestri").exists())],
            [json!(chosen.to_string_lossy()), json!(true), Value::Null, json!(chosen.to_string_lossy()), json!(["main"]), json!(false)]);
        let (t1, t2) = ("bbbbbbbb-0000-4000-8000-000000000001", "bbbbbbbb-0000-4000-8000-000000000002");
        ok(&mut i, "node.create", json!([w, iso_terminal(t1, &repo)]));
        ok(&mut i, "node.create", json!([w, iso_terminal(t2, &repo.join("web"))]));
        let fields = |i: &Inner, id: &str| fl(i, &w, 0)["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap()["content"]["terminal"]["_0"].clone();
        let (f1, f2) = (fields(&i, t1), fields(&i, t2));
        assert_eq!([i.directory_for(&w, &f1), i.directory_for(&w, &f2)], [Some(chosen.clone()), Some(chosen.clone())]);
        std::fs::create_dir(chosen.join("web")).unwrap();
        assert_eq!(i.directory_for(&w, &f2), Some(chosen.join("web")));
        assert_eq!(ok(&mut i, "floor.inspect", json!([w, stored["id"], null])), json!({ "isolated": false }));
        ok(&mut i, "floor.delete", json!([w, stored["id"]]));
        assert_eq!([file(&i, &w)["floors"].clone(), json!(read(chosen.join("meu.txt")))], [Value::Null, json!("da pessoa")]);
        for input in [json!({ "folderPath": tmp.join("nada").to_string_lossy() }), json!({ "folderPath": chosen.join("meu.txt").to_string_lossy() }), json!({ "folderPath": "relativa" }), json!({ "folderPath": chosen.to_string_lossy(), "isolate": true })] {
            let mut all = input.clone();
            all["name"] = "x".into();
            assert_eq!(refused(call(&mut i, "floor.create", json!([w, all]))), "invalid-folder", "{input}");
        }
        assert_eq!([file(&i, &w)["floors"].clone(), json!(branches(&repo))], [Value::Null, json!(["main"])]);
    }

    #[test]
    fn a_floor_that_holds_ignored_files_is_not_removed_by_excluir_nor_by_a_landing_that_would_remove_it() {
        let (tmp, mut i, w, stopped, repo) = iso_world();
        commit(&repo, ".gitignore", "segredo.local\nnode_modules/\n", "muda .gitignore");
        let floor_id = ok(&mut i, "floor.create", json!([w, { "name": "Com ignorados", "isolate": true }]))["activeFloorId"].clone();
        let folder = clone_of(&i, &w, 0);
        commit(&folder, "b.txt", "feito no andar\n", "muda b");
        write(folder.join("segredo.local"), "TOKEN=sentinela\n");
        write(folder.join("node_modules/x.js"), "// sentinela\n");
        let kept = || [read(folder.join("segredo.local")), read(folder.join("node_modules/x.js"))];
        let project = || [git_in(&repo, &["rev-parse", "main"]), git_in(&repo, &["status", "--porcelain"]), git_in(&repo, &["diff", "--cached", "--name-only"]), repo.join("b.txt").exists().to_string()];
        let before = project();
        assert_eq!(ok(&mut i, "floor.inspect", json!([w, floor_id, "main"]))["ignored"], 2);
        assert_eq!(refused(call(&mut i, "floor.deleteIsolated", json!([w, floor_id, {}]))), "floor-has-changes");
        assert_eq!(refused(call(&mut i, "floor.land", json!([w, floor_id, { "target": "main" }]))), "floor-has-changes");
        assert_eq!(refused(call(&mut i, "floor.land", json!([w, floor_id, { "target": "main", "discardIgnored": "yes" }]))), "floor-has-changes");
        let state = json_of(tmp.join("data/floors").join(&w).join(st(&floor_id)).join("floor.json"))["state"].clone();
        assert_eq!((project(), kept(), stopped.lock().unwrap().len(), state), (before, ["TOKEN=sentinela\n".to_string(), "// sentinela\n".into()], 0, json!("ready")));
        let landed = ok(&mut i, "floor.land", json!([w, floor_id, { "target": "main", "keepFloor": true }]));
        assert_eq!([landed["landing"]["status"].clone(), json!(read(repo.join("b.txt")))], [json!("landed"), json!("feito no andar\n")]);
        commit(&folder, "c.txt", "mais trabalho\n", "muda c");
        let whole = ok(&mut i, "floor.inspect", json!([w, floor_id, "main"]));
        let head = git_in(&repo, &["rev-parse", "main"]);
        assert_eq!([whole["ignored"].clone(), whole["folders"].clone(), json!(whole["stamp"].is_string())], [json!(2), json!(1), json!(true)]);
        assert_eq!(refused(call(&mut i, "floor.land", json!([w, floor_id, { "target": "main", "discardIgnored": true, "confirmed": whole["stamp"] }]))), "floor-has-folders");
        assert_eq!(refused(call(&mut i, "floor.deleteIsolated", json!([w, floor_id, { "discardChanges": true, "confirmed": whole["stamp"], "removeBranch": "evenUnmerged" }]))), "floor-has-folders");
        assert_eq!([git_in(&repo, &["rev-parse", "main"]), repo.join("c.txt").exists().to_string()], [head, "false".into()]);
        assert_eq!(stopped.lock().unwrap().len(), 0);
        std::fs::remove_dir_all(folder.join("node_modules")).unwrap();
        let stamp = ok(&mut i, "floor.inspect", json!([w, floor_id, "main"]))["stamp"].clone();
        let done = ok(&mut i, "floor.land", json!([w, floor_id, { "target": "main", "discardIgnored": true, "confirmed": stamp }]));
        assert_eq!([done["landing"]["status"].clone(), done["removal"].clone(), json!(folder.exists()), json!(read(repo.join("c.txt")))], [json!("landed"), json!({ "folder": "removed", "branch": "kept" }), json!(false), json!("mais trabalho\n")]);
    }

    #[test]
    fn novo_andar_whose_floor_cannot_be_written_after_its_checkout_was_made_takes_back_the_checkout_the_branch_and_the_record() {
        // The file of the workspace is made read-only at the moment git adds the worktree: the write of the floor then fails.
        let (tmp, mut i, w, _, repo) = iso_world();
        git_in(&repo, &["branch", "de-antes"]);
        let before = [git_in(&repo, &["rev-parse", "HEAD"]), git_in(&repo, &["status", "--porcelain"])];
        let doc = tmp.join("data/workspaces").join(&w).join("workspace.json");
        let file_before = read(&doc);
        let seen: Arc<Mutex<Vec<bool>>> = Default::default();
        let (lock, s, folder) = (doc.clone(), seen.clone(), tmp.join(".orkestri/floors/projeto--floor-falha-tarde"));
        i.iso.git = Box::new(move |args, cwd| {
            let done = test_git(args, cwd);
            if args.first() == Some(&"worktree") && args.get(1) == Some(&"add") {
                s.lock().unwrap().push(folder.join("web/a.txt").exists());
                let mut p = std::fs::metadata(&lock).unwrap().permissions();
                p.set_readonly(true);
                std::fs::set_permissions(&lock, p).unwrap();
            }
            done
        });
        let e = call(&mut i, "floor.create", json!([w, { "name": "Falha Tarde", "isolate": true }]));
        let mut p = std::fs::metadata(&doc).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        std::fs::set_permissions(&doc, p).unwrap();
        assert!(e.is_err());
        assert_eq!(*seen.lock().unwrap(), [true], "the checkout really existed when the write failed");
        assert_eq!([json!(tmp.join(".orkestri/floors/projeto--floor-falha-tarde").exists()), json!(branches(&repo)), json!(tmp.join("data/floors").join(&w).exists() && !names(tmp.join("data/floors").join(&w)).is_empty())],
            [json!(false), json!(["de-antes", "main"]), json!(false)]);
        assert_eq!(git_in(&repo, &["worktree", "list", "--porcelain"]).lines().filter(|l| l.starts_with("worktree ")).count(), 1);
        assert_eq!([git_in(&repo, &["rev-parse", "HEAD"]), git_in(&repo, &["status", "--porcelain"])], before);
        assert_eq!(read(&doc), file_before);
    }

    #[test]
    fn excluir_andar_a_file_written_when_the_terminals_are_stopped_after_the_choice_was_made_is_not_lost() {
        let (tmp, mut i, w, _, repo) = iso_world();
        let floor_id = ok(&mut i, "floor.create", json!([w, { "name": "Parada", "isolate": true }]))["activeFloorId"].clone();
        let folder = clone_of(&i, &w, 0);
        let stops = Arc::new(Mutex::new(0));
        let (f, n) = (folder.clone(), stops.clone());
        i.o.terminal = Box::new(move |m, _| {
            if m == "terminal.kill" {
                let mut k = n.lock().unwrap();
                if *k == 0 { std::fs::write(f.join("ao-parar.log"), "escrito ao parar
").unwrap(); }
                *k += 1;
            }
            Ok(Value::Null)
        });
        ok(&mut i, "node.create", json!([w, iso_terminal("bbbbbbbb-0000-4000-8000-0000000000a1", &repo)]));
        write(folder.join("rascunho.txt"), "não rastreado");
        let seen = ok(&mut i, "floor.inspect", json!([w, floor_id, null]));
        let choice = json!({ "discardChanges": true, "confirmed": seen["stamp"] });
        assert_eq!([&seen["changed"], &seen["untracked"], &seen["ignored"]], [&json!(0), &json!(1), &json!(0)]);
        let state = |i: &Inner| (fl(i, &w, 0)["id"].clone(), read(folder.join("rascunho.txt")), read(folder.join("ao-parar.log")), json_of(tmp.join("data/floors").join(&w).join(st(&floor_id)).join("floor.json"))["state"].clone(), branches(&repo).contains(&"floor/parada".into()));
        assert_eq!(refused(call(&mut i, "floor.deleteIsolated", json!([w, floor_id, choice]))), "floor-has-changes");
        assert_eq!(*stops.lock().unwrap(), 1);
        assert_eq!(state(&i), (floor_id.clone(), "não rastreado".into(), "escrito ao parar
".into(), json!("ready"), true));
        assert_eq!(refused(call(&mut i, "floor.deleteIsolated", json!([w, floor_id, choice]))), "floor-has-changes");
        assert_eq!(*stops.lock().unwrap(), 1, "refused before any terminal is touched");
        let again = ok(&mut i, "floor.inspect", json!([w, floor_id, null]));
        assert_eq!([again["untracked"].clone(), json!(again["stamp"] == seen["stamp"])], [json!(2), json!(false)]);
        let gone = ok(&mut i, "floor.deleteIsolated", json!([w, floor_id, { "discardChanges": true, "confirmed": again["stamp"] }]));
        assert_eq!([gone["removal"].clone(), json!(gone.get("floors").is_some()), json!(folder.exists())], [json!({ "folder": "removed", "branch": "kept" }), json!(false), json!(false)]);
    }

    #[test]
    fn pousar_andar_the_choice_to_lose_the_ignored_items_does_not_lose_a_file_the_floor_gained_during_the_landing() {
        let (tmp, mut i, w, _, repo) = iso_world();
        commit(&repo, ".gitignore", "segredo.local
node_modules/
", "muda .gitignore");
        let floor_id = ok(&mut i, "floor.create", json!([w, { "name": "Durante", "isolate": true }]))["activeFloorId"].clone();
        let folder = clone_of(&i, &w, 0);
        commit(&folder, "b.txt", "feito no andar
", "muda b");
        write(folder.join("segredo.local"), "TOKEN=sentinela
");
        let seen = ok(&mut i, "floor.inspect", json!([w, floor_id, "main"]));
        let head = git_in(&repo, &["rev-parse", "main"]);
        assert_eq!([&seen["changed"], &seen["untracked"], &seen["ignored"], &seen["folders"]], [&json!(0), &json!(0), &json!(1), &json!(0)]);
        for options in [json!({ "discardIgnored": true }), json!({ "discardIgnored": true, "confirmed": "not a state" }), json!({ "discardChanges": true })] {
            let mut all = options.clone();
            all["target"] = "main".into();
            assert_eq!(refused(call(&mut i, "floor.land", json!([w, floor_id, all]))), "floor-has-changes", "{options}");
            assert_eq!([git_in(&repo, &["rev-parse", "main"]), repo.join("b.txt").exists().to_string()], [head.clone(), "false".into()]);
        }
        let armed = Arc::new(Mutex::new(true));
        let (a, f) = (armed.clone(), folder.clone());
        i.iso.git = Box::new(move |args, cwd| {
            if args.first() == Some(&"merge") && std::mem::replace(&mut *a.lock().unwrap(), false) {
                std::fs::write(f.join("novo-durante.txt"), "apareceu durante o pouso
").unwrap();
            }
            test_git(args, cwd)
        });
        let answer = ok(&mut i, "floor.land", json!([w, floor_id, { "target": "main", "discardIgnored": true, "confirmed": seen["stamp"] }]));
        assert_eq!([answer["landing"]["status"].clone(), answer["removal"].clone()], [json!("landed"), json!({ "folder": "kept", "branch": "kept", "because": "floor-has-changes", "changed": 0, "untracked": 1, "ignored": 1, "folders": 0 })]);
        assert_eq!([read(folder.join("novo-durante.txt")), read(folder.join("segredo.local"))], ["apareceu durante o pouso
", "TOKEN=sentinela
"]);
        assert_eq!([json!(answer["floors"].as_array().unwrap().len()), json_of(tmp.join("data/floors").join(&w).join(st(&floor_id)).join("floor.json"))["state"].clone(), json!(branches(&repo).contains(&"floor/durante".into())), json!(read(repo.join("b.txt")))],
            [json!(1), json!("ready"), json!(true), json!("feito no andar
")]);
    }
}
