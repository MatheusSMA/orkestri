// ui/src/settings/DataTab.jsx: where the data is, its backups, and the tools that copy, restore, move or delete it.
// Everything that removes or replaces data asks first (the ConfirmDialog of shell/Dialog.jsx).
use super::controls::{self, Ctl, Flow, Out, row, section};
use super::{Asking, t, tc, texts};
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};

/// What a confirmed question does.
pub enum Then {
    Restore(String),
    DeleteBackup(String),
    ClearPortals,
    DeleteAll,
}

const ERRORS: [&str; 8] = ["backup-legacy-unavailable", "backup-unsupported", "backup-damaged", "storage-target-not-empty", "storage-target-overlaps",
    "copy-mismatch", "copy-destination-exists", "copy-linked"];

/// The reason of a refusal, in the window's language, when the desktop names one this tab knows.
fn reason(app: &App, error: &str) -> String {
    ERRORS.iter().find(|code| error.contains(*code)).map_or(error.to_owned(), |code| t(app, &format!("data.errors.{code}")).to_owned())
}

/// `new Date(at).toLocaleString('pt-BR' | 'en')` of an ISO time. ponytail: shown in UTC; the local zone needs a call
/// to the system that nothing else here makes.
pub fn when(at: &str, english: bool) -> String {
    let n = |range: std::ops::Range<usize>| at.get(range).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let (year, month, day, hour, minute, second) = (n(0..4), n(5..7), n(8..10), n(11..13), n(14..16), n(17..19));
    if english {
        let h12 = if hour % 12 == 0 { 12 } else { hour % 12 };
        format!("{month}/{day}/{year}, {h12}:{minute:02}:{second:02} {}", if hour < 12 { "AM" } else { "PM" })
    } else {
        format!("{day:02}/{month:02}/{year}, {hour:02}:{minute:02}:{second:02}")
    }
}

fn refresh(app: &mut App) {
    let loaded = app.store.call("data.storageLocation", vec![]).and_then(|location| Ok((location, app.store.call("data.listBackups", vec![])?)));
    match loaded {
        Ok((location, backups)) => {
            app.settings_ui.panel.part.answers.insert("data.storageLocation", Ok(location));
            app.settings_ui.panel.part.answers.insert("data.listBackups", Ok(backups));
        }
        Err(error) => {
            app.settings_ui.panel.part.answers.insert("data.storageLocation", Err(error.clone()));
            app.settings_ui.panel.part.message = Some(reason(app, &error));
        }
    }
}

/// Runs one tool; `done` is the message shown after it.
fn run(app: &mut App, work: impl FnOnce(&mut App) -> Result<Value, String>, done: impl FnOnce(&App, &Value) -> String) {
    app.settings_ui.panel.part.asking = None;
    app.settings_ui.panel.part.message = None;
    match work(app) {
        Ok(result) => {
            let message = done(app, &result);
            app.settings_ui.panel.part.message = Some(message);
            let _ = app.store.call("data.storageLocation", vec![]).map(|l| app.settings_ui.panel.part.answers.insert("data.storageLocation", Ok(l)));
            let _ = app.store.call("data.listBackups", vec![]).map(|b| app.settings_ui.panel.part.answers.insert("data.listBackups", Ok(b)));
        }
        Err(error) => app.settings_ui.panel.part.message = Some(reason(app, &error)),
    }
}

fn ask(app: &mut App, title: &str, body: String, confirm: &str, then: Then) {
    app.settings_ui.panel.part.asking = Some(Asking { title: title.to_owned(), body, confirm: confirm.to_owned(), then });
}

pub fn tab(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let d = texts(app, "data");
    let english = app.texts.english;
    if !app.settings_ui.panel.part.answers.contains_key("data.storageLocation") {
        refresh(app);
    }
    let location = app.settings_ui.panel.part.answers.get("data.storageLocation").and_then(|a| a.as_ref().ok()).and_then(Value::as_str).unwrap_or_default().to_owned();
    let backups = app.settings_ui.panel.part.answers.get("data.listBackups").and_then(|a| a.as_ref().ok()).and_then(Value::as_array).cloned().unwrap_or_default();
    let button = |text: &'static str| Ctl::Button { text, disabled: false };
    let clicked = |outs: Vec<Out>| outs.last() == Some(&Out::Click);

    section(app, ui, f, Some(d("location")));
    if clicked(row(app, ui, f, d("locationLabel"), Some(&location).filter(|l| !l.is_empty()).map(String::as_str), false, vec![button(d("move"))])) {
        app.settings_ui.panel.part.message = None;
        app.store.post("data.moveStorage", vec![]);
    }
    // The tools that open a dialog of the system answer at a later frame: the window goes on meanwhile.
    if let Some(result) = app.store.answer("data.moveStorage") {
        run(app, |_| result, |app, moved| tc(app, "data.moved", &[moved["path"].as_str().unwrap_or_default()]));
    }
    f.end();
    section(app, ui, f, Some(d("backups")));
    let last = backups.first().map_or(d("never").to_owned(), |b| when(b["createdAt"].as_str().unwrap_or_default(), english));
    if clicked(row(app, ui, f, d("last"), Some(&last), false, vec![button(d("backupNow"))])) {
        run(app, |app| app.store.call("data.backupNow", vec![]), |_, _| d("made").to_owned());
    }
    // .ork-backups: one 11 px line per backup, its two buttons at the end, 8 below the list.
    let top = f.open();
    for (i, backup) in backups.iter().enumerate() {
        let y = top + i as f32 * 27.0;
        let at = when(backup["createdAt"].as_str().unwrap_or_default(), english);
        let path = backup["path"].as_str().unwrap_or_default().to_owned();
        let files = tc(app, "data.files", &[&backup["files"].to_string()]);
        let (restore, delete) = (d("restore"), d("delete"));
        let delete_rect = Rect::from_min_size(Pos2::new(f.right - controls::button_width(ui, delete), y), Vec2::new(controls::button_width(ui, delete), 23.0));
        let restore_rect = Rect::from_min_size(Pos2::new(delete_rect.left() - 6.0 - controls::button_width(ui, restore), y), Vec2::new(controls::button_width(ui, restore), 23.0));
        draw::text(ui, f.left, y + 3.375, 16.25, &format!("{at} · {files}"), sans(11.0, 400.0), app.theme.fg, Align2::LEFT_TOP, Some(restore_rect.left() - 6.0 - f.left));
        if controls::button(app, ui, restore_rect, restore, false, Id::unique(("backup-restore", i))) {
            ask(app, d("restoreTitle"), tc(app, "data.restoreBody", &[&at]), restore, Then::Restore(path.clone()));
        }
        if controls::button(app, ui, delete_rect, delete, false, Id::unique(("backup-delete", i))) {
            ask(app, d("deleteBackupTitle"), tc(app, "data.deleteBackupBody", &[&at]), delete, Then::DeleteBackup(path));
        }
    }
    f.y = top + (backups.len() as f32 * 27.0 - 4.0).max(0.0) + 8.0;
    if clicked(row(app, ui, f, d("export"), Some(d("exportHint")), false, vec![button(d("exportButton"))])) {
        app.settings_ui.panel.part.message = None;
        app.store.post("data.exportBackup", vec![]);
    }
    if let Some(result) = app.store.answer("data.exportBackup") {
        run(app, |_| result, |app, exported| tc(app, "data.exported", &[exported.as_str().unwrap_or_default()]));
    }
    if clicked(row(app, ui, f, d("import"), Some(d("importHint")), false, vec![button(d("importButton"))])) {
        app.settings_ui.panel.part.message = None;
        app.store.post("data.pickBackupToImport", vec![]);
    }
    if let Some(result) = app.store.answer("data.pickBackupToImport") {
        match result {
            Ok(picked) if picked.is_object() => {
                let at = when(picked["createdAt"].as_str().unwrap_or_default(), english);
                ask(app, d("restoreTitle"), tc(app, "data.restoreBody", &[&at]), d("restore"), Then::Restore(picked["path"].as_str().unwrap_or_default().to_owned()));
            }
            Ok(_) => {}
            Err(error) => app.settings_ui.panel.part.message = Some(reason(app, &error)),
        }
    }
    f.end();
    // Own (owner request 2026-11-20, BUGS #128): portals keep their logins (webview.rs).
    section(app, ui, f, Some(d("portals")));
    let keep = app.store.state.preferences["portalKeepLogin"] != false;
    if let Some(Out::Toggle(on)) = row(app, ui, f, d("keepLogin"), Some(d("keepLoginHint")), false, vec![Ctl::Switch { on: keep, disabled: false }]).pop() {
        super::set(app, json!({ "portalKeepLogin": on }));
    }
    // Own (owner request 2026-11-25, BUGS #257): where a new portal keeps its login; shared by all, a site signed in once
    // stays signed in in every portal of this profile. A portal's own menu still changes its own.
    let scope = app.store.state.preferences["portalDefaultScope"].as_str().unwrap_or("isolated").to_owned();
    let options: Vec<(String, String)> = ["global", "workspace", "isolated"].iter().map(|k| (k.to_string(), app.texts.get(&format!("portal.scope.{k}")).to_owned())).collect();
    let english = app.texts.english;
    let hint = if english { "Shared by all: sign in once and every portal of this profile is signed in. Each portal's menu changes its own." } else { "Compartilhado em todos: entre uma vez e todos os portais deste perfil ficam logados. O menu de cada portal muda o dele." };
    if let Some(Out::Pick(v)) = row(app, ui, f, if english { "Login of new portals" } else { "Login dos novos portais" }, Some(hint), false, vec![Ctl::Select { value: &scope, options, disabled: false }]).pop() {
        super::set(app, json!({ "portalDefaultScope": v }));
    }
    // Own (owner request 2026-12-08, BUGS #534): the browser new portals show the sites (their user agent), those an agent
    // opens too; the portal form starts on it and makes it the last one chosen.
    let agent = app.store.state.preferences["portalDefaultUserAgent"].as_str().unwrap_or_default().to_owned();
    let mut options: Vec<(String, String)> = vec![(String::new(), (if english { "Default (Chromium)" } else { "Padrão (Chromium)" }).to_owned())];
    options.extend(crate::cards::portal::AGENTS.iter().map(|(name, text)| (text.to_string(), name.to_string())));
    if !options.iter().any(|(v, _)| *v == agent) { options.push((agent.clone(), (if english { "Custom" } else { "Personalizado" }).to_owned())); }
    let hint = if english { "How sites see the browser of a new portal, one an agent opens included. Each portal's Edit changes its own." } else { "Como os sites veem o navegador de um portal novo, também os que um agente abre. O Editar de cada portal muda o dele." };
    if let Some(Out::Pick(v)) = row(app, ui, f, if english { "Browser of new portals" } else { "Navegador dos novos portais" }, Some(hint), false, vec![Ctl::Select { value: &agent, options, disabled: false }]).pop() {
        super::set(app, json!({ "portalDefaultUserAgent": v }));
    }
    // Own (owner request 2026-12-14, BUGS #556): the engine of new portals, while the Servo extension is on (BUGS #537).
    if crate::extensions::unlocks(app, "portalEngine") {
        let engine = app.store.state.preferences["portalDefaultEngine"].as_str().unwrap_or_default().to_owned();
        let options = vec![(String::new(), "Chromium (Edge)".to_owned()), ("servo".to_owned(), "Servo".to_owned())];
        let hint = if english { "What draws a new portal. Each portal's Edit changes its own." } else { "Quem desenha um portal novo. O Editar de cada portal muda o dele." };
        if let Some(Out::Pick(v)) = row(app, ui, f, if english { "Engine of new portals" } else { "Motor dos novos portais" }, Some(hint), false, vec![Ctl::Select { value: &engine, options, disabled: false }]).pop() {
            super::set(app, json!({ "portalDefaultEngine": v }));
        }
    }
    f.end();
    section(app, ui, f, Some(d("danger")));
    if clicked(row(app, ui, f, d("portal"), Some(d("portalHint")), false, vec![button(d("clear"))])) {
        ask(app, d("portal"), d("portalBody").to_owned(), d("clear"), Then::ClearPortals);
    }
    if clicked(row(app, ui, f, d("deleteAll"), Some(d("deleteAllHint")), false, vec![Ctl::Button { text: d("deleteAll"), disabled: false }])) {
        ask(app, d("deleteAllTitle"), d("deleteAllBody").to_owned(), d("deleteAllConfirm"), Then::DeleteAll);
    }
    f.end();
    // .ork-settings-message: 8 under the last section, 11 px.
    if let Some(message) = app.settings_ui.panel.part.message.clone() {
        f.y += 8.0 + controls::para(ui, f.left, f.y + 8.0, f.width(), 16.25, &message, sans(11.0, 400.0), app.theme.fg);
    }
}

/// The confirmation over the settings: title, body, Cancel then the red action.
pub fn confirm(app: &mut App, ui: &mut egui::Ui, window: Rect) {
    let Some(asking) = app.settings_ui.panel.part.asking.as_ref() else { return };
    let (title, body, go) = (asking.title.clone(), asking.body.clone(), asking.confirm.clone());
    let font = sans(11.4, 400.0);
    // .ork-dialog: as wide as its text, between 320 and 480.
    let width = draw::width(ui, &body, font).max(draw::width(ui, &title, sans(14.0, 600.0))).clamp(320.0, 480.0);
    let rows = controls::lines(ui, &body, font, width);
    // The 4 above the actions collapses into the 12 under the body.
    let h = 16.25 + 10.0 + rows.len() as f32 * 16.25 + 12.0 + 28.25;
    let closed = super::dialog(app, ui, window, width, h, &title, "confirm", |app, ui, content| buttons(app, ui, content, width, &body, &go));
    if closed {
        app.settings_ui.panel.part.asking = None;
    }
}

fn buttons(app: &mut App, ui: &mut egui::Ui, content: Rect, width: f32, body: &str, go: &str) {
    let th = app.theme;
    let cancel = t(app, "data.cancel");
    let font = sans(11.4, 400.0);
    controls::para(ui, content.left(), content.top() + 26.25, width, 16.25, body, font, th.fg_muted);
    let button = |text: &str, right: f32, color| {
        let w = draw::width(ui, text, sans(11.5, 400.0)) + 22.0;
        let rect = Rect::from_min_size(Pos2::new(right - w, content.bottom() - 28.25), Vec2::new(w, 28.25));
        draw::rounded(ui, rect, 8.0, th.bg_elevated, Stroke::new(1.0, th.border));
        draw::text(ui, rect.center().x, rect.top() + 6.0, 16.25, text, sans(11.5, 400.0), color, Align2::CENTER_TOP, None);
        rect
    };
    let go_rect = button(go, content.right(), th.destructive);
    let cancel_rect = button(cancel, go_rect.left() - 8.0, th.fg);
    if ui.interact(cancel_rect, Id::unique("confirm-cancel"), Sense::click()).clicked() {
        app.settings_ui.panel.part.asking = None;
    } else if ui.interact(go_rect, Id::unique("confirm-go"), Sense::click()).clicked() {
        let d = texts(app, "data");
        match app.settings_ui.panel.part.asking.take().map(|a| a.then) {
            Some(Then::Restore(path)) => run(app, |app| {
                app.store.call("data.importBackup", vec![json!(path), json!("full")])?;
                app.store.reload().map(|_| Value::Bool(true))
            }, |_, _| d("restored").to_owned()),
            Some(Then::DeleteBackup(path)) => run(app, |app| app.store.call("data.deleteBackup", vec![json!(path)]), |_, _| d("deletedBackup").to_owned()),
            Some(Then::ClearPortals) => run(app, |app| app.store.call("data.clearGlobalPortalStorage", vec![]), |_, _| d("cleared").to_owned()),
            Some(Then::DeleteAll) => run(app, |app| {
                app.store.call("data.deleteAll", vec![])?;
                app.store.reload().map(|_| Value::Bool(true))
            }, |_, _| d("deletedAll").to_owned()),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_time_is_written_as_the_page_writes_it() {
        assert_eq!(when("2026-11-18T14:03:22.123Z", false), "18/11/2026, 14:03:22");
        assert_eq!(when("2026-11-18T14:03:22.123Z", true), "11/18/2026, 2:03:22 PM");
        assert_eq!(when("2026-01-05T00:07:09Z", true), "1/5/2026, 12:07:09 AM");
    }
}
