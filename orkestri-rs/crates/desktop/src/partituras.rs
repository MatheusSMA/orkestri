//! Port of desktop/partituras.cjs: a saved score is a piece of a canvas that can be put on a canvas again, one file per
//! score, `data/partituras/<ID>.orkestripartitura`, in the form of the current app (ids in capitals). A score older builds
//! and the Electron app stored as `<ID>.<old name>partitura` is still read, and saved under the new name when it changes.
use crate::*;
use ork_store::{owned_path, public_shape::node_to_public, public_shape::workspace_to_public};

pub const EXTENSION: &str = ".orkestripartitura";
// The extension of the scores older builds and the Electron app wrote: still read and imported, never written.
fn old_extension() -> String {
    format!(".{}partitura", ork_store::old_name())
}
const FORMAT: i64 = 2;
const LINKS: [(&str, &str, &str); 5] = [("connections", "terminalIdA", "terminalIdB"), ("noteConnections", "terminalId", "noteNodeId"), ("noteToNoteConnections", "noteNodeIdA", "noteNodeIdB"),
    ("portalConnections", "terminalId", "portalNodeId"), ("portalToPortalConnections", "portalNodeIdA", "portalNodeIdB")];
// What a saved terminal does not carry: what it ran, showed and could resume.
const NOT_SAVED: [&str; 5] = ["resumeCommand", "runningResumeCommand", "resumeUnresolved", "exitCode", "assignedRoleId"];
const IMPORT_MAX: u64 = 20 * 1024 * 1024;

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri partitura", code, detail)
}
pub(crate) fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36 && b.iter().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { *c == b'-' } else { c.is_ascii_hexdigit() })
}
fn upper(v: &Value) -> String {
    crate::ipc::js_text(v).to_uppercase()
}
fn text(v: &Value, max: usize) -> bool {
    v.as_str().is_some_and(|s| utf16(s) <= max)
}
fn fields(node: &mut Value) -> &mut Value {
    let kind = kind_of(node).to_string();
    &mut node["content"][kind]["_0"]
}
fn moved(frame: &Value, dx: f64, dy: f64) -> Value {
    json!([[num(f(&frame[0][0]) + dx), num(f(&frame[0][1]) + dy)], [frame[1][0], frame[1][1]]])
}
/// The score as the list shows it: its words, and the place and kind of each card for its small picture.
fn shown(score: &Value) -> Value {
    let or = |k: &str, d: Value| if score[k].is_null() { d } else { score[k].clone() };
    let cards: Vec<Value> = score["payload"]["nodes"].as_array().into_iter().flatten().filter(|n| n["frame"].is_array())
        .map(|n| json!({ "kind": kind_of(n), "x": n["frame"][0][0], "y": n["frame"][0][1], "width": n["frame"][1][0], "height": n["frame"][1][1] })).collect();
    let terminals: Vec<Value> = score["payload"]["nodes"].as_array().into_iter().flatten().filter(|n| kind_of(n) == "terminal").map(|n| {
        let t = &n["content"]["terminal"]["_0"];
        json!({ "id": n["id"], "name": if t["name"].is_null() { json!("") } else { t["name"].clone() }, "command": if t["command"].is_null() { json!("") } else { t["command"].clone() } })
    }).collect();
    json!({ "id": score["id"], "name": or("name", json!("")), "description": or("description", json!("")), "icon": or("icon", json!("book")), "color": or("color", json!("#007AFF")),
        "createdAt": score["createdAt"], "updatedAt": score["updatedAt"], "workspaceId": score["workspaceId"], "cards": cards, "terminals": terminals })
}
fn words(input: &Value) -> R<Map<String, Value>> {
    if !text(&input["name"], 200) || st(&input["name"]).trim().is_empty() {
        return Err(fail("invalid-name", ""));
    }
    if input.get("description").is_some() && !text(&input["description"], 5000) {
        return Err(fail("invalid-description", ""));
    }
    if input.get("icon").is_some() && (!text(&input["icon"], 60) || st(&input["icon"]).is_empty()) {
        return Err(fail("invalid-icon", ""));
    }
    Ok(obj(json!({ "name": st(&input["name"]).trim(), "description": input.get("description").cloned().unwrap_or(json!("")), "icon": input.get("icon").cloned().unwrap_or(json!("book")) })))
}
fn commands_of(input: &Value) -> R<Map<String, Value>> {
    match input.get("commands") {
        None | Some(Value::Null) => Ok(Map::new()),
        Some(Value::Object(m)) if m.values().all(|v| text(v, 2000)) => Ok(m.clone()),
        _ => Err(fail("invalid-commands", "")),
    }
}

impl Inner {
    fn file_of(&self, id: &str) -> R<PathBuf> {
        if !is_uuid(id) {
            return Err(fail("unknown-partitura", id));
        }
        owned_path(&self.root.root, &["partituras", &format!("{}{EXTENSION}", id.to_uppercase())])
    }
    fn old_file_of(&self, id: &str) -> R<PathBuf> {
        Ok(self.file_of(id)?.with_extension(&old_extension()[1..]))
    }
    // The file that holds the score: ours, else the one an older build stored.
    fn stored_of(&self, id: &str) -> R<PathBuf> {
        let (ours, old) = (self.file_of(id)?, self.old_file_of(id)?);
        Ok(if !exists(&ours) && exists(&old) { old } else { ours })
    }
    fn read_score(&self, id: &str) -> R<Value> {
        let score: Value = match std::fs::read(self.stored_of(id)?) {
            Ok(b) => serde_json::from_slice(&b).map_err(|_| fail("unknown-partitura", id))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(fail("unknown-partitura", id)),
            Err(e) => return Err(e.into()),
        };
        if score["formatVersion"] != FORMAT || !score["payload"]["nodes"].is_array() {
            return Err(fail("unsupported-partitura", id));
        }
        Ok(score)
    }
    fn write_score(&mut self, score: &Value) -> R<()> {
        let file = self.file_of(st(&score["id"]))?;
        let id = self.t.id();
        save_json(&file, score, &id)?;
        let _ = std::fs::remove_file(self.old_file_of(st(&score["id"]))?);
        Ok(())
    }
    fn all_scores(&self) -> R<Vec<Value>> {
        let folder = owned_path(&self.root.root, &["partituras"])?;
        let names = match std::fs::read_dir(&folder) {
            Ok(r) => r.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let old = old_extension();
        let mut ids: Vec<String> = names.iter().filter_map(|n| [EXTENSION, old.as_str()].into_iter().find(|e| n.to_lowercase().ends_with(e)).map(|e| n[..n.len() - e.len()].to_uppercase()))
            .filter(|id| is_uuid(id)).collect();
        ids.sort();
        ids.dedup();
        let mut all: Vec<Value> = ids.iter().filter_map(|id| self.read_score(id).ok()).collect();
        all.sort_by(|a, b| locale_cmp(&crate::ipc::js_text(&a["createdAt"]), &crate::ipc::js_text(&b["createdAt"])));
        Ok(all)
    }

    // What goes into a score, from the cards and strokes of a workspace named by `ids`. A band takes its terminals with it.
    fn payload_of(&mut self, workspace_id: &str, ids: &[String], include_commands: bool, commands: &Map<String, Value>) -> R<Value> {
        let workspace = self.ws.get(workspace_id)?["workspace"].clone();
        let mut wanted: Vec<String> = ids.to_vec();
        for n in nodes(&workspace) {
            if ids.iter().any(|x| n["id"] == x.as_str()) && n["content"]["band"]["_0"].is_object() {
                wanted.extend(n["content"]["band"]["_0"]["memberNodeIds"].as_array().into_iter().flatten().map(|v| st(v).to_string()));
            }
        }
        let has = |v: &Value| wanted.iter().any(|x| v == x.as_str());
        let chosen: Vec<Value> = nodes(&workspace).iter().filter(|n| has(&n["id"]) && kind_of(n) != "file").cloned().collect();
        let drawings: Vec<Value> = workspace["drawings"].as_array().into_iter().flatten().filter(|x| has(&x["id"])).cloned().collect();
        if chosen.is_empty() && drawings.is_empty() {
            return Err(fail("nothing-selected", ""));
        }
        let kept: Vec<Value> = chosen.iter().map(|n| n["id"].clone()).collect();
        let mut texts = Map::new();
        let mut out_nodes = Vec::new();
        for source in &chosen {
            let mut node = source.clone();
            let kind = kind_of(&node).to_string();
            node["id"] = upper(&node["id"]).into();
            if kind == "terminal" {
                let t = fields(&mut node);
                t["id"] = upper(&t["id"]).into();
                for (k, v) in [("status", json!("restored")), ("scrollbackFile", json!("")), ("scrollbackLineCount", json!(0)), ("isUnloaded", json!(false))] {
                    t[k] = v;
                }
                for k in NOT_SAVED {
                    t.as_object_mut().unwrap().shift_remove(k);
                }
                if !include_commands {
                    t["command"] = "".into();
                } else if let Some(c) = commands.get(st(&source["id"])).filter(|c| c.is_string()) {
                    t["command"] = c.clone();
                }
            }
            if kind == "stickyNote"
                && let Some(name) = node["content"]["stickyNote"]["_0"]["fileName"].as_str().filter(|s| !s.is_empty()).map(str::to_string) {
                    if let Some(body) = self.ws.read_note(workspace_id, &name)? {
                        texts.insert(st(&node["id"]).into(), body.into());
                    }
                    // A note of a score is kept by the app wherever the one it was saved from lived.
                    node["content"]["stickyNote"]["_0"]["storageMode"] = json!({ "managed": {} });
                }
            if kind == "band" {
                let b = fields(&mut node);
                let members: Vec<String> = b["memberNodeIds"].as_array().into_iter().flatten().filter(|m| kept.contains(m)).map(upper).collect();
                b["memberNodeIds"] = json!(members);
                b["selectedMemberId"] = upper(&b["selectedMemberId"]).into();
            }
            out_nodes.push(node);
        }
        let mut payload = Map::new();
        for (name, a, b) in LINKS {
            let links: Vec<Value> = workspace[name].as_array().into_iter().flatten().filter(|l| kept.contains(&l[a]) && kept.contains(&l[b])).map(|l| {
                let mut c = l.clone();
                for k in ["id", a, b] {
                    c[k] = upper(&l[k]).into();
                }
                c
            }).collect();
            payload.insert(name.into(), links.into());
        }
        payload.insert("drawings".into(), drawings.into_iter().map(|mut x| { x["id"] = upper(&x["id"]).into(); x }).collect());
        payload.insert("nodes".into(), out_nodes.into());
        payload.insert("noteTexts".into(), Value::Object(texts));
        payload.insert("sourceWorkingDirectory".into(), workspace.get("workingDirectory").filter(|v| !v.is_null()).cloned().unwrap_or(json!("")));
        payload.insert("sourceWorkspaceId".into(), upper(&json!(workspace_id)).into());
        payload.insert("terminalChatArchives".into(), json!({}));
        Ok(Value::Object(payload))
    }

    pub(crate) fn partitura_list(&self) -> R<Value> {
        Ok(self.all_scores()?.iter().map(shown).collect())
    }

    pub(crate) fn partitura_create(&mut self, g: &str, workspace_id: &str, input: &Value) -> R<Value> {
        self.ws.assert_current(workspace_id, g)?;
        let ids = input["ids"].as_array().filter(|a| a.len() <= 2000 && a.iter().all(Value::is_string)).ok_or_else(|| fail("nothing-selected", ""))?;
        let ids: Vec<String> = ids.iter().map(|v| st(v).to_string()).collect();
        let (id, stamp) = (self.t.id().to_uppercase(), self.now());
        let w = words(input)?;
        let commands = commands_of(input)?;
        let payload = self.payload_of(workspace_id, &ids, input["includeCommands"] != false, &commands)?;
        let mut score = obj(json!({ "appVersion": "", "color": "#007AFF", "createdAt": stamp }));
        score.extend(w);
        score.extend(obj(json!({ "formatVersion": FORMAT, "id": id, "payload": payload, "roles": [], "workspaceId": if input["global"] == true { Value::Null } else { upper(&json!(workspace_id)).into() } })));
        self.write_score(&Value::Object(score))?;
        Ok(json!({ "id": id }))
    }

    /// Atualizar Existente: what the score holds is replaced by the cards named now; its file, id, name and dates stay.
    pub(crate) fn partitura_update(&mut self, g: &str, workspace_id: &str, id: &str, ids: &[String]) -> R<Value> {
        self.ws.assert_current(workspace_id, g)?;
        let mut score = self.read_score(id)?;
        score["payload"] = self.payload_of(workspace_id, ids, true, &Map::new())?;
        score["updatedAt"] = self.now().into();
        self.write_score(&score)?;
        Ok(json!(true))
    }

    pub(crate) fn partitura_edit(&mut self, id: &str, input: &Value) -> R<Value> {
        let mut score = self.read_score(id)?;
        let commands = commands_of(input)?;
        let target = input.get("workspaceId").cloned().unwrap_or(json!("undefined"));
        if !target.is_null() && !is_uuid(&crate::ipc::js_text(&target)) {
            return Err(fail("invalid-workspace", ""));
        }
        for node in score["payload"]["nodes"].as_array_mut().unwrap() {
            if kind_of(node) == "terminal"
                && let Some(c) = commands.get(st(&node["id"])).filter(|c| c.is_string()) {
                    node["content"]["terminal"]["_0"]["command"] = c.clone();
                }
        }
        let w = words(input)?;
        score.as_object_mut().unwrap().extend(w);
        score["workspaceId"] = if target.is_null() { Value::Null } else { upper(&target).into() };
        score["updatedAt"] = self.now().into();
        self.write_score(&score)?;
        Ok(json!(true))
    }

    pub(crate) fn partitura_delete(&mut self, id: &str) -> R<Value> {
        self.read_score(id)?;
        let _ = std::fs::remove_file(self.file_of(id)?);
        let _ = std::fs::remove_file(self.old_file_of(id)?);
        Ok(json!(true))
    }

    /// Salvar em…: the same file, where the person says. A closed dialog answers null.
    pub(crate) fn partitura_export(&mut self, id: &str) -> R<Value> {
        let score = self.read_score(id)?;
        let clean: String = crate::ipc::js_text(&score["name"]).chars().map(|c| if "\\/:*?\"<>|".contains(c) || c <= '\u{1f}' { '_' } else { c }).take(100).collect();
        // Own (owner request 2026-11-18): an exported score is a `.orkestripartitura`; the stored ones keep their name.
        let name = format!("{}.orkestripartitura", if clean.is_empty() { "Partitura" } else { &clean });
        let options = json!({ "title": "Exportar Partitura", "defaultPath": name, "filters": [{ "name": "Partitura", "extensions": ["orkestripartitura"] }] });
        let Some(target) = (self.o.save_dialog)(&options).map_err(foreign)?.filter(|t| !t.is_empty()) else { return Ok(Value::Null) };
        std::fs::copy(self.stored_of(id)?, &target)?;
        Ok(target.into())
    }

    /// Importar Partituras…: the files the person chooses, each read whole; a taken id comes in under a new one, a score
    /// of a workspace this app does not hold becomes a global one. Answers null when nothing was chosen.
    pub(crate) fn partitura_import(&mut self) -> R<Value> {
        let options = json!({ "title": "Importar Partituras", "properties": ["openFile", "multiSelections"], "filters": [{ "name": "Partitura", "extensions": ["orkestripartitura".to_string(), old_extension()[1..].to_string()] }] });
        let files = (self.o.open_dialog)(&options).map_err(foreign)?;
        if files.is_empty() {
            return Ok(Value::Null);
        }
        let known: Vec<String> = self.ws.list()?.iter().map(|item| item["workspace"]["id"].as_str().unwrap_or("").to_uppercase()).collect();
        let (mut imported, mut refused_) = (Vec::new(), Vec::new());
        for file in files.iter().take(200) {
            let name = basename(file, "").to_string();
            let score = std::fs::metadata(file).ok().filter(|m| m.len() <= IMPORT_MAX).and_then(|_| std::fs::read(file).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            let Some(score) = score.filter(Value::is_object) else {
                refused_.push(json!({ "name": name, "reason": "unreadable" }));
                continue;
            };
            if score["formatVersion"] != FORMAT || !score["payload"]["nodes"].is_array() {
                refused_.push(json!({ "name": name, "reason": "unsupported-partitura" }));
                continue;
            }
            if !text(&score["name"], 200) || st(&score["name"]).trim().is_empty() {
                refused_.push(json!({ "name": name, "reason": "invalid-name" }));
                continue;
            }
            let given = crate::ipc::js_text(&score["id"]);
            let free = is_uuid(&given) && !exists(self.stored_of(&given)?);
            let mut kept = score.clone();
            kept["id"] = if free { given.to_uppercase() } else { self.t.id().to_uppercase() }.into();
            kept["workspaceId"] = if truthy(&score["workspaceId"]) && known.contains(&upper(&score["workspaceId"])) { upper(&score["workspaceId"]).into() } else { Value::Null };
            self.write_score(&kept)?;
            imported.push(shown(&kept));
        }
        Ok(json!({ "imported": imported, "refused": refused_ }))
    }

    /// The cards of the score, made again on the canvas of `workspace_id`, centred on `at`.
    pub(crate) fn partitura_apply(&mut self, g: &str, workspace_id: &str, id: &str, at: &Value) -> R<Value> {
        self.ws.assert_current(workspace_id, g)?;
        let score = self.read_score(id)?;
        let payload = &score["payload"];
        let target = self.ws.get(workspace_id)?["workspace"].clone();
        let source_nodes = payload["nodes"].as_array().unwrap().clone();
        let frames: Vec<Value> = source_nodes.iter().map(|n| if n["content"]["band"]["_0"]["frame"].is_null() { n["frame"].clone() } else { n["content"]["band"]["_0"]["frame"].clone() }).filter(Value::is_array).collect();
        let strokes: Vec<Value> = payload["drawings"].as_array().into_iter().flatten().filter(|x| x["origin"].is_array() && x["size"].is_array()).cloned().collect();
        let mut xs: Vec<(f64, f64)> = frames.iter().map(|fr| (f(&fr[0][0]), f(&fr[0][0]) + f(&fr[1][0]))).collect();
        xs.extend(strokes.iter().map(|s| (f(&s["origin"][0]), f(&s["origin"][0]) + f(&s["size"][0]))));
        let mut ys: Vec<(f64, f64)> = frames.iter().map(|fr| (f(&fr[0][1]), f(&fr[0][1]) + f(&fr[1][1]))).collect();
        ys.extend(strokes.iter().map(|s| (f(&s["origin"][1]), f(&s["origin"][1]) + f(&s["size"][1]))));
        if xs.is_empty() {
            return Err(fail("empty-partitura", id));
        }
        let span = |v: &[(f64, f64)]| (v.iter().map(|p| p.0).fold(f64::INFINITY, f64::min) + v.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max)) / 2.0;
        let (dx, dy) = (round(f(&at["x"]) - span(&xs)), round(f(&at["y"]) - span(&ys)));
        let fresh: Vec<(String, String)> = source_nodes.iter().map(|n| (upper(&n["id"]), self.t.id())).collect();
        let fresh_of = |v: &Value| fresh.iter().find(|(k, _)| *k == upper(v)).map(|(_, x)| x.clone());
        let stamp = self.now();
        let mut top = top_z(nodes(&target)).max(top_z(target["drawings"].as_array().map_or(&[], Vec::as_slice)));
        let mut taken: Vec<String> = nodes(&target).iter().filter_map(|n| n["content"]["stickyNote"]["_0"]["fileName"].as_str()).filter(|s| !s.is_empty()).map(str::to_lowercase).collect();
        let mut sorted = source_nodes.clone();
        sorted.sort_by(|a, b| a["zIndex"].as_f64().unwrap_or(0.0).total_cmp(&b["zIndex"].as_f64().unwrap_or(0.0)));
        let (mut made, mut files) = (Vec::new(), Vec::new());
        let mut result = (|| -> R<()> {
            for source in &sorted {
                let mut node = source.clone();
                let kind = kind_of(&node).to_string();
                let node_id = fresh_of(&source["id"]).unwrap();
                top += 1.0;
                for (k, v) in [("id", json!(node_id)), ("frame", moved(&node["frame"], dx, dy)), ("zIndex", num(top)), ("createdAt", json!(stamp)), ("lastModifiedAt", json!(stamp)), ("isLocked", json!(false))] {
                    node[k] = v;
                }
                if kind == "terminal" {
                    let t = fields(&mut node);
                    for (k, v) in [("id", json!(node_id)), ("status", json!("idle")), ("isUnloaded", json!(false)), ("scrollbackFile", json!(format!("{node_id}.scrollback"))), ("scrollbackLineCount", json!(0)),
                        ("activeChatThread", json!(0)), ("prefersChatMode", json!(false))] {
                        t[k] = v;
                    }
                    for k in NOT_SAVED.iter().chain(&["chatThreads", "lastActiveAt"]) {
                        t.as_object_mut().unwrap().shift_remove(*k);
                    }
                }
                if kind == "stickyNote" {
                    // A file of its own, under the name it had when that is free here, otherwise with the first free number from 2.
                    let given = st(&node["content"]["stickyNote"]["_0"]["fileName"]);
                    let plain = !given.is_empty() && utf16(given) <= 200 && !given.chars().any(|c| "\\/:*?\"<>|".contains(c) || c <= '\u{1f}') && !given.starts_with('.');
                    let wanted = if plain { given.to_string() } else { format!("{node_id}.md") };
                    let e = if extname(&wanted).is_empty() { ".md" } else { extname(&wanted) }.to_string();
                    let base = basename(&wanted, &e).to_string();
                    let mut name = wanted.clone();
                    let mut number = 2;
                    while taken.contains(&name.to_lowercase()) || self.ws.read_note(workspace_id, &name)?.is_some() {
                        if number > 500 {
                            return Err(fail("note-name-taken", &wanted));
                        }
                        name = format!("{base}-{number}{e}");
                        number += 1;
                    }
                    taken.push(name.to_lowercase());
                    let note = fields(&mut node);
                    note["fileName"] = name.clone().into();
                    note["storageMode"] = json!({ "managed": {} });
                    let body = payload["noteTexts"][upper(&source["id"])].as_str().unwrap_or("").to_string();
                    self.ws.write_note(workspace_id, &name, &body)?;
                    files.push(name);
                }
                if kind == "band" {
                    let b = fields(&mut node);
                    b["frame"] = moved(&b["frame"], dx, dy);
                    b["memberNodeIds"] = b["memberNodeIds"].as_array().into_iter().flatten().filter_map(&fresh_of).collect();
                    b["selectedMemberId"] = fresh_of(&b["selectedMemberId"]).map_or(Value::Null, Value::from);
                }
                made.push(node);
            }
            Ok(())
        })();
        let mut shown_ws = Value::Null;
        if result.is_ok() {
            result = (|| -> R<()> {
                // Terminals first, each through the app's own way of making one, so it starts; then everything else in one change.
                let mut current = g.to_string();
                for node in made.iter().filter(|n| kind_of(n) == "terminal") {
                    current = st(&self.node_create(&current, workspace_id, node_to_public(node))?["generation"]).to_string();
                }
                let (made, payload) = (&made, payload);
                let t = &mut self.t;
                let r = self.ws.mutate(workspace_id, &current, |d| {
                    for node in made.iter().filter(|n| kind_of(n) != "terminal") {
                        if kind_of(node) == "band" && node["content"]["band"]["_0"]["memberNodeIds"].as_array().map_or(0, Vec::len) < 2 {
                            continue; // a band whose terminals are not all there is no band
                        }
                        list(d, "nodes").push(node.clone());
                    }
                    for (name, a, b) in LINKS {
                        for link in payload[name].as_array().into_iter().flatten() {
                            let (Some(x), Some(y)) = (fresh_of(&link[a]), fresh_of(&link[b])) else { continue };
                            let mut c = link.clone();
                            for (k, v) in [("id", json!(t.id())), ("createdAt", json!(stamp)), (a, json!(x)), (b, json!(y))] {
                                c[k] = v;
                            }
                            if let Some(points) = link["ropePoints"].as_array() {
                                c["ropePoints"] = points.iter().map(|p| json!([num(f(&p[0]) + dx), num(f(&p[1]) + dy)])).collect();
                            }
                            list(d, name).push(c);
                        }
                    }
                    for item in &strokes {
                        let mut c = item.clone();
                        top += 1.0;
                        c["id"] = t.id().into();
                        c["origin"] = json!([num(f(&item["origin"][0]) + dx), num(f(&item["origin"][1]) + dy)]);
                        c["zIndex"] = num(top);
                        list(d, "drawings").push(c);
                    }
                    Ok(())
                })?;
                shown_ws = workspace_to_public(&r["workspace"], st(&r["generation"]));
                Ok(())
            })();
        }
        if let Err(e) = result {
            // Nothing of a score that could not be put is left behind as a file no card names.
            let named: Vec<String> = self.ws.get(workspace_id).map(|w| nodes(&w["workspace"]).iter().filter_map(|n| n["content"]["stickyNote"]["_0"]["fileName"].as_str().map(str::to_string)).collect()).unwrap_or_default();
            for name in files.iter().filter(|x| !named.contains(x)) {
                if let Ok(p) = self.ws.note_location(workspace_id, name) {
                    let _ = std::fs::remove_file(p);
                }
            }
            return Err(e);
        }
        Ok(shown_ws)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    const N1: &str = "11111111-1111-4111-8111-11111111aaaa";
    const N2: &str = "22222222-2222-4222-8222-22222222bbbb";
    const T1: &str = "33333333-3333-4333-8333-33333333cccc";
    const F1: &str = "44444444-4444-4444-8444-44444444dddd";
    const AT: &str = "2026-11-17T12:00:00.000Z";

    fn base(id: &str, x: i64, y: i64, w: i64, h: i64) -> Value {
        json!({ "id": id, "frame": { "x": x, "y": y, "width": w, "height": h }, "zIndex": 1, "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": AT, "lastModifiedAt": AT })
    }
    fn with(mut a: Value, b: Value) -> Value {
        a.as_object_mut().unwrap().extend(obj(b));
        a
    }
    fn note(id: &str, x: i64, name: &str) -> Value {
        with(base(id, x, 100, 260, 220), json!({ "content": { "kind": "stickyNote", "stickyNote": { "id": id, "fileName": name, "text": "", "color": "yellow", "fontSize": 14, "hasCustomName": false, "isContentLocked": false, "isPreviewing": true, "storageMode": { "kind": "managed" } } } }))
    }
    fn terminal(id: &str) -> Value {
        with(base(id, 700, 100, 480, 300), json!({ "content": { "kind": "terminal", "terminal": { "id": id, "name": "Codex", "agentType": "codex", "command": "codex --model x", "shellPath": "", "workingDirectory": "", "fontSize": 13, "status": "running",
            "isUnloaded": false, "scrollbackFile": format!("{id}.scrollback"), "scrollbackLineCount": 40, "color": "#007AFF", "isManager": false, "resumeCommand": "codex resume abc", "chatThreads": ["A", "B"], "activeChatThread": 1 } } }))
    }
    struct Wd {
        tmp: Tmp,
        i: Inner,
        w: String,
        v: String,
        started: Arc<Mutex<Vec<String>>>,
        save: Arc<Mutex<(Option<String>, Vec<String>)>>,
        open_files: Arc<Mutex<Vec<String>>>,
    }
    fn world() -> Wd {
        let tmp = Tmp::new("ork-partituras-");
        let (mut i, _) = open(&tmp, options(AT));
        let started: Arc<Mutex<Vec<String>>> = Default::default();
        let s = started.clone();
        i.o.terminal = Box::new(move |m, a| { if m == "terminal.start" { s.lock().unwrap().push(st(&a[1]).into()); } Ok(Value::Null) });
        let save: Arc<Mutex<(Option<String>, Vec<String>)>> = Default::default();
        let sv = save.clone();
        i.o.save_dialog = Box::new(move |o| { let mut x = sv.lock().unwrap(); x.1.push(st(&o["defaultPath"]).into()); Ok(x.0.clone()) });
        let open_files: Arc<Mutex<Vec<String>>> = Default::default();
        let of = open_files.clone();
        i.o.open_dialog = Box::new(move |_| Ok(of.lock().unwrap().clone()));
        let w = create_workspace(&mut i, "C:\\work");
        let v = create_workspace(&mut i, "");
        for n in [note(N1, 100, "nota-a.md"), note(N2, 400, "nota-b.md"), terminal(T1), with(base(F1, 0, 500, 200, 160), json!({ "content": { "kind": "file", "file": { "displayName": "x.zip", "storageMode": { "kind": "referenced", "originalPath": "C:\\x.zip" } } } }))] {
            seed(&mut i, &w, |d| list(d, "nodes").push(ork_store::public_shape::node_to_disk(&n)));
        }
        ok(&mut i, "note.write", json!([w, N1, "# Nota A\nReferência."]));
        ok(&mut i, "note.write", json!([w, N2, "B"]));
        ok(&mut i, "connection.createNoteToNoteConnection", json!([w, N1, N2]));
        ok(&mut i, "connection.createNoteConnection", json!([w, T1, N1]));
        Wd { tmp, i, w, v, started, save, open_files }
    }
    fn file_of(w: &Wd, id: &str) -> PathBuf {
        w.tmp.join("data/partituras").join(format!("{id}{EXTENSION}"))
    }
    fn score(w: &Wd, id: &str) -> Value {
        json_of(file_of(w, id))
    }
    fn create(w: &mut Wd, input: Value) -> String {
        let ws = w.w.clone();
        st(&ok(&mut w.i, "partitura.create", json!([ws, input]))["id"]).to_string()
    }

    #[test]
    fn a_score_is_one_file_in_the_form_the_current_app_writes() {
        let mut w = world();
        let id = create(&mut w, json!({ "name": "  Tudo  ", "description": "três cartões", "ids": [N1, N2, T1, F1], "global": false }));
        assert!(id.len() == 36 && id == id.to_uppercase());
        let s = score(&w, &id);
        let mut keys: Vec<&String> = s.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["appVersion", "color", "createdAt", "description", "formatVersion", "icon", "id", "name", "payload", "roles", "workspaceId"]);
        assert_eq!([&s["formatVersion"], &s["name"], &s["description"], &s["icon"], &s["color"], &s["workspaceId"], &s["roles"]], [&json!(2), &json!("Tudo"), &json!("três cartões"), &json!("book"), &json!("#007AFF"), &json!(w.w.to_uppercase()), &json!([])]);
        let mut pk: Vec<&String> = s["payload"].as_object().unwrap().keys().collect();
        pk.sort();
        assert_eq!(pk, ["connections", "drawings", "nodes", "noteConnections", "noteTexts", "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "sourceWorkingDirectory", "sourceWorkspaceId", "terminalChatArchives"]);
        assert_eq!(s["payload"]["nodes"].as_array().unwrap().iter().map(|n| n["id"].clone()).collect::<Vec<_>>(), [N1, N2, T1].map(|x| json!(x.to_uppercase())), "the attached file is left out");
        assert_eq!(s["payload"]["noteTexts"], json!({ N1.to_uppercase(): "# Nota A\nReferência.", N2.to_uppercase(): "B" }));
        assert_eq!(s["payload"]["noteToNoteConnections"][0]["noteNodeIdA"], json!(N1.to_uppercase()));
        assert_eq!(s["payload"]["noteConnections"][0]["terminalId"], json!(T1.to_uppercase()));
        let saved = &s["payload"]["nodes"][2]["content"]["terminal"]["_0"];
        assert_eq!([&saved["id"], &saved["command"], &saved["status"], &saved["scrollbackFile"], &saved["scrollbackLineCount"], &saved["resumeCommand"]], [&json!(T1.to_uppercase()), &json!("codex --model x"), &json!("restored"), &json!(""), &json!(0), &Value::Null]);
        assert_eq!(s["payload"]["sourceWorkingDirectory"], "C:\\work");
        assert_eq!(ok(&mut w.i, "partitura.list", json!([])), json!([{ "id": id, "name": "Tudo", "description": "três cartões", "icon": "book", "color": "#007AFF", "createdAt": AT, "updatedAt": null, "workspaceId": w.w.to_uppercase(),
            "cards": [{ "kind": "stickyNote", "x": 100, "y": 100, "width": 260, "height": 220 }, { "kind": "stickyNote", "x": 400, "y": 100, "width": 260, "height": 220 }, { "kind": "terminal", "x": 700, "y": 100, "width": 480, "height": 300 }],
            "terminals": [{ "id": T1.to_uppercase(), "name": "Codex", "command": "codex --model x" }] }]));
    }

    #[test]
    fn applying_a_score_makes_its_cards_again_with_new_ids_centred_on_the_point_each_note_with_its_text_in_a_file_of_its_own_the_links_made_again() {
        let mut w = world();
        let id = create(&mut w, json!({ "name": "Notas", "ids": [N1, N2], "global": true }));
        assert_eq!(score(&w, &id)["workspaceId"], Value::Null, "a score for every workspace");
        let v = w.v.clone();
        let shown = ok(&mut w.i, "partitura.apply", json!([v, id, { "x": 10000, "y": 9900 }]));
        assert_eq!(shown["generation"], json!(generation(&mut w.i, &v)));
        let made = shown["nodes"].as_array().unwrap().clone();
        assert_eq!(made.len(), 2);
        assert!(made.iter().all(|n| n["id"] != N1 && n["id"] != N2 && n["id"].as_str().unwrap().len() == 36));
        assert_eq!(made.iter().map(|n| n["frame"].clone()).collect::<Vec<_>>(), [json!({ "x": 9720, "y": 9790, "width": 260, "height": 220 }), json!({ "x": 10020, "y": 9790, "width": 260, "height": 220 })]);
        assert_eq!(made.iter().map(|n| n["content"]["stickyNote"]["fileName"].clone()).collect::<Vec<_>>(), [json!("nota-a.md"), json!("nota-b.md")]);
        assert_eq!(made.iter().map(|n| w.i.ws.read_note(&v, st(&n["content"]["stickyNote"]["fileName"])).unwrap().unwrap()).collect::<Vec<_>>(), ["# Nota A\nReferência.", "B"]);
        assert_eq!([&shown["noteToNoteConnections"][0]["noteNodeIdA"], &shown["noteToNoteConnections"][0]["noteNodeIdB"]], [&made[0]["id"], &made[1]["id"]]);
        let again = ok(&mut w.i, "partitura.apply", json!([v, id, { "x": 10000, "y": 9900 }]));
        assert_eq!(again["nodes"].as_array().unwrap()[2..].iter().map(|n| n["content"]["stickyNote"]["fileName"].clone()).collect::<Vec<_>>(), [json!("nota-a-2.md"), json!("nota-b-2.md")]);
        assert_eq!(again["noteToNoteConnections"].as_array().unwrap().len(), 2);
        let ws = w.w.clone();
        assert_eq!(w.i.ws.get(&ws).unwrap()["workspace"]["nodes"].as_array().unwrap().len(), 4, "the workspace it was saved from is untouched");
    }

    #[test]
    fn a_terminal_of_a_score_is_made_through_the_apps_own_way_so_it_starts_with_its_command_and_none_of_its_past() {
        let mut w = world();
        let id = create(&mut w, json!({ "name": "Com terminal", "ids": [T1, N1], "global": false }));
        let v = w.v.clone();
        let shown = ok(&mut w.i, "partitura.apply", json!([v, id, { "x": 0, "y": 0 }]));
        let started = w.started.lock().unwrap().clone();
        assert_eq!(started.len(), 1);
        let node = file(&w.i, &v)["nodes"].as_array().unwrap().iter().find(|n| kind_of(n) == "terminal").unwrap().clone();
        let t = &node["content"]["terminal"]["_0"];
        assert_eq!([&t["name"], &t["command"], &t["status"], &t["isUnloaded"], &t["scrollbackFile"], &t["chatThreads"], &t["resumeCommand"], &t["activeChatThread"]],
            [&json!("Codex"), &json!("codex --model x"), &json!("idle"), &json!(false), &json!(format!("{}.scrollback", st(&node["id"]))), &Value::Null, &Value::Null, &json!(0)]);
        assert_eq!([&t["id"], &node["id"]], [&json!(started[0]), &json!(started[0])]);
        assert_ne!(started[0], T1);
        let note_id = shown["nodes"].as_array().unwrap().iter().find(|n| n["content"]["kind"] == "stickyNote").unwrap()["id"].clone();
        assert_eq!([&shown["noteConnections"][0]["terminalId"], &shown["noteConnections"][0]["noteNodeId"]], [&json!(started[0]), &note_id]);
        let bare = create(&mut w, json!({ "name": "Sem comando", "ids": [T1], "includeCommands": false }));
        assert_eq!(score(&w, &bare)["payload"]["nodes"][0]["content"]["terminal"]["_0"]["command"], "");
        let edited = create(&mut w, json!({ "name": "Outro comando", "ids": [T1], "commands": { T1: "codex --model y" } }));
        let list = ok(&mut w.i, "partitura.list", json!([]));
        assert_eq!(list.as_array().unwrap().iter().find(|s| s["id"] == edited.as_str()).unwrap()["terminals"][0]["command"], "codex --model y");
    }

    #[test]
    fn a_score_is_updated_in_the_same_file_edited_saved_elsewhere_and_deleted() {
        let mut w = world();
        let id = create(&mut w, json!({ "name": "Uma", "ids": [N1] }));
        let ws = w.w.clone();
        ok(&mut w.i, "node.setFrame", json!([ws, N1, { "x": 140, "y": 120, "width": 300, "height": 220 }]));
        assert_eq!(ok(&mut w.i, "partitura.update", json!([ws, id, [N1, N2]])), json!(true));
        let s = score(&w, &id);
        assert_eq!([&s["id"], &s["name"], &s["createdAt"], &s["updatedAt"]], [&json!(id), &json!("Uma"), &json!(AT), &json!(AT)]);
        assert_eq!(s["payload"]["nodes"].as_array().unwrap().iter().map(|n| n["frame"].clone()).collect::<Vec<_>>(), [json!([[140, 120], [300, 220]]), json!([[400, 100], [260, 220]])]);
        assert_eq!(names(w.tmp.join("data/partituras")).len(), 1, "the same file");
        assert_eq!(ok(&mut w.i, "partitura.edit", json!([id, { "name": "Outra", "description": "d", "icon": "brain", "workspaceId": null }])), json!(true));
        let s = score(&w, &id);
        assert_eq!([&s["name"], &s["description"], &s["icon"], &s["workspaceId"], &json!(s["payload"]["nodes"].as_array().unwrap().len())], [&json!("Outra"), &json!("d"), &json!("brain"), &Value::Null, &json!(2)]);
        assert_eq!(ok(&mut w.i, "partitura.export", json!([id])), Value::Null, "a closed dialog");
        let target = w.tmp.join("copia.orkestripartitura").to_string_lossy().to_string();
        w.save.lock().unwrap().0 = Some(target.clone());
        assert_eq!(ok(&mut w.i, "partitura.export", json!([id])), json!(target));
        assert_eq!(w.save.lock().unwrap().1.last().unwrap(), "Outra.orkestripartitura");
        assert_eq!(read(&target), read(file_of(&w, &id)));
        assert_eq!(ok(&mut w.i, "partitura.delete", json!([id])), json!(true));
        assert!(!file_of(&w, &id).exists());
        assert_eq!(ok(&mut w.i, "partitura.list", json!([])), json!([]));
    }

    // The Electron app (and older builds) store a score under the old product's extension: it is listed and applied as it
    // is, saved under ours when it changes, and deleted whole.
    #[test]
    fn a_score_written_by_the_current_app_is_listed_and_applied() {
        let mut w = world();
        let id = "6F88BB23-EE7D-4F95-AFA9-AD2FBA30DC2F";
        write(file_of(&w, id).with_extension(&old_extension()[1..]), serde_json::to_string_pretty(&json!({ "appVersion": "", "color": "#007AFF", "createdAt": "2026-11-17T23:40:26Z", "description": "", "formatVersion": 2, "icon": "book", "id": id, "name": "Partitura UAT", "roles": [], "workspaceId": "17E0C66B-3E3C-4EB4-A4C0-DF8E6A336B43",
            "payload": { "connections": [], "drawings": [], "noteConnections": [], "noteToNoteConnections": [], "portalConnections": [], "portalToPortalConnections": [], "sourceWorkingDirectory": "", "sourceWorkspaceId": "17E0C66B-3E3C-4EB4-A4C0-DF8E6A336B43", "terminalChatArchives": {},
                "noteTexts": { "42DBA53C-DC17-4AF4-B517-F0949E732692": "# Nota A\nReferência visual do canvas." },
                "nodes": [{ "id": "42DBA53C-DC17-4AF4-B517-F0949E732692", "frame": [[9560, 9600], [260, 220]], "zIndex": 1, "isLocked": false, "isRedacted": false, "createdAt": "2026-11-17T23:39:54Z", "lastModifiedAt": "2026-11-17T23:39:54Z",
                    "content": { "stickyNote": { "_0": { "color": "yellow", "fileName": "nota-a.md", "fontSize": 14, "hasCustomName": false, "isContentLocked": false, "isPreviewing": true, "storageMode": { "managed": {} } } } } }] } })).unwrap());
        assert_eq!(ok(&mut w.i, "partitura.list", json!([])).as_array().unwrap().iter().map(|s| json!([s["id"], s["name"], s["cards"].as_array().unwrap().len()])).collect::<Vec<_>>(), [json!([id, "Partitura UAT", 1])]);
        let v = w.v.clone();
        let shown = ok(&mut w.i, "partitura.apply", json!([v, id, { "x": 10010, "y": 9900 }]));
        assert_eq!(shown["nodes"][0]["frame"], json!({ "x": 9880, "y": 9790, "width": 260, "height": 220 }));
        assert_eq!(w.i.ws.read_note(&v, "nota-a.md").unwrap().unwrap(), "# Nota A\nReferência visual do canvas.");
        assert_eq!(ok(&mut w.i, "partitura.edit", json!([id, { "name": "Renomeada", "description": "", "icon": "book", "workspaceId": null }])), json!(true));
        assert_eq!(names(w.tmp.join("data/partituras")), [format!("{id}{EXTENSION}")]);
        assert_eq!(score(&w, id)["name"], "Renomeada");
        write(file_of(&w, id).with_extension(&old_extension()[1..]), "{}");
        assert_eq!(ok(&mut w.i, "partitura.list", json!([])).as_array().unwrap().len(), 1, "one score per id");
        ok(&mut w.i, "partitura.delete", json!([id]));
        assert_eq!(names(w.tmp.join("data/partituras")), Vec::<String>::new());
    }

    #[test]
    fn refusals_change_nothing_a_stale_workspace_nothing_selected_a_name_that_is_none_an_unknown_or_damaged_score() {
        let mut w = world();
        let (ws, v) = (w.w.clone(), w.v.clone());
        assert_eq!(refused(w.i.call("partitura.create", vec![json!(ws), json!({ "name": "x", "ids": [N1] })], Some("old".into()))), "stale");
        assert_eq!(refused(call(&mut w.i, "partitura.create", json!([ws, { "name": "x", "ids": [F1] }]))), "nothing-selected");
        assert_eq!(refused(call(&mut w.i, "partitura.create", json!([ws, { "name": "   ", "ids": [N1] }]))), "invalid-name");
        assert!(!w.tmp.join("data/partituras").exists());
        let id = create(&mut w, json!({ "name": "x", "ids": [N1] }));
        for bad in ["nope", "../x", "00000000-0000-4000-8000-000000000000"] {
            assert_eq!(refused(call(&mut w.i, "partitura.delete", json!([bad]))), "unknown-partitura", "{bad}");
            assert_eq!(refused(call(&mut w.i, "partitura.apply", json!([v, bad, { "x": 0, "y": 0 }]))), "unknown-partitura", "{bad}");
        }
        assert_eq!(refused(w.i.call("partitura.apply", vec![json!(v), json!(id), json!({ "x": 0, "y": 0 })], Some("old".into()))), "stale");
        write(file_of(&w, "99999999-9999-4999-8999-999999999999"), "{ half");
        write(w.tmp.join("data/partituras/notes.txt"), "not a score");
        assert_eq!(ok(&mut w.i, "partitura.list", json!([])).as_array().unwrap().iter().map(|s| s["id"].clone()).collect::<Vec<_>>(), [json!(id)]);
        assert_eq!(w.i.ws.get(&v).unwrap()["workspace"]["nodes"], json!([]));
    }

    #[test]
    fn scores_are_imported_from_chosen_files_kept_as_they_are_a_taken_id_replaced_a_file_that_is_no_score_refused_and_nothing_written_for_it() {
        let mut w = world();
        let out = w.tmp.join("saida");
        std::fs::create_dir(&out).unwrap();
        let id = create(&mut w, json!({ "name": "Para levar", "ids": [N1, N2] }));
        let exported_path = out.join("levada.orkestripartitura").to_string_lossy().to_string();
        w.save.lock().unwrap().0 = Some(exported_path.clone());
        ok(&mut w.i, "partitura.export", json!([id]));
        let exported = read(&exported_path);
        assert_eq!(ok(&mut w.i, "partitura.import", json!([])), Value::Null);
        *w.open_files.lock().unwrap() = vec![exported_path.clone()];
        let twice = ok(&mut w.i, "partitura.import", json!([]));
        assert_eq!([json!(twice["imported"].as_array().unwrap().len()), twice["refused"].clone(), twice["imported"][0]["name"].clone(), json!(twice["imported"][0]["id"] != id.as_str()), json!(twice["imported"][0]["cards"].as_array().unwrap().len())],
            [json!(1), json!([]), json!("Para levar"), json!(true), json!(2)]);
        assert_eq!(read(file_of(&w, &id)), exported);
        assert_eq!(ok(&mut w.i, "partitura.list", json!([])).as_array().unwrap().len(), 2);
        for s in ok(&mut w.i, "partitura.list", json!([])).as_array().unwrap() {
            ok(&mut w.i, "partitura.delete", json!([s["id"]]));
        }
        let back = ok(&mut w.i, "partitura.import", json!([]));
        assert_eq!([back["imported"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect::<Value>(), back["refused"].clone()], [json!([id]), json!([])]);
        assert_eq!(json_of(file_of(&w, &id)), serde_json::from_str::<Value>(&exported).unwrap());
        let mut foreign = serde_json::from_str::<Value>(&exported).unwrap();
        foreign["id"] = "6F88BB23-EE7D-4F95-AFA9-AD2FBA30DC2F".into();
        foreign["workspaceId"] = "17E0C66B-3E3C-4EB4-A4C0-DF8E6A336B43".into();
        foreign["name"] = "De outra máquina".into();
        let f = |n: &str| out.join(n).to_string_lossy().to_string();
        let old = old_extension();
        write(f(&format!("outra{old}")), foreign.to_string());
        write(f(&format!("quebrada{old}")), "{ not json");
        write(f(&format!("antiga{old}")), with(foreign.clone(), json!({ "formatVersion": 1 })).to_string());
        write(f(&format!("sem-nome{old}")), with(foreign.clone(), json!({ "name": "   " })).to_string());
        *w.open_files.lock().unwrap() = ["outra", "quebrada", "antiga", "sem-nome", "sumiu"].iter().map(|n| f(&format!("{n}{old}"))).collect();
        let mixed = ok(&mut w.i, "partitura.import", json!([]));
        assert_eq!(mixed["imported"].as_array().unwrap().iter().map(|s| json!([s["id"], s["name"], s["workspaceId"]])).collect::<Vec<_>>(), [json!(["6F88BB23-EE7D-4F95-AFA9-AD2FBA30DC2F", "De outra máquina", null])]);
        assert_eq!(mixed["refused"], json!([{ "name": format!("quebrada{old}"), "reason": "unreadable" }, { "name": format!("antiga{old}"), "reason": "unsupported-partitura" }, { "name": format!("sem-nome{old}"), "reason": "invalid-name" }, { "name": format!("sumiu{old}"), "reason": "unreadable" }]));
        let mut expected = vec![format!("6F88BB23-EE7D-4F95-AFA9-AD2FBA30DC2F{EXTENSION}"), format!("{id}{EXTENSION}")];
        expected.sort();
        assert_eq!(names(w.tmp.join("data/partituras")), expected, "only the two real scores are files");
        let v = w.v.clone();
        assert_eq!(ok(&mut w.i, "partitura.apply", json!([v, "6F88BB23-EE7D-4F95-AFA9-AD2FBA30DC2F", { "x": 0, "y": 0 }]))["nodes"].as_array().unwrap().len(), 2);
    }
}
