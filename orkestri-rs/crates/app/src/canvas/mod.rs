// ui/src/canvas/Canvas.jsx and ui/styles/canvas.css: the canvas of one workspace. A grid that pans and zooms, the cards
// on it, the links between them and the selection. Cards are moved by their header, resized from the eight areas of the
// selection, and linked by the "connect" tool of a card. The camera is `origin` (the canvas point at the top left of the
// view) and `zoom`: a canvas point p is drawn at (p - origin) * zoom.
//
// Gestures follow the page's listeners: every pointer event of the frame is read in order (a press, then the window's
// moves and the release), so a press, a drag and a release in one frame act as in the page. A press goes to the canvas
// only when egui would give it to a widget of the canvas or of a card on it (`classify`): the shell's controls drawn after
// the canvas keep theirs.
pub mod align;
pub(crate) mod ends;
pub(crate) mod flight; // Own (owner request 2026-11-22, BUGS #141): the animation of a message along a link
mod link_pill;
mod menus;
mod minimap;
mod navigate;
mod paint;
pub mod rope;
mod slide;
pub mod tilt;
pub(crate) mod focus; // Own (owner request 2026-11-19, BUGS #84): the bars over a card in focus mode

use crate::App;
use eframe::egui::{self, Event, Id, Key, LayerId, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, Vec2};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

// Own (owner request 2026-12-01, BUGS #467): farther out and closer in than the page's 25 % to 300 %.
pub const ZOOM_MIN: f64 = 0.05;
pub const ZOOM_MAX: f64 = 10.0;
const WHEEL_ZOOM: f64 = 1.12; // one notch of the wheel with Control
const ZOOM_STEP: f64 = 10.0; // percent points of one step while no custom step is set
pub const GRID: f64 = 20.0;
const HOLD_MS: f64 = 500.0; // a note held this long over a loose note offers a Fichário (BUGS #437)
const REST_STEPS: u32 = 30; // a connection is at rest after this many quiet steps in a row
const GLIDE_MS: f64 = 240.0;
const CAMERA_STORE_MS: f64 = 300.0;

/// A card's frame in canvas px.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    pub fn of(v: &Value) -> Frame {
        let n = |k: &str| v[k].as_f64().unwrap_or_default();
        Frame { x: n("x"), y: n("y"), width: n("width"), height: n("height") }
    }
    pub fn json(&self) -> Value {
        json!({ "x": num(self.x), "y": num(self.y), "width": num(self.width), "height": num(self.height) })
    }
    pub(crate) fn touches(&self, b: &Frame) -> bool {
        self.x < b.x + b.width && self.x + self.width > b.x && self.y < b.y + b.height && self.y + self.height > b.y
    }
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
    fn union(frames: impl IntoIterator<Item = Frame>) -> Option<Frame> {
        frames.into_iter().reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Frame { x, y, width: (a.x + a.width).max(b.x + b.width) - x, height: (a.y + a.height).max(b.y + b.height) - y }
        })
    }
}

/// A whole number as JSON writes it (10, not 10.0), as the page sends it.
fn num(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 { json!(v as i64) } else { json!(v) }
}

/// Math.round.
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// A moved or a new card lands on the grid, as measured (a move by 37, 23 is stored as 40, 20).
pub fn snap(v: f64) -> f64 {
    js_round(v / GRID) * GRID
}

fn clamp_zoom(z: f64) -> f64 {
    z.clamp(ZOOM_MIN, ZOOM_MAX)
}

/// Own (owner request 2026-12-01, BUGS #467): a zoom by the wheel from `from` to `to` that passes 100 % (the size the
/// monitor shows the app at), or ends within 3 % of it, stops at 100 % exactly (the wheel's steps left it at 99 %).
fn through_100(from: f64, to: f64) -> f64 {
    if from != 1.0 && ((from < 1.0) != (to < 1.0) || (to - 1.0).abs() < 0.03) { 1.0 } else { to }
}

/// The smallest size a card is resized to: measured for a note and a terminal; a band says its own; others 160 by 100.
fn min_size(kind: &str) -> (f64, f64) {
    match kind {
        "stickyNote" => (200.0, 120.0),
        "terminal" => (320.0, 240.0),
        "band" => (560.0, 240.0),
        "textBlock" => (40.0, 40.0), // the least frame the host accepts (node.setFrame)
        _ => (160.0, 100.0),
    }
}

/// A card drawn bare: no paper, no header, no frame of its own (`bare` of its entry). `resizable` keeps its resize areas.
fn bare(kind: &str) -> bool {
    matches!(kind, "textBlock" | "band")
}

/// The eight places a selected card is resized from: [x, y] of the side each moves, in the order they are drawn.
const RESIZE: [(&str, f64, f64); 8] = [("tl", -1.0, -1.0), ("tr", 1.0, -1.0), ("bl", -1.0, 1.0), ("br", 1.0, 1.0), ("t", 0.0, -1.0), ("b", 0.0, 1.0), ("l", -1.0, 0.0), ("r", 1.0, 0.0)];

/// The area that takes the pointer for each: a 16 px square centred 4 px outside a corner, a 10 px band outside a side.
fn resize_area(f: &Frame, sx: f64, sy: f64) -> Frame {
    if sx != 0.0 && sy != 0.0 {
        Frame { x: f.x + if sx < 0.0 { -12.0 } else { f.width - 4.0 }, y: f.y + if sy < 0.0 { -12.0 } else { f.height - 4.0 }, width: 16.0, height: 16.0 }
    } else if sy != 0.0 {
        Frame { x: f.x + 4.0, y: f.y + if sy < 0.0 { -10.0 } else { f.height }, width: (f.width - 8.0).max(0.0), height: 10.0 }
    } else {
        Frame { x: f.x + if sx < 0.0 { -10.0 } else { f.width }, y: f.y + 4.0, width: 10.0, height: (f.height - 8.0).max(0.0) }
    }
}

/// Which connection joins two cards, with its two ends in the order they are passed.
// simple: shared with the simple view (simple/), as `links_of` below.
pub(crate) fn connection_for(a: &Value, b: &Value) -> Option<(&'static str, Value, Value)> {
    let (ka, kb) = (link_kind(a)?, link_kind(b)?);
    let (ia, ib) = (a["id"].clone(), b["id"].clone());
    Some(match (ka, kb) {
        ("terminal", "terminal") => ("connection.createTerminalConnection", ia, ib),
        ("terminal", "stickyNote") => ("connection.createNoteConnection", ia, ib),
        ("stickyNote", "terminal") => ("connection.createNoteConnection", ib, ia),
        ("stickyNote", "stickyNote") => ("connection.createNoteToNoteConnection", ia, ib),
        ("terminal", "portal") => ("connection.createPortalConnection", ia, ib),
        ("portal", "terminal") => ("connection.createPortalConnection", ib, ia),
        ("portal", "portal") => ("connection.createPortalToPortalConnection", ia, ib),
        // Own (owner request 2026-11-19, BUGS #75): two notebook cells make a pipeline, the first runs before the second.
        ("notebookCell", "notebookCell") => ("connection.createCellConnection", ia, ib),
        // Own (owner request 2026-11-20, BUGS #110): two blocks of a service make a chain, the first feeding the second.
        ("serviceBlock", "serviceBlock") => ("connection.createCellConnection", ia, ib),
        _ => return None,
    })
}

/// The kind a card links as: an extension's terminal (own, owner request 2026-11-20, BUGS #97: a window card marked
/// `terminal`) as a terminal.
pub(crate) fn link_kind(node: &Value) -> Option<&str> {
    if node["content"]["appWindow"]["terminal"] == true { Some("terminal") } else { node["content"]["kind"].as_str() }
}

/// The two cards of every stored link of the workspace, whatever its kind: (link id, a, b).
pub(crate) fn links_of(ws: &Value) -> Vec<(String, String, String)> {
    let mut out = vec![];
    for (list, a, b) in [("connections", "terminalIdA", "terminalIdB"), ("noteConnections", "terminalId", "noteNodeId"), ("noteToNoteConnections", "noteNodeIdA", "noteNodeIdB"),
        ("portalConnections", "terminalId", "portalNodeId"), ("portalToPortalConnections", "portalNodeIdA", "portalNodeIdB"), ("cellConnections", "cellNodeIdA", "cellNodeIdB")] {
        for link in ws[list].as_array().into_iter().flatten() {
            let s = |k: &str| link[k].as_str().unwrap_or_default().to_owned();
            out.push((s("id"), s(a), s(b)));
        }
    }
    // Own (owner report 52): a terminal's link to anything else; a region's end is the link itself (ends.rs).
    for link in ws["terminalLinks"].as_array().into_iter().flatten() {
        let s = |k: &str| link[k].as_str().unwrap_or_default().to_owned();
        let far = if link["region"].is_object() { s("id") } else { s("targetId") };
        out.push((s("id"), s("terminalId"), far));
    }
    out
}

/// Own (owner request 2026-12-01, BUGS #462): a link's own colour, when one was chosen in its pill.
pub(crate) fn link_color(ws: &Value, link: &str) -> Option<egui::Color32> {
    ["connections", "noteConnections", "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "cellConnections", "terminalLinks"].iter()
        .flat_map(|l| ws[*l].as_array().into_iter().flatten())
        .find(|l| l["id"] == link)
        .and_then(|l| l["color"].as_str())
        .and_then(crate::draw::css_color)
}

struct Hanging {
    rope: rope::Rope,
    quiet: u32,
    key: Vec<Frame>,
}

enum PanEnd {
    /// The middle button: once the view moved, the selection is gone.
    Middle,
    /// The right button with `rightDragPansCanvas`: a release that did not move opens the menu.
    Menu,
    /// The left button with Space held (BUGS #283): the selection stays.
    Space,
}

enum Gesture {
    Pan { start: Pos2, last: Pos2, moved: bool, end: PanEnd },
    /// A right press on the canvas: its menu opens where the button is released.
    MenuOnUp,
    Place { kind: &'static str, start: Pos2, from: (f64, f64), area: Option<Frame> },
    Marquee { start: Pos2, from: (f64, f64), kept: Vec<String>, area: Option<Frame> },
    Drag { node: String, resize: Option<usize>, starts: Vec<(String, Frame)>, start: Pos2, zoom: f64, grab: (f64, f64), moved: bool },
    /// A press on a link: it is picked when the button is released on it.
    Rope { id: String },
    /// Own (owner report 52): a terminal waiting to be linked, and a drag on the empty canvas: the region it will see.
    Region { terminal: String, start: Pos2, from: (f64, f64), area: Option<Frame> },
    /// Own (owner report 52): the label of a region dragged: the region moves (link id, its region when pressed).
    Area { link: String, start: Pos2, from: Frame, zoom: f64, moved: bool },
    Minimap,
    /// Own (BUGS #190): the dot of a card dragged: released on another card, the two are linked.
    Handle { from: String, start: (f64, f64) },
    /// Own (owner request 2026-11-26, BUGS #328): with fixed ends, an end of a link (0: its first card's, 1: the
    /// other's) dragged along its card's border; `live` its two places while it moves.
    End { link: String, end: usize, card: String, live: Option<[[f64; 2]; 2]> },
}

/// Own (BUGS #190): how near the edge dot (screen points) a press takes it.
pub(super) const HANDLE: f32 = 9.0;

/// Own (BUGS #190): the dot of the side of `r` the pointer `p` is near (within 28 points across, inside the card's height).
pub(super) fn side_dot(r: Rect, p: Pos2) -> Option<Pos2> {
    if p.y < r.top() || p.y > r.bottom() {
        return None;
    }
    [r.left(), r.right()].into_iter().find(|x| (p.x - x).abs() <= 28.0).map(|x| Pos2::new(x, r.center().y))
}

/// Own (BUGS #297): the stored ends of the links: { link id: [[ax, ay], [bx, by]] }, fractions of each card's frame.
fn pinned_of(v: &Value) -> HashMap<String, [[f64; 2]; 2]> {
    let pair = |e: &Value| Some([e[0].as_f64()?, e[1].as_f64()?]);
    v.as_object().into_iter().flatten().filter_map(|(k, e)| Some((k.clone(), [pair(&e[0])?, pair(&e[1])?]))).collect()
}

/// Own (BUGS #657): a link asked for, whose ends are kept once it is there: the links there were before, and where it was
/// dragged from and dropped (canvas).
struct Pin {
    workspace: String,
    before: HashSet<String>,
    from: String,
    to: String,
    start: Option<(f64, f64)>,
    drop: (f64, f64),
    asked: std::time::Instant,
}

/// The link of `ws` that was not there `before`, between `from` and `to` or the group either is in (ends.rs links that):
/// (its id, its end at `from`, its end at `to`, whether it is stored the other way round).
fn made_link(ws: &Value, before: &HashSet<String>, from: &str, to: &str) -> Option<(String, String, String, bool)> {
    let is = |end: &str, card: &str| end == card || ws["nodes"].as_array().into_iter().flatten().any(|n| n["id"] == card && n["groupId"] == end);
    links_of(ws).into_iter().filter(|l| !before.contains(&l.0)).find_map(|(id, a, b)| {
        if is(&a, from) && is(&b, to) {
            Some((id, a, b, false))
        } else if is(&a, to) && is(&b, from) {
            Some((id, b, a, true))
        } else {
            None
        }
    })
}

/// A point of the canvas as a place on the border of frame `f`: fractions of the frame, on its nearest side. Own (owner
/// request 2026-11-26, BUGS #328): within `snap` (canvas px) of a corner, the middle or a quarter of that side, it
/// snaps there.
pub(super) fn on_border(f: &Frame, p: (f64, f64), snap: f64) -> [f64; 2] {
    let fx = ((p.0 - f.x) / f.width.max(1.0)).clamp(0.0, 1.0);
    let fy = ((p.1 - f.y) / f.height.max(1.0)).clamp(0.0, 1.0);
    let snapped = |t: f64, length: f64| [0.0, 0.25, 0.5, 0.75, 1.0].into_iter().find(|s| (t - s).abs() * length <= snap).unwrap_or(t);
    let near = [fx * f.width, (1.0 - fx) * f.width, fy * f.height, (1.0 - fy) * f.height];
    match near.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |m| m.0) {
        0 => [0.0, snapped(fy, f.height)],
        1 => [1.0, snapped(fy, f.height)],
        2 => [snapped(fx, f.width), 0.0],
        _ => [snapped(fx, f.width), 1.0],
    }
}

/// The cards that show the edge dot: those a link can have.
pub(super) fn handled(node: &Value) -> bool {
    // Own (owner report 2026-11-25, BUGS #294): a file or picture (an attachment) and a file tree too: linked to a terminal,
    // its agent reads them (`see` gives the path).
    matches!(link_kind(node), Some("terminal" | "stickyNote" | "portal" | "notebookCell" | "board" | "tasks" | "checklist" | "calendar" | "uptime" | "device" | "git" | "diff" | "apiClient" | "imageFlow" | "bot" | "design" | "sketch" | "file" | "fileTree" | "album"
        | "docker" | "ssh" | "music"))
}

struct Glide {
    from: ((f64, f64), f64),
    to: ((f64, f64), f64),
    started: f64,
}

/// One step of Ctrl+Z: groups as they were and are (`group.restore`), or frames before and after Organizar.
#[derive(Clone)]
enum Step {
    Groups { before: Value, after: Value },
    Frames { was: Vec<(String, Frame)>, placed: Vec<(String, Frame)> },
    // drawing: the drawings a change touched, as they were and as they are (Own, owner report 2026-12-16, BUGS #577: every
    // change of the drawings, not only a removal).
    Drawings(Vec<Value>, Vec<Value>),
    /// Own (owner request 2026-11-24): deleted cards as they were, and the two ends of each link they had: Ctrl+Z makes
    /// them again (a terminal starts its command again), Ctrl+Shift+Z deletes them again.
    Cards { nodes: Vec<Value>, links: Vec<(String, String)> },
}

pub enum MenuOf {
    Canvas { at: (f64, f64) },
    Card { id: String, many: bool },
    Group { id: String, ids: Vec<String> },
    Floor { id: String },
}

/// A card held over what would take it in (a terminal over a band, a note over a stack): `at` is where it was taken,
/// as fractions of its size.
#[derive(Clone)]
struct DropOn {
    id: String,
    target: String,
    at: (f64, f64),
}

#[derive(Default)]
pub struct Canvas {
    workspace: String,
    origin: (f64, f64),
    zoom: f64,
    saved: ((f64, f64), f64),
    /// Another computer's workspace whose cards have not come yet.
    waits: bool,
    last_camera: ((f64, f64), f64),
    moved_at: f64,
    glide: Option<Glide>,
    slide: slide::Slide,
    /// BUGS #656: the wheel or trackpad is moving the view: where the pointer was when that began, and its last step.
    rolling: Option<(Pos2, f64)>,
    selected: Vec<String>,
    live: HashMap<String, Frame>,
    /// BUGS #571: each notebook's first cell, its bar's name and its grip (as drawn last frame), and its cells: a press
    /// there moves them all, or widens the first, as a group's pill does.
    /// Own (owner report 2026-12-16, BUGS #582): and the frame, whose empty part moves them too.
    notebook_bars: Vec<(String, Rect, Vec<(Rect, usize)>, Vec<String>, Rect)>,
    /// BUGS #590: a cell of a locked perfect grid resized: every cell of it follows.
    resize_all: bool,
    /// BUGS #582: the notebook whose right edge is being pulled (its first cell): the pull is shared by its columns.
    /// BUGS #583: and its columns and rows (the corner shares the pull down among the rows).
    notebook_grip: Option<(String, usize, usize)>,
    /// BUGS #571: each notebook cell's notebook this frame: its first cell's id and its frame (where links to it end).
    notebook_of: HashMap<String, (String, Frame)>,
    drop_on: Option<DropOn>,
    /// Own (owner request 2026-11-30, BUGS #437): a note (or stack) held over a loose note, since when (ms): after
    /// `HOLD_MS` it becomes `drop_on`, and the release puts both in a Fichário.
    hold: Option<(DropOn, f64)>,
    connecting: Option<String>,
    aim: Option<(f64, f64)>,
    tool: Option<&'static str>,
    picked: Option<(String, Pos2)>,
    menu: Option<(crate::menu::Menu, MenuOf)>,
    /// Own (owner request 2026-11-29, BUGS #403): Ctrl+P's search of everything "Adicionar" offers: its text and the row
    /// picked.
    palette: Option<(String, usize)>,
    deleting: Option<Vec<String>>,
    clearing: Option<String>,
    group_naming: Option<(String, String)>,
    form: Option<(String, Option<(f64, f64)>, Option<Frame>)>,
    floors_open: bool,
    /// The camera before the floors view framed the whole canvas, given back when it closes.
    floors_camera: Option<((f64, f64), f64)>,
    tilt: f32,
    tilt_from: (f32, f64),
    marquee: Option<Frame>,
    placing: Option<Frame>,
    copied: Option<String>,
    map_open: bool,
    editing: Option<String>,
    gesture: Option<Gesture>,
    ropes: HashMap<String, Hanging>,
    opened: bool,
    sim: (f64, f64),
    history: (Vec<Step>, Vec<Step>),
    tidied: (String, String, i64),
    hover: (Option<String>, f64),
    /// The widgets the canvas itself registered last frame, and its first and last one: see `classify`.
    own: HashSet<Id>,
    span: Option<(Id, Id)>,
    /// Rects of the floating controls drawn last frame: presses there are theirs.
    overlays: Vec<Rect>,
    /// Own (BUGS #191): the last click on the empty canvas (when, where), for a double click there.
    tap: Option<(std::time::Instant, Pos2)>,
    /// The pills of the groups as drawn last frame: (group id, rect, member ids).
    pills: Vec<(String, Rect, Vec<String>)>,
    /// Own (owner report 52): the labels of the regions as drawn last frame: (link id, label, its delete button).
    areas: Vec<(String, Rect, Rect)>,
    /// The region being dragged out in the link mode (canvas px).
    region: Option<Frame>,
    /// `ropeRouting` of the preferences: behindNodes, avoidNodes or circuit.
    routing: &'static str,
    /// What the page sends as window events (`ork-note-rename`, `ork-floor-new`, `ork-partitura-new`, ...): the name and
    /// its detail. The module that answers one drains it from here.
    pub asks: Vec<(&'static str, Value)>,
    /// Ctrl and V were down at the last frame (a paste of copied files sends no event: its press is read).
    paste_down: bool,
    /// A card to bring to the middle and select (notifications.rs: a notification's terminal); kept over a workspace switch.
    pub reveal: Option<String>,
    /// Own (BUGS #283): Space is held over the canvas: the hand cursor, closed while it moves the view (main.rs draws it).
    pub hand: Option<bool>,
    /// Own (BUGS #297): with `linkAnchoring` "fixed", where each link meets its two cards (by link id): a place on each
    /// card's border, as fractions of its frame (`pin`).
    pinned: HashMap<String, [[f64; 2]; 2]>,
    /// BUGS #657: the links asked for and not there yet.
    pins: Vec<Pin>,
    // drawing: the drawing layer and the pill of the draw tool (drawing/).
    drawing: crate::drawing::Layer,
    /// modules: `app.modules` of this frame (set by `ui`), for the gates of the canvas.
    modules: crate::modules::Modules,
}

/// Where a press goes: to a widget of the canvas, to a widget a card kind drew on it, or to something else.
#[derive(PartialEq)]
enum Class {
    Mine,
    Kind,
    Foreign,
}

/// What a frame knows of the workspace: the shown cards in paint order with their frames on the canvas.
pub(crate) struct Scene {
    pub ws: Value,
    pub id: String,
    pub rect: Rect,
    /// Shown cards (not members of a band or a stack), back to front: (node, frame).
    pub cards: Vec<(Value, Frame)>,
    /// Member id -> holder id.
    pub members: HashMap<String, String>,
}

impl Scene {
    pub fn node(&self, id: &str) -> Option<&Value> {
        self.ws["nodes"].as_array()?.iter().find(|n| n["id"] == id)
    }
    fn nodes(&self) -> &[Value] {
        self.ws["nodes"].as_array().map(Vec::as_slice).unwrap_or_default()
    }
}

impl Canvas {
    fn reset(&mut self, ws: &Value) {
        let (asks, reveal) = (std::mem::take(&mut self.asks), self.reveal.take());
        *self = Canvas { asks, reveal, ..Default::default() };
        self.workspace = ws["id"].as_str().unwrap_or_default().to_owned();
        self.origin = (ws["canvasOrigin"]["x"].as_f64().unwrap_or_default(), ws["canvasOrigin"]["y"].as_f64().unwrap_or_default());
        self.zoom = clamp_zoom(ws["canvasZoom"].as_f64().unwrap_or(1.0));
        self.saved = (self.origin, self.zoom);
        self.last_camera = self.saved;
        self.waits = ws["coop"]["opened"] == false;
    }

    pub(crate) fn to_screen(&self, rect: Rect, x: f64, y: f64) -> Pos2 {
        rect.min + Vec2::new(((x - self.origin.0) * self.zoom) as f32, ((y - self.origin.1) * self.zoom) as f32)
    }
    pub(crate) fn rect_of(&self, rect: Rect, f: &Frame) -> Rect {
        Rect::from_min_size(self.to_screen(rect, f.x, f.y), Vec2::new((f.width * self.zoom) as f32, (f.height * self.zoom) as f32))
    }
    /// The card whose edge dot is under `p` (the front one).
    fn handle_at(&self, scene: &Scene, p: Pos2) -> Option<String> {
        // BUGS #593: a notebook's cells have no dot (the notebook is linked whole).
        scene.cards.iter().rev().filter(|(n, _)| handled(n) && !self.notebook_of.contains_key(&id_of(n))).find(|(_, f)| {
            side_dot(self.rect_of(scene.rect, f), p).is_some_and(|c| p.distance(c) <= HANDLE)
        }).map(|(n, _)| id_of(n))
    }
    fn to_canvas(&self, rect: Rect, p: Pos2) -> (f64, f64) {
        (self.origin.0 + (p.x - rect.left()) as f64 / self.zoom, self.origin.1 + (p.y - rect.top()) as f64 / self.zoom)
    }
    fn view_centre(&self, rect: Rect) -> (f64, f64) {
        self.to_canvas(rect, rect.center())
    }
    fn is_selected(&self, id: &str) -> bool {
        self.selected.iter().any(|s| s == id)
    }
    // drawing: what the drawing layer is told of the canvas.
    fn drawing_view<'a>(&'a mut self, scene: &'a Scene) -> crate::drawing::View<'a> {
        // Own (BUGS #429): the pencil's select and hand tools leave the layer unarmed (a press selects, or pans).
        let mode = self.tool == Some("draw");
        let armed = mode && !matches!(self.drawing.state.tool, "select" | "hand");
        crate::drawing::View { layer: &mut self.drawing, scene, origin: self.origin, zoom: self.zoom, armed, mode, selected: &mut self.selected, overlays: &self.overlays }
    }

    /// Zooms keeping the canvas point under `at` (the middle of the view by default) where it is.
    fn zoom_to(&mut self, rect: Rect, next: f64, at: Option<Pos2>) {
        let zoom = clamp_zoom(next);
        let p = at.unwrap_or(rect.center()) - rect.min;
        let (px, py) = (p.x as f64, p.y as f64);
        self.origin = (self.origin.0 + px / self.zoom - px / zoom, self.origin.1 + py / self.zoom - py / zoom);
        self.zoom = zoom;
    }
    /// One step in or out, in percent points: the custom step when it is set, otherwise ten.
    fn zoom_step(&mut self, rect: Rect, preferences: &Value, direction: f64) {
        let percent = js_round(self.zoom * 100.0);
        let step = preferences["zoomStepPercent"].as_f64().filter(|s| *s > 0.0).unwrap_or(ZOOM_STEP);
        self.zoom_to(rect, (percent + direction * step) / 100.0, None);
    }
    /// Moves the camera at once, or in a short glide when `cameraMovement` asks for it.
/// Own (owner checklist 2026-11-26, BUGS #326): the floors view opened or closed. Open, the camera frames every card
    /// (whatever the zoom was, the plane always shows the whole canvas); closed, it goes back where it was.
    pub(super) fn toggle_floors(&mut self, scene: &Scene, preferences: &Value, now: f64) {
        if !self.floors_open {
            self.asks.push(("ork-floors-opened", json!({ "workspaceId": scene.id })));
            self.floors_camera = Some((self.origin, self.zoom));
            if let Some((origin, zoom)) = whole(&scene.cards.iter().map(|(_, f)| *f).collect::<Vec<_>>(), scene.rect) {
                self.move_camera(preferences, now, origin, zoom);
            }
        } else if let Some((origin, zoom)) = self.floors_camera.take() {
            self.move_camera(preferences, now, origin, zoom);
        }
        self.floors_open = !self.floors_open;
        self.tilt_from = (self.tilt, now);
    }

    fn move_camera(&mut self, preferences: &Value, now: f64, origin: (f64, f64), zoom: f64) {
        if preferences["cameraMovement"] == "instant" {
            (self.origin, self.zoom, self.glide) = (origin, zoom, None);
        } else {
            self.slide = Default::default();
            self.glide = Some(Glide { from: (self.origin, self.zoom), to: (origin, zoom), started: now });
        }
    }
    /// Own (BUGS #297): where link `id` meets cards of frames `fa` and `fb`: its pinned places, or the nearest sides.
    pub(super) fn ends_of(&self, id: &str, fa: &Frame, fb: &Frame) -> [rope::P; 2] {
        match self.pinned.get(id) {
            Some([a, b]) => [[fa.x + fa.width * a[0], fa.y + fa.height * a[1]], [fb.x + fb.width * b[0], fb.y + fb.height * b[1]]],
            None => rope::anchors(fa, fb),
        }
    }

    /// Own (BUGS #297): the link just asked for from card `from` (its edge dot pressed at `start`, or its side nearest to
    /// the drop) to card `to` (dropped at `drop`) keeps those places as its ends (preference `linkAnchors`). Own (owner
    /// report 2026-12-24, BUGS #657): in a workspace of another computer the link comes later, with its host's answer, so
    /// it is waited for.
    fn pin(&mut self, app: &mut App, scene: &Scene, from: &str, to: &str, start: Option<(f64, f64)>, drop: (f64, f64)) {
        if app.store.state.preferences["linkAnchoring"] != "fixed" {
            return;
        }
        let before = links_of(&scene.ws).into_iter().map(|l| l.0).collect();
        self.pins.push(Pin { workspace: scene.id.clone(), before, from: from.to_owned(), to: to.to_owned(), start, drop, asked: std::time::Instant::now() });
        self.settle_pins(app, scene);
    }

    /// Own (BUGS #657): the links waited for that are there now get their ends, from this frame on.
    fn settle_pins(&mut self, app: &mut App, scene: &Scene) {
        if self.pins.is_empty() {
            return;
        }
        let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"] == scene.id.as_str()).cloned() else { return };
        let mut all = app.store.state.preferences["linkAnchors"].as_object().cloned().unwrap_or_default();
        let known = all.len();
        let snap = 12.0 / self.zoom;
        for pin in std::mem::take(&mut self.pins) {
            let made = if pin.workspace == scene.id { made_link(&ws, &pin.before, &pin.from, &pin.to) } else { None };
            let Some((id, near, far, turned)) = made else {
                if pin.asked.elapsed().as_secs() < 30 {
                    self.pins.push(pin);
                }
                continue;
            };
            let (Some(ff), Some(ft)) = (self.end_frame(scene, &near), self.end_frame(scene, &far)) else { continue };
            let start = pin.start.unwrap_or_else(|| {
                let [a, _] = rope::anchors(&ff, &Frame { x: pin.drop.0, y: pin.drop.1, width: 0.0, height: 0.0 });
                (a[0], a[1])
            });
            let (pf, pt) = (on_border(&ff, start, snap), on_border(&ft, pin.drop, snap));
            let ends = if turned { [pt, pf] } else { [pf, pt] };
            self.pinned.insert(id.clone(), ends);
            all.insert(id, json!(ends));
        }
        if all.len() > known {
            let _ = app.store.call("preferences.set", vec![json!({ "linkAnchors": all })]);
        }
    }

    /// Own (BUGS #328): where a link meets its two cards as it is drawn: its fixed places, else the nearest sides (a
    /// circuit's own when it is one).
    pub(super) fn link_ends(&self, id: &str, fa: &Frame, fb: &Frame) -> [rope::P; 2] {
        if self.routing == "circuit" && !self.pinned.contains_key(id) {
            let path = rope::circuit(fa, fb);
            return [rope::end_of(path[0]), rope::end_of(*path.last().unwrap())];
        }
        self.ends_of(id, fa, fb)
    }

    /// Own (BUGS #328): the end of a link under `p` (screen): (link, 0 or 1, its card).
    fn link_end_at(&self, scene: &Scene, p: Pos2) -> Option<(String, usize, String)> {
        for (id, a, b) in links_of(&scene.ws) {
            let (Some(fa), Some(fb)) = (self.end_frame(scene, &a), self.end_frame(scene, &b)) else { continue };
            let ends = self.link_ends(&id, &fa, &fb);
            for (k, card) in [a, b].into_iter().enumerate() {
                if self.to_screen(scene.rect, ends[k][0], ends[k][1]).distance(p) <= HANDLE {
                    return Some((id, k, card));
                }
            }
        }
        None
    }

    /// Brings a card to the middle of the view and selects it.
    fn focus_node(&mut self, scene: &Scene, preferences: &Value, now: f64, id: &str) {
        let Some(f) = scene.node(id).map(|n| Frame::of(&n["frame"])).or_else(|| self.end_frame(scene, id)) else { return };
        let (w, h) = (scene.rect.width() as f64, scene.rect.height() as f64);
        self.move_camera(preferences, now, (f.x + f.width / 2.0 - w / 2.0 / self.zoom, f.y + f.height / 2.0 - h / 2.0 / self.zoom), self.zoom);
        self.selected = if scene.node(id).is_some() { vec![id.to_owned()] } else { vec![] };
    }

    /// Where an end of a link is on the canvas: a card (as drawn now), or a group, a drawing or a region (ends.rs).
    pub(super) fn end_frame(&self, scene: &Scene, id: &str) -> Option<Frame> {
        if let Some((_, f)) = self.notebook_of.get(id) {
            return Some(*f);
        }
        if let Some(node) = scene.node(id) {
            return Some(self.frame_of(scene.nodes(), &scene.members, node));
        }
        if let Some(f) = self.live.get(id) {
            return Some(*f); // a region being moved
        }
        let frame = |n: &Value| self.frame_of(scene.nodes(), &scene.members, n);
        ends::ends(&scene.ws, &frame).into_iter().find(|e| e.id == id).map(|e| e.frame)
    }
    /// The camera goes to the selected cards: their middle in the middle of the view, at 100%.
    fn zoom_to_selection(&mut self, scene: &Scene, preferences: &Value, now: f64) {
        let frames = scene.nodes().iter().filter(|n| self.is_selected(n["id"].as_str().unwrap_or_default())).map(|n| Frame::of(&n["frame"]));
        let Some(b) = Frame::union(frames) else { return };
        let (w, h) = (scene.rect.width() as f64, scene.rect.height() as f64);
        self.move_camera(preferences, now, (b.x + b.width / 2.0 - w / 2.0, b.y + b.height / 2.0 - h / 2.0), 1.0);
    }

    /// `frameOf`: a card is drawn where a move or a resize has it now, a band at the frame its content names, and a
    /// member of a band or a stack where its holder is.
    pub(crate) fn frame_of(&self, scene_nodes: &[Value], members: &HashMap<String, String>, node: &Value) -> Frame {
        let id = node["id"].as_str().unwrap_or_default();
        let shown = members.get(id).and_then(|h| scene_nodes.iter().find(|n| n["id"] == h.as_str())).unwrap_or(node);
        let sid = shown["id"].as_str().unwrap_or_default();
        if let Some(f) = self.live.get(sid) {
            return *f;
        }
        let band = &shown["content"]["band"]["frame"];
        Frame::of(if band.is_object() { band } else { &shown["frame"] })
    }

    fn scene(&self, ws: &Value, rect: Rect) -> Scene {
        let nodes = ws["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
        let mut members = HashMap::new();
        for holder in nodes.iter().filter(|n| matches!(n["content"]["kind"].as_str(), Some("band" | "noteStack"))) {
            let kind = holder["content"]["kind"].as_str().unwrap_or_default();
            for m in holder["content"][kind]["memberNodeIds"].as_array().into_iter().flatten() {
                members.insert(m.as_str().unwrap_or_default().to_owned(), holder["id"].as_str().unwrap_or_default().to_owned());
            }
        }
        let mut cards: Vec<(Value, Frame)> = nodes.iter().filter(|n| !members.contains_key(n["id"].as_str().unwrap_or_default()))
            .map(|n| (n.clone(), self.frame_of(nodes, &members, n))).collect();
        cards.sort_by_key(|(n, _)| n["zIndex"].as_i64().unwrap_or(1));
        let mut ws = ws.clone();
        // modules: with the drawing off the scene has no drawings, so the layer paints, picks and removes none.
        if !self.modules.on("drawing") && let Some(w) = ws.as_object_mut() {
            w.remove("drawings");
        }
        Scene { id: ws["id"].as_str().unwrap_or_default().to_owned(), ws, rect, cards, members }
    }

    /// The topmost shown card under a screen point.
    fn card_at(&self, scene: &Scene, p: Pos2) -> Option<usize> {
        scene.cards.iter().rposition(|(_, f)| self.rect_of(scene.rect, f).contains(p))
    }

    /// Own (owner request 2026-12-17, BUGS #614): "puxar a conexão até o notebook em qualquer lugar conecta no notebook
    /// todo": the notebook (its first cell) whose frame or bar is at `p`, or whose cell is.
    fn notebook_at(&self, scene: &Scene, p: Pos2) -> Option<String> {
        let (x, y) = self.to_canvas(scene.rect, p);
        let bar = 34.0 / self.zoom.max(0.05);
        self.card_at(scene, p).and_then(|i| self.notebook_of.get(&id_of(&scene.cards[i].0)).map(|(h, _)| h.clone()))
            .or_else(|| self.notebook_of.values().find(|(_, f)| Frame { y: f.y - bar, height: f.height + bar, ..*f }.contains(x, y)).map(|(h, _)| h.clone()))
    }
}

fn kind_of(node: &Value) -> &str {
    node["content"]["kind"].as_str().unwrap_or_default()
}
fn id_of(node: &Value) -> String {
    node["id"].as_str().unwrap_or_default().to_owned()
}

/// Where a press goes, from what egui would give it to (the widgets of the last frame under the pointer).
fn classify(ctx: &egui::Context, layer: LayerId, own: &HashSet<Id>, span: Option<(Id, Id)>) -> Class {
    let top = ctx.viewport(|v| {
        [v.hits.click, v.hits.drag].into_iter().flatten()
            .filter_map(|w| v.prev_pass.widgets.order(w.id).map(|(l, i)| (w.id, l, i)))
            .max_by_key(|(_, l, i)| (l.order, *i))
            .map(|(id, l, i)| (id, l, i, span.and_then(|(a, b)| Some((v.prev_pass.widgets.order(a)?.1, v.prev_pass.widgets.order(b)?.1)))))
    });
    match top {
        None => Class::Mine,
        Some((id, l, i, range)) => {
            if l != layer || range.is_none_or(|(a, b)| i < a || i > b) {
                Class::Foreign
            } else if own.contains(&id) {
                Class::Mine
            } else {
                Class::Kind
            }
        }
    }
}

// simple: what the simple view (simple/) takes from the canvas: the painting of a card's paper and the names of cards,
// and cards made as the canvas makes them, in the middle of its view of `ws` (seen in `main`): a card of `kind` with
// `fields`, or (`paths` not empty) the cards of attached files.
pub(crate) use paint::{confirm_delete, glyph_of, header_height};

pub(crate) fn add_card(app: &mut App, ws: &Value, main: Rect, kind: &str, fields: &Value, paths: &[String]) {
    let mut c = Canvas::default();
    c.reset(ws);
    let scene = c.scene(ws, main);
    if paths.is_empty() {
        c.add(app, &scene, kind, fields, None, None);
    } else {
        c.attach(app, &scene, paths, c.view_centre(main));
    }
}

/// The canvas of the active workspace inside `main`, under the shell's controls (App.jsx).
/// BUGS #591: the ground of workspace `ws` (its paper, grid or dots, its backdrop) in `rect`, as its canvas draws it, for
/// its rest screen.
pub fn ground(app: &mut App, ui: &egui::Ui, rect: Rect, ws: &str) {
    let c = std::mem::take(&mut app.canvas);
    let background = app.store.state.preferences["canvasBackground"].as_str().unwrap_or("grid").to_owned();
    c.ground(app, ui, rect, ws, &background);
    app.canvas = c;
}

pub fn ui(app: &mut App, ui: &mut egui::Ui, main: Rect) {
    let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"].as_str() == app.active_id() && w["readOnly"] != true).cloned() else {
        if !app.store.state.workspaces.is_empty() {
            let c = main.center();
            crate::draw::text(ui, c.x, c.y - 9.1, 18.2, app.texts.get("pickWorkspace"), crate::draw::sans(13.0, 400.0), app.theme.fg_muted, egui::Align2::CENTER_TOP, None);
        }
        return;
    };
    let mut c = std::mem::take(&mut app.canvas);
    let now = ui.ctx().input(|i| i.time) * 1000.0;
    // Own (owner report 2026-12-29, BUGS #672): a workspace of another computer opens before its cards came: where it is
    // looked at is known only then, and nothing is stored meanwhile.
    if c.workspace != ws["id"].as_str().unwrap_or_default() || c.waits && ws["coop"]["opened"] == true {
        // The view closes (another workspace): what was not stored yet is stored now.
        if !c.workspace.is_empty() && !c.waits && c.saved != (c.origin, c.zoom) {
            let _ = app.store.call("workspace.setCamera", vec![json!(c.workspace), json!({ "x": c.origin.0, "y": c.origin.1 }), json!(c.zoom)]);
        }
        c.reset(&ws);
    }
    // Own (BUGS #486): a piece of the archive let go on the canvas comes back there.
    crate::archive::set_view(main, c.zoom);
    if let Some((piece, p, half)) = crate::archive::take_dropped(now / 1000.0).filter(|d| main.contains(d.1)) {
        let at = c.to_canvas(main, p);
        let at = (at.0 - half.0, at.1 - half.1); // BUGS #620: its middle where it was let go
        crate::archive::unarchive(app, ws["id"].as_str().unwrap_or_default(), &piece, at);
    }
    ui.ctx().options_mut(|o| o.zoom_with_keyboard = false); // Ctrl+= and Ctrl+- zoom the canvas, not the window
    // modules: what an off module had armed or open on the canvas is let go.
    c.modules = app.modules;
    if c.tool.is_some_and(|k| !paint::tool_on(c.modules, k)) {
        c.tool = None;
    }
    c.floors_open &= c.modules.on("floors");
    c.routing = match app.store.state.preferences["ropeRouting"].as_str() {
        Some("behindNodes") => "behindNodes",
        Some("circuit") => "circuit",
        _ => "avoidNodes",
    };
    let mut scene = c.scene(&ws, main);
    // Own (owner report 52): where the canvas is on screen, for the pictures `orkestri see` cuts of linked areas.
    crate::desktop_host::canvas_view(&c.workspace, c.origin, c.zoom, main);
    // Own (owner request 2026-11-25, BUGS #297): the links' ends: automatic (the nearest sides), or where they were dropped.
    let prefs = &app.store.state.preferences;
    c.pinned = if prefs["linkAnchoring"] == "fixed" { pinned_of(&prefs["linkAnchors"]) } else { HashMap::new() };
    if let Some(Gesture::End { link, live: Some(l), .. }) = &c.gesture {
        c.pinned.insert(link.clone(), *l);
    }
    c.settle_pins(app, &scene);
    if let Some(id) = crate::portal_ops::REVEAL.lock().unwrap().take() {
        c.reveal = Some(id); // Own (BUGS #521)
    }
    if let Some(id) = c.reveal.take() {
        let preferences = app.store.state.preferences.clone();
        c.focus_node(&scene, &preferences, now, &id);
    }
    crate::crashlog::at("canvas: input");
    c.input(app, ui, &mut scene, now);
    crate::crashlog::at("canvas: after input");
    // webview: while the canvas needs the pointer no portal page takes it (`.ork-canvas[data-connecting] webview`, the
    // armed drawing layer over the pages, a drag, a menu or a box).
    crate::webview::hold(c.tool.is_some() || c.connecting.is_some() || c.gesture.is_some() || c.menu.is_some() || c.deleting.is_some() || c.clearing.is_some() || c.form.is_some());
    c.animate(app, ui.ctx(), now);
    // The frame paints what its input stored: a stroke or a drag released now is in the store, no longer in the layer's
    // draft or live patch, so the snapshot read before the input would show it gone (or back in place) for a frame.
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == ws["id"]).cloned().unwrap_or(ws);
    let scene = c.scene(&ws, main);
    c.paint(app, ui, &scene, now);
    // drawing: the changes of the drawings this frame are one step of Ctrl+Z each.
    for (was, now) in std::mem::take(&mut c.drawing.undo) {
        c.history.0.push(Step::Drawings(was, now));
        c.history.1.clear();
    }
    app.canvas.asks.append(&mut c.asks);
    c.asks = std::mem::take(&mut app.canvas.asks);
    app.canvas = c;
}

impl Canvas {
    fn input(&mut self, app: &mut App, ui: &mut egui::Ui, scene: &mut Scene, now: f64) {
        let ctx = ui.ctx().clone();
        let boxed = crate::settings::shortcuts::boxed(app, &ctx);
        // Own (owner request 2026-11-18): the element shortcuts (navigate.rs), heard before a terminal would type them.
        if !(self.deleting.is_some() || self.clearing.is_some() || self.form.is_some()) && self.menu.is_none() && !boxed {
            let preferences = app.store.state.preferences.clone();
            self.navigate(app, ui, scene, &preferences, now);
        }
        // Own (BUGS #207): a page with no menu of its own there asked for its card's.
        if let Some(node) = crate::webview::take_menu_asked()
            && let Some(p) = ctx.pointer_latest_pos()
            && scene.node(&node).is_some()
        {
            self.selected = vec![node.clone()];
            self.menu = Some((crate::menu::Menu::new(p), MenuOf::Card { id: node, many: false }));
        }
        crate::extensions::say_heard(app);
        let events = ctx.input(|i| i.events.clone());
        let class = classify(&ctx, ui.layer_id(), &self.own, self.span);
        let modal = self.deleting.is_some() || self.clearing.is_some() || self.form.is_some();
        let typing = ctx.memory(|m| m.focused().is_some());
        let preferences = app.store.state.preferences.clone();
        // The terminal whose screen has the keyboard: it keeps its Escape (the program in it needs the key) and every
        // press it types (xterm stops those: the page's window shortcuts never hear them).
        let held = crate::settings::shortcuts::keyboard_terminal(&ctx, scene.nodes()).cloned();
        let recording = app.settings_ui.panel.part.recording.is_some();
        let chat_key = |e: &Event| matches!(e, Event::Key { key: Key::J, pressed: true, modifiers, .. } if modifiers.ctrl && modifiers.shift && !modifiers.alt);
        for event in &events {
            match event {
                // Ctrl+Shift+J shows the chat of a terminal, or its screen again: the one whose screen has the keyboard, or
                // the one selected card when it is a terminal. Heard before the terminal, which would type it.
                e if chat_key(e) && !modal && !boxed => {
                    let picked = (self.selected.len() == 1).then(|| scene.node(&self.selected[0]).cloned()).flatten().filter(|n| kind_of(n) == "terminal");
                    if let Some(node) = held.clone().or(picked) {
                        crate::cards::terminal::command(app, &scene.id, &node, "chat");
                        ctx.input_mut(|i| i.events.retain(|e| !chat_key(e)));
                    }
                }
                Event::Key { key: Key::Escape, .. } if held.is_some() || crate::cards::terminal::composer_has_keyboard(app, &ctx) => {}
                Event::PointerMoved(p) => self.pointer_moved(scene, *p, &preferences, now, class == Class::Foreign),
                Event::PointerButton { pos, button, pressed: true, modifiers } if !modal => self.pressed(app, &ctx, scene, *pos, *button, *modifiers, &class, &preferences),
                Event::PointerButton { pos, button, pressed: false, .. } => self.released(app, scene, *pos, *button),
                Event::MouseWheel { unit, delta, modifiers, .. } => {
                    let Some(p) = ctx.pointer_latest_pos().filter(|p| scene.rect.contains(*p)) else { continue };
                    if class == Class::Foreign && !self.overlays.iter().any(|r| r.contains(p)) && !self.rolls(p, now) {
                        continue;
                    }
                    let k = match unit {
                        MouseWheelUnit::Point => 1.0,
                        MouseWheelUnit::Line => 100.0, // a notch: the page reads deltaY 100
                        MouseWheelUnit::Page => scene.rect.height(),
                    };
                    let step = preferences["zoomStepPercent"].as_f64().filter(|s| *s > 0.0);
                    // Own (BUGS #637): a part of a notch is a trackpad's: on Linux 40 pixels a notch, near what the fingers
                    // moved (a notch of 100 ran away from them), and its glide is ours.
                    let part = |d: f32| (d - d.round()).abs() > 1e-3;
                    let ours = cfg!(target_os = "linux") && *unit == MouseWheelUnit::Line && (part(delta.x) || part(delta.y));
                    let k = if ours && !modifiers.ctrl { 40.0 } else { k };
                    self.wheel(scene, p, -delta.x * k, -delta.y * k, *modifiers, step, now, ours);
                }
                // Own (BUGS #512): a trackpad's pinch where the system says so (macOS, Wayland) zooms about the pointer.
                Event::Zoom(factor) if class != Class::Foreign => {
                    if let Some(p) = ctx.pointer_latest_pos().filter(|p| scene.rect.contains(*p)) {
                        self.slide.pinch(*factor as f64, p);
                    }
                }
                Event::Key { key, pressed: true, modifiers, .. } if !modal && self.menu.is_none() && self.picked.is_none() && !recording
                    && !(held.is_some() && crate::settings::shortcuts::typed(*key, *modifiers)) => self.key(app, scene, *key, *modifiers, typing, &preferences, now),
                _ => {}
            }
        }
        #[cfg(unix)]
        if let Some(p) = Some(crate::pinch::take()).filter(|f| *f != 1.0 && class != Class::Foreign && !modal).and_then(|f| Some((f, ctx.pointer_latest_pos().filter(|p| scene.rect.contains(*p))?))) {
            self.slide.pinch(p.0, p.1);
        }
        self.slide_on(scene.rect, &ctx, now);
        // Own (BUGS #656): while the view is being moved, the card that comes under the pointer does not take the wheel.
        if ctx.pointer_latest_pos().is_some_and(|p| self.rolls(p, now)) {
            ctx.input_mut(|i| {
                i.events.retain(|e| !matches!(e, Event::MouseWheel { .. }));
                i.smooth_scroll_delta = Vec2::ZERO;
            });
        }
        if !modal && !typing {
            self.paste(app, &ctx, scene, &events);
        }
        if !modal && class != Class::Foreign { self.dropped(app, &ctx, scene); }
        for l in crate::coop::landed(&scene.id) {
            let (width, height) = png_size(&l.from).unwrap_or((200.0, 160.0));
            let name = std::path::Path::new(&l.from).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.add(app, scene, "file", &json!({ "displayName": name, "storageMode": { "kind": "referenced", "originalPath": l.path }, "size": { "width": width, "height": height } }), Some(l.at), None);
        }
        // BUGS #283: while Space is held (nothing typing) the open hand is up; a press and drag anywhere moves the view
        // (closed hand), as in Figma (owner 2026-11-25: the pointer alone must not move it).
        // Windows draws egui's grab cursors as the four arrows: the hand is its pointing hand, set at the frame's end
        // (main.rs) so no card's own cursor covers it.
        let grabbing = matches!(self.gesture, Some(Gesture::Pan { end: PanEnd::Space, .. }));
        let open = ctx.input(|i| i.key_down(Key::Space)) && ctx.memory(|m| m.focused().is_none()) && ctx.pointer_latest_pos().is_some_and(|p| scene.rect.contains(p));
        self.hand = (grabbing || open).then_some(grabbing);
        // BUGS #437: the hold over a note ripens even while the pointer stays still.
        if !matches!(self.gesture, Some(Gesture::Drag { .. })) {
            self.hold = None;
        } else if let Some((d, since)) = &self.hold
            && self.drop_on.is_none()
        {
            if now - since >= HOLD_MS {
                self.drop_on = Some(d.clone());
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis((HOLD_MS - (now - since)) as u64 + 1));
            }
        }
    }

    fn pointer_moved(&mut self, scene: &mut Scene, p: Pos2, preferences: &Value, now: f64, foreign: bool) {
        crate::drawing::moved(&mut self.drawing_view(scene), p); // drawing: a stroke or a drag of the layer follows
        let rect = scene.rect;
        if self.connecting.is_some() {
            self.aim = Some(self.to_canvas(rect, p));
        }
        // Resting the pointer on a card selects it, when the preference asks for that.
        if preferences["focusNodeOnHover"] == true {
            // Own (BUGS #200): over a bar (the tools, a card's tools) or another window the card under it is not hovered.
            let over = foreign || self.rolls(p, now) || self.overlays.iter().any(|r| r.contains(p));
            let id = if over { None } else { self.card_at(scene, p).map(|i| id_of(&scene.cards[i].0)) };
            if id != self.hover.0 {
                self.hover = (id, now);
            }
        }
        let zoom = self.zoom;
        let to = self.to_canvas(rect, p);
        // Own (BUGS #328): an end of a link follows the pointer along its card's border, snapping to its marks.
        if let Some(Gesture::End { link, end, card, .. }) = &self.gesture {
            let (link, end, card) = (link.clone(), *end, card.clone());
            let Some((_, a, b)) = links_of(&scene.ws).into_iter().find(|l| l.0 == link) else { return };
            let (Some(fa), Some(fb), Some(f)) = (self.end_frame(scene, &a), self.end_frame(scene, &b), self.end_frame(scene, &card)) else { return };
            let mut pair = self.pinned.get(&link).copied().unwrap_or_else(|| {
                let e = self.link_ends(&link, &fa, &fb);
                [on_border(&fa, (e[0][0], e[0][1]), 0.0), on_border(&fb, (e[1][0], e[1][1]), 0.0)]
            });
            pair[end] = on_border(&f, to, 12.0 / zoom);
            self.pinned.insert(link, pair);
            if let Some(Gesture::End { live, .. }) = &mut self.gesture {
                *live = Some(pair);
            }
            return;
        }
        match &mut self.gesture {
            Some(Gesture::Pan { start, last, moved, .. }) => {
                if !*moved && (p.x - start.x).abs() + (p.y - start.y).abs() > 3.0 {
                    *moved = true;
                    *last = *start;
                }
                if *moved {
                    let d = p - *last;
                    *last = p;
                    self.origin = (self.origin.0 - d.x as f64 / zoom, self.origin.1 - d.y as f64 / zoom);
                    self.glide = None;
                }
            }
            Some(Gesture::Place { start, from, area, .. }) => {
                if area.is_none() && (p.x - start.x).abs() + (p.y - start.y).abs() < 4.0 {
                    return;
                }
                let from = *from;
                let x = (from.0.min(to.0) / GRID).floor() * GRID;
                let y = (from.1.min(to.1) / GRID).floor() * GRID;
                let a = Frame { x, y, width: (from.0.max(to.0) / GRID).ceil() * GRID - x, height: (from.1.max(to.1) / GRID).ceil() * GRID - y };
                *area = Some(a);
                self.placing = Some(a);
            }
            Some(Gesture::Marquee { start, from, area, .. }) => {
                if area.is_none() && (p.x - start.x).abs() + (p.y - start.y).abs() < 4.0 {
                    return;
                }
                let from = *from;
                let a = Frame { x: from.0.min(to.0), y: from.1.min(to.1), width: (to.0 - from.0).abs(), height: (to.1 - from.1).abs() };
                *area = Some(a);
                self.marquee = Some(a);
            }
            Some(Gesture::Region { start, from, area, .. }) => {
                if area.is_none() && (p.x - start.x).abs() + (p.y - start.y).abs() < 4.0 {
                    return;
                }
                let from = *from;
                let a = Frame { x: from.0.min(to.0), y: from.1.min(to.1), width: (to.0 - from.0).abs(), height: (to.1 - from.1).abs() };
                *area = Some(a);
                self.region = Some(a);
            }
            Some(Gesture::Area { link, start, from, zoom: z, moved }) => {
                let (dx, dy) = ((p.x - start.x) as f64 / *z, (p.y - start.y) as f64 / *z);
                if !*moved && dx.abs() + dy.abs() < 2.0 {
                    return;
                }
                *moved = true;
                let f = Frame { x: js_round(from.x + dx), y: js_round(from.y + dy), ..*from };
                self.live.insert(link.clone(), f);
            }
            Some(Gesture::Minimap) => self.minimap_go(scene, p),
            Some(Gesture::Drag { .. }) => self.drag_moved(scene, p, now),
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pressed(&mut self, app: &mut App, ctx: &egui::Context, scene: &mut Scene, p: Pos2, button: PointerButton, m: Modifiers, class: &Class, preferences: &Value) {
        let rect = scene.rect;
        if *class == Class::Foreign || !rect.contains(p) {
            return;
        }
        (self.slide, self.rolling) = (Default::default(), None); // a press stops it where it is
        let over = self.overlays.iter().any(|r| r.contains(p));
        let on_map = self.map_open && minimap::panel(rect).contains(p);
        // The middle button moves the view wherever the press lands in the canvas, the minimap too; as measured, a middle
        // click alone changes nothing; once the view moved, the selection is gone.
        if button == PointerButton::Middle {
            if !over || on_map {
                self.gesture = Some(Gesture::Pan { start: p, last: p, moved: false, end: PanEnd::Middle });
            }
            return;
        }
        // Own (owner request 2026-11-25, BUGS #283): Space held and a left drag moves the view, over cards too, while
        // nothing has the keyboard (a terminal or a field takes the Space as typing).
        // Own (BUGS #429): and so does the pencil's hand.
        let hand = self.tool == Some("draw") && self.drawing.state.tool == "hand";
        if button == PointerButton::Primary && !over && (hand || ctx.input(|i| i.key_down(Key::Space)) && ctx.memory(|m| m.focused().is_none())) {
            self.gesture = Some(Gesture::Pan { start: p, last: p, moved: false, end: PanEnd::Space });
            return;
        }
        if on_map && button == PointerButton::Primary && !minimap::close(rect).contains(p) {
            self.gesture = Some(Gesture::Minimap);
            self.minimap_go(scene, p);
            return;
        }
        // Tilted (the floors view), the plane takes no pointer: the floor pills do.
        if over || self.tilt > 0.0 {
            return;
        }
        // Own (owner report 52): the labels of the regions (a drag moves one, its x removes it).
        if *class == Class::Mine
            && button == PointerButton::Primary
            && let Some((link, _, close)) = self.areas.iter().rev().find(|(_, r, x)| r.contains(p) || x.contains(p)).cloned()
        {
            if close.contains(p) {
                let _ = app.store.change("connection.delete", &scene.id, vec![json!(link)]);
            } else if let Some(from) = ends::regions(&scene.ws).find(|l| l["id"] == link.as_str()).map(ends::region_of) {
                self.gesture = Some(Gesture::Area { link, start: p, from, zoom: self.zoom, moved: false });
            }
            return;
        }
        // Own (owner report 52): a terminal waiting to be linked takes anything: a group by its pill, a card, a drawing
        // (by its box, under the cards), or a region dragged out on the empty canvas. Own (BUGS #105): an extension's
        // terminal too (Warp linked only card by card: no group by its frame or pill, no region).
        if button == PointerButton::Primary
            && let Some(from) = self.connecting.clone().filter(|c| scene.node(c).is_some_and(|n| link_kind(n) == Some("terminal")))
        {
            let world = self.to_canvas(rect, p);
            let reach = 4.0 / self.zoom;
            // Own (owner request 2026-11-19, BUGS #61): a card of a group, or the group's frame, links the whole group.
            let frame_of = |n: &Value| self.frame_of(scene.nodes(), &scene.members, n);
            let target = self.pills.iter().rev().find(|(_, r, _)| r.contains(p)).map(|(g, _, _)| g.clone())
                .or_else(|| self.card_at(scene, p).map(|i| id_of(&scene.cards[i].0)).filter(|id| *id != from).map(|id| ends::group_at(&scene.ws, &from, Some(&id), world, &frame_of).unwrap_or(id)))
                .or_else(|| crate::drawing::touched(&scene.ws, &Frame { x: world.0 - reach, y: world.1 - reach, width: 2.0 * reach, height: 2.0 * reach }).pop())
                .or_else(|| ends::group_at(&scene.ws, &from, None, world, &frame_of));
            if let Some(target) = target {
                self.connecting = None;
                self.aim = None;
                if ends::link(app, &scene.ws, &from, &target).is_ok() {
                    self.pin(app, scene, &from, &target, None, world);
                }
                return;
            }
            if self.card_at(scene, p).is_none() && *class == Class::Mine && p.y >= crate::theme::TITLEBAR_HEIGHT {
                self.gesture = Some(Gesture::Region { terminal: from, start: p, from: world, area: None });
                return;
            }
        }
        // Own (BUGS #328): with fixed ends, an end of a link is taken and moved along its card's border.
        if *class == Class::Mine
            && button == PointerButton::Primary
            && self.connecting.is_none()
            && self.tool.is_none()
            && preferences["linkAnchoring"] == "fixed"
            && let Some((link, end, card)) = self.link_end_at(scene, p)
        {
            self.gesture = Some(Gesture::End { link, end, card, live: None });
            return;
        }
        // Own (BUGS #190): the edge dot of a card: a drag from it links the card to the one it is released on (a click
        // leaves the card waiting to be linked, as its tool bar's link tool does).
        if *class != Class::Foreign
            && button == PointerButton::Primary
            && self.connecting.is_none()
            && self.tool.is_none()
            && let Some(from) = self.handle_at(scene, p)
        {
            self.aim = Some(self.to_canvas(rect, p));
            self.connecting = Some(from.clone());
            self.gesture = Some(Gesture::Handle { from, start: self.to_canvas(rect, p) });
            return;
        }
        // drawing: the layer lies over the cards: the armed tool, the handles and the strokes take the press first.
        if crate::drawing::pressed(&mut self.drawing_view(scene), p, button) {
            // Own (owner report 2026-12-16, BUGS #577): a press that draws takes the keyboard from a terminal, so Ctrl+Z and
            // Ctrl+C reach the drawings (they went to the terminal that last had it).
            if let Some(f) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(f));
            }
            return;
        }
        let left = button == PointerButton::Primary;
        let world = self.to_canvas(rect, p);
        // Own (BUGS #571): a notebook's bar moves its cells, its grip widens them (through its first cell).
        // BUGS #590: a selected cell's resize areas come first: the cells of its last row and column lie on the frame's
        // edges, which took their resizing (it resized the whole notebook).
        let on_cell_edge = scene.cards.iter().any(|(n, c)| self.is_selected(&id_of(n)) && kind_of(n) == "notebookCell"
            && RESIZE.iter().any(|(_, sx, sy)| resize_area(c, *sx, *sy).contains(world.0, world.1)));
        // BUGS #614: connecting, a press anywhere on a notebook links its first cell (the agent reaches them all).
        if left && let Some(from) = self.connecting.clone() && let Some(to) = self.notebook_at(scene, p).filter(|to| *to != from) {
            self.connecting = None;
            self.aim = None;
            let _ = ends::connect(app, &scene.ws, &from, &to);
            return;
        }
        if *class == Class::Mine && left
            && let Some((head, _, handles, chain, _)) = self.notebook_bars.iter().rev()
                .find(|(_, g, hs, _, f)| g.contains(p) || !on_cell_edge && hs.iter().any(|(r, _)| r.contains(p)) || (f.contains(p) && !scene.cards.iter().any(|(n, c)| c.contains(world.0, world.1)
                    // Own (owner report 2026-12-16, BUGS #584): "não consigo redimensionar eles lá dentro": a selected cell's
                    // resize areas (just outside it) are the cell's, not the notebook's empty part.
                    || self.is_selected(&id_of(n)) && RESIZE.iter().any(|(_, sx, sy)| resize_area(c, *sx, *sy).contains(world.0, world.1))))).cloned()
        {
            let free: Vec<String> = chain.iter().filter(|id| scene.node(id).is_some_and(|n| n["isLocked"] != true)).cloned().collect();
            // Own (owner request 2026-12-17, BUGS #590): "redimensionar não tem que ser na barra da diagonal ou na lateral, é
            // em toda borda do grupo": each side and corner of its frame resizes every cell, the pull shared among its
            // columns and rows (BUGS #582/#583).
            if let Some((_, i)) = handles.iter().find(|(r, _)| r.contains(p)).filter(|_| !on_cell_edge) {
                // Own (owner report 2026-12-17, BUGS #595): its columns and rows known at the press: a fast first move came
                // before the layout had told them, undivided, and the notebook jumped for a frame.
                let fallback = preferences["notebookColumns"].as_u64().unwrap_or(1) as usize;
                let columns = crate::cards::notebook_cell::columns_of(&scene.ws, &chain, fallback);
                self.notebook_grip = Some((head.clone(), columns, chain.len().div_ceil(columns.max(1))));
                self.drag_node(scene, &head, p, Some(*i), Some(free));
            } else if let Some(first) = free.first().cloned() {
                // Own (owner report 2026-12-16, BUGS #582): "não consigo clicar na parte vazia do grupo de jupyters": the
                // empty part of its frame moves it as its bar does.
                self.drag_node(scene, &first, p, None, Some(free));
            }
            self.selected = chain;
            return;
        }
        // The pills of the groups lie over everything in the world.
        if *class == Class::Mine
            && let Some((group, _, members)) = self.pills.iter().rev().find(|(_, r, _)| r.contains(p)).cloned()
        {
            if left {
                // The pill moves every unlocked card of the group.
                let free: Vec<String> = members.iter().filter(|id| scene.node(id).is_some_and(|n| n["isLocked"] != true)).cloned().collect();
                if let Some(first) = free.first().cloned() {
                    self.drag_node(scene, &first, p, None, Some(free));
                }
            } else if button == PointerButton::Secondary {
                self.menu = Some((crate::menu::Menu::new(p), MenuOf::Group { id: group, ids: members }));
            }
            return;
        }
        // The resize areas of the selected cards lie over the cards.
        if *class == Class::Mine && left {
            for (node, f) in scene.cards.iter().rev() {
                let id = id_of(node);
                // Own (owner request 2026-11-18): a text block is resized too (its size follows the box).
                if !self.is_selected(&id) || node["isLocked"] == true || (bare(kind_of(node)) && !matches!(kind_of(node), "band" | "textBlock")) {
                    continue;
                }
                if let Some(i) = RESIZE.iter().position(|(_, sx, sy)| resize_area(f, *sx, *sy).contains(world.0, world.1)) {
                    // BUGS #590: a cell of a locked perfect grid takes every cell of it along.
                    let chain = ork_core::cells::chain_of(&scene.ws, &id);
                    let all = kind_of(node) == "notebookCell" && crate::cards::notebook_cell::is_notebook(&scene.ws, &chain) && crate::cards::notebook_cell::layout_of(&scene.ws, &chain).1;
                    self.resize_all = all;
                    let free: Vec<String> = chain.iter().filter(|c| scene.node(c).is_some_and(|n| n["isLocked"] != true)).cloned().collect();
                    self.drag_node(scene, &id, p, Some(i), all.then_some(free));
                    return;
                }
            }
        }
        if let Some(index) = self.card_at(scene, p) {
            let node = scene.cards[index].0.clone();
            let id = id_of(&node);
            if !left {
                return; // the menu of a card opens at the release (contextmenu)
            }
            if let Some(from) = self.connecting.clone().filter(|c| *c != id) {
                self.connecting = None;
                self.aim = None;
                // Own (owner report 2026-11-19, BUGS #92): dropped on a terminal, the terminal's link (ends::resolve).
                let to = self.notebook_of.get(&id).map_or(id.clone(), |(h, _)| h.clone());
                if matches!(ends::connect(app, &scene.ws, &from, &to), Some(Ok(_))) {
                    self.pin(app, scene, &from, &to, None, self.to_canvas(rect, p));
                }
                return;
            }
            // The handle is the header: a drag of it moves the selection that holds the card (as selected before this press).
            let header = paint::header_height(kind_of(&node)) * self.zoom;
            // Own (owner report 2026-11-27, BUGS #363): a band is bare yet has its head (its name and the member's strip,
            // 28 tall): that row moves it, as a card's header does (it could not be dragged at all).
            let on_header = (!bare(kind_of(&node)) || kind_of(&node) == "band") && ((p.y - self.rect_of(rect, &scene.cards[index].1).top()) as f64) < header;
            // A text block is all handle while it is not edited (TextBlockCard's onDragStart); its own press is a kind's.
            // Own (owner request 2026-11-24, BUGS #232): a pasted file (a picture, a video, a PDF) is all handle too: it
            // has nothing else to do with a press for now.
            let handle = match kind_of(&node) {
                "textBlock" => *class != Class::Foreign && !crate::cards::text_block::editing(ctx, &id),
                "file" => *class != Class::Foreign,
                _ => *class == Class::Mine && on_header,
            };
            let ids = if self.is_selected(&id) { Some(self.selected.clone()) } else { None };
            self.select(&id, m.shift);
            if handle && node["isLocked"] != true {
                let mut ids = with_groups(scene.nodes(), ids.unwrap_or_else(|| vec![id.clone()]));
                // Own (owner report 2026-12-16, BUGS #584): "as coisas de dentro escapam pra fora quando estou mexendo": a
                // notebook's cell moved by its header moves its whole notebook; its cells keep their places in it.
                if self.notebook_of.contains_key(&id) {
                    for c in ork_core::cells::chain_of(&scene.ws, &id) {
                        if !ids.contains(&c) && scene.node(&c).is_some_and(|n| n["isLocked"] != true) {
                            ids.push(c);
                        }
                    }
                }
                self.drag_node(scene, &id, p, None, Some(ids));
            }
            return;
        }
        if *class == Class::Mine
            && let Some(link) = self.rope_at(scene, p)
        {
            self.gesture = Some(Gesture::Rope { id: link });
            return;
        }
        if *class != Class::Mine || p.y < crate::theme::TITLEBAR_HEIGHT {
            return; // the strip at the top that moves the window keeps its presses
        }
        match button {
            PointerButton::Primary => {
                if let Some(kind) = self.tool.filter(|t| *t != "draw") {
                    self.gesture = Some(Gesture::Place { kind, start: p, from: world, area: None });
                } else if self.tool.is_none() && self.connecting.is_none() {
                    // A left press on the empty canvas clears the selection; dragged, a box selects what it touches.
                    let kept = if m.shift { self.selected.clone() } else { vec![] };
                    if !m.shift {
                        self.selected.clear();
                    }
                    self.gesture = Some(Gesture::Marquee { start: p, from: world, kept, area: None });
                }
            }
            PointerButton::Secondary => {
                self.gesture = Some(if preferences["rightDragPansCanvas"] == true { Gesture::Pan { start: p, last: p, moved: false, end: PanEnd::Menu } } else { Gesture::MenuOnUp });
            }
            _ => {}
        }
    }

    fn released(&mut self, app: &mut App, scene: &mut Scene, p: Pos2, button: PointerButton) {
        let rect = scene.rect;
        if crate::drawing::released(app, &mut self.drawing_view(scene), p, button) {
            return; // drawing: the stroke or the drag of the layer is stored
        }
        let gesture = self.gesture.take();
        let open_canvas_menu = |c: &mut Canvas| c.menu = Some((crate::menu::Menu::new(p), MenuOf::Canvas { at: c.to_canvas(rect, p) }));
        match gesture {
            Some(Gesture::Pan { moved, end: PanEnd::Middle, .. }) if button == PointerButton::Middle => {
                if moved {
                    self.selected.clear();
                    self.connecting = None;
                }
            }
            Some(Gesture::Pan { moved, end: PanEnd::Menu, .. }) if button == PointerButton::Secondary => {
                if !moved {
                    open_canvas_menu(self);
                }
            }
            Some(Gesture::MenuOnUp) => open_canvas_menu(self),
            Some(Gesture::End { link, live: Some(l), .. }) => {
                let mut all = app.store.state.preferences["linkAnchors"].as_object().cloned().unwrap_or_default();
                all.insert(link, json!(l));
                let _ = app.store.call("preferences.set", vec![json!({ "linkAnchors": all })]);
            }
            Some(Gesture::Handle { from, start }) if button == PointerButton::Primary => {
                // BUGS #593: dropped on a notebook's cell, the link is the notebook's (its first cell: the agent reaches them all).
                if let Some(to) = self.notebook_at(scene, p).or_else(|| self.card_at(scene, p).map(|i| id_of(&scene.cards[i].0))).filter(|to| *to != from) {
                    self.connecting = None;
                    self.aim = None;
                    if matches!(ends::connect(app, &scene.ws, &from, &to), Some(Ok(_))) {
                        self.pin(app, scene, &from, &to, Some(start), self.to_canvas(rect, p));
                    }
                }
            }
            Some(Gesture::Place { kind, from, area, .. }) if button == PointerButton::Primary => {
                self.placing = None;
                self.tool = None;
                match area {
                    Some(a) if a.width >= 2.0 * GRID && a.height >= 2.0 * GRID => {
                        // The least a dragged area gives a new card, as measured: only a portal has one.
                        let least = if kind == "portal" { (400.0, 300.0) } else { (0.0, 0.0) };
                        self.ask(app, scene, kind, Some(from), Some(Frame { width: a.width.max(least.0), height: a.height.max(least.1), ..a }));
                    }
                    _ => self.ask(app, scene, kind, Some(from), None),
                }
            }
            Some(Gesture::Marquee { kept, area, from, .. }) if button == PointerButton::Primary => {
                self.marquee = None;
                // Own (owner request 2026-11-24, BUGS #191): a double click on the empty canvas opens the new terminal's
                // box there (as the terminal tool and a click).
                if area.is_none() {
                    let now = std::time::Instant::now();
                    if self.tap.is_some_and(|(at, q)| now - at < std::time::Duration::from_millis(400) && q.distance(p) < 6.0) {
                        self.tap = None;
                        self.ask(app, scene, "terminal", Some(from), None);
                        return;
                    }
                    self.tap = Some((now, p));
                }
                if let Some(a) = area {
                    let touched = scene.cards.iter().filter(|(_, f)| f.touches(&a)).map(|(n, _)| id_of(n));
                    let mut next = kept;
                    // drawing: the drawings it touches are selected too.
                    for id in touched.chain(crate::drawing::touched(&scene.ws, &a)) {
                        if !next.contains(&id) {
                            next.push(id);
                        }
                    }
                    self.selected = next;
                }
            }
            // Own (owner request 2026-12-02, BUGS #486): cards let go on the archive's box are put away.
            Some(Gesture::Drag { resize: None, starts, moved: true, .. }) if button == PointerButton::Primary && crate::archive::over_box(p) => {
                self.hold = None;
                self.drop_on = None;
                // BUGS #620: they fly into the box from where they are.
                let rects = starts.iter().map(|(id, f)| self.rect_of(scene.rect, self.live.get(id).unwrap_or(f))).collect();
                self.live.clear();
                self.selected.clear();
                crate::archive::archive(app, &scene.id, starts.iter().map(|s| s.0.clone()).collect(), rects);
            }
            Some(Gesture::Drag { node, resize, starts, moved, .. }) if button == PointerButton::Primary => self.drag_released(app, scene, &node, resize, &starts, moved),
            Some(Gesture::Rope { id }) => {
                if self.rope_at(scene, p).as_deref() == Some(id.as_str()) {
                    self.picked = Some((id, p));
                }
            }
            Some(Gesture::Region { terminal, area, .. }) if button == PointerButton::Primary => {
                self.region = None;
                // A click (or a box under two grid cells either way) changes nothing: the mode stays, as on the page.
                if let Some(a) = area.filter(|a| a.width >= 2.0 * GRID && a.height >= 2.0 * GRID && self.connecting.is_some()) {
                    self.connecting = None;
                    self.aim = None;
                    let _ = ends::link_region(app, &scene.ws, &terminal, a, None);
                }
            }
            Some(Gesture::Area { link, moved, .. }) if button == PointerButton::Primary => {
                // The backend has no move of a link: the region is linked again where it was left, then the old link goes.
                if let (true, Some(at)) = (moved, self.live.get(&link).copied())
                    && let Some(old) = ends::regions(&scene.ws).find(|l| l["id"] == link.as_str()).cloned()
                    && ends::link_region(app, &scene.ws, old["terminalId"].as_str().unwrap_or_default(), at, old["name"].as_str().map(str::to_owned)).is_ok()
                {
                    let _ = app.store.change("connection.delete", &scene.id, vec![json!(link)]);
                }
                self.live.remove(&link);
            }
            Some(Gesture::Minimap) => {}
            // BUGS #283: the press of Space and a drag ends with its button (the hand stays while Space is held).
            Some(Gesture::Pan { end: PanEnd::Space, .. }) if button == PointerButton::Primary => {}
            other => {
                self.gesture = other;
                // The menu of a card (contextmenu at the release of the right button on it). Own (BUGS #207): over a page
                // that takes the pointer the page decides first: its own menu, or it asks for the card's (`take_menu_asked`).
                if button == PointerButton::Secondary && self.gesture.is_none() && !self.overlays.iter().any(|r| r.contains(p)) && !crate::webview::page_has_pointer(p)
                    && let Some(i) = self.card_at(scene, p)
                    && scene.rect.contains(p)
                {
                    let id = id_of(&scene.cards[i].0);
                    if menus::has_card_menu(kind_of(&scene.cards[i].0)) && self.modules.kind_on(kind_of(&scene.cards[i].0)) {
                        let many = self.selected.len() >= 2 && self.is_selected(&id);
                        if !many {
                            self.selected = vec![id.clone()];
                        }
                        self.menu = Some((crate::menu::Menu::new(p), MenuOf::Card { id, many }));
                    }
                }
            }
        }
    }

    /// Own (BUGS #656): the wheel still belongs to the view it began to move: no pause yet (or it glides on), and the
    /// pointer where it was (two fingers on a trackpad leave it there).
    fn rolls(&self, p: Pos2, now: f64) -> bool {
        self.rolling.is_some_and(|(at, last)| p.distance(at) <= 10.0 && (now - last < 250.0 || self.slide.gliding()))
    }

    /// Own (BUGS #637): this frame's part of what the wheel and the trackpad moved.
    fn slide_on(&mut self, rect: Rect, ctx: &egui::Context, now: f64) {
        let Some(step) = self.slide.step(now) else { return };
        self.origin = (self.origin.0 + step.by.0 / self.zoom, self.origin.1 + step.by.1 / self.zoom);
        if step.zoom != 1.0 { self.zoom_to(rect, self.zoom * step.zoom, Some(step.about)); }
        ctx.request_repaint();
    }

    /// `step`: the custom zoom step (`zoomStepPercent`), percent points a notch, when it is set.
    #[allow(clippy::too_many_arguments)]
    fn wheel(&mut self, scene: &Scene, p: Pos2, dx: f32, dy: f32, m: Modifiers, step: Option<f64>, now: f64, glides: bool) {
        // With the middle button held the wheel zooms about the pointer, 12 percent points a tick (owner U22), or the
        // custom step (owner report 2026-12-08, BUGS #522: the step set changed only the keys and buttons).
        if matches!(self.gesture, Some(Gesture::Pan { end: PanEnd::Middle, .. })) {
            let s = step.unwrap_or(12.0);
            let z = js_round(self.zoom * 100.0 + if dy < 0.0 { s } else { -s }) / 100.0;
            self.zoom_to(scene.rect, through_100(self.zoom, z), Some(p));
            return;
        }
        if self.map_open && minimap::panel(scene.rect).contains(p) {
            return;
        }
        let rolls = self.rolls(p, now);
        // The card whose content is under the pointer (not its header); none while the view is being moved.
        let body = self.card_at(scene, p).filter(|_| !rolls).map(|i| &scene.cards[i]).filter(|(node, f)| {
            bare(kind_of(node)) || ((p.y - self.rect_of(scene.rect, f).top()) as f64) >= paint::header_height(kind_of(node)) * self.zoom
        }).map(|(node, _)| kind_of(node));
        // Own (owner request 2026-12-07, BUGS #512): Control with the wheel is also a trackpad's pinch (Windows sends it so):
        // it zooms over a card too, but those with a zoom of their own (a sketch, a notebook cell, a page), by as much as
        // it turned: a notch 12 percent (100 is a stop on the way), a pinch's small steps a little each.
        if m.ctrl && !body.is_some_and(|k| matches!(k, "sketch" | "notebookCell" | "portal")) {
            self.rolling = Some((self.rolling.filter(|_| rolls).map_or(p, |r| r.0), now));
            // Own (BUGS #637): a pinch's small steps are given over a few frames.
            if dy.abs() < 100.0 { return self.slide.pinch(WHEEL_ZOOM.powf(-dy as f64 / 100.0), p); }
            let z = match step {
                // Own (BUGS #522): a notch with a custom step moves by it.
                Some(s) => (js_round(self.zoom * 100.0) - (dy as f64 / 100.0).round() * s) / 100.0,
                None => self.zoom * WHEEL_ZOOM.powf(-dy as f64 / 100.0),
            };
            self.zoom_to(scene.rect, through_100(self.zoom, z), Some(p));
            return;
        }
        // A card scrolls its own content.
        if body.is_some() {
            return;
        }
        self.rolling = Some((self.rolling.filter(|_| rolls).map_or(p, |r| r.0), now));
        let sideways = m.shift && dx == 0.0;
        let (dx, dy) = if sideways { (dy, 0.0) } else { (dx, dy) };
        self.slide.push(dx as f64, dy as f64, now, glides);
        self.glide = None;
    }

    #[allow(clippy::too_many_arguments)]
    fn key(&mut self, app: &mut App, scene: &mut Scene, key: Key, m: Modifiers, typing: bool, preferences: &Value, now: f64) {
        let rect = scene.rect;
        if self.drawing.editing.is_some() {
            return; // drawing: the field of a shape's text keeps its keys
        }
        if crate::settings::shortcuts::action_of(key, m, preferences) == Some("zoomToSelection") {
            self.zoom_to_selection(scene, preferences, now);
            return;
        }
        // Own (BUGS #403): Ctrl+P opens the quick search of what can be added (cards, terminals, extensions' apps).
        if m.ctrl && !m.shift && !m.alt && key == Key::P {
            self.palette = Some((String::new(), 0));
            return;
        }
        // Ctrl+T asks for a new terminal, wherever the focus is (but a terminal's screen, which types it).
        if m.ctrl && !m.shift && key == Key::T {
            self.ask(app, scene, "terminal", None, None);
            return;
        }
        // Ctrl+Z takes the last step back, Ctrl+Shift+Z does it again; a text being typed keeps its own undo.
        if m.ctrl && !m.alt && key == Key::Z && !typing {
            if m.shift { self.redo(app, scene) } else { self.undo(app, scene) }
            return;
        }
        if m.ctrl && !m.shift && !m.alt {
            match key {
                Key::Num0 => self.zoom_to(rect, 1.0, None),
                Key::Equals | Key::Plus => self.zoom_step(rect, preferences, 1.0),
                Key::Minus => self.zoom_step(rect, preferences, -1.0),
                _ => {}
            }
            return;
        }
        // Escape leaves the text of a card and clears the selection, the armed tool and the link mode (a terminal's screen
        // keeps its Escape: `input` does not pass it here).
        if key == Key::Escape {
            if matches!(self.gesture, Some(Gesture::Place { .. })) {
                self.gesture = None;
                self.placing = None;
            }
            self.selected.clear();
            self.tool = None;
            self.connecting = None;
            self.aim = None;
            return;
        }
        if typing {
            return;
        }
        // Own (owner request 2026-12-01, BUGS #448): only Delete; a Backspace meant for a selected terminal's text
        // deleted the card.
        if key == Key::Delete {
            self.delete_selected(app, scene);
        }
    }

    /// The selection goes: a drawn stroke at once, as observed (no question); cards are asked about first.
    fn delete_selected(&mut self, app: &mut App, scene: &Scene) {
        if self.selected.is_empty() {
            return;
        }
        let cards = crate::drawing::remove(&mut self.drawing, app, &scene.ws, &self.selected);
        if cards.len() < self.selected.len() {
            self.selected = cards.clone();
        }
        if !cards.is_empty() {
            self.deleting = Some(cards);
        }
    }

    fn select(&mut self, id: &str, shift: bool) {
        if !shift {
            if !(self.is_selected(id) && self.selected.len() == 1) {
                self.selected = vec![id.to_owned()];
            }
        } else if let Some(i) = self.selected.iter().position(|s| s == id) {
            self.selected.remove(i);
        } else {
            self.selected.push(id.to_owned());
        }
    }

    /// Starts moving the cards `only` (the selection that holds `id`, or it alone), or resizing `id` from area `resize`.
    fn drag_node(&mut self, scene: &Scene, id: &str, p: Pos2, resize: Option<usize>, only: Option<Vec<String>>) {
        let ids = only.unwrap_or_else(|| vec![id.to_owned()]);
        // BUGS #584: a notebook's corner resizes all its cells at once.
        let ids = if resize.is_some() && self.notebook_grip.is_none() && !self.resize_all { vec![id.to_owned()] } else { ids };
        let starts: Vec<(String, Frame)> = scene.nodes().iter().filter(|n| ids.contains(&id_of(n))).map(|n| (id_of(n), self.frame_of(scene.nodes(), &scene.members, n))).collect();
        let grab = scene.cards.iter().find(|(n, _)| n["id"] == id).map(|(_, f)| {
            let r = self.rect_of(scene.rect, f);
            (((p.x - r.left()) / r.width()).clamp(0.0, 1.0) as f64, ((p.y - r.top()) / r.height()).clamp(0.0, 1.0) as f64)
        }).unwrap_or((0.5, 0.5));
        self.gesture = Some(Gesture::Drag { node: id.to_owned(), resize, starts, start: p, zoom: self.zoom, grab, moved: false });
    }

    fn drag_moved(&mut self, scene: &Scene, p: Pos2, now: f64) {
        let grip = self.notebook_grip.clone();
        let Some(Gesture::Drag { node, resize, starts, start, zoom, grab, moved }) = &mut self.gesture else { return };
        let (dx, dy) = ((p.x - start.x) as f64 / *zoom, (p.y - start.y) as f64 / *zoom);
        // Own (BUGS #582): a notebook's right edge pulled: every column widens, so each takes its share of the pull.
        let (dx, dy) = match grip.clone() {
            Some((head, columns, rows)) if head == *node && resize.is_some() => (dx / columns.max(1) as f64, dy / rows.max(1) as f64),
            _ => (dx, dy),
        };
        if !*moved && dx.abs() + dy.abs() < 2.0 {
            return;
        }
        *moved = true;
        let kind = scene.node(node).map(kind_of).unwrap_or_default().to_owned();
        let frames: Vec<(String, Frame)> = starts.iter().map(|(id, f)| {
            let Some(r) = *resize else { return (id.clone(), Frame { x: snap(f.x + dx), y: snap(f.y + dy), ..*f }) };
            // The side that is dragged moves; the opposite side stays, also when the smallest size is reached.
            let (_, sx, sy) = RESIZE[r];
            let least = min_size(&kind);
            let width = least.0.max(js_round(f.width + sx * dx));
            let height = least.1.max(js_round(f.height + sy * dy));
            (id.clone(), Frame { x: if sx < 0.0 { f.x + f.width - width } else { f.x }, y: if sy < 0.0 { f.y + f.height - height } else { f.y }, width, height })
        }).collect();
        // One card moved by itself, held with its centre inside the card on top there: a terminal over a band, a loose
        // note over a stack of notes.
        let takes = match kind.as_str() {
            "terminal" if resize.is_none() && starts.len() == 1 && !scene.members.contains_key(node.as_str()) && self.modules.on("bands") => Some("band"),
            "stickyNote" if resize.is_none() && starts.len() == 1 && !scene.members.contains_key(node.as_str()) => Some("noteStack"),
            // Own (owner request 2026-11-18): a stack over a stack too; the desktop merges them (noteStack.drop).
            "noteStack" if resize.is_none() && starts.len() == 1 => Some("noteStack"),
            _ => None,
        };
        let under = takes.and_then(|_| {
            let mine = frames.iter().find(|(id, _)| id == node)?.1;
            let (cx, cy) = (mine.x + mine.width / 2.0, mine.y + mine.height / 2.0);
            scene.cards.iter().rev().filter(|(n, _)| n["id"] != node.as_str()).find(|(_, f)| f.contains(cx, cy))
        });
        // Own (BUGS #608): a custom notebook resized as a whole: its cells keep their places relative to each other, the
        // gaps growing with them.
        let free = grip.as_ref().filter(|g| g.0 == *node && resize.is_some()).is_some_and(|_| {
            let chain = ork_core::cells::chain_of(&scene.ws, node);
            !crate::cards::notebook_cell::layout_of(&scene.ws, &chain).0
        });
        let frames: Vec<(String, Frame)> = if !free { frames } else {
            let (ax, ay) = starts.iter().fold((f64::MAX, f64::MAX), |m, (_, f)| (m.0.min(f.x), m.1.min(f.y)));
            frames.into_iter().zip(starts.iter()).map(|((id, f), (_, s))| (id, Frame { x: ax + (s.x - ax) * f.width / s.width.max(1.0), y: ay + (s.y - ay) * f.height / s.height.max(1.0), ..f })).collect()
        };
        let over = under.filter(|u| Some(kind_of(&u.0)) == takes).map(|u| DropOn { id: node.clone(), target: id_of(&u.0), at: *grab });
        // BUGS #437: over a loose note, a hold of HOLD_MS (see `input`) offers to put them in a Fichário.
        let note = under.filter(|u| takes == Some("noteStack") && kind_of(&u.0) == "stickyNote").map(|u| id_of(&u.0));
        match note {
            Some(t) if self.hold.as_ref().is_some_and(|h| h.0.target == t) => {}
            Some(t) => self.hold = Some((DropOn { id: node.clone(), target: t, at: *grab }, now)),
            None => self.hold = None,
        }
        let held = self.drop_on.take().filter(|d| self.hold.as_ref().is_some_and(|h| h.0.target == d.target));
        let over = over.or(held);
        if over.as_ref().map(|o| &o.target) != self.drop_on.as_ref().map(|o| &o.target) && kind == "terminal" {
            // The band shows the terminal as a row that is arriving: its card is told which one, and when it is gone.
            self.asks.push(("ork-band-arriving", json!({ "bandId": over.as_ref().map(|o| o.target.clone()), "terminalId": over.as_ref().map(|_| node.clone()) })));
        }
        self.drop_on = over;
        self.live = frames.into_iter().collect();
    }

    /// Own (owner report 2026-12-17, BUGS #597): "se der zoom out e fizer bem, ainda acontece": the last move of a drag
    /// can come in the frame it ends, after the notebooks were laid out for that frame: the cells were stored where that
    /// move alone put them (crossing, more the further it went) and laid out again a frame later. The notebooks touched are
    /// laid out over the live places once more before anything is stored.
    fn settle_notebooks(&mut self, preferences: &Value, scene: &Scene, whole: bool) {
        use crate::cards::notebook_cell as nb;
        let fallback = preferences["notebookColumns"].as_u64().unwrap_or(1) as usize;
        let grows = |n: &Value| preferences["growsByKind"]["notebookCell"].as_bool().or_else(|| n["content"]["notebookCell"]["grow"].as_bool()).unwrap_or(false);
        let touched: Vec<Vec<String>> = ork_core::cells::chains(&scene.ws).into_iter().filter(|c| nb::is_notebook(&scene.ws, c) && c.iter().any(|id| self.live.contains_key(id))).collect();
        for chain in touched.into_iter().filter(|c| nb::layout_of(&scene.ws, c).0) {
            let mut frames: Vec<Frame> = chain.iter().filter_map(|id| scene.node(id).map(|n| (id, n))).map(|(id, n)| {
                let mut f = self.live.get(id).copied().unwrap_or_else(|| self.frame_of(scene.nodes(), &scene.members, n));
                if whole && grows(n) {
                    f.height = Frame::of(&n["frame"]).height;
                }
                f
            }).collect();
            if frames.len() != chain.len() {
                continue;
            }
            let uniform = nb::layout_of(&scene.ws, &chain).0;
            let sizes: Vec<(f64, f64)> = frames.iter().map(|f| if uniform { (frames[0].width, frames[0].height) } else { (f.width, f.height) }).collect();
            let placed = nb::grid((frames[0].x, frames[0].y), &sizes, nb::columns_of(&scene.ws, &chain, fallback));
            for (j, id) in chain.iter().enumerate() {
                frames[j] = Frame { x: placed[j].0, y: placed[j].1, width: sizes[j].0, height: sizes[j].1 };
                self.live.insert(id.clone(), frames[j]);
            }
        }
    }

    fn drag_released(&mut self, app: &mut App, scene: &Scene, node: &str, resize: Option<usize>, starts: &[(String, Frame)], moved: bool) {
        self.hold = None;
        if moved && scene.node(node).is_some_and(|n| kind_of(n) == "notebookCell") {
            let preferences = app.store.state.preferences.clone();
            self.settle_notebooks(&preferences, scene, resize.is_some() && starts.len() > 1);
        }
        self.resize_all = false;
        // BUGS #590: one cell of an unlocked perfect grid resized: the grid turns custom (each cell its own size).
        if moved && resize.is_some() && starts.len() == 1 && scene.node(node).is_some_and(|n| kind_of(n) == "notebookCell") {
            let chain = ork_core::cells::chain_of(&scene.ws, node);
            if crate::cards::notebook_cell::is_notebook(&scene.ws, &chain) && crate::cards::notebook_cell::layout_of(&scene.ws, &chain) == (true, false)
                && let Some(head) = chain.first()
            {
                let _ = app.store.change("node.patch", &scene.id, vec![json!(head), json!({ "content": { "kind": "notebookCell", "patch": { "layout": "custom" } } })]);
            }
        }
        if let Some(into) = self.drop_on.take() {
            // Dropped there: the terminal joins the band, the note joins the stack; its place on the canvas is not stored.
            self.live.clear();
            self.selected = vec![into.target.clone()];
            let terminal = scene.node(node).map(kind_of) == Some("terminal");
            if terminal {
                self.asks.push(("ork-band-arriving", json!({ "bandId": null, "terminalId": null })));
            }
            // BUGS #437: on a loose note both go in a new Fichário where that note is, the one held in front.
            if let Some(target) = scene.node(&into.target).filter(|n| kind_of(n) == "stickyNote").map(|n| self.frame_of(scene.nodes(), &scene.members, n))
                && let Some(mine) = starts.first().map(|s| s.1)
            {
                let _ = app.store.change("node.setFrame", &scene.id, vec![json!(node), Frame { x: target.x, y: target.y, ..mine }.json()]);
                self.selected.clear();
                let _ = app.store.change("noteStack.create", &scene.id, vec![json!([node, into.target])]);
                return;
            }
            let _ = if terminal {
                app.store.change("band.addMembers", &scene.id, vec![json!(into.target), json!([node]), json!(true)])
            } else {
                app.store.change("noteStack.drop", &scene.id, vec![json!(into.target), json!(node)])
            };
            return;
        }
        // Own (owner request 2026-11-18, item 39): a group moved (by its pill or by a card of it) is one step of Ctrl+Z.
        let grouped = resize.is_none() && starts.len() > 1 && starts.iter().any(|(id, _)| scene.node(id).is_some_and(|n| n["groupId"].is_string()));
        if moved && grouped {
            let placed: Vec<(String, Frame)> = starts.iter().filter_map(|(id, _)| Some((id.clone(), *self.live.get(id)?))).collect();
            self.history.0.push(Step::Frames { was: starts.to_vec(), placed });
            self.history.1.clear();
        }
        // Own (owner report 2026-12-17, BUGS #592): "mexer nas células voltou a piscar onde estava e depois atualizar de novo
        // para a posição": the notebook cells the live layout moved are stored where they were shown, at once (they waited
        // for their own paint, a frame later, and showed their old place in between).
        if moved {
            let held: Vec<String> = starts.iter().map(|(id, _)| id.clone()).collect();
            for (id, frame) in self.live.iter().filter(|(id, _)| !held.contains(id) && scene.node(id).is_some_and(|n| kind_of(n) == "notebookCell")) {
                let _ = app.store.change("node.setFrame", &scene.id, vec![json!(id), frame.json()]);
            }
        }
        if moved {
            for (id, _) in starts {
                let Some(frame) = self.live.get(id).copied() else { continue };
                let band = scene.node(id).map(kind_of) == Some("band");
                let _ = match (band, resize.is_some()) {
                    (true, true) => app.store.change("band.resize", &scene.id, vec![json!(id), frame.json()]),
                    (true, false) => app.store.change("band.move", &scene.id, vec![json!(id), json!({ "x": num(frame.x), "y": num(frame.y) })]),
                    _ => app.store.change("node.setFrame", &scene.id, vec![json!(id), frame.json()]),
                };
            }
        }
        self.live.clear();
    }

    /// A card kind that asks something first opens its form; any other is made at once.
    fn ask(&mut self, app: &mut App, scene: &Scene, kind: &str, at: Option<(f64, f64)>, frame: Option<Frame>) {
        // Own (owner request 2026-11-29, BUGS #401): Design is FigCraft in its card.
        if kind == "design" {
            crate::extensions::open_design(app, at);
            return;
        }
        if cards_has_form(kind) {
            self.form = Some((kind.to_owned(), at, frame));
        } else {
            self.add(app, scene, kind, &json!({}), at, frame);
        }
    }

    /// A new card of `kind`, centred on `at` (or the middle of the view); a bare card starts at the point itself.
    fn add(&mut self, app: &mut App, scene: &Scene, kind: &str, fields: &Value, at: Option<(f64, f64)>, frame: Option<Frame>) -> Option<String> {
        // A text placed by a dragged area takes its size from the area's height (owner, 2026-11-18), at its top left.
        let sized;
        let fields = match frame {
            Some(a) if kind == "textBlock" => {
                sized = json!({ "fontSize": crate::cards::text_block::font_size_for(a.height) });
                &sized
            }
            _ => fields,
        };
        // newNode: the card is made with the node's id, so a terminal's id (what its connections name) is the node's.
        let mut context = fields.clone();
        context["id"] = json!(ork_core::random_uuid());
        // ponytail: a kind whose module has no `create` yet cannot be made (newNode needs its fields).
        let ((width, height), fields) = crate::cards::create(app, kind, &context)?;
        let point = at.unwrap_or(self.view_centre(scene.rect));
        let mut f = Frame { x: 0.0, y: 0.0, width, height };
        match (frame, bare(kind) && kind != "band") {
            (Some(a), true) => (f.x, f.y) = (a.x, a.y),
            (Some(a), false) => f = a,
            (None, true) => (f.x, f.y) = point,
            (None, false) => (f.x, f.y) = (snap(point.0 - width / 2.0), snap(point.1 - height / 2.0)),
        }
        self.create(app, scene, kind, fields, f)
    }

    /// newNode + node.create: the card of `kind` with `fields` at `f`, over every other, selected. Answers its id.
    fn create(&mut self, app: &mut App, scene: &Scene, kind: &str, mut fields: Value, f: Frame) -> Option<String> {
        let id = fields["id"].as_str().map(str::to_owned).unwrap_or_else(ork_core::random_uuid);
        if fields.get("id").is_some() {
            fields["id"] = json!(id); // a note made without a context takes the node's id too
        }
        let empty_note = kind == "stickyNote" && ["text", "fileName"].iter().all(|k| fields[k].as_str().unwrap_or_default().is_empty());
        let stamp = ork_store::iso_now();
        // The workspace as it is now: several cards may be made in one frame.
        let now = app.store.state.workspaces.iter().find(|w| w["id"] == scene.id.as_str()).unwrap_or(&scene.ws);
        let z = now["nodes"].as_array().into_iter().flatten().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
        let node = json!({ "id": id, "frame": f.json(), "zIndex": z, "isLocked": false, "isRedacted": false, "groupId": null,
            "createdAt": stamp, "lastModifiedAt": stamp, "content": { "kind": kind, kind: fields } });
        app.store.change("node.create", &scene.id, vec![node]).ok()?;
        self.selected = vec![id.clone()];
        if kind == "textBlock" {
            self.editing = Some(id.clone());
        }
        // Own (BUGS #629): an empty note is there to be written in.
        if empty_note {
            app.editors.focus = Some(id.clone());
        }
        Some(id)
    }

    /// Own (owner request 2026-11-18, item 53): Ctrl+V on the canvas (nothing else has the keyboard) places what was copied
    /// where the pointer is, or in the middle of the view: files copied in the file manager as the attach tool places them
    /// (a picture as an image card of its own size, a Markdown or text file as a note), a copied picture as an image card
    /// (saved as a PNG in the workspace's media folder), a copied text as a note with that text.
    /// ponytail: the original app, the behaviour to copy, could not be observed (it is gone from the owner's repo); this is the
    /// attach flow of the page applied to the clipboard.
    fn paste(&mut self, app: &mut App, ctx: &egui::Context, scene: &Scene, events: &[Event]) {
        let injected = events.iter().any(|e| matches!(e, Event::Key { key: Key::V, pressed: true, modifiers, .. } if modifiers.command));
        let down = ctx.input(|i| i.focused) && crate::desktop_host::os::paste_keys_down();
        let pressed = (down && !self.paste_down) || injected;
        self.paste_down = down;
        // Own (owner report 2026-12-01, BUGS #464): with one terminal selected, a paste is that terminal's even when its
        // screen had lost the keyboard (after Win+V's clipboard history, a paste made a note): the screen takes the keyboard
        // now and reads the same paste as it is drawn, later in this frame.
        let terminal = (self.selected.len() == 1).then(|| scene.node(&self.selected[0])).flatten().filter(|n| kind_of(n) == "terminal").and_then(|n| n["content"]["terminal"]["id"].as_str());
        if let Some(t) = terminal && (pressed || events.iter().any(|e| matches!(e, Event::Paste(_) | Event::PasteImage(_)))) {
            ctx.memory_mut(|m| m.request_focus(crate::terminal_view::focus_id(t)));
            return;
        }
        let at = ctx.pointer_latest_pos().filter(|p| scene.rect.contains(*p)).map(|p| self.to_canvas(scene.rect, p)).unwrap_or(self.view_centre(scene.rect));
        for event in events {
            match event {
                Event::PasteImage(image) => {
                    if let Some(path) = save_png(app, &scene.id, image) {
                        self.attach(app, scene, &[path], at);
                    }
                }
                // Own (owner report 2026-12-16, BUGS #577): drawings copied with Ctrl+C are made again at the pointer, selected.
                Event::Paste(text) if text.contains("\"orkestri\":\"drawings\"") => {
                    if let Some(made) = crate::drawing::paste(&mut self.drawing, app, &scene.id, text, [at.0, at.1]) {
                        self.selected = made;
                    }
                }
                // Own (owner request 2026-11-27, BUGS #371): a pasted web address opens a portal at it.
                Event::Paste(text) if web_address(text).is_some() => {
                    let url = web_address(text).unwrap_or_default();
                    let name = url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or_default().to_owned();
                    self.add(app, scene, "portal", &json!({ "name": name, "url": url }), Some(at), None);
                }
                Event::Paste(text) if !crate::desktop_host::copied_files(text).is_empty() => drop(self.attach(app, scene, &crate::desktop_host::copied_files(text), at)),
                Event::Paste(text) if !text.trim().is_empty() => self.note_of(app, scene, "", text, at),
                // Own (owner request 2026-11-25, BUGS #293): Ctrl+C on a picture card puts the picture in the clipboard.
                Event::Copy => {
                    // Own (owner report 2026-12-16, BUGS #577): the selected drawings go to the clipboard, for Ctrl+V.
                    let drawings: Vec<Value> = scene.ws["drawings"].as_array().into_iter().flatten().filter(|d| self.selected.iter().any(|id| d["id"] == id.as_str())).cloned().collect();
                    if !drawings.is_empty() {
                        ctx.copy_text(crate::drawing::model::clip_of(&drawings));
                    }
                    let file = self.selected.iter().filter_map(|id| scene.node(id)).find_map(|n| crate::cards::file::picture_file(app, &scene.id, n));
                    if let Some(picture) = file.and_then(|f| image::open(f).ok()).map(|i| i.to_rgba8()) {
                        let mut png = std::io::Cursor::new(Vec::new());
                        if picture.write_to(&mut png, image::ImageFormat::Png).is_ok()
                            && let Err(e) = crate::desktop_host::os::clipboard_picture(png.get_ref(), picture.width(), picture.height(), picture.as_raw())
                        {
                            eprintln!("picture not copied: {e}");
                        }
                    }
                }
                _ => {}
            }
        }
        // Files copied in the file manager come with no text and no picture: egui sends nothing for them.
        if pressed && !events.iter().any(|e| matches!(e, Event::PasteImage(_) | Event::Paste(_))) {
            let files = crate::desktop_host::os::clipboard_files();
            if !files.is_empty() {
                self.attach(app, scene, &files, at);
            }
        }
    }

    /// Own (owner report 2026-12-22, BUGS #640: "não consigo colocar imagem do meu pc pra lá"): files of the file manager let
    /// go on the canvas are placed there, as the attach tool does. A terminal, a note and a checklist take their own.
    fn dropped(&mut self, app: &mut App, ctx: &egui::Context, scene: &Scene) {
        if ctx.input(|i| i.raw.dropped_files.is_empty()) { return; }
        let Some(p) = crate::desktop_host::dropped_at(ctx).filter(|p| scene.rect.contains(*p) && !self.overlays.iter().any(|r| r.contains(*p))) else { return };
        let at = self.to_canvas(scene.rect, p);
        let under = scene.nodes().iter().filter(|n| { let f = self.frame_of(scene.nodes(), &scene.members, n); at.0 >= f.x && at.0 <= f.x + f.width && at.1 >= f.y && at.1 <= f.y + f.height })
            .max_by_key(|n| n["zIndex"].as_i64());
        if under.is_some_and(|n| matches!(kind_of(n), "terminal" | "stickyNote" | "checklist")) { return; }
        let files = crate::desktop_host::dropped_in(ctx, scene.rect);
        self.attach(app, scene, &files, at);
    }

    /// `attach`: the files chosen with the attach tool, from the middle of the view, each 24 lower and to the right.
    /// A Markdown or text file becomes a note with its text; any other a file card of its path, 200 by 160, a PNG of its
    /// own size (as observed). ponytail: only a PNG is measured (its header), as file.rs only draws PNG pictures.
    fn attach(&mut self, app: &mut App, scene: &Scene, paths: &[String], at: (f64, f64)) -> Vec<String> {
        let mut made = vec![];
        for (i, path) in paths.iter().enumerate() {
            let point = (at.0 + i as f64 * 24.0, at.1 + i as f64 * 24.0);
            let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let lower = name.to_lowercase();
            if lower.ends_with(".md") || lower.ends_with(".txt") {
                self.attach_note(app, scene, path, &name, point);
                continue;
            }
            // Own (BUGS #634): on another computer's canvas it is handed over first (`landed` makes its card).
            if crate::coop::of(&scene.id).is_some() {
                crate::coop::hand_to(&scene.id, true, vec![path.clone()], point);
                continue;
            }
            // Own (owner request 2026-11-27, BUGS #368): a web page (.html) opens in a portal at its place on this computer.
            if lower.ends_with(".html") || lower.ends_with(".htm") {
                let url = format!("file:///{}", path.replace('\\', "/").trim_start_matches('/'));
                made.extend(self.add(app, scene, "portal", &json!({ "name": name, "url": url }), Some(point), None));
                continue;
            }
            let (width, height) = png_size(path).unwrap_or((200.0, 160.0));
            let fields = json!({ "displayName": name, "storageMode": { "kind": "referenced", "originalPath": path }, "size": { "width": width, "height": height } });
            made.extend(self.add(app, scene, "file", &fields, Some(point), None));
        }
        made
    }

    /// `attachNote`: a managed note of 300 by 250 around `point` with the file's text. A Markdown file keeps its name, a
    /// plain one is shown raw and named from its first line, unless a note of the workspace already answers to that name.
    fn attach_note(&mut self, app: &mut App, scene: &Scene, path: &str, name: &str, point: (f64, f64)) {
        let Ok(bytes) = std::fs::read(path) else { return };
        self.note_of(app, scene, name, &String::from_utf8_lossy(&bytes), point);
    }

    /// The note of a text: of a file named `name` (a Markdown one keeps its name), or a pasted one (`name` empty).
    fn note_of(&mut self, app: &mut App, scene: &Scene, name: &str, text: &str, point: (f64, f64)) {
        let text: String = text.chars().take(1_000_000).collect();
        let plain = !name.to_lowercase().ends_with(".md");
        let wanted = if plain { note_name(&text) } else { name.to_owned() };
        let (_, mut fields) = crate::cards::sticky_note::create(app, &json!({}));
        if plain {
            fields["isPreviewing"] = json!(false);
        }
        let taken = scene.nodes().iter().any(|n| n["content"]["stickyNote"]["fileName"].as_str().is_some_and(|f| f.to_lowercase() == wanted.to_lowercase()));
        if !wanted.is_empty() && !taken && wanted.chars().count() <= 200 {
            fields["fileName"] = json!(wanted);
        }
        let f = Frame { x: snap(point.0 - 150.0), y: snap(point.1 - 125.0), width: 300.0, height: 250.0 };
        if let Some(id) = self.create(app, scene, "stickyNote", fields, f) {
            let _ = app.store.change("note.write", &scene.id, vec![json!(id), json!(text)]);
            app.editors.open.remove(&id); // read again from its file when drawn
        }
    }

    fn rope_at(&self, scene: &Scene, p: Pos2) -> Option<String> {
        let reach = (7.0 * self.zoom) as f32;
        let rect = scene.rect;
        for (id, a, b) in links_of(&scene.ws) {
            let (Some(fa), Some(fb)) = (self.end_frame(scene, &a), self.end_frame(scene, &b)) else { continue };
            let points = self.link_points(&id, fa, fb, rect);
            if points.windows(2).any(|w| distance_to_segment(p, w[0], w[1]) <= reach) {
                return Some(id);
            }
        }
        None
    }

    fn minimap_go(&mut self, scene: &Scene, p: Pos2) {
        let view = Frame { x: self.origin.0, y: self.origin.1, width: scene.rect.width() as f64 / self.zoom, height: scene.rect.height() as f64 / self.zoom };
        let frames: Vec<Frame> = scene.nodes().iter().map(|n| self.frame_of(scene.nodes(), &scene.members, n)).collect();
        let map = minimap::fit(&frames, &view);
        let surface = minimap::surface(scene.rect);
        let (x, y) = map.point((p.x - surface.left()) as f64, (p.y - surface.top()) as f64);
        (self.glide, self.slide) = (None, Default::default());
        self.origin = minimap::centred_on((x, y), &view);
    }

    /// The camera glide, the tilt of the floors view, the ropes and the store of the camera, a frame at a time.
    fn animate(&mut self, app: &mut App, ctx: &egui::Context, now: f64) {
        if let Some(g) = &self.glide {
            let t = ((now - g.started) / GLIDE_MS).clamp(0.0, 1.0);
            let k = t * (2.0 - t);
            let between = |a: f64, b: f64| a + (b - a) * k;
            self.zoom = between(g.from.1, g.to.1);
            self.origin = (between(g.from.0.0, g.to.0.0), between(g.from.0.1, g.to.0.1));
            if t >= 1.0 {
                self.glide = None;
            }
            ctx.request_repaint();
        }
        let target = if self.floors_open { 1.0 } else { 0.0 };
        if self.tilt != target {
            let v = tilt::spring(self.tilt_from.0, target, ((now - self.tilt_from.1) / 1000.0) as f32, 11.0);
            self.tilt = if (v - target).abs() < 0.001 { target } else { v };
            ctx.request_repaint();
        }
        // The camera is stored a moment after it stops moving.
        if (self.origin, self.zoom) != self.last_camera {
            self.last_camera = (self.origin, self.zoom);
            self.moved_at = now;
        }
        if !self.waits && (self.origin, self.zoom) != self.saved {
            if now - self.moved_at >= CAMERA_STORE_MS {
                self.saved = (self.origin, self.zoom);
                let _ = app.store.call("workspace.setCamera", vec![json!(self.workspace), json!({ "x": self.origin.0, "y": self.origin.1 }), json!(self.zoom)]);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(CAMERA_STORE_MS as u64));
            }
        }
        if let (Some(id), at) = (&self.hover.0, self.hover.1)
            && app.store.state.preferences["focusNodeOnHover"] == true
            && now - at >= 400.0
            && !self.is_selected(id)
        {
            self.selected = vec![id.clone()];
        }
    }

    fn undo(&mut self, app: &mut App, scene: &Scene) {
        let Some(mut step) = self.history.0.pop() else { return };
        self.replay(app, scene, &mut step, true);
        self.history.1.push(step);
    }
    fn redo(&mut self, app: &mut App, scene: &Scene) {
        let Some(mut step) = self.history.1.pop() else { return };
        self.replay(app, scene, &mut step, false);
        self.history.0.push(step);
    }
    fn replay(&mut self, app: &mut App, scene: &Scene, step: &mut Step, back: bool) {
        match step {
            // drawing: the drawings go back as they were (or again as they became); one made again has a new id, renamed in
            // every step so the others still find it.
            Step::Drawings(was, now) => {
                let renamed = if back { crate::drawing::restore(app, &scene.id, now, was) } else { crate::drawing::restore(app, &scene.id, was, now) };
                for step in std::iter::once(&mut *step).chain(self.history.0.iter_mut()).chain(self.history.1.iter_mut()) {
                    if let Step::Drawings(was, now) = step {
                        crate::drawing::model::rename(was, &renamed);
                        crate::drawing::model::rename(now, &renamed);
                    }
                }
            }
            Step::Cards { nodes, links } if back => {
                for node in nodes.iter() {
                    let _ = app.store.change("node.create", &scene.id, vec![node.clone()]);
                }
                for (a, b) in links.iter() {
                    let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"] == scene.id.as_str()).cloned() else { break };
                    let _ = ends::connect(app, &ws, a, b);
                }
            }
            Step::Cards { nodes, .. } => {
                let ids: Vec<Value> = nodes.iter().map(|n| n["id"].clone()).collect();
                let _ = app.store.change("node.deleteMany", &scene.id, vec![json!(ids)]);
            }
            Step::Groups { before, after } => {
                let _ = app.store.change("group.restore", &scene.id, vec![if back { before.clone() } else { after.clone() }]);
            }
            Step::Frames { was, placed } => {
                for (id, frame) in if back { was } else { placed } {
                    let Some(node) = scene.node(id) else { continue };
                    let _ = if kind_of(node) == "band" {
                        app.store.change("band.move", &scene.id, vec![json!(id), json!({ "x": num(frame.x), "y": num(frame.y) })])
                    } else {
                        app.store.change("node.setFrame", &scene.id, vec![json!(id), frame.json()])
                    };
                }
            }
        }
    }
}

/// Own (owner request 2026-11-18, item 39): a card of a group (of two or more cards) is moved with every unlocked card
/// of its group, as the group's pill moves them, until the group is dissolved. On the page a card dragged by itself moves
/// alone (Canvas.jsx `dragNode`). `ids` are the cards the drag moves without groups; the answer adds their groups.
fn with_groups(nodes: &[Value], mut ids: Vec<String>) -> Vec<String> {
    let groups: Vec<Value> = nodes.iter().filter(|n| ids.contains(&id_of(n)) && n["groupId"].is_string()).map(|n| n["groupId"].clone()).collect();
    for group in groups {
        let members: Vec<&Value> = nodes.iter().filter(|n| n["groupId"] == group).collect();
        if members.len() < 2 {
            continue;
        }
        for m in members.into_iter().filter(|n| n["isLocked"] != true) {
            let id = id_of(m);
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

fn cards_has_form(kind: &str) -> bool {
    crate::cards::has_form(kind)
}

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() == 0.0 { 0.0 } else { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) };
    (a + ab * t - p).length()
}

/// crypto.randomUUID: a version 4 id from the system's random source.
/// The name of a note made from a plain text file (`attachNote`, own rule): its first line that is not blank, in lower
/// case, every run of other characters than letters and digits one dash, at most 40 characters; "" when there is none.
fn note_name(text: &str) -> String {
    let line = text.split('\n').find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_lowercase();
    let mut out = String::new();
    for c in line.chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let cut: String = out.trim_matches('-').chars().take(40).collect();
    let cut = cut.trim_end_matches('-');
    if cut.is_empty() { String::new() } else { format!("{cut}.md") }
}

/// Own (BUGS #371): pasted text that is one web address alone (http or https, no spaces), as the portal opens it.
fn web_address(text: &str) -> Option<String> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    ((lower.starts_with("http://") || lower.starts_with("https://")) && !t.contains(char::is_whitespace) && t.len() <= 4000 && t.split("://").nth(1).is_some_and(|r| !r.is_empty()))
        .then(|| t.to_owned())
}

pub(crate) use crate::cards::terminal::composer::save_picture as save_png;

/// The size of a PNG picture from its header (IHDR), at least 40 by 40 (`pictureSize`).
fn png_size(path: &str) -> Option<(f64, f64)> {
    use std::io::Read;
    let mut head = [0u8; 24];
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    if head[..8] != *b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let be = |i: usize| u32::from_be_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]) as f64;
    Some((be(16).max(40.0), be(20).max(40.0)))
}



/// The camera (origin, zoom) that shows every frame in `view` with a margin, at most at 100%; none without frames.
fn whole(frames: &[Frame], view: Rect) -> Option<((f64, f64), f64)> {
    let (l, t) = frames.iter().fold((f64::MAX, f64::MAX), |(l, t), f| (l.min(f.x), t.min(f.y)));
    let (r, b) = frames.iter().fold((f64::MIN, f64::MIN), |(r, b), f| (r.max(f.x + f.width), b.max(f.y + f.height)));
    if frames.is_empty() || r <= l || b <= t {
        return None;
    }
    let (w, h) = (view.width() as f64, view.height() as f64);
    let zoom = ((w / (r - l)).min(h / (b - t)) * 0.9).clamp(ZOOM_MIN, 1.0);
    Some((((l + r) / 2.0 - w / 2.0 / zoom, (t + b) / 2.0 - h / 2.0 / zoom), zoom))
}

#[cfg(test)]
mod tests {
    /// The frames until the wheel's movement is given whole.
    fn settle(c: &mut Canvas, scene: &Scene) {
        let ctx = egui::Context::default();
        for i in 0..100 { c.slide_on(scene.rect, &ctx, i as f64 * 16.0); }
    }

    // BUGS #512: a pinch (Control with small wheel steps) zooms by as much as it turned, through 100% without being
    // caught there; a notch of the wheel is still 12 percent; over a terminal it zooms too.
    #[test]
    fn a_pinch_zooms_a_little_at_a_time_and_passes_100() {
        let ws = serde_json::json!({ "id": "w", "nodes": [{ "id": "t", "content": { "kind": "terminal" }, "frame": { "x": 0, "y": 0, "width": 400, "height": 300 } }] });
        let mut c = Canvas::default();
        c.reset(&ws);
        let scene = c.scene(&ws, Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0)));
        c.zoom = 0.95;
        c.origin = (-2000.0, -2000.0);
        let empty = Pos2::new(900.0, 700.0);
        for _ in 0..10 {
            c.wheel(&scene, empty, 0.0, -10.0, Modifiers::CTRL, None, 0.0, false);
        }
        settle(&mut c, &scene);
        assert!((c.zoom - 0.95 * WHEEL_ZOOM).abs() < 1e-9, "ten tenths of a notch are one notch, past 100: {}", c.zoom);
        c.zoom = 1.0;
        c.wheel(&scene, empty, 0.0, -100.0, Modifiers::CTRL, None, 0.0, false);
        assert!((c.zoom - WHEEL_ZOOM).abs() < 1e-9);
        c.origin = (0.0, 0.0);
        let before = c.zoom;
        c.wheel(&scene, Pos2::new(200.0, 200.0), 0.0, 100.0, Modifiers::CTRL, None, 0.0, false);
        assert!(c.zoom < before, "over a terminal's screen the pinch zooms out");
    }

    // BUGS #656: a card that comes under the pointer while the view is being moved does not take the wheel; after a pause,
    // or with the pointer moved, it does.
    #[test]
    fn a_card_coming_under_the_pointer_does_not_stop_the_view() {
        let ws = serde_json::json!({ "id": "w", "nodes": [{ "id": "t", "content": { "kind": "terminal" }, "frame": { "x": 0, "y": 300, "width": 400, "height": 4000 } }] });
        let mut c = Canvas::default();
        c.reset(&ws);
        (c.zoom, c.origin) = (1.0, (0.0, 0.0));
        let p = Pos2::new(200.0, 200.0);
        let mut roll = |c: &mut Canvas, p: Pos2, now: f64, dy: f32| {
            let scene = c.scene(&ws, Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0)));
            let was = c.origin.1;
            c.wheel(&scene, p, 0.0, dy, Modifiers::NONE, None, now, false);
            for i in 0..100 { c.slide_on(scene.rect, &egui::Context::default(), now + i as f64 * 8.0); }
            c.origin.1 - was
        };
        for i in 0..20 { assert!((roll(&mut c, p, i as f64 * 16.0, 40.0) - 40.0).abs() < 1e-6, "step {i} moves the view"); }
        assert_eq!(roll(&mut c, p, 1000.0, 40.0), 0.0, "after a pause the terminal under the pointer scrolls");
        c.origin = (0.0, 0.0);
        assert!(roll(&mut c, p, 2000.0, 40.0) > 0.0);
        assert_eq!(roll(&mut c, Pos2::new(200.0, 500.0), 2016.0, 40.0), 0.0, "the pointer taken to the terminal: it scrolls");
    }

    // BUGS #522: with a custom zoom step a notch of Control and the wheel moves by it; a pinch's small steps stay small.
    #[test]
    fn a_notch_moves_by_the_custom_zoom_step() {
        let ws = serde_json::json!({ "id": "w", "nodes": [] });
        let mut c = Canvas::default();
        c.reset(&ws);
        let scene = c.scene(&ws, Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0)));
        let p = Pos2::new(500.0, 400.0);
        c.zoom = 1.5;
        c.wheel(&scene, p, 0.0, -100.0, Modifiers::CTRL, Some(25.0), 0.0, false);
        assert!((c.zoom - 1.75).abs() < 1e-9, "{}", c.zoom);
        c.wheel(&scene, p, 0.0, 200.0, Modifiers::CTRL, Some(25.0), 0.0, false);
        assert!((c.zoom - 1.25).abs() < 1e-9, "two notches out: {}", c.zoom);
        c.wheel(&scene, p, 0.0, -10.0, Modifiers::CTRL, Some(25.0), 0.0, false);
        settle(&mut c, &scene);
        assert!(c.zoom > 1.25 && c.zoom < 1.3, "a pinch's small step: {}", c.zoom);
    }

    // BUGS #326: the floors view frames every card, centred, never past 100% nor under the least zoom.
    #[test]
    fn the_whole_canvas_is_framed_for_the_floors_view() {
        let f = |x: f64, y: f64, w: f64, h: f64| Frame { x, y, width: w, height: h };
        let view = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0));
        let ((ox, oy), z) = whole(&[f(0.0, 0.0, 100.0, 100.0), f(1900.0, 900.0, 100.0, 100.0)], view).unwrap();
        assert!((z - 0.45).abs() < 1e-9, "{z}");
        assert!(((ox + 500.0 / z) - 1000.0).abs() < 1e-6 && ((oy + 400.0 / z) - 500.0).abs() < 1e-6);
        assert_eq!(whole(&[f(10.0, 10.0, 50.0, 50.0)], view).unwrap().1, 1.0);
        assert_eq!(whole(&[f(0.0, 0.0, 100000.0, 10.0)], view).unwrap().1, ZOOM_MIN);
        assert!(whole(&[], view).is_none());
    }

    use super::*;

    #[test]
    fn a_card_of_a_group_moves_with_its_group() {
        let n = |id: &str, group: Option<&str>, locked: bool| json!({ "id": id, "groupId": group, "isLocked": locked });
        let nodes = vec![n("a", Some("g"), false), n("b", Some("g"), false), n("c", Some("g"), true), n("d", None, false), n("e", Some("lone"), false)];
        assert_eq!(with_groups(&nodes, vec!["a".into()]), ["a", "b"]);
        assert_eq!(with_groups(&nodes, vec!["d".into(), "b".into()]), ["d", "b", "a"]);
        assert_eq!(with_groups(&nodes, vec!["d".into()]), ["d"]);
        assert_eq!(with_groups(&nodes, vec!["e".into()]), ["e"], "a group of one card is no group");
    }

    #[test]
    fn resize_areas_and_snap_are_the_measured_ones() {
        let f = Frame { x: 100.0, y: 50.0, width: 200.0, height: 100.0 };
        assert_eq!(resize_area(&f, -1.0, -1.0), Frame { x: 88.0, y: 38.0, width: 16.0, height: 16.0 });
        assert_eq!(resize_area(&f, 1.0, 1.0), Frame { x: 296.0, y: 146.0, width: 16.0, height: 16.0 });
        assert_eq!(resize_area(&f, 0.0, 1.0), Frame { x: 104.0, y: 150.0, width: 192.0, height: 10.0 });
        assert_eq!(resize_area(&f, -1.0, 0.0), Frame { x: 90.0, y: 54.0, width: 10.0, height: 92.0 });
        assert_eq!((snap(37.0), snap(23.0), snap(-10.0), snap(-11.0)), (40.0, 20.0, 0.0, -20.0));
    }

    #[test]
    fn a_zoom_keeps_the_point_under_the_pointer() {
        let mut c = Canvas { zoom: 1.0, origin: (0.0, 0.0), ..Default::default() };
        let rect = Rect::from_min_size(Pos2::new(260.0, 0.0), Vec2::new(1020.0, 800.0));
        let p = Pos2::new(500.0, 300.0);
        let before = c.to_canvas(rect, p);
        c.zoom_to(rect, 1.12, Some(p));
        let after = c.to_canvas(rect, p);
        assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
        c.zoom_to(rect, 40.0, None);
        assert_eq!(c.zoom, ZOOM_MAX);
        // BUGS #467: the wheel stops at 100 % on its way through it, and leaves it again on the next notch.
        assert_eq!(through_100(0.95, 0.95 * WHEEL_ZOOM), 1.0);
        assert_eq!(through_100(1.05, 1.05 / WHEEL_ZOOM), 1.0);
        assert_eq!(through_100(0.99, 0.99), 1.0);
        assert_eq!(through_100(1.0, 1.0 / WHEEL_ZOOM), 1.0 / WHEEL_ZOOM);
        assert_eq!(through_100(0.5, 0.5 * WHEEL_ZOOM), 0.5 * WHEEL_ZOOM);
        c.zoom = 1.0;
        c.zoom_step(rect, &json!({}), 1.0);
        assert!((c.zoom - 1.1).abs() < 1e-9);
        c.zoom_step(rect, &json!({ "zoomStepPercent": 25 }), -1.0);
        assert!((c.zoom - 0.85).abs() < 1e-9);
    }

    #[test]
    fn links_pair_their_cards_in_the_order_the_bridge_takes() {
        let t = |id: &str| json!({ "id": id, "content": { "kind": "terminal" } });
        let n = |id: &str| json!({ "id": id, "content": { "kind": "stickyNote" } });
        assert_eq!(connection_for(&n("a"), &t("b")), Some(("connection.createNoteConnection", json!("b"), json!("a"))));
        assert_eq!(connection_for(&t("a"), &t("b")).map(|c| c.0), Some("connection.createTerminalConnection"));
        assert_eq!(connection_for(&t("a"), &json!({ "id": "f", "content": { "kind": "file" } })), None);
        assert!(ork_core::random_uuid().len() == 36 && ork_store::iso_now().ends_with('Z'));
    }

    #[test]
    fn a_plain_text_file_names_its_note_from_its_first_line() {
        assert_eq!(note_name("\n  Texto Simples, com ÁCENTO!\nmais"), "texto-simples-com-ácento.md");
        assert_eq!(note_name("   \n\n"), "");
        assert_eq!(note_name("--- ???"), "");
        assert_eq!(note_name(&"a b ".repeat(30)), format!("{}.md", "a-b-".repeat(10).trim_end_matches('-')));
    }

    #[test]
    fn a_pasted_address_alone_is_a_portal() {
        assert_eq!(web_address("  https://open.spotify.com/track/1 
").as_deref(), Some("https://open.spotify.com/track/1"));
        assert_eq!(web_address("veja https://x.com"), None);
        assert_eq!(web_address("https://"), None);
        assert_eq!(web_address("notas soltas"), None);
    }

    #[test]
    fn a_png_has_the_size_of_its_header_at_least_40() {
        let dir = std::env::temp_dir().join(format!("ork-png-{}", ork_core::random_uuid()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = |w: u32, h: u32| [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..], &w.to_be_bytes(), &h.to_be_bytes()].concat();
        let (a, b, c) = (dir.join("a.png"), dir.join("b.png"), dir.join("c.zip"));
        std::fs::write(&a, png(640, 480)).unwrap();
        std::fs::write(&b, png(10, 300)).unwrap();
        std::fs::write(&c, b"PK\x03\x04 not a picture at all....").unwrap();
        assert_eq!(png_size(a.to_str().unwrap()), Some((640.0, 480.0)));
        assert_eq!(png_size(b.to_str().unwrap()), Some((40.0, 300.0)));
        assert_eq!(png_size(c.to_str().unwrap()), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    // BUGS #657 (owner, 2026-12-24): the link of a shared workspace is not there when it is dropped; it is found once it
    // comes, whichever way round it is stored, and when it went to the group of the card it was dropped on.
    #[test]
    fn a_link_asked_for_is_found_when_it_comes() {
        let mut ws = json!({ "nodes": [{ "id": "T" }, { "id": "N" }, { "id": "A", "groupId": "G" }],
            "terminalLinks": [{ "id": "old", "terminalId": "T", "targetId": "N" }] });
        let before: HashSet<String> = ["old".to_owned()].into();
        assert_eq!(made_link(&ws, &before, "T", "N"), None, "not there yet, and the one there before is not it");
        ws["noteConnections"] = json!([{ "id": "note", "terminalId": "T", "noteNodeId": "N" }]);
        let found = |from: &str, to: &str| made_link(&ws, &before, from, to).map(|(id, near, far, turned)| [id, near, far, turned.to_string()]);
        assert_eq!(found("T", "N"), Some(["note", "T", "N", "false"].map(String::from)));
        assert_eq!(found("N", "T"), Some(["note", "N", "T", "true"].map(String::from)), "dragged from the note");
        assert_eq!(found("T", "A"), None);
        ws["terminalLinks"] = json!([{ "id": "group", "terminalId": "T", "targetId": "G" }]);
        assert_eq!(made_link(&ws, &before, "A", "T").map(|l| (l.0, l.1, l.3)), Some(("group".into(), "G".into(), true)));
    }

    // BUGS #297: a link's dropped end sits on the nearest side of the card's border, as fractions of its frame.
    #[test]
    fn a_dropped_end_goes_to_the_nearest_border() {
        let f = Frame { x: 100.0, y: 100.0, width: 200.0, height: 100.0 };
        assert_eq!(on_border(&f, (110.0, 150.0), 0.0), [0.0, 0.5], "near the left side");
        assert_eq!(on_border(&f, (250.0, 195.0), 0.0), [0.75, 1.0], "near the bottom");
        assert_eq!(on_border(&f, (500.0, 120.0), 0.0), [1.0, 0.2], "outside, to the right");
        // BUGS #328: near a corner, the middle or a quarter of the side, it snaps there; elsewhere it stays.
        assert_eq!(on_border(&f, (500.0, 120.0), 12.0), [1.0, 0.25], "5 px from the quarter");
        assert_eq!(on_border(&f, (295.0, 104.0), 12.0), [1.0, 0.0], "the corner");
        assert_eq!(on_border(&f, (205.0, 198.0), 12.0), [0.5, 1.0], "the middle of the bottom");
        assert_eq!(on_border(&f, (130.0, 198.0), 12.0), [0.15, 1.0], "free between the marks");
    }
}
