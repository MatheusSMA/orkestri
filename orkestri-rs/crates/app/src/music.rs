// Own (owner request 2026-11-27, BUGS #370, #377; 2026-11-28, BUGS #386): music in Orkestri, while the store's
// orkestri.music unlocks it (kind `music`). The card holds providers, added with its "+" (each says what it can and
// cannot do before it is chosen): YouTube Music played by Orkestri itself (ytmusic.rs: search, the person's playlists
// once signed in with Google, no page behind it), Spotify through its Web API (spotify.rs: Premium, on the Spotify app
// that is open) and Mídia do PC (sysmedia.rs: whatever plays in any app, its cover and buttons). The pill in the canvas's
// corner shows what plays, its cover, back, play/pause, next, and opens the card's view above itself. A terminal linked
// to the card drives it with `orkestri code "Música" ...`. STATE_JS and control_js stay for `orkestri portal music`
// on any portal (portal_ops).
use crate::{App, draw, spotify, sysmedia, ytmusic};
use crate::draw::sans;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

/// What plays now, as the page's Media Session (or its media element) says: { t, a, p } as JSON text.
pub const STATE_JS: &str = "(()=>{const s=navigator.mediaSession,m=s&&s.metadata;const v=[...document.querySelectorAll('video,audio')].find(e=>e.currentSrc||e.src);const p=(s&&s.playbackState==='playing')||(v?!v.paused:false);return JSON.stringify({t:m?m.title:'',a:m?m.artist:'',p})})()";

/// The page's own button for `action` (play, pause, next, prev; toggle), Spotify's and YouTube Music's, else its media
/// element. Answers whether something was pressed.
pub fn control_js(action: &str) -> String {
    format!("(a=>{{const s=navigator.mediaSession,v=document.querySelector('video,audio');const playing=(s&&s.playbackState==='playing')||(v?!v.paused:false);if((a==='play'&&playing)||(a==='pause'&&!playing))return true;const k=a==='next'?'next':a==='prev'?'prev':'play';const b={{play:['[data-testid=control-button-playpause]','#play-pause-button'],next:['[data-testid=control-button-skip-forward]','.next-button'],prev:['[data-testid=control-button-skip-back]','.previous-button']}}[k];for(const q of b){{const e=document.querySelector(q);if(e){{e.click();return true}}}}if(v&&k==='play'){{v.paused?v.play():v.pause();return true}}return false}})({})", serde_json::to_string(action).unwrap_or_default())
}

pub fn on(app: &App) -> bool {
    crate::extensions::unlocks(app, "music")
}

/// The providers: id, name, colour, what it can and cannot do (shown in the "+" list).
const PROVIDERS: [(&str, &str, Color32, &str); 3] = [
    ("youtube", "YouTube Music", Color32::from_rgb(0xff, 0x33, 0x55), "Toca aqui no Orkestri, sem nada aberto. Busca sem login; entre com Google para ver suas playlists."),
    ("spotify", "Spotify", SPOTIFY_GREEN, "Precisa de Premium e de estar entre as 5 contas liberadas do app. O som sai do app do Spotify aberto."),
    ("system", "Mídia do PC", Color32::from_rgb(0x7a, 0xa7, 0xff), "Mostra e controla o que toca em qualquer app do PC (Spotify, navegador…), com a capa. Não busca."),
];

fn provider(id: &str) -> (&'static str, &'static str, Color32, &'static str) {
    PROVIDERS.iter().copied().find(|p| p.0 == id).unwrap_or(PROVIDERS[0])
}

/// The card's providers (an older card: the one it had), and the one shown.
fn providers_of(f: &Value) -> (Vec<String>, String) {
    let mut list: Vec<String> = f["providers"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).filter(|p| PROVIDERS.iter().any(|q| q.0 == *p)).map(str::to_owned).collect();
    let shown = f["service"].as_str().filter(|s| PROVIDERS.iter().any(|q| q.0 == *s)).unwrap_or("youtube").to_owned();
    if list.is_empty() {
        list.push(shown.clone());
    }
    let shown = if list.contains(&shown) { shown } else { list[0].clone() };
    (list, shown)
}

// ---- what plays, wherever ----

/// What plays, for the pill: Orkestri's own player first, then Spotify (signed in), then the system's media.
#[derive(Clone, PartialEq)]
enum Source {
    Native,
    Spotify,
    System,
}

/// (title, artist, playing, cover file, under, source)
fn playing_now(ctx: &egui::Context) -> Option<(String, String, bool, String, String, Source)> {
    if let Some((item, playing, _)) = ytmusic::now() {
        return Some((item.name, item.sub, playing, item.cover, "No Orkestri".into(), Source::Native));
    }
    if spotify::signed_in() {
        let s = spotify::S.lock().unwrap();
        if s.now["title"].is_string() {
            let text = |k: &str| s.now[k].as_str().unwrap_or_default().to_owned();
            return Some((text("title"), text("artist"), s.now["playing"] == true, text("coverFile"), "Spotify".into(), Source::Spotify));
        }
    }
    sysmedia::now(ctx).map(|n| (n.title, n.artist, n.playing, n.cover, n.app, Source::System))
}

/// `action` (play, pause, next, prev) on `source`.
fn act(ctx: &egui::Context, source: &Source, action: &'static str) {
    match source {
        Source::Native => match action {
            "play" => ytmusic::resume(),
            "pause" => ytmusic::pause(),
            "next" => ytmusic::next(false),
            _ => ytmusic::prev(),
        },
        Source::Spotify => spotify::spawn(ctx, move || {
            spotify::control(action)?;
            std::thread::sleep(Duration::from_millis(350));
            spotify::refresh_now()
        }),
        Source::System => sysmedia::act(action),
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

// ---- the pill, in the corner ----

const PILL: f32 = 280.0;
const NOTE: f32 = 34.0;

/// The width the pill takes in the corner while the extension is on: whole while something plays, a music card exists
/// or its player is open; else (owner request 2026-12-10, BUGS #546: with no media the pill went away, and the music
/// with it) a note that grows into the pill when pressed.
pub fn pill_width(app: &App, ctx: &egui::Context) -> Option<f32> {
    if !on(app) {
        return None;
    }
    let card = || app.store.state.workspaces.iter().flat_map(|w| w["nodes"].as_array().into_iter().flatten()).any(|n| n["content"]["kind"] == "music");
    let open = ctx.data(|d| d.get_temp(Id::NULL.with("ork-music-open"))).unwrap_or(false);
    let whole = open || playing_now(ctx).is_some() || card();
    let k = ctx.animate_bool_with_time_and_easing(Id::NULL.with("ork-music-grow"), whole, crate::ui::motion::DURATION * 1.6, crate::ui::motion::ease);
    Some(NOTE + (PILL - NOTE) * k)
}

/// The pill at `rect`: what plays (its cover, title, artist), back, play/pause, next. A press on it opens the card's
/// view above it (also in the UI mode).
pub fn corner(app: &mut App, ui: &mut egui::Ui, rect: Rect, overlays: &mut Vec<Rect>) {
    let t = app.theme;
    if spotify::signed_in() {
        spotify_poll(ui.ctx());
    }
    let now = playing_now(ui.ctx());
    if now.as_ref().is_some_and(|n| n.5 == Source::Native) {
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    }
    draw::glass(ui, rect, &t);
    overlays.push(rect);
    let open_id = Id::NULL.with("ork-music-open");
    let mut open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    // The note (BUGS #546), or the pill growing from it: a press anywhere on it opens the player.
    let whole = rect.width() >= PILL - 0.5;
    let body = ui.interact(if whole { Rect::from_min_max(rect.min, Pos2::new(rect.right() - 84.0, rect.bottom())) } else { rect }, Id::NULL.with("ork-music-pill"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if body.clicked() {
        open = !open;
    }
    if !whole {
        app.glyphs.paint(ui, "music", Pos2::new(rect.left() + 10.0, rect.center().y - 7.0), 14.0, 2.0, if body.hovered() { t.fg } else { t.fg_muted });
    }
    let (title, artist, playing, file, _, source) = now.clone().unwrap_or((String::new(), String::new(), false, String::new(), String::new(), Source::System));
    if whole {
        let pic = Rect::from_center_size(Pos2::new(rect.left() + 19.0, rect.center().y), Vec2::splat(24.0));
        cover(app, ui, pic, 1.0, &file, t.accent);
        let (line1, line2) = if title.is_empty() { ("Música".to_owned(), "nada tocando".to_owned()) } else { (title, artist) };
        let room = rect.width() - 38.0 - 84.0;
        let (f1, f2) = (egui::FontId::proportional(11.5), egui::FontId::proportional(10.0));
        let (l1, l2) = (cut(ui, &line1, &f1, room), cut(ui, &line2, &f2, room));
        let p = ui.painter();
        p.text(Pos2::new(rect.left() + 37.0, rect.center().y - if l2.is_empty() { 0.0 } else { 6.5 }), Align2::LEFT_CENTER, l1, f1, t.fg);
        if !l2.is_empty() {
            p.text(Pos2::new(rect.left() + 37.0, rect.center().y + 7.0), Align2::LEFT_CENTER, l2, f2, t.fg_muted);
        }
        if let Some(action) = controls(app, ui, Pos2::new(rect.right() - 44.0, rect.center().y), 1.0, playing, Id::NULL.with("ork-music-pill-tools"))
            && now.is_some() {
            act(ui.ctx(), &source, action);
        }
    }
    // The player rises and fades in (BUGS #546), and out when closed.
    let shown = ui.ctx().animate_bool_with_time_and_easing(Id::NULL.with("ork-music-panel-shown"), open, crate::ui::motion::DURATION * 1.6, crate::ui::motion::ease);
    if shown <= 0.0 {
        ui.data_mut(|d| d.insert_temp(open_id, false));
        return;
    }
    // The player above the pill, its right edge with the pill's: the provider of what plays.
    let panel = Rect::from_min_size(Pos2::new(rect.right() - 380.0, rect.top() - 8.0 - 500.0 + (1.0 - shown) * 16.0), Vec2::new(380.0, 500.0));
    overlays.push(panel);
    let service_id = Id::NULL.with("ork-music-panel-service");
    let fallback = match source { Source::Spotify => "spotify", Source::System if now.is_some() => "system", _ => "youtube" };
    let mut service: String = ui.data(|d| d.get_temp(service_id)).unwrap_or_else(|| fallback.into());
    let all: Vec<String> = PROVIDERS.iter().map(|p| p.0.to_owned()).collect();
    egui::Area::new(Id::NULL.with("ork-music-panel")).order(egui::Order::Foreground).fixed_pos(panel.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(panel.size());
        ui.set_opacity(shown);
        let _ = ui.interact(panel, Id::NULL.with("ork-music-panel-bg"), Sense::click());
        draw::rounded(ui, panel, 12.0, t.bg_elevated, Stroke::new(1.0, t.border));
        let head = Rect::from_min_size(panel.min, Vec2::new(panel.width(), 36.0));
        if let Some(Pick::Show(s)) = tabs(app, ui, Pos2::new(head.left() + 12.0, head.center().y), 1.0, &all, &service, Id::NULL.with("ork-music-panel-tabs"), false) {
            service = s;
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

enum Pick {
    Show(String),
    /// The "+" list: a provider added or taken off.
    Toggle(String),
}

/// The providers as tabs from `at` (left, middle), then "+" (`plus`) with its list; what was pressed.
#[allow(clippy::too_many_arguments)]
fn tabs(app: &mut App, ui: &egui::Ui, at: Pos2, z: f32, list: &[String], shown: &str, key: Id, plus: bool) -> Option<Pick> {
    let t = app.theme;
    let mut x = at.x;
    let mut pressed = None;
    for id in list {
        let (_, name, _, _) = provider(id);
        let font = sans(11.0 * z, 600.0);
        let w = draw::width(ui, name, font) + 18.0 * z;
        let r = Rect::from_min_size(Pos2::new(x, at.y - 11.0 * z), Vec2::new(w, 22.0 * z));
        let on = shown == id;
        let hit = ui.interact(r, key.with(id.as_str()), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if on || hit.hovered() {
            draw::fill(ui, r, 11.0 * z, if on { t.accent_soft } else { t.bg_hover });
        }
        draw::text(ui, r.center().x, r.top() + 4.0 * z, 14.0 * z, name, font, if on { t.accent } else { t.fg_muted }, Align2::CENTER_TOP, None);
        if hit.clicked() {
            pressed = Some(Pick::Show(id.clone()));
        }
        x = r.right() + 4.0 * z;
    }
    if !plus {
        return pressed;
    }
    // Own (owner request 2026-11-28, BUGS #386): "+" lists every provider with what it can and cannot do; a press adds
    // it (or takes it off, but never the last one).
    let b = Rect::from_center_size(Pos2::new(x + 11.0 * z, at.y), Vec2::splat(22.0 * z));
    let open_id = key.with("plus-open");
    let mut open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    let hit = ui.interact(b, key.with("plus"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Adicionar provedor");
    if hit.hovered() || open {
        draw::fill(ui, b, 11.0 * z, t.bg_hover);
    }
    app.glyphs.paint(ui, "plus", b.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.0, t.fg_muted);
    if hit.clicked() {
        open = !open;
    }
    if open {
        let w = 300.0 * z;
        let menu = Rect::from_min_size(Pos2::new(b.left().min(ui.clip_rect().right() - w - 8.0), b.bottom() + 6.0 * z), Vec2::new(w, 0.0));
        let area = egui::Area::new(key.with("plus-menu")).order(egui::Order::Foreground).fixed_pos(menu.min).show(ui.ctx(), |ui| {
            egui::Frame::new().fill(t.bg_elevated).stroke(Stroke::new(1.0, t.border)).corner_radius(10.0 * z).inner_margin(6.0 * z).show(ui, |ui| {
                ui.set_width(w - 12.0 * z);
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0 * z);
                for (id, name, colour, limits) in PROVIDERS {
                    let added = list.iter().any(|p| p == id);
                    let galley = ui.painter().layout(limits.to_owned(), egui::FontId::proportional(10.5 * z), t.fg_muted, w - 56.0 * z);
                    let h = 26.0 * z + galley.size().y + 8.0 * z;
                    let (r, row) = ui.allocate_exact_size(Vec2::new(w - 12.0 * z, h), Sense::click());
                    let row = row.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if row.hovered() {
                        draw::fill(ui, r, 8.0 * z, t.bg_hover);
                    }
                    ui.painter().circle_filled(Pos2::new(r.left() + 14.0 * z, r.top() + 15.0 * z), 5.0 * z, colour);
                    draw::text(ui, r.left() + 28.0 * z, r.top() + 7.0 * z, 16.0 * z, name, sans(12.0 * z, 600.0), t.fg, Align2::LEFT_TOP, None);
                    if added {
                        app.glyphs.paint(ui, "check", Pos2::new(r.right() - 22.0 * z, r.top() + 8.0 * z), 14.0 * z, 2.0, t.accent);
                    }
                    ui.painter().galley(Pos2::new(r.left() + 28.0 * z, r.top() + 26.0 * z), galley, t.fg_muted);
                    if row.clicked() && !(added && list.len() == 1) {
                        pressed = Some(Pick::Toggle(id.to_owned()));
                    }
                }
            });
        });
        let gone = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !b.contains(p)));
        if gone || pressed.is_some() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
    pressed
}

// ---- the card `music` ----

pub fn create() -> ((f64, f64), Value) {
    ((380.0, 560.0), json!({ "name": "Música", "providers": ["youtube", "system"], "service": "youtube" }))
}

pub fn paint(app: &mut App, ui: &mut egui::Ui, card: &crate::cards::Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let (list, shown) = providers_of(&card.node["content"]["music"]);
    let mid = r.top() + 18.0 * z;
    app.glyphs.paint(ui, "music", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, provider(&shown).2);
    let patch = |app: &mut App, p: Value| { let _ = app.store.change("node.patch", card.workspace_id, vec![node.clone().into(), json!({ "content": { "kind": "music", "patch": p } })]); };
    match tabs(app, ui, Pos2::new(r.left() + 32.0 * z, mid), z, &list, &shown, Id::NULL.with(("ork-music-tabs", &node)), true) {
        Some(Pick::Show(s)) => patch(app, json!({ "service": s })),
        Some(Pick::Toggle(p)) => {
            let mut next = list.clone();
            let added = !next.contains(&p);
            if added { next.push(p.clone()); } else { next.retain(|x| *x != p); }
            let show = if added { p } else if shown == p { next[0].clone() } else { shown.clone() };
            patch(app, json!({ "providers": next, "service": show }));
        }
        None => {}
    }
    crate::cards::close_x(app, ui, Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 7.0 * z), Vec2::splat(22.0 * z)), z, &node);
    ui.painter().hline(r.x_range(), r.top() + 36.0 * z, Stroke::new(z, t.border));
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + 36.0 * z), r.max);
    view(app, ui, body, z, &node, &shown, Some((card.workspace_id, &node)));
}

/// The player of `service` in `r`: the card's body, or the pill's panel (`host` None: nothing to make beside it).
fn view(app: &mut App, ui: &mut egui::Ui, r: Rect, z: f32, key: &str, service: &str, host: Option<(&str, &str)>) {
    match service {
        "spotify" => spotify_view(app, ui, r, z, key),
        "system" => system_view(app, ui, r, z, key),
        _ => youtube(app, ui, r, z, key, host),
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
                s.now_at = Some(std::time::Instant::now()); // not asked again at once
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

/// The search typed in field `id` at `rect`: the text, and the text to search now (Enter, or the typing paused 0.6 s).
fn search_field(app: &mut App, ui: &mut egui::Ui, rect: Rect, z: f32, id: Id, hint: &str) -> (String, Option<String>) {
    let q_id = id.with("q");
    let mut q: String = ui.data(|d| d.get_temp(q_id)).unwrap_or_default();
    let (typed_id, asked_id) = (id.with("typed"), id.with("asked"));
    let before = q.clone();
    let entered = field(app, ui, rect, z, id.with("field"), &mut q, hint);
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
    let ask = ((entered || paused) && !q.trim().is_empty() && (entered || q.trim() != asked_before)).then(|| q.trim().to_owned());
    if let Some(a) = &ask {
        ui.data_mut(|d| d.insert_temp(asked_id, a.clone()));
    }
    ui.data_mut(|d| d.insert_temp(q_id, q.clone()));
    (q, ask)
}

/// A cover (a file on this computer) in `rect`, or a disc while there is none.
fn cover(app: &mut App, ui: &egui::Ui, rect: Rect, z: f32, file: &str, tint: Color32) {
    let t = app.theme;
    match (!file.is_empty()).then(|| crate::cards::terminal::composer::picture(app, ui, file)).flatten() {
        Some((tex, size)) => {
            // Cut to a square from the middle (a video's picture is wide).
            let (w, h) = (size.x.max(1.0), size.y.max(1.0));
            let uv = if w > h { let m = (1.0 - h / w) / 2.0; Rect::from_min_max(Pos2::new(m, 0.0), Pos2::new(1.0 - m, 1.0)) } else { let m = (1.0 - w / h) / 2.0; Rect::from_min_max(Pos2::new(0.0, m), Pos2::new(1.0, 1.0 - m)) };
            ui.painter().add(egui::epaint::RectShape::filled(rect, draw::radius_of(6.0 * z), Color32::WHITE).with_texture(tex.id(), uv));
        }
        None => {
            draw::fill(ui, rect, 6.0 * z, t.fg.gamma_multiply(0.08));
            ui.painter().circle_filled(rect.center(), rect.width() * 0.28, tint);
            ui.painter().circle_filled(rect.center(), rect.width() * 0.08, t.bg);
        }
    }
}

/// The rows (title, second line, cover file) in a scrolled list at `list`, row `current` lit; the one pressed.
#[allow(clippy::too_many_arguments)]
fn rows(app: &mut App, ui: &mut egui::Ui, list: Rect, z: f32, key: Id, items: &[(String, String, String)], tint: Color32, current: Option<usize>) -> Option<usize> {
    let t = app.theme;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list).id_salt(key));
    child.set_clip_rect(list.intersect(ui.clip_rect()));
    let mut chosen = None;
    egui::ScrollArea::vertical().id_salt(key.with("scroll")).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for (i, (name, sub, file)) in items.iter().enumerate() {
            let (rect, hit) = ui.allocate_exact_size(Vec2::new(list.width(), 44.0 * z), Sense::click());
            let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.hovered() || current == Some(i) {
                draw::fill(ui, rect.shrink2(Vec2::new(6.0 * z, 1.0 * z)), 8.0 * z, if current == Some(i) { t.accent_soft } else { t.bg_hover });
            }
            let pic = Rect::from_min_size(Pos2::new(rect.left() + 12.0 * z, rect.top() + 6.0 * z), Vec2::splat(32.0 * z));
            cover(app, ui, pic, z, file, tint);
            let x = pic.right() + 10.0 * z;
            let room = rect.right() - 14.0 * z - x;
            draw::text(ui, x, rect.top() + 6.0 * z, 16.0 * z, name, sans(12.0 * z, 600.0), if current == Some(i) { t.accent_text() } else { t.fg }, Align2::LEFT_TOP, Some(room));
            draw::text(ui, x, rect.top() + 23.0 * z, 15.0 * z, sub, sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(room));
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

/// A thin bar of `share` under the block at `y`; a press on it answers where (0..1).
/// Own (owner report 2026-12-11, BUGS #553: "n da pra mexer no progresso da musica, n tem volume"): a bar from `x0` to
/// `x1` at `y`, `share` of it filled; pressed or dragged, it follows the pointer and gives where it was let go.
#[allow(clippy::too_many_arguments)]
fn slider(app: &App, ui: &egui::Ui, x0: f32, x1: f32, y: f32, z: f32, share: f32, key: Id, tint: Color32) -> Option<f32> {
    let t = app.theme;
    let bar = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + 3.0 * z));
    let hit = ui.interact(bar.expand2(Vec2::new(4.0 * z, 6.0 * z)), key, Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let at = hit.interact_pointer_pos().or_else(|| ui.input(|i| i.pointer.latest_pos())).map(|p| ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
    let shown = if hit.dragged() || hit.drag_stopped() { at.unwrap_or(share) } else { share.clamp(0.0, 1.0) };
    draw::fill(ui, bar, 1.5 * z, t.fg.gamma_multiply(0.12));
    draw::fill(ui, Rect::from_min_size(bar.min, Vec2::new(bar.width() * shown, bar.height())), 1.5 * z, tint);
    if hit.hovered() || hit.dragged() {
        ui.painter().circle_filled(Pos2::new(bar.left() + bar.width() * shown, bar.center().y), 5.0 * z, t.fg);
    }
    (hit.clicked() || hit.drag_stopped()).then_some(at).flatten()
}

/// The progress bar of what plays, left of the volume.
fn progress(app: &App, ui: &egui::Ui, r: Rect, y: f32, z: f32, share: f32, key: Id, tint: Color32) -> Option<f32> {
    slider(app, ui, r.left() + 12.0 * z, r.right() - 108.0 * z, y, z, share, key, tint)
}

/// Own (BUGS #553): the volume (0 to 1), right of the progress: a speaker and a short bar.
fn volume(app: &mut App, ui: &egui::Ui, r: Rect, y: f32, z: f32, level: f32, key: Id, tint: Color32) -> Option<f32> {
    let icon = if level <= 0.001 { "volume-x" } else { "volume-2" };
    app.glyphs.paint(ui, icon, Pos2::new(r.right() - 96.0 * z, y - 4.5 * z), 12.0 * z, 1.6 * z, app.theme.fg_muted);
    slider(app, ui, r.right() - 78.0 * z, r.right() - 12.0 * z, y, z, level, key, tint)
}

/// A line of the foot (`text` at the left, in `ink`) and, at the right, a button `label`; whether it was pressed.
fn foot(app: &App, ui: &egui::Ui, r: Rect, z: f32, text: &str, ink: Color32, label: &str, key: Id) -> bool {
    let t = app.theme;
    let foot = r.bottom() - 30.0 * z;
    ui.painter().hline(r.x_range(), foot, Stroke::new(z, t.border));
    let font = sans(10.5 * z, 500.0);
    let w = if label.is_empty() { 0.0 } else { draw::width(ui, label, font) + 12.0 * z };
    let b = Rect::from_min_size(Pos2::new(r.right() - 8.0 * z - w, foot + 5.0 * z), Vec2::new(w, 20.0 * z));
    if !text.is_empty() {
        draw::text(ui, r.left() + 12.0 * z, foot + 8.0 * z, 14.0 * z, text, font, ink, Align2::LEFT_TOP, Some(b.left() - r.left() - 20.0 * z));
    }
    if label.is_empty() {
        return false;
    }
    let hit = ui.interact(b, key, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if hit.hovered() {
        draw::fill(ui, b, 6.0 * z, t.bg_hover);
    }
    draw::text(ui, b.center().x, b.top() + 3.0 * z, 14.0 * z, label, font, if hit.hovered() { t.fg } else { t.fg_muted }, Align2::CENTER_TOP, None);
    hit.clicked()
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
        for (i, line) in ["Precisa de Spotify Premium e de estar entre", "as 5 contas liberadas no app do Orkestri.", "O som sai do app do Spotify aberto no PC ou no celular."].iter().enumerate() {
            draw::text(ui, c.x, b.bottom() + (14.0 + 16.0 * i as f32) * z, 15.0 * z, line, sans(10.5 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(r.width() - 24.0 * z));
        }
        if !error.is_empty() {
            draw::text(ui, c.x, b.bottom() + 68.0 * z, 15.0 * z, &error, sans(10.5 * z, 500.0), t.warning, Align2::CENTER_TOP, Some(r.width() - 48.0 * z));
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
    let (progress_ms, duration) = (now["progress"].as_f64().unwrap_or(0.0), now["duration"].as_f64().unwrap_or(0.0));
    if duration > 0.0 {
        let gone = if playing { now_at.map_or(0.0, |a| a.elapsed().as_secs_f64() * 1000.0) } else { 0.0 };
        // Own (BUGS #553): a press or a drag seeks, the volume beside it (of the device that plays).
        if let Some(at) = progress(app, ui, r, bottom + 10.0 * z, z, ((progress_ms + gone) / duration) as f32, id.with("bar"), SPOTIFY_GREEN) {
            let ms = (at as f64 * duration) as i64;
            spotify::spawn(&ctx, move || { spotify::call("PUT", &format!("/me/player/seek?position_ms={ms}"), None)?; spotify::refresh_now() });
        }
    }
    if let Some(v) = now["volume"].as_f64()
        && let Some(level) = volume(app, ui, r, bottom + 10.0 * z, z, (v / 100.0) as f32, id.with("vol"), SPOTIFY_GREEN) {
        let percent = (level * 100.0).round() as i64;
        spotify::spawn(&ctx, move || { spotify::call("PUT", &format!("/me/player/volume?volume_percent={percent}"), None)?; spotify::refresh_now() });
    }
    // The search; empty, the person's playlists.
    let search = Rect::from_min_size(Pos2::new(r.left() + 12.0 * z, bottom + 22.0 * z), Vec2::new(r.width() - 24.0 * z, 30.0 * z));
    let (q, ask) = search_field(app, ui, search, z, id, "Buscar música ou playlist");
    if let Some(asked) = ask {
        spotify::spawn(&ctx, move || {
            let found = spotify::search(&asked)?;
            let mut s = spotify::S.lock().unwrap();
            s.results = found;
            s.searched = asked;
            Ok(())
        });
    }
    let searching = !q.trim().is_empty() && searched == q.trim();
    let items = if searching { results } else { lists };
    let heading = if searching { "Resultados" } else if !q.trim().is_empty() { "Buscando…" } else if busy && items.is_empty() { "Carregando…" } else { "Suas playlists" };
    draw::text(ui, r.left() + 14.0 * z, search.bottom() + 10.0 * z, 14.0 * z, heading, sans(10.5 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
    let list = Rect::from_min_max(Pos2::new(r.left(), search.bottom() + 28.0 * z), Pos2::new(r.right(), r.bottom() - 30.0 * z));
    let shown: Vec<(String, String, String)> = items.iter().map(|i| (i.name.clone(), i.sub.clone(), i.cover.clone())).collect();
    if let Some(i) = rows(app, ui, list, z, id.with("rows"), &shown, SPOTIFY_GREEN, None) {
        let uri = items[i].uri.clone();
        spotify::spawn(&ctx, move || {
            spotify::play(&uri)?;
            std::thread::sleep(Duration::from_millis(500));
            spotify::refresh_now()
        });
    }
    // The foot: what went wrong, or where it plays (a press moves it to the next Spotify open); Sair.
    let (line, ink) = if error.is_empty() { (if device.is_empty() { "Aparelho: nenhum aberto".to_owned() } else { format!("Aparelho: {device}") }, t.fg_muted) } else { (error, t.warning) };
    if foot(app, ui, r, z, &line, ink, "Sair", id.with("out")) {
        spotify::sign_out(app);
        LISTED.store(false, Relaxed);
    }
}

/// Own (BUGS #386): Mídia do PC: what plays in any app, its cover and buttons.
fn system_view(app: &mut App, ui: &mut egui::Ui, r: Rect, z: f32, key: &str) {
    let t = app.theme;
    let id = Id::NULL.with(("ork-sysmedia", key));
    let tint = provider("system").2;
    let now = sysmedia::now(ui.ctx());
    let (title, artist, playing, file, app_name) = now.clone().map(|n| (n.title, n.artist, n.playing, n.cover, n.app)).unwrap_or_default();
    let under = if app_name.is_empty() { String::new() } else { format!("Tocando no {app_name}") };
    let (pressed, bottom) = now_block(app, ui, r, z, id, (&title, &artist, playing, &file), &under, tint);
    if let Some(action) = pressed && now.is_some() {
        sysmedia::act(action);
    }
    // Own (BUGS #553): where it is (a press or a drag seeks) and the volume of the app that plays.
    if let Some(n) = &now {
        if n.len > 0.0 && let Some(at) = progress(app, ui, r, bottom + 10.0 * z, z, (n.position() / n.len) as f32, id.with("bar"), tint) {
            sysmedia::seek(at as f64 * n.len);
        }
        if let Some(v) = n.volume && let Some(level) = volume(app, ui, r, bottom + 10.0 * z, z, v, id.with("vol"), tint) {
            sysmedia::set_volume(level);
        }
        if n.playing {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }
    let lines: &[&str] = if now.is_some() { &["O que toca em qualquer app do PC aparece aqui:", "Spotify, um vídeo no navegador, um player…"] } else { &["Nada tocando no PC agora.", "Abra o Spotify, um vídeo ou qualquer player", "e ele aparece aqui, com a capa e os botões."] };
    for (i, line) in lines.iter().enumerate() {
        draw::text(ui, r.center().x, bottom + (40.0 + 17.0 * i as f32) * z, 16.0 * z, line, sans(11.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(r.width() - 24.0 * z));
    }
}

// ---- YouTube Music, played here ----

/// What the YouTube Music view shows: a search's results, the playlist opened, the sign-in under way.
#[derive(Default)]
struct Yt {
    results: Vec<ytmusic::Item>,
    searched: String,
    busy: bool,
    opened: Option<(String, Vec<ytmusic::Item>)>,
    /// The sign-in portal (workspace, its card), the login its cookies hold once found, when they were last read.
    signing: Option<(String, String)>,
    signed: Option<String>,
    polled: Option<std::time::Instant>,
    error: String,
}

static YT: LazyLock<Mutex<Yt>> = LazyLock::new(Mutex::default);

/// The person's sealed YouTube Music cookies, opened once into the player (BUGS #386).
fn load_cookies(preferences: &Value) {
    let mut s = ytmusic::S.lock().unwrap();
    if s.cookies.is_none() && let Some(open) = preferences["ytmusicCookies"].as_str().and_then(crate::gateway::open) {
        s.cookies = Some(open);
    }
}

/// `f` on a thread; the window drawn again after, its error kept for the view.
fn yt_spawn(ctx: &egui::Context, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    YT.lock().unwrap().busy = true;
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let r = f();
        let mut y = YT.lock().unwrap();
        y.busy = false;
        y.error = r.err().unwrap_or_default();
        drop(y);
        ctx.request_repaint();
    });
}

const SIGN_IN: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";

fn youtube(app: &mut App, ui: &mut egui::Ui, r: Rect, z: f32, key: &str, host: Option<(&str, &str)>) {
    let t = app.theme;
    let ctx = ui.ctx().clone();
    let id = Id::NULL.with(("ork-yt", key));
    let tint = provider("youtube").2;
    load_cookies(&app.store.state.preferences);
    finish_sign_in(app);
    let (signed_in, playlists, listed, loading, player_error) = {
        let s = ytmusic::S.lock().unwrap();
        (s.cookies.is_some(), s.playlists.clone(), s.listed, s.loading.clone(), s.error.clone())
    };
    if signed_in && !listed {
        ytmusic::S.lock().unwrap().listed = true;
        yt_spawn(&ctx, || {
            let lists = ytmusic::playlists()?;
            ytmusic::S.lock().unwrap().playlists = lists;
            Ok(())
        });
    }
    // What plays here, its progress (a press seeks).
    let now = ytmusic::now();
    let (title, artist, playing, file) = now.as_ref().map(|(i, p, _)| (i.name.clone(), i.sub.clone(), *p, i.cover.clone())).unwrap_or_default();
    let under = if !loading.is_empty() { loading.clone() } else if now.is_some() { "No Orkestri".into() } else { String::new() };
    let (pressed, bottom) = now_block(app, ui, r, z, id, (&title, &artist, playing, &file), &under, tint);
    match pressed {
        Some("play" | "pause") => ytmusic::toggle(),
        Some("next") => ytmusic::next(false),
        Some(_) => ytmusic::prev(),
        None => {}
    }
    if let Some((item, playing, pos)) = &now {
        if item.secs > 0.0 && let Some(at) = progress(app, ui, r, bottom + 10.0 * z, z, pos / item.secs, id.with("bar"), tint) {
            ytmusic::seek(at * item.secs);
        }
        if let Some(level) = volume(app, ui, r, bottom + 10.0 * z, z, ytmusic::volume(), id.with("vol"), tint) {
            ytmusic::set_volume(level);
        }
        if *playing || !loading.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }
    let search = Rect::from_min_size(Pos2::new(r.left() + 12.0 * z, bottom + 22.0 * z), Vec2::new(r.width() - 24.0 * z, 30.0 * z));
    let (q, ask) = search_field(app, ui, search, z, id, "Buscar no YouTube Music");
    if let Some(asked) = ask {
        yt_spawn(&ctx, move || {
            let found = ytmusic::search(&asked)?;
            let mut y = YT.lock().unwrap();
            y.results = found;
            y.searched = asked;
            Ok(())
        });
    }
    let (results, searched, opened, busy, view_error, signing) = {
        let y = YT.lock().unwrap();
        (y.results.clone(), y.searched.clone(), y.opened.clone(), y.busy, y.error.clone(), y.signing.clone())
    };
    let searching = !q.trim().is_empty();
    let (heading, items, back): (String, Vec<ytmusic::Item>, bool) = if searching {
        (if searched == q.trim() { "Resultados".into() } else { "Buscando…".into() }, if searched == q.trim() { results } else { vec![] }, false)
    } else if let Some((name, songs)) = opened {
        (format!("‹  {name}"), songs, true)
    } else if signed_in {
        (if playlists.is_empty() && busy { "Carregando suas playlists…".into() } else { "Suas playlists".into() }, playlists, false)
    } else {
        ("Busque uma música, artista ou álbum".into(), vec![], false)
    };
    let head = Rect::from_min_size(Pos2::new(r.left() + 8.0 * z, search.bottom() + 6.0 * z), Vec2::new(r.width() - 16.0 * z, 20.0 * z));
    if back && ui.interact(head, id.with("back"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        YT.lock().unwrap().opened = None;
    }
    draw::text(ui, r.left() + 14.0 * z, search.bottom() + 10.0 * z, 14.0 * z, &heading, sans(10.5 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, Some(r.width() - 28.0 * z));
    let list = Rect::from_min_max(Pos2::new(r.left(), search.bottom() + 28.0 * z), Pos2::new(r.right(), r.bottom() - 30.0 * z));
    let current = now.as_ref().and_then(|(i, _, _)| items.iter().position(|x| x.id == i.id));
    let shown: Vec<(String, String, String)> = items.iter().map(|i| (i.name.clone(), if i.playlist { i.sub.clone() } else { i.sub.clone() }, i.cover.clone())).collect();
    if let Some(i) = rows(app, ui, list, z, id.with("rows"), &shown, tint, current) {
        let item = items[i].clone();
        if item.playlist {
            let name = item.name.clone();
            yt_spawn(&ctx, move || {
                let songs = ytmusic::playlist(&item.id)?;
                YT.lock().unwrap().opened = Some((name, songs));
                Ok(())
            });
        } else {
            ytmusic::play(items.iter().filter(|x| !x.playlist).cloned().collect(), items.iter().filter(|x| !x.playlist).position(|x| x.id == item.id).unwrap_or(0));
        }
    }
    // The foot: an error, or the sign-in.
    let error = if !player_error.is_empty() { player_error } else { view_error };
    if let Some((ws, portal)) = signing {
        // Owner 2026-11-28 ("se eu já estiver logado não detecta"): the portal's cookies read every 1.5 s, so a login
        // already there (the portals' shared one) or just made is found with no press.
        let due = YT.lock().unwrap().polled.is_none_or(|t| t.elapsed() > Duration::from_millis(1500));
        if due {
            YT.lock().unwrap().polled = Some(std::time::Instant::now());
            let c = ctx.clone();
            crate::webview::cookies_of(&portal, "https://music.youtube.com", move |cookies| {
                if let Some(h) = ytmusic::header_of(&cookies) {
                    YT.lock().unwrap().signed = Some(h);
                    c.request_repaint();
                }
            });
        }
        ctx.request_repaint_after(Duration::from_millis(1500));
        let gone = !node_ids(app, &ws).contains(&portal);
        if foot(app, ui, r, z, "Entre com Google na janela ao lado; o Orkestri percebe sozinho", t.fg_muted, "Cancelar", id.with("done")) || gone {
            YT.lock().unwrap().signing = None;
            if !gone {
                let _ = app.store.change("node.deleteMany", &ws, vec![json!([portal])]);
            }
        }
    } else if signed_in {
        if foot(app, ui, r, z, &error, t.warning, "Sair", id.with("out")) {
            ytmusic::S.lock().unwrap().cookies = None;
            ytmusic::S.lock().unwrap().playlists.clear();
            ytmusic::S.lock().unwrap().listed = false;
            let _ = app.store.call("preferences.set", vec![json!({ "ytmusicCookies": null })]);
        }
    } else {
        let label = if host.is_some() && cfg!(windows) { "Entrar com Google" } else { "" };
        let line = if error.is_empty() { if label.is_empty() { "Entre com Google pelo card Música" } else { "Opcional: suas playlists" } } else { &error };
        if foot(app, ui, r, z, line, if error.is_empty() { t.fg_muted } else { t.warning }, label, id.with("in"))
            && let Some((ws, card)) = host {
            let before: Vec<String> = node_ids(app, ws);
            // The portals' shared login: a Google account already signed in there is found at once.
            crate::cards::create_beside(app, ws, card, "portal", &json!({ "name": "Entrar no YouTube Music", "url": SIGN_IN, "storageScope": "global" }));
            let portal = node_ids(app, ws).into_iter().find(|n| !before.contains(n));
            if let Some(portal) = portal {
                let mut y = YT.lock().unwrap();
                y.signing = Some((ws.to_owned(), portal));
                y.signed = None;
                y.polled = None;
                y.error.clear();
            }
        }
    }
}

fn node_ids(app: &App, ws: &str) -> Vec<String> {
    app.store.state.workspaces.iter().find(|w| w["id"] == ws).into_iter().flat_map(|w| w["nodes"].as_array().into_iter().flatten())
        .filter_map(|n| n["id"].as_str().map(str::to_owned)).collect()
}

/// Own (BUGS #386): the sign-in portal's cookies came back holding a login: kept sealed, the portal taken off the canvas.
fn finish_sign_in(app: &mut App) {
    let done = {
        let mut y = YT.lock().unwrap();
        if y.signing.is_some() && y.signed.is_some() { let s = y.signing.take(); s.zip(y.signed.take()) } else { None }
    };
    let Some(((ws, portal), cookies)) = done else { return };
    {
        let mut s = ytmusic::S.lock().unwrap();
        s.cookies = Some(cookies.clone());
        s.listed = false;
    }
    let sealed = crate::gateway::seal(&cookies).map_or(Value::Null, Value::from);
    let _ = app.store.call("preferences.set", vec![json!({ "ytmusicCookies": sealed })]);
    let _ = app.store.change("node.deleteMany", &ws, vec![json!([portal])]);
}

// ---- the agents ----

/// The last search an agent made, for `play 2`.
static LAST: LazyLock<Mutex<Vec<ytmusic::Item>>> = LazyLock::new(Mutex::default);

/// An agent's `orkestri code "Música" ...`, on the card's provider (`fields`: the card's; `preferences` for the
/// sealed logins, as the core may run before the window opened them).
pub fn agent(preferences: &Value, fields: &Value, op: &str, words: &[String]) -> Result<String, String> {
    let (_, shown) = providers_of(fields);
    let rest = words.join(" ");
    match shown.as_str() {
        "spotify" => spotify::agent(&preferences["spotifyRefresh"], op, words),
        "system" => match op {
            "now" => Ok(sysmedia::read_now().map_or("nothing playing".into(), |n| format!("{} {} - {} on {}", if n.playing { "playing" } else { "paused" }, n.title, n.artist, n.app))),
            "play" | "pause" | "next" | "prev" => { sysmedia::act(op); Ok(op.to_owned()) }
            _ => Err("Usage (Mídia do PC): orkestri code \"Música\" now | play | pause | next | prev".into()),
        },
        _ => {
            load_cookies(preferences);
            let lines = |list: &[ytmusic::Item]| list.iter().enumerate().map(|(i, x)| format!("{}. {} - {}", i + 1, x.name, x.sub)).collect::<Vec<_>>().join("\n");
            match op {
                "now" => Ok(ytmusic::now().map_or("nothing playing".into(), |(i, p, pos)| format!("{} {} - {} ({:.0}s of {:.0}s)", if p { "playing" } else { "paused" }, i.name, i.sub, pos, i.secs))),
                "search" => {
                    let found = ytmusic::search(&rest)?;
                    let text = lines(&found);
                    *LAST.lock().unwrap() = found;
                    Ok(if text.is_empty() { format!("nothing found for {rest}") } else { text })
                }
                "play" if rest.is_empty() => { ytmusic::resume(); Ok("play".into()) }
                "play" => {
                    let last = LAST.lock().unwrap().clone();
                    let (list, at) = match rest.parse::<usize>() {
                        Ok(n) if n >= 1 && n <= last.len() => (last, n - 1),
                        _ => (ytmusic::search(&rest)?, 0),
                    };
                    let name = list.get(at).map(|i| format!("{} - {}", i.name, i.sub)).ok_or(format!("nothing found for {rest}"))?;
                    ytmusic::play(list, at);
                    Ok(format!("playing {name}"))
                }
                "pause" => { ytmusic::pause(); Ok("pause".into()) }
                "next" => { ytmusic::next(false); Ok("next".into()) }
                "prev" => { ytmusic::prev(); Ok("prev".into()) }
                "playlists" => Ok(lines(&ytmusic::playlists()?)),
                _ => Err("Usage (YouTube Music): orkestri code \"Música\" now | search text | play [n | text] | pause | next | prev | playlists".into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    #[test]
    fn a_card_keeps_its_providers_and_an_old_one_its_service() {
        assert!(super::control_js("next").ends_with("(\"next\")"));
        let (list, shown) = super::providers_of(&json!({ "service": "spotify" }));
        assert_eq!((list, shown.as_str()), (vec!["spotify".to_owned()], "spotify"));
        let (list, shown) = super::providers_of(&json!({ "providers": ["youtube", "system", "other"], "service": "gone" }));
        assert_eq!((list.len(), shown.as_str()), (2, "youtube"));
    }
}
