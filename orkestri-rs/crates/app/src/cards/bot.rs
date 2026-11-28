// Own (owner request 2026-11-24, BUGS #203): the "Bot" card (kind `bot`, a module): { name, platform, secret (the
// token, sealed for this Windows user), channel (Slack), enabled, allowed: [{ chat, who }], asking: [{ chat, who, code }] }.
// The gateway (gateway.rs) listens and answers; the card sets it up and approves who may talk.
use super::tools::pick;
use super::Card;
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};

const HEADER: f32 = 28.0;

pub fn create(app: &App) -> ((f64, f64), Value) {
    ((420.0, 520.0), json!({ "name": pick(app, "Bot", "Bot"), "platform": "telegram", "secret": null, "channel": "", "enabled": true, "allowed": [], "asking": [] }))
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "bot", "patch": fields } })]);
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = card.node["content"]["bot"].clone();
    let mid = r.top() + HEADER / 2.0 * z;
    app.glyphs.paint(ui, "messages-square", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, t.accent);
    draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, f["name"].as_str().unwrap_or("Bot"), sans(13.0 * z, 700.0), t.fg, Align2::LEFT_TOP, None);
    ui.painter().hline(r.x_range(), r.top() + HEADER * z, Stroke::new(z, t.border));
    let close = Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z));
    super::close_x(app, ui, close, z, &node);
    let left = r.left() + 14.0 * z;
    let width = r.width() - 28.0 * z;
    let mut y = r.top() + (HEADER + 12.0) * z;
    let mut fields = json!({});
    // The platform.
    let platform = f["platform"].as_str().unwrap_or("telegram").to_owned();
    let seg = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 30.0 * z));
    draw::fill(ui, seg, 8.0 * z, t.fg.gamma_multiply(0.06));
    let names = [("telegram", "Telegram"), ("slack", "Slack"), ("whatsapp", "WhatsApp")];
    let w = (width - 6.0 * z) / 3.0;
    for (i, (value, label)) in names.into_iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(seg.left() + 3.0 * z + i as f32 * w, seg.top() + 3.0 * z), Vec2::new(w, seg.height() - 6.0 * z));
        if platform == value {
            draw::rounded(ui, cell, 6.0 * z, t.bg, Stroke::new(z, t.border));
        }
        ui.painter().text(cell.center(), Align2::CENTER_CENTER, label, egui::FontId::new(12.0 * z, crate::editor::family(ui, crate::editor::SANS, 1).0), if platform == value { t.fg } else { t.fg_muted });
        if ui.interact(cell, Id::NULL.with(("bot-platform", &node, i)), Sense::click()).clicked() && platform != value {
            fields["platform"] = json!(value);
            fields["secret"] = Value::Null;
        }
    }
    y = seg.bottom() + 12.0 * z;
    let line = |ui: &Ui, y: f32, text: &str, ink: Color32, size: f32| draw::text(ui, left, y, (size + 5.0) * z, text, sans(size * z, 400.0), ink, Align2::LEFT_TOP, Some(width));
    // How to get the token (WhatsApp: how to link the phone, BUGS #211).
    let how = if platform == "whatsapp" {
        pick(app, "No celular: WhatsApp → Dispositivos conectados → Conectar dispositivo, e escaneie o QR abaixo. Só conversas diretas. Atenção: o WhatsApp pode banir um número usado por bot; prefira um número que possa arriscar.", "On the phone: WhatsApp → Linked devices → Link a device, and scan the QR below. Direct chats only. Note: WhatsApp may ban a number run by a bot; prefer one you can risk.")
    } else if platform == "telegram" {
        pick(app, "No Telegram, fale com @BotFather, mande /newbot e cole aqui o token que ele der.", "In Telegram, talk to @BotFather, send /newbot and paste the token it gives here.")
    } else {
        pick(app, "Crie um app em api.slack.com com o escopo chat:write e channels:history, instale no workspace e cole o Bot User OAuth Token (xoxb-) e o ID do canal.", "Create an app at api.slack.com with chat:write and channels:history, install it and paste the Bot User OAuth Token (xoxb-) and the channel id.")
    };
    let galley = ui.fonts_mut(|fo| fo.layout(how.to_owned(), egui::FontId::new(11.0 * z, crate::editor::family(ui, crate::editor::SANS, 0).0), t.fg_muted, width));
    let h = galley.size().y;
    ui.painter().galley(Pos2::new(left, y), galley, t.fg_muted);
    y += h + 10.0 * z;
    let saved = f["secret"].as_str().and_then(crate::gateway::open);
    if platform == "whatsapp" && f["whatsappConsent"] != true {
        // Own (owner request 2026-11-25, BUGS #236): nothing is installed before the person says so.
        let ask = pick(app, "Para conectar, o Orkestri instala o Baileys (a biblioteca do WhatsApp Web, cerca de 30 MB, com o npm do Node.js) na pasta de dados dele. Nada é instalado antes de você clicar.", "To connect, Orkestri installs Baileys (the WhatsApp Web library, about 30 MB, with Node.js's npm) in its data folder. Nothing is installed before you click.");
        let galley = ui.fonts_mut(|fo| fo.layout(ask.to_owned(), egui::FontId::new(11.5 * z, crate::editor::family(ui, crate::editor::SANS, 0).0), t.fg, width - 20.0 * z));
        let boxr = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, galley.size().y + 56.0 * z));
        draw::rounded(ui, boxr, 8.0 * z, t.accent.gamma_multiply(0.08), Stroke::new(z, t.accent.gamma_multiply(0.5)));
        ui.painter().galley(boxr.min + Vec2::splat(10.0 * z), galley, t.fg);
        let label = pick(app, "Instalar e conectar", "Install and connect");
        let b = Rect::from_min_size(Pos2::new(boxr.left() + 10.0 * z, boxr.bottom() - 38.0 * z), Vec2::new(draw::width(ui, label, sans(12.0 * z, 700.0)) + 24.0 * z, 28.0 * z));
        let bh = ui.interact(b, Id::NULL.with(("bot-wa-consent", &node)), Sense::click());
        draw::fill(ui, b, 7.0 * z, if bh.hovered() { t.accent.gamma_multiply(0.85) } else { t.accent });
        draw::text(ui, b.center().x, b.top() + 6.0 * z, 16.0 * z, label, sans(12.0 * z, 700.0), Color32::WHITE, Align2::CENTER_TOP, None);
        if bh.clicked() {
            fields["whatsappConsent"] = json!(true);
        }
        y = boxr.bottom() + 12.0 * z;
    }
    if platform == "whatsapp" {
        // The QR while the phone is not linked: black modules on white, with its quiet border.
        if let Some((size, bits)) = crate::gateway::qr_of(&node).filter(|(s, b)| *s > 0 && b.len() == s * s) {
            let side = (width.min(240.0 * z) / (size + 8) as f32).floor() * (size + 8) as f32;
            let cell = side / (size + 8) as f32;
            let paper = Rect::from_min_size(Pos2::new(left, y), Vec2::splat(side));
            ui.painter().rect_filled(paper, 6.0 * z, Color32::WHITE);
            for (i, on) in bits.iter().enumerate() {
                if *on {
                    let at = paper.min + Vec2::new(((i % size) + 4) as f32 * cell, ((i / size) + 4) as f32 * cell);
                    ui.painter().rect_filled(Rect::from_min_size(at, Vec2::splat(cell)), 0.0, Color32::BLACK);
                }
            }
            y += side + 12.0 * z;
        }
    }
    if platform != "whatsapp" {
    // The token: typed, then sealed on Salvar; once saved only its end is shown.
    let field_id = Id::NULL.with(("bot-token", &node));
    let mut typed: String = ui.data(|d| d.get_temp(field_id)).unwrap_or_default();
    let row = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width - 76.0 * z, 28.0 * z));
    draw::rounded(ui, row, 7.0 * z, t.bg, Stroke::new(z, t.border));
    let hint = saved.as_ref().map_or_else(|| pick(app, "Token do bot", "Bot token").to_owned(), |s| format!("•••• {}", s.chars().rev().take(4).collect::<String>().chars().rev().collect::<String>()));
    if typed.is_empty() {
        draw::text(ui, row.left() + 8.0 * z, row.top() + 6.0 * z, 16.0 * z, &hint, mono(11.0 * z), t.fg_muted, Align2::LEFT_TOP, None);
    }
    let edit = egui::TextEdit::singleline(&mut typed).id(field_id.with("edit")).password(true).frame(egui::Frame::NONE).font(egui::FontId::monospace(11.0 * z)).text_color(t.fg).desired_width(row.width() - 16.0 * z);
    ui.put(row.shrink2(Vec2::new(8.0 * z, 6.0 * z)), edit);
    ui.data_mut(|d| d.insert_temp(field_id, typed.clone()));
    let save = Rect::from_min_size(Pos2::new(row.right() + 6.0 * z, y), Vec2::new(70.0 * z, 28.0 * z));
    let sh = ui.interact(save, Id::NULL.with(("bot-save", &node)), Sense::click());
    draw::fill(ui, save, 7.0 * z, if typed.trim().is_empty() { t.fg.gamma_multiply(0.1) } else { t.accent });
    draw::text(ui, save.center().x, save.top() + 6.0 * z, 16.0 * z, pick(app, "Salvar", "Save"), sans(12.0 * z, 700.0), Color32::WHITE, Align2::CENTER_TOP, None);
    if sh.clicked() && !typed.trim().is_empty()
        && let Some(sealed) = crate::gateway::seal(typed.trim()) {
            fields["secret"] = json!(sealed);
            ui.data_mut(|d| d.remove::<String>(field_id));
        }
    y += 38.0 * z;
    if platform == "slack" {
        let mut channel = f["channel"].as_str().unwrap_or_default().to_owned();
        let row = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 28.0 * z));
        draw::rounded(ui, row, 7.0 * z, t.bg, Stroke::new(z, t.border));
        if channel.is_empty() {
            draw::text(ui, row.left() + 8.0 * z, row.top() + 6.0 * z, 16.0 * z, pick(app, "ID do canal (C0123…)", "Channel id (C0123…)"), mono(11.0 * z), t.fg_muted, Align2::LEFT_TOP, None);
        }
        let edit = egui::TextEdit::singleline(&mut channel).id(Id::NULL.with(("bot-channel", &node))).frame(egui::Frame::NONE).font(egui::FontId::monospace(11.0 * z)).text_color(t.fg).desired_width(row.width() - 16.0 * z);
        if ui.put(row.shrink2(Vec2::new(8.0 * z, 6.0 * z)), edit).changed() {
            fields["channel"] = json!(channel.trim());
        }
        y += 38.0 * z;
    }
    }
    // The status and the agent that answers.
    let status = crate::gateway::status_of(&node).filter(|s| !s.is_empty()).unwrap_or_else(|| if platform == "whatsapp" && f["whatsappConsent"] != true { pick(app, "Aguardando você permitir a instalação", "Waiting for you to allow the install").to_owned() } else if saved.is_none() && platform != "whatsapp" { pick(app, "Sem token", "No token").to_owned() } else { pick(app, "Conectando…", "Connecting…").to_owned() });
    let ok = status.starts_with("Conectado");
    ui.painter().circle_filled(Pos2::new(left + 5.0 * z, y + 8.0 * z), 4.0 * z, if ok { t.success } else { t.warning });
    draw::text(ui, left + 16.0 * z, y, 16.0 * z, &status, sans(12.0 * z, 600.0), t.fg, Align2::LEFT_TOP, Some(width - 16.0 * z));
    y += 22.0 * z;
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id).cloned().unwrap_or_default();
    let agent = ws["terminalLinks"].as_array().into_iter().flatten().filter(|l| l["targetId"] == node.as_str())
        .find_map(|l| ws["nodes"].as_array()?.iter().find(|n| n["id"] == l["terminalId"] || n["content"]["terminal"]["id"] == l["terminalId"]).and_then(|n| n["content"]["terminal"]["name"].as_str()).map(str::to_owned));
    line(ui, y, &agent.map_or_else(|| pick(app, "Conecte um terminal a este bot: ele responde as mensagens.", "Link a terminal to this bot: it answers the messages.").to_owned(), |a| format!("{} {a}", pick(app, "Responde:", "Answers:"))), t.fg_muted, 11.5);
    y += 26.0 * z;
    // Who asks and who may talk.
    let mut asking: Vec<Value> = f["asking"].as_array().cloned().unwrap_or_default();
    let mut allowed: Vec<Value> = f["allowed"].as_array().cloned().unwrap_or_default();
    let mut lists_changed = false;
    if !asking.is_empty() {
        draw::text(ui, left, y, 16.0 * z, pick(app, "PEDINDO ACESSO", "ASKING FOR ACCESS"), sans(11.0 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
        y += 20.0 * z;
    }
    let mut decided = None;
    for (i, a) in asking.iter().enumerate() {
        let row = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 26.0 * z));
        y += 30.0 * z;
        draw::text(ui, row.left(), row.top() + 5.0 * z, 16.0 * z, &format!("{} · {}", a["who"].as_str().unwrap_or("?"), a["code"].as_str().unwrap_or("")), sans(12.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(width - 150.0 * z));
        for (j, (label, yes)) in [(pick(app, "Aprovar", "Approve"), true), (pick(app, "Recusar", "Refuse"), false)].into_iter().enumerate() {
            let b = Rect::from_min_size(Pos2::new(row.right() - (2 - j) as f32 * 72.0 * z, row.top()), Vec2::new(66.0 * z, row.height()));
            let hit = ui.interact(b, Id::NULL.with(("bot-decide", &node, i, j)), Sense::click());
            draw::fill(ui, b, 6.0 * z, if yes { t.accent } else { t.fg.gamma_multiply(0.1) });
            draw::text(ui, b.center().x, b.top() + 5.0 * z, 16.0 * z, label, sans(11.5 * z, 600.0), if yes { Color32::WHITE } else { t.fg }, Align2::CENTER_TOP, None);
            if hit.clicked() {
                decided = Some((i, yes));
            }
        }
    }
    if let Some((i, yes)) = decided {
        let a = asking.remove(i);
        if yes {
            allowed.push(json!({ "chat": a["chat"], "who": a["who"] }));
        }
        lists_changed = true;
    }
    draw::text(ui, left, y, 16.0 * z, pick(app, "CONVERSAS PERMITIDAS", "ALLOWED CHATS"), sans(11.0 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
    y += 20.0 * z;
    if allowed.is_empty() {
        line(ui, y, pick(app, "Ninguém ainda: mande uma mensagem ao bot e aprove o código aqui.", "Nobody yet: message the bot and approve its code here."), t.fg_muted, 11.5);
    }
    let mut removed = None;
    for (i, a) in allowed.iter().enumerate() {
        let row = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 22.0 * z));
        y += 24.0 * z;
        if row.bottom() > r.bottom() - 8.0 * z {
            break;
        }
        draw::text(ui, row.left(), row.top() + 3.0 * z, 16.0 * z, a["who"].as_str().unwrap_or("?"), sans(12.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(width - 30.0 * z));
        let x = Rect::from_min_size(Pos2::new(row.right() - 20.0 * z, row.top() + 1.0 * z), Vec2::splat(20.0 * z));
        let hit = ui.interact(x, Id::NULL.with(("bot-remove", &node, i)), Sense::click()).on_hover_text(pick(app, "Remover", "Remove"));
        app.glyphs.paint(ui, "x", x.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.0, if hit.hovered() { t.destructive } else { t.fg_muted });
        if hit.clicked() {
            removed = Some(i);
        }
    }
    if let Some(i) = removed {
        allowed.remove(i);
        lists_changed = true;
    }
    if lists_changed {
        fields["asking"] = json!(asking);
        fields["allowed"] = json!(allowed);
    }
    if fields.as_object().is_some_and(|m| !m.is_empty()) {
        patch(app, card.workspace_id, &node, fields);
    }
}


