// Own (owner request 2026-11-18): the element shortcuts the settings listed as unavailable (texts.js
// `shortcuts.later.elements`), each doing what its label says, with the original's keys (settings/shortcuts.rs).
//   nextElement / previousElement                 the next / previous card in reading order (top to bottom, left to
//                                                 right) is selected and the camera goes to it
//   toggleFocus                                   the keyboard goes into the selected terminal's screen, or back out
//   raiseElement                                  the selected cards go in front of the others (node.raise)
//   nextConnectedElement / previousConnectedElement  the same walk among the card and the cards linked to it
// Own (owner request 2026-11-19, BUGS #80): the original's other canvas keys, each doing what the canvas's own control
// for it does.
//   deleteElement                                 the terminal whose screen has the keyboard, or the selection, goes
//                                                 after the question the delete control asks (a text being typed keeps
//                                                 the key)
//   connect                                       the link mode of the one selected card (its tool bar's Conectar)
//   minimap / floorOverview                       the corner's minimap / floors, shown or hidden
//   tidy                                          the selection arranged (the selection menu's Organizar)
use super::{Canvas, Frame, Scene, kind_of, links_of};
use crate::App;
use crate::settings::shortcuts::{action_of, keyboard_terminal, presses, take};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::HashMap;

pub const ACTIONS: [&str; 11] = ["nextElement", "previousElement", "toggleFocus", "raiseElement", "nextConnectedElement", "previousConnectedElement",
    "deleteElement", "connect", "minimap", "tidy", "floorOverview"];

/// Ids in reading order: by the top of their frame, then by its left.
fn reading_order(cards: &[(String, Frame)]) -> Vec<String> {
    let mut cards = cards.to_vec();
    cards.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
    cards.into_iter().map(|(id, _)| id).collect()
}

/// The card after (or before) `current` in `order`, round the end; the first (or last) when there is none.
fn step(order: &[String], current: Option<&str>, forward: bool) -> Option<String> {
    let n = order.len();
    if n == 0 {
        return None;
    }
    let at = current.and_then(|c| order.iter().position(|o| o == c));
    let i = match (at, forward) {
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
        (None, true) => 0,
        (None, false) => n - 1,
    };
    Some(order[i].clone())
}

/// The shown cards linked to `id` (a link to a member of a band or a stack counts for its holder), and `id` itself.
fn linked(links: &[(String, String, String)], members: &HashMap<String, String>, id: &str) -> Vec<String> {
    let shown = |x: &String| members.get(x).cloned().unwrap_or_else(|| x.clone());
    let mut out = vec![id.to_owned()];
    for (_, a, b) in links {
        let (a, b) = (shown(a), shown(b));
        for (here, other) in [(&a, &b), (&b, &a)] {
            if here == id && other != id && !out.contains(other) {
                out.push(other.clone());
            }
        }
    }
    out
}

impl Canvas {
    /// The presses of this frame that ask for one of these actions: done, and taken from the input so that a terminal
    /// with the keyboard does not type them.
    pub(super) fn navigate(&mut self, app: &mut App, ui: &egui::Ui, scene: &Scene, preferences: &Value, now: f64) {
        let ctx = ui.ctx();
        let held = keyboard_terminal(ctx, scene.nodes()).and_then(|n| n["id"].as_str()).map(str::to_owned);
        for (key, m) in presses(ctx) {
            let Some(action) = action_of(key, m, preferences).filter(|a| ACTIONS.contains(a)) else { continue };
            if action == "deleteElement" && held.is_none() && ctx.memory(|m| m.focused().is_some()) {
                continue;
            }
            take(ctx, key, m);
            let cards: Vec<(String, Frame)> = scene.cards.iter().map(|(n, f)| (n["id"].as_str().unwrap_or_default().to_owned(), *f)).collect();
            let current = self.selected.first().cloned();
            let goto = match action {
                "deleteElement" => {
                    match &held {
                        Some(id) => self.deleting = Some(vec![id.clone()]),
                        None => self.delete_selected(app, scene),
                    }
                    None
                }
                "connect" => {
                    // A band's bar acts for the member it shows (paint.rs `toolbar`).
                    let only = (self.selected.len() == 1).then(|| scene.node(&self.selected[0])).flatten();
                    let subject = only.map(|n| if kind_of(n) == "band" { n["content"]["band"]["selectedMemberId"].as_str().unwrap_or_default() } else { n["id"].as_str().unwrap_or_default() });
                    if let Some(sid) = subject.filter(|s| !s.is_empty()).map(str::to_owned) {
                        self.connecting = if self.connecting.as_deref() == Some(sid.as_str()) { None } else { Some(sid) };
                    }
                    None
                }
                "minimap" => {
                    self.map_open = !self.map_open;
                    None
                }
                "floorOverview" => {
                    if self.modules.on("floors") { // modules:
                        self.toggle_floors(scene, preferences, now);
                    }
                    None
                }
                "tidy" => {
                    super::menus::run(self, app, ui, scene, super::menus::Act::Arrange);
                    None
                }
                "nextElement" | "previousElement" => step(&reading_order(&cards), current.as_deref(), action == "nextElement"),
                "nextConnectedElement" | "previousConnectedElement" => {
                    let Some(current) = current else { continue };
                    let near = linked(&links_of(&scene.ws), &scene.members, &current);
                    let order: Vec<String> = reading_order(&cards).into_iter().filter(|id| near.contains(id)).collect();
                    step(&order, Some(&current), action == "nextConnectedElement").filter(|id| *id != current)
                }
                "raiseElement" => {
                    for id in self.selected.clone() {
                        let _ = app.store.change("node.raise", &scene.id, vec![json!(id)]);
                    }
                    None
                }
                _ => {
                    // toggleFocus: out of the terminal whose screen has the keyboard, or into the selected one's.
                    let held = scene.nodes().iter().filter_map(|n| n["content"]["terminal"]["id"].as_str())
                        .map(crate::terminal_view::focus_id).find(|f| ctx.memory(|m| m.has_focus(*f)));
                    match held {
                        Some(f) => ctx.memory_mut(|m| m.surrender_focus(f)),
                        None => {
                            let terminal = (self.selected.len() == 1).then(|| scene.node(&self.selected[0])).flatten()
                                .and_then(|n| n["content"]["terminal"]["id"].as_str()).map(crate::terminal_view::focus_id);
                            if let Some(f) = terminal {
                                ctx.memory_mut(|m| m.request_focus(f));
                            }
                        }
                    }
                    None
                }
            };
            if let Some(id) = goto {
                self.selected = vec![id];
                self.zoom_to_selection(scene, preferences, now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(x: f64, y: f64) -> Frame {
        Frame { x, y, width: 100.0, height: 100.0 }
    }

    #[test]
    fn the_cards_are_walked_in_reading_order_round_the_end() {
        let cards = vec![("c".into(), f(0.0, 500.0)), ("b".into(), f(400.0, 0.0)), ("a".into(), f(0.0, 0.0))];
        let order = reading_order(&cards);
        assert_eq!(order, ["a", "b", "c"]);
        assert_eq!(step(&order, None, true).as_deref(), Some("a"));
        assert_eq!(step(&order, None, false).as_deref(), Some("c"));
        assert_eq!(step(&order, Some("a"), true).as_deref(), Some("b"));
        assert_eq!(step(&order, Some("c"), true).as_deref(), Some("a"));
        assert_eq!(step(&order, Some("a"), false).as_deref(), Some("c"));
        assert_eq!(step(&[], Some("a"), true), None);
    }

    #[test]
    fn the_cards_linked_to_one_count_a_member_as_its_holder() {
        let links = vec![("l1".into(), "a".into(), "b".into()), ("l2".into(), "m".into(), "a".into()), ("l3".into(), "c".into(), "d".into())];
        let members = HashMap::from([("m".to_owned(), "band".to_owned())]);
        assert_eq!(linked(&links, &members, "a"), ["a", "b", "band"]);
        assert_eq!(linked(&links, &members, "band"), ["band", "a"]);
        assert_eq!(linked(&links, &members, "z"), ["z"]);
    }
}
