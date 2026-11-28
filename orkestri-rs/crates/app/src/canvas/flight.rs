// Own (owner request 2026-11-22, BUGS #141, #144): what a connection does when a message goes through it. Four ways, each
// with its own curve and time, which the person does not choose (the style carries them; a theme may set them):
//   pulse   a message runs along the rope from the end that sent it to the other, in the link's colour, on a curve: a
//           bright head with a long tail that fades; then it runs back (a round trip); the reply does the same from its end
//   dot     the head alone, there and back
//   glow    the whole rope fades in, glows, and fades out until it is out
//   normal  nothing moves: the rope is solid in the link's colour while it is in use (BUGS #107), as it was before; the
//           only way that makes it solid, as the colour would hide the others
// The person picks the way (`linkAnimation`); a theme names its own way, curve and time in `linkAnimation` of its entry.
use eframe::egui::{self, Color32, Pos2, Shape, Stroke};
use serde_json::Value;
use std::time::Duration;

/// The longest a trip may take (the limit of a theme's `ms`): flights older than this are forgotten.
pub const LONGEST: Duration = Duration::from_millis(3000);
const TAIL_STEPS: usize = 24;
/// Where in the time of a glow it is brightest.
const PEAK: f32 = 0.4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    Pulse,
    Dot,
    Glow,
    Normal,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Pulse, Style::Dot, Style::Glow, Style::Normal];

    pub fn id(self) -> &'static str {
        match self {
            Style::Pulse => "pulse",
            Style::Dot => "dot",
            Style::Glow => "glow",
            Style::Normal => "normal",
        }
    }

    /// `off` is what `normal` was called when it was first made.
    fn of(id: &str) -> Option<Style> {
        Some(match id {
            "pulse" => Style::Pulse,
            "dot" => Style::Dot,
            "glow" => Style::Glow,
            "normal" | "off" => Style::Normal,
            _ => return None,
        })
    }

    /// What the style does of itself: the curve and the milliseconds of one trip (a glow's whole time).
    fn preset(self) -> (Curve, f32) {
        match self {
            Style::Pulse => (Curve::Ease, 2600.0),
            Style::Dot => (Curve::Ease, 1600.0),
            Style::Glow => (Curve::Ease, 1400.0),
            Style::Normal => (Curve::Ease, 0.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Curve {
    Ease,
    Out,
    Linear,
}

/// What a connection does now: its way, the curve and the milliseconds of one trip.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Anim {
    pub style: Style,
    pub curve: Curve,
    pub ms: f32,
}

impl Anim {
    /// A way with the curve and time it carries.
    pub fn of(style: Style) -> Anim {
        let (curve, ms) = style.preset();
        Anim { style, curve, ms }
    }

    /// Whether something runs for a while at all (`normal` does not).
    pub fn moves(self) -> bool {
        self.style != Style::Normal
    }
}

/// What the preferences and the theme in use (`linkAnimation` of its entry, null when it says none) ask for. The way is
/// the person's, else the theme's, else the pulse; the curve and the time the theme's, else the way's own.
pub fn setting(preferences: &Value, theme: &Value) -> Anim {
    let style = [&preferences["linkAnimation"], &theme["style"]].iter().find_map(|v| v.as_str().and_then(Style::of)).unwrap_or(Style::Pulse);
    let mut anim = Anim::of(style);
    if let Some(curve) = theme["curve"].as_str().and_then(|c| [("ease", Curve::Ease), ("out", Curve::Out), ("linear", Curve::Linear)].into_iter().find(|(id, _)| *id == c)) {
        anim.curve = curve.1;
    }
    if style != Style::Normal && let Some(ms) = theme["ms"].as_f64() {
        anim.ms = ms.clamp(200.0, 3000.0) as f32;
    }
    anim
}

/// How far along the way it is (0 to 1) when `t` of the time has passed.
pub fn ease(curve: Curve, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match curve {
        Curve::Linear => t,
        Curve::Out => 1.0 - (1.0 - t).powi(3),
        Curve::Ease => if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 },
    }
}

/// How lit a glow is when `t` of its time has passed: 0, fading in to 1 at the peak, fading out to 0 (out).
pub fn glow(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < PEAK { ease(Curve::Ease, t / PEAK) } else { 1.0 - ease(Curve::Ease, (t - PEAK) / (1.0 - PEAK)) }
}

pub fn length(points: &[Pos2]) -> f32 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The part of the line between the distances `from` and `to` along it (both clipped to the line).
pub fn slice(points: &[Pos2], from: f32, to: f32) -> Vec<Pos2> {
    let (mut out, mut at) = (vec![], 0.0);
    for w in points.windows(2) {
        let long = w[0].distance(w[1]);
        let (start, end) = (at, at + long);
        at = end;
        if long == 0.0 || end <= from || start >= to {
            continue;
        }
        let point = |d: f32| w[0].lerp(w[1], ((d - start) / long).clamp(0.0, 1.0));
        let (a, b) = (point(from.max(start)), point(to.min(end)));
        if out.last() != Some(&a) {
            out.push(a);
        }
        out.push(b);
    }
    out
}

/// One flight over `points` (the rope from the first end to the second), `forward` or back: `done` is how much of the
/// time has passed. A pulse is a bright head with a long tail that fades, a dot the head alone; both run off the end of the
/// rope and then back, each way in half the time, so that at the end of the time nothing is left on the line. A glow lights
/// the whole rope and puts it out. Normal draws nothing.
pub fn paint(painter: &egui::Painter, points: &[Pos2], forward: bool, anim: Anim, done: f32, color: Color32, z: f32) {
    if !anim.moves() || points.len() < 2 || done >= 1.0 {
        return;
    }
    if anim.style == Style::Glow {
        let lit = glow(done);
        let core = color.lerp_to_gamma(Color32::WHITE, 0.35 * lit);
        for (width, alpha) in [(11.0, 0.10), (6.5, 0.22), (3.0, 0.95)] {
            painter.add(Shape::line(points.to_vec(), Stroke::new(width * z, (if width < 4.0 { core } else { color }).gamma_multiply(alpha * lit))));
        }
        return;
    }
    // There, then back: the second half of the time runs the other way.
    let (done, forward) = if done < 0.5 { (done * 2.0, forward) } else { ((done - 0.5) * 2.0, !forward) };
    let owned: Vec<Pos2>;
    let line = if forward { points } else {
        owned = points.iter().rev().copied().collect();
        &owned
    };
    let total = length(line);
    // A long trail, as long as the rope up to 780 px (at least 300): on a short rope it lights all of it as the head goes.
    let tail = if anim.style == Style::Pulse { total.clamp(300.0 * z, 780.0 * z) } else { 0.0 };
    // The head runs off the end by what of the tail can be seen (a trail longer than the rope is clipped to it), so a short
    // rope is not left empty for most of each way.
    let head = ease(anim.curve, done) * (total + tail.min(total));
    if anim.style == Style::Pulse {
        for i in 0..TAIL_STEPS {
            let (a, b) = (head - tail * (1.0 - i as f32 / TAIL_STEPS as f32), head - tail * (1.0 - (i + 1) as f32 / TAIL_STEPS as f32));
            let part = slice(line, a.max(0.0), b.min(total));
            if part.len() > 1 {
                let fade = (i + 1) as f32 / TAIL_STEPS as f32;
                painter.add(Shape::line(part.clone(), Stroke::new((5.0 + 9.0 * fade) * z, color.gamma_multiply(0.14 * fade * fade))));
                painter.add(Shape::line(part, Stroke::new((1.5 + 3.5 * fade) * z, color.gamma_multiply(fade * fade))));
            }
        }
    }
    if head <= total + 0.5 {
        let at = slice(line, head, total).first().copied().unwrap_or(line[line.len() - 1]);
        painter.circle_filled(at, 10.0 * z, color.gamma_multiply(0.25));
        painter.circle_filled(at, 4.4 * z, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line() -> Vec<Pos2> {
        vec![Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0)]
    }

    #[test]
    fn a_curve_goes_from_zero_to_one() {
        for curve in [Curve::Ease, Curve::Out, Curve::Linear] {
            assert_eq!((ease(curve, 0.0), ease(curve, 1.0)), (0.0, 1.0), "{curve:?}");
            assert!(ease(curve, 0.5) > 0.0 && ease(curve, 0.5) < 1.0 + f32::EPSILON);
        }
        assert!(ease(Curve::Ease, 0.25) < 0.25 && ease(Curve::Ease, 0.75) > 0.75, "slow at the ends");
        assert!(ease(Curve::Out, 0.25) > 0.25, "fast first");
        assert_eq!(ease(Curve::Linear, 5.0), 1.0);
    }

    #[test]
    fn a_glow_fades_in_peaks_and_goes_out() {
        assert_eq!((glow(0.0), glow(PEAK), glow(1.0)), (0.0, 1.0, 0.0));
        assert!(glow(0.2) > 0.0 && glow(0.2) < 1.0 && glow(0.7) > 0.0 && glow(0.7) < 1.0);
        assert!(glow(PEAK - 0.05) < 1.0 && glow(PEAK + 0.05) < 1.0);
    }

    #[test]
    fn a_slice_follows_the_corner() {
        assert_eq!(length(&line()), 20.0);
        assert_eq!(slice(&line(), 5.0, 15.0), [Pos2::new(5.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 5.0)]);
        assert_eq!(slice(&line(), 12.0, 99.0), [Pos2::new(10.0, 2.0), Pos2::new(10.0, 10.0)]);
        assert!(slice(&line(), 30.0, 40.0).is_empty());
    }

    // The way is the person's, else the theme's, else the pulse; the curve and the time are the theme's, else the way's own,
    // and are never read from the preferences.
    #[test]
    fn the_way_is_chosen_and_the_curve_and_time_come_with_it() {
        let none = Value::Null;
        assert_eq!(setting(&json!({}), &none), Anim { style: Style::Pulse, curve: Curve::Ease, ms: 2600.0 });
        assert_eq!(setting(&json!({ "linkAnimation": "glow" }), &none), Anim { style: Style::Glow, curve: Curve::Ease, ms: 1400.0 });
        assert_eq!(setting(&json!({ "linkAnimation": "off" }), &none).style, Style::Normal, "its first name");
        assert!(!setting(&json!({ "linkAnimation": "normal" }), &none).moves());
        assert_eq!(setting(&json!({ "linkAnimation": "nonsense" }), &none).style, Style::Pulse);
        let theme = json!({ "style": "dot", "curve": "out", "ms": 90000 });
        assert_eq!(setting(&json!({}), &theme), Anim { style: Style::Dot, curve: Curve::Out, ms: 3000.0 }, "a theme sets all three");
        assert_eq!(setting(&json!({ "linkAnimation": "glow", "linkAnimationMs": 5 }), &theme), Anim { style: Style::Glow, curve: Curve::Out, ms: 3000.0 }, "the person's way wins; no time of theirs");
        assert_eq!(setting(&json!({}), &json!({ "ms": 5 })).ms, 200.0);
        assert_eq!(setting(&json!({ "linkAnimation": "normal" }), &theme).ms, 0.0);
        assert!(Style::ALL.iter().all(|s| Style::of(s.id()) == Some(*s)));
    }
}
