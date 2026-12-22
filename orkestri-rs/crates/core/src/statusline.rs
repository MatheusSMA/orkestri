//! claude-usage-bridge.cjs: the status line Claude Code runs, which keeps only its documented quota scalars
//! (https://code.claude.com/docs/en/statusline#rate-limit-usage) in `orkestri-usage.json`, where usage.rs reads them.
//! Run as `orkestri usage-statusline <output>` instead of a node script. Own (owner request 2026-11-18): the app installs
//! it in the profile's Claude settings itself (`install`); the JS left `prepare` to be called by hand.
use serde_json::{Value, json};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_INPUT: u64 = 1 << 20;

/// The quota windows of one status-line payload; none when it carries none (a context percent is not quota).
pub fn capture(input: &Value, now_ms: f64) -> Option<Value> {
    if input["quota"].is_object() { return capture_quota(&input["quota"], &input["plan_tier"], now_ms); }
    let mut limits = serde_json::Map::new();
    for (source, target, minutes) in [("five_hour", "primary", 300), ("seven_day", "secondary", 10080)] {
        let value = &input["rate_limits"][source];
        let Some(used) = value["used_percentage"].as_f64().filter(|u| u.is_finite() && *u >= 0.0) else { continue };
        let mut l = json!({ "used_percent": crate::num(used), "window_minutes": minutes });
        if let Some(r) = value["resets_at"].as_f64().filter(|r| r.is_finite() && *r > 0.0) { l["resets_at"] = crate::num(r); }
        limits.insert(target.into(), l);
    }
    (!limits.is_empty()).then(|| json!({ "format": 1, "at": crate::iso(now_ms), "limits": limits }))
}

// Own (owner request 2026-11-20, BUGS #125): the Antigravity CLI's status line gives `quota`, bucket id -> {remaining_fraction
// or remaining_amount, reset_time, reset_in_seconds, disabled} (https://antigravity.google/docs/cli/statusline/), and
// `plan_tier`. Only buckets with a share left are kept; the email, folders and the rest of the payload never are.
fn capture_quota(quota: &Value, plan: &Value, now_ms: f64) -> Option<Value> {
    let mut kept = serde_json::Map::new();
    for (id, q) in quota.as_object()? {
        if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) || q["disabled"] == true { continue; }
        let Some(left) = q["remaining_fraction"].as_f64().filter(|f| (0.0..=1.0).contains(f)) else { continue };
        let mut b = json!({ "remaining_fraction": crate::num(left) });
        if let Some(r) = q["reset_time"].as_str().map(crate::parse_date).and_then(crate::iso) { b["reset_time"] = json!(r); }
        kept.insert(id.clone(), b);
    }
    let mut facts = json!({ "format": 1, "at": crate::iso(now_ms), "quota": kept });
    if let Some(p) = plan.as_str().filter(|p| !p.is_empty() && p.len() <= 40 && !p.contains(['\r', '\n'])) { facts["plan"] = json!(p); }
    facts["quota"].as_object().is_some_and(|q| !q.is_empty()).then_some(facts)
}

fn plain_dir(p: &Path) -> bool { fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) }

/// Writes what `input` holds over `output`; a payload without quota leaves the previous report as it is.
pub fn write_capture(output: &Path, input: &Value) -> Result<Option<Value>, String> {
    let Some(facts) = capture(input, crate::now_ms()) else { return Ok(None) };
    if !output.parent().is_some_and(plain_dir) { return Err("Invalid usage directory".into()); }
    if fs::symlink_metadata(output).is_ok_and(|m| !m.is_file() || m.file_type().is_symlink()) { return Err("Invalid usage file".into()); }
    let temporary = PathBuf::from(format!("{}.{}.tmp", output.display(), std::process::id()));
    fs::write(&temporary, facts.to_string()).and_then(|_| fs::rename(&temporary, output)).map_err(|e| e.to_string())?;
    Ok(Some(facts))
}

/// `orkestri usage-statusline <output>`: the payload from stdin, the line Claude shows on stdout. Nothing of the payload,
/// no path and no error text is echoed.
pub fn run(output: &str) -> i32 {
    let mut input = Vec::new();
    if std::io::stdin().take(MAX_INPUT + 1).read_to_end(&mut input).is_err() || input.len() as u64 > MAX_INPUT { return 1; }
    let Ok(payload) = serde_json::from_slice::<Value>(&input) else { return 1 };
    match write_capture(Path::new(output), &payload) {
        Err(_) => 1,
        Ok(facts) => {
            let mut labels: Vec<String> = facts.iter().flat_map(|f| f["limits"].as_object().cloned().unwrap_or_default())
                .map(|(k, v)| format!("{}: {}%", if k == "primary" { "5h" } else { "7d" }, v["used_percent"])).collect();
            labels.extend(facts.iter().flat_map(|f| f["quota"].as_object().cloned().unwrap_or_default())
                .map(|(k, v)| format!("{k}: {}%", ((1.0 - v["remaining_fraction"].as_f64().unwrap_or(1.0)) * 100.0).round())));
            let name = if payload["product"] == "antigravity" { "Antigravity" } else { "Claude" };
            print!("{name} | {}", if labels.is_empty() { "aguardando dados de uso".to_owned() } else { labels.join(" | ") });
            0
        }
    }
}

/// claude-usage-bridge.cjs `prepare`: the status line of `<home>/.claude/settings.json` runs `cli usage-statusline`, unless
/// the person has a status line of their own. The other settings are kept; the file is backed up before the first change.
pub fn install(home: &Path, cli: &Path) -> Result<Value, String> { install_in(&home.join(".claude"), cli, json!({})) }

/// Own (owner request 2026-11-20, BUGS #125): the same bridge in the profile's Antigravity CLI settings
/// (`~/.gemini/antigravity-cli/settings.json`), shown under the CLI's own status line.
pub fn install_antigravity(home: &Path, cli: &Path) -> Result<Value, String> {
    install_in(&home.join(".gemini").join("antigravity-cli"), cli, json!({ "stack_with_default": true }))
}

fn install_in(directory: &Path, cli: &Path, extra: Value) -> Result<Value, String> {
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    if !plain_dir(directory) { return Err("The agent's profile folder must be a plain directory".into()); }
    let (file, output) = (directory.join("settings.json"), directory.join("orkestri-usage.json"));
    let quote = |p: &Path| -> Result<String, String> {
        let s = p.to_string_lossy();
        if s.contains(['"', '$', '`', '%', '\r', '\n']) { return Err("Unsupported status-line path".into()); }
        Ok(format!("\"{}\"", s.replace('\\', "/")))
    };
    let command = format!("{} usage-statusline {}", quote(cli)?, quote(&output)?);
    let mut settings = json!({});
    if let Ok(m) = fs::symlink_metadata(&file) {
        if !m.is_file() || m.file_type().is_symlink() { return Err("The agent's settings must be a plain file".into()); }
        settings = serde_json::from_slice(&fs::read(&file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    // Own (owner request 2026-11-19, BUGS #91): the bridge of another install (a profile carried to a new build) is
    // pointed at this one; it wrote its limits into the old profile, so the app showed old numbers.
    // By its command, not the program's name (BUGS #631: Linux has no `.exe`, so its bridge was never moved).
    let ours = settings["statusLine"]["command"].as_str().is_some_and(|c| c.contains("\" usage-statusline \""));
    if !settings["statusLine"].is_null() && (!ours || settings["statusLine"]["command"] == command.as_str()) {
        return Ok(if settings["statusLine"]["command"] == command.as_str() { json!({ "installed": true, "output": output }) } else { json!({ "installed": false, "reason": "existing-status-line-preserved" }) });
    }
    if file.exists() && !ours {
        fs::copy(&file, format!("{}.before-orkestri-usage-{}", file.display(), crate::now_ms() as u64)).map_err(|e| e.to_string())?;
    }
    settings["statusLine"] = json!({ "type": "command", "command": command });
    for (k, v) in extra.as_object().into_iter().flatten() { settings["statusLine"][k] = v.clone(); }
    let temporary = PathBuf::from(format!("{}.orkestri.tmp", file.display()));
    fs::write(&temporary, serde_json::to_string_pretty(&settings).unwrap()).and_then(|_| fs::rename(&temporary, &file)).map_err(|e| e.to_string())?;
    Ok(json!({ "installed": true, "output": output }))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SECRET: &str = "sk-test-SECRET-never-leaves";

    // usage.test.cjs: the bridge feeds real quota windows to the same reader, and keeps nothing else.
    #[test]
    fn the_status_line_keeps_only_quota_and_a_missing_payload_erases_nothing() {
        let dir = crate::temp_dir("orkestri-statusline-");
        let file = dir.join("orkestri-usage.json");
        let input = json!({ "cwd": SECRET, "transcript_path": SECRET, "cost": { "total_cost_usd": 900 }, "context_window": { "used_percentage": 99 },
            "rate_limits": { "five_hour": { "used_percentage": 12.5, "resets_at": 1e10 }, "seven_day": { "used_percentage": 37, "resets_at": 1e10 } } });
        let facts = capture(&input, 0.0).unwrap();
        assert!(!facts.to_string().contains(SECRET));
        assert_eq!(facts.as_object().unwrap().keys().collect::<Vec<_>>(), ["format", "at", "limits"]);
        assert_eq!(capture(&json!({ "context_window": { "used_percentage": 99 } }), 0.0), None, "context percent is not subscription quota");
        write_capture(&file, &input).unwrap();
        let before = fs::read(&file).unwrap();
        assert_eq!(write_capture(&file, &json!({})).unwrap(), None);
        assert_eq!(fs::read(&file).unwrap(), before, "missing data does not erase a previous report");
        let read: Value = serde_json::from_slice(&before).unwrap();
        assert_eq!((read["limits"]["primary"]["used_percent"].clone(), read["limits"]["secondary"]["window_minutes"].clone()), (json!(12.5), json!(10080)));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_bridge_installs_only_inside_its_profile_and_keeps_settings_and_custom_status_lines() {
        let home = crate::temp_dir("orkestri-statusline-home-");
        let settings = home.join(".claude").join("settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, json!({ "theme": "dark", "permissions": { "defaultMode": "default" } }).to_string()).unwrap();
        let cli = Path::new(r"C:\Orkestri\bin\orkestri.exe");
        assert_eq!(install(&home, cli).unwrap()["installed"], true);
        let saved: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
        assert_eq!((saved["theme"].clone(), saved["permissions"].clone(), saved["statusLine"]["type"].clone()), (json!("dark"), json!({ "defaultMode": "default" }), json!("command")));
        assert!(saved["statusLine"]["command"].as_str().unwrap().starts_with("\"C:/Orkestri/bin/orkestri.exe\" usage-statusline \""));
        assert_eq!(install(&home, cli).unwrap()["installed"], true, "installing again changes nothing");
        assert_eq!(install(&home, Path::new(r"C:\Orkestri\dist-13\orkestri\bin\orkestri.exe")).unwrap()["installed"], true, "the bridge of another install is moved to this one");
        let moved: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
        assert!(moved["statusLine"]["command"].as_str().unwrap().starts_with("\"C:/Orkestri/dist-13/orkestri/bin/orkestri.exe\" usage-statusline \""));
        // BUGS #631: on Linux the program has no `.exe` and an AppImage's folder changes at each start.
        for cli in ["/tmp/.mount_a/usr/bin/orkestri", "/tmp/.mount_b/usr/bin/orkestri"] {
            assert_eq!(install(&home, Path::new(cli)).unwrap()["installed"], true);
            let moved: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
            assert!(moved["statusLine"]["command"].as_str().unwrap().starts_with(&format!("\"{cli}\" usage-statusline \"")));
        }
        assert_eq!(fs::read_dir(settings.parent().unwrap()).unwrap().count(), 2, "one copy of the settings, from before the first change");
        let mut own = saved.clone();
        own["statusLine"] = json!({ "type": "command", "command": "my-own-statusline" });
        fs::write(&settings, own.to_string()).unwrap();
        let bytes = fs::read(&settings).unwrap();
        assert_eq!(install(&home, cli).unwrap()["reason"], "existing-status-line-preserved");
        assert_eq!(fs::read(&settings).unwrap(), bytes);
        fs::remove_dir_all(home).unwrap();
    }

    // Bug 125 (owner, 2026-11-20): the Antigravity CLI's status line feeds its quota buckets to the same bridge, kept apart
    // from its own status line, and nothing personal of its payload is kept.
    #[test]
    fn the_antigravity_status_line_keeps_only_its_quota_buckets() {
        let input = json!({ "product": "antigravity", "email": SECRET, "cwd": SECRET, "plan_tier": "Pro", "context_window": { "used_percentage": 99 },
            "quota": { "gemini-weekly": { "remaining_fraction": 0.9378, "reset_time": "2026-07-06T07:50:32Z", "reset_in_seconds": 560580 },
                "credits": { "remaining_amount": 120 }, "off": { "remaining_fraction": 0.5, "disabled": true }, "bad id!": { "remaining_fraction": 0.5 }, "over": { "remaining_fraction": 1.5 } } });
        let facts = capture(&input, 0.0).unwrap();
        assert!(!facts.to_string().contains(SECRET));
        assert_eq!(facts["quota"], json!({ "gemini-weekly": { "remaining_fraction": 0.9378, "reset_time": "2026-07-06T07:50:32.000Z" } }));
        assert_eq!(facts["plan"], "Pro");
        assert_eq!(capture(&json!({ "product": "antigravity", "quota": { "credits": { "remaining_amount": 3 } } }), 0.0), None, "an amount is not a share");
        let home = crate::temp_dir("orkestri-statusline-agy-");
        let cli = Path::new(r"C:\Orkestri\bin\orkestri.exe");
        assert_eq!(install_antigravity(&home, cli).unwrap()["installed"], true);
        let file = home.join(".gemini").join("antigravity-cli").join("settings.json");
        let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved["statusLine"]["stack_with_default"], true, "under the CLI's own status line");
        assert!(saved["statusLine"]["command"].as_str().unwrap().ends_with("/.gemini/antigravity-cli/orkestri-usage.json\""));
        assert_eq!(install_antigravity(&home, cli).unwrap()["installed"], true, "installing again changes nothing");
        assert_eq!(fs::read(&file).unwrap(), serde_json::to_string_pretty(&saved).unwrap().into_bytes());
        fs::remove_dir_all(home).unwrap();
    }
}
