//! Agent session resume hints (resume.cjs). Request-only: no shell, filesystem, credentials or network.
//! Supported hint lines (the identifier must end the line): `<program> <id>`, and
//! `[prose] <program> [original args] resume|--resume <id>`. Selectors are an allowlist; anything else is null.
use crate::{js_ws, reply};
use serde_json::{Map, Value, json};

pub fn policy() -> Value {
    json!({ "tailWindow": 40, "maxArguments": 8, "pollIntervalMs": 150, "deadlineMs": 10000, "interruptByte": 3, "nudgeQuietMs": 600,
        "firstNudgeDelayMs": 3000, "maxNudges": 3, "nudgeIntervalMs": 900, "concludeQuietMs": 2000 })
}
const TAIL_WINDOW: usize = 40;
const NUDGE_QUIET_MS: f64 = 600.0;
const CONCLUDE_QUIET_MS: f64 = 2000.0;
const SHELLS: [&str; 14] = ["sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu", "xonsh", "elvish", "pwsh", "powershell", "cmd"];

#[derive(Debug, Clone)]
pub struct Token { pub raw: String, pub start: usize, pub end: usize }

// Quotes are retained and offsets are exact. Token splitting, not evaluation.
pub fn tokenize(command: &str) -> Option<Vec<Token>> {
    if crate::utf16_len(command) > 65536 || command.contains(['\0', '\r', '\n', '`']) { return None; }
    let (mut tokens, mut start, mut quote) = (vec![], None::<usize>, None::<char>);
    for (i, c) in command.char_indices() {
        if start.is_none() { if js_ws(c) { continue; } start = Some(i); }
        if let Some(q) = quote { if c == q { quote = None; } }
        else if c == '\'' || c == '"' { quote = Some(c); }
        else if js_ws(c) { let s = start.take().unwrap(); tokens.push(Token { raw: command[s..i].to_string(), start: s, end: i }); }
    }
    if quote.is_some() { return None; }
    if let Some(s) = start { tokens.push(Token { raw: command[s..].to_string(), start: s, end: command.len() }); }
    Some(tokens)
}

struct Split { program: Token, name: String, args: Vec<Token> }
fn env_assignment(raw: &str) -> bool {
    let Some((name, _)) = raw.split_once('=') else { return false };
    name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
fn split(command: &str) -> Option<Split> {
    let tokens = tokenize(command)?;
    let index = tokens.iter().position(|t| !env_assignment(&t.raw))?;
    let name = program_name(&tokens[index].raw)?;
    Some(Split { program: tokens[index].clone(), name, args: tokens[index + 1..].to_vec() })
}
// A bounded plain token avoids ambiguous executable names and expansion.
fn program_name(raw: &str) -> Option<String> {
    let first = raw.chars().next()?;
    if !(first.is_ascii_alphanumeric() || first == '_' || first == '/') || !raw.chars().all(|c| c.is_ascii_alphanumeric() || "_/-".contains(c)) { return None; }
    let name = raw.rsplit('/').next().unwrap_or("");
    (!name.is_empty() && !SHELLS.contains(&name.to_lowercase().as_str())).then(|| name.to_string())
}
fn resume_identifier(v: &str) -> bool {
    (8..=1024).contains(&v.len()) && v.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') && v.chars().any(|c| c.is_ascii_digit())
}
fn prose(raw: &str) -> bool {
    let body = raw.strip_suffix([',', ':']).unwrap_or(raw);
    !body.is_empty() && body.chars().all(|c| c.is_ascii_alphabetic())
}

// The tokens to insert after the program ([id] or [selector, id]). `middle` (the original's args) may sit before the selector.
fn hint(line: &str, name: &str, middle: &[String]) -> Option<Vec<String>> {
    let tokens = tokenize(line)?;
    if tokens.len() < 2 || !resume_identifier(&tokens.last()?.raw) { return None; }
    let id = tokens[tokens.len() - 1].raw.clone();
    let before = tokens[tokens.len() - 2].raw.clone();
    if tokens.len() == 2 { return (program_name(&before).as_deref() == Some(name)).then(|| vec![id]); }
    // Own (owner report 2026-11-24): Antigravity resumes with `agy --conversation <id>`.
    if before != "resume" && before != "--resume" && before != "--conversation" { return None; }
    for extra in [&[][..], middle] {
        let Some(p) = (tokens.len() as isize - 3 - extra.len() as isize).try_into().ok() else { continue };
        let p: usize = p;
        if program_name(&tokens[p].raw).as_deref() != Some(name) { continue; }
        if extra.iter().enumerate().any(|(k, raw)| &tokens[p + 1 + k].raw != raw) { continue; }
        // Only prose may precede: no prompt echo (`PS >`, `$`) or env prefix (`A=1`).
        if tokens[..p].iter().all(|t| prose(&t.raw)) { return Some(vec![before, id]); }
    }
    None
}

pub fn exit_decision(o: &Value) -> Option<Value> {
    let (quiet_v, alive_v) = (o.as_object()?.get("quietMs")?, o.get("watchedAlive")?);
    let quiet_ms = match quiet_v { Value::Null => None, v => Some(v.as_f64().filter(|f| *f >= 0.0)?) };
    let alive: Option<Vec<bool>> = match alive_v { Value::Null => None, Value::Array(a) => Some(a.iter().map(Value::as_bool).collect::<Option<_>>()?), _ => return None };
    let quiet = quiet_ms.is_none_or(|q| q > NUDGE_QUIET_MS);
    let (concluded, may) = match alive {
        None => (quiet_ms.is_some_and(|q| q > CONCLUDE_QUIET_MS), quiet),
        Some(a) if a.is_empty() => (quiet_ms.is_some_and(|q| q > CONCLUDE_QUIET_MS), quiet),
        Some(a) if a.iter().all(|v| !v) => (quiet_ms.is_some_and(|q| q > NUDGE_QUIET_MS), false),
        Some(a) if a.iter().all(|v| *v) => (false, quiet),
        _ => (false, false),
    };
    Some(json!({ "concluded": concluded, "mayPressAgain": may }))
}

pub fn harvest(p: &Value) -> Value {
    let mut command = Value::Null;
    if let (Some(original), Some(tail)) = (p.get("originalCommand").and_then(Value::as_str).and_then(split), p.get("tailLines").and_then(Value::as_array)) {
        let args: Vec<String> = original.args.iter().map(|a| a.raw.clone()).collect();
        let lines: Vec<&str> = tail.iter().filter_map(Value::as_str).filter(|l| !crate::jtrim(l).is_empty()).collect();
        let lines = &lines[lines.len().saturating_sub(TAIL_WINDOW)..];
        for line in lines.iter().rev() {
            let Some(selector) = hint(crate::jtrim(line), &original.name, &args) else { continue };
            // An echo of the launch line is not a new session.
            if args.contains(selector.last().unwrap()) { continue; }
            command = Value::from(std::iter::once(original.name.clone()).chain(selector).collect::<Vec<_>>().join(" "));
            break;
        }
    }
    let mut out = Map::new();
    out.insert("command".into(), command);
    if let Some(Value::Object(d)) = p.get("exitObservation").and_then(exit_decision) { out.extend(d); }
    Value::Object(out)
}

// Accepts only the canonical harvest output: `<name> [selector] <id>`.
pub fn merge(original: &str, harvested: &str) -> Value {
    let Some(base) = split(original) else { return json!({ "command": null }) };
    let Some(selector) = hint(harvested, &base.name, &[]) else { return json!({ "command": null }) };
    if harvested != format!("{} {}", base.name, selector.join(" ")) { return json!({ "command": null }); }
    let keys: Vec<&str> = base.args.iter().map(|a| a.raw.split('=').next().unwrap_or("")).collect();
    if selector.iter().any(|s| keys.contains(&s.as_str())) { return json!({ "command": null }); }
    json!({ "command": format!("{} {}{}", &original[..base.program.end], selector.join(" "), &original[base.program.end..]) })
}

pub fn handle(ty: &str, p: &Value) -> Option<Value> {
    Some(match ty {
        "sessionResume.policy" => reply(true, policy()),
        "sessionResume.harvest" => {
            if !p.get("originalCommand").is_some_and(Value::is_string) || !p.get("tailLines").is_some_and(Value::is_array) {
                return Some(reply(false, json!({ "error": "sessionResume.harvest: expected { tailLines: string[], originalCommand: string }", "command": null })));
            }
            reply(true, harvest(p))
        }
        "sessionResume.merge" => match (p.get("original").and_then(Value::as_str), p.get("harvested").and_then(Value::as_str)) {
            (Some(o), Some(h)) => reply(true, merge(o, h)),
            _ => reply(false, json!({ "error": "sessionResume.merge: expected { original: string, harvested: string }", "command": null })),
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const ORIGINAL: &str = "Write-Output start; [Console]::TreatControlCAsInput = $true; 1..40 | ForEach-Object { Write-Output ('filler line ' + $_) }; Write-Output ('Write-Out' + 'put resume20261114'); while ($true) { Start-Sleep -Seconds 1 }";
    fn h(original: &str, lines: &[&str]) -> Value { harvest(&json!({ "originalCommand": original, "tailLines": lines })) }
    fn m(original: &str, harvested: &str) -> Value { merge(original, harvested) }
    const CLAUDE_ID: &str = "0b7f3c2e-1a2b-4c3d-9e8f-0123456789ab";
    const CODEX_ID: &str = "019a2b3c-4d5e-7f60-8a9b-0c1d2e3f4a5b";
    fn codex_line() -> String { format!("To continue this session, run codex resume {CODEX_ID}") }

    #[test]
    fn single_token_pair_harvests_and_merges() {
        let mut tail: Vec<String> = (1..=39).map(|i| format!("filler line {i}")).collect();
        tail.push("Write-Output resume20261114".into());
        let r = harvest(&json!({ "originalCommand": ORIGINAL, "tailLines": tail }));
        assert_eq!(r, json!({ "command": "Write-Output resume20261114" }));
        assert_eq!(m(ORIGINAL, "Write-Output resume20261114"), json!({ "command": ORIGINAL.replace("Write-Output start;", "Write-Output resume20261114 start;") }));
        assert_eq!(h(ORIGINAL, &["cairn negative line"]), json!({ "command": null }));
    }

    #[test]
    fn generic_program_prefixes_and_whitespace() {
        assert_eq!(m("A=1 B=\"two words\" /opt/tool  --quiet", "tool session_123456"), json!({ "command": "A=1 B=\"two words\" /opt/tool session_123456  --quiet" }));
        assert_eq!(h("/opt/tool --quiet", &["tool session_123456"]), json!({ "command": "tool session_123456" }));
        let t = tokenize("  tool \"two words\" 'three words'").unwrap();
        assert_eq!(t[1].raw, "\"two words\"");
        assert_eq!(t[2].raw, "'three words'");
        assert_eq!(t[0].start, 2);
    }

    #[test]
    fn no_duplicate_key_or_promotion() {
        assert_eq!(m("tool session_123456=old", "tool session_123456"), json!({ "command": null }));
        assert_eq!(h("tool session_123456", &["tool session_123456"]), json!({ "command": null }));
        assert_eq!(m("other --quiet", "tool session_123456"), json!({ "command": null }));
    }

    #[test]
    fn unsupported_syntax_never_becomes_a_command() {
        for line in ["tool session_123456;calc", "tool $(calc)", "tool \"session_123456\"", "tool session_123456 | calc", "tool session_123456\ncalc", "tool session_123456`ncalc",
            "PS > tool session_123456", "A=1 tool session_123456", "tool abc", "tool abcdefgh", "tool.exe session_123456", "pwsh session_123456", "%TOOL% session_123456", "@tool session_123456"] {
            assert_eq!(m("tool --quiet", line), json!({ "command": null }), "{line}");
            assert_eq!(h("tool --quiet", &[line]), json!({ "command": null }), "{line}");
        }
        assert!(tokenize("tool \"unfinished").is_none());
        assert_eq!(m("A=1 B=2", "tool session_123456"), json!({ "command": null }));
    }

    #[test]
    fn tail_bound_and_non_strings() {
        let mut tail = vec![json!("tool session_123456")];
        tail.extend(std::iter::repeat_n(json!("no suggestion"), 40));
        assert_eq!(harvest(&json!({ "originalCommand": "tool --quiet", "tailLines": tail })), json!({ "command": null }));
        assert_eq!(harvest(&json!({ "originalCommand": "tool --quiet", "tailLines": [null, 1, "tool session_987654"] })), json!({ "command": "tool session_987654" }));
    }

    #[test]
    fn exit_observation_boundaries() {
        for (q, a, c, p) in [(json!(2001), json!(null), true, true), (json!(2000), json!(null), false, true), (json!(600), json!(null), false, false), (json!(601), json!([false]), true, false),
            (json!(600), json!([false]), false, false), (json!(601), json!([true]), false, true), (json!(5000), json!([true, false]), false, false), (json!(null), json!(null), false, true),
            (json!(null), json!([false]), false, false), (json!(2001), json!([]), true, true)] {
            assert_eq!(exit_decision(&json!({ "quietMs": q, "watchedAlive": a })).unwrap(), json!({ "concluded": c, "mayPressAgain": p }));
        }
        for v in [json!({}), json!({ "quietMs": 1 }), json!({ "quietMs": "x", "watchedAlive": null }), json!({ "quietMs": -1, "watchedAlive": [] }), json!({ "quietMs": 700, "watchedAlive": [1] })] {
            assert!(exit_decision(&v).is_none());
        }
    }

    #[test]
    fn real_claude_and_codex_hints() {
        let claude = h("claude", &["Resume this session with:", &format!("claude --resume {CLAUDE_ID}")]);
        assert_eq!(claude["command"], format!("claude --resume {CLAUDE_ID}"));
        assert_eq!(m("claude", claude["command"].as_str().unwrap()), json!({ "command": format!("claude --resume {CLAUDE_ID}") }));
        let codex = h("codex --no-daemon", &["Token usage: total=1", &codex_line()]);
        assert_eq!(codex["command"], format!("codex resume {CODEX_ID}"));
        assert_eq!(m("codex --no-daemon", codex["command"].as_str().unwrap()), json!({ "command": format!("codex resume {CODEX_ID} --no-daemon") }));
        let flags = "claude --model haiku --effort low";
        let repeated = h(flags, &[&format!("{flags} --resume {CLAUDE_ID}")]);
        assert_eq!(repeated["command"], format!("claude --resume {CLAUDE_ID}"));
        assert_eq!(m(flags, repeated["command"].as_str().unwrap()), json!({ "command": format!("claude --resume {CLAUDE_ID} --model haiku --effort low") }));
    }

    #[test]
    fn hint_lines_outside_the_allowlist() {
        let cl = codex_line();
        for (original, line) in [("codex --no-daemon", format!("run codex delete {CODEX_ID}")), ("codex", format!("codex archive {CODEX_ID}")), ("codex", format!("PS > codex resume {CODEX_ID}")),
            ("codex", format!("PS C:\\work> codex resume {CODEX_ID}")), ("codex", format!("$ codex resume {CODEX_ID}")), ("claude", format!("A=1 claude --resume {CLAUDE_ID}")),
            ("claude", format!("claude --worktree \"x\" --resume {CLAUDE_ID}")), ("claude", format!("claude --model opus --resume {CLAUDE_ID}")), ("claude", format!("claude --resume {CLAUDE_ID};calc")),
            ("claude", format!("claude --resume \"{CLAUDE_ID}\"")), ("claude", "claude --resume".into()), ("codex", "codex resume --last".into()), ("codex", format!("{cl} now")),
            ("codex", format!("To continue, run other resume {CODEX_ID}")), ("codex", format!("run codex.exe resume {CODEX_ID}")), ("claude", format!("claude -r {CLAUDE_ID}"))] {
            assert_eq!(h(original, &[&line])["command"], Value::Null, "{line}");
        }
        assert_eq!(h(&format!("codex resume {CODEX_ID}"), &[&cl])["command"], Value::Null);
        for (original, harvested) in [("codex", cl.clone()), ("codex", format!(" codex resume {CODEX_ID}")), ("codex resume old123456", format!("codex resume {CODEX_ID}")),
            ("claude --resume=old123456", format!("claude --resume {CLAUDE_ID}")), ("codex", format!("codex delete {CODEX_ID}")), ("claude", format!("codex resume {CODEX_ID}"))] {
            assert_eq!(m(original, &harvested), json!({ "command": null }), "{harvested}");
        }
    }

    #[test]
    fn wire_replies_and_envelopes() {
        let pol = policy();
        for k in ["tailWindow", "maxArguments", "pollIntervalMs", "deadlineMs", "nudgeQuietMs", "nudgeIntervalMs", "concludeQuietMs"] { assert!(pol[k].as_i64().unwrap() > 0); }
        for k in ["interruptByte", "firstNudgeDelayMs", "maxNudges"] { assert!(pol[k].as_i64().unwrap() >= 0); }
        assert_eq!(handle("sessionResume.harvest", &json!({ "workspaceId": "w", "originalCommand": "codex --no-daemon", "tailLines": [codex_line()], "exitObservation": { "quietMs": 601, "watchedAlive": [false] } })).unwrap(),
            json!({ "ok": true, "result": { "command": format!("codex resume {CODEX_ID}"), "concluded": true, "mayPressAgain": false } }));
        assert_eq!(handle("sessionResume.merge", &json!({ "workspaceId": "w", "original": "claude", "harvested": format!("claude --resume {CLAUDE_ID}") })).unwrap(),
            json!({ "ok": true, "result": { "command": format!("claude --resume {CLAUDE_ID}") } }));
        assert!(handle("unknown", &json!({})).is_none());
        assert_eq!(handle("sessionResume.merge", &json!({})).unwrap()["ok"], false);
        assert_eq!(handle("sessionResume.harvest", &json!({})).unwrap()["ok"], false);
        assert_eq!(handle("sessionResume.policy", &json!({})).unwrap(), json!({ "ok": true, "result": policy() }));
        assert_eq!(handle("sessionResume.policy", &json!({})).unwrap()["result"]["tailWindow"], 40);
        assert_eq!(handle("sessionResume.harvest", &json!({ "originalCommand": "A=1", "tailLines": [], "exitObservation": { "quietMs": 2001, "watchedAlive": null } })).unwrap(),
            json!({ "ok": true, "result": { "command": null, "concluded": true, "mayPressAgain": true } }));
    }
}
