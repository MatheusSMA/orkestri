// Own (owner request 2026-11-18): `ORK_GALLERY=1` (or `=light`) replaces the app's screen with every token and component
// of the kit (ui/mod.rs) and their states, in the theme the switch at the top right picks, so a person or an agent sees the
// system at once. Captions are the kit's names (a developer screen); the components show the app's own texts.
use super::*;
use crate::cards::{Link, Toolbar};
use crate::store::Notice;
use eframe::egui::{Align2, Ui};

pub fn on() -> bool {
    std::env::var_os("ORK_GALLERY").is_some()
}

fn caption(ui: &Ui, t: &Theme, x: f32, y: f32, s: &str) {
    text(ui, x, y, type_::TAG.1, s, type_::TAG.0, t.fg_muted, Align2::LEFT_TOP, None);
}

fn colours(t: &Theme) -> [(&'static str, Color32); 32] {
    let [r, g, b] = t.glass_rgb;
    [
        ("background", t.background), ("canvas_bg", t.canvas_bg), ("grid_line", t.grid_line), ("bg", t.bg),
        ("bg_elevated", t.bg_elevated), ("bg_hover", t.bg_hover), ("bg_active", t.bg_active), ("paper", t.paper),
        ("fg", t.fg), ("fg_muted", t.fg_muted), ("fg_subtle", t.fg_subtle), ("border", t.border),
        ("border_strong", t.border_strong), ("accent", t.accent), ("accent_soft", t.accent_soft), ("destructive", t.destructive),
        ("warning", t.warning), ("success", t.success), ("sidebar_bg", t.sidebar_bg), ("sidebar_fg", t.sidebar_fg),
        ("sidebar_hover", t.sidebar_hover), ("sidebar_active", t.sidebar_active), ("sidebar_border", t.sidebar_border), ("rope", t.rope),
        ("terminal_paper", t.terminal_paper), ("note_paper", t.note_paper), ("note_ink", t.note_ink), ("glass_rgb", Color32::from_rgb(r, g, b)),
        ("glass_highlight", t.glass_highlight), ("icon", t.icon), ("icon_soft", t.icon_soft), ("icon_softer", t.icon_softer),
    ]
}

const TYPES: [(&str, (Font, f32)); 25] = [
    ("HEADING", type_::HEADING), ("SHEET_TITLE", type_::SHEET_TITLE), ("SHEET_CANCEL", type_::SHEET_CANCEL),
    ("SHEET_ACTION", type_::SHEET_ACTION), ("TITLE", type_::TITLE), ("BODY", type_::BODY), ("BODY_MEDIUM", type_::BODY_MEDIUM),
    ("BODY_STRONG", type_::BODY_STRONG), ("LABEL", type_::LABEL), ("LABEL_MEDIUM", type_::LABEL_MEDIUM), ("UI", type_::UI),
    ("UI_MEDIUM", type_::UI_MEDIUM), ("BUTTON", type_::BUTTON), ("BUTTON_PLAIN", type_::BUTTON_PLAIN), ("SMALL", type_::SMALL),
    ("SMALL_MEDIUM", type_::SMALL_MEDIUM), ("SETTINGS_BUTTON", type_::SETTINGS_BUTTON), ("SECTION", type_::SECTION),
    ("SIDEBAR_HEADING", type_::SIDEBAR_HEADING), ("COMPACT", type_::COMPACT), ("TAG", type_::TAG), ("COUNT", type_::COUNT),
    ("MICRO", type_::MICRO), ("MONO", type_::MONO), ("MONO_NUMBER", type_::MONO_NUMBER),
];

/// Draws the gallery over the whole window. Call it after `settings::follow` (it sets the theme itself).
pub fn show(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let dark_id = Id::unique("ork-gallery-dark");
    let dark = ctx.data(|d| d.get_temp::<bool>(dark_id)).unwrap_or_else(|| std::env::var("ORK_GALLERY").as_deref() != Ok("light"));
    app.theme = if dark { DARK } else { LIGHT };
    // The notice stands in the middle of the main area: the whole window with the sidebar closed.
    app.shell.open = false;
    let t = app.theme;
    let x = app.texts;
    let win = ui.max_rect();
    fill(ui, win, 0.0, t.background);

    // ---- head: title and the theme switch
    text(ui, 16.0, 12.0, type_::TITLE.1, "Orkestri design system", type_::TITLE.0, t.fg, Align2::LEFT_TOP, None);
    caption(ui, &t, 220.0, 15.0, "crates/app/src/ui  ·  DESIGN.md  ·  ORK_GALLERY=1 | light");
    let sw = Rect::from_min_size(Pos2::new(win.right() - 16.0 - 38.0, 11.0), Vec2::new(38.0, 22.0));
    let mode = x.get(if dark { "settings.general.appearances.dark" } else { "settings.general.appearances.light" });
    text(ui, sw.left() - 8.0, 13.0, type_::BODY.1, mode, type_::BODY.0, t.fg, Align2::RIGHT_TOP, None);
    if let Out::Toggle(on) = switch(app, ui, sw, dark, false, Id::unique("ork-gallery-theme")) {
        ctx.data_mut(|d| d.insert_temp(dark_id, on));
        ctx.request_repaint();
    }

    // ---- notice (centre, drawn by the shell) and toast (foot), both live
    if app.store.state.notice.is_none() {
        app.store.state.notice = Some(Notice { code: "failed", detail: "(notice)".into() });
    }
    toast(app, ui, x.get("attachmentCopied"));

    // ---- spacing (left band)
    caption(ui, &t, 16.0, 46.0, "space::  HAIR XXS XS S M L XL XXL X3 X4 X5  (×0.8125 scale)");
    let steps = [space::HAIR, space::XXS, space::XS, space::S, space::M, space::L, space::XL, space::XXL, space::X3, space::X4, space::X5];
    for (i, s) in steps.iter().enumerate() {
        fill(ui, Rect::from_min_size(Pos2::new(16.0 + i as f32 * 36.0, 98.0 - s), Vec2::splat(*s)), 0.0, t.accent_soft);
    }
    // ---- icons (right band)
    caption(ui, &t, 880.0, 46.0, "glyph: icon::TOOL 16.25 · MENU 13 · SMALL 11.375, stroke 2  ·  own_icon");
    let mut gx = 880.0;
    for (size, names) in [(icon::TOOL, ["terminal-window", "scroll", "folder", "git-branch"]), (icon::MENU, ["pencil", "copy", "trash-2", "chevron-right"]), (icon::SMALL, ["x", "plus", "search", "settings-2"])] {
        for n in names {
            glyph(app, ui, n, Pos2::new(gx, 82.0 - size / 2.0), size, t.icon);
            gx += size + 7.0;
        }
        gx += 8.0;
    }
    for n in ["sliders", "terminal", "keyboard", "info"] {
        own_icon(app, ui, n, Pos2::new(gx, 74.0), 16.0, t.fg_muted);
        gx += 22.0;
    }

    // ---- colours
    caption(ui, &t, 16.0, 108.0, "app.theme.*");
    for (i, (name, c)) in colours(&t).into_iter().enumerate() {
        let (cx, cy) = (16.0 + (i % 8) as f32 * 156.0, 124.0 + (i / 8) as f32 * 32.0);
        let swatch = Rect::from_min_size(Pos2::new(cx, cy), Vec2::splat(26.0));
        rounded(ui, swatch, radius::FIELD, c, egui::Stroke::new(1.0, t.border));
        text(ui, cx + 32.0, cy - 1.0, type_::SMALL.1, name, type_::SMALL.0, t.fg, Align2::LEFT_TOP, None);
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        caption(ui, &t, cx + 32.0, cy + 13.0, &format!("#{r:02x}{g:02x}{b:02x}{a:02x}"));
    }

    // ---- column 1: type, radii, elevations, opacity
    let mut y = 262.0;
    caption(ui, &t, 16.0, y, "type_::*  (font, line)");
    y += 18.0;
    let (big, rest) = TYPES.split_at(10);
    for (half, list) in [big, rest].into_iter().enumerate() {
        let mut ty = y;
        for (name, (font, line)) in list {
            let cx = 16.0 + half as f32 * 200.0;
            caption(ui, &t, cx, ty + (line - 14.0) / 2.0, name);
            let sample = if *name == "SECTION" || *name == "SIDEBAR_HEADING" { "ÁREAS 01" } else { "Orkestri" };
            text(ui, cx + 100.0, ty, *line, sample, *font, t.fg, Align2::LEFT_TOP, None);
            ty += line + 3.0;
        }
    }
    let mut y = 584.0;
    caption(ui, &t, 16.0, y, "radius::  2 · 4 · 4.125 · 6 · 6.125 · 7 · 8 · 8.125 · 9 · 9.75 · 10 · 12.125 · 13");
    y += 18.0;
    for (i, r) in [radius::CHECK, radius::SMALL, radius::MENU_ROW, radius::FIELD, radius::MENU, radius::SEGMENT, radius::BUTTON, radius::NODE, radius::TABS, radius::TOAST, radius::DIALOG, radius::SHEET, radius::TOOL].iter().enumerate() {
        rounded(ui, Rect::from_min_size(Pos2::new(16.0 + i as f32 * 29.5, y), Vec2::splat(26.0)), *r, t.bg, egui::Stroke::new(1.0, t.border_strong));
    }
    y += 38.0;
    caption(ui, &t, 16.0, y, "elevation::  GLASS FLOATING node raised SHEET KNOB SEGMENT LIFTED");
    y += 22.0;
    let layers: [&[elevation::Layer]; 8] = [&elevation::GLASS, &elevation::FLOATING, &elevation::node(&t), &elevation::raised(&t), &elevation::SHEET, &elevation::KNOB, &elevation::SEGMENT, &elevation::LIFTED];
    for (i, l) in layers.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(16.0 + i as f32 * 48.0, y), Vec2::new(34.0, 30.0));
        if i == 0 {
            glass(ui, r, &t);
        } else {
            shadow(ui, r, radius::MENU, l);
            rounded(ui, r, radius::MENU, t.bg, egui::Stroke::new(1.0, t.border));
        }
    }
    y += 50.0;
    caption(ui, &t, 16.0, y, "opacity::  1 · SELECT_DISABLED .7 · MENU_OFF .5 · DISABLED .45 · UNAVAILABLE .35");
    y += 18.0;
    for (i, a) in [1.0, opacity::SELECT_DISABLED, opacity::MENU_OFF, opacity::DISABLED, opacity::UNAVAILABLE].iter().enumerate() {
        let cx = 16.0 + i as f32 * 60.0;
        fill(ui, Rect::from_min_size(Pos2::new(cx, y), Vec2::new(26.0, 26.0)), radius::FIELD, t.accent.gamma_multiply(*a));
        text(ui, cx + 32.0, y + 4.0, type_::UI.1, "Aa", type_::UI.0, t.fg.gamma_multiply(*a), Align2::LEFT_TOP, None);
    }

    // ---- column 2: glass bar, buttons, sheet, tabs, tags, list
    let left = 420.0;
    let mut y = 262.0;
    caption(ui, &t, left, y, "pill / Bar: tool · pressed · unavailable · separator · group · text_tool · link_tools (badge)");
    let links = [Link { id: "a".into(), title: "Claude".into(), glyph: "terminal-window".into() }, Link { id: "b".into(), title: "Codex".into(), glyph: "terminal-window".into() }];
    let mut slot = Toolbar { top_centre: Pos2::new(left + 200.0, y + 20.0), connecting: false, links: vec![], rect: None, asked: None };
    pill(app, ui, &mut slot, |app, ui, bar| {
        let x = app.texts;
        bar.tool(app, ui, "terminal-window", x.get("addTerminal"), false, false);
        bar.tool(app, ui, "scroll", x.get("addNote"), true, false);
        bar.tool(app, ui, "paperclip", x.get("attach"), false, true);
        bar.separator(app, ui);
        bar.group(true);
        bar.tool(app, ui, "copy", x.get("menuDuplicate"), false, false);
        bar.tool(app, ui, "trash-2", x.get("delete"), false, false);
        bar.group(false);
        bar.text_tool(app, ui, "Aa", "font");
        bar.separator(app, ui);
        bar.link_tools(app, ui, "ork-gallery", &links, false)
    });
    y += 60.0;
    caption(ui, &t, left, y, "button: Primary · Primary off · Secondary · Danger  ·  settings_button · off");
    y += 18.0;
    let mut bx = left;
    for (label, kind, on) in [(x.get("create"), Kind::Primary, true), (x.get("create"), Kind::Primary, false), (x.get("cancel"), Kind::Secondary, true), (x.get("delete"), Kind::Danger, true)] {
        let size = button_size(ui, label, kind);
        button(app, ui, Id::unique(("ork-gallery-button", bx as i32)), Rect::from_min_size(Pos2::new(bx, y), size), label, kind, on);
        bx += size.x + 8.0;
    }
    for (label, off) in [(x.get("rename"), false), (x.get("rename"), true)] {
        let w = crate::settings::controls::button_width(ui, label);
        settings_button(app, ui, Rect::from_min_size(Pos2::new(bx, y + 2.5), Vec2::new(w, 23.0)), label, off, Id::unique(("ork-gallery-sb", bx as i32)));
        bx += w + 8.0;
    }
    y += 38.0;
    caption(ui, &t, left, y, "icon_button: icon · char · disabled  ·  glass control (sidebar toggle)");
    y += 18.0;
    for (i, (face, off)) in [(Face::Icon("plus", 11.0), false), (Face::Char("✎"), false), (Face::Icon("x", 11.0), true)].into_iter().enumerate() {
        icon_button(app, ui, Rect::from_min_size(Pos2::new(left + i as f32 * 34.0, y), Vec2::splat(28.0)), face, off, "", Id::unique(("ork-gallery-ib", i)));
    }
    let toggle = Rect::from_min_size(Pos2::new(left + 120.0, y - 2.0), Vec2::splat(32.5));
    glass(ui, toggle, &t);
    tool(app, ui, toggle.shrink(space::XXS), Some("menu"), x.get("openSidebar"), false, false);
    y += 40.0;
    caption(ui, &t, left, y, "paper + head + tabs + field (focused) + button  ·  head danger");
    y += 18.0;
    let sheet = Rect::from_min_size(Pos2::new(left, y), Vec2::new(400.0, 136.0));
    paper(ui, sheet, t.bg);
    head(app, ui, Id::unique("ork-gallery-head"), sheet, &Head { cancel: Some(x.get("cancel")), title: x.get("rename"), save: Some(x.get("save")), save_on: true, danger: false, small_cancel: false, lit: (false, false) });
    let tab_id = Id::unique("ork-gallery-tabs");
    let chosen = ctx.data(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0);
    let labels = [x.get("settings.general.tabs.system"), x.get("settings.general.tabs.canvas"), x.get("settings.general.tabs.git")];
    if let Some(i) = tabs(app, ui, tab_id, Rect::from_min_size(Pos2::new(sheet.left() + 16.0, sheet.top() + 54.0), Vec2::new(368.0, 29.0)), &labels, chosen) {
        ctx.data_mut(|d| d.insert_temp(tab_id, i));
    }
    let field_id = Id::unique("ork-gallery-field");
    let mut name = ctx.data(|d| d.get_temp::<String>(field_id)).unwrap_or_else(|| "Orkestri".into());
    field(app, ui, field_id, Rect::from_min_size(Pos2::new(sheet.left() + 16.0, sheet.top() + 93.0), Vec2::new(300.0, 28.0)), radius::FIELD, 8.0, &mut name, type_::BODY.0, x.get("filter"), 60, true);
    ctx.data_mut(|d| d.insert_temp(field_id, name));
    let label = x.get("save");
    let size = button_size(ui, label, Kind::Primary);
    button(app, ui, Id::unique("ork-gallery-save"), Rect::from_min_size(Pos2::new(sheet.right() - 16.0 - size.x, sheet.top() + 94.0), size), label, Kind::Primary, true);
    y += 148.0;
    let danger = Rect::from_min_size(Pos2::new(left, y), Vec2::new(400.0, 44.0));
    paper(ui, danger, t.bg);
    head(app, ui, Id::unique("ork-gallery-danger"), danger, &Head { cancel: Some(x.get("cancel")), title: x.get("deleteFileTitle"), save: Some(x.get("delete")), save_on: true, danger: true, small_cancel: false, lit: (false, false) });
    y += 54.0;
    caption(ui, &t, left, y, "subtabs · paint_tag (badge) · list_item");
    y += 16.0;
    let mut flow = Flow::new(left, left + 190.0, y);
    let sub_id = Id::unique("ork-gallery-sub");
    let sub = ctx.data(|d| d.get_temp::<&'static str>(sub_id)).unwrap_or("system");
    let subs = [("system", labels[0]), ("canvas", labels[1]), ("git", labels[2])];
    if let Some(s) = subtabs(app, ui, &mut flow, &subs, sub, "ork-gallery-sub") {
        ctx.data_mut(|d| d.insert_temp(sub_id, s));
    }
    let line = Rect::from_min_size(Pos2::new(left + 200.0, y - 9.0), Vec2::new(200.0, li_height(18.2, 0.0)));
    list_item(app, ui, line);
    text(ui, line.left() + 9.0, line.center().y - 9.1, 18.2, x.get("newWorkspace"), type_::BODY.0, t.fg, Align2::LEFT_TOP, None);
    paint_tag(app, ui, left, y + 32.0, x.get("unavailable"));

    // ---- column 3: a settings section, choices, fields, menu, floating box
    let left = 860.0;
    let right = win.right() - 16.0;
    let mut f = Flow::new(left, right, 262.0);
    section(app, ui, &mut f, Some(x.get("settings.general.appearance")));
    let p = |k: &str| x.get(k);
    let options = vec![("grid".to_owned(), p("settings.general.backgrounds.grid").to_owned()), ("plain".to_owned(), p("settings.general.backgrounds.plain").to_owned())];
    row(app, ui, &mut f, p("settings.general.pointerCursors"), Some(p("settings.general.cameraMovementHint")), false, vec![Ctl::Switch { on: true, disabled: false }]);
    row(app, ui, &mut f, p("settings.general.background"), None, false, vec![Ctl::Select { value: "grid", options: options.clone(), disabled: false }]);
    row(app, ui, &mut f, p("settings.general.confirmQuit"), None, true, vec![Ctl::Switch { on: false, disabled: true }]);
    let mut y = f.y + 14.0;
    caption(ui, &t, left, y, "switch on · off · off+on disabled  ·  checkbox  ·  native_checkbox");
    y += 18.0;
    let mut cx = left;
    for (i, (on, off)) in [(true, false), (false, false), (true, true), (false, true)].into_iter().enumerate() {
        switch(app, ui, Rect::from_min_size(Pos2::new(cx, y), Vec2::new(38.0, 22.0)), on, off, Id::unique(("ork-gallery-sw", i)));
        cx += 44.0;
    }
    cx += 6.0;
    for (i, (on, off)) in [(true, false), (false, false), (true, true)].into_iter().enumerate() {
        checkbox(app, ui, Rect::from_min_size(Pos2::new(cx, y + 3.0), Vec2::splat(16.0)), on, off, Id::unique(("ork-gallery-cb", i)));
        cx += 24.0;
    }
    cx += 6.0;
    for (i, (mut on, enabled)) in [(true, true), (false, true), (true, false)].into_iter().enumerate() {
        let at = Pos2::new(cx, y + 4.5);
        native_checkbox(&t, ui, Id::unique(("ork-gallery-nc", i)), at, Rect::from_min_size(at, Vec2::splat(13.0)), &mut on, enabled);
        cx += 21.0;
    }
    y += 36.0;
    caption(ui, &t, left, y, "select · disabled  ·  stepper  ·  settings_input (placeholder)");
    y += 18.0;
    let sw = crate::settings::controls::select_width(ui, &options);
    select(app, ui, Rect::from_min_size(Pos2::new(left, y), Vec2::new(sw, 26.0)), "grid", &options, false, Id::unique("ork-gallery-select"));
    select(app, ui, Rect::from_min_size(Pos2::new(left + sw + 8.0, y), Vec2::new(sw, 26.0)), "plain", &options, true, Id::unique("ork-gallery-select-off"));
    let step_id = Id::unique("ork-gallery-step");
    let value = ctx.data(|d| d.get_temp::<f64>(step_id)).unwrap_or(13.0);
    let s = Step::new(value, "px").limits(1.0, 8.0, 24.0);
    if let Out::Set(v) = stepper(app, ui, Rect::from_min_size(Pos2::new(left + 2.0 * sw + 16.0, y), Vec2::new(2.0 + 48.0 + 44.0 + 8.0, 26.0)), &s, step_id) {
        ctx.data_mut(|d| d.insert_temp(step_id, v));
    }
    y += 34.0;
    let input_id = Id::unique("ork-gallery-input");
    let mut typed = ctx.data(|d| d.get_temp::<String>(input_id)).unwrap_or_default();
    settings_input(app, ui, Rect::from_min_size(Pos2::new(left, y), Vec2::new(right - left, 26.0)), &mut typed, x.get("filter"), input_id, 80);
    ctx.data_mut(|d| d.insert_temp(input_id, typed));
    y += 40.0;
    caption(ui, &t, left, y, "menu (row lit = keyboard focus · disabled · danger · sub)  ·  floating");
    y += 18.0;
    if !app.editors.menus.contains_key("ork-gallery") {
        open_menu(app, "ork-gallery", Pos2::new(left - 2.0, y));
    }
    let items = vec![
        Item::row(x.get("rename"), 0).icon("pencil"),
        Item::row(x.get("menuDuplicate"), 1).icon("copy"),
        Item::row(x.get("paste"), 2).icon("clipboard-paste").disabled(true),
        Item::separator(),
        Item::sub(x.get("folderMoveTo"), vec![Item::row(x.get("newGroup"), 3)]),
        Item::row(x.get("delete"), 4).icon("trash-2").danger(),
    ];
    menu(app, ui, "ork-gallery", &items);
    let opener = Rect::from_min_size(Pos2::new(left + 170.0, y), Vec2::splat(26.0));
    let pop = Rect::from_min_size(Pos2::new(left + 170.0, y + 34.0), Vec2::new(208.0, 72.0));
    tool(app, ui, opener, Some("link"), x.get("connections"), true, false);
    floating(app, ui, Id::unique("ork-gallery-floating"), pop, opener, |app, ui, r| {
        let t = app.theme;
        text(ui, r.left() + 10.0, r.top() + 8.0, type_::BODY_STRONG.1, x.get("connections"), type_::BODY_STRONG.0, t.fg, Align2::LEFT_TOP, None);
        glyph(app, ui, "terminal-window", Pos2::new(r.left() + 13.0, r.top() + 41.0), icon::MENU, t.fg_muted);
        text(ui, r.left() + 32.0, r.top() + 39.0, type_::LABEL_MEDIUM.1, "Claude", type_::LABEL_MEDIUM.0, t.fg, Align2::LEFT_TOP, None);
    });
}
