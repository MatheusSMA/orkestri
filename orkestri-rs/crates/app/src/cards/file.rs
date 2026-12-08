// ui/src/cards/FileCard.jsx and `.ork-attachment*` (ui/styles/cards.css): the card of one attached file. A copied image
// is the whole card (the picture alone, corners of 8.125, no strip of its own); a copied file that is no picture is
// drawn bare the same way (its glyph of 40, the mark of a file the app keeps, its name under them); a linked file keeps
// the plain card (its name, how it is kept, its path).
// Entry points: `paint`, `create`, `frameless(node)` (true for the two bare forms: the canvas then draws no paper, no
// shadow and a clear strip over the whole card). No tool bar.
// Own (owner request 2026-11-20, BUGS #115): a linked picture is the whole card too, as a copied one (an agent's
// `orkestri open` of a screenshot shows it), in every format below.
use super::{Card, tools};
use crate::{App, draw};
use crate::draw::sans;
use eframe::egui::{self, Align2, Color32, ColorImage, Pos2, Rect, TextureOptions, Ui, Vec2};
use serde_json::Value;

const HEADER: f32 = 28.0;

fn is_image(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg"].iter().any(|e| n.ends_with(e))
}

fn is_archive(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".zip", ".7z", ".rar", ".tar", ".gz", ".tgz", ".bz2", ".xz"].iter().any(|e| n.ends_with(e))
}

/// Own (owner request 2026-12-08, BUGS #525): whether file card `node` shows a picture.
pub fn is_picture(node: &Value) -> bool {
    let mode = &node["content"]["file"]["storageMode"];
    is_image(mode["filename"].as_str().or(mode["originalPath"].as_str()).unwrap_or_default())
}

/// fileCard.create: the name and path of the dropped file; with the own size of a picture the card is made that large.
pub fn create(fields: &Value) -> ((f64, f64), Value) {
    let mut fields = fields.clone();
    fields.as_object_mut().map(|f| f.remove("id")); // the node's id travels in the context, not in a file's fields
    let size = fields.as_object_mut().and_then(|f| f.remove("size")).unwrap_or_default();
    match (size["width"].as_f64(), size["height"].as_f64()) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => ((w, h), fields),
        _ => ((260.0, 150.0), fields),
    }
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let t = app.theme;
    let z = card.zoom;
    let file = &card.node["content"]["file"];
    let mode = &file["storageMode"];
    let name = file["displayName"].as_str().unwrap_or_default();
    let filename = mode["filename"].as_str().unwrap_or_default();
    let embedded = mode["kind"] == "embedded";
    let source = if embedded { filename } else { mode["originalPath"].as_str().unwrap_or_default() };
    if is_image(source)
        && let Some((texture, size)) = picture(app, ui, card.workspace_id, embedded, source, card.node["lastModifiedAt"].as_str().unwrap_or_default()) {
            // object-fit: contain, corners of 8.125.
            let scale = (card.rect.width() / size.x).min(card.rect.height() / size.y);
            let rect = Rect::from_center_size(card.rect.center(), size * scale);
            let shape = egui::epaint::RectShape::filled(rect, draw::radius_of(8.125 * z), Color32::WHITE).with_texture(texture, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
            ui.painter().add(shape);
            return;
        }
    if embedded {
        // The glyph of 40 in the middle, the mark 32.9 and 29.6 into it, the name 6.5 under it (9.75 px, line 13).
        let top = card.rect.center().y - (40.0 + 6.5 + 13.0) / 2.0 * z;
        let left = card.rect.center().x - 20.0 * z;
        app.glyphs.paint(ui, if is_archive(name) { "file-archive" } else { "file" }, Pos2::new(left, top), 40.0 * z, 2.0, t.fg_muted);
        app.glyphs.paint(ui, "hard-drive", Pos2::new(left + 32.9 * z, top + 29.6 * z), 12.0 * z, 2.0, t.accent);
        let w = draw::width(ui, name, sans(9.75 * z, 400.0)).min(card.rect.width());
        tools::text(ui, card.rect.center().x - w / 2.0, top + 46.5 * z, 13.0 * z, name, sans(9.75 * z, 400.0), t.fg, Align2::LEFT_TOP, Some(card.rect.width()));
        return;
    }
    // .ork-attachment: 10 in, 4 apart, 12 px in lines of 18.2 (the card's).
    let left = card.rect.left() + 10.0 * z;
    let width = card.rect.width() - 20.0 * z;
    let mut y = card.rect.top() + (HEADER + 10.0) * z;
    tools::text(ui, left, y, 18.2 * z, name, sans(12.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(width));
    y += (18.2 + 4.0) * z;
    let kept = if mode["kind"] == "referenced" { app.texts.get("attachmentLinked") } else { app.texts.get("unavailable") };
    tools::text(ui, left, y, 18.2 * z, kept, sans(12.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(width));
    y += (18.2 + 4.0) * z;
    if mode["kind"] == "referenced" {
        // <code>: the browser's monospace at 13/16 of the font size, broken anywhere.
        let path = mode["originalPath"].as_str().unwrap_or_default();
        let mut job = egui::text::LayoutJob::single_section(path.to_owned(), egui::TextFormat { font_id: egui::FontId::new(9.75 * z, crate::editor::family(ui, crate::editor::NOTE_FONT, 0).0), color: t.fg_muted, line_height: Some(18.2 * z), ..Default::default() });
        job.wrap = egui::text::TextWrapping { max_width: width, break_anywhere: true, ..Default::default() };
        let g = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter().with_clip_rect(card.rect.intersect(ui.clip_rect())).galley(Pos2::new(left, y), g, t.fg_muted);
    }
}

/// Own (owner request 2026-11-25, BUGS #293): the file of a picture card `node` of `workspace`, if it is one.
pub fn picture_file(app: &mut App, workspace: &str, node: &Value) -> Option<std::path::PathBuf> {
    let mode = &node["content"]["file"]["storageMode"];
    let embedded = mode["kind"] == "embedded";
    let source = if embedded { mode["filename"].as_str()? } else { mode["originalPath"].as_str()? };
    if !is_image(source) {
        return None;
    }
    if embedded { Some(std::path::Path::new(app.store.call("note.mediaDir", vec![workspace.into()]).ok()?.as_str()?).join(source)) } else { Some(source.into()) }
}

/// The picture of a file card: `source`, a file of the media folder of `workspace` (note.mediaDir) when `embedded`, else
/// the linked original. Decoded once per `stamp` (the card's lastModifiedAt, which `orkestri open` of the same file
/// again moves on), the picture of an older stamp let go.
fn picture(app: &mut App, ui: &Ui, workspace: &str, embedded: bool, source: &str, stamp: &str) -> Option<(egui::TextureId, Vec2)> {
    let base = format!("{workspace}/{source}@");
    let key = format!("{base}{stamp}");
    if !app.editors.images.contains_key(&key) {
        app.editors.images.retain(|k, _| !k.starts_with(&base));
        let file = if embedded { app.store.call("note.mediaDir", vec![workspace.into()]).ok().and_then(|d| Some(std::path::Path::new(d.as_str()?).join(source))) } else { Some(source.into()) };
        let image = file.and_then(|f| std::fs::read(f).ok()).and_then(|bytes| decode(&bytes, source)).map(|image| ui.ctx().load_texture(key.clone(), image, TextureOptions::LINEAR));
        app.editors.images.insert(key.clone(), image);
    }
    app.editors.images.get(&key)?.as_ref().map(|t| (t.id(), t.size_vec2()))
}

/// A picture's pixels: an SVG drawn 1024 px on its longer side, any other format as the `image` crate reads it, at most
/// 4096 px a side (a texture's limit).
fn decode(bytes: &[u8], name: &str) -> Option<ColorImage> {
    if name.to_ascii_lowercase().ends_with(".svg") {
        let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
        let scale = 1024.0 / tree.size().width().max(tree.size().height());
        let (w, h) = ((tree.size().width() * scale).ceil() as u32, (tree.size().height() * scale).ceil() as u32);
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
        return Some(ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data()));
    }
    let mut image = image::load_from_memory(bytes).ok()?;
    if image.width().max(image.height()) > 4096 {
        image = image.thumbnail(4096, 4096);
    }
    let rgba = image.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    // BUGS #115 (owner, 2026-11-20): a picture an agent opens shows in each format it may come in, a huge one cut to the
    // size of a texture, an SVG drawn sharp.
    #[test]
    fn pictures_decode_in_every_format_within_a_texture() {
        let encode = |format, w, h| { let mut out = std::io::Cursor::new(vec![]); image::RgbImage::new(w, h).write_to(&mut out, format).unwrap(); out.into_inner() };
        use image::ImageFormat::*;
        for (format, name) in [(Png, "a.png"), (Jpeg, "a.JPG"), (Gif, "a.gif"), (Bmp, "a.bmp"), (WebP, "a.webp")] {
            assert_eq!(super::decode(&encode(format, 30, 20), name).map(|i| i.size), Some([30, 20]), "{name}");
        }
        assert_eq!(super::decode(&encode(Png, 8192, 16), "big.png").unwrap().size, [4096, 8]);
        assert_eq!(super::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"/>"#, "d.SVG").unwrap().size, [1024, 512]);
        assert!(super::decode(b"not a picture", "x.png").is_none());
    }
}
