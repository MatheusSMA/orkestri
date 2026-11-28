//! Syntactic agent identity and conservative `--no-daemon` edits (identity.cjs). Never probes a CLI.
use crate::{js_ws, reply};
use serde_json::{Value, json};

const BUILTINS: [(&str, &str, &str); 5] = [("codex", "brain", "codex"), ("claude", "seal", "claudeCode"), ("agy", "sparkle", "antigravityCLI"),
    ("opencode", "rectangle.portrait", "openCode"), ("gemini", "sparkle", "geminiCLI")];
const TYPES: [&str; 5] = ["agent.identity", "codexDaemonMigrate", "codexDaemonIsMissingFlag", "codexDaemonLaunchLine", "codexDaemonProbe"];

fn refuse(kind: &str) -> Value { reply(false, json!({ "error": format!("Orkestri command helper: {kind}"), "errorKind": kind })) }
fn valid_command(v: Option<&Value>) -> Option<&str> { v?.as_str().filter(|s| crate::utf16_len(s) <= 65536 && !s.contains('\0')) }

struct Leading { program: String, end: usize }
// Only read the first executable; never interpret a shell expression.
fn leading(command: &str) -> Option<Leading> {
    let text = command.trim_start_matches(js_ws);
    if text.is_empty() { return Some(Leading { program: String::new(), end: command.len() }); }
    let offset = command.len() - text.len();
    let first = text.chars().next().unwrap();
    if first == '"' || first == '\'' {
        let close = text[1..].find(first)? + 1;
        if text[close + 1..].chars().next().is_some_and(|c| !js_ws(c)) { return None; }
        return Some(Leading { program: text[1..close].to_string(), end: offset + close + 1 });
    }
    let len = text.find(|c: char| js_ws(c) || ";&|<>`$(){}".contains(c)).unwrap_or(text.len());
    (len > 0).then(|| Leading { program: text[..len].to_string(), end: offset + len })
}
fn executable_name(program: &str) -> String {
    let base = crate::win_basename(&program.replace('/', "\\")).to_string();
    let lower = base.to_lowercase();
    let cut = [".exe", ".cmd", ".bat"].iter().find(|e| lower.ends_with(*e)).map_or(base.len(), |e| base.len() - e.len());
    base[..cut].to_lowercase()
}
pub fn shell_identity() -> Value {
    json!({ "binary": null, "isAgent": false, "kindLabel": "shell", "supportsClipboardImagePaste": false, "defaultIcon": "terminal", "legacyAgentType": "genericShell" })
}
fn identity(command: &str) -> Value {
    let Some(first) = leading(command) else { return refuse("unsupported-command-syntax") };
    let binary = executable_name(&first.program);
    match BUILTINS.iter().find(|b| b.0 == binary) {
        None => reply(true, json!({ "identity": shell_identity() })),
        Some((_, icon, legacy)) => reply(true, json!({ "identity": { "binary": binary, "isAgent": true, "kindLabel": binary, "supportsClipboardImagePaste": false, "defaultIcon": icon, "legacyAgentType": legacy } })),
    }
}

struct Simple { program: String, end: usize, tokens: Vec<String>, codex: bool }
// A deliberately small grammar: quotes group literal tokens; operators, interpolation and dialect escapes are refused.
fn simple(command: &str, dialect: Option<&Value>) -> Option<Simple> {
    if let Some(d) = dialect && !d.as_str().is_some_and(|d| ["posix", "powershell", "cmd", "fish", "nushell"].contains(&d)) { return None; }
    if command.contains(['\r', '\n', ';', '&', '|', '<', '>', '`', '$', '(', ')', '{', '}', '%', '!', '^']) || (dialect.and_then(Value::as_str) == Some("cmd") && command.contains('\'')) { return None; }
    let first = leading(command)?;
    let (mut tokens, mut token, mut quote, mut active) = (vec![], String::new(), None, false);
    let chars: Vec<char> = command.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if let Some(q) = quote {
            if c == q { quote = None } else {
                if c == '\\' && chars.get(i + 1) == Some(&q) { return None; }
                token.push(c);
            }
        } else if c == '"' || c == '\'' { quote = Some(c); active = true; }
        else if js_ws(c) { if active { tokens.push(std::mem::take(&mut token)); active = false; } }
        else { token.push(c); active = true; }
    }
    if quote.is_some() { return None; }
    if active { tokens.push(token); }
    if !tokens.is_empty() && tokens[0] != first.program { return None; }
    let codex = executable_name(&first.program) == "codex";
    Some(Simple { program: first.program, end: first.end, tokens, codex })
}
fn missing_flag(p: &Simple) -> bool {
    let args = p.tokens.get(1..).unwrap_or(&[]);
    let args = args.iter().position(|a| a == "--").map_or(args, |stop| &args[..stop]);
    p.codex && !args.iter().any(|a| a == "--no-daemon")
}
fn insert_flag(command: &str, p: &Simple) -> String { format!("{} --no-daemon{}", &command[..p.end], &command[p.end..]) }
fn migrate(entry: &Value) -> Option<Value> {
    let command = valid_command(entry.get("command"))?;
    let parsed = simple(command, entry.get("dialect"))?;
    let added = missing_flag(&parsed);
    Some(json!({ "command": if added { insert_flag(command, &parsed) } else { command.to_string() }, "migration": if added { "added" } else { "untouched" } }))
}

pub fn handle(ty: &str, p: &Value) -> Option<Value> {
    if !TYPES.contains(&ty) { return None; }
    if !p.is_object() { return Some(refuse("invalid-payload")); }
    if ty == "codexDaemonMigrate" {
        let Some(commands) = p.get("commands").and_then(Value::as_array).filter(|c| c.len() <= 4096) else { return Some(refuse("invalid-commands")) };
        let rows: Option<Vec<Value>> = commands.iter().map(migrate).collect();
        return Some(rows.map_or_else(|| refuse("unsupported-command-syntax"), |commands| reply(true, json!({ "commands": commands }))));
    }
    let Some(command) = valid_command(p.get("command")) else { return Some(refuse("invalid-command")) };
    if ty == "agent.identity" { return Some(identity(command)); }
    let Some(parsed) = simple(command, p.get("dialect")) else { return Some(refuse("unsupported-command-syntax")) };
    Some(match ty {
        "codexDaemonIsMissingFlag" => reply(true, json!({ "isMissingFlag": missing_flag(&parsed) })),
        "codexDaemonProbe" => reply(true, json!({ "program": if parsed.codex { Value::from(parsed.program.clone()) } else { Value::Null } })),
        _ => {
            if p.get("probeSupported").is_some_and(|v| !v.is_boolean()) { return Some(refuse("invalid-capability")); }
            // Only apply launch-time flag changes after a caller supplied positive support.
            let line = if p.get("probeSupported") == Some(&Value::Bool(true)) && missing_flag(&parsed) { insert_flag(command, &parsed) } else { command.to_string() };
            reply(true, json!({ "line": line }))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_and_plain_shell_keep_the_bridge_schema() {
        for (command, binary, legacy) in [("codex --no-daemon", "codex", "codex"), ("claude", "claude", "claudeCode"), ("agy", "agy", "antigravityCLI"), ("opencode", "opencode", "openCode"),
            ("\"C:\\Program Files\\Codex\\codex.exe\" resume", "codex", "codex"), ("/opt/tools/claude", "claude", "claudeCode")] {
            let a = handle("agent.identity", &json!({ "command": command })).unwrap();
            assert_eq!(a["ok"], true);
            assert_eq!(a["result"]["identity"]["binary"], binary);
            assert_eq!(a["result"]["identity"]["legacyAgentType"], legacy);
            assert_eq!(a["result"]["identity"]["isAgent"], true);
            assert_eq!(a["result"]["identity"]["supportsClipboardImagePaste"], false);
        }
        for command in ["", "powershell.exe", "Write-Output start; while ($true) { Start-Sleep 1 }", "echo codex"] {
            assert_eq!(handle("agent.identity", &json!({ "command": command })).unwrap()["result"]["identity"], shell_identity());
        }
    }

    #[test]
    fn migration_changes_only_simple_codex_and_is_idempotent() {
        let commands = json!([{ "command": " codex resume abc " }, { "command": "\"C:\\Apps\\codex.exe\" --model x" }, { "command": "claude --model codex" }, { "command": "codex --no-daemon" }]);
        let r = handle("codexDaemonMigrate", &json!({ "commands": commands })).unwrap();
        assert_eq!(r, json!({ "ok": true, "result": { "commands": [
            { "command": " codex --no-daemon resume abc ", "migration": "added" }, { "command": "\"C:\\Apps\\codex.exe\" --no-daemon --model x", "migration": "added" },
            { "command": "claude --model codex", "migration": "untouched" }, { "command": "codex --no-daemon", "migration": "untouched" }] } }));
        let again = handle("codexDaemonMigrate", &json!({ "commands": r["result"]["commands"] })).unwrap();
        assert!(again["result"]["commands"].as_array().unwrap().iter().all(|row| row["migration"] == "untouched"));
    }

    #[test]
    fn missing_flag_is_token_aware_and_capability_not_invented() {
        for (command, expected) in [("codex", true), ("codex --no-daemon", false), ("codex -- --no-daemon", true), ("codex --no-daemonish", true), ("echo --no-daemon", false)] {
            assert_eq!(handle("codexDaemonIsMissingFlag", &json!({ "command": command })).unwrap(), json!({ "ok": true, "result": { "isMissingFlag": expected } }));
        }
        for probe in [json!({ "command": "codex resume x" }), json!({ "command": "codex resume x", "probeSupported": false })] {
            assert_eq!(handle("codexDaemonLaunchLine", &probe).unwrap()["result"]["line"], "codex resume x");
        }
        assert_eq!(handle("codexDaemonLaunchLine", &json!({ "command": "codex resume x", "probeSupported": true })).unwrap()["result"]["line"], "codex --no-daemon resume x");
        assert_eq!(handle("codexDaemonLaunchLine", &json!({ "command": "codex", "probeSupported": "yes" })).unwrap()["ok"], false);
        assert_eq!(handle("codexDaemonProbe", &json!({ "command": "\"C:\\Tools\\codex.exe\"" })).unwrap(), json!({ "ok": true, "result": { "program": "C:\\Tools\\codex.exe" } }));
        assert_eq!(handle("codexDaemonProbe", &json!({ "command": "echo codex" })).unwrap(), json!({ "ok": true, "result": { "program": null } }));
    }

    #[test]
    fn complex_edits_and_malformed_input_refuse() {
        for command in ["codex; echo changed", "codex && echo changed", "codex \"unterminated", "codex $(whoami)", "codex `text`", "codex\nclaude"] {
            for ty in ["codexDaemonIsMissingFlag", "codexDaemonLaunchLine", "codexDaemonProbe"] { assert_eq!(handle(ty, &json!({ "command": command })).unwrap()["ok"], false); }
            assert_eq!(handle("codexDaemonMigrate", &json!({ "commands": [{ "command": command }] })).unwrap()["ok"], false);
        }
        for command in [Value::Null, json!(42), json!("x\0y"), json!("x".repeat(65537))] { assert_eq!(handle("agent.identity", &json!({ "command": command })).unwrap()["ok"], false); }
        assert_eq!(handle("agent.identity", &Value::Null).unwrap()["ok"], false);
        assert_eq!(handle("codexDaemonMigrate", &json!({ "commands": "codex" })).unwrap()["ok"], false);
        assert_eq!(handle("codexDaemonLaunchLine", &json!({ "command": "codex", "dialect": "unknown", "probeSupported": true })).unwrap()["ok"], false);
        assert_eq!(handle("codexDaemonLaunchLine", &json!({ "command": "'codex'", "dialect": "cmd", "probeSupported": true })).unwrap()["ok"], false);
        assert_eq!(handle("codexDaemonLaunchLine", &json!({ "command": "codex %TOKEN%", "dialect": "cmd", "probeSupported": true })).unwrap()["ok"], false);
        assert!(handle("somethingElse", &json!({})).is_none());
    }
}
