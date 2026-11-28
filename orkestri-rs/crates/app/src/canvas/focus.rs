// Own (owner request 2026-11-19, BUGS #84): the canvas's bars over a card in focus mode (crate::focus).
use crate::App;
use eframe::egui::{self, Rect};

/// The tool bar and the card's own bar, laid out in `rect` as over the canvas, for `card` (the selected one meanwhile;
/// the selection is kept); in the simple view (`simple`) the card's bar alone. Answers whether they asked for what only
/// the canvas shows (a tool armed, the link mode, the question before deleting, a form): focus mode then ends so that it
/// is seen. The simple view shows none of them: there it is dropped.
pub(crate) fn bars(app: &mut App, ui: &mut egui::Ui, rect: Rect, card: &str, simple: bool) -> bool {
    let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"].as_str() == app.active_id()).cloned() else { return false };
    let mut c = std::mem::take(&mut app.canvas);
    let scene = c.scene(&ws, rect);
    let kept = std::mem::replace(&mut c.selected, vec![card.to_owned()]);
    let before = (c.tool, c.connecting.clone(), c.deleting.clone(), c.form.is_some());
    let mut covered = vec![];
    if !simple {
        c.toolbar(app, ui, &scene, &mut covered);
    }
    c.contextual(app, ui, &scene, &mut covered);
    let asked = (c.tool, c.connecting.clone(), c.deleting.clone(), c.form.is_some()) != before;
    if asked && simple {
        (c.tool, c.connecting, c.deleting) = (before.0, before.1, before.2);
        c.form = None;
    }
    c.selected = kept;
    app.canvas = c;
    asked
}
