//! Port of desktop/note-stacks.cjs: Fichário, a stack of notes shown as one card with pages. The stack is a node of
//! its own, content.noteStack._0 { name, memberNodeIds, frontNoteId, hasCustomName, uniformColor, uniformCustomColor },
//! and its notes stay nodes of the canvas, tucked at the origin of the stack.
use crate::*;

const WIDTH_MIN: f64 = 270.0;
const GUTTER: f64 = 23.0;
const RATIO: f64 = 1.4;
const ROW: f64 = 12.0;
const SPILL: f64 = 24.0;
const NAME: &str = "Fichário";

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri note stack", code, detail)
}
fn is_stack(n: &Value) -> bool {
    n["content"]["noteStack"]["_0"].is_object()
}
fn is_note(n: &Value) -> bool {
    n["content"]["stickyNote"]["_0"].is_object()
}
fn held(d: &mut Value, i: usize) -> &mut Value {
    &mut d["nodes"][i]["content"]["noteStack"]["_0"]
}
fn pages(d: &Value, i: usize) -> Vec<String> {
    d["nodes"][i]["content"]["noteStack"]["_0"]["memberNodeIds"].as_array().into_iter().flatten().map(|v| st(v).to_string()).collect()
}
fn find(d: &Value, stack_id: &str) -> R<usize> {
    let i = node_at(d, stack_id).ok_or_else(|| fail("unknown-node", stack_id))?;
    if !is_stack(&d["nodes"][i]) {
        return Err(fail("wrong-node-kind", stack_id));
    }
    Ok(i)
}
fn holder(d: &Value, note_id: &str) -> Option<String> {
    nodes(d).iter().enumerate().find(|(i, n)| is_stack(n) && pages(d, *i).iter().any(|p| p == note_id)).map(|(_, n)| st(&n["id"]).to_string())
}
fn xy(n: &Value) -> (f64, f64) {
    (f(&n["frame"][0][0]), f(&n["frame"][0][1]))
}
// Reading order: rows from the top (tops within ROW of each other are one row), each from the left.
fn reading(mut cards: Vec<Value>) -> Vec<Value> {
    cards.sort_by(|a, b| xy(a).1.total_cmp(&xy(b).1).then(xy(a).0.total_cmp(&xy(b).0)));
    let mut rows: Vec<Vec<Value>> = Vec::new();
    for n in cards {
        match rows.last_mut() {
            Some(row) if (xy(&n).1 - xy(&row[0]).1).abs() <= ROW => row.push(n),
            _ => rows.push(vec![n]),
        }
    }
    rows.into_iter().flat_map(|mut row| { row.sort_by(|a, b| xy(a).0.total_cmp(&xy(b).0)); row }).collect()
}
fn tuck(d: &mut Value, i: usize, stamp: &str) {
    let origin = d["nodes"][i]["frame"][0].clone();
    for id in pages(d, i) {
        if let Some(p) = node_at(d, &id) {
            d["nodes"][p]["frame"] = json!([origin, d["nodes"][p]["frame"][1]]);
            d["nodes"][p]["lastModifiedAt"] = stamp.into();
        }
    }
}
// The ropes between a note and a terminal follow the note into the stack, and back out of it: one rope per terminal.
fn move_ropes(d: &mut Value, from: &[String], to: &str) {
    let Some(links) = d["noteConnections"].as_array() else { return };
    let mut seen: Vec<Value> = links.iter().filter(|l| l["noteNodeId"] == to).map(|l| l["terminalId"].clone()).collect();
    let mut kept = Vec::new();
    for link in links {
        if !from.iter().any(|x| link["noteNodeId"] == x.as_str()) {
            kept.push(link.clone());
            continue;
        }
        if seen.contains(&link["terminalId"]) {
            continue;
        }
        seen.push(link["terminalId"].clone());
        let mut moved = link.clone();
        moved["noteNodeId"] = to.into();
        kept.push(moved);
    }
    d["noteConnections"] = kept.into();
}
fn drop_ropes_of(d: &mut Value, id: &str) {
    let links = list(d, "noteConnections");
    links.retain(|l| l["noteNodeId"] != id);
}

/// Colocar no Fichário and Adicionar ao Fichário. Answers the stack node.
pub fn stack(d: &mut Value, node_ids: &[String], t: &mut Tools) -> R<Value> {
    let mut ids: Vec<String> = Vec::new();
    for id in node_ids {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    let chosen: Vec<Value> = ids.iter().map(|id| node_at(d, id).map(|i| d["nodes"][i].clone()).ok_or_else(|| fail("unknown-node", id))).collect::<R<_>>()?;
    let stacks: Vec<Value> = chosen.iter().filter(|n| is_stack(n)).cloned().collect();
    let loose: Vec<Value> = chosen.into_iter().filter(|n| !is_stack(n)).collect();
    for n in &loose {
        if !is_note(n) {
            return Err(fail("wrong-node-kind", st(&n["id"])));
        }
        if holder(d, st(&n["id"])).is_some() {
            return Err(fail("already-in-stack", st(&n["id"])));
        }
    }
    let stamp = (t.now)();
    let read = reading(loose);
    let page_ids: Vec<String> = read.iter().map(|n| st(&n["id"]).to_string()).collect();
    if stacks.is_empty() {
        if read.len() < 2 {
            return Err(fail("too-few-notes", ""));
        }
        let note_width = read.iter().map(|n| f(&n["frame"][1][0])).fold(WIDTH_MIN, f64::max);
        let height = read.iter().map(|n| f(&n["frame"][1][1])).fold(round(note_width * RATIO), f64::max);
        let node = json!({ "id": t.id(), "frame": [read[0]["frame"][0], [num(note_width + GUTTER), num(height)]], "zIndex": num(top_z(nodes(d)) + 1.0), "isLocked": false, "isRedacted": false,
            "createdAt": stamp, "lastModifiedAt": stamp,
            "content": { "noteStack": { "_0": { "name": NAME, "memberNodeIds": page_ids, "frontNoteId": page_ids[0], "hasCustomName": false, "uniformColor": null, "uniformCustomColor": null } } } });
        list(d, "nodes").push(node.clone());
        let id = st(&node["id"]).to_string();
        move_ropes(d, &page_ids, &id);
        let i = node_at(d, &id).unwrap();
        tuck(d, i, &stamp);
        return Ok(d["nodes"][i].clone());
    }
    if stacks.len() < 2 && read.is_empty() {
        return Err(fail("too-few-notes", ""));
    }
    let mut sorted = stacks.clone();
    let z = |n: &Value| n["zIndex"].as_f64().unwrap_or(0.0);
    sorted.sort_by(|a, b| z(b).total_cmp(&z(a)));
    let top = st(&sorted[0]["id"]).to_string();
    let others: Vec<String> = sorted[1..].iter().map(|n| st(&n["id"]).to_string()).collect();
    let ti = node_at(d, &top).unwrap();
    let mut members: Vec<String> = others.iter().flat_map(|o| pages(d, node_at(d, o).unwrap())).collect();
    members.extend(page_ids.iter().cloned());
    members.extend(pages(d, ti));
    held(d, ti)["memberNodeIds"] = json!(members);
    let from: Vec<String> = others.iter().chain(&page_ids).cloned().collect();
    move_ropes(d, &from, &top);
    list(d, "nodes").retain(|n| !others.iter().any(|o| n["id"] == o.as_str()));
    let ti = node_at(d, &top).unwrap();
    d["nodes"][ti]["lastModifiedAt"] = stamp.clone().into();
    tuck(d, ti, &stamp);
    Ok(d["nodes"][ti].clone())
}

/// The page that is shown.
pub fn front(d: &mut Value, stack_id: &str, note_id: &str, stamp: &str) -> R<()> {
    let i = find(d, stack_id)?;
    if !pages(d, i).iter().any(|p| p == note_id) {
        return Err(fail("not-a-page", note_id));
    }
    held(d, i)["frontNoteId"] = note_id.into();
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    Ok(())
}

// A stack that holds one page or none and was not named by the person gives way: its last note takes its place and order.
fn settle(d: &mut Value, id: &str, stamp: &str) {
    let i = node_at(d, id).unwrap();
    let p = pages(d, i);
    let h = held(d, i);
    if !p.iter().any(|x| h["frontNoteId"] == x.as_str()) {
        h["frontNoteId"] = p.first().map_or(Value::Null, |x| x.clone().into());
    }
    if p.len() > 1 || h["hasCustomName"] == true {
        return;
    }
    let (origin, z) = (d["nodes"][i]["frame"][0].clone(), d["nodes"][i]["zIndex"].clone());
    match p.first().and_then(|x| node_at(d, x)) {
        Some(last) => {
            d["nodes"][last]["frame"] = json!([origin, d["nodes"][last]["frame"][1]]);
            d["nodes"][last]["zIndex"] = z;
            d["nodes"][last]["lastModifiedAt"] = stamp.into();
            let last_id = st(&d["nodes"][last]["id"]).to_string();
            move_ropes(d, &[id.to_string()], &last_id);
        }
        None => drop_ropes_of(d, id),
    }
    list(d, "nodes").retain(|n| n["id"] != id);
}

/// Remover do Fichário: the note lands to the right of the stack, 24 lower for each page before it; or at `at`.
pub fn spill(d: &mut Value, stack_id: &str, note_id: &str, at: &Value, stamp: &str) -> R<()> {
    let i = find(d, stack_id)?;
    let p = pages(d, i);
    let index = p.iter().position(|x| x == note_id).ok_or_else(|| fail("not-a-page", note_id))?;
    held(d, i)["memberNodeIds"] = json!(p.iter().filter(|x| *x != note_id).collect::<Vec<_>>());
    let fr = d["nodes"][i]["frame"].clone();
    if let Some(n) = node_at(d, note_id) {
        let to = if at.is_object() { json!([at["x"], at["y"]]) } else { json!([num(f(&fr[0][0]) + f(&fr[1][0]) + SPILL), num(f(&fr[0][1]) + index as f64 * SPILL)]) };
        d["nodes"][n]["frame"] = json!([to, d["nodes"][n]["frame"][1]]);
        d["nodes"][n]["lastModifiedAt"] = stamp.into();
    }
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    settle(d, stack_id, stamp);
    Ok(())
}

/// Desempilhar Todas as Páginas: every page out, the front one at the place of the stack, the others beside it.
pub fn unstack(d: &mut Value, stack_id: &str, stamp: &str) -> R<()> {
    let i = find(d, stack_id)?;
    let p = pages(d, i);
    let front = d["nodes"][i]["content"]["noteStack"]["_0"]["frontNoteId"].as_str().filter(|x| p.iter().any(|y| y == x)).map(str::to_string).or_else(|| p.first().cloned());
    let fr = d["nodes"][i]["frame"].clone();
    let mut beside = 0.0;
    for id in &p {
        let Some(n) = node_at(d, id) else { continue };
        let to = if Some(id) == front.as_ref() { fr[0].clone() } else {
            let to = json!([num(f(&fr[0][0]) + f(&fr[1][0]) + SPILL), num(f(&fr[0][1]) + beside * SPILL)]);
            beside += 1.0;
            to
        };
        d["nodes"][n]["frame"] = json!([to, d["nodes"][n]["frame"][1]]);
        d["nodes"][n]["lastModifiedAt"] = stamp.into();
    }
    match &front {
        Some(fid) => move_ropes(d, &[stack_id.to_string()], fid),
        None => drop_ropes_of(d, stack_id),
    }
    list(d, "nodes").retain(|n| n["id"] != stack_id);
    Ok(())
}

/// Adicionar Nota: a note that is no page yet goes in right after the tab it was asked from, or first, and is shown.
pub fn insert(d: &mut Value, stack_id: &str, note_id: &str, after: Option<&str>, stamp: &str) -> R<()> {
    let i = find(d, stack_id)?;
    let n = node_at(d, note_id).ok_or_else(|| fail("unknown-node", note_id))?;
    if !is_note(&d["nodes"][n]) {
        return Err(fail("wrong-node-kind", note_id));
    }
    if holder(d, note_id).is_some() {
        return Err(fail("already-in-stack", note_id));
    }
    let mut p = pages(d, i);
    let at = after.and_then(|a| p.iter().position(|x| x == a)).map_or(0, |x| x + 1);
    p.insert(at, note_id.into());
    held(d, i)["memberNodeIds"] = json!(p);
    held(d, i)["frontNoteId"] = note_id.into();
    move_ropes(d, &[note_id.to_string()], stack_id);
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    tuck(d, i, stamp);
    Ok(())
}

/// A note dropped on a stack comes in first and is the page shown; a page of another stack is moved.
pub fn drop(d: &mut Value, stack_id: &str, note_id: &str, stamp: &str) -> R<()> {
    find(d, stack_id)?;
    let n = node_at(d, note_id).ok_or_else(|| fail("unknown-node", note_id))?;
    // Own (owner request 2026-11-18): a stack dropped on a stack is merged into it, as Adicionar ao Fichário joins two
    // (`stack`): its pages come in at the head, its page shown is shown, its ropes come along, it goes. The page refuses.
    if is_stack(&d["nodes"][n]) && note_id != stack_id {
        let shown = d["nodes"][n]["content"]["noteStack"]["_0"]["frontNoteId"].clone();
        let mut members = pages(d, n);
        move_ropes(d, &[note_id.to_string()], stack_id);
        list(d, "nodes").retain(|x| x["id"] != note_id);
        let i = node_at(d, stack_id).unwrap();
        members.extend(pages(d, i));
        held(d, i)["memberNodeIds"] = json!(members);
        if shown.is_string() {
            held(d, i)["frontNoteId"] = shown;
        }
        d["nodes"][i]["lastModifiedAt"] = stamp.into();
        tuck(d, i, stamp);
        return Ok(());
    }
    if !is_note(&d["nodes"][n]) {
        return Err(fail("wrong-node-kind", note_id));
    }
    let source = holder(d, note_id);
    if source.as_deref() == Some(stack_id) {
        return Err(fail("already-in-stack", note_id));
    }
    match source {
        Some(src) => {
            let si = node_at(d, &src).unwrap();
            let left: Vec<String> = pages(d, si).into_iter().filter(|x| x != note_id).collect();
            held(d, si)["memberNodeIds"] = json!(left);
            d["nodes"][si]["lastModifiedAt"] = stamp.into();
            settle(d, &src, stamp);
        }
        None => move_ropes(d, &[note_id.to_string()], stack_id),
    }
    let i = node_at(d, stack_id).unwrap();
    let mut p = pages(d, i);
    p.insert(0, note_id.into());
    held(d, i)["memberNodeIds"] = json!(p);
    held(d, i)["frontNoteId"] = note_id.into();
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    tuck(d, i, stamp);
    Ok(())
}

/// The pages in another order: the page at `from` goes to `to`, brought to the nearest end when beyond one.
pub fn reorder(d: &mut Value, stack_id: &str, from: f64, to: f64, stamp: &str) -> R<()> {
    let i = find(d, stack_id)?;
    let mut p = pages(d, i);
    if from.fract() != 0.0 || from < 0.0 || from >= p.len() as f64 || !to.is_finite() {
        return Err(fail("not-a-page", crate::ipc::js_text(&num(from))));
    }
    let moved = p.remove(from as usize);
    p.insert(round(to).clamp(0.0, p.len() as f64) as usize, moved);
    held(d, i)["memberNodeIds"] = json!(p);
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    Ok(())
}

/// Renomear o Fichário: a name marks it as named by the person; none puts the first name back.
pub fn rename(d: &mut Value, stack_id: &str, name: &Value, stamp: &str) -> R<()> {
    let i = find(d, stack_id)?;
    if !name.is_null() && !name.as_str().is_some_and(|s| utf16(s) <= 200) {
        return Err(fail("invalid-name", ""));
    }
    let kept = name.as_str().unwrap_or("").trim();
    let h = held(d, i);
    if kept.is_empty() {
        h["name"] = NAME.into();
        h["hasCustomName"] = false.into();
    } else {
        h["name"] = kept.into();
        h["hasCustomName"] = true.into();
    }
    d["nodes"][i]["lastModifiedAt"] = stamp.into();
    Ok(())
}

/// Cards about to be deleted. A deleted stack takes its pages with it; a deleted page leaves its stack. Answers the
/// ids that go besides the ones named.
pub fn forget(d: &mut Value, gone: &[String], stamp: &str) -> Vec<String> {
    let mut also = Vec::new();
    let stacks: Vec<String> = nodes(d).iter().filter(|n| is_stack(n)).map(|n| st(&n["id"]).to_string()).collect();
    for id in stacks {
        let Some(i) = node_at(d, &id) else { continue };
        let p = pages(d, i);
        if gone.contains(&id) {
            also.extend(p.into_iter().filter(|x| !gone.contains(x)));
            continue;
        }
        if !p.iter().any(|x| gone.contains(x)) {
            continue;
        }
        held(d, i)["memberNodeIds"] = json!(p.into_iter().filter(|x| !gone.contains(x)).collect::<Vec<_>>());
        settle(d, &id, stamp);
    }
    also
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, x: i64, y: i64, w: i64, h: i64) -> Value {
        json!({ "id": id, "frame": [[x, y], [w, h]], "zIndex": 1, "content": { "stickyNote": { "_0": { "fileName": format!("{id}.md") } } } })
    }
    fn terminal(id: &str) -> Value {
        json!({ "id": id, "frame": [[0, 0], [480, 300]], "zIndex": 1, "content": { "terminal": { "_0": { "id": id } } } })
    }
    fn world() -> (Value, Tools) {
        let mut n = 0;
        let t = Tools { now: Box::new(|| "NOW".into()), clock: Box::new(|| 0), new_id: Box::new(move || { n += 1; format!("S{n}") }) };
        let d = json!({ "nodes": [note("c", 100, 400, 260, 220), note("a", 100, 100, 260, 220), note("b", 500, 105, 300, 500), note("d", 900, 900, 260, 220), terminal("t"), terminal("u")],
            "noteConnections": [{ "id": "r1", "terminalId": "t", "noteNodeId": "a" }, { "id": "r2", "terminalId": "t", "noteNodeId": "b" }, { "id": "r3", "terminalId": "u", "noteNodeId": "d" }], "noteToNoteConnections": [] });
        (d, t)
    }
    fn v(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }
    fn h(d: &Value, id: &str) -> Value {
        d["nodes"][node_at(d, id).unwrap()]["content"]["noteStack"]["_0"].clone()
    }
    fn at(d: &Value, id: &str) -> Value {
        node_at(d, id).map_or(Value::Null, |i| d["nodes"][i]["frame"][0].clone())
    }
    fn code<T: std::fmt::Debug>(r: R<T>) -> String {
        r.unwrap_err().code
    }
    fn id_of(v: &Value) -> String {
        st(&v["id"]).to_string()
    }

    #[test]
    fn two_or_more_loose_notes_become_a_stack() {
        let (mut d, mut t) = world();
        let node = stack(&mut d, &v(&["c", "b", "a"]), &mut t).unwrap();
        assert_eq!(node, json!({ "id": "S1", "frame": [[100, 100], [323, 500]], "zIndex": 2, "isLocked": false, "isRedacted": false, "createdAt": "NOW", "lastModifiedAt": "NOW",
            "content": { "noteStack": { "_0": { "name": "Fichário", "memberNodeIds": ["a", "b", "c"], "frontNoteId": "a", "hasCustomName": false, "uniformColor": null, "uniformCustomColor": null } } } }));
        assert_eq!([at(&d, "a"), at(&d, "b"), at(&d, "c"), d["nodes"][node_at(&d, "b").unwrap()]["frame"][1].clone()], [json!([100, 100]), json!([100, 100]), json!([100, 100]), json!([300, 500])]);
        assert_eq!(d["noteConnections"], json!([{ "id": "r1", "terminalId": "t", "noteNodeId": "S1" }, { "id": "r3", "terminalId": "u", "noteNodeId": "d" }]), "one rope per terminal on the stack");
        let (mut small, mut st2) = world();
        assert_eq!(stack(&mut small, &v(&["a", "c"]), &mut st2).unwrap()["frame"], json!([[100, 100], [293, 378]]));
        for (ids, c) in [(v(&["a"]), "too-few-notes"), (v(&["a", "t"]), "wrong-node-kind"), (v(&["a", "nope"]), "unknown-node")] {
            let (mut w, _) = world();
            assert_eq!(code(stack(&mut w, &ids, &mut t)), c);
        }
        assert_eq!(code(stack(&mut d, &v(&["a", "d"]), &mut t)), "already-in-stack");
    }

    #[test]
    fn a_stack_takes_loose_notes_and_other_stacks_at_the_head_of_its_list_the_one_on_top_keeps_its_id_and_the_others_go() {
        let (mut d, mut t) = world();
        let first = id_of(&stack(&mut d, &v(&["a", "b"]), &mut t).unwrap());
        stack(&mut d, &[first.clone(), "c".into()], &mut t).unwrap();
        assert_eq!([h(&d, &first)["memberNodeIds"].clone(), h(&d, &first)["frontNoteId"].clone(), at(&d, "c")], [json!(["c", "a", "b"]), json!("a"), json!([100, 100])]);
        list(&mut d, "nodes").extend([note("e", 0, 0, 260, 220), note("f", 300, 0, 260, 220)]);
        let second = stack(&mut d, &v(&["e", "f"]), &mut t).unwrap();
        assert!(f(&second["zIndex"]) > f(&d["nodes"][node_at(&d, &first).unwrap()]["zIndex"]));
        let kept = stack(&mut d, &[first.clone(), id_of(&second), "d".into()], &mut t).unwrap();
        assert_eq!(id_of(&kept), id_of(&second));
        assert_eq!([h(&d, &id_of(&kept))["memberNodeIds"].clone(), json!(node_at(&d, &first).is_some()), at(&d, "a"), at(&d, "d")], [json!(["c", "a", "b", "d", "e", "f"]), json!(false), json!([0, 0]), json!([0, 0])]);
        let mut ropes: Vec<Value> = d["noteConnections"].as_array().unwrap().iter().map(|l| json!([l["terminalId"], l["noteNodeId"]])).collect();
        ropes.sort_by_key(|x| x.to_string());
        assert_eq!(ropes, [json!(["t", id_of(&second)]), json!(["u", id_of(&second)])]);
        assert_eq!(code(stack(&mut d, &[id_of(&kept)], &mut t)), "too-few-notes");
    }

    #[test]
    fn the_page_shown_is_one_of_the_pages_a_note_removed_lands_beside_the_stack_a_stack_left_with_one_page_gives_way_to_it_unless_it_was_named() {
        let (mut d, mut t) = world();
        let s = id_of(&stack(&mut d, &v(&["a", "b", "c"]), &mut t).unwrap());
        front(&mut d, &s, "c", "NOW").unwrap();
        assert_eq!(h(&d, &s)["frontNoteId"], "c");
        assert_eq!(code(front(&mut d, &s, "d", "NOW")), "not-a-page");
        spill(&mut d, &s, "c", &Value::Null, "NOW").unwrap();
        assert_eq!([h(&d, &s)["memberNodeIds"].clone(), h(&d, &s)["frontNoteId"].clone(), at(&d, "c")], [json!(["a", "b"]), json!("a"), json!([100 + 323 + 24, 100 + 48])]);
        spill(&mut d, &s, "a", &json!({ "x": 5, "y": 6 }), "NOW").unwrap();
        assert_eq!([at(&d, "a"), json!(node_at(&d, &s).is_some()), at(&d, "b"), d["nodes"][node_at(&d, "b").unwrap()]["zIndex"].clone()], [json!([5, 6]), json!(false), json!([100, 100]), json!(2)]);
        assert_eq!(d["noteConnections"].as_array().unwrap().iter().find(|l| l["terminalId"] == "t").unwrap()["noteNodeId"], "b");
        let (mut named, mut nt) = world();
        let kept = id_of(&stack(&mut named, &v(&["a", "c"]), &mut nt).unwrap());
        rename(&mut named, &kept, &json!(" Pesquisa "), "NOW").unwrap();
        assert_eq!([h(&named, &kept)["name"].clone(), h(&named, &kept)["hasCustomName"].clone()], [json!("Pesquisa"), json!(true)]);
        spill(&mut named, &kept, "a", &Value::Null, "NOW").unwrap();
        spill(&mut named, &kept, "c", &Value::Null, "NOW").unwrap();
        assert_eq!([h(&named, &kept)["memberNodeIds"].clone(), h(&named, &kept)["frontNoteId"].clone()], [json!([]), Value::Null]);
        rename(&mut named, &kept, &Value::Null, "NOW").unwrap();
        assert_eq!([h(&named, &kept)["name"].clone(), h(&named, &kept)["hasCustomName"].clone()], [json!("Fichário"), json!(false)]);
    }

    #[test]
    fn desempilhar_frees_every_page_and_removes_the_stack_a_deleted_stack_takes_its_pages_a_deleted_page_leaves_its_stack() {
        let (mut d, mut t) = world();
        let s = id_of(&stack(&mut d, &v(&["a", "b", "c"]), &mut t).unwrap());
        front(&mut d, &s, "b", "NOW").unwrap();
        unstack(&mut d, &s, "NOW").unwrap();
        assert_eq!([json!(node_at(&d, &s).is_some()), at(&d, "b"), at(&d, "a"), at(&d, "c")], [json!(false), json!([100, 100]), json!([447, 100]), json!([447, 124])]);
        assert_eq!(d["noteConnections"].as_array().unwrap().iter().find(|l| l["terminalId"] == "t").unwrap()["noteNodeId"], "b");
        let again = id_of(&stack(&mut d, &v(&["a", "b", "c"]), &mut t).unwrap());
        assert!(forget(&mut d, &v(&["a"]), "NOW").is_empty());
        assert_eq!(h(&d, &again)["memberNodeIds"], json!(["b", "c"]));
        assert_eq!(forget(&mut d, &[again.clone(), "b".into()], "NOW"), ["c"], "the pages of a deleted stack go with it");
        let (mut two, mut tt) = world();
        let pair = id_of(&stack(&mut two, &v(&["a", "c"]), &mut tt).unwrap());
        assert!(forget(&mut two, &v(&["a"]), "NOW").is_empty());
        assert_eq!([json!(node_at(&two, &pair).is_some()), at(&two, "c")], [json!(false), json!([100, 100])], "left with one page, the stack gives way to it");
    }

    #[test]
    fn adicionar_nota_puts_a_new_note_right_after_the_tab_it_was_asked_from_or_first_and_shows_it() {
        let (mut d, mut t) = world();
        let s = id_of(&stack(&mut d, &v(&["a", "b", "c"]), &mut t).unwrap());
        list(&mut d, "nodes").extend([note("n1", 0, 0, 260, 220), note("n2", 0, 0, 260, 220)]);
        insert(&mut d, &s, "n1", Some("b"), "NOW").unwrap();
        assert_eq!([h(&d, &s)["memberNodeIds"].clone(), h(&d, &s)["frontNoteId"].clone(), at(&d, "n1")], [json!(["a", "b", "n1", "c"]), json!("n1"), json!([100, 100])]);
        insert(&mut d, &s, "n2", None, "NOW").unwrap();
        assert_eq!([h(&d, &s)["memberNodeIds"].clone(), h(&d, &s)["frontNoteId"].clone()], [json!(["n2", "a", "b", "n1", "c"]), json!("n2")]);
        for (id, c) in [("a", "already-in-stack"), ("t", "wrong-node-kind"), ("nope", "unknown-node")] {
            assert_eq!(code(insert(&mut d, &s, id, None, "NOW")), c);
        }
    }

    #[test]
    fn a_note_dropped_on_a_stack_comes_in_first_and_is_the_page_shown_loose_or_out_of_another_stack_its_ropes_come_with_it() {
        let (mut d, mut t) = world();
        let first = id_of(&stack(&mut d, &v(&["a", "c"]), &mut t).unwrap());
        drop(&mut d, &first, "d", "NOW").unwrap();
        assert_eq!([h(&d, &first)["memberNodeIds"].clone(), h(&d, &first)["frontNoteId"].clone(), at(&d, "d")], [json!(["d", "a", "c"]), json!("d"), json!([100, 100])]);
        let mut ropes: Vec<String> = d["noteConnections"].as_array().unwrap().iter().map(|l| format!("{}>{}", st(&l["terminalId"]), st(&l["noteNodeId"]))).collect();
        ropes.sort();
        assert_eq!(ropes, [format!("t>{first}"), "t>b".into(), format!("u>{first}")]);
        list(&mut d, "nodes").extend([note("e", 900, 0, 260, 220), note("f", 1200, 0, 260, 220), note("g", 1500, 0, 260, 220)]);
        let second = id_of(&stack(&mut d, &v(&["e", "f", "g"]), &mut t).unwrap());
        drop(&mut d, &first, "f", "NOW").unwrap();
        assert_eq!([h(&d, &first)["memberNodeIds"].clone(), h(&d, &first)["frontNoteId"].clone(), h(&d, &second)["memberNodeIds"].clone()], [json!(["f", "d", "a", "c"]), json!("f"), json!(["e", "g"])]);
        drop(&mut d, &first, "g", "NOW").unwrap();
        assert_eq!([json!(h(&d, &first)["memberNodeIds"].as_array().unwrap()[..2]), json!(node_at(&d, &second).is_some()), at(&d, "e")], [json!(["g", "f"]), json!(false), json!([900, 0])]);
        assert_eq!(code(drop(&mut d, &first, "g", "NOW")), "already-in-stack");
        assert_eq!(code(drop(&mut d, &first, "t", "NOW")), "wrong-node-kind");
    }

    #[test]
    fn a_stack_dropped_on_a_stack_is_merged_into_it_its_pages_first_its_page_shown_its_ropes_along() {
        let (mut d, mut t) = world();
        let first = id_of(&stack(&mut d, &v(&["a", "c"]), &mut t).unwrap());
        let second = id_of(&stack(&mut d, &v(&["b", "d"]), &mut t).unwrap());
        drop(&mut d, &first, &second, "NOW").unwrap();
        assert_eq!([h(&d, &first)["memberNodeIds"].clone(), h(&d, &first)["frontNoteId"].clone(), json!(node_at(&d, &second).is_some()), at(&d, "d")],
            [json!(["b", "d", "a", "c"]), json!("b"), json!(false), json!([100, 100])]);
        let mut ropes: Vec<String> = d["noteConnections"].as_array().unwrap().iter().map(|l| format!("{}>{}", st(&l["terminalId"]), st(&l["noteNodeId"]))).collect();
        ropes.sort();
        assert_eq!(ropes, [format!("t>{first}"), format!("u>{first}")]);
        assert_eq!(code(drop(&mut d, &first, &first, "NOW")), "wrong-node-kind");
    }

    #[test]
    fn the_pages_of_a_stack_are_put_in_another_order_the_page_shown_stays_the_one_it_was() {
        let (mut d, mut t) = world();
        let s = id_of(&stack(&mut d, &v(&["a", "b", "c"]), &mut t).unwrap());
        reorder(&mut d, &s, 0.0, 2.0, "NOW").unwrap();
        assert_eq!([h(&d, &s)["memberNodeIds"].clone(), h(&d, &s)["frontNoteId"].clone()], [json!(["b", "c", "a"]), json!("a")]);
        reorder(&mut d, &s, 2.0, -5.0, "NOW").unwrap();
        reorder(&mut d, &s, 1.0, 99.0, "NOW").unwrap();
        assert_eq!(h(&d, &s)["memberNodeIds"], json!(["a", "c", "b"]));
        assert_eq!(code(reorder(&mut d, &s, 7.0, 0.0, "NOW")), "not-a-page");
    }
}
