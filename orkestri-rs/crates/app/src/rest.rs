//! Own (owner request 2026-12-17, BUGS #591): "animação de TV desligando e ligando quando descansa algo, e o workspace
//! também, e não fica o transparente no workspace e sim o que era de fundo só que mais escuro, com o texto na cor de
//! destaque do tema escrito lá que está descansado, mesma coisa com as janelas". What rests (a workspace, a terminal, a
//! page, an app's window) shows its own ground darker with the words in the theme's accent (`screen`); going to rest the
//! picture switches off as an old TV does, into a line and a dot, and waking it switches on from them (`tv`).
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Vec2};

/// How long the TV takes to switch off or on (s).
const TV: f64 = 0.45;

/// The ground of what rests, `paper`, darker.
pub fn dark(paper: Color32) -> Color32 {
    let k = |c: u8| (c as f32 * 0.42) as u8;
    Color32::from_rgb(k(paper.r()), k(paper.g()), k(paper.b()))
}

/// The rest screen over `rect`: its ground darker (`paper` made darker, or with none what is drawn there under a dark
/// veil), a moon and "Em descanso" in the accent, `name` over them when given, and the button that wakes it. True when that
/// button is pressed.
pub fn screen(app: &mut App, ui: &egui::Ui, rect: Rect, z: f32, paper: Option<Color32>, name: Option<&str>, wake: &str, key: Id) -> bool {
    let t = app.theme;
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).rect_filled(rect, 0.0, paper.map_or(Color32::from_black_alpha(115), dark));
    let accent = t.accent_text();
    let c = rect.center();
    let mut top = c.y - if name.is_some() { 64.0 } else { 46.0 } * z;
    app.glyphs.paint(ui, "moon", Pos2::new(c.x - 12.0 * z, top), 24.0 * z, 2.0, accent);
    top += 34.0 * z;
    if let Some(name) = name {
        draw::text(ui, c.x, top, 24.0 * z, name, sans(17.0 * z, 600.0), Color32::from_gray(235), Align2::CENTER_TOP, Some(rect.width() - 24.0 * z));
        top += 28.0 * z;
    }
    let words = if app.texts.english { "Resting" } else { "Em descanso" };
    draw::text(ui, c.x, top, 20.0 * z, words, sans(14.0 * z, 600.0), accent, Align2::CENTER_TOP, None);
    top += 30.0 * z;
    let w = draw::width(ui, wake, sans(11.5 * z, 500.0)) + 22.0 * z;
    let button = Rect::from_center_size(Pos2::new(c.x, top + 12.0 * z), Vec2::new(w, 25.0 * z));
    let hit = ui.interact(button, key.with("wake"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    draw::rounded(ui, button, 12.5 * z, if hit.hovered() { t.accent } else { t.accent.gamma_multiply(0.85) }, Stroke::NONE);
    draw::text(ui, c.x, button.top() + 4.5 * z, 16.0 * z, wake, sans(11.5 * z, 500.0), Color32::WHITE, Align2::CENTER_TOP, None);
    hit.clicked()
}

/// The TV of `key` over `rect`: when `resting` turns on, the picture shrinks into a bright line and a dot and goes dark;
/// when it turns off, it opens from them. Nothing the first time `key` is seen, nor once the TV is done.
pub fn tv(ui: &egui::Ui, rect: Rect, key: Id, resting: bool) {
    let id = key.with("ork-tv");
    let now = ui.input(|i| i.time);
    let (was, at) = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || (resting, f64::NEG_INFINITY)));
    let at = if was != resting {
        ui.data_mut(|d| d.insert_temp(id, (resting, now)));
        now
    } else {
        at
    };
    let p = ((now - at) / TV) as f32;
    if !(0.0..1.0).contains(&p) {
        return;
    }
    ui.ctx().request_repaint();
    // Switching off runs forward; switching on is the same film backwards.
    let k = if resting { p } else { 1.0 - p };
    let ease = |x: f32| 1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3);
    let (squash, shrink) = (ease(k / 0.55), ease((k - 0.55) / 0.45));
    let thin = 2.0f32.max(rect.height() * (1.0 - squash));
    let wide = (rect.width() * (1.0 - shrink)).max(3.0);
    let gap = Rect::from_center_size(rect.center(), Vec2::new(wide, thin));
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let black = Color32::from_black_alpha(250);
    // Dark everywhere but the opening.
    for r in [
        Rect::from_min_max(rect.min, Pos2::new(rect.right(), gap.top())),
        Rect::from_min_max(Pos2::new(rect.left(), gap.bottom()), rect.max),
        Rect::from_min_max(Pos2::new(rect.left(), gap.top()), Pos2::new(gap.left(), gap.bottom())),
        Rect::from_min_max(Pos2::new(gap.right(), gap.top()), Pos2::new(rect.right(), gap.bottom())),
    ] {
        if r.is_positive() {
            painter.rect_filled(r, 0.0, black);
        }
    }
    // The opening glows white as it closes; the last dot fades away.
    let glow = (squash * 0.85).min(1.0) * if k > 0.92 { (1.0 - k) / 0.08 } else { 1.0 };
    painter.rect_filled(gap, thin / 2.0, Color32::from_white_alpha((glow * 235.0) as u8));
    painter.rect_filled(gap.expand2(Vec2::new(6.0, 4.0)), thin, Color32::from_white_alpha((glow * 40.0) as u8));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The TV runs only after a change: dark bands while it switches on, none once done, none the first time it is seen.
    #[test]
    fn the_tv_switches_on_after_a_wake_and_stops() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(400.0, 300.0));
        let key = Id::new("t");
        let mut frame = |time: f64, resting: bool| -> usize {
            let input = egui::RawInput { time: Some(time), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| tv(ui, rect, key, resting));
            out.textures_delta.clear();
            out.shapes.len()
        };
        assert_eq!(frame(0.0, true), 0, "seen first: nothing");
        assert!(frame(1.0, false) > 0, "woken: the TV switches on");
        assert!(frame(1.2, false) > 0, "still switching on");
        assert_eq!(frame(2.0, false), 0, "done");
        assert!(frame(3.0, true) > 0, "put to rest: it switches off");
    }
}
