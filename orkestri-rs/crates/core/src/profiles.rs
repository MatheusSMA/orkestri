//! Local identity labels in `local-profiles.json` (profiles.cjs): id, name and the selected id only.
//! No credentials, sign-in state, preferences or workspace data.
use crate::{is_uuid, reply};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

const MAX_BYTES: u64 = 1024 * 1024;
type R<T> = Result<T, &'static str>;
fn key(name: &str) -> String { name.nfc().collect::<String>().to_lowercase() }
fn name_of(v: Option<&Value>) -> R<String> {
    let s = v.and_then(Value::as_str).filter(|s| !s.chars().any(|c| (c as u32) < 0x20 || c == '\x7f')).ok_or("invalid-name")?;
    let name: String = crate::jtrim(s).nfc().collect();
    if name.is_empty() || name.chars().count() > 80 { return Err("invalid-name"); }
    Ok(name)
}
fn exact_keys(v: &Value, keys: &[&str]) -> bool {
    v.as_object().is_some_and(|o| { let mut a: Vec<&str> = o.keys().map(String::as_str).collect(); let mut b = keys.to_vec(); a.sort(); b.sort(); a == b })
}
fn validate(d: &Value) -> R<()> {
    let profiles = d["profiles"].as_array().filter(|p| !p.is_empty());
    if !exact_keys(d, &["version", "activeProfileId", "profiles"]) || d["version"] != 1 || profiles.is_none() { return Err("corrupt-store"); }
    let (mut ids, mut names) = (vec![], vec![]);
    for p in profiles.unwrap() {
        let id = p["id"].as_str().filter(|id| exact_keys(p, &["id", "name"]) && is_uuid(id) && !ids.contains(id)).ok_or("corrupt-store")?;
        let name = name_of(p.get("name")).map_err(|_| "corrupt-store")?;
        if p["name"] != name.as_str() || names.contains(&key(&name)) { return Err("corrupt-store"); }
        ids.push(id);
        names.push(key(&name));
    }
    if !d["activeProfileId"].as_str().is_some_and(|a| ids.contains(&a)) { return Err("corrupt-store"); }
    Ok(())
}

pub struct ProfileStore { directory: PathBuf, file: PathBuf }
impl ProfileStore {
    pub fn new(data_dir: &Path) -> Result<ProfileStore, String> {
        if !data_dir.is_absolute() { return Err("absolute dataDirectory required".into()); }
        let directory = PathBuf::from(crate::win_resolve("C:\\", &data_dir.to_string_lossy()));
        Ok(ProfileStore { file: directory.join("local-profiles.json"), directory })
    }
    fn directory_ready(&self) -> R<()> {
        fs::create_dir_all(&self.directory).map_err(|_| "store-unavailable")?;
        let st = fs::symlink_metadata(&self.directory).map_err(|_| "store-unavailable")?;
        if !st.is_dir() || st.file_type().is_symlink() { return Err("store-unavailable"); }
        let canonical = fs::canonicalize(&self.directory).map_err(|_| "store-unavailable")?;
        let canonical = canonical.to_string_lossy();
        let canonical = canonical.strip_prefix("\\\\?\\").unwrap_or(&canonical);
        if canonical.to_lowercase() != self.directory.to_string_lossy().to_lowercase() { return Err("store-unavailable"); }
        Ok(())
    }
    fn read(&self) -> R<(Value, String)> {
        self.directory_ready()?;
        let Ok(st) = fs::symlink_metadata(&self.file) else {
            let id = crate::random_uuid();
            let d = json!({ "version": 1, "activeProfileId": id, "profiles": [{ "id": id, "name": "Matheus" }] });
            self.write(&d, None)?;
            return Ok((d.clone(), pretty(&d)));
        };
        if !st.is_file() || st.file_type().is_symlink() || crate::nlink(&self.file).map_err(|_| "store-unavailable")? != 1 { return Err("store-unavailable"); }
        if st.len() > MAX_BYTES { return Err("store-too-large"); }
        let bytes = fs::read_to_string(&self.file).map_err(|_| "corrupt-store")?;
        let d: Value = serde_json::from_str(&bytes).map_err(|_| "corrupt-store")?;
        validate(&d)?;
        Ok((d, bytes))
    }
    fn write(&self, d: &Value, previous: Option<&str>) -> R<()> {
        validate(d)?;
        let bytes = pretty(d);
        if bytes.len() as u64 > MAX_BYTES { return Err("store-too-large"); }
        let temporary = self.directory.join(format!(".local-profiles-{}.tmp", crate::random_uuid()));
        let r = (|| {
            let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&temporary).map_err(|_| "store-unavailable")?;
            f.write_all(bytes.as_bytes()).and_then(|_| f.sync_all()).map_err(|_| "store-unavailable")?;
            drop(f);
            let st = fs::symlink_metadata(&self.file).ok();
            match previous {
                None => {
                    if st.is_some() { return Err("changed-on-disk"); }
                    // Exclusive creation: never replace a file another process just created.
                    fs::hard_link(&temporary, &self.file).map_err(|_| "changed-on-disk")
                }
                Some(previous) => {
                    let same = st.is_some_and(|st| st.is_file() && !st.file_type().is_symlink()) && crate::nlink(&self.file).ok() == Some(1) && fs::read_to_string(&self.file).ok().as_deref() == Some(previous);
                    if !same { return Err("changed-on-disk"); }
                    fs::rename(&temporary, &self.file).map_err(|_| "store-unavailable")
                }
            }
        })();
        // Only this invocation's exclusive temporary file can be removed.
        let _ = fs::remove_file(&temporary);
        r
    }
    pub fn handle(&self, request: &Value) -> Value {
        let r = (|| -> R<Value> {
            if !request.is_object() { return Err("invalid-request"); }
            let op = request["operation"].as_str().filter(|o| ["list", "create", "rename", "select", "delete"].contains(o)).ok_or("unsupported-operation")?;
            // Refuse malformed names/ids before touching the data directory.
            let name = if op == "create" || op == "rename" { Some(name_of(request.get("name"))?) } else { None };
            let id = request["id"].as_str();
            if ["rename", "select", "delete"].contains(&op) && !id.is_some_and(is_uuid) { return Err("unknown-profile"); }
            let (mut d, before) = self.read()?;
            if op != "list" {
                let profiles = d["profiles"].as_array().unwrap();
                let index = profiles.iter().position(|p| Some(p["id"].as_str().unwrap()) == id);
                if op != "create" && index.is_none() { return Err("unknown-profile"); }
                if let Some(name) = &name && profiles.iter().any(|p| p["id"].as_str() != id && key(p["name"].as_str().unwrap()) == key(name)) { return Err("duplicate-name"); }
                match op {
                    "create" => { let id = crate::random_uuid(); d["profiles"].as_array_mut().unwrap().push(json!({ "id": id, "name": name })); d["activeProfileId"] = json!(id); }
                    "rename" => d["profiles"][index.unwrap()]["name"] = json!(name),
                    "select" => d["activeProfileId"] = json!(id),
                    _ => {
                        if profiles.len() == 1 { return Err("last-profile"); }
                        d["profiles"].as_array_mut().unwrap().remove(index.unwrap());
                        if d["activeProfileId"].as_str() == id { d["activeProfileId"] = d["profiles"][0]["id"].clone(); }
                    }
                }
                self.write(&d, Some(&before))?;
            }
            Ok(json!({ "activeProfileId": d["activeProfileId"], "profiles": d["profiles"] }))
        })();
        r.map_or_else(|e| reply(false, json!({ "error": e })), |v| reply(true, v))
    }
}
fn pretty(d: &Value) -> String { serde_json::to_string_pretty(d).unwrap() + "\n" }

#[cfg(test)]
mod tests {
    use super::*;
    struct Fx { dir: PathBuf, store: ProfileStore, file: PathBuf }
    impl Drop for Fx { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.dir); } }
    fn fixture() -> Fx { let dir = crate::temp_dir("orkestri-profiles-"); Fx { store: ProfileStore::new(&dir).unwrap(), file: dir.join("local-profiles.json"), dir } }
    fn listing(dir: &Path) -> Vec<String> { fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect() }

    #[test]
    fn default_create_rename_select_survive_new_instance() {
        let fx = fixture();
        let initial = fx.store.handle(&json!({ "operation": "list" }));
        assert_eq!(initial["ok"], true);
        assert_eq!(initial["result"]["profiles"][0]["name"], "Matheus");
        assert_eq!(initial["result"]["activeProfileId"], initial["result"]["profiles"][0]["id"]);
        let created = fx.store.handle(&json!({ "operation": "create", "name": "  Trabalho  ", "password": "not-saved" }));
        assert_eq!(created["result"]["profiles"].as_array().unwrap().len(), 2);
        let work = created["result"]["activeProfileId"].clone();
        assert_eq!(created["result"]["profiles"][1]["name"], "Trabalho");
        assert_eq!(fx.store.handle(&json!({ "operation": "rename", "id": work, "name": "Projeto" }))["result"]["profiles"][1]["name"], "Projeto");
        let selected = fx.store.handle(&json!({ "operation": "select", "id": initial["result"]["activeProfileId"] }));
        assert_eq!(selected["result"]["activeProfileId"], initial["result"]["activeProfileId"]);
        assert_eq!(ProfileStore::new(&fx.dir).unwrap().handle(&json!({ "operation": "list" })), selected);
        assert!(!fs::read_to_string(&fx.file).unwrap().contains("not-saved"));
        assert_eq!(listing(&fx.dir), ["local-profiles.json"]);
    }

    #[test]
    fn delete_active_selects_oldest_and_last_refuses() {
        let fx = fixture();
        let a = fx.store.handle(&json!({ "operation": "list" }))["result"]["activeProfileId"].clone();
        let b = fx.store.handle(&json!({ "operation": "create", "name": "B" }))["result"]["activeProfileId"].clone();
        let c = fx.store.handle(&json!({ "operation": "create", "name": "C" }))["result"]["activeProfileId"].clone();
        assert_eq!(fx.store.handle(&json!({ "operation": "delete", "id": b }))["result"]["activeProfileId"], c);
        assert_eq!(fx.store.handle(&json!({ "operation": "delete", "id": c }))["result"]["activeProfileId"], a);
        let before = fs::read(&fx.file).unwrap();
        assert_eq!(fx.store.handle(&json!({ "operation": "delete", "id": a })), json!({ "ok": false, "result": { "error": "last-profile" } }));
        assert_eq!(fs::read(&fx.file).unwrap(), before);
    }

    #[test]
    fn validation_refuses_without_mutation() {
        let fx = fixture();
        fx.store.handle(&json!({ "operation": "list" }));
        let before = fs::read(&fx.file).unwrap();
        for name in [json!(""), json!("  "), json!("x\ny"), json!("a".repeat(81)), json!(9)] { assert_eq!(fx.store.handle(&json!({ "operation": "create", "name": name }))["result"]["error"], "invalid-name"); }
        assert_eq!(fx.store.handle(&json!({ "operation": "create", "name": "MATHEUS" }))["result"]["error"], "duplicate-name");
        for op in ["rename", "select", "delete"] { assert_eq!(fx.store.handle(&json!({ "operation": op, "id": crate::random_uuid(), "name": "x" }))["result"]["error"], "unknown-profile"); }
        assert_eq!(fx.store.handle(&json!({ "operation": "signIn", "password": "never-stored" }))["result"]["error"], "unsupported-operation");
        assert_eq!(fs::read(&fx.file).unwrap(), before);
    }

    #[test]
    fn corrupt_file_stays_byte_for_byte() {
        let fx = fixture();
        fs::write(&fx.file, "{broken\n").unwrap();
        for op in ["list", "create", "rename", "select", "delete"] {
            let r = fx.store.handle(&json!({ "operation": op, "name": "New", "id": crate::random_uuid() }));
            assert_eq!(r["ok"], false);
            assert_eq!(r["result"]["error"], "corrupt-store");
            assert_eq!(fs::read(&fx.file).unwrap(), b"{broken\n");
        }
        assert_eq!(listing(&fx.dir), ["local-profiles.json"]);
    }

    #[test]
    fn schema_corruption_and_hardlinks_refused() {
        let fx = fixture();
        let id = crate::random_uuid();
        let docs = [json!({ "version": 1, "activeProfileId": id, "profiles": [] }), json!({ "version": 1, "activeProfileId": crate::random_uuid(), "profiles": [{ "id": id, "name": "A" }] }),
            json!({ "version": 1, "activeProfileId": id, "profiles": [{ "id": id, "name": "A", "token": "secret" }] }), json!({ "version": 1, "activeProfileId": id, "profiles": [{ "id": id, "name": "A" }, { "id": id, "name": "B" }] })];
        fs::write(fx.dir.join("preferences.json"), "unchanged").unwrap();
        for d in docs {
            let bytes = d.to_string();
            fs::write(&fx.file, &bytes).unwrap();
            assert_eq!(fx.store.handle(&json!({ "operation": "list" }))["result"]["error"], "corrupt-store");
            assert_eq!(fs::read_to_string(&fx.file).unwrap(), bytes);
        }
        fs::write(&fx.file, json!({ "version": 1, "activeProfileId": id, "profiles": [{ "id": id, "name": "A" }] }).to_string()).unwrap();
        fs::hard_link(&fx.file, fx.dir.join("linked.json")).unwrap();
        assert_eq!(fx.store.handle(&json!({ "operation": "create", "name": "B" }))["result"]["error"], "store-unavailable");
        assert_eq!(fs::read_to_string(fx.dir.join("preferences.json")).unwrap(), "unchanged");
    }
}
