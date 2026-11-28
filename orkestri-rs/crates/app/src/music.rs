// Own (owner request 2026-11-27, BUGS #370): music in Orkestri, while the store's orkestri.music unlocks it (kind
// `music`). A player is a portal of Spotify or YouTube Music (`portal.player`), in the shared login and kept open in the
// background so it plays on while its card is off screen; its pill sits in the canvas's corner (the track, the artist,
// back, play/pause, next), read from the page's Media Session every second and a half; a terminal linked to the card
// drives it with `orkestri portal music "Spotify" play|pause|next|prev|now` (portal_ops).
use crate::{App, draw, spotify};
use crate::draw::sans;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// (id, name, address) of the services a player plays.
pub const SERVICES: [(&str, &str, &str); 2] = [("spotify", "Spotify", "https://open.spotify.com/"), ("youtube", "YouTube Music", "https://music.youtube.com/")];

/// What plays now, as the page's Media Session (or its media element) says: { t, a, p } as JSON text.
pub const STATE_JS: &str = "(()=>{const s=navigator.mediaSession,m=s&&s.metadata;const v=[...document.querySelectorAll('video,audio')].find(e=>e.currentSrc||e.src);const p=(s&&s.playbackState==='playing')||(v?!v.paused:false);return JSON.stringify({t:m?m.title:'',a:m?m.artist:'',p})})()";

/// The page's own button for `action` (play, pause, next, prev; toggle), Spotify's and YouTube Music's, else its media
/// element. Answers whether something was pressed.
pub fn control_js(action: &str) -> String {
    format!("(a=>{{const s=navigator.mediaSession,v=document.querySelector('video,audio');const playing=(s&&s.playbackState==='playing')||(v?!v.paused:false);if((a==='play'&&playing)||(a==='pause'&&!playing))return true;const k=a==='next'?'next':a==='prev'?'prev':'play';const b={{play:['[data-testid=control-button-playpause]','#play-pause-button'],next:['[data-testid=control-button-skip-forward]','.next-button'],prev:['[data-testid=control-button-skip-back]','.previous-button']}}[k];for(const q of b){{const e=document.querySelector(q);if(e){{e.click();return true}}}}if(v&&k==='play'){{v.paused?v.play():v.pause();return true}}return false}})({})", serde_json::to_string(action).unwrap_or_default())
}

/// The last state read of each player (card id): (title, artist, playing, when).
static NOW: Mutex<Option<HashMap<String, (String, String, bool, Instant)>>> = Mutex::new(None);
static ASKED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

pub fn on(app: &App) -> bool {
    crate::extensions::unlocks(app, "music")
}

/// The fields of a new player portal of service `id`.
pub fn portal_fields(id: &str) -> Option<Value> {
    let (id, name, url) = SERVICES.iter().find(|s| s.0 == id)?;
    Some(serde_json::json!({ "name": name, "url": url, "storageScope": "global", "keepInBackground": true, "player": id }))
}

/// The player cards of every workspace: (card id, name).
fn players(app: &App) -> Vec<(String, String)> {
    app.store.state.workspaces.iter().flat_map(|w| w["nodes"].as_array().into_iter().flatten())
        .filter(|n| n["content"]["portal"]["player"].is_string())
        .filter_map(|n| Some((n["id"].as_str()?.to_owned(), n["content"]["portal"]["name"].as_str().unwrap_or("Música").to_owned())))
        .collect()
}

/// Each player's state asked again once it is 1.5 s old (the answer comes on this thread in a later frame).
fn poll(list: &[(String, String)], ctx: &egui::Context) {
    for (node, _) in list {
        let due = ASKED.lock().unwrap().get_or_insert_with(HashMap::new).get(node).is_none_or(|at| at.elapsed() > Duration::from_millis(1500));
        if !due {
            continue;
        }
        ASKED.lock().unwrap().get_or_insert_with(HashMap::new).insert(node.clone(), Instant::now());
        let (key, ctx) = (node.clone(), ctx.clone());
        crate::portal_ops::serve(node, crate::portal_ops::Step::Eval(STATE_JS.into()), move |r| {
            let v: Value = r.ok().and_then(|v| v.as_str().and_then(|s| serde_json::from_str(s).ok())).unwrap_or(Value::Null);
            if v.is_object() {
                let state = (v["t"].as_str().unwrap_or_default().to_owned(), v["a"].as_str().unwrap_or_default().to_owned(), v["p"] == true, Instant::now());
                NOW.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, state);
                ctx.request_repaint();
            }
        });
    }
    ctx.request_repaint_after(Duration::from_millis(1500));
}

/// Presses `action` on player `node`'s page.
pub fn press(node: &str, action: &str) {
    crate::portal_ops::serve(node, crate::portal_ops::Step::Eval(control_js(action)), |_| {});
    ASKED.lock().unwrap().get_or_insert_with(HashMap::new).remove(node);
}

// ---- the pill, in the corner ----

/// The width the pill takes in the corner: none while nothing plays here (no player portal, Spotify not signed in) or
/// the extension is off.
pub fn pill_width(app: &App) -> Option<f32> {
    (on(app) && (!players(app).is_empty() || spotify::signed_in())).then_some(270.0)
}

/// Where the pill's and the card's buttons go: Spotify's API, or a player portal's page.
#[derive(Clone, PartialEq)]
enum Source {
    Spotify,
    Portal(String),
}

/// What plays: (title, artist, playing, cover file, its source).
fn playing_now(app: &App) -> Option<(String, String, bool, String, Source)> {
    let list = players(app);
    let now = NOW.lock().unwrap().clone().unwrap_or_default();
    let portal = |n: &str| now.get(n).map(|s| (s.0.clone(), s.1.clone(), s.2, String::new(), Source::Portal(n.to_owned())));
    if let Some((n, _)) = list.iter().find(|(n, _)| now.get(n).is_some_and(|s| s.2)) {
        return portal(n);
    }
    if spotify::signed_in() {
        let s = spotify::S.lock().unwrap();
        let text = |k: &str| s.now[k].as_str().unwrap_or_default().to_owned();
        return Some((text("title"), text("artist"), s.now["playing"] == true, text("coverFile"), Source::Spotify));
    }
    list.first().map(|(n, name)| portal(n).unwrap_or((name.clone(), String::new(), false, String::new(), Source::Portal(n.clone()))))
}

/// `action` (play, pause, next, prev) on `source`.
fn act(ctx: &egui::Context, source: &Source, action: &'static str) {
    match source {
        Source::Portal(node) => press(node, action),
        Source::Spotify => spotify::spawn(ctx, move || {
            spotify::control(action)?;
            std::thread::sleep(Duration::from_millis(350));
            spotify::refresh_now()
        }),
    }
}

/// back, play/pause, next, the play button's centre at `c`, 26 apart; the one pressed.
fn controls(app: &App, ui: &egui::Ui, c: Pos2, z: f32, playing: bool, key: Id) -> Option<&'static str> {
    let t = app.theme;
    let mut pressed = None;
    for (i, action) in ["prev", "play", "next"].into_iter().enumerate() {
        let c = c + Vec2::new((i as f32 - 1.0) * 26.0 * z, 0.0);
        let r = ui.interact(Rect::from_center_size(c, Vec2::splat(24.0 * z)), key.with(action), Sense::click());
        if r.hovered() {
            ui.painter().circle_filled(c, 12.0 * z, t.bg_hover);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let (p, ink) = (ui.painter(), t.fg);
        let tri = |at: Pos2, dir: f32, s: f32| p.add(egui::Shape::convex_polygon(vec![at + Vec2::new(-s * dir, -s), at + Vec2::new(s * dir, 0.0), at + Vec2::new(-s * dir, s)], ink, Stroke::NONE));
        match action {
            "play" if playing => {
                p.rect_filled(Rect::from_center_size(c - Vec2::new(3.0 * z, 0.0), Vec2::new(3.0, 11.0) * z), z, ink);
                p.rect_filled(Rect::from_center_size(c + Vec2::new(3.0 * z, 0.0), Vec2::new(3.0, 11.0) * z), z, ink);
            }
            "play" => { tri(c + Vec2::new(z, 0.0), 1.0, 6.0 * z); }
            "next" => { tri(c - Vec2::new(1.5 * z, 0.0), 1.0, 5.0 * z); p.rect_filled(Rect::from_center_size(c + Vec2::new(4.5 * z, 0.0), Vec2::new(2.0, 10.0) * z), 0.0, ink); }
            _ => { tri(c + Vec2::new(1.5 * z, 0.0), -1.0, 5.0 * z); p.rect_filled(Rect::from_center_size(c - Vec2::new(4.5 * z, 0.0), Vec2::new(2.0, 10.0) * z), 0.0, ink); }
        }
        if r.clicked() {
            pressed = Some(if action == "play" { if playing { "pause" } else { "play" } } else { action });
        }
    }
    pressed
}

/// Text cut with an ellipsis to `room` wide.
fn cut(ui: &egui::Ui, s: &str, font: &egui::FontId, room: f32) -> String {
    let mut s = s.to_owned();
    while s.chars().count() > 1 && ui.painter().layout_no_wrap(s.clone(), font.clone(), Color32::WHITE).size().x > room {
        s = format!("{}…", s.chars().take(s.chars().count().saturating_sub(2)).collect::<String>());
    }
    s
}

const SPOTIFY_GREEN: Color32 = Color32::from_rgb(0x1d, 0xb9, 0x54);

/// The pill at `rect`: what plays (Spotify or a player portal), back, play/pause, next. Own (owner request 2026-11-27,
/// BUGS #377): a press on it opens the whole player above it (the card's own view), also in the UI mode.
pub fn corner(app: &mut App, ui: &mut egui::Ui, rect: Rect, overlays: &mut Vec<Rect>) {
    let t = app.theme;
    let list = players(app);
    poll(&list, ui.ctx());
    if spotify::signed_in() {
        spotify_poll(ui.ctx());
    }
    let (title, artist, playing, _, source) = playing_now(app).unwrap_or((String::new(), String::new(), false, String::new(), Source::Spotify));
    draw::glass(ui, rect, &t);
    overlays.push(rect);
    let open_id = Id::NULL.with("ork-music-open");
    let mut open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    let body = ui.interact(Rect::from_min_max(rect.min, Pos2::new(rect.right() - 84.0, rect.bottom())), Id::NULL.with("ork-music-pill"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if body.clicked() {
        open = !open;
    }
    let p = ui.painter();
    let disc = Pos2::new(rect.left() + 17.0, rect.center().y);
    p.circle_filled(disc, 9.0, if source == Source::Spotify { SPOTIFY_GREEN } else { t.accent });
    p.circle_filled(disc, 2.5, t.bg);
    let (line1, line2) = if title.is_empty() { (if source == Source::Spotify { "Spotify".to_owned() } else { "Música".to_owned() }, "parado".to_owned()) } else { (title, artist) };
    let room = rect.width() - 34.0 - 84.0;
    let (f1, f2) = (egui::FontId::proportional(11.5), egui::FontId::proportional(10.0));
    let (l1, l2) = (cut(ui, &line1, &f1, room), cut(ui, &line2, &f2, room));
    p.text(Pos2::new(rect.left() + 32.0, rect.center().y - if l2.is_empty() { 0.0 } else { 6.5 }), Align2::LEFT_CENTER, l1, f1, t.fg);
    if !l2.is_empty() {
        p.text(Pos2::new(rect.left() + 32.0, rect.center().y + 7.0), Align2::LEFT_CENTER, l2, f2, t.fg_muted);
    }
    if let Some(action) = controls(app, ui, Pos2::new(rect.right() - 44.0, rect.center().y), 1.0, playing, Id::NULL.with("ork-music-pill-tools")) {
        act(ui.ctx(), &source, action);
    }
    if !open {
        ui.data_mut(|d| d.insert_temp(open_id, false));
        return;
    }
    // The player above the pill, its right edge with the pill's.
    let panel = Rect::from_min_size(Pos2::new(rect.right() - 360.0, rect.top() - 8.0 - 480.0), Vec2::new(360.0, 480.0));
    overlays.push(panel);
    let service_id = Id::NULL.with("ork-music-panel-service");
    let mut service: String = ui.data(|d| d.get_temp(service_id)).unwrap_or_else(|| if matches!(source, Source::Portal(_)) { "youtube".into() } else { "spotify".into() });
    egui::Area::new(Id::NULL.with("ork-music-panel")).order(egui::Order::Foreground).fixed_pos(panel.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(panel.size());
        let _ = ui.interact(panel, Id::NULL.with("ork-music-panel-bg"), Sense::click());
        draw::rounded(ui, panel, 12.0, t.bg_elevated, Stroke::new(1.0, t.border));
        let head = Rect::from_min_size(panel.min, Vec2::new(panel.width(), 36.0));
        if let Some(s) = tabs(app, ui, Pos2::new(head.left() + 12.0, head.center().y), 1.0, &service, Id::NULL.with("ork-music-panel-tabs")) {
            service = s.to_owned();
        }
        let x = Rect::from_center_size(Pos2::new(head.right() - 18.0, head.center().y), Vec2::splat(22.0));
        if ui.interact(x, Id::NULL.with("ork-music-panel-x"), Sense::click()).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        app.glyphs.paint(ui, "x", x.center() - Vec2::splat(5.0), 10.0, 2.0, t.fg_muted);
        ui.painter().hline(panel.x_range(), head.bottom(), Stroke::new(1.0, t.border));
        view(app, ui, Rect::from_min_max(Pos2::new(panel.left(), head.bottom()), panel.max), 1.0, "panel", &service, None);
    });
    ui.data_mut(|d| { d.insert_temp(open_id, open); d.insert_temp(service_id, service); });
}

/// The two services as tabs from `at` (left, middle); the one pressed.
fn tabs(app: &App, ui: &egui::Ui, at: Pos2, z: f32, service: &str, key: Id) -> Option<&'static str> {
    let t = app.theme;
    let mut x = at.x;
    let mut pressed = None;
    for (id, name) in [("spotify", "Spotify"), ("youtube", "YouTube Music")] {
        let font = sans(11.0 * z, 600.0);
        let w = draw::width(ui, name, font) + 18.0 * z;
        let r = Rect::from_min_size(Pos2::new(x, at.y - 11.0 * z), Vec2::new(w, 22.0 * z));
        let on = service == id;
        let hit = ui.interact(r, key.with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if on || hit.hovered() {
            draw::fill(ui, r, 11.0 * z, if on { t.accent_soft } else { t.bg_hover });
        }
        draw::text(ui, r.center().x, r.top() + 4.0 * z, 14.0 * z, name, font, if on { t.accent } else { t.fg_muted }, Align2::CENTER_TOP, None);
        if hit.clicked() {
            pressed = Some(id);
        }
        x = r.right() + 4.0 * z;
    }
    pressed
}

// ---- the card `music` ----

/// Own (owner request 2026-11-27, BUGS #377): the music card: Spotify (its API) or YouTube Music (its player portal,
/// driven), each with what plays, its buttons, a search and a list to play from.
pub fn create() -> ((f64, f64), Value) {
    ((380.0, 540.0), serde_json::json!({ "name": "Música", "service": "spotify" }))
}

pub fn paint(app: &mut App, ui: &mut egui::Ui, card: &crate::cards::Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = &card.node["content"]["music"];
    let service = f["service"].as_str().unwrap_or("spotify").to_owned();
    let mid = r.top() + 18.0 * z;
    app.glyphs.paint(ui, "music", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, if service == "spotify" { SPOTIFY_GREEN } else { t.accent });
    if let Some(s) = tabs(app, ui, Pos2::new(r.left() + 32.0 * z, mid), z, &service, Id::NULL.with(("ork-music-tabs", &node))) {
        let _ = app.store.change("node.patch", card.workspace_id, vec![node.clone().into(), serde_json::json!({ "content": { "kind": "music", "patch": { "service": s } } })]);
    }
    crate::cards::close_x(app, ui, Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 7.0 * z), Vec2::splat(22.0 * z)), z, &node);
    ui.painter().hline(r.x_range(), r.top() + 36.0 * z, Stroke::new(z, t.border));
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + 36.0 * z), r.max);
    view(app, ui, body, z, &node, &service, Some((card.workspace_id, &node)));
}

/// The player of `service` in `r`: the card's body, or the pill's panel (`host` None: nothing to make beside it).
fn view(app: &mut App, ui: &mut egui::Ui, r: Rect, z: f32, key: &str, service: &str, host: Option<(&str, &str)>) {
    if service == "youtube" {
        youtube(app, ui, r, z, key, host);
    } else {
        spotify_view(app, ui, r, z, key);
    }
}

static POLLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LISTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What plays on Spotify, asked again once it is 3 s old (one ask at a time).
fn spotify_poll(ctx: &egui::Context) {
    use std::sync::atomic::Ordering::Relaxed;
    let due = spotify::S.lock().unwrap().now_at.is_none_or(|at| at.elapsed() > Duration::from_secs(3));
    if due && !POLLING.swap(true, Relaxed) {
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let r = spotify::refresh_now();
            let mut s = spotify::S.lock().unwrap();
            if let Err(e) = r {
                s.now_at = Some(Instant::now()); // not asked again at once
                if s.error.is_empty() { s.error = e; }
            }
            drop(s);
            POLLING.store(false, Relaxed);
            ctx2.request_repaint();
        });
    }
    ctx.request_repaint_after(Duration::from_secs(1));
}

/// A one-line field at `rect` (the hint while it is empty); true when Enter is pressed in it.
fn field(app: &mut App, ui: &mut egui::Ui, rect: Rect, z: f32, id: Id, value: &mut String, hint: &str) -> bool {
    let t = app.theme;
    draw::rounded(ui, rect, 8.0 * z, t.bg, Stroke::new(z, t.border));
    app.glyphs.paint(ui, "search", Pos2::new(rect.left() + 9.0 * z, rect.center().y - 6.0 * z), 12.0 * z, 2.0, t.fg_muted);
    let inner = Rect::from_min_max(Pos2::new(rect.left() + 28.0 * z, rect.top() + 6.0 * z), Pos2::new(rect.right() - 8.0 * z, rect.bottom() - 6.0 * z));
    if value.is_empty() {
        draw::text(ui, inner.left(), inner.top(), 16.0 * z, hint, sans(11.5 * z, 400.0), t.fg_subtle, Align2::LEFT_TOP, Some(inner.width()));
    }
    let edit = egui::TextEdit::singleline(value).id(id).frame(egui::Frame::NONE).font(egui::FontId::proportional(11.5 * z)).text_color(t.fg).desired_width(inner.width());
    let r = ui.put(inner, edit);
    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// A cover (a file on this computer) in `rect`, or a disc while there is none.
fn cover(app: &mut App, ui: &egui::Ui, rect: Rect, z: f32, file: &str, tint: Color32) {
    let t = app.theme;
    match (!file.is_empty()).then(|| crate::cards::terminal::composer::picture(app, ui, file)).flatten() {
        Some((tex, _)) => { ui.painter().add(egui::epaint::RectShape::filled(rect, draw::radius_of(6.0 * z), Color32::WHITE).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)))); }
        None => {
            draw::fill(ui, rect, 6.0 * z, t.fg.gamma_multiply(0.08));
            ui.painter().circle_filled(rect.center(), rect.width() * 0.28, tint);
            ui.painter().circle_filled(rect.center(), rect.width() * 0.08, t.bg);
        }
    }
}

/// The rows of `items` in a scrolled list at `list`; the one pressed.
fn rows(app: &mut App, ui: &mut egui::Ui, list: Rect, z: f32, key: Id, items: &[spotify::Item], tint: Color32) -> Option<usize> {
    let t = app.theme;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list).id_salt(key));
    child.set_clip_rect(list.intersect(ui.clip_rect()));
    let mut chosen = None;
    egui::ScrollArea::vertical().id_salt(key.with("scroll")).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for (i, item) in items.iter().enumerate() {
            let (rect, hit) = ui.allocate_exact_size(Vec2::new(list.width(), 44.0 * z), Sense::click());
            let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.hovered() {
                draw::fill(ui, rect.shrink2(Vec2::new(6.0 * z, 1.0 * z)), 8.0 * z, t.bg_hover);
            }
            let pic = Rect::from_min_size(Pos2::new(rect.left() + 12.0 * z, rect.top() + 6.0 * z), Vec2::splat(32.0 * z));
            cover(app, ui, pic, z, &item.cover, tint);
            let x = pic.right() + 10.0 * z;
            let room = rect.right() - 14.0 * z - x;
            draw::text(ui, x, rect.top() + 6.0 * z, 16.0 * z, &item.name, sans(12.0 * z, 600.0), t.fg, Align2::LEFT_TOP, Some(room));
            draw::text(ui, x, rect.top() + 23.0 * z, 15.0 * z, &item.sub, sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(room));
            if hit.clicked() {
                chosen = Some(i);
            }
        }
    });
    chosen
}

/// What plays, at the top of `r`: the cover, the title and artist, `under` (where it plays), the buttons; answers the
/// button pressed and the bottom of the block.
#[allow(clippy::too_many_arguments)]
fn now_block(app: &mut App, ui: &egui::Ui, r: Rect, z: f32, key: Id, (title, artist, playing, file): (&str, &str, bool, &str), under: &str, tint: Color32) -> (Option<&'static str>, f32) {
    let t = app.theme;
    let pic = Rect::from_min_size(Pos2::new(r.left() + 12.0 * z, r.top() + 12.0 * z), Vec2::splat(72.0 * z));
    cover(app, ui, pic, z, file, tint);
    let x = pic.right() + 12.0 * z;
    let room = r.right() - 12.0 * z - x;
    draw::text(ui, x, pic.top() + 2.0 * z, 18.0 * z, if title.is_empty() { "Nada tocando" } else { title }, sans(13.5 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(room));
    draw::text(ui, x, pic.top() + 21.0 * z, 16.0 * z, artist, sans(11.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(room));
    if !under.is_empty() {
        draw::text(ui, x, pic.top() + 37.0 * z, 14.0 * z, under, sans(10.0 * z, 500.0), tint, Align2::LEFT_TOP, Some(room));
    }
    let pressed = controls(app, ui, Pos2::new(x + 37.0 * z, pic.bottom() - 10.0 * z), z, playing, key.with("tools"));
    (pressed, pic.bottom())
}

fn spotify_view(app: &mut App, ui: &mut egui::Ui, r: Rect, z: f32, key: &str) {
    use std::sync::atomic::Ordering::Relaxed;
    let t = app.theme;
    let ctx = ui.ctx().clone();
    let id = Id::NULL.with(("ork-spotify", key));
    if !spotify::signed_in() {
        let (signing, error) = { let s = spotify::S.lock().unwrap(); (s.signing, s.error.clone()) };
        let c = r.center();
        draw::text(ui, c.x, c.y - 70.0 * z, 20.0 * z, "Spotify", sans(16.0 * z, 700.0), t.fg, Align2::CENTER_TOP, None);
        draw::text(ui, c.x, c.y - 44.0 * z, 16.0 * z, "Busque, toque e escolha playlists daqui.", sans(11.5 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(r.width() - 40.0 * z));
        let label = if signing { "Esperando o navegador…" } else { "Entrar com Spotify" };
        let font = sans(12.5 * z, 600.0);
        let w = draw::width(ui, label, font) + 32.0 * z;
        let b = Rect::from_center_size(Pos2::new(c.x, c.y), Vec2::new(w, 32.0 * z));
        if crate::ui::plain_button(ui, id.with("in"), b, 16.0 * z, SPOTIFY_GREEN, None, label, font, Color32::WHITE, !signing).clicked() {
            spotify::S.lock().unwrap().signing = true;
            std::thread::spawn(move || {
                let got = spotify::sign_in();
                let mut s = spotify::S.lock().unwrap();
                s.signing = false;
                s.signed = Some(got);
                drop(s);
                ctx.request_repaint();
            });
        }
        for (i, line) in ["Precisa de Spotify Premium.", "O som sai do app do Spotify aberto no PC ou no celular."].iter().enumerate() {
            draw::text(ui, c.x, b.bottom() + (14.0 + 16.0 * i as f32) * z, 15.0 * z, line, sans(10.5 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(r.width() - 24.0 * z));
        }
        if !error.is_empty() {
            draw::text(ui, c.x, b.bottom() + 52.0 * z, 15.0 * z, &error, sans(10.5 * z, 500.0), t.warning, Align2::CENTER_TOP, Some(r.width() - 48.0 * z));
        }
        return;
    }
    spotify_poll(&ctx);
    if !LISTED.swap(true, Relaxed) {
        // Own (BUGS #382): a listing that failed is tried again 10 s later (it was asked once per run).
        spotify::spawn(&ctx, || {
            let r = (|| {
                let lists = spotify::playlists()?;
                spotify::S.lock().unwrap().playlists = lists;
                let devices = spotify::devices()?;
                spotify::S.lock().unwrap().devices = devices;
                Ok(())
            })();
            if r.is_err() {
                std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(10)); LISTED.store(false, Relaxed); });
            }
            r
        });
    }
    let (now, now_at, results, searched, lists, error, busy) = {
        let s = spotify::S.lock().unwrap();
        (s.now.clone(), s.now_at, s.results.clone(), s.searched.clone(), s.playlists.clone(), s.error.clone(), s.busy > 0)
    };
    let text = |k: &str| now[k].as_str().unwrap_or_default().to_owned();
    let playing = now["playing"] == true;
    let device = text("device");
    let under = if device.is_empty() { String::new() } else { format!("Tocando em {device}") };
    let (pressed, bottom) = now_block(app, ui, r, z, id, (&text("title"), &text("artist"), playing, &text("coverFile")), &under, SPOTIFY_GREEN);
    if let Some(action) = pressed {
        act(&ctx, &Source::Spotify, action);
    }
    // The progress, moved on from the last read while it plays.
    let (progress, duration) = (now["progress"].as_f64().unwrap_or(0.0), now["duration"].as_f64().unwrap_or(0.0));
    if duration > 0.0 {
        let gone = if playing { now_at.map_or(0.0, |a| a.elapsed().as_secs_f64() * 1000.0) } else { 0.0 };
        let share = ((progress + gone) / duration).clamp(0.0, 1.0) as f32;
        let bar = Rect::from_min_size(Pos2::new(r.left() + 12.0 * z, bottom + 10.0 * z), Vec2::new(r.width() - 24.0 * z, 3.0 * z));
        draw::fill(ui, bar, 1.5 * z, t.fg.gamma_multiply(0.12));
        draw::fill(ui, Rect::from_min_size(bar.min, Vec2::new(bar.width() * share, bar.height())), 1.5 * z, SPOTIFY_GREEN);
    }
    // The search; empty, the person's playlists.
    let q_id = id.with("q");
    let mut q: String = ui.data(|d| d.get_temp(q_id)).unwrap_or_default();
    let search = Rect::from_min_size(Pos2::new(r.left() + 12.0 * z, bottom + 22.0 * z), Vec2::new(r.width() - 24.0 * z, 30.0 * z));
    // Own (BUGS #382): it searches once the typing pauses (Enter at once), not only on Enter.
    let (typed_id, asked_id) = (id.with("typed"), id.with("asked"));
    let before = q.clone();
    let entered = field(app, ui, search, z, id.with("field"), &mut q, "Buscar música ou playlist");
    let now_s = ui.input(|i| i.time);
    if q != before {
        ui.data_mut(|d| d.insert_temp(typed_id, now_s));
    }
    let typed_at: f64 = ui.data(|d| d.get_temp(typed_id)).unwrap_or(0.0);
    let asked_before: String = ui.data(|d| d.get_temp(asked_id)).unwrap_or_default();
    let paused = now_s - typed_at > 0.6;
    if !q.trim().is_empty() && q.trim() != asked_before && !paused {
        ui.ctx().request_repaint_after(Duration::from_millis(650));
    }
    if (entered || paused) && !q.trim().is_empty() && (entered || q.trim() != asked_before) {
        let asked = q.trim().to_owned();
        ui.data_mut(|d| d.insert_temp(asked_id, asked.clone()));
        spotify::spawn(&ctx, move || {
            let found = spotify::search(&asked)?;
            let mut s = spotify::S.lock().unwrap();
            s.results = found;
            s.searched = asked;
            Ok(())
        });
    }
    ui.data_mut(|d| d.insert_temp(q_id, q.clone()));
    let searching = !q.trim().is_empty() && searched == q.trim();
    let items = if searching { results } else { lists };
    let heading = if searching { "Resultados" } else if !q.trim().is_empty() { "Buscando…" } else if busy && items.is_empty() { "Carregando…" } else { "Suas playlists" };
    draw::text(ui, r.left() + 14.0 * z, search.bottom() + 10.0 * z, 14.0 * z, heading, sans(10.5 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
    let foot = r.bottom() - 30.0 * z;
    let list = Rect::from_min_max(Pos2::new(r.left(), search.bottom() + 28.0 * z), Pos2::new(r.right(), foot));
    if let Some(i) = rows(app, ui, list, z, id.with("rows"), &items, SPOTIFY_GREEN) {
        let uri = items[i].uri.clone();
        spotify::spawn(&ctx, move || {
            spotify::play(&uri)?;
            std::thread::sleep(Duration::from_millis(500));
            spotify::refresh_now()
        });
    }
    // The foot: where it plays (a press moves it to the next Spotify open), or what went wrong; Sair.
    ui.painter().hline(r.x_range(), foot, Stroke::new(z, t.border));
    let out = Rect::from_min_size(Pos2::new(r.right() - 48.0 * z, foot + 6.0 * z), Vec2::new(40.0 * z, 18.0 * z));
    let leave = ui.interact(out, id.with("out"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    draw::text(ui, out.right(), out.top() + 2.0 * z, 14.0 * z, "Sair", sans(10.5 * z, 500.0), if leave.hovered() { t.fg } else { t.fg_muted }, Align2::RIGHT_TOP, None);
    if leave.clicked() {
        spotify::sign_out(app);
        LISTED.store(false, Relaxed);
        return;
    }
    let chip = Rect::from_min_max(Pos2::new(r.left() + 8.0 * z, foot + 4.0 * z), Pos2::new(out.left() - 8.0 * z, r.bottom() - 4.0 * z));
    if !error.is_empty() {
        draw::text(ui, chip.left() + 6.0 * z, chip.top() + 4.0 * z, 14.0 * z, &error, sans(10.5 * z, 500.0), t.warning, Align2::LEFT_TOP, Some(chip.width() - 12.0 * z));
        return;
    }
    let hit = ui.interact(chip, id.with("device"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Tocar em outro aparelho com o Spotify aberto");
    if hit.hovered() {
        draw::fill(ui, chip, 6.0 * z, t.bg_hover);
    }
    let label = if device.is_empty() { "Escolher aparelho".to_owned() } else { format!("Aparelho: {device}  ⇄") };
    draw::text(ui, chip.left() + 6.0 * z, chip.top() + 4.0 * z, 14.0 * z, &label, sans(10.5 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, Some(chip.width() - 12.0 * z));
    if hit.clicked() {
        spotify::spawn(&ctx, || {
            let list = spotify::devices()?;
            let at = list.iter().position(|d| d.2).map_or(0, |i| (i + 1) % list.len().max(1));
            let next = list.get(at).ok_or("Nenhum Spotify aberto: abra o app do Spotify no PC ou no celular")?.0.clone();
            spotify::S.lock().unwrap().devices = list;
            spotify::transfer(&next)?;
            std::thread::sleep(Duration::from_millis(500));
            spotify::refresh_now()
        });
    }
}

// ---- YouTube Music, through its player portal ----

/// A search on YouTube Music: the portal card, when its page was loaded, the last read, the rows.
struct YtSearch {
    node: String,
    at: Instant,
    read: Option<Instant>,
    rows: Vec<spotify::Item>,
    reading: bool,
}
static YT: Mutex<Option<YtSearch>> = Mutex::new(None);

/// The rows of a YouTube Music search page (checked 2026-11-27 in Chromium): title, its second line, the page that
/// plays it and, for a song or video, its picture from its id (the page's own pictures load only once scrolled to).
const YT_READ: &str = "(()=>JSON.stringify([...document.querySelectorAll('ytmusic-responsive-list-item-renderer')].slice(0,15).map(r=>{const t=r.querySelector('.title-column .title')||r.querySelector('.title');const a=r.querySelector('.title a');const sub=r.querySelector('.secondary-flex-columns');const h=a?a.href:'';const v=(h.match(/[?&]v=([\\w-]+)/)||[])[1];return {t:(t?t.innerText:'').trim(),s:(sub?sub.innerText:'').replace(/\\s+/g,' ').trim(),h,img:v?'https://i.ytimg.com/vi/'+v+'/default.jpg':''}}).filter(x=>x.t&&x.h)))()";

/// The YouTube Music player portal, if one exists.
fn yt_player(app: &App) -> Option<String> {
    app.store.state.workspaces.iter().flat_map(|w| w["nodes"].as_array().into_iter().flatten())
        .find(|n| n["content"]["portal"]["player"] == "youtube").and_then(|n| n["id"].as_str().map(str::to_owned))
}

fn yt_search(node: &str, q: &str) {
    let url = format!("https://music.youtube.com/search?q={}", crate::google::encode(q));
    crate::webview::act(node, crate::webview::Act::Load(url));
    *YT.lock().unwrap() = Some(YtSearch { node: node.to_owned(), at: Instant::now(), read: None, rows: vec![], reading: false });
}

/// The search page read once it had time to load, again each second for 15 s while it shows no row.
fn yt_poll(ctx: &egui::Context) {
    let mut yt = YT.lock().unwrap();
    let Some(y) = yt.as_mut() else { return };
    let due = y.rows.is_empty() && !y.reading && y.at.elapsed() > Duration::from_millis(1500) && y.at.elapsed() < Duration::from_secs(15)
        && y.read.is_none_or(|r| r.elapsed() > Duration::from_secs(1));
    if !due {
        return;
    }
    y.read = Some(Instant::now());
    y.reading = true;
    let (node, ctx) = (y.node.clone(), ctx.clone());
    drop(yt);
    crate::portal_ops::serve(&node.clone(), crate::portal_ops::Step::Eval(YT_READ.into()), move |r| {
        let list: Vec<Value> = r.ok().and_then(|v| v.as_str().and_then(|s| serde_json::from_str(s).ok())).unwrap_or_default();
        let rows: Vec<spotify::Item> = list.iter().map(|x| spotify::Item { name: x["t"].as_str().unwrap_or_default().into(), sub: x["s"].as_str().unwrap_or_default().into(),
            uri: x["h"].as_str().unwrap_or_default().into(), cover: x["img"].as_str().unwrap_or_default().into() }).collect();
        // The rows shown at once; their pictures downloaded off the window's thread, all together, then shown.
        let set = |rows: Vec<spotify::Item>| if let Some(y) = YT.lock().unwrap().as_mut() {
            y.reading = false;
            if y.node == node {
                y.rows = rows;
            }
        };
        set(rows.iter().cloned().map(|mut i| { i.cover.clear(); i }).collect());
        ctx.request_repaint();
        std::thread::spawn(move || {
            let rows = spotify::covers(rows);
            if let Some(y) = YT.lock().unwrap().as_mut() && y.node == node && !y.rows.is_empty() {
                y.rows = rows;
            }
            ctx.request_repaint();
        });
    });
}

fn youtube(app: &mut App, ui: &mut egui::Ui, r: Rect, z: f32, key: &str, host: Option<(&str, &str)>) {
    let t = app.theme;
    let id = Id::NULL.with(("ork-yt", key));
    let Some(node) = yt_player(app) else {
        let c = r.center();
        draw::text(ui, c.x, c.y - 56.0 * z, 20.0 * z, "YouTube Music", sans(16.0 * z, 700.0), t.fg, Align2::CENTER_TOP, None);
        let note: &[&str] = if host.is_some() { &["Toca num portal do YouTube Music aberto em segundo plano;", "daqui você busca e escolhe."] } else { &["Crie um card Música no canvas", "para abrir o YouTube Music."] };
        for (i, line) in note.iter().enumerate() {
            draw::text(ui, c.x, c.y + (16.0 * i as f32 - 30.0) * z, 16.0 * z, line, sans(11.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(r.width() - 24.0 * z));
        }
        if let Some((ws, card)) = host {
            let font = sans(12.5 * z, 600.0);
            let label = "Abrir YouTube Music";
            let b = Rect::from_center_size(Pos2::new(c.x, c.y + 30.0 * z), Vec2::new(draw::width(ui, label, font) + 32.0 * z, 32.0 * z));
            if crate::ui::plain_button(ui, id.with("open"), b, 16.0 * z, t.accent, None, label, font, Color32::WHITE, true).clicked()
                && let Some(fields) = portal_fields("youtube") {
                crate::cards::create_beside(app, ws, card, "portal", &fields);
            }
        }
        return;
    };
    poll(&[(node.clone(), String::new())], ui.ctx());
    yt_poll(ui.ctx());
    let now = NOW.lock().unwrap().clone().unwrap_or_default().get(&node).cloned();
    let (title, artist, playing) = now.map(|s| (s.0, s.1, s.2)).unwrap_or_default();
    let (pressed, bottom) = now_block(app, ui, r, z, id, (&title, &artist, playing, ""), "No portal YouTube Music", t.accent);
    if let Some(action) = pressed {
        press(&node, action);
    }
    let q_id = id.with("q");
    let mut q: String = ui.data(|d| d.get_temp(q_id)).unwrap_or_default();
    let search = Rect::from_min_size(Pos2::new(r.left() + 12.0 * z, bottom + 16.0 * z), Vec2::new(r.width() - 24.0 * z, 30.0 * z));
    if field(app, ui, search, z, id.with("field"), &mut q, "Buscar no YouTube Music") && !q.trim().is_empty() {
        yt_search(&node, q.trim());
    }
    ui.data_mut(|d| d.insert_temp(q_id, q.clone()));
    let (found, waiting) = YT.lock().unwrap().as_ref().filter(|y| y.node == node).map_or((vec![], false), |y| (y.rows.clone(), y.rows.is_empty() && y.at.elapsed() < Duration::from_secs(15)));
    let heading = if waiting { "Buscando…" } else if found.is_empty() { "Busque uma música, artista ou álbum" } else { "Resultados" };
    draw::text(ui, r.left() + 14.0 * z, search.bottom() + 10.0 * z, 14.0 * z, heading, sans(10.5 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
    let list = Rect::from_min_max(Pos2::new(r.left(), search.bottom() + 28.0 * z), Pos2::new(r.right(), r.bottom() - 6.0 * z));
    if let Some(i) = rows(app, ui, list, z, id.with("rows"), &found, t.accent) {
        crate::webview::act(&node, crate::webview::Act::Load(found[i].uri.clone())); // its page plays it
        ASKED.lock().unwrap().get_or_insert_with(HashMap::new).remove(&node);
    }
    if waiting {
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    }
}

/// An agent's `orkestri code "Música" ...`: Spotify's.
pub fn agent(sealed: &Value, op: &str, words: &[String]) -> Result<String, String> {
    spotify::agent(sealed, op, words)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_player_is_a_portal_kept_in_the_background_with_its_login() {
        let f = super::portal_fields("spotify").unwrap();
        assert_eq!((f["url"].as_str(), f["keepInBackground"].as_bool(), f["storageScope"].as_str(), f["player"].as_str()), (Some("https://open.spotify.com/"), Some(true), Some("global"), Some("spotify")));
        assert!(super::portal_fields("other").is_none());
        assert!(super::control_js("next").ends_with("(\"next\")"));
    }
}
