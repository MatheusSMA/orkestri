// ui/src/drawing/bind.js: arrows bound to what they point at (owner UAT U17). Pure: frames in, points out.
// As observed on the original (U17): an arrow end released near the MIDDLE of an edge of a closed shape is snapped to that
// middle and stores `targetConnection` (its start: `sourceConnection`) as { drawingId, edge }; while held, the shape shows a
// blue frame 3 px outside it and a dot on that middle; when the shape moves or is resized the arrow is DRAWN to the new
// middle and its stored points do not change; a removed target leaves the arrow at its stored points. Here 20 px.
// SPEC_DEVIATION, the owner's own rule: every card, group and band binds too ({ nodeId } or { groupId }), and an end let
// go ON an edge away from its middle binds there, the place kept as `at`, a fraction along that edge (0 to 1).
use super::model::{Item, P, patched};
use crate::canvas::{Frame, js_round};
use serde_json::{Value, json};

pub const SNAP: f64 = 20.0; // how near the middle of an edge an end snaps to it
pub const ALONG: f64 = 8.0; // how near an edge, anywhere along it, an end binds there
pub const EDGES: [&str; 4] = ["left", "top", "right", "bottom"];

/// What an end may bind to: `{ drawingId } | { nodeId } | { groupId }` and its frame.
#[derive(Clone, Debug)]
pub struct Target {
    pub r#ref: Value,
    pub frame: Frame,
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub r#ref: Value,
    pub edge: &'static str,
    pub at: Option<f64>,
    pub point: P,
    pub frame: Frame,
}

/// The point at fraction `at` (0.5: the middle) of an edge of a frame; left and right run downwards, top and bottom rightwards.
pub fn edge_point(f: &Frame, edge: &str, at: f64) -> P {
    match edge {
        "left" => [f.x, f.y + f.height * at],
        "right" => [f.x + f.width, f.y + f.height * at],
        "top" => [f.x + f.width * at, f.y],
        _ => [f.x + f.width * at, f.y + f.height],
    }
}

/// The binding an end at `point` takes, or None.
pub fn binding_at(point: P, targets: &[Target]) -> Option<Binding> {
    let [px, py] = point;
    let (mut middle, mut on_edge): (Option<(f64, Binding)>, Option<(f64, Binding)>) = (None, None);
    for target in targets {
        let f = target.frame;
        if !(f.width > 0.0) || !(f.height > 0.0) {
            continue;
        }
        for edge in EDGES {
            let [mx, my] = edge_point(&f, edge, 0.5);
            let d = (px - mx).hypot(py - my);
            if d <= SNAP && middle.as_ref().is_none_or(|m| d < m.0) {
                middle = Some((d, Binding { r#ref: target.r#ref.clone(), edge, at: None, point: [mx, my], frame: f }));
            }
            let vertical = edge == "left" || edge == "right";
            let (across, t) = if vertical { ((px - mx).abs(), (py - f.y) / f.height) } else { ((py - my).abs(), (px - f.x) / f.width) };
            if across <= ALONG && (0.0..=1.0).contains(&t) && on_edge.as_ref().is_none_or(|o| across < o.0) {
                let at = js_round(t * 1000.0) / 1000.0;
                on_edge = Some((across, Binding { r#ref: target.r#ref.clone(), edge, at: Some(at), point: edge_point(&f, edge, at), frame: f }));
            }
        }
        if middle.is_some() || on_edge.is_some() {
            break; // the topmost target that takes the end keeps it
        }
    }
    middle.or(on_edge).map(|(_, b)| b)
}

/// What is stored for a binding: the original's form for a drawing at a middle, `at` only off the middle.
pub fn connection_of(b: Option<&Binding>) -> Value {
    let Some(b) = b else { return Value::Null };
    let mut out = patched(&b.r#ref, &json!({ "edge": b.edge }));
    if let Some(at) = b.at.filter(|a| *a != 0.5) {
        out["at"] = json!(at);
    }
    out
}

/// An arrow as it is drawn: its bound ends moved to where their targets are now (`frame_of(connection)`). The stored
/// item is not changed.
pub fn resolved(item: &Item, frame_of: impl Fn(&Value) -> Option<Frame>) -> Item {
    if item.tool != "arrow" || (item.source.is_none() && item.target.is_none()) || item.points.len() < 2 {
        return item.clone();
    }
    let (s, o) = (item.size(), item.original_size.unwrap_or(item.size()));
    let k = |i: usize| if item.size.is_some() && item.original_size.is_some() { s[i] / if o[i] != 0.0 { o[i] } else { s[i] } } else { 1.0 };
    let mut ends = [item.points[0], item.points[item.points.len() - 1]].map(|[x, y]| [item.origin[0] + x * k(0), item.origin[1] + y * k(1)]);
    let mut changed = false;
    for (i, c) in [&item.source, &item.target].into_iter().enumerate() {
        let Some(c) = c else { continue };
        let Some(edge) = c["edge"].as_str().filter(|e| EDGES.contains(e)) else { continue };
        if let Some(frame) = frame_of(c) {
            ends[i] = edge_point(&frame, edge, c["at"].as_f64().unwrap_or(0.5));
            changed = true;
        }
    }
    if !changed {
        return item.clone();
    }
    let origin = [ends[0][0].min(ends[1][0]), ends[0][1].min(ends[1][1])];
    let size = [(ends[1][0] - ends[0][0]).abs().max(1.0), (ends[1][1] - ends[0][1]).abs().max(1.0)];
    Item { origin, size: Some(size), original_size: Some(size), points: ends.map(|[x, y]| [x - origin[0], y - origin[1]]).to_vec(), ..item.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: Frame = Frame { x: 9960.0, y: 9700.0, width: 240.0, height: 200.0 };
    fn targets() -> Vec<Target> {
        vec![Target { r#ref: json!({ "drawingId": "r" }), frame: BOX }]
    }

    #[test]
    fn an_end_near_the_middle_of_an_edge_snaps_to_it() {
        let left = binding_at([9976.0, 9800.0], &targets()).unwrap();
        assert_eq!(left.point, [9960.0, 9800.0]);
        assert_eq!(connection_of(Some(&left)), json!({ "drawingId": "r", "edge": "left" }));
        assert_eq!(binding_at([9957.0, 9800.0], &targets()).unwrap().point, [9960.0, 9800.0]);
        for (p, edge) in [([10080.0, 9705.0], "top"), ([10195.0, 9800.0], "right"), ([10080.0, 9895.0], "bottom")] {
            assert_eq!(binding_at(p, &targets()).unwrap().edge, edge);
        }
        assert!(binding_at([9984.0, 9800.0], &targets()).is_none(), "the centre side, 24 px in, is not bound");
        assert!(binding_at([10080.0, 9800.0], &targets()).is_none(), "the centre is not bound");
    }

    #[test]
    fn an_end_on_an_edge_away_from_its_middle_binds_there_the_place_kept() {
        let b = binding_at([9962.0, 9750.0], &targets()).unwrap();
        assert_eq!(b.point, [9960.0, 9750.0]);
        assert_eq!(connection_of(Some(&b)), json!({ "drawingId": "r", "edge": "left", "at": 0.25 }));
        assert!(binding_at([9940.0, 9750.0], &targets()).is_none(), "20 px outside, away from the middle, is free");
    }

    #[test]
    fn the_topmost_target_that_takes_the_end_keeps_it_cards_bind_like_shapes() {
        let card = Target { r#ref: json!({ "nodeId": "n" }), frame: Frame { x: 9950.0, y: 9700.0, width: 300.0, height: 200.0 } };
        let mut all = vec![card];
        all.extend(targets());
        assert_eq!(binding_at([9962.0, 9800.0], &all).unwrap().r#ref, json!({ "nodeId": "n" }));
    }

    #[test]
    fn a_bound_arrow_is_drawn_to_where_its_target_is_now_its_stored_points_stay() {
        let arrow = Item::of(&json!({ "tool": "arrow", "origin": [9700, 9800], "size": [260, 1], "originalSize": [260, 1], "points": [[0, 0], [260, 0]], "targetConnection": { "drawingId": "r", "edge": "left" } }));
        let moved = Frame { x: 10040.0, y: 9760.0, width: 300.0, height: 240.0 };
        let drawn = resolved(&arrow, |c| (c["drawingId"] == "r").then_some(moved));
        assert_eq!([drawn.origin[0] + drawn.points[1][0], drawn.origin[1] + drawn.points[1][1]], [10040.0, 9880.0]);
        assert_eq!(arrow.points, vec![[0.0, 0.0], [260.0, 0.0]]);
        assert_eq!(resolved(&arrow, |_| None).origin, arrow.origin, "a removed target leaves the arrow where it was stored");
    }
}
