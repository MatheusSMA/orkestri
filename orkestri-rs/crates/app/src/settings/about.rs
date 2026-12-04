// ui/src/settings/AboutTab.jsx: what this app is, who to write to, and the introduction shown again on request. It
// carries the three-window artwork, like the introduction.
use super::controls::{Ctl, Flow, Out, row, section};
use super::{artwork, texts};
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Vec2};
use resvg::tiny_skia;

const CONTACT: &str = "matheusjut@gmail.com";

/// The people of the thanks: name, GitHub user and avatar (owner's canvas pictures, 64 px wide).
const PEOPLE: [(&str, &str, &[u8]); 3] = [
    ("Humphry Torres", "ht-yarll", include_bytes!("../../assets/thanks/humphry.png")),
    ("Daniel Fernandes", "Carnaux", include_bytes!("../../assets/thanks/daniel.png")),
    ("Marcos Gabriel", "Resmung0", include_bytes!("../../assets/thanks/marcos.png")),
];
/// The height of an avatar in the thanks.
const AVATAR: f32 = 28.0;

/// version.json `version`, which the build puts in the page as __ORK_VERSION__: the app's one version (the
/// setup, the updates and the extensions' `minAppVersion` read the same one).
pub fn version() -> &'static str {
    let package = include_str!("../../../../version.json");
    package.split("\"version\"").nth(1).and_then(|rest| rest.split('"').nth(1)).unwrap_or_default()
}

pub fn tab(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let a = texts(app, "about");
    let th = app.theme;
    // header.ork-about: a column 4 apart, 16 below; the h3 (15 px 600, 6 below), the artwork 96 wide (8 below), two lines.
    let mut y = f.y;
    draw::text(ui, f.left, y, 16.25, "Orkestri", sans(15.0, 600.0), th.fg, Align2::LEFT_TOP, None);
    y += 16.25 + 6.0 + 4.0;
    if let Some(texture) = artwork(app, ui) {
        let [w, h] = texture.size();
        let rect = Rect::from_min_size(Pos2::new(f.left, y), Vec2::new(96.0, 96.0 * h as f32 / w as f32));
        ui.painter().image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
        y += rect.height() + 8.0 + 4.0;
    }
    draw::text(ui, f.left, y, 16.25, a("customization"), sans(12.0, 400.0), th.fg_muted, Align2::LEFT_TOP, None);
    y += 16.25 + 4.0;
    draw::text(ui, f.left, y, 16.25, &format!("{} {}", a("version"), version()), sans(12.0, 400.0), th.fg_muted, Align2::LEFT_TOP, None);
    f.y = y + 16.25 + 16.0;
    // `.ork-about + .ork-settings-section`: the first section after the header has its rule and padding again.
    f.first = false;
    section(app, ui, f, Some(a("contact")));
    // The address is shown to be read and copied: this window opens no other program.
    let top = f.item(16.25);
    draw::text(ui, f.left, top, 16.25, CONTACT, sans(13.0, 400.0), th.accent_text(), Align2::LEFT_TOP, None);
    f.end();
    section(app, ui, f, Some(a("report")));
    row(app, ui, f, a("reportBody"), None, true, vec![Ctl::Button { text: a("reportButton"), disabled: true }]);
    f.end();
    // The thanks: a disclosure (11 px 500 uppercase, the chevron turned when open) and the 13 px names.
    section(app, ui, f, None);
    let thanks = app.settings_ui.panel.part.thanks;
    let top = f.item(16.25);
    let label = a("thanks").to_uppercase();
    let font = sans(11.0, 500.0).spacing(0.275);
    let chevron = draw::width(ui, "›", font);
    let space = draw::width(ui, " ", font);
    let w = chevron + 6.0 + space + draw::width(ui, &label, font);
    let rect = Rect::from_min_size(Pos2::new(f.left, top), Vec2::new(w, 16.25));
    if ui.interact(rect, Id::unique("about-thanks"), Sense::click()).clicked() {
        app.settings_ui.panel.part.thanks = !thanks;
    }
    if thanks {
        // rotate(90deg) about the centre of the chevron's box.
        let g = draw::galley(ui, "›", font, th.fg_muted, None);
        let (gw, gh) = (g.size().x, g.size().y);
        let c = Pos2::new(f.left + chevron / 2.0, top + 8.125);
        ui.painter().add(egui::epaint::TextShape::new(Pos2::new(c.x + gh / 2.0, c.y - gw / 2.0), g, th.fg_muted).with_angle(std::f32::consts::FRAC_PI_2));
    } else {
        draw::text(ui, f.left, top, 16.25, "›", font, th.fg_muted, Align2::LEFT_TOP, None);
    }
    draw::text(ui, f.left + chevron + 6.0 + space, top, 16.25, &label, font, th.fg_muted, Align2::LEFT_TOP, None);
    if thanks {
        // Own (owner request 2026-12-04, BUGS #505): each person with their avatar, the name and the @ of their GitHub,
        // which opens the profile; then the models, a line each part.
        let font = sans(13.0, 400.0);
        for (name, user, png) in PEOPLE {
            let top = f.item(AVATAR);
            let texture = app.settings_ui.avatars.entry(user).or_insert_with(|| {
                let pixmap = tiny_skia::Pixmap::decode_png(png).ok()?;
                let image = egui::ColorImage::from_rgba_premultiplied([pixmap.width() as usize, pixmap.height() as usize], pixmap.data());
                let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
                Some(ui.ctx().load_texture(format!("thanks-{user}"), image, options))
            }).clone();
            let mut x = f.left;
            if let Some(texture) = texture {
                let [w, h] = texture.size();
                let rect = Rect::from_min_size(Pos2::new(x, top), Vec2::new(AVATAR * w as f32 / h as f32, AVATAR));
                ui.painter().image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
                x = rect.right() + 8.0;
            }
            let line = top + (AVATAR - 16.25) / 2.0;
            draw::text(ui, x, line, 16.25, name, font, th.fg, Align2::LEFT_TOP, None);
            let x = x + draw::width(ui, name, font) + 6.0;
            let handle = format!("@{user}");
            let w = draw::width(ui, &handle, font);
            let link = ui.interact(Rect::from_min_size(Pos2::new(x, line), Vec2::new(w, 16.25)), Id::unique(("about-github", user)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            draw::text(ui, x, line, 16.25, &handle, font, th.accent_text(), Align2::LEFT_TOP, None);
            if link.hovered() {
                ui.painter().hline(x..=x + w, line + 14.5, egui::Stroke::new(1.0, th.accent_text()));
            }
            if link.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://github.com/{user}")));
            }
        }
        for line in a("thanksBody").lines() {
            let top = f.item(16.25);
            draw::text(ui, f.left, top, 16.25, line, sans(13.0, 400.0), th.fg, Align2::LEFT_TOP, None);
        }
    }
    f.end();
    section(app, ui, f, Some(a("welcome")));
    let busy = app.settings_ui.panel.part.busy;
    if let Some(Out::Click) = row(app, ui, f, a("showWelcome"), Some(a("showWelcomeHint")), false, vec![Ctl::Button { text: a("showAgain"), disabled: busy }]).pop() {
        app.settings_ui.panel.part.busy = true;
        if app.store.complete_onboarding(false).is_err() {
            app.settings_ui.panel.part.busy = false;
        }
    }
    f.end();
}
