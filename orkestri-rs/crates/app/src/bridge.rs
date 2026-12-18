// desktop/preload.src.cjs and main.cjs onCall/emit: the page's one call channel over the real backend (ork-desktop,
// wired with the core and the terminals in desktop_host.rs), and the desktop's events into the window.
use crate::App;
use crate::desktop_host::{self, Wiring};
use eframe::egui;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, OnceLock};

// ponytail: one wiring per process, so the window reaches it without a field of its own.
static WIRING: OnceLock<Arc<Wiring>> = OnceLock::new();
static EVENTS: OnceLock<Mutex<Receiver<(String, Value)>>> = OnceLock::new();
/// The quit question while it is open: its answer (end, "don't ask again" checked).
static QUESTION: Mutex<Option<Receiver<(bool, bool)>>> = Mutex::new(None);

/// The app window (HWND), once its first frame ran: the owner of the system's dialogs and the window the tray shows.
pub static WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Where the portal pages keep their storage: `<profile>\WebView2` of this run, as Electron keeps its Partitions in the
/// profile's userData.
pub fn webview_folder() -> std::path::PathBuf {
    WIRING.get().map(|w| w.layout.profile.join("WebView2")).unwrap_or_default()
}

/// Own (owner request 2026-11-20, BUGS #97): what a native terminal's shell is given to reach the core (pty service
/// `launch`): the core's pipe (once it is ready) and the `orkestri` command, for a terminal of an extension.
pub fn core_env() -> Vec<(String, String)> {
    let Some(w) = WIRING.get() else { return vec![] };
    let mut env = vec![("ORKESTRI_CLI".to_owned(), w.layout.cli.to_string_lossy().into_owned())];
    env.extend(w.sup.address().map(|a| ("ORKESTRI_PIPE".to_owned(), a)));
    env
}

/// Starts the backend (main.cjs up to the window) and answers the page's bridge over it.
pub fn open() -> crate::store::Bridge {
    let (w, events) = desktop_host::boot();
    let _ = WIRING.set(w.clone());
    let _ = EVENTS.set(Mutex::new(events));
    crate::coop::open(&w);
    Arc::new(move |method: &str, args: Vec<Value>, generation: Option<String>| {
        let (args, generation) = split(method, args, generation);
        // Own (BUGS #627): what names a workspace of another computer goes there.
        if let Some(answered) = crate::coop::route(method, &args, &|args| answer(&w, method, args, generation.clone())) {
            return answered;
        }
        let of = ork_desktop::contract::method(method).filter(|m| m.mutates).and_then(|_| args.first().and_then(Value::as_str).map(str::to_owned));
        let result = answer(&w, method, args, generation);
        // A note's words change no document, but who sees the workspace sees them.
        if let Some((id, c)) = of.zip(crate::coop::get()).filter(|_| result.is_ok()) { c.host.told(&id); }
        result
    })
}

/// preload.src.cjs call: a method that changes a workspace takes one argument more after its own, the generation of
/// the snapshot (`store.call('agent.assignRole', terminal, role, generation)`); it travels beside the arguments. Only an
/// exact count is split; any other goes as given and is refused by the desktop.
fn split(method: &str, mut args: Vec<Value>, generation: Option<String>) -> (Vec<Value>, Option<String>) {
    match ork_desktop::contract::method(method) {
        Some(m) if m.mutates && generation.is_none() && args.len() == m.args.len() + 1 => {
            let generation = args.pop().and_then(|g| g.as_str().map(str::to_owned));
            (args, generation)
        }
        _ => (args, generation),
    }
}

fn answer(w: &Arc<Wiring>, method: &str, args: Vec<Value>, generation: Option<String>) -> Result<Value, String> {
    match method {
        // local-agents.cjs: answered here, off the stores' thread, because it reads the preferences through them.
        "skills.sync" => w.sync_skills(),
        // Not of the contract: the page's file input (the attach tool), which the browser answers there.
        "page.pickFiles" => desktop_host::pick_files(),
        // Own (owner request 2026-11-18): the composer's clip, apart from the canvas's so neither takes the other's answer.
        "composer.pickFiles" => desktop_host::pick_files(),
        // Own (owner report 58, 2026-11-19): what the composer's `@` lists, from the same source as `orkestri list`.
        "composer.targets" => w.reachable(args.first().and_then(Value::as_str).unwrap_or("")),
        // These take a picture of a portal page, which only this (the window's) thread can: the call runs on a thread of
        // its own while this one answers the picture. Own (owner item 76): asked from another thread (Store::post), the
        // window's thread answers it, woken for it (desktop_host::until_answered).
        "portal.capture" | "portal.copyScreenshot" => {
            let (done, result) = std::sync::mpsc::channel();
            let (worker, method) = (w.clone(), method.to_owned());
            std::thread::spawn(move || drop(done.send(worker.call(&method, args, generation))));
            loop {
                if crate::webview::holds_pages() {
                    w.serve_captures();
                }
                match result.recv_timeout(std::time::Duration::from_millis(5)) {
                    Ok(answer) => break answer,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(e) => break Err(e.to_string()),
                }
            }
        }
        _ => match w.call(method, args, generation) {
            // update-ipc.cjs without an install to replace: updates are off.
            Err(e) if method == "updates.state" && e.contains("not-implemented") => {
                let package = include_str!("../../../version.json");
                let current = package.split("\"version\"").nth(1).and_then(|rest| rest.split('"').nth(1)).unwrap_or_default();
                Ok(json!({ "supported": false, "canCheck": false, "checking": false, "current": current, "download": { "kind": "idle" } }))
            }
            other => other,
        },
    }
}

/// Own (owner report 51, 2026-11-19): the pictures and the agents' portal steps asked of the window's thread, served from
/// App::logic and on the window's own wake message (desktop_host::hook_window). Measured off screen: a step served only
/// in a painted frame waited 10-25 s, egui having swallowed the repaints asked meanwhile.
/// A frame asked of the window from another thread (a notification clicked).
pub fn repaint() {
    if let Some(ctx) = WIRING.get().and_then(|w| w.ctx.get()) {
        ctx.request_repaint();
    }
}

pub fn serve_window() {
    desktop_host::hook_window();
    if let Some(w) = WIRING.get() {
        w.serve_captures();
    }
}

/// The window's side, once per frame: the context for repaints, the terminals' screens, the desktop's events to the store
/// and the modules that listen, and the end of the app (closing the window runs the quit sequence first).
pub fn pump(app: &mut App, ui: &egui::Ui) {
    let Some(w) = WIRING.get() else { return };
    let _ = w.ctx.set(ui.ctx().clone());
    w.serve_captures();
    app.store.poll();
    if app.store.busy() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
    }
    // SERVICE PLUG of the terminal pool: the screens are the service's own.
    if app.terminals.manager.is_none() {
        app.terminals.manager = w.service().map(|s| s.manager().clone());
    }
    let events: Vec<(String, Value)> = EVENTS.get().map(|rx| rx.lock().unwrap().try_iter().collect()).unwrap_or_default();
    for (name, payload) in events {
        app.store.on_event(&name, &payload);
        crate::cards::terminal::on_event(app, &name, &payload);
        crate::cards::sticky_note::on_event(app, &name, &payload);
        crate::routines::on_event(app, &name);
        crate::whats_new::on_event(app, &name, &payload);
        match name.as_str() {
            "app.onQuitting" => app.shell.quitting = true,
            // Own (owner request 2026-11-19): a notification of the desktop, kept in the app's list.
            "ork.notification" => crate::notifications::posted(app, &payload),
            // AgentsSkillsUsage.jsx: the state the core pushes replaces the one last asked for.
            "agentUsage.onState" => app.settings_ui.usage = Some((app.store.state.preferences["agentUsageEnabled"] == true, payload)),
            // UpdatesTab.jsx: the download's progress, into the state the tab shows.
            "updates.onProgress" => {
                if let Some(Ok(state)) = app.settings_ui.panel.part.answers.get_mut("updates.state") {
                    state["download"] = payload;
                }
            }
            _ => {}
        }
    }
    quit(app, ui, w);
}

/// main.cjs onClose: the preference says what closing does (end, ask first, or keep running out of sight); ending shows
/// "Encerrando processos…" while the terminals and the core end, then the window goes.
fn quit(app: &mut App, ui: &egui::Ui, w: &Arc<Wiring>) {
    let q = &w.quit;
    if q.done.load(Ordering::SeqCst) {
        if !ui.input(|i| i.viewport().close_requested()) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        return;
    }
    // The quit question answered: "Encerrar" ends, and with its box checked the question is not asked again.
    let answered = QUESTION.lock().unwrap().as_ref().and_then(|rx| rx.try_recv().ok());
    let mut said = false;
    if let Some((end, again)) = answered {
        *QUESTION.lock().unwrap() = None;
        if end && again {
            let _ = app.store.set_preferences(json!({ "confirmBeforeQuitting": false }));
        }
        said = end;
    }
    let restart = q.asked.swap(false, Ordering::SeqCst);
    let closing = ui.input(|i| i.viewport().close_requested());
    if !closing && !restart && !said {
        return;
    }
    if closing {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
    }
    if q.started.load(Ordering::SeqCst) {
        return;
    }
    let preferences = app.store.state.preferences.clone();
    let window = WINDOW.load(Ordering::Relaxed);
    let end = said || restart || match ork_desktop::system::close_action(&preferences) {
        "tray" => {
            // "Encerrar" of the tray: the window comes back to show the end, which nothing asks about.
            let w = w.clone();
            desktop_host::hide_to_tray(window, &ork_desktop::system::tray_texts(&preferences, ""), move || {
                w.quit.asked.store(true, Ordering::SeqCst);
                desktop_host::show_window(window);
                if let Some(ctx) = w.ctx.get() {
                    ctx.request_repaint();
                }
            });
            false
        }
        // Asked on a thread of its own, modal over the window, which goes on drawing under it (showMessageBox is async).
        "confirm" => {
            let mut open = QUESTION.lock().unwrap();
            if open.is_none() {
                let (tx, rx) = std::sync::mpsc::channel();
                let (question, ctx) = (ork_desktop::system::quit_question(&preferences, ""), ui.ctx().clone());
                std::thread::spawn(move || {
                    let _ = tx.send(desktop_host::confirm(&question, window));
                    ctx.request_repaint();
                });
                *open = Some(rx);
            }
            false
        }
        _ => true,
    };
    if !end {
        app.shell.quitting = false; // the shell put up the quit layer when the close was asked
        return;
    }
    q.started.store(true, Ordering::SeqCst);
    app.shell.quitting = true;
    crate::webview::keep_logins(); // Own (owner item 128): before the pages' browser ends with the app
    let w = w.clone();
    std::thread::spawn(move || w.shutdown());
}

/// Own (BUGS #450): Windows is ending the session: the quit's end starts at once (no question, no tray); with `wait`,
/// held until it is done, at most that long (the window's thread is Windows' to hold then).
#[cfg(windows)]
pub fn end_session(wait: Option<std::time::Duration>) {
    let Some(w) = WIRING.get() else { return };
    if !w.quit.started.swap(true, Ordering::SeqCst) {
        let w = w.clone();
        std::thread::spawn(move || w.shutdown());
    }
    let until = std::time::Instant::now() + wait.unwrap_or_default();
    while !w.quit.done.load(Ordering::SeqCst) && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Own (owner request 2026-11-19, BUGS #88): the store's "Reiniciar Orkestri" (an extension's update waiting for the
/// next start): the quit sequence, then the same program again (`after_exit`), as the restart of an update does.
pub fn restart(ctx: &egui::Context) {
    if let Some(w) = WIRING.get() {
        w.quit.restart.store(true, Ordering::SeqCst);
        w.quit.asked.store(true, Ordering::SeqCst);
    }
    ctx.request_repaint();
}

/// After the window has gone: the start again that installs a staged update (Electron's app.relaunch); it hands over to
/// the updater (updates.rs at_start), so the marks of the start after the last update are not passed on.
pub fn after_exit() {
    use ork_desktop::updates::{TRIED, UPDATED};
    if WIRING.get().is_some_and(|w| w.quit.restart.load(Ordering::SeqCst))
        && let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(std::env::args_os().skip(1).filter(|a| !matches!(a.to_str(), Some(TRIED | UPDATED)))).spawn();
        }
}

#[cfg(test)]
mod tests {
    use super::split;
    use serde_json::json;

    #[test]
    fn a_change_called_with_its_generation_last_has_it_split_off_as_the_preload_does() {
        let (args, generation) = split("agent.assignRole", vec![json!("t"), json!("r"), json!("w@4")], None);
        assert_eq!((args, generation), (vec![json!("t"), json!("r")], Some("w@4".to_owned())));
        // Only an exact count is split; reads and changes sent by store.change go as given.
        assert_eq!(split("agent.assignRole", vec![json!("t"), json!("r")], None), (vec![json!("t"), json!("r")], None));
        assert_eq!(split("note.read", vec![json!("w"), json!("n")], None), (vec![json!("w"), json!("n")], None));
        assert_eq!(split("node.patch", vec![json!("w"), json!("n"), json!({})], Some("w@1".into())), (vec![json!("w"), json!("n"), json!({})], Some("w@1".into())));
    }
}
