//! Typed mention/attachment segments to one prompt (serialize.cjs). Names stay names: the CLI resolves them.
use crate::reply;
use serde_json::{Value, json};

pub const MAX_BYTES: usize = 512 * 1024;

fn string<'a>(v: Option<&'a Value>, name: &str, max: usize) -> Result<&'a str, String> {
    v.and_then(Value::as_str).filter(|s| s.len() <= max && !s.contains('\0')).ok_or_else(|| format!("Invalid {name}"))
}
fn mention(v: Option<&Value>) -> Result<&str, String> {
    let s = string(v, "mention name", 4096)?;
    if crate::jtrim(s).is_empty() || s.chars().any(|c| (c as u32) < 0x20 || c == '\x7f') { return Err("Invalid mention name".into()); }
    Ok(s)
}
// Double-quoted attributes do not need &apos;; the renderer decodes quot/lt/gt/amp.
fn xml(s: &str) -> String { s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;") }
fn shell_path(s: &str) -> String { format!("'{}'", s.replace('\'', "'\\''")) }

pub fn serialize(p: &Value) -> Result<Value, String> {
    let segments = p.get("segments").and_then(Value::as_array).filter(|s| p.is_object() && s.len() <= 1024).ok_or("Invalid prompt segments")?;
    if crate::jtrim(string(p.get("workspaceId"), "workspace", 256)?).is_empty() { return Err("Invalid workspace".into()); }
    let (mut delivery, mut content, mut prompt) = (vec![], vec![], String::new());
    fn append(text: String, delivery: &mut Vec<Value>, content: &mut Vec<Value>, prompt: &mut String) {
        delivery.push(json!({ "kind": "text", "text": text }));
        content.push(json!({ "kind": "text", "text": text }));
        prompt.push_str(&text);
    }
    for segment in segments {
        if !segment.is_object() { return Err("Invalid prompt segment".into()); }
        match segment.get("kind").and_then(Value::as_str) {
            Some("text") => append(string(segment.get("text"), "text", MAX_BYTES)?.to_string(), &mut delivery, &mut content, &mut prompt),
            Some("quote") => {
                let text = string(segment.get("text"), "quote", MAX_BYTES)?.replace("\r\n", "\n").replace('\r', "\n");
                append(text.split('\n').map(|l| if l.is_empty() { ">".to_string() } else { format!("> {l}") }).collect::<Vec<_>>().join("\n"), &mut delivery, &mut content, &mut prompt);
            }
            // Own (owner report 58, 2026-11-19): a linked portal or any other linked item (`orkestri list` "links") by its name;
            // a linked group (BUGS #61) as a group, which `ask`/`see` reach as a whole.
            Some(kind @ ("agent" | "note" | "portal" | "item" | "group")) => {
                let target = mention(segment.get("name"))?;
                append(format!("<orkestri-canvas-{kind} name=\"{}\" />", xml(target)), &mut delivery, &mut content, &mut prompt);
            }
            // Own (owner request 2026-11-19): "Nova Nota" / "Novo Portal" of the composer's `@` ask the terminal's agent to make
            // them, through the commands it has.
            Some(kind @ ("newNote" | "newPortal")) => {
                append(format!("<orkestri-{} />", if kind == "newNote" { "new-note" } else { "new-portal" }), &mut delivery, &mut content, &mut prompt);
            }
            Some("maestro") => { append("<orkestri-maestro />".into(), &mut delivery, &mut content, &mut prompt); }
            Some(kind @ ("image" | "file")) => {
                let file = string(segment.get("path"), "attachment path", 32768)?;
                if file.is_empty() || file.contains(['\r', '\n', '\x1b']) { return Err("Invalid attachment path".into()); }
                let rendered = shell_path(file);
                prompt.push_str(&rendered);
                content.push(json!({ "kind": kind, "path": file }));
                delivery.push(if kind == "image" { json!({ "kind": "image", "path": file }) } else { json!({ "kind": "text", "text": rendered }) });
            }
            Some("workspaceFile") => {
                let file = string(segment.get("path"), "workspace path", 32768)?;
                if file.is_empty() || file.contains(['\r', '\n', '\x1b']) { return Err("Invalid workspace path".into()); }
                append(shell_path(file), &mut delivery, &mut content, &mut prompt);
            }
            other => return Err(format!("Unsupported prompt segment: {}", other.map_or_else(|| segment.get("kind").map_or("undefined".into(), |v| v.to_string()), str::to_string))),
        }
    }
    // Own (owner request 2026-11-19, bug 51): the tags alone. What each means and the commands that serve it are in the
    // `orkestri` skill installed for the agents, read once, not repeated in every message.
    let result = json!({ "prompt": prompt, "segments": delivery, "contentSegments": content });
    // Prompt exists in all three views; leave room inside the core's 1 MiB frame.
    if prompt.len() > MAX_BYTES || result.to_string().len() > 900_000 { return Err("Prompt too large".into()); }
    Ok(result)
}

pub fn handle(ty: &str, p: &Value) -> Option<Value> {
    (ty == "serializePrompt").then(|| match serialize(p) { Ok(v) => reply(true, v), Err(e) => reply(false, json!({ "error": e, "reason": "invalidInput" })) })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(segments: Value) -> Value { serialize(&json!({ "workspaceId": "workspace", "segments": segments })).unwrap() }
    fn joined(s: &Value) -> String { s["segments"].as_array().unwrap().iter().map(|x| x["text"].as_str().unwrap_or("")).collect() }

    #[test]
    fn typed_references_survive_with_instructions_once_and_literal_at_stays() {
        let s = run(json!([{ "kind": "text", "text": "Peça a " }, { "kind": "agent", "name": "Claude Code" }, { "kind": "text", "text": " ler " }, { "kind": "note", "name": "Teste" }, { "kind": "text", "text": " e consultar " }, { "kind": "agent", "name": "Codex" }]));
        let p = s["prompt"].as_str().unwrap();
        assert!(p.starts_with("Peça a <orkestri-canvas-agent name=\"Claude Code\" /> ler <orkestri-canvas-note name=\"Teste\" /> e consultar <orkestri-canvas-agent name=\"Codex\" />"));
        // Bug 51 (owner, 2026-11-19): the tags alone; their meaning is in the agents' skill, not in every message.
        assert_eq!(p, "Peça a <orkestri-canvas-agent name=\"Claude Code\" /> ler <orkestri-canvas-note name=\"Teste\" /> e consultar <orkestri-canvas-agent name=\"Codex\" />");
        assert!(crate::skills::skills("orkestri").unwrap()[0].1.contains("is note X (use `note read`"));
        assert!(!p.contains('\n'), "one line: no multi-line paste for a one-line message (bug 50)");
        // BUGS #61: a linked group is mentioned as a group, by its own name.
        assert_eq!(run(json!([{ "kind": "group", "name": "Equipe 🚀" }]))["prompt"], "<orkestri-canvas-group name=\"Equipe 🚀\" />");
        let made = run(json!([{ "kind": "text", "text": "Anote: " }, { "kind": "newNote" }, { "kind": "text", "text": " " }, { "kind": "newPortal" }]));
        let m = made["prompt"].as_str().unwrap();
        assert_eq!(m, "Anote: <orkestri-new-note /> <orkestri-new-portal />");
        assert_eq!(joined(&s), p);
        assert_eq!(s["contentSegments"], s["segments"]);
        let t = json!([{ "kind": "text", "text": "email@host e @literal" }]);
        assert_eq!(run(t.clone()), json!({ "prompt": "email@host e @literal", "segments": t, "contentSegments": t }));
    }

    #[test]
    fn names_keep_unicode_and_escape_attributes() {
        let s = run(json!([{ "kind": "agent", "name": "Cairn \"ação\" <tag> & O'Brien" }, { "kind": "note", "name": "Mesma nota" }, { "kind": "note", "name": "Mesma nota" }]));
        let p = s["prompt"].as_str().unwrap();
        assert!(p.contains("name=\"Cairn &quot;ação&quot; &lt;tag&gt; &amp; O'Brien\""));
        assert_eq!(p.matches("name=\"Mesma nota\"").count(), 2);
        assert!(!p.contains("terminalId"));
    }

    #[test]
    fn images_and_files_keep_paths_and_order() {
        let (file, image) = ("C:\\owned folder\\it's.txt", "C:\\owned folder\\image.png");
        let s = run(json!([{ "kind": "text", "text": "Veja " }, { "kind": "image", "path": image }, { "kind": "text", "text": " e " }, { "kind": "file", "path": file }]));
        assert_eq!(s["segments"], json!([{ "kind": "text", "text": "Veja " }, { "kind": "image", "path": image }, { "kind": "text", "text": " e " }, { "kind": "text", "text": "'C:\\owned folder\\it'\\''s.txt'" }]));
        assert_eq!(s["contentSegments"], json!([{ "kind": "text", "text": "Veja " }, { "kind": "image", "path": image }, { "kind": "text", "text": " e " }, { "kind": "file", "path": file }]));
        assert!(s["prompt"].as_str().unwrap().contains("'C:\\owned folder\\image.png'"));
        assert!(!s["prompt"].as_str().unwrap().contains("[Orkestri]"));
    }

    #[test]
    fn quotes_workspace_files_and_maestro() {
        let s = run(json!([{ "kind": "quote", "text": " first\n\nlast " }, { "kind": "text", "text": "\n" }, { "kind": "workspaceFile", "path": "src/a b.cjs" }, { "kind": "maestro" }]));
        let p = s["prompt"].as_str().unwrap();
        assert!(p.starts_with(">  first\n>\n> last \n'src/a b.cjs'<orkestri-maestro />"));
        assert!(!p.to_lowercase().contains(&crate::old_name()));
    }

    #[test]
    fn malformed_or_oversized_fails_without_partial_output() {
        for segments in [json!([{ "kind": "agent", "name": "" }]), json!([{ "kind": "note", "name": "bad\nname" }]), json!([{ "kind": "other", "name": "hidden" }]), json!([null]),
            json!([{ "kind": "image", "path": "" }]), json!([{ "kind": "file", "path": "x\0y" }]), json!([{ "kind": "text", "text": 22 }]), json!([{ "kind": "text", "text": "x".repeat(MAX_BYTES + 1) }])] {
            let r = handle("serializePrompt", &json!({ "workspaceId": "w", "segments": segments })).unwrap();
            assert_eq!(r["ok"], false);
            assert!(r["result"].get("prompt").is_none());
        }
        assert!(handle("other", &json!({})).is_none());
        assert_eq!(handle("serializePrompt", &json!({ "workspaceId": "w", "segments": null })).unwrap()["ok"], false);
        assert_eq!(handle("serializePrompt", &json!({ "workspaceId": "", "segments": [] })).unwrap()["ok"], false);
        assert_eq!(handle("serializePrompt", &json!({ "workspaceId": "w", "segments": [{ "kind": "text", "text": "\t".repeat(180000) }] })).unwrap()["ok"], false);
    }

    // names.test.cjs: the own name, escaped as before; an old saved reference passes through untouched.
    #[test]
    fn own_name_and_old_references_untouched() {
        let s = run(json!([{ "kind": "agent", "name": "Cairn \"ação\" <tag> & O'Brien" }, { "kind": "text", "text": " e " }, { "kind": "note", "name": "Teste" }, { "kind": "maestro" }]));
        let p = s["prompt"].as_str().unwrap();
        assert!(p.starts_with("<orkestri-canvas-agent name=\"Cairn &quot;ação&quot; &lt;tag&gt; &amp; O'Brien\" /> e <orkestri-canvas-note name=\"Teste\" /><orkestri-maestro />"));
        assert!(!p.to_lowercase().contains(&crate::old_name()));
        let old = &format!("Veja <{o}-canvas-agent name=\"Codex\" /> e <{o}-maestro />", o = crate::old_name());
        assert_eq!(run(json!([{ "kind": "text", "text": old }])), json!({ "prompt": old, "segments": [{ "kind": "text", "text": old }], "contentSegments": [{ "kind": "text", "text": old }] }));
    }
}
