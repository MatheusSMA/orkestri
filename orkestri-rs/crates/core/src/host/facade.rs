//! What the desktop tells the core and what it answers to it (core-host/facade.cjs): boot state, the core's
//! queries about the canvas answered from the stores, its events carried out, and the bridge methods of the core.
//! Who may reach whom is decided here from the stored connections; a terminal id is never taken as proof.
use ork_os::NoWindow;
use super::Desktop;
use super::management::Management;
use super::supervisor::{CoreError, Supervisor};
use crate::b64_decode;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A terminal card's terminal: a native terminal's, or (own, owner request 2026-11-20, BUGS #97) an extension's terminal
/// in a window card (`appWindow` with `terminal: true`; its id is the card's): linked, listed, asked as any terminal.
pub fn terminal_of(node: &Value) -> Option<&Value> {
    node.pointer("/content/terminal/_0").filter(|v| v.is_object())
        .or_else(|| node.pointer("/content/appWindow/_0").filter(|a| a["terminal"] == true && a["id"].is_string()))
}
pub fn note_of(node: &Value) -> Option<&Value> { node.pointer("/content/stickyNote/_0").filter(|v| v.is_object()) }
// The name an agent uses for a note is its file name without the extension.
fn note_name(note: &Value) -> String {
    let file = crate::win_basename(note["fileName"].as_str().unwrap_or("")).to_string();
    match file.rfind('.') { Some(at) if at > 0 => file[..at].to_string(), _ => file }
}
/// The name of a note for the agents and the composer: its file name without the extension, or, for a file the app
/// named by an id, the first words written in it, as the note shows it (Own, owner request 2026-11-19: never an id).
pub fn note_label(d: &dyn Desktop, workspace_id: &str, note: &Value) -> String {
    let stem = note_name(note);
    let id_like = stem.len() == 36 && stem.chars().filter(|c| *c == '-').count() == 4 && stem.chars().all(|c| c == '-' || c.is_ascii_hexdigit());
    if !id_like { return stem; }
    let text = d.read_note(workspace_id, note["fileName"].as_str().unwrap_or("")).unwrap_or_default();
    first_words(&text).unwrap_or(stem)
}
/// The first line with words of a note's text, its markdown marks taken off, 60 characters at most.
pub fn first_words(text: &str) -> Option<String> {
    text.lines().map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', ' ']).trim_start_matches("[ ]").trim_start_matches("[x]").trim())
        .find(|l| !l.is_empty()).map(|l| l.chars().take(60).collect::<String>().trim_end().to_owned())
}
/// Names made distinct, in order: a name met again gets " (2)", " (3)"... (the suffix terminal.rs `free_name` gives a new
/// card), never one another of the list already holds; compared as the resolution compares them (trimmed, any case).
/// Own (owner report 58, 2026-11-19): two linked things never share a name, so `orkestri list`/`ask` and the composer's
/// `@` tell each one apart by the same name.
pub fn distinct(names: &[String]) -> Vec<String> {
    let key = |s: &str| s.trim().to_lowercase();
    let mut used: Vec<String> = vec![];
    names.iter().map(|n| {
        let (mut name, mut k) = (n.clone(), 2);
        while used.contains(&key(&name)) || (name != *n && names.iter().any(|o| key(o) == key(&name))) {
            name = format!("{} ({k})", n.trim_end());
            k += 1;
        }
        used.push(key(&name));
        name
    }).collect()
}
/// The workspace's terminals by id, each with its distinct name (`distinct`, in the order of the cards).
pub fn terminal_names(w: &Value) -> HashMap<String, String> {
    let ts: Vec<&Value> = list(w, "nodes").iter().filter_map(terminal_of).collect();
    let names = distinct(&ts.iter().map(|t| t["name"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>());
    ts.iter().zip(names).map(|(t, n)| (t["id"].as_str().unwrap_or("").to_string(), n)).collect()
}
/// The workspace's notes by card id, each with its distinct name (`note_label`, then `distinct`).
fn note_names(d: &dyn Desktop, w: &Value) -> HashMap<String, String> {
    let ws = w["id"].as_str().unwrap_or("");
    let ns: Vec<&Value> = list(w, "nodes").iter().filter(|n| note_of(n).is_some()).collect();
    let names = distinct(&ns.iter().map(|n| note_label(d, ws, note_of(n).unwrap())).collect::<Vec<_>>());
    ns.iter().zip(names).map(|(n, name)| (n["id"].as_str().unwrap_or("").to_string(), name)).collect()
}
/// The workspace's portals by card id, each with its distinct name.
fn portal_names(w: &Value) -> HashMap<String, String> {
    let ps: Vec<&Value> = list(w, "nodes").iter().filter(|n| portal_of(n).is_some()).collect();
    let names = distinct(&ps.iter().map(|n| portal_name(portal_of(n).unwrap()).as_str().unwrap_or("").to_string()).collect::<Vec<_>>());
    ps.iter().zip(names).map(|(n, name)| (n["id"].as_str().unwrap_or("").to_string(), name)).collect()
}
fn named(names: &HashMap<String, String>, id: &Value) -> String { names.get(id.as_str().unwrap_or("")).cloned().unwrap_or_default() }
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] { v[k].as_array().map(Vec::as_slice).unwrap_or(&[]) }
fn documents(d: &dyn Desktop) -> Vec<Value> { d.workspaces().into_iter().filter(|w| w["readOnly"] != true).map(|w| w["workspace"].clone()).collect() }

pub fn registry(d: &dyn Desktop) -> Value {
    let all = documents(d);
    json!({
        "workspaces": all.iter().map(|w| { let names = terminal_names(w); json!({ "id": w["id"], "terminals": list(w, "nodes").iter().filter_map(terminal_of)
            .map(|t| json!({ "id": t["id"], "name": named(&names, &t["id"]), "monitorWithOmbro": t["monitorWithOmbro"] == true, "isManager": t["isManager"] == true })).collect::<Vec<_>>() }) }).collect::<Vec<_>>(),
        "notes": all.iter().flat_map(|w| { let names = note_names(d, w); list(w, "nodes").iter().filter_map(|n| note_of(n).map(|note| json!({ "id": n["id"], "fileName": note["fileName"], "displayName": named(&names, &n["id"]) }))).collect::<Vec<_>>() }).collect::<Vec<_>>(),
        "portals": [],
    })
}
/// Own (owner request 2026-11-20, BUGS #125): the agent types of the profile's terminals (agentType, else the program of
/// the command): the usage service reads and asks only for these agents, and for those whose CLI ran here.
fn agents(d: &dyn Desktop) -> Vec<String> {
    let kinds: std::collections::BTreeSet<String> = documents(d).iter().flat_map(|w| list(w, "nodes").iter().filter_map(terminal_of)
        .filter_map(|t| t["agentType"].as_str().filter(|k| *k != "genericShell").map(Value::from).unwrap_or_else(|| super::management::agent_of(t["command"].as_str().unwrap_or(""))).as_str().map(str::to_owned))
        .collect::<Vec<_>>()).filter(|k| k != "genericShell" && k != "extension").collect();
    kinds.into_iter().collect()
}
pub fn boot_frames(d: &dyn Desktop) -> Vec<Value> {
    let p = d.preferences();
    vec![json!({ "type": "registryUpdate", "payload": registry(d) }),
        json!({ "type": "config", "payload": { "memoryLimitEnabled": p["memoryLimitEnabled"] == true, "memoryLimitMB": p["memoryLimitMB"], "showNonMaestroAttentionBadges": p["showNonMaestroAttentionBadges"] == true } }),
        json!({ "type": "agentUsageConfigure", "payload": { "enabled": p["agentUsageEnabled"] == true, "providers": if p["agentUsageProviders"].is_null() { json!({}) } else { p["agentUsageProviders"].clone() }, "agents": agents(d) } }),
        json!({ "type": "setFocusedTerminal", "payload": { "terminalId": null } }),
        json!({ "type": "setRemotelyViewedTerminals", "payload": { "terminalIds": [] } })]
}
/// Call after any change of workspaces, nodes or connections: the core's registry follows the stores.
pub fn sync(sup: &Supervisor, d: &dyn Desktop) {
    let frames = boot_frames(d);
    let usage = |f: &[Value]| f.iter().find(|f| f["type"] == "agentUsageConfigure").cloned();
    let old = sup.set_boot(frames.clone());
    let configure = usage(&frames).filter(|now| usage(&old).as_ref() != Some(now));
    if sup.state() == "ready" {
        let _ = sup.send("registryUpdate", frames[0]["payload"].clone(), None);
        // A terminal of another agent came or went: the usage service follows (BUGS #125).
        if let Some(c) = configure { let _ = sup.send("agentUsageConfigure", c["payload"].clone(), None); }
    }
}
/// The terminal id a link end names. Links name the card (node) id; a card the Rust app made before 2026-11-18 had a
/// terminal id of its own, so the end is read through its card.
fn terminal_id(w: &Value, end: &Value) -> Value {
    list(w, "nodes").iter().find(|n| n["id"] == *end).and_then(terminal_of).map_or_else(|| end.clone(), |t| t["id"].clone())
}
fn portal_of(node: &Value) -> Option<&Value> { node.pointer("/content/portal/_0").filter(|v| v.is_object()) }
// The name an agent sees for a portal: its name, else its address.
fn portal_name(p: &Value) -> Value { p["name"].as_str().filter(|n| !n.is_empty()).or(p["url"].as_str()).unwrap_or_default().into() }
/// The canvas of a workspace as the core's graph routes read it.
pub fn graph_of(d: &dyn Desktop, w: &Value) -> Value {
    let t = |end: &Value| terminal_id(w, end);
    let (terminals, notes, portals) = (terminal_names(w), note_names(d, w), portal_names(w));
    json!({ "workspaceId": w["id"],
        "terminals": list(w, "nodes").iter().filter_map(terminal_of).map(|t| json!({ "id": t["id"], "name": named(&terminals, &t["id"]) })).collect::<Vec<_>>(),
        "connections": list(w, "connections").iter().map(|l| json!([t(&l["terminalIdA"]), t(&l["terminalIdB"])])).collect::<Vec<_>>(),
        "notes": list(w, "nodes").iter().filter_map(|n| note_of(n).map(|note| json!({ "id": n["id"], "name": named(&notes, &n["id"]), "locked": note["isContentLocked"] == true }))).collect::<Vec<_>>(),
        // Own (owner report 2026-12-02, BUGS #475): a link to a Fichário reaches the notes in it.
        "noteLinks": list(w, "noteConnections").iter().flat_map(|l| {
            let stack = list(w, "nodes").iter().find(|n| n["id"] == l["noteNodeId"]).and_then(|n| n.pointer("/content/noteStack/_0/memberNodeIds")).and_then(Value::as_array).cloned();
            stack.unwrap_or_else(|| vec![l["noteNodeId"].clone()]).into_iter().map(|id| json!({ "terminalId": t(&l["terminalId"]), "noteId": id })).collect::<Vec<_>>()
        }).collect::<Vec<_>>(),
        // Own (owner request 2026-11-18): the portals linked to a terminal are part of its team, as team.cjs reads them.
        "portals": list(w, "nodes").iter().filter_map(|n| portal_of(n).map(|p| json!({ "id": n["id"], "name": named(&portals, &n["id"]), "summary": p["url"].as_str().unwrap_or_default() }))).collect::<Vec<_>>(),
        "portalLinks": list(w, "portalConnections").iter().map(|l| json!({ "terminalId": t(&l["terminalId"]), "portalId": l["portalNodeId"] })).collect::<Vec<_>>() })
}

/// Own (owner report 52, 2026-11-19): one link of a terminal to anything else on the canvas (`terminalLinks`: a card, a
/// group, a drawing or a region), as `list` names it and `see` shows it. `area` is where it is on the canvas.
pub struct Link { pub id: Value, pub name: String, pub kind: &'static str, pub target: Option<Value>, pub area: [f64; 4] }

fn frame(n: &Value) -> [f64; 4] {
    let f = |p: &str| n.pointer(p).and_then(Value::as_f64).unwrap_or(0.0);
    [f("/frame/0/0"), f("/frame/0/1"), f("/frame/1/0"), f("/frame/1/1")]
}
fn drawing_frame(d: &Value) -> [f64; 4] {
    let f = |p: &str| d.pointer(p).and_then(Value::as_f64).unwrap_or(0.0);
    [f("/origin/0"), f("/origin/1"), f("/size/0"), f("/size/1")]
}
fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool { a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3] }
fn union(frames: impl Iterator<Item = [f64; 4]>) -> [f64; 4] {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for f in frames { lo = [lo[0].min(f[0]), lo[1].min(f[1])]; hi = [hi[0].max(f[0] + f[2]), hi[1].max(f[1] + f[3])]; }
    if lo[0] > hi[0] { [0.0; 4] } else { [lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]] }
}
/// Own (BUGS #194, #201): the list cards an agent linked to them reads and writes whole (`orkestri card`), and the word
/// that names one without a name of its own.
// Own (owner request 2026-11-25, BUGS #262): the image flow too (its direction, size, count an agent can set).
// Own (owner request 2026-11-30): the Esboço card (a native Excalidraw), its elements Excalidraw's own JSON.
const LIST_CARDS: [(&str, &str); 7] = [("sketch", "Esboço"), ("uptime", "Uptime"), ("tasks", "Tarefas"), ("checklist", "Checklist"), ("calendar", "Calendário"), ("apiClient", "Cliente de API"), ("imageFlow", "Fluxo de imagens")];

/// The kind of a card for the agents, and the words that name it.
fn kind_of(n: &Value) -> (&'static str, String) {
    let c = |k: &str| n.pointer(&format!("/content/{k}/_0"));
    let s = |v: Option<&Value>, k: &str| v.and_then(|v| v[k].as_str()).unwrap_or("").to_string();
    if let Some(t) = c("textBlock") { return ("text", first_words(t["text"].as_str().unwrap_or("")).unwrap_or_else(|| "Texto".into())); }
    if c("fileTree").is_some() { let root = s(c("fileTree"), "rootPath"); return ("fileTree", crate::win_basename(&root).to_string()); }
    if c("file").is_some() { return ("file", s(c("file"), "displayName")); }
    // Own (owner request 2026-11-25, BUGS #296): the pictures a terminal opened one after another, in one album.
    if c("album").is_some() { return ("album", Some(s(c("album"), "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| "Álbum".into())); }
    if let Some(t) = terminal_of(n) { return ("terminal", t["name"].as_str().unwrap_or("").to_string()); }
    if let Some(p) = portal_of(n) { return ("portal", portal_name(p).as_str().unwrap_or("").to_string()); }
    for k in ["band", "noteStack"] { if c(k).is_some() { return ("card", s(c(k), "name")); } }
    // Own (owner request 2026-11-20, BUGS #116): a drawing board, drawn with `orkestri draw`.
    if c(crate::board::KIND).is_some() { return ("board", s(c(crate::board::KIND), "name")); }
    // Own (owner request 2026-11-24, BUGS #194, #201): the list cards, read and written with `orkestri card`.
    for (k, word) in LIST_CARDS { if c(k).is_some() { return (k, Some(s(c(k), "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| word.to_string())); } }
    // Own (owner report 2026-11-24, BUGS #235: they showed as "Item"): the other cards of the round, by their name or kind.
    // Own (BUGS #261, #262): the phone and Git cards answer `see` with what drives them; an old Diff card is the Git card.
    for (k, kind, word) in [("device", "device", "Celular"), ("git", "git", "Git"), ("diff", "git", "Git"), ("bot", "card", "Bot")] {
        if c(k).is_some() { return (kind, Some(s(c(k), "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| word.to_string())); }
    }
    // Own (BUGS #66): a program's window in a card (VSCodium), driven with `orkestri code`.
    if c("appWindow").is_some() { return ("app", s(c("appWindow"), "name")); }
    // Own (owner request 2026-11-26): the Docker card, driven with `orkestri code` (its extension's controller).
    if c("docker").is_some() { return ("app", Some(s(c("docker"), "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| "Docker".into())); }
    // Own (owner verdict 2026-11-26): a remote computer (the SSH card), driven with `orkestri code` too.
    // Own (owner request 2026-11-27, BUGS #377): the music card, driven with `orkestri code` (Spotify).
    if c("music").is_some() { return ("app", Some(s(c("music"), "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| "Música".into())); }
    if c("ssh").is_some() { return ("app", Some(s(c("ssh"), "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| "SSH".into())); }
    // Own (owner request 2026-11-19, BUGS #75): a notebook cell, driven with `orkestri cell`.
    if let Some(f) = crate::cells::fields(n) { return ("cell", s(Some(f), "name")); }
    // Own (owner request 2026-11-20, BUGS #110): a block of a service (an n8n node), driven with `orkestri code`.
    if let Some(b) = crate::cells::block(n) { return ("block", s(Some(b), "name")); }
    if note_of(n).is_some() { return ("note", note_name(note_of(n).unwrap())); }
    ("card", String::new())
}
/// Own (owner request 2026-11-30): what an Esboço holds, an element a line (id, type, place, size, text, colours).
fn describe_sketch(f: &Value) -> String {
    let els = list(f, "elements");
    let n = |e: &Value, k: &str| e[k].as_f64().map_or("0".to_string(), |v| format!("{}", (v * 10.0).round() / 10.0));
    let lines: Vec<String> = els.iter().take(300).map(|e| {
        let mut line = format!("{} {} at {},{} size {}x{}", e["id"].as_str().unwrap_or("?"), e["type"].as_str().unwrap_or("?"), n(e, "x"), n(e, "y"), n(e, "width"), n(e, "height"));
        if let Some(t) = e["text"].as_str() { line += &format!(" text {}", json!(t)); }
        if let Some(c) = e["containerId"].as_str() { line += &format!(" in {c}"); }
        for (k, word) in [("strokeColor", "stroke"), ("backgroundColor", "fill")] {
            if let Some(v) = e[k].as_str().filter(|v| *v != "transparent") { line += &format!(" {word} {v}"); }
        }
        line
    }).collect();
    let more = els.len().saturating_sub(300);
    format!("sketch of {} elements (Excalidraw JSON: `card read` prints it, `card write` replaces `elements`){}{}{}", els.len(), if lines.is_empty() { "" } else { "\n" }, lines.join("\n"), if more > 0 { format!("\n… {more} more") } else { String::new() })
}
fn describe_node(n: &Value) -> String { let (kind, name) = kind_of(n); format!("{kind}: {name}") }
/// The name a card goes by for the agents: a terminal's, a note's or a portal's distinct name, else its own words.
fn card_name(n: &Value, terminals: &HashMap<String, String>, notes: &HashMap<String, String>, portals: &HashMap<String, String>) -> String {
    match terminal_of(n) {
        Some(t) => named(terminals, &t["id"]),
        None if note_of(n).is_some() => named(notes, &n["id"]),
        None if portal_of(n).is_some() => named(portals, &n["id"]),
        None => kind_of(n).1,
    }
}
/// Own (owner request 2026-11-19, BUGS #61): the cards of the groups terminal `terminal` is linked to. A linked group is
/// reached as a whole: `ask "<group>"` reaches each of its terminals, and its terminals, notes and portals answer to their
/// own names as if each were linked.
fn group_members<'a>(w: &'a Value, terminal: &Value) -> Vec<&'a Value> {
    let groups: Vec<&Value> = list(w, "terminalLinks").iter().filter(|l| l["targetId"].is_string() && terminal_id(w, &l["terminalId"]) == *terminal).map(|l| &l["targetId"]).collect();
    list(w, "nodes").iter().filter(|n| groups.contains(&&n["groupId"])).collect()
}
/// The link that joins terminals `a` and `b` through a group (BUGS #61): one is linked to a group the other is in.
fn group_link(w: &Value, a: &Value, b: &Value) -> Option<Value> {
    let holds = |group: &Value, t: &Value| list(w, "nodes").iter().any(|n| n["groupId"] == *group && terminal_of(n).is_some_and(|x| x["id"] == *t));
    list(w, "terminalLinks").iter().filter(|l| l["targetId"].is_string()).find(|l| {
        let from = terminal_id(w, &l["terminalId"]);
        (from == *a && holds(&l["targetId"], b)) || (from == *b && holds(&l["targetId"], a))
    }).map(|l| l["id"].clone())
}
/// A few lines of a text for `see` of a group: the first (or last) `n` lines with words, each 160 characters at most.
fn some_lines(text: &str, n: usize, last: bool) -> Vec<String> {
    let mut lines: Vec<String> = text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).map(|l| l.chars().take(160).collect()).collect();
    if last { lines.drain(..lines.len().saturating_sub(n)); } else { lines.truncate(n); }
    lines
}
/// The generic links of a terminal (`terminalLinks` of the workspace), each named as `list` shows it.
pub fn links_of(w: &Value, terminal: &Value) -> Vec<Link> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    let links = list(w, "terminalLinks").iter().filter(|l| terminal_id(w, &l["terminalId"]) == *terminal).filter_map(|l| {
        let target = l.get("targetId").filter(|t| t.is_string()).cloned();
        let node = target.as_ref().and_then(|t| list(w, "nodes").iter().find(|n| n["id"] == *t));
        let group = target.as_ref().and_then(|t| list(w, "groups").iter().find(|g| g["id"] == *t));
        let drawing = target.as_ref().and_then(|t| list(w, "drawings").iter().find(|d| d["id"] == *t));
        let r = &l["region"];
        // Own (BUGS #75): a cell by the name `orkestri cell` resolves (`cells::names`).
        let (kind, name, area): (&'static str, String, [f64; 4]) = if let Some(n) = node { let (k, name) = kind_of(n); (k, if k == "cell" { cell_name(w, n) } else { name }, frame(n)) }
            else if let Some(g) = group { ("group", g["name"].as_str().unwrap_or("").to_string(), union(list(w, "nodes").iter().filter(|n| n["groupId"] == g["id"]).map(frame))) }
            else if let Some(d) = drawing { ("drawing", String::new(), drawing_frame(d)) }
            else if r.is_object() { ("region", String::new(), [r["x"].as_f64()?, r["y"].as_f64()?, r["width"].as_f64()?, r["height"].as_f64()?]) }
            else { return None };
        // A thing without words of its own is named by its kind and its rank among the links of that kind.
        let n = { let c = count.entry(kind).or_default(); *c += 1; *c };
        let fallback = match kind { "region" => "Área", "drawing" => "Desenho", "group" => "Grupo", "text" => "Texto", _ => "Item" };
        let (given, own) = (l["name"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_string), Some(name).filter(|s| !s.trim().is_empty()));
        // A group goes by its own name as the canvas shows it now (BUGS #61); the link keeps the name it had when made.
        let name = if kind == "group" { own.or(given) } else { given.or(own) }.unwrap_or_else(|| format!("{fallback} {n}"));
        Some(Link { id: l["id"].clone(), name, kind, target, area })
    }).collect::<Vec<Link>>();
    let names = distinct(&links.iter().map(|l| l.name.clone()).collect::<Vec<_>>());
    links.into_iter().zip(names).map(|(l, name)| Link { name, ..l }).collect()
}
/// Own (owner request 2026-11-19, BUGS #75): the name of a notebook cell for the agents.
fn cell_name(w: &Value, n: &Value) -> String {
    crate::cells::names(w).into_iter().find(|(id, _)| n["id"] == id.as_str()).map(|(_, name)| name).unwrap_or_default()
}
/// The notebook cells terminal `terminal` reaches, as (name, card id): each one linked to it or in a group linked to it,
/// and every cell of their pipelines.
fn cells_of(w: &Value, terminal: &Value) -> Vec<(String, String)> {
    let mut ids: Vec<String> = links_of(w, terminal).into_iter().filter(|l| l.kind == "cell").filter_map(|l| l.target.and_then(|t| t.as_str().map(str::to_string)))
        .chain(group_members(w, terminal).into_iter().filter(|n| crate::cells::fields(n).is_some()).map(|n| n["id"].as_str().unwrap_or("").to_string())).collect();
    for id in ids.clone() { ids.extend(crate::cells::chain_of(w, &id)); }
    crate::cells::names(w).into_iter().filter(|(id, _)| ids.contains(id)).map(|(id, name)| (name, id)).collect()
}

/// Own (owner request 2026-12-17, BUGS #600): the notebooks terminal `terminal` is linked to (a pipeline of more than one
/// cell, reached through any of its cells), each once, as (name, cell ids in run order): "Notebook", "Notebook 2"...
/// `@`, `list` and `see` name the notebook, not each of its cells.
fn notebooks_of(w: &Value, terminal: &Value) -> Vec<(String, Vec<String>)> {
    let mut chains: Vec<Vec<String>> = vec![];
    for l in links_of(w, terminal).into_iter().filter(|l| l.kind == "cell") {
        let chain = crate::cells::chain_of(w, l.target.as_ref().and_then(Value::as_str).unwrap_or(""));
        if chain.len() > 1 && !chains.contains(&chain) { chains.push(chain); }
    }
    chains.into_iter().enumerate().map(|(i, c)| (if i == 0 { "Notebook".to_string() } else { format!("Notebook {}", i + 1) }, c)).collect()
}

/// What an agent reads of cell `id` of `w` (`see`, `cell read`): its place in its pipeline, code and outputs; a picture of
/// it as a PNG file.
fn describe_cell(w: &Value, id: &str, name: &str) -> String {
    let chain = crate::cells::chain_of(w, id);
    let place = chain.iter().position(|c| c == id).map(|i| (i + 1, chain.len()));
    let fields = list(w, "nodes").iter().find(|n| n["id"] == id).and_then(crate::cells::fields).cloned().unwrap_or_default();
    crate::cells::describe(name, &fields, place, Some((&std::env::temp_dir().join("orkestri-shots"), id)))
}

/// Own (owner request 2026-11-20, BUGS #115): a file a card shows as a picture, by its extension.
pub fn is_picture(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, e)| ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"].contains(&e.to_ascii_lowercase().as_str()))
}
/// The pixel size of a PNG, GIF, BMP or JPEG picture from the start of its file.
pub fn picture_size(b: &[u8]) -> Option<(u32, u32)> {
    let at = |i: usize, n: usize| b.get(i..i + n);
    let be16 = |i| at(i, 2).map(|x| u16::from_be_bytes([x[0], x[1]]) as u32);
    let le16 = |i| at(i, 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as u32);
    let be32 = |i| at(i, 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let le32 = |i| at(i, 4).map(|x| i32::from_le_bytes([x[0], x[1], x[2], x[3]]).unsigned_abs());
    if b.starts_with(b"\x89PNG\r\n\x1a\n") { return Some((be32(16)?, be32(20)?)); }
    if b.starts_with(b"GIF8") { return Some((le16(6)?, le16(8)?)); }
    if b.starts_with(b"BM") { return Some((le32(18)?, le32(22)?)); }
    // JPEG: the segments up to the first frame header (SOFn), which holds height then width.
    let mut i = 2;
    while b.starts_with(&[0xFF, 0xD8]) && b.get(i) == Some(&0xFF) {
        let marker = *b.get(i + 1)?;
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) { return Some((be16(i + 7)?, be16(i + 5)?)); }
        i += 2 + be16(i + 2)? as usize;
    }
    None
}
/// The first `limit` bytes of a file.
fn head(path: &str, limit: u64) -> Vec<u8> {
    use std::io::Read;
    let mut bytes = vec![];
    let _ = std::fs::File::open(path).and_then(|f| f.take(limit).read_to_end(&mut bytes));
    bytes
}
/// What `see` shows of a file card's file: its path, then a picture's size (agents read a picture by its path), a
/// text's text (64 KB at most) or the kind and size of anything else.
pub fn describe_file(path: &str) -> String {
    const LIMIT: u64 = 64 * 1024;
    let len = std::fs::metadata(path).map_or(0, |m| m.len());
    let size = if len < 1024 { format!("{len} B") } else { format!("{} KB", len.div_ceil(1024)) };
    if is_picture(path) {
        let pixels = picture_size(&head(path, 1 << 18)).map_or(String::new(), |(w, h)| format!(" {w}x{h},"));
        return format!("{path}\nimage{pixels} {size}");
    }
    let bytes = head(path, LIMIT);
    // A cut at the limit may split the last character: the text up to it.
    let text = match std::str::from_utf8(&bytes) { Ok(t) => Some(t), Err(e) if e.error_len().is_none() => std::str::from_utf8(&bytes[..e.valid_up_to()]).ok(), _ => None };
    match text.filter(|t| !t.contains('\0')) {
        Some(t) if len > LIMIT => format!("{path}\n{t}\n… {} more bytes: read the file", len - t.len() as u64),
        Some(t) => format!("{path}\n{t}"),
        None => format!("{path}\n{} file, {size}", path.rsplit_once('.').map_or("binary", |(_, e)| e)),
    }
}
/// The nearest free place right of the card `terminal` of `w` for a card of `size`, as notes and cells are placed.
/// Own (BUGS #393): the window apps of the installed, enabled extensions: (`<extension>/<app>`, its name); own (BUGS
/// #396): and the page apps, whose key is `page:` and the page's file address.
fn window_apps() -> Vec<(String, String)> {
    let root = std::path::PathBuf::from(std::env::var_os("ORKESTRI_PROFILE").unwrap_or_default()).join("extensions");
    let state: Value = std::fs::read_to_string(root.join("state.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut out = vec![];
    for dir in std::fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()) {
        let Some(m) = std::fs::read_to_string(dir.join("orkestri-extension.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
        let Some(ext) = m["id"].as_str().filter(|id| dir.file_name().is_some_and(|f| f == *id)) else { continue };
        if state["disabled"].as_array().is_some_and(|d| d.iter().any(|x| x == ext)) { continue; }
        for a in m["contributes"]["apps"].as_array().into_iter().flatten().filter(|a| a["window"] == true) {
            out.push((format!("{ext}/{}", a["id"].as_str().unwrap_or_default()), a["name"].as_str().unwrap_or_default().to_owned()));
        }
        for a in m["contributes"]["apps"].as_array().into_iter().flatten() {
            if let Some(page) = a["page"].as_str() {
                out.push((format!("page:file:///{}", dir.join(page).to_string_lossy().replace('\\', "/")), a["name"].as_str().unwrap_or_default().to_owned()));
            }
        }
    }
    out
}

fn beside(w: &Value, terminal: &Value, size: (f64, f64)) -> Value {
    let rect = |n: &Value| { let g = |i: usize, j: usize| n["frame"][i][j].as_f64().unwrap_or(0.0); json!({ "x": g(0, 0), "y": g(0, 1), "width": g(1, 0), "height": g(1, 1) }) };
    let placed = crate::geometry::handle_geometry("placeNode", &json!({ "workspaceId": w["id"], "placement": "freeSpace", "direction": "right",
        "occupiedFrames": list(w, "nodes").iter().map(rect).collect::<Vec<_>>(), "connectedSiblingFrames": [], "terminalFrame": rect(terminal),
        "fallbackFrame": rect(terminal), "size": { "width": size.0, "height": size.1 }, "offset": { "x": terminal["frame"][1][0].as_f64().unwrap_or(0.0) + 40.0, "y": 0 } }));
    placed["result"]["frame"].clone()
}

/// How long a message waits for its target's program to take input (an agent CLI may take a while to boot).
pub const READY_LIMIT: std::time::Duration = std::time::Duration::from_secs(90);
/// Own (BUGS #498): the longest a message's Enter waits for the target to show the text and go quiet.
pub const ENTER_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Own (BUGS #527): whether `now`, against the screen `before` a message was typed, shows it typed: its last characters
/// (wrapping and padding aside), or one more paste placeholder (Codex's "[Pasted Content N chars]", Claude Code's
/// "[Pasted text #N]").
fn landed(before: &str, now: &str, text: &str) -> bool {
    let bare = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let (before, now) = (bare(before), bare(now));
    let tail: String = { let b = bare(text); b.chars().rev().take(24).collect::<Vec<_>>().into_iter().rev().collect() };
    let more = |needle: &str| !needle.is_empty() && now.matches(needle).count() > before.matches(needle).count();
    more(&tail) || more("[PastedContent") || more("[Pastedtext#")
}

pub struct Facade { sup: Supervisor, d: Arc<dyn Desktop>, data_dir: String, management: Option<Arc<Management>>, deletions: Mutex<HashMap<String, Value>>, typing: Mutex<HashMap<String, Arc<Mutex<()>>>> }

impl Facade {
    /// `management` answers the local management routes of the CLI; without it they are "not available".
    pub fn new(sup: Supervisor, d: Arc<dyn Desktop>, data_dir: &str, management: Option<Arc<Management>>) -> Arc<Facade> {
        Arc::new(Facade { sup, d, data_dir: data_dir.into(), management, deletions: Mutex::default(), typing: Mutex::default() })
    }
    pub fn sync(&self) { sync(&self.sup, &*self.d) }
    /// Call after a change of preferences: the core's configuration (memory limit, usage) follows them.
    pub fn sync_settings(&self) {
        let frames = boot_frames(&*self.d);
        self.sup.set_boot(frames.clone());
        if self.sup.state() == "ready" { for f in frames.iter().filter(|f| f["type"] == "config" || f["type"] == "agentUsageConfigure") { let _ = self.sup.send(f["type"].as_str().unwrap(), f["payload"].clone(), None); } }
    }
    fn locate(&self, terminal_id: &Value) -> Option<(Value, Value)> {
        let id = terminal_id.as_str().map(str::to_lowercase).unwrap_or_else(|| terminal_id.to_string());
        documents(&*self.d).into_iter().find_map(|w| list(&w, "nodes").iter().filter_map(terminal_of).find(|t| t["id"].as_str().is_some_and(|i| i.to_lowercase() == id)).cloned().map(|t| (w.clone(), t)))
    }
    /// Own (owner request 2026-11-20, BUGS #113): terminal `from` reached `to` (a card, or a link's own id) through what
    /// links them (`see`, a note, `portal`, `code`, `cell`): the canvas lights those links for a moment.
    fn used(&self, w: &Value, from: &Value, to: &Value) {
        self.d.emit("core.transferActive", json!({ "workspaceId": w["id"], "from": from, "to": to, "active": true, "pulse": true }));
    }
    fn ask(&self, ty: &str, w: &Value, caller: &Value, extra: Value) -> Result<Value, CoreError> {
        let mut p = json!({ "workspaceId": w["id"], "callerId": caller, "graph": graph_of(&*self.d, w) });
        for (k, v) in extra.as_object().unwrap() { p[k] = v.clone(); }
        self.sup.request(ty, p)
    }

    /// What `orkestri list` shows terminal `terminal_id`: everything linked to it, by the names the agents use. The
    /// composer's `@` lists it (owner report 58, 2026-11-19).
    pub fn reachable(&self, terminal_id: &str) -> Result<Value, CoreError> {
        self.list_reachable(&json!({ "fromTerminalId": terminal_id }))
    }

    // --- queries of the core ---
    fn list_reachable(&self, p: &Value) -> Result<Value, CoreError> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Ok(json!({ "outcome": "noWorkspace" })) };
        let reach = self.ask("teamReach", &w, &t["id"], json!({}))?;
        let (names, note_names, portal_names) = (terminal_names(&w), note_names(&*self.d, &w), portal_names(&w));
        let describe = |i: &Value| json!({ "id": i["id"], "name": named(&names, &i["id"]), "agentType": if i["agentType"].is_null() { json!("genericShell") } else { i["agentType"].clone() },
            "role": i["assignedRoleId"], "running": self.d.is_running(i["id"].as_str().unwrap_or("")), "command": if i["command"].is_null() { json!("") } else { i["command"].clone() } });
        let peers = list(&reach, "connectedTerminalIds");
        let (notebooks, mut shown) = (notebooks_of(&w, &t["id"]), Vec::<String>::new());
        let notes = list(&reach, "reachableNoteIds");
        let portals = list(&reach, "reachablePortalIds");
        Ok(json!({ "outcome": "ok", "self": describe(&t),
            "terminals": list(&w, "nodes").iter().filter_map(terminal_of).filter(|i| peers.contains(&i["id"])).map(describe).collect::<Vec<_>>(),
            "notes": list(&w, "nodes").iter().filter(|n| note_of(n).is_some() && notes.contains(&n["id"])).map(|n| { let name = named(&note_names, &n["id"]); json!({ "id": n["id"], "name": name, "displayName": name }) }).collect::<Vec<_>>(),
            "portals": list(&w, "nodes").iter().filter(|n| portals.contains(&n["id"])).filter_map(|n| portal_of(n).map(|p| json!({ "id": n["id"], "name": named(&portal_names, &n["id"]), "url": p["url"] }))).collect::<Vec<_>>(),
            "links": links_of(&w, &t["id"]).into_iter().filter_map(|l| {
                // BUGS #600: a cell of a notebook is the notebook, listed once with its cells.
                let chain = crate::cells::chain_of(&w, l.target.as_ref().and_then(Value::as_str).unwrap_or(""));
                if l.kind == "cell" && chain.len() > 1 {
                    let (name, _) = notebooks.iter().find(|(_, c)| *c == chain)?;
                    if shown.contains(name) { return None; }
                    shown.push(name.clone());
                    let cells = crate::cells::names(&w);
                    let members: Vec<Value> = chain.iter().filter_map(|id| cells.iter().find(|(c, _)| c == id).map(|(_, n)| json!(n))).collect();
                    return Some(json!({ "id": l.id, "name": name, "kind": "notebook", "target": l.target, "members": members }));
                }
                let mut row = json!({ "id": l.id, "name": l.name, "kind": l.kind, "target": l.target });
                // Own (BUGS #61): a group's cards, by the names that reach them.
                if l.kind == "group" { row["members"] = list(&w, "nodes").iter().filter(|n| Some(&n["groupId"]) == l.target.as_ref()).map(|n| card_name(n, &names, &note_names, &portal_names)).collect(); }
                // Own (BUGS #110): a block with the blocks of its chain, in run order.
                let blocks = crate::cells::block_chain_of(&w, l.target.as_ref().and_then(Value::as_str).unwrap_or(""));
                if l.kind == "block" && blocks.len() > 1 {
                    row["members"] = blocks.iter().filter_map(|id| list(&w, "nodes").iter().find(|n| n["id"] == id.as_str()).map(|n| json!(kind_of(n).1))).collect();
                }
                // Own (BUGS #115): a file with its path, where the agent reads it.
                if l.kind == "file" { row["path"] = json!(self.d.attached_path(w["id"].as_str().unwrap_or(""), l.target.as_ref().and_then(Value::as_str).unwrap_or(""))); }
                Some(row)
            }).collect::<Vec<_>>(),
            "noteStacks": [], "farPeers": [], "callerAddress": null, "bands": [] }))
    }

    /// Own (owner report 52, 2026-11-19): `orkestri see "Name"`: what an agent sees of anything linked to it, as short text
    /// (a picture's path where the thing is visual). Names are matched without case, as `list` prints them.
    fn see(&self, p: &Value) -> Result<String, String> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let ws = w["id"].as_str().unwrap_or("").to_string();
        let name = p["target"].as_str().unwrap_or("").trim().to_lowercase();
        let listed = self.list_reachable(&json!({ "fromTerminalId": t["id"] })).map_err(|e| e.message)?;
        let is = |s: &str| s.trim().to_lowercase() == name;
        let (terminals, notes, portals) = (terminal_names(&w), note_names(&*self.d, &w), portal_names(&w));
        let members = group_members(&w, &t["id"]);
        // A terminal, note or portal linked to the caller, or one in a group linked to it (BUGS #61), by its name.
        let card = list(&w, "nodes").iter().find(|n| {
            let id = terminal_of(n).map_or(&n["id"], |x| &x["id"]);
            ["terminals", "notes", "portals"].iter().any(|k| list(&listed, k).iter().any(|i| i["id"] == *id && i["name"].as_str().is_some_and(is)))
                || (members.iter().any(|m| m["id"] == n["id"]) && ["terminal", "note", "portal"].contains(&kind_of(n).0) && is(&card_name(n, &terminals, &notes, &portals)))
        });
        if let Some(n) = card {
            self.used(&w, &t["id"], &n["id"]);
            if let Some(x) = terminal_of(n) { return Ok(self.d.visible_text(x["id"].as_str().unwrap_or(""), 40)); }
            if let Some(x) = note_of(n) { return Ok(self.d.read_note(&ws, x["fileName"].as_str().unwrap_or("")).unwrap_or_default()); }
            if portal_of(n).is_some() { return self.d.portal_op(&ws, n["id"].as_str().unwrap_or(""), "see", &[]); }
        }
        // Own (BUGS #75): a cell linked to the caller, or in the pipeline of one.
        if let Some((name, id)) = cells_of(&w, &t["id"]).into_iter().find(|(n, _)| is(n)) { self.used(&w, &t["id"], &json!(id)); return Ok(describe_cell(&w, &id, &name)); }
        // BUGS #600: a notebook, every cell of it in run order.
        if let Some((_, chain)) = notebooks_of(&w, &t["id"]).into_iter().find(|(n, _)| is(n)) {
            let names = crate::cells::names(&w);
            self.used(&w, &t["id"], &json!(chain[0]));
            return Ok(chain.iter().map(|id| describe_cell(&w, id, &names.iter().find(|(c, _)| c == id).map(|(_, n)| n.clone()).unwrap_or_default())).collect::<Vec<_>>().join("\n\n"));
        }
        let Some(link) = links_of(&w, &t["id"]).into_iter().find(|l| is(&l.name)) else { return Err(format!("Nothing named {} is linked to you; run orkestri list", json!(p["target"]))) };
        self.used(&w, &t["id"], &link.id);
        let picture = |f: [f64; 4]| match self.d.canvas_picture(&ws, f) { Ok(path) => format!("picture: {path}"), Err(e) => format!("(no picture: {e})") };
        let node = list(&w, "nodes").iter().find(|n| Some(&n["id"]) == link.target.as_ref()).cloned().unwrap_or(Value::Null);
        let c = |k: &str| node.pointer(&format!("/content/{k}/_0")).cloned().unwrap_or(Value::Null);
        Ok(match link.kind {
            "text" => c("textBlock")["text"].as_str().unwrap_or("").to_string(),
            "fileTree" => {
                let root = c("fileTree")["currentPath"].as_str().or(c("fileTree")["rootPath"].as_str()).unwrap_or("").to_string();
                let mut entries: Vec<String> = std::fs::read_dir(&root).map_err(|e| format!("{root}: {e}"))?.flatten()
                    .map(|e| format!("{}{}", e.file_name().to_string_lossy(), if e.path().is_dir() { "/" } else { "" })).collect();
                entries.sort();
                let more = entries.len().saturating_sub(200);
                entries.truncate(200);
                format!("{root}\n{}{}", entries.join("\n"), if more > 0 { format!("\n… {more} more") } else { String::new() })
            }
            // Own (owner report 2026-11-25, BUGS #261): a phone card: its device and how an agent drives it (adb, which
            // Orkestri does not wrap); a card with no device takes the lone one adb sees.
            "device" => {
                let serial = c("device")["serial"].as_str().unwrap_or("").to_string();
                let sdk = ["ANDROID_SDK_ROOT", "ANDROID_HOME"].iter().filter_map(|k| std::env::var(k).ok())
                    // The person's own folder too: the app runs with its profile's USERPROFILE (BUGS #216).
                    .chain(std::env::var("USERPROFILE").ok().into_iter().chain(std::env::var("USERNAME").ok().map(|u| format!("{}\\Users\\{u}", std::env::var("SystemDrive").unwrap_or("C:".into())))).map(|h| format!("{h}\\AppData\\Local\\Android\\Sdk")))
                    .find(|r| std::path::Path::new(r).join("platform-tools").join("adb.exe").is_file());
                let (adb, emulator) = match &sdk {
                    Some(s) => (format!("{s}\\platform-tools\\adb.exe"), format!("{s}\\emulator\\emulator.exe")),
                    None => ("adb".into(), "emulator".into()),
                };
                let shown = if serial.is_empty() { "no device chosen yet".to_string() } else { format!("device {serial}") };
                // Own (owner request 2026-11-25, BUGS #263): the phone's screen as a picture, as the card shows it.
                let screen = (!serial.is_empty()).then(|| {
                    let o = std::process::Command::new(&adb).args(["-s", &serial, "exec-out", "screencap", "-p"]).no_window().stdin(std::process::Stdio::null()).output().ok()?;
                    let png = o.stdout;
                    if !png.starts_with(b"\x89PNG") { return None; }
                    let dir = std::env::temp_dir().join("orkestri-shots");
                    std::fs::create_dir_all(&dir).ok()?;
                    let path = dir.join(format!("phone-{}.png", crate::now_ms()));
                    std::fs::write(&path, png).ok()?;
                    Some(path.to_string_lossy().into_owned())
                }).flatten().map_or_else(|| if serial.is_empty() { String::new() } else { "\n(no picture: the device does not answer)".into() }, |p| format!("\npicture: {p}"));
                format!("phone card: {shown}{screen}\nadb: {adb}\nStart an emulator headless (its screen shows in the card, which takes it when it is the only device): \"{emulator}\" -list-avds, then \"{emulator}\" -avd <name> -no-window -no-audio -gpu host\nThen drive it with adb{}: install -r app.apk, shell am start -n <pkg>/<activity>, shell input tap|text|keyevent, exec-out screencap -p > shot.png", if serial.is_empty() { String::new() } else { format!(" -s {serial}") })
            }
            // Own (owner request 2026-11-25, BUGS #262): the Git card: its repository (the workspace's folder), branch, sync and
            // changed files, as the card shows them; the agent runs git there itself.
            "git" => {
                let own = ["git", "diff"].iter().find_map(|k| c(k)["dir"].as_str().filter(|d| !d.is_empty()).map(str::to_string));
                let dir = own.unwrap_or_else(|| w["workingDirectory"].as_str().unwrap_or("").to_string());
                let git = |args: &[&str]| -> Option<String> {
                    let o = std::process::Command::new("git").args(args).current_dir(&dir).no_window().stdin(std::process::Stdio::null()).output().ok()?;
                    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim_end().to_string())
                };
                match git(&["status", "--porcelain=v1", "-b"]).filter(|_| !dir.is_empty()) {
                    None => format!("git card: {} is not a Git repository", if dir.is_empty() { "this workspace has no folder and" } else { dir.as_str() }),
                    Some(status) => {
                        let last = git(&["log", "-1", "--format=%h %s"]).unwrap_or_default();
                        let mut lines: Vec<&str> = status.lines().collect();
                        let head = if lines.is_empty() { String::new() } else { lines.remove(0).trim_start_matches("## ").to_string() };
                        let more = lines.len().saturating_sub(60);
                        format!("git card: {dir}\nbranch: {head}\nlast commit: {last}\nchanged: {}{}{}\nRun git in that folder (pull, push, commit); the card shows the result.",
                            lines.len(), if lines.is_empty() { String::new() } else { format!("\n{}", lines[..lines.len() - more].join("\n")) }, if more > 0 { format!("\n… {more} more") } else { String::new() })
                    }
                }
            }
            // Own (owner request 2026-11-30): a sketch as the list of its elements.
            "sketch" => describe_sketch(&c("sketch")),
            // Own (BUGS #116): a board as the PNG of its drawing.
            "board" => match c(crate::board::KIND)["svg"].as_str().filter(|s| !s.trim().is_empty()) {
                Some(svg) => format!("picture: {}", self.d.svg_picture(svg)?),
                None => "empty board".into(),
            },
            "file" => match self.d.attached_path(&ws, link.target.as_ref().and_then(Value::as_str).unwrap_or("")) {
                Some(path) => describe_file(&path), // Own (BUGS #115): a picture's size, a text's text
                None => return Err("The file of this card is missing".into()),
            },
            // Own (BUGS #296): an album's pictures, a path and size a line.
            "album" => {
                let images: Vec<String> = c("album")["images"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).map(|p| format!("{p}
  {}", describe_file(p).lines().last().unwrap_or(""))).collect();
                format!("album of {} pictures:
{}", images.len(), images.join("
"))
            }
            // Own (BUGS #61): every card of the group by the name that reaches it, with a few lines of what it holds.
            "group" => {
                let mut out: Vec<String> = list(&w, "nodes").iter().filter(|n| Some(&n["groupId"]) == link.target.as_ref()).map(|n| {
                    let c = |k: &str| n.pointer(&format!("/content/{k}/_0")).cloned().unwrap_or(Value::Null);
                    let (kind, name) = (kind_of(n).0, card_name(n, &terminals, &notes, &portals));
                    let (lines, more) = match kind {
                        // An extension's terminal by its card's id (BUGS #105: Warp in a group showed "(stopped)" and nothing).
                        "terminal" => { let id = terminal_of(n).and_then(|t| t["id"].as_str()).unwrap_or("").to_string(); (some_lines(&self.d.visible_text(&id, 40), 5, true), if self.d.is_running(&id) { "" } else { " (stopped)" }) }
                        "note" => {
                            let text = self.d.read_note(&ws, c("stickyNote")["fileName"].as_str().unwrap_or("")).unwrap_or_default();
                            let mut lines = some_lines(&text, 5, false);
                            if crate::interagent::note_lines(&text).len() > 5 { lines.push(format!("… note read {}", json!(name))); }
                            (lines, "")
                        }
                        "text" => (some_lines(c("textBlock")["text"].as_str().unwrap_or(""), 5, false), ""),
                        "portal" => (vec![c("portal")["url"].as_str().unwrap_or("").to_string()], ""),
                        "fileTree" => (vec![c("fileTree")["rootPath"].as_str().unwrap_or("").to_string()], ""),
                        "file" => (self.d.attached_path(&ws, n["id"].as_str().unwrap_or("")).into_iter().collect(), ""),
                        _ => (vec![], ""),
                    };
                    let body: String = lines.iter().filter(|l| **l != name).map(|l| format!("\n  {l}")).collect();
                    format!("{kind} {}{more}{}{body}", json!(name), if body.is_empty() { "" } else { ":" })
                }).collect();
                out.push(picture(link.area));
                out.join("\n")
            }
            // Visual things: what is in that part of the canvas, and its picture.
            _ => {
                let area = link.area;
                let inside: Vec<String> = list(&w, "nodes").iter().filter(|n| match link.kind {
                    "region" => overlaps(frame(n), area),
                    _ => Some(&n["id"]) == link.target.as_ref(),
                }).map(describe_node).collect();
                let drawn = list(&w, "drawings").iter().filter(|d| overlaps(drawing_frame(d), area)).count();
                let mut out = inside;
                if drawn > 0 { out.push(format!("{drawn} drawing stroke(s)")); }
                out.push(picture(area));
                out.join("\n")
            }
        })
    }
    fn portal_op(&self, p: &Value) -> Result<String, String> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let name = p["target"].as_str().unwrap_or("").trim().to_lowercase();
        let listed = self.list_reachable(&json!({ "fromTerminalId": t["id"] })).map_err(|e| e.message)?;
        let names = portal_names(&w);
        // A linked portal, or one in a group linked to the caller (BUGS #61).
        let portal = list(&listed, "portals").iter().map(|i| i["id"].clone())
            .chain(group_members(&w, &t["id"]).into_iter().filter(|n| portal_of(n).is_some()).map(|n| n["id"].clone()))
            .find(|id| named(&names, id).trim().to_lowercase() == name);
        let Some(portal) = portal else { return Err(format!("No portal named {} is linked to you; run orkestri list", json!(p["target"]))) };
        self.used(&w, &t["id"], &portal);
        self.d.portal_op(w["id"].as_str().unwrap_or(""), portal.as_str().unwrap_or(""), p["op"].as_str().unwrap_or(""), list(p, "args"))
    }
    /// Own (owner request 2026-11-19, BUGS #66): `orkestri code "Card" <op> [args]`: the program of an app card linked to
    /// the caller (or in a group linked to it) answers, through its bridge (VSCodium's). Own (BUGS #83): a portal too, the
    /// card of a web app (n8n), whose program the desktop finds by the card's `app`.
    fn code_op(&self, p: &Value) -> Result<String, String> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let name = p["target"].as_str().unwrap_or("").trim().to_lowercase();
        let listed = self.list_reachable(&json!({ "fromTerminalId": t["id"] })).map_err(|e| e.message)?;
        let names = portal_names(&w);
        // Own (BUGS #97): an extension's terminal (a window card) reached as a terminal is driven alike.
        let app_terminals = list(&listed, "terminals").iter().filter(|i| list(&w, "nodes").iter().any(|n| n["id"] == i["id"] && n.pointer("/content/appWindow").is_some()))
            .map(|i| (i["name"].as_str().unwrap_or("").to_string(), i["id"].clone())).collect::<Vec<_>>();
        // Own (BUGS #110): a linked block reaches every block of its chain, by name.
        let blocks = links_of(&w, &t["id"]).into_iter().filter(|l| l.kind == "block").flat_map(|l| crate::cells::block_chain_of(&w, l.target.as_ref().and_then(Value::as_str).unwrap_or("")))
            .filter_map(|id| list(&w, "nodes").iter().find(|n| n["id"] == id.as_str()).map(|n| (kind_of(n).1, n["id"].clone()))).collect::<Vec<_>>();
        let card = links_of(&w, &t["id"]).into_iter().filter(|l| matches!(l.kind, "app" | "portal" | "terminal")).map(|l| (l.name, l.target.unwrap_or_default())).chain(app_terminals).chain(blocks)
            .chain(group_members(&w, &t["id"]).into_iter().filter(|n| kind_of(n).0 == "app").map(|n| (kind_of(n).1, n["id"].clone())))
            .chain(list(&listed, "portals").iter().map(|i| i["id"].clone()).chain(group_members(&w, &t["id"]).into_iter().filter(|n| portal_of(n).is_some()).map(|n| n["id"].clone()))
                .map(|id| (named(&names, &id), id)))
            .find(|(n, _)| n.trim().to_lowercase() == name);
        let Some((_, card)) = card else { return Err(format!("No app card named {} is linked to you; run orkestri list", json!(p["target"]))) };
        self.used(&w, &t["id"], &card);
        self.d.code_op(w["id"].as_str().unwrap_or(""), card.as_str().unwrap_or(""), p["op"].as_str().unwrap_or(""), list(p, "args"), p["cwd"].as_str().unwrap_or(""))
    }
    /// Own (owner request 2026-11-20, BUGS #115): `orkestri open <path>` (and `orkestri shot`, a picture of the screen):
    /// the file as a card linked to the caller, beside it in free space, stored as a person's drop is (the desktop refers
    /// to the file or copies it as `alwaysCopyAttachments` says; a file of the workspace's media folder is its own copy).
    /// The same path again is the same card: linked to the caller, renamed by `name`, brought to the front, its copy
    /// refreshed. Answers the card's name as `list` shows it.
    /// Own (owner request 2026-12-16, BUGS #566): `mod`: the caller's panel kept on its terminal (`modPanel`, null takes it
    /// away), shown again if the person had put it away.
    fn mod_op(&self, p: &Value) -> Result<String, String> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let ws = w["id"].as_str().unwrap_or("").to_string();
        let panel = p["panel"].clone();
        let row = self.d.workspace(&ws).ok_or("No workspace for this terminal")?;
        self.d.mutate(&ws, &row["generation"], &mut |d| {
            let Some(n) = d["nodes"].as_array_mut().and_then(|n| n.iter_mut().find(|n| terminal_of(n).is_some_and(|x| x["id"] == t["id"]))) else { return };
            let Some(fields) = n.pointer_mut("/content/terminal/_0") else { return };
            fields["modPanel"] = panel.clone();
            fields["modHidden"] = json!(panel.is_null());
        }).map_err(|e| if e == "stale" { "The workspace changed meanwhile; run the command again".to_string() } else { e })?;
        sync(&self.sup, &*self.d);
        self.d.changed(&ws);
        // Own (owner request 2026-12-16, BUGS #578): "os mods criados ficam salvos na responsabilidade, pra não se perder":
        // the panel is kept on the caller's role too (`mods`, by its title), the first one its default (`mod`).
        if let Some(role) = t["assignedRoleId"].as_str().filter(|r| !r.is_empty() && panel.is_object()) {
            let mut roles = self.d.preferences()["rolePresets"].as_array().cloned().unwrap_or_default();
            if let Some(r) = roles.iter_mut().find(|r| r["id"] == role) {
                let name = panel["title"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Painel").to_owned();
                let mut mods = r["mods"].as_array().cloned().unwrap_or_default();
                mods.retain(|m| m["name"] != name.as_str());
                mods.push(json!({ "name": name, "panel": panel }));
                r["mods"] = json!(mods);
                if r["mod"].is_null() {
                    r["mod"] = json!(name);
                }
                self.d.set_preferences(json!({ "rolePresets": roles }));
            }
        }
        Ok(if panel.is_null() { "panel removed".into() } else { "panel shown".into() })
    }

    /// Own (owner request 2026-12-16, BUGS #581): "o próprio terminal conseguir atualizar o prompt dele": the prompt of the
    /// caller's role, answered as it is, or replaced by `prompt` (its AGENTS.md and CLAUDE.md follow; its agent reads them
    /// in its next session).
    fn prompt_op(&self, p: &Value) -> Result<String, String> {
        let Some((_, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let none = "This terminal has no role: give it one in Configurações › Agentes › Responsabilidades";
        let role = t["assignedRoleId"].as_str().filter(|r| !r.is_empty()).ok_or(none)?;
        let mut roles = self.d.preferences()["rolePresets"].as_array().cloned().unwrap_or_default();
        let r = roles.iter_mut().find(|r| r["id"].as_str().is_some_and(|id| id.eq_ignore_ascii_case(role))).ok_or(none)?;
        let Some(text) = p["prompt"].as_str() else { return Ok(r["prompt"].as_str().unwrap_or_default().to_owned()) };
        r["prompt"] = json!(text);
        let name = r["name"].as_str().unwrap_or_default().to_owned();
        self.d.set_preferences(json!({ "rolePresets": roles }));
        Ok(format!("prompt of {name} updated (its AGENTS.md and CLAUDE.md too); it takes effect in your next session"))
    }

    fn open_op(&self, p: &Value) -> Result<String, String> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let ws = w["id"].as_str().unwrap_or("").to_string();
        let shot = p["method"] == "shot";
        let path = if shot { self.d.screen_picture(&ws)? } else { p["target"].as_str().unwrap_or("").to_string() };
        if !std::path::Path::new(&path).is_absolute() || !std::path::Path::new(&path).is_file() { return Err(format!("{path}: not a file")); }
        let name = p["name"].as_str().map(str::trim);
        if name.is_some_and(|n| n.is_empty() || n.chars().count() > 120) { return Err("A card needs a name of 1 to 120 characters".into()); }
        let key = |s: &str| s.replace('/', "\\").to_lowercase();
        let file_card = |n: &&Value| n.pointer("/content/file/_0").is_some_and(Value::is_object);
        let same = list(&w, "nodes").iter().filter(file_card).find(|n| {
            [n["content"]["file"]["_0"]["sourcePath"].as_str().map(str::to_owned), self.d.attached_path(&ws, n["id"].as_str().unwrap_or(""))].iter().flatten().any(|x| key(x) == key(&path))
        });
        // Own (owner request 2026-12-08, BUGS #524): `--name` of a file card already linked to the caller (one it opened, a
        // picture a person pasted) puts the new file in that card, where it is, instead of making another.
        // Own (BUGS #525): so does a picture card the person pinned (`fixed`), for every picture, named or not.
        let linked: Vec<(String, &Value)> = links_of(&w, &t["id"]).into_iter()
            .filter_map(|l| list(&w, "nodes").iter().filter(file_card).find(|n| Some(&n["id"]) == l.target.as_ref()).map(|n| (l.name, n))).collect();
        let into = if shot { None } else {
            name.map(str::to_lowercase).and_then(|m| linked.iter().find(|(l, _)| l.trim().to_lowercase() == m).map(|(_, n)| *n))
                .or_else(|| linked.iter().map(|(_, n)| *n).filter(|n| is_picture(&path) && n["content"]["file"]["_0"]["fixed"] == true).max_by_key(|n| n["lastModifiedAt"].as_str().unwrap_or("").to_owned()))
        }.filter(|n| same.is_none_or(|s| s["id"] != n["id"]));
        let same = if into.is_some() { None } else { same };
        // The card keeps its kind of storage: its own copy in the media folder (a new one, the old stays for undo), or the file.
        let swap = into.map(|n| -> Result<Value, String> {
            let old = self.d.attached_path(&ws, n["id"].as_str().unwrap_or("")).filter(|_| n["content"]["file"]["_0"]["storageMode"]["embedded"].is_object());
            match old.as_deref().and_then(|o| std::path::Path::new(o).parent()) {
                Some(media) if std::path::Path::new(&path).parent() == Some(media) => Ok(json!({ "embedded": { "filename": crate::win_basename(&path) } })),
                Some(media) => {
                    let ext = std::path::Path::new(&path).extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
                    let filename = format!("{}{ext}", crate::random_uuid());
                    std::fs::copy(&path, media.join(&filename)).map_err(|e| e.to_string())?;
                    Ok(json!({ "embedded": { "filename": filename } }))
                }
                None => Ok(json!({ "referenced": { "originalPath": path } })),
            }
        }).transpose()?;
        let terminal = list(&w, "nodes").iter().find(|n| terminal_of(n).is_some_and(|x| x["id"] == t["id"])).cloned().unwrap_or(Value::Null);
        let now = crate::iso(crate::now_ms()).unwrap_or_default();
        let z = list(&w, "nodes").iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0) + 1;
        // Own (owner request 2026-11-25, BUGS #296): a picture this terminal opens while its album, or its last picture
        // (opened within 30 minutes), is linked to it goes into that album: the picture card becomes the album of both.
        if same.is_none() && into.is_none() && !shot && is_picture(&path) {
            let mine: Vec<&Value> = list(&w, "terminalLinks").iter().filter(|l| terminal_id(&w, &l["terminalId"]) == t["id"]).map(|l| &l["targetId"]).collect();
            let since = crate::iso(crate::now_ms() - 30.0 * 60_000.0).unwrap_or_default();
            let linked = || list(&w, "nodes").iter().filter(|n| mine.contains(&&n["id"]));
            let host = linked().find(|n| n.pointer("/content/album/_0").is_some())
                .or_else(|| linked().filter(|n| n.pointer("/content/file/_0/sourcePath").and_then(Value::as_str).is_some_and(is_picture) && n["lastModifiedAt"].as_str().unwrap_or("") >= since.as_str()).max_by_key(|n| n["lastModifiedAt"].as_str().unwrap_or("").to_owned()));
            if let Some(album) = host.and_then(|n| n["id"].as_str()).map(str::to_owned) {
                return self.into_album(&ws, &album, &path, z, &now);
            }
        }
        let id = match (same, into) {
            (None, Some(n)) => n["id"].as_str().unwrap_or("").to_string(),
            (Some(n), _) => {
                let id = n["id"].as_str().unwrap_or("").to_string();
                if n["content"]["file"]["_0"]["storageMode"]["embedded"].is_object()
                    && let Some(copy) = self.d.attached_path(&ws, &id).filter(|c| key(c) != key(&path)) { std::fs::copy(&path, copy).map_err(|e| e.to_string())?; }
                id
            }
            (None, None) => {
                // A picture at its own size, at most 480 by 360.
                let size = picture_size(&head(&path, 1 << 18)).map(|(w, h)| { let (w, h) = (w.max(1) as f64, h.max(1) as f64); let s = (480.0 / w).min(360.0 / h).min(1.0); ((w * s).round().max(40.0), (h * s).round().max(40.0)) })
                    .unwrap_or(if is_picture(&path) { (320.0, 240.0) } else { (260.0, 150.0) });
                let at = beside(&w, &terminal, size);
                let id = crate::random_uuid();
                let node = json!({ "id": id, "frame": { "x": at["x"], "y": at["y"], "width": size.0, "height": size.1 }, "zIndex": z, "isLocked": false, "isRedacted": false,
                    "groupId": null, "createdAt": now, "lastModifiedAt": now, "content": { "kind": "file", "file": { "displayName": name.unwrap_or(crate::win_basename(&path)),
                    "storageMode": { "kind": "referenced", "originalPath": path }, "sourcePath": path } } });
                self.d.create_node(&ws, &node)?;
                id
            }
        };
        let mut tries = 0;
        loop {
            let row = self.d.workspace(&ws).ok_or("No workspace for this terminal")?;
            let doc = &row["workspace"];
            let card = list(doc, "nodes").iter().find(|n| n["id"] == id.as_str()).cloned().ok_or("The card was not made")?;
            let linked = list(doc, "terminalLinks").iter().any(|l| l["targetId"] == id.as_str() && terminal_id(doc, &l["terminalId"]) == t["id"]);
            let link = json!({ "id": crate::random_uuid(), "createdAt": now, "terminalId": terminal["id"], "targetId": id, "ropePoints": super::management::rope(&terminal, &card) });
            let changed = self.d.mutate(&ws, &row["generation"], &mut |d| {
                if let Some(n) = d["nodes"].as_array_mut().and_then(|n| n.iter_mut().find(|n| n["id"] == id.as_str())) {
                    if let Some(name) = name { n["content"]["file"]["_0"]["displayName"] = json!(name); }
                    if let Some(mode) = &swap { (n["content"]["file"]["_0"]["storageMode"], n["content"]["file"]["_0"]["sourcePath"]) = (mode.clone(), json!(path)); }
                    (n["zIndex"], n["lastModifiedAt"]) = (json!(z), json!(now));
                }
                if !linked {
                    if !d["terminalLinks"].is_array() { d["terminalLinks"] = json!([]); }
                    d["terminalLinks"].as_array_mut().unwrap().push(link.clone());
                }
            });
            match changed {
                Err(e) if e == "stale" && tries < 3 => tries += 1,
                other => break other.map_err(|e| if e == "stale" { "The workspace changed meanwhile; run the command again".to_string() } else { e })?,
            }
        }
        sync(&self.sup, &*self.d);
        self.d.changed(&ws);
        let doc = self.d.workspace(&ws).map(|r| r["workspace"].clone()).unwrap_or_default();
        let shown = links_of(&doc, &t["id"]).into_iter().find(|l| l.target.as_ref().and_then(Value::as_str) == Some(id.as_str())).map_or(String::new(), |l| l.name);
        Ok(if shot { format!("opened {}: {path}", json!(shown)) } else { format!("opened {}", json!(shown)) })
    }
    /// Own (owner request 2026-11-29, BUGS #393): `orkestri app "<App>" [file]`: an installed app extension's own window
    /// (GridCraft, PhotoCraft…) in a card beside the caller, linked to it, its program started at once (`autostart`) on
    /// `file` when given; the same app again is that card (on that file). The person watches the agent work in it; the
    /// app's controller answers `orkestri code`.
    fn app_op(&self, p: &Value) -> Result<String, String> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let ws = w["id"].as_str().unwrap_or("").to_string();
        let wanted = p["target"].as_str().unwrap_or("").trim().to_lowercase();
        let apps = window_apps();
        let Some((key, name)) = apps.iter().find(|(k, n)| n.to_lowercase() == wanted || (!k.starts_with("page:") && (k.to_lowercase() == wanted || k.rsplit('/').next() == Some(wanted.as_str())))).cloned() else {
            let names: Vec<&str> = apps.iter().map(|(_, n)| n.as_str()).collect();
            return Err(if names.is_empty() { "No app extension is installed (Loja)".into() } else { format!("No app {wanted:?}; installed: {}", names.join(", ")) });
        };
        let file = p["file"].as_str().filter(|f| !f.is_empty());
        let terminal = list(&w, "nodes").iter().find(|n| terminal_of(n).is_some_and(|x| x["id"] == t["id"])).cloned().unwrap_or(Value::Null);
        let now = crate::iso(crate::now_ms()).unwrap_or_default();
        let z = list(&w, "nodes").iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0) + 1;
        let page = key.strip_prefix("page:");
        let same = list(&w, "nodes").iter().find(|n| match page {
            // A page app's card: a portal on that page.
            Some(url) => n.pointer("/content/portal/_0/url").and_then(Value::as_str).is_some_and(|u| u.starts_with(url)),
            None => n.pointer("/content/appWindow/_0/app").and_then(Value::as_str) == Some(key.as_str()),
        }).and_then(|n| n["id"].as_str()).map(str::to_owned);
        let id = match same {
            Some(id) => id,
            None => {
                let size = if page.is_some() { (1000.0, 680.0) } else { (900.0, 628.0) };
                let at = beside(&w, &terminal, size);
                let id = crate::random_uuid();
                let content = match page {
                    // Own (BUGS #399): the workspace's folder goes along (`files=`), served to the page by its own name.
                    Some(url) => {
                        let files = w["workingDirectory"].as_str().filter(|f| !f.is_empty()).map_or(String::new(), |f| format!("&files=file:///{}/", f.replace('\\', "/").replace(' ', "%20")));
                        json!({ "kind": "portal", "portal": { "id": id, "name": name, "url": format!("{url}?card={id}{files}"), "storageScope": "global", "agentTerminalId": t["id"], "chromeHidden": true } })
                    }
                    // Own (owner 2026-11-29, BUGS #407): an agent's app shows its result only from the start (the person
                    // switches it in the card; `orkestri code "App" view tools` too).
                    None => json!({ "kind": "appWindow", "appWindow": { "app": key, "name": name, "autostart": true, "file": file, "resultView": true } }),
                };
                let node = json!({ "id": id, "frame": { "x": at["x"], "y": at["y"], "width": size.0, "height": size.1 }, "zIndex": z, "isLocked": false, "isRedacted": false,
                    "groupId": null, "createdAt": now, "lastModifiedAt": now, "content": content });
                self.d.create_node(&ws, &node)?;
                id
            }
        };
        let mut tries = 0;
        loop {
            let row = self.d.workspace(&ws).ok_or("No workspace for this terminal")?;
            let doc = &row["workspace"];
            let card = list(doc, "nodes").iter().find(|n| n["id"] == id.as_str()).cloned().ok_or("The card was not made")?;
            // Own (BUGS #396): a page app's card is a portal: linked as portals are (`portalConnections`), so `portal` reaches it.
            let (links, target) = if page.is_some() { ("portalConnections", "portalNodeId") } else { ("terminalLinks", "targetId") };
            let linked = list(doc, links).iter().any(|l| l[target] == id.as_str() && (l["terminalId"] == t["id"] || terminal_id(doc, &l["terminalId"]) == t["id"]));
            let link = json!({ "id": crate::random_uuid(), "createdAt": now, "terminalId": if page.is_some() { t["id"].clone() } else { terminal["id"].clone() }, target: id, "ropePoints": super::management::rope(&terminal, &card) });
            let changed = self.d.mutate(&ws, &row["generation"], &mut |d| {
                if let Some(n) = d["nodes"].as_array_mut().and_then(|n| n.iter_mut().find(|n| n["id"] == id.as_str())) {
                    (n["zIndex"], n["lastModifiedAt"]) = (json!(z), json!(now));
                    // A card already there whose program is closed (Orkestri restarted) starts it again; a running one is
                    // left as it is (the card starts nothing while its program runs).
                    if page.is_none() { n["content"]["appWindow"]["_0"]["autostart"] = json!(true); }
                    // Another file for a card already there: its program starts again on it.
                    if let Some(f) = file && n["content"]["appWindow"]["_0"]["file"] != f {
                        n["content"]["appWindow"]["_0"]["file"] = json!(f);
                        n["content"]["appWindow"]["_0"]["autostart"] = json!(true);
                        n["content"]["appWindow"]["_0"]["restart"] = json!(true);
                    }
                }
                if !linked {
                    if !d[links].is_array() { d[links] = json!([]); }
                    d[links].as_array_mut().unwrap().push(link.clone());
                }
            });
            match changed {
                Err(e) if e == "stale" && tries < 3 => tries += 1,
                other => break other.map_err(|e| if e == "stale" { "The workspace changed meanwhile; run the command again".to_string() } else { e })?,
            }
        }
        sync(&self.sup, &*self.d);
        self.d.changed(&ws);
        Ok(if page.is_some() { format!("opened {} (drive it with `orkestri portal eval {} \"<js>\"` as its manual says)", json!(name), json!(name)) }
            else { format!("opened {} (drive it with `orkestri code {} <op>`)", json!(name), json!(name)) })
    }
    /// Own (BUGS #296): picture `path` into album card `id` (a picture card first becomes the album of its picture), at
    /// the front; at least 480 by 360 so its pictures show.
    fn into_album(&self, ws: &str, id: &str, path: &str, z: i64, now: &str) -> Result<String, String> {
        let mut count = 0;
        for tries in 0.. {
            let row = self.d.workspace(ws).ok_or("No workspace for this terminal")?;
            let changed = self.d.mutate(ws, &row["generation"], &mut |d| {
                let Some(n) = d["nodes"].as_array_mut().and_then(|n| n.iter_mut().find(|n| n["id"] == id)) else { return };
                if n.pointer("/content/album/_0").is_none() {
                    let first = n.pointer("/content/file/_0/sourcePath").cloned().unwrap_or(Value::Null);
                    n["content"] = json!({ "album": { "_0": { "name": "Álbum", "images": [first] } } });
                    let size = |i: usize, least: f64| json!(n["frame"][1][i].as_f64().unwrap_or(0.0).max(least));
                    n["frame"][1] = json!([size(0, 480.0), size(1, 360.0)]);
                }
                let images = n["content"]["album"]["_0"]["images"].as_array_mut().unwrap();
                if !images.iter().any(|i| i == path) { images.push(json!(path)); }
                count = images.len();
                (n["zIndex"], n["lastModifiedAt"]) = (json!(z), json!(now));
            });
            match changed {
                Err(e) if e == "stale" && tries < 3 => continue,
                other => { other.map_err(|e| if e == "stale" { "The workspace changed meanwhile; run the command again".to_string() } else { e })?; break }
            }
        }
        sync(&self.sup, &*self.d);
        self.d.changed(ws);
        Ok(format!("opened in \"Álbum\" ({count} pictures)"))
    }
    /// Own (owner request 2026-11-19, BUGS #75): `orkestri cell new|edit|read|run`: the notebook cells the caller reaches
    /// (`cells_of`). `new` makes a cell beside the caller (under `after`, chained after it), linked to the caller; `run`
    /// is the app's (its kernels), which answers the outputs.
    fn cell_op(&self, p: &Value) -> Result<String, String> {
        if !self.d.cells_on() { return Err("Notebook cells need the Jupyter extension: install or enable it in the store (Loja)".into()); }
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let ws = w["id"].as_str().unwrap_or("").to_string();
        let name = p["target"].as_str().unwrap_or("").trim().to_string();
        // BUGS #600: a notebook's name is its first cell (`run --pipeline Notebook` runs it all).
        let reached: Vec<(String, String)> = cells_of(&w, &t["id"]).into_iter().chain(notebooks_of(&w, &t["id"]).into_iter().map(|(n, c)| (n, c[0].clone()))).collect();
        let find = |n: &str| reached.iter().find(|(m, _)| m.trim().to_lowercase() == n.trim().to_lowercase()).map(|(_, id)| id.clone())
            .ok_or_else(|| format!("No cell named {} is linked to you; run orkestri list", json!(n.trim())))
            .inspect(|id| self.used(&w, &t["id"], &json!(id)));
        let code = p["code"].as_str().unwrap_or("").to_string();
        let now = crate::iso(crate::now_ms()).unwrap_or_default();
        let change = |apply: &mut dyn FnMut(&mut Value)| -> Result<(), String> {
            let row = self.d.workspace(&ws).ok_or("No workspace for this terminal")?;
            self.d.mutate(&ws, &row["generation"], apply).map_err(|e| if e == "stale" { "The workspace changed meanwhile; run the command again".to_string() } else { e })?;
            sync(&self.sup, &*self.d);
            self.d.changed(&ws);
            Ok(())
        };
        match p["op"].as_str().unwrap_or("") {
            "new" => {
                if name.is_empty() || name.chars().count() > 120 { return Err("A cell needs a name of 1 to 120 characters".into()); }
                if crate::cells::names(&w).iter().any(|(_, n)| n.to_lowercase() == name.to_lowercase()) { return Err(format!("There is already a cell named {}", json!(name))); }
                let after = p["after"].as_str().map(&find).transpose()?;
                let node_of = |id: &str| list(&w, "nodes").iter().find(|n| n["id"] == id).cloned().unwrap_or(Value::Null);
                let terminal = list(&w, "nodes").iter().find(|n| terminal_of(n).is_some_and(|x| x["id"] == t["id"])).cloned().unwrap_or(Value::Null);
                // Under the cell it follows (own, BUGS #90: in the middle of a pipeline, between it and the next one, the
                // cells after it moving down: cells::insert_after), else right of the terminal, the nearest free place.
                let inserted = after.as_deref().and_then(|a| crate::cells::insert_after(&w, a, 320.0));
                let rect = |n: &Value| { let g = |i: usize, j: usize| n["frame"][i][j].as_f64().unwrap_or(0.0); json!({ "x": g(0, 0), "y": g(0, 1), "width": g(1, 0), "height": g(1, 1) }) };
                let at = match &inserted {
                    Some(i) => json!({ "x": i.frame.0.round() as i64, "y": i.frame.1.round() as i64, "width": i.frame.2.round() as i64 }),
                    None => {
                        let f = |i: usize, j: usize| terminal["frame"][i][j].as_f64().unwrap_or(0.0);
                        let placed = crate::geometry::handle_geometry("placeNode", &json!({ "workspaceId": ws, "placement": "freeSpace", "direction": "right",
                            "occupiedFrames": list(&w, "nodes").iter().map(rect).collect::<Vec<_>>(), "connectedSiblingFrames": [], "terminalFrame": rect(&terminal),
                            "fallbackFrame": rect(&terminal), "size": { "width": 520, "height": 320 }, "offset": { "x": f(1, 0) + 40.0, "y": 0 } }));
                        placed["result"]["frame"].clone()
                    }
                };
                let id = crate::random_uuid();
                let z = list(&w, "nodes").iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0) + 1;
                let node = json!({ "id": id, "zIndex": z, "isLocked": false, "isRedacted": false, "createdAt": now, "lastModifiedAt": now,
                    "frame": [[at["x"], at["y"]], [at["width"].as_i64().unwrap_or(520), 320]], "content": { crate::cells::KIND: { "_0": { "name": name, "code": code, "outputs": [] } } } });
                let rope = super::management::rope;
                let link = json!({ "id": crate::random_uuid(), "createdAt": now, "terminalId": terminal["id"], "targetId": id, "ropePoints": rope(&terminal, &node) });
                let chained = after.as_deref().map(|a| json!({ "id": crate::random_uuid(), "createdAt": now, "cellNodeIdA": a, "cellNodeIdB": id, "ropePoints": rope(&node_of(a), &node) }));
                change(&mut |d: &mut Value| {
                    if let Some(i) = &inserted {
                        for n in d["nodes"].as_array_mut().into_iter().flatten() {
                            if let Some((_, f)) = i.moved.iter().find(|(m, _)| n["id"] == m.as_str()) {
                                n["frame"] = json!([[f.0.round() as i64, f.1.round() as i64], [f.2.round() as i64, f.3.round() as i64]]);
                            }
                        }
                        let moved = d.clone();
                        for l in d[crate::cells::LINKS].as_array_mut().into_iter().flatten().filter(|l| i.rewired.iter().any(|r| l["id"] == r.as_str())) {
                            let next = list(&moved, "nodes").iter().find(|n| n["id"] == l["cellNodeIdB"]).cloned().unwrap_or(Value::Null);
                            (l["cellNodeIdA"], l["ropePoints"]) = (json!(id), rope(&node, &next));
                        }
                    }
                    if let Some(n) = d["nodes"].as_array_mut() { n.push(node.clone()) }
                    if !d["terminalLinks"].is_array() { d["terminalLinks"] = json!([]); }
                    d["terminalLinks"].as_array_mut().unwrap().push(link.clone());
                    if let Some(c) = &chained {
                        if !d[crate::cells::LINKS].is_array() { d[crate::cells::LINKS] = json!([]); }
                        d[crate::cells::LINKS].as_array_mut().unwrap().push(c.clone());
                    }
                })?;
                Ok(match p["after"].as_str() { Some(a) => format!("created cell {} after {}", json!(name), json!(a.trim())), None => format!("created cell {}", json!(name)) })
            }
            "edit" => {
                let id = find(&name)?;
                change(&mut |d: &mut Value| {
                    if let Some(n) = d["nodes"].as_array_mut().and_then(|n| n.iter_mut().find(|n| n["id"] == id.as_str())) {
                        n["content"][crate::cells::KIND]["_0"]["code"] = json!(code);
                        n["lastModifiedAt"] = json!(now);
                    }
                })?;
                Ok("saved".into())
            }
            "read" => {
                let id = find(&name)?;
                Ok(describe_cell(&w, &id, reached.iter().find(|(_, i)| *i == id).map_or(name.as_str(), |(n, _)| n.as_str())))
            }
            "run" => { let id = find(&name)?; self.d.cell_op(&ws, &id, if p["pipeline"] == true { "pipeline" } else { "run" }) }
            _ => Err("Usage: cell new|edit|run|read \"Cell\" ...".into()),
        }
    }
    /// Own (owner request 2026-11-20, BUGS #116): `orkestri draw "Board" --svg file`: the board of that name the caller
    /// reaches (linked to it, or in a group linked to it) gets the picture; with none, a new board beside the caller,
    /// linked to it. The app checks and rasterises the SVG first: a bad one is refused and nothing changes.
    /// Own (owner request 2026-11-24, BUGS #194, #201): `orkestri card read|write "Card"`: a list card linked to the
    /// caller, its fields as JSON (read), or the fields given replacing its own (write; its kind and name stay).
    fn card_op(&self, p: &Value) -> Result<String, String> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let ws = w["id"].as_str().unwrap_or("").to_string();
        if p["op"] == "create" {
            return self.card_create(&w, &t, p);
        }
        let key = p["target"].as_str().unwrap_or("").trim().to_lowercase();
        let linked = links_of(&w, &t["id"]).into_iter().filter(|l| LIST_CARDS.iter().any(|(k, _)| *k == l.kind)).find(|l| l.name.trim().to_lowercase() == key);
        let Some(link) = linked else { return Err(format!("No card named {} that `card` reads (Tarefas, Checklist, Calendário, Cliente de API, Design, Fluxo de imagens, Esboço) is linked to you; run orkestri list", json!(p["target"]))) };
        let (kind, id) = (link.kind, link.target.unwrap_or(Value::Null));
        let node = list(&w, "nodes").iter().find(|n| n["id"] == id).cloned().unwrap_or(Value::Null);
        let fields = node.pointer(&format!("/content/{kind}/_0")).cloned().unwrap_or(json!({}));
        if p["op"] == "read" {
            return Ok(format!("{kind} {}\n{}", json!(link.name), serde_json::to_string_pretty(&fields).unwrap_or_default()));
        }
        // Own (BUGS #275): rename keeps every other field.
        let rename = (p["op"] == "rename").then(|| p["name"].as_str().unwrap_or("").trim().to_string());
        if rename.as_ref().is_some_and(|n| n.is_empty() || n.chars().count() > 120) { return Err("A name of 1 to 120 characters".into()); }
        let given: Value = match &rename { Some(n) => json!({ "name": n }), None => serde_json::from_str(p["json"].as_str().unwrap_or("")).map_err(|e| format!("Not JSON: {e}"))? };
        let Some(given) = given.as_object().filter(|g| serde_json::to_string(g).map_or(0, |s| s.len()) <= 262_144) else { return Err("Give a JSON object of 256 KB at most (the card's fields, as `card read` prints them)".into()) };
        let now = crate::iso(crate::now_ms()).unwrap_or_default();
        let row = self.d.workspace(&ws).ok_or("No workspace for this terminal")?;
        let apply = |d: &mut Value| {
            if let Some(n) = d["nodes"].as_array_mut().and_then(|n| n.iter_mut().find(|n| n["id"] == id)) {
                let target = &mut n["content"][kind]["_0"];
                if !target.is_object() { *target = json!({}); }
                let name = target["name"].clone();
                let map = target.as_object_mut().unwrap();
                map.extend(given.clone());
                if !name.is_null() && rename.is_none() { map.insert("name".into(), name); }
                n["lastModifiedAt"] = json!(now);
            }
        };
        self.d.mutate(&ws, &row["generation"], &mut |d| apply(d)).map_err(|e| if e == "stale" { "The workspace changed meanwhile; run the command again".to_string() } else { e })?;
        sync(&self.sup, &*self.d);
        self.d.changed(&ws);
        Ok(match &rename { Some(n) => format!("renamed {kind} {} to {}", json!(link.name), json!(n)), None => format!("updated {kind} {}", json!(link.name)) })
    }

    /// Own (owner request 2026-11-25, BUGS #275): `card create <kind> "Name"`: a checklist, tasks, calendar or API client
    /// card beside the caller's terminal, linked to it, empty (the app's own new card's fields and size).
    fn card_create(&self, w: &Value, t: &Value, p: &Value) -> Result<String, String> {
        let ws = w["id"].as_str().unwrap_or("").to_string();
        let name = p["target"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() || name.chars().count() > 120 { return Err("A card needs a name of 1 to 120 characters".into()); }
        let kind = p["kind"].as_str().unwrap_or("");
        let (size, fields) = match kind {
            "checklist" => ((380.0, 420.0), json!({ "name": name, "items": [] })),
            "tasks" => ((760.0, 560.0), json!({ "name": name, "tasks": [], "columns": [
                { "id": "todo", "title": "A fazer", "color": "#7de5ff" }, { "id": "doing", "title": "Fazendo", "color": "#ffc857" }, { "id": "done", "title": "Feito", "color": "#8ec98e" }] })),
            "calendar" => ((1100.0, 720.0), json!({ "name": name, "events": [] })),
            "uptime" => ((440.0, 380.0), json!({ "name": name, "url": "", "status": null })),
            "apiClient" => ((760.0, 520.0), json!({ "name": name, "requests": [], "picked": null })),
            "sketch" => ((900.0, 620.0), json!({ "name": name, "elements": [] })),
            // Own (owner request 2026-12-14, BUGS #557): an agent makes its own image flow (the app's new card's fields).
            "imageFlow" => ((440.0, 560.0), json!({ "name": name, "direction": "", "size": "auto", "count": 1, "transparent": false,
                "folder": "generated/images", "prefix": "orkestri-image", "run": null })),
            _ => return Err("Kinds: checklist, tasks, calendar, apiClient, uptime, sketch, imageFlow".into()),
        };
        if links_of(w, &t["id"]).into_iter().any(|l| l.name.trim().to_lowercase() == name.to_lowercase()) { return Err(format!("A card named {} is already linked to you", json!(name))); }
        let now = crate::iso(crate::now_ms()).unwrap_or_default();
        let terminal = list(w, "nodes").iter().find(|n| terminal_of(n).is_some_and(|x| x["id"] == t["id"])).cloned().unwrap_or(Value::Null);
        let z = list(w, "nodes").iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0) + 1;
        let at = beside(w, &terminal, size);
        let node = json!({ "id": crate::random_uuid(), "zIndex": z, "isLocked": false, "isRedacted": false, "createdAt": now, "lastModifiedAt": now,
            "frame": [[at["x"].as_f64().unwrap_or(0.0).round() as i64, at["y"].as_f64().unwrap_or(0.0).round() as i64], [size.0 as i64, size.1 as i64]], "content": { kind: { "_0": fields } } });
        let link = json!({ "id": crate::random_uuid(), "createdAt": now, "terminalId": terminal["id"], "targetId": node["id"], "ropePoints": super::management::rope(&terminal, &node) });
        let row = self.d.workspace(&ws).ok_or("No workspace for this terminal")?;
        self.d.mutate(&ws, &row["generation"], &mut |d| {
            if let Some(n) = d["nodes"].as_array_mut() { n.push(node.clone()) }
            if !d["terminalLinks"].is_array() { d["terminalLinks"] = json!([]); }
            d["terminalLinks"].as_array_mut().unwrap().push(link.clone());
        }).map_err(|e| if e == "stale" { "The workspace changed meanwhile; run the command again".to_string() } else { e })?;
        sync(&self.sup, &*self.d);
        self.d.changed(&ws);
        Ok(format!("created {kind} {} beside you, linked", json!(name)))
    }
    fn draw_op(&self, p: &Value) -> Result<String, String> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Err("No workspace for this terminal".into()) };
        let ws = w["id"].as_str().unwrap_or("").to_string();
        let name = p["target"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() || name.chars().count() > 120 { return Err("A board needs a name of 1 to 120 characters".into()); }
        let svg = p["svg"].as_str().unwrap_or("");
        if svg.len() > crate::board::MAX_SVG { return Err(format!("The SVG has {} bytes; a board keeps {} at most", svg.len(), crate::board::MAX_SVG)); }
        let picture = self.d.svg_picture(svg)?;
        let key = name.to_lowercase();
        let reached = links_of(&w, &t["id"]).into_iter().filter(|l| l.kind == "board").filter_map(|l| Some((l.name, l.target?)))
            .chain(group_members(&w, &t["id"]).into_iter().filter(|n| crate::board::fields(n).is_some()).map(|n| (kind_of(n).1, n["id"].clone())))
            .find(|(n, _)| n.trim().to_lowercase() == key).map(|(_, id)| id);
        if reached.is_none() && crate::board::named(&w, &name).is_some() { return Err(format!("A board named {} is not linked to you; link it or pick another name", json!(name))); }
        let now = crate::iso(crate::now_ms()).unwrap_or_default();
        let (made, apply): (bool, Box<dyn Fn(&mut Value) + '_>) = match reached {
            Some(id) => (false, Box::new(move |d: &mut Value| {
                if let Some(n) = d["nodes"].as_array_mut().and_then(|n| n.iter_mut().find(|n| n["id"] == id)) {
                    n["content"][crate::board::KIND]["_0"]["svg"] = json!(svg);
                    n["lastModifiedAt"] = json!(now);
                }
            })),
            None => {
                let terminal = list(&w, "nodes").iter().find(|n| terminal_of(n).is_some_and(|x| x["id"] == t["id"])).cloned().unwrap_or(Value::Null);
                let z = list(&w, "nodes").iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0) + 1;
                let at = beside(&w, &terminal, crate::board::SIZE);
                let node = crate::board::node(&crate::random_uuid(), &name, svg, (at["x"].as_f64().unwrap_or(0.0), at["y"].as_f64().unwrap_or(0.0)), z, &now);
                let link = json!({ "id": crate::random_uuid(), "createdAt": now, "terminalId": terminal["id"], "targetId": node["id"], "ropePoints": super::management::rope(&terminal, &node) });
                (true, Box::new(move |d: &mut Value| {
                    if let Some(n) = d["nodes"].as_array_mut() { n.push(node.clone()) }
                    if !d["terminalLinks"].is_array() { d["terminalLinks"] = json!([]); }
                    d["terminalLinks"].as_array_mut().unwrap().push(link.clone());
                }))
            }
        };
        let row = self.d.workspace(&ws).ok_or("No workspace for this terminal")?;
        self.d.mutate(&ws, &row["generation"], &mut |d| apply(d)).map_err(|e| if e == "stale" { "The workspace changed meanwhile; run the command again".to_string() } else { e })?;
        sync(&self.sup, &*self.d);
        self.d.changed(&ws);
        Ok(format!("{} board {} (picture: {picture})", if made { "created" } else { "updated" }, json!(name)))
    }
    fn resolve_target(&self, p: &Value) -> Result<Value, CoreError> {
        let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Ok(json!({ "outcome": "noWorkspace" })) };
        let resolved = self.ask("resolveAgentName", &w, &t["id"], json!({ "name": p["name"] }))?;
        if !resolved["terminalId"].is_null() {
            // Resolving a name grants nothing: only a stored connection between the two terminals does, or a group of one
            // linked to the other (BUGS #61).
            let ends = |l: &Value| [terminal_id(&w, &l["terminalIdA"]), terminal_id(&w, &l["terminalIdB"])];
            let link = list(&w, "connections").iter().find(|l| ends(l).contains(&t["id"]) && ends(l).contains(&resolved["terminalId"]) && l["terminalIdA"] != l["terminalIdB"]).map(|l| l["id"].clone())
                .or_else(|| group_link(&w, &t["id"], &resolved["terminalId"]));
            let kind = self.locate(&resolved["terminalId"]).map_or(Value::Null, |(_, x)| x["agentType"].clone());
            if let Some(l) = link { return Ok(json!({ "outcome": "ok", "terminalId": resolved["terminalId"], "connectionId": l, "agentType": if kind.is_null() { json!("genericShell") } else { kind } })); }
        }
        // Own (BUGS #61): a group linked to the caller names its terminals; the caller asks each of them.
        let name = p["name"].as_str().unwrap_or("").trim().to_lowercase();
        if let Some(g) = links_of(&w, &t["id"]).into_iter().find(|l| l.kind == "group" && l.name.trim().to_lowercase() == name) {
            let names = terminal_names(&w);
            let members: Vec<String> = list(&w, "nodes").iter().filter(|n| Some(&n["groupId"]) == g.target.as_ref()).filter_map(terminal_of).filter(|x| x["id"] != t["id"]).map(|x| named(&names, &x["id"])).collect();
            return Ok(json!({ "outcome": "group", "name": g.name, "members": members }));
        }
        Ok(if crate::truthy(resolved.get("duplicateCount")) { json!({ "outcome": "unreachable", "duplicateCount": resolved["duplicateCount"] }) }
            else if resolved["terminalId"].is_null() { json!({ "outcome": "notFound" }) } else { json!({ "outcome": "unreachable" }) })
    }
    pub(crate) fn query(&self, method: &str, p: &Value) -> Option<Result<Value, CoreError>> {
        let ws = p["workspaceId"].as_str().unwrap_or("");
        let file = p["fileName"].as_str().unwrap_or("");
        let written = |r: Result<(), String>| r.map_err(|e| CoreError::new("failed", &e));
        Some(match method {
            "listReachable" => self.list_reachable(p),
            "resolveTarget" => self.resolve_target(p),
            "visibleContent" => Ok(match self.locate(&p["terminalId"]) {
                None => json!({ "available": false, "isUnloaded": false }),
                // A terminal whose process is being made counts as running: a message to it waits for it (deliverPrompt).
                Some((_, t)) => { let id = t["id"].as_str().unwrap_or(""); json!({ "text": self.d.visible_text(id, p["lines"].as_u64().map_or(40, |n| n.clamp(1, 2000) as usize)), "processRunning": self.d.is_running(id) || self.d.is_starting(id), "isUnloaded": t["isUnloaded"] == true, "quietMs": self.d.quiet_ms(id) }) }
            }),
            "deliverPrompt" => Ok(self.deliver_when_ready(&p["terminalId"], p["text"].as_str().unwrap_or(""))),
            "see" => Ok(self.see(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            // Own (owner request 2026-11-25, BUGS #239): Configurações › Agentes › Controle › Usar computador.
            "computerOp" => Ok(if self.d.preferences()["allowComputerUse"] == false { json!({ "error": "Usar computador está desligado em Configurações › Agentes › Controle" }) } else { json!({ "text": "ok" }) }),
            "modOp" => Ok(self.mod_op(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            "promptOp" => Ok(self.prompt_op(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            "openOp" => Ok(self.open_op(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            "appOp" => Ok(self.app_op(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            "portalOp" => Ok(self.portal_op(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            "codeOp" => Ok(self.code_op(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            "cellOp" => Ok(self.cell_op(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            "drawOp" => Ok(self.draw_op(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            "cardOp" => Ok(self.card_op(p).map_or_else(|e| json!({ "error": e }), |text| json!({ "text": text }))),
            "resolveNote" => (|| {
                let Some((w, t)) = self.locate(&p["fromTerminalId"]) else { return Ok(json!({ "outcome": "noWorkspace" })) };
                let resolved = self.ask("resolveNoteName", &w, &t["id"], json!({ "name": p["name"] }))?;
                if resolved["noteId"].is_null() { return Ok(json!({ "outcome": "notFound" })); }
                // A note in a group linked to the caller is linked to it too (BUGS #61).
                if resolved["accessible"] != true && !group_members(&w, &t["id"]).iter().any(|n| n["id"] == resolved["noteId"]) { return Ok(json!({ "outcome": "unreachable" })); }
                let node = list(&w, "nodes").iter().find(|n| n["id"] == resolved["noteId"]).and_then(note_of).cloned().unwrap_or(Value::Null);
                self.used(&w, &t["id"], &resolved["noteId"]);
                Ok(json!({ "outcome": "ok", "workspaceId": w["id"], "fileName": node["fileName"], "isContentLocked": node["isContentLocked"] == true }))
            })(),
            // The three note operations name a file that resolveNote returned; the store keeps them inside notes/.
            "noteRead" => Ok(json!({ "text": self.d.read_note(ws, file).unwrap_or_default() })),
            "noteWrite" => written(self.d.write_note(ws, file, p["content"].as_str().unwrap_or(""))).map(|_| { self.d.emit("note.onChanged", json!({ "workspaceId": ws, "fileName": file })); json!({ "outcome": "ok" }) }),
            "noteEdit" => (|| {
                let (old, new) = (p["old"].as_str().unwrap_or(""), p["new"].as_str().unwrap_or(""));
                let text = self.d.read_note(ws, file).unwrap_or_default();
                let next = if let Some(range) = p["lines"].as_array() {
                    // Own (owner item 55, 2026-11-19): lines `from..=to` as `note read` numbers them, replaced by the new
                    // text; an empty one removes them. A final newline stays.
                    let lines = crate::interagent::note_lines(&text);
                    let at = |i: usize| range.get(i).and_then(Value::as_u64).unwrap_or(0) as usize;
                    let (from, to) = (at(0), at(1));
                    if from == 0 || to < from || to > lines.len() { return Ok(json!({ "outcome": "outOfRange", "lineCount": lines.len() })); }
                    let middle: Vec<&str> = if new.is_empty() { vec![] } else { new.split('\n').collect() };
                    let mut out = [&lines[..from - 1], &middle[..], &lines[to..]].concat().join("\n");
                    if text.ends_with('\n') && !out.is_empty() { out.push('\n'); }
                    out
                } else {
                    // Every place the text starts (overlapping ones too): one is edited, several are named by line.
                    let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).filter(|i| text[*i..].starts_with(old)).take(20).collect();
                    match starts[..] {
                        [] => return Ok(json!({ "outcome": "notFound" })),
                        [at] => format!("{}{new}{}", &text[..at], &text[at + old.len()..]),
                        _ => return Ok(json!({ "outcome": "ambiguous", "lines": starts.iter().map(|i| text[..*i].matches('\n').count() + 1).collect::<std::collections::BTreeSet<_>>() })),
                    }
                };
                written(self.d.write_note(ws, file, &next))?;
                self.d.emit("note.onChanged", json!({ "workspaceId": ws, "fileName": file }));
                Ok(json!({ "outcome": "ok" }))
            })(),
            // `/list`, `/check` and the local management routes; every other path is "not available", never done.
            "httpRoute" => (|| {
                let Some(caller) = p["headers"]["x-terminal-id"].as_str().filter(|c| !c.is_empty()) else { return Ok(json!({ "status": 401, "body": "Missing terminal id" })) };
                let route = p["path"].as_str().unwrap_or("");
                let (pathname, search) = route.split_once('?').unwrap_or((route, ""));
                let query: Vec<(String, String)> = search.split('&').filter(|s| !s.is_empty()).map(|kv| { let (k, v) = kv.split_once('=').unwrap_or((kv, "")); (decode(k), decode(v)) }).collect();
                let method = p["method"].as_str().unwrap_or("");
                if method == "GET" && pathname == "/list" {
                    let list = self.list_reachable(&json!({ "fromTerminalId": caller }))?;
                    return Ok(if list["outcome"] == "ok" { json!({ "status": 200, "body": list.to_string() }) } else { json!({ "status": 500, "body": "No workspace for this terminal" }) });
                }
                if method == "GET" && pathname == "/check" {
                    let Some(name) = query.iter().find(|q| q.0 == "name").map(|q| q.1.clone()).filter(|n| !n.is_empty()) else { return Ok(json!({ "status": 400, "body": "Missing name" })) };
                    let target = self.resolve_target(&json!({ "fromTerminalId": caller, "name": name }))?;
                    if target["outcome"] != "ok" { return Ok(json!({ "status": if target["outcome"] == "notFound" { 404 } else { 403 }, "body": format!("Target unavailable: {}", target["outcome"].as_str().unwrap_or("")) })); }
                    return Ok(json!({ "status": 200, "body": self.d.visible_text(target["terminalId"].as_str().unwrap_or(""), 40) }));
                }
                let managed = self.management.as_ref().and_then(|m| m.route(method, pathname, &query, caller, p["bodyBase64"].as_str().unwrap_or("")));
                Ok(managed.unwrap_or_else(|| json!({ "status": 501, "body": format!("Not available in this version: {method} {pathname}") })))
            })(),
            _ => return None,
        })
    }

    // --- events of the core ---
    /// Writes a prompt into a terminal as the core plans it: the text, then one Enter, never a second.
    pub fn deliver(&self, terminal_id: &Value, text: &str) -> Result<Value, CoreError> {
        let Some((_, t)) = self.locate(terminal_id) else { return Err(CoreError::new("unknown-terminal", terminal_id.as_str().unwrap_or(""))) };
        let id = t["id"].as_str().unwrap_or("").to_string();
        if !self.d.is_running(&id) { return Err(CoreError::new("terminal-not-running", terminal_id.as_str().unwrap_or(""))); }
        // One prompt at a time per terminal: two at once would mix their texts and Enters into one prompt.
        let gate = self.typing.lock().unwrap().entry(id.clone()).or_default().clone();
        let _typing = gate.lock().unwrap_or_else(|e| e.into_inner());
        let plan =self.sup.request("promptDeliveryPlan", json!({ "stage": "full", "text": text, "bracketed": self.d.bracketed_paste(&id), "local": true }))?;
        let mut enters = 0;
        let before = self.d.visible_text(&id, 40);
        for step in list(&plan, "writes") {
            let data = step["data"].as_str().unwrap_or("");
            if let Some(ms) = step["delayMs"].as_f64().filter(|m| *m > 0.0) {
                let (start, min) = (std::time::Instant::now(), std::time::Duration::from_millis(ms as u64));
                std::thread::sleep(min);
                // Own (BUGS #498): an Enter read inside a paste's burst of keys is a new line (Codex on Windows), so it
                // waits until the target shows the text and stays quiet for a moment.
                // Own (owner report 2026-12-08, BUGS #527): Codex reads a long paste slowly (about 1 KB a second) and
                // changes its footer at the first key, so "the screen changed" let the Enter go mid-paste. It waits for
                // the text itself: the message's end, or a paste placeholder more than before; at most ENTER_LIMIT plus
                // 2 ms a byte for a screen that never shows it.
                if data == "\r" {
                    let limit = ENTER_LIMIT + std::time::Duration::from_millis(2 * text.len() as u64);
                    while start.elapsed() < limit && self.d.is_running(&id)
                        && (!landed(&before, &self.d.visible_text(&id, 40), text) || self.d.quiet_ms(&id).is_some_and(|q| q < 250)) {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                }
            }
            self.d.write(&id, data);
            if data == "\r" { enters += 1; }
        }
        let next = self.sup.request("promptSubmitFollowUp", json!({ "attempt": 0, "text": text, "entersSent": enters }))?;
        Ok(json!({ "delivered": true, "entersSent": enters, "followUp": next["action"] }))
    }

    /// Own (owner report 51, 2026-11-19): a message of another terminal (`orkestri ask`), typed once the target's program
    /// takes input. The JS typed it at once: into a terminal still starting (its shell up, its agent still booting) the
    /// multi-line message was refused for want of bracketed paste, only logged, and the sender waited minutes for
    /// nothing. An agent turns bracketed paste on when its prompt is up (Claude, Codex; the shells here never do), so that
    /// is the sign; a process still being made is waited for. Past READY_LIMIT a running program gets the text on one
    /// line; a terminal that stopped is reported. Answers `{ delivered }` or `{ delivered: false, error }`.
    pub fn deliver_when_ready(&self, terminal_id: &Value, text: &str) -> Value {
        let no = |e: &str| json!({ "delivered": false, "error": e });
        let Some((_, t)) = self.locate(terminal_id) else { return no("unknown terminal") };
        let id = t["id"].as_str().unwrap_or("").to_string();
        let end = std::time::Instant::now() + READY_LIMIT;
        // ponytail: a 50 ms look at the terminal's state; an event from the terminal service if it ever matters.
        while !(self.d.is_running(&id) && self.d.takes_input(&id)) {
            if !self.d.is_running(&id) && !self.d.is_starting(&id) { return no("the terminal is not running"); }
            if std::time::Instant::now() >= end { if self.d.is_running(&id) { break } return no("the terminal did not start"); }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let one_line = (!self.d.bracketed_paste(&id)).then(|| text.split('\n').map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "));
        match self.deliver(&json!(id), one_line.as_deref().unwrap_or(text)) { Ok(_) => json!({ "delivered": true }), Err(e) => no(&e.message) }
    }

    /// Every frame of the core that is not the reply to a request. Queries and deliveries run on their own thread.
    pub fn on_frame(self: &Arc<Self>, frame: Value) {
        let p = frame.get("payload").cloned().unwrap_or(json!({}));
        match frame["type"].as_str().unwrap_or("") {
            "query" if frame["id"].is_string() => {
                let me = self.clone();
                std::thread::spawn(move || {
                    let (id, method) = (frame["id"].as_str().unwrap().to_string(), p["method"].as_str().unwrap_or("").to_string());
                    // The answer carries the id of the query. A query this side cannot answer is refused, not left waiting.
                    let answer = me.query(&method, p.get("params").unwrap_or(&json!({})));
                    let payload = match answer {
                        None => json!({ "ok": false }),
                        Some(Ok(result)) => json!({ "ok": true, "result": result }),
                        Some(Err(e)) => { me.d.log(&format!("query {method} failed: {}", e.message)); json!({ "ok": false }) }
                    };
                    if let Err(e) = me.sup.send("queryResult", payload, Some(&id)) { me.d.log(&format!("query {method} not answered: {}", e.message)); }
                });
            }
            "ptyWrite" => {
                match self.locate(&p["terminalId"]).filter(|(_, t)| self.d.is_running(t["id"].as_str().unwrap_or(""))) {
                    Some((_, t)) => self.d.write(t["id"].as_str().unwrap(), &String::from_utf8_lossy(&b64_decode(p["dataBase64"].as_str().unwrap_or("")))),
                    None => self.d.log(&format!("ptyWrite for a terminal that is not running: {}", p["terminalId"].as_str().unwrap_or(""))),
                }
            }
            "deliverPrompt" => {
                let me = self.clone();
                std::thread::spawn(move || { if let Err(e) = me.deliver(&p["terminalId"], p["text"].as_str().unwrap_or("")) { me.d.log(&format!("deliverPrompt failed: {}", e.message)); } });
            }
            "transferActive" => self.d.emit("core.transferActive", p),
            "asksInFlight" => self.d.emit("core.asksInFlight", p),
            "terminalMemory" => self.d.emit("terminal.onMemory", p),
            "agentUsageState" => self.d.emit("agentUsage.onState", p),
            "licenseState" => {} // accepted and ignored: this app has no licence state
            other => self.d.log(&format!("unhandled core frame: {other}")),
        }
    }

    // --- bridge methods that belong to the core ---
    fn prompts(&self, operation: &str, fields: Value) -> Result<Value, CoreError> {
        let mut p = json!({ "operation": operation, "baseDirectory": self.data_dir });
        for (k, v) in fields.as_object().unwrap() { p[k] = v.clone(); }
        self.sup.request("savedPrompts", p)
    }
    /// The bridge methods of `contract.cjs` that the core answers; `None` for any other method.
    pub fn invoke(&self, method: &str, args: &[Value]) -> Option<Result<Value, CoreError>> {
        let a = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        Some(match method {
            "savedPrompts.save" => self.prompts("save", json!({ "draft": a(0), "original": a(1) })),
            // Prompts of that workspace and the global ones, as the core filters and orders them.
            "savedPrompts.visible" => self.prompts("scan", json!({})).and_then(|scan| self.sup.request("savedPrompts", json!({ "operation": "visible", "workspaceId": a(0), "prompts": scan["prompts"] }))).map(|r| r["prompts"].clone()),
            "savedPrompts.delete" => self.prompts("delete", json!({ "prompt": a(0) })).map(|r| {
                if r["outcome"] != "deleted" { return r; }
                let id = crate::random_uuid();
                self.deletions.lock().unwrap().insert(id.clone(), json!({ "parked": r["parked"], "original": r["original"] }));
                json!({ "outcome": "deleted", "deletionId": id })
            }),
            "savedPrompts.undoDelete" => {
                let id = a(0).as_str().unwrap_or("").to_string();
                let Some(parked) = self.deletions.lock().unwrap().get(&id).cloned() else { return Some(Ok(json!({ "outcome": "error", "code": "unknownDeletion" }))) };
                self.prompts("restore", parked).inspect(|r| { if r["outcome"] == "restored" { self.deletions.lock().unwrap().remove(&id); } })
            }
            "prompter.serialize" => self.sup.request("serializePrompt", json!({ "workspaceId": a(0), "segments": a(1) })),
            "prompter.deliver" => {
                if list(&json!({ "s": a(2) }), "s").iter().any(|s| s["kind"] != "text") { return Some(Err(CoreError::new("unsupported-segment", "only text segments are delivered in this version"))); }
                self.deliver(&a(0), a(1).as_str().unwrap_or(""))
            }
            "agentUsage.getState" => self.sup.request("agentUsageGetState", json!({})).map(|r| r["state"].clone()),
            "agentUsage.refreshAll" => self.sup.request("agentUsageRefreshAll", json!({})).map(|_| json!(true)),
            "accounts.providers" => self.sup.request("accounts", json!({ "operation": "providers" })).map(|r| r["state"].clone()),
            "gitHosts.configure" => self.sup.request("gitHostsConfigure", json!({ "baseDirectory": self.data_dir })),
            // The core runs no provider program: an unknown provider has no account; a known one is unavailable.
            "gitHosts.checkAccount" => self.sup.request("gitHostsConfigure", json!({ "baseDirectory": self.data_dir })).and_then(|r| {
                if list(&r, "providers").iter().any(|p| p["id"] == a(0) && p["issue"].is_null()) { return Err(CoreError::new("unavailable", "account check of a Git host is not available in this version")); }
                Ok(Value::Null)
            }),
            _ => return None,
        })
    }
}

/// `URLSearchParams` decoding: `+` is a space, `%XX` a byte.
fn decode(s: &str) -> String {
    let (mut out, b) = (Vec::new(), s.as_bytes());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() => { out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap()); i += 2; }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::time::Duration;
    pub const W: &str = "c8b9a939-eb13-4adc-afc3-3d2ea1b62f73";
    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    const N: &str = "33333333-3333-4333-8333-333333333333";

    /// A desktop of fixed workspaces and preferences that records what it is asked to do.
    #[derive(Default)]
    pub struct Fake { pub rows: Vec<Value>, pub prefs: Value, pub files: Mutex<HashMap<String, String>>, pub writes: Mutex<Vec<(String, String)>>, pub announced: Mutex<Vec<(String, Value)>>,
        /// (running, starting, bracketed paste) of every terminal; None is a running terminal without bracketed paste.
        pub states: Mutex<Option<(bool, bool, bool)>>,
        /// BUGS #131: a portal action waits on this until the test lets it go (a page that hangs).
        pub held: Mutex<Option<std::sync::mpsc::Receiver<()>>> }
    impl Desktop for Fake {
        fn workspaces(&self) -> Vec<Value> { self.rows.clone() }
        fn mutate(&self, _: &str, _: &Value, _: &mut dyn FnMut(&mut Value)) -> Result<(), String> { Err("read-only".into()) }
        fn preferences(&self) -> Value { self.prefs.clone() }
        fn set_preferences(&self, _: Value) {}
        fn read_note(&self, _: &str, file: &str) -> Option<String> { self.files.lock().unwrap().get(file).cloned() }
        fn write_note(&self, _: &str, file: &str, text: &str) -> Result<(), String> { self.files.lock().unwrap().insert(file.into(), text.into()); Ok(()) }
        fn is_running(&self, _: &str) -> bool { self.states.lock().unwrap().is_none_or(|s| s.0) }
        fn is_starting(&self, _: &str) -> bool { self.states.lock().unwrap().is_some_and(|s| s.1) }
        /// A terminal's screen is the file `screen:<id>` when a test gives one.
        fn visible_text(&self, id: &str, _: usize) -> String { self.files.lock().unwrap().get(&format!("screen:{id}")).cloned().unwrap_or_default() }
        fn bracketed_paste(&self, _: &str) -> bool { self.states.lock().unwrap().is_some_and(|s| s.2) }
        fn write(&self, id: &str, data: &str) { self.writes.lock().unwrap().push((id.into(), data.into())); }
        fn start_terminal(&self, _: &str, _: &Value) -> Result<(), String> { Ok(()) }
        fn stop_terminal(&self, _: &str) -> Result<Value, String> { Ok(json!({})) }
        fn emit(&self, event: &str, payload: Value) { self.announced.lock().unwrap().push((event.into(), payload)); }
        fn portal_op(&self, _: &str, _: &str, op: &str, _: &[Value]) -> Result<String, String> {
            let held = self.held.lock().unwrap().take();
            if let Some(held) = held { let _ = held.recv(); }
            Ok(format!("{op} done"))
        }
    }
    fn workspace() -> Value {
        json!({ "id": W, "name": "Amostra", "nodes": [
            { "id": A, "content": { "terminal": { "_0": { "id": A, "name": "Alpha", "isManager": true } } } },
            { "id": B, "content": { "terminal": { "_0": { "id": B, "name": "Beta", "monitorWithOmbro": true } } } },
            { "id": N, "content": { "stickyNote": { "_0": { "fileName": "plano.md", "isContentLocked": false } } } }],
            "connections": [{ "id": "c1", "terminalIdA": A, "terminalIdB": B }], "noteConnections": [{ "id": "n1", "terminalId": A, "noteNodeId": N }], "noteToNoteConnections": [] })
    }
    type Sent = Arc<Mutex<Vec<Value>>>;
    fn setup(answer: impl Fn(&str, &Value) -> Result<Value, CoreError> + Send + Sync + 'static, prefs: Value) -> (Arc<Facade>, Arc<Fake>, Sent, Arc<Mutex<Vec<(String, Value)>>>) {
        let (sent, asked): (Sent, Arc<Mutex<Vec<(String, Value)>>>) = Default::default();
        let (s, q) = (sent.clone(), asked.clone());
        let sup = Supervisor::stand_in(move |ty, p| { q.lock().unwrap().push((ty.into(), p.clone())); answer(ty, p) }, move |f| s.lock().unwrap().push(f));
        let fake = Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": workspace() }), json!({ "id": "unreadable", "name": "x", "readOnly": true })], prefs, ..Fake::default() });
        (Facade::new(sup, fake.clone(), "C:\\data", None), fake, sent, asked)
    }
    fn settle(sent: &Sent, n: usize) { let end = std::time::Instant::now() + Duration::from_secs(5); while sent.lock().unwrap().len() < n { assert!(std::time::Instant::now() < end); std::thread::sleep(Duration::from_millis(2)); } }

    #[test]
    fn the_core_is_told_registry_configuration_and_usage_in_order() {
        let (_, fake, _, _) = setup(|_, _| Ok(json!({})), json!({ "memoryLimitEnabled": true, "memoryLimitMB": 2048, "agentUsageEnabled": true }));
        let boot = boot_frames(&*fake);
        assert_eq!(boot.iter().map(|f| f["type"].as_str().unwrap()).collect::<Vec<_>>(), ["registryUpdate", "config", "agentUsageConfigure", "setFocusedTerminal", "setRemotelyViewedTerminals"]);
        assert_eq!(boot[0]["payload"], json!({ "workspaces": [{ "id": W, "terminals": [{ "id": A, "name": "Alpha", "monitorWithOmbro": false, "isManager": true }, { "id": B, "name": "Beta", "monitorWithOmbro": true, "isManager": false }] }],
            "notes": [{ "id": N, "fileName": "plano.md", "displayName": "plano" }], "portals": [] }));
        assert_eq!(boot[1]["payload"], json!({ "memoryLimitEnabled": true, "memoryLimitMB": 2048, "showNonMaestroAttentionBadges": false }));
        assert_eq!(boot[2]["payload"], json!({ "enabled": true, "providers": {}, "agents": [] }));
        assert!(!boot.iter().any(|f| f["type"] == "licenseCommand"));
    }

    // Bug 125 (owner, 2026-11-20): the usage service is told the agents the terminals run, again only when that changes.
    #[test]
    fn the_usage_service_follows_the_agents_of_the_terminals() {
        let (facade, _, sent, _) = setup(|_, _| Ok(json!({})), json!({ "agentUsageEnabled": true }));
        let card = |id: &str, t: Value| json!({ "id": id, "content": { "terminal": { "_0": t } } });
        let mut w = workspace();
        w["nodes"] = json!([card(A, json!({ "id": A, "name": "Codex", "agentType": "codex" })), card(B, json!({ "id": B, "name": "Shell", "agentType": "genericShell", "command": "agy --model x" })),
            { "id": N, "content": { "appWindow": { "_0": { "app": "x/warp", "terminal": true, "id": N, "agentType": "extension" } } } }]);
        let fake = Fake { rows: vec![json!({ "generation": format!("{W}@1"), "workspace": w })], prefs: json!({ "agentUsageEnabled": true }), ..Fake::default() };
        assert_eq!(boot_frames(&fake)[2]["payload"]["agents"], json!(["antigravityCLI", "codex"]));
        let told = || sent.lock().unwrap().iter().filter(|f| f["type"] == "agentUsageConfigure").map(|f| f["payload"]["agents"].clone()).collect::<Vec<_>>();
        sync(&facade.sup, &fake);
        sync(&facade.sup, &fake);
        assert_eq!(told(), [json!(["antigravityCLI", "codex"])], "told once");
        facade.sync();
        assert_eq!(told(), [json!(["antigravityCLI", "codex"]), json!([])], "the terminals of agents are gone");
        assert_eq!(sent.lock().unwrap().iter().filter(|f| f["type"] == "registryUpdate").count(), 3);
    }

    #[test]
    fn a_refused_delivery_plan_writes_nothing() {
        let (facade, fake, _, asked) = setup(|ty, _| if ty == "promptDeliveryPlan" { let mut e = CoreError::new("refused", "Multiline or tabbed prompt needs bracketed paste"); e.reason = json!("invalidInput"); Err(e) } else { Ok(json!({})) }, json!({}));
        let r = facade.invoke("prompter.deliver", &[json!(B), json!("two\nlines"), json!([{ "kind": "text", "text": "two\nlines" }])]).unwrap();
        assert_eq!(r.unwrap_err().code, "refused");
        assert!(fake.writes.lock().unwrap().is_empty());
        assert_eq!(*asked.lock().unwrap(), [("promptDeliveryPlan".to_string(), json!({ "stage": "full", "text": "two\nlines", "bracketed": false, "local": true }))]);
    }

    // BUGS #131: a portal action held open (a page that hangs) holds nothing else: the same terminal's `list` and the
    // portal's own name are answered meanwhile (each query of the core is answered on a thread of its own).
    #[test]
    fn a_portal_action_held_open_blocks_no_other_query() {
        const P: &str = "44444444-4444-4444-8444-444444444444";
        let mut w = workspace();
        w["nodes"].as_array_mut().unwrap().push(json!({ "id": P, "content": { "portal": { "_0": { "name": "Docs", "url": "https://docs.invalid/" } } } }));
        w["portalConnections"] = json!([{ "id": "p1", "portalNodeId": P, "terminalId": A }]);
        let (release, held) = std::sync::mpsc::channel();
        let sent: Sent = Default::default();
        let s = sent.clone();
        // The core's reach of A: the portal.
        let sup = Supervisor::stand_in(|_, _| Ok(json!({ "reachablePortalIds": [P] })), move |f| s.lock().unwrap().push(f));
        let fake = Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": w })], held: Mutex::new(Some(held)), ..Fake::default() });
        let facade = Facade::new(sup, fake, "C:\\data", None);
        let query = |id: &str, method: &str, params: Value| facade.on_frame(json!({ "type": "query", "id": id, "payload": { "method": method, "params": params } }));
        query("q1", "portalOp", json!({ "fromTerminalId": A, "target": "Docs", "op": "info", "args": [] }));
        query("q2", "listReachable", json!({ "fromTerminalId": A }));
        settle(&sent, 1);
        let first = sent.lock().unwrap()[0].clone();
        assert_eq!(first["id"], "q2", "list waited for the portal");
        assert_eq!(first["payload"]["result"]["portals"][0]["name"], "Docs");
        release.send(()).unwrap();
        settle(&sent, 2);
        assert_eq!(sent.lock().unwrap()[1], json!({ "type": "queryResult", "id": "q1", "payload": { "ok": true, "result": { "text": "info done" } } }));
    }

    #[test]
    fn unanswerable_or_failing_queries_are_refused_with_their_id() {
        let (facade, _, sent, _) = setup(|ty, _| Err(CoreError::new("timeout", ty)), json!({}));
        for (id, method, params) in [("mpq-1", "wakeRestingFloor", json!({})), ("mpq-2", "constructor", json!({})), ("mpq-3", "listReachable", json!({ "fromTerminalId": A }))] {
            facade.on_frame(json!({ "type": "query", "id": id, "payload": { "method": method, "params": params } }));
        }
        settle(&sent, 3);
        let mut got = sent.lock().unwrap().clone();
        got.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
        assert_eq!(got, [json!({ "type": "queryResult", "id": "mpq-1", "payload": { "ok": false } }), json!({ "type": "queryResult", "id": "mpq-2", "payload": { "ok": false } }), json!({ "type": "queryResult", "id": "mpq-3", "payload": { "ok": false } })]);
    }

    #[test]
    fn note_writes_and_edits_are_announced_and_refused_edits_are_not() {
        let (facade, fake, sent, _) = setup(|_, _| Ok(json!({})), json!({}));
        fake.files.lock().unwrap().insert("plano.md".into(), "one two".into());
        let query = |id: &str, method: &str, params: Value| facade.on_frame(json!({ "type": "query", "id": id, "payload": { "method": method, "params": params } }));
        query("q1", "noteWrite", json!({ "workspaceId": W, "fileName": "plano.md", "content": "one two two" }));
        settle(&sent, 1);
        query("q2", "noteEdit", json!({ "workspaceId": W, "fileName": "plano.md", "old": "two", "new": "x" })); // ambiguous: refused
        settle(&sent, 2);
        query("q3", "noteEdit", json!({ "workspaceId": W, "fileName": "plano.md", "old": "one", "new": "ONE" }));
        settle(&sent, 3);
        assert_eq!(sent.lock().unwrap().iter().map(|s| (s["id"].clone(), s["payload"]["result"]["outcome"].clone())).collect::<Vec<_>>(), [(json!("q1"), json!("ok")), (json!("q2"), json!("ambiguous")), (json!("q3"), json!("ok"))]);
        assert_eq!(fake.files.lock().unwrap()["plano.md"], "ONE two two");
        let changed = json!({ "workspaceId": W, "fileName": "plano.md" });
        assert_eq!(*fake.announced.lock().unwrap(), [("note.onChanged".to_string(), changed.clone()), ("note.onChanged".to_string(), changed)]);
    }

    // Item 55 (owner, 2026-11-19): lines replaced by number ("" removes them, the final newline stays); a passage found
    // twice is refused with the lines it is on; a line past the end is refused with the note's length.
    #[test]
    fn note_lines_are_replaced_by_number_and_repeats_are_named_by_line() {
        let (facade, fake, sent, _) = setup(|_, _| Ok(json!({})), json!({}));
        fake.files.lock().unwrap().insert("plano.md".into(), "a\nb two\nc\nd two\n".into());
        let edits = [json!({ "old": "two", "new": "x" }), json!({ "lines": [2, 3], "new": "B\nC\nC2" }), json!({ "lines": [1, 1], "new": "" }), json!({ "lines": [9, 9], "new": "z" })];
        for (i, e) in edits.iter().enumerate() {
            let mut params = json!({ "workspaceId": W, "fileName": "plano.md" });
            params.as_object_mut().unwrap().extend(e.as_object().unwrap().clone());
            facade.on_frame(json!({ "type": "query", "id": format!("q{i}"), "payload": { "method": "noteEdit", "params": params } }));
            settle(&sent, i + 1);
        }
        let results: Vec<Value> = sent.lock().unwrap().iter().map(|s| s["payload"]["result"].clone()).collect();
        assert_eq!(results, [json!({ "outcome": "ambiguous", "lines": [2, 4] }), json!({ "outcome": "ok" }), json!({ "outcome": "ok" }), json!({ "outcome": "outOfRange", "lineCount": 4 })]);
        assert_eq!(fake.files.lock().unwrap()["plano.md"], "B\nC\nC2\nd two\n");
    }

    // BUGS #113 (owner, 2026-11-20): a note reached through a link (`note`, `see`) tells the canvas who reached what, so
    // it lights the link; a name that reaches nothing tells nothing.
    #[test]
    fn reaching_a_linked_note_tells_the_canvas() {
        let (facade, fake, _, _) = setup(|ty, p| { let r = crate::team::handle(ty, p).unwrap(); if r["ok"] == true { Ok(r["result"].clone()) } else { Err(CoreError::new("refused", &r["result"]["error"].to_string())) } }, json!({}));
        fake.files.lock().unwrap().insert("plano.md".into(), "texto".into());
        assert_eq!(facade.query("resolveNote", &json!({ "fromTerminalId": A, "name": "plano" })).unwrap().unwrap()["outcome"], "ok");
        assert_eq!(facade.query("see", &json!({ "fromTerminalId": A, "target": "plano" })).unwrap().unwrap()["text"], "texto");
        assert!(facade.query("see", &json!({ "fromTerminalId": A, "target": "nada" })).unwrap().unwrap()["error"].is_string());
        let lit = json!({ "workspaceId": W, "from": A, "to": N, "active": true, "pulse": true });
        assert_eq!(*fake.announced.lock().unwrap(), [("core.transferActive".to_string(), lit.clone()), ("core.transferActive".to_string(), lit)]);
    }

    // Bug 25 (owner, 2026-11-18): cards the Rust app made had a terminal id apart from the card id their links name, so
    // the core refused the graph ("Application refused the query"). Links are read through their card; portals count.
    #[test]
    fn links_naming_a_card_reach_its_terminal_and_linked_portals_are_listed() {
        let (facade, _, _, _) = setup(|ty, p| { let r = crate::team::handle(ty, p).unwrap(); if r["ok"] == true { Ok(r["result"].clone()) } else { Err(CoreError::new("refused", &r["result"]["error"].to_string())) } }, json!({}));
        let mut w = workspace();
        w["nodes"][0]["id"] = json!("card-a"); // terminal A on card "card-a"
        w["nodes"].as_array_mut().unwrap().push(json!({ "id": "P", "content": { "portal": { "_0": { "name": "", "url": "https://docs.invalid/" } } } }));
        w["connections"] = json!([{ "id": "c1", "terminalIdA": "card-a", "terminalIdB": B }]);
        w["noteConnections"] = json!([{ "id": "n1", "terminalId": "card-a", "noteNodeId": N }]);
        w["portalConnections"] = json!([{ "id": "p1", "terminalId": "card-a", "portalNodeId": "P" }]);
        let facade = Facade::new(facade.sup.clone(), Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": w })], ..Fake::default() }), "C:\\data", None);
        let list = facade.query("listReachable", &json!({ "fromTerminalId": A })).unwrap().unwrap();
        assert_eq!((list["terminals"][0]["id"].clone(), list["notes"][0]["name"].clone(), list["portals"].clone()), (json!(B), json!("plano"), json!([{ "id": "P", "name": "https://docs.invalid/", "url": "https://docs.invalid/" }])));
        assert_eq!(facade.query("resolveTarget", &json!({ "fromTerminalId": A, "name": "Beta" })).unwrap().unwrap()["outcome"], "ok");
        assert_eq!(facade.query("resolveNote", &json!({ "fromTerminalId": A, "name": "plano" })).unwrap().unwrap()["outcome"], "ok");
    }

    // Bug 58 (owner, 2026-11-19): two linked terminals named alike are listed, and reached, by distinct names; so are two
    // linked things of the same words.
    #[test]
    fn things_named_alike_get_distinct_names_the_agents_can_use() {
        assert_eq!(distinct(&["Codex".into(), "codex ".into(), "Codex (2)".into(), "Shell".into()]), ["Codex", "codex (3)", "Codex (2)", "Shell"]);
        let (facade, _, _, _) = setup(|ty, p| { let r = crate::team::handle(ty, p).unwrap(); if r["ok"] == true { Ok(r["result"].clone()) } else { Err(CoreError::new("refused", &r["result"]["error"].to_string())) } }, json!({}));
        let mut w = workspace();
        let codex = |id: &str| json!({ "id": id, "content": { "terminal": { "_0": { "id": id, "name": "Codex" } } } });
        w["nodes"].as_array_mut().unwrap().extend([codex("C1"), codex("C2"),
            json!({ "id": "T1", "frame": [[0, 0], [100, 40]], "content": { "textBlock": { "_0": { "text": "Olá" } } } }),
            json!({ "id": "T2", "frame": [[0, 50], [100, 40]], "content": { "textBlock": { "_0": { "text": "Olá" } } } })]);
        w["connections"] = json!([{ "id": "c1", "terminalIdA": A, "terminalIdB": "C1" }, { "id": "c2", "terminalIdA": A, "terminalIdB": "C2" }]);
        w["terminalLinks"] = json!([{ "id": "l1", "terminalId": A, "targetId": "T1" }, { "id": "l2", "terminalId": A, "targetId": "T2" }]);
        let facade = Facade::new(facade.sup.clone(), Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": w })], ..Fake::default() }), "C:\\data", None);
        let list = facade.reachable(A).unwrap();
        let names = |k: &str| list[k].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!((names("terminals"), names("links")), (vec!["Codex".to_owned(), "Codex (2)".to_owned()], vec!["Olá".to_owned(), "Olá (2)".to_owned()]));
        let reached = facade.query("resolveTarget", &json!({ "fromTerminalId": A, "name": "Codex (2)" })).unwrap().unwrap();
        assert_eq!((reached["outcome"].clone(), reached["terminalId"].clone()), (json!("ok"), json!("C2")));
        assert_eq!(facade.query("see", &json!({ "fromTerminalId": A, "target": "Olá (2)" })).unwrap().unwrap()["text"], "Olá");
    }

    // Bug 50 (owner, 2026-11-19): a note the app named by an id is named by its first words, never by the id.
    #[test]
    fn a_note_named_by_an_id_goes_by_its_first_words() {
        let fake = Fake::default();
        let id = "e71b374f-f89a-47d7-89e7-ff537404dabe.md";
        fake.files.lock().unwrap().insert(id.into(), "\n# Lista de compras\n- leite".into());
        assert_eq!(note_label(&fake, W, &json!({ "fileName": id })), "Lista de compras");
        assert_eq!(note_label(&fake, W, &json!({ "fileName": "plano.md" })), "plano");
        assert_eq!(note_label(&fake, W, &json!({ "fileName": "33433cf8-69f6-4936-a534-640357c80d1c.md" })), "33433cf8-69f6-4936-a534-640357c80d1c", "an empty note keeps its file's name");
        assert_eq!(first_words("- [ ] comprar pão"), Some("comprar pão".into()));
    }

    // Bug 52 (owner, 2026-11-19): a terminal sees everything linked to it by name: words where there are words, the
    // cards inside a region, and a picture where the window can give one.
    #[test]
    fn linked_items_are_listed_by_name_and_seen_in_words() {
        let mut w = workspace();
        let dir = crate::temp_dir("orkestri-see-");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("a.md"), "x").unwrap();
        let card = |id: &str, x: f64, content: Value| json!({ "id": id, "frame": [[x, 500], [100, 50]], "content": content });
        for n in [card("X", 0.0, json!({ "textBlock": { "_0": { "text": "Meta: sexta" } } })), card("T", 200.0, json!({ "fileTree": { "_0": { "rootPath": dir.to_string_lossy() } } }))] { w["nodes"].as_array_mut().unwrap().push(n); }
        w["terminalLinks"] = json!([{ "id": "l1", "terminalId": A, "targetId": "X" }, { "id": "l2", "terminalId": A, "targetId": "T" }, { "id": "l3", "terminalId": A, "region": { "x": -10, "y": 490, "width": 150, "height": 80 } },
            { "id": "l4", "terminalId": B, "targetId": "X" }, { "id": "l5", "terminalId": A, "targetId": "gone" }]);
        let facade = Facade::new(Supervisor::stand_in(|ty, p| { let r = crate::team::handle(ty, p).unwrap(); Ok(r["result"].clone()) }, |_| {}),
            Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": w })], ..Fake::default() }), "C:\\data", None);
        let list = facade.query("listReachable", &json!({ "fromTerminalId": A })).unwrap().unwrap();
        let tree = crate::win_basename(&dir.to_string_lossy()).to_string();
        assert_eq!(list["links"], json!([{ "id": "l1", "name": "Meta: sexta", "kind": "text", "target": "X" }, { "id": "l2", "name": tree, "kind": "fileTree", "target": "T" }, { "id": "l3", "name": "Área 1", "kind": "region", "target": null }]));
        let see = |name: &str| facade.query("see", &json!({ "fromTerminalId": A, "target": name })).unwrap().unwrap();
        assert_eq!(see("meta: SEXTA"), json!({ "text": "Meta: sexta" }));
        assert_eq!(see(&tree)["text"], format!("{}\na.md\nsrc/", dir.display()));
        assert_eq!(see("Área 1")["text"], "text: Meta: sexta\n(no picture: not available here)");
        assert!(see("Nada")["error"].as_str().unwrap().contains("run orkestri list"));
        let _ = std::fs::remove_dir_all(dir);
    }

    // BUGS #66 (owner, 2026-11-19): a VSCodium card linked to a terminal is listed as an app by its name and `code`
    // reaches its program (the desktop's bridge); an app card linked only to another terminal is out of reach.
    // BUGS #110: a block linked to a terminal is listed with its chain, and every block of the chain is driven by name.
    #[test]
    fn a_linked_block_reaches_its_chain() {
        let mut w = workspace();
        let block = |id: &str, x: i64, name: &str| json!({ "id": id, "frame": [[x, 0], [380, 440]], "content": { "serviceBlock": { "_0": { "name": name, "type": "n8n-nodes-base.code" } } } });
        w["nodes"].as_array_mut().unwrap().extend([block("K1", 0, "Gatilho"), block("K2", 500, "Busca"), block("K3", 1000, "Sozinho")]);
        w["cellConnections"] = json!([{ "id": "c1", "cellNodeIdA": "K1", "cellNodeIdB": "K2" }]);
        w["terminalLinks"] = json!([{ "id": "l1", "terminalId": A, "targetId": "K1" }]);
        let facade = Facade::new(Supervisor::stand_in(|ty, p| { let r = crate::team::handle(ty, p).unwrap(); Ok(r["result"].clone()) }, |_| {}),
            Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": w })], ..Fake::default() }), "C:\\data", None);
        let list = facade.query("listReachable", &json!({ "fromTerminalId": A })).unwrap().unwrap();
        assert_eq!(list["links"], json!([{ "id": "l1", "name": "Gatilho", "kind": "block", "target": "K1", "members": ["Gatilho", "Busca"] }]));
        let code = |name: &str| facade.query("codeOp", &json!({ "fromTerminalId": A, "target": name, "op": "read", "args": [] })).unwrap().unwrap();
        assert_eq!(code("busca"), json!({ "error": "app cards are not available here" }), "a block of the chain reached the desktop");
        assert!(code("Sozinho")["error"].as_str().unwrap().contains("No app card named"), "not in the chain");
    }

    #[test]
    fn a_linked_app_card_is_listed_and_driven_by_name() {
        let mut w = workspace();
        for id in ["V", "V2"] { w["nodes"].as_array_mut().unwrap().push(json!({ "id": id, "frame": [[0, 0], [900, 628]], "content": { "appWindow": { "_0": { "app": "orkestri.vscodium/vscodium", "name": "VSCodium" } } } })); }
        // BUGS #83: a web app's portal card (n8n) is driven the same way.
        w["nodes"].as_array_mut().unwrap().push(json!({ "id": "N", "content": { "portal": { "_0": { "name": "n8n", "url": "http://127.0.0.1:5800/", "app": "orkestri.n8n/n8n" } } } }));
        w["nodes"].as_array_mut().unwrap().push(json!({ "id": "N2", "content": { "portal": { "_0": { "name": "Fluxos", "url": "http://127.0.0.1:5801/", "app": "orkestri.n8n/n8n" } } } }));
        w["portalConnections"] = json!([{ "id": "p1", "terminalId": A, "portalNodeId": "N2" }]);
        w["terminalLinks"] = json!([{ "id": "l1", "terminalId": A, "targetId": "V" }, { "id": "l2", "terminalId": B, "targetId": "V2" }, { "id": "l3", "terminalId": B, "targetId": "N" }]);
        let facade = Facade::new(Supervisor::stand_in(|ty, p| { let r = crate::team::handle(ty, p).unwrap(); Ok(r["result"].clone()) }, |_| {}),
            Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": w })], ..Fake::default() }), "C:\\data", None);
        let list = facade.query("listReachable", &json!({ "fromTerminalId": A })).unwrap().unwrap();
        assert_eq!(list["links"], json!([{ "id": "l1", "name": "VSCodium", "kind": "app", "target": "V" }]));
        let code = |from: &str, name: &str| facade.query("codeOp", &json!({ "fromTerminalId": from, "target": name, "op": "editors", "args": [] })).unwrap().unwrap();
        assert_eq!(code(A, "vscodium"), json!({ "error": "app cards are not available here" }), "reached the desktop");
        assert!(code(A, "Outro")["error"].as_str().unwrap().contains("No app card named"));
        assert_eq!(code(B, "N8N"), json!({ "error": "app cards are not available here" }), "a web app's card reached the desktop");
        assert!(code(A, "n8n")["error"].as_str().unwrap().contains("No app card named"), "linked to the other terminal");
        assert_eq!(code(A, "fluxos"), json!({ "error": "app cards are not available here" }), "a portal connection, as `portal` finds it");
    }

    // BUGS #97: an extension's terminal (a window card marked `terminal`, its id the card's) is a terminal: linked to a
    // native one by `connections`, each lists the other, it is the caller of its own `orkestri`, and `code` drives it.
    #[test]
    fn an_extension_terminal_is_a_terminal() {
        let mut w = workspace();
        const X: &str = "33333333-3333-4333-8333-333333333333";
        w["nodes"].as_array_mut().unwrap().push(json!({ "id": X, "content": { "appWindow": { "_0": { "app": "orkestri.wezterm/wezterm", "name": "WezTerm", "terminal": true, "id": X, "agentType": "extension" } } } }));
        w["nodes"].as_array_mut().unwrap().push(json!({ "id": "V", "content": { "appWindow": { "_0": { "app": "orkestri.vscodium/vscodium", "name": "VSCodium" } } } }));
        w["connections"].as_array_mut().unwrap().push(json!({ "id": "c2", "terminalIdA": A, "terminalIdB": X }));
        let facade = Facade::new(Supervisor::stand_in(|ty, p| { let r = crate::team::handle(ty, p).unwrap(); Ok(r["result"].clone()) }, |_| {}),
            Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": w })], ..Fake::default() }), "C:\\data", None);
        let names = |from: &str| facade.query("listReachable", &json!({ "fromTerminalId": from })).unwrap().unwrap()["terminals"].as_array().unwrap().iter().map(|t| t["name"].clone()).collect::<Vec<_>>();
        assert!(names(A).contains(&json!("WezTerm")), "{:?}", names(A));
        assert_eq!(names(X), [json!("Alpha")], "its own orkestri finds it as the caller");
        assert_eq!(facade.query("resolveTarget", &json!({ "fromTerminalId": A, "name": "WezTerm" })).unwrap().unwrap()["agentType"], "extension");
        assert_eq!(facade.query("codeOp", &json!({ "fromTerminalId": A, "target": "wezterm", "op": "read", "args": [] })).unwrap().unwrap(), json!({ "error": "app cards are not available here" }), "reached the desktop");
        assert!(terminal_of(&json!({ "content": { "appWindow": { "_0": { "app": "a/b", "name": "VSCodium" } } } })).is_none(), "a window card that is no terminal");
    }

    // BUGS #105: an extension's terminal is an area's member and links to an area as a native one: a group linked to a
    // native terminal reaches it (asked as a member, its screen in `see`), and a group it links reaches each member.
    #[test]
    fn an_extension_terminal_joins_and_links_groups() {
        const X: &str = "33333333-3333-4333-8333-333333333333";
        const M: &str = "44444444-4444-4444-8444-444444444444";
        let warp = |group: &str| json!({ "id": X, "groupId": group, "frame": [[0, 0], [100, 50]], "content": { "appWindow": { "_0": { "app": "orkestri.warp-oss/warp", "name": "Warp OSS", "terminal": true, "id": X, "agentType": "extension" } } } });
        let term = |id: &str, name: &str, group: Value| json!({ "id": id, "groupId": group, "frame": [[0, 0], [100, 50]], "content": { "terminal": { "_0": { "id": id, "name": name } } } });
        let w = json!({ "id": W, "groups": [{ "id": "G", "name": "Equipe" }, { "id": "H", "name": "Outra" }],
            "nodes": [term(A, "Alfa", Value::Null), warp("G"), term(B, "Beta", json!("G")), term(M, "Gama", json!("H"))], "connections": [],
            "terminalLinks": [{ "id": "lg", "terminalId": A, "targetId": "G" }, { "id": "lh", "terminalId": X, "targetId": "H" }] });
        let fake = Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": w })], ..Fake::default() });
        fake.files.lock().unwrap().insert(format!("screen:{X}"), "PS C:\\> npm test\nok".into());
        let facade = Facade::new(Supervisor::stand_in(|ty, p| Ok(crate::team::handle(ty, p).unwrap()["result"].clone()), |_| {}), fake, "C:\\data", None);
        let resolve = |from: &str, name: &str| facade.query("resolveTarget", &json!({ "fromTerminalId": from, "name": name })).unwrap().unwrap();
        assert_eq!(resolve(A, "equipe"), json!({ "outcome": "group", "name": "Equipe", "members": ["Warp OSS", "Beta"] }));
        assert_eq!(resolve(A, "Warp OSS"), json!({ "outcome": "ok", "terminalId": X, "connectionId": "lg", "agentType": "extension" }));
        let see = facade.query("see", &json!({ "fromTerminalId": A, "target": "Equipe" })).unwrap().unwrap()["text"].clone();
        assert!(see.as_str().unwrap().starts_with("terminal \"Warp OSS\":\n  PS C:\\> npm test\n  ok\nterminal \"Beta\""), "{see}");
        // From inside the card: its group link, by the group's name, asked as a whole; a member answers back.
        assert_eq!(facade.reachable(X).unwrap()["links"], json!([{ "id": "lh", "name": "Outra", "kind": "group", "target": "H", "members": ["Gama"] }]));
        assert_eq!(resolve(X, "outra"), json!({ "outcome": "group", "name": "Outra", "members": ["Gama"] }));
        assert_eq!(resolve(M, "Warp OSS")["outcome"], "ok");
    }

    /// A desktop of one workspace that takes changes, and runs a cell by saying so.
    struct Docs(Mutex<Value>);
    impl Desktop for Docs {
        fn workspaces(&self) -> Vec<Value> { vec![json!({ "generation": "g", "workspace": self.0.lock().unwrap().clone() })] }
        fn mutate(&self, _: &str, _: &Value, apply: &mut dyn FnMut(&mut Value)) -> Result<(), String> { apply(&mut self.0.lock().unwrap()); Ok(()) }
        fn preferences(&self) -> Value { json!({}) }
        fn set_preferences(&self, _: Value) {}
        fn read_note(&self, _: &str, _: &str) -> Option<String> { None }
        fn write_note(&self, _: &str, _: &str, _: &str) -> Result<(), String> { Ok(()) }
        fn is_running(&self, _: &str) -> bool { true }
        fn visible_text(&self, _: &str, _: usize) -> String { String::new() }
        fn bracketed_paste(&self, _: &str) -> bool { false }
        fn write(&self, _: &str, _: &str) {}
        fn start_terminal(&self, _: &str, _: &Value) -> Result<(), String> { Ok(()) }
        fn stop_terminal(&self, _: &str) -> Result<Value, String> { Ok(json!({})) }
        fn cell_op(&self, _: &str, node: &str, op: &str) -> Result<String, String> { Ok(format!("{op} {node}")) }
        fn cells_on(&self) -> bool { self.0.lock().unwrap()["cellsOff"] != true }
        fn svg_picture(&self, svg: &str) -> Result<String, String> { if svg.starts_with("<svg") { Ok(format!("C:\\shots\\{}.png", svg.len())) } else { Err("bad SVG: not an SVG".into()) } }
    }

    // BUGS #116 (owner, 2026-11-20): `draw` makes a board beside the terminal, linked to it, and later replaces its
    // picture (no second board); a bad SVG changes nothing; `see` answers the picture; a board of another's is refused.
    #[test]
    fn a_board_is_drawn_beside_its_terminal_then_redrawn_and_seen() {
        let w = json!({ "id": W, "nodes": [{ "id": A, "frame": [[0, 0], [600, 400]], "content": { "terminal": { "_0": { "id": A, "name": "Alfa" } } } },
            { "id": "O", "frame": [[0, 900], [560, 448]], "content": { "board": { "_0": { "name": "Deles", "svg": "" } } } }] });
        let docs = Arc::new(Docs(Mutex::new(w)));
        let facade = Facade::new(Supervisor::stand_in(|ty, p| Ok(crate::team::handle(ty, p).unwrap()["result"].clone()), |_| {}), docs.clone(), "C:\\data", None);
        let draw = |name: &str, svg: &str| facade.query("drawOp", &json!({ "fromTerminalId": A, "target": name, "svg": svg })).unwrap().unwrap();
        let boards = || docs.0.lock().unwrap()["nodes"].as_array().unwrap().iter().filter(|n| crate::board::fields(n).is_some()).cloned().collect::<Vec<_>>();
        assert_eq!(draw("Fluxo", "not svg"), json!({ "error": "bad SVG: not an SVG" }));
        assert_eq!(boards().len(), 1, "a bad SVG makes nothing");
        assert_eq!(draw("Fluxo", "<svg a/>"), json!({ "text": "created board \"Fluxo\" (picture: C:\\shots\\8.png)" }));
        let made = boards()[1].clone();
        let x = made["frame"][0][0].as_f64().unwrap();
        assert!(x >= 640.0 && made["frame"][1] == json!([560, 448]), "right of the terminal: {}", made["frame"]);
        assert_eq!(docs.0.lock().unwrap()["terminalLinks"][0]["targetId"], made["id"]);
        assert_eq!(facade.reachable(A).unwrap()["links"], json!([{ "id": docs.0.lock().unwrap()["terminalLinks"][0]["id"], "name": "Fluxo", "kind": "board", "target": made["id"] }]));
        assert_eq!(draw(" fluxo ", "<svg b c/>"), json!({ "text": "updated board \"fluxo\" (picture: C:\\shots\\10.png)" }));
        assert_eq!((boards().len(), crate::board::fields(&boards()[1]).unwrap()["svg"].clone()), (2, json!("<svg b c/>")), "the same board, its picture replaced");
        assert!(draw("Fluxo", "bad").get("error").is_some());
        assert_eq!(crate::board::fields(&boards()[1]).unwrap()["svg"], "<svg b c/>", "kept after a bad SVG");
        assert_eq!(facade.query("see", &json!({ "fromTerminalId": A, "target": "FLUXO" })).unwrap().unwrap()["text"], "picture: C:\\shots\\10.png");
        assert!(draw("Deles", "<svg/>")["error"].as_str().unwrap().contains("not linked to you"));
        assert!(draw("", "<svg/>")["error"].as_str().unwrap().contains("name"));
    }

    // BUGS #194, #201 (owner, 2026-11-24): a tasks, checklist or calendar card linked to the terminal is read as JSON and
    // written whole by its name; its kind and name stay; a card not linked, or not JSON, changes nothing.
    #[test]
    fn a_linked_list_card_is_read_and_written_by_name() {
        let w = json!({ "id": W, "nodes": [{ "id": A, "frame": [[0, 0], [600, 400]], "content": { "terminal": { "_0": { "id": A, "name": "Alfa" } } } },
            { "id": "K", "frame": [[700, 0], [760, 560]], "content": { "kind": "tasks", "tasks": { "_0": { "name": "Tarefas", "columns": [{ "id": "todo", "title": "A fazer" }], "tasks": [] } } } },
            { "id": "C", "frame": [[0, 600], [380, 420]], "content": { "kind": "checklist", "checklist": { "_0": { "name": "Checklist", "items": [] } } } }],
            "terminalLinks": [{ "id": "lk", "terminalId": A, "targetId": "K" }] });
        let docs = Arc::new(Docs(Mutex::new(w)));
        let facade = Facade::new(Supervisor::stand_in(|ty, p| Ok(crate::team::handle(ty, p).unwrap()["result"].clone()), |_| {}), docs.clone(), "C:\\data", None);
        let card = |op: &str, target: &str, json: &str| facade.query("cardOp", &json!({ "fromTerminalId": A, "op": op, "target": target, "json": json })).unwrap().unwrap();
        let read = card("read", " tarefas ", "");
        assert!(read["text"].as_str().unwrap().starts_with("tasks \"Tarefas\"\n{"), "{read}");
        assert_eq!(card("write", "Tarefas", r#"{ "tasks": [{ "id": "t1", "title": "Revisar", "column": "todo" }], "name": "Outro" }"#), json!({ "text": "updated tasks \"Tarefas\"" }));
        let fields = docs.0.lock().unwrap()["nodes"][1]["content"]["tasks"]["_0"].clone();
        assert_eq!((fields["tasks"][0]["title"].clone(), fields["name"].clone(), fields["columns"][0]["id"].clone()), (json!("Revisar"), json!("Tarefas"), json!("todo")));
        assert!(card("write", "Tarefas", "not json")["error"].as_str().unwrap().starts_with("Not JSON"));
        assert!(card("write", "Tarefas", "[1]")["error"].as_str().unwrap().contains("JSON object"));
        assert!(card("read", "Checklist", "")["error"].as_str().unwrap().contains("is linked to you"), "a card not linked to the caller");
        assert_eq!(facade.reachable(A).unwrap()["links"], json!([{ "id": "lk", "name": "Tarefas", "kind": "tasks", "target": "K" }]));
    }

    // BUGS #75 (owner, 2026-11-19): a terminal linked to one cell of a pipeline reaches the pipeline's cells by name: it
    // sees them, makes a cell chained after one (placed under it, linked to the terminal), edits and runs them.
    #[test]
    fn a_linked_cell_and_its_pipeline_are_seen_made_edited_and_run_by_name() {
        let cell = |id: &str, y: i64, name: &str| json!({ "id": id, "frame": [[0, y], [520, 320]], "content": { "notebookCell": { "_0": { "name": name, "code": format!("# {name}"), "outputs": [] } } } });
        let w = json!({ "id": W, "nodes": [{ "id": A, "frame": [[-700, 0], [600, 400]], "content": { "terminal": { "_0": { "id": A, "name": "Alfa" } } } },
            cell("L", 0, "Load"), cell("S", 400, "Show"), cell("O", 2000, "Other")],
            "terminalLinks": [{ "id": "l1", "terminalId": A, "targetId": "L" }], "cellConnections": [{ "id": "c1", "cellNodeIdA": "L", "cellNodeIdB": "S" }] });
        let docs = Arc::new(Docs(Mutex::new(w)));
        let facade = Facade::new(Supervisor::stand_in(|ty, p| Ok(crate::team::handle(ty, p).unwrap()["result"].clone()), |_| {}), docs.clone(), "C:\\data", None);
        assert_eq!(facade.reachable(A).unwrap()["links"], json!([{ "id": "l1", "name": "Notebook", "kind": "notebook", "target": "L", "members": ["Load", "Show"] }]));
        // BUGS #600: the notebook is seen whole, by its name.
        assert_eq!(facade.query("see", &json!({ "fromTerminalId": A, "target": "notebook" })).unwrap().unwrap()["text"], "cell \"Load\" [ ], 1 of 2 in its pipeline\ncode:\n  # Load\noutputs: none\n\ncell \"Show\" [ ], 2 of 2 in its pipeline\ncode:\n  # Show\noutputs: none");
        let op = |params: Value| { let mut p = json!({ "fromTerminalId": A }); p.as_object_mut().unwrap().extend(params.as_object().unwrap().clone()); facade.query("cellOp", &p).unwrap().unwrap() };
        assert_eq!(facade.query("see", &json!({ "fromTerminalId": A, "target": "show" })).unwrap().unwrap()["text"], "cell \"Show\" [ ], 2 of 2 in its pipeline\ncode:\n  # Show\noutputs: none");
        assert!(op(json!({ "op": "read", "target": "Other" }))["error"].as_str().unwrap().contains("No cell named \"Other\""), "a cell nobody linked");
        assert_eq!(op(json!({ "op": "new", "target": "Plot", "after": "Show", "code": "plt" })), json!({ "text": "created cell \"Plot\" after \"Show\"" }));
        assert!(op(json!({ "op": "new", "target": "load", "code": "" }))["error"].as_str().unwrap().contains("already a cell named"));
        let d = docs.0.lock().unwrap().clone();
        let plot = d["nodes"].as_array().unwrap().iter().find(|n| crate::cells::fields(n).is_some_and(|f| f["name"] == "Plot")).unwrap().clone();
        let id = plot["id"].as_str().unwrap();
        assert_eq!((plot["frame"].clone(), crate::cells::chain_of(&d, id)), (json!([[0, 760], [520, 320]]), vec!["L".to_string(), "S".into(), id.into()]), "under the cell it follows");
        assert_eq!((d["terminalLinks"][1]["terminalId"].clone(), d["terminalLinks"][1]["targetId"].clone()), (json!(A), json!(id)));
        assert_eq!(op(json!({ "op": "edit", "target": "PLOT", "code": "plt.show()" })), json!({ "text": "saved" }));
        assert_eq!(crate::cells::fields(docs.0.lock().unwrap()["nodes"].as_array().unwrap().last().unwrap()).unwrap()["code"], "plt.show()");
        assert_eq!(op(json!({ "op": "run", "target": "Plot", "pipeline": true })), json!({ "text": format!("pipeline {id}") }), "reached the desktop");
        assert_eq!(op(json!({ "op": "run", "target": "Load" })), json!({ "text": "run L" }));
        // BUGS #90: added after a cell in the middle of the pipeline, a cell goes between it and the next one.
        assert_eq!(op(json!({ "op": "new", "target": "Clean", "after": "Load", "code": "" })), json!({ "text": "created cell \"Clean\" after \"Load\"" }));
        let d = docs.0.lock().unwrap().clone();
        let clean = d["nodes"].as_array().unwrap().iter().find(|n| crate::cells::fields(n).is_some_and(|f| f["name"] == "Clean")).unwrap()["id"].as_str().unwrap().to_owned();
        assert_eq!(crate::cells::chain_of(&d, "L"), vec!["L".to_string(), clean.clone(), "S".into(), id.into()]);
        assert_eq!(d["nodes"].as_array().unwrap().iter().find(|n| n["id"] == "S").unwrap()["frame"], json!([[0, 760], [520, 320]]), "the next one moved down");
        // BUGS #86: without the Jupyter extension the cells do not exist: one line says where to get it.
        docs.0.lock().unwrap()["cellsOff"] = json!(true);
        assert_eq!(op(json!({ "op": "read", "target": "Load" }))["error"], "Notebook cells need the Jupyter extension: install or enable it in the store (Loja)");
    }

    /// A desktop that takes changes and stores a file card as the app does: the original referred to, or (`copy`, and
    /// always for a file of the media folder) the card's own copy there.
    struct Drops { doc: Mutex<Value>, media: std::path::PathBuf, copy: Mutex<bool> }
    impl Desktop for Drops {
        fn workspaces(&self) -> Vec<Value> { vec![json!({ "generation": "g", "workspace": self.doc.lock().unwrap().clone() })] }
        fn mutate(&self, _: &str, _: &Value, apply: &mut dyn FnMut(&mut Value)) -> Result<(), String> { apply(&mut self.doc.lock().unwrap()); Ok(()) }
        fn preferences(&self) -> Value { json!({}) }
        fn set_preferences(&self, _: Value) {}
        fn read_note(&self, _: &str, _: &str) -> Option<String> { None }
        fn write_note(&self, _: &str, _: &str, _: &str) -> Result<(), String> { Ok(()) }
        fn is_running(&self, _: &str) -> bool { true }
        fn visible_text(&self, _: &str, _: usize) -> String { String::new() }
        fn bracketed_paste(&self, _: &str) -> bool { false }
        fn write(&self, _: &str, _: &str) {}
        fn start_terminal(&self, _: &str, _: &Value) -> Result<(), String> { Ok(()) }
        fn stop_terminal(&self, _: &str) -> Result<Value, String> { Ok(json!({})) }
        fn create_node(&self, _: &str, node: &Value) -> Result<(), String> {
            let mut file = node["content"]["file"].clone();
            let original = std::path::PathBuf::from(file["storageMode"]["originalPath"].as_str().unwrap());
            let base = crate::win_basename(&original.to_string_lossy()).to_string();
            file["storageMode"] = if original.parent() == Some(self.media.as_path()) { json!({ "embedded": { "filename": base } }) }
                else if *self.copy.lock().unwrap() { std::fs::copy(&original, self.media.join(format!("copy-{base}"))).unwrap(); json!({ "embedded": { "filename": format!("copy-{base}") } }) }
                else { json!({ "referenced": { "originalPath": original } }) };
            let f = &node["frame"];
            let mut stored = node.clone();
            (stored["frame"], stored["content"]) = (json!([[f["x"], f["y"]], [f["width"], f["height"]]]), json!({ "file": { "_0": file } }));
            self.doc.lock().unwrap()["nodes"].as_array_mut().unwrap().push(stored);
            Ok(())
        }
        fn attached_path(&self, _: &str, id: &str) -> Option<String> {
            let doc = self.doc.lock().unwrap();
            let mode = &doc["nodes"].as_array()?.iter().find(|n| n["id"] == id)?["content"]["file"]["_0"]["storageMode"];
            let path = mode["embedded"]["filename"].as_str().map(|f| self.media.join(f)).or(mode["referenced"]["originalPath"].as_str().map(std::path::PathBuf::from))?;
            path.is_file().then(|| path.to_string_lossy().into_owned())
        }
        fn screen_picture(&self, _: &str) -> Result<String, String> {
            let path = self.media.join("screen-1.png");
            std::fs::write(&path, png(800, 600)).unwrap();
            Ok(path.to_string_lossy().into_owned())
        }
    }
    fn png(w: u32, h: u32) -> Vec<u8> { [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..], &w.to_be_bytes(), &h.to_be_bytes()].concat() }

    // BUGS #115 (owner, 2026-11-20): `open` puts a file beside its terminal, in free space, as a card linked to it and as
    // large as its picture; the same path again is the same card (renamed, in front, linked to another caller once);
    // `list` gives its path, `see` a picture's size, a text's text; a copy is refreshed from its original; `shot` opens
    // a picture of the screen.
    #[test]
    fn an_opened_file_is_one_card_beside_its_terminal() {
        let dir = crate::temp_dir("orkestri-open-");
        let media = dir.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let (shot, notes, data, photo) = (dir.join("shot.png"), dir.join("notes.txt"), dir.join("data.bin"), dir.join("photo.png"));
        std::fs::write(&shot, png(1920, 1080)).unwrap();
        std::fs::write(&notes, "olá\n").unwrap();
        std::fs::write(&data, [0u8, 1, 2]).unwrap();
        std::fs::write(&photo, png(100, 50)).unwrap();
        let w = json!({ "id": W, "nodes": [
            { "id": A, "frame": [[0, 0], [600, 400]], "content": { "terminal": { "_0": { "id": A, "name": "Alfa" } } } },
            { "id": B, "frame": [[0, 2000], [600, 400]], "content": { "terminal": { "_0": { "id": B, "name": "Beta" } } } },
            { "id": "C", "frame": [[0, 4000], [600, 400]], "content": { "terminal": { "_0": { "id": "C", "name": "Gama" } } } },
            { "id": "X", "frame": [[640, 0], [300, 300]], "content": { "textBlock": { "_0": { "text": "no caminho" } } } }] });
        let drops = Arc::new(Drops { doc: Mutex::new(w), media: media.clone(), copy: Mutex::new(false) });
        let facade = Facade::new(Supervisor::stand_in(|ty, p| Ok(crate::team::handle(ty, p).unwrap()["result"].clone()), |_| {}), drops.clone(), "C:\\data", None);
        let open = |from: &str, path: &std::path::Path, name: Option<&str>| {
            let mut p = json!({ "method": "open", "fromTerminalId": from, "target": path.to_string_lossy() });
            if let Some(n) = name { p["name"] = json!(n); }
            facade.query("openOp", &p).unwrap().unwrap()
        };
        let files = || drops.doc.lock().unwrap()["nodes"].as_array().unwrap().iter().filter(|n| n["content"]["file"].is_object()).cloned().collect::<Vec<_>>();
        let links = || drops.doc.lock().unwrap()["terminalLinks"].as_array().unwrap().clone();
        let see = |name: &str| facade.query("see", &json!({ "fromTerminalId": A, "target": name })).unwrap().unwrap()["text"].clone();
        let at = |p: &std::path::Path| p.to_string_lossy().into_owned();
        assert_eq!(open(A, &shot, None), json!({ "text": "opened \"shot.png\"" }));
        let card = files()[0].clone();
        assert_eq!(card["frame"][1], json!([480.0, 270.0]), "a picture at its own size, 480 by 360 at most");
        assert!(frame(&card)[0] >= 640.0 && !overlaps(frame(&card), [640.0, 0.0, 300.0, 300.0]), "right of its terminal, in free space: {}", card["frame"]);
        assert_eq!((links().len(), links()[0]["terminalId"].clone(), links()[0]["targetId"].clone()), (1, json!(A), card["id"].clone()));
        assert_eq!(facade.reachable(A).unwrap()["links"][0]["path"], at(&shot));
        assert_eq!(see("SHOT.png"), format!("{}\nimage 1920x1080, 24 B", at(&shot)));
        assert_eq!(open(A, &shot, Some("Tela")), json!({ "text": "opened \"Tela\"" }));
        assert_eq!(open(B, &dir.join("SHOT.PNG"), None), json!({ "text": "opened \"Tela\"" }), "the same path in other letters");
        assert_eq!((files().len(), links().len(), links()[1]["terminalId"].clone()), (1, 2, json!(B)));
        assert_eq!((files()[0]["content"]["file"]["_0"]["displayName"].clone(), files()[0]["zIndex"].clone()), (json!("Tela"), json!(3)), "renamed, in front");
        assert_eq!(open(A, &notes, None)["text"], "opened \"notes.txt\"");
        assert_eq!(see("notes.txt"), format!("{}\nolá\n", at(&notes)));
        assert_eq!(files()[1]["frame"][1], json!([260.0, 150.0]));
        open(A, &data, None);
        assert_eq!(see("data.bin"), format!("{}\nbin file, 3 B", at(&data)));
        let made = files();
        assert!(made.iter().enumerate().all(|(i, a)| made[i + 1..].iter().all(|b| !overlaps(frame(a), frame(b)))), "no card over another");
        assert_eq!(open(A, &dir.join("gone.png"), None)["error"], format!("{}: not a file", at(&dir.join("gone.png"))));
        // With copies on: the card's own copy, refreshed when its original is opened again (by a terminal with no picture
        // yet: another picture of A's would go into an album, BUGS #296).
        *drops.copy.lock().unwrap() = true;
        assert_eq!(open("C", &photo, None)["text"], "opened \"photo.png\"");
        std::fs::write(&photo, png(200, 100)).unwrap();
        open("C", &photo, None);
        assert_eq!((files().len(), std::fs::read(media.join("copy-photo.png")).unwrap()), (4, png(200, 100)));
        assert_eq!(facade.query("see", &json!({ "fromTerminalId": "C", "target": "photo.png" })).unwrap().unwrap()["text"], format!("{}\nimage 200x100, 24 B", at(&media.join("copy-photo.png"))));
        let screen = facade.query("openOp", &json!({ "method": "shot", "fromTerminalId": A })).unwrap().unwrap();
        assert_eq!(screen["text"], format!("opened \"screen-1.png\": {}", at(&media.join("screen-1.png"))));
        assert_eq!(files()[4]["content"]["file"]["_0"]["storageMode"], json!({ "embedded": { "filename": "screen-1.png" } }));
        let _ = std::fs::remove_dir_all(dir);
    }

    // BUGS #524 (owner, 2026-12-08): `--name` of a file card linked to the caller puts the new picture in that card, where
    // it is: one it opened (the file referred to, no album) or one a person pasted (a new copy of its own, the old one kept).
    #[test]
    fn a_named_card_takes_the_new_picture() {
        let dir = crate::temp_dir("orkestri-swap-");
        let media = dir.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let (one, two, pasted) = (dir.join("one.png"), dir.join("two.png"), media.join("pasted.png"));
        for p in [&one, &two, &pasted] { std::fs::write(p, png(100, 50)).unwrap(); }
        let w = json!({ "id": W, "nodes": [{ "id": A, "frame": [[0, 0], [600, 400]], "content": { "terminal": { "_0": { "id": A, "name": "Alfa" } } } },
            { "id": "P", "frame": [[700, 0], [300, 200]], "content": { "file": { "_0": { "displayName": "Colada", "storageMode": { "embedded": { "filename": "pasted.png" } } } } } }],
            "terminalLinks": [{ "id": "lp", "terminalId": A, "targetId": "P" }] });
        let drops = Arc::new(Drops { doc: Mutex::new(w), media: media.clone(), copy: Mutex::new(false) });
        let facade = Facade::new(Supervisor::stand_in(|ty, p| Ok(crate::team::handle(ty, p).unwrap()["result"].clone()), |_| {}), drops.clone(), "C:\\data", None);
        let open = |path: &std::path::Path, name: &str| facade.query("openOp", &json!({ "method": "open", "fromTerminalId": A, "target": path.to_string_lossy(), "name": name })).unwrap().unwrap()["text"].clone();
        let files = || drops.doc.lock().unwrap()["nodes"].as_array().unwrap().iter().filter(|n| n["content"]["file"].is_object()).cloned().collect::<Vec<_>>();
        assert_eq!(open(&one, "Tela"), "opened \"Tela\"");
        assert_eq!(open(&two, "TELA"), "opened \"TELA\"");
        assert_eq!(files().len(), 2, "no new card, no album");
        assert_eq!((files()[1]["content"]["file"]["_0"]["storageMode"].clone(), files()[1]["content"]["file"]["_0"]["sourcePath"].clone()),
            (json!({ "referenced": { "originalPath": two.to_string_lossy() } }), json!(two.to_string_lossy())));
        assert_eq!(open(&two, "Colada"), "opened \"Colada\"", "the named card wins over the card of the same path");
        let p = files()[0]["content"]["file"]["_0"].clone();
        let copy = p["storageMode"]["embedded"]["filename"].as_str().unwrap().to_owned();
        assert!(copy != "pasted.png" && copy.ends_with(".png") && media.join(&copy).is_file() && pasted.is_file(), "{p}");
        assert_eq!((files().len(), files()[0]["frame"].clone()), (2, json!([[700, 0], [300, 200]])), "where it was");
        // BUGS #525: a pinned picture card takes every next picture, with no name given.
        drops.doc.lock().unwrap()["nodes"][1]["content"]["file"]["_0"]["fixed"] = json!(true);
        let three = dir.join("three.png");
        std::fs::write(&three, png(100, 50)).unwrap();
        assert_eq!(facade.query("openOp", &json!({ "method": "open", "fromTerminalId": A, "target": three.to_string_lossy() })).unwrap().unwrap()["text"], "opened \"Colada\"");
        assert_eq!((files().len(), files()[0]["content"]["file"]["_0"]["sourcePath"].clone()), (2, json!(three.to_string_lossy())), "no new card, no album");
        let _ = std::fs::remove_dir_all(dir);
    }

    // BUGS #296 (owner, 2026-11-25): a terminal's pictures opened one after another go into one album card.
    #[test]
    fn a_terminals_pictures_go_into_one_album() {
        let dir = crate::temp_dir("orkestri-album-");
        let (one, two, three) = (dir.join("one.png"), dir.join("two.png"), dir.join("three.png"));
        for p in [&one, &two, &three] { std::fs::write(p, png(100, 50)).unwrap(); }
        let w = json!({ "id": W, "nodes": [{ "id": A, "frame": [[0, 0], [600, 400]], "content": { "terminal": { "_0": { "id": A, "name": "Alfa" } } } }] });
        let drops = Arc::new(Drops { doc: Mutex::new(w), media: dir.join("media"), copy: Mutex::new(false) });
        let facade = Facade::new(Supervisor::stand_in(|ty, p| Ok(crate::team::handle(ty, p).unwrap()["result"].clone()), |_| {}), drops.clone(), "C:\\data", None);
        let open = |path: &std::path::Path| facade.query("openOp", &json!({ "method": "open", "fromTerminalId": A, "target": path.to_string_lossy() })).unwrap().unwrap()["text"].clone();
        assert_eq!(open(&one), "opened \"one.png\"");
        assert_eq!(open(&two), "opened in \"Álbum\" (2 pictures)");
        assert_eq!(open(&three), "opened in \"Álbum\" (3 pictures)");
        let doc = drops.doc.lock().unwrap().clone();
        let cards: Vec<&Value> = doc["nodes"].as_array().unwrap().iter().filter(|n| n["id"] != A).collect();
        assert_eq!(cards.len(), 1, "one card, the album");
        let at = |p: &std::path::Path| json!(p.to_string_lossy());
        assert_eq!(cards[0]["content"]["album"]["_0"]["images"], json!([at(&one), at(&two), at(&three)]));
        assert_eq!(cards[0]["frame"][1], json!([480.0, 360.0]), "as large as its pictures need");
        let seen = facade.query("see", &json!({ "fromTerminalId": A, "target": "Álbum" })).unwrap().unwrap()["text"].as_str().unwrap().to_owned();
        assert!(seen.starts_with("album of 3 pictures:") && seen.contains("image 100x50"), "{seen}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn picture_sizes_are_read_from_their_headers() {
        let gif = [&b"GIF89a"[..], &640u16.to_le_bytes(), &480u16.to_le_bytes()].concat();
        let mut bmp = vec![0u8; 26];
        bmp[..2].copy_from_slice(b"BM");
        (bmp[18..22].copy_from_slice(&800i32.to_le_bytes()), bmp[22..26].copy_from_slice(&(-600i32).to_le_bytes()));
        // A JPEG: an APP0 segment, then the frame header (height 300, width 400).
        let jpeg = [&[0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 17, 8][..], &300u16.to_be_bytes(), &400u16.to_be_bytes()].concat();
        assert_eq!([png(1920, 1080), gif, bmp, jpeg].map(|b| picture_size(&b)), [Some((1920, 1080)), Some((640, 480)), Some((800, 600)), Some((400, 300))]);
        assert_eq!((picture_size(b"RIFF....WEBP"), picture_size(&png(1, 1)[..20])), (None, None));
        assert!(is_picture("C:\\a\\B.JPeG") && is_picture("x.svg") && !is_picture("C:\\a.png\\notes") && !is_picture("x.pdf"));
    }

    // BUGS #61 (owner, 2026-11-19): a group linked to a terminal goes by the group's own name (not the one the link kept, not
    // a terminal's), lists its cards, is asked as a whole, and its terminals and notes answer to their own names.
    #[test]
    fn a_linked_group_is_reached_as_a_whole_by_its_own_name() {
        let card = |id: &str, content: Value| json!({ "id": id, "groupId": "G", "frame": [[0, 0], [100, 50]], "content": content });
        let term = |id: &str, name: &str, agent: Value| card(id, json!({ "terminal": { "_0": { "id": id, "name": name, "agentType": agent } } }));
        let w = json!({ "id": W, "name": "Amostra", "groups": [{ "id": "G", "name": "Equipe", "colorHex": "#FF9500" }], "nodes": [
            { "id": A, "content": { "terminal": { "_0": { "id": A, "name": "Alfa" } } } }, term(B, "Beta", json!("claude")), term(N, "Gama", Value::Null),
            card("P", json!({ "stickyNote": { "_0": { "fileName": "plano.md", "isContentLocked": false } } })), card("X", json!({ "textBlock": { "_0": { "text": "Meta: sexta" } } }))],
            "connections": [], "noteConnections": [], "terminalLinks": [{ "id": "lg", "terminalId": A, "targetId": "G", "name": "Grupo 1" }] });
        let fake = Arc::new(Fake { rows: vec![json!({ "generation": format!("{W}@0"), "workspace": w })], ..Fake::default() });
        fake.files.lock().unwrap().insert("plano.md".into(), "# Plano\nl2\nl3\nl4\nl5\nl6\n".into());
        let facade = Facade::new(Supervisor::stand_in(|ty, p| Ok(crate::team::handle(ty, p).unwrap()["result"].clone()), |_| {}), fake, "C:\\data", None);
        let list = facade.reachable(A).unwrap();
        assert_eq!((list["terminals"].clone(), list["notes"].clone()), (json!([]), json!([])), "the group's cards are not listed one by one");
        assert_eq!(list["links"], json!([{ "id": "lg", "name": "Equipe", "kind": "group", "target": "G", "members": ["Beta", "Gama", "plano", "Meta: sexta"] }]));
        let resolve = |from: &str, name: &str| facade.query("resolveTarget", &json!({ "fromTerminalId": from, "name": name })).unwrap().unwrap();
        assert_eq!(resolve(A, "equipe"), json!({ "outcome": "group", "name": "Equipe", "members": ["Beta", "Gama"] }));
        assert_eq!(resolve(A, "Beta"), json!({ "outcome": "ok", "terminalId": B, "connectionId": "lg", "agentType": "claude" }));
        assert_eq!(resolve(A, "Gama")["agentType"], "genericShell");
        assert_eq!(resolve(B, "Alfa")["outcome"], "ok", "a terminal of the group answers back");
        assert_eq!(resolve(B, "Gama")["outcome"], "unreachable", "the group links nobody inside it to one another");
        assert_eq!(facade.query("resolveNote", &json!({ "fromTerminalId": A, "name": "plano" })).unwrap().unwrap()["outcome"], "ok");
        let see = |name: &str| facade.query("see", &json!({ "fromTerminalId": A, "target": name })).unwrap().unwrap()["text"].clone();
        assert_eq!(see("Equipe"), "terminal \"Beta\"\nterminal \"Gama\"\nnote \"plano\":\n  # Plano\n  l2\n  l3\n  l4\n  l5\n  … note read \"plano\"\ntext \"Meta: sexta\"\n(no picture: not available here)");
        assert_eq!(see("plano"), "# Plano\nl2\nl3\nl4\nl5\nl6\n");
    }

    // Bug 51 (owner, 2026-11-19): a message to a terminal still starting is typed once its agent takes input (bracketed
    // paste on), as one paste and one Enter; a terminal that stopped gets nothing and the reason goes back.
    #[test]
    fn a_message_waits_for_its_starting_target_and_a_stopped_one_is_reported() {
        let plan = |ty: &str, p: &Value| Ok(if ty == "promptDeliveryPlan" { crate::delivery::plan(p).unwrap() } else { json!({ "action": "done" }) });
        let (facade, fake, _, _) = setup(plan, json!({}));
        *fake.states.lock().unwrap() = Some((false, true, false)); // process being made
        let (f, started) = (facade.clone(), std::time::Instant::now());
        let typing = std::thread::spawn(move || f.query("deliverPrompt", &json!({ "terminalId": B, "text": "Alpha:\nhi" })).unwrap().unwrap());
        std::thread::sleep(Duration::from_millis(150));
        *fake.states.lock().unwrap() = Some((true, false, false)); // shell up, agent booting
        std::thread::sleep(Duration::from_millis(150));
        assert!(fake.writes.lock().unwrap().is_empty(), "nothing is typed before the agent takes input");
        *fake.states.lock().unwrap() = Some((true, false, true));
        shows_what_it_got(&fake);
        assert_eq!(typing.join().unwrap(), json!({ "delivered": true }));
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(*fake.writes.lock().unwrap(), [(B.to_string(), "\x1b[200~Alpha:\nhi\x1b[201~".to_string()), (B.to_string(), "\r".to_string())]);
        *fake.states.lock().unwrap() = Some((false, false, false));
        assert_eq!(facade.query("deliverPrompt", &json!({ "terminalId": B, "text": "x" })).unwrap().unwrap(), json!({ "delivered": false, "error": "the terminal is not running" }));
        assert_eq!(facade.query("visibleContent", &json!({ "terminalId": B })).unwrap().unwrap()["processRunning"], false);
        *fake.states.lock().unwrap() = Some((false, true, false));
        assert_eq!(facade.query("visibleContent", &json!({ "terminalId": B })).unwrap().unwrap()["processRunning"], true, "a terminal being made takes messages");
    }

    /// The target's screen shows the text once something was typed into it, as a program reading its input would.
    fn shows_what_it_got(fake: &Arc<Fake>) {
        let fake = fake.clone();
        std::thread::spawn(move || {
            while fake.writes.lock().unwrap().is_empty() { std::thread::sleep(Duration::from_millis(5)); }
            fake.files.lock().unwrap().insert(format!("screen:{B}"), "> Alpha: hi".into());
        });
    }

    // BUGS #498 (owner, 2026-12-03): a long message stayed in Codex's field, not sent. On Windows Codex reads a paste as
    // a burst of keys and takes an Enter read within 120 ms of the last one for a new line; the Enter went at a fixed
    // 750 ms, before Codex had read the 3.5 KB. The Enter waits until the target shows the text and is quiet again;
    // a screen that never settles (an agent at work) gets it after ENTER_LIMIT.
    #[test]
    fn the_enter_waits_until_the_target_shows_the_message() {
        let plan = |ty: &str, p: &Value| Ok(if ty == "promptDeliveryPlan" { crate::delivery::plan(p).unwrap() } else { json!({ "action": "done" }) });
        let (facade, fake, _, _) = setup(plan, json!({}));
        *fake.states.lock().unwrap() = Some((true, false, true));
        fake.files.lock().unwrap().insert(format!("screen:{B}"), ">".into());
        let f = facade.clone();
        let typing = std::thread::spawn(move || f.query("deliverPrompt", &json!({ "terminalId": B, "text": "Alpha:\nhi" })).unwrap().unwrap());
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(fake.writes.lock().unwrap().len(), 1, "no Enter while the screen does not show the text yet");
        fake.files.lock().unwrap().insert(format!("screen:{B}"), "> Alpha: hi".into());
        assert_eq!(typing.join().unwrap(), json!({ "delivered": true }));
        assert_eq!(fake.writes.lock().unwrap().last().unwrap().1, "\r");
        // Never shown: the Enter goes anyway at the limit, once.
        fake.writes.lock().unwrap().clear();
        let started = std::time::Instant::now();
        assert_eq!(facade.query("deliverPrompt", &json!({ "terminalId": B, "text": "again" })).unwrap().unwrap(), json!({ "delivered": true }));
        assert!((ENTER_LIMIT..ENTER_LIMIT + Duration::from_secs(1)).contains(&started.elapsed()));
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|w| w.1 == "\r").count(), 1);
    }

    // BUGS #527 (owner, 2026-12-08): Codex reads a long paste slowly and changes its footer at the first key; the Enter went
    // then, mid-paste, and Codex kept "[Pasted Content N chars]" unsent. The Enter waits for the text itself: the message's
    // end (wrapping and padding aside) or one more paste placeholder.
    #[test]
    fn the_enter_waits_for_the_message_itself() {
        let codex = "› Ask Codex to do anything\n\n  GPT high · ~\\work\n  ? for shortcuts";
        assert!(!landed(codex, "›\n\n  GPT high · ~\\work", "Shell:\nlong text"), "a footer that changed is not the text");
        assert!(landed(codex, "› [Pasted Content 3918 chars]\n\n  GPT high · ~\\work", "Shell:\nlong text"));
        assert!(landed(codex, "› Shell: some long te   \n  xt reply 45f7aea3 \"...\"   ", "Shell:\nsome long text reply 45f7aea3 \"...\""), "the end, wrapped");
        assert!(!landed("› [Pasted Content 10 chars]", "› [Pasted Content 10 chars]", "x"), "the placeholder that was there");
        assert!(landed("", "> [Pasted text #1 +30 lines]", "a\nb"), "Claude Code's placeholder");
        let plan = |ty: &str, p: &Value| Ok(if ty == "promptDeliveryPlan" { crate::delivery::plan(p).unwrap() } else { json!({ "action": "done" }) });
        let (facade, fake, _, _) = setup(plan, json!({}));
        *fake.states.lock().unwrap() = Some((true, false, true));
        let screen = |s: &str| { fake.files.lock().unwrap().insert(format!("screen:{B}"), s.into()); };
        screen(codex);
        let f = facade.clone();
        let typing = std::thread::spawn(move || f.query("deliverPrompt", &json!({ "terminalId": B, "text": "Shell:\nlong text" })).unwrap().unwrap());
        std::thread::sleep(Duration::from_millis(300));
        screen("›\n\n  GPT high · ~\\work");
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(fake.writes.lock().unwrap().len(), 1, "no Enter while only the footer changed");
        screen("› [Pasted Content 3918 chars]\n\n  GPT high · ~\\work");
        typing.join().unwrap();
        assert_eq!(fake.writes.lock().unwrap().last().unwrap().1, "\r");
    }
}
