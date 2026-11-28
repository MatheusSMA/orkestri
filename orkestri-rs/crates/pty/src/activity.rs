//! Port of desktop/activity.cjs. What a terminal is doing, as far as THIS app can tell. Three states:
//!   working  an answer is awaited from the terminal by the app (a chat message with no answer yet, a message of
//!            another agent with no reply yet), or it wrote to its screen within the last QUIET_MS
//!   idle     it runs, nothing is awaited from it, and it has written nothing for QUIET_MS
//!   unknown  the terminal is not running, or the core (which holds the messages between agents) has said nothing
//!            since it started or is gone
//! `unknown` is NEVER read as free.
//! ponytail: `idle` is "silent and owed nothing", not "ready". Upgrade path: the agent's own hooks reporting that it
//! waits for attention, as the current app's core does with its `attention` list.
use std::collections::HashSet;

use serde_json::{Value, json};

pub const QUIET_MS: u64 = 10000;

pub struct Activity {
    // ids of the terminals with a message of another agent still unanswered; None while the core has not said
    asked: Option<HashSet<String>>,
    quiet_for: u64,
}

impl Default for Activity {
    fn default() -> Self { Activity { asked: None, quiet_for: QUIET_MS } }
}

impl Activity {
    /// The core's own list of unanswered messages ('asksInFlight'), every time it changes.
    pub fn core_says(&mut self, payload: &Value) {
        let asks = payload.get("asks").and_then(Value::as_object);
        self.asked = Some(asks.into_iter().flatten().filter_map(|(_, ask)| ask.get("toTerminalId")?.as_str().map(String::from)).collect());
    }
    pub fn core_gone(&mut self) { self.asked = None; }

    /// (state, because) of a terminal from the facts of this moment: `quiet_ms` since it last wrote (None when not
    /// running) and whether a chat message waits for its answer. `because` names the fact that decided it.
    pub fn of(&self, terminal_id: &str, quiet_ms: Option<u64>, chat_awaits: bool) -> (&'static str, &'static str) {
        let Some(quiet) = quiet_ms else { return ("unknown", "not-running") };
        if chat_awaits { return ("working", "chat-awaits-answer"); }
        if self.asked.as_ref().is_some_and(|asked| asked.contains(terminal_id)) { return ("working", "agent-message-awaits-reply"); }
        if quiet < self.quiet_for { return ("working", "writing"); }
        if self.asked.is_none() { return ("unknown", "core-silent"); }
        ("idle", "quiet")
    }

    pub fn json(state: (&str, &str)) -> Value { json!({ "state": state.0, "because": state.1 }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct World { quiet: HashMap<&'static str, u64>, chat: HashSet<&'static str>, activity: Activity }
    impl World {
        fn new() -> World { World { quiet: HashMap::from([("T", QUIET_MS + 1)]), chat: HashSet::new(), activity: Activity::default() } }
        fn of(&self, id: &str) -> (&'static str, &'static str) { self.activity.of(id, self.quiet.get(id).copied(), self.chat.contains(id)) }
    }

    #[test]
    fn before_the_core_has_said_anything_nothing_is_idle_and_a_terminal_not_running_is_unknown() {
        let mut w = World::new();
        assert_eq!(w.of("T"), ("unknown", "core-silent"));
        assert_eq!(w.of("gone"), ("unknown", "not-running"));
        w.activity.core_says(&json!({ "asks": {} }));
        assert_eq!(w.of("T"), ("idle", "quiet"));
        assert_eq!(w.of("gone"), ("unknown", "not-running"));
        w.activity.core_gone();
        assert_eq!(w.of("T").0, "unknown");
    }

    #[test]
    fn working_while_an_answer_is_awaited_or_while_it_writes_idle_only_when_silent_and_owed_nothing() {
        let mut w = World::new();
        w.activity.core_says(&json!({ "asks": {} }));
        w.chat.insert("T");
        assert_eq!(w.of("T"), ("working", "chat-awaits-answer"));
        w.chat.clear();
        w.activity.core_says(&json!({ "asks": { "r1": { "fromTerminalId": "A", "toTerminalId": "T" }, "r2": { "fromTerminalId": "T", "toTerminalId": "B" } } }));
        assert_eq!(w.of("T"), ("working", "agent-message-awaits-reply"));
        w.quiet.insert("A", QUIET_MS + 1);
        assert_eq!(w.of("A").0, "idle", "the one who ASKED is not made busy by its own question");
        w.activity.core_says(&json!({ "asks": {} }));
        w.quiet.insert("T", QUIET_MS - 1);
        assert_eq!(w.of("T"), ("working", "writing"));
        w.quiet.insert("T", QUIET_MS);
        assert_eq!(w.of("T"), ("idle", "quiet"));
        w.activity.core_gone();
        w.quiet.insert("T", 5);
        assert_eq!(w.of("T").0, "working");
        w.activity.core_says(&json!({ "asks": { "r1": null, "r2": { "toTerminalId": 7 } } }));
        w.quiet.insert("T", QUIET_MS);
        assert_eq!(w.of("T").0, "idle");
        w.activity.core_says(&Value::Null);
        assert_eq!(w.of("T").0, "idle");
        assert_eq!(Activity::json(w.of("T")), json!({ "state": "idle", "because": "quiet" }));
    }
}
