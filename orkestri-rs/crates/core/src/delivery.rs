//! Prompt-to-PTY planning (delivery.cjs). Plans writes only: full, paste, submit; one delayed Enter, never retried.
use crate::{reply, safe_int};
use serde_json::{Value, json};

pub const MAX_TEXT_BYTES: usize = 256 * 1024;
pub const PASTE_START: &str = "\x1b[200~";
pub const PASTE_END: &str = "\x1b[201~";
// ConPTY/TUI paste processing can outlive the write. One delayed Enter avoids
// sending it inside the paste burst; never retry based on terminal silence.
pub const SUBMIT_DELAY_MS: i64 = 750;

fn text_of(value: Option<&Value>) -> Result<String, String> {
    let Some(v) = value.and_then(Value::as_str).filter(|v| v.len() <= MAX_TEXT_BYTES) else { return Err("Invalid prompt text".into()) };
    let text = v.replace("\r\n", "\n");
    // Block terminal controls, including ESC/bracketed-paste termination and C1. LF and TAB are text only inside bracketed paste.
    if text.chars().any(|c| matches!(c as u32, 0x00..=0x08 | 0x0b..=0x1f | 0x7f..=0x9f)) { return Err("Prompt contains terminal controls".into()); }
    Ok(text)
}

pub fn plan(p: &Value) -> Result<Value, String> {
    let stage = p.get("stage").and_then(Value::as_str).filter(|s| ["full", "paste", "submit"].contains(s)).ok_or("Invalid prompt stage")?;
    for key in ["bracketed", "local"] {
        if p.get(key).is_some_and(|v| !v.is_boolean()) { return Err("Invalid prompt option".into()); }
    }
    if let Some(b) = p.get("agentBinary")
        && !b.as_str().is_some_and(|b| crate::utf16_len(b) <= 512 && !b.chars().any(|c| (c as u32) < 0x20 || c == '\x7f')) { return Err("Invalid agent binary".into()); }
    let text = text_of(p.get("text"))?;
    if stage == "submit" { return Ok(json!({ "writes": [{ "data": "\r", "delayMs": SUBMIT_DELAY_MS }] })); }
    if crate::jtrim(&text).is_empty() { return Err("Empty prompt".into()); }
    let bracketed = p.get("bracketed") == Some(&Value::Bool(true));
    if !bracketed && text.contains(['\n', '\t']) { return Err("Multiline or tabbed prompt needs bracketed paste".into()); }
    let data = if bracketed { format!("{PASTE_START}{text}{PASTE_END}") } else { text };
    let mut writes = vec![json!({ "data": data, "delayMs": 0 })];
    if stage == "full" { writes.push(json!({ "data": "\r", "delayMs": SUBMIT_DELAY_MS })); }
    Ok(json!({ "writes": writes }))
}

pub fn follow_up(p: &Value) -> Result<Value, String> {
    let bad = |k: &str| !p.get(k).and_then(safe_int).is_some_and(|n| (0..=100).contains(&n));
    if !p.is_object() || bad("attempt") || bad("entersSent") { return Err("Invalid submit observation".into()); }
    text_of(p.get("text"))?;
    if p.get("beforeCursor").is_some_and(|v| !v.as_str().is_some_and(|s| s.len() <= MAX_TEXT_BYTES)) { return Err("Invalid cursor observation".into()); }
    // A cursor or silence cannot prove failed submission. Never submit again.
    Ok(if p["attempt"] == 0 && p["entersSent"] == 0 { json!({ "action": "check", "delayMs": 150 }) } else { json!({ "action": "done", "delayMs": 0 }) })
}

pub fn handle(ty: &str, p: &Value) -> Option<Value> {
    let r = match ty { "promptDeliveryPlan" => plan(p), "promptSubmitFollowUp" => follow_up(p), _ => return None };
    Some(match r { Ok(v) => reply(true, v), Err(e) => reply(false, json!({ "error": e, "reason": "invalidInput" })) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_multiline_prompt_is_one_bracketed_body_then_one_enter() {
        let text = "Explain this code:\r\n\tconsole.log(\"olá\");\nDo not execute it.";
        let w = plan(&json!({ "stage": "full", "text": text, "bracketed": true, "local": true, "agentBinary": "codex" })).unwrap();
        assert_eq!(w["writes"], json!([{ "data": format!("{PASTE_START}{}{PASTE_END}", text.replace("\r\n", "\n")), "delayMs": 0 }, { "data": "\r", "delayMs": 750 }]));
    }

    #[test]
    fn paste_and_submit_stay_separate() {
        assert_eq!(plan(&json!({ "stage": "paste", "text": "a\nb", "bracketed": true })).unwrap(), json!({ "writes": [{ "data": format!("{PASTE_START}a\nb{PASTE_END}"), "delayMs": 0 }] }));
        assert_eq!(plan(&json!({ "stage": "submit", "text": "" })).unwrap(), json!({ "writes": [{ "data": "\r", "delayMs": 750 }] }));
        assert_eq!(plan(&json!({ "stage": "full", "text": "single line", "bracketed": false })).unwrap(), json!({ "writes": [{ "data": "single line", "delayMs": 0 }, { "data": "\r", "delayMs": 750 }] }));
    }

    #[test]
    fn escapes_and_unbracketed_multiline_are_refused() {
        for text in ["a\x1b[201~\rcalc", "a\0b", "a\rb", "a\x08b", "a\x7fb", "a\u{85}b"] {
            assert_eq!(handle("promptDeliveryPlan", &json!({ "stage": "full", "text": text, "bracketed": true })).unwrap()["ok"], false);
        }
        for text in ["a\nb", "a\tb"] {
            assert_eq!(handle("promptDeliveryPlan", &json!({ "stage": "full", "text": text, "bracketed": false })).unwrap()["ok"], false);
        }
    }

    #[test]
    fn byte_limit_and_malformed_fail_without_writes() {
        assert_eq!(handle("promptDeliveryPlan", &json!({ "stage": "paste", "text": "x".repeat(MAX_TEXT_BYTES), "bracketed": true })).unwrap()["ok"], true);
        for p in [Value::Null, json!([]), json!({}), json!({ "stage": "retry", "text": "hi" }), json!({ "stage": "full", "text": "" }), json!({ "stage": "paste", "text": "  " }),
            json!({ "stage": "full", "text": "🙂".repeat(MAX_TEXT_BYTES / 4 + 1), "bracketed": true }), json!({ "stage": "full", "text": "hi", "bracketed": "true" }),
            json!({ "stage": "full", "text": "hi", "local": 1 }), json!({ "stage": "full", "text": "hi", "agentBinary": "codex\nother" })] {
            let r = handle("promptDeliveryPlan", &p).unwrap();
            assert_eq!(r["ok"], false);
            assert!(r["result"].get("writes").is_none());
        }
    }

    #[test]
    fn follow_up_observes_once_and_never_resubmits() {
        assert_eq!(follow_up(&json!({ "attempt": 0, "text": "ask", "entersSent": 0 })).unwrap(), json!({ "action": "check", "delayMs": 150 }));
        for before in ["", "ask", "> ask", "working"] {
            assert_eq!(follow_up(&json!({ "attempt": 1, "text": "ask", "entersSent": 0, "beforeCursor": before })).unwrap(), json!({ "action": "done", "delayMs": 0 }));
        }
        assert_eq!(follow_up(&json!({ "attempt": 0, "text": "ask", "entersSent": 1 })).unwrap(), json!({ "action": "done", "delayMs": 0 }));
        for p in [json!({ "attempt": -1, "text": "ask", "entersSent": 0 }), json!({ "attempt": 0, "text": "ask", "entersSent": 0.5 }), json!({ "attempt": 0, "text": "ask", "entersSent": 0, "beforeCursor": [] })] {
            assert_eq!(handle("promptSubmitFollowUp", &p).unwrap()["ok"], false);
        }
    }

    #[test]
    fn wire_results_and_unrelated_route() {
        assert!(handle("unknown", &json!({})).is_none());
        let planned = handle("promptDeliveryPlan", &json!({ "stage": "full", "text": "hello", "bracketed": true })).unwrap();
        assert_eq!(planned["ok"], true);
        for w in planned["result"]["writes"].as_array().unwrap() { assert!(w["data"].is_string() && w["delayMs"].as_f64().unwrap() >= 0.0); }
        let observed = handle("promptSubmitFollowUp", &json!({ "attempt": 1, "text": "hello", "entersSent": 0 })).unwrap();
        assert!(["check", "enter", "done"].contains(&observed["result"]["action"].as_str().unwrap()));
    }
}
