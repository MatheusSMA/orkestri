//! Port of desktop/ipc.cjs (workspaces, cards, connections, notes, preferences, sidebar) and of the handler
//! table main.cjs builds over it: which method goes where, and what is told after a change.
use crate::*;
use ork_store::public_shape::{node_to_disk, node_to_public, workspace_to_public};

const ROPE_POINTS: usize = 21;

// The changes the core and the page are told of (main.cjs), besides node.create and node.patch, which tell themselves.
const TOLD: &[&str] = & ["workspace.create", "workspace.delete", "workspace.rename", "node.deleteMany", "node.setFrame", "node.setFlags", "node.raise",
    "connection.createTerminalConnection", "connection.createNoteConnection", "connection.createNoteToNoteConnection", "connection.createPortalConnection", "connection.createPortalToPortalConnection", "connection.createCellConnection", "connection.createTerminalLink", "connection.delete", "connection.setColor",
    "band.create", "band.select", "band.move", "band.resize", "band.dissolve", "band.update", "band.addMembers", "band.removeMember", "band.moveMember", "band.moveMemberTo", "noteStack.insert", "noteStack.drop", "noteStack.reorder",
    "group.create", "group.dissolve", "group.update", "group.restore", "noteStack.create", "noteStack.front", "noteStack.spill", "noteStack.unstack", "noteStack.rename", "floor.create", "floor.switch", "floor.rename",
    "floor.delete", "floor.deleteIsolated", "floor.land", "floor.setStatus", "workspace.setIcon", "workspace.setPinned", "workspace.update", "workspace.setUnloaded", "workspace.setWsl", "workspace.duplicate", "workspace.fromNodes", "workspace.moveNodes", "workspace.archive", "workspace.unarchive", "workspace.import", "note.rename", "note.moveFile", "note.saveInApp", "drawing.create", "drawing.patch", "drawing.deleteMany", "partitura.apply"];

pub(crate) fn shown(r: &Value) -> Value {
    workspace_to_public(&r["workspace"], r["generation"].as_str().unwrap_or(""))
}

/// A card of the draft by id, of a kind when one is named: its own, or the one it is linked as (BUGS #101: the folder
/// of an extension's terminal is patched as an `appWindow`, which "Mudar pasta" was refused).
pub(crate) fn find(draft: &Value, node_id: &str, kind: Option<&str>) -> R<usize> {
    let i = node_at(draft, node_id).ok_or_else(|| store("unknown-node", node_id))?;
    if kind.is_some_and(|k| link_kind(&draft["nodes"][i]) != k && kind_of(&draft["nodes"][i]) != k) {
        return Err(store("wrong-node-kind", node_id));
    }
    Ok(i)
}

/// The kind a card is linked as: an extension's terminal (own, owner request 2026-11-20, BUGS #97: a window card marked
/// `terminal`) as a terminal, so its links are a terminal's (`connections` with another terminal, its notes, its portals).
fn link_kind(node: &Value) -> &str {
    if node["content"]["appWindow"]["_0"]["terminal"] == true { "terminal" } else { kind_of(node) }
}

fn centre(node: &Value) -> [f64; 2] {
    let fr = &node["frame"];
    [f(&fr[0][0]) + f(&fr[1][0]) / 2.0, f(&fr[0][1]) + f(&fr[1][1]) / 2.0]
}
// SPEC_DEVIATION of the JS: an own straight line of 21 points between the two cards.
pub fn rope(from: &Value, to: &Value) -> Value {
    let (a, b) = (centre(from), centre(to));
    (0..ROPE_POINTS).map(|i| {
        let t = i as f64 / (ROPE_POINTS - 1) as f64;
        json!([num(a[0] + (b[0] - a[0]) * t), num(a[1] + (b[1] - a[1]) * t)])
    }).collect()
}

// A name the person gives a note file, taken as it is typed or refused, never repaired.
fn note_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    let stem = lower.split('.').next().unwrap_or("");
    let reserved = ["con", "prn", "aux", "nul"].contains(&stem) || ((stem.starts_with("com") || stem.starts_with("lpt")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit());
    !name.is_empty() && utf16(name) <= 200 && name == name.trim() && !name.ends_with('.') && !reserved
        && !name.chars().any(|c| "\\/:*?\"<>|".contains(c) || c <= '\u{1f}' || c == '\u{7f}')
}

fn note_of(draft: &Value, i: usize) -> &Value {
    &draft["nodes"][i]["content"]["stickyNote"]["_0"]
}
fn file_names(nodes: &[Value]) -> std::collections::HashSet<String> {
    nodes.iter().filter_map(|n| n["content"]["stickyNote"]["_0"]["fileName"].as_str()).filter(|s| !s.is_empty()).map(str::to_lowercase).collect()
}

impl Inner {
    pub(crate) fn dispatch(&mut self, m: &str, a: &[Value], g: &str) -> R<Value> {
        let result = self.handle(m, a, g)?;
        if TOLD.contains(&m) {
            self.told(m, a, &result);
        }
        if m == "floor.create" || m == "floor.switch" {
            (self.o.start_stored)();
        }
        Ok(result)
    }

    fn handle(&mut self, m: &str, a: &[Value], g: &str) -> R<Value> {
        let s = |i: usize| a[i].as_str().unwrap_or("");
        let ids = |i: usize| a[i].as_array().unwrap().iter().map(|v| st(v).to_string()).collect::<Vec<String>>();
        let opt = |i: usize| a[i].as_str().map(str::to_string);
        match m {
            "workspace.create" => Ok(shown(&self.ws.create(&a[0])?)),
            "workspace.list" => Ok(self.ws.list()?.iter().map(|item| if item["readOnly"] == true { item.clone() } else { shown(item) }).collect()),
            "workspace.switch" => Ok(shown(&self.ws.switch_to(s(0))?)),
            "workspace.delete" => self.workspace_delete(s(0)),
            "workspace.getActiveId" => Ok(self.ws.active_id()?.map_or(Value::Null, Value::from)),
            "workspace.setCamera" => self.ws.set_camera(s(0), &a[1], &a[2]).map(|_| json!(true)),
            "workspace.setSimpleView" => self.ws.set_simple_view(s(0), &a[1]).map(|_| json!(true)), // simple
            "workspace.rename" => {
                if s(1).trim().is_empty() {
                    return Err(store("invalid-name", ""));
                }
                self.ws.assert_current(s(0), g)?;
                Ok(shown(&self.ws.rename(s(0), s(1))?))
            }
            "workspace.setIcon" => {
                self.ws.assert_current(s(0), g)?;
                Ok(shown(&self.ws.set_icon(s(0), s(1))?))
            }
            "workspace.setPinned" => self.workspace_set_pinned(g, s(0), a[1] == true),
            "workspace.update" => self.workspace_update(g, s(0), &a[1]),
            "workspace.setUnloaded" => self.workspace_set_unloaded(g, s(0), a[1] == true),
            "workspace.setWsl" => self.workspace_set_wsl(g, s(0), a[1].as_str()),
            "workspace.duplicate" => self.workspace_duplicate(s(0)),
            "workspace.fromNodes" => self.workspace_from_nodes(g, s(0), &ids(1)),
            "workspace.moveNodes" => self.workspace_move_nodes(g, s(0), &ids(1), s(2)),
            "workspace.archive" => self.workspace_archive(g, s(0), &ids(1)),
            "workspace.unarchive" => self.workspace_unarchive(g, s(0), s(1), a[2].as_object().map(|p| (p["x"].as_f64().unwrap_or(0.0), p["y"].as_f64().unwrap_or(0.0)))),
            "workspace.export" => self.workspace_export(s(0)),
            "workspace.import" => self.workspace_import(),
            "node.create" => self.node_create(g, s(0), a[1].clone()),
            "node.patch" => self.node_patch(g, s(0), s(1), &a[2]),
            "node.deleteMany" => self.node_delete_many(g, s(0), &ids(1)),
            "node.duplicate" => self.duplicate(g, s(0), s(1), &a[2]),
            "node.setFrame" => {
                let (fr, at) = (&a[2], self.now());
                let (w, h) = (f(&fr["width"]), f(&fr["height"]));
                if !(40.0..=20000.0).contains(&w) || !(40.0..=20000.0).contains(&h) {
                    return Err(store("invalid-frame", s(1)));
                }
                let mut resized = None;
                let done = self.change(g, s(0), |d, _| {
                    let i = find(d, s(1), None)?;
                    let node = &mut d["nodes"][i];
                    if (f(&node["frame"][1][0]), f(&node["frame"][1][1])) != (w, h) {
                        resized = node["content"]["terminal"]["_0"]["assignedRoleId"].as_str().map(str::to_owned);
                    }
                    node["frame"] = json!([[fr["x"], fr["y"]], [fr["width"], fr["height"]]]);
                    node["lastModifiedAt"] = at.into();
                    Ok(())
                })?;
                if let Some(role) = resized {
                    self.role_sized(&role, json!([fr["width"], fr["height"]]));
                }
                Ok(done)
            }
            "node.setFlags" => {
                let (flags, at) = (a[2].as_object().unwrap(), self.now());
                if flags.is_empty() || flags.iter().any(|(k, v)| !(k == "isLocked" || k == "isRedacted") || !v.is_boolean()) {
                    return Err(store("invalid-flags", s(1)));
                }
                self.change(g, s(0), |d, _| {
                    let i = find(d, s(1), None)?;
                    for (k, v) in flags {
                        d["nodes"][i][k] = v.clone();
                    }
                    d["nodes"][i]["lastModifiedAt"] = at.into();
                    Ok(())
                })
            }
            // Own (owner request 2026-11-18): the card goes above every other (zIndex = the highest + 1), unless it is
            // locked or already alone on top, as dragging a card raises it in the original.
            "node.raise" => {
                let at = self.now();
                self.change(g, s(0), |d, _| {
                    let i = find(d, s(1), None)?;
                    let z = |n: &Value| n["zIndex"].as_f64().unwrap_or(0.0);
                    let top = d["nodes"].as_array().into_iter().flatten().enumerate().filter(|(j, _)| *j != i).map(|(_, n)| z(n)).fold(0.0, f64::max);
                    if d["nodes"][i]["isLocked"] == true || z(&d["nodes"][i]) > top {
                        return Ok(());
                    }
                    d["nodes"][i]["zIndex"] = json!(top + 1.0);
                    d["nodes"][i]["lastModifiedAt"] = at.into();
                    Ok(())
                })
            }
            "noteStack.create" => self.change(g, s(0), |d, t| note_stacks::stack(d, &ids(1), t).map(drop)),
            "noteStack.front" => self.change(g, s(0), |d, t| note_stacks::front(d, s(1), s(2), &(t.now)())),
            "noteStack.spill" => self.change(g, s(0), |d, t| note_stacks::spill(d, s(1), s(2), &a[3], &(t.now)())),
            "noteStack.unstack" => self.change(g, s(0), |d, t| note_stacks::unstack(d, s(1), &(t.now)())),
            "noteStack.rename" => self.change(g, s(0), |d, t| note_stacks::rename(d, s(1), &a[2], &(t.now)())),
            "noteStack.insert" => self.change(g, s(0), |d, t| note_stacks::insert(d, s(1), s(2), opt(3).as_deref(), &(t.now)())),
            "noteStack.drop" => self.change(g, s(0), |d, t| note_stacks::drop(d, s(1), s(2), &(t.now)())),
            "noteStack.reorder" => self.change(g, s(0), |d, t| note_stacks::reorder(d, s(1), f(&a[2]), f(&a[3]), &(t.now)())),
            "group.create" => self.change(g, s(0), |d, t| card_groups::group(d, &ids(1), t).map(drop)),
            "group.dissolve" => self.change(g, s(0), |d, _| card_groups::ungroup(d, &ids(1))),
            "group.update" => self.change(g, s(0), |d, _| card_groups::update(d, s(1), &a[2])),
            "group.restore" => self.change(g, s(0), |d, _| card_groups::restore(d, &a[1])),
            "band.create" => self.change(g, s(0), |d, t| bands::create(d, &ids(1), t).map(drop)),
            "band.select" => self.change(g, s(0), |d, t| bands::select(d, s(1), s(2), &(t.now)())),
            "band.move" => self.change(g, s(0), |d, t| bands::move_to(d, s(1), f(&a[2]["x"]), f(&a[2]["y"]), &(t.now)())),
            "band.resize" => self.change(g, s(0), |d, t| bands::resize(d, s(1), &a[2], &(t.now)())),
            "band.dissolve" => self.change(g, s(0), |d, t| bands::dissolve(d, s(1), &(t.now)())),
            "band.update" => self.change(g, s(0), |d, t| bands::update(d, s(1), &a[2], &(t.now)())),
            "band.addMembers" => self.change(g, s(0), |d, t| bands::add_members(d, s(1), &ids(2), a[3] == true, t)),
            "band.removeMember" => self.change(g, s(0), |d, t| {
                let emptied = bands::remove_member(d, s(1), s(2), &a[3], &(t.now)())?;
                if let Some(id) = emptied {
                    list(d, "nodes").retain(|n| n["id"] != id.as_str());
                }
                Ok(())
            }),
            "band.moveMember" => self.change(g, s(0), |d, t| bands::move_member(d, s(1), s(2), f(&a[3]), &(t.now)())),
            "band.moveMemberTo" => self.change(g, s(0), |d, t| {
                if let Some(id) = bands::move_member_to(d, s(1), s(2), s(3), t)? {
                    list(d, "nodes").retain(|n| n["id"] != id.as_str());
                }
                Ok(())
            }),
            "connection.createTerminalConnection" => self.connect(g, a, "connections", ["terminal", "terminal"], ["terminalIdA", "terminalIdB"]),
            "connection.createNoteConnection" => self.connect(g, a, "noteConnections", ["terminal", "stickyNote"], ["", ""]),
            // SPEC_DEVIATION of the JS: own field names after the sampled note connection.
            "connection.createNoteToNoteConnection" => self.connect(g, a, "noteToNoteConnections", ["stickyNote", "stickyNote"], ["noteNodeIdA", "noteNodeIdB"]),
            "connection.createPortalConnection" => self.connect(g, a, "portalConnections", ["terminal", "portal"], ["", ""]),
            "connection.createPortalToPortalConnection" => self.connect(g, a, "portalToPortalConnections", ["portal", "portal"], ["portalNodeIdA", "portalNodeIdB"]),
            // Own (owner request 2026-11-19, BUGS #75): notebook cells of a pipeline, A runs before B.
            // Own (owner request 2026-11-20, BUGS #110): or two blocks of a service (n8n nodes), A feeding B.
            "connection.createCellConnection" => {
                let block = self.ws.get(s(0)).ok().is_some_and(|r| node_at(&r["workspace"], s(1)).is_some_and(|i| kind_of(&r["workspace"]["nodes"][i]) == "serviceBlock"));
                let kind = if block { "serviceBlock" } else { "notebookCell" };
                self.connect(g, a, "cellConnections", [kind, kind], ["cellNodeIdA", "cellNodeIdB"])
            }
            "connection.createTerminalLink" => self.terminal_link(g, s(0), s(1), &a[2]),
            "connection.delete" => self.change(g, s(0), |d, _| {
                let lists: Vec<&str> = ["connections", "noteConnections", "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "cellConnections", "terminalLinks"].into_iter().filter(|l| truthy(&d[*l])).collect();
                if !lists.iter().any(|l| d[*l].as_array().is_some_and(|v| v.iter().any(|link| link["id"] == s(1)))) {
                    return Err(store("unknown-connection", s(1)));
                }
                for l in lists {
                    if let Some(v) = d[l].as_array_mut() {
                        v.retain(|link| link["id"] != s(1));
                    }
                }
                Ok(())
            }),
            // Own (owner request 2026-12-01, BUGS #462): one link's own colour ("#rrggbb"), or none for the rope's.
            "connection.setColor" => self.change(g, s(0), |d, _| {
                let color = a[2].as_str().filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|h| h.is_ascii_hexdigit()));
                let lists = ["connections", "noteConnections", "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "cellConnections", "terminalLinks"];
                for l in lists {
                    for link in d[l].as_array_mut().into_iter().flatten().filter(|link| link["id"] == s(1)) {
                        match color {
                            Some(c) => link["color"] = json!(c),
                            None => { link.as_object_mut().map(|o| o.remove("color")); }
                        }
                        return Ok(());
                    }
                }
                Err(store("unknown-connection", s(1)))
            }),
            "drawing.create" => self.drawing_create(g, s(0), &a[1]),
            "drawing.patch" => self.drawing_patch(g, s(0), s(1), &a[2]),
            "drawing.deleteMany" => self.drawing_delete(g, s(0), &ids(1)),
            "note.read" => {
                let name = self.note_file(s(0), s(1))?;
                Ok(self.ws.read_note(s(0), &name)?.unwrap_or_default().into())
            }
            "note.reveal" => {
                let name = self.note_file(s(0), s(1))?;
                let file = self.ws.note_location(s(0), &name)?;
                if !file.exists() {
                    return Err(store("note-file-missing", s(1)));
                }
                (self.o.reveal)(&file).map_err(foreign)?;
                Ok(json!(true))
            }
            "note.write" => {
                self.ws.assert_current(s(0), g)?;
                let name = self.note_file(s(0), s(1))?;
                self.ws.write_note(s(0), &name, s(2))?;
                Ok(json!(true))
            }
            "note.rename" => self.note_rename(g, s(0), s(1), s(2)),
            "note.moveFile" => self.note_move(g, s(0), s(1)),
            "note.saveInApp" => self.note_save_in_app(g, s(0), s(1)),
            "note.mediaDir" => Ok(self.media_dir(s(0))?.to_string_lossy().into()),
            "note.importImage" => self.import_image(s(0), s(1)),
            "file.revealAttachment" => {
                let file = self.attached(s(0), s(1))?;
                (self.o.reveal)(&file).map_err(foreign)?;
                Ok(json!(true))
            }
            "file.openAttachment" => self.open_attachment(s(0), s(1)),
            "file.list" => self.file_list(s(0), s(1)),
            "file.read" => self.file_read(s(0), s(1)),
            "file.write" => self.file_write(s(0), s(1), s(2)),
            "file.delete" => self.file_delete(s(0), s(1)),
            "file.reveal" => self.file_reveal(s(0), s(1)),
            "file.search" => self.file_search(s(0), s(1), s(2)),
            "preferences.get" => Ok(Value::Object(self.root.preferences_get()?)),
            "preferences.set" => self.preferences_set(&a[0]),
            "appState.get" => {
                let state = self.root.app_state.get()?;
                Ok(json!({ "hasCompletedOnboarding": state.get("hasCompletedOnboarding") == Some(&json!(true)), "hasSeenFloorOnboarding": state.get("hasSeenFloorOnboarding") == Some(&json!(true)) }))
            }
            "appState.setHasSeenFloorOnboarding" => self.root.app_state.set(json!({ "hasSeenFloorOnboarding": a[0] })).map(|_| json!(true)),
            "appState.setOnboardingCompleted" => self.root.app_state.set(json!({ "hasCompletedOnboarding": a[0] })).map(|_| json!(true)),
            "sidebar.get" => self.sidebar(),
            "sidebar.createGroup" => {
                if s(0).trim().is_empty() {
                    return Err(store("invalid-name", ""));
                }
                let id = self.t.id();
                self.layout_change(|layout| {
                    let n = layout["groups"].as_array().unwrap().len();
                    list(layout, "groups").push(json!({ "id": id, "name": s(0).trim(), "isExpanded": true, "items": [], "sortOrder": n }));
                    Ok(())
                })
            }
            "sidebar.moveWorkspace" => {
                self.ws.get(s(0))?; // an unknown workspace is refused
                self.layout_change(|layout| {
                    let group = opt(1);
                    if let Some(gid) = &group
                        && !layout["groups"].as_array().unwrap().iter().any(|x| x["id"] == gid.as_str()) {
                            return Err(store("unknown-group", gid));
                        }
                    sidebar_folders::detach(layout, s(0));
                    let entry = json!({ "workspace": { "id": s(0) } });
                    match group {
                        Some(gid) => {
                            let g = layout["groups"].as_array_mut().unwrap().iter_mut().find(|x| x["id"] == gid.as_str()).unwrap();
                            list(g, "items").push(entry);
                        }
                        None => {
                            let top = list(layout, "topLevelItems");
                            let at = top.iter().position(|item| a[2].is_string() && item["workspace"]["id"] == a[2]).unwrap_or(0);
                            top.insert(at, entry);
                        }
                    }
                    Ok(())
                })
            }
            "sidebar.setGroupExpanded" => self.group_change(s(0), |layout, i| { layout["groups"][i]["isExpanded"] = a[1].clone(); Ok(()) }),
            "sidebar.renameGroup" => {
                if s(1).trim().is_empty() {
                    return Err(store("invalid-name", ""));
                }
                self.group_change(s(0), |layout, i| { layout["groups"][i]["name"] = s(1).trim().into(); Ok(()) })
            }
            "sidebar.deleteGroup" => self.group_change(s(0), |layout, i| {
                let items = layout["groups"][i]["items"].as_array().cloned().unwrap_or_default();
                let mut top = layout["topLevelItems"].as_array().cloned().unwrap_or_default();
                for item in items {
                    let id = &item["workspace"]["id"];
                    if sidebar_folders::folder_of(&item).is_some() || (truthy(id) && !top.iter().any(|o| &o["workspace"]["id"] == id)) {
                        top.push(item);
                    }
                }
                layout["topLevelItems"] = top.into();
                let gid = s(0);
                list(layout, "groups").retain(|x| x["id"] != gid);
                Ok(())
            }),
            "sidebar.createFolder" => {
                let known: Vec<String> = self.ws.list()?.iter().filter_map(|item| item["workspace"]["id"].as_str().map(str::to_string)).collect();
                let id = self.t.id();
                self.layout_change(|layout| sidebar_folders::create(layout, &known, &a[0], opt(1).as_deref(), opt(2).as_deref(), id).map(drop))
            }
            "sidebar.moveWorkspaceToFolder" => {
                self.ws.get(s(0))?;
                self.layout_change(|layout| sidebar_folders::move_workspace_in(layout, s(0), s(1)))
            }
            "sidebar.setFolderExpanded" => self.layout_change(|layout| sidebar_folders::set_expanded(layout, s(0), a[1] == true)),
            "sidebar.renameFolder" => self.layout_change(|layout| sidebar_folders::rename(layout, s(0), &a[1])),
            "sidebar.deleteFolder" => self.layout_change(|layout| sidebar_folders::remove(layout, s(0))),
            "sidebar.moveFolder" => self.layout_change(|layout| sidebar_folders::move_folder(layout, s(0), opt(1).as_deref())),
            "terminal.write" | "terminal.getScrollback" | "terminal.kill" | "terminal.processList" | "terminal.processStop" | "terminal.sessionState" | "terminal.resize" | "terminal.start" => {
                (self.o.terminal)(m, a).map_err(foreign)
            }
            "terminal.unload" | "terminal.reload" => self.unload(g, s(0), s(1), m == "terminal.reload"),
            "floor.create" => self.floor_create(g, s(0), &a[1]),
            "floor.switch" => self.floor_switch(g, s(0), opt(1).as_deref()),
            "floor.rename" => self.floor_rename(g, s(0), s(1), &a[2]),
            "floor.setStatus" => self.floor_set_status(g, s(0), s(1), &a[2]),
            "floor.delete" => self.floor_delete(g, s(0), s(1)),
            "floor.deleteIsolated" => self.floor_delete_isolated(g, s(0), s(1), &a[2]),
            "floor.land" => self.floor_land(g, s(0), s(1), &a[2]),
            "floor.inspect" => self.floor_inspect(s(0), s(1), opt(2).as_deref()),
            "floor.canIsolate" => self.floor_can_isolate(s(0)),
            "floor.unload" => self.floor_unload(s(0), opt(1).as_deref()),
            "routine.list" => self.routine_list(),
            "routine.save" => self.routine_save(&a[0]),
            "routine.setEnabled" => self.routine_set_enabled(s(0), a[1] == true),
            "routine.delete" => self.routine_delete(s(0)),
            "routine.run" => self.routine_fire(s(0), true).map(Value::from),
            "routine.clearHistory" => self.routine_clear_history(),
            "partitura.list" => self.partitura_list(),
            "partitura.create" => self.partitura_create(g, s(0), &a[1]),
            "partitura.update" => self.partitura_update(g, s(0), s(1), &ids(2)),
            "partitura.edit" => self.partitura_edit(s(0), &a[1]),
            "partitura.delete" => self.partitura_delete(s(0)),
            "partitura.export" => self.partitura_export(s(0)),
            "partitura.import" => self.partitura_import(),
            "partitura.apply" => self.partitura_apply(g, s(0), s(1), &a[2]),
            "ide.list" => self.ide_list(),
            "ide.open" => {
                let current = self.ide_current();
                self.ide_open(s(0), &current)
            }
            "ide.choose" => self.ide_choose(g, s(0), s(1)),
            "data.storageLocation" => Ok(self.root.root.to_string_lossy().into()),
            "data.backupNow" => self.data_backup_now(),
            "data.listBackups" => data::list(&self.root.root).map(Value::from),
            "data.lastBackupAt" => Ok(data::list(&self.root.root)?.first().map_or(Value::Null, |b| b["createdAt"].clone())),
            "data.deleteBackup" => data::delete_backup(&self.root.root, s(0)),
            "data.exportBackup" => self.data_export(),
            "data.pickBackupToImport" => self.data_pick(),
            "data.importBackup" => self.data_import(s(0), s(1)),
            "data.moveStorage" => self.data_move(),
            "data.deleteAll" => self.data_delete_all(),
            "data.clearGlobalPortalStorage" => (self.o.portal_storage)(portal::PARTITION).map(|_| json!(true)).map_err(foreign),
            "portal.capture" => self.portal_capture(s(0), s(1), f(&a[2]) as u64, &a[3]),
            "portal.copyScreenshot" => self.portal_copy(s(0), s(1), f(&a[2]) as u64),
            "portal.ask" => self.portal_ask(s(0), s(1), s(2), s(3), s(4)),
            "portal.openInBrowser" => self.portal_open(s(0), s(1)),
            "chat.read" => self.chat_read(s(0), s(1)),
            "chat.send" => self.chat_send(s(0), s(1), s(2)),
            "chat.clear" => self.chat_clear(s(0), s(1), &a[2]),
            "prompter.deliver" => {
                if a[2].as_array().unwrap().iter().any(|segment| segment["kind"] != "text") {
                    return Err(refuse("Orkestri core", "unsupported-segment", "only text segments are delivered in this version"));
                }
                (self.o.deliver)(s(0), s(1)).map_err(foreign)?;
                Ok(Value::Null)
            }
            "agent.assignRole" => self.role_assign(g, s(0), opt(1).as_deref()),
            "roles.discover" => self.roles_discover(s(0)),
            "clipboard.readText" => {
                let text = (self.o.clipboard_text)().map_err(foreign)?;
                Ok(text.chars().scan(0usize, |n, c| { *n += c.len_utf16(); (*n <= 100000).then_some(c) }).collect::<String>().into())
            }
            "dialog.pickFolder" => {
                let options = match a[0].as_str().filter(|s| !s.is_empty()) {
                    Some(start) => json!({ "properties": ["openDirectory"], "defaultPath": start }),
                    None => json!({ "properties": ["openDirectory"] }),
                };
                let folder = (self.o.open_dialog)(&options).map_err(foreign)?.into_iter().next().filter(|f| !f.is_empty());
                if let Some(folder) = &folder
                    && let Some(active) = self.ws.active_id()? {
                        self.chose(&active, folder);
                    }
                Ok(folder.map_or(Value::Null, Value::from))
            }
            "updates.state" | "updates.check" | "updates.restartAndInstall" | "updates.peek" if self.updates.is_some() => self.updates_call(m),
            "savedPrompts.save" | "savedPrompts.visible" | "savedPrompts.delete" | "savedPrompts.undoDelete" | "prompter.serialize" | "agentUsage.getState" | "agentUsage.refreshAll"
            | "accounts.providers" | "gitHosts.configure" | "gitHosts.checkAccount" | "skills.sync" | "profiles.list" | "profiles.create" | "profiles.rename" | "profiles.select" | "profiles.delete" => {
                (self.o.core)(m, a).map_err(foreign)
            }
            _ => Err(bridge("not-implemented", m)),
        }
    }

    pub(crate) fn now(&self) -> String {
        (self.t.now)()
    }

    /// `workspaces.mutate` answered in the public shape.
    pub(crate) fn change(&mut self, g: &str, id: &str, apply: impl FnOnce(&mut Value, &mut Tools) -> R<()>) -> R<Value> {
        let t = &mut self.t;
        Ok(shown(&self.ws.mutate(id, g, |d| apply(d, t))?))
    }

    /// Own (owner report 52, 2026-11-19): a terminal linked to anything on the canvas, so its agent can look at it
    /// (`orkestri see`). `target` is `{ targetId }` (a card, a group or a drawing) or a region `{ x, y, width, height }`,
    /// with an optional `name`. A note, a portal or another terminal gets its own typed connection (what the core reads
    /// for them); anything else one entry of `terminalLinks` { id, createdAt, terminalId, targetId | region, name?, ropePoints }.
    fn terminal_link(&mut self, g: &str, id: &str, terminal: &str, target: &Value) -> R<Value> {
        if let Some(x) = target["targetId"].as_str() {
            let d = self.ws.get(id)?["workspace"].clone();
            let ends = [json!(id), json!(terminal), json!(x)];
            match node_at(&d, x).map(|i| link_kind(&d["nodes"][i]).to_string()).as_deref() {
                Some("stickyNote") => return self.connect(g, &ends, "noteConnections", ["terminal", "stickyNote"], ["", ""]),
                Some("portal") => return self.connect(g, &ends, "portalConnections", ["terminal", "portal"], ["", ""]),
                Some("terminal") => return self.connect(g, &ends, "connections", ["terminal", "terminal"], ["terminalIdA", "terminalIdB"]),
                _ => {}
            }
        }
        let place = |x: f64, y: f64, w: f64, h: f64| json!({ "frame": [[x, y], [w, h]] });
        self.change(g, id, |d, t| {
            let from = d["nodes"][find(d, terminal, Some("terminal"))?].clone();
            let mut link = json!({ "id": t.id(), "createdAt": (t.now)(), "terminalId": terminal });
            let to = if let Some(x) = target["targetId"].as_str() {
                if x == terminal { return Err(store("same-node", x)); }
                let item = |l: &str| d[l].as_array().and_then(|v| v.iter().find(|i| i["id"] == x)).cloned();
                link["targetId"] = json!(x);
                if let Some(i) = node_at(d, x) { d["nodes"][i].clone() }
                else if item("groups").is_some() {
                    let members: Vec<Value> = nodes(d).iter().filter(|n| n["groupId"] == x).cloned().collect();
                    members.first().cloned().ok_or_else(|| store("unknown-node", x))?
                } else if let Some(s) = item("drawings") { place(f(&s["origin"][0]), f(&s["origin"][1]), f(&s["size"][0]), f(&s["size"][1])) }
                else { return Err(store("unknown-node", x)); }
            } else {
                let n = |k: &str| target[k].as_f64().filter(|v| v.is_finite());
                let (Some(x), Some(y), Some(w), Some(h)) = (n("x"), n("y"), n("width"), n("height")) else { return Err(store("invalid-region", "")) };
                if w <= 0.0 || h <= 0.0 { return Err(store("invalid-region", "")); }
                link["region"] = json!({ "x": x, "y": y, "width": w, "height": h });
                place(x, y, w, h)
            };
            if let Some(name) = target["name"].as_str().filter(|s| !s.trim().is_empty()) { link["name"] = json!(name); }
            link["ropePoints"] = rope(&from, &to);
            list(d, "terminalLinks").push(link);
            Ok(())
        })
    }

    fn connect(&mut self, g: &str, a: &[Value], name: &str, kinds: [&str; 2], keys: [&str; 2]) -> R<Value> {
        let (id, x, y) = (st(&a[0]), st(&a[1]), st(&a[2]));
        self.change(g, id, |d, t| {
            let (from, to) = (find(d, x, Some(kinds[0]))?, find(d, y, Some(kinds[1]))?);
            if x == y {
                return Err(store("same-node", x));
            }
            let points = rope(&d["nodes"][from], &d["nodes"][to]);
            let mut link = json!({ "id": t.id(), "createdAt": (t.now)() });
            let ends = match name {
                "noteConnections" => json!({ "noteNodeId": y, "terminalId": x }),
                "portalConnections" => json!({ "portalNodeId": y, "terminalId": x }),
                _ => json!({ keys[0]: x, keys[1]: y }),
            };
            link.as_object_mut().unwrap().extend(obj(ends));
            link["ropePoints"] = points;
            list(d, name).push(link); // a workspace stored before a list existed has none
            Ok(())
        })
    }

    /// node.create as the app has it: the root of a file tree checked (files.cjs), a dropped file linked or copied
    /// (attachments.cjs), the card stored (ipc.cjs), the core and the page told, a terminal started.
    pub(crate) fn node_create(&mut self, g: &str, id: &str, node: Value) -> R<Value> {
        if node["content"]["kind"] == "fileTree" {
            self.root_for(id, &node["content"]["fileTree"]["rootPath"])?;
        }
        let (stored, copy) = if node["content"]["kind"] == "file" {
            self.ws.assert_current(id, g)?; // no copy is made for a change that would be refused as stale
            self.attach(id, &node)?
        } else {
            (node, None)
        };
        let result = match self.store_node(g, id, &stored) {
            Ok(r) => r,
            Err(e) => {
                // The card was not stored: the copy made a moment ago for it has no owner.
                if let Some(copy) = copy {
                    let _ = std::fs::remove_file(copy);
                }
                return Err(e);
            }
        };
        self.told("node.create", &[], &result);
        if stored["content"]["kind"] == "terminal" {
            let terminal = stored["content"]["terminal"]["id"].clone();
            if let Err(e) = (self.o.terminal)("terminal.start", &[json!(id), terminal]) {
                eprintln!("terminal {} not started: {e}", stored["id"]);
            }
        }
        Ok(result)
    }

    fn store_node(&mut self, g: &str, id: &str, node: &Value) -> R<Value> {
        let at_id = st(&node["id"]).to_string();
        self.change(g, id, |d, _| {
            if nodes(d).iter().any(|n| n["id"] == at_id.as_str()) {
                return Err(store("duplicate-node", &at_id));
            }
            if node["content"]["kind"] == "band" {
                return Err(store("unsupported-node", &at_id)); // a band is made by band.create only
            }
            let mut stored = node_to_disk(node);
            if stored["content"]["stickyNote"]["_0"].is_object() {
                let note = &mut stored["content"]["stickyNote"]["_0"];
                // SPEC_DEVIATION of the JS: a managed note created without a name gets <node id>.md.
                if !truthy(&note["fileName"]) {
                    note["fileName"] = format!("{at_id}.md").into();
                }
                // Where a note file lives outside the app is chosen by the person in note.moveFile, never named by the page.
                if truthy(&note["storageMode"]) && (!truthy(&note["storageMode"]["managed"]) || truthy(&note["storageMode"]["external"])) {
                    return Err(store("unsupported-note-storage", &at_id));
                }
            }
            let portal = &stored["content"]["portal"]["_0"];
            if truthy(portal) && !portal::valid_portal(portal) {
                return Err(store("invalid-portal", &at_id));
            }
            list(d, "nodes").push(stored);
            Ok(())
        })
    }

    /// node.patch: only the form the smokes pass, fields merged into the card's own content.
    pub(crate) fn node_patch(&mut self, g: &str, id: &str, node_id: &str, patch: &Value) -> R<Value> {
        let content = &patch["content"];
        if content["kind"] == "fileTree" && content["patch"].get("rootPath").is_some() {
            self.root_for(id, &content["patch"]["rootPath"])?;
        }
        let fields = &content["patch"];
        let kind = content["kind"].as_str();
        if patch.as_object().is_none_or(|p| p.len() != 1) || kind.is_none() || !fields.is_object() {
            return Err(store("unsupported-patch", node_id));
        }
        let kind = kind.unwrap();
        // The file of a note changes through note.rename and note.moveFile only.
        if kind == "stickyNote" && (fields.get("fileName").is_some() || fields.get("storageMode").is_some()) {
            return Err(store("unsupported-patch", node_id));
        }
        if kind == "portal" && !portal::valid_portal(fields) {
            return Err(store("invalid-portal", node_id));
        }
        let at = self.now();
        let result = self.change(g, id, |d, _| {
            let i = find(d, node_id, Some(kind))?;
            let target = &mut d["nodes"][i]["content"][kind]["_0"];
            if !target.is_object() {
                *target = json!({});
            }
            target.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
            d["nodes"][i]["lastModifiedAt"] = at.into();
            Ok(())
        })?;
        self.told("node.patch", &[], &result);
        Ok(result)
    }

    /// The cards go, and with them every connection that ends on one of them; then the terminals of what was deleted
    /// stop (pty/deletion.cjs) and the storage of a portal of its own is cleared (main.cjs).
    pub(crate) fn node_delete_many(&mut self, g: &str, id: &str, node_ids: &[String]) -> R<Value> {
        self.ws.assert_current(id, g)?;
        let before = self.ws.get(id)?["workspace"].clone();
        let wanted = |n: &&Value| node_ids.iter().any(|x| n["id"] == x.as_str());
        let mine: Vec<String> = nodes(&before).iter().filter(wanted).filter_map(|n| n["content"]["terminal"]["_0"]["id"].as_str().map(str::to_string)).collect();
        let own: Vec<String> = portal::portals_of(&before).into_iter().filter(|(pid, scope)| scope == "isolated" && node_ids.contains(pid)).map(|(pid, _)| pid).collect();
        let result = self.change(g, id, |d, t| {
            let mut gone: std::collections::HashSet<String> = node_ids.iter().cloned().collect();
            gone.extend(bands::forget(d, node_ids));
            gone.extend(note_stacks::forget(d, node_ids, &(t.now)()));
            list(d, "nodes").retain(|n| !gone.contains(st(&n["id"])));
            let out = |link: &Value, a: &str, b: &str| !gone.contains(st(&link[a])) && !gone.contains(st(&link[b]));
            for (name, a, b) in [("connections", "terminalIdA", "terminalIdB"), ("noteConnections", "terminalId", "noteNodeId"), ("noteToNoteConnections", "noteNodeIdA", "noteNodeIdB"),
                ("portalConnections", "terminalId", "portalNodeId"), ("portalToPortalConnections", "portalNodeIdA", "portalNodeIdB"), ("cellConnections", "cellNodeIdA", "cellNodeIdB"), ("terminalLinks", "terminalId", "targetId")] {
                if let Some(v) = d[name].as_array_mut() {
                    v.retain(|link| out(link, a, b));
                }
            }
            card_groups::prune(d); // a group nobody is in any more goes with its last card
            Ok(())
        })?;
        self.told("node.deleteMany", &[], &result);
        self.stop_all(&mine);
        for pid in own {
            self.forget_portal(&format!("persist:portal-{pid}"));
        }
        Ok(result)
    }

    pub(crate) fn workspace_delete(&mut self, id: &str) -> R<Value> {
        let workspace = self.ws.get(id)?["workspace"].clone(); // unknown workspace: refused here
        let mine: Vec<String> = nodes(&workspace).iter().filter_map(|n| n["content"]["terminal"]["_0"]["id"].as_str().map(str::to_string)).collect();
        let own: Vec<String> = portal::portals_of(&workspace).into_iter().filter(|(_, scope)| scope == "isolated").map(|(pid, _)| pid).collect();
        self.ws.remove(id)?;
        self.told("workspace.delete", &[json!(id)], &json!(true));
        self.stop_all(&mine);
        for pid in own {
            self.forget_portal(&format!("persist:portal-{pid}"));
        }
        if portal::forget_name(None, Some(id)).is_some() {
            self.forget_portal(&format!("persist:portal-ws-{id}"));
        }
        Ok(json!(true))
    }

    fn forget_portal(&mut self, partition: &str) {
        if let Err(e) = (self.o.portal_storage)(partition) {
            eprintln!("portal storage not cleared: {e}");
        }
    }

    pub(crate) fn stop_terminal(&mut self, terminal_id: &str) -> Result<Value, String> {
        (self.o.terminal)("terminal.kill", &[json!(terminal_id)])
    }

    fn stop_all(&mut self, ids: &[String]) {
        for id in ids {
            if (self.o.is_running)(id) {
                let report = self.stop_terminal(id).unwrap_or_else(|e| json!({ "terminalId": id, "error": e }));
                eprintln!("terminal stopped: {report}");
            }
        }
    }

    /// Descarregar and Recarregar: the mark is stored first, then the process is ended through the checked stop;
    /// reloading starts the card again.
    fn unload(&mut self, g: &str, id: &str, terminal_id: &str, reload: bool) -> R<Value> {
        let workspace = self.ws.get(id)?["workspace"].clone();
        let node = nodes(&workspace).iter().find(|n| n["content"]["terminal"]["_0"]["id"] == terminal_id)
            .ok_or_else(|| StoreError::new("Error", "unknown-terminal", Some(format!("Orkestri terminal: unknown-terminal ({terminal_id})"))))?;
        let shown = self.node_patch(g, id, st(&node["id"]), &json!({ "content": { "kind": "terminal", "patch": { "isUnloaded": !reload } } }))?;
        // Own (owner request 2026-11-24, BUGS #234): an unloaded terminal keeps no conversation to bring back: loaded
        // again, it starts its own command anew.
        if !reload {
            let _ = self.ws.set_terminal_resume_command(id, terminal_id, None);
            let _ = self.ws.set_terminal_running_resume_command(id, terminal_id, None);
            let _ = self.ws.set_terminal_resume_unresolved(id, terminal_id, false);
        }
        if (self.o.is_running)(terminal_id) {
            let stopped = self.stop_terminal(terminal_id).map_err(foreign)?;
            self.emit("terminal.onStopped", stopped);
        }
        if reload {
            (self.o.terminal)("terminal.start", &[json!(id), json!(terminal_id)]).map_err(foreign)?;
        }
        Ok(shown)
    }

    fn preferences_set(&mut self, patch: &Value) -> R<Value> {
        let result = Value::Object(self.root.preferences_set(patch.clone())?);
        (self.o.core_settings)();
        self.sleep_apply();
        if patch.get("skillBases").is_some()
            && let Err(e) = (self.o.core)("skills.sync", &[]) {
                eprintln!("skills not synced: {e}");
            }
        // The files of the assigned roles follow their prompts; a terminal whose role was removed loses it.
        if patch.get("rolePresets").is_some() {
            self.roles_follow();
        }
        self.emit("preferences.onChanged", result.clone());
        Ok(result)
    }

    // ---- notes ----

    fn note_file(&mut self, id: &str, note_id: &str) -> R<String> {
        let workspace = self.ws.get(id)?["workspace"].clone();
        let i = find(&workspace, note_id, Some("stickyNote"))?;
        note_of(&workspace, i)["fileName"].as_str().filter(|s| !s.is_empty()).map(str::to_string).ok_or_else(|| store("note-without-file", note_id))
    }

    // The stored fields of a note whose file is the managed one.
    fn managed_note(&mut self, id: &str, note_id: &str) -> R<Value> {
        let workspace = self.ws.get(id)?["workspace"].clone();
        let note = note_of(&workspace, find(&workspace, note_id, Some("stickyNote"))?).clone();
        if !note["fileName"].as_str().is_some_and(|s| !s.is_empty()) {
            return Err(store("note-without-file", note_id));
        }
        if truthy(&note["storageMode"]) && !truthy(&note["storageMode"]["managed"]) {
            return Err(store("note-not-managed", note_id));
        }
        Ok(note)
    }

    fn note_rename(&mut self, g: &str, id: &str, note_id: &str, name: &str) -> R<Value> {
        self.ws.assert_current(id, g)?;
        let note = self.managed_note(id, note_id)?;
        if !note_name(name) {
            return Err(store("invalid-note-name", note_id));
        }
        let old = st(&note["fileName"]).to_string();
        let e = extname(&old);
        let file_name = format!("{name}{}", if e.is_empty() { ".md" } else { e });
        let at = self.now();
        let commit = |ws: &mut Workspaces| -> R<Value> {
            Ok(shown(&ws.mutate(id, g, |d| {
                let i = find(d, note_id, Some("stickyNote"))?;
                let n = &mut d["nodes"][i]["content"]["stickyNote"]["_0"];
                n["fileName"] = file_name.clone().into();
                n["hasCustomName"] = true.into();
                d["nodes"][i]["lastModifiedAt"] = at.clone().into();
                Ok(())
            })?))
        };
        if file_name == old {
            return commit(&mut self.ws);
        }
        if file_names(nodes(&self.ws.get(id)?["workspace"])).contains(&file_name.to_lowercase()) {
            return Err(store("note-name-taken", &file_name));
        }
        self.ws.rename_note(id, &old, &file_name, |ws, _| commit(ws))
    }

    fn note_move(&mut self, g: &str, id: &str, note_id: &str) -> R<Value> {
        self.ws.assert_current(id, g)?;
        let note = self.managed_note(id, note_id)?;
        let name = st(&note["fileName"]).to_string();
        let options = json!({ "title": "Move Note File", "defaultPath": name, "properties": ["createDirectory"], "filters": [{ "name": "Markdown", "extensions": ["md"] }, { "name": "Text", "extensions": ["txt"] }] });
        let Some(target) = (self.o.save_dialog)(&options).map_err(foreign)?.filter(|t| !t.is_empty()) else { return Ok(Value::Null) };
        let at = self.now();
        self.ws.move_note_out(id, &name, &target, |ws, original| {
            Ok(shown(&ws.mutate(id, g, |d| {
                let i = find(d, note_id, Some("stickyNote"))?;
                d["nodes"][i]["content"]["stickyNote"]["_0"]["storageMode"] = json!({ "external": { "bookmarkData": "", "originalPath": original.to_string_lossy() } });
                d["nodes"][i]["lastModifiedAt"] = at.into();
                Ok(())
            })?))
        })
    }

    // A note that was moved out comes back as a managed one: a copy under the first free number from 2; the file outside stays.
    fn note_save_in_app(&mut self, g: &str, id: &str, note_id: &str) -> R<Value> {
        self.ws.assert_current(id, g)?;
        let workspace = self.ws.get(id)?["workspace"].clone();
        let note = note_of(&workspace, find(&workspace, note_id, Some("stickyNote"))?).clone();
        let name = note["fileName"].as_str().unwrap_or("");
        if !truthy(&note["storageMode"]["external"]) || name.is_empty() {
            return Err(store("note-not-external", note_id));
        }
        let taken = file_names(nodes(&workspace));
        let e = if extname(name).is_empty() { ".md" } else { extname(name) };
        let base = basename(name, e);
        let at = self.now();
        for number in 2..100 {
            let file_name = format!("{base}-{number}{e}");
            if taken.contains(&file_name.to_lowercase()) {
                continue;
            }
            let done = self.ws.save_note_in(id, name, &file_name, |ws, _| {
                Ok(shown(&ws.mutate(id, g, |d| {
                    let i = find(d, note_id, Some("stickyNote"))?;
                    let n = &mut d["nodes"][i]["content"]["stickyNote"]["_0"];
                    n["fileName"] = file_name.clone().into();
                    n["storageMode"] = json!({ "managed": {} });
                    d["nodes"][i]["lastModifiedAt"] = at.clone().into();
                    Ok(())
                })?))
            });
            match done {
                Err(e) if e.code == "note-target-exists" => continue, // a file no card names has that name: the next number
                other => return other,
            }
        }
        Err(store("note-name-taken", note_id))
    }

    /// Duplicar and Colar of a note or a terminal (ipc.cjs duplicator), through the node.create of the app.
    pub(crate) fn duplicate(&mut self, g: &str, id: &str, node_id: &str, at: &Value) -> R<Value> {
        self.ws.assert_current(id, g)?;
        let workspace = self.ws.get(id)?["workspace"].clone();
        let source = nodes(&workspace).iter().find(|n| n["id"] == node_id).cloned().ok_or_else(|| store("unknown-node", node_id))?;
        let kind = kind_of(&source).to_string();
        if kind != "stickyNote" && kind != "terminal" {
            return Err(store("unsupported-duplicate", node_id));
        }
        let mut copy = node_to_public(&source);
        let (fresh, stamp) = (self.t.id(), self.now());
        let z = top_z(nodes(&workspace)) + 1.0;
        let fr = copy["frame"].clone();
        let (x, y) = if at.is_object() { (at["x"].clone(), at["y"].clone()) } else { (num(f(&fr["x"]) + 30.0), num(f(&fr["y"]) + 30.0)) };
        for (k, v) in [("id", json!(fresh)), ("createdAt", json!(stamp)), ("lastModifiedAt", json!(stamp)), ("isLocked", json!(false)), ("zIndex", num(z))] {
            copy[k] = v;
        }
        copy["frame"]["x"] = x;
        copy["frame"]["y"] = y;
        let fields = &mut copy["content"][&kind];
        fields["id"] = fresh.clone().into();
        if kind == "terminal" {
            let base = strip_number(&js_text(&fields["name"]), " #").to_string();
            let names: std::collections::HashSet<String> = nodes(&workspace).iter().filter_map(|n| n["content"]["terminal"]["_0"]["name"].as_str().map(str::to_string)).collect();
            let mut number = 2;
            while names.contains(&format!("{base} #{number}")) {
                number += 1;
            }
            for (k, v) in [("name", json!(format!("{base} #{number}"))), ("scrollbackFile", json!(format!("{fresh}.scrollback"))), ("scrollbackLineCount", json!(0)), ("isUnloaded", json!(false))] {
                fields[k] = v;
            }
            for key in ["resumeCommand", "runningResumeCommand", "resumeUnresolved"] {
                fields.as_object_mut().unwrap().shift_remove(key);
            }
            return self.node_create(g, id, copy);
        }
        let from = source["content"]["stickyNote"]["_0"]["fileName"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| store("note-without-file", node_id))?.to_string();
        let taken = file_names(nodes(&workspace));
        let e = if extname(&from).is_empty() { ".md" } else { extname(&from) };
        let base = strip_number(basename(&from, e), "-");
        let mut file_name = None;
        for number in 2..100 {
            let name = format!("{base}-{number}{e}");
            if !taken.contains(&name.to_lowercase()) && self.ws.read_note(id, &name)?.is_none() {
                file_name = Some(name);
                break;
            }
        }
        let file_name = file_name.ok_or_else(|| store("note-name-taken", node_id))?;
        let fields = &mut copy["content"]["stickyNote"];
        fields["fileName"] = file_name.clone().into();
        fields["storageMode"] = json!({ "kind": "managed" });
        // The text is on disk before the card exists; a card that is not stored leaves no file.
        let text = self.ws.read_note(id, &from)?.unwrap_or_default();
        self.ws.write_note(id, &file_name, &text)?;
        self.node_create(g, id, copy).inspect_err(|_| {
            if let Ok(file) = self.ws.note_location(id, &file_name) {
                let _ = std::fs::remove_file(file);
            }
        })
    }

    // ---- sidebar ----

    fn sidebar(&self) -> R<Value> {
        let stored = self.root.sidebar_layout.get()?;
        let or = |k: &str| stored.get(k).filter(|v| !v.is_null()).cloned().unwrap_or(json!([]));
        Ok(json!({ "groups": or("groups"), "topLevelItems": or("topLevelItems"), "expandedFloorLists": or("expandedFloorLists") }))
    }
    fn layout_change(&mut self, apply: impl FnOnce(&mut Value) -> R<()>) -> R<Value> {
        let mut layout = self.sidebar()?;
        apply(&mut layout)?;
        self.root.sidebar_layout.set(layout)?;
        self.sidebar()
    }
    fn group_change(&mut self, group_id: &str, apply: impl FnOnce(&mut Value, usize) -> R<()>) -> R<Value> {
        self.layout_change(|layout| {
            let i = layout["groups"].as_array().unwrap().iter().position(|x| x["id"] == group_id).ok_or_else(|| store("unknown-group", group_id))?;
            apply(layout, i)
        })
    }
}

/// `String(value ?? '')`.
pub(crate) fn js_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    const AT: &str = "2026-11-17T12:00:00.000Z";

    fn world() -> (Tmp, Inner, String) {
        let tmp = Tmp::new("ork-ipc-");
        let (mut i, _) = open(&tmp, options(AT));
        let w = create_workspace(&mut i, "");
        seed(&mut i, &w, |d| {
            d["connections"] = json!([{ "id": "c1", "terminalIdA": "t1", "terminalIdB": "t2" }, { "id": "c2", "terminalIdA": "t2", "terminalIdB": "t3" }]);
            d["noteConnections"] = json!([{ "id": "n1", "terminalId": "t1", "noteNodeId": "s1" }]);
            d["noteToNoteConnections"] = json!([{ "id": "m1", "noteNodeIdA": "s1", "noteNodeIdB": "s2" }]);
        });
        (tmp, i, w)
    }
    fn ids(i: &mut Inner, w: &str) -> Value {
        let d = i.ws.get(w).unwrap()["workspace"].clone();
        ["connections", "noteConnections", "noteToNoteConnections"].iter().map(|l| d[*l].as_array().unwrap().iter().map(|x| x["id"].clone()).collect::<Value>()).collect()
    }

    #[test]
    fn a_connection_of_each_kind_is_removed_by_its_id_and_the_others_stay() {
        let (_t, mut i, w) = world();
        let g = generation(&mut i, &w);
        let shown = i.call("connection.delete", vec![json!(w), json!("c1")], Some(g.clone())).unwrap();
        assert_ne!(shown["generation"], json!(g));
        assert_eq!(ids(&mut i, &w), json!([["c2"], ["n1"], ["m1"]]));
        ok(&mut i, "connection.delete", json!([w, "n1"]));
        ok(&mut i, "connection.delete", json!([w, "m1"]));
        assert_eq!(ids(&mut i, &w), json!([["c2"], [], []]));
        // the change goes through the store with the generation it was given
        assert_eq!(refused(i.call("connection.delete", vec![json!(w), json!("c2")], Some(g))), "stale");
    }

    // Bug 52 (owner, 2026-11-19): a terminal links to anything on the canvas; a note keeps its typed connection (what the
    // core reads), anything else is one generic link that goes with its terminal or its card.
    #[test]
    fn a_terminal_links_to_a_card_a_group_a_drawing_or_a_region_and_the_link_goes_with_its_ends() {
        let (_t, mut i, w) = world();
        let card = |id: &str, x: f64, content: Value| json!({ "id": id, "frame": [[x, 0], [100, 50]], "content": content });
        let mut grouped = card("F", 600.0, json!({ "file": { "_0": { "displayName": "a.png" } } }));
        grouped["groupId"] = json!("G");
        let nodes = vec![card("T", 0.0, json!({ "terminal": { "_0": { "id": "T", "name": "Alfa" } } })), card("X", 200.0, json!({ "textBlock": { "_0": { "text": "oi" } } })),
            card("N", 400.0, json!({ "stickyNote": { "_0": { "fileName": "n.md" } } })), grouped];
        seed(&mut i, &w, |d| {
            d["nodes"] = Value::Array(nodes.clone());
            d["groups"] = json!([{ "id": "G", "name": "" }]);
            d["drawings"] = json!([{ "id": "D", "origin": [10, 10], "size": [20, 20] }]);
        });
        for target in [json!({ "targetId": "X" }), json!({ "targetId": "G" }), json!({ "targetId": "D", "name": "Seta" }), json!({ "x": 0, "y": 100, "width": 300, "height": 200 }), json!({ "targetId": "N" })] {
            ok(&mut i, "connection.createTerminalLink", json!([w, "T", target]));
        }
        let d = i.ws.get(&w).unwrap()["workspace"].clone();
        let links = d["terminalLinks"].as_array().unwrap();
        assert_eq!(links.iter().map(|l| (l["targetId"].clone(), l["region"].clone(), l["name"].clone())).collect::<Vec<_>>(),
            [(json!("X"), Value::Null, Value::Null), (json!("G"), Value::Null, Value::Null), (json!("D"), Value::Null, json!("Seta")), (Value::Null, json!({ "x": 0.0, "y": 100.0, "width": 300.0, "height": 200.0 }), Value::Null)]);
        assert!(links.iter().all(|l| l["terminalId"] == "T" && l["ropePoints"].as_array().is_some_and(|p| p.len() == 21)));
        assert!(d["noteConnections"].as_array().unwrap().iter().any(|l| l["terminalId"] == "T" && l["noteNodeId"] == "N"), "a note keeps its typed connection");
        for bad in [json!({ "targetId": "nope" }), json!({ "targetId": "T" }), json!({ "x": 0, "y": 0, "width": 0, "height": 5 }), json!({})] {
            assert!(["unknown-node", "same-node", "invalid-region"].contains(&refused(call(&mut i, "connection.createTerminalLink", json!([w, "T", bad]))).as_str()), "{bad}");
        }
        let first = links[0]["id"].clone();
        ok(&mut i, "connection.delete", json!([w, first]));
        ok(&mut i, "node.deleteMany", json!([w, ["T"]]));
        assert_eq!(i.ws.get(&w).unwrap()["workspace"]["terminalLinks"], json!([]), "a link goes with its terminal");
    }

    // BUGS #97: an extension's terminal (a window card marked `terminal`) is linked as a terminal: with another terminal
    // by `connections`, from itself to a note by its typed connection; a window card that is no terminal is no source.
    #[test]
    fn an_extension_terminal_links_as_a_terminal() {
        let (_t, mut i, w) = world();
        let card = |id: &str, x: f64, content: Value| json!({ "id": id, "frame": [[x, 0], [100, 50]], "content": content });
        let nodes = vec![card("T", 0.0, json!({ "terminal": { "_0": { "id": "T", "name": "Alfa" } } })),
            card("E", 200.0, json!({ "appWindow": { "_0": { "app": "orkestri.wezterm/wezterm", "name": "WezTerm", "terminal": true, "id": "E" } } })),
            card("V", 400.0, json!({ "appWindow": { "_0": { "app": "orkestri.vscodium/vscodium", "name": "VSCodium" } } })),
            card("N", 600.0, json!({ "stickyNote": { "_0": { "fileName": "n.md" } } }))];
        seed(&mut i, &w, |d| d["nodes"] = Value::Array(nodes.clone()));
        ok(&mut i, "connection.createTerminalLink", json!([w, "T", { "targetId": "E" }]));
        ok(&mut i, "connection.createTerminalLink", json!([w, "E", { "targetId": "N" }]));
        ok(&mut i, "connection.createTerminalLink", json!([w, "E", { "targetId": "V" }]));
        assert_eq!(refused(call(&mut i, "connection.createTerminalLink", json!([w, "V", { "targetId": "N" }]))), "wrong-node-kind");
        let d = i.ws.get(&w).unwrap()["workspace"].clone();
        assert!(d["connections"].as_array().unwrap().iter().any(|l| l["terminalIdA"] == "T" && l["terminalIdB"] == "E"));
        assert!(d["noteConnections"].as_array().unwrap().iter().any(|l| l["terminalId"] == "E" && l["noteNodeId"] == "N"));
        assert!(d["terminalLinks"].as_array().unwrap().iter().any(|l| l["terminalId"] == "E" && l["targetId"] == "V"));
        // BUGS #101: its card's "Mudar pasta" keeps the folder in it, as a window card's.
        ok(&mut i, "node.patch", json!([w, "E", { "content": { "kind": "appWindow", "patch": { "folder": "C:\\_Formify" } } }]));
        assert_eq!(i.ws.get(&w).unwrap()["workspace"]["nodes"][1]["content"]["appWindow"]["_0"]["folder"], "C:\\_Formify");
        ok(&mut i, "node.deleteMany", json!([w, ["E"]]));
        let d = i.ws.get(&w).unwrap()["workspace"].to_string();
        assert!(!d.contains("\"E\""), "its links go with it: {d}");
    }

    #[test]
    fn an_id_that_is_no_connection_of_the_workspace_is_refused_and_nothing_changes() {
        let (_t, mut i, w) = world();
        assert_eq!(refused(call(&mut i, "connection.delete", json!([w, "t1"]))), "unknown-connection");
        assert_eq!(refused(call(&mut i, "connection.delete", json!([w, "nope"]))), "unknown-connection");
        assert_eq!(ids(&mut i, &w), json!([["c1", "c2"], ["n1"], ["m1"]]));
    }

    #[test]
    fn a_raised_card_goes_above_every_other_unless_locked() {
        let (_t, mut i, w) = world();
        seed(&mut i, &w, |d| {
            for (id, z, locked) in [("n1", 1, false), ("n2", 4, false), ("n3", 2, true)] {
                list(d, "nodes").push(json!({ "id": id, "frame": [[0, 0], [10, 10]], "zIndex": z, "isLocked": locked, "isRedacted": false, "content": { "stickyNote": { "_0": {} } } }));
            }
        });
        let z = |i: &mut Inner, id: &str| i.ws.get(&w).unwrap()["workspace"]["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap()["zIndex"].clone();
        ok(&mut i, "node.raise", json!([w, "n1"]));
        assert_eq!(z(&mut i, "n1"), json!(5.0));
        ok(&mut i, "node.raise", json!([w, "n1"]));
        assert_eq!(z(&mut i, "n1"), json!(5.0), "already on top");
        ok(&mut i, "node.raise", json!([w, "n3"]));
        assert_eq!(z(&mut i, "n3"), json!(2), "locked");
        assert_eq!(refused(call(&mut i, "node.raise", json!([w, "nope"]))), "unknown-node");
    }

    #[test]
    fn the_marks_of_a_card_are_set_one_or_both_at_a_time_and_nothing_else_can_be_set_that_way() {
        let (_t, mut i, w) = world();
        i.t.now = Box::new(|| "later".into());
        seed(&mut i, &w, |d| list(d, "nodes").push(json!({ "id": "n1", "frame": [[0, 0], [10, 10]], "isLocked": false, "isRedacted": false, "content": { "stickyNote": { "_0": {} } } })));
        let node = |i: &mut Inner| i.ws.get(&w).unwrap()["workspace"]["nodes"][0].clone();
        ok(&mut i, "node.setFlags", json!([w, "n1", { "isLocked": true }]));
        let n = node(&mut i);
        assert_eq!([&n["isLocked"], &n["isRedacted"], &n["lastModifiedAt"]], [&json!(true), &json!(false), &json!("later")]);
        ok(&mut i, "node.setFlags", json!([w, "n1", { "isLocked": false, "isRedacted": true }]));
        for flags in [json!({}), json!({ "isLocked": "yes" }), json!({ "isRedacted": 1 }), json!({ "zIndex": 99 }), json!({ "isLocked": true, "id": "other" }), json!({ "content": {} })] {
            assert_eq!(refused(call(&mut i, "node.setFlags", json!([w, "n1", flags]))), "invalid-flags", "{flags}");
        }
        assert_eq!(refused(call(&mut i, "node.setFlags", json!([w, "nope", { "isLocked": true }]))), "unknown-node");
        let n = node(&mut i);
        assert_eq!([&n["isLocked"], &n["isRedacted"], &n["id"]], [&json!(false), &json!(true), &json!("n1")]);
    }

    #[test]
    fn a_terminal_and_a_portal_are_linked_in_portal_connections_only_that_pair_and_the_link_goes_with_its_id_or_with_either_card() {
        let tmp = Tmp::new("ork-ipc-");
        let mut o = options("NOW");
        o.new_id = Box::new(|| "L1".into());
        let (mut i, _) = open(&tmp, o);
        let w = create_workspace(&mut i, "");
        let card = |id: &str, kind: &str| json!({ "id": id, "frame": [[0, 0], [100, 100]], "content": { kind: { "_0": { "id": id } } } });
        seed(&mut i, &w, |d| {
            d["nodes"] = json!([card("t1", "terminal"), card("p1", "portal"), card("s1", "stickyNote")]);
            d.as_object_mut().unwrap().shift_remove("portalConnections");
            d.as_object_mut().unwrap().shift_remove("portalToPortalConnections");
        });
        ok(&mut i, "connection.createPortalConnection", json!([w, "t1", "p1"]));
        let mut stored = file(&i, &w)["portalConnections"][0].clone();
        let rope = stored.as_object_mut().unwrap().shift_remove("ropePoints").unwrap();
        assert_eq!(stored, json!({ "id": "L1", "createdAt": "NOW", "portalNodeId": "p1", "terminalId": "t1" }));
        assert!(rope.as_array().unwrap().len() > 1);
        for (a, b) in [("p1", "t1"), ("s1", "p1"), ("t1", "s1"), ("t1", "nope")] {
            let code = refused(call(&mut i, "connection.createPortalConnection", json!([w, a, b])));
            assert!(["wrong-node-kind", "unknown-node"].contains(&code.as_str()), "{a} {b}");
        }
        assert_eq!(file(&i, &w)["portalConnections"].as_array().unwrap().len(), 1);
        ok(&mut i, "connection.delete", json!([w, "L1"]));
        assert_eq!(file(&i, &w)["portalConnections"], json!([]));
        ok(&mut i, "connection.createPortalConnection", json!([w, "t1", "p1"]));
        seed(&mut i, &w, |d| list(d, "nodes").push(card("p2", "portal")));
        ok(&mut i, "connection.createPortalToPortalConnection", json!([w, "p2", "p1"]));
        let mut between = file(&i, &w)["portalToPortalConnections"][0].clone();
        between.as_object_mut().unwrap().shift_remove("ropePoints");
        assert_eq!(between, json!({ "id": "L1", "createdAt": "NOW", "portalNodeIdA": "p2", "portalNodeIdB": "p1" }));
        for (a, b) in [("p1", "t1"), ("s1", "p1"), ("p1", "p1")] {
            let code = refused(call(&mut i, "connection.createPortalToPortalConnection", json!([w, a, b])));
            assert!(["wrong-node-kind", "same-node"].contains(&code.as_str()), "{a} {b}");
        }
        ok(&mut i, "node.deleteMany", json!([w, ["p1"]]));
        assert_eq!([&file(&i, &w)["portalConnections"], &file(&i, &w)["portalToPortalConnections"]], [&json!([]), &json!([])]);
    }

    // BUGS #75 (owner, 2026-11-19): two notebook cells make a pipeline (A before B); only cells, and the link goes with
    // either cell.
    #[test]
    fn two_cells_are_linked_into_a_pipeline_and_the_link_goes_with_either() {
        let tmp = Tmp::new("ork-ipc-");
        let mut o = options("NOW");
        o.new_id = Box::new(|| "L1".into());
        let (mut i, _) = open(&tmp, o);
        let w = create_workspace(&mut i, "");
        let card = |id: &str, kind: &str| json!({ "id": id, "frame": [[0, 0], [100, 100]], "content": { kind: { "_0": { "name": id } } } });
        seed(&mut i, &w, |d| d["nodes"] = json!([card("a", "notebookCell"), card("b", "notebookCell"), card("t", "terminal")]));
        ok(&mut i, "connection.createCellConnection", json!([w, "a", "b"]));
        let mut stored = file(&i, &w)["cellConnections"][0].clone();
        stored.as_object_mut().unwrap().shift_remove("ropePoints");
        assert_eq!(stored, json!({ "id": "L1", "createdAt": "NOW", "cellNodeIdA": "a", "cellNodeIdB": "b" }));
        for (a, b) in [("a", "t"), ("a", "a")] {
            assert!(["wrong-node-kind", "same-node"].contains(&refused(call(&mut i, "connection.createCellConnection", json!([w, a, b]))).as_str()));
        }
        ok(&mut i, "node.deleteMany", json!([w, ["b"]]));
        assert_eq!(file(&i, &w)["cellConnections"], json!([]));
        // BUGS #110: two blocks of a service make a chain the same way; a block and a cell do not.
        seed(&mut i, &w, |d| d["nodes"] = json!([card("a", "notebookCell"), card("k1", "serviceBlock"), card("k2", "serviceBlock")]));
        ok(&mut i, "connection.createCellConnection", json!([w, "k1", "k2"]));
        assert_eq!(file(&i, &w)["cellConnections"][0]["cellNodeIdB"], "k2");
        for (a, b) in [("k1", "a"), ("a", "k1")] {
            assert_eq!(refused(call(&mut i, "connection.createCellConnection", json!([w, a, b]))), "wrong-node-kind", "{a} {b}");
        }
    }

    fn sidebar_world() -> (Tmp, Inner, Vec<String>) {
        let tmp = Tmp::new("ork-ipc-");
        let mut n = 0;
        let mut o = options(AT);
        o.new_id = Box::new(move || { n += 1; format!("G{n}") });
        let (mut i, _) = open(&tmp, o);
        let mut ws_n = 0;
        i.ws.new_id = Box::new(move || { ws_n += 1; ["A", "B", "C"][ws_n - 1].into() });
        let known = (0..3).map(|_| create_workspace(&mut i, "")).collect();
        (tmp, i, known)
    }

    #[test]
    fn a_new_group_of_the_sidebar_is_stored_open_empty_and_last_with_the_two_other_lists_and_an_empty_name_is_refused() {
        let (_t, mut i, _) = sidebar_world();
        let stored = |i: &Inner| Value::Object(i.root.sidebar_layout.get().unwrap());
        assert_eq!(ok(&mut i, "sidebar.get", json!([])), json!({ "groups": [], "topLevelItems": [], "expandedFloorLists": [] }));
        assert_eq!(stored(&i), json!({}), "reading writes nothing");
        assert_eq!(ok(&mut i, "sidebar.createGroup", json!(["  Grupo UAT "])), json!({ "groups": [{ "id": "G1", "name": "Grupo UAT", "isExpanded": true, "items": [], "sortOrder": 0 }], "topLevelItems": [], "expandedFloorLists": [] }));
        assert_eq!(stored(&i), json!({ "groups": [{ "id": "G1", "name": "Grupo UAT", "isExpanded": true, "items": [], "sortOrder": 0 }], "topLevelItems": [], "expandedFloorLists": [] }));
        ok(&mut i, "sidebar.createGroup", json!(["Outro"]));
        let groups: Vec<Value> = stored(&i)["groups"].as_array().unwrap().iter().map(|g| json!([g["id"], g["name"], g["sortOrder"]])).collect();
        assert_eq!(groups, [json!(["G1", "Grupo UAT", 0]), json!(["G2", "Outro", 1])]);
        assert_eq!(refused(call(&mut i, "sidebar.createGroup", json!(["   "]))), "invalid-name");
        assert_eq!(stored(&i)["groups"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_workspace_is_moved_into_a_group_and_out_to_the_top_of_the_list_a_group_is_collapsed_renamed_and_removed_without_losing_a_workspace() {
        let (_t, mut i, _) = sidebar_world();
        let stored = |i: &Inner| Value::Object(i.root.sidebar_layout.get().unwrap());
        ok(&mut i, "sidebar.createGroup", json!(["Grupo UAT"]));
        assert_eq!(ok(&mut i, "sidebar.moveWorkspace", json!(["B", "G1", null]))["groups"][0]["items"], json!([{ "workspace": { "id": "B" } }]));
        ok(&mut i, "sidebar.moveWorkspace", json!(["C", "G1", null]));
        assert_eq!(stored(&i)["groups"][0]["items"], json!([{ "workspace": { "id": "B" } }, { "workspace": { "id": "C" } }]));
        assert_eq!(ok(&mut i, "sidebar.moveWorkspace", json!(["B", null, "A"]))["topLevelItems"], json!([{ "workspace": { "id": "B" } }]));
        assert_eq!(stored(&i)["groups"][0]["items"], json!([{ "workspace": { "id": "C" } }]));
        ok(&mut i, "sidebar.moveWorkspace", json!(["A", null, "B"]));
        assert_eq!(stored(&i)["topLevelItems"], json!([{ "workspace": { "id": "A" } }, { "workspace": { "id": "B" } }]), "before the row it was dropped on");
        assert_eq!(ok(&mut i, "sidebar.setGroupExpanded", json!(["G1", false]))["groups"][0]["isExpanded"], json!(false));
        assert_eq!(ok(&mut i, "sidebar.renameGroup", json!(["G1", " Grupo Dois "]))["groups"][0]["name"], json!("Grupo Dois"));
        assert_eq!(refused(call(&mut i, "sidebar.renameGroup", json!(["G1", "  "]))), "invalid-name");
        for (m, a) in [("sidebar.moveWorkspace", json!(["nope", "G1", null])), ("sidebar.moveWorkspace", json!(["A", "nope", null])), ("sidebar.deleteGroup", json!(["nope"])), ("sidebar.setGroupExpanded", json!(["nope", true]))] {
            assert!(call(&mut i, m, a).is_err());
        }
        let after = ok(&mut i, "sidebar.deleteGroup", json!(["G1"]));
        assert_eq!([&after["groups"], &after["topLevelItems"]], [&json!([]), &json!([{ "workspace": { "id": "A" } }, { "workspace": { "id": "B" } }, { "workspace": { "id": "C" } }])]);
    }

    #[test]
    fn a_folder_is_made_after_a_row_takes_a_workspace_loses_it_when_it_is_moved_elsewhere_and_survives_the_removal_of_its_group() {
        let (_t, mut i, _) = sidebar_world();
        let stored = |i: &Inner| Value::Object(i.root.sidebar_layout.get().unwrap());
        let row = |item: &Value| if item["workspace"].is_object() { item["workspace"]["id"].clone() } else { item["folder"]["_0"]["workspaceIds"].clone() };
        let group = ok(&mut i, "sidebar.createGroup", json!(["Grupo"]))["groups"][0]["id"].clone();
        let made = ok(&mut i, "sidebar.createFolder", json!(["Nova Pasta", "B", null]));
        assert_eq!(made["topLevelItems"], json!([{ "workspace": { "id": "A" } }, { "workspace": { "id": "B" } }, { "folder": { "_0": { "id": "G2", "name": "Nova Pasta", "isExpanded": true, "workspaceIds": [], "icon": "folder" } } }, { "workspace": { "id": "C" } }]));
        ok(&mut i, "sidebar.moveWorkspaceToFolder", json!(["C", "G2"]));
        assert_eq!(stored(&i)["topLevelItems"].as_array().unwrap().iter().map(row).collect::<Vec<_>>(), [json!("A"), json!("B"), json!(["C"])]);
        ok(&mut i, "sidebar.moveWorkspace", json!(["C", group, null]));
        assert_eq!([&stored(&i)["topLevelItems"][2]["folder"]["_0"]["workspaceIds"], &stored(&i)["groups"][0]["items"]], [&json!([]), &json!([{ "workspace": { "id": "C" } }])]);
        ok(&mut i, "sidebar.moveWorkspaceToFolder", json!(["A", "G2"]));
        ok(&mut i, "sidebar.moveFolder", json!(["G2", group]));
        let after = ok(&mut i, "sidebar.deleteGroup", json!([group]));
        assert_eq!(after["groups"], json!([]));
        assert_eq!(after["topLevelItems"].as_array().unwrap().iter().map(row).collect::<Vec<_>>(), [json!("B"), json!("C"), json!(["A"])]);
        assert_eq!(ok(&mut i, "sidebar.setFolderExpanded", json!(["G2", false]))["topLevelItems"][2]["folder"]["_0"]["isExpanded"], json!(false));
        assert_eq!(ok(&mut i, "sidebar.renameFolder", json!(["G2", " Clientes "]))["topLevelItems"][2]["folder"]["_0"]["name"], json!("Clientes"));
        assert_eq!(ok(&mut i, "sidebar.deleteFolder", json!(["G2"]))["topLevelItems"], json!([{ "workspace": { "id": "B" } }, { "workspace": { "id": "C" } }, { "workspace": { "id": "A" } }]));
        for (m, a) in [("sidebar.createFolder", json!([" ", null, null])), ("sidebar.moveWorkspaceToFolder", json!(["nope", "G2"])), ("sidebar.deleteFolder", json!(["G2"])), ("sidebar.moveFolder", json!(["nope", null]))] {
            assert!(call(&mut i, m, a).is_err(), "{m}");
        }
    }

    #[test]
    fn a_change_without_a_generation_is_refused_and_an_unknown_method_names_itself() {
        let (_t, mut i, w) = world();
        assert_eq!(i.call("connection.delete", vec![json!(w), json!("c1")], None).unwrap_err(), "Orkestri bridge: generation-required (connection.delete)");
        assert_eq!(i.call("workspace.destroyAll", vec![], None).unwrap_err(), "Bridge contract: unknown-method at workspace.destroyAll");
        assert_eq!(i.call("connection.delete", vec![json!(w), json!("c1")], Some("old".into())).unwrap_err(), format!("Orkestri store: stale ({w})"));
        assert_eq!(i.call("terminal.kill", vec![json!("t")], None).unwrap_err(), "not-wired:terminal");
    }

    #[test]
    fn a_picture_copied_into_the_media_folder_becomes_the_icon_of_the_workspace() {
        let (t, mut i, w) = world();
        let original = t.join("photo.png");
        std::fs::write(&original, "PNG").unwrap();
        let copy = ok(&mut i, "note.importImage", json!([w, original.to_string_lossy()]));
        let icon = format!("picture:{}", Path::new(copy["path"].as_str().unwrap()).file_name().unwrap().to_string_lossy());
        assert_eq!(ok(&mut i, "workspace.setIcon", json!([w, icon]))["icon"], icon);
        assert_eq!(i.ws.get(&w).unwrap()["workspace"]["icon"], icon);
        // The name of a copy (a uuid and its extension) fits the 64 of an icon.
        assert!(format!("picture:{}.jpeg", uuid::Uuid::new_v4()).len() <= 64);
    }

    // ---- note-files.test.cjs ----

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    fn card(id: &str, file_name: &str) -> Value {
        json!({ "id": id, "frame": { "x": 0, "y": 0, "width": 260, "height": 220 }, "zIndex": 1, "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": AT, "lastModifiedAt": AT,
            "content": { "kind": "stickyNote", "stickyNote": { "id": id, "fileName": file_name, "text": "", "color": "yellow", "hasCustomName": false, "storageMode": { "kind": "managed" } } } })
    }
    type Dialog = std::sync::Arc<std::sync::Mutex<(Option<String>, Vec<String>)>>;
    struct Nw {
        tmp: Tmp,
        i: Inner,
        w: String,
        outside: PathBuf,
        notes: PathBuf,
        dialog: Dialog,
    }
    fn notes_world() -> Nw {
        let tmp = Tmp::new("ork-note-files-");
        let outside = tmp.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let (mut i, _) = open(&tmp, options(AT));
        let dialog: Dialog = Default::default();
        let d = dialog.clone();
        i.o.save_dialog = Box::new(move |o| { let mut x = d.lock().unwrap(); x.1.push(st(&o["defaultPath"]).into()); Ok(x.0.clone()) });
        let w = create_workspace(&mut i, &tmp.path().to_string_lossy());
        ok(&mut i, "node.create", json!([w, card(A, "nota-a.md")]));
        ok(&mut i, "node.create", json!([w, card(B, "nota-b.md")]));
        ok(&mut i, "note.write", json!([w, A, "A"]));
        ok(&mut i, "note.write", json!([w, B, "B"]));
        let notes = tmp.join("data/workspaces").join(&w).join("notes");
        Nw { tmp, i, w, outside, notes, dialog }
    }
    impl Nw {
        fn note(&mut self, id: &str) -> Value {
            nodes(&self.i.ws.get(&self.w).unwrap()["workspace"]).iter().find(|n| n["id"] == id).unwrap()["content"]["stickyNote"]["_0"].clone()
        }
        // Everything a failed call must leave as it was: the note files, the files outside, the cards and the generation.
        fn state(&mut self) -> String {
            let files: Vec<(String, String)> = names(&self.notes).into_iter().map(|n| (n.clone(), read(self.notes.join(&n)))).collect();
            format!("{files:?} {:?} {}", names(&self.outside), self.i.ws.get(&self.w).unwrap())
        }
        fn answer(&self, path: Option<PathBuf>) {
            self.dialog.lock().unwrap().0 = path.map(|p| p.to_string_lossy().into());
        }
    }

    #[test]
    fn a_renamed_note_keeps_its_text_and_its_extension_and_the_name_becomes_the_persons_own() {
        let mut x = notes_world();
        let w = x.w.clone();
        let shown = ok(&mut x.i, "note.rename", json!([w, B, "Nota renomeada"]));
        assert_eq!(names(&x.notes), ["Nota renomeada.md", "nota-a.md"]);
        assert_eq!(read(x.notes.join("Nota renomeada.md")), "B");
        let public = nodes(&shown).iter().find(|n| n["id"] == B).unwrap()["content"]["stickyNote"].clone();
        assert_eq!([&public["fileName"], &public["hasCustomName"], &public["storageMode"]], [&json!("Nota renomeada.md"), &json!(true), &json!({ "kind": "managed" })]);
        assert_eq!(shown["generation"], json!(generation(&mut x.i, &w)));
        assert_eq!(ok(&mut x.i, "note.read", json!([w, B])), json!("B"));
        ok(&mut x.i, "note.rename", json!([w, A, "nota-a"]));
        assert_eq!([x.note(A)["fileName"].clone(), x.note(A)["hasCustomName"].clone()], [json!("nota-a.md"), json!(true)]);
        std::fs::remove_file(x.notes.join("nota-a.md")).unwrap();
        ok(&mut x.i, "note.rename", json!([w, A, "vazia"]));
        assert_eq!(x.note(A)["fileName"], "vazia.md");
        assert_eq!(ok(&mut x.i, "note.read", json!([w, A])), json!(""));
    }

    #[test]
    fn a_name_that_is_not_a_plain_file_name_or_that_another_note_or_file_has_is_refused_and_nothing_changes() {
        let mut x = notes_world();
        let w = x.w.clone();
        let before = x.state();
        for name in ["", " ", " x", "x ", "x.", "a/b", r"a\b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a|b", "a\u{0}b", "..", "CON", "nul", "com1.txt", "LPT9"] {
            // A name of 201 characters is refused by the contract before it reaches here (too-large).
            assert_eq!(refused(call(&mut x.i, "note.rename", json!([w, B, name]))), "invalid-note-name", "{name:?}");
        }
        for name in ["nota-a", "NOTA-A", "Nota-B"] {
            assert_eq!(refused(call(&mut x.i, "note.rename", json!([w, B, name]))), "note-name-taken", "{name}");
        }
        write(x.notes.join("solta.md"), "no card");
        assert_eq!(refused(call(&mut x.i, "note.rename", json!([w, B, "solta"]))), "note-target-exists");
        assert_eq!(read(x.notes.join("solta.md")), "no card");
        std::fs::remove_file(x.notes.join("solta.md")).unwrap();
        assert_eq!(refused(x.i.invoke("note.rename", vec![json!(w), json!(B), json!("outra")], Some("old".into()))), "stale");
        assert_eq!(refused(call(&mut x.i, "note.rename", json!([w, "no-such-note", "outra"]))), "unknown-node");
        assert_eq!(x.state(), before);
    }

    #[test]
    fn a_note_moved_out_is_read_and_written_where_the_person_put_it_and_the_managed_file_is_gone_only_after_that() {
        let mut x = notes_world();
        let w = x.w.clone();
        let folder = x.outside.join("pasta");
        let target = folder.join("movida.md");
        std::fs::create_dir_all(&folder).unwrap();
        x.answer(Some(target.clone()));
        let shown = ok(&mut x.i, "note.moveFile", json!([w, B]));
        assert_eq!(x.dialog.lock().unwrap().1, ["nota-b.md"]);
        assert_eq!(nodes(&shown).iter().find(|n| n["id"] == B).unwrap()["content"]["stickyNote"]["storageMode"], json!({ "kind": "external", "bookmarkData": "", "originalPath": target.to_string_lossy() }));
        assert_eq!(x.note(B)["storageMode"], json!({ "external": { "bookmarkData": "", "originalPath": target.to_string_lossy() } }));
        assert_eq!(read(&target), "B");
        assert_eq!(names(&x.notes), ["nota-a.md"]);
        assert_eq!(ok(&mut x.i, "note.read", json!([w, B])), json!("B"));
        ok(&mut x.i, "note.write", json!([w, B, "B2"]));
        assert_eq!(read(&target), "B2");
        assert_eq!(x.i.ws.read_note(&w, "nota-b.md").unwrap().unwrap(), "B2");
        assert_eq!(names(&x.notes), ["nota-a.md"]);
        assert_eq!(ok(&mut x.i, "note.read", json!([w, A])), json!("A"));
        assert_eq!(refused(call(&mut x.i, "note.moveFile", json!([w, B]))), "note-not-managed");
        assert_eq!(refused(call(&mut x.i, "note.rename", json!([w, B, "outra"]))), "note-not-managed");
        std::fs::rename(&folder, x.outside.join("real")).unwrap();
        assert_eq!(ok(&mut x.i, "note.read", json!([w, B])), json!(""));
        junction(&x.outside.join("real"), &folder);
        assert_eq!(refused(call(&mut x.i, "note.read", json!([w, B]))), "ORK_LINKED_PATH");
        assert_eq!(refused(call(&mut x.i, "note.write", json!([w, B, "through the link"]))), "ORK_LINKED_PATH");
        assert_eq!(read(x.outside.join("real").join("movida.md")), "B2");
        std::fs::remove_dir(&folder).unwrap();
    }

    #[test]
    fn a_closed_dialog_changes_nothing() {
        let mut x = notes_world();
        let (w, before) = (x.w.clone(), x.state());
        assert_eq!(ok(&mut x.i, "note.moveFile", json!([w, B])), Value::Null);
        assert_eq!(x.state(), before);
    }

    #[test]
    fn a_place_that_holds_a_file_is_no_note_file_is_inside_the_app_or_lies_behind_a_link_is_refused_and_nothing_moves() {
        let mut x = notes_world();
        let w = x.w.clone();
        write(x.outside.join("ocupada.md"), "theirs");
        std::fs::create_dir(x.outside.join("real")).unwrap();
        junction(&x.outside.join("real"), &x.outside.join("atalho"));
        let before = x.state();
        x.answer(Some(x.outside.join("ocupada.md")));
        assert_eq!(refused(call(&mut x.i, "note.moveFile", json!([w, B]))), "note-target-exists");
        assert_eq!(read(x.outside.join("ocupada.md")), "theirs");
        for answer in [x.outside.join("nota.exe"), x.outside.join("nota"), PathBuf::from("nota.md"), PathBuf::from(r"\\server\share\nota.md"), PathBuf::from(r"\\?\C:\nota.md"),
            x.tmp.join("data").join("nota.md"), x.notes.join("outra.md"), x.tmp.join("data/workspaces").join(&w).join("workspace.md")] {
            x.answer(Some(answer.clone()));
            assert_eq!(refused(call(&mut x.i, "note.moveFile", json!([w, B]))), "invalid-note-target", "{}", answer.display());
        }
        x.answer(Some(x.outside.join("atalho").join("nota.md")));
        assert_eq!(refused(call(&mut x.i, "note.moveFile", json!([w, B]))), "ORK_LINKED_PATH");
        x.answer(Some(x.outside.join("ausente").join("nota.md")));
        assert_eq!(refused(call(&mut x.i, "note.moveFile", json!([w, B]))), "ENOENT");
        x.answer(Some(x.outside.join("livre.md")));
        assert_eq!(refused(x.i.invoke("note.moveFile", vec![json!(w), json!(B)], Some("old".into()))), "stale");
        assert_eq!(refused(call(&mut x.i, "note.moveFile", json!([w, "no-such-note"]))), "unknown-node");
        assert_eq!(x.state(), before);
        assert_eq!(ok(&mut x.i, "note.read", json!([w, B])), json!("B"));
        std::fs::remove_dir(x.outside.join("atalho")).unwrap();
    }

    #[test]
    fn a_move_against_a_document_that_changed_while_the_dialog_was_open_is_stale_and_leaves_nothing_behind() {
        // The fault injection of the JS test (a failing write, a failing commit) has no seam in ork-store; the stale case does.
        let mut x = notes_world();
        let w = x.w.clone();
        x.answer(Some(x.outside.join("movida.txt")));
        let stale = generation(&mut x.i, &w);
        x.i.invoke("note.write", vec![json!(w), json!(A), json!("A")], Some(stale.clone())).unwrap();
        x.i.invoke("node.setFrame", vec![json!(w), json!(A), json!({ "x": 5, "y": 5, "width": 260, "height": 220 })], Some(stale.clone())).unwrap();
        assert_eq!(refused(x.i.invoke("note.moveFile", vec![json!(w), json!(B)], Some(stale))), "stale");
        assert!(names(&x.outside).is_empty());
        assert_eq!(ok(&mut x.i, "note.read", json!([w, B])), json!("B"));
        ok(&mut x.i, "note.moveFile", json!([w, B]));
        assert_eq!(read(x.outside.join("movida.txt")), "B");
    }

    #[test]
    fn the_page_cannot_name_the_file_of_a_note_not_when_it_creates_a_card_not_when_it_changes_one() {
        let mut x = notes_world();
        let w = x.w.clone();
        let before = x.state();
        let elsewhere = x.outside.join("alheia.md");
        write(&elsewhere, "not a note of this app");
        let mut c = card("33333333-3333-4333-8333-333333333333", "c.md");
        c["content"]["stickyNote"]["storageMode"] = json!({ "kind": "external", "bookmarkData": "", "originalPath": elsewhere.to_string_lossy() });
        assert_eq!(refused(call(&mut x.i, "node.create", json!([w, c]))), "unsupported-note-storage");
        for patch in [json!({ "storageMode": { "external": { "bookmarkData": "", "originalPath": elsewhere.to_string_lossy() } } }), json!({ "storageMode": { "kind": "external", "originalPath": elsewhere.to_string_lossy() } }), json!({ "fileName": "nota-a.md" })] {
            assert_eq!(refused(call(&mut x.i, "node.patch", json!([w, B, { "content": { "kind": "stickyNote", "patch": patch } }]))), "unsupported-patch");
        }
        std::fs::remove_file(&elsewhere).unwrap();
        assert_eq!(x.state(), before);
        ok(&mut x.i, "node.patch", json!([w, B, { "content": { "kind": "stickyNote", "patch": { "isContentLocked": true } } }]));
        assert_eq!(x.note(B)["isContentLocked"], true);
    }

    #[test]
    fn a_note_that_was_moved_out_is_saved_in_the_app_again_as_a_copy_under_a_numbered_name_and_the_file_outside_stays() {
        let mut x = notes_world();
        let w = x.w.clone();
        let target = x.outside.join("movida.md");
        x.answer(Some(target.clone()));
        ok(&mut x.i, "note.moveFile", json!([w, B]));
        ok(&mut x.i, "note.write", json!([w, B, "B outside"]));
        write(x.notes.join("nota-b-2.md"), "a file no card names");
        let shown = ok(&mut x.i, "note.saveInApp", json!([w, B]));
        let stored = nodes(&shown).iter().find(|n| n["id"] == B).unwrap()["content"]["stickyNote"].clone();
        assert_eq!([&stored["fileName"], &stored["storageMode"]], [&json!("nota-b-3.md"), &json!({ "kind": "managed" })]);
        assert_eq!(read(x.notes.join("nota-b-3.md")), "B outside");
        assert_eq!(read(&target), "B outside", "the file outside is kept as it was");
        assert_eq!(read(x.notes.join("nota-b-2.md")), "a file no card names");
        ok(&mut x.i, "note.write", json!([w, B, "B inside"]));
        assert_eq!([read(x.notes.join("nota-b-3.md")), read(&target)], ["B inside", "B outside"]);
        assert_eq!(refused(call(&mut x.i, "note.saveInApp", json!([w, B]))), "note-not-external");
        assert_eq!(refused(call(&mut x.i, "note.saveInApp", json!([w, A]))), "note-not-external");
    }

    #[test]
    fn saving_in_the_app_changes_nothing_when_the_file_outside_is_gone_or_the_document_is_stale() {
        let mut x = notes_world();
        let w = x.w.clone();
        let target = x.outside.join("movida.md");
        x.answer(Some(target.clone()));
        ok(&mut x.i, "note.moveFile", json!([w, B]));
        let before = x.state();
        assert_eq!(refused(x.i.invoke("note.saveInApp", vec![json!(w), json!(B)], Some("old".into()))), "stale");
        assert_eq!(x.state(), before);
        assert_eq!(read(&target), "B");
        std::fs::remove_file(&target).unwrap();
        let gone = x.state();
        assert_eq!(refused(call(&mut x.i, "note.saveInApp", json!([w, B]))), "note-file-missing");
        assert_eq!(x.state(), gone);
    }

    #[test]
    fn the_file_manager_is_opened_on_the_file_of_a_note_where_its_card_says_it_is() {
        let mut x = notes_world();
        let w = x.w.clone();
        let shown: std::sync::Arc<std::sync::Mutex<Vec<PathBuf>>> = Default::default();
        let s = shown.clone();
        x.i.o.reveal = Box::new(move |p| { s.lock().unwrap().push(p.to_path_buf()); Ok(()) });
        assert_eq!(ok(&mut x.i, "note.reveal", json!([w, A])), json!(true));
        x.answer(Some(x.outside.join("movida.md")));
        ok(&mut x.i, "note.moveFile", json!([w, B]));
        assert_eq!(ok(&mut x.i, "note.reveal", json!([w, B])), json!(true));
        assert_eq!(*shown.lock().unwrap(), [x.notes.join("nota-a.md"), x.outside.join("movida.md")]);
        std::fs::remove_file(x.notes.join("nota-a.md")).unwrap();
        assert_eq!(refused(call(&mut x.i, "note.reveal", json!([w, A]))), "note-file-missing");
        assert_eq!(refused(call(&mut x.i, "note.reveal", json!([w, "no-such-note"]))), "unknown-node");
        assert_eq!(shown.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_duplicated_note_is_a_second_card_with_a_file_of_its_own_and_the_same_text_a_duplicated_terminal_takes_nothing_of_the_conversation_of_the_first() {
        let mut x = notes_world();
        let w = x.w.clone();
        let ids = std::sync::Arc::new(std::sync::Mutex::new(vec!["44444444-4444-4444-8444-444444444444", "55555555-5555-4555-8555-555555555555", "66666666-6666-4666-8666-666666666666", "77777777-7777-4777-8777-777777777777", "88888888-8888-4888-8888-888888888888"]));
        let next = ids.clone();
        x.i.t.new_id = Box::new(move || next.lock().unwrap().remove(0).into());
        let node_of = |x: &mut Nw, id: &str| nodes(&x.i.ws.get(&x.w).unwrap()["workspace"]).iter().find(|n| n["id"] == id).unwrap().clone();
        ok(&mut x.i, "node.duplicate", json!([w, A, null]));
        let first = node_of(&mut x, "44444444-4444-4444-8444-444444444444");
        assert_eq!([&first["frame"], &first["content"]["stickyNote"]["_0"]["fileName"], &first["content"]["stickyNote"]["_0"]["storageMode"]], [&json!([[30, 30], [260, 220]]), &json!("nota-a-2.md"), &json!({ "managed": {} })]);
        assert_eq!([read(x.notes.join("nota-a-2.md")), read(x.notes.join("nota-a.md"))], ["A", "A"]);
        write(x.notes.join("nota-a-3.md"), "a file no card names");
        ok(&mut x.i, "node.duplicate", json!([w, "44444444-4444-4444-8444-444444444444", { "x": 400, "y": 500 }]));
        let second = node_of(&mut x, "55555555-5555-4555-8555-555555555555");
        assert_eq!([&second["frame"][0], &second["content"]["stickyNote"]["_0"]["fileName"]], [&json!([400, 500]), &json!("nota-a-4.md")]);
        assert_eq!(read(x.notes.join("nota-a-3.md")), "a file no card names");
        x.answer(Some(x.outside.join("movida.md")));
        ok(&mut x.i, "note.moveFile", json!([w, B]));
        ok(&mut x.i, "node.duplicate", json!([w, B, null]));
        let third = node_of(&mut x, "66666666-6666-4666-8666-666666666666");
        assert_eq!([&third["content"]["stickyNote"]["_0"]["fileName"], &third["content"]["stickyNote"]["_0"]["storageMode"]], [&json!("nota-b-2.md"), &json!({ "managed": {} })]);
        assert_eq!([read(x.notes.join("nota-b-2.md")), read(x.outside.join("movida.md"))], ["B", "B"]);
        assert_eq!(refused(x.i.invoke("node.duplicate", vec![json!(w), json!(A), Value::Null], Some("old".into()))), "stale");
        assert_eq!(refused(call(&mut x.i, "node.duplicate", json!([w, "no-such-card", null]))), "unknown-node");
        seed(&mut x.i, &w, |d| list(d, "nodes").push(json!({ "id": "P", "zIndex": 1, "frame": [[0, 0], [100, 100]], "content": { "portal": { "_0": {} } } })));
        assert_eq!(refused(call(&mut x.i, "node.duplicate", json!([w, "P", null]))), "unsupported-duplicate");
        seed(&mut x.i, &w, |d| list(d, "nodes").retain(|n| n["id"] != "P"));
        let t = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        seed(&mut x.i, &w, |d| list(d, "nodes").push(json!({ "id": t, "zIndex": 9, "isLocked": true, "isRedacted": false, "createdAt": AT, "lastModifiedAt": AT, "frame": [[100, 100], [480, 300]],
            "content": { "terminal": { "_0": { "id": t, "name": "Codex", "command": "codex", "isUnloaded": true, "scrollbackFile": format!("{t}.scrollback"), "scrollbackLineCount": 40, "resumeCommand": "codex resume abc", "runningResumeCommand": "codex resume abc", "resumeUnresolved": true } } } })));
        ok(&mut x.i, "node.duplicate", json!([w, t, null]));
        ok(&mut x.i, "node.duplicate", json!([w, t, null]));
        let (twin, again) = (node_of(&mut x, "77777777-7777-4777-8777-777777777777"), node_of(&mut x, "88888888-8888-4888-8888-888888888888"));
        let f = &twin["content"]["terminal"]["_0"];
        assert_eq!([&f["id"], &f["name"], &f["command"], &twin["frame"][0], &twin["isLocked"], &f["isUnloaded"], &f["scrollbackFile"]],
            [&twin["id"], &json!("Codex #2"), &json!("codex"), &json!([130, 130]), &json!(false), &json!(false), &json!(format!("{}.scrollback", st(&twin["id"])))]);
        assert_eq!(again["content"]["terminal"]["_0"]["name"], "Codex #3");
        for key in ["resumeCommand", "runningResumeCommand", "resumeUnresolved"] {
            assert!(f.get(key).is_none(), "{key}");
        }
        assert_eq!(node_of(&mut x, t)["content"]["terminal"]["_0"]["resumeCommand"], "codex resume abc", "the first keeps its own");
        // BUGS #234: unloaded, a terminal keeps no conversation to bring back.
        ok(&mut x.i, "terminal.unload", json!([w, t]));
        let f = node_of(&mut x, t)["content"]["terminal"]["_0"].clone();
        for key in ["resumeCommand", "runningResumeCommand", "resumeUnresolved"] {
            assert!(f.get(key).is_none_or(Value::is_null), "{key} after unload");
        }
    }

    #[test]
    fn the_desktop_answers_on_its_own_thread_tells_the_page_and_lets_go_of_the_root_when_the_last_handle_goes() {
        let tmp = Tmp::new("ork-desktop-");
        let (tx, rx) = std::sync::mpsc::channel();
        let desktop = Desktop::open(&tmp.join("data"), options(AT), tx).unwrap();
        let made = desktop.call("workspace.create", vec![json!({ "name": "w", "icon": "x", "color": "c", "workingDirectory": "", "locationType": "local", "localTmux": false })], None).unwrap();
        assert_eq!(rx.recv().unwrap(), ("workspace.onChanged".to_string(), json!({ "workspaceId": made["id"], "generation": made["generation"] })));
        assert_eq!(desktop.call("node.setFrame", vec![made["id"].clone(), json!("x"), json!({ "x": 0, "y": 0, "width": 50, "height": 50 })], None).unwrap_err(), "Orkestri bridge: generation-required (node.setFrame)");
        assert!(Inner::open(&tmp.join("data"), options(AT), std::sync::mpsc::channel().0).is_err(), "one instance per root");
        let other = desktop.clone();
        drop(desktop);
        assert_eq!(other.with(|i| i.ws.list().unwrap().len()), 1);
        drop(other);
        let reopened = (0..50).find_map(|_| { std::thread::sleep(std::time::Duration::from_millis(20)); Inner::open(&tmp.join("data"), options(AT), std::sync::mpsc::channel().0).ok() });
        assert!(reopened.is_some(), "the lock is released when the last Desktop goes");
    }
}
