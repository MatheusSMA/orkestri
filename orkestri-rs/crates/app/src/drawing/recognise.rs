// ui/src/drawing/recognise.js: Desenho Inteligente (owner UAT U3): a stroke drawn freehand with the mouse is turned into a
// clean shape when it clearly looks like one, and stays the free stroke it is otherwise. Pure: points in, a verdict out.
// SPEC_DEVIATION (as in the JS): the current app's recogniser runs in its core, never observed; this is an own one for the
// effect the owner described. It names only what it is sure of: a line, an arrow, a rectangle, an ellipse, a triangle, a
// diamond. Anything else, and anything in between two of them, is left as drawn.
//
// recognise(samples) -> None | Seen { tool, from, to, rotation }: `from` and `to` are the two points a two-point item of
// that tool is stored with; `rotation` (radians) is 0 except for a triangle that points down or sideways.
use super::model::P;
use std::f64::consts::PI;

pub struct Seen {
    pub tool: &'static str,
    pub from: P,
    pub to: P,
    pub rotation: f64,
}

fn dist(a: P, b: P) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn length_of(points: &[P]) -> f64 {
    points.windows(2).map(|w| dist(w[0], w[1])).sum()
}
use super::model::segment_distance as off_segment;
fn max_of(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::NEG_INFINITY, f64::max)
}

/// Ramer-Douglas-Peucker: the points of an open path that matter at tolerance `eps`.
fn simplify(points: &[P], eps: f64) -> Vec<P> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let (first, last) = (points[0], points[points.len() - 1]);
    let (mut worst, mut at) = (0.0, 0);
    for (i, p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
        let d = off_segment(*p, first, last);
        if d > worst {
            (worst, at) = (d, i);
        }
    }
    if worst <= eps {
        return vec![first, last];
    }
    let mut out = simplify(&points[..=at], eps);
    out.pop();
    out.extend(simplify(&points[at..], eps));
    out
}

struct Box4 {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}
fn box_of(points: &[P]) -> Box4 {
    let min = |i: usize| points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
    let (x, y) = (min(0), min(1));
    Box4 { x, y, width: max_of(points.iter().map(|p| p[0])) - x, height: max_of(points.iter().map(|p| p[1])) - y }
}

const MIN_SPAN: f64 = 24.0; // shorter than this across, a stroke is a mark, not a shape
const STRAIGHT: f64 = 0.93; // chord over path length of a line (a hand-drawn line wobbles a little)
const CLOSED: f64 = 0.2; // the gap between the ends of a closed stroke, as a part of its box diagonal
const CORNER: f64 = 0.07; // the tolerance that finds the corners of a closed stroke, as a part of its box diagonal
const NEAR: f64 = 0.3; // how near its place on the box a corner of a triangle must be, as a part of the shorter side
const NEAR_CORNER: f64 = 0.22; // the same for a rectangle: a square turned by more than about fifteen degrees is no rectangle
const NEAR_MIDDLE: f64 = 0.15; // the same for a diamond, whose corners stand at the middles of the sides
const ROUND: f64 = 0.08; // mean distance from the ellipse of the box, in radii, of a stroke that is an ellipse
const CURVED: usize = 9; // and it bends all the way round: at a fine tolerance it has at least this many turns (a hexagon has six)

/// An open stroke: a line, an arrow drawn as one stroke (the shaft, then back along the head), or nothing.
fn open(points: &[P]) -> Option<Seen> {
    let (first, last) = (points[0], points[points.len() - 1]);
    let (path, chord) = (length_of(points), dist(first, last));
    let wobble = max_of(points.iter().map(|p| off_segment(*p, first, last)));
    if chord / path >= STRAIGHT && wobble <= 6f64.max(0.08 * chord) {
        return Some(Seen { tool: "line", from: first, to: last, rotation: 0.0 });
    }
    // The tip is where the stroke first gets as far from its start as it ever does (a head drawn as two barbs comes back
    // to the tip between them); what comes after it is the head.
    let farthest = max_of(points.iter().map(|p| dist(first, *p)));
    let tip_at = points.iter().position(|p| dist(first, *p) >= 0.97 * farthest)?;
    let (tip, shaft, head) = (points[tip_at], &points[..=tip_at], &points[tip_at..]);
    let shaft_length = dist(first, tip);
    if shaft_length < MIN_SPAN || tip_at == points.len() - 1 {
        return None;
    }
    let straight = shaft_length / length_of(shaft) >= STRAIGHT && max_of(shaft.iter().map(|p| off_segment(*p, first, tip))) <= 6f64.max(0.08 * shaft_length);
    let (head_length, reach) = (length_of(head), max_of(head.iter().map(|p| dist(tip, *p))));
    // The head is short beside the shaft, stays near the tip, and leaves the line of the shaft (it is no wobble at its end).
    let leaves = max_of(head.iter().map(|p| off_segment(*p, first, tip)));
    (straight && head_length >= 0.12 * shaft_length && head_length <= 0.9 * shaft_length && reach <= 0.45 * shaft_length && leaves >= 0.06 * shaft_length)
        .then_some(Seen { tool: "arrow", from: first, to: tip, rotation: 0.0 })
}

/// The corners of a closed stroke, in the order drawn.
fn corners_of(points: &[P], diagonal: f64) -> Vec<P> {
    // Start the walk at the point farthest from the middle: a corner when there is one, so no corner is split by the seam.
    let n = points.len() as f64;
    let middle = [points.iter().map(|p| p[0]).sum::<f64>() / n, points.iter().map(|p| p[1]).sum::<f64>() / n];
    let mut start = 0;
    for (i, p) in points.iter().enumerate() {
        if dist(middle, *p) > dist(middle, points[start]) {
            start = i;
        }
    }
    let lp: Vec<P> = points[start..].iter().chain(&points[..start]).chain([&points[start]]).copied().collect();
    // The far point of the loop from its start splits it in two open paths, each simplified by itself.
    let mut far = 0;
    for (i, p) in lp.iter().enumerate() {
        if dist(lp[0], *p) > dist(lp[0], lp[far]) {
            far = i;
        }
    }
    let eps = CORNER * diagonal;
    let mut raw = simplify(&lp[..=far], eps);
    raw.pop();
    let mut second = simplify(&lp[far..], eps);
    second.pop();
    raw.extend(second);
    // Vertices that stand almost on each other are one corner; a vertex that hardly turns the path is none.
    let mut merged: Vec<P> = vec![];
    for p in raw {
        if merged.last().is_none_or(|l| dist(*l, p) > 0.12 * diagonal) {
            merged.push(p);
        }
    }
    if merged.len() > 1 && dist(merged[0], merged[merged.len() - 1]) <= 0.12 * diagonal {
        merged.pop();
    }
    let m = merged.len();
    merged.iter().enumerate().filter(|(i, p)| m < 4 || off_segment(**p, merged[(i + m - 1) % m], merged[(i + 1) % m]) > 0.06 * diagonal).map(|(_, p)| *p).collect()
}

/// Each vertex takes one of the `places`, all different, each near enough.
fn sits_on(vertices: &[P], places: &[P], reach: f64) -> bool {
    let mut free: Vec<Option<P>> = places.iter().map(|p| Some(*p)).collect();
    for v in vertices {
        let mut best: Option<usize> = None;
        for (i, place) in free.iter().enumerate() {
            if let Some(place) = place
                && best.is_none_or(|b| dist(*v, *place) < dist(*v, free[b].unwrap()))
            {
                best = Some(i);
            }
        }
        match best {
            Some(b) if dist(*v, free[b].unwrap()) <= reach => free[b] = None,
            _ => return false,
        }
    }
    true
}

fn closed(points: &[P], b: &Box4, diagonal: f64) -> Option<Seen> {
    let (x, y, width, height) = (b.x, b.y, b.width, b.height);
    let (right, bottom, cx, cy) = (x + width, y + height, x + width / 2.0, y + height / 2.0);
    if width < MIN_SPAN / 2.0 || height < MIN_SPAN / 2.0 {
        return None;
    }
    let whole = |tool, rotation| Some(Seen { tool, from: [x, y], to: [right, bottom], rotation });
    let corners = corners_of(points, diagonal);
    let short = width.min(height);
    // How round the stroke is: every point near the ellipse of its box.
    let round = points.iter().map(|p| (((p[0] - cx) / (width / 2.0)).hypot((p[1] - cy) / (height / 2.0)) - 1.0).abs()).sum::<f64>() / points.len() as f64;
    if corners.len() == 4 {
        let is_box = sits_on(&corners, &[[x, y], [right, y], [right, bottom], [x, bottom]], NEAR_CORNER * short);
        let is_diamond = sits_on(&corners, &[[cx, y], [right, cy], [cx, bottom], [x, cy]], NEAR_MIDDLE * short);
        return if is_box != is_diamond { whole(if is_box { "rectangle" } else { "diamond" }, 0.0) } else { None };
    }
    if corners.len() == 3 {
        // The stored triangle stands on the bottom of its box with its tip at the middle of the top. The drawn one may point
        // any of the four ways: two of its corners lie on one side of the box and the third near the middle of the opposite side.
        let ways: Vec<f64> = [
            (0.0, [[cx, y], [right, bottom], [x, bottom]]),
            (PI, [[cx, bottom], [x, y], [right, y]]),
            (PI / 2.0, [[right, cy], [x, bottom], [x, y]]),
            (-PI / 2.0, [[x, cy], [right, y], [right, bottom]]),
        ].into_iter().filter(|(_, places)| sits_on(&corners, places, NEAR * short)).map(|w| w.0).collect();
        let [rotation] = ways.as_slice() else { return None };
        if *rotation == 0.0 || *rotation == PI {
            return whole("triangle", *rotation);
        }
        // Turned a quarter, the box of the stored shape is the drawn box with its sides swapped, about the same middle.
        return Some(Seen { tool: "triangle", from: [cx - height / 2.0, cy - width / 2.0], to: [cx + height / 2.0, cy + width / 2.0], rotation: *rotation });
    }
    // No clear corners: an ellipse when the whole stroke keeps to it.
    let mut ring = points.to_vec();
    ring.push(points[0]);
    let turns = simplify(&ring, 0.02 * diagonal).len() - 1;
    if round <= ROUND && turns >= CURVED {
        return whole("ellipse", 0.0);
    }
    None
}

pub fn recognise(samples: &[P]) -> Option<Seen> {
    let points: Vec<P> = samples.iter().filter(|p| p[0].is_finite() && p[1].is_finite()).copied().collect();
    if points.len() < 4 {
        return None;
    }
    let b = box_of(&points);
    let diagonal = b.width.hypot(b.height);
    if diagonal < MIN_SPAN {
        return None;
    }
    let gap = dist(points[0], points[points.len() - 1]);
    if gap <= CLOSED * diagonal { closed(&points, &b, diagonal) } else { open(&points) }
}

/// A head drawn as a second stroke (owner, U14: with a mouse an arrow is a line, then a ">" at one of its ends). `lines`
/// are the straight lines already drawn, (id, a, b) in canvas units. A short V whose point sits at an end of one of them
/// and opens back along it makes that line an arrow towards that end: (id, true when the tip is its end).
pub fn head_for(samples: &[P], lines: &[(String, P, P)]) -> Option<(String, bool)> {
    let points: Vec<P> = samples.iter().filter(|p| p[0].is_finite() && p[1].is_finite()).copied().collect();
    if points.len() < 3 {
        return None;
    }
    let b = box_of(&points);
    let diagonal = b.width.hypot(b.height);
    if diagonal < MIN_SPAN / 2.0 {
        return None;
    }
    let v = simplify(&points, 0.15 * diagonal);
    let [p, tip, q] = v.as_slice() else { return None };
    let (l1, l2) = (dist(*p, *tip), dist(*tip, *q));
    if l1.min(l2) < 0.3 * l1.max(l2) {
        return None;
    }
    let cos = ((p[0] - tip[0]) * (q[0] - tip[0]) + (p[1] - tip[1]) * (q[1] - tip[1])) / (l1 * l2);
    let angle = cos.clamp(-1.0, 1.0).acos() * 180.0 / PI;
    if !(20.0..=130.0).contains(&angle) {
        return None;
    }
    let open = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    let mut best: Option<(String, bool, f64)> = None;
    for (id, a, b) in lines {
        let length = dist(*a, *b);
        if diagonal > 0.7 * length {
            continue;
        }
        for (end, other, at_end) in [(*b, *a, true), (*a, *b, false)] {
            let near = dist(*tip, end);
            if near > 16f64.max(0.2 * length) || dist(open, other) >= dist(*tip, other) {
                continue;
            }
            if best.as_ref().is_none_or(|b| near < b.2) {
                best = Some((id.clone(), at_end, near));
            }
        }
    }
    best.map(|(id, end, _)| (id, end))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::Value;

    fn fixtures() -> Value {
        serde_json::from_str(include_str!("recognise-fixtures.json")).unwrap()
    }
    /// One of the eight strokes Vela drew with the mouse (recognise-fixtures.json), by name.
    pub fn fixture(name: &str) -> Vec<P> {
        let all = fixtures();
        let stroke = all["strokes"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap().clone();
        stroke["path"].as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect()
    }
    // A hand that is not steady: every point moved a little, the same way on every run.
    fn shaky(points: Vec<P>) -> Vec<P> {
        points.iter().enumerate().map(|(i, [x, y])| [x + 3.0 * (i as f64 * 12.9898).sin(), y + 3.0 * (i as f64 * 78.233).cos()]).collect()
    }
    // The corners joined by straight runs of points, as a drawn outline is sampled.
    fn outline(corners: &[P]) -> Vec<P> {
        let mut out = vec![];
        for (i, c) in corners.iter().enumerate() {
            if i == corners.len() - 1 {
                out.push(*c);
                break;
            }
            let next = corners[i + 1];
            let count = ((next[0] - c[0]).hypot(next[1] - c[1]) / 9.0).round().max(1.0) as usize;
            out.extend((0..count).map(|k| [c[0] + (next[0] - c[0]) * k as f64 / count as f64, c[1] + (next[1] - c[1]) * k as f64 / count as f64]));
        }
        out
    }
    fn tool(points: &[P]) -> Option<&'static str> {
        recognise(points).map(|s| s.tool)
    }
    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() <= 8.0
    }

    #[test]
    fn the_eight_strokes_really_drawn_with_the_mouse() {
        for stroke in fixtures()["strokes"].as_array().unwrap() {
            let name = stroke["name"].as_str().unwrap();
            assert_eq!(tool(&fixture(name)), stroke["expect"].as_str(), "{name}");
        }
    }

    #[test]
    fn a_line_and_an_arrow_keep_their_two_ends_a_shape_takes_the_box_of_the_stroke() {
        let r = |p: P| [p[0].round(), p[1].round()];
        let line = recognise(&fixture("straight-line")).unwrap();
        assert_eq!([r(line.from), r(line.to)], [[330.0, 359.0], [560.0, 381.0]]);
        let arrow = recognise(&fixture("arrow")).unwrap();
        assert_eq!([r(arrow.from), r(arrow.to)], [[620.0, 419.0], [819.0, 341.0]], "the arrow ends at its tip");
        let points = fixture("rough-rectangle");
        let b = recognise(&points).unwrap();
        let min = |i: usize| points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
        assert_eq!([b.from, b.to], [[min(0), min(1)], [max_of(points.iter().map(|p| p[0])), max_of(points.iter().map(|p| p[1]))]]);
    }

    #[test]
    fn unsteady_shapes_of_every_kind_it_names() {
        let circle = |cx: f64, cy: f64, rx: f64, ry: f64, n: usize, phase: f64| (0..n).map(|i| {
            let t = i as f64 / (n - 1) as f64 * 2.0 * PI + phase;
            [cx + rx * t.cos(), cy + ry * t.sin()]
        }).collect::<Vec<P>>();
        let cases = [
            ("rectangle", shaky(outline(&[[100.0, 100.0], [220.0, 100.0], [220.0, 220.0], [100.0, 220.0], [104.0, 103.0]]))),
            ("rectangle", shaky(outline(&[[50.0, 300.0], [50.0, 380.0], [330.0, 380.0], [330.0, 300.0], [53.0, 302.0]]))),
            ("diamond", shaky(outline(&[[200.0, 50.0], [300.0, 150.0], [200.0, 250.0], [100.0, 150.0], [198.0, 54.0]]))),
            ("ellipse", shaky(circle(400.0, 200.0, 70.0, 70.0, 48, 0.0))),
            ("ellipse", shaky(circle(400.0, 500.0, 140.0, 60.0, 60, 1.0))),
        ];
        for (name, points) in cases {
            assert_eq!(tool(&points), Some(name), "{name}");
        }
    }

    #[test]
    fn a_triangle_is_named_whichever_way_it_points_turned_to_match() {
        let up = recognise(&shaky(outline(&[[200.0, 100.0], [300.0, 260.0], [100.0, 260.0], [198.0, 104.0]]))).unwrap();
        let down = recognise(&shaky(outline(&[[100.0, 100.0], [300.0, 100.0], [200.0, 260.0], [103.0, 102.0]]))).unwrap();
        let right = recognise(&shaky(outline(&[[100.0, 100.0], [320.0, 180.0], [100.0, 260.0], [101.0, 104.0]]))).unwrap();
        let left = recognise(&shaky(outline(&[[320.0, 100.0], [320.0, 260.0], [100.0, 180.0], [318.0, 103.0]]))).unwrap();
        assert_eq!([up.tool, down.tool, right.tool, left.tool], ["triangle"; 4]);
        assert_eq!([up.rotation, down.rotation, right.rotation, left.rotation], [0.0, PI, PI / 2.0, -PI / 2.0]);
        let (w, h) = (right.to[0] - right.from[0], right.to[1] - right.from[1]);
        assert!(near(w, 160.0) && near(h, 220.0) && near((right.from[0] + right.to[0]) / 2.0, 210.0) && near((right.from[1] + right.to[1]) / 2.0, 180.0));
    }

    #[test]
    fn what_is_not_clearly_one_of_them_stays_free() {
        let turned = |points: Vec<P>, a: f64| points.into_iter().map(|[x, y]| [200.0 + (x - 200.0) * a.cos() - (y - 200.0) * a.sin(), 200.0 + (x - 200.0) * a.sin() + (y - 200.0) * a.cos()]).collect::<Vec<P>>();
        let free: [(&str, Vec<P>); 8] = [
            ("a square turned by 25 degrees", shaky(outline(&turned(vec![[120.0, 120.0], [280.0, 120.0], [280.0, 280.0], [120.0, 280.0], [122.0, 123.0]], 25f64.to_radians())))),
            ("a zigzag", shaky(outline(&[[100.0, 100.0], [140.0, 180.0], [180.0, 100.0], [220.0, 180.0], [260.0, 100.0], [300.0, 180.0]]))),
            ("a spiral", (0..90).map(|i| { let i = i as f64; [300.0 + (10.0 + i * 1.6) * (i / 8.0).cos(), 300.0 + (10.0 + i * 1.6) * (i / 8.0).sin()] }).collect()),
            ("the letter U", shaky(outline(&[[100.0, 100.0], [100.0, 240.0], [140.0, 280.0], [220.0, 280.0], [260.0, 240.0], [260.0, 100.0]]))),
            ("a short mark", vec![[10.0, 10.0], [14.0, 12.0], [18.0, 15.0], [20.0, 18.0]]),
            ("a rectangle left open on one side", shaky(outline(&[[100.0, 100.0], [300.0, 100.0], [300.0, 220.0], [100.0, 220.0]]))),
            ("a five-sided outline", shaky(outline(&[[200.0, 80.0], [320.0, 170.0], [275.0, 310.0], [125.0, 310.0], [80.0, 170.0], [197.0, 83.0]]))),
            ("a bent line", shaky(outline(&[[100.0, 100.0], [220.0, 110.0], [300.0, 220.0]]))),
        ];
        for (name, points) in free {
            assert_eq!(tool(&points), None, "{name}");
        }
        for bad in [vec![], vec![[0.0, 0.0], [1.0, 1.0]], vec![[f64::NAN, 0.0], [1.0, 1.0], [2.0, 2.0], [3.0, 3.0]]] {
            assert_eq!(tool(&bad), None);
        }
    }

    #[test]
    fn a_v_drawn_at_the_end_of_a_line_makes_it_an_arrow_towards_that_end() {
        let lines = [("L".to_owned(), [0.0, 0.0], [200.0, 0.0])];
        let vee = |tx: f64, dir: f64| vec![[tx - 25.0 * dir, -18.0], [tx - 12.0 * dir, -9.0], [tx, 0.0], [tx - 12.0 * dir, 9.0], [tx - 25.0 * dir, 18.0]];
        assert_eq!(head_for(&vee(200.0, 1.0), &lines), Some(("L".into(), true)));
        assert_eq!(head_for(&vee(0.0, -1.0), &lines), Some(("L".into(), false)));
        assert_eq!(head_for(&vee(200.0, -1.0), &lines), None, "a V that opens away from the line is no head");
        assert_eq!(head_for(&vee(100.0, 1.0), &lines), None, "a V in the middle of the line is no head");
        assert_eq!(head_for(&[[180.0, -10.0], [190.0, -5.0], [200.0, 0.0]], &lines), None, "a straight stroke is no V");
    }
}
