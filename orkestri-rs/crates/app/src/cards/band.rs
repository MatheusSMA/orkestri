// ui/src/cards/BandCard.jsx and the `.ork-band*` rules of ui/styles/cards.css: several terminals kept together as one
// card (reference run-1794956064497-vela-uat-u4c, scene 872). On the left a column with the name of the band, a filter
// and one row per member (a Maestro first, as a tile); on the right the terminal of the selected member, drawn as its
// own card is. A bare card: it paints its own paper and shadow.
// Entry points: `paint`, `toolbar` (the tail of the bar of a selected band: Banda and Apagar).
// The terminal on the right is painted through `super::paint` with the member's node in the band's right part, after
// its strip (`.ork-node-header`) is drawn here: it shows once the terminal kind answers there.
// ponytail: not ported yet: a member row dragged (reorder, move to another band, out of the band) and the terminal held
// over the band shown arriving; the menu of a member row is "Remover da Banda" alone (the canvas's menu of the terminal
// is not reachable from here); "Novo Terminal…" (the box of the terminal kind) is drawn unavailable; the custom colour
// of Editar Banda is drawn and has no picker; the bar of the member before Banda is the terminal kind's.
use super::tools::{self, At, Bar, pick};
use super::{Ask, Card};
use crate::menu::Item;
use crate::{App, dialog, draw, shell};
use crate::draw::sans;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};

/// TerminalDialog.jsx COLORS: the eight colours of the reference, in its order.
const COLORS: [(u32, &str, &str); 8] = [(0x007AFF, "Azul", "Blue"), (0xFF3B30, "Vermelho", "Red"), (0x34C759, "Verde", "Green"), (0xFF9500, "Laranja", "Orange"),
    (0xAF52DE, "Roxo", "Purple"), (0xFF2D55, "Rosa", "Pink"), (0x5AC8FA, "Ciano", "Cyan"), (0xFFCC00, "Amarelo", "Yellow")];
const BAND_ICON: &str = "person.3";
/// TerminalDialog.jsx TERMINAL_ICONS keys, in their order (shell::glyph_of_icon draws them).
const TERMINAL_ICONS: [&str; 40] = ["terminal", "sparkles", "brain", "shield", "message-circle", "settings", "rectangle", "server", "globe", "hammer", "wrench", "zap", "cpu",
    "memory-stick", "laptop", "monitor", "paintbrush", "folder", "file-text", "box", "shield-check", "eye", "wand", "theater", "contact", "lightbulb", "leaf",
    "flask-conical", "graduation-cap", "book-open", "bar-chart-3", "radio", "pencil-ruler", "test-tube", "stethoscope", "music", "camera", "gamepad", "flag", ""];

/// TerminalDialog.jsx SYMBOL_GLYPHS: the glyph of an icon stored by its symbol name.
pub fn symbol_glyph(icon: &str) -> Option<&'static str> {
    const S: [(&str, &str); 38] = [("terminal", "terminal-window"), ("sparkle", "sparkle"), ("brain", "brain"), ("seal", "badge-check"), ("bubble.left.and.bubble.right", "messages-square"),
        ("gearshape", "settings"), ("rectangle.portrait", "rectangle-vertical"), ("server.rack", "server"), ("globe.americas", "globe"), ("hammer", "hammer"), ("wrench", "wrench"),
        ("bolt", "zap"), ("cpu", "cpu"), ("memorychip", "memory-stick"), ("laptopcomputer", "laptop"), ("desktopcomputer", "monitor"), ("paintbrush", "paintbrush"), ("folder", "folder"),
        ("doc.text", "file-text"), ("cube", "box"), ("shield.checkered", "shield-check"), ("eye", "eye"), ("wand.and.stars", "wand-sparkles"), ("theatermasks", "drama"),
        ("person.text.rectangle", "contact"), ("lightbulb", "lightbulb"), ("leaf", "leaf"), ("flask", "flask-conical"), ("graduationcap", "graduation-cap"), ("books.vertical", "library"),
        ("chart.bar", "chart-column"), ("antenna.radiowaves.left.and.right", "radio-tower"), ("pencil.and.ruler", "pencil-ruler"), ("testtube.2", "test-tube"), ("stethoscope", "stethoscope"),
        ("music.note", "music"), ("camera", "camera"), ("gamecontroller", "gamepad-2")];
    S.iter().find(|(k, _)| *k == icon).map(|(_, g)| *g).or((icon == "flag").then_some("flag"))
}

fn glyph_of_band(icon: &str) -> String {
    if icon.is_empty() || icon == BAND_ICON { return "users".into() }
    shell::glyph_of_icon(icon).or_else(|| symbol_glyph(icon)).unwrap_or("users").to_owned()
}

/// terminalCard.glyph: its own icon, else the one of its preset, else by the kind of agent.
pub fn terminal_glyph(app: &App, node: &Value) -> String {
    let t = &node["content"]["terminal"];
    if let Some(own) = crate::cards::terminal::chosen_icon(t) {
        return own.into(); // Own (BUGS #472)
    }
    if let Some(brand) = crate::cards::terminal::brand_of(t) {
        return brand.into();
    }
    if let Some(g) = shell::glyph_of_icon(t["icon"].as_str().unwrap_or_default()) {
        return g.to_owned();
    }
    let presets = app.store.state.preferences["agentPresets"].as_array().cloned().unwrap_or_default();
    let preset = presets.iter().find(|p| p["name"] == t["name"]).or_else(|| presets.iter().find(|p| p["command"].as_str().is_some_and(|c| !c.is_empty()) && p["command"] == t["command"]));
    if let Some(g) = preset.and_then(|p| symbol_glyph(p["icon"].as_str().unwrap_or_default())) {
        return g.to_owned();
    }
    if t["agentType"] == "codex" { "brain".into() } else { "terminal-window".into() }
}

/// terminalCard.tint: the colour of a terminal stored as #rrggbb.
fn tint(node: &Value) -> Option<Color32> {
    node["content"]["terminal"]["color"].as_str().filter(|c| c.len() == 7 && c.starts_with('#')).and_then(draw::css_color)
}

fn change(app: &mut App, workspace: &str, method: &str, args: Vec<Value>) {
    let _ = app.store.change(method, workspace, args);
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let t = app.theme;
    let z = card.zoom;
    let at = At::of(card.rect, z);
    let band = card.node["content"]["band"].clone();
    let node_id = card.node["id"].as_str().unwrap_or_default().to_owned();
    let workspace = app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id).cloned().unwrap_or_default();
    let nodes = workspace["nodes"].as_array().cloned().unwrap_or_default();
    let find = |id: &Value| nodes.iter().find(|n| n["id"] == *id && n["content"]["kind"] == "terminal").cloned();
    let members: Vec<Value> = band["memberNodeIds"].as_array().map(|ids| ids.iter().filter_map(find).collect()).unwrap_or_default();
    let selected = band["selectedMemberId"].clone();
    let current = members.iter().find(|m| m["id"] == selected).cloned();

    // .ork-band: the paper with the node's shadow (deeper when selected), corners of 8.125.
    let radius = 8.125 * z;
    let (y, blur, a) = if card.selected { (8.0, 36.0, if t.dark { 0x75 } else { 0x3d }) } else { (3.0, 18.0, if t.dark { 0x52 } else { 0x24 }) };
    tools::shadow(ui.painter(), card.rect, radius, y * z, blur * z, 0.0, Color32::from_black_alpha(a));
    let ring = t.card_rim;
    draw::rounded(ui, card.rect.expand(0.5 * z), radius + 0.5 * z, Color32::TRANSPARENT, Stroke::new(0.5 * z, ring));
    draw::fill(ui, card.rect, radius, t.bg);

    let side = band["sidebarWidth"].as_f64().unwrap_or(240.0) as f32;
    let english = app.texts.english;
    let l = |pt: &'static str, en: &'static str| if english { en } else { pt };
    // The head: the glyph of the band (it opens Editar Banda), the name, the "+".
    let edit = at.r(6.5, 3.0, 22.0, 22.0);
    let edit_label = l("Editar Banda…", "Edit Band…");
    let response = ui.interact(edit, Id::NULL.with(("band-edit", node_id.as_str())), Sense::click()).on_hover_text(edit_label);
    if response.hovered() {
        draw::fill(ui, edit, 6.125 * z, t.bg_hover);
    }
    let band_ink = band["color"].as_str().and_then(draw::css_color).unwrap_or(t.fg_muted);
    app.glyphs.paint(ui, &glyph_of_band(band["icon"].as_str().unwrap_or_default()), edit.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.0, band_ink);
    let pop = Id::NULL.with(("band-edit-box", node_id.as_str()));
    let head = at.r(0.0, 0.0, side, 28.0);
    let name_left = 6.5 + 22.0 + 4.875;
    let add = at.r(side - 4.875 - 19.5, 4.25, 19.5, 19.5);
    let np = at.p(name_left, 4.9);
    let name = band["name"].as_str().unwrap_or_default();
    let name_w = tools::text(ui, np.x, np.y, 18.2 * z, name, sans(13.0 * z, 600.0), t.fg, Align2::LEFT_TOP, Some(add.left() - 4.875 * z - np.x));
    let name_rect = Rect::from_min_size(np, Vec2::new(name_w, 18.2 * z));
    if response.clicked() || ui.interact(name_rect, Id::NULL.with(("band-name", node_id.as_str())), Sense::click()).double_clicked() {
        tools::toggle(ui, pop, head);
    }
    let add_response = ui.interact(add, Id::NULL.with(("band-add", node_id.as_str())), Sense::click()).on_hover_text(l("Adicionar Membro", "Add Member"));
    if add_response.hovered() {
        draw::fill(ui, add, 6.125 * z, t.bg_hover);
    }
    app.glyphs.paint(ui, "plus", add.center() - Vec2::splat(6.5 * z), 13.0 * z, 2.0, t.fg);
    let add_key = format!("band-add:{node_id}");
    if add_response.clicked() {
        tools::open_menu(app, &add_key, Pos2::new(add.left(), add.bottom() + 4.0));
    }

    // The filter: 25 high, 5.5 under the head and 8 in, a round of the ink at .08.
    let filter = at.r(8.0, 28.0 + 5.5, side - 16.0, 25.0);
    draw::fill(ui, filter, 12.5 * z, t.fg.gamma_multiply(0.08));
    app.glyphs.paint(ui, "search", filter.min + Vec2::new(9.1, 7.0) * z, 11.0 * z, 2.0, t.fg_muted);
    let filter_id = Id::NULL.with(("band-filter", node_id.as_str()));
    let mut wanted: String = ui.data(|d| d.get_temp(filter_id)).unwrap_or_default();
    let field = Rect::from_min_max(filter.min + Vec2::new((9.1 + 11.0 + 5.0) * z, 0.0), filter.max - Vec2::new(9.1 * z, 0.0));
    dialog::input(ui, filter_id.with("field"), field, 0.0, &mut wanted, sans(12.0 * z, 400.0), 16.8 * z, t.fg, l("Filtrar", "Filter"), t.fg_muted, 200, false);
    ui.data_mut(|d| d.insert_temp(filter_id, wanted.clone()));

    // The members: a Maestro first, as a tile; rows of 49, 1.625 apart, 4.875 in.
    let needle = wanted.trim().to_lowercase();
    let named: Vec<&Value> = members.iter().filter(|m| m["content"]["terminal"]["name"].as_str().unwrap_or_default().to_lowercase().contains(&needle)).collect();
    let leads = |m: &&Value| m["content"]["terminal"]["isManager"] == true;
    let shown: Vec<&Value> = named.iter().copied().filter(leads).chain(named.iter().copied().filter(|m| !leads(m))).collect();
    let list = Rect::from_min_max(at.p(4.875, 28.0 + 5.5 + 25.0 + 6.9), at.p(side - 4.875, card.rect.height() / z - 6.5));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list).id_salt(("band-members", node_id.as_str())));
    child.set_clip_rect(Rect::from_min_max(list.min, at.p(side, card.rect.height() / z)).intersect(ui.clip_rect()));
    let mut chosen = None;
    let mut menu_for = None;
    egui::ScrollArea::vertical().id_salt(("band-scroll", node_id.as_str())).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        // Rows placed at their unrounded css place (egui would put each allocation on the pixel grid).
        let top = ui.max_rect().top();
        let mut y = 0.0;
        for member in &shown {
            let maestro = leads(member);
            let size = if maestro { Vec2::new(114.0, 87.0) } else { Vec2::new(list.width() / z, 49.0) } * z;
            let (_, _) = ui.allocate_exact_size(Vec2::new(size.x, size.y + 1.625 * z), Sense::hover());
            let row = Rect::from_min_size(Pos2::new(list.left(), top + y), size);
            y += size.y + 1.625 * z;
            let response = ui.interact(row, Id::NULL.with(("band-row", node_id.as_str(), member["id"].as_str().unwrap_or_default())), Sense::click());
            if member["id"] == selected {
                draw::fill(ui, row, 10.0 * z, t.fg.gamma_multiply(0.1));
            }
            let ink = tint(member).unwrap_or(t.accent);
            let paper = tint(member).map_or(Color32::from_rgba_unmultiplied(30, 105, 255, 51), |c| c.gamma_multiply(if maestro { 0.22 } else { 0.2 }));
            let paper = if maestro && tint(member).is_none() { t.accent.gamma_multiply(0.22) } else { paper };
            let glyph = terminal_glyph(app, member);
            let name = member["content"]["terminal"]["name"].as_str().unwrap_or_default();
            if maestro {
                let circle = Rect::from_center_size(Pos2::new(row.center().x, row.top() + (87.0 - 54.0 - 4.875 - 15.4) / 2.0 * z + 27.0 * z), Vec2::splat(54.0 * z));
                draw::fill(ui, circle, 27.0 * z, paper);
                app.glyphs.paint(ui, &glyph, circle.center() - Vec2::splat(22.7 * z / 2.0), 22.7 * z, 2.0, ink);
                let w = draw::width(ui, name, sans(11.0 * z, 400.0)).min(row.width() - 13.0 * z);
                tools::text(ui, row.center().x - w / 2.0, circle.bottom() + 4.875 * z, 15.4 * z, name, sans(11.0 * z, 400.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 13.0 * z));
            } else {
                let circle = Rect::from_min_size(row.min + Vec2::new(13.1, 6.5) * z, Vec2::splat(36.0 * z));
                draw::fill(ui, circle, 18.0 * z, paper);
                app.glyphs.paint(ui, &glyph, circle.center() - Vec2::splat(15.1 * z / 2.0), 15.1 * z, 2.0, ink);
                let x = circle.right() + 4.875 * z;
                tools::text(ui, x, row.center().y - 9.1 * z, 18.2 * z, name, sans(13.0 * z, 600.0), t.fg, Align2::LEFT_TOP, Some(row.right() - 8.0 * z - x));
            }
            if response.clicked() && member["id"] != selected {
                chosen = Some(member["id"].clone());
            }
            if response.secondary_clicked() {
                menu_for = Some((member["id"].clone(), response.interact_pointer_pos().unwrap_or(row.center())));
            }
        }
    });
    if let Some(id) = chosen {
        change(app, card.workspace_id, "band.select", vec![node_id.clone().into(), id]);
    }
    let member_key = format!("band-member:{node_id}");
    let member_id = Id::NULL.with(("band-member-menu", node_id.as_str()));
    if let Some((id, at)) = menu_for {
        ui.data_mut(|d| d.insert_temp(member_id, id));
        tools::open_menu(app, &member_key, at);
    }
    let items = vec![Item::row(l("Remover da Banda", "Remove from the Band"), ())];
    if tools::menu(app, ui, &member_key, &items).is_some()
        && let Some(id) = ui.data(|d| d.get_temp::<Value>(member_id)) {
            change(app, card.workspace_id, "band.removeMember", vec![node_id.clone().into(), id, Value::Null]);
        }

    // The line between the list and the terminal, and the terminal of the selected member with its strip.
    ui.painter().rect_filled(at.r(side, 0.0, 1.0, card.rect.height() / z), 0.0, t.border);
    if let Some(member) = &current {
        let rect = Rect::from_min_max(at.p(side + 1.0, 0.0), card.rect.max);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width(), 28.0 * z)), egui::CornerRadius { ne: draw::radius_of(radius).ne, ..Default::default() }, t.bg_hover);
        let inner = Card { workspace_id: card.workspace_id, node: member, rect, zoom: z, selected: card.selected };
        super::paint(app, ui, &inner);
    }

    add_menu(app, ui, card, &node_id, &nodes, &add_key);
    if let Some(anchor) = tools::opened(ui, pop) {
        edit_band(app, ui, card.workspace_id, &node_id, &band, pop, anchor);
    }
}

/// The "+" of the head: Novo Terminal… and the terminals of this floor that are in no band, by name with the numbers in order.
fn add_menu(app: &mut App, ui: &mut Ui, card: &Card, node_id: &str, nodes: &[Value], key: &str) {
    let taken: Vec<&Value> = nodes.iter().filter(|n| n["content"]["kind"] == "band").flat_map(|n| n["content"]["band"]["memberNodeIds"].as_array().into_iter().flatten()).collect();
    let mut free: Vec<&Value> = nodes.iter().filter(|n| n["content"]["kind"] == "terminal" && !taken.contains(&&n["id"])).collect();
    free.sort_by(|a, b| natural(a["content"]["terminal"]["name"].as_str().unwrap_or_default(), b["content"]["terminal"]["name"].as_str().unwrap_or_default()));
    let l = |pt: &str, en: &str| if app.texts.english { en.to_owned() } else { pt.to_owned() };
    let existing: Vec<Item<Value>> = if free.is_empty() { vec![Item::not(l("Nenhum terminal neste andar para adicionar", "No terminal on this floor to add"))] }
        else { free.iter().map(|n| Item::row(n["content"]["terminal"]["name"].as_str().unwrap_or_default(), n["id"].clone())).collect() };
    let unavailable = app.texts.get("unavailable");
    let items = vec![
        Item::not(format!("{} ({unavailable})", l("Novo Terminal…", "New Terminal…"))),
        Item::sub(l("Adicionar Terminal Existente", "Add Existing Terminal"), existing).disabled(free.is_empty()),
    ];
    if let Some(id) = tools::menu(app, ui, key, &items) {
        change(app, card.workspace_id, "band.addMembers", vec![node_id.into(), json!([id]), false.into()]);
    }
}

/// localeCompare with { numeric: true, sensitivity: 'base' }: case-blind, runs of digits by their value.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let key = |s: &str| {
        let mut out: Vec<(String, u64)> = vec![];
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_ascii_digit() {
                let mut n = c.to_digit(10).unwrap() as u64;
                while let Some(d) = chars.peek().and_then(|d| d.to_digit(10)) { n = n * 10 + d as u64; chars.next(); }
                out.push((String::new(), n));
            } else {
                out.push((c.to_lowercase().collect(), 0));
            }
        }
        out
    };
    key(a).cmp(&key(b))
}

/// "Editar Banda…": under the head, 360 wide, 9.75 in and apart: the name (kept on Enter and when the box closes), the
/// icons (the band's own first) and the colours ("none" first); an icon or a colour is stored when pressed.
fn edit_band(app: &mut App, ui: &mut Ui, workspace: &str, node: &str, band: &Value, pop: Id, anchor: Rect) {
    let t = app.theme;
    let rect = Rect::from_min_size(Pos2::new(anchor.left().round(), (anchor.bottom() + 4.0).round()), Vec2::new(360.0, 2.0 + 19.5 + 22.75 + 120.0 + 19.5 + 2.0 * 9.75));
    let name_id = pop.with("name");
    let mut name: String = ui.data(|d| d.get_temp(name_id)).unwrap_or_else(|| band["name"].as_str().unwrap_or_default().to_owned());
    let icon = band["icon"].as_str().filter(|i| !i.is_empty()).unwrap_or(BAND_ICON).to_owned();
    let colour = band["color"].as_str().map(str::to_uppercase);
    let english = app.texts.english;
    let out = tools::floating(app, ui, pop, rect, anchor, |app, ui, r| {
        let mut out: Option<Value> = None;
        let mut close = false;
        let left = r.left() + 1.0 + 9.75;
        let width = r.width() - 2.0 - 19.5;
        let field = Rect::from_min_size(Pos2::new(left, r.top() + 1.0 + 9.75), Vec2::new(width, 22.75));
        let field_id = pop.with("field");
        let focused = ui.ctx().memory(|m| m.has_focus(field_id));
        draw::rounded(ui, field, 6.125, Color32::TRANSPARENT, Stroke::new(1.0, if focused { t.accent } else { t.border }));
        let first = ui.data(|d| d.get_temp::<String>(name_id)).is_none();
        let response = dialog::input(ui, field_id, field, 8.125, &mut name, sans(9.75, 400.0), 16.25, t.fg, if english { "Name" } else { "Nome" }, t.fg_muted, 200, first);
        if first { dialog::select_all(ui, field_id, &name) }
        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        // The icons: 8 columns, buttons of 26 in the ink at .8; the chosen one on the accent at .15, ringed in it.
        let icons = Rect::from_min_size(Pos2::new(left, field.bottom() + 9.75), Vec2::new(width, 120.0));
        draw::rounded(ui, icons, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, t.border));
        let column = (width - 2.0 - 13.0 - 7.0 * 4.875) / 8.0;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(icons.shrink(1.0)));
        child.set_clip_rect(icons.shrink(1.0));
        egui::ScrollArea::vertical().id_salt(pop.with("icons")).auto_shrink([false, false]).show(&mut child, |ui| {
            let all: Vec<&str> = std::iter::once(BAND_ICON).chain(TERMINAL_ICONS.iter().copied().filter(|i| !i.is_empty())).collect();
            let rows = all.len().div_ceil(8);
            let (area, _) = ui.allocate_exact_size(Vec2::new(icons.width() - 2.0, 13.0 + rows as f32 * 26.0 + (rows - 1) as f32 * 4.875), Sense::hover());
            for (i, id) in all.iter().enumerate() {
                let b = Rect::from_min_size(area.min + Vec2::new(6.5 + (i % 8) as f32 * (column + 4.875), 6.5 + (i / 8) as f32 * 30.875), Vec2::splat(26.0));
                let response = ui.interact(b, pop.with(("icon", i)), Sense::click()).on_hover_text(*id);
                if *id == icon {
                    draw::rounded(ui, b.expand(0.75), 6.875, t.accent.gamma_multiply(0.15), Stroke::new(1.5, t.accent));
                } else if response.hovered() {
                    draw::fill(ui, b, 6.125, t.bg_hover);
                }
                app.glyphs.paint(ui, &glyph_of_band(id), b.center() - Vec2::splat(6.5), 13.0, 2.0, t.fg.gamma_multiply(0.8));
                if response.clicked() {
                    out = Some(json!({ "icon": id }));
                }
            }
        });
        // The colours: 19.5 rounds 6.5 apart; "none" crossed by a red line; the chosen one ringed by the accent.
        let y = icons.bottom() + 9.75;
        let chosen_ring = |ui: &Ui, b: Rect| {
            draw::rounded(ui, b.expand(3.0), 12.75, Color32::TRANSPARENT, Stroke::new(2.0, t.accent));
        };
        let none = Rect::from_min_size(Pos2::new(left, y), Vec2::splat(19.5));
        draw::rounded(ui, none, 9.75, Color32::TRANSPARENT, Stroke::new(1.0, Color32::from_black_alpha(0x1a)));
        let painter = ui.painter().with_clip_rect(none.shrink(1.0));
        painter.line_segment([none.left_bottom(), none.right_top()], Stroke::new(2.0, Color32::from_rgb(0xff, 0x3b, 0x30)));
        if colour.is_none() { chosen_ring(ui, none) }
        if ui.interact(none, pop.with("none"), Sense::click()).on_hover_text(if english { "None" } else { "Nenhuma" }).clicked() {
            out = Some(json!({ "color": null }));
        }
        for (i, (value, pt, en)) in COLORS.iter().enumerate() {
            let b = none.translate(Vec2::new((i + 1) as f32 * 26.0, 0.0));
            let hex = format!("#{value:06X}");
            draw::rounded(ui, b, 9.75, draw::css_color(&hex).unwrap_or_default(), Stroke::new(1.0, Color32::from_black_alpha(0x1a)));
            if colour.as_deref() == Some(hex.as_str()) { chosen_ring(ui, b) }
            if ui.interact(b, pop.with(("colour", i)), Sense::click()).on_hover_text(if english { *en } else { *pt }).clicked() {
                out = Some(json!({ "color": hex }));
            }
        }
        // The custom colour: a conic of the eight colours of the reference (the picker of the page is not here).
        let custom = none.translate(Vec2::new(9.0 * 26.0, 0.0));
        let stops = [0xff3b30u32, 0xff9500, 0xffcc00, 0x34c759, 0x5ac8fa, 0x007aff, 0xaf52de, 0xff2d55];
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(custom.center(), Color32::WHITE.gamma_multiply(0.0));
        for k in 0..=48 {
            let a = (k as f32 / 48.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let c = stops[(k * 8 / 48) % 8];
            mesh.colored_vertex(custom.center() + Vec2::new(a.cos(), a.sin()) * 9.75, Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8));
            if k > 0 { mesh.add_triangle(0, k as u32, k as u32 + 1) }
        }
        mesh.vertices[0].color = Color32::from_rgb(0xff, 0x9f, 0x60);
        ui.painter().add(mesh);
        if colour.as_ref().is_some_and(|c| !COLORS.iter().any(|(v, _, _)| format!("#{v:06X}") == *c)) { chosen_ring(ui, custom) }
        (out, close)
    });
    ui.data_mut(|d| d.insert_temp(name_id, name.clone()));
    let closed = out.is_none() || out.as_ref().is_some_and(|(_, c)| *c);
    if let Some((Some(patch), _)) = &out {
        let _ = app.store.change("band.update", workspace, vec![node.into(), patch.clone()]);
    }
    if closed {
        tools::close(ui, pop);
        ui.data_mut(|d| d.remove::<String>(name_id));
        let next = name.trim();
        if !next.is_empty() && Some(next) != band["name"].as_str() {
            let _ = app.store.change("band.update", workspace, vec![node.into(), json!({ "name": next })]);
        }
    }
}

/// BandToolbar's tail: Banda (Editar Banda…, Novo Terminal…, Dissolver Banda) and Apagar, after the bar of the member
/// it shows (the terminal kind's, not here yet).
pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    tools::pill(app, ui, slot, |app, ui, bar| tail(app, ui, card, bar));
}

fn tail(app: &mut App, ui: &mut Ui, card: &Card, bar: &mut Bar) -> Option<Ask> {
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let key = format!("band-bar:{node}");
    if let Some(r) = bar.tool(app, ui, "users", pick(app, "Banda", "Band"), false, false).filter(|r| r.clicked()) {
        tools::open_menu(app, &key, Pos2::new(r.rect.left().round(), (r.rect.bottom() + 6.0).round()));
    }
    bar.separator(app, ui);
    let ask = bar.trash(app, ui, pick(app, "Apagar", "Delete")).filter(|r| r.clicked()).map(|_| Ask::Delete);
    if bar.paint {
        let l = |pt: &str, en: &str| if app.texts.english { en.to_owned() } else { pt.to_owned() };
        let unavailable = app.texts.get("unavailable");
        let items = vec![
            Item::row(l("Editar Banda…", "Edit Band…"), 0).icon("pencil"),
            Item::not(format!("{} ({unavailable})", l("Novo Terminal…", "New Terminal…"))).icon("plus"),
            Item::row(l("Dissolver Banda", "Dissolve Band"), 2).icon("ungroup"),
        ];
        match tools::menu(app, ui, &key, &items) {
            Some(0) => {
                let head = Rect::from_min_size(card.rect.min, Vec2::new(card.node["content"]["band"]["sidebarWidth"].as_f64().unwrap_or(240.0) as f32, 28.0) * card.zoom);
                tools::toggle(ui, Id::NULL.with(("band-edit-box", node.as_str())), head);
            }
            Some(_) => change(app, card.workspace_id, "band.dissolve", vec![node.clone().into()]),
            None => {}
        }
    }
    ask
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_terminals_are_listed_by_name_with_the_numbers_in_order() {
        let mut names = vec!["Solto 10", "solto 9", "Codex", "Solto 2"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["Codex", "Solto 2", "solto 9", "Solto 10"]);
    }

    #[test]
    fn the_glyph_of_a_band() {
        assert_eq!(glyph_of_band(""), "users");
        assert_eq!(glyph_of_band("person.3"), "users");
        assert_eq!(glyph_of_band("brain"), "brain");
        assert_eq!(glyph_of_band("terminal"), "terminal-window");
        assert_eq!(glyph_of_band("graduationcap"), "graduation-cap");
    }
}
