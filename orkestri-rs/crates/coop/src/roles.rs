//! Own (owner request 2026-12-29, BUGS #673): a responsibility, or one of its panels ("mods"), sent from one computer of
//! the owner's to another, where it is kept and used as one made there.
use serde_json::{Value, json};

/// What `sent` may bring into the preferences of a computer, field by field; None when it is not a responsibility.
fn clean(sent: &Value) -> Option<Value> {
    let short = |v: &Value, most: usize| v.as_str().filter(|s| !s.trim().is_empty() && s.chars().count() <= most).map(str::to_owned);
    // Its id names a folder of a project (`ork_desktop::roles::folder_of`).
    let id = short(&sent["id"], 100).filter(|i| i.as_bytes()[0].is_ascii_alphanumeric() && !i.ends_with('.') && i.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))?;
    let mut role = json!({ "id": id, "name": short(&sent["name"], 200)?, "prompt": sent["prompt"].as_str().filter(|p| p.chars().count() <= 100_000)? });
    for k in ["color", "icon"] { if let Some(v) = short(&sent[k], 100) { role[k] = json!(v); } }
    let mods: Vec<Value> = sent["mods"].as_array().into_iter().flatten()
        .filter_map(|m| Some(json!({ "name": short(&m["name"], 200)?, "panel": Some(&m["panel"]).filter(|p| p.is_object() && !crate::policy::deeper(p, 64))? }))).take(500).collect();
    if let Some(m) = mods.iter().find(|m| m["name"] == sent["mod"]) { role["mod"] = m["name"].clone(); }
    if !mods.is_empty() { role["mods"] = mods.into(); }
    Some(role)
}

fn same_words(a: &Value, b: &Value) -> bool {
    let of = |v: &Value| v.as_str().unwrap_or_default().replace("\r\n", "\n").trim_end().to_owned();
    of(a) == of(b)
}

/// The one of `presets` that `role` is: the same id, else the same name in every workspace.
pub fn position(presets: &[Value], role: &Value) -> Option<usize> {
    let of = |v: &Value| v.as_str().unwrap_or_default().trim().to_lowercase();
    presets.iter().position(|p| of(&p["id"]) == of(&role["id"])).or_else(|| presets.iter().position(|p| p["workspaceId"].is_null() && of(&p["name"]) == of(&role["name"])))
}

/// `sent` (`{ it: the responsibility, mod: only its panels, replace }`) put among `presets`: the new list, when it
/// changed, and the answer, `{ id, state }`: "added", "updated", "same", or "differs", when something here has the same
/// name and other contents and `replace` does not say to write over it (nothing changes then).
pub fn take(presets: &[Value], sent: &Value) -> Result<(Option<Vec<Value>>, Value), String> {
    let role = clean(&sent["it"]).ok_or("not-a-role")?;
    let (only_mod, replace) = (sent["mod"] == true, sent["replace"] == true);
    let mut all = presets.to_vec();
    let Some(at) = position(presets, &role) else {
        let id = role["id"].clone();
        all.push(role);
        return Ok((Some(all), json!({ "id": id, "state": "added" })));
    };
    let mine = &mut all[at];
    let mut mods = mine["mods"].as_array().cloned().unwrap_or_default();
    let new = role["mods"].as_array().cloned().unwrap_or_default();
    let clash = new.iter().any(|n| mods.iter().any(|m| m["name"] == n["name"] && m["panel"] != n["panel"]));
    let words = !only_mod && !same_words(&mine["prompt"], &role["prompt"]);
    let id = mine["id"].clone();
    if (clash || words) && !replace { return Ok((None, json!({ "id": id, "state": "differs" }))); }
    if !only_mod && replace { for k in ["prompt", "color", "icon"] { if role[k].is_string() { mine[k] = role[k].clone(); } } }
    for n in new {
        match mods.iter_mut().find(|m| m["name"] == n["name"]) { Some(m) => m["panel"] = n["panel"].clone(), None => mods.push(n) }
    }
    if !mods.is_empty() { mine["mods"] = mods.into(); }
    if mine["mod"].is_null() && role["mod"].is_string() { mine["mod"] = role["mod"].clone(); }
    let changed = all[at] != presets[at];
    Ok((changed.then_some(all), json!({ "id": id, "state": if changed { "updated" } else { "same" } })))
}

/// The panel `name` (null: none) shown by the terminals of responsibility `id`; None when there is no such thing.
pub fn choose(presets: &[Value], id: &Value, name: &Value) -> Option<Vec<Value>> {
    let mut all = presets.to_vec();
    let role = all.iter_mut().find(|r| r["id"] == *id && id.is_string())?;
    if !name.is_null() && !role["mods"].as_array()?.iter().any(|m| m["name"] == *name) { return None; }
    role["mod"] = name.clone();
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role(prompt: &str, mods: &[(&str, i32)]) -> Value {
        json!({ "id": "R-1", "name": "Review", "prompt": prompt, "color": "#f00", "icon": "x", "workspaceId": "w", "size": { "width": 9 }, "mod": mods.first().map(|m| m.0),
            "mods": mods.iter().map(|m| json!({ "name": m.0, "panel": { "n": m.1 } })).collect::<Vec<_>>() })
    }

    #[test]
    fn one_that_is_not_there_is_kept_for_every_workspace_without_what_is_of_the_other_computer() {
        let (list, answer) = take(&[], &json!({ "it": role("faça", &[("A", 1)]) })).unwrap();
        assert_eq!(answer, json!({ "id": "R-1", "state": "added" }));
        assert_eq!(list.unwrap(), [json!({ "id": "R-1", "name": "Review", "prompt": "faça", "color": "#f00", "icon": "x", "mod": "A", "mods": [{ "name": "A", "panel": { "n": 1 } }] })]);
    }

    #[test]
    fn one_changed_there_is_written_over_only_when_the_person_says_so() {
        let there = [role("de lá", &[("A", 1), ("B", 2)])];
        let sent = role("daqui", &[("A", 7), ("C", 3)]);
        let (list, answer) = take(&there, &json!({ "it": sent })).unwrap();
        assert!(list.is_none() && answer["state"] == "differs");
        let list = take(&there, &json!({ "it": sent, "replace": true })).unwrap().0.unwrap();
        assert_eq!((list.len(), &list[0]["prompt"], &list[0]["workspaceId"], &list[0]["size"]["width"]), (1, &json!("daqui"), &json!("w"), &json!(9)));
        assert_eq!(list[0]["mods"], json!([{ "name": "A", "panel": { "n": 7 } }, { "name": "B", "panel": { "n": 2 } }, { "name": "C", "panel": { "n": 3 } }]), "no panel made there is lost");
        assert!(take(&there, &json!({ "it": role("de lá\r\n", &[("A", 1)]) })).unwrap().1["state"] == "same");
    }

    #[test]
    fn a_panel_alone_leaves_the_instructions_there_as_they_are() {
        let mut there = role("de lá", &[]);
        (there["id"], there["workspaceId"]) = (json!("outra"), Value::Null);
        let (list, answer) = take(&[there], &json!({ "it": role("daqui", &[("A", 1)]), "mod": true })).unwrap();
        assert_eq!(answer, json!({ "id": "outra", "state": "updated" }), "the same name is the same one");
        let list = list.unwrap();
        assert_eq!((&list[0]["prompt"], &list[0]["mod"]), (&json!("de lá"), &json!("A")));
    }

    #[test]
    fn what_is_no_responsibility_is_refused() {
        for (k, v) in [("id", json!("../x")), ("id", json!("a.")), ("id", json!("")), ("name", json!(" ")), ("prompt", json!(3)), ("prompt", json!("x".repeat(100_001)))] {
            let mut r = role("p", &[]);
            r[k] = v;
            assert!(take(&[], &json!({ "it": r })).is_err(), "{k}");
        }
        assert!(take(&[], &Value::Null).is_err());
    }

    #[test]
    fn a_panel_is_chosen_only_among_those_it_has() {
        let there = [role("p", &[("A", 1), ("B", 2)])];
        assert_eq!(choose(&there, &json!("R-1"), &json!("B")).unwrap()[0]["mod"], "B");
        assert!(choose(&there, &json!("R-1"), &Value::Null).unwrap()[0]["mod"].is_null());
        assert!(choose(&there, &json!("R-1"), &json!("Z")).is_none() && choose(&there, &Value::Null, &json!("A")).is_none());
    }
}
