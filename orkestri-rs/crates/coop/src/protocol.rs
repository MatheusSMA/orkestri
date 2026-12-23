//! The messages between a guest and the host, as JSON inside the encrypted channel. A workspace, a terminal or a card is
//! named by the host's own id: the guest adds and takes off its prefix on its side.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Raised when an older side could misread a newer one.
pub const PROTOCOL: u32 = 1;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ToHost {
    /// The first message: the guest's computer, as the host lists it.
    /// `computer`: which one it is, whatever its name (`Known::computer`); an older one does not say.
    Hello { protocol: u32, app: String, name: String, #[serde(default)] computer: String },
    /// The document of a workspace, and its changes from then on.
    Open { workspace: String },
    Close { workspace: String },
    /// A method of the desktop's contract; `generation` for one that changes a workspace.
    Call { id: u64, method: String, args: Vec<Value>, generation: Option<String> },
    /// A terminal's screen, and its output from then on.
    Watch { terminal: String },
    Unwatch { terminal: String },
    Type { terminal: String, data: String },
    /// The picture of a card: a file's, the n-th of an album (`<card>/<n>`), or a page as it is now.
    Picture { workspace: String, name: String },
    /// Something done to a card that is no change of the document: a cell run, a press or a key on a page (`policy::act`).
    Act { workspace: String, card: String, what: Value },
    /// The same, answered: a file handed over (its path there), what is selected on a page. `card` empty: the canvas.
    Ask { id: u64, workspace: String, card: String, what: Value },
    /// Where the guest's pointer is on the canvas of a workspace; None when it left.
    Pointer { workspace: String, at: Option<(f32, f32)> },
    Ping,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ToGuest {
    /// Let in. `secret` (base64) only on an invite's first use: what opens the channel from then on, with `member`.
    Welcome { protocol: u32, app: String, host: String, name: String, member: String, secret: Option<String>, addresses: Vec<String> },
    /// The protocols differ: `older` is the side to update ("host" or "guest").
    Outdated { older: String },
    /// The workspaces this member sees: id, name, icon, colour and what it may do.
    Workspaces { list: Vec<Value> },
    Document { workspace: String, generation: String, document: Value },
    Changed { workspace: String, from: String, generation: String, change: Value },
    Answer { id: u64, ok: Option<Value>, error: Option<String> },
    Screen { terminal: String, cols: u16, rows: u16, data: String },
    Output { terminal: String, data: String },
    Ended { terminal: String, code: Option<i64> },
    Picture { workspace: String, name: String, data: Option<String> },
    Pointer { workspace: String, member: String, name: String, at: Option<(f32, f32)> },
    Event { name: String, payload: Value },
    /// This member was taken out: the secret opens nothing any more.
    Removed,
    Pong,
}

pub fn pack<T: Serialize>(message: &T) -> Vec<u8> {
    serde_json::to_vec(message).expect("a message is always JSON")
}

pub fn unpack<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Option<T> {
    serde_json::from_slice(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn messages_survive_the_trip_and_an_unknown_one_is_nothing() {
        let call = ToHost::Call { id: 7, method: "node.setFrame".into(), args: vec![json!("w"), json!({ "x": 1.5 })], generation: Some("w@3".into()) };
        assert_eq!(unpack::<ToHost>(&pack(&call)), Some(call));
        let screen = ToGuest::Screen { terminal: "t".into(), cols: 80, rows: 24, data: "\u{1b}[31mção\r\n".into() };
        assert_eq!(unpack::<ToGuest>(&pack(&screen)), Some(screen));
        assert_eq!(unpack::<ToHost>(br#"{"t":"format-the-disk"}"#), None);
        assert_eq!(unpack::<ToHost>(b"\xff\x00"), None);
    }
}
