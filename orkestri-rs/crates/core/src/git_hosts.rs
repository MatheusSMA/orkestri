//! Git host registry from `<data>/orkestri-git-hosts/<id>.json` (git-hosts.cjs): the definitions and their problems.
//! No provider program runs and no network call is made, so every program-backed capability is false.
use crate::{reply, sha256_hex};
use regex::Regex;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const FOLDER: &str = "orkestri-git-hosts";
const MAX_FILES: usize = 64;
const MAX_BYTES: u64 = 64 * 1024;
const MAX_ITEMS: usize = 64;
static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]{0,39}$").unwrap());
static HOST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)*$").unwrap());
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$").unwrap());

/// TypeError/RangeError messages are passed on; any other failure reads as "could not be read".
enum Fail { Input(String), Io }
fn input<T>(m: impl Into<String>) -> Result<T, Fail> { Err(Fail::Input(m.into())) }

fn directory_of(base: Option<&Value>, owned: Option<&Path>) -> Result<PathBuf, Fail> {
    let Some(base) = base.and_then(Value::as_str).filter(|b| Path::new(b).is_absolute()) else { return input("baseDirectory must be absolute") };
    let base = crate::win_resolve("C:\\", base);
    // Inside a running core the folder can only be the core's own data directory.
    if let Some(owned) = owned && crate::win_resolve("C:\\", &owned.to_string_lossy()).to_lowercase() != base.to_lowercase() { return input("baseDirectory is not this core's data directory"); }
    // The folder older builds and the Electron app made is still read while ours does not exist; ours is made otherwise.
    let (ours, old) = (Path::new(&base).join(FOLDER), Path::new(&base).join(format!("{}p-git-hosts", crate::old_name())));
    Ok(if !ours.exists() && old.is_dir() { old } else { ours })
}
fn list(v: Option<&Value>, pattern: &Regex, lower: bool) -> Option<Vec<String>> {
    let Some(v) = v else { return Some(vec![]) };
    let items = v.as_array().filter(|a| a.len() <= MAX_ITEMS)?;
    let mut out: Vec<String> = vec![];
    for item in items {
        let text = item.as_str()?;
        let text = if lower { text.to_lowercase() } else { text.to_string() };
        if !pattern.is_match(&text) || out.contains(&text) { return None; }
        out.push(text);
    }
    Some(out)
}
/// `Ok(definition)` or `Err((kind, message))` for one parsed file.
pub fn validate(d: &Value, id: &str) -> Result<Value, (&'static str, String)> {
    let invalid = |m: &str| Err(("invalid", m.to_string()));
    let Some(o) = d.as_object() else { return invalid("The file is not a JSON object.") };
    if d["schemaVersion"] != 1 {
        return match crate::safe_int(&d["schemaVersion"]) {
            Some(v) => Err(("unsupportedSchemaVersion", format!("schemaVersion {v} is not supported; this core reads version 1."))),
            None => invalid("schemaVersion must be the number 1."),
        };
    }
    if let Some(k) = o.keys().find(|k| !["schemaVersion", "id", "name", "match"].contains(&k.as_str())) { return invalid(&format!("Unsupported field: {k}. A definition holds schemaVersion, id, name and match only.")); }
    if d["id"] != id { return invalid("id must equal the file name without .json."); }
    if !d["name"].as_str().is_some_and(|n| !crate::jtrim(n).is_empty() && n.chars().count() <= 80 && !n.chars().any(|c| (c as u32) < 0x20 || c == '\x7f')) { return invalid("name must be 1 to 80 printable characters."); }
    let Some(m) = d["match"].as_object() else { return invalid("match must be an object.") };
    if let Some(k) = m.keys().find(|k| !["hosts", "aliases", "owners"].contains(&k.as_str())) { return invalid(&format!("Unsupported match field: {k}.")); }
    let Some(hosts) = list(m.get("hosts"), &HOST, true) else { return invalid("match.hosts must be a list of distinct host names.") };
    let Some(aliases) = list(m.get("aliases"), &WORD, false) else { return invalid("match.aliases must be a list of distinct SSH host aliases.") };
    let Some(owners) = list(m.get("owners"), &WORD, false) else { return invalid("match.owners must be a list of distinct owner names.") };
    if hosts.is_empty() && aliases.is_empty() { return invalid("match needs at least one host or alias."); }
    Ok(json!({ "id": id, "name": crate::jtrim(d["name"].as_str().unwrap()), "match": { "hosts": hosts, "aliases": aliases, "owners": owners } }))
}
fn provider(id: &str, fields: Value) -> Value {
    let mut p = json!({ "id": id, "name": null, "provenance": "custom", "digest": null, "issue": null, "hasWhoami": false, "hasStatus": false, "hasList": false, "hasSearch": false,
        "hasFetchRef": false, "mergeMethods": [], "supportsDraft": false, "supportsAttachments": false, "program": null, "hasBrowserPage": false, "match": null });
    for (k, v) in fields.as_object().unwrap() { p[k] = v.clone(); }
    p
}

fn load(base: Option<&Value>, owned: Option<&Path>) -> Result<Value, Fail> {
    let directory = directory_of(base, owned)?;
    fs::create_dir_all(&directory).map_err(|_| Fail::Io)?;
    let st = fs::symlink_metadata(&directory).map_err(|_| Fail::Io)?;
    if !st.is_dir() || st.file_type().is_symlink() { return input("Git hosts folder is not a plain directory"); }
    let mut names: Vec<String> = fs::read_dir(&directory).map_err(|_| Fail::Io)?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.to_lowercase().ends_with(".json")).collect();
    names.sort();
    if names.len() > MAX_FILES { return input(format!("More than {MAX_FILES} Git host definitions")); }
    let mut providers = vec![];
    for name in names {
        let (file, id) = (directory.join(&name), &name[..name.len() - 5]);
        let issue = |digest: Value, kind: &str, message: &str| provider(id, json!({ "digest": digest, "issue": { "kind": kind, "path": file, "message": message, "description": format!("{name}: {message}") } }));
        if !ID.is_match(id) { providers.push(issue(Value::Null, "invalid", "The file name must be a lowercase id (letters, digits, hyphen; 40 at most) followed by .json.")); continue; }
        let entry = fs::symlink_metadata(&file).map_err(|_| Fail::Io)?;
        if !entry.is_file() || entry.file_type().is_symlink() { providers.push(issue(Value::Null, "invalid", "Not a regular file.")); continue; }
        if entry.len() > MAX_BYTES { providers.push(issue(Value::Null, "invalid", &format!("Larger than {MAX_BYTES} bytes."))); continue; }
        let bytes = fs::read(&file).map_err(|_| Fail::Io)?;
        let digest = json!(sha256_hex(&bytes));
        let Ok(document) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)) else { providers.push(issue(digest, "invalid", "Not valid JSON.")); continue };
        match validate(&document, id) {
            Ok(d) => providers.push(provider(id, json!({ "name": d["name"], "digest": digest, "match": d["match"] }))),
            Err((kind, message)) => providers.push(issue(digest, kind, &message)),
        }
    }
    // No built-in definitions exist in this core, so none can be missing.
    Ok(json!({ "directory": directory, "providers": providers, "missingDefaultIds": [] }))
}



/// `owned` is the data directory of the running core (`ORKESTRI_DATA_DIR`), when there is one.
pub fn handle(ty: &str, p: &Value, owned: Option<&Path>) -> Option<Value> {
    Some(match ty {
        "gitHostsConfigure" => match load(p.get("baseDirectory"), owned) {
            Ok(v) => reply(true, v),
            Err(Fail::Input(m)) => reply(false, json!({ "error": m })),
            Err(Fail::Io) => reply(false, json!({ "error": "Git hosts folder could not be read" })),
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write(dir: &Path, name: &str, value: Value) -> String {
        fs::create_dir_all(dir.join(FOLDER)).unwrap();
        let text = value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string());
        fs::write(dir.join(FOLDER).join(name), &text).unwrap();
        sha256_hex(text.as_bytes())
    }
    fn forge() -> Value { json!({ "schemaVersion": 1, "id": "forge", "name": "Forge", "match": { "hosts": ["Git.Example.com"], "aliases": ["work"], "owners": [] } }) }
    fn h(ty: &str, p: Value) -> Value { handle(ty, &p, None).unwrap() }

    #[test]
    fn configure_creates_folder_and_reports_empty() {
        let dir = crate::temp_dir("orkestri-git-hosts-");
        assert_eq!(h("gitHostsConfigure", json!({ "baseDirectory": dir })), json!({ "ok": true, "result": { "directory": dir.join(FOLDER), "providers": [], "missingDefaultIds": [] } }));
        assert!(dir.join(FOLDER).is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_folder_of_older_builds_is_read_while_ours_is_absent() {
        let dir = crate::temp_dir("orkestri-git-hosts-");
        let old = dir.join(format!("{}p-git-hosts", crate::old_name()));
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("forge.json"), forge().to_string()).unwrap();
        let r = h("gitHostsConfigure", json!({ "baseDirectory": dir }))["result"].clone();
        assert_eq!([r["directory"].clone(), r["providers"][0]["id"].clone()], [json!(old), json!("forge")]);
        assert!(!dir.join(FOLDER).exists(), "nothing written under the new name while the old folder serves");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn valid_definition_has_exact_reply_fields() {
        let dir = crate::temp_dir("orkestri-git-hosts-");
        let digest = write(&dir, "forge.json", forge());
        let p = h("gitHostsConfigure", json!({ "baseDirectory": dir }))["result"]["providers"][0].clone();
        let mut keys: Vec<&String> = p.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["digest", "hasBrowserPage", "hasFetchRef", "hasList", "hasSearch", "hasStatus", "hasWhoami", "id", "issue", "match", "mergeMethods", "name", "program", "provenance", "supportsAttachments", "supportsDraft"]);
        assert_eq!(p, json!({ "id": "forge", "name": "Forge", "provenance": "custom", "digest": digest, "issue": null, "hasWhoami": false, "hasStatus": false, "hasList": false, "hasSearch": false,
            "hasFetchRef": false, "mergeMethods": [], "supportsDraft": false, "supportsAttachments": false, "program": null, "hasBrowserPage": false, "match": { "hosts": ["git.example.com"], "aliases": ["work"], "owners": [] } }));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn each_broken_file_reported_never_loaded() {
        let dir = crate::temp_dir("orkestri-git-hosts-");
        let with = |k: &str, v: Value, id: &str| { let mut f = forge(); f[k] = v; f["id"] = json!(id); f };
        write(&dir, "forge.json", forge());
        write(&dir, "broken.json", json!("{not json"));
        write(&dir, "future.json", with("schemaVersion", json!(2), "future"));
        write(&dir, "renamed.json", forge());
        write(&dir, "program.json", with("program", json!("gh"), "program"));
        write(&dir, "nomatch.json", with("match", json!({ "hosts": [] }), "nomatch"));
        write(&dir, "Bad Name.json", forge());
        write(&dir, "notes.txt", json!("ignored"));
        let providers = h("gitHostsConfigure", json!({ "baseDirectory": dir }))["result"]["providers"].clone();
        let by = |id: &str| providers.as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone();
        let mut ids: Vec<&str> = providers.as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
        ids.sort();
        assert_eq!(ids, ["Bad Name", "broken", "forge", "future", "nomatch", "program", "renamed"]);
        assert_eq!(by("forge")["issue"], Value::Null);
        assert_eq!(by("future")["issue"]["kind"], "unsupportedSchemaVersion");
        for id in ["Bad Name", "broken", "renamed", "program", "nomatch"] {
            let p = by(id);
            assert_eq!(p["issue"]["kind"], "invalid", "{id}");
            assert_eq!(p["match"], Value::Null);
            assert_eq!(p["name"], Value::Null);
            assert!(p["issue"]["path"].is_string());
            assert!(p["issue"]["description"].as_str().unwrap().contains(p["issue"]["message"].as_str().unwrap()));
        }
        assert!(by("program")["issue"]["message"].as_str().unwrap().contains("Unsupported field: program"));
        fs::remove_dir_all(dir).unwrap();
    }




    #[test]
    fn bad_input_and_confinement_refused() {
        let (dir, other) = (crate::temp_dir("orkestri-git-hosts-"), crate::temp_dir("orkestri-git-hosts-"));
        assert!(handle("gitHostRead", &json!({}), None).is_none());
        assert!(handle("teamReach", &json!({}), None).is_none());
        assert_eq!(h("gitHostsConfigure", json!({ "baseDirectory": "relative" }))["ok"], false);
        assert_eq!(h("gitHostsConfigure", json!({}))["ok"], false);
        assert_eq!(handle("gitHostsConfigure", &json!({ "baseDirectory": dir }), Some(&dir)).unwrap()["ok"], true);
        assert_eq!(handle("gitHostsConfigure", &json!({ "baseDirectory": other }), Some(&dir)).unwrap()["ok"], false);
        assert!(!other.join(FOLDER).exists());
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(other).unwrap();
    }
}
