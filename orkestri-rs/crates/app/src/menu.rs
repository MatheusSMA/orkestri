// ui/src/shell/Menu.jsx and `.ork-menu` (ui/styles/shell.css): a context menu at a point of the window.
//
// Use: keep a `Menu` while it is open (`Menu::new(pointer)`), and every frame call `show` with its rows; it answers
// `Some(Outcome::Chosen(value))` when a row is chosen and `Some(Outcome::Closed)` when it closes (Escape, a press outside
// it); drop the `Menu` then. Rows are `Item::row(label, value)`, `Item::sub(label, rows)` (a submenu, opened by pointer or
// the right arrow key), `Item::not(label)` (drawn, cannot be chosen) and `Item::separator()`; `.icon(glyph)` draws a glyph
// before the label, `.disabled(bool)` and `.danger()` as on the page. It is drawn above everything else.
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Event, Id, Key, LayerId, Order, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder, Vec2};

pub struct Item<T> {
    pub label: String,
    pub icon: Option<&'static str>,
    pub value: Option<T>,
    pub items: Vec<Item<T>>,
    pub disabled: bool,
    pub unavailable: bool,
    pub danger: bool,
    pub separator: bool,
}

impl<T> Item<T> {
    fn new(label: impl Into<String>, value: Option<T>) -> Self {
        Item { label: label.into(), icon: None, value, items: vec![], disabled: false, unavailable: false, danger: false, separator: false }
    }
    pub fn row(label: impl Into<String>, value: T) -> Self {
        Self::new(label, Some(value))
    }
    pub fn sub(label: impl Into<String>, items: Vec<Item<T>>) -> Self {
        Item { items, ..Self::new(label, None) }
    }
    pub fn not(label: impl Into<String>) -> Self {
        Item { unavailable: true, ..Self::new(label, None) }
    }
    pub fn separator() -> Self {
        Item { separator: true, ..Self::new("", None) }
    }
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    fn off(&self) -> bool {
        self.disabled || self.unavailable
    }
}

pub enum Outcome<T> {
    Chosen(T),
    Closed,
}

pub struct Menu {
    pub at: Pos2,
    id: Id,
    /// The item of each level whose submenu is shown.
    open: Vec<usize>,
    /// The item that has the keyboard: (level, index).
    focus: Option<(usize, usize)>,
    hovered: Option<(usize, usize)>,
    pressed: Option<(usize, usize)>,
    /// Where each level was drawn last: presses there belong to the menu.
    rects: Vec<Rect>,
}

const ITEM: f32 = 26.0;
const RULE: f32 = 1.0 + 2.0 * 3.25;
const PAD: f32 = 3.25;
const FONT: draw::Font = sans(11.375, 400.0);

fn level<'a, T>(items: &'a [Item<T>], open: &[usize], depth: usize) -> &'a [Item<T>] {
    open[..depth].iter().fold(items, |list, &i| &list[i].items)
}

fn first_enabled<T>(items: &[Item<T>]) -> Option<usize> {
    items.iter().position(|item| !item.separator && !item.off())
}

impl Menu {
    pub fn new(at: Pos2) -> Self {
        Menu { at, id: Id::NULL.with(("ork-menu", at.x.to_bits(), at.y.to_bits())), open: vec![], focus: None, hovered: None, pressed: None, rects: vec![] }
    }

    /// Whether `p` is on the menu (any of its levels) as last drawn.
    pub fn contains(&self, p: Pos2) -> bool {
        self.rects.iter().any(|r| r.contains(p))
    }

    /// The submenu of `level`'s item `index` is shown (or none). A new one takes the keyboard on its first row.
    fn show_sub<T>(&mut self, items: &[Item<T>], depth: usize, index: Option<usize>) {
        let before = self.open.get(depth).copied();
        self.open.truncate(depth);
        if let Some(i) = index {
            self.open.push(i);
        }
        if before == index {
            return;
        }
        match index {
            Some(i) => self.focus = first_enabled(&level(items, &self.open, depth)[i].items).map(|f| (depth + 1, f)),
            None if self.focus.is_some_and(|(l, _)| l > depth) => self.focus = None,
            None => {}
        }
    }

    /// Where each level stands: the top menu at the pointer, kept inside the window; a submenu beside its row.
    fn layout<T>(&self, ui: &egui::Ui, items: &[Item<T>]) -> Vec<Rect> {
        let window = ui.ctx().content_rect();
        let (wide, high) = (window.right() - 4.0, window.bottom() - 4.0);
        let mut boxes: Vec<Rect> = vec![];
        for depth in 0..=self.open.len() {
            let list = level(items, &self.open, depth);
            let width = list.iter().filter(|i| !i.separator).map(|i| {
                let label = draw::width(ui, &i.label, FONT);
                6.5 * 2.0 + label + if i.icon.is_some() { 13.0 + 6.5 } else { 0.0 } + if i.items.is_empty() { 0.0 } else { 6.5 + 13.0 }
            }).fold(0.0, f32::max);
            let size = Vec2::new((width + 2.0 * PAD + 2.0).max(130.0), list.iter().map(|i| if i.separator { RULE } else { ITEM }).sum::<f32>() + 2.0 * PAD + 2.0);
            let rect = if depth == 0 {
                let (x, y) = (self.at.x, self.at.y);
                let first = Rect::from_min_size(Pos2::new(x + 2.0, y), size);
                if first.right() <= wide && first.bottom() <= high {
                    first
                } else {
                    // As measured on the original: too wide for the right it opens to the LEFT of the pointer; too high, it slides up.
                    let left = if first.right() > wide { x - size.x } else { x + 2.0 };
                    Rect::from_min_size(Pos2::new(left.max(4.0), y.min(high - size.y).max(4.0)), size)
                }
            } else {
                let parent = boxes[depth - 1];
                let above = level(items, &self.open, depth - 1)[..self.open[depth - 1]].iter().map(|i| if i.separator { RULE } else { ITEM }).sum::<f32>();
                // `offsetTop` of the row (from inside the border; an integer) less 4, from inside the menu's border.
                let mut top = parent.top() + 1.0 + (PAD + above).round() - 4.0;
                let mut left = parent.right() - 1.0;
                if left + size.x > wide {
                    left = parent.left() + 1.0 - size.x;
                }
                if top + size.y > high {
                    top -= top + size.y - high;
                }
                Rect::from_min_size(Pos2::new(left, top), size)
            };
            boxes.push(rect);
        }
        boxes
    }

    pub fn show<T: Clone>(&mut self, app: &mut App, ui: &mut egui::Ui, items: &[Item<T>]) -> Option<Outcome<T>> {
        let t = app.theme;
        let window = ui.ctx().content_rect();
        // The input of the frame that opened the menu (the press and release that asked for it) is not the menu's.
        let fresh = self.rects.is_empty();
        if fresh {
            self.focus = first_enabled(items).map(|i| (0, i));
        }
        self.rects = self.layout(ui, items);

        let layer = LayerId::new(Order::Foreground, self.id);
        let fg = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(window));
        let pointer = ui.ctx().pointer_latest_pos();
        let row_at = |p: Pos2, boxes: &[Rect], open: &[usize]| -> Option<(usize, usize)> {
            (0..boxes.len()).rev().find(|&d| boxes[d].contains(p)).and_then(|d| {
                let mut y = boxes[d].top() + 1.0 + PAD;
                level(items, open, d).iter().enumerate().find_map(|(i, item)| {
                    let h = if item.separator { RULE } else { ITEM };
                    y += h;
                    (!item.separator && p.y < y && p.y >= y - h).then_some((d, i))
                })
            })
        };

        // Input, in the order it came.
        let events = if fresh { vec![] } else { ui.ctx().input(|i| i.events.clone()) };
        let mut outcome = None;
        let choose = |menu: &mut Menu, (d, i): (usize, usize)| -> Option<Outcome<T>> {
            let item = &level(items, &menu.open, d)[i];
            if item.off() {
                return None;
            }
            if !item.items.is_empty() {
                menu.show_sub(items, d, Some(i));
                return None;
            }
            Some(item.value.clone().map_or(Outcome::Closed, Outcome::Chosen))
        };
        for event in &events {
            match event {
                Event::PointerMoved(p) => {
                    let row = row_at(*p, &self.rects, &self.open);
                    if row != self.hovered {
                        self.hovered = row;
                        if let Some((d, i)) = row {
                            let has = !level(items, &self.open, d)[i].items.is_empty();
                            self.show_sub(items, d, has.then_some(i));
                        }
                    }
                }
                Event::PointerButton { pos, button, pressed: true, .. } => {
                    if !self.contains(*pos) {
                        outcome = Some(Outcome::Closed);
                    } else if *button == PointerButton::Primary {
                        self.pressed = row_at(*pos, &self.rects, &self.open);
                    }
                }
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, .. } => {
                    if let Some(row) = self.pressed.take().filter(|r| row_at(*pos, &self.rects, &self.open) == Some(*r)) {
                        outcome = outcome.or(choose(self, row));
                    }
                }
                Event::Key { key, pressed: true, .. } => match (key, self.focus) {
                    (Key::Escape, Some(_)) => outcome = Some(Outcome::Closed),
                    (Key::ArrowDown | Key::ArrowUp, Some((d, at))) => {
                        let list = level(items, &self.open, d);
                        let all: Vec<usize> = (0..list.len()).filter(|&i| !list[i].separator && !list[i].off()).collect();
                        let step = if *key == Key::ArrowDown { 1 } else { all.len() - 1 };
                        let here = all.iter().position(|&i| i == at).unwrap_or(all.len() - 1);
                        self.focus = all.get((here + step) % all.len()).map(|&i| (d, i));
                        // The submenus under the level that has the keyboard stay as they are.
                    }
                    (Key::ArrowRight, Some((d, at))) if !level(items, &self.open, d)[at].items.is_empty() => self.show_sub(items, d, Some(at)),
                    (Key::Enter | Key::Space, Some(row)) => outcome = outcome.or(choose(self, row)),
                    _ => {}
                },
                _ => {}
            }
        }
        self.rects = self.layout(ui, items);
        let hover = pointer.and_then(|p| row_at(p, &self.rects, &self.open));
        for (d, rect) in self.rects.iter().enumerate() {
            fg.interact(*rect, self.id.with(("level", d)), Sense::click_and_drag());
            // 0 4px 6px -1px, 0 2px 4px -2px #0000001a, outside the box: a negative spread is the box made smaller.
            draw::outer_shadow(&fg, rect.shrink(1.0), 6.125 - 1.0, 4.0, 6.0, 0x1a);
            draw::outer_shadow(&fg, rect.shrink(2.0), 6.125 - 2.0, 2.0, 4.0, 0x1a);
            let painter = fg.painter();
            // The box is painted on the pixel grid, as Chromium snaps it; its rows keep the exact layout.
            let snapped = Rect::from_min_max(draw::snap(&fg, rect.min), draw::snap(&fg, rect.max));
            painter.rect(snapped, draw::radius_of(6.125), t.bg, Stroke::new(1.0, t.border), StrokeKind::Inside);
            let mut y = rect.top() + 1.0 + PAD;
            for (i, item) in level(items, &self.open, d).iter().enumerate() {
                if item.separator {
                    painter.rect_filled(Rect::from_min_size(Pos2::new(rect.left() + 1.0, y + 3.25), Vec2::new(rect.width() - 2.0, 1.0)), 0.0, t.border);
                    y += RULE;
                    continue;
                }
                let row = Rect::from_min_size(Pos2::new(rect.left() + 1.0 + PAD, y), Vec2::new(rect.width() - 2.0 - 2.0 * PAD, ITEM));
                y += ITEM;
                let lit = !item.off() && (hover == Some((d, i)) || self.focus == Some((d, i)));
                if lit {
                    painter.rect_filled(row, draw::radius_of(4.125), t.accent);
                }
                let mut ink = if lit { Color32::WHITE } else if item.danger { t.destructive } else { t.fg };
                if item.off() {
                    ink = ink.gamma_multiply(0.5);
                }
                let mut x = row.left() + 6.5;
                if let Some(icon) = item.icon {
                    app.glyphs.paint(&fg, icon, Pos2::new(x, row.top() + 6.5), 13.0, 2.0, ink);
                    x += 13.0 + 6.5;
                }
                draw::text(&fg, x, row.top() + 4.875, 16.25, &item.label, FONT, ink, Align2::LEFT_TOP, None);
                if !item.items.is_empty() {
                    app.glyphs.paint(&fg, "chevron-right", Pos2::new(row.right() - 6.5 - 13.0, row.top() + 6.5), 13.0, 2.0, ink);
                }
            }
        }
        outcome
    }
}
