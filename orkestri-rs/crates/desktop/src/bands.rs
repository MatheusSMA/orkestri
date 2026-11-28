//! Port of desktop/bands.cjs: a band of terminals, as the current app stores it. Every function changes a
//! workspace draft in its stored form and does nothing else.
//!   node.frame            [[x, y], [720, 44]]
//!   content.band._0       { frame [[x, y], [720, 300]], name, hasCustomName, memberNodeIds, selectedMemberId, sidebarWidth }
//!   content.textBlock._0  what a version that knows no bands shows in its place
use crate::*;

const WIDTH: f64 = 720.0;
const HEIGHT: f64 = 300.0;
const STRIP: f64 = 44.0;
const SIDEBAR: f64 = 240.0;
const SHIFT: f64 = 100.0;
const FIRST: f64 = 84.0;
const PITCH: f64 = 440.0;
const LEAST: (f64, f64) = (560.0, 240.0);

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri band", code, detail)
}
pub fn is_band(node: &Value) -> bool {
    node["content"]["band"]["_0"].is_object()
}
fn band(d: &mut Value, i: usize) -> &mut Value {
    &mut d["nodes"][i]["content"]["band"]["_0"]
}
fn members(d: &Value, i: usize) -> Vec<String> {
    d["nodes"][i]["content"]["band"]["_0"]["memberNodeIds"].as_array().into_iter().flatten().map(|v| st(v).to_string()).collect()
}
fn taken(d: &Value) -> Vec<String> {
    (0..nodes(d).len()).filter(|i| is_band(&d["nodes"][*i])).flat_map(|i| members(d, i)).collect()
}
fn find(d: &Value, band_id: &str) -> R<usize> {
    let i = node_at(d, band_id).ok_or_else(|| fail("unknown-node", band_id))?;
    if !is_band(&d["nodes"][i]) {
        return Err(fail("wrong-node-kind", band_id));
    }
    Ok(i)
}
fn place(b: &Value, index: usize) -> Value {
    let width = b["frame"][1][0].as_f64().unwrap_or(WIDTH) - f(&b["sidebarWidth"]);
    json!([[b["frame"][0][0], num(f(&b["frame"][0][1]) + FIRST + index as f64 * PITCH)], [num(width), num(b["frame"][1][1].as_f64().unwrap_or(HEIGHT))]])
}
// Every member is stood in the band again, in the order of its list.
fn stand(d: &mut Value, i: usize, stamp: &str) {
    let b = band(d, i).clone();
    for (index, id) in members(d, i).iter().enumerate() {
        if let Some(m) = node_at(d, id) {
            d["nodes"][m]["frame"] = place(&b, index);
            d["nodes"][m]["lastModifiedAt"] = stamp.into();
        }
    }
}
// A note linked to one member is linked to every member, with the date of the link it comes from.
fn share_notes(d: &mut Value, ids: &[String], t: &mut Tools) {
    for link in d["noteConnections"].as_array().cloned().unwrap_or_default() {
        if !ids.iter().any(|id| link["terminalId"] == id.as_str()) {
            continue;
        }
        for id in ids {
            if d["noteConnections"].as_array().unwrap().iter().any(|x| x["noteNodeId"] == link["noteNodeId"] && x["terminalId"] == id.as_str()) {
                continue;
            }
            let mut copy = link.clone();
            copy["id"] = t.id().into();
            copy["terminalId"] = id.clone().into();
            list(d, "noteConnections").push(copy);
        }
    }
}
fn check_terminals(d: &Value, ids: &[String]) -> R<()> {
    let taken = taken(d);
    for id in ids {
        let i = node_at(d, id).ok_or_else(|| fail("unknown-node", id))?;
        if !d["nodes"][i]["content"]["terminal"]["_0"].is_object() {
            return Err(fail("wrong-node-kind", id));
        }
        if taken.contains(id) {
            return Err(fail("already-in-band", id));
        }
    }
    Ok(())
}
fn dedup(ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

/// Two or more terminals of the workspace, none of them in a band already, become one band. Answers the new node.
pub fn create(d: &mut Value, node_ids: &[String], t: &mut Tools) -> R<Value> {
    let ids = dedup(node_ids);
    if ids.len() < 2 {
        return Err(fail("too-few-members", ""));
    }
    check_terminals(d, &ids)?;
    let mut order: Vec<usize> = ids.iter().map(|id| node_at(d, id).unwrap()).collect();
    let at = |i: usize, k: usize| f(&d["nodes"][i]["frame"][0][k]);
    order.sort_by(|a, b| at(*a, 1).total_cmp(&at(*b, 1)).then(at(*a, 0).total_cmp(&at(*b, 0))));
    let x = order.iter().map(|i| at(*i, 0)).fold(f64::INFINITY, f64::min) + SHIFT;
    let y = order.iter().map(|i| at(*i, 1)).fold(f64::INFINITY, f64::min);
    let member_ids: Vec<String> = order.iter().map(|i| st(&d["nodes"][*i]["id"]).to_string()).collect();
    // The terminals keep their size (owner, 2026-11-18: the fixed 720 by 300 shrank them): the band is the widest member
    // beside the list and as high as the highest, never under the least of a resize. The one band observed (terminals of
    // 480 by 300 and 280 made one of 720 by 300) is this rule.
    let size = |k: usize| order.iter().map(|i| f(&d["nodes"][*i]["frame"][1][k])).fold(0.0, f64::max);
    let (width, height) = ((size(0) + SIDEBAR).max(LEAST.0).round(), size(1).max(LEAST.1).round());
    let stamp = (t.now)();
    let b = json!({ "frame": [[num(x), num(y)], [num(width), num(height)]], "name": "Banda", "hasCustomName": false, "memberNodeIds": member_ids, "selectedMemberId": member_ids[0], "sidebarWidth": num(SIDEBAR) });
    let node = json!({ "id": t.id(), "frame": [[num(x), num(y)], [num(width), num(STRIP)]], "zIndex": num(top_z(nodes(d)) + 1.0), "isLocked": false, "isRedacted": false, "createdAt": stamp, "lastModifiedAt": stamp,
        "content": { "band": { "_0": b }, "textBlock": { "_0": { "fontSize": 14, "isMonospaced": false, "text": "“Banda” é uma banda. Atualize o Orkestri para ver os membros juntos." } } } });
    for (index, i) in order.iter().enumerate() {
        d["nodes"][*i]["frame"] = place(&node["content"]["band"]["_0"], index);
        d["nodes"][*i]["lastModifiedAt"] = stamp.clone().into();
    }
    share_notes(d, &member_ids, t);
    list(d, "nodes").push(node.clone());
    Ok(node)
}

/// The way out of a band: to where it was dropped (`at`), or to the right of the band, 24 lower for each member
/// before it. Answers the id of the band when nobody is left in it (the caller removes its card).
pub fn remove_member(d: &mut Value, band_id: &str, member_id: &str, at: &Value, stamp: &str) -> R<Option<String>> {
    let i = find(d, band_id)?;
    let ids = members(d, i);
    let index = ids.iter().position(|x| x == member_id).ok_or_else(|| fail("not-a-member", member_id))?;
    let left: Vec<String> = ids.into_iter().filter(|x| x != member_id).collect();
    band(d, i)["memberNodeIds"] = json!(left);
    let b = band(d, i).clone();
    if let Some(m) = node_at(d, member_id) {
        let to = if at.is_object() { json!([at["x"], at["y"]]) } else { json!([num(f(&b["frame"][0][0]) + f(&b["frame"][1][0]) + 24.0), num(f(&b["frame"][0][1]) + index as f64 * 24.0)]) };
        d["nodes"][m]["frame"] = json!([to, d["nodes"][m]["frame"][1]]);
        d["nodes"][m]["lastModifiedAt"] = stamp.into();
    }
    if b["selectedMemberId"] == member_id {
        band(d, i)["selectedMemberId"] = left.first().map_or(Value::Null, |x| x.clone().into());
    }
    stand(d, i, stamp);
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    Ok(left.is_empty().then(|| band_id.to_string()))
}

/// A member row dropped at another place of its own list: the order changes, the shown member does not.
pub fn move_member(d: &mut Value, band_id: &str, member_id: &str, to_index: f64, stamp: &str) -> R<()> {
    let i = find(d, band_id)?;
    let mut ids = members(d, i);
    let from = ids.iter().position(|x| x == member_id).ok_or_else(|| fail("not-a-member", member_id))?;
    ids.remove(from);
    let to = round(to_index).clamp(0.0, ids.len() as f64) as usize;
    ids.insert(to, member_id.into());
    band(d, i)["memberNodeIds"] = json!(ids);
    stand(d, i, stamp);
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    Ok(())
}

/// A member row dropped on another band: it leaves the one, and is first and shown in the other.
pub fn move_member_to(d: &mut Value, band_id: &str, member_id: &str, to_band: &str, t: &mut Tools) -> R<Option<String>> {
    if band_id == to_band {
        return Err(fail("same-band", band_id));
    }
    find(d, to_band)?;
    let stamp = (t.now)();
    let left = remove_member(d, band_id, member_id, &Value::Null, &stamp)?;
    add_members(d, to_band, &[member_id.to_string()], true, t)?;
    Ok(left)
}

/// Editar Banda…: the name, the icon and the colour are merged onto the band. A name is kept trimmed and marks the
/// band as named by the person; an empty or an unchanged name is ignored.
pub fn update(d: &mut Value, band_id: &str, patch: &Value, stamp: &str) -> R<()> {
    let i = find(d, band_id)?;
    let patch = patch.as_object().cloned().unwrap_or_default();
    if let Some(key) = patch.keys().find(|k| !["name", "icon", "color"].contains(&k.as_str())) {
        return Err(fail("unsupported-patch", key));
    }
    let mut next = Map::new();
    if let Some(name) = patch.get("name") {
        let name = name.as_str().filter(|s| utf16(s) <= 200).ok_or_else(|| fail("invalid-name", ""))?.trim();
        if !name.is_empty() && band(d, i)["name"] != name {
            next.insert("name".into(), name.into());
            next.insert("hasCustomName".into(), true.into());
        }
    }
    if let Some(icon) = patch.get("icon") {
        if !icon.as_str().is_some_and(|s| !s.is_empty() && utf16(s) <= 60) {
            return Err(fail("invalid-icon", ""));
        }
        next.insert("icon".into(), icon.clone());
    }
    if let Some(color) = patch.get("color") {
        if !color.is_null() && !hex_color(color) {
            return Err(fail("invalid-color", ""));
        }
        next.insert("color".into(), color.clone());
    }
    if next.is_empty() {
        return Ok(());
    }
    band(d, i).as_object_mut().unwrap().extend(next);
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    Ok(())
}

/// `/^#[0-9a-fA-F]{6}$/.test(String(value))`.
pub(crate) fn hex_color(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The "+" of a band: terminals that are in no band come in at the HEAD of the list. The member that is shown stays,
/// unless the band was empty or the caller asks for the first of the new ones.
pub fn add_members(d: &mut Value, band_id: &str, node_ids: &[String], select: bool, t: &mut Tools) -> R<()> {
    let i = find(d, band_id)?;
    let ids = dedup(node_ids);
    if ids.is_empty() {
        return Err(fail("too-few-members", ""));
    }
    check_terminals(d, &ids)?;
    let old = members(d, i);
    let stamp = (t.now)();
    let all: Vec<String> = ids.iter().chain(&old).cloned().collect();
    band(d, i)["memberNodeIds"] = json!(all);
    if select || old.is_empty() {
        band(d, i)["selectedMemberId"] = ids[0].clone().into();
    }
    stand(d, i, &stamp);
    share_notes(d, &all, t);
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    Ok(())
}

/// The member that is shown.
pub fn select(d: &mut Value, band_id: &str, member_id: &str, stamp: &str) -> R<()> {
    let i = find(d, band_id)?;
    if !members(d, i).iter().any(|x| x == member_id) {
        return Err(fail("not-a-member", member_id));
    }
    band(d, i)["selectedMemberId"] = member_id.into();
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    Ok(())
}

/// The band goes to (x, y) and its members go with it, each by the same distance.
pub fn move_to(d: &mut Value, band_id: &str, x: f64, y: f64, stamp: &str) -> R<()> {
    let i = find(d, band_id)?;
    let b = band(d, i).clone();
    let (dx, dy) = (x - f(&b["frame"][0][0]), y - f(&b["frame"][0][1]));
    d["nodes"][i]["frame"] = json!([[num(x), num(y)], d["nodes"][i]["frame"][1]]);
    band(d, i)["frame"] = json!([[num(x), num(y)], b["frame"][1]]);
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    let ids = members(d, i);
    for m in list(d, "nodes").iter_mut().filter(|n| ids.iter().any(|x| n["id"] == x.as_str())) {
        m["frame"] = json!([[num(f(&m["frame"][0][0]) + dx), num(f(&m["frame"][0][1]) + dy)], m["frame"][1]]);
        m["lastModifiedAt"] = stamp.into();
    }
    Ok(())
}

/// A band given a new frame by its resize areas; the least size is the list beside the least of a terminal.
pub fn resize(d: &mut Value, band_id: &str, frame: &Value, stamp: &str) -> R<()> {
    let i = find(d, band_id)?;
    let (w, h) = (round(f(&frame["width"])).max(LEAST.0), round(f(&frame["height"])).max(LEAST.1));
    band(d, i)["frame"] = json!([[frame["x"], frame["y"]], [num(w), num(h)]]);
    d["nodes"][i]["frame"] = json!([[frame["x"], frame["y"]], [num(w), d["nodes"][i]["frame"][1][1]]]);
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    stand(d, i, stamp);
    Ok(())
}

/// The band is no more and its terminals are cards of their own again, each moved up by what the band had put above the first.
pub fn dissolve(d: &mut Value, band_id: &str, stamp: &str) -> R<()> {
    let i = find(d, band_id)?;
    let ids = members(d, i);
    for m in list(d, "nodes").iter_mut().filter(|n| ids.iter().any(|x| n["id"] == x.as_str())) {
        m["frame"] = json!([[m["frame"][0][0], num(f(&m["frame"][0][1]) - FIRST)], m["frame"][1]]);
        m["lastModifiedAt"] = stamp.into();
    }
    list(d, "nodes").retain(|n| n["id"] != band_id);
    Ok(())
}

/// Before cards are deleted: a deleted terminal leaves its band, and a band left with no member is named to go with
/// them. A deleted band takes none of its terminals with it.
pub fn forget(d: &mut Value, gone: &[String]) -> Vec<String> {
    let mut empty = Vec::new();
    for i in 0..nodes(d).len() {
        if !is_band(&d["nodes"][i]) || gone.iter().any(|g| d["nodes"][i]["id"] == g.as_str()) {
            continue;
        }
        let left: Vec<String> = members(d, i).into_iter().filter(|x| !gone.contains(x)).collect();
        let b = band(d, i);
        b["memberNodeIds"] = json!(left);
        if left.is_empty() {
            empty.push(st(&d["nodes"][i]["id"]).to_string());
        } else if !left.iter().any(|x| b["selectedMemberId"] == x.as_str()) {
            b["selectedMemberId"] = left[0].clone().into();
        }
    }
    empty
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terminal(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
        json!({ "id": id, "frame": [[num(x), num(y)], [num(w), num(h)]], "zIndex": 1, "content": { "terminal": { "_0": { "id": id } } } })
    }
    fn tools() -> Tools {
        let mut n = 0;
        Tools { now: Box::new(|| "NOW".into()), clock: Box::new(|| 0), new_id: Box::new(move || { n += 1; format!("ID{n}") }) }
    }
    fn world() -> (Value, Tools) {
        let d = json!({ "nodes": [terminal("codex", 9920.0, 9600.0, 480.0, 300.0), terminal("shell", 9920.0, 9960.0, 480.0, 280.0), terminal("other", 0.0, 0.0, 480.0, 300.0),
            { "id": "nota", "frame": [[0, 0], [200, 160]], "zIndex": 1, "content": { "stickyNote": { "_0": {} } } }],
            "connections": [{ "id": "c1", "terminalIdA": "codex", "terminalIdB": "shell" }],
            "noteConnections": [{ "id": "n1", "createdAt": "THEN", "noteNodeId": "nota", "terminalId": "codex", "ropePoints": [[0, 0], [1, 1]] }], "noteToNoteConnections": [] });
        (d, tools())
    }
    fn v(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }
    fn frame(d: &Value, id: &str) -> Value {
        d["nodes"][node_at(d, id).unwrap()]["frame"].clone()
    }
    fn b(d: &Value, id: &str) -> Value {
        d["nodes"][node_at(d, id).unwrap()]["content"]["band"]["_0"].clone()
    }
    fn code<T: std::fmt::Debug>(r: R<T>) -> String {
        r.unwrap_err().code
    }

    #[test]
    fn two_terminals_become_a_band_with_the_measured_frames_members_fallback_text_and_copied_note_links() {
        let (mut d, mut t) = world();
        let node = create(&mut d, &v(&["shell", "codex"]), &mut t).unwrap();
        assert_eq!(node, json!({ "id": "ID1", "frame": [[10020, 9600], [720, 44]], "zIndex": 2, "isLocked": false, "isRedacted": false, "createdAt": "NOW", "lastModifiedAt": "NOW",
            "content": { "band": { "_0": { "frame": [[10020, 9600], [720, 300]], "name": "Banda", "hasCustomName": false, "memberNodeIds": ["codex", "shell"], "selectedMemberId": "codex", "sidebarWidth": 240 } },
                "textBlock": { "_0": { "fontSize": 14, "isMonospaced": false, "text": "“Banda” é uma banda. Atualize o Orkestri para ver os membros juntos." } } } }));
        assert_eq!(kind_of(&node), "band", "the band is the first key: it is the kind of the card");
        assert_eq!([frame(&d, "codex"), frame(&d, "shell")], [json!([[10020, 9684], [480, 300]]), json!([[10020, 10124], [480, 300]])]);
        assert_eq!(frame(&d, "other"), json!([[0, 0], [480, 300]]));
        let links: Vec<Value> = d["noteConnections"].as_array().unwrap().iter().map(|l| json!([l["id"], l["noteNodeId"], l["terminalId"], l["createdAt"]])).collect();
        assert_eq!(links, [json!(["n1", "nota", "codex", "THEN"]), json!(["ID2", "nota", "shell", "THEN"])]);
        assert_eq!(d["connections"], json!([{ "id": "c1", "terminalIdA": "codex", "terminalIdB": "shell" }]), "the link between the members is left as it is");
    }

    #[test]
    fn a_band_keeps_the_size_of_its_terminals_the_widest_beside_the_list_the_highest_and_never_under_the_least() {
        let (mut d, mut t) = world();
        d["nodes"][0]["frame"][1] = json!([900, 560]);
        d["nodes"][1]["frame"][1] = json!([700, 600]);
        let node = create(&mut d, &v(&["codex", "shell"]), &mut t).unwrap();
        assert_eq!([node["frame"][1].clone(), b(&d, "ID1")["frame"][1].clone()], [json!([1140, 44]), json!([1140, 600])]);
        assert_eq!([frame(&d, "codex")[1].clone(), frame(&d, "shell")[1].clone()], [json!([900, 600]), json!([900, 600])]);
        let (mut d, mut t) = world();
        d["nodes"][0]["frame"][1] = json!([200, 100]);
        d["nodes"][1]["frame"][1] = json!([200, 100]);
        create(&mut d, &v(&["codex", "shell"]), &mut t).unwrap();
        assert_eq!(b(&d, "ID1")["frame"][1], json!([560, 240]));
    }

    #[test]
    fn a_band_is_refused_for_fewer_than_two_terminals_another_kind_an_unknown_card_or_a_terminal_of_another_band_and_nothing_changes() {
        let (mut d, mut t) = world();
        create(&mut d, &v(&["codex", "shell"]), &mut t).unwrap();
        let before = d.clone();
        for (ids, c) in [(v(&["other"]), "too-few-members"), (v(&["other", "other"]), "too-few-members"), (v(&["other", "nota"]), "wrong-node-kind"), (v(&["other", "nope"]), "unknown-node"),
            (v(&["other", "codex"]), "already-in-band"), (v(&["other", "ID1"]), "wrong-node-kind")] {
            assert_eq!(code(create(&mut d, &ids, &mut t)), c, "{ids:?}");
        }
        assert_eq!(d, before);
    }

    #[test]
    fn the_shown_member_is_one_of_the_members_a_moved_band_takes_its_members_along_a_dissolved_band_frees_them_84_higher() {
        let (mut d, mut t) = world();
        let id = create(&mut d, &v(&["codex", "shell"]), &mut t).unwrap()["id"].as_str().unwrap().to_string();
        select(&mut d, &id, "shell", "NOW").unwrap();
        assert_eq!(b(&d, &id)["selectedMemberId"], "shell");
        assert_eq!(code(select(&mut d, &id, "other", "NOW")), "not-a-member");
        assert_eq!(code(select(&mut d, "codex", "codex", "NOW")), "wrong-node-kind");
        move_to(&mut d, &id, 9960.0, 9640.0, "NOW").unwrap();
        assert_eq!([frame(&d, &id), b(&d, &id)["frame"].clone(), frame(&d, "codex"), frame(&d, "shell")],
            [json!([[9960, 9640], [720, 44]]), json!([[9960, 9640], [720, 300]]), json!([[9960, 9724], [480, 300]]), json!([[9960, 10164], [480, 300]])]);
        dissolve(&mut d, &id, "NOW").unwrap();
        assert_eq!([frame(&d, "codex"), frame(&d, "shell")], [json!([[9960, 9640], [480, 300]]), json!([[9960, 10080], [480, 300]])]);
        assert!(node_at(&d, &id).is_none());
        assert_eq!(d["noteConnections"].as_array().unwrap().len(), 2, "the copied link stays");
    }

    #[test]
    fn a_deleted_terminal_leaves_its_band_a_band_left_empty_is_named_to_go_and_a_deleted_band_names_none_of_its_terminals() {
        let (mut d, mut t) = world();
        let id = create(&mut d, &v(&["codex", "shell", "other"]), &mut t).unwrap()["id"].as_str().unwrap().to_string();
        assert_eq!([b(&d, &id)["memberNodeIds"].clone(), b(&d, &id)["selectedMemberId"].clone()], [json!(["other", "codex", "shell"]), json!("other")], "from the top, then from the left");
        assert!(forget(&mut d, &v(&["other"])).is_empty());
        assert_eq!([b(&d, &id)["memberNodeIds"].clone(), b(&d, &id)["selectedMemberId"].clone()], [json!(["codex", "shell"]), json!("codex")]);
        assert!(forget(&mut d, std::slice::from_ref(&id)).is_empty(), "a deleted band asks for nothing more to be deleted");
        assert_eq!(forget(&mut d, &v(&["codex", "shell"])), [id]);
    }

    #[test]
    fn editar_banda_a_new_name_is_kept_as_a_custom_one_an_icon_and_a_colour_are_merged_an_empty_or_equal_name_changes_nothing() {
        let (mut d, mut t) = world();
        let id = create(&mut d, &v(&["codex", "shell"]), &mut t).unwrap()["id"].as_str().unwrap().to_string();
        let at = |d: &Value| d["nodes"][node_at(d, &id).unwrap()]["lastModifiedAt"].clone();
        update(&mut d, &id, &json!({ "name": "  Equipe A " }), "LATER").unwrap();
        assert_eq!([b(&d, &id)["name"].clone(), b(&d, &id)["hasCustomName"].clone(), at(&d)], [json!("Equipe A"), json!(true), json!("LATER")]);
        update(&mut d, &id, &json!({ "name": "   " }), "NEVER").unwrap();
        update(&mut d, &id, &json!({ "name": "Equipe A" }), "NEVER").unwrap();
        assert_eq!([b(&d, &id)["name"].clone(), at(&d)], [json!("Equipe A"), json!("LATER")]);
        update(&mut d, &id, &json!({ "icon": "person.3", "color": "#FF9500" }), "ICON").unwrap();
        assert_eq!([b(&d, &id)["icon"].clone(), b(&d, &id)["color"].clone(), b(&d, &id)["name"].clone(), at(&d)], [json!("person.3"), json!("#FF9500"), json!("Equipe A"), json!("ICON")]);
        update(&mut d, &id, &json!({ "color": null }), "NOW").unwrap();
        assert_eq!(b(&d, &id)["color"], Value::Null);
        assert_eq!([b(&d, &id)["memberNodeIds"].clone(), b(&d, &id)["selectedMemberId"].clone(), b(&d, &id)["sidebarWidth"].clone()], [json!(["codex", "shell"]), json!("codex"), json!(240)]);
        for (patch, c) in [(json!({ "color": "red" }), "invalid-color"), (json!({ "icon": "" }), "invalid-icon"), (json!({ "name": 7 }), "invalid-name"), (json!({ "members": [] }), "unsupported-patch")] {
            assert_eq!(code(update(&mut d, &id, &patch, "NOW")), c, "{patch}");
        }
        assert_eq!(code(update(&mut d, "other", &json!({ "name": "x" }), "NOW")), "wrong-node-kind");
    }

    #[test]
    fn the_plus_of_a_band_terminals_that_are_in_no_band_come_in_at_the_head_of_the_list_and_are_tucked_in_the_shown_member_stays_unless_asked() {
        let (mut d, mut t) = world();
        let id = create(&mut d, &v(&["codex", "shell"]), &mut t).unwrap()["id"].as_str().unwrap().to_string();
        list(&mut d, "nodes").extend([terminal("new", 50.0, 50.0, 480.0, 300.0), terminal("late", 60.0, 60.0, 480.0, 300.0)]);
        add_members(&mut d, &id, &v(&["other"]), false, &mut t).unwrap();
        assert_eq!([b(&d, &id)["memberNodeIds"].clone(), b(&d, &id)["selectedMemberId"].clone()], [json!(["other", "codex", "shell"]), json!("codex")]);
        assert_eq!([frame(&d, "other"), frame(&d, "codex"), frame(&d, "shell")], [json!([[10020, 9684], [480, 300]]), json!([[10020, 10124], [480, 300]]), json!([[10020, 10564], [480, 300]])]);
        add_members(&mut d, &id, &v(&["new"]), true, &mut t).unwrap();
        assert_eq!([b(&d, &id)["memberNodeIds"].clone(), b(&d, &id)["selectedMemberId"].clone()], [json!(["new", "other", "codex", "shell"]), json!("new")]);
        let mut linked: Vec<String> = d["noteConnections"].as_array().unwrap().iter().map(|l| st(&l["terminalId"]).to_string()).collect();
        linked.sort();
        assert_eq!(linked, ["codex", "new", "other", "shell"]);
        let before = d.clone();
        for (ids, c) in [(v(&["codex"]), "already-in-band"), (v(&["nota"]), "wrong-node-kind"), (v(&["nope"]), "unknown-node"), (v(&[]), "too-few-members"), (v(&["late", "codex"]), "already-in-band")] {
            assert_eq!(code(add_members(&mut d, &id, &ids, false, &mut t)), c, "{ids:?}");
        }
        assert_eq!(d, before);
    }

    #[test]
    fn a_member_leaves_its_band_to_where_it_was_dropped_or_beside_the_band_the_shown_member_is_another_one_a_band_left_with_none_goes() {
        let (mut d, mut t) = world();
        let id = create(&mut d, &v(&["codex", "shell"]), &mut t).unwrap()["id"].as_str().unwrap().to_string();
        add_members(&mut d, &id, &v(&["other"]), false, &mut t).unwrap();
        let at = |d: &Value, x: &str| frame(d, x)[0].clone();
        remove_member(&mut d, &id, "codex", &Value::Null, "NOW").unwrap();
        assert_eq!([b(&d, &id)["memberNodeIds"].clone(), b(&d, &id)["selectedMemberId"].clone(), at(&d, "codex")], [json!(["other", "shell"]), json!("other"), json!([10020 + 720 + 24, 9600 + 24])]);
        assert_eq!([at(&d, "other"), at(&d, "shell")], [json!([10020, 9684]), json!([10020, 10124])]);
        remove_member(&mut d, &id, "shell", &json!({ "x": 5, "y": 6 }), "NOW").unwrap();
        assert_eq!([b(&d, &id)["memberNodeIds"].clone(), at(&d, "shell")], [json!(["other"]), json!([5, 6])]);
        assert_eq!(code(remove_member(&mut d, &id, "shell", &Value::Null, "NOW")), "not-a-member");
        assert_eq!(remove_member(&mut d, &id, "other", &Value::Null, "NOW").unwrap(), Some(id.clone()), "the last one out: the band is named to go");
    }

    #[test]
    fn a_member_takes_another_place_in_the_list_of_its_band_and_goes_from_one_band_to_another_first_there_and_shown() {
        let (mut d, mut t) = world();
        list(&mut d, "nodes").extend([terminal("x", 0.0, 900.0, 480.0, 300.0), terminal("y", 0.0, 1300.0, 480.0, 300.0)]);
        let one = create(&mut d, &v(&["codex", "shell", "other"]), &mut t).unwrap()["id"].as_str().unwrap().to_string();
        let two = create(&mut d, &v(&["x", "y"]), &mut t).unwrap()["id"].as_str().unwrap().to_string();
        let shown = b(&d, &one)["selectedMemberId"].clone();
        let first = st(&b(&d, &one)["memberNodeIds"][0]).to_string();
        move_member(&mut d, &one, &first, 2.0, "NOW").unwrap();
        let a = b(&d, &one);
        assert_eq!([json!(a["memberNodeIds"].as_array().unwrap().len()), a["memberNodeIds"][2].clone(), a["selectedMemberId"].clone()], [json!(3), json!("other"), shown]);
        move_member(&mut d, &one, "other", -3.0, "NOW").unwrap();
        assert_eq!(b(&d, &one)["memberNodeIds"][0], "other");
        move_member_to(&mut d, &one, "other", &two, &mut t).unwrap();
        assert_eq!([json!(b(&d, &one)["memberNodeIds"].as_array().unwrap().contains(&json!("other"))), b(&d, &two)["memberNodeIds"].clone(), b(&d, &two)["selectedMemberId"].clone()],
            [json!(false), json!(["other", "x", "y"]), json!("other")]);
        let head = st(&b(&d, &one)["memberNodeIds"][0]).to_string();
        assert!(move_member(&mut d, &one, "x", 0.0, "NOW").is_err());
        assert!(move_member_to(&mut d, &one, "x", &two, &mut t).is_err());
        assert!(move_member_to(&mut d, &one, &head, &one, &mut t).is_err());
    }

    #[test]
    fn a_band_resized_takes_the_new_frame_at_least_the_list_and_a_terminal_and_its_members_follow() {
        let members: Vec<Value> = [1, 2].iter().map(|n| json!({ "id": format!("t{n}"), "frame": [[n * 400, 0], [320, 240]], "content": { "terminal": { "_0": {} } } })).collect();
        let mut d = json!({ "nodes": members });
        let mut next = 0;
        let mut t = Tools { now: Box::new(|| "5".into()), clock: Box::new(|| 0), new_id: Box::new(move || { next += 1; format!("b{next}") }) };
        let id = create(&mut d, &v(&["t1", "t2"]), &mut t).unwrap()["id"].as_str().unwrap().to_string();
        resize(&mut d, &id, &json!({ "x": 10, "y": 20, "width": 900, "height": 400 }), "6").unwrap();
        assert_eq!(b(&d, &id)["frame"], json!([[10, 20], [900, 400]]));
        assert_eq!(frame(&d, &id), json!([[10, 20], [900, 44]]));
        for m in ["t1", "t2"] {
            assert_eq!(frame(&d, m)[1], json!([900 - 240, 400]));
        }
        resize(&mut d, &id, &json!({ "x": 10, "y": 20, "width": 100, "height": 50 }), "7").unwrap();
        assert_eq!(b(&d, &id)["frame"][1], json!([560, 240]));
    }
}
