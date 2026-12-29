// The Lucide glyphs of ui/src/icons.jsx (`Glyph`): the inner shapes of each file redrawn in an svg with the stroke
// asked for, rasterised white at the screen's pixel size and tinted when painted.
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;

include!(concat!(env!("OUT_DIR"), "/glyphs.rs"));

fn stated<'a>(file: &'a str, attr: &str) -> Option<&'a str> {
    let svg = &file[file.find("<svg")?..];
    let head = &svg[..svg.find('>')?];
    let at = head.find(&format!(" {attr}=\""))? + attr.len() + 3;
    Some(&head[at..at + head[at..].find('"')?])
}

/// Own (owner request 2026-11-19, BUGS #64): the table's own name of glyph `name` (an extension names one in its
/// manifest), None when the app does not have it.
pub fn known(name: &str) -> Option<&'static str> {
    GLYPHS.iter().find(|(n, _)| *n == name).map(|(n, _)| *n)
}

/// Glyph `name` as an SVG in the ink `ink` (`currentColor` in a page).
pub fn svg_of(name: &str, stroke: f32, ink: &str) -> Option<String> {
    let file = GLYPHS.iter().find(|(n, _)| *n == name)?.1;
    let start = file.find("<svg")?;
    let inner = &file[start + file[start..].find('>')? + 1..file.rfind("</svg>")?];
    let fill = stated(file, "fill").unwrap_or("none").replace("currentColor", ink);
    let stroke_color = stated(file, "stroke").unwrap_or("currentColor").replace("currentColor", ink);
    Some(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{}" fill="{fill}" stroke="{stroke_color}" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round" color="{ink}">{}</svg>"##,
        stated(file, "viewBox").unwrap_or("0 0 24 24"),
        inner.replace("currentColor", ink),
    ))
}

/// Rasterised glyphs by (name, size in 1/100 px, sub-pixel offset in 1/8 px, stroke in 1/100).
#[derive(Default)]
pub struct Glyphs(HashMap<(String, u32, u32, u32, u32), Option<(TextureHandle, [usize; 2])>>);

/// Where Chromium draws an svg whose layout box starts at `at`: its top-left rounded to the nearest device pixel of the
/// grid of its nearest transformed ancestor, whose border box starts at `origin` (Pos2::ZERO: none, the page's grid);
/// the size stays exact (not stretched to the snapped box). Measured on the 891 glyphs of the reference scenes that
/// could be identified (best of every glyph and stroke, then the best place scanned in 1/8 px): 529 of the 554 off the
/// grid in x (515 of 523 in y) sit on whole pixels, the rounding is to the nearest (every miss at a JSON .5); a snapped
/// box stretched to whole-pixel size loses to the unstretched one 115 to 5 at sizes like 11.375; the rest are under a
/// transform: the link pill and the contextual bar (translateX(-50%)) on whole pixels from their own left, chevrons
/// turned by rotate(90deg).
pub fn snapped(at: Pos2, origin: Pos2, ppp: f32) -> Pos2 {
    let round = |v: f32, o: f32| o + ((v - o) * ppp + 0.5).floor() / ppp;
    Pos2::new(round(at.x, origin.x), round(at.y, origin.y))
}

impl Glyphs {
    /// Paints glyph `name` of `size` css px (its default is 16.25, stroke 2) with its top-left at `at`, put on the pixel
    /// grid as Chromium puts an svg (`snapped`).
    pub fn paint(&mut self, ui: &egui::Ui, name: &str, at: Pos2, size: f32, stroke: f32, color: Color32) {
        self.paint_on(ui, name, at, Pos2::ZERO, size, stroke, color);
    }

    /// `paint` for a glyph inside a box moved by a transform (translateX(-50%)): `origin` is that box's top-left as drawn.
    /// The glyph is rasterised at the sub-pixel place that leaves.
    pub fn paint_on(&mut self, ui: &egui::Ui, name: &str, at: Pos2, origin: Pos2, size: f32, stroke: f32, color: Color32) {
        let ppp = ui.ctx().pixels_per_point();
        let at = snapped(at, origin, ppp);
        // In eighths of a device pixel: a snapped place stays whole (no 0.99999 rasterised a pixel over).
        let (x, y) = ((at.x * ppp * 8.0).round() / 8.0, (at.y * ppp * 8.0).round() / 8.0);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let px = size * ppp;
        let key = (name.to_owned(), (px * 100.0) as u32, (fx * 8.0) as u32, (fy * 8.0) as u32, (stroke * 100.0) as u32);
        let texture = self.0.entry(key).or_insert_with(|| {
            let tree = usvg::Tree::from_str(&svg_of(name, stroke, "#fff")?, &usvg::Options::default()).ok()?;
            let (w, h) = ((px + fx).ceil() as u32 + 1, (px + fy).ceil() as u32 + 1);
            let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
            let scale = px / tree.size().width();
            resvg::render(&tree, tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, fx, fy), &mut pixmap.as_mut());
            let image = ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data());
            Some((ui.ctx().load_texture(format!("glyph-{name}"), image, TextureOptions::NEAREST), [w as usize, h as usize]))
        });
        if let Some((texture, [w, h])) = texture {
            let min = Pos2::new(x.floor() / ppp, y.floor() / ppp);
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            ui.painter().image(texture.id(), Rect::from_min_size(min, Vec2::new(*w as f32, *h as f32) / ppp), uv, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_to_the_grid_of_the_transformed_box() {
        // Measured places (reference JSON layout x -> where the glyph is drawn).
        assert_eq!(snapped(Pos2::new(744.8, 229.3), Pos2::ZERO, 1.0), Pos2::new(745.0, 229.0));
        assert_eq!(snapped(Pos2::new(11.5, 89.5), Pos2::ZERO, 1.0), Pos2::new(12.0, 90.0));
        // The link pill (left 803.7): the brain chip at 820.8 is drawn at 820.7, the scissors at 1008.3 at 1008.7.
        let pill = Pos2::new(803.7, 438.0);
        assert!((snapped(Pos2::new(820.8, 455.5), pill, 1.0) - Pos2::new(820.7, 456.0)).length() < 1e-3);
        assert!((snapped(Pos2::new(1008.3, 455.0), pill, 1.0) - Pos2::new(1008.7, 455.0)).length() < 1e-3);
        // At 1.5 device pixels per point the grid is the device's.
        assert_eq!(snapped(Pos2::new(10.2, 0.0), Pos2::ZERO, 1.5), Pos2::new(10.0, 0.0));
    }
}
