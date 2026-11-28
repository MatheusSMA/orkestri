//! Port of desktop/sidebar-folders.cjs: Nova Pasta of the sidebar. A folder is an ITEM of the top of the list or of a
//! group, written as { folder: { _0: { id, name, isExpanded, workspaceIds, icon } } } (read with or without the `_0`).
use crate::*;

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri sidebar", code, detail)
}

/// The folder record of an item, or None.
pub fn folder_of(item: &Value) -> Option<&Value> {
    let f = &item["folder"];
    if f["_0"].is_object() { Some(&f["_0"]) } else if f.is_object() { Some(f) } else { None }
}
fn folder_mut(item: &mut Value) -> Option<&mut Value> {
    if item["folder"]["_0"].is_object() {
        Some(&mut item["folder"]["_0"])
    } else if item["folder"].is_object() {
        Some(&mut item["folder"])
    } else {
        None
    }
}
// The lists of a layout: the top, then the items of each group (made when a group has none).
fn lists(layout: &mut Value) -> Vec<&mut Vec<Value>> {
    list(layout, "topLevelItems");
    let (mut top, mut groups) = (None, Vec::new());
    for (key, value) in layout.as_object_mut().unwrap().iter_mut() {
        match key.as_str() {
            "topLevelItems" => top = value.as_array_mut(),
            "groups" => groups = value.as_array_mut().map(|gs| gs.iter_mut().map(|g| list(g, "items")).collect()).unwrap_or_default(),
            _ => {}
        }
    }
    top.into_iter().chain(groups).collect()
}
fn named(name: &Value) -> R<String> {
    match name.as_str() {
        Some(s) if !s.trim().is_empty() && utf16(s) <= 200 => Ok(s.trim().into()),
        _ => Err(fail("invalid-name", "")),
    }
}
fn find(layout: &mut Value, folder_id: &str) -> R<(usize, usize)> {
    for (l, items) in lists(layout).into_iter().enumerate() {
        if let Some(i) = items.iter().position(|item| folder_of(item).is_some_and(|f| f["id"] == folder_id)) {
            return Ok((l, i));
        }
    }
    Err(fail("unknown-folder", folder_id))
}
fn folder_at(layout: &mut Value, (l, i): (usize, usize)) -> &mut Value {
    let items = lists(layout).into_iter().nth(l).unwrap();
    folder_mut(&mut items[i]).unwrap()
}

/// A workspace out of every list and every folder: it is in one place only.
pub fn detach(layout: &mut Value, workspace_id: &str) {
    for items in lists(layout) {
        items.retain(|item| item["workspace"]["id"] != workspace_id);
        for item in items.iter_mut() {
            if let Some(f) = folder_mut(item) {
                let ids: Vec<Value> = f["workspaceIds"].as_array().cloned().unwrap_or_default().into_iter().filter(|x| x != workspace_id).collect();
                f["workspaceIds"] = ids.into();
            }
        }
    }
}

/// The top of the list names every workspace that is nowhere else, in the order of the store.
pub fn materialise(layout: &mut Value, known: &[String]) {
    let mut placed: Vec<Value> = Vec::new();
    for items in lists(layout) {
        for item in items.iter() {
            if item["workspace"]["id"].is_string() {
                placed.push(item["workspace"]["id"].clone());
            }
            if let Some(f) = folder_of(item) {
                placed.extend(f["workspaceIds"].as_array().cloned().unwrap_or_default());
            }
        }
    }
    for id in known {
        if !placed.contains(&json!(id)) {
            list(layout, "topLevelItems").push(json!({ "workspace": { "id": id } }));
        }
    }
}

/// Nova Pasta. From a workspace row the folder stands right after that row; from the heading of a group it stands in
/// that group; otherwise at the end of the top of the list. Answers the folder.
pub fn create(layout: &mut Value, known: &[String], name: &Value, after: Option<&str>, group: Option<&str>, id: String) -> R<Value> {
    let folder = json!({ "id": id, "name": named(name)?, "isExpanded": true, "workspaceIds": [], "icon": "folder" });
    let item = json!({ "folder": { "_0": folder } });
    materialise(layout, known);
    if let Some(gid) = group {
        let g = layout["groups"].as_array_mut().and_then(|gs| gs.iter_mut().find(|g| g["id"] == gid)).ok_or_else(|| fail("unknown-group", gid))?;
        list(g, "items").push(item);
        return Ok(folder);
    }
    let Some(after) = after else {
        list(layout, "topLevelItems").push(item);
        return Ok(folder);
    };
    for items in lists(layout) {
        // The row itself, or the folder that holds it: a folder does not stand inside a folder.
        let at = items.iter().position(|e| e["workspace"]["id"] == after || folder_of(e).is_some_and(|f| f["workspaceIds"].as_array().is_some_and(|ids| ids.contains(&json!(after)))));
        if let Some(at) = at {
            items.insert(at + 1, item);
            return Ok(folder);
        }
    }
    Err(fail("unknown-workspace", after))
}

pub fn move_workspace_in(layout: &mut Value, workspace_id: &str, folder_id: &str) -> R<()> {
    find(layout, folder_id)?;
    detach(layout, workspace_id);
    let at = find(layout, folder_id)?;
    list(folder_at(layout, at), "workspaceIds").push(workspace_id.into());
    Ok(())
}
pub fn set_expanded(layout: &mut Value, folder_id: &str, expanded: bool) -> R<()> {
    let at = find(layout, folder_id)?;
    folder_at(layout, at)["isExpanded"] = expanded.into();
    Ok(())
}
pub fn rename(layout: &mut Value, folder_id: &str, name: &Value) -> R<()> {
    let at = find(layout, folder_id)?;
    folder_at(layout, at)["name"] = named(name)?.into();
    Ok(())
}
/// Apagar Pasta: the folder gives way to its workspaces, as plain rows at the place it stood.
pub fn remove(layout: &mut Value, folder_id: &str) -> R<()> {
    let (l, i) = find(layout, folder_id)?;
    let items = lists(layout).into_iter().nth(l).unwrap();
    let rows: Vec<Value> = folder_of(&items[i]).unwrap()["workspaceIds"].as_array().cloned().unwrap_or_default().into_iter().map(|id| json!({ "workspace": { "id": id } })).collect();
    items.splice(i..=i, rows);
    Ok(())
}
/// Mover para: the folder, with what it holds, to the end of a group or of the top of the list.
pub fn move_folder(layout: &mut Value, folder_id: &str, group: Option<&str>) -> R<()> {
    if let Some(gid) = group
        && !layout["groups"].as_array().is_some_and(|gs| gs.iter().any(|g| g["id"] == gid)) {
            return Err(fail("unknown-group", gid));
        }
    let (l, i) = find(layout, folder_id)?;
    let item = lists(layout).into_iter().nth(l).unwrap().remove(i);
    match group {
        None => list(layout, "topLevelItems").push(item),
        Some(gid) => list(layout["groups"].as_array_mut().unwrap().iter_mut().find(|g| g["id"] == gid).unwrap(), "items").push(item),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(id: &str) -> Value {
        json!({ "workspace": { "id": id } })
    }
    fn world() -> (Value, Vec<String>, impl FnMut() -> String) {
        let mut n = 0;
        (json!({ "groups": [{ "id": "G", "name": "Grupo", "isExpanded": true, "items": [ws("C")], "sortOrder": 0 }], "topLevelItems": [ws("B")], "expandedFloorLists": ["A"] }),
            ["A", "B", "C", "D"].map(String::from).to_vec(), move || { n += 1; format!("F{n}") })
    }
    fn row(item: &Value) -> String {
        match folder_of(item) {
            Some(f) => format!("[{}:{}]", st(&f["name"]), f["workspaceIds"].as_array().unwrap().iter().map(|x| st(x).to_string()).collect::<Vec<_>>().join(",")),
            None => st(&item["workspace"]["id"]).to_string(),
        }
    }
    fn shape(l: &Value) -> (Vec<String>, Vec<String>) {
        (l["topLevelItems"].as_array().unwrap().iter().map(row).collect(), l["groups"][0]["items"].as_array().unwrap().iter().map(row).collect())
    }
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn nova_pasta_from_a_workspace_row_stands_right_after_that_row_written_as_the_current_app_writes_it_and_the_workspace_is_not_put_in_it() {
        let (mut l, known, mut id) = world();
        let made = create(&mut l, &known, &json!("  Nova Pasta "), Some("A"), None, id()).unwrap();
        assert_eq!(made, json!({ "id": "F1", "name": "Nova Pasta", "isExpanded": true, "workspaceIds": [], "icon": "folder" }));
        assert_eq!(shape(&l), (s(&["B", "A", "[Nova Pasta:]", "D"]), s(&["C"])));
        assert_eq!(l["topLevelItems"][2], json!({ "folder": { "_0": made } }));
        create(&mut l, &known, &json!("No grupo"), Some("C"), None, id()).unwrap();
        create(&mut l, &known, &json!("Do cabeçalho"), None, Some("G"), id()).unwrap();
        create(&mut l, &known, &json!("Solta"), None, None, id()).unwrap();
        assert_eq!(shape(&l), (s(&["B", "A", "[Nova Pasta:]", "D", "[Solta:]"]), s(&["C", "[No grupo:]", "[Do cabeçalho:]"])));
        assert_eq!(l["expandedFloorLists"], json!(["A"]), "what else the layout holds is untouched");
        assert_eq!(create(&mut l, &known, &json!(" "), None, None, id()).unwrap_err().code, "invalid-name");
        assert_eq!(create(&mut l, &known, &json!("x"), Some("nope"), None, id()).unwrap_err().code, "unknown-workspace");
        assert_eq!(create(&mut l, &known, &json!("x"), None, Some("nope"), id()).unwrap_err().code, "unknown-group");
    }

    #[test]
    fn a_workspace_goes_into_a_folder_and_is_then_in_no_other_place_from_a_row_inside_a_folder_a_new_folder_stands_after_that_folder() {
        let (mut l, known, mut id) = world();
        let f = st(&create(&mut l, &known, &json!("Pasta"), Some("B"), None, id()).unwrap()["id"]).to_string();
        move_workspace_in(&mut l, "C", &f).unwrap();
        move_workspace_in(&mut l, "A", &f).unwrap();
        move_workspace_in(&mut l, "C", &f).unwrap();
        assert_eq!(shape(&l), (s(&["B", "[Pasta:A,C]", "D"]), vec![]));
        create(&mut l, &known, &json!("Outra"), Some("A"), None, id()).unwrap();
        assert_eq!(shape(&l).0, s(&["B", "[Pasta:A,C]", "[Outra:]", "D"]));
        detach(&mut l, "A");
        assert_eq!(shape(&l).0, s(&["B", "[Pasta:C]", "[Outra:]", "D"]));
        assert_eq!(move_workspace_in(&mut l, "B", "nope").unwrap_err().code, "unknown-folder");
    }

    #[test]
    fn a_folder_is_closed_renamed_moved_to_a_group_with_what_it_holds_and_removed_giving_its_workspaces_back_where_it_stood() {
        let (mut l, known, mut id) = world();
        let f = st(&create(&mut l, &known, &json!("Pasta"), Some("B"), None, id()).unwrap()["id"]).to_string();
        move_workspace_in(&mut l, "A", &f).unwrap();
        move_workspace_in(&mut l, "D", &f).unwrap();
        set_expanded(&mut l, &f, false).unwrap();
        rename(&mut l, &f, &json!(" Clientes ")).unwrap();
        assert_eq!(folder_of(&l["topLevelItems"][1]).unwrap(), &json!({ "id": f, "name": "Clientes", "isExpanded": false, "workspaceIds": ["A", "D"], "icon": "folder" }));
        assert_eq!(rename(&mut l, &f, &json!("")).unwrap_err().code, "invalid-name");
        move_folder(&mut l, &f, Some("G")).unwrap();
        assert_eq!(shape(&l), (s(&["B"]), s(&["C", "[Clientes:A,D]"])));
        move_folder(&mut l, &f, None).unwrap();
        assert_eq!(shape(&l), (s(&["B", "[Clientes:A,D]"]), s(&["C"])));
        move_folder(&mut l, &f, Some("G")).unwrap();
        remove(&mut l, &f).unwrap();
        assert_eq!(shape(&l), (s(&["B"]), s(&["C", "A", "D"])));
        assert_eq!(remove(&mut l, &f).unwrap_err().code, "unknown-folder");
    }

    #[test]
    fn a_folder_written_without_the_wrapper_is_read_and_changed_all_the_same() {
        let mut l = json!({ "groups": [], "topLevelItems": [{ "folder": { "id": "F", "name": "Antiga", "isExpanded": true, "workspaceIds": ["A"], "icon": "folder" } }] });
        move_workspace_in(&mut l, "B", "F").unwrap();
        rename(&mut l, "F", &json!("Renomeada")).unwrap();
        assert_eq!(l["topLevelItems"][0]["folder"], json!({ "id": "F", "name": "Renomeada", "isExpanded": true, "workspaceIds": ["A", "B"], "icon": "folder" }));
    }
}
