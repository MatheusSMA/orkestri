// ui/src/canvas/rope.js: the hanging line of a connection, a chain of points between two cards that gravity pulls down
// and that swings when an end moves. Every number was fitted to the recorded motion of the reference (rope.js says how):
// 21 points stepped 60 times a second; each step moves a point by its last move times DAMPING plus GRAVITY, then pulls
// neighbours back to the rest distance ITERATIONS times. In f64, as the JS computes, so the recording replays exactly.
use super::Frame;

pub const SEGMENTS: usize = 20;
pub const STEP_MS: f64 = 1000.0 / 60.0;
pub const GRAVITY: f64 = 1600.0 / 3600.0;
pub const DAMPING: f64 = 0.965;
pub const SLACK: f64 = 1.05;
pub const ITERATIONS: usize = 8;
const QUIET: f64 = 0.005;
/// Routing "around the cards": the distance the reference keeps between a line and a card in its way.
pub const CLEARANCE: f64 = 20.0;

pub type P = [f64; 2];

#[derive(Clone, Debug)]
pub struct Rope {
    pub points: Vec<P>,
    pub previous: Vec<P>,
}

fn sides(f: &Frame) -> [P; 4] {
    [[f.x + f.width / 2.0, f.y], [f.x + f.width, f.y + f.height / 2.0], [f.x + f.width / 2.0, f.y + f.height], [f.x, f.y + f.height / 2.0]]
}

/// Where a connection meets its two cards: the pair of side middles, one of each card, nearest to each other.
pub fn anchors(from: &Frame, to: &Frame) -> [P; 2] {
    let mut best: Option<(P, P, f64)> = None;
    for a in sides(from) {
        for b in sides(to) {
            let d = (b[0] - a[0]).hypot(b[1] - a[1]);
            if best.is_none_or(|(_, _, bd)| d < bd) {
                best = Some((a, b, d));
            }
        }
    }
    let (a, b, _) = best.unwrap();
    [a, b]
}

pub fn straight(a: P, b: P) -> Rope {
    let n = SEGMENTS as f64;
    let points: Vec<P> = (0..=SEGMENTS).map(|i| [a[0] + (b[0] - a[0]) * i as f64 / n, a[1] + (b[1] - a[1]) * i as f64 / n]).collect();
    Rope { previous: points.clone(), points }
}

// ponytail: a plain push after the pulls (rope.js `pushOut`); not the reference's rule, it drifts up to 17 px from it.
fn push_out(p: &mut P, f: &Frame) {
    let left = p[0] - (f.x - CLEARANCE);
    let right = f.x + f.width + CLEARANCE - p[0];
    let top = p[1] - (f.y - CLEARANCE);
    let bottom = f.y + f.height + CLEARANCE - p[1];
    if left <= 0.0 || right <= 0.0 || top <= 0.0 || bottom <= 0.0 {
        return;
    }
    let least = left.min(right).min(top).min(bottom);
    if least == bottom {
        p[1] += bottom
    } else if least == top {
        p[1] -= top
    } else if least == left {
        p[0] -= left
    } else {
        p[0] += right
    }
}

/// One step of 1/60 s with the ends held at a and b; answers the longest move of a point. `around` are the cards the
/// line must not cross (routing "avoidNodes").
pub fn step(rope: &mut Rope, a: P, b: P, around: &[Frame]) -> f64 {
    let Rope { points, previous } = rope;
    let last = points.len() - 1;
    let rest = (b[0] - a[0]).hypot(b[1] - a[1]) * SLACK / last as f64;
    for i in 1..last {
        let [x, y] = points[i];
        let before = previous[i];
        points[i] = [x + (x - before[0]) * DAMPING, y + (y - before[1]) * DAMPING + GRAVITY];
        previous[i] = [x, y];
    }
    points[0] = a;
    points[last] = b;
    for _ in 0..ITERATIONS {
        for i in 0..last {
            let (p, q) = (points[i], points[i + 1]);
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            let length = match dx.hypot(dy) {
                0.0 => 1e-6,
                l => l,
            };
            let pull = (length - rest) / length / 2.0;
            if i > 0 {
                points[i] = [p[0] + dx * pull, p[1] + dy * pull];
            }
            if i + 1 < last {
                points[i + 1] = [q[0] - dx * pull, q[1] - dy * pull];
            }
        }
    }
    if !around.is_empty() {
        for p in &mut points[1..last] {
            for f in around {
                push_out(p, f);
            }
        }
    }
    (1..last).map(|i| (points[i][0] - previous[i][0]).abs().max((points[i][1] - previous[i][1]).abs())).fold(0.0, f64::max)
}

pub fn is_quiet(moved: f64) -> bool {
    moved < QUIET
}

/// The chain between a and b after it stopped moving, from a straight start (at most 20 s of motion).
pub fn settled(a: P, b: P, around: &[Frame]) -> Rope {
    let mut rope = straight(a, b);
    for _ in 0..1200 {
        if is_quiet(step(&mut rope, a, b, around)) {
            break;
        }
    }
    rope
}

/// A piece of a drawn path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(P),
    Line(P),
    Quad(P, P),
    Cubic(P, P, P),
}

/// Routing "circuit": straight pieces with right angles and corners of radius 10. The line leaves the facing sides of the
/// two cards and turns half way. ponytail: observed for cards side by side only; one above the other is the same turned.
pub fn circuit(from: &Frame, to: &Frame) -> Vec<Seg> {
    let apart = to.x >= from.x + from.width || from.x >= to.x + to.width || !(to.y >= from.y + from.height || from.y >= to.y + to.height);
    let (fx, fy) = (from.x + from.width / 2.0, from.y + from.height / 2.0);
    let (tx, ty) = (to.x + to.width / 2.0, to.y + to.height / 2.0);
    // u runs along the direction the line leaves in, v across it.
    let (a, b) = if apart {
        ([if tx >= fx { from.x + from.width } else { from.x }, fy], [if tx >= fx { to.x } else { to.x + to.width }, ty])
    } else {
        ([if ty >= fy { from.y + from.height } else { from.y }, fx], [if ty >= fy { to.y } else { to.y + to.height }, tx])
    };
    let point = |u: f64, v: f64| if apart { [u, v] } else { [v, u] };
    if a[1] == b[1] {
        return vec![Seg::Move(point(a[0], a[1])), Seg::Line(point(b[0], b[1]))];
    }
    let turn = (a[0] + b[0]) / 2.0;
    let du = if b[0] < a[0] { -1.0 } else { 1.0 };
    let dv = if b[1] > a[1] { 1.0 } else { -1.0 };
    let r = 10f64.min((b[0] - a[0]).abs() / 2.0).min((b[1] - a[1]).abs() / 2.0);
    vec![
        Seg::Move(point(a[0], a[1])),
        Seg::Line(point(turn - du * r, a[1])),
        Seg::Quad(point(turn, a[1]), point(turn, a[1] + dv * r)),
        Seg::Line(point(turn, b[1] - dv * r)),
        Seg::Quad(point(turn, b[1]), point(turn + du * r, b[1])),
        Seg::Line(point(b[0], b[1])),
    ]
}

/// The point a piece of a path ends at.
pub fn end_of(s: Seg) -> P {
    match s {
        Seg::Move(p) | Seg::Line(p) | Seg::Quad(_, p) | Seg::Cubic(_, _, p) => p,
    }
}

/// Own (owner request 2026-11-26, BUGS #328): a circuit between two chosen places of the cards' borders, `na` and `nb`
/// the way out of each side: 20 px straight out of each, then right angles turning half way, corners of radius 10.
pub fn circuit_between(a: P, na: P, b: P, nb: P) -> Vec<Seg> {
    let (oa, ob) = ([a[0] + na[0] * 20.0, a[1] + na[1] * 20.0], [b[0] + nb[0] * 20.0, b[1] + nb[1] * 20.0]);
    let turn = if na[0] != 0.0 {
        let x = (oa[0] + ob[0]) / 2.0;
        [[x, oa[1]], [x, ob[1]]]
    } else {
        let y = (oa[1] + ob[1]) / 2.0;
        [[oa[0], y], [ob[0], y]]
    };
    rounded(&[a, oa, turn[0], turn[1], ob, b], 10.0)
}

/// The way out of a card's side at a place given as fractions of its frame.
pub fn way_out(f: [f64; 2]) -> P {
    if f[0] <= 0.0 { [-1.0, 0.0] } else if f[0] >= 1.0 { [1.0, 0.0] } else if f[1] <= 0.0 { [0.0, -1.0] } else { [0.0, 1.0] }
}

/// A polyline with its corners rounded (radius at most half of each piece), repeated points dropped.
fn rounded(points: &[P], radius: f64) -> Vec<Seg> {
    let mut p: Vec<P> = vec![];
    for q in points {
        if p.last().is_none_or(|l: &P| (l[0] - q[0]).abs() + (l[1] - q[1]).abs() > 1e-9) {
            p.push(*q);
        }
    }
    // A point on the straight line between its neighbours is no corner.
    let mut i = 1;
    while i + 1 < p.len() {
        let (a, c, b) = (p[i - 1], p[i], p[i + 1]);
        if ((c[0] - a[0]) * (b[1] - c[1]) - (c[1] - a[1]) * (b[0] - c[0])).abs() < 1e-9 { p.remove(i); } else { i += 1; }
    }
    let mut out = vec![Seg::Move(p[0])];
    for i in 1..p.len().saturating_sub(1) {
        let (a, c, b) = (p[i - 1], p[i], p[i + 1]);
        let (la, lb) = ((c[0] - a[0]).hypot(c[1] - a[1]), (b[0] - c[0]).hypot(b[1] - c[1]));
        let r = radius.min(la / 2.0).min(lb / 2.0);
        out.push(Seg::Line([c[0] - (c[0] - a[0]) / la * r, c[1] - (c[1] - a[1]) / la * r]));
        out.push(Seg::Quad(c, [c[0] + (b[0] - c[0]) / lb * r, c[1] + (b[1] - c[1]) / lb * r]));
    }
    out.push(Seg::Line(*p.last().unwrap()));
    out
}

/// The drawn line: one smooth curve through the points, each piece a cubic whose control points are a sixth of the way
/// along the line between the neighbours on each side.
pub fn path_of(points: &[P]) -> Vec<Seg> {
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    let mut out = vec![Seg::Move(points[0])];
    for i in 0..points.len() as isize - 1 {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        out.push(Seg::Cubic(
            [p1[0] + (p2[0] - p0[0]) / 6.0, p1[1] + (p2[1] - p0[1]) / 6.0],
            [p2[0] - (p3[0] - p1[0]) / 6.0, p2[1] - (p3[1] - p1[1]) / 6.0],
            p2,
        ));
    }
    out
}

/// The path as the reference writes it (two decimals), as rope.js `pathOf` and `circuit` answer it.
#[cfg(test)]
pub fn svg(path: &[Seg]) -> String {
    let f = |p: P| format!("{:.2} {:.2}", p[0], p[1]);
    let parts: Vec<String> = path
        .iter()
        .map(|s| match *s {
            Seg::Move(p) => format!("M {}", f(p)),
            Seg::Line(p) => format!("L {}", f(p)),
            Seg::Quad(c, p) => format!("Q {} {}", f(c), f(p)),
            Seg::Cubic(a, b, p) => format!("C {}, {}, {}", f(a), f(b), f(p)),
        })
        .collect();
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    // BUGS #328: a circuit between chosen places leaves each side straight out, turns at right angles half way, and
    // ends exactly on them.
    #[test]
    fn a_circuit_runs_between_the_places_chosen() {
        let path = super::circuit_between([100.0, 50.0], [1.0, 0.0], [300.0, 150.0], [-1.0, 0.0]);
        assert_eq!(super::end_of(path[0]), [100.0, 50.0]);
        assert_eq!(super::end_of(*path.last().unwrap()), [300.0, 150.0]);
        assert_eq!(super::svg(&path), "M 100.00 50.00 L 190.00 50.00 Q 200.00 50.00 200.00 60.00 L 200.00 140.00 Q 200.00 150.00 210.00 150.00 L 300.00 150.00");
        assert_eq!(super::way_out([0.5, 1.0]), [0.0, 1.0]);
        assert_eq!(super::way_out([0.0, 0.3]), [-1.0, 0.0]);
    }

    // rope.test.cjs, against rope-reference.json (one recorded connection, frame by frame, dragged 300 px and released).
    use super::*;
    use serde_json::Value;

    fn reference() -> Value {
        serde_json::from_str(include_str!("../../assets/reference/rope-reference.json")).unwrap()
    }
    fn frames(r: &Value) -> Vec<(f64, Vec<P>)> {
        r["samples"].as_array().unwrap().iter().map(|s| {
            let flat: Vec<f64> = s["points"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            (s["t"].as_f64().unwrap(), flat.chunks(2).map(|c| [c[0], c[1]]).collect())
        }).collect()
    }
    fn gap(ours: &[P], theirs: &[P]) -> f64 {
        ours.iter().zip(theirs).map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs())).fold(0.0, f64::max)
    }
    fn ends(points: &[P]) -> (P, P) {
        (points[0], *points.last().unwrap())
    }
    fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
        Frame { x, y, width, height }
    }

    #[test]
    fn the_recording_is_a_chain_of_21_points_per_frame() {
        let f = frames(&reference());
        assert!(f.len() > 100);
        assert!(f.iter().all(|(_, p)| p.len() == 21));
    }

    #[test]
    fn drag_and_release_replayed_stays_within_005_px() {
        let f = frames(&reference());
        let mut rope = Rope { points: f[0].1.clone(), previous: f[0].1.clone() };
        let (mut steps, mut worst) = (0, 0.0f64);
        for k in 1..f.len() {
            if f[k].1[1..20] == f[k - 1].1[1..20] {
                continue; // only an end was redrawn: no step was taken
            }
            let (a, b) = ends(&f[k].1);
            step(&mut rope, a, b, &[]);
            steps += 1;
            worst = worst.max(gap(&rope.points, &f[k].1));
        }
        assert!(steps > 150, "{steps} steps");
        assert!(worst < 0.05, "worst {worst}");
    }

    #[test]
    fn after_the_release_it_swings_and_rests_as_recorded() {
        let r = reference();
        let f = frames(&r);
        let last = f.last().unwrap().1.clone();
        let held = |p: &[P]| ends(p) == ends(&last);
        let from = (1..f.len()).find(|&k| f[k].0 > r["releasedAtMs"].as_f64().unwrap() && held(&f[k].1) && held(&f[k - 1].1)).unwrap();
        let mut rope = Rope { points: f[from].1.clone(), previous: f[from - 1].1.clone() };
        let (a, b) = ends(&last);
        let mut worst = 0.0f64;
        for k in from + 1..f.len() {
            step(&mut rope, a, b, &[]);
            worst = worst.max(gap(&rope.points, &f[k].1));
        }
        assert!(f.len() - from > 100);
        assert!(f.last().unwrap().0 - f[from].0 > 1500.0);
        assert!(worst < 0.05, "worst {worst}");
        assert!(gap(&rope.points, &last) < 0.02);
        assert!((0..60).any(|_| is_quiet(step(&mut rope, a, b, &[]))));
    }

    #[test]
    fn a_line_left_to_fall_rests_within_1_px_of_the_recorded_rest() {
        let f = frames(&reference());
        for points in [&f[0].1, &f.last().unwrap().1] {
            let (a, b) = ends(points);
            assert!(gap(&settled(a, b, &[]).points, points) < 1.0);
        }
    }

    #[test]
    fn the_drawn_path_has_the_form_of_the_recorded_one() {
        let r = reference();
        let f = frames(&r);
        let ours = svg(&path_of(&f[0].1));
        let theirs = r["firstPath"].as_str().unwrap();
        let numbers = |d: &str| -> Vec<f64> { d.split([' ', ',']).filter_map(|t| t.parse().ok()).collect() };
        let shape = |d: &str| d.split([' ', ',']).map(|t| if t.parse::<f64>().is_ok() { "#" } else { t }).collect::<Vec<_>>().join(" ");
        assert_eq!(shape(&ours), shape(theirs));
        for (a, b) in numbers(&ours).iter().zip(numbers(theirs)) {
            assert!((a - b).abs() <= 0.011, "{a} for {b}");
        }
    }

    #[test]
    fn the_ends_sit_on_the_nearest_side_middles() {
        let note = frame(60.0, 100.0, 260.0, 220.0);
        let below = frame(420.0, 460.0, 480.0, 280.0);
        let terminal = |x| frame(x, 100.0, 480.0, 300.0);
        assert_eq!(anchors(&terminal(420.0), &below), [[660.0, 400.0], [660.0, 460.0]]);
        assert_eq!(anchors(&terminal(420.0), &note), [[420.0, 250.0], [320.0, 210.0]]);
        assert_eq!(anchors(&terminal(720.0), &below), [[960.0, 400.0], [900.0, 600.0]]);
        assert_eq!(anchors(&terminal(720.0), &note), [[720.0, 250.0], [320.0, 210.0]]);
        assert_eq!(anchors(&terminal(600.0), &below)[1], [660.0, 460.0]);
        assert_eq!(anchors(&terminal(620.0), &below)[1], [900.0, 600.0]);
    }

    #[test]
    fn circuit_routing_writes_the_recorded_paths() {
        let left = frame(60.0, 250.0, 260.0, 220.0);
        let right = frame(700.0, 250.0, 260.0, 220.0);
        let below = frame(380.0, 560.0, 260.0, 200.0);
        assert_eq!(svg(&circuit(&left, &right)), "M 320.00 360.00 L 700.00 360.00");
        assert_eq!(svg(&circuit(&left, &below)), "M 320.00 360.00 L 340.00 360.00 Q 350.00 360.00 350.00 370.00 L 350.00 650.00 Q 350.00 660.00 360.00 660.00 L 380.00 660.00");
    }

    #[test]
    fn a_line_routed_around_rests_clear_of_a_card_in_its_way() {
        let middle = frame(380.0, 250.0, 260.0, 220.0);
        let (a, b) = ([320.0, 360.0], [700.0, 360.0]);
        let around = settled(a, b, &[middle]).points;
        let behind = settled(a, b, &[]).points;
        let inside = |p: &P| p[0] > middle.x && p[0] < middle.x + middle.width && p[1] > middle.y && p[1] < middle.y + middle.height;
        assert!(behind.iter().any(inside));
        assert!(!around.iter().any(inside));
        let under: Vec<&P> = around.iter().filter(|p| p[0] > middle.x && p[0] < middle.x + middle.width).collect();
        assert!(under.len() > 5 && under.iter().all(|p| (p[1] - 490.0).abs() < 1.5));
    }

    // BUGS #657: a link with fixed ends goes around its own two cards, and still comes to rest (a line that never does
    // keeps the window repainting), with the cards apart, close or touching.
    #[test]
    fn a_line_around_its_own_cards_comes_to_rest() {
        let card = |x: f64, y: f64| Frame { x, y, width: 300.0, height: 220.0 };
        let a = card(100.0, 150.0);
        for b in [card(700.0, 450.0), card(410.0, 150.0), card(430.0, 380.0), card(400.0, 150.0)] {
            for (fx, fy) in [(0.35, 0.0), (0.35, 1.0), (1.0, 0.68), (0.0, 0.3)] {
                let (from, to) = ([a.x + a.width, a.y + a.height / 2.0], [b.x + b.width * fx, b.y + b.height * fy]);
                let mut rope = straight(from, to);
                let mut quiet = 0; // steps in a row, as the canvas counts them (`REST_STEPS`)
                for _ in 0..1200 {
                    quiet = if is_quiet(step(&mut rope, from, to, &[a, b])) { quiet + 1 } else { 0 };
                    if quiet == 30 {
                        break;
                    }
                }
                assert_eq!(quiet, 30, "to {b:?} at {fx},{fy}: never at rest");
                assert_eq!((rope.points[0], rope.points[SEGMENTS]), (from, to));
            }
        }
    }
}
