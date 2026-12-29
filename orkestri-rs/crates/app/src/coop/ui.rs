//! Coop on screen: Compartilhar, Entrar em um workspace, the part of Settings › Remoto, the mark of a remote workspace,
//! the card that cannot be drawn far from its computer and each person's pointer.
use super::{Coop, get};
use crate::App;
use crate::cards::Card;
use crate::cards::tools::pick;
use crate::draw::{self, sans};
use crate::ui::{Ctl, Flow, Kind, Out};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Vec2};
use ork_coop::guest::Status;
use ork_coop::members::Scope;
use ork_coop::policy::Caps;
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct State {
    /// Computadores, open.
    computers: Option<Computers>,
    share: Option<Share>,
    /// The pictures of remote cards: which bytes each was made of.
    textures: std::collections::HashMap<String, (std::sync::Arc<Vec<u8>>, egui::TextureHandle)>,
    said: Option<(Option<(String, (f32, f32))>, Instant)>,
}
struct Share { workspace: String, name: String, caps: Caps, link: Option<Made> }
/// The box of the computers: the link it shows, the one being pasted and whether it was no link, and whether the
/// computer being paired may open this one's workspaces.
struct Computers { link: Option<Made>, typed: String, wrong: bool, give: bool }
/// A link ready to be handed over: a new one each time a box opens, and once somebody came in by it (BUGS #646).
struct Made { id: String, secret: ork_coop::channel::Secret, copied: Option<Instant>, came: Option<String> }

pub fn ask_computers(app: &mut App) {
    if let Some(c) = get() { c.look(true); }
    app.coop.computers = Some(Computers { link: None, typed: String::new(), wrong: false, give: true });
}
pub fn ask_share(app: &mut App, workspace: &str, name: &str) {
    app.coop.share = Some(Share { workspace: workspace.into(), name: name.into(), caps: Caps::SEE, link: None });
}

/// What a status is called, and whether it is fine.
fn word(app: &App, s: &Status) -> (String, bool) {
    match s {
        Status::Online => (pick(app, "Conectado", "Connected").into(), true),
        Status::Connecting => (pick(app, "Conectando…", "Connecting…").into(), true),
        Status::Offline => (pick(app, "Fora do ar: tentando de novo sozinho. O outro computador precisa estar ligado, com o Orkestri aberto.", "Offline: trying again by itself. The other computer must be on, with Orkestri open.").into(), false),
        Status::Removed => (pick(app, "Sem acesso: o link já foi usado, venceu, ou você foi retirado.", "No access: the link was used, expired, or you were taken out.").into(), false),
        Status::Outdated(who) if who == "host" => (pick(app, "Atualize o Orkestri do outro computador.", "Update Orkestri on the other computer.").into(), false),
        Status::Outdated(_) => (pick(app, "Atualize este Orkestri.", "Update this Orkestri.").into(), false),
    }
}

fn what(app: &App, c: Caps) -> String {
    if c.total { return pick(app, "Controle total", "Full control").into(); }
    if c == Caps::SEE { return pick(app, "Só ver", "See only").into(); }
    let mut out = vec![pick(app, "Ver", "See")];
    for (on, pt, en) in [(c.canvas, "canvas e notas", "canvas and notes"), (c.terminals, "terminais", "terminals"), (c.notebooks, "notebooks", "notebooks"), (c.files, "arquivos", "files"), (c.pages, "portais", "portals")] {
        if on { out.push(pick(app, pt, en)); }
    }
    out.join(", ")
}

/// Once a frame, over everything: the boxes, and what the other computers said.
pub fn frame(app: &mut App, ui: &mut egui::Ui) {
    let Some(c) = get() else { return };
    for (code, detail) in c.notices() {
        let text = match code.as_str() {
            // Nothing will open it any more, so it does not stay in the list of the settings.
            "used" => {
                let host = c.guests().iter().map(|g| g.known()).find(|k| k.key == detail).map(|k| k.host).unwrap_or_default();
                c.forget(&detail);
                format!("{host}: {}", pick(app, "este link já foi usado ou venceu. Cada link entra em um computador só: crie outro para este.", "this link was already used or is too old. Each link lets one computer in: make another for this one."))
            }
            "unreached" => format!("{detail}: {}", pick(app, "não respondeu. Os dois precisam estar na mesma rede (ou com o acesso de fora ligado) e com o Orkestri aberto. Continuo tentando.", "did not answer. Both must be on the same network (or with access from away on) and have Orkestri open. Still trying.")),
            "dropped" => pick(app, "A conexão caiu: a última mudança não foi para o outro computador.", "The connection dropped: the last change did not reach the other computer.").to_owned(),
            "not-sent" => format!("{} {detail}", pick(app, "Não foi para o outro computador (só arquivos de até 20 MB):", "Not sent to the other computer (only files up to 20 MB):")),
            "said" => detail,
            _ if detail.contains("not-allowed") => pick(app, "Você não tem permissão para isso neste workspace.", "You are not allowed to do that in this workspace.").to_owned(),
            _ => format!("{} {detail}", pick(app, "O outro computador recusou:", "The other computer refused:")),
        };
        crate::ui::toast(app, ui, &text);
    }
    // A refusal known here already comes as the store's notice: said in the person's words.
    if app.store.state.notice.as_ref().is_some_and(|n| n.detail.starts_with("coop: ")) {
        let detail = app.store.state.notice.take().map(|n| n.detail).unwrap_or_default();
        let text = match detail.as_str() {
            "coop: offline" => pick(app, "O outro computador está fora do ar: nada muda até ele voltar.", "The other computer is offline: nothing changes until it is back."),
            "coop: not-allowed" => pick(app, "Você não tem permissão para isso neste workspace.", "You are not allowed to do that in this workspace."),
            _ => pick(app, "Isso não funciona em um workspace de outro computador.", "That does not work in a workspace of another computer."),
        };
        crate::ui::toast(app, ui, text);
    }
    paired(app, ui, c);
    computers_box(app, ui, c);
    share_box(app, ui, c);
}

fn sheet(ui: &egui::Ui, app: &App, rect: Rect) {
    let t = app.theme;
    let shadow = egui::epaint::Shadow { offset: [0, 8], blur: 36, spread: 0, color: Color32::from_black_alpha(0x75) };
    ui.painter().add(shadow.as_shape(rect, draw::radius_of(10.0)));
    draw::rounded(ui, rect, 10.0, t.bg, Stroke::new(1.0, t.border_strong));
}

/// A pairing that ended: what came of it, said once, and the workspaces of the other computer opened here.
fn paired(app: &mut App, ui: &egui::Ui, c: &Coop) {
    use ork_coop::near::End;
    let Some(p) = c.host.near.pairing() else { return };
    let Some(end) = p.end else { return };
    c.host.near.clear();
    let text = match end {
        End::Paired(link) => {
            if let Some(link) = &link { c.enter_paired(link); }
            match (link.is_some(), p.give) {
                (true, true) => pick(app, "conectado. Cada um abre os workspaces do outro.", "connected. Each opens the other's workspaces."),
                (true, false) => pick(app, "conectado. Os workspaces dele aparecem na barra lateral.", "connected. Its workspaces show in the sidebar."),
                (false, true) => pick(app, "conectado. Ele abre os workspaces daqui.", "connected. It opens the workspaces of this one."),
                (false, false) => pick(app, "nada foi liberado dos dois lados.", "neither side gave anything."),
            }
        }
        End::Refused => pick(app, "a conexão foi recusada.", "the connection was refused."),
        End::Gone => pick(app, "não deu para conectar. Deixe a tela Computadores aberta nos dois e tente de novo.", "could not connect. Keep the Computers box open on both and try again."),
        End::Outdated => pick(app, "atualize o Orkestri nos dois computadores.", "update Orkestri on both computers."),
    };
    crate::ui::toast(app, ui, &format!("{}: {text}", if p.name.is_empty() { "Orkestri" } else { &p.name }));
}

/// A computer connected to this one, whichever way: what is opened there from here, and who comes in from it.
struct Other { name: String, computer: String, guests: Vec<std::sync::Arc<ork_coop::guest::Guest>>, members: Vec<(String, ork_coop::members::Member)> }
fn others(app: &App, c: &Coop) -> Vec<Other> {
    let mut all: Vec<Other> = vec![];
    for g in c.guests() {
        let k = g.known();
        let computer = k.computer();
        match all.iter_mut().find(|o| o.computer == computer) {
            Some(o) => o.guests.push(g),
            // One not reached yet lists no workspaces: it goes by its own name.
            None => all.push(Other { name: Some(called(app, &computer)).filter(|n| !n.is_empty()).unwrap_or(k.host), computer, guests: vec![g], members: vec![] }),
        }
    }
    for (id, m) in c.host.book().members {
        // An older one does not say which it is: the only computer of that name, if there is one.
        let named = all.iter().filter(|o| o.name == m.name).count() == 1;
        match all.iter_mut().find(|o| if m.computer.is_empty() { named && o.name == m.name } else { o.computer == m.computer }) {
            Some(o) => o.members.push((id, m)),
            None => all.push(Other { name: m.name.clone(), computer: m.computer.clone(), guests: vec![], members: vec![(id, m)] }),
        }
    }
    all
}

/// Own (owner request 2026-12-23, BUGS #647): Computadores. Who opens whose workspaces, the Orkestris on this network, and
/// the link for one that is far. While it is open this computer shows itself on the network.
fn computers_box(app: &mut App, ui: &mut egui::Ui, c: &Coop) {
    let Some(mut s) = app.coop.computers.take() else { return };
    let t = app.theme;
    let id = Id::new("coop-computers");
    let mut done = false;
    let closed = crate::dialog::modal(ui, id, 640.0, crate::dialog::BACKDROP, |ui, rect| {
        sheet(ui, app, rect);
        let (left, inner) = (rect.left() + 17.0, rect.width() - 34.0);
        let mut y = rect.top() + 17.0;
        y += crate::ui::lines(ui, left, y, inner, 19.6, pick(app, "Computadores", "Computers"), sans(14.0, 600.0), t.fg) + 10.0;
        let head = |ui: &egui::Ui, y: &mut f32, text: &str| {
            ui.painter().hline(left..=left + inner, *y, Stroke::new(1.0, t.border));
            draw::text(ui, left, *y + 10.0, 15.4, text, sans(11.0, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
            *y += 32.0;
        };
        if let Some(p) = c.host.near.pairing() {
            y = pairing(app, ui, c, id, left, inner, y, &p, &mut s.give);
        } else {
            y = map(app, ui, c, id, left, inner, y);
            head(ui, &mut y, pick(app, "NA MESMA REDE", "ON THIS NETWORK"));
            y = near(app, ui, c, id, left, inner, y);
            head(ui, &mut y, pick(app, "POR LINK: DÁ CONTROLE TOTAL, SÓ PARA COMPUTADOR SEU", "BY LINK: GIVES FULL CONTROL, ONLY FOR A COMPUTER OF YOURS"));
            y = link_row(app, ui, c, id, left, inner, y, &mut s.link, &Scope::Computer);
            let go = pick(app, "Entrar", "Join");
            let size = crate::ui::button_size(ui, go, Kind::Secondary);
            let field = Rect::from_min_size(Pos2::new(left, y), Vec2::new(inner - size.x - 8.0, 28.1));
            let typed = crate::ui::field(app, ui, id.with("typed"), field, 7.0, 8.0, &mut s.typed, sans(12.0, 400.0), pick(app, "Recebeu um link? Cole aqui", "Got a link? Paste it here"), 4000, false);
            if typed.changed() { s.wrong = false; }
            let enter = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (crate::ui::button(app, ui, id.with("go"), Rect::from_min_size(Pos2::new(field.right() + 8.0, y), size), go, Kind::Secondary, !s.typed.trim().is_empty()).clicked() || enter) && !s.typed.trim().is_empty() {
                s.wrong = !c.enter(&s.typed);
                if !s.wrong { s.typed.clear(); }
            }
            y += 28.1 + 6.0;
            if s.wrong { y += crate::ui::lines(ui, left, y, inner, 16.0, pick(app, "Isso não é um link de coop do Orkestri.", "That is not an Orkestri coop link."), sans(11.5, 400.0), t.destructive) + 4.0; }
            y += 6.0;
        }
        let ok = pick(app, "Fechar", "Close");
        let size = crate::ui::button_size(ui, ok, Kind::Secondary);
        let place = Rect::from_min_size(Pos2::new(rect.right() - 17.0 - size.x, y), size);
        done = crate::ui::button(app, ui, id.with("close"), place, ok, Kind::Secondary, true).clicked();
        y = from_away(app, ui, id, left, place.left() - left - 12.0, y).max(y + size.y);
        y + 17.0 - rect.top()
    });
    if closed || done { c.look(false); drop_link(c, &mut s.link); } else { app.coop.computers = Some(s); }
}

/// Whether what is connected here stays so away from home, and what is missing for it.
fn from_away(app: &App, ui: &egui::Ui, id: Id, left: f32, width: f32, y: f32) -> f32 {
    let t = app.theme;
    let mut x = left;
    let text = match crate::wire::external() {
        Ok(Some(_)) => pick(app, "Continua conectado fora de casa, com este computador ligado.", "Stays connected away from home, with this computer on."),
        Ok(None) => { ui.ctx().request_repaint_after(Duration::from_millis(500)); pick(app, "Preparando o acesso de fora de casa…", "Getting the access from away ready…") }
        Err(_) => {
            let get = pick(app, "Instalar", "Install");
            let size = crate::ui::button_size(ui, get, Kind::Secondary);
            if crate::ui::button(app, ui, id.with("cloudflared"), Rect::from_min_size(Pos2::new(left, y), size), get, Kind::Secondary, true).clicked() { crate::wire::install_cloudflared(); }
            x += size.x + 10.0;
            pick(app, "Para abrir este computador de fora de casa: cloudflared, programa grátis da Cloudflare (50 MB).", "To open this computer away from home: cloudflared, Cloudflare's free program (50 MB).")
        }
    };
    y + 6.0 + crate::ui::lines(ui, x, y + 6.0, width - (x - left), 16.0, text, sans(11.5, 400.0), t.fg_muted)
}

/// The other person has to see the same number: the box of a pairing on its way.
fn pairing(app: &App, ui: &egui::Ui, c: &Coop, id: Id, left: f32, width: f32, mut y: f32, p: &ork_coop::near::Pairing, give: &mut bool) -> f32 {
    let t = app.theme;
    let mid = left + width / 2.0;
    let title = if p.asked { format!("{} {}", p.name, pick(app, "quer se conectar", "wants to connect")) } else { format!("{} {}", pick(app, "Conectando com", "Connecting with"), p.name) };
    draw::text(ui, mid, y + 6.0, 19.6, &title, sans(14.0, 600.0), t.fg, Align2::CENTER_TOP, Some(width));
    y += 40.0;
    if p.code.is_empty() {
        crate::ui::spinner(ui, Pos2::new(mid, y + 22.0), 22.0, t.fg_muted);
        y += 56.0;
    } else {
        draw::text(ui, mid, y, 44.0, &format!("{} {}", &p.code[..3], &p.code[3..]), crate::draw::mono(34.0), t.accent, Align2::CENTER_TOP, None);
        y += 56.0;
        y += crate::ui::lines(ui, left, y, width, 18.2, pick(app, "Confira a tela do outro computador: tem que aparecer este mesmo número. Se for diferente, recuse.", "Look at the other computer's screen: it must show this same number. If it does not, refuse."), sans(12.5, 400.0), t.fg) + 10.0;
        let line = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 24.0));
        crate::ui::native_checkbox(&t, ui, id.with("give"), Pos2::new(left + 2.0, y + 5.0), line, give, p.agreed.is_none());
        draw::text(ui, left + 24.0, y + 3.0, 18.0, &format!("{} {} {}", pick(app, "Deixar", "Let"), p.name, pick(app, "abrir todos os workspaces daqui, com controle total", "open every workspace of this one, with full control")), sans(12.5, 500.0), t.fg, Align2::LEFT_TOP, Some(width - 24.0));
        y += 26.0;
        y += crate::ui::lines(ui, left + 24.0, y, width - 24.0, 16.0, pick(app, "Controle total roda qualquer comando neste computador. Só para um computador seu.", "Full control runs any command on this computer. Only for a computer of yours."), sans(11.5, 400.0), if *give { t.warning } else { t.fg_muted }) + 14.0;
    }
    let (yes, no) = (pick(app, "O número é igual, conectar", "Same number, connect"), pick(app, "Recusar", "Refuse"));
    if p.agreed == Some(true) {
        draw::text(ui, left, y, 18.0, &format!("{} {}…", pick(app, "Agora confirme em", "Now confirm on"), p.name), sans(12.5, 500.0), t.fg_muted, Align2::LEFT_TOP, Some(width));
    } else {
        let (a, b) = (crate::ui::button_size(ui, yes, Kind::Primary), crate::ui::button_size(ui, no, Kind::Danger));
        if crate::ui::button(app, ui, id.with("yes"), Rect::from_min_size(Pos2::new(left, y + 1.0), a), yes, Kind::Primary, !p.code.is_empty()).clicked() { c.host.near.answer(true, *give); }
        if crate::ui::button(app, ui, id.with("no"), Rect::from_min_size(Pos2::new(left + a.x + 8.0, y), b), no, Kind::Danger, true).clicked() { c.host.near.answer(false, false); }
    }
    y + 42.0
}

/// The Orkestris that have this box open on the same network.
fn near(app: &mut App, ui: &egui::Ui, c: &Coop, id: Id, left: f32, width: f32, mut y: f32) -> f32 {
    let t = app.theme;
    let seen = c.seen();
    let guests: Vec<(String, Status)> = c.guests().iter().map(|g| (g.known().computer(), g.status())).collect();
    for s in seen.iter().take(6) {
        crate::ui::glyph(app, ui, "monitor", Pos2::new(left, y + 6.0), 16.0, t.accent);
        let is = |on: &dyn Fn(&Status) -> bool| guests.iter().any(|(of, now)| *of == s.computer && on(now));
        let joined = is(&|now| *now == Status::Online);
        // One known from before comes back by itself (BUGS #659): the button is only for pairing it anew.
        let coming = !joined && is(&|now| matches!(now, Status::Offline | Status::Connecting));
        let state = if joined { pick(app, " · conectado", " · connected") } else if coming { pick(app, " · reconectando…", " · connecting again…") } else { "" };
        draw::text(ui, left + 26.0, y + 5.0, 18.0, &format!("{}{state}", s.name), sans(12.5, 500.0), t.fg, Align2::LEFT_TOP, Some(width - 160.0));
        let known = joined || coming;
        let label = if known { pick(app, "Conectar de novo", "Connect again") } else { pick(app, "Conectar", "Connect") };
        let kind = if known { Kind::Secondary } else { Kind::Primary };
        let size = crate::ui::button_size(ui, label, kind);
        if crate::ui::button(app, ui, id.with(("near", &s.address)), Rect::from_min_size(Pos2::new(left + width - size.x, y), size), label, kind, true).clicked() { c.host.pair(&s.address, &s.name); }
        y += 34.0;
    }
    if seen.is_empty() {
        crate::ui::spinner(ui, Pos2::new(left + 8.0, y + 8.0), 14.0, t.fg_muted);
        y += crate::ui::lines(ui, left + 26.0, y, width - 26.0, 16.0, pick(app, "Procurando. Abra esta mesma tela no outro computador para ele aparecer aqui.", "Looking. Open this same box on the other computer for it to show here."), sans(12.0, 400.0), t.fg_muted) + 6.0;
    }
    y + 10.0
}

/// This computer, and a line to each of the others: from here to there what is opened there, from there to here who comes
/// in; lit while connected.
fn map(app: &mut App, ui: &mut egui::Ui, c: &Coop, id: Id, left: f32, width: f32, y: f32) -> f32 {
    const LINE: f32 = 40.0;
    let t = app.theme;
    let all = others(app, c);
    if all.is_empty() {
        return y + crate::ui::lines(ui, left, y, width, 18.2, pick(app, "Nenhum computador conectado a este ainda.", "No computer connected to this one yet."), sans(12.5, 400.0), t.fg_muted) + 14.0;
    }
    let present = c.host.present();
    let linked = |o: &Other| { let me = c.name(); let mut l: Vec<String> = o.guests.iter().flat_map(|g| g.linked()).filter(|n| *n != me).collect(); l.sort(); l.dedup(); l };
    let high = |o: &Other| 38.0 + LINE * (o.guests.len() + o.members.len()) as f32 + if linked(o).is_empty() { 0.0 } else { 20.0 };
    let total: f32 = all.iter().map(|o| high(o) + 10.0).sum();
    let shown = total.min((ui.ctx().content_rect().height() - 430.0).max(130.0));
    let area = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, shown));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.set_clip_rect(area.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().id_salt(id.with("map")).auto_shrink([false, false]).show(&mut child, |ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(width, total), Sense::hover());
        let own = Rect::from_center_size(Pos2::new(r.left() + 62.0, r.top() + (total - 10.0) / 2.0), Vec2::new(122.0, 72.0));
        draw::rounded(ui, own, 9.0, t.bg_elevated, Stroke::new(1.0, t.accent));
        crate::ui::glyph(app, ui, "monitor", Pos2::new(own.center().x - 9.0, own.top() + 11.0), 18.0, t.accent);
        draw::text(ui, own.center().x, own.top() + 34.0, 16.0, pick(app, "Este PC", "This PC"), sans(12.0, 600.0), t.fg, Align2::CENTER_TOP, None);
        draw::text(ui, own.center().x, own.top() + 50.0, 14.0, &c.name(), sans(10.0, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(own.width() - 10.0));
        let mut top = r.top();
        for o in &all {
            let card = Rect::from_min_max(Pos2::new(own.right() + 74.0, top), Pos2::new(r.right() - 8.0, top + high(o)));
            top = card.bottom() + 10.0;
            let on = o.guests.iter().any(|g| g.status() == Status::Online) || o.members.iter().any(|(m, _)| present.iter().any(|p| p.member == *m));
            draw::rounded(ui, card, 9.0, t.bg_elevated, Stroke::new(1.0, if on { t.border_strong } else { t.border }));
            crate::ui::glyph(app, ui, "monitor", Pos2::new(card.left() + 11.0, card.top() + 11.0), 15.0, if on { t.accent } else { t.fg_muted });
            draw::text(ui, card.left() + 34.0, card.top() + 10.0, 17.0, &o.name, sans(13.0, 600.0), t.fg, Align2::LEFT_TOP, Some(card.width() - 44.0));
            let mut y = card.top() + 34.0;
            // One line of the card and its line to this computer: `out` from here to there.
            let mut line = |app: &App, ui: &egui::Ui, key: &str, out: bool, on: bool, first: &str, second: &str, button: &str| {
                let ink = if on { t.success } else { t.fg_muted.gamma_multiply(0.45) };
                let at = Pos2::new(card.left(), y + LINE / 2.0 - 2.0);
                let from = Pos2::new(own.right(), own.center().y + if out { -8.0 } else { 8.0 });
                let bend = Vec2::new(36.0, 0.0);
                ui.painter().add(egui::epaint::CubicBezierShape::from_points_stroke([from, from + bend, at - bend, at], false, Color32::TRANSPARENT, Stroke::new(if on { 2.0 } else { 1.25 }, ink)));
                let (tip, way) = if out { (at, -1.0) } else { (from, 1.0) };
                ui.painter().add(egui::Shape::convex_polygon(vec![tip, tip + Vec2::new(7.0 * way, -4.0), tip + Vec2::new(7.0 * way, 4.0)], ink, Stroke::NONE));
                let size = crate::ui::button_size(ui, button, Kind::Secondary);
                let room = Some(card.width() - size.x - 36.0);
                ui.painter().circle_filled(Pos2::new(card.left() + 15.0, y + 9.0), 3.5, ink);
                draw::text(ui, card.left() + 26.0, y, 17.0, first, sans(12.0, 500.0), t.fg, Align2::LEFT_TOP, room);
                draw::text(ui, card.left() + 26.0, y + 16.0, 15.0, second, sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, room);
                let place = Rect::from_min_size(Pos2::new(card.right() - 8.0 - size.x, y + 2.0), size);
                y += LINE;
                crate::ui::button(app, ui, id.with(("line", key)), place, button, Kind::Secondary, true).clicked()
            };
            for g in &o.guests {
                let (status, _) = word(app, &g.status());
                let names: Vec<String> = g.workspaces().iter().filter_map(|w| w["name"].as_str().map(str::to_owned)).collect();
                let second = if g.status() == Status::Online && !names.is_empty() { names.join(", ") } else { status };
                let key = g.known().key;
                if line(app, ui, &key, true, g.status() == Status::Online, pick(app, "Você abre os workspaces dele", "You open its workspaces"), &second, pick(app, "Esquecer", "Forget")) { c.forget(&key); }
            }
            for (key, m) in &o.members {
                let named = |w: &str| app.store.state.workspaces.iter().find(|x| x["id"] == w).and_then(|x| x["name"].as_str()).unwrap_or("?").to_owned();
                let here = present.iter().find(|p| p.member == *key);
                let what = match &m.scope {
                    Scope::Computer => pick(app, "Todos, controle total", "All of them, full control").to_owned(),
                    Scope::Workspaces(list) => list.iter().map(|(w, caps)| format!("{}: {}", named(w), what(app, *caps))).collect::<Vec<_>>().join(" · "),
                };
                let now = match here {
                    Some(p) if !p.workspaces.is_empty() => format!(" · {} {}", pick(app, "agora em", "now in"), p.workspaces.iter().map(|w| named(w)).collect::<Vec<_>>().join(", ")),
                    Some(_) => String::new(),
                    None => format!(" · {}", pick(app, "fora do ar", "offline")),
                };
                if line(app, ui, key, false, here.is_some(), pick(app, "Ele abre os seus", "It opens yours"), &format!("{what}{now}"), pick(app, "Desconectar", "Disconnect")) { c.host.remove(key); }
            }
            let more = linked(o);
            if !more.is_empty() { draw::text(ui, card.left() + 26.0, card.bottom() - 23.0, 15.0, &format!("{} {}", pick(app, "Também ligado a", "Also connected to"), more.join(", ")), sans(11.0, 400.0), t.accent, Align2::LEFT_TOP, Some(card.width() - 36.0)); }
        }
    });
    y + shown + 8.0
}

/// The rows of permissions: three presets, and the five of Escolher. True when something changed.
fn permissions(app: &App, ui: &egui::Ui, id: Id, left: f32, width: f32, y: &mut f32, caps: &mut Caps) -> bool {
    let t = app.theme;
    let before = *caps;
    let chosen = if caps.total { 2 } else if *caps == Caps::SEE { 0 } else { 1 };
    let presets = [pick(app, "Só ver", "Only see"), pick(app, "Escolher", "Choose"), pick(app, "Controle total", "Full control")];
    let w = width / 3.0;
    for (i, label) in presets.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(left + i as f32 * w, *y), Vec2::new(w - 4.0, 28.0));
        let hit = ui.interact(r, id.with(("preset", i)), Sense::click());
        draw::rounded(ui, r, 7.0, if i == chosen { t.accent.gamma_multiply(0.18) } else if hit.hovered() { t.bg_hover } else { t.bg_elevated }, Stroke::new(1.0, if i == chosen { t.accent } else { t.border }));
        draw::text(ui, r.center().x, r.center().y - 8.0, 16.0, label, sans(12.0, 500.0), t.fg, Align2::CENTER_TOP, None);
        if hit.clicked() { *caps = match i { 0 => Caps::SEE, 1 => Caps { canvas: true, ..Caps::SEE }, _ => Caps::TOTAL }; }
    }
    *y += 28.0 + 10.0;
    if !caps.total && *caps != Caps::SEE {
        for (i, (on, pt, en)) in [(&mut caps.canvas, "Canvas e notas", "Canvas and notes"), (&mut caps.terminals, "Terminais: digitar, abrir e fechar", "Terminals: type, open and close"),
            (&mut caps.notebooks, "Notebooks: editar e rodar células", "Notebooks: edit and run cells"), (&mut caps.files, "Arquivos da pasta do workspace", "Files of the workspace's folder"),
            (&mut caps.pages, "Portais: ver e usar as páginas", "Portals: see and use the pages")].into_iter().enumerate() {
            let line = Rect::from_min_size(Pos2::new(left, *y), Vec2::new(width, 24.0));
            crate::ui::native_checkbox(&t, ui, id.with(("cap", i)), Pos2::new(left + 2.0, *y + 5.0), line, on, true);
            draw::text(ui, left + 24.0, *y + 3.0, 18.0, pick(app, pt, en), sans(12.5, 400.0), t.fg, Align2::LEFT_TOP, None);
            *y += 24.0;
        }
        *y += 4.0;
    }
    let text = if caps.runs_commands() {
        pick(app, "Cuidado: quem tem isso consegue rodar qualquer comando neste computador inteiro, não só neste workspace. Dê só a quem você confiaria o PC.", "Careful: who has this can run any command on this whole computer, not only in this workspace. Give it only to someone you would trust with the PC.")
    } else if caps.pages {
        pick(app, "Cuidado: a pessoa usa os portais deste workspace com as suas contas, já logadas neste computador.", "Careful: the person uses this workspace's portals with your accounts, signed in on this computer.")
    } else {
        pick(app, "A pessoa vê o canvas e a tela dos terminais, inclusive alguma senha ou chave que apareça nela.", "The person sees the canvas and the terminals' screens, including any password or key shown there.")
    };
    *y += crate::ui::lines(ui, left, *y, width, 16.0, text, sans(11.5, 400.0), if caps.runs_commands() || caps.pages { t.warning } else { t.fg_muted }) + 12.0;
    *caps != before
}

fn share_box(app: &mut App, ui: &mut egui::Ui, c: &Coop) {
    let Some(mut s) = app.coop.share.take() else { return };
    let t = app.theme;
    let id = Id::new("coop-share");
    let mut done = false;
    let (book, present) = (c.host.book(), c.host.present());
    let closed = crate::dialog::modal(ui, id, 500.0, crate::dialog::BACKDROP, |ui, rect| {
        sheet(ui, app, rect);
        let (left, inner) = (rect.left() + 17.0, rect.width() - 34.0);
        let mut y = rect.top() + 17.0;
        y += crate::ui::lines(ui, left, y, inner, 19.6, &format!("{} {}", pick(app, "Compartilhar", "Share"), s.name), sans(14.0, 600.0), t.fg) + 10.0;
        if permissions(app, ui, id, left, inner, &mut y, &mut s.caps) { drop_link(c, &mut s.link); }
        y = link_row(app, ui, c, id, left, inner, y, &mut s.link, &Scope::Workspaces([(s.workspace.clone(), s.caps)].into())) + 6.0;
        // Who may come in already, each with what it may do and its way out.
        for (key, m) in &book.members {
            let Some(caps) = m.caps(&s.workspace) else { continue };
            let on = present.iter().any(|p| p.member == *key);
            ui.painter().hline(left..=left + inner, y, Stroke::new(1.0, t.border));
            y += 8.0;
            ui.painter().circle_filled(Pos2::new(left + 5.0, y + 11.0), 4.0, if on { t.success } else { t.fg_muted.gamma_multiply(0.5) });
            draw::text(ui, left + 18.0, y, 18.0, &m.name, sans(12.5, 500.0), t.fg, Align2::LEFT_TOP, Some(inner - 180.0));
            let own = m.scope == Scope::Computer;
            let note = if own { pick(app, "Seu outro PC: controle total", "Your other PC: full control").to_owned() } else { what(app, caps) };
            draw::text(ui, left + 18.0, y + 17.0, 15.0, &note, sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(inner - 180.0));
            if !own {
                let out = pick(app, "Desconectar", "Disconnect");
                let size = crate::ui::button_size(ui, out, Kind::Danger);
                let r = Rect::from_min_size(Pos2::new(left + inner - size.x, y + 3.0), size);
                if crate::ui::button(app, ui, id.with(("out", key)), r, out, Kind::Danger, true).clicked() {
                    // Out of this workspace; out of all when it had no other.
                    let others = matches!(&m.scope, Scope::Workspaces(l) if l.len() > 1);
                    if others { c.host.permit(key, &s.workspace, None); } else { c.host.remove(key); }
                }
                if caps != s.caps {
                    let give = pick(app, "Dar a permissão acima", "Give the permission above");
                    let size = crate::ui::button_size(ui, give, Kind::Secondary);
                    if crate::ui::button(app, ui, id.with(("give", key)), Rect::from_min_size(Pos2::new(r.left() - 8.0 - size.x, y + 3.0), size), give, Kind::Secondary, true).clicked() {
                        c.host.permit(key, &s.workspace, Some(s.caps));
                    }
                }
            }
            y += 42.0;
        }
        let ok = pick(app, "Fechar", "Close");
        let size = crate::ui::button_size(ui, ok, Kind::Secondary);
        done = crate::ui::button(app, ui, id.with("close"), Rect::from_min_size(Pos2::new(rect.right() - 17.0 - size.x, y), size), ok, Kind::Secondary, true).clicked();
        y + size.y + 17.0 - rect.top()
    });
    if !closed && !done { app.coop.share = Some(s); } else { drop_link(c, &mut s.link); }
}

/// `link` on the clipboard; an app under inspection (off the screens) leaves the person's clipboard alone.
fn copy(ui: &egui::Ui, link: &str) {
    if std::env::var_os("ORK_OFFSCREEN").is_none() { ui.ctx().copy_text(link.to_owned()); }
}

/// The link of a box: made when there is none, and again once somebody came in by it. Its buttons and what it is good
/// for; the next y.
fn link_row(app: &App, ui: &egui::Ui, c: &Coop, id: Id, left: f32, width: f32, mut y: f32, made: &mut Option<Made>, scope: &Scope) -> f32 {
    let t = app.theme;
    let book = c.host.book();
    let new = |came: Option<String>| { let (id, secret) = c.invite(scope.clone()); Some(Made { id, secret, copied: None, came }) };
    if !made.as_ref().is_some_and(|m| book.waits(&m.id, ork_coop::now_ms())) {
        let came = made.is_some().then(|| book.members.values().max_by_key(|m| m.since).map(|m| m.name.clone())).flatten();
        *made = new(came);
    }
    let Some(m) = made else { return y };
    let just = m.copied.is_some_and(|at| at.elapsed() < Duration::from_millis(1800));
    if just { ui.ctx().request_repaint_after(Duration::from_millis(200)); }
    let (give, again) = (pick(app, "Copiar link", "Copy link"), pick(app, "Gerar outro", "Make another"));
    let (a, b) = (crate::ui::button_size(ui, give, Kind::Primary), crate::ui::button_size(ui, again, Kind::Secondary));
    let field = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width - a.x - b.x - 16.0, 28.1));
    draw::rounded(ui, field, 7.0, t.bg_elevated, Stroke::new(1.0, if just { t.success } else { t.border }));
    // Every link starts and ends alike: what is shown is what tells one from another.
    let (text, ink) = if just { (pick(app, "Copiado", "Copied").to_owned(), t.success) } else { (format!("orkestri://coop/…{}", &m.id[m.id.len().saturating_sub(6)..]), t.fg_muted) };
    draw::text(ui, field.left() + 8.0, field.center().y - 8.0, 16.0, &text, crate::draw::mono(11.0), ink, Align2::LEFT_TOP, Some(field.width() - 16.0));
    if crate::ui::button(app, ui, id.with("copy"), Rect::from_min_size(Pos2::new(field.right() + 8.0, y + 1.0), a), give, Kind::Primary, true).clicked() {
        copy(ui, &c.link(&m.id, m.secret));
        m.copied = Some(Instant::now());
    }
    if crate::ui::button(app, ui, id.with("again"), Rect::from_min_size(Pos2::new(field.right() + a.x + 16.0, y), b), again, Kind::Secondary, true).clicked() {
        drop_link(c, made);
        *made = new(None);
        ui.ctx().request_repaint();
        return y + 28.1 + 40.0;
    }
    y += 28.1 + 6.0;
    let line = if let Some(why) = crate::wire::start_error() {
        return y + crate::ui::lines(ui, left, y, width, 16.0, &format!("{} ({why})", pick(app, "Ninguém consegue entrar: o Orkestri não abriu a porta neste computador. Reinicie o computador.", "Nobody can come in: Orkestri could not open its port on this computer. Restart it.")), sans(11.5, 400.0), t.destructive) + 8.0;
    } else if let Some(name) = &m.came {
        format!("{name} {}", pick(app, "entrou pelo link anterior. Este já é outro, para o próximo computador.", "came in by the link before. This is another, for the next computer."))
    } else { pick(app, "Link novo: vale 24 horas e entra em um computador só. Este computador precisa ficar ligado, com o Orkestri aberto.", "A new link: good for 24 hours, for one computer. This one must stay on, with Orkestri open.").to_owned() };
    y + crate::ui::lines(ui, left, y, width, 16.0, &line, sans(11.5, 400.0), t.fg_muted) + 8.0
}
/// Lets a link go: one nobody was given opens nothing from then on.
fn drop_link(c: &Coop, made: &mut Option<Made>) { if let Some(m) = made.take().filter(|m| m.copied.is_none()) { c.host.revoke(&m.id); } }

/// Settings › Remoto: Coop, under Wire. All of it is in the Computers box.
pub fn settings(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let Some(c) = get() else { return };
    crate::ui::section(app, ui, f, Some("Coop"));
    let there = c.guests().iter().filter(|g| g.status() == Status::Online).count();
    let hint = format!("{} {there} · {} {}", pick(app, "Conectar computadores, ver quem abre os workspaces de quem e tirar o acesso. Abertos daqui agora:", "Connect computers, see who opens whose workspaces and take access away. Opened from here now:"), pick(app, "abrindo este:", "opening this one:"), c.host.present().len());
    let button = vec![Ctl::Button { text: pick(app, "Abrir", "Open"), disabled: false }];
    if matches!(crate::ui::row(app, ui, f, pick(app, "Computadores", "Computers"), Some(&hint), false, button).last(), Some(Out::Click)) { ask_computers(app); }
}

/// Own (BUGS #638): the row of a computer this one is connected to, over its workspaces in the sidebar; a press folds
/// them away and back, kept in the preference `coopFolded`. Answers where it ends and whether they show.
// ponytail: a computer is known by its name; two of the same name share a row.
pub fn computer_row(app: &mut App, ui: &egui::Ui, left: f32, width: f32, y: f32, id: &str, count: usize) -> (f32, bool) {
    let host = &called(app, id);
    let t = app.theme;
    let folded: Vec<Value> = app.store.state.preferences["coopFolded"].as_array().cloned().unwrap_or_default();
    let open = !folded.iter().any(|h| h == id);
    let online = app.store.state.workspaces.iter().any(|w| super::computer(w) == Some(id) && w["coop"]["online"] == true);
    let row = Rect::from_min_size(Pos2::new(left, y + 3.25), Vec2::new(width, 26.0));
    let tip = if online { pick(app, "Conectado", "Connected") } else { pick(app, "Fora do ar, reconectando…", "Offline, reconnecting…") };
    let r = ui.interact(row, Id::new(("coop-computer", id)), Sense::click()).on_hover_text(tip);
    if r.hovered() { draw::fill(ui, row, 6.125, t.sidebar_hover); }
    let mid = row.center().y;
    app.glyphs.paint(ui, if open { "chevron-down" } else { "chevron-right" }, Pos2::new(row.left() + 8.0, mid - 4.875), 9.75, 2.0, t.fg_muted);
    app.glyphs.paint(ui, "monitor", Pos2::new(row.left() + 24.5, mid - 6.5), 13.0, 2.0, if online { t.accent } else { t.fg_muted.gamma_multiply(0.6) });
    let mut right = row.right() - 8.0;
    if !open { right -= draw::text(ui, right, mid - 7.0, 14.0, &count.to_string(), sans(10.0, 500.0), t.fg_muted, Align2::RIGHT_TOP, None) + 6.5; }
    let name = row.left() + 24.5 + 13.0 + 6.5;
    draw::text(ui, name, mid - 7.7, 15.4, host, sans(12.0, 600.0), if online { t.sidebar_fg } else { t.fg_muted }, Align2::LEFT_TOP, Some((right - name).max(0.0)));
    if r.secondary_clicked() && let Some(at) = r.interact_pointer_pos() { crate::shell::computer_menu(app, at, id, host); }
    if r.clicked() {
        let mut next: Vec<Value> = folded.into_iter().filter(|h| h != id).collect();
        if open { next.push(id.into()); }
        let _ = app.store.set_preferences(serde_json::json!({ "coopFolded": next }));
    }
    (row.bottom(), open)
}

/// What computer `id` is called here.
fn called(app: &App, id: &str) -> String { super::called(&app.store.state.preferences["coopNames"], &app.store.state.workspaces, id) }

/// The mark of a remote workspace at the right of its row: the computer it runs on. How much room it took.
pub fn row_mark(app: &mut App, ui: &egui::Ui, w: &Value, right: f32, mid: f32) -> f32 {
    let Some(host) = super::computer(w).map(|id| called(app, id)) else { return 0.0 };
    let t = app.theme;
    let online = w["coop"]["online"] == true;
    let r = Rect::from_center_size(Pos2::new(right - 7.0, mid), Vec2::splat(14.0));
    let tip = if online { format!("{} {host}", pick(app, "Roda em", "Runs on")) } else { format!("{host}: {}", pick(app, "fora do ar, reconectando…", "offline, reconnecting…")) };
    ui.interact(r, Id::new(("coop-mark", w["id"].as_str())), Sense::hover()).on_hover_text(tip);
    app.glyphs.paint(ui, "monitor", r.min + Vec2::splat(1.0), 12.0, 2.0, if online { t.accent } else { t.fg_muted.gamma_multiply(0.6) });
    14.0 + 6.5
}

/// A card of a remote workspace that only its own computer can show. True: it was drawn here.
pub fn card(app: &mut App, ui: &mut egui::Ui, card: &Card) -> bool {
    let kind = card.node["content"]["kind"].as_str().unwrap_or_default();
    if !card.workspace_id.starts_with("coop-") { return false; }
    let w = app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id);
    // Who may not see the files gets the placeholder in place of a tree that answers no.
    let files = w.is_some_and(|w| w["coop"]["caps"]["total"] == true || w["coop"]["caps"]["files"] == true);
    if ork_coop::policy::DRAWN.contains(&kind) && (kind != "fileTree" || files) { return false; }
    let host = w.and_then(super::computer).map(|id| called(app, id)).unwrap_or_default();
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    draw::rounded(ui, r, 8.125 * z, t.bg, Stroke::new(z, t.border));
    if pictured(app, ui, card, kind) { return true; }
    let name = card.node["content"][kind]["name"].as_str().filter(|n| !n.is_empty()).map_or_else(|| if kind == "fileTree" { pick(app, "Arquivos", "Files") } else { crate::cards::kind_word(kind) }.to_owned(), str::to_owned);
    let (c, top) = (r.center().x, r.center().y - 30.0 * z);
    crate::ui::glyph(app, ui, "monitor", Pos2::new(c - 9.0 * z, top), 18.0 * z, t.fg_muted);
    let wide = Some((r.width() - 16.0 * z).max(0.0));
    draw::text(ui, c, top + 26.0 * z, 18.2 * z, &name, sans(13.0 * z, 500.0), t.fg, Align2::CENTER_TOP, wide);
    let line = match kind {
        "portal" if !pages(app, card.workspace_id) => pick(app, "Portal não liberado: peça a permissão Portais", "Portal not shared: ask for the Portals permission").to_owned(),
        "portal" => format!("{} {host}…", pick(app, "Abrindo a página em", "Opening the page on")),
        _ => format!("{} {host}", pick(app, "Aberto no computador", "Open on the computer")),
    };
    draw::text(ui, c, top + 46.0 * z, 15.4 * z, &line, sans(11.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, wide);
    true
}

/// Whether the pages of remote workspace `id` are shown to this person.
fn pages(app: &App, id: &str) -> bool {
    app.store.state.workspaces.iter().find(|w| w["id"] == id).is_some_and(|w| w["coop"]["caps"]["total"] == true || w["coop"]["caps"]["pages"] == true)
}

/// The texture of picture `name` of a remote workspace, made again when another came.
fn texture(app: &mut App, ctx: &egui::Context, workspace: &str, name: &str, every: Option<Duration>) -> Option<egui::TextureHandle> {
    let bytes = super::of(workspace)?.picture(workspace, name, every)?;
    if app.coop.textures.get(name).is_none_or(|(was, _)| !std::sync::Arc::ptr_eq(was, &bytes)) {
        let image = image::load_from_memory(&bytes).ok()?;
        let image = if image.width().max(image.height()) > 4096 { image.thumbnail(4096, 4096) } else { image }.to_rgba8();
        let pixels = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw());
        app.coop.textures.insert(name.to_owned(), (bytes, ctx.load_texture(format!("coop:{name}"), pixels, egui::TextureOptions::LINEAR)));
    }
    app.coop.textures.get(name).map(|(_, t)| t.clone())
}

/// A file's picture, an album's, or a page as it is now on its computer, which takes presses, the wheel and keys (only
/// with its permission: without it no picture comes). True when there was one to draw.
fn pictured(app: &mut App, ui: &mut egui::Ui, card: &Card, kind: &str) -> bool {
    let (ws, id) = (card.workspace_id.to_owned(), card.node["id"].as_str().unwrap_or_default().to_owned());
    let inner = card.rect.shrink(card.zoom);
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    let fit = |size: Vec2, within: Rect| { let s = (within.width() / size.x).min(within.height() / size.y); Rect::from_center_size(within.center(), size * s) };
    match kind {
        "file" => {
            let Some(t) = texture(app, ui.ctx(), &ws, &id, None) else { return false };
            ui.painter().image(t.id(), fit(t.size_vec2(), inner), whole, Color32::WHITE);
            true
        }
        "album" => {
            let count = card.node["content"]["album"]["count"].as_u64().unwrap_or(0).min(9) as usize;
            let columns = (count as f32).sqrt().ceil().max(1.0) as usize;
            let cell = Vec2::new(inner.width() / columns as f32, inner.height() / count.div_ceil(columns).max(1) as f32);
            let mut any = false;
            for i in 0..count {
                let Some(t) = texture(app, ui.ctx(), &ws, &format!("{id}/{i}"), None) else { continue };
                let place = Rect::from_min_size(inner.min + Vec2::new((i % columns) as f32 * cell.x, (i / columns) as f32 * cell.y), cell).shrink(3.0 * card.zoom);
                ui.painter().image(t.id(), fit(t.size_vec2(), place), whole, Color32::WHITE);
                any = true;
            }
            any
        }
        "portal" => {
            if !pages(app, &ws) { return false; }
            let name = card.node["content"]["portal"]["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(pick(app, "Portal", "Portal")).to_owned();
            if card.node["content"]["portal"]["isUnloaded"] == true {
                let t = app.theme;
                if crate::rest::screen(app, ui, inner, card.zoom, Some(t.bg), Some(&name), pick(app, "Acordar", "Wake"), Id::new(("coop-rest", id.as_str())))
                    && let Some(host) = super::of(&ws) { host.act(&ws, &id, serde_json::json!({ "wake": true })); }
                return true;
            }
            let every = Duration::from_millis(350);
            ui.ctx().request_repaint_after(every);
            let Some(t) = texture(app, ui.ctx(), &ws, &id, Some(every)) else { return false };
            // The page at the foot of its card, as there; its name in the room over it (what drags the card).
            let size = t.size_vec2();
            let scale = (inner.width() / size.x).min((inner.height() - 24.0 * card.zoom).max(1.0) / size.y);
            let page = Rect::from_min_size(Pos2::new(inner.center().x - size.x * scale / 2.0, inner.bottom() - size.y * scale), size * scale);
            ui.painter().image(t.id(), page, whole, Color32::WHITE);
            let (z, colors, mid) = (card.zoom, app.theme, (inner.top() + page.top()) / 2.0);
            app.glyphs.paint(ui, "globe", Pos2::new(inner.left() + 9.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, colors.fg_muted);
            draw::text(ui, inner.left() + 30.0 * z, mid - 9.0 * z, 18.0 * z, &name, sans(12.5 * z, 600.0), colors.fg, Align2::LEFT_TOP, Some((inner.width() - 40.0 * z).max(0.0)));
            page_input(ui, card, &ws, &id, page);
            true
        }
        _ => false,
    }
}

/// What is done on the picture of a page, sent to the page: where the pointer is counts from 0 to 1 each way.
fn page_input(ui: &mut egui::Ui, card: &Card, ws: &str, id: &str, page: Rect) {
    let Some(host) = super::of(ws) else { return };
    let focus = Id::new(("coop-page", id));
    // A click on the page of a card not selected yet is the page's too, and it takes the keyboard: a paste after it is
    // the page's, not a note on the canvas (BUGS #634).
    let down = focus.with("down");
    // Its edge still drags the card: only the page itself takes the pointer, of the selected card.
    if !card.selected { return; }
    let hit = ui.interact(page, focus, Sense::click_and_drag());
    let at = |p: Pos2| (((p.x - page.left()) / page.width()).clamp(0.0, 1.0), ((p.y - page.top()) / page.height()).clamp(0.0, 1.0));
    let mouse = |kind: &str, p: Pos2, d: Vec2| { let (x, y) = at(p); host.act(ws, id, serde_json::json!({ "mouse": [kind, x, y, d.x, d.y] })); };
    let pointer = ui.input(|i| i.pointer.interact_pos());
    if let Some(p) = pointer.filter(|p| page.contains(*p) && hit.contains_pointer()) {
        let (pressed, released, wheel) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.smooth_scroll_delta));
        if pressed { ui.memory_mut(|m| m.request_focus(focus)); mouse("down", p, Vec2::ZERO); }
        if pressed { ui.data_mut(|d| d.insert_temp(down, true)); }
        if released {
            let held = ui.data_mut(|d| d.remove_temp::<bool>(down)).unwrap_or(false);
            if !held && ui.input(|i| i.pointer.primary_clicked()) { ui.memory_mut(|m| m.request_focus(focus)); mouse("down", p, Vec2::ZERO); }
            mouse("up", p, Vec2::ZERO);
        }
        if wheel != Vec2::ZERO { mouse("wheel", p, -wheel); }
        let last = Id::new("coop-page-moved");
        let now = ui.input(|i| i.time);
        if ui.input(|i| i.pointer.is_moving()) && now - ui.data(|d| d.get_temp::<f64>(last)).unwrap_or(0.0) > 0.08 {
            ui.data_mut(|d| d.insert_temp(last, now));
            mouse("move", p, Vec2::ZERO);
        }
    }
    if ui.memory(|m| m.has_focus(focus)) {
        ui.memory_mut(|m| m.set_focus_lock_filter(focus, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false }));
        for e in ui.input(|i| i.events.clone()) {
            match e {
                egui::Event::Text(text) | egui::Event::Paste(text) => host.act(ws, id, serde_json::json!({ "text": text })),
                egui::Event::Copy | egui::Event::Cut => super::copy(ui.ctx(), ws, id, e == egui::Event::Cut),
                egui::Event::Key { key: key @ (egui::Key::A | egui::Key::Z | egui::Key::Y), pressed: true, modifiers, .. } if modifiers.command && !modifiers.alt =>
                    host.act(ws, id, serde_json::json!({ "key": format!("ctrl+{}", key.name().to_lowercase()) })),
                egui::Event::Key { key, pressed: true, modifiers, .. } if matches!(key, egui::Key::Enter | egui::Key::Tab | egui::Key::Backspace | egui::Key::Delete | egui::Key::ArrowUp | egui::Key::ArrowDown | egui::Key::ArrowLeft | egui::Key::ArrowRight | egui::Key::Home | egui::Key::End | egui::Key::PageUp | egui::Key::PageDown) =>
                    host.act(ws, id, serde_json::json!({ "key": format!("{}{}{key:?}", if modifiers.command { "ctrl+" } else { "" }, if modifiers.shift { "shift+" } else { "" }) })),
                _ => {}
            }
        }
    }
}

/// While the other computer is away, its workspace is veiled, as it was last seen, and says so.
fn away(app: &App, ui: &egui::Ui, rect: Rect, g: &ork_coop::guest::Guest) {
    let status = g.status();
    if status == Status::Online { return; }
    let t = app.theme;
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, t.canvas_bg.gamma_multiply(0.55));
    let k = g.known();
    let host = Some(called(app, &k.computer())).filter(|n| !n.is_empty()).unwrap_or(k.host);
    let (title, line) = match &status {
        Status::Offline | Status::Connecting => (format!("{host} {}", pick(app, "está fora do ar", "is offline")), pick(app, "Reconectando sozinho. Ele precisa estar ligado, com o Orkestri aberto.", "Reconnecting by itself. It must be on, with Orkestri open.").to_owned()),
        other => (host, word(app, other).0),
    };
    let (a, b) = (sans(14.0, 600.0), sans(12.0, 400.0));
    let w = draw::width(ui, &title, a).max(draw::width(ui, &line, b)).min(rect.width() - 60.0) + 44.0;
    let box_ = Rect::from_center_size(rect.center(), Vec2::new(w, 64.0));
    draw::rounded(ui, box_, 12.0, t.bg_elevated, Stroke::new(1.0, t.border_strong));
    draw::text(ui, box_.center().x, box_.top() + 12.0, 20.0, &title, a, t.fg, Align2::CENTER_TOP, Some(w - 24.0));
    draw::text(ui, box_.center().x, box_.top() + 34.0, 17.0, &line, b, t.fg_muted, Align2::CENTER_TOP, Some(w - 24.0));
    ui.ctx().request_repaint_after(Duration::from_secs(1));
}

/// A person's colour, the same each time.
fn ink(member: &str) -> Color32 {
    const INKS: [Color32; 6] = [Color32::from_rgb(0xff, 0x5c, 0x8a), Color32::from_rgb(0x2f, 0xb3, 0x80), Color32::from_rgb(0x4a, 0x8c, 0xff), Color32::from_rgb(0xff, 0x9f, 0x2e), Color32::from_rgb(0xa8, 0x6b, 0xff), Color32::from_rgb(0x1f, 0xb6, 0xc9)];
    INKS[member.bytes().fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize)) % INKS.len()]
}

/// Over the canvas of workspace `id`: each other person's pointer, and this one's told to them. `to_screen` and
/// `to_world` are the canvas's.
pub fn pointers(app: &mut App, ui: &egui::Ui, id: &str, rect: Rect, to_screen: impl Fn(f32, f32) -> Pos2, to_world: impl Fn(Pos2) -> (f32, f32)) {
    let Some(c) = get() else { return };
    let guest = c.guests().into_iter().find(|g| g.has(id));
    if let Some(g) = &guest { away(app, ui, rect, g); }
    let others: Vec<(String, String, (f32, f32))> = match &guest {
        Some(g) => g.pointers().into_iter().filter(|p| p.workspace == id).map(|p| (p.member, p.name, p.at)).collect(),
        None => c.host.present().into_iter().filter_map(|p| p.pointer.filter(|(w, _)| w == id).map(|(_, at)| (p.member, p.name, at))).collect(),
    };
    let alone = guest.is_none() && !c.host.present().iter().any(|p| p.workspaces.iter().any(|w| w == id));
    let painter = ui.painter().with_clip_rect(rect);
    for (member, name, at) in others {
        let p = to_screen(at.0, at.1);
        if !rect.contains(p) { continue; }
        let color = ink(&member);
        let tip = |x: f32, y: f32| p + Vec2::new(x, y);
        painter.add(egui::Shape::convex_polygon(vec![p, tip(4.5, 14.0), tip(7.2, 8.2), tip(13.0, 6.0)], color, Stroke::new(1.2, Color32::WHITE)));
        let font = sans(11.0, 600.0);
        let w = draw::width(ui, &name, font).min(160.0);
        let tag = Rect::from_min_size(tip(11.0, 13.0), Vec2::new(w + 12.0, 18.0));
        painter.rect_filled(tag, 5.0, color);
        draw::text(ui, tag.left() + 6.0, tag.top() + 1.0, 16.0, &name, font, Color32::WHITE, Align2::LEFT_TOP, Some(160.0));
    }
    if alone { return; }
    let here = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p)).map(|p| (id.to_owned(), to_world(p)));
    let said = app.coop.said.as_ref();
    if said.is_none_or(|(was, at)| *was != here && at.elapsed() > Duration::from_millis(50)) {
        let at = here.as_ref().map(|h| h.1);
        match &guest { Some(g) => g.point(id, at), None => c.host.point(id, at) }
        app.coop.said = Some((here, Instant::now()));
    } else if said.is_some_and(|(was, _)| *was != here) {
        ui.ctx().request_repaint_after(Duration::from_millis(55));
    }
}
