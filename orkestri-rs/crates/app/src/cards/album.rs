// Own (owner request 2026-11-25, BUGS #296): an album, kind `album` { name, images: [paths] }: the pictures a terminal
// opened one after another (`orkestri open`, core facade `into_album`) in one card instead of a column of cards. The card
// shows them in a grid; a click on one shows it large over the window, with arrows (and the arrow keys) to the others,
// Ctrl+C to copy it and Escape or a click beside it to close.
use super::{Card, tools::pick};
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Id, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2};

const HEADER: f32 = 28.0;
const GAP: f32 = 6.0;

fn images(card: &Card) -> Vec<String> {
    card.node["content"]["album"]["images"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect()
}

/// Columns and rows of a grid of `n` cells in `area`, the cells as square as they can be.
fn grid(n: usize, area: Vec2) -> (usize, usize) {
    (1..=n.max(1)).map(|cols| (cols, n.max(1).div_ceil(cols))).max_by(|a, b| {
        let side = |(c, r): (usize, usize)| (area.x / c as f32).min(area.y / r as f32);
        side(*a).total_cmp(&side(*b))
    }).unwrap_or((1, 1))
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let pics = images(card);
    let mid = r.top() + HEADER / 2.0 * z;
    app.glyphs.paint(ui, "image", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, t.accent);
    let name = card.node["content"]["album"]["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Álbum");
    draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, &format!("{name} · {}", pics.len()), sans(13.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(r.width() - 70.0 * z));
    super::close_x(app, ui, Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z)), z, &node);
    ui.painter().hline(r.x_range(), r.top() + HEADER * z, Stroke::new(z, t.border));
    let body = Rect::from_min_max(Pos2::new(r.left() + 8.0 * z, r.top() + (HEADER + 8.0) * z), r.max - Vec2::splat(8.0 * z));
    let (cols, rows) = grid(pics.len(), body.size());
    let cell = Vec2::new((body.width() - GAP * z * (cols - 1) as f32) / cols as f32, (body.height() - GAP * z * (rows - 1) as f32) / rows as f32);
    let open_id = Id::NULL.with(("album-open", &node));
    for (i, path) in pics.iter().enumerate() {
        let at = body.min + Vec2::new((i % cols) as f32 * (cell.x + GAP * z), (i / cols) as f32 * (cell.y + GAP * z));
        let slot = Rect::from_min_size(at, cell);
        draw::fill(ui, slot, 6.0 * z, t.fg.gamma_multiply(0.05));
        let Some((tex, size)) = crate::cards::terminal::composer::picture(app, ui, path) else { continue };
        let fit = (slot.width() / size.x).min(slot.height() / size.y);
        let shown = Rect::from_center_size(slot.center(), size * fit);
        ui.painter().add(egui::epaint::RectShape::filled(shown, draw::radius_of(6.0 * z), Color32::WHITE).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
        let hit = ui.interact(slot.intersect(ui.clip_rect()), open_id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if hit.hovered() {
            ui.painter().rect_stroke(shown, draw::radius_of(6.0 * z), Stroke::new(2.0 * z, t.accent), egui::StrokeKind::Outside);
        }
        if hit.clicked() {
            ui.data_mut(|d| d.insert_temp(open_id, i));
        }
        // Own (owner request 2026-12-08, BUGS #526): the X on a picture takes it out of the album (the file stays).
        if ui.rect_contains_pointer(slot) {
            let b = Rect::from_min_size(Pos2::new(slot.right() - 24.0 * z, slot.top() + 4.0 * z), Vec2::splat(20.0 * z));
            let x = ui.interact(b.intersect(ui.clip_rect()), open_id.with(("remove", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(pick(app, "Tirar do álbum", "Remove from the album"));
            ui.painter().circle_filled(b.center(), 10.0 * z, Color32::from_black_alpha(if x.hovered() { 220 } else { 160 }));
            app.glyphs.paint(ui, "x", b.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, Color32::WHITE);
            if x.clicked() {
                let rest: Vec<&String> = pics.iter().filter(|p| *p != path).collect();
                let _ = app.store.change("node.patch", card.workspace_id, vec![node.clone().into(), serde_json::json!({ "content": { "kind": "album", "patch": { "images": rest } } })]);
            }
        }
    }
    viewer(app, ui, open_id, &pics);
}

/// The picture `open_id` holds, large over the window, with its arrows; closed by Escape or a press beside it.
fn viewer(app: &mut App, ui: &Ui, open_id: Id, pics: &[String]) {
    let Some(mut i) = ui.data(|d| d.get_temp::<usize>(open_id)) else { return };
    if pics.is_empty() {
        ui.data_mut(|d| d.remove::<usize>(open_id));
        return;
    }
    i = i.min(pics.len() - 1);
    let screen = ui.ctx().content_rect();
    let (left, right) = ui.input(|k| (k.key_pressed(Key::ArrowLeft), k.key_pressed(Key::ArrowRight)));
    let step = |i: usize, back: bool| if back { (i + pics.len() - 1) % pics.len() } else { (i + 1) % pics.len() };
    if left { i = step(i, true); }
    if right { i = step(i, false); }
    let mut close = ui.input(|k| k.key_pressed(Key::Escape));
    let path = pics[i].clone();
    let picture = crate::cards::terminal::composer::picture(app, ui, &path);
    let mut moved = None;
    egui::Area::new(open_id.with("viewer")).order(egui::Order::Foreground).fixed_pos(screen.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(screen.size());
        let backdrop = ui.interact(screen, open_id.with("backdrop"), Sense::click());
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(190));
        let area = screen.shrink2(Vec2::new(80.0, 60.0));
        let mut pic = Rect::NOTHING;
        if let Some((tex, size)) = &picture {
            let fit = (area.width() / size.x).min(area.height() / size.y).min(2.0);
            pic = Rect::from_center_size(area.center(), *size * fit);
            ui.painter().add(egui::epaint::RectShape::filled(pic, draw::radius_of(10.0), Color32::WHITE).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
        }
        let hint = pick(app, "Ctrl+C copia · Esc fecha", "Ctrl+C copies · Esc closes");
        let caption = format!("{} / {}   {}   ·   {hint}", i + 1, pics.len(), path.rsplit(['\\', '/']).next().unwrap_or_default());
        draw::text(ui, screen.center().x, screen.bottom() - 40.0, 18.0, &caption, sans(13.0, 500.0), Color32::WHITE, Align2::CENTER_TOP, None);
        if pics.len() > 1 {
            for (back, x) in [(true, screen.left() + 40.0), (false, screen.right() - 40.0)] {
                let b = Rect::from_center_size(Pos2::new(x, screen.center().y), Vec2::splat(44.0));
                let hit = ui.interact(b, open_id.with(("arrow", back)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.painter().circle_filled(b.center(), 22.0, Color32::from_white_alpha(if hit.hovered() { 60 } else { 30 }));
                app.glyphs.paint(ui, if back { "chevron-left" } else { "chevron-right" }, b.center() - Vec2::splat(10.0), 20.0, 2.5, Color32::WHITE);
                if hit.clicked() {
                    moved = Some(step(i, back));
                }
            }
        }
        if backdrop.clicked() && !backdrop.interact_pointer_pos().is_some_and(|p| pic.contains(p)) && moved.is_none() {
            close = true;
        }
    });
    // Ctrl+C copies the picture shown (as the canvas copies a picture card).
    if ui.input(|k| k.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
        if let Some(img) = image::open(&path).ok().map(|i| i.to_rgba8()) {
            let mut png = std::io::Cursor::new(Vec::new());
            if img.write_to(&mut png, image::ImageFormat::Png).is_ok() {
                let _ = crate::desktop_host::os::clipboard_picture(png.get_ref(), img.width(), img.height(), img.as_raw());
            }
        }
        ui.ctx().input_mut(|k| k.events.retain(|e| !matches!(e, egui::Event::Copy)));
    }
    if close {
        ui.data_mut(|d| d.remove::<usize>(open_id));
    } else {
        ui.data_mut(|d| d.insert_temp(open_id, moved.unwrap_or(i)));
    }
}

#[cfg(test)]
mod tests {
    // BUGS #296: the grid keeps its cells as square as it can.
    #[test]
    fn an_album_grid_keeps_its_cells_square() {
        use eframe::egui::Vec2;
        assert_eq!(super::grid(1, Vec2::new(400.0, 300.0)), (1, 1));
        assert_eq!(super::grid(4, Vec2::new(400.0, 400.0)), (2, 2));
        assert_eq!(super::grid(3, Vec2::new(900.0, 300.0)), (3, 1));
        assert!(super::grid(10, Vec2::new(500.0, 400.0)).0 * super::grid(10, Vec2::new(500.0, 400.0)).1 >= 10);
    }
}
