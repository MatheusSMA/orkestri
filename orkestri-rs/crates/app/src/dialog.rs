// ui/src/shell/Dialog.jsx (Dialog, ConfirmDialog) and the controls its boxes share.
//
// A box is modal: drawn over the whole window on a backdrop, it takes every press and key while it is the top one, and
// asks to close on Escape or on a press on the backdrop. The API, for every screen:
//   modal(ui, id, width, backdrop, |ui, rect| height) -> bool   the box in the middle of the window; `rect` is where it
//                                                                is (its height is the one answered last frame); true
//                                                                when the person asks to close it
//   paper(ui, rect, color)                                       the paper of a box: radius 12.125, the deep shadow
//   confirm(app, ui, id, title, body, confirm, cancel)           ConfirmDialog; Some(true) go ahead, Some(false) close
//   head(app, ui, id, box, &Head) -> (cancel, save)              the head of a sheet (.ork-terminal-dialog header)
//   tabs(app, ui, id, rect, labels, &mut selected)               the pill of tabs (.ork-td-tabs)
//   input / field                                                a one-line text field, bare or with its border
//   switch, checkbox, button, paragraph, lines                   the rest
use crate::App;
use crate::draw::{self, Font, sans};
use crate::theme::Theme;
use eframe::egui::{self, Align2, Color32, FontId, Id, Key, Modifiers, Order, Pos2, Rect, Sense, Stroke, Vec2};

/// `.ork-backdrop`: the whole window darkened under a box.
pub const BACKDROP: Color32 = Color32::from_black_alpha(0x8c);

pub fn modal(ui: &egui::Ui, id: Id, width: f32, backdrop: Color32, content: impl FnOnce(&mut egui::Ui, Rect) -> f32) -> bool {
    shown(ui, id, Order::Foreground, width, backdrop, Some(crate::shell::caption_ink(ui.ctx())), content)
}

/// The same on a layer of its own order (the introduction over every box, the quit layer over that). With `bar` (the ink
/// of the window's buttons) the title strip still moves the window and its buttons work (`shell::window_bar`).
pub fn shown(ui: &egui::Ui, id: Id, order: Order, width: f32, backdrop: Color32, bar: Option<Color32>, content: impl FnOnce(&mut egui::Ui, Rect) -> f32) -> bool {
    let ctx = ui.ctx().clone();
    let window = ctx.content_rect();
    let height_id = id.with("height");
    let height = ctx.data(|d| d.get_temp::<f32>(height_id)).unwrap_or(0.0);
    let area = egui::Area::new(id).order(order).fixed_pos(window.min).constrain(false);
    let layer = area.layer();
    let top = ctx.memory_mut(|m| {
        m.set_modal_layer(layer);
        m.top_modal_layer() == Some(layer)
    });
    let mut close = false;
    area.show(&ctx, |ui| {
        ui.set_min_size(window.size());
        ui.painter().rect_filled(window, 0.0, backdrop);
        let back = ui.interact(window, id.with("backdrop"), Sense::click());
        // A flex box centres it: the place is not put on the pixel grid (a box 279.4 high stands at 260.3).
        let rect = Rect::from_min_size(Pos2::new(window.center().x - width / 2.0, window.center().y - height / 2.0), Vec2::new(width, height));
        ui.interact(rect, id.with("box"), Sense::click());
        // Over the box's paper (the introduction's box is the whole window), under its content.
        if let Some(ink) = bar {
            crate::shell::window_bar(ui, window, ink);
        }
        let used = content(ui, rect);
        if used != height {
            ui.ctx().data_mut(|d| d.insert_temp(height_id, used));
            ui.ctx().request_repaint();
        }
        close = back.hovered() && ui.input(|i| i.pointer.any_pressed());
    });
    close || (top && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)))
}

/// The paper of the boxes of the terminal dialog's family: `0 25px 50px -12px #00000040` under a rounded sheet.
pub fn paper(ui: &egui::Ui, rect: Rect, color: Color32) {
    // A negative spread is the same shadow cast by the box shrunk by it.
    let shadow = egui::epaint::Shadow { offset: [0, 25], blur: 50, spread: 0, color: Color32::from_black_alpha(0x40) };
    ui.painter().add(shadow.as_shape(rect.shrink(12.0), draw::radius_of(12.125)));
    draw::fill(ui, rect, 12.125, color);
}

/// ConfirmDialog: `.ork-dialog`, the title, the body, Cancel and the button that goes ahead.
pub fn confirm(app: &mut App, ui: &egui::Ui, id: Id, title: &str, body: &str, go: &str, cancel: &str) -> Option<bool> {
    ask(app, ui, id, title, body, go, cancel, None)
}

/// The same with "Não perguntar novamente" under the body: going ahead with it ticked turns the preference `off` off.
#[allow(clippy::too_many_arguments)]
pub fn ask(app: &mut App, ui: &egui::Ui, id: Id, title: &str, body: &str, go: &str, cancel: &str, off: Option<&str>) -> Option<bool> {
    let ticked = id.with("again");
    let mut again = ui.data(|d| d.get_temp::<bool>(ticked)).unwrap_or(false);
    let again_text = if app.texts.english { "Don't ask again" } else { "Não perguntar novamente" };
    let t = app.theme;
    // Its width is what its content needs, between 320 and 480 (min-width, max-width), with 16 of padding and a border.
    let wide = |text: &str| draw::width(ui, text, sans(11.5, 400.0)) + 22.0;
    let natural = draw::width(ui, title, sans(14.0, 600.0)).max(draw::width(ui, body, sans(13.0, 400.0))).max(wide(cancel) + 8.0 + wide(go));
    // min-width and max-width hold the content box (measured: a long body makes the box 514 wide).
    let width = natural.clamp(320.0, 480.0) + 34.0;
    let mut answer = None;
    let closed = modal(ui, id, width, BACKDROP, |ui, rect| {
        // --shadow-node-selected: 0 8px 36px #00000075, 0 0 0 .5px #ffffff14.
        let shadow = egui::epaint::Shadow { offset: [0, 8], blur: 36, spread: 0, color: Color32::from_black_alpha(0x75) };
        ui.painter().add(shadow.as_shape(rect, draw::radius_of(10.0)));
        draw::rounded(ui, rect, 10.0, t.bg, Stroke::new(1.0, t.border_strong));
        let left = rect.left() + 17.0;
        let inner = width - 34.0;
        let mut y = rect.top() + 17.0;
        y += lines(ui, left, y, inner, 19.6, title, sans(14.0, 600.0), t.fg) + 10.0;
        // The body's 12 below and the actions' 4 above collapse to 12.
        y += lines(ui, left, y, inner, 18.2, body, sans(13.0, 400.0), t.fg_muted) + 12.0;
        if off.is_some() {
            let hit = Rect::from_min_size(Pos2::new(left, y), Vec2::new(19.0 + draw::width(ui, again_text, sans(12.0, 400.0)), 18.0));
            checkbox(&t, ui, ticked.with("box"), Pos2::new(left, y + 2.5), hit, &mut again, true);
            lines(ui, left + 19.0, y, inner - 19.0, 18.0, again_text, sans(12.0, 400.0), t.fg_muted);
            y += 18.0 + 14.0;
        }
        let go_rect = Rect::from_min_size(Pos2::new(rect.right() - 17.0 - wide(go), y), Vec2::new(wide(go), 28.1));
        let cancel_rect = Rect::from_min_size(Pos2::new(go_rect.left() - 8.0 - wide(cancel), y), Vec2::new(wide(cancel), 28.1));
        for (r, text, ink, value) in [(cancel_rect, cancel, t.fg, false), (go_rect, go, t.destructive, true)] {
            if button(ui, id.with(text), r, 8.0, t.bg_elevated, Some(t.border), text, sans(11.5, 400.0), ink, true).clicked() {
                answer = Some(value);
            }
        }
        y + 28.1 + 17.0 - rect.top()
    });
    let answer = if closed { Some(false) } else { answer };
    ui.data_mut(|d| if answer.is_some() { d.remove::<bool>(ticked); } else { d.insert_temp(ticked, again); });
    if answer == Some(true) && again && let Some(key) = off {
        let _ = app.store.set_preferences(serde_json::json!({ key: false }));
    }
    answer
}

/// The head of a sheet (`.ork-terminal-dialog header`): Cancel at the left, the title in the middle, the action at the right.
pub struct Head<'a> {
    pub cancel: Option<&'a str>,
    pub title: &'a str,
    pub save: Option<&'a str>,
    pub save_on: bool,
    /// The action in red on a red tint (deleting).
    pub danger: bool,
    /// Cancel at 15 px instead of 17 (the routine box).
    pub small_cancel: bool,
    /// The button that has the keyboard as the box opens (Cancel, the action): drawn on the hover paper (:focus-visible).
    pub lit: (bool, bool),
}

/// Paints the head along the top of `sheet` (44 high with its rule) and answers (Cancel pressed, action pressed).
pub fn head(app: &mut App, ui: &egui::Ui, id: Id, sheet: Rect, h: &Head) -> (bool, bool) {
    let t = app.theme;
    let bar = Rect::from_min_size(sheet.min, Vec2::new(sheet.width(), 44.0));
    ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, t.border));
    // The items are centred in the content box: 9.75 below the top, above the 1 px rule.
    let mid = bar.top() + 9.75 + (44.0 - 9.75 - 1.0) / 2.0;
    draw::text(ui, bar.center().x, mid - 21.25 / 2.0, 21.25, h.title, sans(17.0, 600.0), t.fg, Align2::CENTER_TOP, None);
    let mut out = (false, false);
    let side = |text: &str, font: Font, line: f32, right: bool, on: bool, danger: bool, lit: bool| {
        let w = draw::width(ui, text, font) + 2.0 * 8.125 + 2.0;
        let x = if right { bar.right() - 9.75 - w } else { bar.left() + 9.75 };
        let rect = Rect::from_min_size(Pos2::new(x, mid - 13.0), Vec2::new(w, 26.0));
        let r = ui.interact(rect, id.with(("head", right)), if on { Sense::click() } else { Sense::hover() });
        let alpha = if on { 1.0 } else { 0.5 };
        if danger {
            draw::fill(ui, rect, 8.125, Color32::from_rgb(0xff, 0x3b, 0x30).gamma_multiply(0.1 * alpha));
        } else if on && (r.hovered() || lit) {
            draw::fill(ui, rect, 8.125, t.bg_hover);
        }
        let ink = if danger { Color32::from_rgb(0xff, 0x3b, 0x30) } else { t.accent_text() };
        draw::text(ui, rect.center().x, mid - line / 2.0, line, text, font, ink.gamma_multiply(alpha), Align2::CENTER_TOP, None);
        on && r.clicked()
    };
    if let Some(cancel) = h.cancel {
        let (size, line) = if h.small_cancel { (15.0, 21.4286) } else { (17.0, 24.2857) };
        out.0 = side(cancel, sans(size, 500.0), line, false, true, false, h.lit.0);
    }
    if let Some(save) = h.save {
        out.1 = side(save, sans(15.0, 500.0), 21.4286, true, h.save_on, h.danger, h.lit.1);
    }
    out
}

/// `.ork-td-tabs`: a pill of equal tabs; the chosen one on the paper. `rect` is the pill; answers the tab pressed.
pub fn tabs(app: &mut App, ui: &egui::Ui, id: Id, rect: Rect, labels: &[&str], selected: usize) -> Option<usize> {
    let t = app.theme;
    draw::fill(ui, rect, 9.0, t.fg.gamma_multiply(0.06));
    let inner = rect.shrink(1.625);
    let w = (inner.width() - 1.625 * (labels.len() as f32 - 1.0)) / labels.len() as f32;
    let mut out = None;
    for (i, label) in labels.iter().enumerate() {
        let tab = Rect::from_min_size(Pos2::new(inner.left() + i as f32 * (w + 1.625), inner.top()), Vec2::new(w, inner.height()));
        if i == selected {
            let shadow = egui::epaint::Shadow { offset: [0, 1], blur: 2, spread: 0, color: Color32::from_black_alpha(0x1f) };
            ui.painter().add(shadow.as_shape(tab, draw::radius_of(7.0)));
            draw::rounded(ui, tab, 7.0, t.bg, Stroke::new(0.5, Color32::from_black_alpha(0x14)));
        }
        let ink = if i == selected { t.fg } else { t.fg_muted };
        draw::text(ui, tab.center().x, tab.center().y - 18.5714 / 2.0, 18.5714, label, sans(13.0, 500.0), ink, Align2::CENTER_TOP, None);
        if ui.interact(tab, id.with(i), Sense::click()).clicked() {
            out = Some(i);
        }
    }
    out
}

/// A plain button: its paper, an optional 1 px border, the label in the middle. A disabled one is drawn at half ink and takes no press.
#[allow(clippy::too_many_arguments)]
pub fn button(ui: &egui::Ui, id: Id, rect: Rect, radius: f32, fill: Color32, border: Option<Color32>, label: &str, font: Font, ink: Color32, on: bool) -> egui::Response {
    let r = ui.interact(rect, id, if on { Sense::click() } else { Sense::hover() });
    let a = if on { 1.0 } else { 0.5 };
    draw::rounded(ui, rect, radius, fill.gamma_multiply(a), border.map_or(Stroke::NONE, |c| Stroke::new(1.0, c.gamma_multiply(a))));
    let line = font.size * 1.4;
    draw::text(ui, rect.center().x, rect.center().y - line / 2.0, line, label, font, ink.gamma_multiply(a), Align2::CENTER_TOP, None);
    r
}

/// The browser's focus ring around the button that has the keyboard as a box opens (data-autofocus), drawn while no
/// field has taken the keyboard: 2 px of #db9a00 inside 1 px of white (measured on routines-panel-light).
pub fn ring(ui: &egui::Ui, rect: Rect, radius: f32) {
    if ui.ctx().memory(|m| m.focused().is_none()) {
        ui.painter().rect_stroke(rect.expand(2.0), draw::radius_of(radius + 2.0), Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Outside);
        ui.painter().rect_stroke(rect, draw::radius_of(radius), Stroke::new(2.0, Color32::from_rgb(0xdb, 0x9a, 0x00)), egui::StrokeKind::Outside);
    }
}

/// The lines `text` breaks into at `width`.
pub fn wrap(ui: &egui::Ui, text: &str, font: Font, width: f32) -> Vec<String> {
    let format = egui::TextFormat { font_id: FontId::new(font.size, font.family()), extra_letter_spacing: font.spacing, ..Default::default() };
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = width;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    galley.rows.iter().map(|row| row.glyphs.iter().map(|g| g.chr).collect::<String>().trim_end().to_owned()).collect()
}

/// A paragraph from its top-left, `line` px per line. Answers its height.
#[allow(clippy::too_many_arguments)]
pub fn lines(ui: &egui::Ui, left: f32, top: f32, width: f32, line: f32, text: &str, font: Font, color: Color32) -> f32 {
    let rows = wrap(ui, text, font, width);
    for (i, row) in rows.iter().enumerate() {
        draw::text(ui, left, top + i as f32 * line, line, row, font, color, Align2::LEFT_TOP, None);
    }
    rows.len() as f32 * line
}

/// The same, each line centred on `centre`.
#[allow(clippy::too_many_arguments)]
pub fn centred(ui: &egui::Ui, centre: f32, top: f32, width: f32, line: f32, text: &str, font: Font, color: Color32) -> f32 {
    let rows = wrap(ui, text, font, width);
    for (i, row) in rows.iter().enumerate() {
        draw::text(ui, centre, top + i as f32 * line, line, row, font, color, Align2::CENTER_TOP, None);
    }
    rows.len() as f32 * line
}

/// The border of a field: `#0000001a` on light paper, `--border` on dark; the accent while it has the keyboard.
pub fn edge(t: &Theme, focused: bool) -> Color32 {
    if focused { t.accent } else if t.dark { t.border } else { Color32::from_black_alpha(0x1a) }
}

/// A one-line text field with no frame: its text sits where the browser puts it in a line box `line` high centred in
/// `rect`, `pad` in from the left, and the placeholder 0.95 px above it (draw.rs calibration). `focus` gives it the
/// keyboard (data-autofocus) this frame.
#[allow(clippy::too_many_arguments)]
pub fn input(ui: &mut egui::Ui, id: Id, rect: Rect, pad: f32, text: &mut String, font: Font, line: f32, ink: Color32, placeholder: &str, hint: Color32, max: usize, focus: bool) -> egui::Response {
    let top = rect.center().y - line / 2.0;
    if text.is_empty() && !placeholder.is_empty() {
        draw::text(ui, rect.left() + pad, top - 0.95, line, placeholder, font, hint, Align2::LEFT_TOP, Some(rect.width() - 2.0 * pad));
    }
    // Where the CSS line box puts the baseline (draw::text, Geist typo metrics), and where egui puts it in a row.
    let (ascent, descent) = if font.mono { (1900.0 / 2048.0, 480.0 / 2048.0) } else { (1.005, 0.295) };
    let baseline = top + (line - (ascent + descent) * font.size) / 2.0 + ascent * font.size;
    let g = draw::galley(ui, "x", font, ink, None);
    let row_baseline = g.rows.first().and_then(|r| r.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(ascent * font.size);
    let at = Rect::from_min_size(Pos2::new(rect.left() + pad, baseline - row_baseline), Vec2::new(rect.width() - 2.0 * pad, g.size().y));
    let edit = egui::TextEdit::singleline(text)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(FontId::new(font.size, font.family()))
        .text_color(ink)
        .char_limit(max)
        .desired_width(at.width());
    // The selection as the browser paints it in a field: the accent, light, under the ink.
    let r = ui.scope(|ui| {
        let light_ink = ink.r() as u32 + ink.g() as u32 + ink.b() as u32 > 3 * 128;
        ui.visuals_mut().selection.bg_fill = if light_ink { Color32::from_rgb(0x26, 0x4f, 0x78) } else { Color32::from_rgb(0xb4, 0xd7, 0xff) };
        ui.visuals_mut().selection.stroke.color = ink;
        ui.put(at, edit)
    }).inner;
    if focus {
        r.request_focus();
    }
    r
}

/// A multi-line field kept inside `rect`: clipped to it, scrolling when its text is taller (a `<textarea>`). Answers
/// the field's response.
pub fn text_area(ui: &mut egui::Ui, rect: Rect, id: Id, edit: egui::TextEdit) -> egui::Response {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id.with("area")).max_rect(rect));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    let edit = edit.id(id).min_size(Vec2::new(0.0, rect.height()));
    egui::ScrollArea::vertical().id_salt(id.with("scroll")).max_height(rect.height()).auto_shrink([false, false]).show(&mut child, |ui| ui.add(edit)).inner
}

/// Selects the whole text of field `id` (an `onFocus={event => event.target.select()}`).
pub fn select_all(ui: &egui::Ui, id: Id, text: &str) {
    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
    state.cursor.set_char_range(Some(egui::text_selection::CCursorRange::select_all_str(text)));
    state.store(ui.ctx(), id);
}

/// Whether a field has the keyboard, also while the window is not the active one (as `:focus` is drawn).
pub fn focused(ui: &egui::Ui, r: &egui::Response) -> bool {
    ui.memory(|m| m.has_focus(r.id))
}

/// The common field: a rounded box with the border of `edge`, the text `pad` in.
#[allow(clippy::too_many_arguments)]
pub fn field(app: &App, ui: &mut egui::Ui, id: Id, rect: Rect, radius: f32, pad: f32, text: &mut String, font: Font, placeholder: &str, max: usize, focus: bool) -> egui::Response {
    let t = app.theme;
    let r = input(ui, id, rect, pad, text, font, font.size * 1.4, t.fg, placeholder, t.fg_muted, max, focus);
    draw::rounded(ui, rect, radius, Color32::TRANSPARENT, Stroke::new(1.0, edge(&t, focused(ui, &r))));
    r
}

/// `.ork-switch` (settings/controls.jsx Switch): a track with the 18 px knob 2 px in; on, the knob moves 16 to the right
/// and the track takes the accent. Answers true when it was pressed (the value is already flipped).
pub fn switch(t: &Theme, ui: &egui::Ui, id: Id, rect: Rect, on: &mut bool, enabled: bool) -> bool {
    let r = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    let pressed = r.clicked();
    if pressed {
        *on = !*on;
    }
    let k = ui.ctx().animate_bool_with_time(id, *on, 0.15);
    let off = if t.dark { Color32::from_white_alpha(0x40) } else { Color32::from_black_alpha(0x29) };
    let a = if enabled { 1.0 } else { 0.45 };
    draw::fill(ui, rect, rect.height() / 2.0, off.lerp_to_gamma(t.accent, k).gamma_multiply(a));
    let knob = Rect::from_min_size(rect.min + Vec2::new(2.0 + 16.0 * k, 2.0), Vec2::splat(18.0));
    let shadow = egui::epaint::Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(0x4d) };
    ui.painter().add(shadow.as_shape(knob, draw::radius_of(9.0)));
    ui.painter().circle_filled(knob.center(), 9.0, Color32::WHITE.gamma_multiply(a));
    pressed
}

/// A native check box, 13 px: a rounded square, the accent with a white tick when ticked. Answers true when pressed.
pub fn checkbox(t: &Theme, ui: &egui::Ui, id: Id, at: Pos2, hit: Rect, on: &mut bool, enabled: bool) -> bool {
    let r = ui.interact(hit, id, if enabled { Sense::click() } else { Sense::hover() });
    let pressed = r.clicked();
    if pressed {
        *on = !*on;
    }
    let a = if enabled { 1.0 } else { 0.45 };
    let rect = Rect::from_min_size(at, Vec2::splat(13.0));
    if *on {
        draw::fill(ui, rect, 2.0, t.accent.gamma_multiply(a));
        let tick = [Pos2::new(3.0, 6.8), Pos2::new(5.4, 9.2), Pos2::new(10.0, 4.0)].map(|p| at + p.to_vec2());
        ui.painter().add(egui::Shape::line(tick.to_vec(), Stroke::new(1.6, Color32::WHITE.gamma_multiply(a))));
    } else {
        let (paper, line) = if t.dark { (Color32::from_rgb(0x3b, 0x3b, 0x3b), Color32::from_rgb(0x85, 0x85, 0x85)) } else { (Color32::WHITE, Color32::from_rgb(0x76, 0x76, 0x76)) };
        draw::rounded(ui, rect, 2.0, paper.gamma_multiply(a), Stroke::new(1.0, line.gamma_multiply(a)));
    }
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;

    // BUGS #124: over a box and over the introduction (the same layer, its box the whole window) the title strip still
    // moves the window: a drag on it starts the system's move, a double press maximises, the window's buttons work, and
    // none of it closes the box; a press on the backdrop below the strip still does. Without the bar, the backdrop took
    // the strip.
    #[test]
    fn the_title_strip_moves_the_window_over_a_box() {
        use egui::{Event, PointerButton, RawInput, ViewportCommand};
        let run = |bar: Option<Color32>, (w, h): (f32, f32), steps: &[(Pos2, Option<bool>)]| {
            let ctx = egui::Context::default();
            let (mut closed, mut commands) = (false, vec![]);
            for (i, (at, press)) in [(Pos2::new(1.0, 700.0), None)].iter().chain(steps).enumerate() {
                let mut events = vec![Event::PointerMoved(*at)];
                events.extend(press.map(|pressed| Event::PointerButton { pos: *at, button: PointerButton::Primary, pressed, modifiers: Default::default() }));
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))), time: Some(i as f64 * 0.05), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| closed |= shown(ui, Id::unique("box"), Order::Tooltip, w, BACKDROP, bar, |_, _| h));
                out.textures_delta.clear();
                // (egui's own first-frame SetTheme left out.)
                commands.extend(out.viewport_output[&egui::ViewportId::ROOT].commands.iter().filter(|c| !matches!(c, ViewportCommand::SetTheme(_))).cloned());
            }
            (closed, commands)
        };
        let (strip, below, close) = (Pos2::new(400.0, 15.0), Pos2::new(100.0, 400.0), Pos2::new(1280.0 - 23.0, 19.0));
        let drag = [(strip, None), (strip, Some(true)), (strip + Vec2::new(30.0, 0.0), None), (strip + Vec2::new(30.0, 0.0), Some(false))];
        let twice = [(strip, Some(true)), (strip, Some(false)), (strip, Some(true)), (strip, Some(false))];
        for size in [(400.0, 200.0), (1280.0, 800.0)] {
            assert_eq!(run(Some(Color32::WHITE), size, &drag), (false, vec![ViewportCommand::StartDrag]), "{size:?}");
            assert_eq!(run(Some(Color32::WHITE), size, &twice), (false, vec![ViewportCommand::Maximized(true)]), "{size:?}");
            assert_eq!(run(Some(Color32::WHITE), size, &[(close, None), (close, Some(true)), (close, Some(false))]), (false, vec![ViewportCommand::Close]), "{size:?}");
        }
        assert!(run(Some(Color32::WHITE), (400.0, 200.0), &[(below, None), (below, Some(true))]).0);
        assert_eq!(run(None, (400.0, 200.0), &drag), (true, vec![]));
    }

    #[test]
    fn a_field_border_follows_the_theme_and_the_focus() {
        assert_eq!(edge(&crate::theme::LIGHT, false), Color32::from_black_alpha(0x1a));
        assert_eq!(edge(&crate::theme::DARK, false), crate::theme::DARK.border);
        assert_eq!(edge(&crate::theme::DARK, true), crate::theme::DARK.accent);
    }
}
