// The boxes of the shell: AppShell.jsx GroupDialog (the box of one name: a new group or folder, or its new name) and
// WorkspaceDialog.jsx (Novo Espaço de Trabalho), both of the terminal dialog's family (.ork-terminal-dialog in cards.css).
use super::TERMINAL_ICONS;
use crate::App;
use crate::dialog::{self, Head};
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Key, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::json;

/// GroupDialog: Cancel, the title and the action in the head, then the field with its name already in it and selected.
/// Answers Some(true) when the name is given, Some(false) when the box is closed.
pub fn name_box(app: &mut App, ui: &mut egui::Ui, title: &str, action: &str, label: &str, name: &mut String, fresh: &mut bool) -> Option<bool> {
    let t = app.theme;
    let id = Id::unique("ork-name-box");
    let mut answer = None;
    let placeholder = app.texts.get("newGroup");
    let closed = dialog::modal(ui, id, 420.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let ready = !name.trim().is_empty();
        let (cancel, save) = dialog::head(app, ui, id, rect, &Head { cancel: Some(app.texts.get("cancel")), title, save: Some(action), save_on: ready, danger: false, small_cancel: false, lit: (false, false) });
        // .ork-td-panel: padding 16.25 13 12.5; the field's name 18.57 high, 4.875 above the 32.5 px field.
        let top = rect.top() + 44.0 + 16.25;
        draw::text(ui, rect.left() + 13.0, top, 18.5714, label, sans(13.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        let field = Rect::from_min_size(Pos2::new(rect.left() + 13.0, top + 18.5714 + 4.875), Vec2::new(rect.width() - 26.0, 32.5));
        let focus = std::mem::take(fresh);
        let field_id = id.with("name");
        let r = dialog::field(app, ui, field_id, field, 8.125, 9.125, name, sans(11.375, 400.0), placeholder, 200, focus);
        if focus {
            dialog::select_all(ui, field_id, name);
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if cancel {
            answer = Some(false);
        } else if (save || enter) && ready {
            answer = Some(true);
        }
        44.0 + 16.25 + 18.5714 + 4.875 + 32.5 + 12.5
    });
    if closed { Some(false) } else { answer }
}

/// The colours of the swatches (TerminalDialog.jsx COLORS), and the five a new workspace starts with, one of them at each
/// opening. ponytail: only those five were observed; the original's whole palette was not.
const COLORS: [&str; 8] = ["#007AFF", "#FF3B30", "#34C759", "#FF9500", "#AF52DE", "#FF2D55", "#5AC8FA", "#FFCC00"];
const STARTING: [&str; 5] = ["#ff8a5e", "#ffd75e", "#5e9cff", "#c08aff", "#7ee07e"];

pub struct WorkspaceBox {
    name: String,
    folder: String,
    icon: String,
    color: String,
    busy: bool,
    scroll: f32,
    /// The picture chosen with the picture button (its file), and the file dialog while it is open.
    picture: Option<String>,
    picking: Option<std::sync::mpsc::Receiver<Vec<String>>>,
    /// The emoji panel of Windows is open: what its hidden field was given (the next emoji is the icon), and whether
    /// that field has held the keyboard yet.
    emoji: Option<String>,
    emoji_held: bool,
    /// Own (owner request 2026-11-20, BUGS #121): the workspace the box edits (Editar Espaço de Trabalho), and the
    /// picture it had: (its file, its icon).
    editing: Option<String>,
    kept: Option<(String, String)>,
    /// Own (owner request 2026-11-22, BUGS #138): "Executa em": the WSL distribution chosen (None: this computer), the
    /// one the edited workspace had, and the distributions installed (None while `wsl -l -q` answers, on a thread).
    wsl: Option<String>,
    stored_wsl: Option<String>,
    distros: Option<Vec<String>>,
    listing: Option<std::sync::mpsc::Receiver<Vec<String>>>,
}

/// Own (BUGS #138): the WSL distributions installed (`wsl -l -q`), listed on a thread: the boxes that offer them wait
/// for the answer without holding the window.
pub(crate) fn listing() -> Option<std::sync::mpsc::Receiver<Vec<String>>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || drop(tx.send(ork_pty::wsl::distros())));
    Some(rx)
}

impl WorkspaceBox {
    pub fn new(ui: &egui::Ui) -> Self {
        let pick = (ui.input(|i| i.time) * 1000.0) as usize ^ std::process::id() as usize;
        WorkspaceBox { name: String::new(), folder: String::new(), icon: "folder".into(), color: STARTING[pick % STARTING.len()].into(), busy: false, scroll: 0.0, picture: None, picking: None, emoji: None, emoji_held: false, editing: None, kept: None,
            wsl: None, stored_wsl: None, distros: None, listing: listing() }
    }

    /// Editar Espaço de Trabalho: the same box, with what the workspace `w` (its snapshot) has.
    pub fn edit(app: &mut App, w: &serde_json::Value) -> Self {
        let text = |k: &str| w[k].as_str().unwrap_or_default().to_owned();
        let (id, icon) = (text("id"), text("icon"));
        let kept = icon.strip_prefix("picture:").and_then(|file| {
            let dir = app.store.call("note.mediaDir", vec![json!(id)]).ok()?;
            Some((std::path::Path::new(dir.as_str()?).join(file).to_string_lossy().into_owned(), icon.clone()))
        });
        let icon = if kept.is_some() || icon.is_empty() { "folder".into() } else { icon };
        let wsl = w["wslConfig"]["distribution"].as_str().map(str::to_owned);
        WorkspaceBox { name: text("name"), folder: text("workingDirectory"), icon, color: text("color"), busy: false, scroll: 0.0, picture: kept.as_ref().map(|k| k.0.clone()), picking: None,
            emoji: None, emoji_held: false, editing: Some(id), kept, stored_wsl: wsl.clone(), wsl, distros: None, listing: listing() }
    }
}

/// WorkspaceDialog. Answers true when it is closed (made, or cancelled).
pub fn workspace(app: &mut App, ui: &mut egui::Ui, b: &mut WorkspaceBox) -> bool {
    let t = app.theme;
    let en = app.texts.english;
    let l = |pt: &'static str, english: &'static str| if en { english } else { pt };
    let id = Id::unique("ork-workspace-new");
    let (title, action) = if b.editing.is_some() { (app.texts.get("rowEdit"), l("Salvar", "Save")) } else { (l("Novo Espaço de Trabalho", "New Workspace"), l("Criar", "Create")) };
    let mut done = false;
    let mut submit = false;
    let closed = dialog::modal(ui, id, 480.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let ready = !b.name.trim().is_empty() && !b.busy;
        // The box opens with the keyboard on Cancelar (the first button), drawn as focused until a field takes it.
        let first = ui.ctx().memory(|m| m.focused().is_none());
        let (cancel, save) = dialog::head(app, ui, id, rect, &Head { cancel: Some(l("Cancelar", "Cancel")), title, save: Some(action), save_on: ready, danger: false, small_cancel: false, lit: (first, false) });
        done |= cancel;
        submit |= save;
        let x = rect.left() + 13.0;
        let w = rect.width() - 26.0;
        let name_of = |ui: &egui::Ui, y: f32, text: &str| draw::text(ui, x, y, 18.5714, text, sans(13.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        let mut y = rect.top() + 44.0 + 16.25;

        name_of(ui, y, l("Nome do Espaço de Trabalho", "Workspace Name"));
        let field = Rect::from_min_size(Pos2::new(x, y + 18.5714 + 4.875), Vec2::new(w, 32.5));
        let r = dialog::field(app, ui, id.with("name"), field, 8.125, 9.125, &mut b.name, sans(11.375, 400.0), l("Nome do espaço de trabalho", "Workspace name"), 200, false);
        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        y = field.bottom() + 16.25;

        name_of(ui, y, l("Ícone", "Icon"));
        let grid = Rect::from_min_size(Pos2::new(x, y + 18.5714), Vec2::new(w, 120.0));
        icons(app, ui, id, grid, b);
        y = grid.bottom() + 16.25;

        name_of(ui, y, l("Cor", "Colour"));
        colors(app, ui, id, Pos2::new(x, y + 18.5714), b);
        y += 18.5714 + 19.5 + 16.25;

        // .ork-td-row: "Executa em" and the select of 104 at the right. Own (owner request 2026-11-22, BUGS #138): Local
        // or a WSL distribution (the list of `wsl -l -q`); WSL cannot be taken while it is off in the settings or no
        // distribution is installed, and why is said beside "Executa em". The select widens for a long name.
        if let Some(list) = b.listing.as_ref().and_then(|rx| rx.try_recv().ok()) {
            b.distros = Some(list);
            b.listing = None;
        }
        if b.listing.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let on = app.store.state.preferences["wslEnabled"] != false;
        let mut offered = if on { b.distros.clone().unwrap_or_default() } else { vec![] };
        if let Some(d) = b.wsl.as_ref().filter(|d| on && !offered.contains(d)) {
            offered.push(d.clone()); // the edited workspace's, even when it is not installed (any more)
        }
        let mut options = vec![(l("Local", "Local").to_owned(), true)];
        if offered.is_empty() { options.push(("WSL".to_owned(), false)) } else { options.extend(offered.iter().map(|d| (format!("WSL · {d}"), true))) }
        let chosen = b.wsl.as_ref().map_or(0, |d| offered.iter().position(|o| o == d).map_or(1, |i| i + 1));
        let label = l("Executa em", "Runs in");
        draw::text(ui, x, y + 13.0 - 9.2857, 18.5714, label, sans(13.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        let sw = (draw::width(ui, &options[chosen].0, sans(13.0, 400.0)) + 2.0 * 8.125 + 6.5 + 14.0).clamp(104.0, w / 2.0);
        let select = Rect::from_min_size(Pos2::new(x + w - sw, y), Vec2::new(sw, 26.0));
        let why = if !on { Some(l("WSL desligado em Ajustes › Geral", "WSL is off in Settings › General")) } else if b.distros.as_ref().is_some_and(Vec::is_empty) && offered.is_empty() { Some(l("Nenhuma distribuição WSL instalada", "No WSL distribution installed")) } else { None };
        if let Some(why) = why {
            let at = x + draw::width(ui, label, sans(13.0, 500.0)) + 8.125;
            draw::text(ui, at, y + 13.0 - 7.7, 15.4, why, sans(11.0, 400.0), t.fg_subtle, Align2::LEFT_TOP, Some(select.left() - 8.125 - at));
        }
        if let Some(k) = super::select(app, ui, id.with("runs"), select, 6.125, t.bg_elevated, sans(13.0, 400.0), 8.125, 6.5, &options, chosen, true) {
            b.wsl = (k > 0).then(|| offered[k - 1].clone());
        }
        y += 26.0 + 16.25;

        name_of(ui, y, l("Diretório de Trabalho", "Working Directory"));
        let line = y + 18.5714;
        let browse_label = l("Procurar...", "Browse...");
        let bw = 8.125 + 11.375 + 4.875 + draw::width(ui, browse_label, sans(10.4, 500.0)) + 8.125 + 2.0;
        let browse = Rect::from_min_size(Pos2::new(x + w - bw, line), Vec2::new(bw, 29.25));
        let folder = Rect::from_min_max(Pos2::new(x, line), Pos2::new(browse.left() - 6.5, line + 29.25));
        let hint = l("ex. ~/projeto ou /home/usuario/projeto", "e.g. ~/project or /home/user/project");
        let r = dialog::field(app, ui, id.with("folder"), folder, 8.125, 9.125, &mut b.folder, mono(11.375), hint, 1024, false);
        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let br = ui.interact(browse, id.with("browse"), Sense::click());
        draw::rounded(ui, browse, 6.125, t.bg_elevated, Stroke::new(1.0, t.border));
        app.glyphs.paint(ui, "folder-open", Pos2::new(browse.left() + 9.125, browse.center().y - 5.6875), 11.375, 2.0, t.fg);
        draw::text(ui, browse.left() + 9.125 + 11.375 + 4.875, browse.center().y - 7.4286, 14.8571, browse_label, sans(10.4, 500.0), t.fg, Align2::LEFT_TOP, None);
        if br.clicked() {
            app.store.post("dialog.pickFolder", vec![crate::cards::terminal::dialog::browse_start(&b.folder, b.wsl.as_deref().filter(|_| on))]);
        }
        if let Some(Ok(picked)) = app.store.answer("dialog.pickFolder") && let Some(p) = picked.as_str().filter(|p| !p.is_empty()) {
            b.folder = crate::cards::terminal::dialog::browse_picked(p, b.wsl.as_deref().filter(|_| on));
        }
        submit &= ready;
        line + 29.25 + 26.0 - rect.top()
    });
    if submit {
        // Criar makes the workspace and opens it; a refusal leaves the box as it is and says nothing (store.call).
        // Salvar (Editar) changes the workspace edited; a refusal leaves the box as it is, with the app's notice.
        b.busy = true;
        // A picture is copied into the media folder of the workspace once it exists, and named by its icon; the one the
        // edited workspace had stays as it is.
        let kept = b.kept.as_ref().filter(|(file, _)| b.picture.as_ref() == Some(file)).map(|(_, icon)| icon.clone());
        let icon = kept.clone().unwrap_or_else(|| if b.picture.is_some() { "folder".into() } else { b.icon.clone() });
        let fields = json!({ "name": b.name.trim(), "icon": icon, "color": b.color, "workingDirectory": b.folder.trim() });
        let made = match &b.editing {
            Some(id) => app.store.change("workspace.update", id, vec![fields]).map(|_| id.clone()),
            None => {
                let mut input = fields;
                input["locationType"] = json!("local");
                input["localTmux"] = json!(false);
                app.store.call("workspace.create", vec![input]).map(|m| m["id"].as_str().unwrap_or_default().to_owned()).and_then(|id| app.store.switch_workspace(&id).map(|_| id))
            }
        };
        match made {
            Ok(id) => {
                // Own (BUGS #138): where its terminals run, from their next start.
                if b.wsl != b.stored_wsl {
                    let _ = app.store.change("workspace.setWsl", &id, vec![json!(b.wsl)]);
                }
                if kept.is_none()
                    && let Some(path) = &b.picture
                    && let Ok(copy) = app.store.call("note.importImage", vec![json!(id), json!(path)])
                    && let Some(name) = copy["path"].as_str().and_then(|p| std::path::Path::new(p).file_name()).and_then(|n| n.to_str())
                {
                    let _ = app.store.change("workspace.setIcon", &id, vec![json!(format!("picture:{name}"))]);
                }
                done = true;
            }
            _ => b.busy = false,
        }
    }
    closed || done
}

/// `.ork-td-icons`: eight to a row in a box of 120 that scrolls; first the picture and the emoji, then the glyphs.
fn icons(app: &mut App, ui: &mut egui::Ui, id: Id, grid: Rect, b: &mut WorkspaceBox) {
    let t = app.theme;
    draw::rounded(ui, grid, 8.125, t.bg, Stroke::new(1.0, t.border));
    let view = grid.shrink(1.0);
    // The content box: 6.5 of padding, an 8 px scroll bar at the right; the columns share what is left.
    let inner_w = view.width() - 13.0 - 8.0;
    let col = (inner_w - 7.0 * 4.875) / 8.0;
    let count = 2 + TERMINAL_ICONS.len();
    let rows = count.div_ceil(8) as f32;
    let content = rows * 26.0 + (rows - 1.0) * 4.875 + 13.0;
    if ui.rect_contains_pointer(view) {
        b.scroll -= ui.input(|i| i.smooth_scroll_delta.y);
    }
    let max = (content - view.height()).max(0.0);
    b.scroll = b.scroll.clamp(0.0, max);
    let clip = ui.new_child(egui::UiBuilder::new().max_rect(view));
    let mut cui = clip;
    cui.set_clip_rect(view.intersect(ui.clip_rect()));
    for i in 0..count {
        let at = Pos2::new(view.left() + 6.5 + (i % 8) as f32 * (col + 4.875), view.top() + 6.5 + (i / 8) as f32 * 30.875 - b.scroll);
        let cell = Rect::from_min_size(at, Vec2::splat(26.0));
        let r = cui.interact(cell, id.with(("icon", i)), Sense::click());
        let chosen = match i {
            0 => b.picture.is_some(),
            1 => b.picture.is_none() && is_emoji(&b.icon),
            _ => b.picture.is_none() && b.icon == TERMINAL_ICONS[i - 2],
        };
        if chosen {
            cui.painter().rect_stroke(cell, draw::radius_of(6.125), Stroke::new(1.5, t.accent), egui::StrokeKind::Outside);
            draw::fill(&cui, cell, 6.125, t.accent.gamma_multiply(0.2));
        } else if r.hovered() {
            draw::fill(&cui, cell, 6.125, t.bg_hover);
        }
        match i {
            // The picture button: a dashed square with the image glyph, or the picture chosen.
            0 => match b.picture.as_deref().and_then(|p| picture(ui.ctx(), p)) {
                Some(tex) => {
                    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                    cui.painter().add(egui::epaint::RectShape::filled(cell.shrink(3.0), draw::radius_of(4.0), Color32::WHITE).with_texture(tex.id(), uv));
                }
                None => {
                    dashed(&cui, cell.shrink(0.5), 5.5 * 26.0 / 32.0, t.fg.gamma_multiply(0.24));
                    app.glyphs.paint(&cui, "image-plus", cell.center() - Vec2::splat(11.375 / 2.0), 11.375, 2.0, t.fg_muted);
                }
            },
            // The emoji button: the one chosen, or 😀 (18 px).
            1 => {
                let shown = if is_emoji(&b.icon) { b.icon.as_str() } else { "😀" };
                draw::text(&cui, cell.center().x, cell.center().y - 9.0, 18.0, shown, sans(18.0, 400.0), Color32::WHITE, Align2::CENTER_TOP, None);
            }
            _ => {
                let glyph = super::glyph_of_icon(TERMINAL_ICONS[i - 2]).unwrap_or("terminal-window");
                app.glyphs.paint(&cui, glyph, cell.center() - Vec2::splat(6.5), 13.0, 2.0, t.fg.gamma_multiply(0.8));
            }
        }
        if r.clicked() {
            match i {
                0 => {
                    // The file dialog of the system, on a thread: the window does not wait for it.
                    let (tx, rx) = std::sync::mpsc::channel();
                    let title = if app.texts.english { "Custom image" } else { "Imagem personalizada" };
                    let options = json!({ "title": title, "properties": ["openFile"], "filters": [{ "name": title, "extensions": ["png", "jpg", "jpeg"] }] });
                    std::thread::spawn(move || drop(tx.send(crate::desktop_host::os::open_dialog(&options).unwrap_or_default())));
                    b.picking = Some(rx);
                }
                1 => {
                    b.emoji = Some(String::new());
                    b.emoji_held = false;
                    emoji_panel();
                }
                _ => {
                    b.icon = TERMINAL_ICONS[i - 2].to_owned();
                    b.picture = None;
                }
            }
        }
    }
    if let Some(picked) = b.picking.as_ref().and_then(|rx| rx.try_recv().ok()) {
        b.picking = None;
        if let Some(path) = picked.into_iter().next() {
            b.picture = Some(path);
        }
    }
    // The emoji panel types into the text field that holds the keyboard (through the IME, which egui-winit only allows
    // while a field asks for it), and closes itself after a pick when that field is a one-line one: while the box waits,
    // a hidden one-line field at the emoji button holds the keyboard; what it is given is the icon. It takes the
    // keyboard the frame after the press (egui takes it back from a field a click lands outside of); once it has lost it
    // (a press elsewhere, Escape), the box no longer waits.
    if let Some(mut typed) = b.emoji.take() {
        let field = id.with("emoji-field");
        if !b.emoji_held && !ui.input(|i| i.pointer.any_click()) {
            ui.ctx().memory_mut(|m| m.request_focus(field));
        }
        let at = Rect::from_center_size(view.min + Vec2::new(6.5 + col + 4.875 + 13.0, 6.5 + 13.0 - b.scroll), Vec2::splat(1.0));
        ui.scope(|ui| {
            ui.visuals_mut().text_cursor.stroke = Stroke::NONE;
            ui.put(at, egui::TextEdit::singleline(&mut typed).id(field).frame(egui::Frame::NONE).text_color(Color32::TRANSPARENT).desired_width(1.0));
        });
        let held = ui.ctx().memory(|m| m.has_focus(field));
        b.emoji_held |= held;
        let picked = typed.trim();
        if is_emoji(picked) {
            b.icon = picked.to_owned();
            b.picture = None;
            ui.ctx().memory_mut(|m| m.surrender_focus(field));
        } else if !(b.emoji_held && !held) {
            typed.clear(); // only an emoji is kept
            b.emoji = Some(typed);
        }
    }
    if b.picking.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    if max > 0.0 {
        // The thumb: 8 wide with a 2 px transparent border, round, the ink at 25%.
        let h = view.height() * view.height() / content;
        let top = view.top() + (view.height() - h) * b.scroll / max;
        let thumb = Rect::from_min_size(Pos2::new(view.right() - 8.0, top), Vec2::new(8.0, h)).shrink(2.0);
        draw::fill(ui, thumb, 2.0, t.fg.gamma_multiply(0.25));
    }
}

/// The dashed outline of the picture button (rect rx 5.5 of a 32 viewBox, dash 4 3), approximated on its sides.
fn dashed(ui: &egui::Ui, rect: Rect, _radius: f32, ink: Color32) {
    let k = rect.width() / 31.0;
    let (dash, gap) = (4.0 * k, 3.0 * k);
    let edges = [(rect.left_top(), rect.right_top()), (rect.right_top(), rect.right_bottom()), (rect.right_bottom(), rect.left_bottom()), (rect.left_bottom(), rect.left_top())];
    for (a, b) in edges {
        let len = a.distance(b);
        let dir = (b - a) / len;
        let mut s = 0.0;
        while s < len {
            ui.painter().line_segment([a + dir * s, a + dir * (s + dash).min(len)], Stroke::new(k, ink));
            s += dash + gap;
        }
    }
}

/// `.ork-td-colors`: eight swatches of 19.5, 6.5 apart, then the custom one; the chosen one is ringed in the accent.
fn colors(app: &mut App, ui: &egui::Ui, id: Id, at: Pos2, b: &mut WorkspaceBox) {
    let t = app.theme;
    let custom = !COLORS.iter().any(|c| c.eq_ignore_ascii_case(&b.color));
    for i in 0..=COLORS.len() {
        let cell = Rect::from_min_size(at + Vec2::new(i as f32 * 26.0, 0.0), Vec2::splat(19.5));
        let c = cell.center();
        let chosen = if i < COLORS.len() { COLORS[i].eq_ignore_ascii_case(&b.color) } else { custom };
        if chosen {
            // box-shadow: 0 0 0 2px var(--background), 0 0 0 4px var(--accent).
            ui.painter().circle_filled(c, 9.75 + 4.0, t.accent);
            ui.painter().circle_filled(c, 9.75 + 2.0, t.background);
        }
        if i < COLORS.len() {
            ui.painter().circle_filled(c, 9.75, draw::css_color(COLORS[i]).unwrap_or_default());
            ui.painter().circle_stroke(c, 9.25, Stroke::new(1.0, Color32::from_black_alpha(0x1a)));
            if ui.interact(cell, id.with(("color", i)), Sense::click()).clicked() {
                b.color = COLORS[i].to_lowercase();
            }
        } else {
            // conic-gradient(#ff3b30, #ff9500, #ffcc00, #34c759, #5ac8fa, #007aff, #af52de, #ff2d55, #ff3b30) from the top.
            // Own (owner report 2026-12-01, BUGS #453): the wheel opens a picker of any colour (it did nothing), as the
            // terminal's (BUGS #365).
            let open_id = id.with("custom-open");
            let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
            let wheel = ui.interact(cell, id.with("custom"), Sense::click());
            if wheel.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            open ^= wheel.clicked();
            if open {
                let mut color = draw::css_color(&b.color).unwrap_or(Color32::WHITE);
                let area = egui::Area::new(id.with("custom-picker")).order(egui::Order::Foreground).fixed_pos(cell.left_bottom() + Vec2::new(-120.0, 8.0))
                    .show(ui.ctx(), |ui| egui::Frame::popup(ui.style()).show(ui, |ui| egui::color_picker::color_picker_color32(ui, &mut color, egui::color_picker::Alpha::Opaque)).inner);
                if area.inner {
                    b.color = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
                }
                open &= !(area.response.clicked_elsewhere() && !wheel.clicked());
            }
            ui.data_mut(|d| d.insert_temp(open_id, open));
            let stops = ["#ff3b30", "#ff9500", "#ffcc00", "#34c759", "#5ac8fa", "#007aff", "#af52de", "#ff2d55", "#ff3b30"].map(|s| draw::css_color(s).unwrap_or_default());
            // A fan of 64 slices, each with its centre in the colour of its edge.
            let mut mesh = egui::Mesh::default();
            let at = |s: usize| {
                let f = s as f32 / 64.0;
                let seg = (f * 8.0).min(7.999);
                let a = f * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                (c + Vec2::new(a.cos(), a.sin()) * 9.75, stops[seg as usize].lerp_to_gamma(stops[seg as usize + 1], seg.fract()))
            };
            for s in 0..64 {
                let ((p0, c0), (p1, c1)) = (at(s), at(s + 1));
                let i = mesh.vertices.len() as u32;
                mesh.colored_vertex(c, c0);
                mesh.colored_vertex(p0, c0);
                mesh.colored_vertex(p1, c1);
                mesh.add_triangle(i, i + 1, i + 2);
            }
            ui.painter().add(mesh);
        }
    }
}

/// 😀 at 18 px, disabled (.45): an emoji button this app does not offer (Partituras).
pub fn emoji(ui: &egui::Ui, c: Pos2) {
    draw::text(ui, c.x, c.y - 9.0, 18.0, "😀", sans(18.0, 400.0), Color32::WHITE.gamma_multiply(0.45), Align2::CENTER_TOP, None);
}

/// An icon that is an emoji (typed by the emoji panel), not the id of a glyph.
pub fn is_emoji(icon: &str) -> bool {
    !icon.trim().is_empty() && !icon.is_ascii() && icon.encode_utf16().count() <= 64
}

/// Win+. : the emoji panel of Windows, as the original opens it. Only while this window is in front: the panel types
/// into the window in front (and a test run, off screen and inactive, never opens it over someone else's window).
/// Own (BUGS #353): Linux: no system emoji panel to open (the desktop's own, Ctrl+. in GNOME, types into the field).
#[cfg(unix)]
fn emoji_panel() {}

#[cfg(windows)]
fn emoji_panel() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LWIN, VK_OEM_PERIOD};
    let ours = crate::bridge::WINDOW.load(std::sync::atomic::Ordering::Relaxed);
    if ours == 0 || unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as isize != ours {
        return;
    }
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
    let keys = [key(VK_LWIN, false), key(VK_OEM_PERIOD, false), key(VK_OEM_PERIOD, true), key(VK_LWIN, true)];
    unsafe { SendInput(&keys, std::mem::size_of::<INPUT>() as i32) };
}

/// The picture of a workspace, a file of its media folder, as a texture (kept by the window).
pub fn workspace_picture(app: &mut App, ctx: &egui::Context, id: &str, file: &str) -> Option<egui::TextureHandle> {
    let key = Id::NULL.with(("ork-workspace-picture", id, file));
    if let Some(known) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(key)) {
        return known;
    }
    let dir = app.store.call("note.mediaDir", vec![json!(id)]).ok();
    let tex = dir.as_ref().and_then(|d| d.as_str()).and_then(|d| picture(ctx, &std::path::Path::new(d).join(file).to_string_lossy()));
    ctx.data_mut(|d| d.insert_temp(key, tex.clone()));
    tex
}

/// A picture file as a texture of at most 64 px, kept by the window per file (None when it cannot be read).
pub fn picture(ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    let key = Id::NULL.with(("ork-picture", path));
    if let Some(known) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(key)) {
        return known;
    }
    let tex = image::open(path).ok().map(|img| {
        let img = img.thumbnail(64, 64).to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        ctx.load_texture(path, egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(key, tex.clone()));
    tex
}
