// ui/src/cards/PortalCard.jsx and ui/styles/portal.css: a web page inside the canvas. Laid out as the reference draws it
// (run vela-cards, scene 605): a strip of 32 with a globe and the name (pressed, it becomes a field that renames the
// portal), a row with back, forward, reload and the address in a pill (pressed, it becomes a field; Enter goes there),
// then the page.
// Entry points: `paint`, `toolbar` (Recarregar, the link tools, Design, Editar…, Ocultar barra, Fechar portal), `create`,
// `portal_address` (the address a typed text opens, or None when it is refused).
// The page itself is not drawn here: it is a WebView2 page (webview.rs) painted over the card below the bar (the whole
// card under the strip when the bar is hidden), laid out at zoom 1 and scaled with the camera, zoomed on its own by
// Ctrl+wheel and Ctrl+plus and minus (`pageZoom`), created with the
// stored address, the partition of `storageScope` (isolated `persist:portal-<node>`, workspace `persist:portal-ws-<ws>`,
// global the shared one) and `customUserAgent`; muted by `isMuted`; destroyed while `isUnloaded`; hidden while an
// opaque box covers it. It reports did-navigate (the card then stores `url` with node.patch and enables back/forward from its
// history) and dom-ready; it is asked to goBack, goForward, reload and loadURL. Until it exists the page area is the
// white the JS draws while loading, back and forward stay disabled, and an address typed is stored as the portal's url.
// webview: `crate::webview` is that web view; `paint` asks for it each frame (`webview::want`) and drives it.
// `form` is PortalForm: the box of a new portal and of Editar… (the tool, and the row of the card's menu).
// Own (owner item 128): `storageScope` is shown as the portal's login (`partition_of`, `new_scope`); "Esquecer login…" of
// the menu asks in `forget_box`; webview.rs keeps the logins.
// Design (the brush: DesignLayer and AskBox) is `design_layer` and `ask_box`.
// ponytail: the size readout shows only with `portalSizeReadout: 'always'` (the resize of the canvas is not told to the card).
use super::tools::{self, At, Bar, pick};
use super::{Ask, Card, Link};
use crate::{App, dialog, draw};
use crate::webview::Asked as PageAsked;
use crate::draw::{mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Key, Pos2, Rect, Sense, Ui, Vec2};
use serde_json::{Value, json};

pub const HEADER: f32 = 32.0;

/// Own (owner request 2026-11-24, BUGS #195): "Testar responsividade": the page laid out at a device's size (css px),
/// shown whole inside the card (scaled down when the card is smaller). "" is Responsivo: the page fills the card.
pub const DEVICES: [(&str, &str, f32, f32); 10] = [
    ("iphone-se", "iPhone SE", 375.0, 667.0), ("iphone-14", "iPhone 14", 390.0, 844.0), ("iphone-14-pro-max", "iPhone 14 Pro Max", 430.0, 932.0),
    ("pixel-7", "Pixel 7", 412.0, 915.0), ("galaxy-s20-ultra", "Galaxy S20 Ultra", 412.0, 915.0), ("ipad-mini", "iPad Mini", 768.0, 1024.0),
    ("ipad-pro", "iPad Pro 12.9\"", 1024.0, 1366.0), ("laptop", "Laptop", 1366.0, 768.0), ("desktop", "Desktop", 1920.0, 1080.0), ("", "", 0.0, 0.0),
];

/// Own (BUGS #195): who drives the page: "interact" (agents read and act, the default), "read", "manual" (agents
/// refused: the person has it), with their words.
const CONTROLS: [(&str, &str, &str); 3] = [("interact", "Ler e interagir", "Read and interact"), ("read", "Somente leitura", "Read only"), ("manual", "Controle manual", "Manual control")];

/// portalAddress: a text typed without a scheme gets one (https, or http for the machine itself); `host:port` is a host
/// and its port, not a scheme. After that only http and https are taken.
pub fn portal_address(value: &str) -> Option<String> {
    let text = value.trim();
    let scheme_len = text.find(':').filter(|&i| i > 0 && text[..i].chars().enumerate().all(|(k, c)| if k == 0 { c.is_ascii_alphabetic() } else { c.is_ascii_alphanumeric() || "+.-".contains(c) }));
    let host_port = {
        let end = text.find(['/', '?', '#']).unwrap_or(text.len());
        let head = &text[..end];
        head.split_once(':').is_some_and(|(h, p)| !h.is_empty() && !h.contains(['@', ' ']) && (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
    };
    let own = {
        let lower = text.to_ascii_lowercase();
        let end = lower.find([':', '/', '?', '#']).unwrap_or(lower.len());
        let host = &lower[..if lower.starts_with("[::1]") { 5 } else { end }];
        host == "localhost" || host == "[::1]" || (host.starts_with("127.") && host.split('.').count() == 4 && host.split('.').all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit())))
    };
    let url = if scheme_len.is_none() || host_port { format!("{}://{text}", if own { "http" } else { "https" }) } else { text.to_owned() };
    let (scheme, rest) = url.split_once(':')?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let rest = rest.trim_start_matches(['/', '\\']);
    let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (user, hostport) = authority.rsplit_once('@').map_or(("", authority), |(u, h)| (u, h));
    let (host, port) = match hostport.rsplit_once(':').filter(|(_, p)| !p.contains(']')) {
        Some((h, p)) => (h, p),
        None => (hostport, ""),
    };
    if host.is_empty() || host.contains([' ', '<', '>', '^', '|', '%']) || !port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port = match port.parse::<u32>() {
        Ok(p) if p > 65535 => return None,
        Ok(p) if (scheme == "http" && p == 80) || (scheme == "https" && p == 443) => String::new(),
        Ok(p) => format!(":{p}"),
        Err(_) => String::new(),
    };
    let (path, after) = tail.split_at(tail.find(['?', '#']).unwrap_or(tail.len()));
    let path = if path.is_empty() { "/".to_owned() } else { path.replace('\\', "/") };
    let user = if user.is_empty() { String::new() } else { format!("{user}@") };
    Some(format!("{scheme}://{user}{}{port}{path}{after}", host.to_ascii_lowercase()).replace(' ', "%20"))
}

/// Own (owner request 2026-11-25, BUGS #255): what the address bar opens: an address, or a Google search of the words
/// typed when they are no address (words with spaces, or one word with no dot that is not this machine's).
pub fn bar_target(value: &str) -> Option<String> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let schemed = lower.starts_with("http://") || lower.starts_with("https://");
    let host = lower.split(['/', '?', '#']).next().unwrap_or_default();
    let local = host.starts_with("localhost") || host.starts_with("127.") || host.starts_with("[::1]");
    let words = text.contains(char::is_whitespace) && !schemed;
    if words || !schemed && !local && !host.contains('.') && !host.contains(':') {
        let q: String = text.bytes().map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".to_owned(),
            _ => format!("%{b:02X}"),
        }).collect();
        return Some(format!("https://www.google.com/search?q={q}"));
    }
    portal_address(text)
}

/// shortAddress: an address as the row shows it, without its scheme.
fn short_address(url: &str) -> String {
    match url.split_once("://") {
        Some((_, rest)) => rest.rsplit_once('@').filter(|(u, _)| !u.contains('/')).map_or(rest, |(_, r)| r).to_owned(),
        None => url.to_owned(),
    }
}

/// portalCard.create: SPEC_DEVIATION (as the JS): own fields until a fixture shows the real ones.
pub fn create(preferences: &Value, fields: &Value) -> ((f64, f64), Value) {
    let size = &preferences["defaultPortalSize"];
    // Own (BUGS #257): a portal made without a choice takes the preference's (the profile's shared login by default).
    let chosen = preferences["portalDefaultScope"].as_str().filter(|s| ["isolated", "workspace", "global"].contains(s)).unwrap_or("isolated");
    let scope = fields["storageScope"].as_str().filter(|s| ["isolated", "workspace", "global"].contains(s)).unwrap_or(chosen);
    let url = fields["url"].as_str().unwrap_or_default();
    let mut out = json!({ "id": fields["id"], "name": fields["name"].as_str().unwrap_or_default(), "url": url, "storageScope": scope });
    if let Some(agent) = fields["customUserAgent"].as_str().filter(|a| !a.is_empty()) {
        out["customUserAgent"] = agent.into();
    }
    // Own (BUGS #537): its engine (Servo), when not Chromium. Own (owner report 2026-12-16, BUGS #568): one made without a
    // choice (a pasted address, an extension's page, a link) takes the settings' "Motor dos novos portais"; a music
    // player stays on Chromium.
    let engine = fields["engine"].as_str().or_else(|| fields["player"].is_null().then(|| preferences["portalDefaultEngine"].as_str()).flatten());
    if engine == Some("servo") {
        out["engine"] = "servo".into();
    }
    // Own (BUGS #370): a music player (music.rs) plays on in the background.
    if let Some(player) = fields["player"].as_str() {
        out["player"] = player.into();
        out["keepInBackground"] = true.into();
    }
    ((size["width"].as_f64().unwrap_or(800.0), size["height"].as_f64().unwrap_or(600.0)), out)
}

/// Own (BUGS #537): whether portal `portal` is drawn by Servo: its engine is, and the extension that brings it is
/// installed, enabled and ready.
pub fn servo_engine(app: &App, portal: &Value) -> bool {
    portal["engine"] == "servo" && crate::extensions::unlocks(app, "portalEngine") && crate::servo_view::ready()
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "portal", "patch": fields } })]);
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    crate::crashlog::at("portal card");
    let t = app.theme;
    let at = At::of(card.rect, card.zoom);
    let z = card.zoom;
    let portal = card.node["content"]["portal"].clone();
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let width = card.rect.width() / z;
    let title = super::title_of(card.node);
    header(app, ui, card, at, &portal, &node, &title, width);

    let url = portal["url"].as_str().unwrap_or_default();
    let empty = url.trim().is_empty();
    let first = page_url(url);
    if first.is_none() && !empty {
        let p = at.p(8.0, HEADER + 2.0);
        tools::text(ui, p.x, p.y, 18.2 * z, app.texts.get("portalRefused"), sans(11.0 * z, 400.0), t.warning, Align2::LEFT_TOP, Some(card.rect.width() - 16.0 * z));
        return;
    }
    let first = first.unwrap_or_default();
    let unloaded = portal["isUnloaded"] == true || empty;
    // webview: the address the page last went to (did-navigate: stored on the card when new) and its history.
    let (address, history) = if unloaded {
        (url.to_owned(), (false, false))
    } else {
        let went = crate::webview::address(&node);
        if let Some((went, true)) = &went
            && went != url && portal_address(went).is_some() {
                patch(app, card.workspace_id, &node, json!({ "url": went }));
            }
        (went.map_or_else(|| url.to_owned(), |(a, _)| a), crate::webview::history(&node))
    };
    let typing =Id::NULL.with(("portal-address", node.as_str()));
    let refused_id = Id::NULL.with(("portal-refused", node.as_str()));
    let mut refused = ui.data(|d| d.get_temp::<bool>(refused_id)).unwrap_or(false);
    let mut top = HEADER;
    if portal["chromeHidden"] != true && crate::extensions::page_app(app, url).is_none() {
        // .ork-portal-bar: 6.5 6.5 6.5 9.75 in, 1.625 apart; buttons of 19.5 in the ink at .8 (disabled .25 and .5).
        let mid = top + 6.5 + 9.75;
        let off = t.fg.gamma_multiply(0.25 * 0.5);
        // webview: back and forward work while the page can go there.
        let labels = [pick(app, "Voltar", "Back"), pick(app, "Avançar", "Forward")];
        for (i, (glyph, size, can, act)) in [("arrow-left", 11.375, history.0, crate::webview::Act::Back), ("arrow-right", 11.375, history.1, crate::webview::Act::Forward)].into_iter().enumerate() {
            let x = 9.75 + i as f32 * 21.125;
            let mut ink = off;
            if can {
                let button = at.r(x, mid - 9.75, 19.5, 19.5);
                let response = ui.interact(button, Id::NULL.with(("portal-history", node.as_str(), i)), Sense::click()).on_hover_text(labels[i]);
                if response.hovered() {
                    draw::fill(ui, button, 9.75 * z, t.bg_hover);
                }
                if response.clicked() {
                    crate::webview::act(&node, act);
                }
                ink = t.fg.gamma_multiply(0.8);
            }
            app.glyphs.paint(ui, glyph, at.p(x + (19.5 - size) / 2.0, mid - size / 2.0), size * z, 2.0, ink);
        }
        let reload = at.r(9.75 + 2.0 * 21.125, mid - 9.75, 19.5, 19.5);
        let response = ui.interact(reload, Id::NULL.with(("portal-reload", node.as_str())), Sense::click()).on_hover_text(pick(app, "Recarregar", "Reload"));
        if response.hovered() {
            draw::fill(ui, reload, 9.75 * z, t.bg_hover);
        }
        app.glyphs.paint(ui, "rotate-cw", reload.center() - Vec2::splat(9.75 * z / 2.0), 9.75 * z, 2.0, t.fg.gamma_multiply(0.8));
        if response.clicked() && unloaded {
            patch(app, card.workspace_id, &node, json!({ "isUnloaded": false, "status": "idle" }));
        } else if response.clicked() {
            crate::webview::act(&node, crate::webview::Act::Reload); // webview:
        }
        // Own (BUGS #195): who drives the page (its agent's control) and whether agents may drive it off the canvas.
        let control = at.r(9.75 + 3.0 * 21.125, mid - 9.75, 19.5, 19.5);
        let mode = portal["agentControl"].as_str().unwrap_or("interact");
        let tip = CONTROLS.iter().find(|c| c.0 == mode).map_or("", |c| pick(app, c.1, c.2)).to_owned();
        let response = ui.interact(control, Id::NULL.with(("portal-control", node.as_str())), Sense::click()).on_hover_text(tip);
        if response.hovered() {
            draw::fill(ui, control, 9.75 * z, t.bg_hover);
        }
        let ink = match mode { "manual" => t.warning, "read" => t.fg_muted, _ => Color32::from_rgb(0x5f, 0xd2, 0xa0) };
        app.glyphs.paint(ui, "shield-check", control.center() - Vec2::splat(5.5 * z), 11.0 * z, 2.0, ink);
        let menu_key = format!("portal-control:{node}");
        if response.clicked() {
            tools::open_menu(app, &menu_key, Pos2::new(control.left(), control.bottom() + 4.0));
        }
        let background = portal["allowBackground"] != false;
        let mut items: Vec<crate::menu::Item<Value>> = CONTROLS.iter().map(|(value, pt, en)| {
            let row = crate::menu::Item::row(pick(app, pt, en), json!({ "agentControl": value }));
            if *value == mode { row.icon("check") } else { row }
        }).collect();
        items.push(crate::menu::Item::separator());
        let row = crate::menu::Item::row(pick(app, "Permitir controle em background", "Allow background control"), json!({ "allowBackground": !background }));
        items.push(if background { row.icon("check") } else { row });
        if let Some(fields) = tools::menu(app, ui, &menu_key, &items) {
            patch(app, card.workspace_id, &node, fields);
        }
        let left = 9.75 + 4.0 * 21.125 + 6.5;
        let pill = at.r(left, mid - 9.75, width - 6.5 - left, 19.5);
        draw::fill(ui, pill, 9.75 * z, t.fg.gamma_multiply(0.06));
        app.glyphs.paint(ui, "search", pill.min + Vec2::new(8.125 * z, (19.5 - 9.75) / 2.0 * z), 9.75 * z, 2.0, t.fg_muted);
        let text_left = pill.left() + (8.125 + 9.75 + 4.875) * z;
        let mut typed: Option<String> = ui.data(|d| d.get_temp::<Option<String>>(typing).flatten());
        match typed.as_mut() {
            None => {
                let shown = short_address(&address); // webview: the address the page went to
                let (shown, ink) = if address.trim().is_empty() { ("https://...".to_owned(), t.fg_muted) } else { (shown, t.fg) };
                tools::text(ui, text_left, pill.top() + 3.25 * z, 13.0 * z, &shown, mono(9.75 * z), ink, Align2::LEFT_TOP, Some(pill.right() - 8.125 * z - text_left));
                let response = ui.interact(pill, Id::NULL.with(("portal-pill", node.as_str())), Sense::click()).on_hover_text(pick(app, "Endereço", "Address"));
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                }
                if response.clicked() {
                    // BUGS #308: the time read first; read inside data_mut it locked egui's context twice (a freeze).
                    let now = ui.input(|i| i.time);
                    ui.data_mut(|d| { d.insert_temp(typing, Some(address.clone())); d.insert_temp(typing.with("opened"), now); }); // webview: setTyped(address)
                    dialog::select_all(ui, Id::NULL.with(("portal-field", node.as_str())), &address);
                }
            }
            Some(text) => {
                let field = Id::NULL.with(("portal-field", node.as_str()));
                // Own (owner report 2026-11-25, BUGS #256): the focus is asked for on the frame the field opens only; it was asked
                // whenever the field had not got it, so a click on another card gave it straight back to the bar.
                // The focus is asked for during the field's first moments only (it used to be asked whenever the field did
                // not have it: a refused text kept it open and took the keyboard back from everything clicked after).
                let opened: f64 = ui.data(|d| d.get_temp(typing.with("opened"))).unwrap_or(f64::NEG_INFINITY);
                let first_frame = ui.input(|i| i.time) - opened < 0.4 && !ui.ctx().memory(|m| m.has_focus(field));
                let area = Rect::from_min_max(Pos2::new(text_left, pill.top()), Pos2::new(pill.right() - 8.125 * z, pill.bottom()));
                let response = dialog::input(ui, field, area, 0.0, text, mono(9.75 * z), 13.0 * z, t.fg, "", t.fg_muted, 8192, first_frame && !refused);
                if response.changed() {
                    refused = false;
                }
                let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let escape = ui.input(|i| i.key_pressed(Key::Escape));
                if enter {
                    match bar_target(text) {
                        None => refused = true,
                        Some(next) => {
                            refused = false;
                            ui.data_mut(|d| d.insert_temp::<Option<String>>(typing, None));
                            // An address typed brings an unloaded portal back at that address; a loaded one is navigated
                            // (the web view's did-navigate then stores it): without one the address is stored here.
                            // webview: a loaded portal's page is navigated (loadURL).
                            if unloaded || empty {
                                patch(app, card.workspace_id, &node, json!({ "url": next, "isUnloaded": false, "status": "idle" }));
                            } else if !crate::webview::act(&node, crate::webview::Act::Load(next.clone())) {
                                patch(app, card.workspace_id, &node, json!({ "url": next }));
                            }
                        }
                    }
                } else if escape || response.lost_focus() || (!first_frame && !response.has_focus()) {
                    ui.data_mut(|d| d.insert_temp::<Option<String>>(typing, None));
                    refused = false;
                } else {
                    let keep = text.clone();
                    ui.data_mut(|d| d.insert_temp(typing, Some(keep)));
                }
            }
        }
        top += 32.5;
    }
    ui.data_mut(|d| d.insert_temp(refused_id, refused));
    if refused {
        let p = at.p(8.0, top + 2.0);
        tools::text(ui, p.x, p.y, 18.2 * z, app.texts.get("portalRefused"), sans(11.0 * z, 400.0), t.warning, Align2::LEFT_TOP, None);
        top += 22.2;
    }
    // Own (BUGS #195): "Testar responsividade": the device the page is laid out at, picked in a row under the bar.
    if portal["deviceTesting"] == true {
        top += device_row(app, ui, card, at, &portal, &node, top, width);
    }
    // Own (BUGS #195): the element picked on the page, copied (its selector and text) and said for 4 s.
    let picked_id = Id::NULL.with(("portal-picked", node.as_str()));
    if ui.data(|d| d.get_temp::<bool>(Id::NULL.with(("portal-picking", node.as_str())))).unwrap_or(false) {
        if let Some(answer) = crate::webview::picked(&node) {
            ui.data_mut(|d| d.remove::<bool>(Id::NULL.with(("portal-picking", node.as_str()))));
            if let Ok(v) = serde_json::from_str::<Value>(&answer) {
                let line = format!("{} {}", v["selector"].as_str().unwrap_or_default(), json!(v["text"].as_str().unwrap_or_default()));
                ui.ctx().copy_text(line.clone());
                // The time first: egui's context is locked inside data_mut (reading the input there never returns).
                let now = ui.input(|i| i.time);
                ui.data_mut(|d| d.insert_temp(picked_id, (line, now)));
            }
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
    }
    if let Some((line, _)) = ui.data(|d| d.get_temp::<(String, f64)>(picked_id)).filter(|(_, at)| ui.input(|i| i.time) - at < 4.0) {
        let p = at.p(8.0, top + 3.0);
        let text = format!("{} {line}", pick(app, "Elemento copiado:", "Element copied:"));
        tools::text(ui, p.x, p.y, 16.0 * z, &text, sans(10.5 * z, 500.0), t.accent, Align2::LEFT_TOP, Some(card.rect.width() - 16.0 * z));
        top += 20.0;
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }
    // Own (BUGS #131): what the page waits on, in a strip over it.
    if let Some(asked) = (!unloaded).then(|| crate::webview::asked(&node)).flatten() {
        top += ask_bar(app, ui, at, &node, &asked, top, width);
    }
    if empty {
        empty_state(app, ui, card, at, &node, top);
    }
    // Own (BUGS #591): a page at rest: its paper darker, "Em descanso" in the accent, Acordar loads it again.
    if unloaded && !empty {
        let page = Rect::from_min_max(at.p(0.0, top), card.rect.max);
        if crate::rest::screen(app, ui, page, z, Some(t.bg), None, pick(app, "Acordar", "Wake"), Id::NULL.with(("portal-rest", node.as_str()))) {
            patch(app, card.workspace_id, &node, json!({ "isUnloaded": false, "status": "idle" }));
        }
    }
    if !unloaded {
        // The web view stands here; white while it loads (`.ork-portal-view`). webview: once the page exists the card's
        // paper is under it, so a page a frame late or a shape cut out of it shows paper, not a white band.
        let page = Rect::from_min_max(at.p(0.0, top), card.rect.max);
        // Own (BUGS #195): a device's page: its size in css px, shown whole and centred (scaled down to fit the card).
        let device = DEVICES.iter().find(|d| !d.0.is_empty() && portal["device"] == d.0 && portal["deviceTesting"] == true);
        let (page, z) = match device {
            Some((_, _, w, h)) => {
                let fit = (page.width() / (w * z)).min(page.height() / (h * z)).min(1.0);
                let size = Vec2::new(*w, *h) * z * fit;
                ui.painter().rect_filled(page, 0.0, t.fg.gamma_multiply(0.05));
                (Rect::from_center_size(page.center(), size), z * fit)
            }
            None => (page, z),
        };
        let radius = egui::CornerRadius { nw: 0, ne: 0, sw: draw::radius_of(8.125 * z).sw, se: draw::radius_of(8.125 * z).se };
        // Own (BUGS #372): on Linux the page is a window over the card: the paper under it is the theme's.
        // Own (BUGS #617): an extension's card (its address carries `card=`) wears the app's colours, its paper too.
        let ours = first.contains("?card=") || first.contains("&card=");
        let paper = if cfg!(unix) || ours || crate::webview::contents_id(&node).is_some() { t.bg } else { Color32::WHITE };
        let fill = ui.painter().add(egui::epaint::RectShape::filled(page, radius, paper));
        // webview: the page over it, in the partition `partitionOf` names (portal-host.cjs keeps the shared one for the rest).
        let partition = partition_of(portal["storageScope"].as_str(), &node, card.workspace_id);
        let agent = portal["customUserAgent"].as_str().filter(|a| !a.is_empty()).map(str::to_owned);
        let (muted, clip, layer) = (portal["isMuted"] == true, ui.clip_rect(), ui.layer_id());
        let design = ui.data(|d| d.get_temp::<Design>(design_id(&node)));
        let keep = app.store.state.preferences["portalKeepLogin"] != false;
        let input = card.selected && design.is_none();
        // Own (owner request 2026-11-24): the page is drawn by the app, so the card takes the pointer over it for it.
        if input {
            ui.interact(page.intersect(clip), Id::NULL.with(("portal-page", node.as_str())), Sense::click_and_drag());
        }
        // The page's own zoom (Ctrl+wheel, Ctrl+plus and minus on it) is kept by the card.
        let page_zoom = portal["pageZoom"].as_f64().filter(|z| (0.25..=5.0).contains(z)).unwrap_or(1.0);
        if let Some(zoom) = crate::webview::page_zoom(&node).filter(|z| (z - page_zoom).abs() > 1e-3) {
            patch(app, card.workspace_id, &node, json!({ "pageZoom": zoom }));
        }
        let want = crate::webview::Want { node: node.clone(), partition, agent, url: first, page, clip, zoom: z, muted, layer, fill, input, keep, page_zoom, behind: crate::coop::looked_at().contains(&node) };
        // Own (owner request 2026-12-09, BUGS #537): a portal of the Servo engine is drawn by it while its extension is
        // ready; else, and once switched back, by Chromium.
        if servo_engine(app, &portal) {
            crate::servo_view::show(ui, &want);
        } else {
            if crate::servo_view::is(&node) {
                crate::servo_view::close(&node);
            }
            crate::webview::want(want);
            if ours {
                crate::webview::theme_page(&node, &page_css(&t));
            }
        }
        if let Some(design) = design {
            design_layer(app, ui, card, &node, page, radius, design);
        }
    }
    forget_box(app, ui, &node);
}

/// Own (BUGS #630): the portals someone on another computer looks at whose cards are not on this screen (another
/// workspace, or far on the canvas): their pages open behind, as big as on their cards.
pub fn behind(app: &mut App, ui: &Ui) {
    let looked = crate::coop::looked_at();
    if looked.is_empty() { return }
    // One more frame closes them once nobody looks.
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(61));
    let found: Vec<(String, Value)> = app.store.state.workspaces.iter().filter(|w| !w["id"].as_str().unwrap_or_default().starts_with("coop-"))
        .flat_map(|w| w["nodes"].as_array().into_iter().flatten().map(move |n| (w["id"].as_str().unwrap_or_default().to_owned(), n)))
        .filter(|(_, n)| n["content"]["kind"] == "portal" && looked.iter().any(|l| n["id"] == l.as_str())).map(|(w, n)| (w, n.clone())).collect();
    for (workspace, n) in found {
        let (node, portal) = (n["id"].as_str().unwrap_or_default().to_owned(), &n["content"]["portal"]);
        if portal["isUnloaded"] == true || crate::webview::wanted(&node) || servo_engine(app, portal) { continue }
        let Some(url) = page_url(portal["url"].as_str().unwrap_or_default()) else { continue };
        let ours = url.contains("?card=") || url.contains("&card=");
        let bar = if portal["chromeHidden"] != true && crate::extensions::page_app(app, &url).is_none() { 32.5 } else { 0.0 };
        let device = DEVICES.iter().find(|d| !d.0.is_empty() && portal["device"] == d.0 && portal["deviceTesting"] == true);
        let side = |k: &str| n["frame"][k].as_f64().unwrap_or(400.0) as f32;
        let size = device.map_or(Vec2::new(side("width"), side("height") - HEADER - bar), |d| Vec2::new(d.2, d.3)).max(Vec2::splat(50.0));
        let page = Rect::from_min_size(Pos2::ZERO, size);
        crate::webview::want(crate::webview::Want {
            partition: partition_of(portal["storageScope"].as_str(), &node, &workspace),
            agent: portal["customUserAgent"].as_str().filter(|a| !a.is_empty()).map(str::to_owned),
            url, page, clip: Rect::NOTHING, zoom: 1.0, muted: true, layer: ui.layer_id(), fill: egui::layers::ShapeIdx(0), input: false,
            keep: app.store.state.preferences["portalKeepLogin"] != false,
            page_zoom: portal["pageZoom"].as_f64().filter(|z| (0.25..=5.0).contains(z)).unwrap_or(1.0),
            behind: true, node: node.clone(),
        });
        if ours { crate::webview::theme_page(&node, &page_css(&app.theme)); }
    }
}

/// The address a portal's page opens at: a web one, or a page of this computer (BUGS #368, #396: `file:///….html`, served
/// by its https name: webview.rs `local_page`).
fn page_url(url: &str) -> Option<String> {
    let page = url.strip_prefix("file:///").map(|p| p.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase()).is_some_and(|p| p.ends_with(".html") || p.ends_with(".htm"));
    portal_address(url).or_else(|| page.then(|| url.to_owned()))
}

/// Own (BUGS #131, 2026-11-20): what the page waits on (webview::Asked) in a strip over it, the page being a window the
/// app cannot draw over: a dialog's text with OK (Cancelar for confirm and prompt, a field for prompt's answer), a
/// permission with Permitir and Negar, an HTTP sign-in with its two fields and Entrar, a page that stopped with
/// Recarregar (and Aguardar while it may still answer). Enter in a field answers yes. Answers the strip's height.
fn ask_bar(app: &mut App, ui: &mut Ui, at: At, node: &str, asked: &PageAsked, top: f32, width: f32) -> f32 {
    const H: f32 = 30.0;
    let (t, x, z) = (app.theme, app.texts, at.z);
    let id = Id::NULL.with(("portal-ask", node));
    // What was typed for this question; a new one starts from its default.
    let (mut a, mut b) = match ui.data(|d| d.get_temp::<(PageAsked, String, String)>(id)) {
        Some((seen, a, b)) if seen == *asked => (a, b),
        _ => (if let PageAsked::Dialog { default, .. } = asked { default.clone() } else { String::new() }, String::new()),
    };
    let (glyph, text, fields, yes, no) = match asked {
        PageAsked::Dialog { kind, text, .. } => ("message-circle", text.clone(), usize::from(*kind == "prompt"), "OK", (*kind != "alert").then(|| x.get("cancel"))),
        PageAsked::Permission { what, origin } => ("shield", x.call("portal.ask.wants", &[origin, x.get(&format!("portal.perm.{what}"))]), 0, x.get("portal.ask.allow"), Some(x.get("portal.ask.deny"))),
        PageAsked::Login { origin } => ("lock", x.call("portal.ask.login", &[origin]), 2, x.get("portal.ask.signIn"), Some(x.get("cancel"))),
        PageAsked::Stopped { crashed } => ("triangle-alert", x.get(if *crashed { "portal.ask.stopped" } else { "portal.ask.notResponding" }).to_owned(), 0, x.get("menuReload"), (!crashed).then(|| x.get("portal.ask.wait"))),
    };
    draw::fill(ui, at.r(0.0, top, width, H), 0.0, t.warning.gamma_multiply(0.14));
    let mid = top + H / 2.0;
    app.glyphs.paint(ui, glyph, at.p(10.0, mid - 6.0), 12.0 * z, 2.0, t.warning);
    // The answers from the right, then the fields left of them, then the text in what is left.
    let mut right = width - 6.0;
    let mut pressed = None;
    for (label, answer) in [(Some(yes), true), (no, false)] {
        let Some(label) = label else { continue };
        let w = draw::width(ui, label, sans(11.0, 500.0)) + 16.0;
        right -= w;
        let (fill, ink) = if answer { (t.accent, Color32::WHITE) } else { (t.bg_elevated, t.fg) };
        if dialog::button(ui, id.with(answer), at.r(right, mid - 10.0, w, 20.0), 6.0 * z, fill, (!answer).then_some(t.border), label, sans(11.0 * z, 500.0), ink, true).clicked() {
            pressed = Some(answer);
        }
        right -= 6.0;
    }
    // Each field as wide as leaves the text 100 of its own, between 60 and 110.
    let field = if fields == 0 { 0.0 } else { ((right - 28.0 - 100.0) / fields as f32 - 6.0).clamp(60.0, 110.0) };
    let mut enter = false;
    for k in (0..fields).rev() {
        right -= field;
        let rect = at.r(right, mid - 10.0, field, 20.0);
        draw::rounded(ui, rect, 6.0 * z, t.background, egui::Stroke::new(1.0, t.border));
        let hint = if fields == 2 { x.get(if k == 0 { "portal.ask.user" } else { "portal.ask.password" }) } else { "" };
        let edit = egui::TextEdit::singleline(if k == 0 { &mut a } else { &mut b }).id(id.with(("field", k))).font(egui::FontId::proportional(11.0 * z)).frame(egui::Frame::NONE)
            .text_color(t.fg).password(fields == 2 && k == 1).hint_text(hint).desired_width((field - 12.0) * z);
        let r = ui.put(at.r(right + 6.0, mid - 7.0, field - 12.0, 14.0), edit);
        enter |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        right -= 6.0;
    }
    let p = at.p(28.0, mid - 7.7);
    tools::text(ui, p.x, p.y, 15.4 * z, &text, sans(11.0 * z, 400.0), t.fg, Align2::LEFT_TOP, Some((right - 28.0).max(0.0) * z));
    match pressed.or(enter.then_some(true)) {
        Some(yes) => {
            ui.data_mut(|d| d.remove::<(PageAsked, String, String)>(id));
            crate::webview::answer(node, yes, a, b);
        }
        None => { ui.data_mut(|d| d.insert_temp(id, (asked.clone(), a, b))); }
    }
    H
}

/// PortalCard.jsx `partitionOf`: where a portal keeps its cookies and storage, by its `storageScope`: its own, its
/// workspace's, or the one every portal shares (also every portal stored before the choice existed).
fn partition_of(scope: Option<&str>, node: &str, workspace: &str) -> String {
    match scope {
        Some("isolated") => format!("persist:portal-{node}"),
        Some("workspace") => format!("persist:portal-ws-{workspace}"),
        _ => "persist:portal-global".to_owned(),
    }
}

/// Own (owner item 128, 2026-11-20): the login a new portal gets: its own, as the original's, unless the portals of its
/// workspace already share the workspace's (then the person wants one sign-in for them all, and the new one joins it).
fn new_scope(workspace: &Value) -> &'static str {
    let shares = workspace["nodes"].as_array().into_iter().flatten().any(|n| n["content"]["portal"]["storageScope"] == "workspace");
    if shares { "workspace" } else { "isolated" }
}

/// Own (owner item 128): "Esquecer login…" of the card's menu asks first; yes clears the login of its partition.
pub fn forget_id(node: &str) -> Id {
    Id::NULL.with(("ork-portal-forgetting", node))
}

fn forget_box(app: &mut App, ui: &Ui, node: &str) {
    if !ui.data(|d| d.get_temp::<bool>(forget_id(node))).unwrap_or(false) {
        return;
    }
    let x = app.texts;
    if let Some(yes) = dialog::confirm(app, ui, forget_id(node).with("box"), x.get("portal.forgetTitle"), x.get("portal.forgetBody"), x.get("portal.forgetConfirm"), x.get("cancel")) {
        ui.data_mut(|d| d.remove::<bool>(forget_id(node)));
        if yes {
            crate::webview::forget(node);
        }
    }
}

/// PortalHeader: the globe, the name (a field while it is renamed) and, at the right end, the mark of a muted portal and
/// the size of the card.
fn header(app: &mut App, ui: &mut Ui, card: &Card, at: At, portal: &Value, node: &str, title: &str, width: f32) {
    let t = app.theme;
    let z = at.z;
    let mid = HEADER / 2.0;
    // Own (BUGS #407): a page app's card wears the app's glyph and none of a web page's tools.
    let app_glyph = crate::extensions::page_app(app, portal["url"].as_str().unwrap_or_default());
    app.glyphs.paint(ui, app_glyph.unwrap_or("globe"), at.p(12.0, mid - 6.0), 12.0 * z, 2.0, t.fg_muted);
    let mut right = width - 12.0;
    // Own (owner request 2026-11-24, BUGS #214): the X of the header at its right end, the tools left of it.
    if super::shows_x(app) {
        super::close_x(app, ui, at.r(width - 30.0, mid - 11.0, 22.0, 22.0), z, node);
        right -= 22.0;
    }
    if app_glyph.is_some() {
        let left = 12.0 + 12.0 + 8.0;
        let p = at.p(left, mid - 8.4);
        tools::text(ui, p.x, p.y, 16.8 * z, title, sans(12.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some((right - left).max(0.0) * z));
        return;
    }
    // Own (owner request 2026-11-24, BUGS #195): Testar responsividade, pick an element, DevTools, pause the agent.
    let mode = portal["agentControl"].as_str().unwrap_or("interact");
    let picking_id = Id::NULL.with(("portal-picking", node));
    let picking = ui.data(|d| d.get_temp::<bool>(picking_id)).unwrap_or(false);
    let tools_of = [
        ("smartphone", pick(app, "Testar responsividade", "Test responsiveness"), portal["deviceTesting"] == true),
        ("mouse-pointer-2", pick(app, "Selecionar elemento da página (Esc cancela)", "Pick an element of the page (Esc cancels)"), picking),
        ("bug", pick(app, "Abrir DevTools", "Open DevTools"), false),
        (if mode == "manual" { "play" } else { "pause" }, if mode == "manual" { pick(app, "Devolver o controle ao agente", "Give control back to the agent") } else { pick(app, "Pausar agente e assumir controle", "Pause the agent and take control") }, mode == "manual"),
    ];
    for (i, (glyph, tip, on)) in tools_of.into_iter().enumerate().rev() {
        let r = at.r(right - 20.0 - (3 - i) as f32 * 22.0, mid - 10.0, 20.0, 20.0);
        let response = ui.interact(r, Id::NULL.with(("portal-tool", node, i)), Sense::click()).on_hover_text(tip);
        if response.hovered() || on {
            draw::fill(ui, r, 5.0 * z, if on { t.accent.gamma_multiply(0.18) } else { t.bg_hover });
        }
        app.glyphs.paint(ui, glyph, r.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.0, if on { t.accent } else { t.fg_muted });
        if response.clicked() {
            match i {
                0 => patch(app, card.workspace_id, node, json!({ "deviceTesting": portal["deviceTesting"] != true })),
                1 => {
                    ui.data_mut(|d| d.insert_temp(picking_id, !picking));
                    if !picking {
                        crate::webview::pick(node);
                    }
                }
                2 => { crate::webview::act(node, crate::webview::Act::DevTools); }
                _ => patch(app, card.workspace_id, node, json!({ "agentControl": if mode == "manual" { "interact" } else { "manual" } })),
            }
        }
    }
    right -= 4.0 * 22.0 + 4.0;
    let always = app.store.state.preferences["portalSizeReadout"] == "always";
    if always {
        let f = &card.node["frame"];
        let size = format!("{} × {}", f["width"].as_f64().unwrap_or(0.0).round(), f["height"].as_f64().unwrap_or(0.0).round());
        let w = draw::width(ui, &size, mono(11.0)) ;
        let p = at.p(right - w, mid - 7.7);
        tools::text(ui, p.x, p.y, 15.4 * z, &size, mono(11.0 * z), t.fg_muted, Align2::LEFT_TOP, None);
        right -= w + 8.0;
    }
    if portal["isMuted"] == true {
        let mark = at.r(right - 14.0, mid - 7.0, 14.0, 14.0);
        app.glyphs.paint(ui, "volume-x", mark.center() - Vec2::splat(5.0 * z), 10.0 * z, 2.0, t.fg_muted);
        if ui.interact(mark, Id::NULL.with(("portal-unmute", node)), Sense::click()).on_hover_text(pick(app, "Ativar som", "Unmute")).clicked() {
            patch(app, card.workspace_id, node, json!({ "isMuted": false }));
        }
        right -= 14.0 + 8.0;
    }
    let left = 12.0 + 12.0 + 8.0;
    let renaming = Id::NULL.with(("portal-rename", node));
    let field = renaming.with("field");
    let mut name: Option<String> = ui.data(|d| d.get_temp::<Option<String>>(renaming).flatten());
    let font = sans(9.75 * z, 500.0);
    match name.as_mut() {
        None => {
            let w = draw::width(ui, title, font).min((right - left) * z);
            let p = at.p(left, mid - 6.5);
            tools::text(ui, p.x, p.y, 13.0 * z, title, font, t.fg, Align2::LEFT_TOP, Some((right - left) * z));
            let label = pick(app, "Renomear portal", "Rename portal");
            if ui.interact(Rect::from_min_size(p, Vec2::new(w, 13.0 * z)), renaming.with("button"), Sense::click()).on_hover_text(label).clicked() {
                ui.data_mut(|d| d.insert_temp(renaming, Some(title.to_owned())));
                dialog::select_all(ui, field, title);
            }
        }
        Some(text) => {
            let first = !ui.ctx().memory(|m| m.has_focus(field));
            let area = at.r(left, mid - 6.5, right - left, 13.0);
            let response = dialog::input(ui, field, area, 0.0, text, font, 13.0 * z, t.fg, "", t.fg_muted, 200, first);
            let escape = ui.input(|i| i.key_pressed(Key::Escape));
            if escape || response.lost_focus() || (!first && !response.has_focus()) {
                ui.data_mut(|d| d.insert_temp::<Option<String>>(renaming, None));
                let next = text.trim().to_owned();
                if !escape && !next.is_empty() && next != title {
                    patch(app, card.workspace_id, node, json!({ "name": next }));
                }
            } else {
                let keep = text.clone();
                ui.data_mut(|d| d.insert_temp(renaming, Some(keep)));
            }
        }
    }
}

/// Own (BUGS #195): "Nenhuma página aberta": what an empty portal shows under its bar, with the way to type an address.
fn empty_state(app: &mut App, ui: &mut Ui, card: &Card, at: At, node: &str, top: f32) {
    let t = app.theme;
    let z = at.z;
    let page = Rect::from_min_max(at.p(0.0, top), card.rect.max);
    let c = page.center();
    let icon = Rect::from_center_size(c - Vec2::new(0.0, 46.0 * z), Vec2::splat(44.0 * z));
    draw::fill(ui, icon, 10.0 * z, t.fg.gamma_multiply(0.08));
    app.glyphs.paint(ui, "globe", icon.center() - Vec2::splat(10.0 * z), 20.0 * z, 2.0, t.fg);
    draw::text(ui, c.x, c.y - 12.0 * z, 20.0 * z, pick(app, "Nenhuma página aberta", "No page open"), sans(14.0 * z, 700.0), t.fg, Align2::CENTER_TOP, None);
    draw::text(ui, c.x, c.y + 12.0 * z, 18.0 * z, pick(app, "Digite uma URL para abrir o portal.", "Type a URL to open the portal."), sans(12.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
    let label = pick(app, "Digitar endereço", "Type address");
    let w = draw::width(ui, label, sans(12.0, 600.0)) + 28.0;
    let button = Rect::from_center_size(c + Vec2::new(0.0, 52.0 * z), Vec2::new(w * z, 30.0 * z));
    let response = ui.interact(button, Id::NULL.with(("portal-type", node)), Sense::click());
    draw::rounded(ui, button, 7.0 * z, if response.hovered() { t.bg_hover } else { t.bg }, egui::Stroke::new(z, t.border));
    draw::text(ui, button.center().x, button.top() + 6.0 * z, 18.0 * z, label, sans(12.0 * z, 600.0), t.fg, Align2::CENTER_TOP, None);
    if response.clicked() {
        let typing = Id::NULL.with(("portal-address", node));
        let now = ui.input(|i| i.time);
        ui.data_mut(|d| { d.insert_temp(typing, Some(String::new())); d.insert_temp(typing.with("opened"), now); });
    }
}

/// Own (BUGS #195): the row of "Testar responsividade": a pill naming the device (Responsivo when none) whose menu lists
/// them with their sizes. Answers its height.
#[allow(clippy::too_many_arguments)]
fn device_row(app: &mut App, ui: &mut Ui, card: &Card, at: At, portal: &Value, node: &str, top: f32, width: f32) -> f32 {
    let t = app.theme;
    let z = at.z;
    let row = at.r(8.0, top + 4.0, width - 16.0, 26.0);
    let device = DEVICES.iter().find(|d| !d.0.is_empty() && portal["device"] == d.0);
    let fluid = pick(app, "Responsivo (preenche o nó)", "Responsive (fills the node)");
    let label = device.map_or(fluid.to_owned(), |d| format!("{} · {} × {}", d.1, d.2, d.3));
    let response = ui.interact(row, Id::NULL.with(("portal-device", node)), Sense::click());
    draw::rounded(ui, row, 7.0 * z, if response.hovered() { t.bg_hover } else { t.bg }, egui::Stroke::new(z, t.border));
    app.glyphs.paint(ui, "smartphone", Pos2::new(row.left() + 8.0 * z, row.center().y - 6.0 * z), 12.0 * z, 2.0, t.fg_muted);
    tools::text(ui, row.left() + 26.0 * z, row.top() + 5.0 * z, 16.0 * z, &label, sans(11.0 * z, 600.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 50.0 * z));
    app.glyphs.paint(ui, "chevron-down", Pos2::new(row.right() - 20.0 * z, row.center().y - 6.0 * z), 12.0 * z, 2.0, t.fg_muted);
    let key = format!("portal-devices:{node}");
    if response.clicked() {
        tools::open_menu(app, &key, Pos2::new(row.left(), row.bottom() + 4.0));
    }
    let chosen = portal["device"].as_str().unwrap_or_default();
    let mut items = vec![{
        let r = crate::menu::Item::row(format!("{fluid}   {}", pick(app, "Fluido", "Fluid")), String::new());
        if chosen.is_empty() { r.icon("check") } else { r }
    }, crate::menu::Item::separator()];
    for (id, name, w, h) in DEVICES.iter().filter(|d| !d.0.is_empty()) {
        let r = crate::menu::Item::row(format!("{name}   {w} × {h}"), id.to_string());
        items.push(if chosen == *id { r.icon("check") } else { r });
    }
    if let Some(id) = tools::menu(app, ui, &key, &items) {
        patch(app, card.workspace_id, node, json!({ "device": id }));
    }
    34.0
}

// ---- PortalForm --------------------------------------------------------------------------------------------------------

/// The user agents offered, with the exact text each one sends (run vela-portal, scene 500); "Personalizado…" opens a field.
pub(crate) const AGENTS: [(&str, &str); 7] = [
    ("Chrome", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36"),
    ("Firefox", "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:126.0) Gecko/20100101 Firefox/126.0"),
    ("Microsoft Edge", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36 Edg/125.0.0.0"),
    ("Safari (iPhone)", "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1"),
    ("Chrome (Android)", "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Mobile Safari/537.36"),
    ("Firefox (Android)", "Mozilla/5.0 (Android 14; Mobile; rv:126.0) Gecko/126.0 Firefox/126.0"),
    ("Microsoft Edge (Android)", "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Mobile Safari/537.36 EdgA/125.0.0.0"),
];
const CUSTOM: &str = "custom";
const SCOPES: [&str; 3] = ["isolated", "workspace", "global"];

/// A user agent typed by the person: one printable line, as the desktop accepts it.
fn valid_agent(text: &str) -> bool {
    (1..=512).contains(&text.len()) && text.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// What the box holds while it is open.
#[derive(Clone)]
struct Draft {
    name: String,
    address: String,
    /// "" (the default), one of AGENTS' texts, or CUSTOM.
    agent: String,
    typed: String,
    scope: String,
    refused: bool,
    agent_refused: bool,
    fresh: bool,
    /// Own (BUGS #537): "servo", or "" for Chromium.
    engine: String,
}

/// PortalForm, "Novo Portal" as the reference draws it (scene 94; run vela-portal2, scene 720): the address, an optional
/// name, the user agent and where the portal keeps its cookies, its login (its own unless another is chosen, or unless
/// its workspace's portals share theirs: `new_scope`). With `node`
/// it is "Editar Portal" (scene 721): the same fields of that portal, the name first, and Salvar stores them. The other
/// kind (Dispositivos) is not available. None while it is open, Some(None) once it is closed, Some(Some(fields)) to make
/// the new portal with them.
pub fn form(app: &mut App, ui: &mut Ui, workspace: &str, node: Option<&Value>) -> Option<Option<Value>> {
    let t = app.theme;
    let x = app.texts;
    let portal = node.map(|n| n["content"]["portal"].clone());
    let id = Id::NULL.with(("ork-portal-form", node.map(|n| n["id"].as_str().unwrap_or_default())));
    let state = id.with("state");
    let fresh_scope = match new_scope(app.store.state.workspaces.iter().find(|w| w["id"] == workspace).unwrap_or(&Value::Null)) {
        "isolated" => app.store.state.preferences["portalDefaultScope"].as_str().and_then(|s| ["isolated", "workspace", "global"].into_iter().find(|k| *k == s)).unwrap_or("isolated"),
        shared => shared,
    };
    let mut d = ui.data(|m| m.get_temp::<Draft>(state)).unwrap_or_else(|| {
        let p = portal.clone().unwrap_or_default();
        // Own (owner request 2026-12-02, BUGS #483): a new portal starts with the user agent of the last one made.
        let last = app.store.state.preferences["portalDefaultUserAgent"].as_str().unwrap_or_default();
        let custom = if portal.is_some() { p["customUserAgent"].as_str().unwrap_or_default() } else { last }.to_owned();
        let known = custom.is_empty() || AGENTS.iter().any(|(_, a)| *a == custom);
        Draft {
            name: p["name"].as_str().unwrap_or_default().to_owned(),
            address: p["url"].as_str().unwrap_or_default().to_owned(),
            agent: if known { custom.clone() } else { CUSTOM.to_owned() },
            typed: if known { String::new() } else { custom },
            scope: if portal.is_some() { p["storageScope"].as_str().unwrap_or("global").to_owned() } else { fresh_scope.to_owned() },
            refused: false,
            agent_refused: false,
            fresh: true,
            engine: if portal.is_some() { p["engine"].as_str().unwrap_or_default().to_owned() } else { app.store.state.preferences["portalDefaultEngine"].as_str().unwrap_or_default().to_owned() },
        }
    });
    let l = |pt: &'static str, en: &'static str| if x.english { en } else { pt };
    let editing = node.is_some();
    let title = if editing { l("Editar Portal", "Edit Portal") } else { l("Novo Portal", "New Portal") };
    let (mut cancel, mut submit) = (false, false);
    let closed = dialog::modal(ui, id, 480.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        // The title in a head of 42 (16.25 above, 4.5 under), centred.
        draw::text(ui, rect.center().x, rect.top() + 16.25, 21.25, title, sans(17.0, 600.0), t.fg, Align2::CENTER_TOP, None);
        let mut y = rect.top() + 42.0;
        if !editing {
            // The two kinds (.ork-td-tabs, each as wide as its word and 11.375 each side), 9.75 under the head.
            let (a, b) = (l("Navegador", "Browser"), l("Dispositivos", "Devices"));
            let w = draw::width(ui, a, sans(13.0, 500.0)) + draw::width(ui, b, sans(13.0, 500.0)) + 4.0 * 11.375 + 1.625 + 2.0 * 1.625;
            let tabs = Rect::from_min_size(Pos2::new(rect.center().x - w / 2.0, y + 9.75), Vec2::new(w, 18.5714 + 2.0 * 3.25 + 2.0 * 1.625));
            let _ = dialog::tabs(app, ui, id.with("kinds"), tabs, &[a, b], 0);
            y = tabs.bottom();
        }
        // The form: 16.25 around and between its fields, 26 under the last.
        let (left, w) = (rect.left() + 13.0, rect.width() - 26.0);
        y += 16.25;
        let label = |ui: &Ui, y: f32, text: &str| draw::text(ui, left, y, 18.5714, text, sans(13.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        let mut enter = false;
        let mut text_field = |app: &mut App, ui: &mut Ui, y: f32, key: &str, text: &mut String, placeholder: &str, font: draw::Font, max: usize, focus: bool, wrong: bool| {
            let rect = Rect::from_min_size(Pos2::new(left, y), Vec2::new(w, 26.0));
            let r = dialog::field(app, ui, id.with(key), rect, 8.125, 9.125, text, font, placeholder, max, focus);
            if wrong {
                draw::rounded(ui, rect, 8.125, Color32::TRANSPARENT, egui::Stroke::new(1.0, t.warning));
            }
            enter |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            r.changed()
        };
        let fresh = std::mem::take(&mut d.fresh);
        for which in if editing { ["name", "url"] } else { ["url", "name"] } {
            if which == "url" {
                label(ui, y, "URL");
                if text_field(app, ui, y + 18.5714 + 4.875, "url", &mut d.address, "https://example.com", sans(11.375, 400.0), 8192, fresh && !editing, d.refused) {
                    d.refused = false;
                }
                y += 18.5714 + 4.875 + 26.0 + 16.25;
                if d.refused {
                    // .ork-portal-refused: 11 px of the warning, pulled 11.375 into the gaps around it.
                    draw::text(ui, left, y - 11.375, 16.25, x.get("portalRefused"), sans(11.0, 400.0), t.warning, Align2::LEFT_TOP, None);
                    y += 16.25 - 2.0 * 11.375 + 16.25;
                }
            } else {
                label(ui, y, l("Nome", "Name"));
                text_field(app, ui, y + 18.5714 + 4.875, "name", &mut d.name, l("Opcional", "Optional"), sans(11.375, 400.0), 200, fresh && editing, false);
                y += 18.5714 + 4.875 + 26.0 + 16.25;
            }
        }
        // Agente de Usuário: the select of 260 and the mark that tells about it; "Personalizado…" adds a field under them.
        label(ui, y, l("Agente de Usuário", "User Agent"));
        let line = y + 18.5714 + 4.875;
        let mut agents: Vec<(String, String)> = vec![(String::new(), l("Padrão (Chromium)", "Default (Chromium)").to_owned())];
        agents.extend(AGENTS.iter().map(|(name, text)| (text.to_string(), name.to_string())));
        agents.push((CUSTOM.to_owned(), l("Personalizado…", "Custom…").to_owned()));
        let options: Vec<(String, bool)> = agents.iter().map(|(_, n)| (n.clone(), true)).collect();
        let chosen = agents.iter().position(|(v, _)| *v == d.agent).unwrap_or(0);
        let select = Rect::from_min_size(Pos2::new(left, line), Vec2::new(260.0, 26.0));
        if let Some(k) = crate::shell::select(app, ui, id.with("agent"), select, 6.125, t.bg_elevated, sans(13.0, 400.0), 8.125, 6.5, &options, chosen, true) {
            d.agent = agents[k].0.clone();
            d.agent_refused = false;
        }
        let about = Rect::from_min_size(Pos2::new(select.right() + 6.5, line), Vec2::splat(26.0));
        app.glyphs.paint(ui, "info", about.center() - Vec2::splat(6.5), 13.0, 2.0, t.fg_muted);
        let _ = ui.interact(about, id.with("about"), Sense::hover()).on_hover_text(l(
            "O portal sempre abre no motor do Edge (Chromium). Firefox, Safari e os outros mudam só como o site vê o navegador: as páginas do próprio navegador, como a de erro, continuam sendo as do Edge.",
            "The portal always runs on Edge's engine (Chromium). Firefox, Safari and the others change only how the site sees the browser: the browser's own pages, such as the error page, stay Edge's."));
        y = line + 26.0;
        if d.agent == CUSTOM {
            let custom = y + 4.875 + 1.625;
            if text_field(app, ui, custom, "typed", &mut d.typed, "", draw::mono(11.375), 512, false, d.agent_refused) {
                d.agent_refused = false;
            }
            y = custom + 26.0;
        }
        y += 16.25;
        // Own (owner request 2026-12-09, BUGS #537): the engine, while the Servo extension is installed and enabled.
        if crate::extensions::unlocks(app, "portalEngine") {
            label(ui, y, l("Motor", "Engine"));
            let engines = [("", "Chromium (Edge)"), ("servo", "Servo")];
            let options: Vec<(String, bool)> = engines.iter().map(|(_, n)| (n.to_string(), true)).collect();
            let chosen = engines.iter().position(|(v, _)| *v == d.engine).unwrap_or(0);
            let select = Rect::from_min_size(Pos2::new(left, y + 18.5714 + 4.875), Vec2::new(260.0, 26.0));
            if let Some(k) = crate::shell::select(app, ui, id.with("engine"), select, 6.125, t.bg_elevated, sans(13.0, 400.0), 8.125, 6.5, &options, chosen, true) {
                d.engine = engines[k].0.to_owned();
            }
            y = select.bottom() + 16.25;
        }
        // Armazenamento: where the portal keeps its cookies. Own (owner item 128): named for what it means, the login.
        label(ui, y, x.get("portal.login"));
        let options: Vec<(String, bool)> = SCOPES.iter().map(|s| (x.get(&format!("portal.scope.{s}")).to_owned(), true)).collect();
        let chosen = SCOPES.iter().position(|s| *s == d.scope).unwrap_or(0);
        let select = Rect::from_min_size(Pos2::new(left, y + 18.5714 + 4.875), Vec2::new(260.0, 26.0));
        if let Some(k) = crate::shell::select(app, ui, id.with("storage"), select, 6.125, t.bg_elevated, sans(13.0, 400.0), 8.125, 6.5, &options, chosen, true) {
            d.scope = SCOPES[k].to_owned();
        }
        y = select.bottom() + 26.0;
        // The foot: a rule, Cancelar and Criar (Salvar) at the right, 6.5 apart, 13 above and under them.
        ui.painter().hline(rect.x_range(), y + 0.5, egui::Stroke::new(1.0, t.border));
        let go = if editing { l("Salvar", "Save") } else { x.get("create") };
        let wide = |ui: &Ui, text: &str| draw::width(ui, text, sans(11.375, 500.0)) + 2.0 * 8.125 + 2.0;
        let go_rect = Rect::from_min_size(Pos2::new(rect.right() - 16.25 - wide(ui, go), y + 1.0 + 13.0), Vec2::new(wide(ui, go), 26.0));
        let cancel_rect = Rect::from_min_size(Pos2::new(go_rect.left() - 6.5 - wide(ui, x.get("cancel")), go_rect.top()), Vec2::new(wide(ui, x.get("cancel")), 26.0));
        cancel = dialog::button(ui, id.with("cancel"), cancel_rect, 6.125, t.bg_elevated, Some(t.border), x.get("cancel"), sans(11.375, 500.0), t.fg, true).clicked();
        submit = dialog::button(ui, id.with("go"), go_rect, 6.125, t.accent, None, go, sans(11.375, 500.0), Color32::WHITE, true).clicked() || enter;
        y + 1.0 + 13.0 + 26.0 + 13.0 - rect.top()
    });
    let mut answer = (closed || cancel).then_some(None);
    if submit && answer.is_none() {
        let sent = if d.agent == CUSTOM { d.typed.trim().to_owned() } else { d.agent.clone() };
        match portal_address(&d.address) {
            None => d.refused = true,
            Some(_) if d.agent == CUSTOM && !valid_agent(&sent) => d.agent_refused = true,
            Some(url) => match (node, &portal) {
                (Some(n), Some(p)) => {
                    let nid = n["id"].as_str().unwrap_or_default();
                    let agent = if sent.is_empty() { Value::Null } else { json!(sent) };
                    let stored = app.store.change("node.patch", workspace, vec![json!(nid), json!({ "content": { "kind": "portal",
                        "patch": { "name": d.name.trim(), "url": url, "storageScope": d.scope, "customUserAgent": agent, "engine": if d.engine.is_empty() { Value::Null } else { json!(d.engine) } } } })]);
                    // The page follows a changed address at once; another storage or user agent is another page, opened at the stored address.
                    if stored.is_ok() && p["url"] != url.as_str() && p["storageScope"].as_str().unwrap_or("global") == d.scope && p["customUserAgent"].as_str().map(str::to_owned) == agent.as_str().map(str::to_owned) {
                        crate::webview::act(nid, crate::webview::Act::Load(url)); // webview:
                    }
                    if stored.is_ok() {
                        answer = Some(None);
                    }
                }
                _ => {
                    // Own (owner request 2026-12-02, BUGS #483): what this portal was made with is the next one's default.
                    let _ = app.store.set_preferences(json!({ "portalDefaultScope": d.scope, "portalDefaultUserAgent": sent, "portalDefaultEngine": d.engine }));
                    let mut fields = json!({ "name": d.name.trim(), "url": url, "storageScope": d.scope });
                    if !sent.is_empty() {
                        fields["customUserAgent"] = json!(sent);
                    }
                    if !d.engine.is_empty() {
                        fields["engine"] = json!(d.engine);
                    }
                    answer = Some(Some(fields));
                }
            },
        }
    }
    if answer.is_some() {
        ui.data_mut(|m| m.remove::<Draft>(state));
    } else {
        ui.data_mut(|m| m.insert_temp(state, d));
    }
    answer
}

pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    let (links, connecting) = (std::mem::take(&mut slot.links), slot.connecting);
    tools::pill(app, ui, slot, |app, ui, bar| tools_of(app, ui, card, &links, connecting, bar));
    slot.links = links;
}

fn tools_of(app: &mut App, ui: &mut Ui, card: &Card, links: &[Link], connecting: bool, bar: &mut Bar) -> Option<Ask> {
    let portal = &card.node["content"]["portal"];
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let hidden = portal["chromeHidden"] == true;
    // Own (BUGS #407): a page app's card: its links and Fechar, as an app's own card.
    if crate::extensions::page_app(app, portal["url"].as_str().unwrap_or_default()).is_some() {
        let mut ask = bar.link_tools(app, ui, &node, links, connecting);
        bar.separator(app, ui);
        if bar.trash(app, ui, pick(app, "Fechar", "Close")).is_some_and(|r| r.clicked()) {
            ask = Some(Ask::Delete);
        }
        return ask;
    }
    if bar.tool(app, ui, "rotate-cw", pick(app, "Recarregar", "Reload"), false, false).is_some_and(|r| r.clicked()) {
        if portal["isUnloaded"] == true {
            patch(app, card.workspace_id, &node, json!({ "isUnloaded": false, "status": "idle" }));
        } else {
            crate::webview::act(&node, crate::webview::Act::Reload); // webview:
        }
    }
    let mut ask = bar.link_tools(app, ui, &node, links, connecting);
    bar.separator(app, ui);
    // Design is a mode the tool switches on and off (setDesign): on, the card lays its layer over the page.
    let design = ui.data(|d| d.get_temp::<Design>(design_id(&node)).is_some());
    if bar.tool(app, ui, "brush", if design { pick(app, "Sair do Design", "Exit Design") } else { "Design" }, design, false).is_some_and(|r| r.clicked()) {
        if design {
            ui.data_mut(|d| d.remove::<Design>(design_id(&node)));
        } else {
            let _ = app.store.answer("portal.capture"); // a picture asked before and never taken
            ui.data_mut(|d| d.insert_temp(design_id(&node), Design::default()));
        }
    }
    let editing = Id::NULL.with(("ork-portal-editing", node.as_str()));
    if bar.tool(app, ui, "sliders-horizontal", pick(app, "Editar…", "Edit…"), false, false).is_some_and(|r| r.clicked()) {
        ui.data_mut(|d| d.insert_temp(editing, true));
    }
    if bar.paint && ui.data(|d| d.get_temp::<bool>(editing)).unwrap_or(false) && form(app, ui, card.workspace_id, Some(card.node)).is_some() {
        ui.data_mut(|d| d.remove::<bool>(editing));
    }
    if bar.tool(app, ui, "panel-top-close", pick(app, "Ocultar barra", "Hide bar"), hidden, false).is_some_and(|r| r.clicked()) {
        patch(app, card.workspace_id, &node, json!({ "chromeHidden": !hidden }));
    }
    bar.separator(app, ui);
    if bar.trash(app, ui, pick(app, "Fechar portal", "Close portal")).is_some_and(|r| r.clicked()) {
        ask = Some(Ask::Delete);
    }
    ask
}

// ---- Design: DesignLayer and AskBox -------------------------------------------------------------------------------------

/// A portal card in Design (DESIGNING and SELECTIONS of the JS), in egui's memory under the card: the picture of its page
/// as Design began (None until taken), whether a picture is being taken, the stroke being drawn and, released, the
/// selection; all in px of the page.
/// Own (owner item 76, 2026-11-19): the page is a native window egui cannot paint over, so while Design is on the layer
/// shows the page's picture (it takes every press anyway) and the window is cut out (webview `covered`). Pictures are
/// asked of the desktop (portal.capture) from another thread and answered on the window's wake: waited for inside a frame
/// (the window's messages pumped), eframe then dropped the repaints other threads asked for (measured off screen: the
/// inspection's requests waited 20 s each from then on).
#[derive(Clone, Default)]
struct Design {
    page: Option<Option<egui::TextureHandle>>,
    taking: bool,
    stroke: Vec<Pos2>,
    selection: Option<Selection>,
}

/// A selection, the stroke it was drawn with and when it was released; the part of the page its box pictures (`crop`),
/// that picture once taken (`shot`: None until the box opens, then its capture id and texture, or nothing), the comment
/// and the terminal chosen.
#[derive(Clone)]
struct Selection {
    rect: Rect,
    from: Vec<Pos2>,
    since: f64,
    crop: Rect,
    shot: Option<Option<(String, egui::TextureHandle)>>,
    comment: String,
    chosen: usize,
}

const AROUND: f32 = 40.0;
const PICTURE: Vec2 = Vec2::new(330.0, 170.0);
/// Own (owner item 76): the seconds the released stroke takes to become the box.
const MORPH: f64 = 0.45;
const STROKE_BLUE: [f32; 3] = [100.0, 150.0, 255.0];

fn design_id(node: &str) -> Id {
    Id::NULL.with(("portal-design", node))
}

fn texture(ctx: &egui::Context, name: &str, png: &[u8]) -> Option<egui::TextureHandle> {
    // BUGS #561: at most 4096 px a side (a texture's limit).
    let image = image::load_from_memory(png).ok()?;
    let rgba = if image.width().max(image.height()) > 4096 { image.thumbnail(4096, 4096) } else { image }.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), egui::TextureOptions::LINEAR))
}

/// DesignLayer `end`: the box 10 px away from the stroke on every side, inside the page; none for a press that hardly moved.
fn selection_of(points: &[Pos2], page: Vec2) -> Option<Rect> {
    let lo = points.iter().fold(Pos2::new(f32::INFINITY, f32::INFINITY), |a, p| a.min(*p));
    let hi = points.iter().fold(Pos2::new(f32::NEG_INFINITY, f32::NEG_INFINITY), |a, p| a.max(*p));
    if hi.x - lo.x < 4.0 && hi.y - lo.y < 4.0 {
        return None;
    }
    Some(Rect::from_min_max(Pos2::new((lo.x - 10.0).max(0.0), (lo.y - 10.0).max(0.0)), Pos2::new((hi.x + 10.0).min(page.x), (hi.y + 10.0).min(page.y))))
}

/// AskBox: the part of the page pictured, 40 px more than the selection on every side, inside the page.
fn crop_of(selection: Rect, page: Vec2) -> Rect {
    Rect::from_min_max(Pos2::new((selection.left() - AROUND).max(0.0), (selection.top() - AROUND).max(0.0)), Pos2::new((selection.right() + AROUND).min(page.x), (selection.bottom() + AROUND).min(page.y)))
}

/// The normal distribution's cumulative function (Abramowitz and Stegun 7.1.26).
fn phi(x: f32) -> f32 {
    let z = x.abs() / std::f32::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let erf = 1.0 - ((((1.061_405_4 * t - 1.453_152) * t + 1.421_413_8) * t - 0.284_496_74) * t + 0.254_829_6) * t * (-z * z).exp();
    0.5 * (1.0 + erf.copysign(x))
}

/// `.ork-portal-selection`'s glow, `0 0 16px 4px` at .9 outside and inset: its alpha `d` px off the box's edge.
fn edge_glow(d: f32) -> f32 {
    0.9 * phi((4.0 - d.abs()) / 8.0)
}

/// The stroke's glow on the layer: a line 22 wide at .72 under blur(10px).
fn stroke_glow(d: f32) -> f32 {
    0.72 * (phi((11.0 - d) / 10.0) - phi((-11.0 - d) / 10.0))
}

/// Own (owner item 76): the selection's neon round its outline (`s` 0..1 from `outline_at`'s start), sampled on the owner's
/// reference picture (its halo 4 px off the edge over a dark page): pink at the top left, purple from the top right corner, blue from the bottom left corner on.
fn neon(s: f32) -> [f32; 3] {
    const STOPS: [(f32, [f32; 3]); 4] = [(0.0, [255.0, 119.0, 147.0]), (0.42, [190.0, 110.0, 255.0]), (0.85, [79.0, 136.0, 255.0]), (1.0, [79.0, 136.0, 255.0])];
    let s = s.rem_euclid(1.0);
    let k = STOPS.iter().position(|(at, _)| *at >= s).unwrap_or(3).max(1);
    let ((a, ca), (b, cb)) = (STOPS[k - 1], STOPS[k]);
    let f = ((s - a) / (b - a)).clamp(0.0, 1.0);
    [0, 1, 2].map(|i| ca[i] + (cb[i] - ca[i]) * f)
}

/// Own (owner item 76): the point at `s` (0..1 of its length, clockwise from the top end of the left side) of the outline
/// of `rect` with corners of `r`, moved `d` outwards; inwards a corner closes into the corner of the smaller box.
fn outline_at(rect: Rect, r: f32, s: f32, d: f32) -> Pos2 {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let (w, h, arc) = (rect.width() - 2.0 * r, rect.height() - 2.0 * r, std::f32::consts::FRAC_PI_2 * r);
    let mut at = s.rem_euclid(1.0) * (2.0 * (w + h) + 4.0 * arc);
    // Each corner (its centre, the angle its arc starts at, which way is out of it), then the side after it.
    let corners = [(rect.left_top() + Vec2::splat(r), 180.0f32, Vec2::new(-1.0, -1.0)), (rect.right_top() + Vec2::new(-r, r), 270.0, Vec2::new(1.0, -1.0)),
        (rect.right_bottom() - Vec2::splat(r), 0.0, Vec2::new(1.0, 1.0)), (rect.left_bottom() + Vec2::new(r, -r), 90.0, Vec2::new(-1.0, 1.0))];
    let sides = [(w, -Vec2::Y, Vec2::X), (h, Vec2::X, Vec2::Y), (w, Vec2::Y, -Vec2::X), (h, -Vec2::X, -Vec2::Y)];
    for k in 0..4 {
        let (c, start, out) = corners[k];
        if at <= arc {
            let a = (start + 90.0 * if arc > 0.0 { at / arc } else { 0.0 }).to_radians();
            return if r + d >= 0.0 { c + Vec2::new(a.cos(), a.sin()) * (r + d) } else { c + out * (r + d) };
        }
        at -= arc;
        let (len, normal, along) = sides[k];
        if at <= len || k == 3 {
            let e = (-(r + d)).max(0.0).min(len / 2.0);
            return c + normal * r + along * at.clamp(e, len - e) + normal * d;
        }
        at -= len;
    }
    unreachable!()
}

/// `points` as `n` points evenly spaced along them.
fn resample(points: &[Pos2], n: usize) -> Vec<Pos2> {
    let mut lengths = vec![0.0f32];
    for w in points.windows(2) {
        lengths.push(lengths.last().unwrap() + w[0].distance(w[1]));
    }
    let total = *lengths.last().unwrap();
    (0..n).map(|i| {
        let at = total * i as f32 / (n - 1) as f32;
        let k = lengths.partition_point(|l| *l < at).clamp(1, points.len() - 1);
        points[k - 1].lerp(points[k], ((at - lengths[k - 1]) / (lengths[k] - lengths[k - 1]).max(1e-6)).clamp(0.0, 1.0))
    }).collect()
}

/// Own (owner item 76): where on the outline of `rect` (`outline_at`'s `s`) the stroke starts, and which way it goes round
/// (1 clockwise on screen, -1 the other way).
fn start_of(points: &[Pos2], rect: Rect, r: f32) -> (f32, f32) {
    let near = |s: f32| outline_at(rect, r, s, 0.0).distance(points[0]);
    let s0 = (0..400).map(|k| k as f32 / 400.0).min_by(|a, b| near(*a).total_cmp(&near(*b))).unwrap_or(0.0);
    let area: f32 = points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum();
    (s0, if area >= 0.0 { 1.0 } else { -1.0 })
}

/// Own (owner item 76; egui has no blur): a glow as a blurred CSS shadow or canvas stroke draws it, laid as bands across a
/// line of `n` points: the place `at(i, d)` of every offset `d` (css px, -reach..reach) across point `i`, with `alpha(d)` of
/// `color(i)`.
fn glow(n: usize, at: impl Fn(usize, f32) -> Pos2, alpha: impl Fn(f32) -> f32, color: impl Fn(usize) -> [f32; 3], reach: f32) -> egui::Mesh {
    let offsets: Vec<f32> = (-15..=15).map(|k| k as f32 * reach / 15.0).collect();
    let mut mesh = egui::Mesh::default();
    for i in 0..n {
        let c = color(i);
        for &d in &offsets {
            let a = (alpha(d).clamp(0.0, 1.0) * 255.0).round() as u8;
            mesh.colored_vertex(at(i, d), Color32::from_rgba_unmultiplied(c[0] as u8, c[1] as u8, c[2] as u8, a));
        }
    }
    let m = offsets.len() as u32;
    for i in 0..n.saturating_sub(1) as u32 {
        for j in 0..m - 1 {
            let (a, b) = (i * m + j, (i + 1) * m + j);
            mesh.add_triangle(a, b, a + 1);
            mesh.add_triangle(a + 1, b, b + 1);
        }
    }
    mesh
}

/// The normal at each point of an open line, from its neighbours.
fn normals(points: &[Pos2]) -> Vec<Vec2> {
    let n = points.len();
    (0..n).map(|i| (points[(i + 1).min(n - 1)] - points[i.saturating_sub(1)]).normalized().rot90()).collect()
}

/// `box-shadow: 0 0 0 9999px` of the selection: `color` over the page all round the box `b` with corners of `r`.
fn dim(painter: &egui::Painter, page: Rect, b: Rect, r: f32, color: Color32) {
    let r = r.min(b.width() / 2.0).min(b.height() / 2.0);
    let mut m = egui::Mesh::default();
    for band in [Rect::from_x_y_ranges(page.x_range(), page.top()..=b.top()), Rect::from_x_y_ranges(page.x_range(), b.bottom()..=page.bottom()),
        Rect::from_x_y_ranges(page.left()..=b.left(), b.y_range()), Rect::from_x_y_ranges(b.right()..=page.right(), b.y_range())] {
        if band.is_positive() {
            m.add_colored_rect(band, color);
        }
    }
    for (corner, centre, start) in [(b.left_top(), b.left_top() + Vec2::splat(r), 180.0f32), (b.right_top(), b.right_top() + Vec2::new(-r, r), 270.0),
        (b.right_bottom(), b.right_bottom() - Vec2::splat(r), 0.0), (b.left_bottom(), b.left_bottom() + Vec2::new(r, -r), 90.0)] {
        let base = m.vertices.len() as u32;
        m.colored_vertex(corner, color);
        for k in 0..=8 {
            let a = (start + k as f32 * 11.25).to_radians();
            m.colored_vertex(centre + Vec2::new(a.cos(), a.sin()) * r, color);
        }
        for k in 0..8 {
            m.add_triangle(base, base + 1 + k, base + 2 + k);
        }
    }
    painter.add(m);
}

/// DesignLayer (original run vela-uat-u7c6, scenes 940): over the page, in the app and not in the page, so the page gets
/// none of its presses. A stroke dragged on it glows while it is drawn; released, it becomes the selection: a box 10 px
/// away from the stroke on every side, the rest of the page dimmed. A press with no movement selects nothing.
/// Own (owner item 76, 2026-11-19): released, the stroke turns into the box in MORPH seconds, eased out (each point of it
/// slides to its place on the box's outline, its blue glow into the box's neon, the dimming comes in), and the glow is the
/// original's neon (`neon`); then the box that asks about the selection opens under it.
fn design_layer(app: &mut App, ui: &mut Ui, card: &Card, node: &str, page: Rect, radius: egui::CornerRadius, mut d: Design) {
    let z = card.zoom;
    let size = page.size() / z;
    let now = ui.input(|i| i.time);
    let painter = ui.painter().with_clip_rect(page.intersect(ui.clip_rect()));
    // The pictures: the page's first, then the box's once the stroke has become the box.
    if d.taking {
        if let Some(made) = app.store.answer("portal.capture") {
            d.taking = false;
            let made = made.ok().and_then(|m| {
                use base64::Engine;
                let png = base64::engine::general_purpose::STANDARD.decode(m["dataUrl"].as_str()?.split_once(',')?.1).ok()?;
                Some((m["captureId"].as_str()?.to_owned(), texture(ui.ctx(), &format!("portal-design-{node}"), &png)?))
            });
            match d.selection.as_mut() {
                Some(sel) if d.page.is_some() => sel.shot = Some(made),
                _ => d.page = Some(made.map(|(_, picture)| picture)),
            }
        }
    } else {
        let wanted = match &d.selection {
            _ if d.page.is_none() => Some(Rect::from_min_size(Pos2::ZERO, size)),
            Some(sel) if sel.shot.is_none() && now - sel.since >= MORPH => Some(sel.crop),
            _ => None,
        };
        if let Some(c) = wanted {
            match crate::webview::contents_id(node) {
                Some(id) => {
                    // Own (owner report 2026-11-25, BUGS #259): in points of the page's window, which is the card's px at zoom 1 since the page
                    // stopped following the camera (webview.rs: the texture is scaled); times the zoom it pictured the wrong area.
                    app.store.post("portal.capture", vec![json!(card.workspace_id), json!(node), json!(id), json!({ "x": c.left(), "y": c.top(), "width": c.width(), "height": c.height() })]);
                    d.taking = true;
                }
                None if d.page.is_none() => d.page = Some(None),
                None => d.selection.iter_mut().for_each(|sel| sel.shot = Some(None)),
            }
        }
    }
    if let Some(Some(picture)) = &d.page {
        painter.add(egui::epaint::RectShape::filled(page, radius, Color32::WHITE).with_texture(picture.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
    }
    let screen = |p: Pos2| page.min + p.to_vec2() * z;
    let layer = ui.interact(page, design_id(node).with("layer"), Sense::drag());
    if layer.hovered() || layer.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    if d.selection.is_none() {
        let at = |p: Pos2| ((p - page.min) / z).to_pos2();
        if layer.drag_started_by(egui::PointerButton::Primary) {
            d.stroke = ui.input(|i| i.pointer.press_origin()).map(at).into_iter().collect();
        }
        if layer.dragged_by(egui::PointerButton::Primary)
            && let Some(p) = layer.interact_pointer_pos().map(at)
            && d.stroke.last().is_none_or(|l| l.distance(p) >= 0.5)
        {
            d.stroke.push(p);
        }
        if layer.drag_stopped() && !d.stroke.is_empty() {
            let from = std::mem::take(&mut d.stroke);
            if let Some(rect) = selection_of(&from, size) {
                d.selection = Some(Selection { rect, crop: crop_of(rect, size), from, since: now, shot: None, comment: String::new(), chosen: 0 });
            }
        }
    }
    let core = |a: f32| Color32::from_rgba_unmultiplied(255, 255, 255, (a * 255.0) as u8);
    if d.stroke.len() >= 2 {
        let points: Vec<Pos2> = d.stroke.iter().map(|p| screen(*p)).collect();
        let across = normals(&points);
        painter.add(glow(points.len(), |i, o| points[i] + across[i] * o * z, stroke_glow, |_| STROKE_BLUE, 32.0));
        painter.line(points, egui::Stroke::new(1.5 * z, core(0.8)));
    }
    let mut outcome = Asked::Open;
    if let Some(sel) = d.selection.as_mut() {
        let k = ((now - sel.since) / MORPH).clamp(0.0, 1.0) as f32;
        let e = crate::shell::bezier(0.22, 1.0, 0.36, 1.0, k);
        if k < 1.0 {
            ui.ctx().request_repaint();
        }
        let rect = Rect::from_min_max(screen(sel.rect.min), screen(sel.rect.max));
        dim(&painter, page, rect, 10.0 * z, Color32::from_black_alpha((128.0 * e) as u8));
        const N: usize = 160;
        let (s0, way) = start_of(&sel.from, sel.rect, 10.0);
        let from: Vec<Pos2> = resample(&sel.from, N).into_iter().map(screen).collect();
        let across = normals(&from);
        let s = |i: usize| s0 + way * i as f32 / (N - 1) as f32;
        // Inwards the glow stops at the middle of the box.
        let inside = sel.rect.width().min(sel.rect.height()) / 2.0;
        let at = |i: usize, o: f32| (from[i] + across[i] * o * z).lerp(outline_at(rect, 10.0 * z, s(i), o.max(-inside) * z), e);
        let mix = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * e);
        painter.add(glow(N, at, |o| stroke_glow(o) + (edge_glow(o) - stroke_glow(o)) * e, |i| mix(STROKE_BLUE, neon(s(i))), 32.0));
        // The thin light line: the stroke's (.8), then the box's border (1.5 inside its edge; .5: the core of the owner's
        // picture, left (155,171,204) and top (201,168,178), over the glow).
        painter.line((0..N).map(|i| at(i, -0.75 * e)).collect(), egui::Stroke::new(1.5 * z, core(0.8 - 0.3 * e)));
        if k >= 1.0 {
            outcome = ask_box(app, ui, card.workspace_id, node, rect, sel);
        }
    }
    match outcome {
        Asked::Open => ui.data_mut(|m| {
            m.insert_temp(design_id(node), d);
        }),
        Asked::Dismissed => ui.data_mut(|m| {
            m.insert_temp(design_id(node), Design { selection: None, ..d });
        }),
        Asked::Done => ui.data_mut(|m| m.remove::<Design>(design_id(node))),
    }
}

enum Asked {
    Open,
    Dismissed,
    Done,
}

/// The terminals linked with portal `node` of `ws` that its AskBox can send to: (card id, name). Own (BUGS #112): an
/// extension's terminal (Warp, a window card) by its card's name, as a native one by its own.
fn ask_targets(ws: &Value, node: &str) -> Vec<(String, String)> {
    ws["portalConnections"].as_array().into_iter().flatten().filter(|l| l["portalNodeId"] == node)
        .filter_map(|l| ws["nodes"].as_array()?.iter().find(|n| n["id"] == l["terminalId"]))
        .map(|n| (n["id"].as_str().unwrap_or_default().to_owned(), super::title_of(n)))
        .collect()
}

/// AskBox, "Perguntar sobre esta seleção" (original scene 940-u7-design-stroke-after): 360 wide, its middle under the
/// selection's, 8 under it, inside the window. The picture of the page around the selection (taken by the desktop as the
/// box opens: the page of the app cannot see inside a portal) with the selection outlined on it; a comment; the terminal
/// asked; Enviar hands the comment and the picture to the desktop for that terminal (portal.ask: the picture's file, the
/// comment and the page's address, delivered as any prompt is). Sent or failed, Design ends. Enter sends, Shift+Enter
/// makes a line, Esc drops the selection. Anexar arquivo and Adicionar às Anotações are not available.
/// Own (owner item 76, 2026-11-19): the terminal is picked from a menu of those linked with the portal ("Nenhum agente"
/// when none); a press outside the box drops the selection too.
fn ask_box(app: &mut App, ui: &mut Ui, workspace: &str, node: &str, anchor: Rect, sel: &mut Selection) -> Asked {
    let t = app.theme;
    let field_id = design_id(node).with("comment");
    // autoFocus: the field takes the keyboard as the box opens.
    let opened = design_id(node).with(("opened", sel.since.to_bits()));
    let first = !ui.data(|d| d.get_temp::<bool>(opened).unwrap_or(false));
    if first {
        ui.data_mut(|d| d.insert_temp(opened, true));
    }
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).cloned().unwrap_or_default();
    let targets = ask_targets(&ws, node);
    let target = (!targets.is_empty()).then(|| targets[sel.chosen % targets.len()].clone());
    // The picture fills its frame as the original's does: scaled until both sides are covered, the rest cut evenly.
    let c = sel.crop;
    let high = PICTURE.y.min(c.height() * PICTURE.x / c.width());
    let rows = draw::galley(ui, &sel.comment, sans(13.0, 400.0), t.fg, Some(330.0 - 2.0 - 8.75 - 3.9 - 4.875)).rows.len().max(1);
    let field_h = (rows as f32 * 18.0).min(108.0);
    let composer_h = 2.0 + 7.2 + field_h + 4.875 + 22.0 + 3.9;
    let window = ui.ctx().content_rect();
    let left = (anchor.center().x - 180.0).round().min(window.width() - 368.0).max(8.0);
    let top = (anchor.bottom() + 8.0).round().min(window.height() - 299.0).max(8.0);
    let rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(360.0, 2.0 + 2.0 * 14.0 + 16.8 + 8.125 + high + 8.125 + composer_h));
    let menu = format!("portal-ask-{node}");
    let picking = app.editors.menus.contains_key(&menu);
    let (mut send, mut escape) = (false, false);
    let shown = tools::floating(app, ui, design_id(node).with("ask"), rect, if picking { Rect::EVERYTHING } else { Rect::NOTHING }, |app, ui, r| {
        let left = r.left() + 15.0;
        let mut y = r.top() + 15.0;
        app.glyphs.paint(ui, "brush", Pos2::new(left, y + (16.8 - 9.75) / 2.0), 9.75, 2.0, t.fg_muted);
        draw::text(ui, left + 9.75 + 4.875, y, 16.8, pick(app, "Perguntar sobre esta seleção", "Ask about this selection"), sans(12.0, 600.0), t.fg, Align2::LEFT_TOP, None);
        y += 16.8 + 8.125;
        let frame = Rect::from_min_size(Pos2::new(left, y), Vec2::new(PICTURE.x, high));
        draw::fill(ui, frame, 8.125, t.fg.gamma_multiply(0.04));
        if let Some(Some((_, picture))) = &sel.shot {
            let scale = (PICTURE.x / c.width()).max(high / c.height());
            let cut = (c.size() * scale - frame.size()) / 2.0;
            let uv = Rect::from_min_max((cut / (c.size() * scale)).to_pos2(), (Vec2::splat(1.0) - cut / (c.size() * scale)).to_pos2());
            // A page with no background of its own is pictured clear where a browser shows white: it is laid on white.
            ui.painter().add(egui::epaint::RectShape::filled(frame, draw::radius_of(8.125), Color32::WHITE).with_texture(picture.id(), uv));
            let mark = Rect::from_min_size(frame.min + (sel.rect.min - c.min) * scale - cut, sel.rect.size() * scale);
            ui.painter().with_clip_rect(frame).rect_stroke(mark, draw::radius_of(10.0 * scale), egui::Stroke::new(3.5, Color32::from_rgb(0xbd, 0x2c, 0x71)), egui::StrokeKind::Inside);
        }
        y += high + 8.125;
        // .ork-ask-composer: 7.2 3.9 3.9 8.75 in, the field over the row of the target and the tools, 4.875 apart.
        let composer = Rect::from_min_size(Pos2::new(left, y), Vec2::new(PICTURE.x, composer_h));
        draw::rounded(ui, composer, 10.0, t.fg.gamma_multiply(0.04), egui::Stroke::new(1.0, t.fg.gamma_multiply(0.08)));
        let field = Rect::from_min_size(composer.min + Vec2::new(1.0 + 8.75, 1.0 + 7.2), Vec2::new(PICTURE.x - 2.0 - 8.75 - 3.9 - 4.875, field_h));
        if ui.memory(|m| m.has_focus(field_id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter)) {
            send = true;
        }
        if sel.comment.is_empty() {
            // The browser's own placeholder grey (measured: #757575 in both themes).
            draw::text(ui, field.left(), field.top(), 18.0, pick(app, "Adicionar um comentário…", "Add a comment…"), sans(13.0, 400.0), Color32::from_gray(0x75), Align2::LEFT_TOP, None);
        }
        let font = sans(13.0, 400.0);
        let edit = egui::TextEdit::multiline(&mut sel.comment).id(field_id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(egui::FontId::new(font.size, font.family()))
            .text_color(t.fg).char_limit(20000).desired_width(field.width()).desired_rows(1);
        // Where the line box puts the text (as dialog::input does for one line).
        let g = draw::galley(ui, "x", font, t.fg, None);
        let row = g.rows.first().and_then(|r| r.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(1.005 * font.size);
        let text_top = field.top() + (18.0 - 1.3 * font.size) / 2.0 + 1.005 * font.size - row;
        let response = ui.put(Rect::from_min_size(Pos2::new(field.left(), text_top), field.size()), edit);
        if first {
            response.request_focus();
        }
        escape = !picking && ui.input(|i| i.key_pressed(Key::Escape));
        // The row: the terminal asked at the left; Anexar arquivo, Adicionar às Anotações and Enviar at the right, 6.5 apart.
        let mid = field.bottom() + 4.875 + 11.0;
        let chip_font = sans(11.0, 500.0);
        match &target {
            Some((_, name)) => {
                let w = draw::width(ui, name, chip_font);
                let chip = Rect::from_min_size(Pos2::new(field.left(), mid - 10.95), Vec2::new(6.5 + 10.0 + 4.875 + w + 4.875 + 8.125 + 6.5, 21.9));
                draw::fill(ui, chip, 10.95, t.fg.gamma_multiply(0.06));
                app.glyphs.paint(ui, "square-terminal", Pos2::new(chip.left() + 6.5, mid - 5.0), 10.0, 2.0, t.fg_muted);
                draw::text(ui, chip.left() + 6.5 + 10.0 + 4.875, mid - 7.7, 15.4, name, chip_font, t.fg_muted, Align2::LEFT_TOP, None);
                app.glyphs.paint(ui, "chevron-down", Pos2::new(chip.right() - 6.5 - 8.125, mid - 8.125 / 2.0), 8.125, 2.0, t.fg_muted.gamma_multiply(0.6));
                let label = if app.texts.english { format!("Send to {name}") } else { format!("Enviar para {name}") };
                if ui.interact(chip, design_id(node).with("target"), Sense::click()).on_hover_text(label).clicked() {
                    tools::open_menu(app, &menu, Pos2::new(chip.left(), chip.bottom() + 4.0));
                }
                let items: Vec<crate::menu::Item<usize>> = targets.iter().enumerate().map(|(k, (_, n))| crate::menu::Item::row(n.clone(), k).icon("square-terminal")).collect();
                if let Some(k) = tools::menu(app, ui, &menu, &items) {
                    sel.chosen = k;
                }
            }
            None => {
                let none = pick(app, "Nenhum agente", "No agent");
                let chip = Rect::from_min_size(Pos2::new(field.left(), mid - 10.95), Vec2::new(draw::width(ui, none, chip_font) + 13.0, 21.9));
                draw::fill(ui, chip, 10.95, t.fg.gamma_multiply(0.06));
                draw::text(ui, chip.left() + 6.5, mid - 7.7, 15.4, none, chip_font, t.fg_muted, Align2::LEFT_TOP, None);
            }
        }
        let unavailable = app.texts.get("unavailable");
        let off = |label: &str| format!("{label} ({unavailable})");
        let go = Rect::from_center_size(Pos2::new(composer.right() - 1.0 - 3.9 - 11.0, mid), Vec2::splat(22.0));
        let notes = go.translate(Vec2::new(-28.5, 0.0));
        let clip = notes.translate(Vec2::new(-28.5, 0.0));
        // The two tools that are not available stand at .45 (measured on the reference, brush-04-ask-dark.json).
        let off_ink = t.fg_muted.gamma_multiply(0.45);
        app.glyphs.paint(ui, "paperclip", clip.center() - Vec2::splat(7.0), 14.0, 2.0, off_ink);
        let _ = ui.interact(clip, design_id(node).with("attach"), Sense::hover()).on_hover_text(off(pick(app, "Anexar arquivo", "Attach file")));
        for (button, glyph, ink) in [(notes, "plus", off_ink), (go, "arrow-up", t.accent)] {
            // The ringed glyphs of the original: a ring of 1.83 around the plain glyph.
            ui.painter().circle_stroke(button.center(), 11.0 - 0.915, egui::Stroke::new(1.83, ink));
            app.glyphs.paint(ui, glyph, button.center() - Vec2::splat(6.25), 12.5, 3.5, ink);
        }
        let _ = ui.interact(notes, design_id(node).with("notes"), Sense::hover()).on_hover_text(off(pick(app, "Adicionar às Anotações", "Add to Notes")));
        send |= ui.interact(go, design_id(node).with("send"), Sense::click()).on_hover_text(pick(app, "Enviar", "Send")).clicked();
    });
    if shown.is_none() || escape {
        return Asked::Dismissed;
    }
    match (send, &target, &sel.shot) {
        (true, Some((terminal, _)), Some(Some((capture, _)))) => {
            if app.store.call("portal.ask", vec![json!(workspace), json!(node), json!(terminal), json!(capture), json!(sel.comment)]).is_err() {
                // What says that the comment could not be handed to the agent, at the foot of the window.
                crate::shell::toast(app, ui, pick(app, "Não foi possível enviar ao agente.", "Could not send to the agent."));
            } else {
                // Own (BUGS #113): the selection crossed the portal's link to that terminal.
                app.terminals.light_between(&ws, node, terminal, std::time::Instant::now());
                ui.ctx().request_repaint();
            }
            Asked::Done
        }
        _ => Asked::Open,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_portal_takes_the_default_engine_unless_one_is_chosen() {
        let servo = json!({ "portalDefaultEngine": "servo" });
        assert_eq!(create(&servo, &json!({ "url": "https://a.b" })).1["engine"], "servo");
        assert_eq!(create(&servo, &json!({ "url": "https://a.b", "engine": "" })).1.get("engine"), None);
        assert_eq!(create(&servo, &json!({ "url": "https://a.b", "player": "spotify" })).1.get("engine"), None);
        assert_eq!(create(&json!({}), &json!({ "url": "https://a.b" })).1.get("engine"), None);
    }

    // DesignLayer of PortalCard.jsx and portal-smoke U7: a press that hardly moved selects nothing; a stroke becomes a box
    // 10 px away from it on every side, inside the page; the box's picture is 40 px more on every side, inside the page.
    #[test]
    fn a_stroke_becomes_a_box_ten_px_around_it_and_its_picture_forty_more() {
        let page = Vec2::new(600.0, 400.0);
        assert_eq!(selection_of(&[Pos2::new(50.0, 50.0), Pos2::new(52.0, 53.0)], page), None);
        assert_eq!(selection_of(&[], page), None);
        let sel = selection_of(&[Pos2::new(100.0, 80.0), Pos2::new(280.0, 130.0), Pos2::new(150.0, 60.0)], page).unwrap();
        assert_eq!(sel, Rect::from_min_max(Pos2::new(90.0, 50.0), Pos2::new(290.0, 140.0)));
        assert_eq!(selection_of(&[Pos2::new(3.0, 2.0), Pos2::new(597.0, 399.0)], page).unwrap(), Rect::from_min_max(Pos2::ZERO, Pos2::new(600.0, 400.0)));
        assert_eq!(crop_of(sel, page), Rect::from_min_max(Pos2::new(50.0, 10.0), Pos2::new(330.0, 180.0)));
        assert_eq!(crop_of(Rect::from_min_max(Pos2::new(20.0, 30.0), Pos2::new(590.0, 380.0)), page), Rect::from_min_max(Pos2::ZERO, Pos2::new(600.0, 400.0)));
    }

    // Own (owner item 76): the outline the stroke turns into starts at the top end of the left side and goes clockwise;
    // inwards its corners close into the smaller box; its neon goes pink, purple, blue round it.
    #[test]
    fn the_outline_goes_round_the_box_clockwise_and_its_neon_from_pink_to_blue() {
        let b = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(200.0, 100.0));
        let near = |a: Pos2, b: Pos2| a.distance(b) < 0.01;
        assert!(near(outline_at(b, 10.0, 0.0, 0.0), Pos2::new(0.0, 10.0)));
        assert!(near(outline_at(b, 10.0, 1.0, 0.0), Pos2::new(0.0, 10.0)));
        let total = 2.0 * (180.0 + 80.0) + 4.0 * std::f32::consts::FRAC_PI_2 * 10.0;
        let quarter = std::f32::consts::FRAC_PI_2 * 10.0;
        assert!(near(outline_at(b, 10.0, quarter / total, 0.0), Pos2::new(10.0, 0.0)));
        assert!(near(outline_at(b, 10.0, (quarter + 90.0) / total, 4.0), Pos2::new(100.0, -4.0)));
        assert!(near(outline_at(b, 10.0, (quarter + 90.0) / total, -4.0), Pos2::new(100.0, 4.0)));
        // 16 in: the top left corner is the corner of the box 16 in, not an arc turned inside out.
        assert!(near(outline_at(b, 10.0, quarter / 2.0 / total, -16.0), Pos2::new(16.0, 16.0)));
        assert_eq!(neon(0.0), [255.0, 119.0, 147.0]);
        assert_eq!(neon(0.42), [190.0, 110.0, 255.0]);
        assert_eq!(neon(0.9), [79.0, 136.0, 255.0]);
        // A loop drawn clockwise from the top left starts near there and goes round the same way; drawn back, the other way.
        let ring: Vec<Pos2> = (0..20).map(|k| { let a = std::f32::consts::PI * (1.1 + 1.9 * k as f32 / 19.0); Pos2::new(100.0 + 90.0 * a.cos(), 50.0 + 40.0 * a.sin()) }).collect();
        let (s0, way) = start_of(&ring, b, 10.0);
        assert!(s0 > 0.9, "{s0}");
        assert_eq!(way, 1.0);
        assert_eq!(start_of(&ring.iter().rev().copied().collect::<Vec<_>>(), b, 10.0).1, -1.0);
        assert_eq!(resample(&[Pos2::ZERO, Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0)], 5), [Pos2::ZERO, Pos2::new(5.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 5.0), Pos2::new(10.0, 10.0)]);
    }

    // BUGS #112: the AskBox lists every terminal linked with the portal, an extension's (a window card) by its name.
    #[test]
    fn the_ask_box_lists_the_linked_terminals_an_extensions_by_its_card_name() {
        let ws = json!({ "nodes": [{ "id": "T", "content": { "kind": "terminal", "terminal": { "name": "Claude" } } },
            { "id": "W", "content": { "kind": "appWindow", "appWindow": { "app": "orkestri.warp-oss/warp", "name": "Warp OSS", "terminal": true, "id": "W" } } },
            { "id": "X", "content": { "kind": "terminal", "terminal": { "name": "Outro" } } }],
            "portalConnections": [{ "portalNodeId": "P", "terminalId": "T" }, { "portalNodeId": "P", "terminalId": "W" }, { "portalNodeId": "Q", "terminalId": "X" }] });
        assert_eq!(ask_targets(&ws, "P"), [("T".to_owned(), "Claude".to_owned()), ("W".to_owned(), "Warp OSS".to_owned())]);
    }

    // Owner item 128: each login scope is one partition, the same on every run: the card's own, its workspace's, or the
    // one all portals share (also a portal stored before the choice, or with a scope this app does not know).
    #[test]
    fn a_login_scope_names_one_partition_the_same_on_every_run() {
        assert_eq!(partition_of(Some("isolated"), "N1", "W1"), "persist:portal-N1");
        assert_eq!(partition_of(Some("workspace"), "N1", "W1"), "persist:portal-ws-W1");
        assert_eq!(partition_of(Some("workspace"), "N2", "W1"), partition_of(Some("workspace"), "N1", "W1"));
        for scope in [Some("global"), None, Some("shared")] {
            assert_eq!(partition_of(scope, "N1", "W1"), "persist:portal-global");
        }
    }

    // Owner item 128: a new portal keeps its own login, as the original's, unless its workspace's portals share one.
    #[test]
    fn a_new_portal_joins_the_login_its_workspaces_portals_share() {
        let portal = |scope: &str| json!({ "content": { "kind": "portal", "portal": { "storageScope": scope } } });
        assert_eq!(new_scope(&json!({ "nodes": [] })), "isolated");
        assert_eq!(new_scope(&Value::Null), "isolated");
        assert_eq!(new_scope(&json!({ "nodes": [portal("isolated"), portal("global")] })), "isolated");
        assert_eq!(new_scope(&json!({ "nodes": [portal("isolated"), portal("workspace")] })), "workspace");
    }

    #[test]
    fn a_typed_address_gets_its_scheme_and_only_http_and_https_open() {
        assert_eq!(portal_address("google.com.br").as_deref(), Some("https://google.com.br/"));
        assert_eq!(portal_address("  localhost:3000/a ").as_deref(), Some("http://localhost:3000/a"));
        assert_eq!(portal_address("127.0.0.1").as_deref(), Some("http://127.0.0.1/"));
        assert_eq!(portal_address("example.com:8080").as_deref(), Some("https://example.com:8080/"));
        assert_eq!(portal_address("HTTPS://Example.COM:443/A b?q#h").as_deref(), Some("https://example.com/A%20b?q#h"));
        assert_eq!(portal_address("http://x.test:80").as_deref(), Some("http://x.test/"));
        for refused in ["javascript:alert(1)", "file:///c:/a", "data:text/html,x", "ftp://x.test", "", "https://"] {
            assert_eq!(portal_address(refused), None, "{refused}");
        }
    }

    // BUGS #255: words search Google; an address stays an address.
    #[test]
    fn words_in_the_bar_search_google() {
        assert_eq!(bar_target("como fazer bolo").as_deref(), Some("https://www.google.com/search?q=como+fazer+bolo"));
        assert_eq!(bar_target("orkestri").as_deref(), Some("https://www.google.com/search?q=orkestri"));
        assert_eq!(bar_target("c++ & rust").as_deref(), Some("https://www.google.com/search?q=c%2B%2B+%26+rust"));
        assert_eq!(bar_target("google.com.br").as_deref(), Some("https://google.com.br/"));
        assert_eq!(bar_target("localhost:3000").as_deref(), Some("http://localhost:3000/"));
        assert_eq!(bar_target("https://x.test/a b").as_deref(), Some("https://x.test/a%20b"));
        assert_eq!(bar_target("intranet:8080").as_deref(), Some("https://intranet:8080/"));
        assert_eq!(bar_target("   "), None);
    }

    #[test]
    fn the_row_shows_the_address_without_its_scheme() {
        assert_eq!(short_address("https://google.com.br/"), "google.com.br/");
        assert_eq!(short_address("http://127.0.0.1:5000/a?b#c"), "127.0.0.1:5000/a?b#c");
    }
}

/// Own (BUGS #617): the theme as CSS variables for an extension's page (`--ork-bg`, `--ork-accent`, ...).
fn page_css(t: &crate::theme::Theme) -> String {
    let c = |c: Color32| {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        format!("rgba({r},{g},{b},{:.3})", a as f32 / 255.0)
    };
    format!(
        ":root{{color-scheme:{};--ork-bg:{};--ork-panel:{};--ork-hover:{};--ork-fg:{};--ork-muted:{};--ork-subtle:{};--ork-line:{};--ork-accent:{};--ork-accent-soft:{};--ork-bad:{};--ork-warn:{};--ork-ok:{}}}",
        if t.dark { "dark" } else { "light" },
        c(t.bg), c(t.bg_elevated), c(t.bg_hover), c(t.fg), c(t.fg_muted), c(t.fg_subtle), c(t.border), c(t.accent), c(t.accent_soft),
        c(t.destructive), c(t.warning), c(t.success)
    )
}
