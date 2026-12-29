//! The local management routes of the CLI answered by the host (core-host/management.cjs): recruit, connect,
//! dismiss, presets, roles, chat, and the note or portal a terminal creates beside itself. The rules are asked
//! from the core; the facts come from the stores, never from the request. Every change is made against the
//! generation of the caller's workspace taken when the request arrived, or refused.
use super::Desktop;
use super::facade::{graph_of, sync, terminal_of};
use super::supervisor::{CoreError, Supervisor};
use crate::num;
use serde_json::{Map, Value, json};
use std::sync::Arc;

const ROPE_POINTS: usize = 21;
// Where a terminal runs, when it is not this machine. Recruiting from such a terminal is refused by the core.
// Own (owner report 2026-11-25, BUGS #295): a Maestro in WSL recruits too (WSL runs on this computer): its recruits get its
// `wslConfig` with its other fields and start in the same distro.
const REMOTE: [&str; 4] = ["sshConfig", "dockerConfig", "sandboxConfig", "remoteConnection"];
/// Own (owner report 2026-11-25, BUGS #298: recruiting still refused "local terminals only" from every terminal of a
/// workspace brought from Maestri): a remote place is a real setting (an object with something in it), not a null, a
/// false or an empty object a card brought along; a workspace "wsl" or with no place is this computer. Answers the
/// setting that makes it remote, named in the refusal.
fn remote_of(terminal: &Value, workspace: &Value) -> Option<String> {
    let set = |v: &Value| v.as_object().is_some_and(|o| o.values().any(|x| !x.is_null() && *x != json!(false) && *x != json!("")));
    REMOTE.iter().find(|k| set(&terminal[**k])).map(|k| format!("this terminal's {k}"))
        .or_else(|| workspace["locationType"].as_str().filter(|l| !matches!(*l, "local" | "wsl" | "")).map(|l| format!("the workspace's locationType {l}")))
}
// What a recruit does not take over from the Maestro's card: its own conversation and role.
const NOT_COPIED: [&str; 6] = ["resumeCommand", "runningResumeCommand", "resumeUnresolved", "assignedRoleId", "exitCode", "lastActiveAt"];
const STALE: &str = "The workspace changed while this command was running. Nothing was changed; run the command again.";

fn reply(status: u16, body: &str) -> Value { json!({ "status": status, "body": body }) }
/// `Reply`: a refusal with a status for the caller. `Failed`: anything else (a 500).
enum Fail { Reply(Value), Failed(String) }
type R<T> = Result<T, Fail>;
fn refuse<T>(status: u16, body: &str) -> R<T> { Err(Fail::Reply(reply(status, body))) }

fn frame_of(node: &Value) -> Value { json!({ "x": node["frame"][0][0], "y": node["frame"][0][1], "width": node["frame"][1][0], "height": node["frame"][1][1] }) }
fn same_name(a: &str, b: &str) -> bool { crate::jtrim(a).to_lowercase() == crate::jtrim(b).to_lowercase() }
/// The size a terminal of `role` was last given.
fn role_size(prefs: &Value, role: &Value) -> Option<Value> {
    let size = arr(prefs, "rolePresets").iter().find(|r| role.is_string() && r["id"] == *role).map(|r| &r["size"])?;
    (size[0].is_number() && size[1].is_number()).then(|| json!({ "width": size[0], "height": size[1] }))
}
/// Own (BUGS #653): the size of a new terminal of `role` when that role shows a panel (a mod): the one chosen for the
/// panels, else the last this role had; None: no panel, or no such size.
pub fn mod_size(prefs: &Value, role: &Value) -> Option<Value> {
    let size = &prefs["defaultModSize"];
    let shows = arr(prefs, "rolePresets").iter().any(|r| role.is_string() && r["id"] == *role && arr(r, "mods").iter().any(|m| m["name"] == r["mod"]));
    if !shows { return None; }
    if size["width"].is_number() && size["height"].is_number() { Some(json!({ "width": size["width"], "height": size["height"] })) } else { role_size(prefs, role) }
}
/// Own (owner request 2026-12-18, BUGS #623): the size of a recruit: the last one a terminal of its role was given
/// (`size` of the role), else the Maestro's. Own (owner request 2026-12-23, BUGS #653): the size chosen for the panels
/// (`defaultModSize`) comes first for a role that shows one. Own (owner request 2026-12-28, BUGS #664): `recruitSize`
/// "default" gives every other recruit the size of a new terminal.
fn recruit_size(prefs: &Value, role: &Value, manager: &Value) -> Value {
    if let Some(size) = mod_size(prefs, role) { return size; }
    let new = &prefs["defaultTerminalSize"];
    if prefs["recruitSize"] == "default" && new["width"].is_number() && new["height"].is_number() { return json!({ "width": new["width"], "height": new["height"] }); }
    role_size(prefs, role).unwrap_or_else(|| json!({ "width": manager["frame"][1][0], "height": manager["frame"][1][1] }))
}
/// The kind of terminal a command line starts: an agent its program names, else a shell (identity.rs).
pub(crate) fn agent_of(command: &str) -> Value {
    crate::identity::handle("agent.identity", &json!({ "command": command })).and_then(|r| r.pointer("/result/identity/legacyAgentType").cloned()).filter(Value::is_string).unwrap_or(json!("genericShell"))
}
fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] { v[k].as_array().map(Vec::as_slice).unwrap_or(&[]) }
/// The 21 sampled points of a connection: a straight line between the two cards' centres (ipc.cjs `rope`).
pub fn rope(from: &Value, to: &Value) -> Value {
    let centre = |n: &Value| { let f = |i: usize, j: usize| n["frame"][i][j].as_f64().unwrap_or(0.0); [f(0, 0) + f(1, 0) / 2.0, f(0, 1) + f(1, 1) / 2.0] };
    let (a, b) = (centre(from), centre(to));
    Value::Array((0..ROPE_POINTS).map(|i| { let t = i as f64 / (ROPE_POINTS - 1) as f64; json!([num(a[0] + (b[0] - a[0]) * t), num(a[1] + (b[1] - a[1]) * t)]) }).collect())
}
/// `new URL(text)` for http and https: the normalized href, or None.
fn http_url(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once("://")?;
    let scheme = scheme.to_lowercase();
    if scheme != "http" && scheme != "https" || text.contains(char::is_whitespace) { return None; }
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    if host.is_empty() || host.contains('\\') { return None; }
    Some(format!("{scheme}://{}{}", host.to_lowercase(), if path.starts_with('/') { path.to_string() } else { format!("/{path}") }))
}

struct At { workspace: Value, generation: Value, terminal: Value }

pub struct Management { sup: Supervisor, d: Arc<dyn Desktop>, home: String, now: Box<dyn Fn() -> String + Send + Sync>, new_id: Box<dyn Fn() -> String + Send + Sync> }

impl Management {
    /// `home` is the profile home a recruit's `~` stands for.
    pub fn new(sup: Supervisor, d: Arc<dyn Desktop>, home: &str) -> Management {
        Self::with(sup, d, home, Box::new(|| crate::iso(crate::now_ms()).unwrap_or_default()), Box::new(crate::random_uuid))
    }
    fn with(sup: Supervisor, d: Arc<dyn Desktop>, home: &str, now: Box<dyn Fn() -> String + Send + Sync>, new_id: Box<dyn Fn() -> String + Send + Sync>) -> Management {
        Management { sup, d, home: home.into(), now, new_id }
    }

    // A rule of the core, asked before anything is changed. A refusal with a status and a text is passed on as it is;
    // any other refusal is the caller's mistake; no answer changes nothing.
    fn ask(&self, ty: &str, payload: Value) -> R<Value> {
        self.sup.request(ty, payload).map_err(|e: CoreError| {
            if e.result["status"].is_u64() && e.result["body"].is_string() { return Fail::Reply(reply(e.result["status"].as_u64().unwrap() as u16, e.result["body"].as_str().unwrap())); }
            if e.code == "refused" { return Fail::Reply(reply(400, e.result["error"].as_str().unwrap_or("The core refused this request."))); }
            Fail::Reply(reply(503, &format!("The core did not answer ({}). Nothing was changed.", e.code)))
        })
    }
    // The caller's terminal, its workspace and that workspace's generation, as they are now.
    fn site(&self, caller: &str) -> Option<At> {
        let id = caller.to_lowercase();
        self.d.workspaces().into_iter().filter(|w| w["readOnly"] != true).find_map(|w| {
            let terminal = arr(&w["workspace"], "nodes").iter().filter_map(terminal_of).find(|t| t["id"].as_str().is_some_and(|i| i.to_lowercase() == id)).cloned()?;
            Some(At { generation: w["generation"].clone(), workspace: w["workspace"].clone(), terminal })
        })
    }
    // One change of the caller's workspace, against the generation taken when the request arrived.
    fn change(&self, at: &At, mut apply: impl FnMut(&mut Value)) -> R<()> {
        match self.d.mutate(at.workspace["id"].as_str().unwrap_or(""), &at.generation, &mut apply) {
            Err(e) if e == "stale" => return refuse(409, STALE),
            Err(e) => return Err(Fail::Failed(e)),
            Ok(()) => {}
        }
        sync(&self.sup, &*self.d);
        self.d.changed(at.workspace["id"].as_str().unwrap_or(""));
        Ok(())
    }
    fn node_of<'a>(w: &'a Value, terminal_id: &Value) -> Option<&'a Value> { arr(w, "nodes").iter().find(|n| terminal_of(n).is_some_and(|t| &t["id"] == terminal_id)) }
    fn z(w: &Value) -> i64 { arr(w, "nodes").iter().map(|n| n["zIndex"].as_i64().unwrap_or(0)).fold(0, i64::max) + 1 }

    /// Own (owner request 2026-12-28, BUGS #669): whom the caller may dismiss or give a role: in automatic mode every
    /// terminal connected to it, in manual mode the ones it recruited.
    fn commands(at: &At, target: &Value) -> bool {
        at.terminal["isManager"] == true || Self::node_of(&at.workspace, target).and_then(terminal_of).is_some_and(|t| t["recruitedBy"] == at.terminal["id"])
    }
    /// The person is asked for a terminal in manual mode; the workspace moved on meanwhile, so the caller is read again.
    fn allowed(&self, at: &At, what: Value) -> R<At> {
        self.d.allow_recruit(at.workspace["id"].as_str().unwrap_or(""), &at.terminal, &what).or_else(|why| refuse(403, &why))?;
        self.site(at.terminal["id"].as_str().unwrap_or("")).map_or_else(|| refuse(409, STALE), Ok)
    }

    fn recruit(&self, at: &At, input: &Value, asked: bool) -> R<Value> {
        if input.get("band").is_some() { return refuse(409, "Bands are not supported in this version."); }
        if input.get("replace").is_some() { return self.replace(at, input, asked); }
        for key in ["icon", "color"] {
            if input.get(key).is_some_and(|v| !v.as_str().is_some_and(|s| !crate::jtrim(s).is_empty() && crate::utf16_len(s) <= 64)) { return refuse(400, &format!("Invalid {key}.")); }
        }
        let (m, prefs) = (&at.terminal, self.d.preferences());
        let presets = if prefs["agentPresets"].is_array() { prefs["agentPresets"].clone() } else { json!([]) };
        let mut wanted = Map::new();
        for (k, from) in [("name", "name"), ("presetName", "preset"), ("commandOverride", "command"), ("roleName", "role"), ("dir", "dir"), ("floor", "floor"), ("workspace", "workspace")] {
            if let Some(v) = input.get(from) { wanted.insert(k.into(), v.clone()); }
        }
        let or = |v: &Value, d: Value| if v.is_null() { d } else { v.clone() };
        let w = &at.workspace;
        if let Some(why) = remote_of(m, &at.workspace) {
            return refuse(409, &format!("Recruitment currently supports local terminals only ({why})."));
        }
        let plan = self.ask("resolveRecruit", json!({
            "manager": { "name": m["name"], "isManager": m["isManager"] == true, "command": or(&m["command"], json!("")), "icon": m["icon"], "accountId": m["accountId"], "workingDirectory": m["workingDirectory"] },
            "input": wanted, "workspaceId": w["id"], "workspaceName": w["name"], "workspaceWorkingDirectory": w["workingDirectory"],
            "managerIsRemote": false, "managerEnvironmentKind": "local", "managerFloorId": null, "floors": [],
            "presets": presets, "roles": or(&prefs["rolePresets"], json!([])), "existingTerminalNames": arr(w, "nodes").iter().filter_map(terminal_of).map(|t| t["name"].clone()).collect::<Vec<_>>(), "home": self.home }))?;
        if !plan["roleId"].is_null() && !self.d.has_roles() { return refuse(409, "Assigning a role is not available in this version. Recruit without --role."); }
        if !asked && m["isManager"] != true {
            let at = self.allowed(at, json!({ "name": plan["name"], "command": plan["command"], "preset": input["preset"], "role": input["role"], "dir": plan["workingDirectory"] }))?;
            return self.recruit(&at, input, true);
        }
        let manager_node = Self::node_of(w, &m["id"]).cloned().unwrap_or(Value::Null);
        let placed = self.ask("recruitFrame", json!({ "managerFrame": frame_of(&manager_node), "recruitSize": recruit_size(&prefs, &plan["roleId"], &manager_node),
            "occupiedFrames": arr(w, "nodes").iter().filter(|n| **n != manager_node).map(frame_of).collect::<Vec<_>>(), "isCrossFloor": false, "isCrossWorkspace": false,
            // Own (BUGS #394): the shape recruits follow, and the Maestro's recruits so far (its connected terminals).
            "placement": or(&prefs["terminalPlacement"], json!("freeSpace")),
            "siblingFrames": arr(w, "connections").iter().filter(|l| l["terminalIdA"] == m["id"] || l["terminalIdB"] == m["id"])
                .filter_map(|l| [&l["terminalIdA"], &l["terminalIdB"]].into_iter().find(|t| **t != m["id"]).cloned())
                .filter_map(|t| Self::node_of(w, &t).map(frame_of)).collect::<Vec<_>>() }))?;
        // The preset the core chose: it accepted exactly one of that name.
        let (id, created) = ((self.new_id)(), (self.now)());
        let preset = input["preset"].as_str().and_then(|name| presets.as_array().unwrap().iter().find(|p| p["name"].as_str().is_some_and(|n| same_name(n, name))).cloned());
        let mut fields = m.as_object().cloned().unwrap_or_default();
        // The kind of agent comes with the preset, or with the Maestro's own command when that is what the recruit runs.
        // Own (benchmark 2026-11-20): a bare --command is the agent its program names (`claude ...` is Claude Code), so
        // `ask` reaches it as an agent and not as a shell.
        let agent_type = preset.as_ref().map(|p| p["agentType"].clone()).filter(|v| !v.is_null())
            .or_else(|| (input.get("command").is_none() && preset.is_none()).then(|| m["agentType"].clone()).filter(|v| !v.is_null()))
            .unwrap_or_else(|| agent_of(input["command"].as_str().unwrap_or("")));
        for (k, v) in [("id", json!(id)), ("name", plan["name"].clone()), ("command", plan["command"].clone()), ("isManager", json!(plan["isManager"] == true)), ("workingDirectory", plan["workingDirectory"].clone()),
            // Own (owner request 2026-12-28, BUGS #668): who called it, so a list can show it inside that one.
            ("recruitedBy", m["id"].clone()),
            ("agentType", agent_type), ("status", json!("idle")), ("isUnloaded", json!(false)), ("scrollbackFile", json!(format!("{id}.scrollback"))), ("scrollbackLineCount", json!(0))] { fields.insert(k.into(), v); }
        for k in NOT_COPIED { fields.shift_remove(k); }
        let icon = input.get("icon").cloned().unwrap_or_else(|| plan["icon"].clone());
        if icon.is_null() { fields.shift_remove("icon"); } else { fields.insert("icon".into(), icon); }
        if let Some(color) = input.get("color") { fields.insert("color".into(), color.clone()); }
        let mut fields = Value::Object(fields);
        let node = json!({ "id": id, "zIndex": Self::z(w), "isLocked": false, "isRedacted": false, "createdAt": created, "lastModifiedAt": created,
            "frame": [[placed["frame"]["x"], placed["frame"]["y"]], [placed["frame"]["width"], placed["frame"]["height"]]], "content": { "terminal": { "_0": fields } } });
        self.change(at, |draft| {
            draft["nodes"].as_array_mut().unwrap().push(node.clone());
            draft["connections"].as_array_mut().unwrap().push(json!({ "id": (self.new_id)(), "createdAt": created, "terminalIdA": m["id"], "terminalIdB": id, "ropePoints": rope(&manager_node, &node) }));
        })?;
        let name = plan["name"].as_str().unwrap_or("");
        // A recruit with a role gets it before its terminal starts, so the terminal starts in the folder of the role.
        if let Some(role) = plan["roleId"].as_str() {
            let generation = self.d.workspace(w["id"].as_str().unwrap_or("")).map(|x| x["generation"].clone()).unwrap_or(Value::Null);
            match self.d.assign_role(&generation, &id, role) {
                Ok(changed) => { for (k, v) in changed.as_object().into_iter().flatten() { fields[k] = v.clone(); } }
                Err(e) => return Ok(reply(500, &format!("{name} was added to the canvas and connected, but its role was not assigned: {e}"))),
            }
        }
        // The answer is given once the recruit's terminal exists, so "recruited" means it can be reached.
        if let Err(e) = self.d.start_terminal(w["id"].as_str().unwrap_or(""), &fields) { return Ok(reply(500, &format!("{name} was added to the canvas and connected, but its terminal did not start: {e}"))); }
        Ok(reply(200, plan["successBody"].as_str().unwrap_or("")))
    }

    // Own (benchmark 2026-11-20): `recruit --replace "Old"`, as the old product: the same card restarts with another
    // program, in place. Its connections, notes, position and id stay; its conversation does not. Only on a
    // terminal it is directly connected to; in manual mode the person is asked (BUGS #669). The card changes first, against the generation; only
    // then is the old program stopped and the new one started.
    fn replace(&self, at: &At, input: &Value, asked: bool) -> R<Value> {
        let w = &at.workspace;
        for key in ["role", "floor", "workspace"] { if input.get(key).is_some() { return refuse(409, &format!("--{key} cannot be combined with --replace.")); } }
        if input.get("preset").is_none() && input.get("command").is_none() { return refuse(400, "--replace needs --preset or --command."); }
        let resolved = self.ask("resolveAgentName", json!({ "workspaceId": w["id"], "callerId": at.terminal["id"], "graph": graph_of(&*self.d, w), "name": input["replace"] }))?;
        let target = resolved["terminalId"].clone();
        let ends = |l: &Value| [l["terminalIdA"].clone(), l["terminalIdB"].clone()];
        let connected = !target.is_null() && arr(w, "connections").iter().any(|l| ends(l).contains(&at.terminal["id"]) && ends(l).contains(&target) && l["terminalIdA"] != l["terminalIdB"]);
        if target.is_null() { return refuse(404, "Terminal or workspace not found."); }
        if !connected || target == at.terminal["id"] { return refuse(403, "Replace only another terminal directly connected to you."); }
        // A terminal card (an extension's window terminal has no program of ours to swap).
        let Some(old) = Self::node_of(w, &target).and_then(|n| n.pointer("/content/terminal/_0")).filter(|t| t.is_object()).cloned() else { return refuse(409, "Only a terminal card can be replaced.") };
        let presets = self.d.preferences()["agentPresets"].as_array().cloned().unwrap_or_default();
        let preset = match input["preset"].as_str() {
            None => None,
            Some(name) => match presets.iter().filter(|p| p["name"].as_str().is_some_and(|n| same_name(n, name))).collect::<Vec<_>>()[..] {
                [p] => Some(p.clone()),
                _ => return refuse(404, "Preset not found."),
            },
        };
        let command = input["command"].as_str().or_else(|| preset.as_ref().and_then(|p| p["command"].as_str())).unwrap_or("").to_string();
        let old_name = old["name"].as_str().unwrap_or("").to_string();
        let name = input["name"].as_str().map(|n| crate::jtrim(n).to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| old_name.clone());
        let taken = arr(w, "nodes").iter().filter_map(terminal_of).any(|t| t["id"] != target && t["name"].as_str().is_some_and(|n| same_name(n, &name)));
        if taken { return refuse(409, &format!("There is already a terminal named {}.", json!(name))); }
        let mut fields = old.clone();
        for k in NOT_COPIED { fields.as_object_mut().unwrap().shift_remove(k); }
        fields["name"] = json!(name);
        fields["command"] = json!(command);
        fields["agentType"] = preset.as_ref().map(|p| p["agentType"].clone()).filter(Value::is_string).unwrap_or_else(|| agent_of(&command));
        fields["status"] = json!("idle");
        // The mode (automatic or manual) changes only with a preset that says so.
        if let Some(p) = &preset { fields["isManager"] = json!(p["maestroMode"] == true); }
        if let Some(icon) = input.get("icon").or_else(|| preset.as_ref().map(|p| &p["icon"]).filter(|i| i.is_string())) { fields["icon"] = icon.clone(); }
        if let Some(color) = input.get("color") { fields["color"] = color.clone(); }
        if let Some(dir) = input["dir"].as_str() {
            let base = old["workingDirectory"].as_str().filter(|d| !d.is_empty()).or(w["workingDirectory"].as_str()).unwrap_or(&self.home).to_string();
            let dir = if dir == "~" { self.home.clone() } else if dir.starts_with("~\\") || dir.starts_with("~/") { format!("{}\\{}", self.home, &dir[2..]) } else { dir.to_string() };
            fields["workingDirectory"] = json!(crate::dir_resolve(&base, &dir));
        }
        if !asked && at.terminal["isManager"] != true {
            let at = self.allowed(at, json!({ "name": name, "command": command, "preset": input["preset"], "dir": fields["workingDirectory"], "replace": old_name }))?;
            return self.replace(&at, input, true);
        }
        let id = target.as_str().unwrap_or("").to_string();
        self.change(at, |draft| {
            for node in draft["nodes"].as_array_mut().unwrap() {
                if node.pointer("/content/terminal/_0/id") == Some(&target) { node["content"]["terminal"]["_0"] = fields.clone(); node["lastModifiedAt"] = json!((self.now)()); }
            }
        })?;
        if self.d.is_running(&id) && let Err(e) = self.d.stop_terminal(&id) { return Ok(reply(500, &format!("{name} was changed, but its old program could not be stopped: {e}"))); }
        if let Err(e) = self.d.start_terminal(w["id"].as_str().unwrap_or(""), &fields) { return Ok(reply(500, &format!("{name} was changed, but its terminal did not start: {e}"))); }
        Ok(reply(200, &format!("Replaced {old_name}: {name} restarted in place, connections kept.")))
    }

    fn connect(&self, at: &At, input: &Value) -> R<Value> {
        let w = &at.workspace;
        let graph = graph_of(&*self.d, w);
        let verdict = self.ask("connectVerdict", json!({ "workspaceId": w["id"], "callerId": at.terminal["id"], "from": { "name": input["from"] }, "to": { "name": input["to"] },
            "sites": [{ "graph": graph, "places": arr(&graph, "terminals").iter().map(|t| json!({ "terminalId": t["id"], "floorId": null })).collect::<Vec<_>>(),
                "nodeNames": arr(&graph, "notes").iter().map(|n| json!({ "id": n["id"] })).collect::<Vec<_>>() }] }))?;
        if verdict["alreadyConnected"] == true { return Ok(reply(200, verdict["successBody"].as_str().unwrap_or(""))); }
        let (from, to, created) = (&verdict["from"], &verdict["to"], (self.now)());
        let node = |id: &Value| arr(w, "nodes").iter().find(|n| terminal_of(n).map_or(&n["id"], |t| &t["id"]) == id).cloned().unwrap_or(Value::Null);
        self.change(at, |draft| {
            if from["kind"] == "terminal" && to["kind"] == "terminal" {
                draft["connections"].as_array_mut().unwrap().push(json!({ "id": (self.new_id)(), "createdAt": created, "terminalIdA": from["id"], "terminalIdB": to["id"], "ropePoints": rope(&node(&from["id"]), &node(&to["id"])) }));
            } else {
                let (t, n) = if from["kind"] == "terminal" { (from, to) } else { (to, from) };
                draft["noteConnections"].as_array_mut().unwrap().push(json!({ "id": (self.new_id)(), "createdAt": created, "noteNodeId": n["id"], "terminalId": t["id"], "ropePoints": rope(&node(&t["id"]), &node(&n["id"])) }));
            }
        })?;
        Ok(reply(200, verdict["successBody"].as_str().unwrap_or("")))
    }

    fn dismiss(&self, at: &At, input: &Value) -> R<Value> {
        let w = &at.workspace;
        let resolved = self.ask("resolveAgentName", json!({ "workspaceId": w["id"], "callerId": at.terminal["id"], "graph": graph_of(&*self.d, w), "name": input["name"] }))?;
        let target = resolved["terminalId"].clone();
        let ends = |l: &Value| [l["terminalIdA"].clone(), l["terminalIdB"].clone()];
        let connected = !target.is_null() && arr(w, "connections").iter().any(|l| ends(l).contains(&at.terminal["id"]) && ends(l).contains(&target) && l["terminalIdA"] != l["terminalIdB"]);
        let verdict = self.ask("dismissVerdict", json!({ "workspaceFound": true, "callerFound": true, "targetFound": !target.is_null(), "callerCommands": Self::commands(at, &target),
            "directlyConnected": connected, "selfTarget": target == at.terminal["id"], "bandName": null, "bandWorkspaceName": null, "resolvedName": resolved["displayName"], "targetName": input["name"] }))?;
        // The card goes first, checked against the generation. Only then is its terminal stopped.
        self.change(at, |draft| {
            draft["nodes"].as_array_mut().unwrap().retain(|n| terminal_of(n).is_none_or(|t| t["id"] != target));
            draft["connections"].as_array_mut().unwrap().retain(|l| !ends(l).contains(&target));
            draft["noteConnections"].as_array_mut().unwrap().retain(|l| l["terminalId"] != target);
            if let Some(p) = draft["portalConnections"].as_array_mut() { p.retain(|l| l["terminalId"] != target); }
        })?;
        let id = target.as_str().unwrap_or("");
        let stopped = self.d.is_running(id).then(|| self.d.stop_terminal(id).unwrap_or_else(|e| json!({ "error": e })));
        if let Some(s) = &stopped { self.d.log(&format!("dismissed terminal stopped: {s}")); }
        let residue = stopped.is_some_and(|s| crate::truthy(s.get("error")) || crate::truthy(s.get("unconfirmed")) || s["left"].as_array().is_some_and(|l| !l.is_empty()));
        let body = verdict["successBody"].as_str().unwrap_or("");
        Ok(reply(200, &if residue { format!("{body} Its terminal was closed, but not every process in it could be confirmed as ended.") } else { body.to_string() }))
    }

    // A note or portal made by a terminal, placed beside it as its preference asks ('stack' or 'freeSpace') by the
    // core's placement rule. A note is connected to its terminal; a portal keeps the terminal in `agentTerminalId`.
    fn create_item(&self, at: &At, note: bool, input: &Value) -> R<Value> {
        let (prefs, w) = (self.d.preferences(), &at.workspace);
        let name = input.get("name").map(|n| crate::jtrim(n.as_str().unwrap_or("")).to_string());
        if let Some(n) = &name {
            let ok = (1..=120).contains(&crate::utf16_len(n)) && !n.chars().any(|c| "\\/:*?\"<>|".contains(c) || (c as u32) < 0x20 || c == '\x7f') && !n.ends_with(['.', ' ']);
            if !ok { return refuse(400, "Invalid name."); }
        }
        if note && !input["content"].as_str().is_some_and(|c| crate::utf16_len(c) <= 1_000_000) { return refuse(400, "A note needs its text."); }
        let url = if note { None } else { Some(http_url(input["url"].as_str().unwrap_or("undefined")).map_or_else(|| refuse(400, "A portal needs an http or https address."), Ok)?) };
        let (id, created) = ((self.new_id)(), (self.now)());
        let file_name = format!("{}.md", name.as_deref().unwrap_or(&id));
        let taken = arr(w, "nodes").iter().any(|n| if note { n.pointer("/content/stickyNote/_0/fileName").and_then(Value::as_str).is_some_and(|f| f.to_lowercase() == file_name.to_lowercase()) }
            else { name.is_some() && n.pointer("/content/portal/_0/name").and_then(Value::as_str) == name.as_deref() });
        if taken { return refuse(409, &format!("There is already a {} named {}.", if note { "note" } else { "portal" }, json!(name.as_deref().unwrap_or(&id)))); }
        let size = { let s = &prefs[if note { "defaultNoteSize" } else { "defaultPortalSize" }]; if s.is_null() { json!({ "width": 260, "height": 220 }) } else { s.clone() } };
        let placement = if prefs[if note { "agentNotePlacement" } else { "agentPortalPlacement" }] == "freeSpace" { "freeSpace" } else { "stack" };
        let terminal_node = Self::node_of(w, &at.terminal["id"]).cloned().unwrap_or(Value::Null);
        let anchor = frame_of(&terminal_node);
        // What this terminal already made of this kind, oldest first: the stack continues from the last one.
        let mine: Vec<Value> = if note {
            arr(w, "noteConnections").iter().filter(|l| l["terminalId"] == at.terminal["id"]).filter_map(|l| arr(w, "nodes").iter().find(|n| n["id"] == l["noteNodeId"])).map(frame_of).collect()
        } else { arr(w, "nodes").iter().filter(|n| n.pointer("/content/portal/_0/agentTerminalId") == Some(&at.terminal["id"])).map(frame_of).collect() };
        let width = size["width"].as_f64().unwrap_or(0.0);
        let placed = self.ask("placeNode", json!({ "workspaceId": w["id"], "placement": placement, "direction": "left", "occupiedFrames": arr(w, "nodes").iter().map(frame_of).collect::<Vec<_>>(),
            "connectedSiblingFrames": mine, "terminalFrame": anchor, "fallbackFrame": anchor, "size": { "width": size["width"], "height": size["height"] }, "offset": { "x": num(-(width + 40.0)), "y": 0 } }))?;
        let fields = if note {
            let mut f = json!({ "fileName": file_name, "color": if prefs["defaultStickyNoteColor"].is_null() { json!("yellow") } else { prefs["defaultStickyNoteColor"].clone() },
                "fontSize": if prefs["defaultNoteFontSize"].is_null() { json!(14) } else { prefs["defaultNoteFontSize"].clone() } });
            if crate::truthy(prefs.get("defaultNoteFontFamily")) { f["fontName"] = prefs["defaultNoteFontFamily"].clone(); }
            for (k, v) in [("isPreviewing", json!(prefs["defaultNoteIsPreviewing"] != false)), ("hasCustomName", json!(name.is_some())), ("isContentLocked", json!(false)), ("storageMode", json!({ "managed": {} }))] { f[k] = v; }
            f
        } else {
            // Own (owner report 2026-12-08, BUGS #534: "o portal n fica padrão, eu quero que o meu matheus seja Firefox"): a
            // portal an agent opens keeps its login and shows its browser as the profile's new portals do.
            let scope = prefs["portalDefaultScope"].as_str().filter(|s| ["isolated", "workspace", "global"].contains(s)).unwrap_or("global");
            let mut f = json!({ "id": id, "name": name.clone().unwrap_or_default(), "url": url, "agentTerminalId": at.terminal["id"], "storageScope": scope });
            if let Some(agent) = prefs["portalDefaultUserAgent"].as_str().filter(|a| !a.is_empty()) { f["customUserAgent"] = agent.into(); }
            // Own (BUGS #537): and its engine (Servo), as the last portal the person made.
            if prefs["portalDefaultEngine"] == "servo" { f["engine"] = "servo".into(); }
            f
        };
        let kind = if note { "stickyNote" } else { "portal" };
        let node = json!({ "id": id, "zIndex": Self::z(w), "isLocked": false, "isRedacted": false, "createdAt": created, "lastModifiedAt": created,
            "frame": [[placed["frame"]["x"], placed["frame"]["y"]], [placed["frame"]["width"], placed["frame"]["height"]]], "content": { kind: { "_0": fields } } });
        // The text is on disk before the card exists, so the card never opens on an empty note.
        // ponytail: if the change below is then refused, the file stays without a card; a later note of that name writes over it.
        if note { self.d.write_note(w["id"].as_str().unwrap_or(""), &file_name, input["content"].as_str().unwrap()).map_err(Fail::Failed)?; }
        self.change(at, |draft| {
            draft["nodes"].as_array_mut().unwrap().push(node.clone());
            if note { draft["noteConnections"].as_array_mut().unwrap().push(json!({ "id": (self.new_id)(), "createdAt": created, "noteNodeId": id, "terminalId": at.terminal["id"], "ropePoints": rope(&terminal_node, &node) })); }
            // Own (BUGS #171): the portal an agent opens is connected to its terminal, so the agent drives it at once.
            else {
                let links = draft.as_object_mut().unwrap().entry("portalConnections").or_insert_with(|| json!([]));
                links.as_array_mut().unwrap().push(json!({ "id": (self.new_id)(), "createdAt": created, "portalNodeId": id, "terminalId": at.terminal["id"], "ropePoints": rope(&terminal_node, &node) }));
            }
        })?;
        Ok(reply(200, &if note { format!("Created note {}.", json!(name.as_deref().unwrap_or(&id))) } else { format!("Created portal {}.", json!(name.unwrap_or_else(|| url.unwrap()))) }))
    }

    // The roles are the stored `rolePresets`; a role of another workspace is not shown.
    fn roles(&self, at: &At) -> Vec<Value> {
        arr(&self.d.preferences(), "rolePresets").iter().filter(|r| r["workspaceId"].is_null() || r["workspaceId"] == at.workspace["id"]).cloned().collect()
    }
    fn create_role(&self, at: &At, input: &Value) -> R<Value> {
        let name = crate::jtrim(input["name"].as_str().unwrap_or("")).to_string();
        let prompt = input["prompt"].as_str().unwrap_or("");
        if name.is_empty() || crate::utf16_len(&name) > 200 || name.chars().any(|c| (c as u32) < 0x20 || c == '\x7f') { return refuse(400, "Invalid role name."); }
        if crate::jtrim(prompt).is_empty() { return refuse(400, "A role needs a prompt."); }
        if !(input.get("scope").is_none() || input["scope"] == "global" || input["scope"] == "workspace") { return refuse(400, "Role scope must be \"global\" or \"workspace\"."); }
        if self.roles(at).iter().any(|r| same_name(r["name"].as_str().unwrap_or(""), &name)) { return refuse(409, "A role with this name already exists."); }
        let role = json!({ "id": (self.new_id)(), "name": name, "prompt": prompt, "color": "#007AFF", "icon": "person.text.rectangle", "workspaceId": if input["scope"] == "workspace" { at.workspace["id"].clone() } else { Value::Null } });
        let mut all = arr(&self.d.preferences(), "rolePresets").to_vec();
        all.push(role);
        self.d.set_preferences(json!({ "rolePresets": all }));
        Ok(reply(200, &format!("Created role {}.", json!(name))))
    }
    // A terminal gives a role to one it is directly connected to, as it dismisses one.
    fn assign_role(&self, at: &At, input: &Value) -> R<Value> {
        if !self.d.has_roles() { return refuse(409, "Assigning a role is not available in this version."); }
        let found: Vec<Value> = self.roles(at).into_iter().filter(|r| input["role"].as_str().is_some_and(|n| same_name(r["name"].as_str().unwrap_or(""), n))).collect();
        if found.len() != 1 { return refuse(404, "Role not found or ambiguous"); }
        let w = &at.workspace;
        let resolved = self.ask("resolveAgentName", json!({ "workspaceId": w["id"], "callerId": at.terminal["id"], "graph": graph_of(&*self.d, w), "name": input["recruit"].as_str().unwrap_or("") }))?;
        let target = &resolved["terminalId"];
        let ends = |l: &Value| [l["terminalIdA"].clone(), l["terminalIdB"].clone()];
        if target.is_null() || *target == at.terminal["id"] || !arr(w, "connections").iter().any(|l| ends(l).contains(&at.terminal["id"]) && ends(l).contains(target)) { return refuse(404, "No terminal of that name is connected to you."); }
        if !Self::commands(at, target) { return refuse(403, "In manual mode you may give a role only to a terminal you recruited."); }
        match self.d.assign_role(&at.generation, target.as_str().unwrap_or(""), found[0]["id"].as_str().unwrap_or("")) {
            Err(e) if e == "stale" => return refuse(409, STALE),
            Err(e) => return refuse(500, &format!("The role was not assigned: {e}")),
            Ok(_) => {}
        }
        let shown = if resolved["displayName"].is_null() { input["recruit"].clone() } else { resolved["displayName"].clone() };
        Ok(reply(200, &format!("Assigned role {} to {}.", found[0]["name"], shown)))
    }
    fn show_role(&self, at: &At, name: Option<&str>) -> Value {
        let found: Vec<Value> = self.roles(at).into_iter().filter(|r| name.is_some_and(|n| same_name(r["name"].as_str().unwrap_or(""), n))).collect();
        if found.len() == 1 { reply(200, &serde_json::to_string_pretty(&found[0]).unwrap()) } else { reply(404, "Role not found or ambiguous") }
    }
    // A chat route answers the caller in words; what the chat refuses is the caller's mistake.
    fn chat(&self, answer: Option<Result<String, String>>) -> R<Value> {
        match answer { None => refuse(404, "This Orkestri has no chat."), Some(Ok(text)) => Ok(reply(200, &text)), Some(Err(e)) => refuse(400, &e) }
    }

    /// `{status, body}` of one local management route, or None for a route that is not one of them.
    pub fn route(&self, method: &str, pathname: &str, query: &[(String, String)], caller: &str, body_base64: &str) -> Option<Value> {
        const ROUTES: [&str; 13] = ["POST /team/recruit", "POST /connect", "POST /team/dismiss", "GET /preset/list", "POST /preset/edit", "GET /role/list", "GET /role/show", "POST /role/create",
            "POST /role/assign", "POST /note/create", "POST /portal/create", "POST /chat/say", "GET /chat/recall"];
        let key = format!("{method} {pathname}");
        if !ROUTES.contains(&key.as_str()) { return None; }
        let q = |k: &str| query.iter().find(|x| x.0 == k).map(|x| x.1.as_str());
        let r = (|| -> R<Value> {
            // The caller is looked up in the stores. An id the stores do not hold is refused whatever the core said.
            let Some(at) = self.site(caller) else { return refuse(403, "This terminal is not on a canvas of this Orkestri.") };
            let input = if method == "POST" {
                match serde_json::from_slice::<Value>(&crate::b64_decode(body_base64)) { Ok(v) if v.is_object() => v, _ => return refuse(400, "Invalid management request.") }
            } else { json!({}) };
            let presets = || { let p = self.d.preferences(); if p["agentPresets"].is_array() { p["agentPresets"].clone() } else { json!([]) } };
            let (ws, tid) = (at.workspace["id"].as_str().unwrap_or("").to_string(), at.terminal["id"].as_str().unwrap_or("").to_string());
            match key.as_str() {
                "POST /team/recruit" => self.recruit(&at, &input, false),
                "POST /connect" => self.connect(&at, &input),
                "POST /team/dismiss" => self.dismiss(&at, &input),
                "GET /preset/list" => Ok(reply(200, self.ask("accounts", json!({ "operation": "presetList", "presets": presets() }))?["body"].as_str().unwrap_or(""))),
                "POST /preset/edit" => { let a = self.ask("accounts", json!({ "operation": "presetEdit", "action": input["action"], "args": input["args"], "presets": presets() }))?; Ok(json!({ "status": a["status"], "body": a["body"] })) }
                "GET /role/list" => Ok(reply(200, &format!("Available roles:\n{}", self.roles(&at).iter().map(|r| format!("  - {}", r["name"])).collect::<Vec<_>>().join("\n")))),
                "GET /role/show" => Ok(self.show_role(&at, q("name"))),
                "POST /role/create" => self.create_role(&at, &input),
                "POST /role/assign" => self.assign_role(&at, &input),
                "POST /note/create" => self.create_item(&at, true, &input),
                "POST /portal/create" => self.create_item(&at, false, &input),
                "POST /chat/say" => self.chat(self.d.chat_say(&ws, &tid, input["text"].as_str().unwrap_or(""), input["progress"] == "1", input["thread"].as_str()).map(|r| r.map(|thread| format!("Sent to chat ({thread})."))) ),
                _ => self.chat(self.d.chat_recall(&ws, &tid, q("thread").unwrap_or(""), q("turns").and_then(|t| t.parse().ok()).unwrap_or(f64::NAN)).map(|r| r.map(|turns| if turns.is_empty() { "No messages in this topic yet.".into() } else {
                    turns.iter().map(|m| format!("[{}] {}: {}", m["at"].as_str().unwrap_or(""), if m["role"] == "user" { "user" } else { "you" }, m["text"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n") }))),
            }
        })();
        Some(match r {
            Ok(v) => v,
            Err(Fail::Reply(v)) => v,
            Err(Fail::Failed(e)) => { self.d.log(&format!("management {method} {pathname} failed: {e}")); reply(500, &format!("Management request failed: {e}")) }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::facade::Facade;
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const M: &str = "11111111-1111-4111-8111-111111111111";
    const P: &str = "22222222-2222-4222-8222-222222222222";
    const FAR: &str = "33333333-3333-4333-8333-333333333333";
    const NOTE: &str = "44444444-4444-4444-8444-444444444444";
    fn shell_preset() -> Value { json!({ "id": "preset-shell", "name": "Shell", "command": "", "icon": "terminal", "agentType": "genericShell", "isActive": true, "maestroMode": false, "startInChatMode": false, "codexDaemonMigration": "untouched" }) }
    fn agent_preset() -> Value { json!({ "id": "preset-agent", "name": "Reviewer", "command": "codex --no-daemon", "icon": "sparkles", "agentType": "codex", "isActive": true, "maestroMode": false, "startInChatMode": false, "codexDaemonMigration": "untouched" }) }
    fn card(id: &str, x: i64, content: Value) -> Value { json!({ "id": id, "zIndex": 1, "isLocked": false, "isRedacted": false, "createdAt": "a", "lastModifiedAt": "a", "frame": [[x, 0], [640, 440]], "content": content }) }
    fn terminal(id: &str, name: &str, x: i64, fields: Value) -> Value {
        let mut t = json!({ "id": id, "name": name, "agentType": "genericShell", "command": "", "color": "blue", "isManager": false });
        for (k, v) in fields.as_object().unwrap() { t[k] = v.clone(); }
        card(id, x, json!({ "terminal": { "_0": t } }))
    }

    /// In-memory stores with generations, and a recording stand-in for the terminals.
    #[derive(Default)]
    struct Store { docs: Mutex<Vec<(u64, Value)>>, prefs: Mutex<Value>, notes: Mutex<HashMap<(String, String), String>>, running: Mutex<HashSet<String>>,
        started: Mutex<Vec<(String, Value)>>, stopped: Mutex<Vec<String>>, announced: Mutex<Vec<String>>, start_fails: bool, wanted: Mutex<Vec<Value>>, refuses: std::sync::atomic::AtomicBool }
    impl Desktop for Store {
        fn workspaces(&self) -> Vec<Value> { self.docs.lock().unwrap().iter().map(|(g, w)| json!({ "generation": format!("{}@{g}", w["id"].as_str().unwrap()), "workspace": w })).collect() }
        fn mutate(&self, id: &str, generation: &Value, apply: &mut dyn FnMut(&mut Value)) -> Result<(), String> {
            let mut docs = self.docs.lock().unwrap();
            let (g, w) = docs.iter_mut().find(|d| d.1["id"] == id).ok_or("unknown-workspace")?;
            if generation != &json!(format!("{id}@{g}")) { return Err("stale".into()); }
            let mut draft = w.clone();
            apply(&mut draft);
            *w = draft;
            *g += 1;
            Ok(())
        }
        fn preferences(&self) -> Value { self.prefs.lock().unwrap().clone() }
        fn set_preferences(&self, patch: Value) { let mut p = self.prefs.lock().unwrap(); for (k, v) in patch.as_object().unwrap() { p[k] = v.clone(); } }
        fn read_note(&self, ws: &str, file: &str) -> Option<String> { self.notes.lock().unwrap().get(&(ws.into(), file.into())).cloned() }
        fn write_note(&self, ws: &str, file: &str, text: &str) -> Result<(), String> { self.notes.lock().unwrap().insert((ws.into(), file.into()), text.into()); Ok(()) }
        fn is_running(&self, id: &str) -> bool { self.running.lock().unwrap().contains(id) }
        fn visible_text(&self, _: &str, _: usize) -> String { String::new() }
        fn bracketed_paste(&self, _: &str) -> bool { false }
        // The person takes a while, and the workspace changes meanwhile.
        fn allow_recruit(&self, ws: &str, terminal: &Value, what: &Value) -> Result<(), String> {
            self.wanted.lock().unwrap().push(json!([terminal["name"], what["name"], what["replace"]]));
            let g = self.workspace(ws).unwrap()["generation"].clone();
            self.mutate(ws, &g, &mut |d| d["name"] = json!("Renamed meanwhile")).unwrap();
            if self.refuses.load(Ordering::SeqCst) { Err("The person refused.".into()) } else { Ok(()) }
        }
        fn write(&self, _: &str, _: &str) {}
        fn start_terminal(&self, ws: &str, fields: &Value) -> Result<(), String> {
            if self.start_fails { return Err("Orkestri terminal: invalid-working-directory".into()); }
            self.started.lock().unwrap().push((ws.into(), fields.clone()));
            self.running.lock().unwrap().insert(fields["id"].as_str().unwrap().into());
            Ok(())
        }
        fn stop_terminal(&self, id: &str) -> Result<Value, String> {
            self.stopped.lock().unwrap().push(id.into());
            self.running.lock().unwrap().remove(id);
            Ok(json!({ "terminalId": id, "closed": true, "shellLeft": true, "ended": [], "left": [], "unconfirmed": null }))
        }
        fn changed(&self, ws: &str) { self.announced.lock().unwrap().push(ws.into()); }
    }

    type Late = Box<dyn Fn(&str, &Store) -> Result<(), CoreError> + Send + Sync>;
    struct World { store: Arc<Store>, facade: Arc<Facade>, management: Arc<Management>, dir: String, w: String, other: String, asked: Arc<Mutex<Vec<String>>>, synced: Arc<AtomicUsize> }
    fn world(manager_fields: Value, late: Late, start_fails: bool) -> World {
        let dir = std::env::temp_dir().join("ork-management").to_string_lossy().into_owned();
        let store = Arc::new(Store { start_fails, ..Store::default() });
        *store.prefs.lock().unwrap() = json!({ "agentPresets": [shell_preset(), agent_preset()] });
        let empty = |id: &str, name: &str| json!({ "id": id, "name": name, "icon": "x", "color": "c", "workingDirectory": dir, "locationType": "local", "nodes": [], "connections": [], "noteConnections": [] });
        let (w, other) = (crate::random_uuid(), crate::random_uuid());
        let mut team = empty(&w, "Team");
        let mut fields = json!({ "isManager": true, "workingDirectory": dir, "resumeCommand": "codex resume 12345678-abcd", "assignedRoleId": "some-role" });
        for (k, v) in manager_fields.as_object().unwrap() { fields[k] = v.clone(); }
        team["nodes"] = json!([terminal(M, "Maestro", 0, fields), terminal(P, "Peer", 700, json!({})), terminal(FAR, "Far", 1400, json!({})), card(NOTE, 2100, json!({ "stickyNote": { "_0": { "fileName": "plan.md", "isContentLocked": false } } }))]);
        team["connections"] = json!([{ "id": "c1", "createdAt": "a", "terminalIdA": M, "terminalIdB": P, "ropePoints": [] }]);
        *store.docs.lock().unwrap() = vec![(0, team), (0, empty(&other, "Other"))];
        store.running.lock().unwrap().extend([M.to_string(), P.to_string(), FAR.to_string()]);
        let (asked, synced): (Arc<Mutex<Vec<String>>>, Arc<AtomicUsize>) = Default::default();
        let (a, s, st) = (asked.clone(), synced.clone(), store.clone());
        let core = Mutex::new(crate::router::LocalCore::new(None, None, None));
        // The core's own rule modules, refusing as their frames do (recruitment, team, geometry, preset operations).
        let sup = Supervisor::stand_in(move |ty, p| {
            a.lock().unwrap().push(ty.into());
            late(ty, &st)?;
            if ty == "accounts" { return core.lock().unwrap().accounts(p).map_err(|e| CoreError::new("refused", &e)); }
            let answer = crate::recruitment::handle(ty, p).or_else(|| crate::team::handle(ty, p)).or_else(|| (ty == "placeNode").then(|| crate::geometry::handle_geometry(ty, p)));
            let Some(answer) = answer else { return Err(CoreError::new("timeout", ty)) };
            if answer["ok"] == true { return Ok(answer["result"].clone()); }
            let mut e = CoreError::new("refused", answer["result"]["error"].as_str().unwrap_or(ty));
            e.result = answer["result"].clone();
            Err(e)
        }, move |frame| { if frame["type"] == "registryUpdate" { s.fetch_add(1, Ordering::SeqCst); } });
        let ids = AtomicUsize::new(0);
        let management = Arc::new(Management::with(sup.clone(), store.clone(), "C:\\Users\\tester", Box::new(|| "now".into()), Box::new(move || format!("id-{}", ids.fetch_add(1, Ordering::SeqCst) + 1))));
        let facade = Facade::new(Supervisor::stand_in(|t, _| Err(CoreError::new("timeout", t)), |_| {}), store.clone(), &dir, Some(management.clone()));
        World { store, facade, management, dir, w, other, asked, synced }
    }
    fn plain() -> World { world(json!({}), Box::new(|_, _| Ok(())), false) }
    impl World {
        // A command as a terminal types it: the CLI's own parser and route table, then the route as the core sends
        // it to the host: a query with the id of the calling terminal, answered by the facade.
        fn cli(&self, caller: Option<&str>, args: &[&str]) -> Value {
            let rest: Vec<String> = args[1..].iter().map(|s| s.to_string()).collect();
            let route = crate::management::route(args[0], &Value::Object(crate::management::parse(args[0], &rest).unwrap())).unwrap();
            let body = route.get("body").map_or(String::new(), Value::to_string);
            let mut headers = json!({ "content-type": "application/json" });
            if let Some(c) = caller { headers["x-terminal-id"] = json!(c); }
            let params = json!({ "method": route["method"], "path": route["path"], "headers": headers, "bodyBase64": crate::b64_encode(body.as_bytes()) });
            self.query(params)
        }
        fn query(&self, params: Value) -> Value { self.facade.query("httpRoute", &params).unwrap().unwrap() }
        fn route(&self, method: &str, pathname: &str, body: &str) -> Option<Value> { self.management.route(method, pathname, &[], M, &crate::b64_encode(body.as_bytes())) }
        fn document(&self) -> Value { self.store.workspace(&self.w).unwrap()["workspace"].clone() }
        fn names(&self) -> Vec<String> { arr(&self.document(), "nodes").iter().filter_map(terminal_of).map(|t| t["name"].as_str().unwrap().to_string()).collect() }
        fn started(&self) -> usize { self.store.started.lock().unwrap().len() }
        fn synced(&self) -> usize { self.synced.load(Ordering::SeqCst) }
        fn frames(&self, kind: &str) -> Vec<Value> { arr(&self.document(), "nodes").iter().filter(|n| n["content"][kind].is_object()).map(frame_of).collect() }
    }
    fn r(status: u16, body: &str) -> Value { reply(status, body) }

    #[test]
    fn a_terminal_in_manual_mode_opens_one_only_when_the_person_agrees() {
        let app = plain();
        let nodes = || app.document()["nodes"].clone();
        let before = nodes();
        app.store.refuses.store(true, Ordering::SeqCst);
        assert_eq!(app.cli(Some(P), &["recruit", "Blocked", "--preset", "Shell"]), r(403, "The person refused."));
        assert_eq!(app.cli(Some(P), &["recruit", "--replace", "Maestro", "--command", "x"]), r(403, "The person refused."));
        assert_eq!((nodes(), app.started(), app.store.stopped.lock().unwrap().len(), app.synced()), (before, 0, 0, 0));
        // What could not be done anyway is refused without asking; one in automatic mode never asks.
        assert_eq!(app.cli(Some(P), &["recruit", "Blocked", "--preset", "Missing"])["status"], 404);
        assert_eq!(app.cli(Some(M), &["recruit", "Free", "--preset", "Shell"])["status"], 200);
        assert_eq!(*app.store.wanted.lock().unwrap(), [json!(["Peer", "Blocked", null]), json!(["Peer", "Maestro", "Maestro"])]);
        app.store.refuses.store(false, Ordering::SeqCst);
        assert_eq!(app.cli(Some(P), &["recruit", "Helper", "--command", "claude"]), r(200, "Recruited Helper. Connected to Peer."));
        let helper = arr(&app.document(), "nodes").iter().filter_map(terminal_of).find(|t| t["name"] == "Helper").unwrap().clone();
        assert_eq!((&helper["isManager"], &helper["recruitedBy"], app.started()), (&json!(false), &json!(P), 2));
        // It commands the one it opened, not the others it is connected to.
        assert_eq!(app.cli(Some(P), &["dismiss", "Maestro"])["status"], 403);
        assert_eq!(app.cli(Some(P), &["dismiss", "Helper"]), r(200, "Dismissed Helper."));
        assert_eq!(app.names(), ["Maestro", "Peer", "Far", "Free"]);
    }

    #[test]
    fn presets_are_listed_and_shown_and_editing_is_refused() {
        let app = plain();
        assert_eq!(app.cli(Some(M), &["preset", "list"]), r(200, "Available presets:\n  - \"Shell\"\n  - \"Reviewer\""));
        let shown = app.cli(Some(M), &["preset", "show", "reviewer"]);
        assert_eq!(shown["status"], 200);
        assert_eq!(serde_json::from_str::<Value>(shown["body"].as_str().unwrap()).unwrap(), agent_preset());
        assert_eq!(app.cli(Some(M), &["preset", "show", "Missing"]), r(404, "Preset not found or ambiguous"));
        assert_eq!(app.route("POST", "/preset/edit", &json!({ "action": "rename", "args": ["Shell", "X"] }).to_string()).unwrap(), r(400, "Use preset list/show; edit presets in Settings."));
    }

    #[test]
    fn a_maestro_recruits_two_shells_beside_it_connected_and_started() {
        let app = plain();
        assert_eq!(app.cli(Some(M), &["recruit", "Recruit One", "--preset", "Shell"]), r(200, "Recruited Recruit One. Connected to Maestro."));
        assert_eq!(app.cli(Some(M), &["recruit", "Recruit One", "--preset", "Shell"]), r(200, "Recruited Recruit One (2). Connected to Maestro."), "a taken name gets a suffix");
        assert_eq!(app.names(), ["Maestro", "Peer", "Far", "Recruit One", "Recruit One (2)"]);
        let doc = app.document();
        let nodes = arr(&doc, "nodes");
        let (one, two) = (&nodes[nodes.len() - 2], &nodes[nodes.len() - 1]);
        let fields = &one["content"]["terminal"]["_0"];
        assert_eq!(*fields, json!({ "id": "id-1", "name": "Recruit One", "agentType": "genericShell", "command": "", "color": "blue", "isManager": false, "workingDirectory": app.dir, "recruitedBy": M,
            "status": "idle", "isUnloaded": false, "scrollbackFile": "id-1.scrollback", "scrollbackLineCount": 0, "icon": "terminal" }));
        assert_eq!((one["id"].clone(), one["createdAt"].clone(), one["zIndex"].clone(), one["isLocked"].clone()), (json!("id-1"), json!("now"), json!(2), json!(false)));
        assert_eq!(one["frame"][1], json!([640, 440]));
        let f = |n: &Value, i: usize, j: usize| n["frame"][i][j].as_f64().unwrap();
        let overlaps = |a: &Value, b: &Value| f(a, 0, 0) < f(b, 0, 0) + f(b, 1, 0) && f(b, 0, 0) < f(a, 0, 0) + f(a, 1, 0) && f(a, 0, 1) < f(b, 0, 1) + f(b, 1, 1) && f(b, 0, 1) < f(a, 0, 1) + f(a, 1, 1);
        for node in [one, two] { assert!(nodes.iter().filter(|i| *i != node).all(|i| !overlaps(i, node)), "{} overlaps no card", node["id"]); }
        assert_eq!(arr(&doc, "connections")[1..].iter().map(|l| (l["terminalIdA"].clone(), l["terminalIdB"].clone(), l["ropePoints"].as_array().unwrap().len())).collect::<Vec<_>>(),
            [(json!(M), json!("id-1"), 21), (json!(M), json!("id-3"), 21)]);
        assert_eq!(*app.store.started.lock().unwrap(), [(app.w.clone(), fields.clone()), (app.w.clone(), two["content"]["terminal"]["_0"].clone())]);
        assert_eq!(app.synced(), 2);
        assert_eq!(app.store.workspace(&app.other).unwrap()["workspace"]["nodes"], json!([]), "the other workspace is untouched");
    }

    #[test]
    fn a_recruit_takes_command_and_kind_from_the_preset_or_the_maestro() {
        let app = world(json!({ "command": "claude --model x", "agentType": "claudeCode", "icon": "star" }), Box::new(|_, _| Ok(())), false);
        app.cli(Some(M), &["recruit", "From Preset", "--preset", "Reviewer", "--dir", "sub", "--color", "green"]);
        app.cli(Some(M), &["recruit", "Like Maestro"]);
        app.cli(Some(M), &["recruit", "Own Line", "--command", "npm run dev", "--icon", "bolt"]);
        let doc = app.document();
        let nodes = arr(&doc, "nodes");
        let t = |i: usize| nodes[nodes.len() - 3 + i]["content"]["terminal"]["_0"].clone();
        let (preset, clone, line) = (t(0), t(1), t(2));
        assert_eq!([&preset["command"], &preset["agentType"], &preset["icon"], &preset["isManager"], &preset["workingDirectory"], &preset["color"]],
            [&json!("codex --no-daemon"), &json!("codex"), &json!("sparkles"), &json!(false), &json!(crate::win_resolve(&app.dir, "sub")), &json!("green")]);
        assert_eq!([&clone["command"], &clone["agentType"], &clone["icon"], &clone["isManager"], &clone["color"]], [&json!("claude --model x"), &json!("claudeCode"), &json!("star"), &json!(true), &json!("blue")]);
        assert_eq!([&line["command"], &line["agentType"], &line["icon"]], [&json!("npm run dev"), &json!("genericShell"), &json!("bolt")]);
    }

    // BUGS #623.
    #[test]
    fn a_recruit_takes_the_last_size_of_its_role_or_the_maestros() {
        let roles = json!({ "rolePresets": [{ "id": "r1", "size": [900, 700] }, { "id": "r2" }] });
        let maestro = json!({ "frame": [[0, 0], [640, 440]] });
        assert_eq!(super::recruit_size(&roles, &json!("r1"), &maestro), json!({ "width": 900, "height": 700 }));
        for role in [json!("r2"), json!("gone"), Value::Null] { assert_eq!(super::recruit_size(&roles, &role, &maestro), json!({ "width": 640, "height": 440 })); }
        // BUGS #653: the size chosen for the panels, for a role that shows one only.
        let chosen = json!({ "defaultModSize": { "width": 320, "height": 474 }, "rolePresets": [{ "id": "r1", "size": [900, 700], "mod": "Review", "mods": [{ "name": "Review" }] }, { "id": "r2", "size": [500, 400], "mod": null, "mods": [{ "name": "Review" }] }] });
        assert_eq!(super::recruit_size(&chosen, &json!("r1"), &maestro), json!({ "width": 320, "height": 474 }));
        assert_eq!(super::recruit_size(&chosen, &json!("r2"), &maestro), json!({ "width": 500, "height": 400 }));
        // BUGS #664: a new terminal's size for all but the panels, which keep their role's while none was chosen for them.
        let mut same = chosen.clone();
        (same["recruitSize"], same["defaultTerminalSize"], same["defaultModSize"]) = (json!("default"), json!({ "width": 800, "height": 500 }), Value::Null);
        assert_eq!(super::recruit_size(&same, &json!("r1"), &maestro), json!({ "width": 900, "height": 700 }));
        for role in [json!("r2"), Value::Null] { assert_eq!(super::recruit_size(&same, &role, &maestro), json!({ "width": 800, "height": 500 })); }
    }

    // BUGS #298: what a card brought from Maestri carries empty (a null, false or {} place) is no remote place.
    #[test]
    fn empty_remote_settings_do_not_stop_a_recruit() {
        let app = world(json!({ "sshConfig": {}, "dockerConfig": { "enabled": false }, "remoteConnection": null, "sandboxConfig": { "image": "" } }), Box::new(|_, _| Ok(())), false);
        assert_eq!(app.cli(Some(M), &["recruit", "Worker", "--preset", "Shell"]), r(200, "Recruited Worker. Connected to Maestro."));
        assert_eq!(super::remote_of(&json!({}), &json!({ "locationType": "wsl" })), None);
        assert_eq!(super::remote_of(&json!({}), &json!({ "locationType": "ssh" })).as_deref(), Some("the workspace's locationType ssh"));
    }

    // BUGS #295: a Maestro in WSL recruits into its own distro.
    #[test]
    fn a_maestro_in_wsl_recruits_into_its_distro() {
        let wsl = json!({ "distribution": "Ubuntu" });
        let app = world(json!({ "wslConfig": wsl, "inheritsWorkspaceEnvironment": false }), Box::new(|_, _| Ok(())), false);
        assert_eq!(app.cli(Some(M), &["recruit", "Worker", "--preset", "Shell"]), r(200, "Recruited Worker. Connected to Maestro."));
        let doc = app.document();
        let fields = &arr(&doc, "nodes").last().unwrap()["content"]["terminal"]["_0"];
        assert_eq!((&fields["wslConfig"], &fields["inheritsWorkspaceEnvironment"]), (&wsl, &json!(false)));
    }

    #[test]
    fn what_a_recruit_may_not_ask_for_is_refused() {
        let long = "x".repeat(65);
        for (args, status, body, manager) in [(vec!["recruit", "A", "--preset", "Missing"], 404, "Preset not found.", json!({})), (vec!["recruit", "A", "--workspace", "Other"], 409, "Cross-workspace recruitment is not supported.", json!({})),
            (vec!["recruit", "A", "--floor", "Second"], 404, "Floor not found.", json!({})), (vec!["recruit", "A", "--band", "Strings"], 409, "Bands are not supported in this version.", json!({})),
            (vec!["recruit", "A", "--icon", &long], 400, "Invalid icon.", json!({})),
            (vec!["recruit", "A", "--preset", "Shell"], 409, "Recruitment currently supports local terminals only (this terminal's sshConfig).", json!({ "sshConfig": { "host": "example.invalid" } }))] {
            let app = world(manager, Box::new(|_, _| Ok(())), false);
            let before = app.document();
            assert_eq!(app.cli(Some(M), &args), r(status, body), "{args:?}");
            assert_eq!(app.document(), before);
            assert_eq!((app.started(), app.synced()), (0, 0));
        }
    }

    #[test]
    fn a_recruit_whose_terminal_does_not_start_is_reported_and_its_card_stays() {
        let app = world(json!({}), Box::new(|_, _| Ok(())), true);
        assert_eq!(app.cli(Some(M), &["recruit", "Recruit One", "--preset", "Shell"]), r(500, "Recruit One was added to the canvas and connected, but its terminal did not start: Orkestri terminal: invalid-working-directory"));
        assert_eq!(app.names(), ["Maestro", "Peer", "Far", "Recruit One"]);
        assert!(!app.store.is_running("id-1"));
    }

    #[test]
    fn connect_joins_reachable_terminals_or_a_terminal_and_a_note_once() {
        let app = plain();
        app.cli(Some(M), &["recruit", "Recruit One", "--preset", "Shell"]);
        assert_eq!(app.cli(Some(M), &["connect", "Peer", "Recruit One"]), r(200, "Connected."));
        let last = arr(&app.document(), "connections").last().unwrap().clone();
        assert_eq!(last, json!({ "id": "id-3", "createdAt": "now", "terminalIdA": P, "terminalIdB": "id-1", "ropePoints": last["ropePoints"] }));
        assert_eq!(last["ropePoints"].as_array().unwrap().len(), 21);
        let links = arr(&app.document(), "connections").len();
        assert_eq!(app.cli(Some(M), &["connect", "recruit one", "PEER"]), r(200, "Already connected."));
        assert_eq!(arr(&app.document(), "connections").len(), links, "no second connection");
        let before = app.document();
        assert_eq!(app.cli(Some(M), &["connect", "Peer", "plan"]), r(403, "Note is not connected to your team."));
        assert_eq!(app.cli(Some(M), &["connect", "Peer", "Far"]), r(403, "Connect only yourself or directly connected terminals."));
        assert_eq!(app.cli(Some(M), &["connect", "Peer", "Nobody"]), r(404, "Connection target not found."));
        assert_eq!(app.cli(Some(M), &["connect", "Peer", "Peer"]), r(400, "Cannot connect a node to itself."));
        assert_eq!(app.document(), before);
        let generation = app.store.workspace(&app.w).unwrap()["generation"].clone();
        app.store.mutate(&app.w, &generation, &mut |d| d["noteConnections"].as_array_mut().unwrap().push(json!({ "id": "n1", "createdAt": "a", "noteNodeId": NOTE, "terminalId": M, "ropePoints": [] }))).unwrap();
        assert_eq!(app.cli(Some(M), &["connect", "plan", "Peer"]), r(200, "Connected."));
        let link = arr(&app.document(), "noteConnections").last().unwrap().clone();
        assert_eq!((link["noteNodeId"].clone(), link["terminalId"].clone(), link["ropePoints"].as_array().unwrap().len()), (json!(NOTE), json!(P), 21));
    }

    #[test]
    fn a_maestro_dismisses_exactly_the_named_recruit() {
        let app = plain();
        app.cli(Some(M), &["recruit", "Recruit One", "--preset", "Shell"]);
        app.cli(Some(M), &["recruit", "Recruit Two", "--preset", "Shell"]);
        app.cli(Some(M), &["connect", "Recruit One", "Recruit Two"]);
        assert_eq!(app.cli(Some(M), &["dismiss", "Recruit One"]), r(200, "Dismissed Recruit One."));
        assert_eq!(app.names(), ["Maestro", "Peer", "Far", "Recruit Two"]);
        assert_eq!(arr(&app.document(), "connections").iter().map(|l| (l["terminalIdA"].clone(), l["terminalIdB"].clone())).collect::<Vec<_>>(), [(json!(M), json!(P)), (json!(M), json!("id-3"))]);
        assert_eq!(*app.store.stopped.lock().unwrap(), ["id-1"]);
        assert_eq!((app.store.is_running("id-1"), app.store.is_running("id-3"), app.store.is_running(P)), (false, true, true));
    }

    // Own (benchmark 2026-11-20): `recruit --replace` swaps the program of a connected recruit in place; a bare
    // `--command claude ...` is Claude Code, so `ask` reaches it as an agent.
    #[test]
    fn a_maestro_replaces_a_recruit_in_place_keeping_its_card_and_ropes() {
        let app = plain();
        app.cli(Some(M), &["recruit", "Worker", "--command", "claude --model a"]);
        let first = arr(&app.document(), "nodes").iter().filter_map(terminal_of).find(|t| t["id"] == "id-1").unwrap().clone();
        assert_eq!(first["agentType"], "claudeCode");
        let (nodes, links) = (arr(&app.document(), "nodes").len(), arr(&app.document(), "connections").len());
        assert_eq!(app.cli(Some(M), &["recruit", "--replace", "worker", "--command", "claude --model b --effort high"]), r(200, "Replaced Worker: Worker restarted in place, connections kept."));
        let doc = app.document();
        let t = arr(&doc, "nodes").iter().filter_map(terminal_of).find(|t| t["id"] == "id-1").unwrap().clone();
        assert_eq!([&t["command"], &t["agentType"], &t["name"], &t["workingDirectory"]], [&json!("claude --model b --effort high"), &json!("claudeCode"), &json!("Worker"), &first["workingDirectory"]]);
        assert_eq!((arr(&doc, "nodes").len(), arr(&doc, "connections").len()), (nodes, links));
        assert_eq!(*app.store.stopped.lock().unwrap(), ["id-1"]);
        assert_eq!(app.store.started.lock().unwrap().last().unwrap().1, t);
        assert!(app.store.is_running("id-1"));
        // A preset, a new name and a folder; then what may not be replaced changes nothing.
        assert_eq!(app.cli(Some(M), &["recruit", "Shell One", "--preset", "Shell", "--replace", "Worker", "--dir", "sub"])["status"], 200);
        let t = arr(&app.document(), "nodes").iter().filter_map(terminal_of).find(|t| t["id"] == "id-1").unwrap().clone();
        assert_eq!([&t["name"], &t["command"], &t["agentType"], &t["workingDirectory"]], [&json!("Shell One"), &json!(""), &json!("genericShell"), &json!(crate::win_resolve(&app.dir, "sub"))]);
        let before = app.document();
        for (args, status, body) in [(vec!["recruit", "--replace", "Far", "--command", "x"], 403, "Replace only another terminal directly connected to you."),
            (vec!["recruit", "--replace", "Nobody", "--command", "x"], 404, "Terminal or workspace not found."), (vec!["recruit", "--replace", "Peer"], 400, "--replace needs --preset or --command."),
            (vec!["recruit", "Peer", "--command", "x", "--replace", "Shell One"], 409, "There is already a terminal named \"Peer\"."), (vec!["recruit", "--replace", "Peer", "--preset", "Missing"], 404, "Preset not found.")] {
            assert_eq!(app.cli(Some(M), &args), r(status, body), "{args:?}");
        }
        assert_eq!(app.document(), before);
    }

    #[test]
    fn a_dismissal_that_is_not_allowed_changes_nothing() {
        let app = plain();
        let before = app.document();
        let refused = "Dismiss only another terminal directly connected to you; in manual mode, only one you recruited.";
        for (caller, name, status, body) in [(P, "Maestro", 403, refused), (M, "Far", 403, refused), (M, "Maestro", 403, refused), (M, "Nobody", 404, "Terminal or workspace not found.")] {
            assert_eq!(app.cli(Some(caller), &["dismiss", name]), r(status, body), "{caller} dismisses {name}");
        }
        assert_eq!(app.document(), before);
        assert_eq!((app.store.stopped.lock().unwrap().len(), app.synced()), (0, 0));
    }

    #[test]
    fn a_request_applies_to_the_workspace_as_it_arrived_or_not_at_all() {
        for (prelude, args, late_type) in [(None, vec!["recruit", "Late", "--preset", "Shell"], "recruitFrame"), (Some(vec!["recruit", "Recruit One", "--preset", "Shell"]), vec!["connect", "Peer", "Recruit One"], "connectVerdict"), (None, vec!["dismiss", "Peer"], "dismissVerdict")] {
            // While the core is asked, the page changes the workspace. The answer comes back to a workspace that moved on.
            let moved: Arc<Mutex<Option<Value>>> = Arc::default();
            let m2 = moved.clone();
            let lt = late_type.to_string();
            let app = world(json!({}), Box::new(move |ty, store| {
                if ty != lt || m2.lock().unwrap().is_some() { return Ok(()); }
                let w = store.docs.lock().unwrap()[0].1["id"].as_str().unwrap().to_string();
                let g = store.workspace(&w).unwrap()["generation"].clone();
                store.mutate(&w, &g, &mut |d| d["name"] = json!("Renamed by the page")).unwrap();
                *m2.lock().unwrap() = Some(store.workspace(&w).unwrap()["workspace"].clone());
                Ok(())
            }), false);
            if let Some(p) = prelude { app.cli(Some(M), &p); }
            let effects = || (app.started(), app.store.stopped.lock().unwrap().len(), app.synced());
            let before = effects();
            assert_eq!(app.cli(Some(M), &args), r(409, STALE), "{late_type}");
            assert_eq!(Some(app.document()), *moved.lock().unwrap(), "{late_type}: only the page's change is there");
            assert_eq!(effects(), before);
            assert_eq!(app.cli(Some(M), &args)["status"], 200, "{late_type}: second try");
        }
    }

    #[test]
    fn roles_are_listed_shown_and_created_and_assigning_is_refused() {
        let app = plain();
        app.store.set_preferences(json!({ "rolePresets": [{ "id": "r1", "name": "Reviewer", "prompt": "Review carefully.", "color": "#007AFF", "icon": "person.text.rectangle", "workspaceId": null },
            { "id": "r2", "name": "Elsewhere", "prompt": "x", "color": "#007AFF", "icon": "person.text.rectangle", "workspaceId": app.other }] }));
        assert_eq!(app.cli(Some(P), &["role", "list"]), r(200, "Available roles:\n  - \"Reviewer\""), "a role of another workspace is not shown");
        let shown = app.cli(Some(P), &["role", "show", "reviewer"]);
        assert_eq!((shown["status"].clone(), serde_json::from_str::<Value>(shown["body"].as_str().unwrap()).unwrap()["prompt"].clone()), (json!(200), json!("Review carefully.")));
        assert_eq!(app.cli(Some(P), &["role", "show", "Elsewhere"]), r(404, "Role not found or ambiguous"));
        assert_eq!(app.cli(Some(M), &["role", "create", "Tester", "Test every change."]), r(200, "Created role \"Tester\"."));
        assert_eq!(app.cli(Some(M), &["role", "create", "Local", "Only here.", "--scope", "workspace"]), r(200, "Created role \"Local\"."));
        assert_eq!(arr(&app.store.preferences(), "rolePresets")[2..], [json!({ "id": "id-1", "name": "Tester", "prompt": "Test every change.", "color": "#007AFF", "icon": "person.text.rectangle", "workspaceId": null }),
            json!({ "id": "id-2", "name": "Local", "prompt": "Only here.", "color": "#007AFF", "icon": "person.text.rectangle", "workspaceId": app.w })]);
        assert_eq!(app.cli(Some(M), &["role", "list"]), r(200, "Available roles:\n  - \"Reviewer\"\n  - \"Tester\"\n  - \"Local\""));
        let stored = app.store.preferences()["rolePresets"].clone();
        for (caller, args, status, body) in [(M, vec!["role", "create", "tester", "again"], 409, "A role with this name already exists."),
            (M, vec!["role", "create", "Scoped", "x", "--scope", "everywhere"], 400, "Role scope must be \"global\" or \"workspace\"."), (M, vec!["role", "create", "  ", "x"], 400, "Invalid role name."),
            (M, vec!["role", "assign", "Peer", "Reviewer"], 409, "Assigning a role is not available in this version."),
            (M, vec!["recruit", "With Role", "--preset", "Shell", "--role", "Reviewer"], 409, "Assigning a role is not available in this version. Recruit without --role.")] {
            assert_eq!(app.cli(Some(caller), &args), r(status, body), "{args:?}");
        }
        assert_eq!(app.store.preferences()["rolePresets"], stored);
        assert_eq!(app.names(), ["Maestro", "Peer", "Far"]);
        assert_eq!(app.document()["nodes"][1]["content"]["terminal"]["_0"].get("assignedRoleId"), None);
    }

    #[test]
    fn unknown_callers_broken_requests_and_foreign_routes_are_refused_each_in_its_way() {
        let app = plain();
        let before = app.document();
        let stranger = "99999999-9999-4999-8999-999999999999";
        assert_eq!(app.cli(Some(stranger), &["recruit", "A", "--preset", "Shell"]), r(403, "This terminal is not on a canvas of this Orkestri."));
        assert_eq!(app.cli(Some(stranger), &["preset", "list"]), r(403, "This terminal is not on a canvas of this Orkestri."));
        assert_eq!(app.cli(None, &["preset", "list"]), r(401, "Missing terminal id"));
        for body in ["", "not json", "[1]", "null"] { assert_eq!(app.route("POST", "/team/recruit", body).unwrap(), r(400, "Invalid management request."), "{body}"); }
        // Not a route of this module: it says so, and the host answers that it is not available.
        for (method, pathname) in [("GET", "/note/create"), ("GET", "/portal/create"), ("GET", "/team/recruit"), ("DELETE", "/team/dismiss"), ("POST", "/role/remove"), ("GET", "/constructor")] {
            assert!(app.route(method, pathname, "").is_none(), "{method} {pathname}");
        }
        assert_eq!(app.query(json!({ "method": "GET", "path": "/constructor", "headers": { "x-terminal-id": M }, "bodyBase64": "" })), r(501, "Not available in this version: GET /constructor"));
        assert_eq!(app.document(), before);
        assert!(app.asked.lock().unwrap().is_empty(), "the core was asked nothing for any of these");
    }

    #[test]
    fn a_core_that_does_not_answer_changes_nothing_and_says_so() {
        let app = world(json!({}), Box::new(|ty, _| if ty == "recruitFrame" { Err(CoreError::new("timeout", ty)) } else { Ok(()) }), false);
        let before = app.document();
        assert_eq!(app.cli(Some(M), &["recruit", "A", "--preset", "Shell"]), r(503, "The core did not answer (timeout). Nothing was changed."));
        assert_eq!(app.document(), before);
        assert_eq!(app.started(), 0);
    }

    #[test]
    fn the_page_is_told_of_each_changed_workspace_and_of_none_refused() {
        let app = plain();
        app.store.refuses.store(true, Ordering::SeqCst);
        assert_eq!(app.cli(Some(P), &["recruit", "Blocked", "--preset", "Shell"])["status"], 403);
        assert!(app.store.announced.lock().unwrap().is_empty(), "a refused command announces nothing");
        assert_eq!(app.cli(Some(M), &["recruit", "Recruit One", "--preset", "Shell"])["status"], 200);
        assert_eq!(*app.store.announced.lock().unwrap(), [app.w.clone()]);
        assert_eq!(app.cli(Some(M), &["connect", "Peer", "Recruit One"])["status"], 200);
        assert_eq!(app.cli(Some(M), &["connect", "Peer", "Far"])["status"], 403);
        assert_eq!(app.cli(Some(M), &["dismiss", "Peer"])["status"], 200);
        assert_eq!(*app.store.announced.lock().unwrap(), [app.w.clone(), app.w.clone(), app.w.clone()]);
    }

    #[test]
    fn notes_made_by_a_terminal_stack_left_of_it_connected_with_text_and_default_look() {
        let w = plain();
        w.store.set_preferences(json!({ "defaultNoteSize": { "width": 300, "height": 200 }, "defaultStickyNoteColor": "blue", "defaultNoteFontSize": 16, "defaultNoteIsPreviewing": false, "agentNotePlacement": "stack" }));
        assert_eq!(w.cli(Some(P), &["noteCreate", "create", "first text", "--name", "Plan A"]), r(200, "Created note \"Plan A\"."));
        assert_eq!(w.cli(Some(P), &["noteCreate", "create", "second text"])["status"], 200);
        let frames = w.frames("stickyNote");
        let (a, b) = (&frames[1], &frames[2]); // the first note of the world is not this terminal's
        assert_eq!(*a, json!({ "x": 700 - 340, "y": 0, "width": 300, "height": 200 }));
        assert_eq!(*b, json!({ "x": a["x"].as_i64().unwrap() + 24, "y": a["y"].as_i64().unwrap() + 24, "width": 300, "height": 200 }));
        let doc = w.document();
        let made: Vec<&Value> = arr(&doc, "nodes").iter().filter(|n| n["content"]["stickyNote"].is_object()).skip(1).collect();
        assert_eq!(made[0]["content"]["stickyNote"]["_0"], json!({ "fileName": "Plan A.md", "color": "blue", "fontSize": 16, "isPreviewing": false, "hasCustomName": true, "isContentLocked": false, "storageMode": { "managed": {} } }));
        assert_eq!(made[1]["content"]["stickyNote"]["_0"]["hasCustomName"], false);
        assert_eq!(w.store.read_note(&w.w, "Plan A.md").unwrap(), "first text");
        assert_eq!(w.store.read_note(&w.w, made[1]["content"]["stickyNote"]["_0"]["fileName"].as_str().unwrap()).unwrap(), "second text");
        assert_eq!(arr(&doc, "noteConnections").iter().map(|l| (l["terminalId"].clone(), l["noteNodeId"].clone())).collect::<Vec<_>>(), made.iter().map(|n| (json!(P), n["id"].clone())).collect::<Vec<_>>());
        assert_eq!(*w.store.announced.lock().unwrap(), [w.w.clone(), w.w.clone()]);
    }

    #[test]
    fn with_free_space_each_new_item_touches_nothing() {
        let w = plain();
        w.store.set_preferences(json!({ "agentNotePlacement": "freeSpace", "agentPortalPlacement": "freeSpace", "defaultPortalSize": { "width": 500, "height": 400 } }));
        let f = |v: &Value, k: &str| v[k].as_f64().unwrap();
        let overlap = |a: &Value, b: &Value| f(a, "x") < f(b, "x") + f(b, "width") && f(a, "x") + f(a, "width") > f(b, "x") && f(a, "y") < f(b, "y") + f(b, "height") && f(a, "y") + f(a, "height") > f(b, "y");
        for (method, value) in [("noteCreate", "one"), ("noteCreate", "two"), ("portalCreate", "http://127.0.0.1:9/a"), ("portalCreate", "http://127.0.0.1:9/b")] {
            let before: Vec<Value> = arr(&w.document(), "nodes").iter().map(frame_of).collect();
            assert_eq!(w.cli(Some(P), &[method, "create", value])["status"], 200);
            let doc = w.document();
            let all = arr(&doc, "nodes");
            assert_eq!(all.len(), before.len() + 1);
            let added = frame_of(all.last().unwrap());
            assert!(before.iter().all(|o| !overlap(&added, o)), "{method} {value} overlaps");
        }
    }

    #[test]
    // Own (owner, 2026-11-23, BUGS #171): a portal an agent opens is connected to its terminal, as its notes are.
    fn portals_made_by_a_terminal_stack_keep_address_and_name_and_are_connected_to_it() {
        let w = plain();
        // BUGS #534: with the profile's login and browser of new portals.
        w.store.set_preferences(json!({ "defaultPortalSize": { "width": 500, "height": 400 }, "portalDefaultScope": "workspace", "portalDefaultUserAgent": "Gecko Firefox" }));
        assert_eq!(w.cli(Some(M), &["portalCreate", "create", "http://127.0.0.1:9/page", "--name", "Docs"]), r(200, "Created portal \"Docs\"."));
        assert_eq!(w.cli(Some(M), &["portalCreate", "create", "https://example.invalid/"])["status"], 200);
        assert_eq!(w.cli(Some(P), &["portalCreate", "create", "http://127.0.0.1:9/peer"])["status"], 200);
        let frames = w.frames("portal");
        assert_eq!(frames[0], json!({ "x": -540, "y": 0, "width": 500, "height": 400 }));
        assert_eq!(frames[1], json!({ "x": -516, "y": 24, "width": 500, "height": 400 }));
        assert_eq!(frames[2], json!({ "x": 700 - 540, "y": 0, "width": 500, "height": 400 }), "another terminal starts its own stack");
        let doc = w.document();
        let first = &arr(&doc, "nodes").iter().find(|n| n["content"]["portal"].is_object()).unwrap()["content"]["portal"]["_0"];
        assert_eq!((first["name"].clone(), first["url"].clone(), first["agentTerminalId"].clone()), (json!("Docs"), json!("http://127.0.0.1:9/page"), json!(M)));
        assert_eq!((first["storageScope"].clone(), first["customUserAgent"].clone()), (json!("workspace"), json!("Gecko Firefox")));
        assert!(arr(&doc, "noteConnections").is_empty());
        let links = arr(&doc, "portalConnections");
        assert_eq!(links.len(), 3);
        assert_eq!((links[0]["terminalId"].clone(), links[0]["portalNodeId"].clone()), (json!(M), arr(&doc, "nodes").iter().find(|n| n["content"]["portal"].is_object()).unwrap()["id"].clone()));
        assert_eq!(links[2]["terminalId"], json!(P));
        assert!(links.iter().all(|l| l["ropePoints"].is_array()));
    }

    #[test]
    fn a_note_or_portal_that_may_not_be_made_changes_nothing() {
        let w = plain();
        let before = w.document().to_string();
        assert_eq!(w.cli(Some(P), &["noteCreate", "create", "text", "--name", "plan"])["status"], 409); // the note of the world is plan.md
        assert_eq!(w.cli(Some(P), &["noteCreate", "create", "text", "--name", "..\\escape"])["status"], 400);
        assert_eq!(w.cli(Some(P), &["noteCreate", "create", "text", "--name", "ends with dot."])["status"], 400);
        assert_eq!(w.cli(Some(P), &["portalCreate", "create", "file:///C:/Windows/win.ini"])["status"], 400);
        assert_eq!(w.cli(Some(P), &["portalCreate", "create", "not an address"])["status"], 400);
        assert_eq!(w.cli(Some("99999999-9999-4999-8999-999999999999"), &["noteCreate", "create", "text"])["status"], 403);
        assert_eq!(w.document().to_string(), before);
        assert!(w.store.read_note(&w.w, "plan.md").is_none());
        assert!(w.store.announced.lock().unwrap().is_empty());
    }
}
