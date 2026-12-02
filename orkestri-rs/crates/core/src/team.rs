//! Direct graph semantics (team.cjs). Never infer permission from a name, band or shared floor.
//! Note-to-note links grant nothing; a note-to-note connect asks with callerId "" plus noteRoots/noteTarget.
use crate::reply;
use serde_json::{Map, Value, json};

const TYPES: [&str; 3] = ["teamReach", "resolveAgentName", "resolveNoteName"];
fn ok_str(v: Option<&Value>) -> Option<&str> { v?.as_str().filter(|s| !s.is_empty() && crate::utf16_len(s) <= 4096) }
fn fail(kind: &str) -> Value { reply(false, json!({ "error": format!("Orkestri graph: {kind}"), "errorKind": kind })) }

/// Insertion-ordered id -> row. ponytail: linear lookups, fine for canvas sizes (<= 10000 rows).
type Index<'a> = Vec<(&'a str, &'a Value)>;
fn get<'a>(m: &Index<'a>, id: &str) -> Option<&'a Value> { m.iter().find(|r| r.0 == id).map(|r| r.1) }
type Links<'a> = Vec<(&'a str, Vec<&'a str>)>;
fn set<'a, 'b>(m: &'b Links<'a>, id: &str) -> Option<&'b Vec<&'a str>> { m.iter().find(|r| r.0 == id).map(|r| &r.1) }
fn add<'a>(m: &mut Links<'a>, id: &str, v: &'a str) { if let Some(s) = m.iter_mut().find(|r| r.0 == id) && !s.1.contains(&v) { s.1.push(v) } }

struct Graph<'a> { terminals: Index<'a>, notes: Index<'a>, portals: Index<'a>, edges: Links<'a>, bands: Vec<Value>, chain: bool, note_links: Links<'a>, portal_links: Links<'a> }

fn arr<'a>(g: &'a Value, k: &str) -> &'a [Value] { g.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) }
fn index<'a>(rows: &'a [Value], fields: &[&str]) -> Result<Index<'a>, &'static str> {
    let mut m: Index<'a> = vec![];
    for row in rows {
        let id = ok_str(row.get("id")).ok_or("invalid-graph")?;
        if !fields.iter().all(|k| row[*k].is_string()) || m.iter().any(|r| r.0 == id) { return Err("invalid-graph"); }
        m.push((id, row));
    }
    Ok(m)
}
fn links<'a>(terminals: &Index<'a>, rows: &'a [Value], field: &str, targets: &Index<'a>) -> Result<Links<'a>, &'static str> {
    let mut m: Links<'a> = terminals.iter().map(|t| (t.0, vec![])).collect();
    // Own (owner report 2026-12-02, BUGS #475): a link to a card that is no note or portal of this canvas is skipped;
    // it refused the whole graph, and with it every link of the workspace.
    for row in rows {
        let t = row.get("terminalId").and_then(Value::as_str).filter(|t| get(terminals, t).is_some());
        let x = row.get(field).and_then(Value::as_str).and_then(|x| targets.iter().find(|r| r.0 == x));
        if let (Some(t), Some(x)) = (t, x) { add(&mut m, t, x.0); }
    }
    Ok(m)
}
fn graph(p: &Value) -> Result<Graph<'_>, &'static str> {
    let chain = p.get("noteTarget").is_some();
    let caller_ok = ok_str(p.get("callerId")).is_some() || (chain && p.get("callerId") == Some(&json!("")));
    if !p.is_object() || ok_str(p.get("workspaceId")).is_none() || !caller_ok || !p.get("graph").is_some_and(|g| g.is_object() || g.is_array()) { return Err("invalid-graph"); }
    let g = &p["graph"];
    if !crate::nullish(g.get("workspaceId")) && g.get("workspaceId") != p.get("workspaceId") { return Err("workspace-mismatch"); }
    for k in ["terminals", "connections", "notes", "noteLinks", "noteToNote", "portals", "portalLinks", "portalToPortal", "noteStacks", "crossWorkspacePeers", "bands"] {
        if g.get(k).is_some_and(|v| !v.as_array().is_some_and(|a| a.len() <= 10000)) { return Err("invalid-graph"); }
    }
    let arr = |k: &str| arr(g, k);
    if !g["terminals"].is_array() || !g["connections"].is_array() { return Err("invalid-graph"); }
    if !arr("crossWorkspacePeers").is_empty() { return Err("unsupported-cross-workspace"); }
    if !arr("noteStacks").is_empty() || !arr("portalToPortal").is_empty() || (p.get("noteRoots").is_some() && !chain) { return Err("unsupported-linked-content"); }
    let terminals = index(arr("terminals"), &["name"])?;
    let notes = index(arr("notes"), &["name"])?;
    let portals = index(arr("portals"), &["name", "summary"])?;
    let caller = p["callerId"].as_str().unwrap_or("");
    if !chain && get(&terminals, caller).is_none() { return Err("unknown-caller"); }
    let mut edges: Links = terminals.iter().map(|t| (t.0, vec![])).collect();
    for pair in arr("connections") {
        let pair = pair.as_array().filter(|a| a.len() == 2).ok_or("invalid-connection")?;
        let (a, b) = (pair[0].as_str().unwrap_or("\0"), pair[1].as_str().unwrap_or("\0"));
        let (Some(_), Some(_)) = (get(&terminals, a), get(&terminals, b)) else { return Err("invalid-connection") };
        let (a, b) = (terminals.iter().find(|t| t.0 == a).unwrap().0, terminals.iter().find(|t| t.0 == b).unwrap().0);
        if a != b { add(&mut edges, a, b); add(&mut edges, b, a); }
    }
    for n in &notes { if !n.1["locked"].is_boolean() { return Err("invalid-note"); } }
    for pair in arr("noteToNote") {
        let ok = pair.as_array().filter(|a| a.len() == 2).is_some_and(|a| a.iter().all(|x| x.as_str().is_some_and(|x| get(&notes, x).is_some())));
        if !ok { return Err("invalid-note-link"); }
    }
    let mut bands = vec![];
    for b in arr("bands") {
        let members = b.get("memberTerminalIds").and_then(Value::as_array);
        if !b["name"].is_string() || !members.is_some_and(|m| m.iter().all(|id| id.as_str().is_some_and(|id| get(&terminals, id).is_some()))) { return Err("invalid-band"); }
        let mut unique: Vec<&Value> = vec![];
        for id in members.unwrap() { if !unique.contains(&id) { unique.push(id) } }
        bands.push(json!({ "name": b["name"], "withCaller": members.unwrap().contains(&json!(caller)), "memberIds": unique }));
    }
    let note_links = links(&terminals, arr("noteLinks"), "noteId", &notes)?;
    let portal_links = links(&terminals, arr("portalLinks"), "portalId", &portals)?;
    Ok(Graph { terminals, notes, portals, edges, bands, chain, note_links, portal_links })
}

pub fn handle(ty: &str, p: &Value) -> Option<Value> {
    if !TYPES.contains(&ty) { return None; }
    let g = match graph(p) { Ok(g) => g, Err(e) => return Some(fail(e)) };
    let caller = p["callerId"].as_str().unwrap_or("");
    if ty != "teamReach" {
        let Some(name) = ok_str(p.get("name")).filter(|n| !crate::jtrim(n).is_empty()) else { return Some(fail("invalid-name")) };
        let key = crate::jtrim(name).to_lowercase();
        let rows: Vec<&(&str, &Value)> = (if ty == "resolveAgentName" { &g.terminals } else { &g.notes }).iter().filter(|r| crate::jtrim(r.1["name"].as_str().unwrap()).to_lowercase() == key).collect();
        let found = (rows.len() == 1).then(|| rows[0]);
        if ty == "resolveNoteName" {
            let Some(own) = set(&g.note_links, caller) else { return Some(fail("invalid-graph")) };
            return Some(reply(true, json!({ "noteId": found.map(|r| r.0), "accessible": found.is_some_and(|r| own.contains(&r.0)) })));
        }
        // Resolution is not authorization: the host checks the stored connection before delivering an ask.
        return Some(reply(true, json!({ "terminalId": found.map(|r| r.0), "workspaceId": found.map(|_| p["workspaceId"].clone()), "displayName": found.map(|r| r.1["name"].clone()),
            "isCrossWorkspace": false, "duplicateCount": if rows.len() > 1 { rows.len() } else { 0 } })));
    }
    let mut team = Map::new();
    for (id, _) in &g.terminals {
        team.insert(id.to_string(), json!({
            "peers": set(&g.edges, id).unwrap(),
            "notes": set(&g.note_links, id).unwrap().iter().map(|n| { let note = get(&g.notes, n).unwrap(); json!({ "name": note["name"], "locked": note["locked"], "depth": 0 }) }).collect::<Vec<_>>(),
            "portals": set(&g.portal_links, id).unwrap().iter().map(|n| { let portal = get(&g.portals, n).unwrap(); json!({ "name": portal["name"], "summary": portal["summary"], "linked": [] }) }).collect::<Vec<_>>(),
        }));
    }
    // Empty for the caller-less chain check.
    let own = |m: &Links| -> Vec<String> { set(m, caller).map(|v| v.iter().map(|s| s.to_string()).collect()).unwrap_or_default() };
    let mut reply_v = json!({ "team": team, "callerNotes": own(&g.note_links).iter().map(|id| json!({ "id": id, "depth": 0 })).collect::<Vec<_>>(),
        "reachableNoteIds": own(&g.note_links), "reachablePortalIds": own(&g.portal_links), "reachableStacks": [], "farPeers": [], "callerAddress": null,
        "connectedTerminalIds": own(&g.edges), "bands": g.bands });
    if g.chain {
        // Only self-evident refusals; upstream's own chain limits are not known here, so nothing else is refused.
        let roots = p.get("noteRoots").and_then(Value::as_array);
        let known = |v: &Value| v.as_str().is_some_and(|id| get(&g.notes, id).is_some());
        if !roots.is_some_and(|r| !r.is_empty() && r.iter().all(known)) || !p.get("noteTarget").is_some_and(known) {
            reply_v["noteChainError"] = json!("Orkestri: note not found on this canvas");
        } else if roots.unwrap().contains(&p["noteTarget"]) {
            reply_v["noteChainError"] = json!("Orkestri: a note cannot be linked to itself");
        }
    }
    Some(reply(true, reply_v))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn payload() -> Value { json!({ "workspaceId": "w", "callerId": "a", "graph": { "workspaceId": "w", "terminals": [{ "id": "a", "name": "Alice" }, { "id": "b", "name": "Bob" }, { "id": "c", "name": "Carol" }], "connections": [["a", "b"], ["b", "c"]], "notes": [], "noteLinks": [], "portals": [], "portalLinks": [], "bands": [] } }) }
    fn reach(p: &Value) -> Value { handle("teamReach", p).unwrap() }

    #[test]
    fn direct_edges_only() {
        let mut p = payload();
        assert_eq!(reach(&p)["result"]["connectedTerminalIds"], json!(["b"]));
        p["callerId"] = json!("c");
        assert_eq!(reach(&p)["result"]["connectedTerminalIds"], json!(["b"]));
        p["graph"]["connections"] = json!([]);
        assert_eq!(reach(&p)["result"]["connectedTerminalIds"], json!([]));
    }

    #[test]
    fn name_resolution_is_unique_and_known() {
        let mut p = payload();
        p["name"] = json!(" bob ");
        assert_eq!(handle("resolveAgentName", &p).unwrap()["result"], json!({ "terminalId": "b", "workspaceId": "w", "displayName": "Bob", "isCrossWorkspace": false, "duplicateCount": 0 }));
        p["name"] = json!("b");
        assert_eq!(handle("resolveAgentName", &p).unwrap()["result"]["terminalId"], Value::Null);
        p["name"] = json!("Bob");
        p["graph"]["terminals"].as_array_mut().unwrap().push(json!({ "id": "d", "name": "BOB" }));
        assert_eq!(handle("resolveAgentName", &p).unwrap()["result"]["terminalId"], Value::Null);
        assert_eq!(handle("resolveAgentName", &p).unwrap()["result"]["duplicateCount"], 2);
    }

    #[test]
    fn band_alone_grants_nothing() {
        let mut p = payload();
        p["graph"]["bands"] = json!([{ "id": "band", "name": "Group", "memberTerminalIds": ["a", "c"] }]);
        assert_eq!(reach(&p)["result"]["connectedTerminalIds"], json!(["b"]));
        p["graph"]["connections"].as_array_mut().unwrap().push(json!(["a", "c"]));
        assert_eq!(reach(&p)["result"]["connectedTerminalIds"], json!(["b", "c"]));
    }

    #[test]
    fn notes_use_caller_links_and_malformed_refuse() {
        let mut p = payload();
        p["graph"]["notes"] = json!([{ "id": "n", "name": "Plan", "locked": false }]);
        p["name"] = json!("Plan");
        assert_eq!(handle("resolveNoteName", &p).unwrap()["result"], json!({ "noteId": "n", "accessible": false }));
        p["graph"]["noteLinks"] = json!([{ "terminalId": "a", "noteId": "n" }]);
        assert_eq!(handle("resolveNoteName", &p).unwrap()["result"], json!({ "noteId": "n", "accessible": true }));
        p["graph"]["connections"].as_array_mut().unwrap().push(json!(["a", "foreign"]));
        assert_eq!(reach(&p)["ok"], false);
        p["graph"]["connections"] = json!([]);
        p["graph"]["crossWorkspacePeers"] = json!([{}]);
        assert_eq!(reach(&p)["result"]["errorKind"], "unsupported-cross-workspace");
        p["graph"]["crossWorkspacePeers"] = json!([]);
        p["callerId"] = json!("foreign");
        assert_eq!(reach(&p)["ok"], false);
        assert!(handle("unrelated", &p).is_none());
    }

    #[test]
    fn a_link_to_no_note_keeps_the_rest() {
        // BUGS #475: a link to a Fichário (no note) refused every link of the workspace.
        let mut p = payload();
        p["graph"]["notes"] = json!([{ "id": "n", "name": "Plan", "locked": false }]);
        p["graph"]["noteLinks"] = json!([{ "terminalId": "a", "noteId": "stack" }, { "terminalId": "a", "noteId": "n" }]);
        let r = reach(&p);
        assert_eq!([&r["result"]["connectedTerminalIds"], &r["result"]["reachableNoteIds"]], [&json!(["b"]), &json!(["n"])]);
    }

    #[test]
    fn note_to_note_connect_check() {
        let mut p = payload();
        p["graph"]["notes"] = json!([{ "id": "n1", "name": "One", "locked": false }, { "id": "n2", "name": "Two", "locked": false }, { "id": "n3", "name": "Three", "locked": true }]);
        p["graph"]["noteLinks"] = json!([{ "terminalId": "a", "noteId": "n1" }]);
        p["graph"]["noteToNote"] = json!([["n1", "n3"]]);
        let mut check = p.clone();
        check["callerId"] = json!("");
        check["noteRoots"] = json!(["n1"]);
        check["noteTarget"] = json!("n2");
        let r = reach(&check);
        assert_eq!(r["ok"], true);
        for k in ["callerNotes", "reachableNoteIds", "reachablePortalIds", "reachableStacks", "farPeers", "connectedTerminalIds", "bands"] { assert!(r["result"][k].is_array(), "{k}"); }
        assert!(r["result"]["team"].is_object());
        assert!(r["result"].get("noteChainError").is_none());
        let with = |k: &str, v: Value| { let mut c = check.clone(); c[k] = v; reach(&c)["result"]["noteChainError"].as_str().unwrap_or("").to_string() };
        assert!(with("noteTarget", json!("n1")).contains("itself"));
        assert!(with("noteTarget", json!("missing")).contains("not found"));
        assert!(with("noteRoots", json!([])).contains("not found"));
        let ordinary = reach(&p)["result"].clone();
        assert_eq!(ordinary["reachableNoteIds"], json!(["n1"]));
        assert_eq!(ordinary["team"]["a"]["notes"], json!([{ "name": "One", "locked": false, "depth": 0 }]));
        let mut c = p.clone(); c["callerId"] = json!("");
        assert_eq!(reach(&c)["ok"], false);
        let mut c = p.clone(); c["noteRoots"] = json!(["n1"]);
        assert_eq!(reach(&c)["ok"], false);
        let mut c = p.clone(); c["graph"]["noteToNote"] = json!([["n1", "nope"]]);
        assert_eq!(reach(&c)["ok"], false);
    }
}
