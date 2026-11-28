// Colour emoji as Chromium draws them on Windows: a grapheme cluster with emoji presentation (UTS #51: 😀, ❤️, 👍🏽,
// 👨‍👩‍👧, 🇧🇷) comes from Segoe UI Emoji in colour (its COLR layers), shaped with the font's own ligatures; a symbol with
// text presentation (✔, ♥, →) keeps the text fonts, where Segoe UI Symbol draws it in the ink. egui's priority glyph
// rasterizer: every text egui lays out (draw::text, galleys, fields, notes, chat, terminal) asks it first.
use eframe::egui::{
    Color32, ColorImage, vec2,
    epaint::text::{FontPriority, GlyphBitmap, GlyphRasterizer, RasterizedGlyph, has_emoji_presentation},
};
use std::sync::Arc;
use vello_cpu::{color, peniko};

/// The rasterizer, when Segoe UI Emoji is installed.
pub fn rasterizer() -> Option<GlyphRasterizer> {
    let bytes: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(std::fs::read("C:/Windows/Fonts/seguiemj.ttf").ok()?);
    Some(GlyphRasterizer::new("orkestri::emoji", move |r| glyph(&bytes, r.cluster, r.font_size_px)).with_priority(FontPriority::Highest))
}

/// One cluster at `size` physical px: the glyphs the font shapes it into, painted in colour and cut to their ink.
fn glyph(bytes: &Arc<dyn AsRef<[u8]> + Send + Sync>, cluster: &str, size: f32) -> Option<RasterizedGlyph> {
    use skrifa::MetadataProvider;
    if !has_emoji_presentation(cluster) || !size.is_finite() || size <= 0.0 {
        return None;
    }
    let font = skrifa::FontRef::new((**bytes).as_ref()).ok()?;
    let k = size / font.metrics(skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default()).units_per_em as f32;
    let data = harfrust::ShaperData::new(&font);
    let mut buffer = harfrust::UnicodeBuffer::new();
    buffer.push_str(cluster);
    buffer.guess_segment_properties();
    let shaped = data.shaper(&font).build().shape(buffer, harfrust::ShapeOptions::new());
    // Room for one em around the run, the baseline 2 em down (as epaint paints its colour glyphs), then cropped.
    let advance: f32 = shaped.glyph_positions().iter().map(|p| p.x_advance as f32 * k).sum();
    let (w, h) = ((advance + 2.0 * size).ceil().min(1024.0) as u16, (3.0 * size).ceil().min(1024.0) as u16);
    let mut x = size;
    let mut glyphs = vec![];
    for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
        if info.glyph_id == 0 {
            return None; // not in the font: the text fonts draw it
        }
        glyphs.push(vello_cpu::Glyph { id: info.glyph_id, x: x + pos.x_offset as f32 * k, y: 2.0 * size - pos.y_offset as f32 * k });
        x += pos.x_advance as f32 * k;
    }
    let mut ctx = vello_cpu::RenderContext::new(w, h);
    let mut resources = vello_cpu::Resources::new();
    ctx.set_paint(color::OpaqueColor::<color::Srgb>::WHITE);
    ctx.glyph_run(&mut resources, &peniko::FontData::new(peniko::Blob::new(bytes.clone()), 0)).font_size(size).hint(false).fill_glyphs(glyphs.into_iter());
    let mut pixmap = vello_cpu::Pixmap::new(w, h);
    ctx.render(&mut pixmap, &mut resources);
    let (w, h) = (w as usize, h as usize);
    let px = pixmap.data_as_u8_slice();
    let (mut min, mut max) = ([w, h], [0, 0]);
    for y in 0..h {
        for x in 0..w {
            if px[4 * (y * w + x) + 3] != 0 {
                min = [min[0].min(x), min[1].min(y)];
                max = [max[0].max(x + 1), max[1].max(y + 1)];
            }
        }
    }
    if max[0] <= min[0] || max[1] <= min[1] {
        return None;
    }
    // Premultiplied RGBA8, as vello_cpu holds it.
    let pixels = (min[1]..max[1]).flat_map(|y| (min[0]..max[0]).map(move |x| 4 * (y * w + x))).map(|i| Color32::from_rgba_premultiplied(px[i], px[i + 1], px[i + 2], px[i + 3])).collect();
    Some(RasterizedGlyph {
        bitmap: GlyphBitmap { image: ColorImage::new([max[0] - min[0], max[1] - min[1]], pixels), offset_px: vec2(min[0] as f32 - size, min[1] as f32 - 2.0 * size), is_color: true },
        advance_px: advance,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_are_drawn_in_colour_and_text_symbols_are_left_to_the_fonts() {
        let Some(r) = rasterizer() else { return }; // no Segoe UI Emoji on this machine
        let ask = |cluster: &str| (r.rasterize)(&eframe::egui::epaint::text::GlyphRasterizerRequest { cluster, family: &eframe::egui::FontFamily::Proportional, font_size_px: 16.0, subpixel_offset_px: 0.0 });
        for cluster in ["😀", "🚀", "❤\u{FE0F}", "👍🏽", "👨\u{200D}👩\u{200D}👧"] {
            let g = ask(cluster).unwrap_or_else(|| panic!("{cluster}"));
            assert!(g.bitmap.is_color && (14.0..24.0).contains(&g.advance_px), "{cluster} {}", g.advance_px);
            // Coloured: some pixel is neither grey nor clear.
            assert!(g.bitmap.image.pixels.iter().any(|p| p.a() > 0 && (p.r() != p.g() || p.g() != p.b())), "{cluster}");
        }
        // One ligature for a sequence, not its three people side by side.
        assert!(ask("👨\u{200D}👩\u{200D}👧").unwrap().advance_px < 1.5 * ask("😀").unwrap().advance_px);
        for cluster in ["a", "✔", "♥", "→", "©", "😀\u{FE0E}"] {
            assert!(ask(cluster).is_none(), "{cluster}");
        }
        // The line of the introduction, as wide as Chromium lays it out (134, the reference).
        let ctx = eframe::egui::Context::default();
        ctx.set_fonts(crate::fonts());
        ctx.add_glyph_rasterizer(r.clone());
        let mut width = 0.0;
        ctx.run_ui(Default::default(), |ui| width = crate::draw::width(ui, "🚀 My Dream Project", crate::draw::sans(13.0, 700.0))).textures_delta.clear();
        assert!((width - 134.0).abs() < 1.0, "{width}");
    }
}
