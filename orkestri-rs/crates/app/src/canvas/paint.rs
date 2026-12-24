// What Canvas.jsx renders, in the order the page stacks it: the grid, the links under the cards, the cards (`.ork-node`
// of ui/styles/canvas.css and cards.css), the selection marks, the groups, the boxes of the gestures; over them the tool
// bar, the contextual bar, the floors, the minimap, the corner; then the menus, the pill of a link and the questions.
use super::{Canvas, Frame, GRID, Gesture, HANDLE, MenuOf, RESIZE, Scene, bare, flight, handled, id_of, kind_of, links_of, menus, minimap, resize_area, rope};
use crate::App;
use crate::cards::{self, tools};
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, UiBuilder, Vec2, epaint::CubicBezierShape};
use serde_json::{Value, json};
use std::collections::HashSet;

/// The height of a card's header strip, the handle that moves it (cards.css per kind; `.ork-node-header` 28).
pub fn header_height(kind: &str) -> f64 {
    match kind {
        "fileTree" => 35.0,
        _ => 28.0,
    }
}

/// The tools of the bar, in its order: (kind, glyph, label key). Glyph "" is the text tool's "Aa".
const TOOLS: [(&str, &str, &str); 11] = [("terminal", "terminal-window", "addTerminal"), ("stickyNote", "scroll", "addNote"), ("attach", "paperclip", "attach"), ("fileTree", "folder", "fileTree"),
    ("portal", "globe", "portal"), ("textBlock", "", "text"), ("draw", "pencil", "draw"),
    // Own (owner request 2026-11-24, BUGS #194, #201, #221): the list cards (Tarefas, Checklist, Calendário) in one menu,
    // each a module; the mobile device (BUGS #198) in Código's.
    ("lists", "square-kanban", "modules.lists"),
    ("code", "code-xml", "modules.code"),
    ("imageFlow", "image", "modules.imageFlow"), // Own (BUGS #196)
    ("design", "pencil-ruler", "modules.design")]; // Own (BUGS #202). Own (owner request 2026-11-30, BUGS #428): Esboço's tools are the pencil's now

/// The tools of the bar that open a menu of cards: their kinds.
fn group(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "lists" => Some(&["tasks", "checklist", "calendar"]),
        "code" => Some(&["git", "apiClient", "device", "bot", "appWindow"]), // Own (BUGS #250): the bot is Código's too; BUGS #311: a program's window
        _ => None,
    }
}

pub(crate) fn group_glyph(kind: &str) -> &'static str {
    match kind {
        "tasks" | "checklist" | "calendar" | "uptime" => cards::lists::glyph(kind),
        "device" => "smartphone",
        "bot" => "messages-square",
        "appWindow" => "monitor",
        _ => cards::code::glyph(kind),
    }
}

/// modules: whether the tool of `kind` is in the bar (the draw tool is the drawing module's, a menu's when one of its
/// cards is, a card's tool its kind's).
pub(super) fn tool_on(m: crate::modules::Modules, kind: &str) -> bool {
    if kind == "draw" { m.on("drawing") } else if let Some(kinds) = group(kind) { kinds.iter().any(|k| m.kind_on(k)) } else { m.kind_on(kind) }
}

/// ui/src/icons.jsx `Icon`: the shell's own 16-unit paths (M, L, H, V and Z, absolute or relative), stroke 1.3.
fn icon(ui: &egui::Ui, name: &str, at: Pos2, size: f32, color: Color32) {
    let path = match name {
        "terminal" => "M2.5 3h11v10h-11zM5 6.5 7 8 5 9.5M8.5 10H11",
        "note" => "M3.5 2.5h9v11h-9zM6 6h4M6 8.5h4M6 11h2",
        "folder" => "M2 4.5h4l1.5 1.5H14v7H2z",
        "x" => "M4 4l8 8M12 4l-8 8",
        _ => return, // ponytail: the other paths (arcs, curves) are not drawn; add them when a kind shows one here
    };
    let k = size / 16.0;
    let stroke = Stroke::new(1.3 * k, color);
    // Tokens: a command letter, or a number (a '-' or a second '.' starts the next one).
    let mut tokens: Vec<Result<char, f32>> = vec![];
    let mut number = String::new();
    let end = |number: &mut String, tokens: &mut Vec<Result<char, f32>>| {
        if let Ok(v) = number.parse() {
            tokens.push(Err(v));
        }
        number.clear();
    };
    for ch in path.chars() {
        match ch {
            c if c.is_ascii_alphabetic() => {
                end(&mut number, &mut tokens);
                tokens.push(Ok(c));
            }
            '-' => {
                end(&mut number, &mut tokens);
                number.push('-');
            }
            '.' if number.contains('.') => {
                end(&mut number, &mut tokens);
                number.push('.');
            }
            ' ' | ',' => end(&mut number, &mut tokens),
            c => number.push(c),
        }
    }
    end(&mut number, &mut tokens);
    let (mut lines, mut line, mut cur, mut start, mut cmd, mut args): (Vec<Vec<Pos2>>, Vec<Pos2>, Vec2, Vec2, char, Vec<f32>) = (vec![], vec![], Vec2::ZERO, Vec2::ZERO, 'M', vec![]);
    for token in tokens.into_iter().chain([Ok(' ')]) {
        match token {
            Err(v) => {
                args.push(v);
                let rel = cmd.is_ascii_lowercase();
                match (cmd.to_ascii_uppercase(), args.as_slice()) {
                    ('M' | 'L', [x, y]) => {
                        let p = Vec2::new(*x, *y) + if rel { cur } else { Vec2::ZERO };
                        if cmd.eq_ignore_ascii_case(&'M') {
                            lines.push(std::mem::take(&mut line));
                            start = p;
                            cmd = if rel { 'l' } else { 'L' }; // the pairs after a move are lines
                        }
                        cur = p;
                    }
                    ('H', [x]) => cur.x = if rel { cur.x + x } else { *x },
                    ('V', [y]) => cur.y = if rel { cur.y + y } else { *y },
                    _ => continue,
                }
                line.push(at + cur * k);
                args.clear();
            }
            Ok(c) => {
                if c.eq_ignore_ascii_case(&'Z') {
                    cur = start;
                    line.push(at + cur * k);
                }
                cmd = c;
                args.clear();
            }
        }
    }
    lines.push(line);
    for l in lines.into_iter().filter(|l| l.len() > 1) {
        ui.painter().add(Shape::line(l, stroke));
    }
}

fn flatten(segs: &[rope::Seg], to: impl Fn(rope::P) -> Pos2) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = vec![];
    for s in segs {
        match *s {
            rope::Seg::Move(p) | rope::Seg::Line(p) => out.push(to(p)),
            rope::Seg::Quad(c, p) => {
                let (a, c, p) = (*out.last().unwrap_or(&to(c)), to(c), to(p));
                out.extend((1..=8).map(|i| {
                    let t = i as f32 / 8.0;
                    a.lerp(c, t).lerp(c.lerp(p, t), t)
                }));
            }
            rope::Seg::Cubic(c1, c2, p) => {
                let a = *out.last().unwrap_or(&to(p));
                let curve = CubicBezierShape::from_points_stroke([a, to(c1), to(c2), to(p)], false, Color32::TRANSPARENT, Stroke::NONE);
                out.extend(curve.flatten(Some(0.1)).into_iter().skip(1));
            }
        }
    }
    out
}

/// An svg `stroke-dasharray` with butt caps along a polyline. Each dash is one path (egui's own dashes are a segment
/// per piece of the line, darker where they meet), and stops half a pixel short at each end: egui feathers past the end
/// of a line by that much, where Chromium's butt cap stops at the coordinate.
pub(super) fn dashed(ui: &egui::Ui, points: &[Pos2], stroke: Stroke, dash: f32, gap: f32) {
    let trim = 0.5 / ui.ctx().pixels_per_point();
    let (mut on, mut left, mut piece): (bool, f32, Vec<Pos2>) = (true, dash, vec![]);
    let mut out = vec![];
    let mut emit = |piece: &mut Vec<Pos2>| {
        let p = std::mem::take(piece);
        if p.len() < 2 {
            return;
        }
        let length: f32 = p.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        if length <= 2.0 * trim {
            return;
        }
        out.push(Shape::line(cut(&p, trim, length - trim), stroke));
    };
    for w in points.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut rest = (b - a).length();
        while rest > 0.0 {
            let step = rest.min(left);
            let next = a + (b - a).normalized() * step;
            if on {
                if piece.is_empty() {
                    piece.push(a);
                }
                piece.push(next);
            }
            (a, rest, left) = (next, rest - step, left - step);
            if left <= 1e-4 {
                if on {
                    emit(&mut piece);
                }
                on = !on;
                left = if on { dash } else { gap };
            }
        }
    }
    emit(&mut piece);
    ui.painter().extend(out);
}

/// The part of a polyline between two distances along it.
fn cut(p: &[Pos2], from: f32, to: f32) -> Vec<Pos2> {
    let mut out = vec![];
    let mut at = 0.0;
    for w in p.windows(2) {
        let l = (w[1] - w[0]).length();
        let (s, e) = ((from - at).clamp(0.0, l), (to - at).clamp(0.0, l));
        if e > s && l > 0.0 {
            let a = w[0] + (w[1] - w[0]) * (s / l);
            if out.last() != Some(&a) {
                out.push(a);
            }
            out.push(w[0] + (w[1] - w[0]) * (e / l));
        }
        at += l;
    }
    out
}

/// A rounded rectangle's outline, closed.
/// A rounded rectangle's outline, closed, from the start of its top side clockwise, as an svg `rect` is stroked (where
/// its dashes start).
fn outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    let mut p = draw::rounded_path(rect, radius);
    if let Some(last) = p.last().copied() {
        p.insert(0, last);
    }
    p
}

impl Canvas {
    /// The screen polyline of a link: its rope as it hangs now, or its circuit.
    pub(super) fn link_points(&self, id: &str, fa: Frame, fb: Frame, rect: Rect) -> Vec<Pos2> {
        let to = |p: rope::P| self.to_screen(rect, p[0], p[1]);
        if self.routing == "circuit" {
            // Own (BUGS #328): fixed ends hold in the circuit too.
            let path = match self.pinned.get(id) {
                Some([pa, pb]) => {
                    let [a, b] = self.ends_of(id, &fa, &fb);
                    rope::circuit_between(a, rope::way_out(*pa), b, rope::way_out(*pb))
                }
                None => rope::circuit(&fa, &fb),
            };
            return flatten(&path, to);
        }
        let points = self.ropes.get(id).map(|h| h.rope.points.clone()).unwrap_or_else(|| {
            let [a, b] = self.ends_of(id, &fa, &fb);
            rope::straight(a, b).points
        });
        flatten(&rope::path_of(&points), to)
    }

    /// The hanging lines: each link keeps its chain between frames; while any moves it is stepped 60 times a second.
    fn hang(&mut self, scene: &Scene, now: f64, ctx: &egui::Context) {
        let routing = self.routing;
        let mut seen = HashSet::new();
        let nodes = scene.nodes();
        for (id, a, b) in links_of(&scene.ws) {
            let (Some(fa), Some(fb)) = (self.end_frame(scene, &a), self.end_frame(scene, &b)) else { continue };
            if routing == "circuit" {
                continue;
            }
            let [ea, eb] = self.ends_of(&id, &fa, &fb);
            let around: Vec<Frame> = if routing == "avoidNodes" {
                // Not its own ends: a group's cards are inside its end.
                let others = nodes.iter().filter(|n| n["id"] != a.as_str() && n["id"] != b.as_str() && n["groupId"] != b.as_str()).map(|n| self.frame_of(nodes, &scene.members, n));
                // Own (BUGS #657): but with fixed ends it hung behind its own card and seemed to end at another side.
                let own = [fa, fb].into_iter().filter(|_| self.pinned.contains_key(&id));
                others.chain(own).collect()
            } else {
                vec![]
            };
            seen.insert(id.clone());
            // A link that is there when the canvas opens is drawn at rest; one made later starts straight and falls.
            let opened = self.opened;
            let h = self.ropes.entry(id).or_insert_with(|| {
                if opened {
                    super::Hanging { rope: rope::straight(ea, eb), quiet: 0, key: around.clone() }
                } else {
                    super::Hanging { rope: rope::settled(ea, eb, &around), quiet: super::REST_STEPS, key: around.clone() }
                }
            });
            let moved = h.rope.points[0] != ea || *h.rope.points.last().unwrap() != eb;
            if moved || h.key != around {
                h.quiet = 0;
                h.key = around;
            }
        }
        self.ropes.retain(|id, _| seen.contains(id));
        let busy = self.ropes.values().any(|h| h.quiet < super::REST_STEPS);
        if !busy {
            self.sim = (now, 0.0);
            return;
        }
        // Whole steps of 1/60 s, whatever the rate of the display; after a stall at most four are caught up.
        let (last, carry) = self.sim;
        let mut carry = (carry + now - last).min(rope::STEP_MS * 4.0);
        let links = links_of(&scene.ws);
        while carry >= rope::STEP_MS {
            carry -= rope::STEP_MS;
            for (id, a, b) in &links {
                let Some(h) = self.ropes.get(id) else { continue };
                if h.quiet >= super::REST_STEPS {
                    continue;
                }
                let (Some(fa), Some(fb)) = (self.end_frame(scene, a), self.end_frame(scene, b)) else { continue };
                let [ea, eb] = self.ends_of(id, &fa, &fb);
                let h = self.ropes.get_mut(id).unwrap();
                let key = h.key.clone();
                h.quiet = if rope::is_quiet(rope::step(&mut h.rope, ea, eb, &key)) { h.quiet + 1 } else { 0 };
            }
        }
        self.sim = (now, carry);
        ctx.request_repaint();
    }

    pub(super) fn paint(&mut self, app: &mut App, ui: &mut egui::Ui, scene: &Scene, now: f64) {
        // Each part is a function of its own: a debug build gives every local of a function its own slot, and the
        // card kinds paint deep under these frames.
        let rect = scene.rect;
        let preferences = app.store.state.preferences.clone();
        let t = app.theme;
        let mut own = Own { set: HashSet::new(), base: ui.scope_id().with("ork-canvas") };
        // The empty canvas below the strip that moves the window (the strip keeps its presses).
        let first = own.hit(ui, Rect::from_min_max(Pos2::new(rect.left(), rect.top() + crate::theme::TITLEBAR_HEIGHT), rect.max), "surface", Sense::click_and_drag());
        let mut world = ui.new_child(UiBuilder::new().max_rect(rect));
        // Tilted, the plane shows what lies beyond the box too (it is shrunk); the canvas clips it once projected.
        world.set_clip_rect(if self.tilt > 0.0 { rect.expand(4000.0) } else { rect.intersect(ui.clip_rect()) });
        let w = &mut world;
        // and the floor above as copies of the plane 160 apart, and the plane itself, tilted, with the world on it.
        let background = preferences["canvasBackground"].as_str().unwrap_or("grid");
        self.ground(app, w, rect, &scene.id, background);
        let layer = w.layer_id();
        let tilted = self.tilt > 0.0;
        if tilted {
            self.backdrop(app, w, scene);
        }
        let start = w.ctx().graphics_mut(|g| g.entry(layer).next_idx());
        if tilted {
            // The plane's own paper, with `0 0 0 1px border, 0 20px 60px #00000026` around it, tilted with it.
            draw::outer_shadow(w, rect, 0.0, 20.0, 60.0, 0x26);
            w.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, t.border), StrokeKind::Outside);
            self.ground(app, w, rect, &scene.id, background);
        }

        crate::crashlog::at("canvas: notebooks");
        self.notebooks(app, w, scene, &mut own);
        crate::crashlog::at("canvas: links");
        self.links(app, w, scene, now);
        crate::crashlog::at("canvas: cards");
        self.cards(app, w, scene, &mut own);
        crate::crashlog::at("canvas: in use");
        self.in_use(app, w, scene);
        crate::crashlog::at("canvas: marks");
        self.marks(app, w, scene, &mut own);
        crate::crashlog::at("canvas: groups");
        self.groups(app, w, scene, &mut own);
        crate::crashlog::at("canvas: boxes");
        self.boxes(app, w, scene, first.hovered());
        // drawing: what was drawn on the canvas, over the cards, under the tool bars, on the plane.
        crate::crashlog::at("canvas: drawings");
        crate::drawing::paint(app, w, &mut self.drawing_view(scene), &mut |ui, r, id, sense| own.hit(ui, r, id, sense));

        if tilted {
            self.project(w, layer, start, rect, 0.0);
        }

        crate::crashlog::at("canvas: controls");
        self.controls(app, ui, scene, now);
        let last = own.hit(ui, Rect::from_min_size(rect.min, Vec2::ZERO), "end", Sense::hover());
        self.span = Some((first.id, last.id));
        self.own = own.set;
        self.opened = true;
    }

    fn links(&mut self, app: &mut App, w: &mut egui::Ui, scene: &Scene, now: f64) {
        let t = app.theme;
        let rect = scene.rect;
        let z = self.zoom as f32;
        // The links, under the cards: dashed, or solid and darker when picked; own (BUGS #107): solid in `link_active`
        // while a message goes through it; own (BUGS #113): and for a moment after anything crossed it, a frame asked for
        // when that moment ends.
        self.hang(scene, now, &w.ctx().clone());
        let lit_at = std::time::Instant::now();
        if let Some(left) = app.terminals.next_out(lit_at) {
            w.ctx().request_repaint_after(left);
        }
        // Own (BUGS #141): what travels a link runs along it from the end it left, in the link's colour; a frame at each
        // refresh while one does.
        let anim = flight::setting(&app.store.state.preferences, &app.themes.backdrop[2]);
        let flights = if anim.moves() { app.terminals.flying(lit_at, anim.ms) } else { vec![] };
        if !flights.is_empty() {
            w.ctx().request_repaint();
        }
        let fixed = app.store.state.preferences["linkAnchoring"] == "fixed";
        let pointer = w.ctx().pointer_hover_pos();
        let mut roped = HashSet::new();
        for (id, a, b) in links_of(&scene.ws) {
            // Own (BUGS #571): the cells of a notebook are laid out in order (notebook_cell.rs `stack`): no rope between
            // them, and one rope from another card to the notebook, however many of its cells it is linked with.
            let of = |n: &str| self.notebook_of.get(n).map_or(n.to_owned(), |(head, _)| head.clone());
            let (ea, eb) = (of(&a), of(&b));
            if ea == eb || !roped.insert(if ea < eb { (ea, eb) } else { (eb, ea) }) {
                continue;
            }
            let (Some(fa), Some(fb)) = (self.end_frame(scene, &a), self.end_frame(scene, &b)) else { continue };
            let points = self.link_points(&id, fa, fb, rect);
            let ride: Vec<_> = flights.iter().filter(|f| f.0 == id).map(|f| (cards::terminal::leaves_from(&scene.ws, &a, &f.1), f.2)).collect();
            // Only normal marks a link in use by making it solid: what the other ways show (the pulse, the dot, the glow) is
            // the animation itself, and a rope already in the link's colour would hide it (owner, 2026-11-23). The frames
            // of the cards at its ends (`in_use`) still show a link in use.
            if app.terminals.in_use(&id, lit_at) && !anim.moves() {
                w.painter().add(Shape::line(points.clone(), Stroke::new(2.5 * z, t.link_active())));
            } else if self.picked.as_ref().is_some_and(|(p, _)| *p == id) {
                let own = super::link_color(&scene.ws, &id).unwrap_or(t.fg.gamma_multiply(0.76));
                w.painter().add(Shape::line(points.clone(), Stroke::new(2.5 * z, own)));
            } else {
                dashed(w, &points, Stroke::new(2.0 * z, super::link_color(&scene.ws, &id).unwrap_or(t.rope)), 8.0 * z, 6.0 * z);
            }
            for (forward, done) in ride {
                flight::paint(w.painter(), &points, forward, anim, done, t.link_active(), z);
            }
            // Own (BUGS #328): with fixed ends, an end the pointer is near shows the ring it is taken by.
            if fixed && let Some(pointer) = pointer {
                for e in self.link_ends(&id, &fa, &fb) {
                    let at = self.to_screen(rect, e[0], e[1]);
                    if at.distance(pointer) <= 24.0 {
                        w.painter().circle(at, 5.0, t.bg, Stroke::new(2.0, t.accent));
                    }
                }
            }
        }
        // While a card waits for the one it is to be linked with, a straight line runs from it to the pointer.
        if let (Some(from), Some(aim)) = (self.connecting.as_ref().and_then(|c| scene.node(c)), self.aim) {
            let [a, _] = rope::anchors(&self.frame_of(scene.nodes(), &scene.members, from), &Frame { x: aim.0, y: aim.1, width: 0.0, height: 0.0 });
            dashed(w, &[self.to_screen(rect, a[0], a[1]), self.to_screen(rect, aim.0, aim.1)], Stroke::new(2.4 * z, t.accent), 8.0 * z, 6.0 * z);
        }

    }

    fn cards(&mut self, app: &mut App, w: &mut egui::Ui, scene: &Scene, own: &mut Own) {
        let t = app.theme;
        let rect = scene.rect;
        let z = self.zoom as f32;
        // The cards, back to front.
        let pointer = w.ctx().pointer_latest_pos();
        let top = pointer.and_then(|p| self.card_at(scene, p));
        for (index, (node, frame)) in scene.cards.iter().enumerate() {
            let id = id_of(node);
            let kind = kind_of(node);
            // Own (owner report 2026-12-17, BUGS #589): "o outline de cada célula fica sobrepondo a vizinha, em vez de
            // empurrá-la": the scene's frames were taken before `notebooks` laid its cells out for this frame, so the
            // pushed ones came a frame late (on a slow frame, under the cell being widened). The place laid out now.
            let frame = if kind == "notebookCell" { self.live.get(&id).unwrap_or(frame) } else { frame };
            let mut r = self.rect_of(rect, frame);
            let mut cz = z;
            if let Some(d) = self.drop_on.as_ref().filter(|d| d.id == id) {
                // Held over what would take it in: small, around the place it was taken at, as read (no turn here).
                let origin = Pos2::new(r.left() + r.width() * d.at.0 as f32, r.top() + r.height() * d.at.1 as f32);
                r = Rect::from_min_max(origin + (r.min - origin) * 0.35, origin + (r.max - origin) * 0.35);
                cz *= 0.35;
            }
            // Own (owner report 2026-11-23, BUGS #161): a card drawn by the app alone and out of sight is not drawn: the 22
            // notes of an imported workspace took 42 ms a frame wherever the view was. Terminals, portals and app windows
            // are drawn anyway (each moves or hides what it shows from its own drawing).
            let selected = self.is_selected(&id);
            // Own (BUGS #173): a terminal out of sight is not drawn either (its screen keeps running; its size is fitted
            // when it shows again), unless it is selected (its keyboard, its composer and its boxes live in its drawing).
            let alone = matches!(kind, "stickyNote" | "textBlock" | "noteStack" | "file" | "fileTree") || (kind == "terminal" && !selected);
            if alone && !r.intersects(rect.intersect(w.clip_rect())) {
                continue;
            }
            self.paper(app, w, node, r, cz, selected);
            let response = own.hit(w, r, ("card", &id), Sense::click_and_drag());
            if !bare(kind) {
                let header = Rect::from_min_size(r.min, Vec2::new(r.width(), header_height(kind) as f32 * cz));
                let h = own.hit(w, header, ("header", &id), Sense::click_and_drag());
                // `.ork-node-header` is grab; a terminal's and a note's strip keep the arrow.
                // Own (owner report 2026-11-24, BUGS #213): over a button of the header (a card's own icons, its X) the
                // pointer is a hand, not the grab: the widget that takes a click there is not the header.
                let on_button = w.ctx().viewport(|v| v.hits.click.is_some_and(|hit| hit.id != h.id && hit.id != response.id && hit.sense.senses_click()));
                if node["isLocked"] != true && self.connecting.is_none() && h.hovered() && !matches!(kind, "terminal" | "stickyNote" | "noteStack") {
                    w.ctx().set_cursor_icon(if on_button { CursorIcon::PointingHand } else { CursorIcon::Grab });
                }
            }
            let hovered = top == Some(index) && response.contains_pointer();
            let card = cards::Card { workspace_id: &scene.id, node, rect: r, zoom: cz, selected };
            // editOnCreate: a new text block opens its editing as it is first drawn.
            if self.editing.as_deref() == Some(id.as_str()) {
                self.editing = None;
                cards::text_block::edit(w, &id);
            }
            let painted = cards::paint(app, w, &card);
            // Own (BUGS #591): a terminal, a page or an app's window going to rest switches off as a TV, and on when woken.
            if matches!(kind, "terminal" | "portal" | "appWindow") {
                let f = &node["content"][kind];
                let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + header_height(kind) as f32 * cz), r.max);
                crate::rest::tv(w, body, Id::NULL.with(("card-tv", &id)), f["isUnloaded"] == true || f["resting"] == true);
            }
            // Own (BUGS #395): the token meter over an agent terminal, when an extension unlocks it.
            if kind == "terminal" && crate::meter::on() && let Some(tid) = node["content"]["terminal"]["id"].as_str() {
                crate::meter::paint(app, w, tid, r, cz);
            }
            if !painted && (kind == "file" || !known(kind)) {
                // `.ork-icon-button` of the header: shown while the card is hovered or selected.
                let button = Rect::from_min_size(Pos2::new(r.right() - 24.0 * cz, r.top() + 4.0 * cz), Vec2::splat(20.0 * cz));
                let delete = own.hit(w, button, ("delete", &id), Sense::click());
                let shown = (selected || hovered) && cards::shows_x(app); // Own (BUGS #214)
                generic_header(app, w, node, r, cz, button, shown.then_some(delete.hovered()));
                if shown && delete.clicked() {
                    self.deleting = Some(vec![id.clone()]);
                }
            }
            if node["isRedacted"] == true && !bare(kind) {
                // Desfocar: the content is covered (the card underneath keeps running); the eye in the middle uncovers it.
                let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + header_height(kind) as f32 * cz), r.max);
                let radius = (8.125 * cz).round() as u8;
                w.painter().rect_filled(body, CornerRadius { nw: 0, ne: 0, sw: radius, se: radius }, t.bg);
                app.glyphs.paint(w, "eye-off", body.center() - Vec2::splat(11.0 * cz), 22.0 * cz, 2.0, t.fg_muted);
                if own.hit(w, body, ("redacted", &id), Sense::click()).on_hover_text(app.texts.get("menuUnblur")).clicked() {
                    let _ = app.store.change("node.setFlags", &scene.id, vec![json!(id), json!({ "isRedacted": false })]);
                }
            }
        }

    }

    /// Own (owner request 2026-11-20, BUGS #107): while a message goes through a link (core.transferActive), what it
    /// joins is framed in `link_active` as a selected card is, a card 3.25 out and a group or an area on its own frame.
    fn in_use(&self, app: &App, w: &egui::Ui, scene: &Scene) {
        let z = self.zoom as f32;
        let stroke = Stroke::new(1.5 * z, app.theme.link_active());
        let now = std::time::Instant::now();
        for (_, a, b) in links_of(&scene.ws).into_iter().filter(|(id, ..)| app.terminals.in_use(id, now)) {
            for end in [a, b] {
                let Some(f) = self.end_frame(scene, &end) else { continue };
                let (pad, radius) = if scene.node(&end).is_some() { (3.25, 9.25) } else { (0.0, 8.0) };
                let mark = self.rect_of(scene.rect, &Frame { x: f.x - pad, y: f.y - pad, width: f.width + 2.0 * pad, height: f.height + 2.0 * pad });
                w.painter().rect_stroke(mark, draw::radius_of(radius * z), stroke, StrokeKind::Middle);
            }
        }
    }

    fn marks(&mut self, app: &mut App, w: &mut egui::Ui, scene: &Scene, own: &mut Own) {
        let t = app.theme;
        let rect = scene.rect;
        let z = self.zoom as f32;
        let preferences = &app.store.state.preferences;
        // The marks of the selected cards, as `selectionIndicatorStyle` asks; their eight resize areas take the pointer.
        let indicator = preferences["selectionIndicatorStyle"].as_str().unwrap_or("dashedBorder");
        for (node, frame) in scene.cards.iter().filter(|(n, _)| self.is_selected(n["id"].as_str().unwrap_or_default())) {
            let id = id_of(node);
            // BUGS #589: a notebook cell's mark goes where the cell is drawn (laid out this frame), not where the scene took it.
            let frame = if kind_of(node) == "notebookCell" { self.live.get(&id).unwrap_or(frame) } else { frame };
            let mark = self.rect_of(rect, &Frame { x: frame.x - 3.25, y: frame.y - 3.25, width: frame.width + 6.5, height: frame.height + 6.5 });
            let stroke = Stroke::new(1.5 * z, t.accent);
            let radius = 9.25 * z;
            match indicator {
                "dashedBorder" => dashed(w, &outline(mark, radius), stroke, 6.0 * z, 4.0 * z),
                "solidBorder" => {
                    w.painter().rect_stroke(mark, draw::radius_of(radius), stroke, StrokeKind::Middle);
                }
                "corners" => {
                    let (arm, (x, y, x1, y1)) = (18.25 * z, (mark.left(), mark.top(), mark.right(), mark.bottom()));
                    let corner = |a: Pos2, c: Pos2, b: Pos2| {
                        let quad = |s: f32| a.lerp(c, s).lerp(c.lerp(b, s), s);
                        let mut p = vec![a];
                        p.extend((0..=8).map(|i| quad(i as f32 / 8.0)));
                        p.push(b);
                        p
                    };
                    for (from, a, c, b, to) in [
                        (Pos2::new(x, y + arm), Pos2::new(x, y + radius), Pos2::new(x, y), Pos2::new(x + radius, y), Pos2::new(x + arm, y)),
                        (Pos2::new(x1 - arm, y), Pos2::new(x1 - radius, y), Pos2::new(x1, y), Pos2::new(x1, y + radius), Pos2::new(x1, y + arm)),
                        (Pos2::new(x1, y1 - arm), Pos2::new(x1, y1 - radius), Pos2::new(x1, y1), Pos2::new(x1 - radius, y1), Pos2::new(x1 - arm, y1)),
                        (Pos2::new(x + arm, y1), Pos2::new(x + radius, y1), Pos2::new(x, y1), Pos2::new(x, y1 - radius), Pos2::new(x, y1 - arm)),
                    ] {
                        let mut p = vec![from];
                        p.extend(corner(a, c, b));
                        p.push(to);
                        w.painter().add(Shape::line(p, stroke));
                    }
                }
                "cornerDots" => {
                    for (cx, cy) in [(frame.x - 4.0, frame.y - 4.0), (frame.x + frame.width + 4.0, frame.y - 4.0), (frame.x - 4.0, frame.y + frame.height + 4.0), (frame.x + frame.width + 4.0, frame.y + frame.height + 4.0)] {
                        w.painter().circle_filled(self.to_screen(rect, cx, cy), 3.5 * z, t.accent);
                    }
                }
                _ => {}
            }
            if node["isLocked"] != true && (!bare(kind_of(node)) || matches!(kind_of(node), "band" | "textBlock")) {
                for (handle, sx, sy) in RESIZE {
                    let area = self.rect_of(rect, &resize_area(frame, sx, sy));
                    if own.hit(w, area, ("resize", &id, handle), Sense::drag()).hovered() || matches!(&self.gesture, Some(Gesture::Drag { node: n, resize: Some(i), .. }) if *n == id && RESIZE[*i].0 == handle) {
                        w.ctx().set_cursor_icon(match handle {
                            "tl" | "br" => CursorIcon::ResizeNwSe,
                            "tr" | "bl" => CursorIcon::ResizeNeSw,
                            "t" | "b" => CursorIcon::ResizeVertical,
                            _ => CursorIcon::ResizeHorizontal,
                        });
                    }
                }
            }
        }

    }

    /// Own (owner request 2026-12-16, BUGS #571): each notebook (a pipeline of two or more cells not set loose, laid out by
    /// notebook_cell.rs `stack`): its frame behind its cells (accent while they are all selected); over it a bar: its name
    /// and count (pressed, it selects them all; dragged, it moves the notebook), run all, the columns (− n +) and "loose"
    /// (its cells go back to separate cards); a grip on its right edge widens its cells; an arrow from each cell to the
    /// next. Moving and widening show at once (`live`) and are stored when the button is up. Links to its cells end at
    /// its frame, one rope per other card (`notebook_of`).
    fn notebooks(&mut self, app: &mut App, w: &mut egui::Ui, scene: &Scene, own: &mut Own) {
        let t = app.theme;
        let rect = scene.rect;
        let z = self.zoom as f32;
        let english = app.texts.english;
        self.notebook_of.clear();
        self.notebook_bars.clear();
        // BUGS #588: the cells are painted before this, so they saw the drag still held in the frame of the release; the
        // app then went idle and they stayed where they were (crossing each other) until the next move of the mouse.
        let held = matches!(self.gesture, Some(Gesture::Drag { .. }));
        if cards::notebook_cell::set_held(held) && !held {
            w.ctx().request_repaint();
        }
        let fallback = app.store.state.preferences["notebookColumns"].as_u64().unwrap_or(1) as usize;
        for chain in ork_core::cells::chains(&scene.ws).into_iter().filter(|c| cards::notebook_cell::is_notebook(&scene.ws, c)) {
            // Own (owner report 2026-12-17, BUGS #596, a video): in the frame a drag ends the live places are gone already,
            // and the stored ones were read before the release: the notebook was laid out from the places before the drag
            // while its cells showed the new sizes, and they crossed for a frame. Its cells' places as this frame's scene
            // took them (with the live ones), the live ones while they last.
            let mut frames: Vec<Frame> = chain.iter().filter_map(|id| scene.node(id)).map(|n| {
                let id = id_of(n);
                self.live.get(&id).copied().or_else(|| scene.cards.iter().find(|(c, _)| c["id"] == id.as_str()).map(|(_, f)| *f))
                    .unwrap_or_else(|| self.frame_of(scene.nodes(), &scene.members, n))
            }).collect();
            if frames.len() != chain.len() {
                continue;
            }
            let id = chain[0].clone();
            let columns = cards::notebook_cell::columns_of(&scene.ws, &chain, fallback);
            // Own (owner report 2026-12-17, BUGS #585): "mexer em jupyter dentro está mudando fora, não deveria ser assim":
            // each cell keeps its own size; a column is as wide as its widest cell, a row as tall as its tallest.
            // BUGS #590: the perfect grid, every cell the first one's size (a cell resized by itself, the grid unlocked, shows
            // as custom: it turns custom when the button is up).
            let (uniform, locked) = cards::notebook_cell::layout_of(&scene.ws, &chain);
            // Own (BUGS #608): a custom notebook's cells stay where they are put; only the perfect grid lays them out.
            let gridded = uniform;
            let single = matches!(&self.gesture, Some(Gesture::Drag { resize: Some(_), starts, .. }) if starts.len() == 1);
            let uniform = uniform && (locked || !single);
            let lay = |frames: &[Frame]| -> Vec<Frame> {
                let sizes: Vec<(f64, f64)> = frames.iter().map(|f| if uniform { (frames[0].width, frames[0].height) } else { (f.width, f.height) }).collect();
                cards::notebook_cell::grid((frames[0].x, frames[0].y), &sizes, columns).into_iter().zip(frames.iter().zip(&sizes))
                    .map(|((x, y), (_, s))| Frame { x, y, width: s.0, height: s.1 }).collect()
            };
            // Own (owner report 2026-12-16, BUGS #582): "quando mexo fica todo zuado, com mais de duas colunas": the right
            // edge pulled by d widened every cell by d, so the edge ran ahead of the pointer by the number of columns. The
            // pull is shared: each cell takes d / columns (canvas `drag_moved`, the columns kept here).
            if self.gesture.is_none() {
                self.notebook_grip = None;
                self.resize_all = false;
            }
            if let Some(grip) = self.notebook_grip.as_mut().filter(|g| g.0 == id) {
                (grip.1, grip.2) = (columns, chain.len().div_ceil(columns));
            }
            // Owner request 2026-12-16: while a cell of it is moved or resized, the others take their places at once.
            let held = match &self.gesture { Some(Gesture::Drag { node, moved: true, .. }) => chain.iter().position(|c| c == node), _ => None };
            // BUGS #584: the whole notebook moved by one of its cells: that cell takes its place in the grid too (each card
            // snaps to the canvas grid on its own, so the held one was a few px off the others, and its arrows bent).
            let moving = matches!(&self.gesture, Some(Gesture::Drag { resize: None, starts, .. }) if starts.len() > 1);
            if let Some(k) = held.filter(|_| gridded) {
                // Own (owner report 2026-12-17, BUGS #594): "mexer na escala diagonal ou lateral do grupo todo às vezes ainda dá
                // aquela piscada": a dynamic cell was stretched with the pull and, let go, took its content's height back. While
                // the whole notebook is resized a dynamic cell keeps its height (its content's, as it is fitted meanwhile).
                let whole = matches!(&self.gesture, Some(Gesture::Drag { resize: Some(_), starts, .. }) if starts.len() > 1);
                if whole && !uniform {
                    let grows = |n: &Value| app.store.state.preferences["growsByKind"]["notebookCell"].as_bool().or_else(|| n["content"]["notebookCell"]["grow"].as_bool()).unwrap_or(false);
                    for (j, cid) in chain.iter().enumerate() {
                        if let Some(n) = scene.node(cid).filter(|n| grows(n)) {
                            frames[j].height = Frame::of(&n["frame"]).height;
                            self.live.insert(cid.clone(), frames[j]);
                        }
                    }
                }
                let placed = lay(&frames);
                for (j, cid) in chain.iter().enumerate().filter(|(j, _)| *j != k || moving && k > 0) {
                    frames[j] = placed[j];
                    self.live.insert(cid.clone(), frames[j]);
                }
                // BUGS #584: a cell resized inside its notebook stays in its place of the grid while it grows.
                if k > 0 && !moving {
                    frames[k] = Frame { x: placed[k].x, y: placed[k].y, ..frames[k] };
                    self.live.insert(chain[k].clone(), frames[k]);
                }
            }
            let Some(b) = Frame::union(frames.iter().copied()) else { continue };
            let pad = 14.0;
            let outer = Frame { x: b.x - pad, y: b.y - pad, width: b.width + 2.0 * pad, height: b.height + 2.0 * pad };
            for cid in &chain {
                self.notebook_of.insert(cid.clone(), (id.clone(), outer));
            }
            let frame = self.rect_of(rect, &outer);
            let picked = chain.iter().all(|c| self.selected.contains(c));
            draw::rounded(w, frame, 14.0 * z, t.fg.gamma_multiply(0.035), Stroke::new(if picked { 1.5 * z } else { z }, if picked { t.accent } else { t.border }));
            // The arrows: along a row from the right of one to the left of the next, else down from its foot to the gap
            // over the next row, across, and down.
            // Own (owner request 2026-12-16, BUGS #582): "as setas mais visíveis e animação quando passa de um para o outro":
            // thicker and lighter; the one into the cell that runs now carries light along it.
            let now = w.input(|i| i.time) as f32;
            let anim = flight::setting(&app.store.state.preferences, &app.themes.backdrop[2]);
            // Own (owner report 2026-12-16, BUGS #583): "na hora do drag as setas bugam": a cell dragged away by itself
            // has no arrow until it is back in its place.
            let floating = match &self.gesture { Some(Gesture::Drag { node, resize: None, starts, moved: true, .. }) if starts.len() == 1 && gridded => chain.iter().position(|c| c == node), _ => None };
            for (k, pair) in frames.windows(2).enumerate() {
                if floating.is_some_and(|f| f == k || f == k + 1) {
                    continue;
                }
                let (a, n) = (pair[0], pair[1]);
                // BUGS #607: the arrow carries the run once, as it passes; then the cell itself shows it running.
                let trip = cards::notebook_cell::passage(app);
                let into = crate::notebook::live(&chain[k + 1]).filter(|l| l.running).and_then(|l| l.since).map(|s| s.elapsed().as_secs_f32() / trip).filter(|d| *d < 1.0);
                let flowing = into.is_some();
                // BUGS #592: along a row, at the middle of the shorter cell; to the next row, through the middle of the gap.
                // BUGS #608: between cells put anywhere, straight from the edge of one to the edge of the next.
                let edge = |f: Frame, to: (f64, f64)| {
                    let c = (f.x + f.width / 2.0, f.y + f.height / 2.0);
                    let d = (to.0 - c.0, to.1 - c.1);
                    let t = (f.width / 2.0 + 4.0) / d.0.abs().max(1e-6);
                    let t = t.min((f.height / 2.0 + 4.0) / d.1.abs().max(1e-6));
                    (c.0 + d.0 * t, c.1 + d.1 * t)
                };
                let (ca, cn) = ((a.x + a.width / 2.0, a.y + a.height / 2.0), (n.x + n.width / 2.0, n.y + n.height / 2.0));
                let (ab, nb) = (a.y + a.height, n.y + n.height);
                let path: Vec<(f64, f64)> = if !gridded && n.x >= a.x + a.width + 8.0 {
                    // To its right: straight across where they overlap, else across in two turns through the middle.
                    let (top, low) = (a.y.max(n.y), ab.min(nb));
                    let (ya, yn) = if top < low { ((top + low) / 2.0, (top + low) / 2.0) } else { (a.y + a.height / 2.0, n.y + n.height / 2.0) };
                    let (from, to) = (a.x + a.width + 4.0, n.x - 4.0);
                    if (ya - yn).abs() < 1.0 { vec![(from, ya), (to, yn)] } else { vec![(from, ya), ((from + to) / 2.0, ya), ((from + to) / 2.0, yn), (to, yn)] }
                } else if !gridded && n.y >= ab + 8.0 {
                    // Under it: down, across through the middle of the gap, down.
                    let gap = (ab + n.y) / 2.0;
                    let (ax, nx) = (a.x + a.width / 2.0, n.x + n.width / 2.0);
                    if (ax - nx).abs() < 1.0 { vec![(ax, ab + 3.0), (nx, n.y - 3.0)] } else { vec![(ax, ab + 3.0), (ax, gap), (nx, gap), (nx, n.y - 3.0)] }
                } else if !gridded {
                    vec![edge(a, cn), edge(n, ca)]
                } else if (a.y - n.y).abs() < 1.0 {
                    let mid = a.y + a.height.min(n.height) / 2.0;
                    vec![(a.x + a.width + 4.0, mid), (n.x - 4.0, mid)]
                } else {
                    let gap = n.y - cards::notebook_cell::ROW_GAP / 2.0;
                    let (ax, nx) = (a.x + a.width / 2.0, n.x + n.width / 2.0);
                    if (ax - nx).abs() < 1.0 { vec![(ax, a.y + a.height + 3.0), (nx, n.y - 3.0)] } else { vec![(ax, a.y + a.height + 3.0), (ax, gap), (nx, gap), (nx, n.y - 3.0)] }
                };
                let points: Vec<Pos2> = path.iter().map(|(x, y)| self.to_screen(rect, *x, *y)).collect();
                let ink = if flowing { t.accent } else { t.fg.gamma_multiply(0.55) };
                let thick = (4.0 * z).max(2.5);
                w.painter().add(Shape::line(points.clone(), Stroke::new(thick, ink)));
                let (p, q) = (points[points.len() - 2], points[points.len() - 1]);
                let back = (p - q).normalized() * (16.0 * z).max(11.0);
                let side = Vec2::new(-back.y, back.x) * 0.6;
                w.painter().add(Shape::convex_polygon(vec![q, q + back + side, q + back - side], ink, Stroke::NONE));
                // BUGS #592: the run passing on to the next cell moves along its arrow as a message along a link (the
                // connections' animation, as chosen in the settings); with that off, three lights.
                if let Some(done) = into.filter(|_| anim.moves()) {
                    // One way only: the first half of a flight's time is its way there.
                    flight::paint(w.painter(), &points, true, anim, done * 0.5, t.link_active(), z);
                    w.ctx().request_repaint();
                } else if flowing {
                    // Three lights running along the arrow, one after another, toward the cell that runs.
                    let lengths: Vec<f32> = points.windows(2).map(|s| (s[1] - s[0]).length()).collect();
                    let total: f32 = lengths.iter().sum();
                    for d in 0..3 {
                        let mut at = ((now / 1.1 + d as f32 / 3.0).fract()) * total;
                        let spot = points.windows(2).zip(&lengths).find_map(|(s, l)| if at <= *l { Some(s[0] + (s[1] - s[0]) * (at / l.max(0.001))) } else { at -= l; None });
                        if let Some(c) = spot {
                            w.painter().circle_filled(c, thick * 2.6, t.accent.gamma_multiply(0.25));
                            w.painter().circle_filled(c, thick * 1.3, Color32::WHITE.gamma_multiply(0.9));
                        }
                    }
                    w.ctx().request_repaint();
                }
            }
            // Own (owner request 2026-12-17, BUGS #593): "um + do lado da última célula se der hover naquela região": the
            // place the next cell would take, right of the last one (or the next row's start), offers one.
            if let Some(last) = frames.last().copied() {
                let n = chain.len();
                let (x, y) = if n % columns != 0 { (last.x + last.width + cards::notebook_cell::STACKED, last.y) } else {
                    let row = &frames[n - columns..];
                    (frames[0].x, row.iter().map(|f| f.y + f.height).fold(f64::MIN, f64::max) + cards::notebook_cell::ROW_GAP)
                };
                let zone = self.rect_of(rect, &Frame { x: x - cards::notebook_cell::STACKED * 0.6, y, width: frames[0].width.min(420.0), height: last.height.min(frames[0].height) });
                if w.rect_contains_pointer(zone) && self.gesture.is_none() {
                    let zc = z.clamp(0.75, 1.25);
                    let plus = Rect::from_center_size(Pos2::new(zone.left() + 28.0 * zc, self.to_screen(rect, 0.0, last.y + last.height.min(frames[0].height) / 2.0).y), Vec2::splat(34.0 * zc));
                    let hit = own.hit(w, plus, ("notebook-add", &id), Sense::click()).on_hover_text(if english { "Add a cell" } else { "Adicionar uma célula" });
                    draw::rounded(w, plus, 17.0 * zc, if hit.hovered() { t.accent } else { t.bg_elevated }, Stroke::new(zc, if hit.hovered() { t.accent } else { t.border }));
                    app.glyphs.paint(w, "plus", plus.center() - Vec2::splat(8.0 * zc), 16.0 * zc, 2.0, if hit.hovered() { Color32::WHITE } else { t.fg });
                    if hit.clicked() {
                        cards::notebook_cell::add_after(app, w, &scene.id, &chain[n - 1]);
                    }
                }
            }
            // The bar over the frame. Own (BUGS #582): never smaller than at 75 %, so it can be pressed zoomed out.
            let z = z.clamp(0.75, 1.25);
            let h = 24.0 * z;
            let top = frame.top() - h - 6.0 * z;
            let name = if english { format!("Notebook · {} cells", chain.len()) } else { format!("Notebook · {} células", chain.len()) };
            let name_w = draw::width(w, &name, sans(11.5 * z, 600.0)) + 32.0 * z;
            let grab = Rect::from_min_size(Pos2::new(frame.left(), top), Vec2::new(name_w, h));
            let moved = own.hit(w, grab, ("notebook-move", &id), Sense::click_and_drag());
            draw::rounded(w, grab, 12.0 * z, if picked { t.accent.gamma_multiply(0.18) } else { t.bg_elevated }, Stroke::new(z, if picked { t.accent } else { t.border }));
            app.glyphs.paint(w, "notebook-tabs", Pos2::new(grab.left() + 9.0 * z, grab.center().y - 6.0 * z), 12.0 * z, 2.0, t.fg_muted);
            draw::text(w, grab.left() + 26.0 * z, grab.center().y - 7.0 * z, 14.0 * z, &name, sans(11.5 * z, 600.0), t.fg, Align2::LEFT_TOP, None);
            if moved.hovered() || moved.dragged() {
                w.ctx().set_cursor_icon(if moved.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
            }
            // Run all, the columns, and loose.
            let mut x = grab.right() + 6.0 * z;
            let mut button = |app: &mut App, w: &mut egui::Ui, own: &mut Own, key: &str, glyph: Option<&str>, label: &str, tip: &str| -> bool {
                let width = if label.is_empty() { h } else { draw::width(w, label, sans(11.0 * z, 500.0)) + if glyph.is_some() { 30.0 } else { 16.0 } * z };
                let r = Rect::from_min_size(Pos2::new(x, top), Vec2::new(width, h));
                x = r.right() + 4.0 * z;
                let hit = own.hit(w, r, ("notebook", key, &id), Sense::click()).on_hover_text(tip);
                draw::rounded(w, r, 12.0 * z, if hit.hovered() { t.bg_hover } else { t.bg_elevated }, Stroke::new(z, t.border));
                if let Some(g) = glyph {
                    let at = if label.is_empty() { r.center().x - 6.0 * z } else { r.left() + 9.0 * z };
                    app.glyphs.paint(w, g, Pos2::new(at, r.center().y - 6.0 * z), 12.0 * z, 2.0, t.fg);
                }
                if !label.is_empty() {
                    draw::text(w, r.right() - 8.0 * z, r.center().y - 7.0 * z, 14.0 * z, label, sans(11.0 * z, 500.0), t.fg, Align2::RIGHT_TOP, None);
                }
                hit.clicked()
            };
            if button(app, w, own, "run", Some("fast-forward"), if english { "Run all" } else { "Rodar tudo" }, if english { "Run every cell in order" } else { "Roda todas as células, em ordem" }) {
                cards::notebook_cell::run(app, &scene.id, &id, true);
            }
            let mut set = |app: &mut App, n: usize| cards::notebook_cell::set_columns(app, &scene.id, &id, n);
            if button(app, w, own, "fewer", Some("minus"), "", if english { "Fewer columns" } else { "Menos colunas" }) && columns > 1 {
                set(app, columns - 1);
            }
            let _ = button(app, w, own, "columns", None, &format!("{columns} col."), if english { "Columns of the grid (the rows follow)" } else { "Colunas da grade (as linhas vêm delas)" });
            if button(app, w, own, "more", Some("plus"), "", if english { "More columns" } else { "Mais colunas" }) && columns < 6 {
                set(app, columns + 1);
            }
            if button(app, w, own, "loose", Some("ungroup"), "", if english { "Separate cards (the pipeline stays)" } else { "Cards soltos (o pipeline continua)" }) {
                let _ = app.store.change("node.patch", &scene.id, vec![json!(id), json!({ "content": { "kind": "notebookCell", "patch": { "notebook": false } } })]);
            }
            // Own (owner request 2026-12-17, BUGS #590): every side and corner of the frame resizes the cells (corners first,
            // they win where they meet the sides); the right side keeps its mark, the lower right corner its diagonal.
            let band = 10.0 * z;
            let (l, r_, t_, b_) = (frame.left(), frame.right(), frame.top(), frame.bottom());
            let at = |name: &str| super::RESIZE.iter().position(|x| x.0 == name).unwrap_or(0);
            let sides: [(Rect, &str, CursorIcon); 8] = [
                (Rect::from_center_size(frame.left_top(), Vec2::splat(2.0 * band)), "tl", CursorIcon::ResizeNwSe),
                (Rect::from_center_size(frame.right_top(), Vec2::splat(2.0 * band)), "tr", CursorIcon::ResizeNeSw),
                (Rect::from_center_size(frame.left_bottom(), Vec2::splat(2.0 * band)), "bl", CursorIcon::ResizeNeSw),
                (Rect::from_center_size(frame.right_bottom(), Vec2::splat(2.0 * band)), "br", CursorIcon::ResizeNwSe),
                (Rect::from_min_max(Pos2::new(l + band, t_ - band / 2.0), Pos2::new(r_ - band, t_ + band / 2.0)), "t", CursorIcon::ResizeVertical),
                (Rect::from_min_max(Pos2::new(l + band, b_ - band / 2.0), Pos2::new(r_ - band, b_ + band / 2.0)), "b", CursorIcon::ResizeVertical),
                (Rect::from_min_max(Pos2::new(l - band / 2.0, t_ + band), Pos2::new(l + band / 2.0, b_ - band)), "l", CursorIcon::ResizeHorizontal),
                (Rect::from_min_max(Pos2::new(r_ - band / 2.0, t_ + band), Pos2::new(r_ + band / 2.0, b_ - band)), "r", CursorIcon::ResizeHorizontal),
            ];
            let mut handles = vec![];
            let mut lit = None;
            for (area, name, cursor) in sides {
                let hit = own.hit(w, area, ("notebook-edge", &id, name), Sense::drag());
                if hit.hovered() || hit.dragged() {
                    w.ctx().set_cursor_icon(cursor);
                    lit = Some(name);
                }
                handles.push((area, at(name)));
            }
            let ink = |names: &[&str]| if lit.is_some_and(|n| names.contains(&n)) { t.fg } else { t.fg_muted };
            for d in [5.0, 10.0] {
                let c = frame.right_bottom() - Vec2::splat(3.0 * z);
                w.painter().line_segment([c - Vec2::new(d * z, 0.0), c - Vec2::new(0.0, d * z)], Stroke::new(1.5 * z, ink(&["br"])));
            }
            let mark = Rect::from_center_size(Pos2::new(frame.right(), frame.center().y), Vec2::new(12.0 * z, 48.0 * z));
            draw::rounded(w, mark.shrink2(Vec2::new(4.0 * z, 8.0 * z)), 3.0 * z, if lit == Some("r") { t.fg_muted } else { t.border }, Stroke::NONE);
            // A side lit while the pointer is on it: the frame's edge there in the accent.
            if let Some(n) = lit.filter(|n| n.len() == 1) {
                let (a, b) = match n { "t" => (frame.left_top(), frame.right_top()), "b" => (frame.left_bottom(), frame.right_bottom()), "l" => (frame.left_top(), frame.left_bottom()), _ => (frame.right_top(), frame.right_bottom()) };
                w.painter().line_segment([a, b], Stroke::new(2.0 * z, t.accent.gamma_multiply(0.7)));
            }
            self.notebook_bars.push((id.clone(), grab, handles, chain.clone(), frame));
        }
    }

    fn groups(&mut self, app: &mut App, w: &mut egui::Ui, scene: &Scene, own: &mut Own) {
        let t = app.theme;
        let rect = scene.rect;
        let z = self.zoom as f32;
        // The groups of two or more cards: a dashed frame 16 away, and over it the pill with the name, or "Grupo".
        let mut pills = vec![];
        for group in scene.ws["groups"].as_array().into_iter().flatten() {
            let members: Vec<Value> = scene.nodes().iter().filter(|n| n["groupId"] == group["id"]).cloned().collect();
            if members.len() < 2 {
                continue;
            }
            let Some(b) = Frame::union(members.iter().map(|n| self.frame_of(scene.nodes(), &scene.members, n))) else { continue };
            let frame = self.rect_of(rect, &Frame { x: b.x - 16.0, y: b.y - 16.0, width: b.width + 32.0, height: b.height + 32.0 });
            let tint = group["colorHex"].as_str().and_then(draw::css_color);
            let line = tint.map_or(t.fg_muted.gamma_multiply(0.35), |c| c.gamma_multiply(0.75));
            // A CSS dashed border of 1.5: dashes of 3 and gaps of about 2, as Chromium draws them (measured period 5).
            dashed(w, &outline(frame.shrink(0.75 * z), 12.0 * z), Stroke::new(1.5 * z, line), 3.0 * z, 2.0 * z);
            let Some(pill) = group_pill(self, w, app, scene, group, &members) else { continue };
            pills.push((group["id"].as_str().unwrap_or_default().to_owned(), pill, members.iter().map(id_of).collect()));
            let gid = group["id"].as_str().unwrap_or_default().to_owned();
            if self.group_naming.as_ref().is_some_and(|(g, _)| *g == gid) {
                self.name_group(app, w, &scene.id, &gid, group["name"].as_str().unwrap_or_default(), pill);
                continue;
            }
            draw::rounded(w, pill, 11.0 * z, tint.map_or(Color32::TRANSPARENT, |c| c.gamma_multiply(0.12)), Stroke::new(z, line));
            app.glyphs.paint(w, "square-dashed", Pos2::new(pill.left() + 10.0 * z, pill.center().y - 5.5 * z), 11.0 * z, 2.0, t.fg_muted);
            draw::text(w, pill.left() + 25.0 * z, pill.center().y - 5.5 * z, 11.0 * z, group_label(app, group), sans(11.0 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
            let r = own.hit(w, pill, ("group", &gid), Sense::click_and_drag());
            if r.hovered() {
                w.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            if r.double_clicked() {
                self.group_naming = Some((gid, group["name"].as_str().unwrap_or_default().to_owned()));
                w.data_mut(|d| d.remove::<String>(Id::NULL.with("ork-group-colors")));
            } else if r.clicked() {
                // Own (owner request 2026-12-02, BUGS #482): a press on the pill opens its colours above it (again: closes).
                let key = Id::NULL.with("ork-group-colors");
                let open = w.data(|d| d.get_temp::<String>(key)).is_some_and(|g| g == gid);
                w.data_mut(|d| if open { d.remove::<String>(key); } else { d.insert_temp(key, gid.clone()); });
            }
        }
        self.group_colors(app, w, scene, &pills);

        self.pills = pills;
        self.regions(app, w, scene, own);
    }

    /// Own (owner request 2026-12-02, BUGS #482): the colours of the group whose pill was pressed, in a row above the pill
    /// (no colour first, then the menu's Cor); one pressed paints the group; a press elsewhere or Escape closes it.
    fn group_colors(&mut self, app: &mut App, w: &mut egui::Ui, scene: &Scene, pills: &[(String, Rect, Vec<String>)]) {
        let key = Id::NULL.with("ork-group-colors");
        let Some(gid) = w.data(|d| d.get_temp::<String>(key)) else { return };
        let (Some((_, pill, _)), Some(group)) = (pills.iter().find(|p| p.0 == gid), scene.ws["groups"].as_array().into_iter().flatten().find(|g| g["id"] == gid.as_str())) else {
            w.data_mut(|d| d.remove::<String>(key));
            return;
        };
        let t = app.theme;
        let colors: Vec<Option<String>> = std::iter::once(None).chain(menus::pairs(app, "groupColors").into_iter().map(|(c, _)| Some(c))).collect();
        let row = Rect::from_min_size(Pos2::new(pill.left(), pill.top() - 36.0), Vec2::new(colors.len() as f32 * 24.0 + 8.0, 30.0));
        let fg = w.new_child(UiBuilder::new().layer_id(egui::LayerId::new(egui::Order::Foreground, key)).max_rect(w.ctx().content_rect()));
        draw::outer_shadow(&fg, row.shrink(1.0), 15.0, 4.0, 6.0, 0x1a);
        draw::rounded(&fg, row, 15.0, t.bg_elevated, Stroke::new(1.0, t.border));
        let current = group["colorHex"].as_str().map(str::to_owned);
        let mut chosen = None;
        for (i, c) in colors.iter().enumerate() {
            let center = Pos2::new(row.left() + 16.0 + i as f32 * 24.0, row.center().y);
            let hit = fg.interact(Rect::from_center_size(center, Vec2::splat(22.0)), key.with(i), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let on = c.as_deref().map(str::to_ascii_uppercase) == current.as_deref().map(str::to_ascii_uppercase);
            if on || hit.hovered() {
                fg.painter().circle_stroke(center, 10.5, Stroke::new(1.5, if on { t.accent } else { t.fg_muted }));
            }
            match c.as_deref().and_then(draw::css_color) {
                Some(color) => { fg.painter().circle_filled(center, 8.0, color); }
                None => {
                    fg.painter().circle_stroke(center, 7.5, Stroke::new(1.0, t.fg_muted));
                    fg.painter().line_segment([center + Vec2::new(-5.0, 5.0), center + Vec2::new(5.0, -5.0)], Stroke::new(1.0, t.fg_muted));
                }
            }
            if hit.clicked() { chosen = Some(c.clone()); }
        }
        let away = w.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !row.contains(p) && !pill.contains(p)));
        if let Some(c) = chosen {
            self.regroup(app, &scene.id, "group.update", vec![json!(gid), json!({ "colorHex": c })]);
            w.data_mut(|d| d.remove::<String>(key));
        } else if away {
            w.data_mut(|d| d.remove::<String>(key));
        }
    }

    /// Own (owner report 52): the regions terminals are linked to: a dashed box in the accent, its name in a pill over its
    /// top left (as a group's), which moves it, with a cross that removes the link.
    fn regions(&mut self, app: &mut App, w: &mut egui::Ui, scene: &Scene, own: &mut Own) {
        let t = app.theme;
        let z = self.zoom as f32;
        let line = t.accent.gamma_multiply(0.6);
        let mut areas = vec![];
        for (i, link) in super::ends::regions(&scene.ws).enumerate() {
            let id = link["id"].as_str().unwrap_or_default().to_owned();
            let f = self.live.get(&id).copied().unwrap_or_else(|| super::ends::region_of(link));
            let frame = self.rect_of(scene.rect, &f);
            w.painter().rect_filled(frame, draw::radius_of(8.0 * z), t.accent.gamma_multiply(0.04));
            dashed(w, &outline(frame.shrink(0.75 * z), 8.0 * z), Stroke::new(1.5 * z, line), 3.0 * z, 2.0 * z);
            let name = link["name"].as_str().filter(|s| !s.trim().is_empty()).map_or_else(|| format!("Área {}", i + 1), str::to_owned);
            let width = 1.0 + 9.0 + 11.0 + 4.0 + draw::width(w, &name, sans(11.0, 500.0)) + 4.0 + 12.0 + 7.0 + 1.0;
            let pill = Rect::from_min_size(Pos2::new(frame.left(), frame.top() - 28.0 * z), Vec2::new(width * z, 22.0 * z));
            let close = Rect::from_center_size(Pos2::new(pill.right() - (7.0 + 6.0) * z, pill.center().y), Vec2::splat(14.0 * z));
            let r = own.hit(w, pill, ("region", &id), Sense::click_and_drag());
            let x = own.hit(w, close, ("region-x", &id), Sense::click()).on_hover_text(app.texts.get("removeConnection"));
            draw::rounded(w, pill, 11.0 * z, t.bg, Stroke::new(z, line));
            app.glyphs.paint(w, "square-dashed", draw::snap(w, Pos2::new(pill.left() + 10.0 * z, pill.center().y - 5.5 * z)), 11.0 * z, 2.0, t.accent);
            draw::text(w, pill.left() + 25.0 * z, pill.center().y - 5.5 * z, 11.0 * z, &name, sans(11.0 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
            if x.hovered() {
                draw::fill(w, close, 7.0 * z, t.bg_hover);
            }
            app.glyphs.paint(w, "x", close.center() - Vec2::splat(5.0 * z), 10.0 * z, 2.0, if x.hovered() { t.fg } else { t.fg_muted });
            if r.hovered() && !x.hovered() {
                w.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            areas.push((id, pill, close));
        }
        self.areas = areas;
    }

    fn boxes(&mut self, app: &mut App, w: &mut egui::Ui, scene: &Scene, surface_hovered: bool) {
        let t = app.theme;
        let rect = scene.rect;
        let z = self.zoom as f32;
        let pointer = w.ctx().pointer_latest_pos();
        if let Some(m) = self.marquee {
            let r = self.rect_of(rect, &m);
            w.painter().rect(r, 0.0, t.accent.gamma_multiply(0.08), Stroke::new(z, t.accent.gamma_multiply(0.8)), StrokeKind::Inside);
        }
        // Own (owner report 52): the region a terminal waiting to be linked is dragging out.
        if let Some(a) = self.region {
            let r = self.rect_of(rect, &a);
            w.painter().rect_filled(r, draw::radius_of(8.0 * z), t.accent.gamma_multiply(0.06));
            dashed(w, &outline(r.shrink(0.75 * z), 8.0 * z), Stroke::new(1.5 * z, t.accent), 3.0 * z, 2.0 * z);
        }
        if let Some(p) = self.placing {
            let r = self.rect_of(rect, &p);
            w.painter().rect_filled(r, draw::radius_of(3.25 * z), t.accent.gamma_multiply(0.05 * 0.6));
            dashed(w, &outline(r.shrink(0.75 * z), 3.25 * z), Stroke::new(1.5 * z, t.accent.gamma_multiply(0.6)), 3.0 * z, 2.0 * z);
        }
        // Own (owner request 2026-11-24, BUGS #190): a linkable card shows a dot on the middle of a side the pointer comes
        // near (left or right); dragged to another card, it links them (`handle_at`, the press).
        if self.tool.is_none() && self.connecting.is_none() && self.gesture.is_none() {
            for (node, frame) in &scene.cards {
                let r = self.rect_of(rect, frame);
                // Own (owner request 2026-12-17, BUGS #593): no dot on a notebook's cells: a notebook is linked whole.
                if self.notebook_of.contains_key(node["id"].as_str().unwrap_or_default()) {
                    continue;
                }
                let Some(c) = pointer.filter(|_| handled(node)).and_then(|p| super::side_dot(r, p)) else { continue };
                let hot = pointer.is_some_and(|p| p.distance(c) <= HANDLE);
                w.painter().circle(c, 7.0, t.bg, Stroke::new(1.0, if hot { t.accent } else { t.border }));
                w.painter().circle_filled(c, if hot { 4.0 } else { 3.25 }, t.accent);
                if hot {
                    w.ctx().set_cursor_icon(CursorIcon::Crosshair);
                }
            }
        }
        if (self.tool.is_some_and(|t| t != "draw") || self.connecting.is_some())
            && (surface_hovered || pointer.is_some_and(|p| rect.contains(p) && self.card_at(scene, p).is_some())) {
                w.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
    }

    fn controls(&mut self, app: &mut App, ui: &mut egui::Ui, scene: &Scene, now: f64) {
        // ---- the floating controls ----
        if let Some(id) = cards::asked_delete(ui.ctx()) {
            self.deleting = Some(vec![id]);
        }
        // Own (BUGS #196): files a card made, beside it.
        if let Some((id, paths)) = cards::asked_attach(ui.ctx())
            && let Some(f) = scene.cards.iter().find(|(n, _)| n["id"] == id.as_str()).map(|(_, f)| *f)
        {
            let made = self.attach(app, scene, &paths, (f.x + f.width + 60.0 + 150.0, f.y + 120.0));
            // Own (owner request 2026-11-25, BUGS #263): the images go to the terminals linked to the card that made them,
            // so the agent that asked for them can `see` them.
            let ws = app.store.state.workspaces.iter().find(|w| w["id"] == scene.id.as_str()).cloned().unwrap_or_default();
            let terminals: Vec<String> = ws["terminalLinks"].as_array().into_iter().flatten().filter(|l| l["targetId"] == id.as_str())
                .filter_map(|l| l["terminalId"].as_str().map(str::to_owned)).collect();
            for t in &terminals {
                let host = ws["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == t.as_str() || n["content"]["terminal"]["id"] == t.as_str()).and_then(|n| n["id"].as_str()).map(str::to_owned);
                for image in &made {
                    let now = app.store.state.workspaces.iter().find(|w| w["id"] == scene.id.as_str()).cloned().unwrap_or_default();
                    if let Some(host) = &host {
                        let _ = super::ends::connect(app, &now, host, image);
                    }
                }
            }
        }
        let mut overlays = vec![];
        self.toolbar(app, ui, scene, &mut overlays);
        self.contextual(app, ui, scene, &mut overlays);
        if self.map_open {
            minimap::show(self, app, ui, scene, &mut overlays);
        }
        // The floor list (z-index 30) lies over the minimap (20).
        if self.floors_open {
            self.floor_list(app, ui, scene, &mut overlays);
        }
        self.corner(app, ui, scene, &mut overlays);
        // Own (BUGS #627): the pointers of who works on it from another computer.
        let (here, zoom, origin) = (scene.rect, self.zoom, self.origin);
        crate::coop::ui::pointers(app, ui, &scene.id, here, |x, y| self.to_screen(here, x as f64, y as f64),
            |p| (((p.x - here.left()) as f64 / zoom + origin.0) as f32, ((p.y - here.top()) as f64 / zoom + origin.1) as f32));
        overlays.extend(crate::tasks::drawn()); // Own (BUGS #468): the tasks' tabs and panels beside the terminals
        self.overlays = overlays;

        menus::show(self, app, ui, scene);
        menus::palette(self, app, ui, scene);
        if let Some((link, at)) = self.picked.clone() {
            super::link_pill::show(self, app, ui, scene, &link, at, now);
        }
        if let Some(ids) = self.deleting.clone() {
            match confirm_delete(app, ui, Id::NULL.with("ork-delete-items"), ids.len()) {
                Some(true) => {
                    self.deleting = None;
                    self.selected.clear();
                    // Own (owner request 2026-11-24): Ctrl+Z brings them back (a terminal closed by mistake).
                    let nodes: Vec<Value> = ids.iter().filter_map(|i| scene.node(i).cloned()).collect();
                    let links = super::links_of(&scene.ws).into_iter().filter(|(_, a, b)| ids.contains(a) || ids.contains(b)).map(|(_, a, b)| (a, b)).collect();
                    if app.store.change("node.deleteMany", &scene.id, vec![json!(ids)]).is_ok() {
                        self.history.0.push(super::Step::Cards { nodes, links });
                        self.history.1.clear();
                    }
                }
                Some(false) => self.deleting = None,
                None => {}
            }
        }
        if let Some(terminal) = self.clearing.clone() {
            let x = app.texts;
            match crate::dialog::confirm(app, ui, Id::NULL.with("ork-clear-chat"), x.get("clearChatTitle"), x.get("clearChatBody"), x.get("clearChatConfirm"), x.get("cancel")) {
                Some(true) => {
                    self.clearing = None;
                    let _ = app.store.call("chat.clear", vec![json!(scene.id), json!(terminal), Value::Null]);
                }
                Some(false) => self.clearing = None,
                None => {}
            }
        }
        if let Some((kind, at, frame)) = self.form.clone() {
            match cards::form(app, ui, &kind) {
                Some(Some(fields)) => {
                    self.form = None;
                    self.add(app, scene, &kind, &fields, at, frame);
                }
                Some(None) => self.form = None,
                None => {}
            }
        }
    }

    /// The floors view behind the plane: the grey backdrop and the floors below and above as copies of the plane.
    fn backdrop(&self, app: &App, w: &egui::Ui, scene: &Scene) {
        let (t, rect) = (app.theme, scene.rect);
        let tilt = self.tilt;
        let mix = |a: u8, b: u8| (a as f32 * 0.1 + b as f32 * 0.9).round() as u8;
        let back = Color32::from_rgb(mix(t.fg.r(), t.canvas_bg.r()), mix(t.fg.g(), t.canvas_bg.g()), mix(t.fg.b(), t.canvas_bg.b()));
        w.painter().rect_filled(rect, 0.0, back.gamma_multiply(tilt));
        let floors: Vec<Value> = scene.ws["floors"].as_array().cloned().unwrap_or_default();
        let ids: Vec<Option<&str>> = std::iter::once(None).chain(floors.iter().map(|f| f["id"].as_str())).collect();
        let at = ids.iter().position(|i| *i == scene.ws["activeFloorId"].as_str()).unwrap_or(0) as i64;
        for (i, shift, opacity) in [(at - 1, super::tilt::GAP, super::tilt::BELOW), (at + 1, -super::tilt::GAP, super::tilt::ABOVE)] {
            let Some(floor) = (i >= 0).then(|| ids.get(i as usize)).flatten() else { continue };
            // `.ork-floor-ghost`: a copy of the plane (its paper, a ring of the border, the grid from its own corner) with
            // the floor's name at 24, 20, at the ghost's opacity; drawn flat, then tilted with the plane and shifted.
            let a = opacity * tilt;
            let start = w.ctx().graphics_mut(|g| g.entry(w.layer_id()).next_idx());
            draw::outer_shadow(w, rect, 0.0, 20.0, 60.0, (0x26 as f32 * a).round() as u8);
            w.painter().rect(rect, 0.0, t.canvas_bg.gamma_multiply(a), Stroke::new(1.0, t.border.gamma_multiply(a)), StrokeKind::Outside);
            let (size, ink) = ((GRID * self.zoom) as f32, t.grid_line.gamma_multiply(0.5 * a));
            // Own (BUGS #135): the dots style's ghosts are dotted too.
            if app.store.state.preferences["canvasBackground"] == "dots" {
                draw::dots(w.painter(), rect, rect.min + Vec2::splat(0.5), size, self.zoom as f32, draw::dot_ink(t.grid_line, t.canvas_bg).gamma_multiply(a));
            } else {
                let mut x = rect.left();
                while x < rect.right() {
                    w.painter().rect_filled(Rect::from_min_max(Pos2::new(x, rect.top()), Pos2::new(x + 1.0, rect.bottom())), 0.0, ink);
                    x += size;
                }
                let mut y = rect.top();
                while y < rect.bottom() {
                    w.painter().rect_filled(Rect::from_min_max(Pos2::new(rect.left(), y), Pos2::new(rect.right(), y + 1.0)), 0.0, ink);
                    y += size;
                }
            }
            let name = floor.and_then(|id| floors.iter().find(|f| f["id"] == id)).and_then(|f| f["name"].as_str()).unwrap_or(app.texts.get("groundFloor"));
            draw::text(w, rect.left() + 24.0, rect.top() + 20.0, 39.2, name, sans(28.0, 600.0), t.fg_muted.gamma_multiply(a), Align2::LEFT_TOP, None);
            self.project(w, w.layer_id(), start, rect, shift);
        }
    }

    /// `.ork-canvas` background: the paper, and the lines of 1 px every GRID * zoom at half the strength of their colour;
    /// own (BUGS #118): the workspace's backdrop between them, the grid fainter over it or left out.
    pub(super) fn ground(&self, app: &mut App, w: &egui::Ui, rect: Rect, ws: &str, background: &str) {
        let t = app.theme;
        if background != "transparent" {
            draw::fill(w, rect, 0.0, t.canvas_bg);
        }
        let backdrop = crate::backdrop::canvas(app, w, rect, ws);
        if background == "grid" && backdrop != Some(false) {
            let size = (GRID * self.zoom) as f32;
            let ink = t.grid_line.gamma_multiply(if backdrop.is_some() { 0.3 } else { 0.5 });
            let (ox, oy) = ((-self.origin.0 * self.zoom) as f32, (-self.origin.1 * self.zoom) as f32);
            let mut x = rect.left() + ox.rem_euclid(size);
            while x < rect.right() {
                let px = draw::snap(w, Pos2::new(x, 0.0)).x;
                w.painter().rect_filled(Rect::from_min_max(Pos2::new(px, rect.top()), Pos2::new(px + 1.0, rect.bottom())), 0.0, ink);
                x += size;
            }
            let mut y = rect.top() + oy.rem_euclid(size);
            while y < rect.bottom() {
                let py = draw::snap(w, Pos2::new(0.0, y)).y;
                w.painter().rect_filled(Rect::from_min_max(Pos2::new(rect.left(), py), Pos2::new(rect.right(), py + 1.0)), 0.0, ink);
                y += size;
            }
        }
        // Own (owner request 2026-11-20, BUGS #135): the dots style, a dot at each crossing of that grid.
        if background == "dots" && backdrop != Some(false) {
            let size = (GRID * self.zoom) as f32;
            let (ox, oy) = ((-self.origin.0 * self.zoom) as f32, (-self.origin.1 * self.zoom) as f32);
            let ink = draw::dot_ink(t.grid_line, t.canvas_bg).gamma_multiply(if backdrop.is_some() { 0.6 } else { 1.0 });
            let first = draw::snap(w, Pos2::new(rect.left() + ox.rem_euclid(size), rect.top() + oy.rem_euclid(size))) + Vec2::splat(0.5);
            draw::dots(w.painter(), rect, first, size, self.zoom as f32, ink);
        }
    }

    /// The shapes painted on the plane since `start`, drawn tilted: tessellated, every vertex projected (tilt.js).
    fn project(&self, w: &egui::Ui, layer: egui::LayerId, start: egui::layers::ShapeIdx, rect: Rect, shift: f32) {
        let ctx = w.ctx();
        let shapes: Vec<egui::epaint::ClippedShape> = ctx.graphics_mut(|g| g.entry(layer).all_entries().skip(start.0).cloned().collect());
        let meshes = ctx.tessellate(shapes.clone(), ctx.pixels_per_point());
        let (centre, tilt) = (rect.center(), self.tilt);
        let out: Vec<Shape> = meshes.into_iter().filter_map(|p| match p.primitive {
            egui::epaint::Primitive::Mesh(mut mesh) => {
                for v in &mut mesh.vertices {
                    v.pos = super::tilt::at(centre, v.pos, tilt, shift);
                }
                Some(Shape::mesh(mesh))
            }
            _ => None,
        }).collect();
        ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            for i in start.0..start.0 + shapes.len() {
                list.reset_shape(egui::layers::ShapeIdx(i));
            }
            list.set(start, rect, Shape::Vec(out));
        });
    }

    /// `.ork-node`: the paper, its corners of 8.125 and its shadow (raised when selected); the strip of a note.
    pub(crate) fn paper(&self, app: &App, ui: &egui::Ui, node: &Value, r: Rect, z: f32, selected: bool) { // simple: shared
        let t = app.theme;
        let kind = kind_of(node);
        if bare(kind) {
            return;
        }
        let radius = draw::radius_of(8.125 * z);
        // --shadow-node: 0 3px 18px #00000052 (light #00000024), 0 0 0 .5px #ffffff14 (light #00000014); selected 0 8px 36px.
        let (y, blur, alpha) = match (selected, t.dark) {
            (false, true) => (3.0, 18.0, 0x52),
            (false, false) => (3.0, 18.0, 0x24),
            (true, true) => (8.0, 36.0, 0x75),
            (true, false) => (8.0, 36.0, 0x3d),
        };
        let ring = t.card_rim;
        let shadowed = if kind == "noteStack" { Rect::from_min_max(r.min, Pos2::new(r.right() - 23.0 * z, r.bottom())) } else { r };
        ui.painter().add(egui::epaint::Shadow { offset: [0, (y * z).round() as i8], blur: (blur * z).round().min(255.0) as u8, spread: 0, color: Color32::from_black_alpha(alpha) }.as_shape(shadowed, radius));
        ui.painter().rect_stroke(shadowed, radius, Stroke::new(0.5 * z, ring), StrokeKind::Outside);
        match kind {
            "stickyNote" => {
                let note = &node["content"]["stickyNote"];
                ui.painter().rect_filled(r, radius, cards::sticky_note::colors(note).0);
                let strip = Rect::from_min_size(r.min, Vec2::new(r.width(), 16.0 * z));
                ui.painter().rect_filled(strip, CornerRadius { nw: radius.nw, ne: radius.ne, sw: 0, se: 0 }, cards::sticky_note::strip_color(note));
            }
            "noteStack" => {}
            "fileTree" | "terminal" | "portal" => {
                ui.painter().rect_filled(r, radius, t.bg);
            }
            _ => {
                ui.painter().rect_filled(r, radius, t.bg);
                let strip = Rect::from_min_size(r.min, Vec2::new(r.width(), 28.0 * z));
                ui.painter().rect_filled(strip, CornerRadius { nw: radius.nw, ne: radius.ne, sw: 0, se: 0 }, t.bg_hover);
            }
        }
    }

    /// The box of a group's name, opened right after it is made: Enter keeps it, Escape leaves it, a press elsewhere keeps it.
    fn name_group(&mut self, app: &mut App, ui: &mut egui::Ui, ws: &str, gid: &str, before: &str, pill: Rect) {
        let t = app.theme;
        let z = self.zoom as f32;
        let field = Rect::from_min_size(pill.min, Vec2::new(180.0 * z, 22.0 * z));
        draw::rounded(ui, field, 11.0 * z, t.bg, Stroke::new(z, t.accent));
        let Some((_, text)) = self.group_naming.as_mut() else { return };
        if text.is_empty() {
            draw::text(ui, field.left() + 10.0 * z, field.center().y - 5.5 * z - 0.95, 11.0 * z, app.texts.get("groupNamePlaceholder"), sans(11.0 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        }
        let id = Id::NULL.with(("ork-group-name", gid));
        let edit = egui::TextEdit::singleline(text).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).char_limit(200)
            .font(egui::FontId::new(11.0 * z, sans(11.0, 500.0).family())).text_color(t.fg).desired_width(field.width() - 20.0 * z);
        let response = ui.put(Rect::from_min_max(Pos2::new(field.left() + 10.0 * z, field.top()), Pos2::new(field.right() - 10.0 * z, field.bottom())), edit);
        if !response.has_focus() && !response.lost_focus() && ui.ctx().memory(|m| m.focused().is_none()) {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        let (enter, escape) = ui.ctx().input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if response.lost_focus() || enter || escape {
            let name = text.clone();
            self.group_naming = None;
            if !escape && name.trim() != before {
                self.regroup(app, ws, "group.update", vec![json!(gid), json!({ "name": name })]);
            }
        }
    }

    /// A change of the groups, remembered as one step for Ctrl+Z.
    pub(super) fn regroup(&mut self, app: &mut App, ws: &str, name: &str, args: Vec<Value>) -> Option<Value> {
        let now = |v: &Value| json!({ "groups": v["groups"].as_array().cloned().unwrap_or_default(),
            "members": v["nodes"].as_array().into_iter().flatten().filter(|n| n["groupId"].is_string()).map(|n| (id_of(n), n["groupId"].clone())).collect::<serde_json::Map<_, _>>() });
        let before = app.store.state.workspaces.iter().find(|w| w["id"] == ws).map(now)?;
        let shown = app.store.change(name, ws, args).ok()?;
        self.history.0.push(super::Step::Groups { before, after: now(&shown) });
        self.history.1.clear();
        Some(shown)
    }

    /// `.ork-toolbar`: the selection tool and the tools of the bar, centred 12 under the top of the canvas.
    pub(super) fn toolbar(&mut self, app: &mut App, ui: &mut egui::Ui, _scene: &Scene, overlays: &mut Vec<Rect>) {
        let t = app.theme;
        let x = app.texts;
        let tools: Vec<_> = TOOLS.into_iter().filter(|(kind, _, _)| tool_on(self.modules, kind)).collect(); // modules:
        let n = tools.len() as f32;
        let rect = Rect::from_center_size(Pos2::new(_scene.rect.center().x, _scene.rect.top() + 12.0 + 35.75 / 2.0), Vec2::new(6.5 * 2.0 + (n + 1.0) * 26.0 + n * 4.875, 35.75));
        draw::glass(ui, rect, &t);
        overlays.push(rect);
        let _ = ui.interact(rect, ui.scope_id().with("ork-toolbar"), Sense::click_and_drag());
        let at = |i: usize| Rect::from_min_size(Pos2::new(rect.left() + 6.5 + i as f32 * (26.0 + 4.875), rect.top() + 4.875), Vec2::splat(26.0));
        if tools::tool_on(app, ui, at(0), rect.min, Some("mouse-pointer-2"), x.get("selection"), self.tool.is_none(), false).clicked() {
            self.tool = None;
        }
        for (i, (kind, glyph, label)) in tools.into_iter().enumerate() {
            let r = at(i + 1);
            let pressed = self.tool == Some(kind);
            let response = tools::tool_on(app, ui, r, rect.min, (!glyph.is_empty()).then_some(glyph), x.get(label), pressed, false);
            if glyph.is_empty() {
                let ink = if pressed { t.accent } else { t.icon };
                draw::text(ui, r.center().x, r.center().y - 8.0, 16.0, "Aa", sans(16.0, 500.0).spacing(-0.64), ink, Align2::CENTER_TOP, None);
            }
            // Own (BUGS #197, #221): "Código" and the lists open their menu: the card picked is the tool, placed by a
            // click as the others.
            if let Some(kinds) = group(kind) {
                let key = if kind == "code" { "ork-code-menu" } else { "ork-lists-menu" };
                if response.clicked() {
                    tools::open_menu(app, key, Pos2::new(r.left(), r.bottom() + 8.0));
                }
                let items: Vec<crate::menu::Item<&'static str>> = kinds.iter().filter(|k| self.modules.kind_on(k))
                    .map(|k| crate::menu::Item::row(x.get(&format!("modules.{k}")).to_owned(), *k).icon(group_glyph(k))).collect();
                if let Some(k) = tools::menu(app, ui, key, &items) {
                    self.tool = Some(k);
                }
                continue;
            }
            if response.clicked() && kind == "attach" {
                // Anexar asks for files at once, in the system's box (the page's hidden file input); the window does not wait.
                app.store.post("page.pickFiles", vec![]);
            } else if response.clicked() {
                if kind == "draw" {
                    self.selected.clear();
                }
                self.tool = if pressed { None } else { Some(kind) };
            }
        }
        if let Some(Ok(files)) = app.store.answer("page.pickFiles") {
            let paths: Vec<String> = files.as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
            self.attach(app, _scene, &paths, self.view_centre(_scene.rect));
        }
    }

    /// `.ork-contextual`: under the tool bar, the tools of the one selected card, or Criar Banda for several terminals.
    pub(super) fn contextual(&mut self, app: &mut App, ui: &mut egui::Ui, scene: &Scene, overlays: &mut Vec<Rect>) {
        let top_centre = Pos2::new(scene.rect.center().x, scene.rect.top() + 56.0);
        // drawing: armed, or one drawing selected: the pill of the draw tool takes the slot.
        if let Some(covered) = crate::drawing::toolbar::show(app, ui, &mut self.drawing_view(scene), top_centre) {
            overlays.extend(covered);
            return;
        }
        let chosen: Vec<&Value> = self.selected.iter().filter_map(|id| scene.node(id)).collect();
        let bandable = chosen.len() >= 2 && chosen.len() == self.selected.len() && chosen.iter().all(|n| kind_of(n) == "terminal" && !scene.members.contains_key(n["id"].as_str().unwrap_or_default()));
        if bandable && self.modules.on("bands") { // modules:
            let ids: Vec<String> = chosen.iter().map(|n| id_of(n)).collect();
            let mut slot = cards::Toolbar { top_centre, connecting: false, links: vec![], rect: None, asked: None };
            let (band, erase) = (app.texts.get("bandCreate"), app.texts.get("menuErase"));
            let mut pressed = None;
            tools::pill(app, ui, &mut slot, |app, ui, bar| {
                if bar.tool(app, ui, "users", band, false, false).is_some_and(|r| r.clicked()) {
                    pressed = Some(true);
                }
                if bar.tool(app, ui, "trash-2", erase, false, false).is_some_and(|r| r.clicked()) {
                    pressed = Some(false);
                }
                None
            });
            overlays.extend(slot.rect);
            match pressed {
                Some(true) => {
                    self.selected.clear();
                    let _ = app.store.change("band.create", &scene.id, vec![json!(ids)]);
                }
                Some(false) => self.deleting = Some(ids),
                None => {}
            }
            return;
        }
        // Own (owner request 2026-11-18, item 40): two or more notes (or stacks) selected: a tool that puts them in a
        // Fichário, as the row of the selection menu does (same rule, same text, the menu row's glyph).
        let kinds: Vec<&str> = chosen.iter().map(|n| kind_of(n)).collect();
        if chosen.len() >= 2 && chosen.len() == self.selected.len()
            && let Some(label) = menus::stack_row(&kinds)
        {
            let ids: Vec<String> = chosen.iter().map(|n| id_of(n)).collect();
            let mut slot = cards::Toolbar { top_centre, connecting: false, links: vec![], rect: None, asked: None };
            let label = app.texts.get(label);
            let mut pressed = false;
            crate::ui::pill(app, ui, &mut slot, |app, ui, bar| {
                pressed |= bar.tool(app, ui, "notebook-tabs", label, false, false).is_some_and(|r| r.clicked());
                None
            });
            overlays.extend(slot.rect);
            if pressed {
                self.selected.clear();
                let _ = app.store.change("noteStack.create", &scene.id, vec![json!(ids)]);
            }
            return;
        }
        // Own (BUGS #583): a whole notebook selected (its bar, its frame): its own bar of tools.
        if chosen.len() >= 2 && chosen.len() == self.selected.len()
            && let Some(chain) = ork_core::cells::chains(&scene.ws).into_iter()
                .find(|c| c.len() == chosen.len() && cards::notebook_cell::is_notebook(&scene.ws, c) && c.iter().all(|id| self.selected.contains(id)))
        {
            let mut slot = cards::Toolbar { top_centre, connecting: false, links: vec![], rect: None, asked: None };
            tools::pill(app, ui, &mut slot, |app, ui, bar| cards::notebook_cell::notebook_tools(app, ui, &scene.id, &chain, bar));
            overlays.extend(slot.rect);
            if let Some(cards::Ask::Delete) = slot.asked {
                self.deleting = Some(chain);
            }
            return;
        }
        let [only] = chosen.as_slice() else { return };
        let only = (*only).clone();
        // A band's bar acts for the member it shows (U24): its links, its connect.
        let subject = if kind_of(&only) == "band" { only["content"]["band"]["selectedMemberId"].as_str().and_then(|m| scene.node(m)).cloned().unwrap_or(only.clone()) } else { only.clone() };
        let sid = id_of(&subject);
        let frame_of = |n: &Value| self.frame_of(scene.nodes(), &scene.members, n);
        let far = super::ends::ends(&scene.ws, &frame_of);
        let links = links_of(&scene.ws).into_iter().filter(|(_, a, b)| *a == sid || *b == sid).map(|(id, a, b)| {
            let end = if a == sid { &b } else { &a };
            // Own (owner report 52): a group, a drawing or a region is listed by its name.
            if let Some(e) = far.iter().find(|e| e.id == *end) {
                return cards::Link { id, title: e.name.clone(), glyph: e.glyph.to_owned() };
            }
            let other = scene.node(end).cloned().unwrap_or(subject.clone());
            cards::Link { id, title: cards::title_of(&other), glyph: glyph_of(&other, &app.store.state.preferences).to_owned() }
        }).collect();
        let frame = scene.cards.iter().find(|(n, _)| n["id"] == only["id"]).map(|(_, f)| *f).unwrap_or_default();
        let card = cards::Card { workspace_id: &scene.id, node: &only, rect: self.rect_of(scene.rect, &frame), zoom: self.zoom as f32, selected: true };
        let mut slot = cards::Toolbar { top_centre, connecting: self.connecting.as_deref() == Some(sid.as_str()), links, rect: None, asked: None };
        cards::toolbar(app, ui, &card, &mut slot);
        overlays.extend(slot.rect);
        overlays.extend(cards::terminal::pinned_composer(app)); // drawn with the tool bar, over the cards
        match slot.asked {
            Some(cards::Ask::Connect) => self.connecting = if self.connecting.as_deref() == Some(sid.as_str()) { None } else { Some(sid) },
            Some(cards::Ask::Unlink(link)) => {
                let _ = app.store.change("connection.delete", &scene.id, vec![json!(link)]);
            }
            Some(cards::Ask::Delete) => self.deleting = Some(vec![sid]),
            None => {}
        }
    }

    /// `.ork-corner`: the floors, the minimap and the zoom, 9.75 from the lower right corner, 6.5 apart.
    fn corner(&mut self, app: &mut App, ui: &mut egui::Ui, scene: &Scene, overlays: &mut Vec<Rect>) {
        let t = app.theme;
        let x = app.texts;
        let (right, bottom) = (scene.rect.right() - 9.75, scene.rect.bottom() - 9.75);
        let zoom = Rect::from_min_max(Pos2::new(right - (6.5 * 2.0 + 26.0 * 2.0 + 48.0 + 4.875 * 2.0), bottom - 35.75), Pos2::new(right, bottom));
        let map = Rect::from_min_max(Pos2::new(zoom.left() - 6.5 - 39.0, bottom - 35.75), Pos2::new(zoom.left() - 6.5, bottom));
        crate::meter::set_on(crate::extensions::unlocks(app, "tokenMeter"));
        crate::extensions::sync_craft_themes(app); // Own (BUGS #397)
        // Own (owner request 2026-11-18): the agents' usage rings, between the floors and the minimap as in the original.
        let usage = crate::usage::pill_width(app).map(|w| Rect::from_min_max(Pos2::new(map.left() - 6.5 - w, bottom - 34.0), Pos2::new(map.left() - 6.5, bottom)));
        let next = usage.map_or(map.left(), |u| u.left());
        let floors = Rect::from_min_max(Pos2::new(next - 6.5 - 40.0, bottom - 34.0), Pos2::new(next - 6.5, bottom));
        // Own (owner request 2026-11-27, BUGS #370): the music pill, left of the floors (or of what is there).
        let before = if self.modules.on("floors") { floors.left() } else { next };
        let music = crate::music::pill_width(app, ui.ctx()).map(|w| Rect::from_min_max(Pos2::new(before - 6.5 - w, bottom - 34.0), Pos2::new(before - 6.5, bottom)));
        if let Some(m) = music {
            crate::music::corner(app, ui, m, overlays);
        }
        if let Some(u) = usage {
            crate::usage::corner(app, ui, u, overlays);
        }
        // modules: the floors pill only while the floors are on.
        let floored = self.modules.on("floors");
        for r in [floors, map, zoom].into_iter().filter(|r| floored || *r != floors) {
            draw::glass(ui, r, &t);
            overlays.push(r);
            let _ = ui.interact(r, ui.scope_id().with(("ork-corner", r.left() as i32)), Sense::click_and_drag());
        }
        if floored {
            let floor_name = scene.ws["floors"].as_array().into_iter().flatten().find(|f| f["id"] == scene.ws["activeFloorId"]).and_then(|f| f["name"].as_str()).unwrap_or(x.get("groundFloor")).to_owned();
            let r = ui.interact(floors, ui.scope_id().with("ork-floors"), Sense::click()).on_hover_text(format!("{}: {floor_name}", x.get("floors")));
            app.glyphs.paint(ui, "layers-2", floors.center() - Vec2::splat(6.5), 13.0, 2.25, t.fg);
            if r.clicked() {
                let preferences = app.store.state.preferences.clone();
                self.toggle_floors(scene, &preferences, ui.ctx().input(|i| i.time) * 1000.0);
            }
        }
        let tool = |i: f32, w: Rect| Rect::from_min_size(Pos2::new(w.left() + 6.5 + i, w.top() + 4.875), Vec2::splat(26.0));
        if tools::tool(app, ui, tool(0.0, map), Some("map"), x.get("minimap"), false, false).clicked() {
            self.map_open = !self.map_open;
        }
        if tools::tool(app, ui, tool(0.0, zoom), Some("minus"), x.get("zoomOut"), false, false).clicked() {
            self.zoom_step(scene.rect, &app.store.state.preferences.clone(), -1.0);
        }
        if tools::tool(app, ui, tool(26.0 + 4.875 + 48.0 + 4.875, zoom), Some("plus"), x.get("zoomIn"), false, false).clicked() {
            self.zoom_step(scene.rect, &app.store.state.preferences.clone(), 1.0);
        }
        let slider = Rect::from_center_size(Pos2::new(zoom.left() + 6.5 + 26.0 + 4.875 + 24.0, zoom.center().y), Vec2::new(48.0, 20.0));
        let r = ui.interact(slider, ui.scope_id().with("ork-zoom-level"), Sense::click()).on_hover_text(x.get("resetZoomTitle"));
        if r.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        let percent = format!("{}%", super::js_round(self.zoom * 100.0));
        draw::text(ui, slider.center().x, slider.center().y - 8.4, 16.8, &percent, mono(12.0), t.icon, Align2::CENTER_TOP, None);
        if r.clicked() {
            self.zoom_to(scene.rect, 1.0, None);
        }
        // Own (BUGS #302): the Lead's crown, left of the other corner controls.
        // Own (owner request 2026-11-27, BUGS #376): left of the music pill too, not over it.
        let leftmost = music.map_or(before, |m| m.left());
        let crown = Rect::from_min_max(Pos2::new(leftmost - 10.0 - 46.0, bottom - 38.0), Pos2::new(leftmost - 10.0, bottom - 2.0));
        if let Some(node) = crate::lead::corner(app, ui, crown, right, overlays) {
            self.reveal = Some(node);
        }
    }

    /// `.ork-floor-list`: "+ Novo Andar", a pill per floor (the one shown filled), the ground floor last.
    fn floor_list(&mut self, app: &mut App, ui: &mut egui::Ui, scene: &Scene, overlays: &mut Vec<Rect>) {
        let t = app.theme;
        let x = app.texts;
        let right = scene.rect.right() - 13.0;
        let mut bottom = scene.rect.bottom() - 60.0;
        let current = scene.ws["activeFloorId"].as_str().map(str::to_owned);
        let floors: Vec<Value> = scene.ws["floors"].as_array().cloned().unwrap_or_default();
        let font = sans(11.375, 500.0);
        // From the bottom up: the ground floor, the floors from the first, then "+ Novo Andar".
        let mut rows: Vec<(Option<Value>, String)> = vec![(None, x.get("groundFloor").to_owned())];
        rows.extend(floors.iter().map(|f| (Some(f.clone()), f["name"].as_str().unwrap_or_default().to_owned())));
        for (floor, name) in rows {
            let status = floor.as_ref().and_then(|f| f["status"]["text"].as_str()).filter(|s| !s.is_empty()).map(str::to_owned);
            let width = draw::width(ui, &name, font).max(status.as_deref().map_or(0.0, |s| draw::width(ui, s, sans(9.75, 400.0)))) + 26.0 + 2.0;
            let height = if status.is_some() { 4.875 * 2.0 + 2.0 + 15.925 + 13.65 } else { 30.0 };
            let pill = Rect::from_min_max(Pos2::new(right - width, bottom - height), Pos2::new(right, bottom));
            bottom = pill.top() - 9.75;
            overlays.push(pill);
            let id = floor.as_ref().map(|f| f["id"].clone()).unwrap_or(Value::Null);
            let on = id.as_str().map(str::to_owned) == current;
            let (paper, edge, ink) = if on { (t.accent, t.accent, Color32::WHITE) } else { (t.bg, t.border, t.fg) };
            draw::rounded(ui, pill, 15.0, paper, Stroke::new(1.0, edge));
            let top = if status.is_some() { pill.top() + 1.0 + 4.875 } else { pill.center().y - 7.96 };
            draw::text(ui, pill.left() + 14.0, top, 15.925, &name, font, ink, Align2::LEFT_TOP, None);
            if let Some(s) = &status {
                draw::text(ui, pill.left() + 14.0, top + 15.925, 13.65, s, sans(9.75, 400.0), ink.gamma_multiply(0.85), Align2::LEFT_TOP, None);
            }
            let r = ui.interact(pill, ui.scope_id().with(("ork-floor", id.to_string())), Sense::click());
            if r.clicked() {
                let _ = app.store.change("floor.switch", &scene.id, vec![id.clone()]);
            }
            if let Some(f) = &floor {
                if r.secondary_clicked() {
                    let at = r.interact_pointer_pos().unwrap_or(pill.center());
                    self.menu = Some((crate::menu::Menu::new(at), MenuOf::Floor { id: f["id"].as_str().unwrap_or_default().to_owned() }));
                }
                let remove = Rect::from_min_size(Pos2::new(pill.right() + 8.0 - 22.0, pill.top() - 8.0), Vec2::splat(22.0));
                overlays.push(remove);
                draw::rounded(ui, remove, 11.0, t.bg, Stroke::new(1.0, t.border));
                // Measured (canvas-floors scene): the glyph stands 7 and 6.1 inside the button, not in its middle.
                app.glyphs.paint(ui, "x", remove.min + Vec2::new(7.0, 6.1), 9.75, 2.0, t.fg_muted);
                if ui.interact(remove, ui.scope_id().with(("ork-floor-remove", id.to_string())), Sense::click()).on_hover_text(x.get("floorDelete")).clicked() {
                    self.asks.push(("ork-floor-delete", menus::floor_detail(&scene.id, f)));
                }
            }
        }
        let label = x.get("newFloor");
        let width = 11.375 * 2.0 + 11.375 + 4.875 + draw::width(ui, label, sans(11.375, 400.0)) + 3.0;
        let new = Rect::from_min_max(Pos2::new(right - width, bottom - 32.0), Pos2::new(right, bottom));
        overlays.push(new);
        dashed(ui, &outline(new.shrink(0.75), 16.0), Stroke::new(1.5, t.border_strong), 3.0, 2.0);
        // Measured (canvas-floors scene): the plus stands 12.3 from the left edge, where the border and padding say 12.875.
        app.glyphs.paint(ui, "plus", Pos2::new(new.left() + 12.3, new.center().y - 11.375 / 2.0), 11.375, 2.0, t.fg_muted);
        draw::text(ui, new.left() + 1.5 + 11.375 + 11.375 + 4.875, new.center().y - 7.96, 15.925, label, sans(11.375, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        if ui.interact(new, ui.scope_id().with("ork-floor-new"), Sense::click()).clicked() {
            self.asks.push(("ork-floor-new", json!({ "workspaceId": scene.id })));
        }
    }
}

/// `.ork-node-header` of a kind with no `Header`: its icon, its title, and the delete button (`hover` when it is shown).
fn generic_header(app: &mut App, ui: &egui::Ui, node: &Value, r: Rect, z: f32, button: Rect, hover: Option<bool>) {
    let t = app.theme;
    let mid = r.top() + 14.0 * z;
    let glyph = match kind_of(node) {
        "terminal" => "terminal",
        "portal" => "globe",
        "fileTree" => "folder",
        _ => "note",
    };
    icon(ui, glyph, Pos2::new(r.left() + 8.0 * z, mid - 6.5 * z), 13.0 * z, t.fg_muted);
    let left = r.left() + (8.0 + 13.0 + 6.0) * z;
    draw::text(ui, left, mid - 8.4 * z, 16.8 * z, &cards::title_of(node), sans(12.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(button.left() - 6.0 * z - left));
    if let Some(hovered) = hover {
        if hovered {
            draw::fill(ui, button, 6.0 * z, t.bg_hover);
        }
        icon(ui, "x", button.center() - Vec2::splat(6.0 * z), 12.0 * z, if hovered { t.fg } else { t.fg_muted });
    }
}

/// The widgets the canvas registers itself (see `classify` in mod.rs).
pub(super) struct Own {
    set: HashSet<Id>,
    base: Id,
}

impl Own {
    fn hit(&mut self, ui: &egui::Ui, r: Rect, key: impl std::hash::Hash + std::fmt::Debug, sense: Sense) -> egui::Response {
        let id = self.base.with(key);
        self.set.insert(id);
        ui.interact(r, id, sense)
    }
}

/// The rect of a group's pill: at the left of its frame, its foot 6 above it, 22 tall, as wide as its glyph and name.
pub(super) fn group_pill(c: &Canvas, ui: &egui::Ui, app: &App, scene: &Scene, group: &Value, members: &[Value]) -> Option<Rect> {
    let b = Frame::union(members.iter().map(|n| c.frame_of(scene.nodes(), &scene.members, n)))?;
    let z = c.zoom as f32;
    let at = c.to_screen(scene.rect, b.x - 16.0, b.y - 16.0);
    let width = 1.0 + 9.0 + 11.0 + 4.0 + draw::width(ui, group_label(app, group), sans(11.0, 500.0)) + 9.0 + 1.0;
    Some(Rect::from_min_size(Pos2::new(at.x, at.y - 6.0 * z - 22.0 * z), Vec2::new(width * z, 22.0 * z)))
}

fn group_label<'a>(app: &App, group: &'a Value) -> &'a str {
    match group["name"].as_str() {
        Some(name) if !name.is_empty() => name,
        _ => app.texts.get("menuGroup"),
    }
}

/// The glyph of a card for the lists that name it (CARDS[kind].glyph, else terminal-window, globe or scroll).
pub(crate) fn glyph_of(node: &Value, preferences: &Value) -> &'static str { // simple: shared
    match kind_of(node) {
        "terminal" => cards::terminal::glyph_of(&node["content"]["terminal"], preferences),
        "portal" => "globe",
        "notebookCell" => "notebook-tabs", // Own (BUGS #75)
        "serviceBlock" => "zap", // Own (BUGS #110)
        "docker" => "box", // Own (2026-11-26)
        "music" => "music", // Own (BUGS #377)
        "ssh" => "server", // Own (owner verdict 2026-11-26)
        "board" => "pencil", // Own (BUGS #116, #248): the draw tool's glyph
        kind @ ("tasks" | "checklist" | "calendar" | "uptime") => cards::lists::glyph(kind), // Own (BUGS #194, #201, #398)
        "device" => "smartphone", // Own (BUGS #198)
        "imageFlow" | "album" => "image", // Own (BUGS #196, #296)
        "bot" => "messages-square", // Own (BUGS #203)
        "design" => "pencil-ruler", // Own (BUGS #202)
        "sketch" => "shapes", // Own (owner request 2026-11-30)
        kind @ ("git" | "diff" | "apiClient") => cards::code::glyph(kind), // Own (BUGS #197)
        _ => "scroll",
    }
}

fn known(kind: &str) -> bool {
    matches!(kind, "terminal" | "stickyNote" | "fileTree" | "portal" | "file" | "textBlock" | "band" | "noteStack")
}

/// deleteItemsTitle: `count === 1 ? 'one' : \`many ${count}\``, ported by its two branches.
pub(crate) fn delete_title(source: &str, count: usize) -> String { // simple: shared
    let body = source.split_once('?').map_or("", |(_, b)| b);
    let (one, many) = body.split_once(" : ").unwrap_or((body, body));
    let clean = |s: &str| s.trim().trim_end_matches(')').trim().trim_matches(['\'', '`']).to_owned();
    if count == 1 { clean(one) } else { clean(many).replace("${count}", &count.to_string()) }
}

/// Own (BUGS #166): "Confirmar antes de excluir" (`confirmFileDelete`) covers cards as well as files.
pub(crate) fn asks_before_delete(preferences: &Value) -> bool {
    preferences["confirmFileDelete"] != false
}

/// The question before `count` items are deleted (canvas and simple view), answered yes at once when the preference
/// says not to ask.
pub(crate) fn confirm_delete(app: &mut App, ui: &egui::Ui, id: Id, count: usize) -> Option<bool> {
    if !asks_before_delete(&app.store.state.preferences) {
        return Some(true);
    }
    let x = app.texts;
    let title = delete_title(x.get("deleteItemsTitle"), count);
    crate::dialog::ask(app, ui, id, &title, x.get("deleteItemsBody"), x.get("delete"), x.get("cancel"), Some("confirmFileDelete"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_title_of_the_question_counts_the_items() {
        let pt = crate::texts::Texts { english: false }.get("deleteItemsTitle");
        assert_eq!(super::delete_title(pt, 1), "Excluir este item?");
        assert_eq!(super::delete_title(pt, 3), "Excluir 3 itens?");
        let en = crate::texts::Texts { english: true }.get("deleteItemsTitle");
        assert_eq!(super::delete_title(en, 2), "Delete 2 items?");
    }

    // Bug 166 (owner, 2026-11-23): "Confirmar antes de excluir" off, Ctrl+W on a terminal still asked: the preference was
    // read only by the file tree; it is the canvas's and the simple view's too. Unset, it asks.
    #[test]
    fn deleting_asks_unless_the_preference_says_not() {
        assert!(super::asks_before_delete(&serde_json::json!({})));
        assert!(super::asks_before_delete(&serde_json::json!({ "confirmFileDelete": true })));
        assert!(!super::asks_before_delete(&serde_json::json!({ "confirmFileDelete": false })));
    }
}
