//! What changed in a document between two of its generations, so a moved card does not send every notebook's pictures
//! again. A list of things that each have an `id` (cards, links, groups) goes by id with its order; anything else that
//! changed goes whole.
use serde_json::{Map, Value, json};

fn by_id(v: &Value) -> Option<Vec<(&str, &Value)>> {
    let items = v.as_array()?;
    let ids: Vec<(&str, &Value)> = items.iter().map(|i| Some((i["id"].as_str()?, i))).collect::<Option<_>>()?;
    let distinct: std::collections::HashSet<&str> = ids.iter().map(|i| i.0).collect();
    (distinct.len() == ids.len()).then_some(ids)
}

/// `{ set: { key: value }, gone: [key], lists: { key: { put: [item], order: [id] } } }`, each part only when it has any.
pub fn between(old: &Value, new: &Value) -> Value {
    let empty = Map::new();
    let (old, new) = (old.as_object().unwrap_or(&empty), new.as_object().unwrap_or(&empty));
    let (mut set, mut lists) = (Map::new(), Map::new());
    for (key, now) in new {
        let before = old.get(key);
        if before == Some(now) {
            continue;
        }
        match (before.and_then(by_id), by_id(now)) {
            (Some(was), Some(is)) => {
                let was: std::collections::HashMap<&str, &Value> = was.into_iter().collect();
                let put: Vec<&Value> = is.iter().filter(|(id, v)| was.get(id) != Some(v)).map(|(_, v)| *v).collect();
                lists.insert(key.clone(), json!({ "put": put, "order": is.iter().map(|(id, _)| *id).collect::<Vec<_>>() }));
            }
            _ => drop(set.insert(key.clone(), now.clone())),
        }
    }
    let gone: Vec<&String> = old.keys().filter(|k| !new.contains_key(*k)).collect();
    let mut out = Map::new();
    if !set.is_empty() { out.insert("set".into(), set.into()); }
    if !gone.is_empty() { out.insert("gone".into(), json!(gone)); }
    if !lists.is_empty() { out.insert("lists".into(), lists.into()); }
    out.into()
}

/// `change` (of `between`) made on `document`. False when it does not fit: the document is asked for again.
pub fn apply(document: &mut Value, change: &Value) -> bool {
    let Some(d) = document.as_object_mut() else { return false };
    for key in change["gone"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        d.shift_remove(key);
    }
    for (key, value) in change["set"].as_object().into_iter().flatten() {
        d.insert(key.clone(), value.clone());
    }
    for (key, list) in change["lists"].as_object().into_iter().flatten() {
        let mut items: std::collections::HashMap<String, Value> = match d.get_mut(key).map(Value::take) {
            Some(Value::Array(items)) => items.into_iter().filter_map(|i| Some((i["id"].as_str()?.to_owned(), i))).collect(),
            _ => return false,
        };
        for item in list["put"].as_array().into_iter().flatten() {
            let Some(id) = item["id"].as_str() else { return false };
            items.insert(id.to_owned(), item.clone());
        }
        let ordered: Option<Vec<Value>> = list["order"].as_array().into_iter().flatten().map(|id| items.remove(id.as_str()?)).collect();
        let Some(ordered) = ordered else { return false };
        d.insert(key.clone(), ordered.into());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_card_sends_itself_only() {
        let old = json!({ "name": "w", "nodes": [{ "id": "a", "x": 1 }, { "id": "b", "big": "…" }] });
        let new = json!({ "name": "w", "nodes": [{ "id": "a", "x": 2 }, { "id": "b", "big": "…" }] });
        assert_eq!(between(&old, &new), json!({ "lists": { "nodes": { "put": [{ "id": "a", "x": 2 }], "order": ["a", "b"] } } }));
        assert_eq!(between(&new, &new), json!({}));
    }

    #[test]
    fn a_change_that_does_not_fit_is_refused() {
        assert!(!apply(&mut json!({ "nodes": [{ "id": "a" }] }), &json!({ "lists": { "nodes": { "put": [], "order": ["a", "zz"] } } })));
        assert!(!apply(&mut json!({}), &json!({ "lists": { "nodes": { "put": [], "order": [] } } })));
        assert!(!apply(&mut json!(null), &json!({})));
    }

    /// Random edits (a small generator of its own, the same each run): what was between two documents makes one the other.
    #[test]
    fn what_is_between_two_documents_makes_one_the_other() {
        let mut seed = 7u64;
        let mut roll = |n: u64| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) % n };
        let mut doc = json!({ "name": "w", "nodes": [], "links": [] });
        for step in 0..2000 {
            let old = doc.clone();
            for _ in 0..=roll(3) {
                let key = ["nodes", "links"][roll(2) as usize];
                let list = doc[key].as_array_mut().unwrap();
                let n = list.len() as u64;
                match roll(6) {
                    0 | 1 => list.insert(roll(n + 1) as usize, json!({ "id": format!("{key}-{step}-{n}"), "v": roll(9) })),
                    2 if n > 0 => drop(list.remove(roll(n) as usize)),
                    3 if n > 0 => list[roll(n) as usize]["v"] = json!({ "deep": [roll(99)] }),
                    4 if n > 1 => list.swap(0, roll(n) as usize),
                    _ => match roll(3) { 0 => drop(doc.as_object_mut().unwrap().shift_remove("extra")), 1 => doc["extra"] = json!([1, roll(5)]), _ => doc["name"] = json!(roll(50)) },
                }
            }
            let mut again = old.clone();
            assert!(apply(&mut again, &between(&old, &doc)));
            assert_eq!(again, doc, "step {step}");
        }
    }
}
