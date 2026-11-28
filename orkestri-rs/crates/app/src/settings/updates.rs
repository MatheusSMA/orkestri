// ui/src/settings/UpdatesTab.jsx: the version running, a check against the configured feed, the download as it goes,
// and the restart that installs a downloaded release. Without a feed the check is disabled. Until `updates.state`
// answers, the tab shows nothing.
use super::controls::{self, Ctl, Flow, Out, row, section};
use super::{tc, texts};
use crate::App;
use crate::draw::sans;
use eframe::egui;
use serde_json::Value;

/// `u.status[reply.status]?.(reply) ?? reply.status`.
fn status_text(app: &App, reply: &Value) -> String {
    let status = reply["status"].as_str().unwrap_or_default();
    let arg = match status {
        "failed" => reply["message"].as_str().unwrap_or_default().to_owned(),
        _ => reply["version"].as_str().unwrap_or_default().to_owned(),
    };
    match status {
        "upToDate" | "updateFound" | "downloading" | "staged" | "busy" | "unavailable" | "unreachable" | "failed" => tc(app, &format!("updates.status.{status}"), &[&arg]),
        _ => status.to_owned(),
    }
}

pub fn tab(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let u = texts(app, "updates");
    if !app.settings_ui.panel.part.answers.contains_key("updates.state") {
        let state = app.store.call("updates.state", vec![]);
        if let Err(error) = &state {
            app.settings_ui.panel.part.message = Some(error.clone());
        }
        app.settings_ui.panel.part.answers.insert("updates.state", state);
    }
    let Some(Ok(state)) = app.settings_ui.panel.part.answers.get("updates.state").cloned() else {
        // Own (BUGS #120): a build that does not update still shows its notes.
        section(app, ui, f, Some(u("title")));
        whats_new_row(app, ui, f);
        f.end();
        return message(app, ui, f);
    };
    let download = if state["download"].is_object() { state["download"].clone() } else { serde_json::json!({ "kind": "idle" }) };
    let kind = download["kind"].as_str().unwrap_or("idle").to_owned();
    let supported = state["supported"] == true;
    let current = state["current"].as_str().unwrap_or_default().to_owned();
    section(app, ui, f, Some(u("title")));
    row(app, ui, f, u("current"), Some(if supported { u("feed") } else { u("off") }), false, vec![Ctl::Text(&current)]);
    let hint = match kind.as_str() {
        "downloading" => tc(app, "updates.download.downloading", &[download["version"].as_str().unwrap_or_default(), &download["percent"].to_string()]),
        "staged" => tc(app, "updates.download.staged", &[download["version"].as_str().unwrap_or_default()]),
        "failed" => tc(app, "updates.download.failed", &[]),
        // Own (owner request 2026-11-19): found by the "what's new" panel's check, not downloaded yet.
        "available" => tc(app, "updates.download.available", &[download["version"].as_str().unwrap_or_default()]),
        _ => String::new(),
    };
    let busy = app.settings_ui.panel.part.busy;
    let check = Ctl::Button { text: u("checkButton"), disabled: busy || state["canCheck"] != true };
    if let Some(Out::Click) = row(app, ui, f, u("check"), Some(&hint).filter(|h| !h.is_empty()).map(String::as_str), !supported, vec![check]).pop() {
        app.settings_ui.panel.part.message = Some(match app.store.call("updates.check", vec![]) {
            Ok(reply) => status_text(app, &reply),
            Err(error) => error,
        });
        app.settings_ui.panel.part.answers.remove("updates.state");
    }
    if kind == "staged" {
        let label = tc(app, "updates.ready", &[download["version"].as_str().unwrap_or_default()]);
        if let Some(Out::Click) = row(app, ui, f, &label, Some(u("readyHint")), false, vec![Ctl::Button { text: u("restart"), disabled: busy }]).pop() {
            let _ = app.store.call("updates.restartAndInstall", vec![]);
        }
    }
    whats_new_row(app, ui, f);
    f.end();
    message(app, ui, f);
}

/// Own (owner request 2026-11-19, BUGS #120): the "what's new" panel (whats_new.rs), at will: the version offered or
/// just installed, else the one running (earlier ones from there).
fn whats_new_row(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let u = texts(app, "updates");
    let version = app.whats_new.version().unwrap_or(crate::settings::about::version()).to_owned();
    let hint = app.texts.call("whatsNew.version", &[version.as_str()]);
    if let Some(Out::Click) = row(app, ui, f, u("whatsNew"), Some(&hint), false, vec![Ctl::Button { text: u("whatsNewButton"), disabled: false }]).pop() {
        crate::whats_new::open(app);
    }
}

fn message(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    if let Some(message) = app.settings_ui.panel.part.message.clone() {
        f.y += 8.0 + controls::para(ui, f.left, f.y + 8.0, f.width(), 16.25, &message, sans(11.0, 400.0), app.theme.fg);
    }
}

#[cfg(test)]
mod tests {
    use crate::texts::Texts;
    // The texts of settings/texts.js that texts.rs ports by hand.
    #[test]
    fn the_hand_ported_texts() {
        let (pt, en) = (Texts { english: false }, Texts { english: true });
        assert_eq!(pt.call("settings.updates.status.upToDate", &[]), "O Orkestri está atualizado.");
        assert_eq!(pt.call("settings.updates.download.idle", &[]), "");
        assert_eq!(pt.call("settings.updates.status.updateFound", &["1.2.0"]), "Versão 1.2.0 encontrada; baixando.");
        assert_eq!(en.call("settings.updates.status.failed", &["offline"]), "The check failed: offline");
        assert_eq!(en.call("settings.updates.download.downloading", &["1.2.0", "40"]), "Downloading 1.2.0: 40%");
        assert_eq!(pt.call("settings.data.files", &["1"]), "1 arquivo");
        assert_eq!(en.call("settings.data.files", &["3"]), "3 files");
        assert_eq!(pt.call("settings.agents.unassign", &["R", "T"]), "Retirar R de T");
    }
}
