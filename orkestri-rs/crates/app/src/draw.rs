// What every screen paints with: text placed as a browser places it in a line box, and the shared surfaces.
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Galley, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
    text::{LayoutJob, TextFormat, TextWrapping},
};
use std::sync::Arc;

/// Ascent and descent of Geist (OS/2 typo metrics, USE_TYPO_METRICS set), in em.
const SANS_ASCENT: f32 = 1.005;
const SANS_DESCENT: f32 = 0.295;
const MONO_ASCENT: f32 = 1900.0 / 2048.0;
const MONO_DESCENT: f32 = 480.0 / 2048.0;

#[derive(Clone, Copy)]
pub struct Font {
    pub size: f32,
    pub weight: f32,
    pub spacing: f32,
    pub mono: bool,
}

pub const fn sans(size: f32, weight: f32) -> Font {
    Font { size, weight, spacing: 0.0, mono: false }
}
pub const fn mono(size: f32) -> Font {
    Font { size, weight: 400.0, spacing: 0.0, mono: true }
}

impl Font {
    pub const fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }
    fn format(self, color: Color32) -> TextFormat {
        TextFormat { font_id: FontId::new(self.size, self.family()), color, extra_letter_spacing: self.spacing, ..Default::default() }
    }
    /// The static Geist instance nearest to the weight (main.rs `fonts`).
    pub fn family(self) -> FontFamily {
        if self.mono {
            return FontFamily::Monospace;
        }
        let weight = [100, 400, 500, 600, 700].into_iter().min_by_key(|w| (*w as f32 - self.weight).abs() as i32).unwrap();
        FontFamily::Name(format!("w{weight}").into())
    }
    /// Ascent and descent in css px.
    pub fn metrics(self) -> (f32, f32) {
        if self.mono { (MONO_ASCENT * self.size, MONO_DESCENT * self.size) } else { (SANS_ASCENT * self.size, SANS_DESCENT * self.size) }
    }
}

/// One line of text, cut with an ellipsis past `max_width` when one is given.
pub fn galley(ui: &egui::Ui, text: &str, font: Font, color: Color32, max_width: Option<f32>) -> Arc<Galley> {
    layout(ui, text, font, color, max_width, 0.0)
}

/// The galley with its first glyph `lead` px in (the sub-pixel part of where it is painted, see `text`).
fn layout(ui: &egui::Ui, text: &str, font: Font, color: Color32, max_width: Option<f32>, lead: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), font.format(color));
    job.sections[0].leading_space = lead;
    // Exact widths (egui rounds a galley's size to 1/32 px otherwise; Chromium lays text out in 1/64 px).
    job.round_output_to_gui = false;
    if let Some(width) = max_width {
        job.wrap = TextWrapping { max_width: width + lead, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    }
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Where Chromium puts the baseline of `font` in a CSS line box of height `line` whose top is `top`: the font's ascent
/// and descent rounded to whole device pixels, the half leading cut to a whole device pixel (Blink's integer
/// `(line - ascent - descent) / 2`), then the baseline on the nearest device pixel row. Measured against the reference
/// captures (baseline row ours = ref in every case; ink centre dy before -> after, see the terminal card's report):
/// rest-dark sidebar heading 11/15.4, Novo grupo 11/15.4, terminal title 9.75/13, terminal foot folder mono 10/14;
/// terminal-chat-light 13/18.2 and 11/15.4; terminal-edit-light labels 13/18.57 (tops .32 .61 .71), Cancelar 17/24.29,
/// title 17/21.25, hint 11/15.71; band-light band name and members 13/18.2 (tops .9 .8 .4); file-tree-open-light names
/// 13/18.2, 13/13, 12/16.8. Not with the half leading kept whole: that put 7 of these 1 px low.
/// The sidebar's workspace row (name 13/18.2 and its count 10/14) sits 1 px lower in Chromium than its geometry gives:
/// both fit this rule with the row's content 0.65 lower, (19.5 - 18.2) / 2 of its count badge (shell.rs geometry).
pub fn baseline(ui: &egui::Ui, top: f32, line: f32, font: Font) -> f32 {
    let (ascent, descent) = font.metrics();
    let ppp = ui.ctx().pixels_per_point();
    let (ra, rd) = ((ascent * ppp).round(), (descent * ppp).round());
    (top * ppp + ((line * ppp - ra - rd) / 2.0).floor() + ra).round() / ppp
}

/// Paints `text` in a CSS line box whose top is `top` and height `line`, its baseline at `baseline` (Chromium's rule).
/// `anchor` places it horizontally against `x` (left, centre or right). Answers the painted width.
/// Glyphs land at their exact sub-pixel x (egui's quarter-pixel bins), as Chromium places them: the galley goes on the
/// whole device pixel left of `x` with the rest laid inside it as leading space. egui rounds a galley's place to the pixel
/// grid and bins its glyphs from there, which put every word up to half a pixel off. Measured on 99 texts of the
/// reference scenes (column ink profile, L1 against the reference): galley at round(x) 0.177, exact 0.130 (best on 64);
/// whole-pixel glyphs 0.23-0.24 (Chromium positions glyphs sub-pixel). Widths need nothing: egui shapes with harfrust
/// (kerning, unhinted advances) and matched Chromium's width within 0.06 px on 53 of 56 shrink-to-fit texts.
pub fn text(ui: &egui::Ui, x: f32, top: f32, line: f32, text: &str, font: Font, color: Color32, anchor: Align2, max_width: Option<f32>) -> f32 {
    let width = if anchor.x() == egui::Align::Min { 0.0 } else { galley(ui, text, font, color, max_width).size().x };
    let left = match anchor.x() {
        egui::Align::Min => x,
        egui::Align::Center => x - width / 2.0,
        egui::Align::Max => x - width,
    };
    let ppp = ui.ctx().pixels_per_point();
    let whole = (left * ppp).floor() / ppp;
    let lead = left - whole;
    let g = layout(ui, text, font, color, max_width, lead);
    let at = baseline(ui, top, line, font);
    let row_baseline = g.rows.first().and_then(|row| row.glyphs.first().map(|glyph| row.pos.y + glyph.pos.y)).unwrap_or(font.metrics().0);
    let width = g.size().x - lead;
    ui.painter().galley(Pos2::new(whole, at - row_baseline), g, color);
    width
}

pub fn width(ui: &egui::Ui, text: &str, font: Font) -> f32 {
    galley(ui, text, font, Color32::WHITE, None).size().x
}

pub fn fill(ui: &egui::Ui, rect: Rect, radius: f32, color: Color32) {
    ui.painter().rect_filled(rect, CornerRadius::same(radius.round() as u8), color);
}

pub fn rounded(ui: &egui::Ui, rect: Rect, radius: f32, fill: Color32, stroke: Stroke) {
    ui.painter().add(Shape::Rect(egui::epaint::RectShape::new(rect, radius_of(radius), fill, stroke, StrokeKind::Inside)));
}

pub fn radius_of(radius: f32) -> CornerRadius {
    CornerRadius::same(radius.round().min(255.0) as u8)
}

/// `.ork-glass`: a pill of translucent paper with a light upper edge and a soft shadow.
pub fn glass(ui: &egui::Ui, rect: Rect, theme: &crate::theme::Theme) {
    let [r, g, b] = theme.glass_rgb;
    let radius = rect.height() / 2.0;
    // box-shadow 0 .5px 1.5px #0000001a, 0 6px 20px #00000014: outside the pill only, as CSS paints an outer shadow.
    outer_shadow(ui, rect, radius, 0.5, 1.5, 0x1a);
    outer_shadow(ui, rect, radius, 6.0, 20.0, 0x14);
    // linear-gradient(.96 0%, .9 48%, .74 76%, .42 100%) from top to bottom.
    let stops = [(0.0, 0.96), (0.48, 0.9), (0.76, 0.74), (1.0, 0.42)];
    let alpha_at = |t: f32| {
        let i = stops.windows(2).position(|w| t <= w[1].0).unwrap_or(2);
        let (a, b) = (stops[i], stops[i + 1]);
        a.1 + (b.1 - a.1) * ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
    };
    vertical_gradient(ui, rect, radius, |t| Color32::from_rgba_unmultiplied(r, g, b, (alpha_at(t) * 255.0).round() as u8));
    // inset 0 0 0 .5px highlight, inset 0 1px 0 0 highlight.
    let painter = ui.painter();
    painter.rect_stroke(rect, radius_of(radius), Stroke::new(0.5, theme.glass_highlight), StrokeKind::Inside);
    // The upper edge from the left middle to the right middle: the top-left arc, then the top-right arc
    // (rounded_path starts at the top-right arc, so taken in that order the line crossed the middle of the pill).
    let path = rounded_path(rect, radius);
    let (top_right, top_left) = (&path[..9], &path[27..]);
    let shifted: Vec<Pos2> = top_left.iter().chain(top_right).map(|p| *p + Vec2::new(0.0, 0.5)).collect();
    painter.add(Shape::line(shifted, Stroke::new(1.0, theme.glass_highlight)));
}

/// Fills a rounded rectangle with a colour that changes from top (t = 0) to bottom (t = 1), in strips of one device
/// pixel, each cut to the rounded outline.
pub fn vertical_gradient(ui: &egui::Ui, rect: Rect, radius: f32, colour: impl Fn(f32) -> Color32) {
    let step = 1.0 / ui.ctx().pixels_per_point();
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let inset = |y: f32| {
        let d = if y < rect.top() + r { rect.top() + r - y } else if y > rect.bottom() - r { y - (rect.bottom() - r) } else { 0.0 };
        r - (r * r - d.min(r) * d.min(r)).sqrt()
    };
    let mut mesh = egui::Mesh::default();
    let mut y = rect.top();
    while y < rect.bottom() {
        let y2 = (y + step).min(rect.bottom());
        let (a, b) = (inset(y), inset(y2));
        let (ca, cb) = (colour((y - rect.top()) / rect.height()), colour((y2 - rect.top()) / rect.height()));
        let i = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(rect.left() + a, y), ca);
        mesh.colored_vertex(Pos2::new(rect.right() - a, y), ca);
        mesh.colored_vertex(Pos2::new(rect.right() - b, y2), cb);
        mesh.colored_vertex(Pos2::new(rect.left() + b, y2), cb);
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
        y = y2;
    }
    ui.painter().add(mesh);
}

fn erf(x: f32) -> f32 {
    // Abramowitz and Stegun 7.1.26, error below 1.5e-7.
    let t = 1.0 / (1.0 + 0.3275911 * x.abs());
    let y = 1.0 - (((((1.061_405_4 * t - 1.453_152_1) * t) + 1.421_413_8) * t - 0.284_496_72) * t + 0.254_829_6) * t * (-x * x).exp();
    y.copysign(x)
}

/// A CSS outer box-shadow `0 {dy}px {blur}px #000000{alpha}` of a rounded box: the box blurred by a gaussian of
/// sigma blur/2, painted only outside the box (CSS clips an outer shadow to the outside of its border box).
pub fn outer_shadow(ui: &egui::Ui, rect: Rect, radius: f32, dy: f32, blur: f32, alpha: u8) {
    let sigma = (blur / 2.0).max(0.01);
    let shadow = rect.translate(Vec2::new(0.0, dy));
    let k = 1.0 / (sigma * std::f32::consts::SQRT_2);
    // The coverage by the signed distance to the rounded box: a gaussian edge across it. Along a flat side this is the
    // exact blur of the box; at a round end it follows the curve (a product of two edges is too dark near the corners).
    let (centre, half, r) = (shadow.center(), shadow.size() / 2.0, radius.min(shadow.width() / 2.0).min(shadow.height() / 2.0));
    let cover = |p: Pos2| {
        let q = (p - centre).abs() - (half - Vec2::splat(r));
        let d = q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - r;
        Color32::from_black_alpha((alpha as f32 * 0.5 * (1.0 - erf(d * k))).round() as u8)
    };
    // Rings around the box, from its outline out to where the shadow has faded, each vertex lit by `cover`.
    let reach = blur + dy.abs() + 1.0;
    let mut rings: Vec<f32> = vec![0.0, 0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0];
    let mut e = 6.0;
    while e < reach {
        rings.push(e);
        e *= 1.4;
    }
    rings.push(reach);
    let outline = |e: f32| rounded_path(rect.expand(e), radius + e);
    let mut mesh = egui::Mesh::default();
    let mut previous = outline(0.0);
    for &e in &rings[1..] {
        let next = outline(e);
        let i = mesh.vertices.len() as u32;
        for p in previous.iter().chain(next.iter()) {
            mesh.colored_vertex(*p, cover(*p));
        }
        let n = previous.len() as u32;
        for j in 0..n {
            let k2 = (j + 1) % n;
            mesh.add_triangle(i + j, i + k2, i + n + j);
            mesh.add_triangle(i + k2, i + n + k2, i + n + j);
        }
        previous = next;
    }
    ui.painter().add(mesh);
}

/// The outline of a rounded rectangle as points, clockwise from the top-left corner's end.
pub fn rounded_path(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut out = Vec::new();
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -90.0f32),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), 90.0),
        (Pos2::new(rect.left() + r, rect.top() + r), 180.0),
    ];
    for (c, start) in corners {
        for step in 0..=8 {
            let a = (start + step as f32 * 90.0 / 8.0).to_radians();
            out.push(c + Vec2::new(a.cos(), a.sin()) * r);
        }
    }
    out
}

/// Snaps a point to the device pixel grid, as the browser does for boxes.
pub fn snap(ui: &egui::Ui, p: Pos2) -> Pos2 {
    let ppp = ui.ctx().pixels_per_point();
    Pos2::new((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp)
}

/// A colour as CSS reads it: #rgb, #rrggbb, #rrggbbaa or one of the named colours a workspace is stored with.
/// ponytail: the named list holds the basic CSS names only; add a name when a stored one is missing.
pub fn css_color(text: &str) -> Option<Color32> {
    let named = [("black", 0x000000), ("white", 0xffffff), ("red", 0xff0000), ("green", 0x008000), ("blue", 0x0000ff), ("purple", 0x800080),
        ("orange", 0xffa500), ("yellow", 0xffff00), ("pink", 0xffc0cb), ("cyan", 0x00ffff), ("gray", 0x808080), ("grey", 0x808080),
        ("teal", 0x008080), ("brown", 0xa52a2a), ("indigo", 0x4b0082), ("magenta", 0xff00ff), ("lime", 0x00ff00), ("navy", 0x000080)];
    let text = text.trim().to_ascii_lowercase();
    if let Some((_, v)) = named.iter().find(|(n, _)| *n == text) {
        return Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, *v as u8));
    }
    let hex = text.strip_prefix('#')?;
    let digits: Vec<u8> = hex.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    let (r, g, b, a) = match digits.as_slice() {
        [r, g, b] => (r * 17, g * 17, b * 17, 255),
        [r, g, b, a] => (r * 17, g * 17, b * 17, a * 17),
        [r1, r2, g1, g2, b1, b2] => (r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2, 255),
        [r1, r2, g1, g2, b1, b2, a1, a2] => (r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2, a1 * 16 + a2),
        _ => return None,
    };
    Some(Color32::from_rgba_unmultiplied(r, g, b, a))
}

/// Own (owner request 2026-11-20, BUGS #135): how much of a dot of the canvas's "dots" style shows when dots are
/// `size` px apart (none under 4, all from 8: a zoomed-out canvas stays clean), and its radius at `zoom` (about 1 px
/// at 1, growing gently).
pub fn dot_fade(size: f32) -> f32 {
    ((size - 4.0) / 4.0).clamp(0.0, 1.0)
}

pub fn dot_radius(zoom: f32) -> f32 {
    zoom.sqrt().clamp(0.6, 2.0)
}

/// The dots' colour: the grid's made stronger, as a dot is much smaller than a line: a see-through grid colour 2.5
/// times as opaque, an opaque one twice as far from the canvas's paper.
pub fn dot_ink(grid_line: Color32, paper: Color32) -> Color32 {
    let ([r, g, b, a], p) = (grid_line.to_srgba_unmultiplied(), paper.to_srgba_unmultiplied());
    let far = |c: u8, p: u8| (p as f32 + (c as f32 - p as f32) * 2.0).round().clamp(0.0, 255.0) as u8;
    if a == 255 { Color32::from_rgb(far(r, p[0]), far(g, p[1]), far(b, p[2])) } else { Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * 2.5).min(255.0) as u8) }
}

/// A dot at every crossing of a grid of `size` px whose first crossing is `first`, over `rect`, as one mesh (each dot
/// a disc with a soft rim of a pixel).
pub fn dots(painter: &egui::Painter, rect: Rect, first: Pos2, size: f32, zoom: f32, ink: Color32) {
    let fade = dot_fade(size);
    if fade <= 0.0 {
        return;
    }
    let (ink, r) = (ink.gamma_multiply(fade), dot_radius(zoom));
    let mut mesh = egui::Mesh::default();
    let mut y = first.y;
    while y < rect.bottom() + r {
        let mut x = first.x;
        while x < rect.right() + r {
            let base = mesh.vertices.len() as u32;
            mesh.colored_vertex(Pos2::new(x, y), ink);
            // Own (BUGS #161): a dot under a pixel across (zoomed out, 30 000 of them) is a soft square of four
            // triangles that covers as much: 17 points and 24 triangles each made the frame 30 ms.
            if r < 1.0 {
                for k in 0..4 {
                    mesh.colored_vertex(Pos2::new(x, y) + Vec2::angled((k as f32 + 0.5) * std::f32::consts::FRAC_PI_2) * (r + 0.5) * 1.25, Color32::TRANSPARENT);
                    mesh.add_triangle(base, base + 1 + k, base + 1 + (k + 1) % 4);
                }
                x += size;
                continue;
            }
            for (radius, c) in [((r - 0.5).max(0.0), ink), (r + 0.5, Color32::TRANSPARENT)] {
                for k in 0..8 {
                    mesh.colored_vertex(Pos2::new(x, y) + Vec2::angled(k as f32 * std::f32::consts::TAU / 8.0) * radius, c);
                }
            }
            for k in 0..8 {
                let (a, b) = (base + 1 + k, base + 1 + (k + 1) % 8);
                mesh.add_triangle(base, a, b);
                mesh.add_triangle(a, b, b + 8);
                mesh.add_triangle(a, a + 8, b + 8);
            }
            x += size;
        }
        y += size;
    }
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_fade_out_when_close_and_grow_gently() {
        assert_eq!((dot_fade(20.0), dot_fade(8.0), dot_fade(6.0), dot_fade(4.0), dot_fade(2.0)), (1.0, 1.0, 0.5, 0.0, 0.0));
        assert_eq!((dot_radius(1.0), dot_radius(4.0), dot_radius(16.0), dot_radius(0.1)), (1.0, 2.0, 2.0, 0.6));
        // The grid's colour made stronger: a light theme's faint #00000014 more opaque, a dark theme's opaque #303030
        // twice as far from its paper #1e1e1e.
        assert_eq!(dot_ink(Color32::from_rgba_unmultiplied(0, 0, 0, 0x14), Color32::WHITE).a(), 50);
        assert_eq!(dot_ink(Color32::from_rgb(0x30, 0x30, 0x30), Color32::from_rgb(0x1e, 0x1e, 0x1e)), Color32::from_rgb(0x42, 0x42, 0x42));
    }

    /// The galley `text` paints at `x`: its place, the sub-pixel lead laid inside it, and the width it answers.
    fn painted(x: f32, anchor: Align2) -> (Pos2, f32, f32) {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts());
        let mut width = 0.0;
        let mut out = ctx.run_ui(Default::default(), |ui| width = text(ui, x, 10.0, 16.25, "Árvore de Arquivos", sans(11.375, 400.0), Color32::WHITE, anchor, None));
        out.textures_delta.clear();
        let text = out.shapes.iter().find_map(|s| if let Shape::Text(t) = &s.shape { Some(t.clone()) } else { None }).unwrap();
        (text.pos, text.galley.job.sections[0].leading_space, width)
    }

    #[test]
    fn places_glyphs_at_their_sub_pixel_x() {
        // The galley on the whole pixel, the rest laid inside it (egui bins the glyphs from there): 611.3 -> 611 + .3.
        let (pos, lead, width) = painted(611.3, Align2::LEFT_TOP);
        assert_eq!(pos.x, 611.0);
        assert!((lead - 0.3).abs() < 1e-3);
        // Chromium's width of this text (reference rect 97.7).
        assert!((width - 97.7).abs() < 0.06, "{width}");
        // Centred: the left is x - width / 2, laid the same way.
        let (pos, lead, _) = painted(611.3 + width / 2.0, Align2::CENTER_TOP);
        assert!(pos.x == 611.0 && (lead - 0.3).abs() < 1e-3);
    }
}
