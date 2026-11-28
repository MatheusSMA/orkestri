// ui/src/canvas/minimap.js and Minimap.jsx: where the cards and the view are, drawn small in a panel over the corner
// pills. A press or a drag on it brings that place to the middle of the view; the round button closes it.
// Measured on the reference (run refC, scene 78): a surface of 190.25 by 140.25 in which a view of 1020 by 800 is 115.7
// by 90.8. SPEC_DEVIATION (minimap.js): the world is what the cards and the view cover, with a margin of 27.25% of its
// height on every side, centred in the surface.
// ponytail: the arrow keys of the focused surface are not here (no keyboard focus on it yet).
use super::{Canvas, Frame, Scene, kind_of};
use crate::App;
use crate::draw;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

pub const SURFACE: (f64, f64) = (190.25, 140.25);
const MARGIN: f64 = 0.2725;

pub struct Fit {
    pub scale: f64,
    offset: (f64, f64),
}

impl Fit {
    /// A canvas rectangle on the surface: (left, top, width, height).
    pub fn place(&self, b: &Frame) -> (f64, f64, f64, f64) {
        (b.x * self.scale + self.offset.0, b.y * self.scale + self.offset.1, b.width * self.scale, b.height * self.scale)
    }
    /// A surface point on the canvas.
    pub fn point(&self, x: f64, y: f64) -> (f64, f64) {
        ((x - self.offset.0) / self.scale, (y - self.offset.1) / self.scale)
    }
}

pub fn fit(frames: &[Frame], view: &Frame) -> Fit {
    let all = || frames.iter().chain(std::iter::once(view));
    let left = all().map(|b| b.x).fold(f64::INFINITY, f64::min);
    let top = all().map(|b| b.y).fold(f64::INFINITY, f64::min);
    let right = all().map(|b| b.x + b.width).fold(f64::NEG_INFINITY, f64::max);
    let bottom = all().map(|b| b.y + b.height).fold(f64::NEG_INFINITY, f64::max);
    let (width, height) = (right - left, bottom - top);
    let margin = height * MARGIN;
    let scale = (SURFACE.0 / (width + 2.0 * margin)).min(SURFACE.1 / (height + 2.0 * margin));
    Fit { scale, offset: ((SURFACE.0 - width * scale) / 2.0 - left * scale, (SURFACE.1 - height * scale) / 2.0 - top * scale) }
}

/// The origin of the camera that puts the canvas point in the middle of the view.
pub fn centred_on(point: (f64, f64), view: &Frame) -> (f64, f64) {
    (point.0 - view.width / 2.0, point.1 - view.height / 2.0)
}

/// `.ork-minimap`: 200 by 150, 9.75 from the right, its foot 60 from the bottom of the canvas.
pub fn panel(canvas: Rect) -> Rect {
    Rect::from_min_size(Pos2::new(canvas.right() - 9.75 - 200.0, canvas.bottom() - 60.0 - 150.0), Vec2::new(200.0, 150.0))
}
pub fn surface(canvas: Rect) -> Rect {
    Rect::from_min_size(panel(canvas).min + Vec2::splat(4.875), Vec2::new(SURFACE.0 as f32, SURFACE.1 as f32))
}
pub fn close(canvas: Rect) -> Rect {
    let p = panel(canvas);
    Rect::from_min_size(Pos2::new(p.right() - 8.125 - 16.25, p.top() + 8.125), Vec2::splat(16.25))
}

pub fn show(c: &mut Canvas, app: &mut App, ui: &mut egui::Ui, scene: &Scene, overlays: &mut Vec<Rect>) {
    let t = app.theme;
    let p = panel(scene.rect);
    overlays.push(p);
    let painter = ui.painter();
    let [r, g, b] = t.glass_rgb;
    // 0 .5px 1.5px #0000001f, 0 6px 20px #00000014, outside the panel.
    draw::outer_shadow(ui, p, 13.0, 0.5, 1.5, 0x1f);
    draw::outer_shadow(ui, p, 13.0, 6.0, 20.0, 0x14);
    painter.rect_filled(p, draw::radius_of(13.0), Color32::from_rgba_unmultiplied(r, g, b, (0.78f32 * 255.0).round() as u8));
    painter.rect_stroke(p, draw::radius_of(13.0), Stroke::new(0.5, t.glass_highlight), StrokeKind::Inside);
    let s = surface(scene.rect);
    let view = Frame { x: c.origin.0, y: c.origin.1, width: scene.rect.width() as f64 / c.zoom, height: scene.rect.height() as f64 / c.zoom };
    let nodes = scene.ws["nodes"].as_array().cloned().unwrap_or_default();
    let frames: Vec<Frame> = nodes.iter().map(|n| c.frame_of(&nodes, &scene.members, n)).collect();
    let map = fit(&frames, &view);
    let at = |f: &Frame| {
        let (x, y, w, h) = map.place(f);
        // A box of the page is put on the pixel grid, its edges rounded.
        let r = Rect::from_min_size(s.min + Vec2::new(x as f32, y as f32), Vec2::new(w as f32, h as f32));
        Rect::from_min_max(draw::snap(ui, r.min), draw::snap(ui, r.max))
    };
    let clipped = painter.with_clip_rect(s.intersect(painter.clip_rect()));
    for (node, f) in nodes.iter().zip(&frames) {
        let color = match kind_of(node) {
            "terminal" => Color32::from_rgb(0x32, 0x79, 0xff),
            "stickyNote" => Color32::from_rgb(0xeb, 0xe1, 0x9a),
            _ => t.fg_subtle,
        };
        clipped.rect_filled(at(f), draw::radius_of(2.0), color);
    }
    clipped.rect(at(&view), draw::radius_of(3.0), Color32::from_rgba_unmultiplied(0x32, 0x78, 0xff, 0x14), Stroke::new(1.0, Color32::from_rgb(0x32, 0x78, 0xff)), StrokeKind::Inside);
    let _ = ui.interact(p, ui.scope_id().with("ork-minimap"), Sense::click_and_drag());
    let x = close(scene.rect);
    draw::outer_shadow(ui, x, 8.125, 1.0, 2.0, 0x1a);
    ui.painter().rect_filled(x, draw::radius_of(8.125), t.bg_hover);
    app.glyphs.paint(ui, "x", x.center() - Vec2::splat(9.75 / 2.0), 9.75, 2.0, t.fg_muted);
    if ui.interact(x, ui.scope_id().with("ork-minimap-close"), Sense::click()).on_hover_text(app.texts.get("minimapClose")).clicked() {
        c.map_open = false;
    }
}

#[cfg(test)]
mod tests {
    // minimap.test.cjs: against what was measured on the reference (run refC, scene 78).
    use super::*;

    fn near(a: f64, b: f64, by: f64) -> bool {
        (a - b).abs() <= by
    }
    fn f(x: f64, y: f64, width: f64, height: f64) -> Frame {
        Frame { x, y, width, height }
    }
    fn scene() -> (Frame, Vec<Frame>) {
        (f(0.0, 0.0, 1020.0, 800.0), vec![f(60.0, 100.0, 260.0, 220.0), f(60.0, 420.0, 260.0, 220.0), f(420.0, 100.0, 480.0, 300.0), f(420.0, 460.0, 480.0, 280.0)])
    }

    #[test]
    fn the_measured_scene_is_drawn_at_the_measured_scale() {
        let (view, cards) = scene();
        let map = fit(&cards, &view);
        let (seen, note, first, second) = (map.place(&view), map.place(&cards[0]), map.place(&cards[2]), map.place(&cards[3]));
        assert!(near(map.scale, 0.1135, 0.0005), "{}", map.scale);
        assert!(near(seen.2, 115.7, 0.4) && near(seen.3, 90.8, 0.4));
        assert!(near(note.2, 29.5, 0.2) && near(note.3, 25.0, 0.2));
        assert!(near(first.2, 54.5, 0.3) && near(first.3, 34.0, 0.2) && near(second.3, 31.8, 0.2));
        assert!(near(note.0 - seen.0, 6.8, 0.1) && near(note.1 - seen.1, 11.35, 0.1));
    }

    #[test]
    fn everything_stays_inside_the_surface() {
        let (view, cards) = scene();
        for (frames, seen) in [(cards, view), (vec![f(-9000.0, 4000.0, 300.0, 200.0)], f(500.0, 500.0, 1600.0, 300.0)), (vec![], f(9500.0, 9500.0, 800.0, 1400.0))] {
            let map = fit(&frames, &seen);
            for b in frames.iter().chain([&seen]) {
                let (l, t, w, h) = map.place(b);
                assert!(l >= -0.001 && t >= -0.001 && l + w <= SURFACE.0 + 0.001 && t + h <= SURFACE.1 + 0.001);
            }
        }
    }

    #[test]
    fn a_surface_point_leads_back_to_the_canvas() {
        let (view, cards) = scene();
        let map = fit(&cards, &view);
        let (l, t, _, _) = map.place(&cards[2]);
        let back = map.point(l, t);
        assert!(near(back.0, 420.0, 0.001) && near(back.1, 100.0, 0.001));
        assert_eq!(centred_on((660.0, 250.0), &view), (150.0, -150.0));
    }
}
