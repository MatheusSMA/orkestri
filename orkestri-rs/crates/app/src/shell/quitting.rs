// ui/src/shell/Quitting.jsx: while the app ends, an opaque light grey layer over everything (fading in over 200 ms), a
// spinner of 20 px and "Encerrando processos…" 12 under it. No list and no button: the desktop ends the terminals, then the app.
use crate::App;
use crate::dialog;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Id, Order, Pos2};

pub fn show(app: &mut App, ui: &egui::Ui) {
    let text = if app.texts.english { "Closing processes…" } else { "Encerrando processos…" };
    let now = ui.input(|i| i.time);
    let since = ui.ctx().data_mut(|d| *d.get_temp_mut_or_insert_with(Id::unique("ork-quitting-since"), || now));
    let fade = (((now - since) / 0.2) as f32).min(1.0);
    let window = ui.ctx().content_rect();
    dialog::shown(ui, Id::unique("ork-quitting"), Order::Debug, window.width(), Color32::from_rgb(237, 237, 237).gamma_multiply(fade), None, |ui, _| {
        // A column of the 20 px spinner, 12, and a line of 18.2, in the middle of the window.
        let top = window.center().y - (20.0 + 12.0 + 18.2) / 2.0;
        let ink = Color32::from_rgba_unmultiplied(60, 60, 67, 153).gamma_multiply(fade);
        crate::ui::spinner(ui, Pos2::new(window.center().x, top + 10.0), 20.0, ink);
        draw::text(ui, window.center().x, top + 32.0, 18.2, text, sans(13.0, 500.0), Color32::from_rgb(29, 29, 31).gamma_multiply(fade), Align2::CENTER_TOP, None);
        ui.ctx().request_repaint();
        window.height()
    });
}
