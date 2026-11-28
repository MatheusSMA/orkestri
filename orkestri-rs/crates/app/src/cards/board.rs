// Own (owner request 2026-11-20, BUGS #116): an agent's drawing board, kind `board` { name, svg } (ork_core::board),
// made and redrawn by `orkestri draw`. The header: its glyph and name; the body: white paper whatever the theme, the SVG
// fitted inside it. The picture is rasterised (resvg) once per change of the drawing or of its size on screen (25 %
// either way), never per frame; between those the texture is scaled with the card. Tools: save (PNG or SVG), copy the
// picture, clear, the link tools, delete. The same rasteriser makes the PNG an agent reads (`picture`).
use super::tools::{self, Bar};
use super::{Ask, Card, Link};
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, ColorImage, CornerRadius, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2};
use ork_core::board::KIND;
use resvg::{tiny_skia, usvg};
use serde_json::json;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

const HEADER: f32 = 28.0;
const PAD: f32 = 8.0;
/// The longest side, in pixels, of a board's texture, of an agent's PNG and of a saved or copied picture.
const MAX_TEXTURE: u32 = 2048;
const MAX_PNG: u32 = 1024;

/// How SVG is read: text in Geist (every generic family and any font the board does not have) or the system's
/// Cascadia Mono for monospace; no file is read for an `<image>` (a board is self-contained).
fn options() -> &'static usvg::Options<'static> {
    static OPTIONS: OnceLock<usvg::Options<'static>> = OnceLock::new();
    OPTIONS.get_or_init(|| {
        let mut o = usvg::Options::default();
        o.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let db = o.fontdb_mut();
        for (_, bytes) in &crate::GEIST {
            db.load_font_source(usvg::fontdb::Source::Binary(Arc::new(*bytes)));
        }
        let mono = crate::system_font("CascadiaMono.ttf").map(|b| db.load_font_data(b)).map_or("Geist", |_| "Cascadia Mono");
        db.set_monospace_family(mono);
        db.set_serif_family("Geist");
        db.set_sans_serif_family("Geist");
        db.set_cursive_family("Geist");
        db.set_fantasy_family("Geist");
        o
    })
}

/// `svg` drawn on white paper, fitted into `bound` pixels (aspect kept), at most `max_scale` times its own size and
/// `cap` pixels on its longest side. A text that is no SVG says why.
pub fn raster(svg: &str, bound: (f32, f32), cap: u32, max_scale: f32) -> Result<tiny_skia::Pixmap, String> {
    let tree = usvg::Tree::from_str(svg, options()).map_err(|e| format!("bad SVG: {e}"))?;
    let s = tree.size();
    let k = (bound.0 / s.width()).min(bound.1 / s.height()).min(cap as f32 / s.width().max(s.height())).min(max_scale);
    let (w, h) = (((s.width() * k).round() as u32).clamp(1, cap), ((s.height() * k).round() as u32).clamp(1, cap));
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or("bad SVG: no size")?;
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::from_scale(w as f32 / s.width(), h as f32 / s.height()), &mut pixmap.as_mut());
    Ok(pixmap)
}

/// Own (BUGS #169): `svg` at `scale` times its own size (at most `cap` pixels a side) on `paper`, or transparent.
pub fn raster_on(svg: &str, scale: f32, cap: u32, paper: Option<tiny_skia::Color>) -> Result<tiny_skia::Pixmap, String> {
    let tree = usvg::Tree::from_str(svg, options()).map_err(|e| format!("bad SVG: {e}"))?;
    let s = tree.size();
    let k = scale.min(cap as f32 / s.width().max(s.height()));
    let mut pixmap = tiny_skia::Pixmap::new(((s.width() * k).round() as u32).max(1), ((s.height() * k).round() as u32).max(1)).ok_or("bad SVG: no size")?;
    if let Some(paper) = paper {
        pixmap.fill(paper);
    }
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut pixmap.as_mut());
    Ok(pixmap)
}

/// The PNG of `svg` an agent reads (`orkestri draw`, `see`): at most twice its own size and MAX_PNG pixels, one file
/// per drawing in the temporary pictures' folder.
pub fn picture(svg: &str) -> Result<String, String> {
    let dir = std::env::temp_dir().join("orkestri-shots");
    let path = dir.join(format!("board-{}.png", &ork_core::sha256_hex(svg.as_bytes())[..16]));
    if !path.is_file() {
        let png = raster(svg, (f32::INFINITY, f32::INFINITY), MAX_PNG, 2.0)?.encode_png().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(&path, png).map_err(|e| e.to_string())?;
    }
    Ok(path.to_string_lossy().into_owned())
}

/// What a board shows: the drawing it was made from (its version) and the size it was made for, in pixels.
struct Shown {
    version: String,
    bound: Vec2,
    picture: Result<TextureHandle, String>,
}

thread_local! {
    // ponytail: a deleted board's texture stays until the app closes; drop entries not painted for a while if many come and go.
    static SHOWN: RefCell<HashMap<String, Shown>> = RefCell::default();
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let id = card.node["id"].as_str().unwrap_or_default();
    let f = &card.node["content"][KIND];
    let mid = r.top() + HEADER / 2.0 * z;
    crate::ui::glyph(app, ui, "pencil", Pos2::new(r.left() + 8.0 * z, mid - 6.5 * z), 13.0 * z, t.fg_muted);
    let left = r.left() + (8.0 + 13.0 + 6.0) * z;
    // Own (owner request 2026-11-24, BUGS #214): the X of the header.
    super::close_x(app, ui, Rect::from_min_size(Pos2::new(r.right() - 24.0 * z, r.top() + 4.0 * z), Vec2::splat(20.0 * z)), z, id);
    draw::text(ui, left, mid - 8.4 * z, 16.8 * z, f["name"].as_str().unwrap_or_default(), sans(12.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some((r.right() - 32.0 * z - left).max(0.0)));
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + HEADER * z), r.max);
    let round = draw::radius_of(8.125 * z);
    let clip = ui.painter().with_clip_rect(body.intersect(ui.clip_rect()));
    clip.rect_filled(body, CornerRadius { nw: 0, ne: 0, sw: round.sw, se: round.se }, Color32::WHITE);
    let svg = f["svg"].as_str().unwrap_or_default();
    let ink = Color32::from_gray(110);
    if svg.trim().is_empty() {
        draw::text(ui, body.center().x, body.center().y - 8.0 * z, 16.0 * z, app.texts.get("board.empty"), sans(12.0 * z, 400.0), ink, Align2::CENTER_TOP, Some(body.width() - 2.0 * PAD * z));
        return;
    }
    let inner = body.shrink(PAD * z);
    let need = inner.size() * ui.ctx().pixels_per_point();
    let version = format!("{}:{}", card.node["lastModifiedAt"], svg.len());
    let shown = SHOWN.with_borrow_mut(|all| {
        let near = |a: f32, b: f32| (0.8..=1.25).contains(&(a / b.max(1.0)));
        let fresh = all.get(id).is_some_and(|s| s.version == version && near(need.x, s.bound.x) && near(need.y, s.bound.y));
        if !fresh && need.min_elem() >= 1.0 {
            let picture = raster(svg, (need.x, need.y), MAX_TEXTURE, f32::INFINITY).map(|p| {
                let image = ColorImage::from_rgba_premultiplied([p.width() as usize, p.height() as usize], p.data());
                ui.ctx().load_texture(format!("board-{id}"), image, TextureOptions::LINEAR)
            });
            all.insert(id.to_owned(), Shown { version: version.clone(), bound: need, picture });
        }
        all.get(id).map(|s| s.picture.as_ref().map(|t| (t.id(), t.size_vec2())).map_err(Clone::clone))
    });
    match shown {
        Some(Ok((texture, size))) => {
            let k = (inner.width() / size.x).min(inner.height() / size.y);
            let at = Rect::from_center_size(inner.center(), size * k);
            clip.image(texture, at, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        Some(Err(why)) => {
            draw::text(ui, inner.left(), inner.top(), 16.0 * z, &why, sans(12.0 * z, 400.0), t.destructive, Align2::LEFT_TOP, Some(inner.width()));
        }
        None => {}
    }
}

pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    let (links, connecting) = (std::mem::take(&mut slot.links), slot.connecting);
    tools::pill(app, ui, slot, |app, ui, bar| tools_of(app, ui, card, &links, connecting, bar));
    slot.links = links;
}

fn tools_of(app: &mut App, ui: &mut Ui, card: &Card, links: &[Link], connecting: bool, bar: &mut Bar) -> Option<Ask> {
    let x = app.texts;
    let id = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = &card.node["content"][KIND];
    let svg = f["svg"].as_str().unwrap_or_default().to_owned();
    let empty = svg.trim().is_empty();
    let clicked = |r: Option<egui::Response>| r.is_some_and(|r| r.clicked()) && !empty;
    if clicked(bar.tool(app, ui, "save", x.get("board.save"), false, empty)) {
        save(app, ui, f["name"].as_str().unwrap_or("board"), &svg);
    }
    if clicked(bar.tool(app, ui, "copy", x.get("board.copy"), false, empty)) {
        match raster(&svg, (f32::INFINITY, f32::INFINITY), MAX_TEXTURE, 2.0) {
            Ok(p) => {
                ui.ctx().copy_image(ColorImage::from_rgba_premultiplied([p.width() as usize, p.height() as usize], p.data()));
                crate::ui::toast(app, ui, x.get("board.copied"));
            }
            Err(e) => crate::ui::toast(app, ui, &e),
        }
    }
    if clicked(bar.tool(app, ui, "brush", x.get("board.clear"), false, empty)) {
        let _ = app.store.change("node.patch", card.workspace_id, vec![json!(id), json!({ "content": { "kind": KIND, "patch": { "svg": "" } } })]);
    }
    bar.separator(app, ui);
    let mut ask = bar.link_tools(app, ui, &id, links, connecting);
    bar.separator(app, ui);
    if bar.trash(app, ui, x.get("board.delete")).is_some_and(|r| r.clicked()) {
        ask = Some(Ask::Delete);
    }
    ask
}

/// Writes the board where the person picks: its SVG as it is, or a PNG of it (any other name).
fn save(app: &mut App, ui: &Ui, name: &str, svg: &str) {
    let x = app.texts;
    let file = name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
    let options = json!({ "title": x.get("board.save"), "defaultPath": format!("{file}.png"), "filters": [{ "name": "PNG", "extensions": ["png"] }, { "name": "SVG", "extensions": ["svg"] }] });
    let Ok(Some(to)) = crate::desktop_host::os::save_dialog(&options) else { return };
    let written = if to.to_lowercase().ends_with(".svg") {
        std::fs::write(&to, svg).map_err(|e| e.to_string())
    } else {
        raster(svg, (f32::INFINITY, f32::INFINITY), MAX_TEXTURE, 2.0).and_then(|p| p.encode_png().map_err(|e| e.to_string())).and_then(|png| std::fs::write(&to, png).map_err(|e| e.to_string()))
    };
    let text = match written {
        Ok(()) => x.call("board.saved", &[&to]),
        Err(e) => x.call("board.notSaved", &[&e]),
    };
    crate::ui::toast(app, ui, &text);
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIAGRAM: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200"><rect x="20" y="20" width="160" height="80" fill="#1e88e5"/><text x="220" y="70" font-family="Arial" font-size="40" fill="#000">Olá</text></svg>"##;

    fn dark(p: &tiny_skia::Pixmap, x0: u32, x1: u32) -> usize {
        (0..p.height()).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| p.pixel(x, y).is_some_and(|c| c.red() < 100 && c.green() < 100 && c.blue() < 100)).count()
    }

    // BUGS #116: a drawing fits its bound with its aspect, never past the cap or its own size times `max_scale`, on
    // white paper; its text is drawn (with a font the board does not have, in Geist).
    #[test]
    fn a_drawing_is_rasterised_fitted_and_capped_with_its_text() {
        let p = raster(DIAGRAM, (200.0, 200.0), 2048, f32::INFINITY).unwrap();
        assert_eq!((p.width(), p.height()), (200, 100));
        assert_eq!(p.pixel(0, 0).map(|c| (c.red(), c.green(), c.blue(), c.alpha())), Some((255, 255, 255, 255)), "white paper");
        let blue = p.pixel(50, 30).unwrap();
        assert!(blue.blue() > 200 && blue.red() < 60, "the rectangle");
        assert!(dark(&p, 110, 200) > 20, "the text is drawn");
        let capped = raster(DIAGRAM, (100_000.0, 100_000.0), 2048, f32::INFINITY).unwrap();
        assert_eq!((capped.width(), capped.height()), (2048, 1024));
        let agent = raster(DIAGRAM, (f32::INFINITY, f32::INFINITY), MAX_PNG, 2.0).unwrap();
        assert_eq!((agent.width(), agent.height()), (800, 400), "twice its own size, under the cap");
        let huge = r#"<svg xmlns="http://www.w3.org/2000/svg" width="90000" height="10"/>"#;
        let p = raster(huge, (f32::INFINITY, f32::INFINITY), MAX_PNG, 2.0).unwrap();
        assert_eq!((p.width(), p.height()), (1024, 1), "a sliver keeps one pixel");
    }

    // BUGS #116: what is no SVG is an error to show or to tell the agent, never a crash.
    #[test]
    fn a_bad_svg_is_an_error() {
        for bad in ["", "hello", "<svg", "<html><body/></html>", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"0\" height=\"10\"/>"] {
            assert!(raster(bad, (100.0, 100.0), 2048, 1.0).err().is_some_and(|e| e.starts_with("bad SVG")), "{bad:?}");
        }
        // With no size at all it is a blank page of usvg's default 100 x 100.
        assert_eq!(raster("<svg xmlns=\"http://www.w3.org/2000/svg\"/>", (100.0, 100.0), 2048, 1.0).map(|p| p.width()), Ok(100));
        assert!(picture("<nope").unwrap_err().starts_with("bad SVG"));
        let path = picture(DIAGRAM).unwrap();
        let png = tiny_skia::Pixmap::decode_png(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!((png.width(), png.height()), (800, 400));
        assert_eq!(picture(DIAGRAM).unwrap(), path, "one file per drawing");
    }
}
