// Own (owner request 2026-11-20, BUGS #118): the animated templates, drawn by the app each frame from the time and
// the theme's colours (no file, no texture): a few dozen soft shapes, so a frame costs next to nothing. Ids are
// ork_ext::BACKDROP_TEMPLATES (a theme names one); `shapes` draws any of them.
use eframe::egui::{Color32, Mesh, Pos2, Rect, Shape, Stroke, Vec2, ecolor::Hsva};
use std::f64::consts::TAU;

/// The colours a template is drawn in: the paper under it, the theme's accent, a second colour round the hue wheel
/// from it, and the ink of small marks (stars, rain: the text colour).
#[derive(Clone, Copy)]
pub struct Ink {
    pub accent: Color32,
    pub second: Color32,
    pub dot: Color32,
}

impl Ink {
    pub fn of(accent: Color32, fg: Color32) -> Ink {
        let mut h = Hsva::from(accent);
        h.h = (h.h + 0.14).fract();
        Ink { accent, second: h.into(), dot: fg }
    }
}

/// A number in [0, 1) that only depends on `i` and `salt` (the place, size and speed of a particle).
pub fn hash01(i: u32, salt: u32) -> f64 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x as f64 / 4_294_967_296.0
}

/// `v` brought into [0, len).
pub fn wrap(v: f64, len: f64) -> f64 {
    v.rem_euclid(len.max(1e-9))
}

/// A bokeh circle `i` at time `t` in an area of `size`: rising, swaying, back at the bottom once out at the top.
pub fn rise(i: u32, t: f64, size: Vec2) -> (Pos2, f32) {
    let (w, h) = (size.x as f64, size.y as f64);
    let r = (10.0 + 34.0 * hash01(i, 2)) * (w.min(h) / 700.0).clamp(0.5, 1.6);
    let speed = 8.0 + 18.0 * hash01(i, 3);
    let y = h + r - wrap(hash01(i, 1) * (h + 2.0 * r) + t * speed, h + 2.0 * r);
    let x = hash01(i, 0) * w + (t * 0.25 + i as f64).sin() * 18.0;
    (Pos2::new(x as f32, y as f32), r as f32)
}

/// A rain streak `i` at time `t`: its top end, falling and slanted, back at the top once out at the bottom.
pub fn fall(i: u32, t: f64, size: Vec2) -> (Pos2, f32) {
    let (w, h) = (size.x as f64, size.y as f64);
    let len = 14.0 + 18.0 * hash01(i, 4);
    let y = wrap(hash01(i, 1) * (h + len) + t * (140.0 + 140.0 * hash01(i, 3)), h + len) - len;
    let x = wrap(hash01(i, 0) * w + y * 0.18, w);
    (Pos2::new(x as f32, y as f32), len as f32)
}

/// How lit star `i` is at time `t`, in [0.2, 0.9].
pub fn twinkle(i: u32, t: f64) -> f32 {
    (0.55 + 0.35 * (t * (0.6 + 1.6 * hash01(i, 5)) + TAU * hash01(i, 6)).sin()) as f32
}

/// The grid pulse: how lit a dot is at time `t`, `u` the share of the area's half diagonal it is from the middle: a
/// ring going out every 4 s, two of them across the area, in [0, 1].
pub fn pulse(u: f32, t: f64) -> f32 {
    (0.5 + 0.5 * (TAU * (u as f64 * 2.0 - t / 4.0)).cos()).powi(6) as f32
}

/// A soft round spot: its colour in the middle, half of it half way out, nothing at the rim.
fn spot(mesh: &mut Mesh, c: Pos2, r: f32, color: Color32) {
    const N: u32 = 28;
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(c, color);
    for ring in [0.5f32, 1.0] {
        let ink = if ring < 1.0 { color.gamma_multiply(0.45) } else { Color32::TRANSPARENT };
        for k in 0..N {
            let a = k as f32 / N as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(c + Vec2::angled(a) * r * ring, ink);
        }
    }
    for k in 0..N {
        let (a, b) = (base + 1 + k, base + 1 + (k + 1) % N);
        mesh.add_triangle(base, a, b);
        mesh.add_triangle(a, b, b + N);
        mesh.add_triangle(a, a + N, b + N);
    }
}

/// Own (owner request 2026-11-20, BUGS #132): a light as the introduction draws its glows: `color` in the middle,
/// brand::falloff of it on twelve rings, nothing at `r`.
fn light(mesh: &mut Mesh, c: Pos2, r: f32, color: Color32) {
    const N: u32 = 48;
    const RINGS: u32 = 12;
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(c, color);
    for ring in 1..=RINGS {
        let d = ring as f32 / RINGS as f32;
        for k in 0..N {
            mesh.colored_vertex(c + Vec2::angled(k as f32 / N as f32 * std::f32::consts::TAU) * r * d, color.gamma_multiply(crate::brand::falloff(d)));
        }
    }
    let at = |ring: u32, k: u32| base + 1 + (ring - 1) * N + k % N;
    for k in 0..N {
        mesh.add_triangle(base, at(1, k), at(1, k + 1));
        for ring in 1..RINGS {
            mesh.add_triangle(at(ring, k), at(ring, k + 1), at(ring + 1, k));
            mesh.add_triangle(at(ring, k + 1), at(ring + 1, k), at(ring + 1, k + 1));
        }
    }
}

/// Whether template `id` moves: a still one asks for no frame of its own.
pub fn moves(id: &str) -> bool {
    id != "glow"
}

/// A band along `points` (top edge), `color` at its middle line, fading to nothing `up` above and `down` below.
fn ribbon(mesh: &mut Mesh, points: &[(Pos2, Color32)], up: f32, down: f32) {
    let base = mesh.vertices.len() as u32;
    for (p, c) in points {
        mesh.colored_vertex(*p - Vec2::new(0.0, up), Color32::TRANSPARENT);
        mesh.colored_vertex(*p, *c);
        mesh.colored_vertex(*p + Vec2::new(0.0, down), Color32::TRANSPARENT);
    }
    for k in 0..points.len().saturating_sub(1) as u32 {
        let (a, b) = (base + 3 * k, base + 3 * (k + 1));
        for j in 0..2 {
            mesh.add_triangle(a + j, a + j + 1, b + j);
            mesh.add_triangle(a + j + 1, b + j, b + j + 1);
        }
    }
}

fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    Color32::from_rgba_premultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * k) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * k) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * k) as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * k) as u8,
    )
}

/// Template `id` at time `t` (seconds) over `r`: its shapes, or None for an id the app does not have.
pub fn shapes(id: &str, r: Rect, t: f64, ink: &Ink) -> Option<Vec<Shape>> {
    let (w, h, size) = (r.width(), r.height(), r.size());
    let at = |p: Pos2| r.min + p.to_vec2();
    let mut mesh = Mesh::default();
    let mut out = vec![];
    match id {
        // Own (BUGS #132): the introduction's still lights in the logo's colours whatever the theme: crimson low at the
        // left, violet high at the right, a soft one behind the middle.
        "glow" => {
            use crate::brand::{CRIMSON, MAGENTA, VIOLET};
            for ((x, y), radius, c, strength) in [((0.06, 0.98), 0.46, CRIMSON, 0.42), ((0.94, 0.02), 0.42, VIOLET, 0.40), ((0.5, 0.4), 0.3, MAGENTA, 0.12)] {
                light(&mut mesh, at(Pos2::new(x * w, y * h)), radius * w.max(h), c.gamma_multiply(strength));
            }
        }
        // Three large soft lights in the accent drifting on slow loops.
        "drift" => {
            for (i, c) in [ink.accent, ink.second, mix(ink.accent, ink.second, 0.5)].into_iter().enumerate() {
                let k = i as f64;
                let x = 0.5 + 0.32 * (t * (0.031 + 0.011 * k) + 2.1 * k).sin();
                let y = 0.5 + 0.28 * (t * (0.023 + 0.009 * k) + 1.3 * k).cos();
                spot(&mut mesh, at(Pos2::new(x as f32 * w, y as f32 * h)), 0.55 * w.max(h), c.gamma_multiply(0.55));
            }
        }
        "bokeh" => {
            for i in 0..26 {
                let (p, radius) = rise(i, t, size);
                let c = [ink.accent, ink.second, ink.dot][i as usize % 3];
                spot(&mut mesh, at(p), radius, c.gamma_multiply(0.12 + 0.22 * hash01(i, 7) as f32));
            }
        }
        // Curtains of light: three waving bands across the top half, the accent turning into the second colour.
        "aurora" => {
            for i in 0..3 {
                let k = i as f64;
                let points: Vec<(Pos2, Color32)> = (0..=48).map(|s| {
                    let u = s as f64 / 48.0;
                    let y = h as f64 * (0.28 + 0.12 * k) + (u * 7.0 + t * (0.18 + 0.05 * k) + k).sin() * h as f64 * 0.07 + (u * 13.0 - t * 0.11).sin() * h as f64 * 0.025;
                    let c = mix(ink.accent, ink.second, (0.5 + 0.5 * (u * 4.0 + t * 0.07 + k).sin()) as f32);
                    (at(Pos2::new(u as f32 * w, y as f32)), c.gamma_multiply(0.42 - 0.08 * k as f32))
                }).collect();
                ribbon(&mut mesh, &points, h * 0.16, h * 0.05);
            }
        }
        "stars" => {
            let n = ((w * h / 6000.0) as u32).clamp(40, 220);
            for i in 0..n {
                let x = wrap(hash01(i, 0) * w as f64 - t * (2.0 + 6.0 * hash01(i, 3)), w as f64);
                let p = at(Pos2::new(x as f32, hash01(i, 1) as f32 * h));
                let c = if i % 9 == 0 { ink.accent } else { ink.dot };
                out.push(Shape::circle_filled(p, 0.6 + 1.2 * hash01(i, 2) as f32, c.gamma_multiply(twinkle(i, t))));
            }
        }
        "rain" => {
            for i in 0..90 {
                let (p, len) = fall(i, t, size);
                let top = at(p);
                out.push(Shape::line_segment([top, top + Vec2::new(len * 0.18, len)], Stroke::new(1.0, ink.dot.gamma_multiply(0.14 + 0.2 * hash01(i, 7) as f32))));
            }
        }
        // Three layers of sea along the bottom, each a sum of two slow sines.
        "waves" => {
            for i in 0..3 {
                let k = i as f64;
                let base = mesh.vertices.len() as u32;
                let c = [ink.second, mix(ink.accent, ink.second, 0.5), ink.accent][i].gamma_multiply(0.22 + 0.06 * k as f32);
                for s in 0..=48 {
                    let x = s as f64 / 48.0 * w as f64;
                    let y = h as f64 * (0.62 + 0.1 * k) + (x * 0.008 + t * (0.35 + 0.12 * k) + k).sin() * h as f64 * 0.035 + (x * 0.019 - t * 0.2).sin() * h as f64 * 0.015;
                    mesh.colored_vertex(at(Pos2::new(x as f32, y as f32)), c);
                    mesh.colored_vertex(at(Pos2::new(x as f32, h)), c);
                }
                for s in 0..48 {
                    let a = base + 2 * s;
                    mesh.add_triangle(a, a + 1, a + 2);
                    mesh.add_triangle(a + 1, a + 2, a + 3);
                }
            }
        }
        // A lattice of dots lit by rings going out from the middle.
        "pulse" => {
            let gap = 44.0;
            let (cols, rows) = ((w / gap) as i32 + 1, (h / gap) as i32 + 1);
            let o = Vec2::new((w - (cols - 1) as f32 * gap) / 2.0, (h - (rows - 1) as f32 * gap) / 2.0);
            for y in 0..rows {
                for x in 0..cols {
                    let p = Pos2::new(o.x + x as f32 * gap, o.y + y as f32 * gap);
                    let lit = pulse((p - size / 2.0).to_vec2().length() / (size.length() / 2.0), t);
                    out.push(Shape::circle_filled(at(p), 1.3 + 1.4 * lit, ink.accent.gamma_multiply(0.22 + 0.6 * lit)));
                }
            }
        }
        // Rings spreading from three slowly moving points, fading as they grow.
        "ripples" => {
            let reach = 0.45 * w.max(h);
            for i in 0..3u32 {
                let k = i as f64;
                let c = at(Pos2::new((0.25 + 0.25 * k as f32 + 0.05 * (t * 0.05 + k).sin() as f32) * w, (0.35 + 0.3 * hash01(i, 1) as f32) * h));
                for ring in 0..4 {
                    let grown = wrap(t / 9.0 + ring as f64 / 4.0 + hash01(i, 2), 1.0) as f32;
                    let ink = [ink.accent, ink.second][i as usize % 2].gamma_multiply(0.45 * (1.0 - grown));
                    out.push(Shape::circle_stroke(c, grown * reach, Stroke::new(1.5, ink)));
                }
            }
        }
        _ => return None,
    }
    if !mesh.is_empty() {
        out.insert(0, Shape::mesh(mesh));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Vec2 = Vec2::new(1280.0, 760.0);
    const TIMES: [f64; 6] = [0.0, 0.5, 13.7, 600.0, 86_400.25, 3.0e7];

    #[test]
    fn every_template_a_theme_may_name_is_drawn() {
        let ink = Ink::of(Color32::from_rgb(10, 132, 255), Color32::WHITE);
        let r = Rect::from_min_size(Pos2::new(40.0, 30.0), AREA);
        // (Smoke and fog are a texture: backdrop/smoke.rs.)
        for id in ork_ext::BACKDROP_TEMPLATES.into_iter().filter(|id| !crate::backdrop::smoke::TEXTURED.contains(id)) {
            for t in TIMES {
                let shapes = shapes(id, r, t, &ink).unwrap_or_else(|| panic!("{id} is not drawn"));
                assert!(!shapes.is_empty(), "{id} at {t}");
                // Nothing is drawn far outside the area (soft edges and rings may run past it; the painter clips).
                for s in &shapes {
                    let b = s.visual_bounding_rect();
                    assert!(b.is_finite() && b.intersects(r.expand(0.6 * AREA.x)), "{id} at {t}: {b:?}");
                }
            }
        }
        assert!(shapes("sunset", r, 0.0, &ink).is_none());
    }

    #[test]
    fn particles_stay_in_the_area_and_move_a_little_between_frames() {
        for i in 0..200 {
            for t in TIMES {
                let (p, radius) = rise(i, t, AREA);
                assert!((-radius..=AREA.y + radius).contains(&p.y) && (-20.0..=AREA.x + 20.0).contains(&p.x), "bokeh {i} at {t}: {p:?}");
                let (q, len) = fall(i, t, AREA);
                assert!((-len..=AREA.y).contains(&q.y) && (0.0..AREA.x).contains(&q.x), "rain {i} at {t}: {q:?}");
                assert!((0.2..=0.9).contains(&twinkle(i, t)));
                // One frame later (24 a second): a short step, or a wrap back to the other edge.
                let (p2, _) = rise(i, t + 1.0 / 24.0, AREA);
                assert!((p2 - p).length() < 4.0 || p2.y > p.y + AREA.y * 0.5, "bokeh {i} jumped at {t}");
                let (q2, _) = fall(i, t + 1.0 / 24.0, AREA);
                assert!((q2.y - q.y).abs() < 14.0 || q2.y < q.y, "rain {i} jumped at {t}");
            }
        }
    }

    #[test]
    fn the_glow_stands_still_in_the_logos_colours() {
        let r = Rect::from_min_size(Pos2::ZERO, AREA);
        let (blue, red) = (Ink::of(Color32::from_rgb(10, 132, 255), Color32::WHITE), Ink::of(Color32::RED, Color32::BLACK));
        // The same picture at any time and in any theme: nothing to repaint for, nothing taken from the accent.
        assert!(shapes("glow", r, 0.0, &blue) == shapes("glow", r, 600.0, &red));
        assert!(!moves("glow") && ork_ext::BACKDROP_TEMPLATES.iter().filter(|id| **id != "glow").all(|id| moves(id)));
    }

    #[test]
    fn the_pulse_goes_out_from_the_middle() {
        assert!((0.0..=1.0).contains(&pulse(0.3, 7.5)));
        // A ring is in the middle at t = 0 and 4 s later; 1 s later it has gone an eighth of the half diagonal out.
        assert!(pulse(0.0, 0.0) > 0.99 && pulse(0.0, 4.0) > 0.99);
        assert!(pulse(0.125, 1.0) > 0.99 && pulse(0.0, 1.0) < 0.2);
    }

    #[test]
    fn the_second_colour_turns_round_the_hue_wheel() {
        let ink = Ink::of(Color32::from_rgb(255, 0, 0), Color32::WHITE);
        assert_ne!(ink.second, ink.accent);
        assert!(ink.second.g() > ink.second.b(), "red turns towards yellow: {:?}", ink.second);
        assert!((0..1000).all(|i| (0.0..1.0).contains(&hash01(i, 3))));
        assert_eq!(wrap(-1.0, 10.0), 9.0);
    }
}
