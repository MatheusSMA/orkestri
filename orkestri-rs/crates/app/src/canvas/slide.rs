//! Own (owner request 2026-12-22, BUGS #637: "deixa o movimento do canvas no trackpad suave tipo apple pra todos"): what
//! the wheel and the trackpad move is given to the camera over a few frames, not in the steps it comes in, and on Linux,
//! where the system sends nothing once the fingers leave the trackpad, the canvas glides on and slows down by itself
//! (Windows and macOS send that movement themselves). Screen pixels and milliseconds.
use eframe::egui::Pos2;
use std::collections::VecDeque;

/// How fast what is left is given: two thirds of it in this long.
const EASE: f64 = 28.0;
/// No movement for this long: the fingers left the trackpad.
const LIFTED: f64 = 36.0;
/// How long the glide takes to lose two thirds of its speed.
const FRICTION: f64 = 325.0;

#[derive(Default)]
pub struct Slide {
    left: (f64, f64),
    /// The zoom left to give (its logarithm: steps add up), and about which point.
    zoom: f64,
    about: Pos2,
    /// The last moves of the trackpad: when, and by how much.
    moves: VecDeque<(f64, f64, f64)>,
    /// The glide's speed.
    speed: Option<(f64, f64)>,
    last: Option<f64>,
}

/// What a frame moves the camera by.
pub struct Step { pub by: (f64, f64), pub zoom: f64, pub about: Pos2 }

impl Slide {
    /// Moved by the wheel or a trackpad; `glides`: a trackpad whose glide is ours to make.
    pub fn push(&mut self, dx: f64, dy: f64, now: f64, glides: bool) {
        self.speed = None;
        self.left = (self.left.0 + dx, self.left.1 + dy);
        if glides {
            self.moves.push_back((now, dx, dy));
            while self.moves.front().is_some_and(|m| now - m.0 > 90.0) { self.moves.pop_front(); }
        } else { self.moves.clear(); }
    }
    /// Pinched by `factor` about `at`.
    pub fn pinch(&mut self, factor: f64, at: Pos2) {
        if !(factor.is_finite() && factor > 0.0) { return; }
        (self.speed, self.zoom, self.about) = (None, self.zoom + factor.ln(), at);
        self.moves.clear();
    }

    /// The fingers left it moving.
    pub fn gliding(&self) -> bool { self.speed.is_some() }

    /// This frame's part; None once it is at rest.
    pub fn step(&mut self, now: f64) -> Option<Step> {
        if self.left == (0.0, 0.0) && self.zoom == 0.0 && self.moves.is_empty() && self.speed.is_none() { self.last = None; return None; }
        let dt = (now - self.last.replace(now).unwrap_or(now - 16.0)).clamp(0.0, 50.0);
        let part = |left: &mut f64, rest: f64| { let by = if left.abs() < rest { *left } else { *left * (1.0 - (-dt / EASE).exp()) }; *left -= by; by };
        let mut by = (part(&mut self.left.0, 0.25), part(&mut self.left.1, 0.25));
        let zoom = part(&mut self.zoom, 0.0005).exp();
        if let (Some(first), Some(end)) = (self.moves.front(), self.moves.back()) && now - end.0 > LIFTED {
            let over = (end.0 - first.0).max(30.0);
            let (x, y) = self.moves.iter().skip(1).fold((0.0, 0.0), |s, m| (s.0 + m.1, s.1 + m.2));
            let (x, y) = (x / over, y / over);
            let fast = x.hypot(y);
            // Slower than this, the fingers had stopped before they left.
            if fast > 0.15 { let k = (6.0 / fast).min(1.0); self.speed = Some((x * k, y * k)); }
            self.moves.clear();
        }
        if let Some(v) = &mut self.speed {
            let slower = (-dt / FRICTION).exp();
            by = (by.0 + v.0 * FRICTION * (1.0 - slower), by.1 + v.1 * FRICTION * (1.0 - slower));
            *v = (v.0 * slower, v.1 * slower);
            if v.0.hypot(v.1) < 0.02 { self.speed = None; }
        }
        Some(Step { by, zoom, about: self.about })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rest(s: &mut Slide, mut now: f64) -> (f64, f64, usize) {
        let (mut y, mut zoom, mut frames) = (0.0, 1.0, 0);
        while let Some(step) = s.step(now) { y += step.by.1; zoom *= step.zoom; now += 8.0; frames += 1; assert!(frames < 1000, "it comes to rest"); }
        (y, zoom, frames)
    }

    #[test]
    fn what_came_is_given_whole_and_in_parts() {
        let mut s = Slide::default();
        s.push(0.0, 100.0, 0.0, false);
        let first = s.step(0.0).unwrap().by.1;
        assert!(first > 20.0 && first < 70.0, "{first}");
        let (y, _, frames) = rest(&mut s, 8.0);
        assert!((first + y - 100.0).abs() < 1e-6 && frames > 5 && frames < 40, "{y} {frames}");
        for _ in 0..10 { s.pinch(1.01, Pos2::ZERO); }
        assert!((rest(&mut s, 0.0).1 - 1.01f64.powi(10)).abs() < 1e-9);
    }

    #[test]
    fn a_flick_glides_on_and_a_stop_or_a_touch_ends_it() {
        let flick = |hold: bool| {
            let mut s = Slide::default();
            let mut y = 0.0;
            for i in 0..12 { let now = i as f64 * 8.0; s.push(0.0, if hold && i > 0 { 0.5 } else { 12.0 }, now, true); y += s.step(now).unwrap().by.1; }
            (s, y)
        };
        let (mut s, y) = flick(false);
        let total = y + rest(&mut s, 96.0).0;
        assert!(total > 144.0 + 200.0 && total < 144.0 + 700.0, "it goes on past the fingers: {total}");
        let (mut s, y) = flick(true);
        assert!((y + rest(&mut s, 96.0).0 - 17.5).abs() < 1e-6, "slow at the end, it stops where it is");
        let (mut s, _) = flick(false);
        for i in 0..10 { s.step(96.0 + i as f64 * 8.0); }
        s.push(0.0, 1.0, 176.0, true);
        assert!(rest(&mut s, 180.0).0 < 60.0, "touched again, the glide ends");
    }
}
