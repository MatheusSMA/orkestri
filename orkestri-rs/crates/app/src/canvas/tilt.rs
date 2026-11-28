// ui/src/canvas/tilt.js: the tilted view of the floors (U21). Opened, the canvas becomes a plane
// `translateY(130px) scale(0.55) rotateX(55deg)` under `perspective: 1600px` about the middle of the canvas; the floors next
// to the shown one are copies of the plane 160 px apart (below at opacity 0.7, above at 0.35).
use eframe::egui::{Pos2, Vec2};

pub const PLANE_Y: f32 = 130.0;
pub const PLANE_SCALE: f32 = 0.55;
pub const PLANE_ANGLE: f32 = 55.0;
pub const GAP: f32 = 160.0;
pub const PERSPECTIVE: f32 = 1600.0;
pub const BELOW: f32 = 0.7;
pub const ABOVE: f32 = 0.35;

/// Fraction 0 (flat) to 1 (tilted) at `t` seconds of a move from `from` to `to`: a critically damped spring.
pub fn spring(from: f32, to: f32, t: f32, rate: f32) -> f32 {
    to + (from - to) * (1.0 + rate * t) * (-rate * t).exp()
}

/// Where a point of the canvas box (`p`, relative to the box's middle) is drawn when the plane is tilted by `tilt` and
/// shifted by `shift` px: `perspective(1600px) translateY(130p + shift) scale(1 - .45p) rotateX(55p deg)`, projected.
pub fn project(p: Vec2, tilt: f32, shift: f32) -> Vec2 {
    let (sin, cos) = (PLANE_ANGLE * tilt).to_radians().sin_cos();
    let scale = 1.0 - (1.0 - PLANE_SCALE) * tilt;
    let (x, y, z) = (p.x * scale, p.y * cos * scale + PLANE_Y * tilt + shift, p.y * sin);
    Vec2::new(x, y) * (PERSPECTIVE / (PERSPECTIVE - z))
}

/// The inverse of `project` on the plane (z of the plane is 0 before the rotation): a screen point back to the canvas box.
#[cfg(test)] // only the tests reach it (a check of the code beside it)
pub fn unproject(q: Vec2, tilt: f32, shift: f32) -> Vec2 {
    let (sin, cos) = (PLANE_ANGLE * tilt).to_radians().sin_cos();
    let scale = 1.0 - (1.0 - PLANE_SCALE) * tilt;
    // q = (x s, y c s + t) * d / (d - y sn): solve the second for y, then the first for x.
    let (d, t) = (PERSPECTIVE, PLANE_Y * tilt + shift);
    let y = (q.y * d - t * d) / (cos * scale * d + q.y * sin);
    let k = d / (d - y * sin);
    Vec2::new(q.x / (k * scale), y)
}

pub fn at(centre: Pos2, p: Pos2, tilt: f32, shift: f32) -> Pos2 {
    centre + project(p - centre, tilt, shift)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_tilt_follows_the_measured_samples_and_settles_without_overshoot() {
        for (ms, want) in [(266.0, 0.836), (405.0, 0.971), (600.0, 0.998)] {
            assert!((spring(0.0, 1.0, ms / 1000.0, 11.0) - want).abs() < 0.1, "{ms} ms");
        }
        let end = spring(0.0, 1.0, 2.0, 11.0);
        assert!(end > 0.999 && end <= 1.0);
        // planeTransform(0) is the identity; planeTransform(1) moves the middle 130 px down and halves a width near it.
        assert_eq!(project(Vec2::new(100.0, 0.0), 0.0, 0.0), Vec2::new(100.0, 0.0));
        assert_eq!(project(Vec2::new(100.0, 0.0), 1.0, 0.0), Vec2::new(55.0, 130.0));
        let p = Vec2::new(-200.0, 150.0);
        assert!((unproject(project(p, 0.7, 20.0), 0.7, 20.0) - p).length() < 1e-3);
    }
}
