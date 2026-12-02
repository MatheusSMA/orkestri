// ui/src/cards/tools.jsx: what the tool bars of the cards share (a round tool, a separator, the two link tools, a box
// that opens beside the control that opened it, useMenu).
// Entry points used by the card modules: `pill` (the contextual bar in the canvas's slot), `Bar` (lays a row of tools
// out from a left edge, and only measures it when `paint` is false), `floating` (a box on the page, closed by a press
// elsewhere), `open_menu` / `menu` (crate::menu kept open across frames in `App::editors`).
use super::{Ask, Link};
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Id, LayerId, Order, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

/// A card's px through the camera: `o` is the card's top left on screen, `z` its zoom.
#[derive(Clone, Copy)]
pub struct At {
    pub o: Pos2,
    pub z: f32,
}

impl At {
    pub fn of(rect: Rect, z: f32) -> Self {
        At { o: rect.min, z }
    }
    pub fn p(self, x: f32, y: f32) -> Pos2 {
        self.o + Vec2::new(x, y) * self.z
    }
    pub fn r(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.p(x, y), Vec2::new(w, h) * self.z)
    }
}

/// `draw::text`, which now places the baseline by Chromium's rounding itself.
#[allow(clippy::too_many_arguments)]
pub fn text(ui: &Ui, x: f32, top: f32, line: f32, text: &str, font: draw::Font, color: Color32, anchor: Align2, max_width: Option<f32>) -> f32 {
    draw::text(ui, x, top, line, text, font, color, anchor, max_width)
}

/// tools.jsx `pick`: the label of the language in use.
pub fn pick<'a>(app: &App, pt: &'a str, en: &'a str) -> &'a str {
    if app.texts.english { en } else { pt }
}


/// The colour `color-mix(in srgb, c p%, transparent)`.
pub fn mix(c: Color32, p: f32) -> Color32 {
    c.gamma_multiply(p)
}

/// A row of tools: each item at `x`, `gap` after it (4.875 between the items of a bar, 1.625 inside a group).
pub struct Bar {
    pub x: f32,
    pub y: f32,
    pub paint: bool,
    pub start: f32,
    gap: f32,
    /// The top-left of the box the bar sits in, as drawn: its glyphs snap to that box's grid (`Glyphs::paint_on`).
    origin: Pos2,
}

pub const TOOL: f32 = 26.0;

impl Bar {
    /// A bar from `at` (the left of its first tool, its vertical middle).
    pub fn new(at: Pos2, paint: bool) -> Self {
        Bar { x: at.x, y: at.y, paint, start: at.x, gap: 4.875, origin: Pos2::ZERO }
    }

    /// The width laid out so far.
    pub fn width(&self) -> f32 {
        self.x - self.gap - self.start
    }

    fn next(&mut self, w: f32) -> Rect {
        let rect = Rect::from_min_size(Pos2::new(self.x, self.y - TOOL / 2.0), Vec2::new(w, TOOL));
        self.x += w + self.gap;
        rect
    }

    /// `Tool`: a round 26 px tool with its 16.25 glyph. A tool that is not available says so and cannot be pressed.
    pub fn tool(&mut self, app: &mut App, ui: &mut Ui, glyph: &str, label: &str, pressed: bool, unavailable: bool) -> Option<egui::Response> {
        let rect = self.next(TOOL);
        if !self.paint {
            return None;
        }
        Some(tool_on(app, ui, rect, self.origin, Some(glyph), label, pressed, unavailable))
    }

    /// Own (owner request 2026-11-24, BUGS #214): a card's delete tool, the trash, unless only the X is kept.
    pub fn trash(&mut self, app: &mut App, ui: &mut Ui, label: &str) -> Option<egui::Response> {
        if !super::shows_trash(app) {
            return None;
        }
        self.tool(app, ui, "trash-2", label, false, false)
    }

    /// Own (owner request 2026-12-02, BUGS #492, #494): the dynamic / fixed mode of a card (`super::grows`), pressed
    /// while dynamic. Answers whether it was clicked.
    pub fn grow(&mut self, app: &mut App, ui: &mut Ui, on: bool) -> bool {
        let label = if on { pick(app, "Dinâmico: cresce com o conteúdo (clique para fixar o tamanho e rolar)", "Dynamic: grows with its content (click to fix the size and scroll)") }
            else { pick(app, "Fixo: o conteúdo rola (clique para crescer com ele)", "Fixed: the content scrolls (click to grow with it)") };
        self.tool(app, ui, "chevrons-up-down", label, on, false).is_some_and(|r| r.clicked())
    }

    /// A tool that shows a text instead of a glyph ("Aa" of the note font tool: 13 px, line 1).
    pub fn text_tool(&mut self, app: &mut App, ui: &mut Ui, text: &str, label: &str) -> Option<egui::Response> {
        let rect = self.next(TOOL);
        if !self.paint {
            return None;
        }
        let response = tool(app, ui, rect, None, label, false, false);
        self::text(ui, rect.center().x, rect.center().y - 6.5, 13.0, text, sans(13.0, 400.0), app.theme.icon, Align2::CENTER_TOP, None);
        Some(response)
    }

    /// Own (owner request 2026-11-25, BUGS #270): a size always shown, "− 14px +": the buttons step it, the number is
    /// dragged to the side or clicked and typed. Answers the new size.
    pub fn size(&mut self, app: &mut App, ui: &mut Ui, id: Id, value: i64, limits: super::number_drag::Limits) -> Option<i64> {
        let mut next = None;
        if self.tool(app, ui, "minus", pick(app, "Diminuir o texto", "Smaller text"), false, value <= limits.min).is_some_and(|r| r.clicked()) {
            next = Some((value - limits.step).max(limits.min));
        }
        let rect = self.next(draw::width(ui, "000px", draw::mono(11.0)) + 6.0);
        if self.paint {
            draw::rounded(ui, rect.shrink2(Vec2::new(0.0, 3.0)), 6.0, mix(app.theme.fg, 0.06), Stroke::NONE);
            let hint = pick(app, "Arraste para os lados ou clique para digitar", "Drag sideways or click to type");
            if let Some(v) = super::number_drag::number_field(ui, rect, id, value, limits, "px", 11.0, app.theme.fg, hint) {
                next = Some(v);
            }
        }
        if self.tool(app, ui, "plus", pick(app, "Aumentar o texto", "Larger text"), false, value >= limits.max).is_some_and(|r| r.clicked()) {
            next = Some((value + limits.step).min(limits.max));
        }
        next
    }

    /// Own (BUGS #270): a colour to pick in the bar, a dot (ringed when it is the one in use).
    pub fn swatch(&mut self, app: &App, ui: &mut Ui, color: Color32, on: bool, label: &str) -> bool {
        let rect = self.next(18.0);
        if !self.paint {
            return false;
        }
        let r = ui.interact(rect, Id::NULL.with(("ork-swatch", label, rect.min.x as i32)), Sense::click()).on_hover_text(label);
        let c = rect.center();
        if on || r.hovered() {
            ui.painter().circle_stroke(c, 8.0, Stroke::new(1.5, if on { app.theme.fg } else { mix(app.theme.fg, 0.4) }));
        }
        ui.painter().circle_filled(c, 5.5, color);
        r.clicked()
    }

    /// Own (owner request 2026-11-19, BUGS #93): a short text in the bar (an app card's folder), muted, the whole of
    /// `hover` as its tooltip.
    pub fn label(&mut self, app: &App, ui: &Ui, text: &str, hover: &str) {
        let font = sans(11.0, 400.0);
        let rect = self.next(draw::width(ui, text, font) + 8.0);
        if self.paint {
            self::text(ui, rect.left() + 4.0, rect.center().y - 7.7, 15.4, text, font, app.theme.fg_muted, Align2::LEFT_TOP, None);
            let _ = ui.interact(rect, Id::NULL.with(("ork-bar-label", hover)), Sense::hover()).on_hover_text(hover);
        }
    }

    /// `Separator`: .5 px of the ink at a fifth, 16.25 high, 4.875 each side.
    pub fn separator(&mut self, app: &App, ui: &Ui) {
        let rect = self.next(0.5 + 2.0 * 4.875);
        if self.paint {
            let line = Rect::from_center_size(rect.center(), Vec2::new(0.5, 16.25));
            ui.painter().rect_filled(line, 0.0, mix(app.theme.fg, 0.2));
        }
    }

    /// `.ork-tool-group`: its tools stand 1.625 apart.
    pub fn group(&mut self, inside: bool) {
        if inside {
            self.gap = 1.625;
        } else {
            self.x += 4.875 - 1.625;
            self.gap = 4.875;
        }
    }

    /// `LinkTools`: Conectar, and the number of links with "Gerenciar Conexões" under it.
    pub fn link_tools(&mut self, app: &mut App, ui: &mut Ui, card_id: &str, links: &[Link], connecting: bool) -> Option<Ask> {
        let connect = pick(app, "Conectar", "Connect");
        let mut ask = None;
        let connect_rect = Rect::from_min_size(Pos2::new(self.x, self.y - TOOL / 2.0), Vec2::splat(TOOL));
        if self.paint && connecting {
            // While armed: a round of a tenth of the ink behind the glyph, the glyph as it was.
            draw::fill(ui, connect_rect, 13.0, mix(app.theme.fg, 0.1));
        }
        if self.tool(app, ui, "git-branch", connect, false, false).is_some_and(|r| r.clicked()) {
            ask = Some(Ask::Connect);
        }
        if links.is_empty() {
            return ask;
        }
        let count = links.len().to_string();
        let w = (draw::width(ui, &count, sans(10.0, 700.0)) + 6.5).max(16.25);
        let rect = self.next(w);
        if !self.paint {
            return ask;
        }
        let pill = Rect::from_center_size(rect.center(), Vec2::new(w, 16.25));
        draw::fill(ui, pill, 8.125, app.theme.accent);
        draw::text(ui, pill.center().x, pill.top() + 0.625, 15.0, &count, sans(10.0, 700.0), Color32::WHITE, Align2::CENTER_TOP, None);
        let label = pick(app, "Gerenciar Conexões", "Manage Connections");
        let id = Id::NULL.with(("link-popover", card_id));
        let response = ui.interact(pill, id.with("opener"), Sense::click()).on_hover_text(label);
        if response.clicked() {
            toggle(ui, id, pill);
        }
        if let Some(anchor) = opened(ui, id) {
            // Floating place="below-centre": 8 under the control, the middles aligned, 208 wide.
            let at = Pos2::new((anchor.center().x - 104.0).round(), (anchor.bottom() + 8.0).round());
            let rows = links.len() as f32;
            let size = Vec2::new(208.0, 2.0 + 13.0 + 18.2 + 4.875 + rows * (3.25 * 2.0 + 19.6) + (rows - 1.0) * 1.625);
            ask = floating(app, ui, id, Rect::from_min_size(at, size), pill, |app, ui, r| link_rows(app, ui, r, links)).flatten().or(ask);
        }
        ask
    }
}

/// The 26 px tool itself (shell.css `.ork-tool`): hover paper, the accent when pressed, .35 when unavailable.
pub fn tool(app: &mut App, ui: &mut Ui, rect: Rect, glyph: Option<&str>, label: &str, pressed: bool, unavailable: bool) -> egui::Response {
    tool_on(app, ui, rect, Pos2::ZERO, glyph, label, pressed, unavailable)
}

/// `tool` in a box moved by translateX(-50%) (the tool bars), whose top-left is drawn at `origin`.
pub fn tool_on(app: &mut App, ui: &mut Ui, rect: Rect, origin: Pos2, glyph: Option<&str>, label: &str, pressed: bool, unavailable: bool) -> egui::Response {
    let t = app.theme;
    let name = if unavailable { format!("{label} ({})", app.texts.get("unavailable")) } else { label.to_owned() };
    let sense = if unavailable { Sense::hover() } else { Sense::click() };
    let response = ui.interact(rect, ui.scope_id().with(("card-tool", label, rect.min.x as i32, rect.min.y as i32)), sense).on_hover_text(name);
    let hover = ui.ctx().animate_bool_with_time_and_easing(response.id, response.hovered() && !unavailable, 0.15, crate::shell::ease);
    if hover > 0.0 {
        draw::fill(ui, rect, 13.0, t.bg_hover.gamma_multiply(hover));
    }
    let ink = if pressed { t.accent } else if unavailable { t.icon.gamma_multiply(0.35) } else { t.icon };
    if let Some(glyph) = glyph {
        app.glyphs.paint_on(ui, glyph, rect.center() - Vec2::splat(16.25 / 2.0), origin, 16.25, 2.0, ink);
    }
    response
}

fn link_rows(app: &mut App, ui: &mut Ui, r: Rect, links: &[Link]) -> Option<Ask> {
    let t = app.theme;
    // .ork-floating[data-link-popover]: padding 6.5; a head of "Conexões" and "Remover Tudo", 4.875 over the rows.
    let left = r.left() + 1.0 + 6.5;
    let right = r.right() - 1.0 - 6.5;
    let top = r.top() + 1.0 + 6.5;
    draw::text(ui, left + 3.25, top, 18.2, pick(app, "Conexões", "Connections"), sans(13.0, 600.0), t.fg, Align2::LEFT_TOP, None);
    let all = pick(app, "Remover Tudo", "Remove All");
    let w = draw::width(ui, all, sans(11.0, 500.0)) + 13.0;
    let button = Rect::from_min_size(Pos2::new(right - 3.25 - w, top + (18.2 - 21.4) / 2.0), Vec2::new(w, 21.4));
    draw::fill(ui, button, 10.7, mix(t.fg_muted, 0.12));
    draw::text(ui, button.center().x, button.top() + 3.0, 15.4, all, sans(11.0, 500.0), t.fg_muted, Align2::CENTER_TOP, None);
    let mut ask = None;
    if ui.interact(button, ui.scope_id().with("remove-all"), Sense::click()).on_hover_text(pick(app, "Remover Todas as Conexões", "Remove All Connections")).clicked() {
        // One after the other, each a change of the workspace as the one before left it: the canvas takes the first.
        ask = links.first().map(|l| Ask::Unlink(l.id.clone()));
    }
    let mut y = top + 18.2 + 4.875;
    for link in links {
        let row = Rect::from_min_size(Pos2::new(left, y), Vec2::new(right - left, 19.6 + 6.5));
        let mid = row.center().y;
        let mut x = row.left() + 3.25 + 3.25;
        let name = if link.title.is_empty() { pick(app, "Sem título", "Untitled") } else { &link.title };
        if !link.glyph.is_empty() {
            let glyph = &link.glyph;
            let size = if glyph == "terminal-window" { 13.0 } else { 11.375 };
            app.glyphs.paint(ui, glyph, Pos2::new(x, mid - size / 2.0), size, 2.0, t.fg_muted);
            x += size + 4.875;
        }
        let x_button = Rect::from_min_size(Pos2::new(row.right() - 3.25 - 14.625, mid - 7.3), Vec2::splat(14.625));
        draw::text(ui, x, mid - 8.4, 16.8, name, sans(12.0, 500.0), t.fg, Align2::LEFT_TOP, Some(x_button.left() - 3.25 - x));
        let label = if app.texts.english { format!("Remove connection with {name}") } else { format!("Remover conexão com {name}") };
        let response = ui.interact(x_button, ui.scope_id().with(("unlink", &link.id)), Sense::click()).on_hover_text(label);
        if response.hovered() {
            draw::fill(ui, x_button, 3.25, t.bg_hover);
        }
        app.glyphs.paint(ui, "x", x_button.center() - Vec2::splat(11.375 / 2.0), 11.375, 2.0, t.fg_muted);
        if response.clicked() {
            ask = Some(Ask::Unlink(link.id.clone()));
        }
        y += row.height() + 1.625;
    }
    ask
}

// ---- floating boxes ------------------------------------------------------------------------------------------------

/// Opens the box `id` under `anchor`, or closes it when it is open.
pub fn toggle(ui: &Ui, id: Id, anchor: Rect) {
    ui.data_mut(|d| {
        let open = d.get_temp::<Option<Rect>>(id).flatten();
        d.insert_temp(id, if open.is_some() { None } else { Some(anchor) });
    });
}

/// Where the control that opened box `id` was, while it is open.
pub fn opened(ui: &Ui, id: Id) -> Option<Rect> {
    ui.data(|d| d.get_temp::<Option<Rect>>(id).flatten())
}

pub fn close(ui: &Ui, id: Id) {
    ui.data_mut(|d| d.insert_temp::<Option<Rect>>(id, None));
}

/// `.ork-floating`: a box drawn on the page at `rect` (1 px of the border, corners of 6.125, the paper, a small shadow),
/// over everything. A press outside it and outside `opener` closes it. `body` paints inside and answers what it asks.
pub fn floating<R>(app: &mut App, ui: &mut Ui, id: Id, rect: Rect, opener: Rect, body: impl FnOnce(&mut App, &mut Ui, Rect) -> R) -> Option<R> {
    let t = app.theme;
    let (pressed, at) = ui.input(|i| (i.pointer.any_pressed(), i.pointer.interact_pos()));
    if pressed && at.is_some_and(|p| !rect.contains(p) && !opener.contains(p)) {
        close(ui, id);
        return None;
    }
    let area = egui::Area::new(id.with("area")).order(Order::Foreground).fixed_pos(rect.min).constrain(false);
    let out = area.show(ui.ctx(), |ui| {
        ui.set_min_size(rect.size());
        ui.set_max_size(rect.size());
        let painter = ui.painter();
        // box-shadow: 0 4px 6px -1px #0000001a, 0 2px 4px -2px #0000001a.
        shadow(painter, rect, 6.125, 4.0, 6.0, -1.0, Color32::from_black_alpha(0x1a));
        shadow(painter, rect, 6.125, 2.0, 4.0, -2.0, Color32::from_black_alpha(0x1a));
        painter.add(Shape::Rect(egui::epaint::RectShape::new(rect, draw::radius_of(6.125), t.bg, Stroke::new(1.0, t.border), StrokeKind::Inside)));
        // The box takes the presses on it: nothing under it hears them.
        let _ = ui.interact(rect, id.with("paper"), Sense::click_and_drag());
        body(app, ui, rect)
    });
    Some(out.inner)
}

/// A CSS `box-shadow: 0 y blur spread color` under a rounded `rect` (egui's shadow takes no negative spread: the rect
/// is shrunk instead).
pub fn shadow(painter: &egui::Painter, rect: Rect, radius: f32, y: f32, blur: f32, spread: f32, color: Color32) {
    let base = rect.expand(spread.min(0.0));
    let shape = egui::epaint::Shadow { offset: [0, y.round() as i8], blur: blur.round() as u8, spread: spread.max(0.0).round() as u8, color };
    painter.add(shape.as_shape(base, draw::radius_of((radius + spread.min(0.0)).max(0.0))));
}

// ---- menu ----------------------------------------------------------------------------------------------------------

/// Opens the menu `key` (crate::menu) with its top left at `at`.
pub fn open_menu(app: &mut App, key: &str, at: Pos2) {
    app.editors.menus.insert(key.to_owned(), crate::menu::Menu::new(at));
}

/// The menu `key` while it is open: the value of the row chosen, once.
pub fn menu<T: Clone>(app: &mut App, ui: &mut Ui, key: &str, items: &[crate::menu::Item<T>]) -> Option<T> {
    let mut menu = app.editors.menus.remove(key)?;
    match menu.show(app, ui, items) {
        Some(crate::menu::Outcome::Chosen(value)) => Some(value),
        Some(crate::menu::Outcome::Closed) => None,
        None => {
            app.editors.menus.insert(key.to_owned(), menu);
            None
        }
    }
}

/// The contextual tool bar of the canvas (`super::Toolbar`): `.ork-glass` 6.5 around the tools and 4.875 over and under
/// them, its top edge centred on the slot. `tools` lays the row out into a `Bar` (it is called twice: to measure, then to paint).
pub fn pill(app: &mut App, ui: &mut Ui, slot: &mut super::Toolbar, mut tools: impl FnMut(&mut App, &mut Ui, &mut Bar) -> Option<Ask>) {
    let mut measure = Bar::new(Pos2::ZERO, false);
    tools(app, ui, &mut measure);
    let size = Vec2::new(measure.width() + 13.0, TOOL + 2.0 * 4.875);
    let rect = Rect::from_min_size(Pos2::new(slot.top_centre.x - size.x / 2.0, slot.top_centre.y), size);
    draw::glass(ui, rect, &app.theme);
    let _ = ui.interact(rect, ui.scope_id().with("card-toolbar"), Sense::click_and_drag());
    let mut bar = Bar::new(Pos2::new(rect.left() + 6.5, rect.center().y), true);
    bar.origin = rect.min;
    slot.asked = tools(app, ui, &mut bar).or(slot.asked.take());
    slot.rect = Some(rect);
}

/// The painter of the page over every card (for what a card draws outside itself while it is dragged).
pub fn page_painter(ui: &Ui, id: Id) -> egui::Painter {
    ui.ctx().layer_painter(LayerId::new(Order::Tooltip, id))
}
