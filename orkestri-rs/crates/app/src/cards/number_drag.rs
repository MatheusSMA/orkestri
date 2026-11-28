// ui/src/cards/number-drag.js: a number changed by dragging on it to the side (owner UAT U19): one `step` for every 4 px
// from where it was pressed, least 1 and no most for a font size or a line width; a stepper of another kind gives its
// own limits. Entry point: `number_drag(ui, &response, value, limits)` on the response of the element showing the number.
use eframe::egui::{CursorIcon, Response, Ui};

pub const PX_PER_STEP: f32 = 4.0;

#[derive(Clone, Copy)]
pub struct Limits {
    pub step: i64,
    pub min: i64,
    pub max: i64,
}

/// The limits of a font size or a line width.
#[cfg(test)]
pub const FREE: Limits = Limits { step: 1, min: 1, max: i64::MAX };

/// The value after the pointer went `dx` px to the side of where a value of `start` was pressed.
pub fn dragged_to(start: i64, dx: f32, limits: Limits) -> i64 {
    (start + (dx / PX_PER_STEP).trunc() as i64 * limits.step).clamp(limits.min, limits.max)
}

/// While `response` (it must sense drags) is dragged, the new value each time it changes.
pub fn number_drag(ui: &Ui, response: &Response, value: i64, limits: Limits) -> Option<i64> {
    let id = response.id.with("number-drag");
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if response.drag_started() {
        let from = response.interact_pointer_pos()?.x;
        ui.data_mut(|d| d.insert_temp(id, (value, from, value)));
    }
    if !response.dragged() {
        return None;
    }
    let (start, from, last) = ui.data(|d| d.get_temp::<(i64, f32, i64)>(id))?;
    let next = dragged_to(start, response.interact_pointer_pos()?.x - from, limits);
    if next == last {
        return None;
    }
    ui.data_mut(|d| d.insert_temp(id, (start, from, next)));
    Some(next)
}

/// Own (owner request 2026-11-25, BUGS #270): the number of a size at `rect`, "14px" (`unit` after it): dragged to the
/// side as `number_drag`, or clicked and typed (Enter or a press elsewhere keeps it, Escape leaves it as it was).
pub fn number_field(ui: &Ui, rect: eframe::egui::Rect, id: eframe::egui::Id, value: i64, limits: Limits, unit: &str, size: f32, ink: eframe::egui::Color32, hint: &str) -> Option<i64> {
    use eframe::egui::{Align2, FontId, Sense, TextEdit};
    let typing = id.with("typing");
    let field_id = typing.with("field");
    if let Some(mut text) = ui.data(|d| d.get_temp::<String>(typing)) {
        // A Ui of its own over `rect`: the settings' controls only hold a shared one.
        let mut child = Ui::new(ui.ctx().clone(), id.with("child"), eframe::egui::UiBuilder::new().layer_id(ui.layer_id()).max_rect(rect));
        child.set_clip_rect(ui.clip_rect());
        let field = child.put(rect, TextEdit::singleline(&mut text).id(field_id).hint_text(value.to_string()).font(FontId::monospace(size)).text_color(ink).align(Align2::CENTER_CENTER).frame(eframe::egui::Frame::NONE).desired_width(rect.width()));
        if !field.has_focus() && !field.lost_focus() && ui.input(|i| i.pointer.any_pressed()) || field.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(typing));
            if ui.input(|i| i.key_pressed(eframe::egui::Key::Escape)) {
                return None;
            }
            let digits: String = text.chars().filter(char::is_ascii_digit).collect();
            return digits.parse::<i64>().ok().map(|v| v.clamp(limits.min, limits.max)).filter(|v| *v != value);
        }
        ui.data_mut(|d| d.insert_temp(typing, text));
        return None;
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, format!("{value}{unit}"), FontId::monospace(size), ink);
    let response = ui.interact(rect, id.with("number"), Sense::click_and_drag()).on_hover_text(hint);
    if response.clicked() {
        ui.data_mut(|d| d.insert_temp(typing, String::new()));
        ui.memory_mut(|m| m.request_focus(field_id));
    }
    number_drag(ui, &response, value, limits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_gives_one_step_for_every_4_px_never_under_1_and_with_no_upper_limit() {
        assert_eq!(dragged_to(14, 3.0, FREE), 14);
        assert_eq!(dragged_to(14, 40.0, FREE), 24);
        assert_eq!(dragged_to(14, -7.0, FREE), 13);
        assert_eq!(dragged_to(14, -4000.0, FREE), 1);
        assert_eq!(dragged_to(14, 40000.0, FREE), 10014);
        let own = Limits { step: 2, min: 0, max: 40 };
        assert_eq!(dragged_to(8, 24.0, own), 20);
        assert_eq!(dragged_to(8, 4000.0, own), 40);
        assert_eq!(dragged_to(8, -4000.0, own), 0);
    }
}
