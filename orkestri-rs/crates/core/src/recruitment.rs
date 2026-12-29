//! Local recruitment policies (recruitment.cjs). The host owns persistence, spawning and ropes.
use crate::{nullish, num, reply, truthy};
use serde_json::{Map, Value, json};

const TYPES: [&str; 4] = ["resolveRecruit", "recruitFrame", "connectVerdict", "dismissVerdict"];
/// A refusal `{status, body}`; `GENERIC` stands for a JS TypeError (`Invalid recruitment request.`).
type Refusal = (u16, String);
type R<T> = Result<T, Refusal>;
fn refuse<T>(body: &str, status: u16) -> R<T> { Err((status, body.into())) }
fn generic<T>() -> R<T> { refuse("Invalid recruitment request.", 400) }

fn text(v: Option<&Value>, empty: bool) -> R<String> {
    match v.and_then(Value::as_str) {
        Some(s) if (empty || !crate::jtrim(s).is_empty()) && crate::utf16_len(s) <= 65536 && !s.chars().any(|c| (c as u32) < 0x20) => Ok(s.to_string()),
        _ => refuse("Invalid text.", 400),
    }
}
fn key(v: Option<&Value>) -> R<String> { Ok(crate::jtrim(&text(v, false)?).to_lowercase()) }
fn rows(v: Option<&Value>) -> R<&Vec<Value>> { v.and_then(Value::as_array).filter(|a| a.len() <= 10000).map_or_else(|| refuse("Invalid collection.", 400), Ok) }
fn select<'a>(list: impl IntoIterator<Item = &'a Value>, name: Option<&Value>, label: &str) -> R<&'a Value> {
    let mut found = vec![];
    for x in list {
        if !x.is_object() { return generic(); }
        if key(x.get("name"))? == key(name)? { found.push(x); }
    }
    if found.len() != 1 { return refuse(&if found.is_empty() { format!("{label} not found.") } else { format!("Ambiguous {label}.") }, 404); }
    Ok(found[0])
}
fn or<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> { if nullish(a) { b } else { a } }

fn recruit(p: &Value) -> R<Value> {
    // Own (owner request 2026-12-28, BUGS #669): every terminal may recruit; the host asks the person for one in manual mode.
    let Some(m) = p.get("manager").filter(|m| m.is_object()) else { return generic() };
    let empty = json!({});
    let i = if truthy(p.get("input")) { &p["input"] } else { &empty };
    text(p.get("workspaceId"), false)?;
    if truthy(p.get("managerIsRemote")) || (truthy(p.get("managerEnvironmentKind")) && p["managerEnvironmentKind"] != "local") { return refuse("Recruitment currently supports local terminals only.", 409); }
    if !nullish(i.get("workspace")) && key(i.get("workspace"))? != key(p.get("workspaceName"))? { return refuse("Cross-workspace recruitment is not supported.", 409); }
    let floor = p.get("managerFloorId").cloned().unwrap_or(Value::Null);
    if !nullish(i.get("floor")) {
        let f = select(rows(p.get("floors"))?, i.get("floor"), "Floor")?;
        if f.get("id").unwrap_or(&Value::Null) != &floor { return refuse("Cross-floor recruitment is not supported.", 409); }
    }
    let preset = if nullish(i.get("presetName")) { None } else { Some(select(rows(p.get("presets"))?, i.get("presetName"), "Preset")?) };
    if !nullish(i.get("account")) || preset.is_some_and(|x| !nullish(x.get("accountId"))) || (preset.is_none() && !nullish(m.get("accountId"))) {
        return refuse("Account-bound recruitment is not supported; use a local preset.", 409);
    }
    let empty_s = json!("");
    let command = text(Some(or(or(i.get("commandOverride"), preset.and_then(|x| x.get("command"))), m.get("command")).filter(|v| !v.is_null()).unwrap_or(&empty_s)), true)?;
    let base = crate::jtrim(&text(or(or(i.get("name"), preset.and_then(|x| x.get("name"))), m.get("name")), false)?).to_string();
    let names: Vec<String> = rows(p.get("existingTerminalNames"))?.iter().map(|n| key(Some(n))).collect::<R<_>>()?;
    let mut name = base.clone();
    let mut n = 2;
    while names.contains(&crate::jtrim(&name).to_lowercase()) { name = format!("{base} ({n})"); n += 1; }
    let mut role_id = Value::Null;
    if !nullish(i.get("roleName")) {
        let roles = rows(p.get("roles"))?.iter().filter(|r| nullish(r.get("workspaceId")) || r.get("workspaceId") == p.get("workspaceId"));
        role_id = select(roles, i.get("roleName"), "Role")?.get("id").cloned().unwrap_or(Value::Null);
    }
    let home = text(p.get("home"), false)?;
    let cwd_v = [m.get("workingDirectory"), p.get("workspaceWorkingDirectory")].into_iter().find(|v| truthy(*v)).flatten();
    let cwd = match cwd_v { Some(v) => text(Some(v), false)?, None => home.clone() };
    let mut dir = if nullish(i.get("dir")) { cwd.clone() } else { text(i.get("dir"), false)? };
    if dir == "~" { dir = home.clone(); } else if dir.starts_with("~\\") || dir.starts_with("~/") { dir = format!("{home}\\{}", &dir[2..]); }
    let dir = crate::dir_resolve(&cwd, &dir);
    let icon = or(preset.and_then(|x| x.get("icon")), m.get("icon")).filter(|v| !v.is_null()).cloned().unwrap_or(Value::Null);
    let is_manager = match preset { Some(x) => json!(x["maestroMode"] == true), None => m.get("isManager").cloned().unwrap_or(Value::Null) };
    Ok(json!({ "name": name, "command": command, "icon": icon, "isManager": is_manager, "workingDirectory": dir, "roleId": role_id,
        "presetId": preset.and_then(|x| x.get("id")).filter(|v| !v.is_null()).cloned().unwrap_or(Value::Null), "monitorWithOmbro": false, "targetFloorId": floor,
        "isCrossFloor": false, "targetWorkspaceId": null, "isCrossWorkspace": false, "remoteInheritance": "manager", "accountId": null,
        "successBody": format!("Recruited {name}. Connected to {}.", m["name"].as_str().unwrap_or("undefined")) }))
}

#[derive(Clone, Copy)]
struct F { x: f64, y: f64, w: f64, h: f64 }
fn frame(v: Option<&Value>) -> R<F> {
    let Some(v) = v.filter(|v| truthy(Some(v))) else { return refuse("Invalid frame.", 400) };
    let n = |k: &str| v.get(k).and_then(Value::as_f64).filter(|f| f.abs() < 1e9);
    match (n("x"), n("y"), n("width"), n("height")) {
        (Some(x), Some(y), Some(w), Some(h)) if w > 0.0 && h > 0.0 => Ok(F { x, y, w, h }),
        _ => refuse("Invalid frame.", 400),
    }
}
fn placement(p: &Value) -> R<Value> {
    if truthy(p.get("isCrossFloor")) || truthy(p.get("isCrossWorkspace")) { return refuse("Cross-site placement is not supported.", 409); }
    let anchor = frame(p.get("managerFrame"))?;
    let size = p.get("recruitSize");
    let f = frame(Some(&json!({ "x": anchor.x + anchor.w + GAP, "y": anchor.y, "width": size.and_then(|s| s.get("width")), "height": size.and_then(|s| s.get("height")) })))?;
    let last = rows(p.get("siblingFrames")).ok().and_then(|s| s.last().map(|l| frame(Some(l)))).transpose()?;
    let occupied = rows(p.get("occupiedFrames"))?.iter().map(|o| frame(Some(o))).collect::<R<Vec<F>>>()?;
    let (x, y) = spot(p["placement"].as_str().unwrap_or("freeSpace"), anchor, (f.w, f.h), last, &occupied);
    Ok(json!({ "frame": { "x": num(x), "y": num(y), "width": num(f.w), "height": num(f.h) } }))
}

const GAP: f64 = 40.0;

/// Where a terminal of `size` called by the one at `anchor` goes. Own (owner request 2026-11-29, BUGS #394): the
/// preference `terminalPlacement`: "freeSpace" (at its right, down to the nearest clear place), "stack" (each over the one
/// before, `last`, 24 down and right) or a shape: "row" to its right, "column" under it, "grid" three wide at its right,
/// "circle" around it. Own (owner request 2026-12-28, BUGS #664): a shape takes its first place no card is in the way of,
/// so sizes may differ and the place of one that left is taken again.
fn spot(shape: &str, anchor: F, (w, h): (f64, f64), last: Option<F>, occupied: &[F]) -> (f64, f64) {
    let hit = |(x, y): (f64, f64)| occupied.iter().chain([&anchor]).find(|b| x < b.x + b.w + 20.0 && x + w + 20.0 > b.x && y < b.y + b.h + 20.0 && y + h + 20.0 > b.y);
    let side = (anchor.x + anchor.w + GAP, anchor.y);
    // Past whatever stands in the way: to the right or down, never back, so it ends.
    let along = |mut at: (f64, f64), down: bool| {
        while let Some(b) = hit(at) { if down { at.1 = b.y + b.h + GAP } else { at.0 = b.x + b.w + GAP } }
        at
    };
    let cells = |cell: &dyn Fn(f64) -> (f64, f64)| (0..1000).map(|k| cell(f64::from(k))).find(|at| hit(*at).is_none()).unwrap_or_else(|| along(side, true));
    match shape {
        "stack" => last.map_or(side, |l| (l.x + 24.0, l.y + 24.0)),
        "row" => along(side, false),
        "column" => along((anchor.x, anchor.y + anchor.h + GAP), true),
        "grid" => cells(&|k| (side.0 + (k % 3.0) * (w + GAP), side.1 + (k / 3.0).floor() * (h + GAP))),
        "circle" => cells(&|k| {
            let (cx, cy) = (anchor.x + anchor.w / 2.0, anchor.y + anchor.h / 2.0);
            // An oval of eight, wide enough for the ones at its corners to clear the middle and their neighbours.
            let r = |mid: f64, own: f64| ((mid.max(own) + own) / 2.0 + GAP) * std::f64::consts::SQRT_2 + (k / 8.0).floor() * (own + GAP);
            let a = (k % 8.0) * std::f64::consts::TAU / 8.0;
            ((cx + r(anchor.w, w) * a.cos() - w / 2.0).round(), (cy + r(anchor.h, h) * a.sin() - h / 2.0).round())
        }),
        _ => along(side, true),
    }
}

/// `spot` for a card the app makes beside another (cards/mod.rs `create_beside`); a card without a proper frame is in no way.
pub fn beside(shape: &str, host: &Value, size: (f64, f64), last: Option<&Value>, cards: &[&Value]) -> Option<(f64, f64)> {
    let cards: Vec<F> = cards.iter().filter_map(|c| frame(Some(c)).ok()).collect();
    Some(spot(shape, frame(Some(host)).ok()?, size, last.and_then(|l| frame(Some(l)).ok()), &cards))
}
fn connect(p: &Value) -> R<Value> {
    let sites = rows(p.get("sites"))?;
    let site = sites.iter().find(|s| s.pointer("/graph/workspaceId").is_some_and(|w| Some(w) == p.get("workspaceId"))).or(if sites.len() == 1 { sites.first() } else { None });
    let Some(site) = site else { return refuse("Workspace not found.", 404) };
    let g = &site["graph"];
    if !g.is_object() { return generic(); }
    let empty = vec![];
    let ts = rows(g.get("terminals"))?;
    let ns = if truthy(g.get("notes")) { rows(g.get("notes"))? } else { &empty };
    let edges = rows(g.get("connections"))?;
    let pair = |e: &Value| (e.get(0).cloned().unwrap_or(Value::Null), e.get(1).cloned().unwrap_or(Value::Null));
    let Some(caller) = ts.iter().find(|t| t.get("id").is_some() && t.get("id") == p.get("callerId")) else { return refuse("Caller not found.", 404) };
    let caller_id = caller["id"].clone();
    let mut accessible = vec![caller_id.clone()];
    for e in edges {
        let (a, b) = pair(e);
        if a == caller_id { accessible.push(b.clone()); }
        if b == caller_id { accessible.push(a); }
    }
    let arr = |k: &str| site.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let note_links = g.get("noteLinks").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let endpoint = |input: Option<&Value>| -> R<Value> {
        let kind = input.and_then(|i| i.get("kind")).filter(|k| truthy(Some(k)));
        let want = key(input.and_then(|i| i.get("name")))?;
        let mut candidates = vec![];
        for (n, k) in ts.iter().map(|t| (t, "terminal")).chain(ns.iter().map(|n| (n, "note"))) {
            if kind.is_some_and(|kind| kind != k) { continue; }
            if key(n.get("name"))? == want { candidates.push((n, k)); }
        }
        if candidates.len() != 1 { return refuse(if candidates.is_empty() { "Connection target not found." } else { "Ambiguous connection target." }, 404); }
        let (n, k) = candidates[0];
        let place = if k == "terminal" { arr("places").iter().find(|x| x.get("terminalId") == n.get("id")) } else { arr("nodeNames").iter().find(|x| x.get("id") == n.get("id")) };
        let Some(place) = place else { return refuse("Connection target location unavailable.", 409) };
        let id = n.get("id").cloned().unwrap_or(Value::Null);
        if k == "terminal" && !accessible.contains(&id) { return refuse("Connect only yourself or directly connected terminals.", 403); }
        if k == "note" && !note_links.iter().any(|l| l.get("terminalId").is_some_and(|t| accessible.contains(t)) && l.get("noteId") == Some(&id)) { return refuse("Note is not connected to your team.", 403); }
        Ok(json!({ "kind": k, "id": id, "floorId": place.get("floorId").cloned().unwrap_or(Value::Null), "workspaceId": p.get("workspaceId") }))
    };
    let (from, to) = (endpoint(p.get("from"))?, endpoint(p.get("to"))?);
    if from["id"] == to["id"] { return refuse("Cannot connect a node to itself.", 400); }
    if from["floorId"] != to["floorId"] { return refuse("Cross-floor connections are not supported.", 409); }
    if from["kind"] != "terminal" && to["kind"] != "terminal" { return refuse("At least one connection endpoint must be a terminal.", 400); }
    let already = if from["kind"] == to["kind"] {
        edges.iter().any(|e| { let (a, b) = pair(e); (a == from["id"] && b == to["id"]) || (b == from["id"] && a == to["id"]) })
    } else {
        let (t, n) = if from["kind"] == "terminal" { (&from["id"], &to["id"]) } else { (&to["id"], &from["id"]) };
        note_links.iter().any(|l| l.get("terminalId") == Some(t) && l.get("noteId") == Some(n))
    };
    let failure = |body: &str| json!({ "status": 409, "body": body });
    Ok(json!({ "successBody": if already { "Already connected." } else { "Connected." }, "write": "sameFloor", "writeWorkspaceId": p.get("workspaceId"), "writeRemoteWorkspaceId": null,
        "crossFloorRefusals": { "sameTerminal": failure("Same terminal."), "alreadyConnected": failure("Already connected."), "terminalNotFound": failure("Terminal not found.") },
        "alreadyConnected": already, "from": from, "to": to, "fromBandId": null, "toBandId": null }))
}
fn dismiss(p: &Value) -> R<Value> {
    if !truthy(p.get("workspaceFound")) || !truthy(p.get("callerFound")) || !truthy(p.get("targetFound")) { return refuse("Terminal or workspace not found.", 404); }
    if !truthy(p.get("callerCommands")) || !truthy(p.get("directlyConnected")) || truthy(p.get("selfTarget")) { return refuse("Dismiss only another terminal directly connected to you; in manual mode, only one you recruited.", 403); }
    if truthy(p.get("bandName")) || truthy(p.get("bandWorkspaceName")) { return refuse("Dismissal from a band is not supported.", 409); }
    let name = text(if truthy(p.get("resolvedName")) { p.get("resolvedName") } else { p.get("targetName") }, false)?;
    Ok(json!({ "successBody": format!("Dismissed {name}."), "successBodyDissolvingBand": null, "failureStatus": 409, "failureBody": "Terminal could not be dismissed." }))
}

pub fn handle(ty: &str, p: &Value) -> Option<Value> {
    if !TYPES.contains(&ty) { return None; }
    let r = if !p.is_object() && !p.is_array() { refuse("Invalid request.", 400) } else {
        match ty { "resolveRecruit" => recruit(p), "connectVerdict" => connect(p), "dismissVerdict" => dismiss(p), _ => placement(p) }
    };
    Some(match r { Ok(v) => reply(true, v), Err((status, body)) => { let mut m = Map::new(); m.insert("status".into(), json!(status)); m.insert("body".into(), json!(body)); reply(false, Value::Object(m)) } })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Value {
        json!({ "workspaceId": "w", "workspaceName": "Local", "home": "C:\\home", "managerFloorId": null, "managerEnvironmentKind": "local", "managerIsRemote": false,
            "manager": { "name": "Maestro", "command": "codex", "isManager": true, "workingDirectory": "C:\\work", "icon": null }, "input": {}, "existingTerminalNames": ["Maestro"], "floors": [], "roles": [],
            "presets": [{ "id": "claude", "name": "Claude Code", "command": "claude", "maestroMode": false, "icon": "C" }, { "id": "shell", "name": "Shell", "command": "", "maestroMode": false, "icon": null }] })
    }

    #[test]
    fn preset_command_override_role_directory_unique_names() {
        let mut p = request();
        p["input"] = json!({ "presetName": "claude code", "name": "Worker", "commandOverride": "claude --model haiku --effort low", "dir": "src", "roleName": "Reviewer" });
        p["roles"] = json!([{ "id": "r", "name": "Reviewer", "workspaceId": "w" }]);
        p["existingTerminalNames"] = json!(["Maestro", "Worker", "worker (2)"]);
        let before = p.to_string();
        let r = handle("resolveRecruit", &p).unwrap();
        assert_eq!(r["ok"], true);
        let r = &r["result"];
        assert_eq!(r["name"], "Worker (3)");
        assert_eq!(r["command"], p["input"]["commandOverride"]);
        assert_eq!(r["workingDirectory"], "C:\\work\\src");
        assert_eq!(r["roleId"], "r");
        assert_eq!(r["presetId"], "claude");
        assert_eq!(r["isManager"], false);
        assert_eq!(r["isCrossWorkspace"], false);
        assert_eq!(p.to_string(), before);
    }

    #[test]
    fn shell_stays_empty_and_maestro_command_inherited() {
        let mut p = request();
        p["input"] = json!({ "presetName": "Shell" });
        assert_eq!(handle("resolveRecruit", &p).unwrap()["result"]["command"], "");
        p["input"] = json!({});
        let r = handle("resolveRecruit", &p).unwrap()["result"].clone();
        assert_eq!(r["command"], "codex");
        assert_eq!(r["name"], "Maestro (2)");
        assert_eq!(r["isManager"], true);
    }

    #[test]
    fn unsupported_or_ambiguous_never_succeeds() {
        let mutations: Vec<fn(&mut Value)> = vec![|p| p["manager"] = json!(null), |p| p["managerIsRemote"] = json!(true), |p| p["input"]["workspace"] = json!("Other"),
            |p| p["input"]["presetName"] = json!("Missing"), |p| p["input"]["account"] = json!("personal"), |p| p["input"]["roleName"] = json!("Missing"),
            |p| p["input"]["commandOverride"] = json!("cmd\nother"), |p| { let first = p["presets"][0].clone(); p["presets"].as_array_mut().unwrap().push(first); p["input"]["presetName"] = json!("Claude Code"); }];
        for mutate in mutations {
            let mut p = request();
            mutate(&mut p);
            let r = handle("resolveRecruit", &p).unwrap();
            assert_eq!(r["ok"], false);
            assert!(r["result"]["status"].as_u64().unwrap() >= 400);
            assert!(r["result"]["body"].is_string());
        }
    }

    #[test]
    fn recruits_follow_the_chosen_shape() {
        let card = |x: i32, y: i32, w: i32, h: i32| json!({ "x": x, "y": y, "width": w, "height": h });
        let at = |placement: &str, cards: Value| {
            let p = json!({ "managerFrame": card(0, 0, 100, 100), "recruitSize": { "width": 100, "height": 100 }, "occupiedFrames": cards, "placement": placement, "siblingFrames": cards });
            let f = &handle("recruitFrame", &p).unwrap()["result"]["frame"];
            (f["x"].as_f64().unwrap(), f["y"].as_f64().unwrap())
        };
        assert_eq!(at("stack", json!([card(140, 0, 100, 100)])), (164.0, 24.0));
        for (shape, places) in [("row", [(140, 0), (280, 0), (420, 0), (560, 0)]), ("column", [(0, 140), (0, 280), (0, 420), (0, 560)]), ("grid", [(140, 0), (280, 0), (420, 0), (140, 140)]),
            ("circle", [(198, 0), (140, 140), (0, 198), (-140, 140)]), ("freeSpace", [(140, 0), (140, 140), (140, 280), (140, 420)])] {
            let mut cards = vec![];
            for (x, y) in places {
                assert_eq!(at(shape, json!(cards)), (f64::from(x), f64::from(y)), "{shape}");
                cards.push(card(x, y, 100, 100));
            }
            // BUGS #664: the place of one that left is taken again.
            cards.remove(1);
            assert_eq!(at(shape, json!(cards)), (f64::from(places[1].0), f64::from(places[1].1)), "{shape}");
        }
        // One of another size does not put the next over it, and a card in the way is gone past, still in line.
        assert_eq!(at("column", json!([card(0, 140, 60, 300)])), (0.0, 480.0));
        assert_eq!(at("column", json!([card(50, 200, 300, 50)])), (0.0, 290.0));
        assert_eq!(at("row", json!([card(140, 0, 300, 60)])), (480.0, 0.0));
    }

    #[test]
    fn frame_places_recruit_clear_of_occupied() {
        let p = json!({ "managerFrame": { "x": 0, "y": 0, "width": 560, "height": 360 }, "recruitSize": { "width": 560, "height": 360 }, "occupiedFrames": [{ "x": 600, "y": 0, "width": 560, "height": 360 }] });
        assert_eq!(handle("recruitFrame", &p).unwrap()["result"]["frame"], json!({ "x": 600, "y": 400, "width": 560, "height": 360 }));
        let mut bad = p.clone();
        bad["recruitSize"] = json!({ "width": null, "height": 1 });
        assert_eq!(handle("recruitFrame", &bad).unwrap()["ok"], false);
    }


    fn connection() -> Value {
        json!({ "workspaceId": "w", "callerId": "m", "from": { "name": "A" }, "to": { "name": "B" }, "sites": [{ "graph": { "workspaceId": "w", "terminals": [{ "id": "m", "name": "Maestro" }, { "id": "a", "name": "A" }, { "id": "b", "name": "B" }, { "id": "x", "name": "Unrelated" }],
            "connections": [["m", "a"], ["m", "b"]], "notes": [{ "id": "n", "name": "Plan" }], "noteLinks": [{ "terminalId": "m", "noteId": "n" }] }, "places": [{ "terminalId": "m" }, { "terminalId": "a" }, { "terminalId": "b" }, { "terminalId": "x" }], "nodeNames": [{ "id": "n" }] }] })
    }

    #[test]
    fn connect_recruits_and_notes_idempotent_refuses_unrelated() {
        let mut p = connection();
        let r = handle("connectVerdict", &p).unwrap();
        assert_eq!(r["ok"], true);
        assert_eq!(r["result"]["write"], "sameFloor");
        assert_eq!(r["result"]["alreadyConnected"], false);
        p["sites"][0]["graph"]["connections"].as_array_mut().unwrap().push(json!(["a", "b"]));
        assert_eq!(handle("connectVerdict", &p).unwrap()["result"]["alreadyConnected"], true);
        p["to"] = json!({ "name": "Plan", "kind": "note" });
        assert_eq!(handle("connectVerdict", &p).unwrap()["result"]["to"]["id"], "n");
        p["to"] = json!({ "name": "Unrelated" });
        assert_eq!(handle("connectVerdict", &p).unwrap()["result"]["status"], 403);
        let mut p = connection();
        p["sites"][0]["places"][2]["floorId"] = json!("up");
        assert_eq!(handle("connectVerdict", &p).unwrap()["result"]["status"], 409);
    }

    #[test]
    fn dismiss_requires_manager_and_connected_target() {
        let p = json!({ "workspaceFound": true, "callerFound": true, "targetFound": true, "callerCommands": true, "directlyConnected": true, "selfTarget": false, "targetName": "A" });
        assert_eq!(handle("dismissVerdict", &p).unwrap()["ok"], true);
        for (k, v) in [("selfTarget", json!(true)), ("callerCommands", json!(false)), ("directlyConnected", json!(false)), ("targetFound", json!(false)), ("bandName", json!("Team"))] {
            let mut q = p.clone();
            q[k] = v;
            assert_eq!(handle("dismissVerdict", &q).unwrap()["ok"], false);
        }
        assert!(handle("unrelated", &json!({})).is_none());
    }
}
