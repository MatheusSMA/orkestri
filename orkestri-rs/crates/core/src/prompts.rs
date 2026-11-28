//! Saved prompts in Markdown under `<data>/prompts`, and palette ranking (prompts.cjs).
//! Only paths below the data root are touched; no owner home or native prompt folder.
use crate::{is_uuid, reply, sha256_hex};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_BYTES: usize = 1024 * 1024;
/// A failed operation: `code` is the wire code; `unsupported` marks an unknown operation.
#[derive(Debug)]
struct Fail { code: String, unsupported: bool }
type R<T> = Result<T, Fail>;
fn fail<T>(code: &str) -> R<T> { Err(Fail { code: code.into(), unsupported: false }) }
fn io<T>(r: std::io::Result<T>) -> R<T> { r.map_err(|_| Fail { code: "ioError".into(), unsupported: false }) }

fn text(v: Option<&Value>, max: usize) -> R<String> {
    match v.and_then(Value::as_str) { Some(s) if s.len() <= max && !s.contains('\0') => Ok(s.into()), _ => fail("notText") }
}
fn scope(v: Option<&Value>) -> R<Option<String>> {
    match v {
        Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if is_uuid(s) => Ok(Some(s.to_lowercase())),
        _ => fail("unrecognizedFolder"),
    }
}
/// JS `localeCompare` approximated: case-insensitive first, then exact. ponytail: no ICU collation.
fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering { a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)) }

fn draft(v: &Value) -> R<Value> {
    if !v.is_object() { return fail("notText"); }
    let name = crate::jtrim(&text(v.get("name"), 512)?).to_string();
    let description = text(v.get("description"), 4096)?;
    let body = text(v.get("text"), MAX_BYTES)?;
    if name.is_empty() || crate::jtrim(&body).is_empty() { return fail("emptyText"); }
    let workspace_id = scope(v.get("workspaceId"))?;
    let extra = v.get("extraFrontmatter").and_then(Value::as_array).filter(|a| a.len() <= 128).map_or_else(|| fail("notText"), Ok)?;
    let mut lines = vec![];
    for line in extra {
        let line = text(Some(line), 4096)?;
        let field = regex_field(&line);
        if line.contains(['\r', '\n']) || crate::jtrim(&line) == "---" || field { return fail("notText"); }
        lines.push(json!(line));
    }
    Ok(json!({ "name": name, "description": description, "text": body, "workspaceId": workspace_id, "extraFrontmatter": lines }))
}
/// `/^\s*(name|description)\s*:/`
fn regex_field(line: &str) -> bool {
    let t = line.trim_start_matches(crate::js_ws);
    ["name", "description"].iter().any(|f| t.strip_prefix(f).is_some_and(|r| r.trim_start_matches(crate::js_ws).starts_with(':')))
}
fn serialize(v: &Value) -> R<String> {
    let d = draft(v)?;
    let extra: Vec<&str> = d["extraFrontmatter"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    let bytes = format!("---\nname: {}\ndescription: {}\n{}---\n{}", d["name"], d["description"], if extra.is_empty() { String::new() } else { extra.join("\n") + "\n" }, d["text"].as_str().unwrap());
    if bytes.len() > MAX_BYTES { return fail("tooLarge"); }
    Ok(bytes)
}
fn parse(bytes: &str, workspace_id: Option<&str>, id: &str) -> R<Value> {
    text(Some(&json!(bytes)), MAX_BYTES)?;
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)\A---\r?\n(.*?)\r?\n---\r?\n(.*)\z").unwrap());
    let Some(m) = RE.captures(bytes) else { return fail(if bytes.starts_with("---") { "unclosedFrontmatter" } else { "notText" }) };
    let (mut fields, mut extra) = (Map::new(), vec![]);
    for line in m[1].split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        let field = ["name", "description"].iter().find(|f| line.strip_prefix(**f).is_some_and(|r| r.starts_with(':')));
        let Some(f) = field else { extra.push(json!(line)); continue };
        if fields.contains_key(*f) { return fail("notText"); }
        let raw = line[f.len() + 1..].trim_start_matches(crate::js_ws);
        let value = if raw.starts_with('"') { serde_json::from_str::<Value>(raw).map_err(|_| Fail { code: "notText".into(), unsupported: false })? } else { json!(raw) };
        fields.insert(f.to_string(), value);
    }
    let mut d = draft(&json!({ "name": fields.get("name"), "description": fields.get("description").cloned().unwrap_or(json!("")), "text": &m[2], "workspaceId": workspace_id, "extraFrontmatter": extra }))?;
    let mut out = Map::new();
    out.insert("id".into(), json!(id));
    out.extend(std::mem::take(d.as_object_mut().unwrap()));
    out.insert("revision".into(), json!(sha256_hex(bytes.as_bytes())));
    Ok(Value::Object(out))
}

pub struct Prompts { base: PathBuf, folder: PathBuf }
impl Prompts {
    pub fn new(data_dir: &Path) -> Result<Prompts, String> {
        if !data_dir.is_absolute() { return Err("absolute dataDirectory required".into()); }
        let base = PathBuf::from(crate::win_resolve("C:\\", &data_dir.to_string_lossy()));
        Ok(Prompts { folder: base.join("prompts"), base })
    }
    fn safe(&self, relative: &str, create: bool) -> R<PathBuf> {
        let target = PathBuf::from(crate::win_resolve(&self.folder.to_string_lossy(), relative));
        let Ok(rel) = target.strip_prefix(&self.folder) else { return fail("unrecognizedFolder") };
        let parts: Vec<_> = rel.components().collect();
        let mut chain = vec![self.base.clone(), self.folder.clone()];
        let mut acc = self.folder.clone();
        for part in parts.iter().take(parts.len().saturating_sub(1)) { acc = acc.join(part); chain.push(acc.clone()); }
        for part in chain {
            let st = match fs::symlink_metadata(&part) {
                Ok(st) => Some(st),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => if create { io(fs::create_dir(&part))?; Some(io(fs::symlink_metadata(&part))?) } else { None },
                Err(_) => return fail("ioError"),
            };
            if st.is_some_and(|st| !st.is_dir() || st.file_type().is_symlink()) { return fail("unrecognizedFolder"); }
        }
        Ok(target)
    }
    fn scope_path(w: Option<&str>) -> String { w.map_or("global".into(), |w| format!("workspaces/{}", w.to_lowercase())) }
    fn prompt_id(v: Option<&Value>) -> R<String> {
        let value = text(v, 200)?;
        let parts: Vec<&str> = value.split('/').collect();
        let file_ok = |f: &str| f.len() == 39 && f.to_lowercase().ends_with(".md") && is_uuid(&f[..36]);
        let ok = match parts.as_slice() {
            [g, f] => g.eq_ignore_ascii_case("global") && file_ok(f),
            [w, id, f] => w.eq_ignore_ascii_case("workspaces") && is_uuid(id) && file_ok(f),
            _ => false,
        };
        if !ok { return fail("unrecognizedFolder"); }
        Ok(value)
    }
    fn regular(path: &Path) -> R<fs::Metadata> {
        let st = io(fs::symlink_metadata(path))?;
        if !st.is_file() || st.file_type().is_symlink() || io(crate::nlink(path))? != 1 { return fail("notARegularFile"); }
        Ok(st)
    }
    fn read(&self, relative: &str) -> R<String> {
        let target = self.safe(relative, false)?;
        let st = Self::regular(&target)?;
        if st.len() as usize > MAX_BYTES { return fail("tooLarge"); }
        String::from_utf8(io(fs::read(&target))?).or_else(|_| fail("notText"))
    }
    fn atomic(&self, relative: &str, bytes: &str) -> R<()> {
        let target = self.safe(relative, true)?;
        let temporary = PathBuf::from(format!("{}.{}.tmp", target.display(), crate::random_uuid()));
        let r = (|| {
            if fs::symlink_metadata(&target).is_ok() { Self::regular(&target)?; }
            io(fs::OpenOptions::new().write(true).create_new(true).open(&temporary).and_then(|mut f| std::io::Write::write_all(&mut f, bytes.as_bytes())))?;
            io(fs::rename(&temporary, &target))
        })();
        let _ = fs::remove_file(&temporary);
        r
    }
    fn record(&self, relative: &str) -> R<Value> {
        Self::prompt_id(Some(&json!(relative)))?;
        let parts: Vec<&str> = relative.split('/').collect();
        parse(&self.read(relative)?, if parts.len() == 2 { None } else { Some(parts[1]) }, relative)
    }
    fn entries(&self) -> R<Value> {
        self.safe("global/placeholder", true)?;
        let (mut scopes, mut watched) = (vec!["global".to_string()], vec![json!(self.folder)]);
        let ws_dir = self.safe("workspaces/placeholder", false)?.parent().unwrap().to_path_buf();
        if ws_dir.exists() {
            let st = io(fs::symlink_metadata(&ws_dir))?;
            if !st.is_dir() || st.file_type().is_symlink() { return fail("unrecognizedFolder"); }
            watched.push(json!(ws_dir));
            for e in io(fs::read_dir(&ws_dir))? { let name = io(e)?.file_name().to_string_lossy().into_owned(); if is_uuid(&name) { scopes.push(format!("workspaces/{name}")); } }
        }
        let (mut prompts, mut issues) = (vec![], vec![]);
        for dir in scopes {
            let resolved = self.safe(&format!("{dir}/placeholder"), false)?.parent().unwrap().to_path_buf();
            let Ok(st) = fs::symlink_metadata(&resolved) else { continue };
            if !st.is_dir() || st.file_type().is_symlink() { issues.push(json!({ "id": dir, "code": "unrecognizedFolder" })); continue; }
            watched.push(json!(resolved));
            for e in io(fs::read_dir(&resolved))? {
                let name = io(e)?.file_name().to_string_lossy().into_owned();
                if !name.ends_with(".md") { continue; }
                if prompts.len() + issues.len() >= 10000 { return fail("tooLarge"); }
                let relative = format!("{dir}/{name}");
                match self.record(&relative) { Ok(p) => prompts.push(p), Err(e) => issues.push(json!({ "id": relative, "code": e.code })) }
            }
        }
        prompts.sort_by(|a: &Value, b: &Value| locale_cmp(a["name"].as_str().unwrap(), b["name"].as_str().unwrap()).then_with(|| locale_cmp(a["id"].as_str().unwrap(), b["id"].as_str().unwrap())));
        Ok(json!({ "folder": self.folder, "prompts": prompts, "issues": issues, "watched": watched }))
    }
    fn available(&self, name: Option<&Value>, workspace_id: Option<&Value>, excluding: Option<&str>) -> R<String> {
        let name = crate::jtrim(&text(name, 512)?).to_string();
        if name.is_empty() { return fail("emptyText"); }
        let w = scope(workspace_id)?;
        let entries = self.entries()?;
        let used: Vec<String> = entries["prompts"].as_array().unwrap().iter()
            .filter(|p| p["workspaceId"].as_str().map(str::to_string) == w && Some(p["id"].as_str().unwrap()) != excluding).map(|p| p["name"].as_str().unwrap().to_lowercase()).collect();
        if !used.contains(&name.to_lowercase()) { return Ok(name); }
        (2..=10002).map(|i| format!("{name} ({i})")).find(|n| !used.contains(&n.to_lowercase())).map_or_else(|| fail("tooLarge"), Ok)
    }
    fn require_current(&self, original: Option<&Value>) -> R<Value> {
        let Some(original) = original.filter(|o| o.is_object() || o.is_array()) else { return fail("changedOnDisk") };
        let current = self.record(&Self::prompt_id(original.get("id"))?)?;
        if current["revision"] != original["revision"] { return fail("changedOnDisk"); }
        Ok(current)
    }

    fn dispatch(&self, p: &Value) -> R<Value> {
        if !p.is_object() { return fail("notText"); }
        let op = p["operation"].as_str().unwrap_or("");
        if op != "visible" && crate::win_resolve("C:\\", &text(p.get("baseDirectory"), MAX_BYTES)?).to_lowercase() != self.base.to_string_lossy().to_lowercase() { return fail("unrecognizedFolder"); }
        match op {
            "scan" => self.entries(),
            "save" => {
                let d = draft(&p["draft"])?;
                let old = if p.get("original") == Some(&Value::Null) { None } else { Some(self.require_current(p.get("original"))?) };
                if self.available(d.get("name"), d.get("workspaceId"), old.as_ref().and_then(|o| o["id"].as_str()))? != d["name"] { return fail("changedOnDisk"); }
                let relative = match &old { Some(o) if o["workspaceId"] == d["workspaceId"] => o["id"].as_str().unwrap().to_string(), _ => format!("{}/{}.md", Self::scope_path(d["workspaceId"].as_str()), crate::random_uuid()) };
                self.atomic(&relative, &serialize(&d)?)?;
                if let Some(o) = old.as_ref().filter(|o| o["id"] != relative.as_str())
                    && let Err(e) = io(fs::remove_file(self.safe(o["id"].as_str().unwrap(), false)?)) { let _ = fs::remove_file(self.safe(&relative, false)?); return Err(e); }
                Ok(json!({ "outcome": "saved", "prompt": self.record(&relative)? }))
            }
            "delete" => {
                let current = self.require_current(p.get("prompt"))?;
                let parked = format!(".trash/{}.md", crate::random_uuid());
                io(fs::rename(self.safe(current["id"].as_str().unwrap(), false)?, self.safe(&parked, true)?))?;
                Ok(json!({ "outcome": "deleted", "parked": parked, "original": current["id"] }))
            }
            "restore" => {
                let parked = p["parked"].as_str().filter(|x| x.len() == 46 && x.starts_with(".trash/") && x.to_lowercase().ends_with(".md") && is_uuid(&x[7..43])).map_or_else(|| fail("unrecognizedFolder"), Ok)?;
                let original = Self::prompt_id(p.get("original"))?;
                let target = self.safe(&original, true)?;
                if target.exists() { return fail("changedOnDisk"); }
                self.read(parked)?;
                io(fs::rename(self.safe(parked, false)?, target))?;
                Ok(json!({ "outcome": "restored" }))
            }
            "visible" => {
                let w = scope(p.get("workspaceId"))?;
                let items = p["prompts"].as_array().filter(|a| a.len() <= 10000).map_or_else(|| fail("notText"), Ok)?;
                let mut prompts = vec![];
                for item in items {
                    let mut out = Map::new();
                    out.insert("id".into(), json!(text(item.get("id"), 200)?));
                    out.extend(draft(item)?.as_object().unwrap().clone());
                    out.insert("revision".into(), json!(text(item.get("revision"), 128)?));
                    prompts.push(Value::Object(out));
                }
                prompts.retain(|i| i["workspaceId"].is_null() || i["workspaceId"].as_str().map(str::to_string) == w);
                prompts.sort_by(|a, b| b["workspaceId"].is_string().cmp(&a["workspaceId"].is_string()).then_with(|| locale_cmp(a["name"].as_str().unwrap(), b["name"].as_str().unwrap())));
                Ok(json!({ "prompts": prompts }))
            }
            "deleteWorkspace" => {
                let Some(w) = scope(p.get("workspaceId"))? else { return fail("unrecognizedFolder") };
                // Move each owned document to recoverable trash, never recursively delete.
                for item in self.entries()?["prompts"].as_array().unwrap() {
                    if item["workspaceId"] != w.as_str() { continue; }
                    io(fs::rename(self.safe(item["id"].as_str().unwrap(), false)?, self.safe(&format!(".trash/{}.md", crate::random_uuid()), true)?))?;
                }
                Ok(json!({}))
            }
            _ => Err(Fail { code: "unsupported-saved-prompts-operation".into(), unsupported: true }),
        }
    }
    pub fn handle(&self, p: &Value) -> Value {
        match self.dispatch(p) {
            Ok(v) => reply(true, v),
            Err(e) if e.unsupported => reply(false, json!({ "error": e.code })),
            Err(e) => reply(true, json!({ "outcome": "error", "code": e.code })),
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    struct Fx { dir: PathBuf, service: Prompts }
    impl Drop for Fx { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.dir); } }
    impl Fx {
        fn new() -> Fx { let dir = crate::temp_dir("orkestri-prompts-"); Fx { service: Prompts::new(&dir).unwrap(), dir } }
        fn call(&self, operation: &str, fields: Value) -> Value {
            let mut p = json!({ "operation": operation, "baseDirectory": self.dir });
            p.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
            self.service.handle(&p)["result"].clone()
        }
    }
    fn draft_v(w: Option<&str>) -> Value { json!({ "name": "Build", "description": "Build the project", "text": "Run the tests and report failures.", "workspaceId": w, "extraFrontmatter": ["owner: Matheus"] }) }

    #[test]
    fn save_persists_scan_reopens_and_revisions_guard() {
        let fx = Fx::new();
        let saved = fx.call("save", json!({ "draft": draft_v(None), "original": null }));
        assert_eq!(saved["outcome"], "saved");
        assert_eq!(fx.call("scan", json!({}))["prompts"].as_array().unwrap().len(), 1);
        let reopened = Prompts::new(&fx.dir).unwrap().handle(&json!({ "operation": "scan", "baseDirectory": fx.dir }))["result"]["prompts"].clone();
        assert_eq!(reopened, json!([saved["prompt"]]));
        let mut d = draft_v(None); d["text"] = json!("Updated body");
        let updated = fx.call("save", json!({ "draft": d, "original": saved["prompt"] }));
        assert_eq!(updated["outcome"], "saved");
        assert_ne!(updated["prompt"]["revision"], saved["prompt"]["revision"]);
        assert_eq!(fx.call("delete", json!({ "prompt": saved["prompt"] }))["code"], "changedOnDisk");
        assert_eq!(fx.call("scan", json!({}))["prompts"][0]["text"], "Updated body");
    }

    #[test]
    fn scope_visibility_and_reversible_deletion() {
        let fx = Fx::new();
        let (w, other) = (crate::random_uuid(), crate::random_uuid());
        let global = fx.call("save", json!({ "draft": draft_v(None), "original": null }))["prompt"].clone();
        let local = fx.call("save", json!({ "draft": draft_v(Some(&w)), "original": null }))["prompt"].clone();
        let scan = || fx.call("scan", json!({}))["prompts"].clone();
        assert_eq!(fx.call("visible", json!({ "workspaceId": other, "prompts": scan() }))["prompts"].as_array().unwrap().len(), 1);
        assert_eq!(fx.call("visible", json!({ "workspaceId": w, "prompts": scan() }))["prompts"][0]["id"], local["id"]);
        let deleted = fx.call("delete", json!({ "prompt": global }));
        assert_eq!(deleted["outcome"], "deleted");
        assert_eq!(scan().as_array().unwrap().len(), 1);
        assert_eq!(fx.call("restore", deleted)["outcome"], "restored");
        assert_eq!(scan().as_array().unwrap().len(), 2);
        fx.call("deleteWorkspace", json!({ "workspaceId": w }));
        assert_eq!(scan().as_array().unwrap().len(), 1);
    }

    #[test]
    fn invalid_paths_hardlinks_and_unknown_ops_refuse() {
        let fx = Fx::new();
        let mut d = draft_v(None); d["text"] = json!("");
        assert_eq!(fx.call("save", json!({ "draft": d, "original": null }))["code"], "emptyText");
        assert_eq!(fx.service.handle(&json!({ "operation": "scan", "baseDirectory": fx.dir.parent().unwrap() }))["result"]["code"], "unrecognizedFolder");
        assert_eq!(fx.service.handle(&json!({ "operation": "unknown", "baseDirectory": fx.dir }))["ok"], false);
        let saved = fx.call("save", json!({ "draft": draft_v(None), "original": null }))["prompt"].clone();
        fs::hard_link(fx.dir.join("prompts").join(saved["id"].as_str().unwrap()), fx.dir.join("hardlink")).unwrap();
        let scan = fx.call("scan", json!({}));
        assert_eq!(scan["prompts"].as_array().unwrap().len(), 0);
        assert_eq!(scan["issues"][0]["code"], "notARegularFile");
        assert_eq!(fx.call("delete", json!({ "prompt": saved }))["code"], "notARegularFile");
    }

}
