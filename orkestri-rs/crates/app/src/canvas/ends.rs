// Own (owner report 52, 2026-11-19): what a terminal is linked to besides the page's typed connections. The backend
// keeps such a link in the workspace's `terminalLinks` (`connection.createTerminalLink`): its far end is any card, a
// group of cards, a drawing, or a region of the canvas the link itself holds. Here: the ends that are no card (their
// names, glyphs and frames), and the link made from a terminal. The agent of the terminal sees what it is linked to
// (`orkestri list`, `orkestri see "<name>"`), by the names given here.
use super::{Frame, kind_of};
use crate::App;
use serde_json::{Value, json};

/// A far end that is no card: a group (its id), a drawing (its id) or a region (the id of the link that holds it).
pub(crate) struct End {
    pub id: String,
    pub name: String,
    pub glyph: &'static str,
    pub frame: Frame,
}

/// Every end of the workspace that is no card: its groups of two or more cards (by their dashed frame, 16 around the
/// cards), its drawings (their box) and the regions of its links. Names: a group's own or "Grupo N", "Desenho N",
/// a region's own or "Área N", N its place among those of its kind.
pub(crate) fn ends(ws: &Value, frame_of: &dyn Fn(&Value) -> Frame) -> Vec<End> {
    let nodes = ws["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut out = vec![];
    let groups = ws["groups"].as_array().into_iter().flatten().filter_map(|g| {
        let members: Vec<Frame> = nodes.iter().filter(|n| n["groupId"] == g["id"]).map(frame_of).collect();
        (members.len() >= 2).then(|| (g, Frame::union(members).unwrap()))
    });
    for (i, (g, b)) in groups.enumerate() {
        let name = g["name"].as_str().filter(|s| !s.trim().is_empty()).map_or_else(|| format!("Grupo {}", i + 1), str::to_owned);
        let frame = Frame { x: b.x - 16.0, y: b.y - 16.0, width: b.width + 32.0, height: b.height + 32.0 };
        out.push(End { id: g["id"].as_str().unwrap_or_default().to_owned(), name, glyph: "group", frame });
    }
    for (i, d) in ws["drawings"].as_array().into_iter().flatten().enumerate() {
        let item = crate::drawing::model::Item::of(d);
        let b = crate::drawing::model::bounds_of(&item);
        out.push(End { id: item.id, name: format!("Desenho {}", i + 1), glyph: "pencil", frame: Frame { x: b.x, y: b.y, width: b.width, height: b.height } });
    }
    for (i, l) in regions(ws).enumerate() {
        out.push(End { id: id(l), name: region_name(l, i), glyph: "square-dashed", frame: region_of(l) });
    }
    out
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap_or_default().to_owned()
}

/// The links that hold a region.
pub(crate) fn regions(ws: &Value) -> impl Iterator<Item = &Value> {
    ws["terminalLinks"].as_array().into_iter().flatten().filter(|l| l["region"].is_object())
}

pub(crate) fn region_of(link: &Value) -> Frame {
    Frame::of(&link["region"])
}

fn region_name(link: &Value, index: usize) -> String {
    link["name"].as_str().filter(|s| !s.trim().is_empty()).map_or_else(|| format!("Área {}", index + 1), str::to_owned)
}

/// The name of a new region: "Área N", the first N no region of the workspace answers to.
pub(crate) fn new_region_name(ws: &Value) -> String {
    let taken: Vec<String> = regions(ws).enumerate().map(|(i, l)| region_name(l, i)).collect();
    (1..).map(|n| format!("Área {n}")).find(|n| !taken.contains(n)).unwrap()
}

/// Own (owner request 2026-11-19, BUGS #61): the group a press links terminal card `from` to: the group of the pressed card
/// `card`, or, no card pressed, the group whose frame holds `at`; never `from`'s own group (its cards stay apart). A link
/// to one card of a group reached only that card, listed by that card's name.
pub(crate) fn group_at(ws: &Value, from: &str, card: Option<&str>, at: (f64, f64), frame_of: &dyn Fn(&Value) -> Frame) -> Option<String> {
    let nodes = ws["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let group = |id: &str| nodes.iter().find(|n| n["id"] == id).map_or(Value::Null, |n| n["groupId"].clone());
    let mut groups = ends(ws, frame_of).into_iter().filter(|e| e.glyph == "group" && group(from) != e.id.as_str());
    match card {
        Some(c) => groups.find(|e| group(c) == e.id.as_str()),
        None => groups.find(|e| e.frame.contains(at.0, at.1)),
    }
    .map(|e| e.id)
}

/// Links terminal card `terminal` to `target`: a card, a group or a drawing (its id). A group or a drawing is given the
/// name it shows here, so its agent names it alike; a card is named by its own words (the core's).
pub(crate) fn link(app: &mut App, ws: &Value, terminal: &str, target: &str) -> Result<Value, String> {
    let frame = |n: &Value| Frame::of(&n["frame"]);
    let mut to = json!({ "targetId": target });
    if let Some(end) = ends(ws, &frame).into_iter().find(|e| e.id == target) {
        to["name"] = json!(end.name);
    }
    app.store.change("connection.createTerminalLink", ws["id"].as_str().unwrap_or_default(), vec![json!(terminal), to])
}

/// What a Connect between two cards makes (own, owner report 2026-11-19, BUGS #92).
#[derive(Debug, PartialEq)]
pub(crate) enum Made {
    /// The terminal's link to the other end (a card or its group): `link`, the terminal the actor.
    Link { terminal: String, target: String },
    /// The page's typed connection of two cards that are no terminal (two notes, two portals, two cells: a pipeline).
    Typed(&'static str, Value, Value),
}

/// Own (owner report 2026-11-19, BUGS #92): what a Connect from card `from` dropped on card `to` makes, the same whichever
/// end started it, so a cell (a note, a portal, a file, a text, a window app...) dropped on a terminal gives the terminal
/// the same link as the terminal's gesture: with a terminal at either end, its link to the other card, or to that card's
/// group (as from the terminal, BUGS #61; the backend makes a note's, a portal's or another terminal's the typed
/// connection); else the typed connection the two kinds have (`connection_for`), or nothing.
pub(crate) fn resolve(ws: &Value, from: &str, to: &str) -> Option<Made> {
    let nodes = ws["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let frame = |n: &Value| Frame::of(&n["frame"]);
    let a = nodes.iter().find(|n| n["id"] == from)?;
    // From a terminal, a group or a drawing too (the simple view's "Conectar a…" lists them).
    let Some(b) = nodes.iter().find(|n| n["id"] == to) else {
        let end = super::link_kind(a) == Some("terminal") && ends(ws, &frame).iter().any(|e| e.id == to && e.glyph != "square-dashed");
        return end.then(|| Made::Link { terminal: from.to_owned(), target: to.to_owned() });
    };
    if from == to {
        return None;
    }
    let pair = match (super::link_kind(a).unwrap_or_default(), super::link_kind(b).unwrap_or_default()) {
        ("terminal", _) => Some((from, to)),
        (_, "terminal") => Some((to, from)),
        _ => None,
    };
    if let Some((terminal, other)) = pair {
        let target = group_at(ws, terminal, Some(other), (0.0, 0.0), &frame).unwrap_or_else(|| other.to_owned());
        return Some(Made::Link { terminal: terminal.to_owned(), target });
    }
    super::connection_for(a, b).map(|(name, x, y)| Made::Typed(name, x, y))
}

/// Own (BUGS #92): makes what `resolve` says a Connect from `from` dropped on `to` makes; None when it makes nothing.
pub(crate) fn connect(app: &mut App, ws: &Value, from: &str, to: &str) -> Option<Result<Value, String>> {
    Some(match resolve(ws, from, to)? {
        Made::Link { terminal, target } => link(app, ws, &terminal, &target),
        Made::Typed(name, a, b) => app.store.change(name, ws["id"].as_str().unwrap_or_default(), vec![a, b]),
    })
}

/// Links terminal card `terminal` to a region of the canvas, under a new name ("Área N").
pub(crate) fn link_region(app: &mut App, ws: &Value, terminal: &str, area: Frame, name: Option<String>) -> Result<Value, String> {
    let name = name.unwrap_or_else(|| new_region_name(ws));
    let region = json!({ "x": super::num(area.x.round()), "y": super::num(area.y.round()), "width": super::num(area.width.round()), "height": super::num(area.height.round()), "name": name });
    app.store.change("connection.createTerminalLink", ws["id"].as_str().unwrap_or_default(), vec![json!(terminal), region])
}

/// What a terminal can be linked to and is not yet, for a list ("Conectar a…"): (id, name, glyph) of every other card
/// (named by `name_of`), group and drawing. A note, a portal or another terminal gets the page's typed connection.
pub(crate) fn targets(ws: &Value, terminal: &str, name_of: &dyn Fn(&Value) -> (String, &'static str)) -> Vec<(String, String, &'static str)> {
    let linked: Vec<String> = super::links_of(ws).into_iter().filter(|(_, a, b)| a == terminal || b == terminal).map(|(_, a, b)| if a == terminal { b } else { a }).collect();
    let holders: Vec<String> = ws["nodes"].as_array().into_iter().flatten()
        .filter(|n| matches!(kind_of(n), "band" | "noteStack"))
        .flat_map(|h| h["content"][kind_of(h)]["memberNodeIds"].as_array().cloned().unwrap_or_default())
        .filter_map(|m| m.as_str().map(str::to_owned)).collect();
    let frame = |n: &Value| Frame::of(&n["frame"]);
    let cards = ws["nodes"].as_array().into_iter().flatten().filter(|n| {
        let id = n["id"].as_str().unwrap_or_default();
        id != terminal && !holders.iter().any(|h| h == id)
    }).map(|n| {
        let (name, glyph) = name_of(n);
        (id(n), name, glyph)
    });
    let others = ends(ws, &frame).into_iter().filter(|e| !e.glyph.eq("square-dashed")).map(|e| (e.id, e.name, e.glyph));
    cards.chain(others).filter(|(id, _, _)| !linked.contains(id)).collect()
}

/// The far ends of the links of `card` that are no card: (link id, end).
pub(crate) fn far_ends(ws: &Value, card: &str) -> Vec<(String, End)> {
    let frame = |n: &Value| Frame::of(&n["frame"]);
    let all = ends(ws, &frame);
    let mut out = vec![];
    for (link, a, b) in super::links_of(ws) {
        let other = if a == card { b } else if b == card { a } else { continue };
        if let Some(i) = all.iter().position(|e| e.id == other) {
            out.push((link, End { id: all[i].id.clone(), name: all[i].name.clone(), glyph: all[i].glyph, frame: all[i].frame }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws() -> Value {
        let card = |id: &str, x: f64, group: Option<&str>| json!({ "id": id, "frame": { "x": x, "y": 0, "width": 100, "height": 50 }, "groupId": group, "content": { "kind": "textBlock", "textBlock": {} } });
        json!({ "id": "W",
            "nodes": [card("T", 0.0, None), card("A", 200.0, Some("G")), card("B", 400.0, Some("G")), card("C", 600.0, Some("lone"))],
            "groups": [{ "id": "G", "name": "" }, { "id": "lone", "name": "Só" }],
            "drawings": [{ "id": "D", "origin": [10, 20], "size": [30, 40] }],
            "connections": [], "noteConnections": [],
            "terminalLinks": [{ "id": "L1", "terminalId": "T", "region": { "x": 0, "y": 100, "width": 300, "height": 200 } },
                { "id": "L2", "terminalId": "T", "region": { "x": 5, "y": 5, "width": 5, "height": 5 }, "name": "Área 3" }, { "id": "L3", "terminalId": "T", "targetId": "D", "name": "Desenho 1" }] })
    }

    #[test]
    fn the_ends_that_are_no_card_are_named_by_their_kind_and_place() {
        let w = ws();
        let frame = |n: &Value| Frame::of(&n["frame"]);
        let got: Vec<(String, String, Frame)> = ends(&w, &frame).into_iter().map(|e| (e.id, e.name, e.frame)).collect();
        assert_eq!(got, [
            ("G".into(), "Grupo 1".into(), Frame { x: 184.0, y: -16.0, width: 332.0, height: 82.0 }),
            ("D".into(), "Desenho 1".into(), Frame { x: 10.0, y: 20.0, width: 30.0, height: 40.0 }),
            ("L1".into(), "Área 1".into(), Frame { x: 0.0, y: 100.0, width: 300.0, height: 200.0 }),
            ("L2".into(), "Área 3".into(), Frame { x: 5.0, y: 5.0, width: 5.0, height: 5.0 }),
        ], "a group of one card is no group");
        assert_eq!(new_region_name(&w), "Área 2");
    }

    #[test]
    fn a_terminal_can_link_to_any_card_group_or_drawing_it_is_not_linked_to_yet() {
        let w = ws();
        let name = |n: &Value| (n["id"].as_str().unwrap().to_owned(), "type");
        let ids: Vec<String> = targets(&w, "T", &name).into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids, ["A", "B", "C", "G"], "not itself, not the drawing it is linked to, no region");
        let far: Vec<(String, String)> = far_ends(&w, "T").into_iter().map(|(l, e)| (l, e.name)).collect();
        assert_eq!(far, [("L1".into(), "Área 1".into()), ("L2".into(), "Área 3".into()), ("L3".into(), "Desenho 1".into())]);
    }

    // BUGS #61 (owner, 2026-11-19): a terminal linked onto a card of a group, or onto the group's frame, is linked to the
    // group (a link to the card reached that card alone, listed by its name); a card of its own group stays a card.
    #[test]
    fn a_card_of_a_group_or_its_frame_links_the_group() {
        let w = ws();
        let frame = |n: &Value| Frame::of(&n["frame"]);
        let at = |from: &str, card: Option<&str>, x: f64, y: f64| group_at(&w, from, card, (x, y), &frame);
        assert_eq!(at("T", Some("A"), 0.0, 0.0), Some("G".into()));
        assert_eq!(at("T", None, 190.0, 60.0), Some("G".into()), "the frame, 16 around the cards");
        assert_eq!(at("T", None, 150.0, 60.0), None);
        assert_eq!(at("T", Some("C"), 0.0, 0.0), None, "a group of one card is no group");
        assert_eq!(at("A", Some("B"), 0.0, 0.0), None, "inside its own group a card stays a card");
    }

    // BUGS #92 (owner, 2026-11-19): a Connect started from any card and dropped on a terminal makes the terminal's own
    // link (the terminal the actor), as the terminal's gesture does; two cells stay a pipeline.
    #[test]
    fn a_connect_dropped_on_a_terminal_is_the_terminals_link_whichever_end_started_it() {
        let card = |id: &str, kind: &str, group: Option<&str>| json!({ "id": id, "frame": { "x": 0, "y": 0, "width": 100, "height": 50 }, "groupId": group, "content": { "kind": kind, kind: {} } });
        let w = json!({ "id": "W", "groups": [{ "id": "G", "name": "Equipe" }],
            "nodes": [card("T", "terminal", None), card("U", "terminal", None), card("C", "notebookCell", None), card("C2", "notebookCell", None),
                card("N", "stickyNote", None), card("N2", "stickyNote", None), card("P", "portal", None), card("F", "file", None), card("X", "textBlock", None),
                card("W1", "appWindow", None), card("A", "textBlock", Some("G")), card("B", "file", Some("G"))] });
        let link = |t: &str, x: &str| Some(Made::Link { terminal: t.into(), target: x.into() });
        for other in ["C", "N", "P", "F", "X", "W1"] {
            assert_eq!(resolve(&w, other, "T"), link("T", other), "{other} dropped on the terminal");
            assert_eq!(resolve(&w, "T", other), resolve(&w, other, "T"), "the same from the terminal");
        }
        assert_eq!(resolve(&w, "U", "T"), link("U", "T"), "two terminals: the one that started it (the backend's typed connection)");
        assert_eq!(resolve(&w, "A", "T"), link("T", "G"), "a card of a group links its group, as from the terminal");
        assert_eq!(resolve(&w, "C", "C2"), Some(Made::Typed("connection.createCellConnection", json!("C"), json!("C2"))), "two cells: a pipeline");
        assert_eq!(resolve(&w, "N", "N2").map(|m| matches!(m, Made::Typed("connection.createNoteToNoteConnection", ..))), Some(true));
        assert_eq!(resolve(&w, "C", "N"), None, "a cell and a note have no link");
        assert_eq!(resolve(&w, "C", "C"), None);
        assert_eq!(resolve(&w, "C", "gone"), None);
        assert_eq!(resolve(&w, "T", "G"), link("T", "G"), "from a terminal, a group by its id");
        assert_eq!(resolve(&w, "C", "G"), None, "a group links only to a terminal");
    }
}
