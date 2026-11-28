//! Port of desktop/system.cjs (what closing the window means, the quit question, keeping the computer awake) and of
//! desktop/window-material.cjs (the material behind the main window).
use serde_json::{json, Value};

fn english(preferences: &Value, locale: &str) -> bool {
    preferences["appLanguage"] == "en" || (preferences["appLanguage"] == "system" && locale.to_lowercase().starts_with("en") && !locale.as_bytes().get(2).is_some_and(|c| c.is_ascii_alphanumeric()))
}

/// What closing the window does: 'tray', 'confirm' or 'quit'.
pub fn close_action(preferences: &Value) -> &'static str {
    // Own (BUGS #353): no tray icon on Linux yet: closing never hides the window there.
    if preferences["closeToTray"] == true && cfg!(windows) { "tray" } else if preferences["confirmBeforeQuitting"] == true { "confirm" } else { "quit" }
}

/// The question asked before the app ends, as dialog.showMessageBox takes it. Cancel is the first button and the default.
pub fn quit_question(preferences: &Value, locale: &str) -> Value {
    let en = english(preferences, locale);
    let t = |e: &str, p: &str| if en { e.to_string() } else { p.to_string() };
    json!({ "type": "question", "noLink": true, "defaultId": 0, "cancelId": 0, "title": t("Quit Orkestri?", "Encerrar o Orkestri?"), "message": t("Quit Orkestri?", "Encerrar o Orkestri?"),
        "detail": t("Running terminals and agents will be ended.", "Os terminais e agentes em execução serão encerrados."),
        "buttons": if en { ["Cancel", "Quit"] } else { ["Cancelar", "Encerrar"] }, "checkboxLabel": t("Don't ask again", "Não perguntar novamente"), "checkboxChecked": false })
}

pub fn tray_texts(preferences: &Value, locale: &str) -> Value {
    if english(preferences, locale) { json!({ "open": "Open Orkestri", "quit": "Quit" }) } else { json!({ "open": "Abrir o Orkestri", "quit": "Encerrar" }) }
}



// The thread that holds the request keeps it: the worker of the desktop calls this.
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetThreadExecutionState(flags: u32) -> u32;
}
/// Own (BUGS #353): Linux: the session kept awake by systemd-inhibit holding a lock while asked (its process ends with
/// the request).
#[cfg(unix)]
pub fn keep_awake(on: bool) {
    static HELD: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);
    let mut held = HELD.lock().unwrap();
    if let Some(mut child) = held.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if on {
        *held = std::process::Command::new("systemd-inhibit").args(["--what=idle:sleep", "--who=Orkestri", "--why=agents at work", "sleep", "infinity"])
            .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().ok();
    }
}
/// Electron's powerSaveBlocker 'prevent-display-sleep', held by the calling thread.
#[cfg(windows)]
pub fn keep_awake(on: bool) {
    const CONTINUOUS: u32 = 0x8000_0000;
    const SYSTEM: u32 = 0x1;
    const DISPLAY: u32 = 0x2;
    unsafe { SetThreadExecutionState(if on { CONTINUOUS | SYSTEM | DISPLAY } else { CONTINUOUS }) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    fn guard(prefs: Value, working: bool) -> (Tmp, crate::Inner, Arc<Mutex<Vec<bool>>>) {
        let tmp = Tmp::new("ork-system-");
        let (mut i, _) = open(&tmp, options("a"));
        let log: Arc<Mutex<Vec<bool>>> = Default::default();
        let l = log.clone();
        i.o.keep_awake = Box::new(move |on| l.lock().unwrap().push(on));
        i.root.preferences_set(prefs).unwrap();
        if working {
            let w = create_workspace(&mut i, "");
            seed(&mut i, &w, |d| d["nodes"] = json!([{ "id": "t", "content": { "terminal": { "_0": { "id": "t", "command": "codex" } } } }]));
        }
        (tmp, i, log)
    }

    #[test]
    fn while_the_app_is_open_one_blocker_is_held_and_never_releases_it() {
        let (_t, mut i, log) = guard(json!({ "sleepPrevention": "whileAppIsOpen" }), false);
        assert!(i.sleep_apply());
        assert!(i.sleep_apply());
        assert_eq!(*log.lock().unwrap(), [true]);
        i.root.preferences_set(json!({ "sleepPrevention": "never" })).unwrap();
        assert!(!i.sleep_apply());
        assert!(!i.sleep_apply());
        assert_eq!(*log.lock().unwrap(), [true, false]);
    }

    #[test]
    fn while_agents_work_the_blocker_follows_the_agents() {
        let (_t, mut i, log) = guard(json!({ "sleepPrevention": "whileAgentsWork" }), true);
        assert!(!i.sleep_apply());
        i.o.is_running = Box::new(|_| true);
        assert!(i.sleep_apply());
        i.o.is_running = Box::new(|_| false);
        assert!(!i.sleep_apply());
        assert_eq!(*log.lock().unwrap(), [true, false]);
    }

    #[test]
    fn an_unset_or_unknown_preference_holds_nothing_and_stop_releases_what_is_held() {
        let (_t, mut i, log) = guard(json!({ "sleepPrevention": null }), true);
        i.o.is_running = Box::new(|_| true);
        assert!(!i.sleep_apply());
        i.root.preferences_set(json!({ "sleepPrevention": "always" })).unwrap();
        assert!(!i.sleep_apply());
        i.root.preferences_set(json!({ "sleepPrevention": "whileAppIsOpen" })).unwrap();
        i.sleep_apply();
        drop(i);
        assert_eq!(*log.lock().unwrap(), [true, false], "the end of the desktop releases it");
    }

    #[test]
    fn closing_hides_to_the_tray_asks_first_or_ends_the_app() {
        assert_eq!(close_action(&json!({})), "quit");
        assert_eq!(close_action(&json!({ "confirmBeforeQuitting": true })), "confirm");
        assert_eq!(close_action(&json!({ "closeToTray": true })), "tray");
        assert_eq!(close_action(&json!({ "closeToTray": true, "confirmBeforeQuitting": true })), "tray");
        assert_eq!(close_action(&json!({ "closeToTray": "yes", "confirmBeforeQuitting": 1 })), "quit");
    }

    #[test]
    fn the_quit_question_offers_cancel_first_as_the_default_and_as_the_answer_of_escape() {
        let (pt, en, sys) = (quit_question(&json!({}), "en-US"), quit_question(&json!({ "appLanguage": "en" }), "pt-BR"), quit_question(&json!({ "appLanguage": "system" }), "en-US"));
        assert_eq!([&pt["title"], &pt["buttons"], &pt["cancelId"], &pt["defaultId"]], [&json!("Encerrar o Orkestri?"), &json!(["Cancelar", "Encerrar"]), &json!(0), &json!(0)]);
        assert_eq!([&en["title"], &en["buttons"], &en["cancelId"], &en["defaultId"]], [&json!("Quit Orkestri?"), &json!(["Cancel", "Quit"]), &json!(0), &json!(0)]);
        assert_eq!(sys["title"], "Quit Orkestri?");
        assert_eq!(tray_texts(&json!({}), "en-US"), json!({ "open": "Abrir o Orkestri", "quit": "Encerrar" }));
        assert_eq!(tray_texts(&json!({ "appLanguage": "en" }), ""), json!({ "open": "Open Orkestri", "quit": "Quit" }));
    }

    #[test]
    fn the_folder_dialog_answers_the_chosen_folder_or_null_when_it_is_closed_and_opens_where_it_is_told() {
        let tmp = Tmp::new("ork-system-dialog-");
        let (mut i, _) = open(&tmp, options("a"));
        let asked: Arc<Mutex<Vec<Value>>> = Default::default();
        let answer: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec!["C:\\work\\site".into()]));
        let (a, b) = (asked.clone(), answer.clone());
        i.o.open_dialog = Box::new(move |o| { a.lock().unwrap().push(o.clone()); Ok(b.lock().unwrap().clone()) });
        assert_eq!(ok(&mut i, "dialog.pickFolder", json!(["C:\\work"])), json!("C:\\work\\site"));
        assert_eq!(asked.lock().unwrap()[0], json!({ "properties": ["openDirectory"], "defaultPath": "C:\\work" }));
        answer.lock().unwrap().clear();
        assert_eq!(ok(&mut i, "dialog.pickFolder", json!([null])), Value::Null);
        assert_eq!(asked.lock().unwrap()[1], json!({ "properties": ["openDirectory"] }));
    }

}
