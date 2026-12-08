//! Port of desktop/chat.cjs: the chat of a terminal, another face of the SAME terminal and agent. A message of the
//! person is kept and typed into that terminal. Own (owner request 2026-11-20, BUGS #103): for Claude Code and Codex
//! the chat reads the agent's own transcript (transcript.rs, `chat_heard`) and the message is typed as it is; any
//! other program gets it as a framed prompt and answers with `orkestri say` (the core calls `chat_say`), which every
//! agent may still use. One file per terminal: workspaces/<id>/terminals/<terminal id>.chat.json { threads: { "<index>": [...] } }.
use crate::*;
use crate::transcript::Heard;
use ork_store::owned_path;

/// The seven topics of a terminal, in the order of the dots in its foot.
pub const THREADS: [&str; 7] = ["blue", "purple", "pink", "red", "orange", "yellow", "green"];
const MAX_TEXT: usize = 100000;
const MAX_MESSAGES: usize = 2000;

/// What the chat knows of one terminal between calls: the topic the last message went to, whether an answer is awaited.
#[derive(Clone, Default)]
pub struct State {
    thread: usize,
    working: bool,
    progress: Option<String>,
    /// The agent's own transcript is read: a message is typed as it is.
    native: bool,
    /// Messages of the chat typed into the terminal and not seen in its transcript yet (they are kept already).
    sent: Vec<String>,
}

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri chat", code, detail)
}

/// What is typed into the terminal for one message of the person, when the agent's transcript is not read.
pub fn frame(thread: &str, text: &str) -> String {
    ["---", "Below is a message from the user through Orkestri Chat.", "Reply only by running: orkestri say \"your answer\"", "What you print in this terminal is not shown in the chat.",
        &format!("thread: {thread}"), "---", "", text].join("\n")
}
/// The same on one line, for a terminal that takes no pasted block (a plain shell).
pub fn line(thread: &str, text: &str) -> String {
    format!("Message from the user through Orkestri Chat, thread: {thread}. Reply only by running orkestri say \"your answer\". Message: {}", one_line(text))
}
/// `text.replace(/\s*[\r\n]+\s*/g, ' ')`.
pub(crate) fn one_line(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' || c == '\n' {
            while out.ends_with(char::is_whitespace) {
                out.pop();
            }
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

impl Inner {
    fn chat_terminal(&mut self, workspace_id: &str, terminal_id: &str) -> R<Value> {
        let workspace = self.ws.get(workspace_id)?["workspace"].clone();
        nodes(&workspace).iter().map(|n| &n["content"]["terminal"]["_0"]).find(|t| t["id"] == terminal_id).cloned().ok_or_else(|| fail("unknown-terminal", terminal_id))
    }
    fn active_of(terminal: &Value) -> usize {
        terminal["activeChatThread"].as_f64().filter(|x| x.fract() == 0.0 && *x >= 0.0 && *x < THREADS.len() as f64).map_or(0, |x| x as usize)
    }
    fn chat_file(&self, workspace_id: &str, terminal_id: &str) -> R<PathBuf> {
        if terminal_id.is_empty() || terminal_id.len() > 100 || !terminal_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(fail("unknown-terminal", terminal_id));
        }
        owned_path(&self.root.root, &["workspaces", workspace_id, "terminals", &format!("{terminal_id}.chat.json")])
    }
    fn chat_load(&self, workspace_id: &str, terminal_id: &str) -> R<Value> {
        match std::fs::read(self.chat_file(workspace_id, terminal_id)?) {
            Ok(b) => Ok(serde_json::from_slice::<Value>(&b).ok().filter(|v| v["threads"].is_object()).unwrap_or(json!({ "threads": {} }))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({ "threads": {} })),
            Err(e) => Err(e.into()),
        }
    }
    fn chat_save(&mut self, workspace_id: &str, terminal_id: &str, stored: &Value) -> R<()> {
        let (file, id) = (self.chat_file(workspace_id, terminal_id)?, self.t.id());
        save_json(&file, stored, &id)
    }
    fn chat_append(&mut self, workspace_id: &str, terminal_id: &str, thread: usize, role: &str, text: &str) -> R<Value> {
        Ok(self.chat_append_all(workspace_id, terminal_id, &[(thread, role, text.to_owned(), Value::Null)])?.remove(0))
    }
    /// Messages kept in one write of the file.
    /// `extra`: fields of the message beyond its own (a tool's `toolId` and `output`).
    fn chat_append_all(&mut self, workspace_id: &str, terminal_id: &str, new: &[(usize, &str, String, Value)]) -> R<Vec<Value>> {
        let mut stored = self.chat_load(workspace_id, terminal_id)?;
        let mut kept = vec![];
        for (thread, role, text, extra) in new {
            let mut message = json!({ "id": self.t.id(), "role": role, "text": text, "at": self.now() });
            if let (Some(m), Some(e)) = (message.as_object_mut(), extra.as_object()) {
                m.extend(e.clone());
            }
            let messages = list(&mut stored["threads"], &thread.to_string());
            messages.push(message.clone());
            if messages.len() > MAX_MESSAGES {
                messages.drain(..messages.len() - MAX_MESSAGES);
            }
            kept.push(message);
        }
        self.chat_save(workspace_id, terminal_id, &stored)?;
        Ok(kept)
    }
    fn chat_told(&self, terminal_id: &str) {
        self.emit("chat.onChanged", json!({ "terminalId": terminal_id }));
    }

    /// The topic the card shows now: its messages, and whether an answer is awaited.
    pub(crate) fn chat_read(&mut self, workspace_id: &str, terminal_id: &str) -> R<Value> {
        let thread = Self::active_of(&self.chat_terminal(workspace_id, terminal_id)?);
        let at = self.chats.get(terminal_id).cloned();
        let waiting = at.as_ref().is_some_and(|a| a.thread == thread && a.working);
        let stored = self.chat_load(workspace_id, terminal_id)?;
        let filled: Vec<bool> = (0..THREADS.len()).map(|i| stored["threads"][i.to_string()].as_array().is_some_and(|m| !m.is_empty())).collect();
        let messages = stored["threads"].get(thread.to_string()).cloned().unwrap_or(json!([]));
        Ok(json!({ "thread": thread, "messages": messages, "working": waiting, "progress": if waiting { at.unwrap().progress.map_or(Value::Null, Value::from) } else { Value::Null }, "filled": filled }))
    }

    /// "Limpar Tópico…" (one topic) and "Limpar Histórico do Chat…" (`thread` null: all seven).
    pub(crate) fn chat_clear(&mut self, workspace_id: &str, terminal_id: &str, thread: &Value) -> R<Value> {
        self.chat_terminal(workspace_id, terminal_id)?;
        let index = match thread {
            Value::Null => None,
            t => Some(t.as_f64().filter(|x| x.fract() == 0.0 && *x >= 0.0 && *x < THREADS.len() as f64).ok_or_else(|| fail("unknown-thread", crate::ipc::js_text(t)))? as usize),
        };
        let mut stored = self.chat_load(workspace_id, terminal_id)?;
        match index {
            None => stored["threads"] = json!({}),
            Some(i) => { stored["threads"].as_object_mut().unwrap().shift_remove(&i.to_string()); }
        }
        self.chat_save(workspace_id, terminal_id, &stored)?;
        if let Some(a) = self.chats.get_mut(terminal_id).filter(|a| index.is_none_or(|i| a.thread == i)) {
            (a.working, a.progress) = (false, None); // no answer is awaited for what was cleared
        }
        self.chat_told(terminal_id);
        Ok(json!(true))
    }

    /// A message of the person: kept, then typed into the same terminal. A message that could not be delivered is not kept.
    pub(crate) fn chat_send(&mut self, workspace_id: &str, terminal_id: &str, text: &str) -> R<Value> {
        let thread = Self::active_of(&self.chat_terminal(workspace_id, terminal_id)?);
        if text.trim().is_empty() {
            return Err(fail("empty-message", ""));
        }
        let message = self.chat_append(workspace_id, terminal_id, thread, "user", text)?;
        let native = self.chats.get(terminal_id).is_some_and(|a| a.native);
        let prompt = match (native, (self.o.bracketed)(terminal_id)) {
            (true, true) => text.to_owned(),
            (true, false) => one_line(text),
            (false, true) => frame(THREADS[thread], text),
            (false, false) => line(THREADS[thread], text),
        };
        if let Err(e) = (self.o.deliver)(terminal_id, &prompt) {
            let mut stored = self.chat_load(workspace_id, terminal_id)?;
            list(&mut stored["threads"], &thread.to_string()).retain(|m| m["id"] != message["id"]);
            self.chat_save(workspace_id, terminal_id, &stored)?;
            return Err(foreign(e));
        }
        // Own (owner request 2026-11-24): the agent starts another conversation: so does the topic.
        if matches!(text.trim(), "/clear" | "/new") {
            let mut stored = self.chat_load(workspace_id, terminal_id)?;
            if let Some(threads) = stored["threads"].as_object_mut() {
                threads.shift_remove(&thread.to_string());
            }
            self.chat_save(workspace_id, terminal_id, &stored)?;
            let at = self.chats.entry(terminal_id.into()).or_default();
            (at.thread, at.working, at.progress) = (thread, false, None);
            at.sent.clear();
            self.chat_told(terminal_id);
            return Ok(json!({ "id": message["id"] }));
        }
        let at = self.chats.entry(terminal_id.into()).or_default();
        (at.thread, at.working, at.progress) = (thread, true, None);
        if native {
            at.sent.push(text.into());
            at.sent.drain(..at.sent.len().saturating_sub(20));
        }
        self.chat_told(terminal_id);
        Ok(json!({ "id": message["id"] }))
    }

    /// What the agent's own transcript said since the last look (transcript.rs); `native` says whether such a transcript
    /// is read for this terminal. The agent's words go to the topic the last message went to; the person's words that
    /// came from the chat are kept already, those typed in the terminal itself go to the topic shown.
    pub fn chat_heard(&mut self, workspace_id: &str, terminal_id: &str, native: bool, heard: Vec<Heard>) -> R<()> {
        let shown = Self::active_of(&self.chat_terminal(workspace_id, terminal_id)?);
        let mut at = self.chats.remove(terminal_id).unwrap_or(State { thread: shown, ..State::default() });
        at.native = native;
        let (mut new, mut replay, mut outputs): (Vec<(usize, &str, String, Value)>, bool, Vec<(String, String)>) = (vec![], false, vec![]);
        let mut began: Option<(String, usize)> = None;
        for said in heard {
            match said {
                Heard::Person(text) => {
                    match at.sent.iter().position(|s| one_line(s).trim() == one_line(&text).trim()) {
                        Some(i) => { at.sent.drain(..=i); }
                        None => { at.thread = shown; new.push((shown, "user", text, Value::Null)); }
                    }
                    (at.working, at.progress) = (true, None);
                }
                Heard::Agent(text) => { new.push((at.thread, "agent", text, Value::Null)); at.progress = None; }
                // Own (owner request 2026-11-27, BUGS #356): tool calls are kept with what they gave back, folded in the chat.
                Heard::Tool { id, title } => new.push((at.thread, "tool", title, json!({ "toolId": id }))),
                Heard::Output { id, text } => match new.iter_mut().rev().find(|m| m.1 == "tool" && m.3["toolId"] == id.as_str()) {
                    Some(m) => m.3["output"] = text.into(),
                    None => outputs.push((id, text)),
                },
                Heard::Doing(line) => (at.working, at.progress) = (true, Some(line)),
                Heard::Done => (at.working, at.progress) = (false, None),
                // Own (owner report 2026-11-28, BUGS #388: "tem msg que some"): a transcript read again from its start
                // (another session file: compacted, resumed, the agent found again) keeps the chat as it is; what it says
                // that the chat already holds is not kept twice.
                Heard::Tokens(_) | Heard::Task { .. } | Heard::Finished { .. } => {}
                Heard::Cleared(session) => {
                    replay = true;
                    at.sent.clear();
                    (at.working, at.progress) = (false, None);
                    began = Some((session, at.thread));
                }
            }
        }
        self.chats.insert(terminal_id.into(), at);
        // Own (owner report 2026-12-08, BUGS #517: "dou /clear [no terminal] e abro o simples e não tá limpo"): the file
        // keeps which conversation it holds; another one (/clear, /new typed in the terminal) empties the topic the agent
        // talked in, as a /clear sent from the chat does.
        if let Some((session, thread)) = began {
            let mut stored = self.chat_load(workspace_id, terminal_id)?;
            if stored["session"] != session.as_str() {
                if stored["session"].is_string() && let Some(threads) = stored["threads"].as_object_mut() {
                    threads.shift_remove(&thread.to_string());
                }
                stored["session"] = session.into();
                self.chat_save(workspace_id, terminal_id, &stored)?;
            }
        }
        if replay {
            let stored = self.chat_load(workspace_id, terminal_id)?;
            let held = |m: &Value| stored["threads"].as_object().into_iter().flat_map(|t| t.values()).filter_map(Value::as_array).flatten()
                .any(|k| if m["toolId"].is_string() { k["toolId"] == m["toolId"] } else { k["role"] == m["role"] && k["text"] == m["text"] });
            new.retain(|(_, role, text, extra)| !held(&json!({ "role": role, "text": text, "toolId": extra["toolId"] })));
        }
        if !outputs.is_empty() {
            let mut stored = self.chat_load(workspace_id, terminal_id)?;
            let mut found = false;
            for message in stored["threads"].as_object_mut().into_iter().flat_map(|t| t.values_mut()).filter_map(Value::as_array_mut).flatten() {
                if let Some((_, text)) = outputs.iter().find(|(id, _)| message["toolId"] == id.as_str()) {
                    message["output"] = text.clone().into();
                    found = true;
                }
            }
            if found {
                self.chat_save(workspace_id, terminal_id, &stored)?;
            }
        }
        if !new.is_empty() {
            self.chat_append_all(workspace_id, terminal_id, &new)?;
        }
        self.chat_told(terminal_id);
        Ok(())
    }

    /// Whether a message of the person to that terminal still waits for its answer (for the activity signal).
    pub fn chat_awaits(&self, terminal_id: &str) -> bool {
        self.chats.get(terminal_id).is_some_and(|a| a.working)
    }

    /// `orkestri say` run in a terminal: the answer of the agent to the topic the last message went to (the topic shown,
    /// when nothing was sent yet). With `progress` it is only the line that says what the agent is doing.
    pub fn chat_say(&mut self, workspace_id: &str, terminal_id: &str, text: &Value, progress: bool, thread: Option<&str>) -> R<Value> {
        let terminal = self.chat_terminal(workspace_id, terminal_id)?;
        let text = text.as_str().filter(|t| !t.trim().is_empty() && utf16(t) <= MAX_TEXT).ok_or_else(|| fail("invalid-text", ""))?;
        let named = match thread {
            None => None,
            Some(t) => Some(THREADS.iter().position(|x| *x == t).ok_or_else(|| fail("unknown-thread", t))?),
        };
        let index = named.or_else(|| self.chats.get(terminal_id).map(|a| a.thread)).unwrap_or_else(|| Self::active_of(&terminal));
        if !progress {
            self.chat_append(workspace_id, terminal_id, index, "agent", text)?;
        }
        let at = self.chats.entry(terminal_id.into()).or_default();
        (at.thread, at.working, at.progress) = (index, progress, progress.then(|| text.trim().into()));
        self.chat_told(terminal_id);
        Ok(json!({ "thread": THREADS[index] }))
    }

    /// `orkestri recall <thread> --turns N`: the last messages of a topic, oldest first.
    pub fn chat_recall(&mut self, workspace_id: &str, terminal_id: &str, thread: &str, turns: Option<i64>) -> R<Value> {
        self.chat_terminal(workspace_id, terminal_id)?;
        let index = THREADS.iter().position(|x| *x == thread).ok_or_else(|| fail("unknown-thread", thread))?;
        let count = turns.filter(|t| *t > 0).map_or(5, |t| t.min(50)) as usize;
        let messages: Vec<Value> = self.chat_load(workspace_id, terminal_id)?["threads"][index.to_string()].as_array().into_iter().flatten().filter(|m| m["role"] != "tool").cloned().collect();
        Ok(messages[messages.len().saturating_sub(count * 2)..].to_vec().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    type Typed = Arc<Mutex<Vec<(String, String)>>>;
    fn world(fail_with: Option<&'static str>) -> (Tmp, Inner, Typed, Receiver<(String, Value)>) {
        let tmp = Tmp::new("ork-chat-");
        let mut n = 0;
        let mut o = options("x");
        o.new_id = Box::new(move || { n += 1; format!("M{n}") });
        let typed: Typed = Default::default();
        let t = typed.clone();
        o.bracketed = Box::new(|_| true);
        o.deliver = Box::new(move |id, prompt| match fail_with { Some(e) => Err(e.into()), None => { t.lock().unwrap().push((id.into(), prompt.into())); Ok(()) } });
        let (mut i, rx) = open(&tmp, o);
        i.ws.new_id = Box::new(|| "W".into());
        create_workspace(&mut i, "");
        seed(&mut i, "W", |d| d["nodes"] = json!([{ "id": "n1", "content": { "terminal": { "_0": { "id": "t-1", "activeChatThread": 0 } } } }, { "id": "n2", "content": { "stickyNote": { "_0": {} } } }]));
        let clock = std::sync::atomic::AtomicUsize::new(0);
        i.t.now = Box::new(move || format!("T{}", clock.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1));
        (tmp, i, typed, rx)
    }
    fn thread(i: &mut Inner, n: i64) {
        seed(i, "W", |d| d["nodes"][0]["content"]["terminal"]["_0"]["activeChatThread"] = n.into());
    }
    fn file(tmp: &Tmp) -> PathBuf {
        tmp.join("data/workspaces/W/terminals/t-1.chat.json")
    }
    fn say(i: &mut Inner, text: &str, progress: bool, thread: Option<&str>) -> R<Value> {
        i.chat_say("W", "t-1", &json!(text), progress, thread)
    }

    #[test]
    fn a_message_is_kept_and_typed_into_the_same_terminal_as_a_framed_prompt_and_the_page_is_told() {
        let (tmp, mut i, typed, rx) = world(None);
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"])), json!({ "thread": 0, "messages": [], "working": false, "progress": null, "filled": [false, false, false, false, false, false, false] }));
        assert_eq!(ok(&mut i, "chat.send", json!(["W", "t-1", "oi"])), json!({ "id": "M1" }));
        assert_eq!(*typed.lock().unwrap(), [("t-1".to_string(), frame("blue", "oi"))]);
        assert!(typed.lock().unwrap()[0].1.starts_with("---\nBelow is a message from the user through Orkestri Chat.\nReply only by running: orkestri say \"your answer\"\n") && typed.lock().unwrap()[0].1.ends_with("\nthread: blue\n---\n\noi"));
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"])), json!({ "thread": 0, "messages": [{ "id": "M1", "role": "user", "text": "oi", "at": "T1" }], "working": true, "progress": null, "filled": [true, false, false, false, false, false, false] }));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [("chat.onChanged".to_string(), json!({ "terminalId": "t-1" }))]);
        assert_eq!(json_of(file(&tmp)), json!({ "threads": { "0": [{ "id": "M1", "role": "user", "text": "oi", "at": "T1" }] } }));
    }

    #[test]
    fn the_agent_answers_with_say_the_answer_is_kept_in_the_topic_of_the_last_message_and_the_wait_ends_progress_only_names_what_it_does() {
        let (_t, mut i, _, rx) = world(None);
        ok(&mut i, "chat.send", json!(["W", "t-1", "oi"]));
        assert_eq!(say(&mut i, "lendo", true, None).unwrap(), json!({ "thread": "blue" }));
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["progress"], "lendo");
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["messages"].as_array().unwrap().len(), 1, "progress is no message");
        say(&mut i, "Oi! Em que posso ajudar?", false, None).unwrap();
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"])), json!({ "thread": 0, "working": false, "progress": null, "filled": [true, false, false, false, false, false, false],
            "messages": [{ "id": "M1", "role": "user", "text": "oi", "at": "T1" }, { "id": "M3", "role": "agent", "text": "Oi! Em que posso ajudar?", "at": "T2" }] }));
        assert_eq!(rx.try_iter().count(), 3);
    }

    #[test]
    fn each_topic_is_a_conversation_of_its_own() {
        let (_t, mut i, typed, _) = world(None);
        ok(&mut i, "chat.send", json!(["W", "t-1", "no azul"]));
        thread(&mut i, 1);
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"])), json!({ "thread": 1, "messages": [], "working": false, "progress": null, "filled": [true, false, false, false, false, false, false] }));
        say(&mut i, "resposta ao azul", false, None).unwrap();
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["messages"], json!([]), "the purple topic stays empty");
        ok(&mut i, "chat.send", json!(["W", "t-1", "no roxo"]));
        assert!(typed.lock().unwrap()[1].1.contains("\nthread: purple\n"));
        say(&mut i, "dito ao verde", false, Some("green")).unwrap();
        thread(&mut i, 0);
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["messages"].as_array().unwrap().iter().map(|m| json!([m["role"], m["text"]])).collect::<Vec<_>>(), [json!(["user", "no azul"]), json!(["agent", "resposta ao azul"])]);
        assert_eq!(i.chat_recall("W", "t-1", "purple", None).unwrap().as_array().unwrap().iter().map(|m| m["text"].clone()).collect::<Vec<_>>(), [json!("no roxo")]);
        assert_eq!(i.chat_recall("W", "t-1", "green", Some(1)).unwrap().as_array().unwrap().iter().map(|m| m["text"].clone()).collect::<Vec<_>>(), [json!("dito ao verde")]);
        assert_eq!(i.chat_recall("W", "t-1", "teal", None).unwrap_err().code, "unknown-thread");
        assert_eq!(say(&mut i, "x", false, Some("teal")).unwrap_err().code, "unknown-thread");
    }

    #[test]
    fn a_message_that_could_not_be_delivered_is_not_kept_and_nothing_is_told_an_empty_one_and_an_unknown_terminal_are_refused() {
        let (_t, mut i, _, rx) = world(Some("terminal-not-running"));
        assert_eq!(refused(call(&mut i, "chat.send", json!(["W", "t-1", "oi"]))), "terminal-not-running");
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"])), json!({ "thread": 0, "messages": [], "working": false, "progress": null, "filled": [false, false, false, false, false, false, false] }));
        assert_eq!(rx.try_iter().count(), 0);
        assert_eq!(refused(call(&mut i, "chat.send", json!(["W", "t-1", "   "]))), "empty-message");
        assert_eq!(refused(call(&mut i, "chat.send", json!(["W", "nope", "oi"]))), "unknown-terminal");
        assert_eq!(refused(call(&mut i, "chat.read", json!(["X", "t-1"]))), "unknown-workspace");
        assert_eq!(say(&mut i, "", false, None).unwrap_err().code, "invalid-text");
        assert_eq!(i.chat_say("W", "n2", &json!("x"), false, None).unwrap_err().code, "unknown-terminal");
    }

    #[test]
    fn the_conversation_is_found_again_by_a_new_chat_on_the_same_data_and_a_damaged_file_reads_as_an_empty_conversation() {
        let (tmp, mut i, _, _) = world(None);
        ok(&mut i, "chat.send", json!(["W", "t-1", "antes"]));
        say(&mut i, "depois", false, None).unwrap();
        i.chats.clear(); // a new chat: nothing awaited after a restart
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["messages"].as_array().unwrap().iter().map(|m| m["text"].clone()).collect::<Vec<_>>(), [json!("antes"), json!("depois")]);
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["working"], false);
        write(file(&tmp), "{ half");
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["messages"], json!([]));
    }

    #[test]
    fn a_terminal_that_takes_no_pasted_block_gets_the_message_on_one_line() {
        let (_t, mut i, typed, _) = world(None);
        i.o.bracketed = Box::new(|_| false);
        ok(&mut i, "chat.send", json!(["W", "t-1", "primeira linha\r\n  segunda linha"]));
        let sent = typed.lock().unwrap()[0].1.clone();
        assert_eq!(sent, "Message from the user through Orkestri Chat, thread: blue. Reply only by running orkestri say \"your answer\". Message: primeira linha segunda linha");
        assert!(!sent[..sent.find("Message: ").unwrap()].chars().any(|c| "\r\n|&<>()^%".contains(c)));
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["messages"][0]["text"], "primeira linha\r\n  segunda linha");
    }

    // BUGS #103: a terminal whose agent's transcript is read gets the message as it is, and the chat shows what the
    // transcript says: the person's words once, the agent's words, what it is doing, the end of its turn.
    #[test]
    fn with_the_agents_transcript_read_a_message_is_typed_as_it_is_and_the_chat_shows_what_the_agent_says() {
        let (_t, mut i, typed, rx) = world(None);
        i.chat_heard("W", "t-1", true, vec![]).unwrap();
        ok(&mut i, "chat.send", json!(["W", "t-1", "fix the build"]));
        assert_eq!(typed.lock().unwrap()[0].1, "fix the build", "no frame, no say instructions");
        i.chat_heard("W", "t-1", true, vec![Heard::Person("fix the build".into()), Heard::Doing("Bash cargo build".into())]).unwrap();
        let r = ok(&mut i, "chat.read", json!(["W", "t-1"]));
        assert_eq!((r["messages"].as_array().unwrap().len(), &r["working"], &r["progress"]), (1, &json!(true), &json!("Bash cargo build")), "the message came back once");
        i.chat_heard("W", "t-1", true, vec![Heard::Agent("It builds.".into()), Heard::Done]).unwrap();
        let texts = |i: &mut Inner| ok(i, "chat.read", json!(["W", "t-1"]))["messages"].as_array().unwrap().iter().map(|m| json!([m["role"], m["text"]])).collect::<Vec<_>>();
        assert_eq!(texts(&mut i), [json!(["user", "fix the build"]), json!(["agent", "It builds."])]);
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["working"], false);
        // Typed in the terminal itself: it goes to the topic shown, with what the agent answers.
        thread(&mut i, 3);
        i.chat_heard("W", "t-1", true, vec![Heard::Person("and the tests?".into()), Heard::Agent("They pass.".into())]).unwrap();
        assert_eq!(texts(&mut i), [json!(["user", "and the tests?"]), json!(["agent", "They pass."])]);
        // BUGS #356: a tool call is kept with its output, given in the same read or a later one; recall leaves it out.
        i.chat_heard("W", "t-1", true, vec![Heard::Tool { id: "a".into(), title: "Bash(ls)".into() }, Heard::Output { id: "a".into(), text: "x".into() },
            Heard::Tool { id: "b".into(), title: "Read(a.rs)".into() }]).unwrap();
        i.chat_heard("W", "t-1", true, vec![Heard::Output { id: "b".into(), text: "y".into() }]).unwrap();
        let tools: Vec<Value> = ok(&mut i, "chat.read", json!(["W", "t-1"]))["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "tool").map(|m| json!([m["text"], m["output"]])).collect();
        assert_eq!(tools, [json!(["Bash(ls)", "x"]), json!(["Read(a.rs)", "y"])]);
        assert_eq!(i.chat_recall("W", "t-1", "red", Some(10)).unwrap().as_array().unwrap().len(), 2);
        assert!(rx.try_iter().any(|e| e == ("chat.onChanged".to_string(), json!({ "terminalId": "t-1" }))));
        // A terminal that takes no pasted block gets it on one line, still unframed.
        i.o.bracketed = Box::new(|_| false);
        ok(&mut i, "chat.send", json!(["W", "t-1", "one\r\n two"]));
        assert_eq!(typed.lock().unwrap()[1].1, "one two");
        // Another program again: the framed prompt and `say`.
        i.chat_heard("W", "t-1", false, vec![]).unwrap();
        i.o.bracketed = Box::new(|_| true);
        ok(&mut i, "chat.send", json!(["W", "t-1", "oi"]));
        assert_eq!(typed.lock().unwrap()[2].1, frame("red", "oi"));
    }

    // Owner request 2026-11-24: /clear typed in the chat empties the topic the agent talks in. Owner 2026-11-28 (BUGS
    // #388): a transcript read again from its start never takes a message away, nor keeps one twice.
    #[test]
    fn a_clear_in_the_chat_empties_it_a_transcript_read_again_keeps_every_message_once() {
        let (_t, mut i, typed, _) = world(None);
        let texts = |i: &mut Inner| ok(i, "chat.read", json!(["W", "t-1"]))["messages"].as_array().unwrap().iter().map(|m| m["text"].clone()).collect::<Vec<_>>();
        i.chat_heard("W", "t-1", true, vec![Heard::Person("old".into()), Heard::Agent("old answer".into()), Heard::Done]).unwrap();
        i.chat_heard("W", "t-1", true, vec![Heard::Cleared("s1".into()), Heard::Person("old".into()), Heard::Agent("old answer".into()), Heard::Person("new".into())]).unwrap();
        i.chat_heard("W", "t-1", true, vec![Heard::Cleared("s1".into()), Heard::Person("old".into())]).unwrap();
        assert_eq!(texts(&mut i), [json!("old"), json!("old answer"), json!("new")]);
        // BUGS #517: another conversation read (/clear typed in the terminal while the chat was off) starts the topic over.
        i.chat_heard("W", "t-1", true, vec![Heard::Cleared("s2".into()), Heard::Person("after".into())]).unwrap();
        assert_eq!(texts(&mut i), [json!("after")]);
        ok(&mut i, "chat.send", json!(["W", "t-1", " /clear "]));
        assert_eq!(typed.lock().unwrap().last().unwrap().1, " /clear ", "the agent still gets it");
        let r = ok(&mut i, "chat.read", json!(["W", "t-1"]));
        assert_eq!((r["messages"].as_array().unwrap().len(), &r["working"]), (0, &json!(false)));
    }

    #[test]
    fn a_topic_or_all_of_them_is_cleared_for_good_the_dots_say_which_topics_hold_a_message() {
        let (tmp, mut i, _, _) = world(None);
        ok(&mut i, "chat.send", json!(["W", "t-1", "no azul"]));
        thread(&mut i, 2);
        ok(&mut i, "chat.send", json!(["W", "t-1", "no rosa"]));
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["filled"], json!([true, false, true, false, false, false, false]));
        assert_eq!(ok(&mut i, "chat.clear", json!(["W", "t-1", 2])), json!(true));
        let r = ok(&mut i, "chat.read", json!(["W", "t-1"]));
        assert_eq!([&r["messages"], &r["working"], &r["filled"]], [&json!([]), &json!(false), &json!([true, false, false, false, false, false, false])]);
        thread(&mut i, 0);
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["messages"].as_array().unwrap().len(), 1);
        ok(&mut i, "chat.clear", json!(["W", "t-1", null]));
        assert_eq!(ok(&mut i, "chat.read", json!(["W", "t-1"]))["filled"], json!([false, false, false, false, false, false, false]));
        assert_eq!(json_of(file(&tmp)), json!({ "threads": {} }));
        for bad in [json!(7), json!(-1), json!(1.5)] {
            assert_eq!(refused(call(&mut i, "chat.clear", json!(["W", "t-1", bad]))), "unknown-thread", "{bad}");
        }
        assert_eq!(refused(call(&mut i, "chat.clear", json!(["W", "nope", null]))), "unknown-terminal");
    }
}
