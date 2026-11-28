// ui/src/shell/slide.js: the slide of the sidebar when it is closed or opened, as recorded on the reference: its width
// follows a spring with no overshoot of angular frequency OMEGA per second. Closing, the sidebar is taken away when
// HIDDEN px are left; opening, it starts from there.
pub const MIN: f32 = 260.0;
pub const MAX: f32 = 480.0;
pub const HIDDEN: f32 = 52.0;
const OMEGA: f32 = 21.3;

/// The width `seconds` after a slide from `from` to `to` began.
pub fn width(from: f32, to: f32, seconds: f32) -> f32 {
    let t = seconds.max(0.0) * OMEGA;
    to + (from - to) * (1.0 + t) * (-t).exp()
}

#[cfg(test)]
mod tests {
    // slide.test.cjs: the recorded width per frame (sidebar-reference.json) against the curve. The recording does not say
    // when the slide began, only when each frame was seen: the start is searched from 160 ms before the first frame to 10 ms after.
    use super::*;
    use serde_json::Value;

    fn reference() -> Value {
        serde_json::from_str(include_str!("../../assets/reference/sidebar-reference.json")).unwrap()
    }
    fn frames(v: &Value) -> Vec<(f32, f32)> {
        v.as_array().unwrap().iter().map(|f| (f[0].as_f64().unwrap() as f32, f[1].as_f64().unwrap() as f32)).collect()
    }
    fn worst(frames: &[(f32, f32)], width: impl Fn(f32) -> f32) -> f32 {
        let mut best = f32::INFINITY;
        let mut start = frames[0].0 - 160.0;
        while start <= frames[0].0 + 10.0 {
            best = best.min(frames.iter().map(|(t, w)| (width((t - start) / 1000.0) - w).abs()).fold(0.0, f32::max));
            start += 0.5;
        }
        best
    }

    #[test]
    fn the_recording_holds_a_closing_and_an_opening_of_the_260_px_sidebar() {
        let r = reference();
        let (closing, opening) = (frames(&r["closing"]), frames(&r["opening"]));
        assert!(closing.len() >= 20 && opening.len() >= 50);
        assert_eq!(closing[0].1, 260.0);
        assert_eq!(opening.last().unwrap().1, 260.0);
    }

    #[test]
    fn closing_follows_the_recorded_widths_within_3_px_until_taken_away_near_52() {
        let r = reference();
        let (closing, opening) = (frames(&r["closing"]), frames(&r["opening"]));
        assert!(worst(&closing, |s| width(260.0, 0.0, s)) < 3.0);
        assert!((closing.last().unwrap().1 - HIDDEN).abs() < 1.0 && (opening[0].1 - HIDDEN).abs() < 1.0);
    }

    #[test]
    fn opening_follows_the_recorded_widths_within_3_px_and_ends_at_260() {
        let opening = frames(&reference()["opening"]);
        assert!(worst(&opening, |s| width(0.0, 260.0, s)) < 3.0);
        assert!(260.0 - width(0.0, 260.0, 0.7) < 0.01);
    }

    #[test]
    fn a_slower_or_faster_spring_does_not_follow_the_recording() {
        let opening = frames(&reference()["opening"]);
        assert!(worst(&opening, |s| width(0.0, 260.0, s * 0.8)) > 3.0 && worst(&opening, |s| width(0.0, 260.0, s * 1.25)) > 3.0);
    }
}
