// Own (owner request 2026-11-18): the design system of the app, extracted from what the screens already draw (no new
// look). One entry point per token and component, each the function the ported screens use; DESIGN.md says when to use
// which, and `ORK_GALLERY=1` shows them all (gallery.rs). Build a new screen from these, never from raw numbers.
#![allow(dead_code, unused_imports)]
pub mod gallery;

use crate::App;
use crate::draw;
use eframe::egui::{self, Color32, Id, Pos2, Rect, Vec2};

// ---- tokens ---------------------------------------------------------------------------------------------------------

/// Colours: `app.theme` (tokens.css, dark and light). Read the field, never a literal; `theme::DARK` / `theme::LIGHT`.
pub use crate::theme::{DARK, LIGHT, Theme};
/// `.ork-backdrop` under a modal box.
pub use crate::dialog::BACKDROP;
/// The border of the settings' fields and selects, one colour in both themes.
pub use crate::settings::controls::FIELD_BORDER;

/// The type scale: (font, CSS line height) of every text the app draws, by how often it is used. Geist (sans) or
/// Cascadia Mono; draw with `draw::text(ui, x, top, line, text, font, color, anchor, max_width)`.
pub mod type_ {
    use crate::draw::{Font, mono, sans};
    /// The empty-state title.
    pub const HEADING: (Font, f32) = (sans(18.0, 600.0), 25.2);
    /// The title of a sheet's head (`.ork-terminal-dialog header`).
    pub const SHEET_TITLE: (Font, f32) = (sans(17.0, 600.0), 21.25);
    /// A sheet head's Cancel (17/500) and action (15/500).
    pub const SHEET_CANCEL: (Font, f32) = (sans(17.0, 500.0), 24.2857);
    pub const SHEET_ACTION: (Font, f32) = (sans(15.0, 500.0), 21.4286);
    /// A dialog's title (ConfirmDialog h2, the settings boxes).
    pub const TITLE: (Font, f32) = (sans(14.0, 600.0), 19.6);
    /// The body text: rows, notices, paragraphs, settings labels (the page's `font: 13px/1.4`). 72 uses.
    pub const BODY: (Font, f32) = (sans(13.0, 400.0), 18.2);
    /// Tabs, names that lead a row.
    pub const BODY_MEDIUM: (Font, f32) = (sans(13.0, 500.0), 18.2);
    /// A popover's heading ("Conexões").
    pub const BODY_STRONG: (Font, f32) = (sans(13.0, 600.0), 18.2);
    /// Labels of cards and sheets (12 px).
    pub const LABEL: (Font, f32) = (sans(12.0, 400.0), 16.8);
    pub const LABEL_MEDIUM: (Font, f32) = (sans(12.0, 500.0), 16.8);
    /// The canvas chrome (×0.8125 scale): menu rows, toast, card titles.
    pub const UI: (Font, f32) = (sans(11.375, 400.0), 16.25);
    pub const UI_MEDIUM: (Font, f32) = (sans(11.375, 500.0), 16.25);
    /// `.ork-primary` and the buttons of a confirm box.
    pub const BUTTON: (Font, f32) = (sans(11.5, 500.0), 16.1);
    pub const BUTTON_PLAIN: (Font, f32) = (sans(11.5, 400.0), 16.1);
    /// Hints, counts, foot texts. 59 uses.
    pub const SMALL: (Font, f32) = (sans(11.0, 400.0), 15.4);
    pub const SMALL_MEDIUM: (Font, f32) = (sans(11.0, 500.0), 15.4);
    /// `.ork-settings-button`.
    pub const SETTINGS_BUTTON: (Font, f32) = (sans(11.0, 600.0), 16.25);
    /// A settings section's h3: write it upper case.
    pub const SECTION: (Font, f32) = (sans(11.0, 500.0).spacing(0.275), 16.25);
    /// The sidebar's h2 ("ÁREAS DE TRABALHO"): upper case.
    pub const SIDEBAR_HEADING: (Font, f32) = (sans(11.0, 600.0).spacing(0.275), 15.4);
    /// The small buttons of a sheet (Procurar, Descobrir).
    pub const COMPACT: (Font, f32) = (sans(10.4, 500.0), 14.8571);
    /// `.ork-unavailable-tag` and small notes.
    pub const TAG: (Font, f32) = (sans(10.0, 400.0), 14.0);
    /// The count in a badge (links of a card).
    pub const COUNT: (Font, f32) = (sans(10.0, 700.0), 15.0);
    /// A terminal card's title.
    pub const MICRO: (Font, f32) = (sans(9.75, 400.0), 13.0);
    /// Code, paths, ids. 23 uses.
    pub const MONO: (Font, f32) = (mono(11.0), 15.4);
    /// Numbers of a stepper or the zoom.
    pub const MONO_NUMBER: (Font, f32) = (mono(12.0), 16.8);
}

/// Spacing. Two scales: the canvas chrome and the sidebar were measured at ×0.8125 of a 4 px grid (steps of 1.625),
/// the settings and boxes at whole px. Use the scale of the surface you build on.
pub mod space {
    pub const HAIR: f32 = 1.625;
    pub const XXS: f32 = 3.25;
    pub const XS: f32 = 4.875;
    pub const S: f32 = 6.5;
    pub const M: f32 = 8.125;
    pub const L: f32 = 9.75;
    pub const XL: f32 = 13.0;
    pub const XXL: f32 = 16.25;
    pub const X3: f32 = 19.5;
    pub const X4: f32 = 26.0;
    pub const X5: f32 = 32.5;
}

/// Corner radii, by surface.
pub mod radius {
    /// A native check box.
    pub const CHECK: f32 = 2.0;
    /// `.ork-checkbox`, the lit row of a native select's list.
    pub const SMALL: f32 = 4.0;
    /// The lit row of a menu.
    pub const MENU_ROW: f32 = 4.125;
    /// Settings fields, selects, steppers, settings buttons, icon buttons.
    pub const FIELD: f32 = 6.0;
    /// Menus, floating boxes, sidebar rows, small chrome buttons.
    pub const MENU: f32 = 6.125;
    /// The chosen segment of a pill of tabs.
    pub const SEGMENT: f32 = 7.0;
    /// `.ork-primary`, settings lists, the sub-tab bar.
    pub const BUTTON: f32 = 8.0;
    /// Cards (`--radius-node`), the buttons of a sheet's head.
    pub const NODE: f32 = 8.125;
    /// The pill of tabs of a sheet.
    pub const TABS: f32 = 9.0;
    pub const TOAST: f32 = 9.75;
    /// ConfirmDialog, the notice, the settings boxes (`--radius`).
    pub const DIALOG: f32 = 10.0;
    /// The paper of a sheet.
    pub const SHEET: f32 = 12.125;
    /// A round 26 px tool. Pills and glass take height / 2.
    pub const TOOL: f32 = 13.0;
}

/// Shadows: CSS box-shadow layers `0 dy blur spread #000000{alpha}`, painted by `shadow` outside the box.
pub mod elevation {
    use crate::theme::Theme;
    #[derive(Clone, Copy)]
    pub struct Layer {
        pub dy: f32,
        pub blur: f32,
        pub spread: f32,
        pub alpha: u8,
    }
    const fn l(dy: f32, blur: f32, spread: f32, alpha: u8) -> Layer {
        Layer { dy, blur, spread, alpha }
    }
    /// `.ork-glass` (draw::glass paints it itself).
    pub const GLASS: [Layer; 2] = [l(0.5, 1.5, 0.0, 0x1a), l(6.0, 20.0, 0.0, 0x14)];
    /// Menus, floating boxes, the toast, the link pill.
    pub const FLOATING: [Layer; 2] = [l(4.0, 6.0, -1.0, 0x1a), l(2.0, 4.0, -2.0, 0x1a)];
    /// The paper of a sheet.
    pub const SHEET: [Layer; 1] = [l(25.0, 50.0, -12.0, 0x40)];
    /// A switch's knob.
    pub const KNOB: [Layer; 1] = [l(1.0, 3.0, 0.0, 0x4d)];
    /// The chosen segment of a pill of tabs.
    pub const SEGMENT: [Layer; 1] = [l(1.0, 2.0, 0.0, 0x1f)];
    /// A card lifted while it is dragged.
    pub const LIFTED: [Layer; 1] = [l(20.0, 60.0, 0.0, 0x26)];
    /// `--shadow-node`: a card, the notice.
    pub fn node(t: &Theme) -> [Layer; 1] {
        [l(3.0, 18.0, 0.0, if t.dark { 0x52 } else { 0x24 })]
    }
    /// `--shadow-node-selected`: a selected card, ConfirmDialog, the settings boxes.
    pub fn raised(t: &Theme) -> [Layer; 1] {
        [l(8.0, 36.0, 0.0, if t.dark { 0x75 } else { 0x3d })]
    }
}

/// Paints the layers of an elevation under a rounded box (before the box). A negative spread is the box shrunk by it.
pub fn shadow(ui: &egui::Ui, rect: Rect, radius: f32, layers: &[elevation::Layer]) {
    for l in layers {
        draw::outer_shadow(ui, rect.expand(l.spread), (radius + l.spread).max(0.0), l.dy, l.blur, l.alpha);
    }
}

/// Opacity rules.
pub mod opacity {
    /// `button:disabled` (shell.css): every disabled control, its whole paint (`faded`).
    pub const DISABLED: f32 = 0.45;
    /// A menu row that cannot be chosen; a sheet head's action while it cannot be pressed.
    pub const MENU_OFF: f32 = 0.5;
    /// The glyph of a tool that is not available (it also says "(Indisponível)" in its tooltip).
    pub const UNAVAILABLE: f32 = 0.35;
    /// A disabled native select (the UA's `select:disabled`).
    pub const SELECT_DISABLED: f32 = 0.7;
}
/// A Ui painting at `opacity::DISABLED` when `disabled`: paint a whole control through it.
pub use crate::settings::controls::{dimmed, faded};

/// Motion.
pub mod motion {
    /// `--duration`: hover paper of tools and rows, a switch's knob. egui: `animate_bool_with_time_and_easing(id, on, DURATION, ease)`.
    pub const DURATION: f32 = 0.15;
    /// `--ease`: cubic-bezier(.4, 0, .2, 1); `bezier` for any other CSS curve.
    pub use crate::shell::{bezier, ease};
    /// How long a toast stays, in seconds.
    pub const TOAST: f64 = 4.0;
    /// A critically damped spring (the canvas tilt; the sidebar slide uses the same shape at rate 21.3 in shell/slide.rs).
    pub use crate::canvas::tilt::spring;
}

/// Icons: Lucide glyphs (`glyph.rs`, ui/src/icons.jsx `Glyph`), stroke 2, at one of these sizes.
pub mod icon {
    /// In a 26 px tool.
    pub const TOOL: f32 = 16.25;
    /// In a menu row, a sidebar row, a pill.
    pub const MENU: f32 = 13.0;
    /// Small chrome buttons (19.5), close crosses, list rows.
    pub const SMALL: f32 = 11.375;
    pub const STROKE: f32 = 2.0;
}

/// Paints Lucide glyph `name` with its top-left at `at` (snapped as Chromium snaps an svg).
pub fn glyph(app: &mut App, ui: &egui::Ui, name: &str, at: Pos2, size: f32, color: Color32) {
    app.glyphs.paint(ui, name, at, size, icon::STROKE, color);
}
/// The settings' own icons (icons.jsx `Icon`: 16 px viewBox, stroke 1.3): only where the page used them.
pub use crate::settings::icon as own_icon;

// ---- components -----------------------------------------------------------------------------------------------------

/// Text in a CSS line box (`draw::text`), its width, and wrapped paragraphs (left or centred). Answer widths / heights.
pub use crate::dialog::{centred, lines, wrap};
pub use crate::draw::{Font, galley, mono, sans, text, width};
/// Surfaces: a filled / bordered rounded box, and `.ork-glass`, the floating pill of the canvas.
pub use crate::draw::{fill, glass, rounded};

/// The round 26 px tool of a glass control (hover paper, accent when pressed, faded when unavailable); `Bar` lays tools,
/// separators and groups out in a row; `pill` is the contextual bar of a card.
pub use crate::cards::tools::{Bar, TOOL, pill, tool};

/// `.ork-icon-button` (28 px, settings) with an own icon or a character.
pub use crate::settings::controls::{Face, icon_button};

/// The three button kinds of the house.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// `.ork-primary`: the accent, white 11.5/500 text, radius 8, 26.1 tall. One per screen.
    Primary,
    /// The neutral button of a box (Cancelar): the elevated paper, a border, 28.1 tall.
    Secondary,
    /// The same with the destructive ink (Apagar, Remover).
    Danger,
}

/// The size of a button of `kind` around `label`.
pub fn button_size(ui: &egui::Ui, label: &str, kind: Kind) -> Vec2 {
    let font = if kind == Kind::Primary { type_::BUTTON.0 } else { type_::BUTTON_PLAIN.0 };
    let w = draw::width(ui, label, font);
    if kind == Kind::Primary { Vec2::new(w + 20.0, 26.1) } else { Vec2::new(w + 22.0, 28.1) }
}

/// A button of `kind` in `rect` (`button_size`); `on` false draws it at half ink and takes no press.
pub fn button(app: &App, ui: &egui::Ui, id: Id, rect: Rect, label: &str, kind: Kind, on: bool) -> egui::Response {
    let t = app.theme;
    match kind {
        Kind::Primary => crate::dialog::button(ui, id, rect, radius::BUTTON, t.accent, None, label, type_::BUTTON.0, Color32::WHITE, on),
        Kind::Secondary | Kind::Danger => {
            let ink = if kind == Kind::Danger { t.destructive } else { t.fg };
            crate::dialog::button(ui, id, rect, radius::BUTTON, t.bg_elevated, Some(t.border), label, type_::BUTTON_PLAIN.0, ink, on)
        }
    }
}
/// The generic button under those (any paper, border, font), and the settings' 23 px bordered button.
pub use crate::dialog::button as plain_button;
pub use crate::settings::controls::button as settings_button;

/// The context menu (`.ork-menu`): `Item::row/sub/not/separator`, `.icon/.disabled/.danger`; kept by key in
/// `app.editors.menus` with `open_menu` / `menu`, or held by the caller as a `Menu`.
pub use crate::cards::tools::{menu, open_menu};
pub use crate::menu::{Item, Menu, Outcome};

/// Boxes: `modal` (the backdrop and the box in the middle; Escape and the backdrop close it), `paper` (a sheet's paper
/// and shadow), `head` (a sheet's Cancel / title / action), `confirm` (ConfirmDialog), `ring` (the focus ring of the
/// button that has the keyboard as a box opens).
pub use crate::dialog::{Head, confirm, head, modal, paper, ring};

/// Segmented tabs: `tabs` the equal pill of a sheet, `subtabs` the centred second row of the settings.
pub use crate::dialog::tabs;
pub use crate::settings::controls::subtabs;

/// Fields: `field` (a bordered one-line field of a box), `input` (the bare engine under it), `settings_input` /
/// `textarea` (the settings' 26 px field and its 8-row mono area), `focused`, `select_all`.
pub use crate::dialog::{field, focused, input, select_all};
pub use crate::settings::controls::{input as settings_input, textarea};

/// Choices: `switch` (`.ork-switch`, 38 × 22), `checkbox` (`.ork-checkbox`, 16 px), `native_checkbox` (13 px, a
/// browser check box), `select` (`.ork-select`, a native select), `stepper` (− number +, the number dragged sideways).
pub use crate::cards::number_drag::number_drag;
pub use crate::dialog::checkbox as native_checkbox;
pub use crate::settings::controls::{Out, Step, checkbox, select, stepper, switch};

/// The settings' page: `Flow` (the column), `section` (a titled block), `row` (a label, a hint and controls `Ctl`),
/// `note`, `list_item` / `li_height` (a bordered list line), `paint_tag` / `tag_width` (the "Indisponível" badge).
pub use crate::settings::controls::{Ctl, Flow, li_height, list_item, note, paint_tag, row, section, tag_width};

/// Floating boxes on the page (`.ork-floating`): `floating` draws one, `toggle` / `opened` / `close` keep it open.
pub use crate::cards::tools::{close, floating, opened, toggle};

/// A short message at the foot of the window for 4 s. A refused action shows the notice by itself (`app.store`).
pub use crate::shell::toast;

/// Something is loading: Lucide's loader arc ("M21 12a9 9 0 1 1-6.219-8.56", 288° of a circle of 9 in a 24 box) in a box
/// of `size` around `centre`, turning once a second (Quitting.jsx's spinner). Own (owner request 2026-11-19, BUGS #70):
/// lifted from shell/quitting.rs for the store.
pub fn spinner(ui: &egui::Ui, centre: Pos2, size: f32, ink: Color32) {
    let turn = (ui.input(|i| i.time) % 1.0) as f32 * std::f32::consts::TAU;
    let points = (0..=48).map(|i| centre + Vec2::angled(turn + i as f32 / 48.0 * 288f32.to_radians()) * size * 9.0 / 24.0).collect();
    ui.painter().add(egui::Shape::line(points, egui::Stroke::new(2.0 * size / 24.0, ink)));
    ui.ctx().request_repaint();
}
