//! The memory limit's provider (process-provider.cjs) over process facts supplied by the caller (ork-proc).
//! The JS spoke to a resident process-helper.exe; in-process the two helper commands become plain functions
//! that return the helper's own reply objects, and every local check of the JS client stays here.
//!   snapshot(roots)                      -> `{ok, roots: [{pid, partial, processes: [...]}]}`
//!   terminate(rootPid, rootFiletime, pid, filetime, exe) -> `{ok, stopped}`
use crate::memory_limit::{Provider, Snapshot};
use serde_json::Value;

fn digits(v: &Value) -> bool { v.as_str().is_some_and(|s| (1..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())) }
fn pid_ok(v: &Value) -> bool { crate::safe_int(v).is_some_and(|p| p > 4 && p <= 0xffff_ffff) }

pub fn create(
    snapshot: impl Fn(&[i64]) -> Result<Value, String> + Send + Sync + 'static,
    terminate: impl Fn(i64, &str, i64, &str, &str) -> Result<Value, String> + Send + Sync + 'static,
) -> Provider {
    Provider {
        snapshot: Box::new(move |roots| {
            if roots.is_empty() || roots.len() > 256 || !roots.iter().all(|r| pid_ok(&Value::from(*r))) { return Err("Invalid roots".into()); }
            let reply = snapshot(roots)?;
            let Some(list) = reply["roots"].as_array().filter(|_| reply["ok"] == true) else { return Err("Process helper refused the snapshot".into()) };
            let mut out = Snapshot { processes: vec![], partial: Default::default() };
            for root in list {
                let processes = root["processes"].as_array().ok_or("Malformed snapshot")?;
                if root["partial"] == true && let Some(pid) = root["pid"].as_i64() { out.partial.insert(pid); }
                out.processes.extend(processes.iter().cloned());
            }
            Ok(out)
        }),
        // True only when the facts side re-checked identity and ancestry on one handle and stopped it.
        terminate: Box::new(move |identity, root| {
            let exe = identity["exe"].as_str().unwrap_or("");
            if !pid_ok(&identity["pid"]) || !digits(&identity["creationTime"]) || exe.is_empty() || exe.contains(['\r', '\n'])
                || !pid_ok(&root["pid"]) || !digits(&root["creationTime"]) || identity["pid"] == root["pid"] { return Ok(false); }
            let reply = terminate(root["pid"].as_i64().unwrap(), root["creationTime"].as_str().unwrap(), identity["pid"].as_i64().unwrap(), identity["creationTime"].as_str().unwrap(), exe)?;
            Ok(reply["ok"] == true && reply["stopped"] == true)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    // Stand-in facts that answer as the helper did and record what they received.
    #[test]
    fn snapshots_and_identity_bound_stops_keep_the_local_checks() {
        let received = Arc::new(Mutex::new(Vec::<String>::new()));
        let (r1, r2) = (received.clone(), received.clone());
        let provider = create(
            move |roots| {
                r1.lock().unwrap().push(format!("S {}", roots.iter().map(i64::to_string).collect::<Vec<_>>().join(" ")));
                Ok(json!({ "ok": true, "roots": roots.iter().enumerate().map(|(i, pid)| json!({ "pid": pid, "partial": i == 1,
                    "processes": [{ "pid": pid, "ppid": 4, "creationTime": "133000000000000000", "exe": "C:\\s\\shell.exe", "memoryBytes": 1048576 }] })).collect::<Vec<_>>() }))
            },
            move |root, root_ft, pid, ft, exe| { r2.lock().unwrap().push(format!("T {root} {root_ft} {pid} {ft} {exe}")); Ok(json!({ "ok": true, "stopped": true })) },
        );
        let facts = (provider.snapshot)(&[1200, 1300]).unwrap();
        assert_eq!(facts.processes.iter().map(|e| e["pid"].as_i64().unwrap()).collect::<Vec<_>>(), [1200, 1300]);
        assert_eq!(facts.partial.into_iter().collect::<Vec<_>>(), [1300]);
        let identity = json!({ "pid": 1201, "creationTime": "133000000000000001", "exe": "C:\\Program Files\\x y\\tool.exe" });
        let root = json!({ "pid": 1200, "creationTime": "133000000000000000" });
        assert_eq!((provider.terminate)(&identity, &root), Ok(true));
        let mut same = identity.clone(); same["pid"] = json!(1200);
        assert_eq!((provider.terminate)(&same, &root), Ok(false), "root is refused locally");
        let mut inject = identity.clone(); inject["exe"] = json!("a\nT p9 1 2 3 4 x");
        assert_eq!((provider.terminate)(&inject, &json!({ "pid": 1200, "creationTime": "1" })), Ok(false), "no line injection");
        assert!((provider.snapshot)(&[4]).is_err());
        assert_eq!(*received.lock().unwrap(), ["S 1200 1300", "T 1200 133000000000000000 1201 133000000000000001 C:\\Program Files\\x y\\tool.exe"]);
    }

    #[test]
    fn a_failing_or_refusing_facts_side_is_an_error() {
        let refused = create(|_| Ok(json!({ "ok": false })), |_, _, _, _, _| Err("Process helper missing".into()));
        assert!((refused.snapshot)(&[1200]).is_err());
        assert!((refused.terminate)(&json!({ "pid": 1201, "creationTime": "1", "exe": "x" }), &json!({ "pid": 1200, "creationTime": "1" })).is_err());
        let malformed = create(|_| Ok(json!({ "ok": true, "roots": [{ "pid": 1200 }] })), |_, _, _, _, _| Ok(json!({ "ok": true, "stopped": false })));
        assert_eq!((malformed.snapshot)(&[1200]).err().unwrap(), "Malformed snapshot");
        assert_eq!((malformed.terminate)(&json!({ "pid": 1201, "creationTime": "1", "exe": "x" }), &json!({ "pid": 1200, "creationTime": "1" })), Ok(false));
    }
}
