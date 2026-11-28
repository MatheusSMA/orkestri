//! Port of desktop/card-groups.cjs: Grupo of cards on a canvas. A group is a record in the list `groups` of the canvas
//! it is on and a `groupId` on each of its cards: groups: [{ id, name: "", colorHex: null, createdAt }].
use crate::*;

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri group", code, detail)
}
fn indexes(d: &Value, node_ids: &[String]) -> R<Vec<usize>> {
    let mut seen: Vec<&String> = Vec::new();
    let mut out = Vec::new();
    for id in node_ids {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        out.push(node_at(d, id).ok_or_else(|| fail("unknown-node", id))?);
    }
    Ok(out)
}

/// A group nobody is in is removed.
pub fn prune(d: &mut Value) {
    if !d["groups"].is_array() {
        return;
    }
    let used: Vec<Value> = nodes(d).iter().map(|n| n["groupId"].clone()).filter(truthy).collect();
    list(d, "groups").retain(|g| used.contains(&g["id"]));
}

/// Answers the id of the group the cards are in afterwards.
pub fn group(d: &mut Value, node_ids: &[String], t: &mut Tools) -> R<String> {
    let at = indexes(d, node_ids)?;
    if at.len() < 2 {
        return Err(fail("too-few-cards", ""));
    }
    let shared: Vec<Value> = at.iter().map(|i| d["nodes"][*i]["groupId"].clone()).collect();
    if shared.iter().all(|g| *g == shared[0])
        && let Some(only) = shared[0].as_str()
            && d["groups"].as_array().is_some_and(|gs| gs.iter().any(|g| g["id"] == only)) {
                return Ok(only.into());
            }
    let id = t.id();
    list(d, "groups").push(json!({ "id": id, "name": "", "colorHex": null, "createdAt": (t.now)() }));
    for i in at {
        d["nodes"][i]["groupId"] = id.clone().into();
    }
    prune(d);
    Ok(id)
}

/// Desagrupar: the cards named leave their groups.
pub fn ungroup(d: &mut Value, node_ids: &[String]) -> R<()> {
    for i in indexes(d, node_ids)? {
        d["nodes"][i].as_object_mut().unwrap().shift_remove("groupId");
    }
    prune(d);
    Ok(())
}

/// Renomear and Cor of the pill of a group.
pub fn update(d: &mut Value, group_id: &str, patch: &Value) -> R<()> {
    let i = d["groups"].as_array().and_then(|gs| gs.iter().position(|g| g["id"] == group_id)).ok_or_else(|| fail("unknown-group", group_id))?;
    let patch = patch.as_object().cloned().unwrap_or_default();
    if let Some(key) = patch.keys().find(|k| *k != "name" && *k != "colorHex") {
        return Err(fail("unsupported-patch", key));
    }
    if let Some(name) = patch.get("name") {
        let name = name.as_str().filter(|s| utf16(s) <= 200).ok_or_else(|| fail("invalid-name", ""))?;
        d["groups"][i]["name"] = name.trim().into();
    }
    if let Some(color) = patch.get("colorHex") {
        if !color.is_null() && !bands::hex_color(color) {
            return Err(fail("invalid-color", ""));
        }
        d["groups"][i]["colorHex"] = color.clone();
    }
    Ok(())
}

/// The groups of a canvas and who is in which: { groups, members: { nodeId: groupId } }.
pub fn snapshot(d: &Value) -> Value {
    let members: Map<String, Value> = nodes(d).iter().filter(|n| truthy(&n["groupId"])).map(|n| (st(&n["id"]).to_string(), n["groupId"].clone())).collect();
    json!({ "groups": d["groups"].as_array().cloned().unwrap_or_default(), "members": members })
}

/// Puts a snapshot back: the records as they were, each card that still exists in the group it was in, the others in none.
pub fn restore(d: &mut Value, kept: &Value) -> R<()> {
    let valid = kept["groups"].as_array().is_some_and(|gs| gs.iter().all(|g| g.is_object() && g["id"].is_string())) && kept["members"].is_object();
    if !valid {
        return Err(fail("invalid-snapshot", ""));
    }
    let known: Vec<&Value> = kept["groups"].as_array().unwrap().iter().map(|g| &g["id"]).collect();
    d["groups"] = kept["groups"].clone();
    for n in list(d, "nodes") {
        let id = &kept["members"][st(&n["id"])];
        if id.is_string() && known.contains(&id) {
            n["groupId"] = id.clone();
        } else {
            n.as_object_mut().unwrap().shift_remove("groupId");
        }
    }
    prune(d);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> (Value, Tools) {
        let mut n = 0;
        (json!({ "nodes": [{ "id": "a" }, { "id": "b" }, { "id": "c" }, { "id": "d" }] }),
            Tools { now: Box::new(|| "NOW".into()), clock: Box::new(|| 0), new_id: Box::new(move || { n += 1; format!("G{n}") }) })
    }
    fn where_(d: &Value) -> Value {
        Value::Object(nodes(d).iter().map(|n| (st(&n["id"]).to_string(), n["groupId"].clone())).collect())
    }
    fn v(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }
    fn ids(d: &Value) -> Value {
        d["groups"].as_array().unwrap().iter().map(|g| g["id"].clone()).collect()
    }

    #[test]
    fn cards_become_a_group_a_record_in_the_list_of_the_canvas_and_a_group_id_on_each_cards_that_already_share_one_keep_it() {
        let (mut d, mut t) = world();
        assert_eq!(group(&mut d, &v(&["a", "b", "a"]), &mut t).unwrap(), "G1");
        assert_eq!([d["groups"].clone(), where_(&d)], [json!([{ "id": "G1", "name": "", "colorHex": null, "createdAt": "NOW" }]), json!({ "a": "G1", "b": "G1", "c": null, "d": null })]);
        assert_eq!(group(&mut d, &v(&["b", "a"]), &mut t).unwrap(), "G1", "the same group: nothing new");
        assert_eq!(d["groups"].as_array().unwrap().len(), 1);
        assert_eq!(group(&mut d, &v(&["b", "c"]), &mut t).unwrap(), "G2");
        assert_eq!([ids(&d), where_(&d)], [json!(["G1", "G2"]), json!({ "a": "G1", "b": "G2", "c": "G2", "d": null })]);
        assert_eq!(group(&mut d, &v(&["a", "d"]), &mut t).unwrap(), "G3");
        assert_eq!(ids(&d), json!(["G2", "G3"]), "G1 has nobody left and is removed");
        for (x, c) in [(v(&["a"]), "too-few-cards"), (v(&["a", "a"]), "too-few-cards"), (v(&["a", "nope"]), "unknown-node")] {
            assert_eq!(group(&mut d, &x, &mut t).unwrap_err().code, c);
        }
    }

    #[test]
    fn desagrupar_frees_the_cards_named_a_group_left_with_one_card_stays_in_the_file_one_left_with_none_goes() {
        let (mut d, mut t) = world();
        group(&mut d, &v(&["a", "b", "c"]), &mut t).unwrap();
        ungroup(&mut d, &v(&["c"])).unwrap();
        assert_eq!([where_(&d), json!(d["groups"].as_array().unwrap().len()), json!(d["nodes"][2].get("groupId").is_some())], [json!({ "a": "G1", "b": "G1", "c": null, "d": null }), json!(1), json!(false)]);
        ungroup(&mut d, &v(&["b"])).unwrap();
        assert_eq!([where_(&d), ids(&d)], [json!({ "a": "G1", "b": null, "c": null, "d": null }), json!(["G1"])]);
        ungroup(&mut d, &v(&["a", "d"])).unwrap();
        assert_eq!([where_(&d), d["groups"].clone()], [json!({ "a": null, "b": null, "c": null, "d": null }), json!([])]);
    }

    #[test]
    fn a_group_takes_a_name_and_a_colour_a_card_removed_from_the_canvas_leaves_no_empty_group_behind() {
        let (mut d, mut t) = world();
        let id = group(&mut d, &v(&["a", "b"]), &mut t).unwrap();
        update(&mut d, &id, &json!({ "name": "  Pesquisa " })).unwrap();
        update(&mut d, &id, &json!({ "colorHex": "#FF9500" })).unwrap();
        assert_eq!(d["groups"][0], json!({ "id": id, "name": "Pesquisa", "colorHex": "#FF9500", "createdAt": "NOW" }));
        update(&mut d, &id, &json!({ "name": "", "colorHex": null })).unwrap();
        assert_eq!([d["groups"][0]["name"].clone(), d["groups"][0]["colorHex"].clone()], [json!(""), Value::Null]);
        for (patch, c) in [(json!({ "colorHex": "red" }), "invalid-color"), (json!({ "name": 5 }), "invalid-name"), (json!({ "id": "x" }), "unsupported-patch")] {
            assert_eq!(update(&mut d, &id, &patch).unwrap_err().code, c);
        }
        assert_eq!(update(&mut d, "nope", &json!({ "name": "x" })).unwrap_err().code, "unknown-group");
        list(&mut d, "nodes").retain(|n| n["id"] != "a" && n["id"] != "b");
        prune(&mut d);
        assert_eq!(d["groups"], json!([]));
    }

    #[test]
    fn the_groups_of_a_canvas_are_put_back_as_they_were_the_same_records_the_same_cards_in_each_a_card_that_is_gone_left_out() {
        let (mut d, mut t) = world();
        let first = group(&mut d, &v(&["a", "b"]), &mut t).unwrap();
        update(&mut d, &first, &json!({ "name": "Pesquisa", "colorHex": "#FF9500" })).unwrap();
        let before = snapshot(&d);
        group(&mut d, &v(&["a", "b", "c"]), &mut t).unwrap();
        let after = snapshot(&d);
        restore(&mut d, &before).unwrap();
        assert_eq!([d["groups"].clone(), where_(&d)], [json!([{ "id": first, "name": "Pesquisa", "colorHex": "#FF9500", "createdAt": "NOW" }]), json!({ "a": first, "b": first, "c": null, "d": null })]);
        restore(&mut d, &after).unwrap();
        assert_eq!([ids(&d), where_(&d)], [json!(["G2"]), json!({ "a": "G2", "b": "G2", "c": "G2", "d": null })]);
        list(&mut d, "nodes").retain(|n| n["id"] != "a" && n["id"] != "b");
        restore(&mut d, &before).unwrap();
        assert_eq!([d["groups"].clone(), where_(&d)], [json!([]), json!({ "c": null, "d": null })]);
        for bad in [Value::Null, json!({ "groups": "x", "members": {} }), json!({ "groups": [{ "name": "sem id" }], "members": {} }), json!({ "groups": [], "members": [] })] {
            assert_eq!(restore(&mut d, &bad).unwrap_err().code, "invalid-snapshot");
        }
    }
}
