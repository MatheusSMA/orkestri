// Own (owner request 2026-11-20, BUGS #134): the smoke and fog templates, soft drifting smoke as the owner's reference
// showed it (nothing taken from that app). Drawn as one small texture, about a
// sixth of the area's size, that the GPU stretches with linear filtering (smoke is blurry by nature: the upscale hides
// it). Each frame samples a tile of fractal noise baked once (periodic, so it tiles without a seam) at three offsets that
// go round circles whose periods divide LOOP: the layers slide past each other and warp one another, so the smoke drifts
// and changes shape, and comes back to where it was after LOOP seconds (no seam in time either). A frame is recomputed
// at most `fps` times a second (Quality::smoke_fps) and only while backdrops play; the texture is made again only when
// the area's size changes. Measured (release, a 200 × 145 texture): 1.2 ms to compute a frame; what the smoke costs
// is mostly the window drawn again, so Econômico draws it 6 times a second and the smoke drifts slowly enough for that.
use eframe::egui::{Color32, ColorImage, Context, Rect, TextureHandle, TextureOptions, Vec2, ecolor::HsvaGamma};
use std::f32::consts::TAU;
use std::sync::OnceLock;

/// The templates drawn here rather than as shapes (templates.rs).
pub const TEXTURED: [&str; 2] = ["smoke", "fog"];
/// Seconds of template time after which the smoke is back where it started.
pub const LOOP: f32 = 480.0;
/// The side of the baked noise tile (a power of two: the wrap is a mask).
const TILE: usize = 128;

/// fBm of periodic value noise, TILE × TILE, as standard scores (mean 0, deviation 1): four octaves, each lattice a
/// divisor of the tile, so the tile wraps at its edges without a seam.
fn tile() -> &'static [f32] {
    static TILE_DATA: OnceLock<Vec<f32>> = OnceLock::new();
    TILE_DATA.get_or_init(|| {
        let hash = |x: usize, y: usize, o: usize| {
            let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ (o as u32).wrapping_mul(0xCB1A_B31F);
            h ^= h >> 13;
            h = h.wrapping_mul(0x5BD1_E995);
            (h ^ (h >> 15)) as f32 / u32::MAX as f32
        };
        let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
        let mut out = vec![0.0f32; TILE * TILE];
        let mut amp = 1.0f32;
        for (o, cells) in [4usize, 8, 16, 32].into_iter().enumerate() {
            let size = TILE / cells;
            for y in 0..TILE {
                for x in 0..TILE {
                    let (cx, cy) = (x / size, y / size);
                    let (fx, fy) = (smooth((x % size) as f32 / size as f32), smooth((y % size) as f32 / size as f32));
                    let v = |i: usize, j: usize| hash((cx + i) % cells, (cy + j) % cells, o);
                    let top = v(0, 0) + (v(1, 0) - v(0, 0)) * fx;
                    let bottom = v(0, 1) + (v(1, 1) - v(0, 1)) * fx;
                    out[y * TILE + x] += amp * (top + (bottom - top) * fy);
                }
            }
            amp *= 0.5;
        }
        let mean = out.iter().sum::<f32>() / out.len() as f32;
        let deviation = (out.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / out.len() as f32).sqrt().max(1e-6);
        out.iter_mut().for_each(|v| *v = (*v - mean) / deviation);
        out
    })
}

/// The tile at (x, y) in tile pixels, any number of tiles away (bilinear, wrapped).
#[cfg(test)] // only the tests reach it (a check of the code beside it)
pub fn sample(x: f32, y: f32) -> f32 {
    sample_in(tile(), x, y)
}

fn sample_in(t: &[f32], x: f32, y: f32) -> f32 {
    // Moved by whole tiles so it is positive: a cast is then the floor (no call to floorf, twice a sample).
    let (x, y) = (x + 64.0 * TILE as f32, y + 64.0 * TILE as f32);
    let (ix, iy) = (x as usize, y as usize);
    let (ax, ay) = (ix & (TILE - 1), iy & (TILE - 1));
    let (bx, by) = ((ax + 1) & (TILE - 1), (ay + 1) & (TILE - 1));
    let (u, v) = (x - ix as f32, y - iy as f32);
    let top = t[ay * TILE + ax] + (t[ay * TILE + bx] - t[ay * TILE + ax]) * u;
    let bottom = t[by * TILE + ax] + (t[by * TILE + bx] - t[by * TILE + ax]) * u;
    top + (bottom - top) * v
}

/// Where the three layers are at time `t` (warp, first, second): round circles whose periods divide LOOP. Once a frame,
/// not once a pixel (the sines and cosines were most of a frame's cost: 6.6 % of a core, measured, against 1 % after).
fn offsets(t: f32) -> [(f32, f32); 3] {
    let a = TAU * t / LOOP;
    [(40.0 * (2.0 * a).cos(), 40.0 * (2.0 * a).sin()), (24.0 * a.cos(), 24.0 * a.sin()), (50.0 * (-3.0 * a).cos(), 50.0 * (-3.0 * a).sin())]
}

/// How dense the smoke is at (x, y) in tile pixels with the layers at `o`, in [0, 1]: a layer warped by a third, plus
/// a finer one going the other way round; fog is the first layer alone, flatter.
fn density_at(t: &[f32], fog: bool, x: f32, y: f32, o: &[(f32, f32); 3]) -> f32 {
    let warp = sample_in(t, x * 0.6 + o[0].0, y * 0.6 + o[0].1) * 0.2;
    let first = sample_in(t, x + o[1].0 + 30.0 * warp, y + o[1].1 - 30.0 * warp);
    if fog {
        return (0.5 + first * 0.2).clamp(0.0, 1.0);
    }
    let second = sample_in(t, x * 1.7 + o[2].0 - 20.0 * warp, y * 1.7 + o[2].1 + 20.0 * warp);
    (0.5 + (first * 0.75 + second * 0.25) * 0.26).clamp(0.0, 1.0)
}

/// The smoke at (u, v) of the area (0 to 1 each side, `aspect` its width over its height) at time `t`.
#[cfg(test)] // only the tests reach it (a check of the code beside it)
pub fn density(fog: bool, u: f32, v: f32, aspect: f32, t: f32) -> f32 {
    density_at(tile(), fog, u * aspect * 42.0, v * 42.0, &offsets(t))
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The smoke's colour: the accent turned half way round the hue wheel towards violet, its saturation and brightness
/// capped so it stays dark and subtle behind the grid and the cards.
pub fn tint(accent: Color32) -> Color32 {
    // In gamma space, as the eye sees it (egui's Hsva is linear).
    let mut h = HsvaGamma::from(accent);
    let towards = (0.70 - h.h + 1.5).rem_euclid(1.0) - 0.5;
    h.h = (h.h + towards * 0.5).rem_euclid(1.0);
    h.s = h.s.min(0.55);
    h.v = h.v.min(0.62);
    h.a = 1.0;
    h.into()
}

/// One pixel of smoke over any paper (premultiplied): the smoke's colour where it is dense, a light shade where it is
/// thin (`shade` 0 on a light theme), nothing between.
pub fn pixel(d: f32, smoke: Color32, fog: bool, shade: f32) -> Color32 {
    let light = if fog { smoothstep(0.36, 0.8, d) * 0.42 } else { smoothstep(0.38, 0.82, d) * 0.6 };
    let dark = if fog { 0.0 } else { smoothstep(0.36, 0.1, d) * shade };
    let c = |x: u8| (x as f32 * light + 0.5) as u8;
    Color32::from_rgba_premultiplied(c(smoke.r()), c(smoke.g()), c(smoke.b()), ((light + dark) * 255.0 + 0.5).min(255.0) as u8)
}

/// The texture's size for an area: about a seventh of it, between 48 and 200 pixels wide (measured: a 277 × 200
/// texture took 2.9 ms a frame, most of the template's cost).
pub fn size_for(area: Vec2) -> [usize; 2] {
    let w = (area.x / 7.0).round().clamp(48.0, 200.0);
    let h = (w * area.y / area.x.max(1.0)).round().clamp(8.0, 320.0);
    [w as usize, h as usize]
}

/// One smoke texture (one per template and size shown).
pub struct Smoke {
    texture: Option<TextureHandle>,
    /// When it was last computed (the window's time), at what template time and in what colour.
    at: f64,
    made: Option<(f64, Color32)>,
}

impl Smoke {
    pub fn new() -> Smoke {
        Smoke { texture: None, at: f64::NEG_INFINITY, made: None }
    }

    /// The texture of `id` at template time `t`, computed again when its time or colour changed and at most `fps`
    /// times a second (`now`: the window's time).
    #[allow(clippy::too_many_arguments)]
    pub fn texture(&mut self, ctx: &Context, id: &str, size: [usize; 2], t: f64, now: f64, fps: f64, accent: Color32, dark: bool) -> &TextureHandle {
        let smoke = tint(accent);
        let stale = self.made.is_none_or(|(at, c)| c != smoke || (at != t && now - self.at >= 1.0 / fps - 0.004));
        if stale || self.texture.is_none() {
            let (fog, shade) = (id == "fog", if dark { 0.28 } else { 0.06 });
            let (o, noise) = (offsets((t % LOOP as f64) as f32), tile());
            let step = 42.0 / size[1] as f32;
            let mut pixels = Vec::with_capacity(size[0] * size[1]);
            for y in 0..size[1] {
                let ty = (y as f32 + 0.5) * step;
                for x in 0..size[0] {
                    pixels.push(pixel(density_at(noise, fog, (x as f32 + 0.5) * step, ty, &o), smoke, fog, shade));
                }
            }
            let image = ColorImage::new(size, pixels);
            // "backdrop": theme.rs leaves these textures out of its colour management.
            match &mut self.texture {
                Some(tex) => tex.set(image, TextureOptions::LINEAR),
                None => self.texture = Some(ctx.load_texture("backdrop", image, TextureOptions::LINEAR)),
            }
            (self.at, self.made) = (now, Some((t, smoke)));
        }
        self.texture.as_ref().unwrap()
    }
}

/// Where the texture goes: all of `area` (it is stretched, as smoke may be).
pub fn place(area: Rect) -> (Rect, Rect) {
    (area, Rect::from_min_max(eframe::egui::pos2(0.0, 0.0), eframe::egui::pos2(1.0, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_noise_tile_wraps_without_a_seam() {
        let n = TILE as f32;
        for i in 0..50 {
            let (x, y) = (i as f32 * 2.37, i as f32 * 1.91);
            // A whole tile away, the same value; across the edge, no jump.
            assert!((sample(x, y) - sample(x + n, y - 3.0 * n)).abs() < 5e-3, "not the same a tile away");
            assert!((sample(n - 0.01, y) - sample(n + 0.01, y)).abs() < 0.05, "a jump at the edge");
            assert!(sample(x, y).abs() < 6.0);
        }
    }

    #[test]
    fn the_smoke_loops_and_moves() {
        for fog in [false, true] {
            for (u, v) in [(0.1, 0.2), (0.5, 0.5), (0.93, 0.7)] {
                let at = |t: f32| density(fog, u, v, 16.0 / 9.0, t);
                // Back where it was after LOOP: no seam in time.
                assert!((at(13.0) - at(13.0 + LOOP)).abs() < 1e-3, "fog {fog}");
                assert!((0.0..=1.0).contains(&at(37.0)));
                // A frame (6 a second, Econômico) later it has moved a little, not jumped.
                assert!((at(20.0) - at(20.0 + 1.0 / 6.0)).abs() < 0.02);
            }
            // Over the loop it does change.
            let spread: f32 = (0..20).map(|k| (density(fog, 0.4, 0.4, 1.7, k as f32 * 11.0) - density(fog, 0.4, 0.4, 1.7, 0.0)).abs()).sum();
            assert!(spread > 0.1, "fog {fog}: {spread}");
        }
    }

    #[test]
    fn the_smoke_stays_dark_and_subtle() {
        // Blue turns violet, crimson turns magenta-violet: never brown.
        let (blue, crimson) = (HsvaGamma::from(tint(Color32::from_rgb(10, 132, 255))), HsvaGamma::from(tint(Color32::from_rgb(201, 2, 79))));
        assert!((0.6..0.7).contains(&blue.h) && (0.75..0.9).contains(&crimson.h), "{} {}", blue.h, crimson.h);
        for accent in [Color32::from_rgb(10, 132, 255), Color32::WHITE, Color32::from_rgb(248, 58, 189)] {
            let c = tint(accent);
            assert!(c.r().max(c.g()).max(c.b()) <= 159, "{c:?}");
            // At its densest: at most 60 % of the smoke's colour over the paper; fog fainter.
            let p = pixel(1.0, c, false, 0.28);
            assert!(p.a() <= 153 && pixel(1.0, c, true, 0.28).a() < p.a());
        }
        // Where it is thin: a light shade on a dark theme, nothing on a light one; fog never shades.
        assert!(pixel(0.0, Color32::GRAY, false, 0.28).a() > 0 && pixel(0.0, Color32::GRAY, false, 0.0).a() == 0 && pixel(0.0, Color32::GRAY, true, 0.28).a() == 0);
        assert_eq!(size_for(Vec2::new(1400.0, 787.5)), [200, 113]);
        assert_eq!(size_for(Vec2::new(2560.0, 1440.0)), [200, 113]);
        assert_eq!(size_for(Vec2::new(100.0, 50.0)), [48, 24]);
    }
}
