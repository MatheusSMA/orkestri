// ui/src/canvas/LinkPill.jsx and `.ork-link-pill` (canvas.css): the pill of a clicked link. Its two cards (a click on
// one brings that card to the middle of the view), a line between two dots, and the scissors that remove the link. It
// closes on a press elsewhere and on Escape; the arrow keys move between its three items.
use super::{Canvas, Scene, kind_of, links_of};
use crate::App;
use crate::cards;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Event, Id, Key, LayerId, Order, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder, Vec2};
use serde_json::json;

pub fn show(c: &mut Canvas, app: &mut App, ui: &mut egui::Ui, scene: &Scene, link: &str, at: Pos2, now: f64) {
    let t = app.theme;
    let x = app.texts;
    let Some((_, a, b)) = links_of(&scene.ws).into_iter().find(|(id, _, _)| id == link) else { return };
    let preferences = app.store.state.preferences.clone();
    // Own (owner report 52): an end that is no card (a group, a drawing, a region) shows its name and glyph.
    let frame_of = |n: &serde_json::Value| c.frame_of(scene.nodes(), &scene.members, n);
    let far = super::ends::ends(&scene.ws, &frame_of);
    let end = |id: &str| {
        if let Some(n) = scene.node(id) {
            let title = cards::title_of(n);
            let title = if title.is_empty() { x.get("untitled").to_owned() } else { title };
            let tint = (kind_of(n) == "terminal").then(|| n["content"]["terminal"]["color"].as_str().filter(|c| c.len() == 7).and_then(draw::css_color)).flatten();
            return Some((id.to_owned(), title, super::paint::glyph_of(n, &preferences).to_owned(), tint));
        }
        far.iter().find(|e| e.id == id).map(|e| (id.to_owned(), e.name.clone(), e.glyph.to_owned(), None))
    };
    let (Some(ea), Some(eb)) = (end(&a), end(&b)) else { return };
    let ends = [ea, eb];
    let font = sans(12.0, 500.0);
    let chips = [0, 1].map(|i| 8.125 * 2.0 + 11.0 + 4.875 + draw::width(ui, &ends[i].1, font).min(160.0));
    // Own (owner request 2026-12-01, BUGS #462): a row of colours under them, for this link alone (its first, the rope's own).
    let swatches: Vec<Option<&str>> = std::iter::once(None).chain(cards::terminal::dialog::COLORS.iter().map(|c| Some(*c))).collect();
    let row_w = swatches.len() as f32 * 24.0 - 8.0;
    let inner = (chips[0] + 4.875 + 28.0 + 4.875 + chips[1] + 4.875 + (8.125 + 1.0 + 3.25) + 4.875 + 26.0).max(row_w);
    // ponytail: 8 px under the click; the reference opens it under the click too, that distance was not measured.
    // Own (BUGS #408): with the token meter on, what the calls through it spent, on a second line.
    let spent = crate::meter::on().then(|| crate::meter::spent(link)).flatten();
    // Own (BUGS #462): kept inside the window (the row of colours made it wide enough to leave it by the side).
    let window = ui.ctx().content_rect();
    let pill = Rect::from_min_size(Pos2::new((at.x - (inner + 18.0) / 2.0).min(window.right() - inner - 26.0).max(window.left() + 8.0), at.y + 8.0), Vec2::new(inner + 18.0, if spent.is_some() { 94.0 } else { 74.0 }));

    let id = Id::NULL.with(("ork-link-pill", link));
    let layer = LayerId::new(Order::Foreground, id);
    let fg = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(ui.ctx().content_rect()));
    // The input of the frame that opened the pill (the click on the link) is not the pill's.
    let stored: Option<Option<usize>> = fg.data(|d| d.get_temp(id));
    let mut focus = stored.flatten();
    let mut close = false;
    let events = if stored.is_some() { ui.ctx().input(|i| i.events.clone()) } else { vec![] };
    for event in events {
        match event {
            Event::PointerButton { pos, pressed: true, .. } if !pill.contains(pos) => close = true,
            Event::Key { key: Key::Escape, pressed: true, .. } => close = true,
            Event::Key { key: Key::ArrowRight | Key::ArrowDown, pressed: true, .. } => focus = Some(focus.map_or(0, |f| (f + 1) % 3)),
            Event::Key { key: Key::ArrowLeft | Key::ArrowUp, pressed: true, .. } => focus = Some(focus.map_or(1, |f| (f + 2) % 3)),
            _ => {}
        }
    }
    draw::outer_shadow(&fg, pill.shrink(1.0), 22.0, 4.0, 6.0, 0x1a);
    draw::outer_shadow(&fg, pill.shrink(2.0), 21.0, 2.0, 4.0, 0x1a);
    let painter = fg.painter();
    // The pill is moved by a transform (translateX(-50%)): Chromium draws it where it falls, off the pixel grid.
    // Inside it, Chromium snaps each box and glyph to the pixel grid of the pill's own place (its left at the click),
    // then the transform moves them by half the pill's width, off the grid.
    let half = pill.width() / 2.0;
    let local = |p: Pos2| Pos2::new((p.x + half).round() - half, p.y.round());
    let boxed = |r: Rect| Rect::from_min_max(local(r.min), local(r.max));
    let free = |r: Rect, radius: f32, fill, stroke| egui::Shape::Rect(egui::epaint::RectShape::new(r, draw::radius_of(radius), fill, stroke, StrokeKind::Inside).with_round_to_pixels(false));
    painter.add(free(pill, 23.0, t.bg, Stroke::new(1.0, t.border)));
    let _ = fg.interact(pill, id.with("pill"), Sense::click_and_drag());
    let mid = pill.top() + 23.0;
    if let Some(s) = spent {
        let money = if s.cost > 0.0 { format!(" · US$ {:.2}", s.cost) } else { String::new() };
        let calls = if s.calls == 1 { crate::cards::tools::pick(app, "1 chamada", "1 call").to_owned() } else { format!("{} {}", s.calls, crate::cards::tools::pick(app, "chamadas", "calls")) };
        let line = format!("{calls} · {} tokens{money}", crate::meter::short(s.tokens));
        draw::text(&fg, pill.center().x, pill.bottom() - 24.0, 16.0, &line, sans(11.0, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
    }
    let mut left = pill.left() + 9.0;
    let mut chosen = None;
    let mut cut_mid = false;
    for (i, (node, title, glyph, tint)) in ends.iter().enumerate() {
        if i == 1 {
            // The dots are measured; the dashes between them are drawn from the capture.
            // Own (owner request 2026-12-01, BUGS #463): the link between the dots cuts it too, as the scissors.
            let between = Rect::from_min_size(Pos2::new(left - 2.0, mid - 14.0), Vec2::new(32.0, 28.0));
            let hit = fg.interact(between, id.with("cut-mid"), Sense::click()).on_hover_text(x.get("removeConnection"));
            if hit.hovered() {
                painter.add(free(boxed(between), 14.0, t.destructive.gamma_multiply(0.14), Stroke::NONE));
            }
            cut_mid = hit.clicked();
            let ink = if hit.hovered() { t.destructive } else { t.fg_muted };
            painter.circle_filled(Pos2::new(left + 2.5, mid), 2.5, ink);
            painter.circle_filled(Pos2::new(left + 25.5, mid), 2.5, ink);
            super::paint::dashed(&fg, &[Pos2::new(left + 6.5, mid), Pos2::new(left + 21.5, mid)], Stroke::new(1.5, ink.gamma_multiply(0.5)), 3.0, 3.0);
            left += 28.0 + 4.875;
        }
        let w = chips[i];
        let chip = Rect::from_min_size(Pos2::new(left, mid - 14.0), Vec2::new(w, 28.0));
        let r = fg.interact(chip, id.with(("chip", i)), Sense::click()).on_hover_text(x.call("focusOnScreen", &[title]));
        let lit = r.hovered() || focus == Some(i);
        painter.add(free(boxed(chip), 14.0, tint.unwrap_or(t.accent).gamma_multiply(if lit { 0.22 } else { 0.14 }), Stroke::NONE));
        app.glyphs.paint_on(&fg, glyph, Pos2::new(chip.left() + 8.125, mid - 5.5), local(pill.min), 11.0, 2.0, t.fg_muted);
        draw::text(&fg, chip.left() + 8.125 + 11.0 + 4.875, mid - 8.4, 16.8, title, font, t.fg, Align2::LEFT_TOP, Some(160.0));
        if r.clicked() {
            chosen = Some(node.clone());
        }
        left += w + 4.875;
    }
    let rule = Rect::from_min_size(Pos2::new(left + 8.125, mid - 16.25 / 2.0), Vec2::new(1.0, 16.25));
    painter.add(free(boxed(rule), 0.0, t.border, Stroke::NONE));
    let cut = Rect::from_min_size(Pos2::new(rule.right() + 3.25 + 4.875, mid - 13.0), Vec2::splat(26.0));
    let r = fg.interact(cut, id.with("cut"), Sense::click()).on_hover_text(x.get("removeConnection"));
    let lit = r.hovered() || focus == Some(2);
    if lit {
        painter.add(free(boxed(cut), 13.0, t.fg_muted.gamma_multiply(0.14), Stroke::NONE));
    }
    app.glyphs.paint_on(&fg, "scissors", cut.center() - Vec2::splat(6.0), local(pill.min), 12.0, 2.2, if lit { t.fg } else { t.fg_muted });
    let enter = stored.is_some() && ui.ctx().input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
    let current = super::link_color(&scene.ws, link);
    let mut paint_as = None;
    let row_y = pill.top() + 52.0;
    let mut sx = pill.center().x - row_w / 2.0;
    for (i, sw) in swatches.iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(sx, row_y - 8.0), Vec2::splat(16.0));
        sx += 24.0;
        let color = sw.and_then(draw::css_color).unwrap_or(t.rope);
        let on = sw.and_then(draw::css_color) == current;
        let hit = fg.interact(cell.expand(3.0), id.with(("swatch", i)), Sense::click());
        if on || hit.hovered() {
            painter.circle_stroke(cell.center(), 10.5, Stroke::new(1.5, if on { t.accent } else { t.fg_muted }));
        }
        painter.circle_filled(cell.center(), 8.0, color);
        if sw.is_none() {
            painter.circle_stroke(cell.center(), 8.0, Stroke::new(1.0, t.border));
        }
        if hit.clicked() {
            paint_as = Some(*sw);
        }
    }
    if let Some(sw) = paint_as {
        let _ = app.store.change("connection.setColor", &scene.id, vec![json!(link), json!(sw)]);
    }
    if r.clicked() || cut_mid || (enter && focus == Some(2)) {
        c.picked = None;
        fg.data_mut(|d| d.remove::<Option<usize>>(id));
        let _ = app.store.change("connection.delete", &scene.id, vec![json!(link)]);
        return;
    }
    if let Some(node) = chosen.or_else(|| focus.filter(|f| enter && *f < 2).map(|f| ends[f].0.clone())) {
        c.picked = None;
        fg.data_mut(|d| d.remove::<Option<usize>>(id));
        c.focus_node(scene, &preferences, now, &node);
        return;
    }
    if close {
        c.picked = None;
        fg.data_mut(|d| d.remove::<Option<usize>>(id));
        return;
    }
    fg.data_mut(|d| d.insert_temp(id, focus));
}
