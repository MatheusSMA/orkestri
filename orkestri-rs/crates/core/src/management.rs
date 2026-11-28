//! Fixed local-host routes of the CLI (core/management.cjs), not an arbitrary HTTP proxy.
use serde_json::{Map, Value, json};

const USAGE: &str = "Usage: recruit \"Name\" [--preset \"Preset\"] [--command \"line\"] [--role \"Role\"] [--dir path] | recruit [\"New Name\"] --replace \"Old\" --preset \"Preset\" | --command \"line\" | preset list/show | connect \"A\" \"B\" | dismiss \"Name\" | role list/show/create/assign";

fn flags(list: &[String], allowed: &[&str]) -> Result<Map<String, Value>, String> {
    let mut result = Map::new();
    for pair in list.chunks(2) {
        let key = pair[0].strip_prefix("--").unwrap_or(&pair[0]);
        if !pair[0].starts_with("--") || !allowed.contains(&key) || result.contains_key(key) || pair.get(1).is_none_or(|v| v.starts_with("--")) {
            return Err(format!("Invalid or duplicate option: {}", pair[0]));
        }
        result.insert(key.into(), json!(pair[1]));
    }
    Ok(result)
}
fn with(mut a: Map<String, Value>, b: Map<String, Value>) -> Map<String, Value> { a.extend(b); a }
fn m(pairs: &[(&str, &str)]) -> Map<String, Value> { pairs.iter().map(|(k, v)| (k.to_string(), json!(v))).collect() }

pub fn parse(method: &str, args: &[String]) -> Result<Map<String, Value>, String> {
    let first = args.first().map(String::as_str);
    let flag_free = |a: Option<&str>| a.is_some_and(|a| !a.is_empty() && !a.starts_with("--"));
    if (method == "noteCreate" || method == "portalCreate") && first == Some("create") && args.len() > 1 {
        return Ok(with(m(&[(if method == "noteCreate" { "content" } else { "url" }, &args[1])]), flags(&args[2..], &["name"])?));
    }
    // say "answer" [--thread topic] [--progress] | say --file path [--thread topic]; recall topic [--turns N]
    if method == "chatSay" {
        let mut rest = args.to_vec();
        let mut input = Map::new();
        if let Some(at) = rest.iter().position(|a| a == "--progress") { rest.remove(at); input.insert("progress".into(), json!("1")); }
        if rest.first().map(String::as_str) == Some("--file") && rest.len() > 1 { input.insert("file".into(), json!(rest[1])); rest.drain(..2); }
        else if rest.first().is_some_and(|r| !r.starts_with("--")) { input.insert("text".into(), json!(rest.remove(0))); }
        else { return Err("Usage: say \"answer\" [--thread topic] [--progress] | say --file path [--thread topic]".into()); }
        return Ok(with(input, flags(&rest, &["thread"])?));
    }
    if method == "chatRecall" && flag_free(first) { return Ok(with(m(&[("thread", &args[0])]), flags(&args[1..], &["turns"])?)); }
    // Own (benchmark 2026-11-20): `--replace "Old"` restarts that recruit in place with another program; its name is optional.
    if method == "recruit" && (flag_free(first) || args.iter().any(|a| a == "--replace")) {
        let named = flag_free(first);
        let given = flags(&args[usize::from(named)..], &["preset", "command", "role", "dir", "floor", "workspace", "band", "icon", "color", "replace"])?;
        return Ok(if named { with(m(&[("name", &args[0])]), given) } else { given });
    }
    let a = |i: usize| args[i].as_str();
    match (method, args.len()) {
        ("connect", 2) => return Ok(m(&[("from", a(0)), ("to", a(1))])),
        ("dismiss", 1) => return Ok(m(&[("name", a(0))])),
        ("preset", 1) if a(0) == "list" => return Ok(m(&[("action", "list")])),
        ("preset", 2) if a(0) == "show" => return Ok(m(&[("action", "show"), ("name", a(1))])),
        ("role", 1) if a(0) == "list" => return Ok(m(&[("action", "list")])),
        ("role", 2) if a(0) == "show" => return Ok(m(&[("action", "show"), ("name", a(1))])),
        ("role", n) if n >= 3 && a(0) == "create" => return Ok(with(m(&[("action", "create"), ("name", a(1)), ("prompt", a(2))]), flags(&args[3..], &["scope"])?)),
        ("role", 3) if a(0) == "assign" => return Ok(m(&[("action", "assign"), ("recruit", a(1)), ("role", a(2))])),
        _ => {}
    }
    Err(USAGE.into())
}

/// `{ method, path, body? }` of one management route.
pub fn route(method: &str, input: &Value) -> Result<Value, String> {
    let Some(input) = input.as_object() else { return Err("Invalid management request".into()) };
    for v in input.values() {
        if !v.as_str().is_some_and(|s| !s.contains('\0') && s.len() <= 65536) { return Err("Invalid management value".into()); }
    }
    let s = |k: &str| input.get(k).and_then(Value::as_str);
    let only = |keys: &[&str]| input.keys().all(|k| keys.contains(&k.as_str()));
    let body = Value::Object(input.clone());
    if method == "noteCreate" || method == "portalCreate" {
        let field = if method == "noteCreate" { "content" } else { "url" };
        if s(field).is_none() || (field == "url" && crate::jtrim(s("url").unwrap()).is_empty()) || !only(&[field, "name"]) { return Err("Invalid creation request".into()); }
        return Ok(json!({ "method": "POST", "path": if method == "noteCreate" { "/note/create" } else { "/portal/create" }, "body": body }));
    }
    if method == "chatSay" {
        if !s("text").is_some_and(|t| !crate::jtrim(t).is_empty()) || !only(&["text", "thread", "progress"]) { return Err("Invalid chat answer".into()); }
        return Ok(json!({ "method": "POST", "path": "/chat/say", "body": body }));
    }
    if method == "chatRecall" {
        let turns_ok = s("turns").is_none_or(|t| { let b = t.as_bytes(); (1..=2).contains(&b.len()) && (b'1'..=b'9').contains(&b[0]) && b.iter().all(u8::is_ascii_digit) });
        if s("thread").is_none() || !turns_ok || !only(&["thread", "turns"]) { return Err("Invalid chat recall".into()); }
        return Ok(json!({ "method": "GET", "path": format!("/chat/recall?thread={}&turns={}", crate::encode_uri_component(s("thread").unwrap()), s("turns").unwrap_or("5")) }));
    }
    let action = s("action");
    Ok(match (method, action) {
        ("recruit", _) => json!({ "method": "POST", "path": "/team/recruit", "body": body }),
        ("connect", _) => json!({ "method": "POST", "path": "/connect", "body": body }),
        ("dismiss", _) => json!({ "method": "POST", "path": "/team/dismiss", "body": body }),
        ("preset", Some("list")) => json!({ "method": "GET", "path": "/preset/list" }),
        ("preset", Some("show")) => json!({ "method": "POST", "path": "/preset/edit", "body": { "action": "show", "args": [input.get("name")] } }),
        ("role", Some("list")) => json!({ "method": "GET", "path": "/role/list" }),
        ("role", Some("show")) => json!({ "method": "GET", "path": format!("/role/show?name={}", crate::encode_uri_component(s("name").unwrap_or("undefined"))) }),
        ("role", Some(a @ ("create" | "assign"))) => json!({ "method": "POST", "path": format!("/role/{a}"), "body": body }),
        _ => return Err("Unsupported management operation".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(a: &[&str]) -> Vec<String> { a.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn recruit_keeps_exact_command_and_rejects_bad_flags() {
        assert_eq!(Value::Object(parse("recruit", &v(&["Pipa", "--preset", "Claude Code", "--command", "claude --model haiku --effort low"])).unwrap()),
            json!({ "name": "Pipa", "preset": "Claude Code", "command": "claude --model haiku --effort low" }));
        assert_eq!(route("recruit", &json!({ "name": "Pipa" })).unwrap()["path"], "/team/recruit");
        for args in [&["Pipa", "--unknown", "x"][..], &["Pipa", "--preset"], &["Pipa", "--preset", "A", "--preset", "B"], &["--preset", "A"], &["--replace"]] { assert!(parse("recruit", &v(args)).is_err()); }
        // A replacement names the old recruit; the new name is optional and may come first.
        assert_eq!(Value::Object(parse("recruit", &v(&["--replace", "Pipa", "--command", "claude --effort low"])).unwrap()), json!({ "replace": "Pipa", "command": "claude --effort low" }));
        assert_eq!(Value::Object(parse("recruit", &v(&["Nova", "--preset", "Shell", "--replace", "Pipa"])).unwrap()), json!({ "name": "Nova", "preset": "Shell", "replace": "Pipa" }));
        assert!(route("custom", &json!({ "path": "/anything" })).is_err());
        assert!(route("noteCreate", &json!({ "content": "x", "path": "/arbitrary" })).is_err());
        assert!(route("portalCreate", &json!({ "url": "" })).is_err());
    }

    #[test]
    fn chat_routes() {
        assert_eq!(route("chatSay", &json!({ "text": "oi", "thread": "blue" })).unwrap(), json!({ "method": "POST", "path": "/chat/say", "body": { "text": "oi", "thread": "blue" } }));
        assert_eq!(route("chatRecall", &json!({ "thread": "blue" })).unwrap(), json!({ "method": "GET", "path": "/chat/recall?thread=blue&turns=5" }));
        assert_eq!(route("chatRecall", &json!({ "thread": "a b", "turns": "12" })).unwrap(), json!({ "method": "GET", "path": "/chat/recall?thread=a%20b&turns=12" }));
        for bad in [json!({ "text": "  " }), json!({ "text": "a", "extra": "b" }), json!({})] { assert!(route("chatSay", &bad).is_err(), "{bad}"); }
        for bad in [json!({ "thread": "blue", "turns": "0" }), json!({ "thread": "blue", "turns": "500" }), json!({ "turns": "3" })] { assert!(route("chatRecall", &bad).is_err(), "{bad}"); }
    }
}
