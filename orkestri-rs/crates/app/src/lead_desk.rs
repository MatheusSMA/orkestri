//! Own (owner request 2026-12-29, BUGS #674: "que o lead possa controlar e enxergar todos os coops … sem atrapalhar a
//! execução"): what one computer shows the Lead and does for it, the same for this computer and for one of the owner's
//! connected to it (coop's ask `lead`). Seeing reads the screens the app keeps anyway: nothing is typed, no workspace
//! has to be open. Everything here may wait, so never on the window's thread.
use crate::desktop_host::Wiring;
use ork_core::host::Desktop;
use serde_json::{Value, json};

/// The lines of a terminal's screen with words, the last `n`.
fn tail(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| l.chars().any(char::is_alphanumeric)).collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.chars().take(400).collect()).collect()
}

/// `what`: { see: true } | { read: [terminal, lines] } | { send: [terminal, text] } | { power: [terminal, on] }
/// | { open: { workspace, name, agent, role, task } }, one at a time. An error is a word of `in_words`, or the app's own.
pub fn answer(w: &Wiring, what: &Value) -> Result<Value, String> {
    if what["see"] == true { return see(w); }
    if let Some([id, lines]) = pair(&what["read"]) {
        let (_, t) = find(w, id)?;
        if t.hidden { return Err("hidden".into()); }
        if t.off { return Err("off".into()); }
        return Ok(json!(tail(&w.visible_text(&t.id, 400), lines.as_u64().unwrap_or(60).clamp(1, 200) as usize).join("\n")));
    }
    if let Some([id, text]) = pair(&what["send"]) {
        let (_, t) = find(w, id)?;
        let text = text.as_str().map(str::trim).filter(|s| !s.is_empty() && s.len() <= 100_000).ok_or("empty")?;
        if t.hidden { return Err("hidden".into()); }
        if t.off { return Err("off".into()); }
        // Its answer would go to the question, not to the agent's prompt.
        if question(w, &t.id).is_some() { return Err("asks".into()); }
        return deliver(w, &t.id, text);
    }
    if let Some([id, on]) = pair(&what["power"]) {
        let (ws, t) = find(w, id)?;
        if on != true { return changed(w, &ws, "terminal.unload", vec![json!(t.id)]).map(|_| Value::Null); }
        // A terminal of a resting workspace is on only once its workspace is, which may bring it back already.
        wake(w, &ws)?;
        if find(w, id)?.1.off { changed(w, &ws, "terminal.reload", vec![json!(t.id)])?; }
        return Ok(Value::Null);
    }
    if what["open"].is_object() { return open(w, &what["open"]); }
    Err("not-here".into())
}

fn pair(v: &Value) -> Option<&[Value; 2]> { v.as_array().and_then(|a| a.as_slice().try_into().ok()) }

struct Terminal { id: String, hidden: bool, off: bool }

fn workspaces(w: &Wiring) -> Result<Vec<Value>, String> {
    Ok(w.call("workspace.list", vec![], None)?.as_array().into_iter().flatten().filter(|x| x["readOnly"] != true).cloned().collect())
}
fn terminals(ws: &Value) -> impl Iterator<Item = (&Value, &Value)> {
    ws["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] == "terminal").map(|n| (n, &n["content"]["terminal"]))
}
/// The workspace's id and the terminal of id `id`.
fn find(w: &Wiring, id: &Value) -> Result<(String, Terminal), String> {
    let all = workspaces(w)?;
    all.iter().find_map(|ws| {
        let (n, t) = terminals(ws).find(|(_, t)| t["id"] == *id && id.is_string())?;
        Some((ws["id"].as_str()?.to_owned(), Terminal { id: id.as_str()?.to_owned(), hidden: ork_coop::policy::hidden(n), off: is_off(ws, t) }))
    }).ok_or_else(|| "gone".into())
}
fn wake(w: &Wiring, ws: &str) -> Result<(), String> {
    if workspaces(w)?.iter().any(|x| x["id"] == ws && x["isUnloaded"] == true) { changed(w, ws, "workspace.setUnloaded", vec![json!(false)])?; }
    Ok(())
}
fn is_off(ws: &Value, t: &Value) -> bool { ws["isUnloaded"] == true || t["isUnloaded"] == true }

/// What the terminal waits for a person to answer: the question and its choices.
fn question(w: &Wiring, id: &str) -> Option<String> {
    if let Some(r) = crate::recruits::shared(id) { return Some(format!("wants to open the terminal {}", r["name"].as_str().unwrap_or_default())); }
    let menu = crate::terminal_view::menu_on_screen(&crate::terminal_view::View::screen_text(id, w.service()?.manager()))?;
    let choices: Vec<String> = menu.choices.iter().enumerate().map(|(i, c)| format!("{}. {}", i + 1, c.0)).collect();
    Some(format!("{} [{}]", menu.question.join(" "), choices.join(" / ")).chars().take(700).collect())
}

fn see(w: &Wiring) -> Result<Value, String> {
    let preferences = w.preferences();
    let named = |k: &str| preferences[k].as_array().cloned().unwrap_or_default();
    let roles = named("rolePresets");
    let all = workspaces(w)?;
    let list: Vec<Value> = all.iter().flat_map(|ws| terminals(ws).map(move |t| (ws, t))).filter_map(|(ws, (n, t))| {
        let id = t["id"].as_str()?;
        let hidden = ork_coop::policy::hidden(n);
        let still = w.service().and_then(|s| s.manager().still_ms(id));
        let asks = if hidden || is_off(ws, t) { None } else { question(w, id) };
        let state = if is_off(ws, t) { "off" } else if asks.is_some() { "asks" } else { match w.doing(id) { "working" => "working", "idle" => "idle", _ => "stopped" } };
        let last = if hidden || matches!(state, "off" | "stopped") { vec![] } else { tail(&w.visible_text(id, 40), 2) };
        Some(json!({ "id": id, "name": t["name"], "workspace": ws["id"], "place": ws["name"], "auto": t["isManager"] == true, "state": state, "still": still, "asks": asks,
            "agent": t["agentType"], "role": roles.iter().find(|r| r["id"] == t["assignedRoleId"] && r["id"].is_string()).map(|r| r["name"].clone()), "hidden": hidden, "last": last }))
    }).collect();
    Ok(json!({ "terminals": list, "workspaces": all.iter().map(|x| json!({ "id": x["id"], "name": x["name"], "folder": x["workingDirectory"], "off": x["isUnloaded"] == true })).collect::<Vec<_>>(),
        "agents": agents(&preferences).iter().map(|p| p["name"].clone()).collect::<Vec<_>>(),
        "roles": roles.iter().filter(|r| r["workspaceId"].is_null()).map(|r| r["name"].clone()).collect::<Vec<_>>() }))
}

/// What a terminal opened for the Lead may run: the programs the person listed, never a command line of the Lead's.
fn agents(preferences: &Value) -> Vec<Value> {
    preferences["agentPresets"].as_array().into_iter().flatten().filter(|p| p["isActive"] != false && p["name"].is_string()).cloned().collect()
}
fn same(a: &Value, b: &str) -> bool { a.as_str().is_some_and(|a| a.trim().to_lowercase() == b.trim().to_lowercase()) }

/// `method` on workspace `ws` as it is now, again when it moved on meanwhile.
fn changed(w: &Wiring, ws: &str, method: &str, args: Vec<Value>) -> Result<Value, String> {
    let mut last = Err("stale".to_owned());
    for _ in 0..4 {
        let generation = workspaces(w)?.iter().find(|x| x["id"] == ws).ok_or("gone")?["generation"].as_str().map(str::to_owned);
        last = w.call(method, [vec![json!(ws)], args.clone()].concat(), generation);
        if !last.as_ref().is_err_and(|e| e.contains("stale")) { break; }
    }
    last
}

fn assign(w: &Wiring, ws: &str, terminal: &str, role: &Value) -> Result<(), String> {
    for _ in 0..4 {
        let generation = workspaces(w)?.iter().find(|x| x["id"] == ws).ok_or("gone")?["generation"].clone();
        match w.assign_role(&generation, terminal, role.as_str().unwrap_or_default()) { Err(e) if e == "stale" => continue, other => return other.map(drop) }
    }
    Err("stale".into())
}

fn deliver(w: &Wiring, id: &str, text: &str) -> Result<Value, String> {
    let done = w.deliver(id, text);
    if done["delivered"] == true { Ok(Value::Null) } else { Err(done["error"].as_str().unwrap_or("not delivered").to_owned()) }
}

fn open(w: &Wiring, o: &Value) -> Result<Value, String> {
    let preferences = w.preferences();
    let all = workspaces(w)?;
    let ws = all.iter().find(|x| x["id"] == o["workspace"] && x["id"].is_string()).ok_or("gone")?;
    let program = agents(&preferences).into_iter().find(|p| same(&p["name"], o["agent"].as_str().unwrap_or("Claude Code"))).ok_or("no-agent")?;
    let role = match o["role"].as_str().filter(|r| !r.trim().is_empty()) {
        Some(name) => Some(preferences["rolePresets"].as_array().into_iter().flatten()
            .find(|r| same(&r["name"], name) && (r["workspaceId"].is_null() || r["workspaceId"] == ws["id"])).ok_or("no-role")?["id"].clone()),
        None => None,
    };
    wake(w, ws["id"].as_str().unwrap_or_default())?;
    let (id, name) = card(w, ws, &preferences, &program, o["name"].as_str().unwrap_or_default())?;
    let place = ws["id"].as_str().unwrap_or_default();
    if let Some(role) = role {
        assign(w, place, &id, &role)?;
    }
    if let Some(task) = o["task"].as_str().map(str::trim).filter(|t| !t.is_empty()) { deliver(w, &id, task)?; }
    Ok(json!({ "id": id, "name": name }))
}

/// Own (BUGS #674): a terminal card running `command` in workspace `ws` of this computer (an AI's own sign-in).
pub fn run_in(w: &Wiring, ws: &str, name: &str, command: &str) -> Result<(), String> {
    let all = workspaces(w)?;
    let ws = all.iter().find(|x| x["id"] == ws).ok_or("gone")?;
    card(w, ws, &w.preferences(), &json!({ "name": name, "command": command, "agentType": "genericShell" }), name).map(drop)
}

/// A terminal card of `program` made in `ws`: its id and name.
fn card(w: &Wiring, ws: &Value, preferences: &Value, program: &Value, name: &str) -> Result<(String, String), String> {
    let wanted: String = Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or(program["name"].as_str().unwrap_or("Terminal")).chars().take(60).collect();
    // The names of a workspace's terminals are how agents call each other: a taken one gets a number.
    let taken = |n: &str| terminals(ws).any(|(_, t)| same(&t["name"], n));
    let name = std::iter::once(wanted.clone()).chain((2..).map(|i| format!("{wanted} {i}"))).find(|n| !taken(n)).unwrap_or(wanted);
    let id = ork_core::random_uuid();
    let size = &preferences["defaultTerminalSize"];
    let (width, height) = (size["width"].as_f64().unwrap_or(800.0), size["height"].as_f64().unwrap_or(500.0));
    let (x, y) = beside(ws);
    let now = ork_store::iso_now();
    let node = json!({ "id": id, "frame": { "x": x, "y": y, "width": width, "height": height }, "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": now, "lastModifiedAt": now,
        "zIndex": ws["nodes"].as_array().into_iter().flatten().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1,
        "content": { "kind": "terminal", "terminal": { "id": id, "name": name, "agentType": program["agentType"], "command": program["command"], "shellPath": null, "workingDirectory": ws["workingDirectory"],
            "fontSize": preferences["defaultTerminalFontSize"].as_f64().unwrap_or(13.0), "status": "idle", "exitCode": null, "isUnloaded": false, "scrollbackFile": format!("{id}.scrollback"),
            "scrollbackLineCount": 0, "color": program["color"].as_str().unwrap_or("#007AFF"), // BUGS #670: opened by another, it starts in manual mode.
            "isManager": false, "assignedRoleId": null, "monitorWithOmbro": true, "icon": program["icon"], "fontFamily": null, "themeId": null, "inheritsWorkspaceEnvironment": true, "wslConfig": null } } });
    changed(w, ws["id"].as_str().unwrap_or_default(), "node.create", vec![node])?;
    Ok((id, name))
}

/// Where a new card goes: at the right of what stands furthest right, on the same line.
fn beside(ws: &Value) -> (f64, f64) {
    let n = |v: &Value| v.as_f64().unwrap_or(0.0);
    ws["nodes"].as_array().into_iter().flatten().map(|c| &c["frame"]).filter(|f| f.is_object())
        .map(|f| (n(&f["x"]) + n(&f["width"]) + 40.0, n(&f["y"]))).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_lines_are_the_ones_with_words_and_a_new_card_is_beside_the_others() {
        assert_eq!(tail("um\n\n────\ndois  \n│ │\ntrês\n", 2), ["dois", "três"]);
        assert_eq!(beside(&json!({ "nodes": [{ "frame": { "x": 0, "y": 5, "width": 100 } }, { "frame": { "x": 200, "y": 30, "width": 50 } }] })), (290.0, 30.0));
        assert_eq!(beside(&json!({ "nodes": [] })), (0.0, 0.0));
        assert_eq!(agents(&json!({ "agentPresets": [{ "name": "Codex" }, { "name": "X", "isActive": false }, {}] })).len(), 1);
    }
}
