//! Own (owner request 2026-11-20, BUGS #116): a drawing board, a card of kind `board` `{ name, svg }` on white paper that
//! a terminal's agent fills with `orkestri draw "Name" --svg file` (made beside it and linked to it the first time, its
//! picture replaced afterwards) and looks at with `orkestri see` (a PNG). One format, SVG, which agents write well; to
//! change a drawing an agent edits its own file and draws again (no shape language of Orkestri's own to learn). The app
//! checks and rasterises the SVG (resvg, `cards/board.rs`).
use serde_json::{Value, json};

pub const KIND: &str = "board";
/// Bytes of SVG a board keeps (a card's content is refused over 262 144).
pub const MAX_SVG: usize = 200_000;
/// A new board's frame: a 4:3 body under the 28 px header.
pub const SIZE: (f64, f64) = (560.0, 448.0);

/// A board's fields, in the stored shape (`content.board._0`) or the page's (`content.kind` + `content.board`).
pub fn fields(node: &Value) -> Option<&Value> {
    node.pointer(&format!("/content/{KIND}/_0")).filter(|v| v.is_object())
        .or_else(|| (node["content"]["kind"] == KIND).then(|| &node["content"][KIND]).filter(|v| v.is_object()))
}

/// The id of the board of workspace `w` named `name` (trimmed, any case), linked to the caller or not.
pub fn named<'a>(w: &'a Value, name: &str) -> Option<&'a str> {
    let key = name.trim().to_lowercase();
    w["nodes"].as_array().into_iter().flatten()
        .find(|n| fields(n).and_then(|f| f["name"].as_str()).is_some_and(|m| m.trim().to_lowercase() == key))
        .and_then(|n| n["id"].as_str())
}

/// A new board card (stored shape) with its top-left at `at`.
pub fn node(id: &str, name: &str, svg: &str, at: (f64, f64), z: i64, now: &str) -> Value {
    json!({ "id": id, "zIndex": z, "isLocked": false, "isRedacted": false, "createdAt": now, "lastModifiedAt": now,
        "frame": [[at.0.round() as i64, at.1.round() as i64], [SIZE.0 as i64, SIZE.1 as i64]], "content": { KIND: { "_0": { "name": name, "svg": svg } } } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_is_read_in_both_shapes_and_found_by_name() {
        let n = node("B", "Fluxo", "<svg/>", (10.4, 20.6), 3, "t");
        assert_eq!((n["frame"].clone(), fields(&n).unwrap()["svg"].clone()), (json!([[10, 21], [560, 448]]), json!("<svg/>")));
        let page = json!({ "id": "P", "content": { "kind": KIND, KIND: { "name": "Outro" } } });
        assert_eq!(fields(&page).unwrap()["name"], "Outro");
        let w = json!({ "nodes": [{ "id": "N", "content": { "stickyNote": { "_0": { "name": "fluxo" } } } }, n, page] });
        assert_eq!((named(&w, " fluxo "), named(&w, "OUTRO"), named(&w, "nada")), (Some("B"), Some("P"), None), "a note of that name is no board");
    }
}
