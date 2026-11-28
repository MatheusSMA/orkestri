//! The host frame router (router.cjs): one frame in, the reply frames out. No upstream executable or entitlement.
use crate::memory_limit::MemoryLimit;
use crate::prompts::Prompts;
use crate::usage::Usage;
use crate::{b64_decode, reply, safe_int};
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::Arc;

enum Refusal { Unsupported(String), Invalid(String) }
use Refusal::{Invalid, Unsupported};
fn string(v: &Value) -> Result<&str, Refusal> { v.as_str().ok_or_else(|| Invalid("Expected string".into())) }

pub struct LocalCore {
    data_dir: Option<PathBuf>,
    prompts: Option<Prompts>,
    usage: Option<Arc<Usage>>,
    memory: Option<Arc<MemoryLimit>>,
    pub registry: Value,
    pub config: Value,
    pub processes: Map<String, Value>,
    buffers: Vec<(String, Vec<u8>)>,
    remotely_viewed: Vec<String>,
    pub listening: bool,
    pub focused: Value,
    pub requests: Map<String, Value>,
    pub unsupported: Map<String, Value>,
    usage_state: Value,
}
fn count(m: &mut Map<String, Value>, k: &str) { let n = m.get(k).and_then(Value::as_u64).unwrap_or(0) + 1; m.insert(k.into(), json!(n)); }

impl LocalCore {
    pub fn new(data_dir: Option<PathBuf>, usage: Option<Arc<Usage>>, memory: Option<Arc<MemoryLimit>>) -> LocalCore {
        LocalCore { prompts: data_dir.as_deref().and_then(|d| Prompts::new(d).ok()), data_dir, usage, memory, registry: json!({ "workspaces": [], "notes": [], "portals": [] }), config: json!({}),
            processes: Map::new(), buffers: vec![], remotely_viewed: vec![], listening: false, focused: Value::Null, requests: Map::new(), unsupported: Map::new(),
            usage_state: json!({ "isEnabled": false, "providersDirectory": null, "providers": [], "loadedProviderIDs": [], "missingBuiltInProviderIDs": [], "hasUserProviderFiles": false, "canRefreshAny": false }) }
    }

    // The legacy bridge only understands these status enums: local unrestricted capability in OUR core,
    // not a purchased upstream licence or a forged key/receipt.
    pub fn local_capabilities() -> Value {
        json!({ "type": "licenseState", "payload": { "status": { "kind": "licensed" }, "maskedKey": null, "machineName": "Orkestri local", "freeWorkspaceId": null,
            "canCreateWorkspace": true, "needsFreeWorkspaceSelection": false, "lockedWorkspaceIds": [] } })
    }

    pub fn accounts(&self, p: &Value) -> Result<Value, String> {
        self.accounts_inner(p).map_err(|e| match e { Unsupported(m) | Invalid(m) => m })
    }
    fn accounts_inner(&self, p: &Value) -> Result<Value, Refusal> {
        let presets = || p["presets"].as_array().cloned().unwrap_or_default();
        match p["operation"].as_str() {
            Some("presetList") => Ok(json!({ "body": format!("Available presets:\n{}", presets().iter().map(|i| format!("  - {}", i["name"])).collect::<Vec<_>>().join("\n")) })),
            Some("presetEdit") => {
                let args = p["args"].as_array().filter(|a| a.len() == 1);
                if p["action"] != "show" || args.is_none() { return Ok(json!({ "status": 400, "body": "Use preset list/show; edit presets in Settings.", "write": null })); }
                let want = args.unwrap()[0].as_str().unwrap_or("").to_lowercase();
                let matches: Vec<Value> = presets().into_iter().filter(|i| i["name"].as_str().is_some_and(|n| n.to_lowercase() == want)).collect();
                Ok(if matches.len() == 1 { json!({ "status": 200, "body": serde_json::to_string_pretty(&matches[0]).unwrap(), "write": null }) } else { json!({ "status": 404, "body": "Preset not found or ambiguous", "write": null }) })
            }
            Some("providers") => {
                let dir = self.data_dir.clone().unwrap_or_default().join("orkestri-providers");
                std::fs::create_dir_all(&dir).map_err(|e| Unsupported(e.to_string()))?;
                let guide = dir.join("README.txt");
                if !guide.exists() { let _ = std::fs::OpenOptions::new().write(true).create_new(true).open(&guide).and_then(|mut f| std::io::Write::write_all(&mut f, b"Orkestri local core: no credential providers installed.\n")); }
                Ok(json!({ "state": { "providersDirectory": dir, "guidePath": guide, "folderReadable": true, "providers": [], "missingBuiltInProviderIds": [] }, "trustChangedProviderIds": [] }))
            }
            Some("launch") => {
                let remote = p["connection"].is_object() && p["connection"]["kind"] != "local";
                if crate::truthy(p.get("accountId")) || p["accounts"].as_array().is_some_and(|a| !a.is_empty()) || remote { return Err(Unsupported("Account or remote launch not implemented in Orkestri".into())); }
                Ok(json!({ "line": string(&p["command"])?, "needsKey": false, "account": null, "plan": null, "environment": { "set": {}, "cleared": [], "removed": [], "key": null }, "launchScript": null }))
            }
            Some("describe") => {
                if crate::truthy(p.get("accountId")) || crate::truthy(p.get("presetAccountId")) { return Err(Unsupported("Named accounts not implemented in Orkestri".into())); }
                Ok(json!({ "cli": null, "providerState": null, "launchAccountId": null, "seededAccountId": null, "isPickerShown": false, "choices": [], "displayedAccountName": null, "signedInBySandbox": false }))
            }
            Some("roster") => Ok(json!({ "accounts": [], "clis": [] })),
            other => Err(Unsupported(format!("Accounts operation not implemented: {}", other.map_or_else(|| if p["operation"].is_null() { "undefined".into() } else { p["operation"].to_string() }, str::to_string)))),
        }
    }

    fn dispatch(&mut self, ty: &str, p: &Value) -> Result<Value, Refusal> {
        let owned = self.data_dir.clone();
        let usage = self.usage.as_ref().and_then(|u| u.handle(ty, p));
        if let Some(Err(e)) = usage { return Err(Invalid(e)); }
        let replies = [crate::team::handle(ty, p), crate::delivery::handle(ty, p), crate::serialize::handle(ty, p), usage.map(Result::unwrap), crate::skills::handle(ty, p), crate::git_hosts::handle(ty, p, owned.as_deref())];
        if let Some(r) = replies.into_iter().flatten().next() {
            if r["ok"] != true { return Err(Unsupported(r["result"]["error"].as_str().unwrap_or("Unsupported request").into())); }
            return Ok(r["result"].clone());
        }
        if let Some(r) = crate::identity::handle(ty, p) {
            if r["ok"] != true { return Err(Unsupported(r["result"]["error"].as_str().unwrap_or("Unsupported command syntax").into())); }
            return Ok(r["result"].clone());
        }
        if let (Some(prompts), "savedPrompts") = (&self.prompts, ty) {
            let r = prompts.handle(p);
            if r["ok"] != true { return Err(Unsupported(r["result"]["error"].as_str().unwrap_or("Unsupported saved prompt operation").into())); }
            return Ok(r["result"].clone());
        }
        if ty == "accounts" { return self.accounts_inner(p); }
        // Without a usage service no collector is installed: the real empty registry, never invented values.
        if ty == "agentUsageConfigure" {
            let Some(enabled) = p["enabled"].as_bool() else { return Err(Invalid("Invalid usage configuration".into())) };
            self.usage_state["isEnabled"] = json!(enabled);
            return Ok(json!({ "state": self.usage_state }));
        }
        if ty == "agentUsageGetState" { return Ok(json!({ "state": self.usage_state })); }
        if ty == "agentUsageShutdown" { return Ok(json!({})); }
        if ty == "bridgeHealth" { return Ok(json!({ "reason": if self.listening { Value::Null } else { json!("Orkestri endpoint not listening") }, "repair": "notApplicable" })); }
        if ty == "terminalProcessList" { return Ok(json!({ "available": false, "count": 0, "totalMB": 0, "processes": [], "truncated": false })); }
        if ty == "placeNode" {
            let r = crate::geometry::handle_geometry(ty, p);
            if r["ok"] != true { return Err(Invalid(r["result"]["error"].as_str().unwrap_or("Invalid geometry").into())); }
            return Ok(r["result"].clone());
        }
        if ty.starts_with("sessionResume.") {
            if let Some(r) = crate::resume::handle(ty, p) {
                if r["ok"] != true { return Err(Invalid(r["result"]["error"].as_str().unwrap_or("Invalid resume request").into())); }
                return Ok(r["result"].clone());
            }
            return Err(Invalid("Invalid resume request".into()));
        }
        Err(Unsupported(format!("Core route not implemented: {ty}")))
    }

    /// One host frame. `Err` is the JS throw that stops the core (an unreadable frame).
    pub fn handle(&mut self, frame: &Value) -> Result<Vec<Value>, String> {
        let ty = frame["type"].as_str().filter(|t| frame.is_object() && crate::utf16_len(t) <= 100);
        let payload = match frame.get("payload") { None | Some(Value::Null) => json!({}), Some(p) => p.clone() };
        let Some(ty) = ty.filter(|_| payload.is_object()) else { return Err("Invalid core frame".into()) };
        let id = frame.get("id");
        if id.is_some_and(|id| !id.as_str().is_some_and(|s| crate::utf16_len(s) <= 200)) { return Err("Invalid request id".into()); }
        let p = &payload;
        count(&mut self.requests, ty);
        let s = |v: &Value| v.as_str().map(str::to_string).ok_or_else(|| "Expected string".to_string());
        match ty {
            "registryUpdate" => {
                if !p["workspaces"].is_array() || !p["notes"].is_array() || !p["portals"].is_array() { return Err("Invalid registry".into()); }
                self.registry = p.clone();
                return Ok(vec![Self::local_capabilities()]);
            }
            "config" => { self.config = p.clone(); if let Some(m) = &self.memory { m.observe("config", p); } return Ok(vec![]); }
            "setFocusedTerminal" => { self.focused = p.get("terminalId").cloned().unwrap_or(Value::Null); return Ok(vec![]); }
            "setRemotelyViewedTerminals" => {
                let ids = p["terminalIds"].as_array().filter(|a| a.iter().all(Value::is_string)).ok_or("Invalid viewed terminals")?;
                self.remotely_viewed = ids.iter().map(|v| v.as_str().unwrap().to_string()).collect();
                return Ok(vec![]);
            }
            "ptyOutput" => {
                let (id, data) = (s(&p["terminalId"])?, s(&p["dataBase64"])?);
                // Bound process-local scrollback; no logging of terminal content.
                let mut bytes = self.buffers.iter().position(|b| b.0 == id).map_or(vec![], |at| self.buffers[at].1.clone());
                bytes.extend(b64_decode(&data));
                let bytes = bytes[bytes.len().saturating_sub(65536)..].to_vec();
                match self.buffers.iter_mut().find(|b| b.0 == id) { Some(b) => b.1 = bytes, None => self.buffers.push((id, bytes)) }
                if self.buffers.len() > 256 { self.buffers.remove(0); }
                return Ok(vec![]);
            }
            "terminalProcess" => {
                let id = s(&p["terminalId"])?;
                if p.get("pid") == Some(&Value::Null) { self.processes.remove(&id); }
                else if safe_int(&p["pid"]).is_some_and(|pid| pid > 0) { self.processes.insert(id, p.clone()); }
                else { return Err("Invalid process id".into()); }
                if let Some(m) = &self.memory { m.observe("terminalProcess", p); }
                return Ok(vec![]);
            }
            "terminalStarted" => { let id = s(&p["terminalId"])?; self.buffers.retain(|b| b.0 != id); return Ok(vec![]); }
            _ => {}
        }
        // terminalProcessList/Stop are answered later by the memory limit through its emit.
        if let (Some(id), Some(m)) = (id, &self.memory) && m.request(ty, id, p) { return Ok(vec![]); }
        let payload = match crate::recruitment::handle(ty, p) {
            Some(r) => r,
            None => match self.dispatch(ty, p) {
                Ok(result) => reply(true, result),
                Err(e) => {
                    count(&mut self.unsupported, ty);
                    let (error, reason) = match e { Unsupported(m) => (m, "unsupported"), Invalid(m) => (m, "invalidInput") };
                    reply(false, json!({ "error": error, "reason": reason }))
                }
            },
        };
        Ok(match id { None => vec![], Some(id) => vec![json!({ "type": if ty == "licenseCommand" { "licenseResult".into() } else { format!("{ty}Result") }, "id": id, "payload": payload })] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_core_routes_without_entitlement_or_invented_success() {
        let dir = crate::temp_dir("orkestri-core-");
        let mut core = LocalCore::new(Some(dir.clone()), None, None);
        assert_eq!(LocalCore::local_capabilities()["payload"]["canCreateWorkspace"], true);
        assert_eq!(LocalCore::local_capabilities()["payload"]["maskedKey"], Value::Null);
        let mut ask = |ty: &str, p: Value| core.handle(&json!({ "type": ty, "payload": p, "id": "r1" })).unwrap().remove(0);
        let shell = ask("accounts", json!({ "operation": "launch", "command": "Write-Output hello", "accounts": [], "connection": { "kind": "local" } }));
        assert_eq!(shell["payload"]["result"]["line"], "Write-Output hello");
        assert_eq!(shell["type"], "accountsResult");
        assert_eq!(ask("accounts", json!({ "operation": "launch", "command": "hello", "accountId": "private" }))["payload"]["ok"], false);
        let providers = ask("accounts", json!({ "operation": "providers" }));
        assert!(std::path::Path::new(providers["payload"]["result"]["state"]["guidePath"].as_str().unwrap()).exists());
        assert_eq!(providers["payload"]["result"]["state"]["providers"], json!([]));
        assert_eq!(ask("sessionResume.policy", json!({}))["payload"]["result"]["tailWindow"], 40);
        assert_eq!(ask("sessionResume.merge", json!({ "original": "Write-Output start", "harvested": "Write-Output resume20261114" }))["payload"]["result"]["command"], "Write-Output resume20261114 start");
        assert_eq!(ask("agent.identity", json!({ "command": "Write-Output hello" }))["payload"]["result"]["identity"]["isAgent"], false);
        assert_eq!(ask("notImplemented", json!({}))["payload"]["ok"], false);
        assert_eq!(core.unsupported["notImplemented"], 1);
        assert!(core.handle(&json!({ "type": "x", "id": {}, "payload": {} })).unwrap_err().contains("id"));
        assert!(core.handle(&json!({ "type": "x", "payload": [] })).unwrap_err().contains("frame"));
        core.handle(&json!({ "type": "registryUpdate", "payload": { "workspaces": [], "notes": [], "portals": [] } })).unwrap();
        core.handle(&json!({ "type": "terminalProcess", "payload": { "terminalId": "t", "pid": 123 } })).unwrap();
        assert_eq!(core.processes.len(), 1);
        core.handle(&json!({ "type": "terminalProcess", "payload": { "terminalId": "t", "pid": null } })).unwrap();
        assert_eq!(core.processes.len(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    // skills.test.cjs: the router answers skillContent with the frame the app reads.
    #[test]
    fn router_answers_skill_content() {
        let mut core = LocalCore::new(None, None, None);
        let own = core.handle(&json!({ "type": "skillContent", "id": "skill0", "payload": { "name": "orkestri" } })).unwrap().remove(0);
        let (name, content) = crate::skills::skills("orkestri").unwrap().remove(0);
        assert_eq!(own, json!({ "type": "skillContentResult", "id": "skill0", "payload": { "ok": true, "result": { "name": name, "content": content } } }));
        let vendor = core.handle(&json!({ "type": "skillContent", "id": "skill1", "payload": { "name": format!("{}-portal-devices", crate::old_name()) } })).unwrap().remove(0);
        assert_eq!(vendor["type"], "skillContentResult");
        assert_eq!((vendor["payload"]["ok"].clone(), vendor["payload"]["result"]["reason"].clone()), (json!(false), json!("unsupported")));
    }
}
