// ui/src/settings/controls.jsx and the shared rules of ui/styles/settings.css: a titled section, one row per setting,
// the switch, the select, the stepper, the buttons and the second row of tabs. A tab places them literally, top to
// bottom, through a `Flow` (the column of the panel, in css px).
use crate::draw::{self, Font, mono, sans};
use crate::App;
use crate::cards::number_drag::Limits;
use eframe::egui::{
    self, Align2, Color32, FontId, Id, Order, Pos2, Rect, Sense, Stroke, Vec2,
    text::{LayoutJob, TextFormat},
};

/// `.ork-select` and the inputs of the settings: one border colour in both themes.
pub const FIELD_BORDER: Color32 = Color32::from_rgba_unmultiplied_const(0x76, 0x76, 0x80, 0x40);
/// The arrow box a Chromium menulist adds after the widest option (measured: our selects came out 1 px wider than the
/// reference with 21).
const ARROW: f32 = 20.0;

/// The column a tab is written into: `.ork-settings-section` blocks, 6.5 apart inside a section, 16 px padding.
pub struct Flow {
    pub left: f32,
    pub right: f32,
    pub y: f32,
    /// The next section is the `:first-of-type` one: no rule above it, no padding on top.
    pub first: bool,
    items: usize,
}

impl Flow {
    pub fn new(left: f32, right: f32, y: f32) -> Self {
        Flow { left, right, y, first: true, items: 0 }
    }
    pub fn width(&self) -> f32 {
        self.right - self.left
    }
    /// The top of the next item of a section (the flex gap before it), the item `h` tall.
    pub fn item(&mut self, h: f32) -> f32 {
        let top = self.open();
        self.y += h;
        top
    }
    /// The same when the height is known only after painting: the caller moves `y` to the item's bottom.
    pub fn open(&mut self) -> f32 {
        if self.items > 0 {
            self.y += 6.5;
        }
        self.items += 1;
        self.y
    }
    pub fn end(&mut self) {
        self.y += 16.0;
        self.items = 0;
    }
}

/// `<Section title>`: the rule above (not on the first), the padding and the h3.
pub fn section(app: &App, ui: &egui::Ui, f: &mut Flow, title: Option<&str>) {
    if !f.first {
        ui.painter().hline(f.left..=f.right, f.y + 0.5, Stroke::new(1.0, app.theme.border));
        f.y += 1.0 + 16.0;
    }
    f.first = false;
    f.items = 0;
    if let Some(title) = title {
        let top = f.item(16.25 + 6.0);
        draw::text(ui, f.left, top, 16.25, &title.to_uppercase(), sans(11.0, 500.0).spacing(0.275), app.theme.fg_muted, Align2::LEFT_TOP, None);
    }
}

/// The lines `text` breaks into at `width`, as egui wraps it (words, then anywhere).
pub fn lines(ui: &egui::Ui, text: &str, font: Font, width: f32) -> Vec<String> {
    if text.is_empty() {
        return vec![];
    }
    let format = TextFormat { font_id: FontId::new(font.size, font.family()), extra_letter_spacing: font.spacing, ..Default::default() };
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = width.max(1.0);
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    galley.rows.iter().map(|row| row.glyphs.iter().map(|g| g.chr).collect::<String>().trim_end().to_owned()).collect()
}

/// Wrapped text, one CSS line box of `line` per line. Answers its height.
pub fn para(ui: &egui::Ui, x: f32, top: f32, width: f32, line: f32, text: &str, font: Font, color: Color32) -> f32 {
    let rows = lines(ui, text, font, width);
    for (i, row) in rows.iter().enumerate() {
        draw::text(ui, x, top + i as f32 * line, line, row, font, color, Align2::LEFT_TOP, None);
    }
    rows.len() as f32 * line
}

/// `.ork-settings-note` (line 17, muted) or `.ork-settings-failure` (line 16.25, destructive) as an item of a section,
/// where `.ork-settings-section > p` makes them 13 px (measured). `tag` puts the unavailable word after the text, inline.
pub fn note(app: &App, ui: &egui::Ui, f: &mut Flow, text: &str, failure: bool, tag: bool) {
    let (line, color) = if failure { (16.25, app.theme.destructive) } else { (17.0, app.theme.fg_muted) };
    let font = sans(13.0, 400.0);
    let top = f.open();
    let mut rows = lines(ui, text, font, f.width());
    let mut h = 0.0;
    for row in &rows {
        draw::text(ui, f.left, top + h, line, row, font, color, Align2::LEFT_TOP, None);
        h += line;
    }
    if tag {
        let unavailable = crate::settings::t(app, "unavailable");
        let w = tag_width(ui, unavailable);
        let last = rows.pop().unwrap_or_default();
        let end = draw::width(ui, &format!("{last} "), font);
        let (x, y) = if end + w <= f.width() { (f.left + end, top + h - line) } else { (f.left, top + h) };
        if y >= top + h {
            h += line;
        }
        // An inline em: 15 tall (10 px content and its border), its ink 2 under the line's top (measured on
        // settings-agents-accounts), its text on the line's baseline.
        let rect = px(Rect::from_min_size(Pos2::new(x, y + 2.0), Vec2::new(w, 15.0)));
        draw::rounded(ui, rect, 7.5, Color32::TRANSPARENT, Stroke::new(1.0, app.theme.border_strong));
        draw::text(ui, x + 6.0, y + 3.0, line, unavailable, sans(10.0, 400.0), app.theme.warning, Align2::LEFT_TOP, None);
    }
    f.y = top + h;
}

pub fn tag_width(ui: &egui::Ui, text: &str) -> f32 {
    draw::width(ui, text, sans(10.0, 400.0)) + 12.0
}

/// `.ork-unavailable-tag`: the word "Indisponível" in a pill, 16 px tall.
pub fn paint_tag(app: &App, ui: &egui::Ui, x: f32, top: f32, text: &str) {
    let w = tag_width(ui, text);
    draw::rounded(ui, px(Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, 16.0))), 8.0, Color32::TRANSPARENT, Stroke::new(1.0, app.theme.border_strong));
    draw::text(ui, x + 6.0, top + 1.0, 14.0, text, sans(10.0, 400.0), app.theme.warning, Align2::LEFT_TOP, None);
}

/// A control at the right of a row.
pub enum Ctl<'a> {
    Switch { on: bool, disabled: bool },
    Select { value: &'a str, options: Vec<(String, String)>, disabled: bool },
    Stepper(Step<'a>),
    Button { text: &'a str, disabled: bool },
    /// A span of the panel's own text (11.4 / 16.25).
    Text(&'a str),
    /// Room for a control the caller paints itself.
    Space(Vec2),
}

pub struct Step<'a> {
    pub value: f64,
    pub unit: &'a str,
    pub step: f64,
    pub min: f64,
    pub max: f64,
    pub disabled: bool,
    /// The original's stepper (Settings › Terminal): 84 by 22 on the paper, no border.
    pub flat: bool,
}

impl<'a> Step<'a> {
    pub fn new(value: f64, unit: &'a str) -> Self {
        Step { value, unit, step: 1.0, min: f64::NEG_INFINITY, max: f64::INFINITY, disabled: false, flat: false }
    }
    pub fn flat(mut self) -> Self {
        self.flat = true;
        self
    }
    pub fn limits(mut self, step: f64, min: f64, max: f64) -> Self {
        (self.step, self.min, self.max) = (step, min, max);
        self
    }
}

#[derive(Debug, PartialEq)]
pub enum Out {
    None,
    Toggle(bool),
    Pick(String),
    Set(f64),
    Click,
}

/// A number as JS writes it into a string: no decimals when it is whole.
pub fn js_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { format!("{v}") }
}

pub fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    draw::width(ui, text, sans(11.0, 600.0)) + 18.0
}

fn stepper_width(ui: &egui::Ui, s: &Step) -> f32 {
    let text = draw::width(ui, &format!("{}{}", js_num(s.value), s.unit), mono(12.0));
    2.0 + 48.0 + text.max(44.0) + 8.0
}

pub fn select_width(ui: &egui::Ui, options: &[(String, String)]) -> f32 {
    options.iter().map(|(_, text)| draw::width(ui, text, sans(13.0, 400.0))).fold(0.0, f32::max) + 18.0 + ARROW
}

pub fn size(ui: &egui::Ui, ctl: &Ctl) -> Vec2 {
    match ctl {
        Ctl::Switch { .. } => Vec2::new(38.0, 22.0),
        Ctl::Select { options, .. } => Vec2::new(select_width(ui, options), 26.0),
        Ctl::Stepper(s) if s.flat => Vec2::new(84.0, 22.0),
        Ctl::Stepper(s) => Vec2::new(stepper_width(ui, s), 26.0),
        Ctl::Button { text, .. } => Vec2::new(button_width(ui, text), 23.0),
        Ctl::Text(text) => Vec2::new(draw::width(ui, text, sans(11.4, 400.0)), 16.25),
        Ctl::Space(size) => *size,
    }
}

/// `<Row label hint unavailable>{controls}</Row>`: `.ork-setting`, the text column then the controls, 12 apart, centred
/// on each other, at least 30 tall. Answers what each control was told.
pub fn row(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, label: &str, hint: Option<&str>, unavailable: bool, ctls: Vec<Ctl>) -> Vec<Out> {
    let t = app.theme;
    let sizes: Vec<Vec2> = ctls.iter().map(|c| size(ui, c)).collect();
    let text_w = f.width() - sizes.iter().map(|s| s.x + 12.0).sum::<f32>();
    let word = crate::settings::t(app, "unavailable");
    let tag_w = if unavailable { tag_width(ui, word) + 6.0 } else { 0.0 };
    let label_lines = lines(ui, label, sans(13.0, 400.0), text_w - tag_w);
    let hint_lines = hint.map(|h| lines(ui, h, sans(11.0, 400.0), text_w)).unwrap_or_default();
    let text_h = 18.59375 * label_lines.len().max(1) as f32 + 15.0 * hint_lines.len() as f32;
    let h = sizes.iter().map(|s| s.y).fold(text_h.max(30.0), f32::max);
    let top = f.item(h);
    let ty = top + (h - text_h) / 2.0;
    let color = if unavailable { t.fg_muted } else { t.fg };
    let mut end = f.left;
    for (i, line) in label_lines.iter().enumerate() {
        end = f.left + draw::text(ui, f.left, ty + i as f32 * 18.59375, 18.59375, line, sans(13.0, 400.0), color, Align2::LEFT_TOP, None);
    }
    let label_h = 18.59375 * label_lines.len().max(1) as f32;
    if unavailable {
        paint_tag(app, ui, end + 6.0, ty + (label_h - 16.0) / 2.0, word);
    }
    for (i, line) in hint_lines.iter().enumerate() {
        draw::text(ui, f.left, ty + label_h + i as f32 * 15.0, 15.0, line, sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
    }
    let mut x = f.left + text_w + 12.0;
    let mut outs = vec![];
    for (i, (ctl, s)) in ctls.into_iter().zip(sizes).enumerate() {
        let rect = Rect::from_min_size(Pos2::new(x, top + (h - s.y) / 2.0), s);
        outs.push(paint(app, ui, rect, ctl, Id::unique(("setting", label, i))));
        x += s.x + 12.0;
    }
    outs
}

/// Paints one control in `rect` (its own size) and answers what the person did to it.
pub fn paint(app: &mut App, ui: &mut egui::Ui, rect: Rect, ctl: Ctl, id: Id) -> Out {
    match ctl {
        Ctl::Switch { on, disabled } => switch(app, ui, rect, on, disabled, id),
        Ctl::Select { value, options, disabled } => select(app, ui, rect, value, &options, disabled, id),
        Ctl::Stepper(s) => stepper(app, ui, rect, &s, id),
        Ctl::Button { text, disabled } => {
            if button(app, ui, rect, text, disabled, id) { Out::Click } else { Out::None }
        }
        Ctl::Text(text) => {
            draw::text(ui, rect.left(), rect.top(), 16.25, text, sans(11.4, 400.0), app.theme.fg, Align2::LEFT_TOP, None);
            Out::None
        }
        Ctl::Space(_) => Out::None,
    }
}

/// A box on whole pixels, as Chromium paints backgrounds and borders.
pub fn px(r: Rect) -> Rect {
    Rect::from_min_max(Pos2::new(r.min.x.round(), r.min.y.round()), Pos2::new(r.max.x.round(), r.max.y.round()))
}

/// `button:disabled { opacity: .45 }` (shell.css): a Ui to paint a control into, faded when it is disabled.
pub fn faded(ui: &egui::Ui, disabled: bool) -> egui::Ui {
    dimmed(ui, if disabled { 0.45 } else { 1.0 })
}

/// A Ui painting at `opacity` (a disabled select is 0.7, the UA's `select:disabled`; measured).
pub fn dimmed(ui: &egui::Ui, opacity: f32) -> egui::Ui {
    let mut child = egui::Ui::new(ui.ctx().clone(), ui.scope_id().with("faded"), egui::UiBuilder::new().layer_id(ui.layer_id()).max_rect(ui.max_rect()));
    child.set_clip_rect(ui.clip_rect());
    child.set_opacity(ui.opacity() * opacity);
    child
}

/// A press on an enabled control.
pub fn pressed(ui: &egui::Ui, rect: Rect, id: Id, disabled: bool) -> bool {
    !disabled && ui.interact(rect, id, Sense::click()).clicked()
}

/// `.ork-switch`: 38 by 22, the 18 px knob moving 16 px, .15 s.
pub fn switch(app: &App, ui: &egui::Ui, rect: Rect, on: bool, disabled: bool, id: Id) -> Out {
    let t = app.theme;
    let clicked = pressed(ui, rect, id, disabled);
    let whole = ui;
    let ui = &faded(ui, disabled);
    let k = ui.ctx().animate_bool_with_time(id.with("on"), on, 0.15);
    let off = if t.dark { Color32::from_white_alpha(0x40) } else { Color32::from_black_alpha(0x29) };
    draw::fill(ui, px(rect), 11.0, lerp(off, t.accent, k));
    let knob = px(Rect::from_min_size(rect.min + Vec2::new(2.0 + 16.0 * k, 2.0), Vec2::splat(18.0)));
    ui.painter().add(egui::epaint::Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(0x4d) }.as_shape(knob, 9));
    // The button fades as one layer: the knob hides its own shadow, so it is painted opaque in its faded colour.
    let knob_ink = if disabled { lerp(t.background, Color32::WHITE, 0.45) } else { Color32::WHITE };
    whole.painter().circle_filled(knob.center(), 9.0, knob_ink);
    if clicked { Out::Toggle(!on) } else { Out::None }
}

fn lerp(a: Color32, b: Color32, k: f32) -> Color32 {
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Color32::from_rgba_unmultiplied(m(ar, br), m(ag, bg), m(ab, bb), m(aa, ba))
}

/// `.ork-select`: the chosen option and the arrow; a press opens the list of options under it.
pub fn select(app: &mut App, ui: &egui::Ui, rect: Rect, value: &str, options: &[(String, String)], disabled: bool, id: Id) -> Out {
    let t = app.theme;
    let picked = options_list(app, ui, rect, value, options, disabled, id);
    let open = app.settings_ui.open == Some(id);
    let shown = dimmed(ui, if disabled { 0.7 } else { 1.0 });
    let ui = &shown;
    draw::rounded(ui, px(rect), 6.0, t.background, Stroke::new(1.0, if open { t.accent } else if rect.height() == 28.0 { t.border } else { FIELD_BORDER }));
    let text = options.iter().find(|(v, _)| v == value).map_or("", |(_, text)| text.as_str());
    // Measured on settings-general-system, -canvas and -agents-prompter: Chromium's menulist puts the option 4 px after
    // its padding, its baseline 1 px under a 16.25 line box centred in the select (on it in the 28 px select of a dialog), and its arrow, a 9 by 7 image on whole
    // pixels (left = round(right - 13.8), top = round(middle - 2.75)) holding a chevron of 1.7 px.
    let low = if rect.height() == 28.0 { 0.0 } else { 1.0 };
    // (The room `select_width` gives: its widest option shows whole, as a native select sizes itself.)
    draw::text(ui, rect.left() + 13.0, rect.center().y - 8.125 + low, 16.25, text, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, Some(rect.width() - 18.0 - ARROW));
    let at = Pos2::new((rect.right() - 13.8).round(), (rect.center().y - 2.75).round());
    ui.painter().add(egui::Shape::line(vec![at + Vec2::new(0.8, 0.9), at + Vec2::new(4.5, 5.0), at + Vec2::new(8.2, 0.9)], Stroke::new(1.7, t.fg)));
    picked
}

/// What a press on a select's `rect` opens: the list of its options under it. Answers the option picked.
pub fn options_list(app: &mut App, ui: &egui::Ui, rect: Rect, value: &str, options: &[(String, String)], disabled: bool, id: Id) -> Out {
    let t = app.theme;
    if pressed(ui, rect, id, disabled) {
        app.settings_ui.open = if app.settings_ui.open == Some(id) { None } else { Some(id) };
    }
    if app.settings_ui.open != Some(id) {
        return Out::None;
    }
    // The list of a native select: one 20 px line per option, the hovered one in the accent.
    let width = select_width(ui, options).max(rect.width());
    let list = Rect::from_min_size(rect.left_bottom() + Vec2::new(0.0, 2.0), Vec2::new(width, options.len() as f32 * 20.0 + 8.0));
    let mut picked = Out::None;
    egui::Area::new(id.with("list")).order(Order::Tooltip).fixed_pos(list.min).show(ui.ctx(), |ui| {
        draw::rounded(ui, list, 6.0, t.bg, Stroke::new(1.0, t.border_strong));
        for (i, (option, text)) in options.iter().enumerate() {
            let line = Rect::from_min_size(list.min + Vec2::new(4.0, 4.0 + i as f32 * 20.0), Vec2::new(width - 8.0, 20.0));
            let response = ui.interact(line, id.with(("option", i)), Sense::click());
            let ink = if response.hovered() {
                draw::fill(ui, line, 4.0, t.accent);
                Color32::WHITE
            } else {
                t.fg
            };
            let font = sans(13.0, if option == value { 600.0 } else { 400.0 });
            draw::text(ui, line.left() + 6.0, line.top() + 1.0, 18.0, text, font, ink, Align2::LEFT_TOP, None);
            if response.clicked() {
                picked = Out::Pick(option.clone());
            }
        }
    });
    let outside = ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|p| !list.contains(p) && !rect.contains(p)));
    if picked != Out::None || outside {
        app.settings_ui.open = None;
    }
    picked
}

/// `.ork-stepper`: − and + around the number; the number is dragged to the side for the same. A content-box div:
/// 24 tall inside its border, so 26; the 24x22 buttons stand 1 in from the border (measured: y +2).
pub fn stepper(app: &mut App, ui: &egui::Ui, rect: Rect, s: &Step, id: Id) -> Out {
    let t = app.theme;
    let (minus, plus) = if s.flat {
        // Measured on the original (45-terminal-appearance-original.png): − 11 in, + 11.7 from the right, the number in the
        // middle, 12 px mono, the glyphs muted.
        draw::fill(ui, px(rect), 6.0, t.bg);
        (Rect::from_center_size(Pos2::new(rect.left() + 11.0, rect.center().y), Vec2::splat(22.0)), Rect::from_center_size(Pos2::new(rect.right() - 11.7, rect.center().y), Vec2::splat(22.0)))
    } else {
        draw::rounded(ui, px(rect), 6.0, t.bg, Stroke::new(1.0, t.border_strong));
        (Rect::from_min_size(rect.min + Vec2::new(1.0, 2.0), Vec2::new(24.0, 22.0)), Rect::from_min_size(Pos2::new(rect.right() - 25.0, rect.top() + 2.0), Vec2::new(24.0, 22.0)))
    };
    let number = Rect::from_min_max(Pos2::new(minus.right(), minus.top()), Pos2::new(plus.left(), plus.bottom()));
    let mut out = Out::None;
    if pressed(ui, minus, id.with("-"), s.disabled || s.value <= s.min) {
        out = Out::Set((s.value - s.step).max(s.min));
    }
    if pressed(ui, plus, id.with("+"), s.disabled || s.value >= s.max) {
        out = Out::Set((s.value + s.step).min(s.max));
    }
    for (button, name, off) in [(minus, "minus", s.disabled || s.value <= s.min), (plus, "plus", s.disabled || s.value >= s.max)] {
        if s.flat {
            crate::settings::icon(app, &faded(ui, off), name, button.center() - Vec2::splat(5.5), 11.0, t.fg_muted);
            continue;
        }
        // The svg sits on the line of the button's text: 4.8 under its top (measured).
        crate::settings::icon(app, &faded(ui, off), name, Pos2::new(button.center().x - 5.5, button.top() + 4.8), 11.0, t.fg);
    }
    if s.disabled || s.value.fract() != 0.0 {
        draw::text(ui, number.center().x, number.center().y - 7.0, 14.0, &format!("{}{}", js_num(s.value), s.unit), mono(12.0), t.fg, Align2::CENTER_TOP, None);
    } else {
        // Own (owner request 2026-11-25, BUGS #270): dragged to the side, or clicked and typed.
        let whole = |v: f64| if v.is_finite() { v as i64 } else if v > 0.0 { i64::MAX } else { i64::MIN };
        let limits = Limits { step: s.step as i64, min: whole(s.min), max: whole(s.max) };
        let hint = crate::cards::tools::pick(app, "Arraste para os lados ou clique para digitar", "Drag sideways or click to type");
        if let Some(next) = crate::cards::number_drag::number_field(ui, number, id.with("drag"), s.value as i64, limits, s.unit, 12.0, t.fg, hint) {
            out = Out::Set(next as f64);
        }
    }
    out
}

/// `.ork-settings-button`: 23 tall, 11 px 600 text, a border.
pub fn button(app: &App, ui: &egui::Ui, rect: Rect, text: &str, disabled: bool, id: Id) -> bool {
    let t = app.theme;
    let clicked = pressed(ui, rect, id, disabled);
    let ui = &faded(ui, disabled);
    draw::rounded(ui, px(rect), 6.0, t.bg, Stroke::new(1.0, t.border_strong));
    // `.ork-danger` loses to the colour of `.ork-settings-button` (settings.css comes after shell.css; measured).
    let ink = t.fg;
    draw::text(ui, rect.center().x, rect.center().y - 8.125, 16.25, text, sans(11.0, 600.0), ink, Align2::CENTER_TOP, None);
    clicked
}

/// What an `.ork-icon-button` shows: an own icon of a size, or a character (↑ ↓ ✎) at 12 px.
pub enum Face<'a> {
    Icon(&'static str, f32),
    Char(&'a str),
    /// A glyph of the shared Lucide table (glyph.rs), `f32` px.
    Glyph(&'a str, f32),
}

/// `.ork-icon-button`: transparent, the hover paper and the text colour when enabled and hovered.
pub fn icon_button(app: &mut App, ui: &egui::Ui, rect: Rect, face: Face, disabled: bool, label: &str, id: Id) -> bool {
    let t = app.theme;
    let response = ui.interact(rect, id, if disabled { Sense::hover() } else { Sense::click() });
    let response = if label.is_empty() { response } else { response.on_hover_text(label) };
    let hover = !disabled && response.hovered();
    let ui = &faded(ui, disabled);
    if hover {
        draw::fill(ui, px(rect), 6.0, t.bg_hover);
    }
    let ink = if hover { t.fg } else { t.fg_muted };
    match face {
        Face::Icon(name, size) => crate::settings::icon(app, ui, name, rect.center() - Vec2::splat(size / 2.0), size, ink),
        Face::Char(c) => {
            draw::text(ui, rect.center().x, rect.center().y - 8.125, 16.25, c, sans(12.0, 400.0), ink, Align2::CENTER_TOP, None);
        }
        Face::Glyph(name, size) => app.glyphs.paint(ui, name, rect.center() - Vec2::splat(size / 2.0), size, 2.0, ink),
    }
    !disabled && response.clicked()
}

/// `.ork-checkbox`: 16 px, the accent and a white tick when checked.
pub fn checkbox(app: &App, ui: &egui::Ui, rect: Rect, on: bool, disabled: bool, id: Id) -> bool {
    let t = app.theme;
    let clicked = pressed(ui, rect, id, disabled);
    let ui = &faded(ui, disabled);
    let (fill, stroke) = if on { (t.accent, t.accent) } else { (t.bg, t.border_strong) };
    draw::rounded(ui, px(rect), 4.0, fill, Stroke::new(1.0, stroke));
    if on {
        draw::text(ui, rect.center().x, rect.top() + 1.0, 14.0, "✓", sans(11.0, 400.0), Color32::WHITE, Align2::CENTER_TOP, None);
    }
    clicked
}

/// `.ork-settings input[type=text]`: 26 tall, the field border, the accent while it has the keyboard. The text is
/// an egui field without frame laid over the box.
pub fn input(app: &App, ui: &mut egui::Ui, rect: Rect, text: &mut String, placeholder: &str, id: Id, limit: usize) -> egui::Response {
    let t = app.theme;
    let focused = ui.memory(|m| m.has_focus(id));
    draw::rounded(ui, px(rect), 6.0, t.background, Stroke::new(1.0, if focused { t.accent } else { FIELD_BORDER }));
    let inner = Rect::from_min_max(Pos2::new(rect.left() + 9.0, rect.top()), Pos2::new(rect.right() - 9.0, rect.bottom()));
    if text.is_empty() && !placeholder.is_empty() {
        // Chromium's placeholder colour (#757575 in both themes), its 16.25 line centred in the content box (measured).
        let ink = Color32::from_rgb(0x75, 0x75, 0x75);
        draw::text(ui, inner.left(), rect.center().y - 8.125, 16.25, placeholder, sans(13.0, 400.0), ink, Align2::LEFT_TOP, None);
    }
    let edit = egui::TextEdit::singleline(text).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(FontId::proportional(13.0))
        .text_color(t.fg).desired_width(inner.width()).char_limit(limit);
    ui.put(Rect::from_center_size(inner.center(), Vec2::new(inner.width(), 18.2)), edit)
}

/// `.ork-settings textarea`: 8 rows of 12 px mono at 1.4, at least 120 tall.
pub fn textarea(app: &App, ui: &mut egui::Ui, rect: Rect, text: &mut String, id: Id, limit: usize) -> egui::Response {
    let t = app.theme;
    let focused = ui.memory(|m| m.has_focus(id));
    draw::rounded(ui, px(rect), 6.0, t.background, Stroke::new(1.0, if focused { t.accent } else { FIELD_BORDER }));
    let inner = rect.shrink2(Vec2::new(9.0, 4.25));
    let edit = egui::TextEdit::multiline(text).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(FontId::monospace(12.0))
        .text_color(t.fg).desired_width(inner.width()).desired_rows(8).char_limit(limit);
    crate::dialog::text_area(ui, inner, id, edit)
}
pub const TEXTAREA_H: f32 = 8.0 * 16.8 + 6.5 + 2.0;

/// `<SubTabs>`: the second row of tabs, centred, 16 above the part. Answers the tab pressed.
pub fn subtabs(app: &App, ui: &egui::Ui, f: &mut Flow, tabs: &[(&'static str, &str)], selected: &str, base: &str) -> Option<&'static str> {
    let t = app.theme;
    let font = sans(13.0, 500.0);
    let widths: Vec<f32> = tabs.iter().map(|(_, text)| draw::width(ui, text, font) + 22.78125).collect();
    let total = widths.iter().sum::<f32>() + 1.59375 * (tabs.len() as f32 - 1.0) + 3.1875;
    let bar = Rect::from_min_size(Pos2::new(f.left + (f.width() - total) / 2.0, f.y), Vec2::new(total, 25.9375));
    draw::fill(ui, px(bar), 8.0, t.bg_elevated);
    let mut x = bar.left() + 1.59375;
    let mut picked = None;
    for ((id, text), w) in tabs.iter().zip(widths) {
        let rect = Rect::from_min_size(Pos2::new(x, bar.top() + 1.59375), Vec2::new(w, 22.75));
        if ui.interact(rect, Id::unique((base, *id)), Sense::click()).clicked() {
            picked = Some(*id);
        }
        let on = *id == selected;
        if on {
            draw::fill(ui, px(rect), 7.0, t.bg);
        }
        draw::text(ui, x + 11.390625, rect.top() + 3.25, 16.25, text, font, if on { t.fg } else { t.fg_muted }, Align2::LEFT_TOP, None);
        x += w + 1.59375;
    }
    f.y += 25.9375 + 16.0;
    picked
}

/// The height of an `.ork-settings-list li` whose text column is `text` tall and whose tallest control is `control`:
/// padding 4, border 1, at least 34. An empty line of the column (an empty span or small) is 0 tall.
pub fn li_height(text: f32, control: f32) -> f32 {
    // min-height 34 is the content box's (measured: 44 for a 33.6 column).
    text.max(control).max(34.0) + 10.0
}

/// `.ork-settings-list li`: a bordered line, at least 34 tall, padding 4 8.
pub fn list_item(app: &App, ui: &egui::Ui, rect: Rect) {
    draw::rounded(ui, px(rect), 8.0, Color32::TRANSPARENT, Stroke::new(1.0, app.theme.border));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_print_as_js() {
        assert_eq!(js_num(25.0), "25");
        assert_eq!(js_num(1.5), "1.5");
    }
}
