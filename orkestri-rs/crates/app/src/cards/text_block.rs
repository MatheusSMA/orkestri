// ui/src/cards/TextBlockCard.jsx, text-block.js and `.ork-text-block` (ui/styles/drawing.css): free text on the canvas,
// placed by the text tool. A bare card (no header or frame); its frame follows its text. Its text is drawn as text,
// never as markup.
// Entry points: `paint` (the text, or the field while it is edited: a double click opens it), `create`, `edit(ui, id)`
// (opens the editing, for the canvas's `editOnCreate`), `editing`, `toolbar`, `font_size_for`.
// Own (owner request 2026-11-18), past the page, which has none of it: the tool bar, the size from a dragged area, the
// resize by the selection's handles (the size follows the box), and the style fields of the block,
// `isBold`, `isItalic`, `isUnderline` and `color` (a CSS hex, null for the theme's ink), drawn on the whole text.
use super::tools::{self, Bar, pick};
use super::{Ask, Card};
use crate::{App, draw, editor};
use eframe::egui::{self, Color32, Id, Key, Modifiers, Pos2, Rect, Sense, Ui, Vec2};
use serde_json::{Value, json};

pub const PADDING: f32 = 6.0;
pub const LINE_HEIGHT: f32 = 1.2;
// SPEC_DEVIATION (text-block.js): the width rule is fitted to the two observed sizes only: 65 when empty, at least 60.
pub const EMPTY_WIDTH: f32 = 65.0;
pub const MIN_WIDTH: f32 = 60.0;
pub const PLACEHOLDER: &str = "Text";

/// textBlockCard.create: observed, 65 x 41 at the click, monospaced 24 px, no text yet. A block placed by a dragged
/// area comes with the `fontSize` of that area (`font_size_for`); its empty frame grows with it.
pub fn create(fields: &Value) -> ((f64, f64), Value) {
    let size = fields["fontSize"].as_f64().unwrap_or(24.0);
    let (_, height) = block_size("", size as f32, |_| 0.0);
    (((EMPTY_WIDTH as f64 * size / 24.0).ceil().max(EMPTY_WIDTH as f64), height as f64), json!({ "fontSize": size as i64, "isMonospaced": true, "text": "" }))
}

/// The font size of a block placed by dragging an area: one line of it fills the area's height (`block_size` read
/// backwards: a line is size * 1.2 with the padding above and under), whole px, at least the 8 of the original's text.
pub fn font_size_for(height: f64) -> f64 {
    size_for(height, 1)
}

/// The size whose `lines` lines fill `height` (the placement rule, for a block resized by its handles).
pub fn size_for(height: f64, lines: usize) -> f64 {
    ((height - 2.0 * PADDING as f64) / (1.2 * lines.max(1) as f64) + 1e-9).floor().max(8.0) // 1e-9: 48 / 1.2 is 39.999…
}

/// Whether block `id` is being edited (its field has the presses).
pub fn editing(ctx: &egui::Context, id: &str) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::NULL.with(("text-block-editing", id)))).unwrap_or(false)
}

/// blockSize: the frame of a block of `text` at `font_size`, `measure(line)` the drawn width of a line.
pub fn block_size(text: &str, font_size: f32, measure: impl Fn(&str) -> f32) -> (f32, f32) {
    let lines: Vec<&str> = text.split('\n').collect();
    // The host refuses a frame under 40 x 40 (node.setFrame); at the observed 24 px a line is 41 high anyway.
    // In f64 as the page computes it (in f32, 90 * 1.2 is a hair over 108 and the block one px taller).
    let height = (lines.len() as f64 * font_size as f64 * 1.2 + 2.0 * PADDING as f64).ceil().max(40.0) as f32;
    if text.is_empty() {
        return (EMPTY_WIDTH, height);
    }
    let widest = lines.iter().map(|l| measure(l)).fold(0.0, f32::max);
    ((widest + 2.0 * PADDING).ceil().max(MIN_WIDTH), height)
}

/// keyAction: true when the key ends the editing (Enter without Shift, Escape); the others stay in the field.
pub fn key_action(key: Key, shift: bool) -> bool {
    (key == Key::Enter && !shift) || key == Key::Escape
}

/// Opens the editing of block `id` (a new block, or a double click).
pub fn edit(ui: &Ui, id: &str) {
    ui.data_mut(|d| d.insert_temp(Id::NULL.with(("text-block-editing", id)), true));
}

/// The ink of a block: its own colour, else the theme's.
fn ink_of(block: &Value, fg: Color32) -> Color32 {
    block["color"].as_str().and_then(draw::css_color).unwrap_or(fg)
}

fn look<'a>(block: &Value, ink: Color32, size: f32) -> editor::Look<'a> {
    editor::Look {
        font: Some(if block["isMonospaced"] == true { editor::NOTE_FONT } else { editor::SANS }),
        size,
        wrap: false,
        markdown: false,
        read_only: false,
        ink,
        padding: PADDING,
        line: LINE_HEIGHT,
        // The underline is drawn by `underline` (egui puts it at the bottom of the line box, under the frame).
        base: editor::Style { strong: block["isBold"] == true, em: block["isItalic"] == true, ..Default::default() },
        live: None,
        code: None,
    }
}

/// The underline of a block, as Chromium draws one: a tenth of the size under the baseline, a sixteenth thick.
fn underline(ui: &Ui, block: &Value, text: &str, look: &editor::Look, at: Pos2, zoom: f32) {
    if block["isUnderline"] != true || text.is_empty() {
        return;
    }
    let g = editor::galley(ui, text, look, zoom, f32::INFINITY);
    let stroke = egui::Stroke::new((look.size / 16.0).max(1.0) * zoom, look.ink);
    for row in &g.rows {
        let (Some(first), Some(last)) = (row.row.glyphs.first(), row.row.glyphs.last()) else { continue };
        let y = at.y + row.pos.y + first.pos.y + 0.1 * look.size * zoom;
        let x = at.x + row.pos.x;
        ui.painter().with_clip_rect(ui.clip_rect()).line_segment([Pos2::new(x + first.pos.x, y), Pos2::new(x + last.pos.x + last.advance_width, y)], stroke);
    }
}

/// While its handles are dragged (the canvas draws it in a frame other than the stored one), the size that frame gives:
/// by its height, or by its width when only that changed.
fn live_size(card: &Card, block: &Value, text: &str) -> Option<f32> {
    let size = block["fontSize"].as_f64().unwrap_or(24.0);
    let frame = &card.node["frame"];
    let (w, h) = (frame["width"].as_f64().unwrap_or(0.0), frame["height"].as_f64().unwrap_or(0.0));
    let (lw, lh) = ((card.rect.width() / card.zoom) as f64, (card.rect.height() / card.zoom) as f64);
    if (lh - h).abs() > 0.5 {
        Some(size_for(lh, text.split('\n').count()) as f32)
    } else if (lw - w).abs() > 0.5 && w > 0.0 {
        Some((size * lw / w).floor().max(8.0) as f32)
    } else {
        None
    }
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let id = card.node["id"].as_str().unwrap_or_default().to_owned();
    let block = card.node["content"]["textBlock"].clone();
    let stored = block["text"].as_str().unwrap_or_default().to_owned();
    let editing_id = Id::NULL.with(("text-block-editing", id.as_str()));
    let key = format!("text-block:{id}");
    // A block placed by a click opens its field in the frame of that click, and egui takes the keyboard from a field
    // that a click lands outside of (it was not under the pointer: it did not exist yet), so the field never had it and
    // what was typed went nowhere: the field opens the frame after a click.
    let editing = ui.data(|d| d.get_temp::<bool>(editing_id)).unwrap_or(false)
        && (app.editors.open.contains_key(&key) || !ui.input(|i| i.pointer.any_click()));
    if !editing && ui.input(|i| i.pointer.any_click()) {
        ui.ctx().request_repaint();
    }
    let t = app.theme;
    let ink = ink_of(&block, t.fg);
    if !editing {
        let live = live_size(card, &block, &stored);
        resized(app, ui, card, live);
        let size = live.unwrap_or(block["fontSize"].as_f64().unwrap_or(24.0) as f32);
        let response = ui.interact(card.rect, Id::NULL.with(("text-block", id.as_str())), Sense::click());
        if response.double_clicked() {
            edit(ui, &id);
        }
        let (text, ink) = if stored.is_empty() { (PLACEHOLDER, t.fg_muted) } else { (stored.as_str(), ink) };
        let look = look(&block, ink, size);
        let g = editor::galley(ui, text, &look, card.zoom, f32::INFINITY);
        let at = card.rect.min + Vec2::splat(PADDING * card.zoom);
        ui.painter().with_clip_rect(ui.clip_rect()).galley(at, g, ink);
        underline(ui, &block, &stored, &look, at, card.zoom);
        return;
    }
    let started = !app.editors.open.contains_key(&key);
    if started {
        let editor = editor::open(app, &key);
        editor.text = stored.clone();
        editor.loaded = true;
    }
    let field = Id::NULL.with(("editor", key.as_str()));
    if started {
        ui.ctx().memory_mut(|m| m.request_focus(field));
    }
    // Enter and Escape end the editing and keep what was typed; Shift+Enter starts a line (text-block.js `keyAction`).
    let focused = ui.ctx().memory(|m| m.has_focus(field));
    let commit = focused && ui.input_mut(|i| [Key::Enter, Key::Escape].into_iter().any(|key| key_action(key, false) && i.consume_key(Modifiers::NONE, key)));
    let size = block["fontSize"].as_f64().unwrap_or(24.0) as f32;
    let look = look(&block, ink, size);
    let response = editor::show(app, ui, &key, card.rect, card.zoom, &look);
    let text = app.editors.open.get(&key).map(|e| e.text.clone()).unwrap_or_default();
    underline(ui, &block, &text, &look, card.rect.min + Vec2::splat((PADDING * card.zoom).round()), card.zoom);
    if response.as_ref().is_some_and(|r| r.changed()) {
        fit(app, ui, card, &block, &text);
    }
    if commit || (!started && !focused) || response.is_some_and(|r| r.lost_focus()) {
        ui.data_mut(|d| d.remove::<bool>(editing_id));
        app.editors.open.remove(&key);
        if text != stored {
            let _ = app.store.change("node.patch", card.workspace_id, vec![id.clone().into(), json!({ "content": { "kind": "textBlock", "patch": { "text": text } } })]);
        }
        fit(app, ui, card, &block, &text);
    }
}

/// A resize by the handles, once let go: the canvas stored the frame dragged; the block takes the size it was drawn at
/// and its frame follows its text again.
fn resized(app: &mut App, ui: &Ui, card: &Card, live: Option<f32>) {
    let key = Id::NULL.with(("text-block-live", card.node["id"].as_str().unwrap_or_default()));
    if let Some(size) = live {
        ui.data_mut(|d| d.insert_temp(key, size));
    } else if let Some(size) = ui.data_mut(|d| d.remove_temp::<f32>(key)) {
        restyle(app, ui, card, json!({ "fontSize": size as i64 }));
    }
}

/// The frame follows the text, from the block's top left corner.
fn fit(app: &mut App, ui: &Ui, card: &Card, block: &Value, text: &str) {
    let look = look(block, app.theme.fg, block["fontSize"].as_f64().unwrap_or(24.0) as f32);
    let size = look.size;
    let (width, height) = block_size(text, size, |line| editor::galley(ui, line, &look, 1.0, f32::INFINITY).size().x);
    let frame = &card.node["frame"];
    if frame["width"].as_f64() == Some(width as f64) && frame["height"].as_f64() == Some(height as f64) {
        return;
    }
    let id = card.node["id"].as_str().unwrap_or_default();
    let _ = app.store.change("node.setFrame", card.workspace_id, vec![id.into(), json!({ "x": frame["x"], "y": frame["y"], "width": width, "height": height })]);
}

/// The tools of a selected text: its size down and up, Negrito, Itálico, Sublinhado, Padrão, two families, the colour,
/// and Apagar.
pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    tools::pill(app, ui, slot, |app, ui, bar| tools_of(app, ui, card, bar));
}

const SIZE_STEP: f64 = 2.0; // ponytail: the original's step was not read; 2 px a press, at least 8.

fn tools_of(app: &mut App, ui: &mut Ui, card: &Card, bar: &mut Bar) -> Option<Ask> {
    let block = &card.node["content"]["textBlock"];
    let size = block["fontSize"].as_f64().unwrap_or(24.0);
    let mono = block["isMonospaced"] == true;
    let on = |field: &str| block[field] == true;
    let mut next = None;
    // Own (owner request 2026-11-25, BUGS #270): "− 24px +", the number dragged or typed.
    let limits = crate::cards::number_drag::Limits { step: SIZE_STEP as i64, min: 8, max: 400 };
    if let Some(v) = bar.size(app, ui, Id::NULL.with(("text-size", card.node["id"].as_str())), size as i64, limits) {
        next = Some(json!({ "fontSize": v }));
    }
    bar.separator(app, ui);
    bar.group(true);
    for (glyph, field, pt, en) in [("bold", "isBold", "Negrito", "Bold"), ("italic", "isItalic", "Itálico", "Italic"), ("underline", "isUnderline", "Sublinhado", "Underline")] {
        if bar.tool(app, ui, glyph, pick(app, pt, en), on(field), false).is_some_and(|r| r.clicked()) {
            next = Some(json!({ field: !on(field) }));
        }
    }
    let plain = !on("isBold") && !on("isItalic") && !on("isUnderline") && !block["color"].is_string();
    if bar.tool(app, ui, "remove-formatting", pick(app, "Padrão", "Default"), false, plain).is_some_and(|r| r.clicked()) {
        next = Some(json!({ "isBold": false, "isItalic": false, "isUnderline": false, "color": null }));
    }
    bar.group(false);
    bar.separator(app, ui);
    if bar.tool(app, ui, "type", pick(app, "Sans Serif", "Sans Serif"), !mono, false).is_some_and(|r| r.clicked()) && mono {
        next = Some(json!({ "isMonospaced": false }));
    }
    if bar.tool(app, ui, "code", pick(app, "Monoespaçado", "Monospaced"), mono, false).is_some_and(|r| r.clicked()) && !mono {
        next = Some(json!({ "isMonospaced": true }));
    }
    bar.separator(app, ui);
    let pop = Id::NULL.with(("text-block-colour", card.node["id"].as_str().unwrap_or_default()));
    if let Some(r) = bar.tool(app, ui, "palette", pick(app, "Cor", "Colour"), tools::opened(ui, pop).is_some(), false).filter(|r| r.clicked()) {
        tools::toggle(ui, pop, r.rect);
    }
    bar.separator(app, ui);
    let ask = bar.trash(app, ui, pick(app, "Apagar", "Erase")).filter(|r| r.clicked()).map(|_| Ask::Delete);
    if bar.paint
        && let Some(colour) = colours(app, ui, pop, block["color"].as_str())
    {
        next = Some(json!({ "color": colour }));
    }
    if let Some(patch) = next {
        restyle(app, ui, card, patch);
    }
    ask
}

/// The colour box under the palette tool: the twelve colours of the drawing tools, six to a row (22.75 round, 4.875
/// apart, 10 in, as the note's colour box); the chosen one has a ring. Answers the colour picked (and closes).
fn colours(app: &mut App, ui: &mut Ui, pop: Id, chosen: Option<&str>) -> Option<String> {
    let anchor = tools::opened(ui, pop)?;
    let rect = Rect::from_min_size(Pos2::new(anchor.left().round(), (anchor.bottom() + 4.0).round()), Vec2::new(20.0 + 6.0 * 22.75 + 5.0 * 4.875, 20.0 + 2.0 * 22.75 + 4.875));
    let picked = tools::floating(app, ui, pop, rect, anchor, |app, ui, r| {
        let mut picked = None;
        for (i, hex) in crate::drawing::model::COLORS.iter().enumerate() {
            let swatch = Rect::from_min_size(r.min + Vec2::new(10.0 + (i % 6) as f32 * 27.625, 10.0 + (i / 6) as f32 * 27.625), Vec2::splat(22.75));
            draw::rounded(ui, swatch, 11.375, draw::css_color(hex).unwrap_or_default(), egui::Stroke::new(1.0, Color32::from_black_alpha(0x1a)));
            if chosen.is_some_and(|c| c.eq_ignore_ascii_case(hex)) {
                ui.painter().circle_stroke(swatch.center(), 11.375 + 2.0, egui::Stroke::new(1.5, app.theme.accent));
            }
            if ui.interact(swatch, ui.scope_id().with(("text-colour", i)), Sense::click()).on_hover_text(*hex).clicked() {
                picked = Some(hex.to_string());
            }
        }
        picked
    }).flatten();
    if picked.is_some() {
        tools::close(ui, pop);
    }
    picked
}

/// Another size, family or style for the block, and its frame fitted to its text at it.
fn restyle(app: &mut App, ui: &Ui, card: &Card, patch: Value) {
    let id = card.node["id"].as_str().unwrap_or_default();
    let Ok(shown) = app.store.change("node.patch", card.workspace_id, vec![id.into(), json!({ "content": { "kind": "textBlock", "patch": patch } })]) else { return };
    let Some(node) = shown["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == id).cloned() else { return };
    let block = node["content"]["textBlock"].clone();
    let card = Card { node: &node, ..*card };
    fit(app, ui, &card, &block, block["text"].as_str().unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;
    // Consolas at 24 px, as text-block.test.cjs measures.
    fn mono(line: &str) -> f32 {
        line.chars().count() as f32 * 13.2
    }

    #[test]
    fn a_new_block_stores_the_observed_fields_and_the_frame_follows_its_text() {
        assert_eq!(create(&json!({})), ((65.0, 41.0), json!({ "fontSize": 24, "isMonospaced": true, "text": "" })));
        assert_eq!(block_size("", 24.0, mono), (65.0, 41.0));
        assert_eq!(block_size("abc", 24.0, mono), (60.0, 41.0));
        assert_eq!(block_size("abc\ndef", 24.0, mono), (60.0, 70.0));
        assert_eq!(block_size("uma linha bem mais longa", 24.0, mono), ((24.0f32 * 13.2 + 12.0).ceil(), 41.0));
    }

    #[test]
    fn the_frame_never_goes_under_the_40_x_40_the_host_accepts() {
        for size in [1.0, 8.0, 12.0] {
            let (w, h) = block_size("", size, mono);
            assert!(w >= 40.0 && h >= 40.0, "{size}");
        }
    }

    #[test]
    fn a_dragged_area_gives_the_size_whose_line_fills_its_height() {
        // 41 high is the observed 24 px block; a taller area, a larger text whose empty block is as high as the area.
        assert_eq!(font_size_for(41.0), 24.0);
        assert_eq!(font_size_for(60.0), 40.0);
        assert_eq!(font_size_for(120.0), 90.0);
        assert_eq!(font_size_for(20.0), 8.0);
        let ((w, h), fields) = create(&json!({ "fontSize": font_size_for(120.0) }));
        assert_eq!((w, h, fields["fontSize"].clone()), ((65.0f64 * 90.0 / 24.0).ceil(), 120.0, json!(90)));
    }

    #[test]
    fn a_resized_block_takes_the_size_whose_lines_fill_the_box() {
        // Two lines at 24 px make a 70 high block; dragged to 130 high, each line is 49 px; back to 70, 24 again.
        assert_eq!(size_for(70.0, 2), 24.0);
        assert_eq!(size_for(130.0, 2), 49.0);
        assert_eq!(block_size("a\nb", 49.0, mono).1, 130.0);
    }

    #[test]
    fn enter_and_escape_commit_shift_enter_and_other_keys_stay_in_the_field() {
        assert!(key_action(Key::Enter, false));
        assert!(key_action(Key::Escape, false));
        assert!(!key_action(Key::Enter, true));
        assert!(!key_action(Key::A, false));
    }
}
