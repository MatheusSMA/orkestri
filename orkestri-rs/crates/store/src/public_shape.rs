//! The workspace document as the page sees it. The file keeps the layout of the current data; the
//! page gets the shapes the bridge calls pass and read. Only these differences are converted:
//!   frame          [[x, y], [width, height]]   <->  { x, y, width, height }
//!   canvasOrigin   [x, y]                      <->  { x, y }
//!   content        { <kind>: { _0: fields } }  <->  { kind, <kind>: fields }
//!   storageMode    { <kind>: { ...own } }      <->  { kind, ...own }
//! Fields the file omits when empty come back as null where the contract requires the key.
use serde_json::{json, Map, Value};

fn sole_key(v: &Value) -> Option<&str> {
    v.as_object().filter(|m| m.len() == 1).and_then(|m| m.keys().next()).map(String::as_str)
}

fn frame_of(f: &Value) -> Value {
    json!({ "x": f[0][0], "y": f[0][1], "width": f[1][0], "height": f[1][1] })
}

fn content_to_public(content: &Value, node_id: Option<&Value>) -> Value {
    // A band carries a second key, the text an app that knows no bands shows in its place: the page gets the band alone.
    if let Some(band) = content.get("band").and_then(|b| b.get("_0")).and_then(Value::as_object) {
        let mut band = band.clone();
        let frame = frame_of(&band["frame"]);
        band.insert("frame".into(), frame);
        return json!({ "kind": "band", "band": band });
    }
    let Some(kind) = sole_key(content) else { return content.clone() };
    let Some(fields) = content[kind].get("_0").and_then(Value::as_object) else { return content.clone() };
    let mut fields = fields.clone();
    if kind == "stickyNote"
        && let Some(id) = node_id {
            fields.insert("id".into(), id.clone());
        }
    if let Some(mode) = fields.get("storageMode").and_then(sole_key).map(str::to_owned)
        && let Some(own) = fields["storageMode"][&mode].as_object() {
            let mut own = own.clone();
            own.insert("kind".into(), mode.into());
            fields.insert("storageMode".into(), Value::Object(own));
        }
    let mut out = Map::new();
    out.insert("kind".into(), kind.into());
    out.insert(kind.into(), Value::Object(fields));
    Value::Object(out)
}

pub fn content_to_disk(content: &Value) -> Value {
    let Some(kind) = content.get("kind").and_then(Value::as_str) else { return content.clone() };
    let Some(fields) = content.get(kind).and_then(Value::as_object) else { return content.clone() };
    let mut fields = fields.clone();
    if kind == "stickyNote" {
        // the id is the node's, the text is the note file
        fields.shift_remove("id");
        fields.shift_remove("text");
    }
    if let Some(mode) = fields.get("storageMode").and_then(Value::as_object)
        && let Some(k) = mode.get("kind").and_then(Value::as_str) {
            let mut own = mode.clone();
            let k = k.to_owned();
            own.shift_remove("kind");
            fields.insert("storageMode".into(), json!({ k: own }));
        }
    fields.retain(|_, v| !v.is_null());
    json!({ kind: { "_0": fields } })
}

pub fn node_to_public(node: &Value) -> Value {
    let mut out = node.as_object().cloned().unwrap_or_default();
    let group = out.get("groupId").cloned().unwrap_or(Value::Null);
    out.insert("groupId".into(), group);
    out.insert("frame".into(), frame_of(&node["frame"]));
    out.insert("content".into(), content_to_public(&node["content"], node.get("id")));
    Value::Object(out)
}

pub fn node_to_disk(node: &Value) -> Value {
    let mut out = node.as_object().cloned().unwrap_or_default();
    match out.shift_remove("groupId") {
        Some(Value::Null) | None => {}
        Some(g) => {
            out.insert("groupId".into(), g);
        }
    }
    let f = &node["frame"];
    out.insert("frame".into(), json!([[f["x"], f["y"]], [f["width"], f["height"]]]));
    out.insert("content".into(), content_to_disk(&node["content"]));
    Value::Object(out)
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn or_null(v: &Value, key: &str) -> Value {
    v.get(key).cloned().unwrap_or(Value::Null)
}

/// `generation` travels with the snapshot: a later change must name the state it was made against.
/// The floors of a workspace reach the page as their names only: the cards of the shown one are `nodes`.
pub fn workspace_to_public(workspace: &Value, generation: &str) -> Value {
    let mut out = workspace.as_object().cloned().unwrap_or_default();
    out.insert("generation".into(), generation.into());
    let o = &workspace["canvasOrigin"];
    out.insert("canvasOrigin".into(), json!({ "x": o[0], "y": o[1] }));
    if let Some(nodes) = workspace["nodes"].as_array() {
        out.insert("nodes".into(), nodes.iter().map(node_to_public).collect());
    }
    if let Some(floors) = workspace["floors"].as_array() {
        let floors: Vec<Value> = floors.iter().map(|f| {
            let iso = &f["isolation"];
            json!({
                "id": f["id"], "name": f["name"], "createdAt": or_null(f, "createdAt"),
                "cards": f["nodes"].as_array().map_or(0, Vec::len), "status": or_null(f, "status"),
                "folderPath": if f["folderPath"].is_string() { f["folderPath"].clone() } else { Value::Null },
                "isolation": if truthy(iso) { json!({ "branchName": iso["branchName"], "clonePath": iso["clonePath"], "cloneKind": iso["cloneKind"], "seeding": or_null(iso, "seeding") }) } else { Value::Null },
            })
        }).collect();
        out.insert("floors".into(), floors.into());
        out.insert("activeFloorId".into(), or_null(workspace, "activeFloorId"));
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: &str = "c8b9a939-eb13-4adc-afc3-3d2ea1b62f73";
    const N1: &str = "33333333-3333-4333-8333-333333333333";
    const T1: &str = "11111111-1111-4111-8111-111111111111";
    const AT: &str = "2026-11-15T10:00:00.000Z";
    fn disk_note() -> Value {
        json!({ "id": N1, "zIndex": 1, "isLocked": false, "isRedacted": false, "createdAt": AT, "lastModifiedAt": AT, "frame": [[30, 40], [260, 220]],
            "content": { "stickyNote": { "_0": { "color": "yellow", "fileName": "orkestri-local-core.md", "fontSize": 14, "hasCustomName": false, "isContentLocked": false,
                "isPreviewing": true, "storageMode": { "managed": {} } } } } })
    }
    fn disk_terminal() -> Value {
        json!({ "id": T1, "zIndex": 2, "isLocked": false, "isRedacted": false, "createdAt": AT, "lastModifiedAt": AT, "frame": [[320, 40], [640, 440]],
            "content": { "terminal": { "_0": { "id": T1, "name": "Shell", "agentType": "genericShell", "command": "", "color": "purple", "fontSize": 13, "isManager": false, "isUnloaded": false,
                "chatThreads": ["a"], "activeChatThread": 0, "scrollbackFile": format!("{T1}.log"), "scrollbackLineCount": 12, "shellPath": "powershell.exe", "status": "idle",
                "workingDirectory": "C:\\work", "futureTerminalField": { "keep": true } } } } })
    }
    fn disk_workspace() -> Value {
        json!({ "id": W, "name": "Amostra", "icon": "terminal", "color": "purple", "createdAt": AT, "lastOpenedAt": AT, "isPinned": false, "locationType": "local",
            "workingDirectory": "C:\\work", "canvasOrigin": [120, -72], "canvasZoom": 1.1, "futurePayloadField": [1, 2, 3], "nodes": [disk_note(), disk_terminal()],
            "connections": [{ "id": "c1", "createdAt": AT, "terminalIdA": T1, "terminalIdB": T1, "ropePoints": [[0, 0], [1, 1]] }], "noteConnections": [], "noteToNoteConnections": [], "drawings": [] })
    }

    #[test]
    fn a_stored_workspace_reaches_the_page_in_the_shapes_the_bridge_calls_read() {
        let shown = workspace_to_public(&disk_workspace(), &format!("{W}@3"));
        assert_eq!(shown["generation"], format!("{W}@3"));
        assert_eq!(shown["canvasOrigin"], json!({ "x": 120, "y": -72 }));
        let (note, terminal) = (&shown["nodes"][0], &shown["nodes"][1]);
        assert_eq!(note["frame"], json!({ "x": 30, "y": 40, "width": 260, "height": 220 }));
        assert_eq!(note["groupId"], Value::Null);
        assert_eq!(note["content"], json!({ "kind": "stickyNote", "stickyNote": { "id": N1, "color": "yellow", "fileName": "orkestri-local-core.md", "fontSize": 14,
            "hasCustomName": false, "isContentLocked": false, "isPreviewing": true, "storageMode": { "kind": "managed" } } }));
        assert_eq!(terminal["content"]["kind"], "terminal");
        assert_eq!(terminal["content"]["terminal"]["id"], T1);
        // Fields this code does not know, and everything it does not convert, are still there.
        assert_eq!(terminal["content"]["terminal"]["futureTerminalField"], json!({ "keep": true }));
        assert_eq!(shown["futurePayloadField"], json!([1, 2, 3]));
        assert_eq!(shown["connections"], disk_workspace()["connections"]);
    }

    #[test]
    fn a_stored_node_shown_to_the_page_and_written_back_is_the_stored_node_again() {
        for node in [disk_note(), disk_terminal()] {
            assert_eq!(node_to_disk(&node_to_public(&node)), node);
        }
    }

    #[test]
    fn a_node_as_the_bridge_calls_pass_it_is_stored_in_the_layout_of_the_current_data() {
        // The note the current smokes create: empty file name, no text yet, empty values as null.
        let passed = json!({ "id": N1, "frame": { "x": 30, "y": 40, "width": 260, "height": 220 }, "zIndex": 1, "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": AT, "lastModifiedAt": AT,
            "content": { "kind": "stickyNote", "stickyNote": { "id": N1, "fileName": "", "text": "", "color": "yellow", "customColor": null, "fontSize": 14, "fontName": null,
                "isPreviewing": true, "hasCustomName": false, "isContentLocked": false, "storageMode": { "kind": "managed" } } } });
        assert_eq!(node_to_disk(&passed), json!({ "id": N1, "frame": [[30, 40], [260, 220]], "zIndex": 1, "isLocked": false, "isRedacted": false, "createdAt": AT, "lastModifiedAt": AT,
            "content": { "stickyNote": { "_0": { "fileName": "", "color": "yellow", "fontSize": 14, "isPreviewing": true, "hasCustomName": false, "isContentLocked": false, "storageMode": { "managed": {} } } } } }));
    }

    #[test]
    fn a_card_kind_this_code_does_not_know_crosses_unchanged_in_both_directions() {
        let unknown = json!({ "id": N1, "zIndex": 1, "isLocked": false, "isRedacted": false, "createdAt": AT, "lastModifiedAt": AT, "frame": [[0, 0], [10, 10]],
            "content": { "futureCard": { "payload": [1, 2], "other": true } } });
        let shown = node_to_public(&unknown);
        assert_eq!(shown["content"], unknown["content"]);
        assert_eq!(node_to_disk(&shown), unknown);
    }
}
