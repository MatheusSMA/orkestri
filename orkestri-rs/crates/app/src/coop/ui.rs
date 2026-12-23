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
    /// Entrar em um workspace: the link typed, whether the field was given the keyboard, whether it was no link.
    join: Option<(String, bool, bool)>,
    share: Option<Share>,
    /// Parear meu outro PC: the link made, shown until another tab.
    pair: Option<String>,
    /// The pictures of remote cards: which bytes each was made of.
    textures: std::collections::HashMap<String, (std::sync::Arc<Vec<u8>>, egui::TextureHandle)>,
    said: Option<(Option<(String, (f32, f32))>, Instant)>,
}
struct Share { workspace: String, name: String, caps: Caps, link: Option<String> }

pub fn ask_join(app: &mut App) { app.coop.join = Some((String::new(), true, false)); }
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
    join_box(app, ui, c);
    share_box(app, ui, c);
}

fn sheet(ui: &egui::Ui, app: &App, rect: Rect) {
    let t = app.theme;
    let shadow = egui::epaint::Shadow { offset: [0, 8], blur: 36, spread: 0, color: Color32::from_black_alpha(0x75) };
    ui.painter().add(shadow.as_shape(rect, draw::radius_of(10.0)));
    draw::rounded(ui, rect, 10.0, t.bg, Stroke::new(1.0, t.border_strong));
}

fn join_box(app: &mut App, ui: &mut egui::Ui, c: &Coop) {
    let Some((mut link, fresh, mut wrong)) = app.coop.join.take() else { return };
    let t = app.theme;
    let id = Id::new("coop-join");
    let (mut go, mut cancel) = (false, false);
    let closed = crate::dialog::modal(ui, id, 460.0, crate::dialog::BACKDROP, |ui, rect| {
        sheet(ui, app, rect);
        let (left, inner) = (rect.left() + 17.0, rect.width() - 34.0);
        let mut y = rect.top() + 17.0;
        y += crate::ui::lines(ui, left, y, inner, 19.6, pick(app, "Entrar em um workspace", "Join a workspace"), sans(14.0, 600.0), t.fg) + 8.0;
        y += crate::ui::lines(ui, left, y, inner, 18.2, pick(app, "Cole o link que o outro computador criou em Compartilhar ou em Parear meu outro PC. Os terminais e os arquivos continuam lá.", "Paste the link the other computer made in Share or in Pair my other PC. The terminals and files stay there."), sans(12.0, 400.0), t.fg_muted) + 10.0;
        let field = Rect::from_min_size(Pos2::new(left, y), Vec2::new(inner, 32.0));
        if crate::ui::field(app, ui, id.with("link"), field, 7.0, 10.0, &mut link, sans(12.0, 400.0), "orkestri://coop/…", 4000, fresh).changed() { wrong = false; }
        y += 32.0 + 6.0;
        if wrong { y += crate::ui::lines(ui, left, y, inner, 16.0, pick(app, "Isso não é um link de coop do Orkestri.", "That is not an Orkestri coop link."), sans(11.5, 400.0), t.destructive) + 4.0; }
        y += 8.0;
        let (yes, no) = (pick(app, "Entrar", "Join"), pick(app, "Cancelar", "Cancel"));
        let (a, b) = (crate::ui::button_size(ui, yes, Kind::Primary), crate::ui::button_size(ui, no, Kind::Secondary));
        let yes_rect = Rect::from_min_size(Pos2::new(rect.right() - 17.0 - a.x, y + 1.0), a);
        go = crate::ui::button(app, ui, id.with("go"), yes_rect, yes, Kind::Primary, !link.trim().is_empty()).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
        cancel = crate::ui::button(app, ui, id.with("no"), Rect::from_min_size(Pos2::new(yes_rect.left() - 8.0 - b.x, y), b), no, Kind::Secondary, true).clicked();
        y + b.y + 17.0 - rect.top()
    });
    if go && c.enter(&link) {
        let text = pick(app, "Conectando: os workspaces aparecem na barra lateral.", "Connecting: the workspaces show in the sidebar.");
        return crate::ui::toast(app, ui, text);
    }
    if !closed && !cancel { app.coop.join = Some((link, false, wrong || go)); }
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
        if permissions(app, ui, id, left, inner, &mut y, &mut s.caps) { s.link = None; }
        match &s.link {
            None => {
                let label = pick(app, "Criar link de convite", "Make an invite link");
                let size = crate::ui::button_size(ui, label, Kind::Primary);
                if crate::ui::button(app, ui, id.with("make"), Rect::from_min_size(Pos2::new(left, y), size), label, Kind::Primary, true).clicked() {
                    let link = c.invite(Scope::Workspaces([(s.workspace.clone(), s.caps)].into()));
                    copy(ui, &link);
                    s.link = Some(link);
                }
                y += size.y + 14.0;
            }
            Some(link) => y = made(app, ui, id, left, inner, y, link),
        }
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
    if !closed && !done { app.coop.share = Some(s); }
}

/// `link` on the clipboard; an app under inspection (off the screens) leaves the person's clipboard alone.
fn copy(ui: &egui::Ui, link: &str) {
    if std::env::var_os("ORK_OFFSCREEN").is_none() { ui.ctx().copy_text(link.to_owned()); }
}

/// A link just made: where it goes, its button to copy it again, and whether it works away from home. The next y.
fn made(app: &App, ui: &egui::Ui, id: Id, left: f32, width: f32, mut y: f32, link: &str) -> f32 {
    let t = app.theme;
    let again = pick(app, "Copiar", "Copy");
    let size = crate::ui::button_size(ui, again, Kind::Secondary);
    let field = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width - size.x - 8.0, 28.1));
    draw::rounded(ui, field, 7.0, t.bg_elevated, Stroke::new(1.0, t.border));
    draw::text(ui, field.left() + 8.0, field.center().y - 8.0, 16.0, link, crate::draw::mono(11.0), t.fg_muted, Align2::LEFT_TOP, Some(field.width() - 16.0));
    if crate::ui::button(app, ui, id.with("copy"), Rect::from_min_size(Pos2::new(field.right() + 8.0, y), size), again, Kind::Secondary, true).clicked() { copy(ui, link); }
    y += 28.1 + 6.0;
    if let Some(why) = crate::wire::start_error() {
        let line = format!("{} ({why})", pick(app, "Ninguém consegue entrar por este link: o Orkestri não abriu a porta neste computador. Reinicie o computador e crie outro.", "Nobody can come in by this link: Orkestri could not open its port on this computer. Restart it and make another."));
        return y + crate::ui::lines(ui, left, y, width, 16.0, &line, sans(11.5, 400.0), t.destructive) + 12.0;
    }
    let away = match crate::wire::external() {
        Ok(Some(_)) => pick(app, "Funciona em casa e fora.", "Works at home and away."),
        Ok(None) => { ui.ctx().request_repaint_after(Duration::from_millis(500)); pick(app, "Por enquanto só na rede de casa: o acesso de fora está conectando. Crie outro link em alguns segundos para usar fora.", "Home network only for now: the access from away is connecting. Make another link in a few seconds to use it away.") }
        Err(_) => pick(app, "Só na rede de casa: para usar fora, instale o cloudflared em Configurações › Remoto.", "Home network only: to use it away, install cloudflared in Settings › Remote."),
    };
    y += crate::ui::lines(ui, left, y, width, 16.0, &format!("{} {away}", pick(app, "Copiado. Vale 24 horas e entra em um computador só (crie um link para cada); este computador precisa ficar ligado, com o Orkestri aberto.", "Copied. Good for 24 hours and lets one computer in (make a link for each); this computer must stay on, with Orkestri open.")), sans(11.5, 400.0), t.fg_muted);
    y + 12.0
}

/// Settings › Remoto: Coop, under Wire.
pub fn settings(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let Some(c) = get() else { return };
    crate::ui::section(app, ui, f, Some("Coop"));
    let button = |text| vec![Ctl::Button { text, disabled: false }];
    let clicked = |out: Vec<Out>| matches!(out.last(), Some(Out::Click));
    if clicked(crate::ui::row(app, ui, f, pick(app, "Parear meu outro PC", "Pair my other PC"), Some(pick(app, "Cria um link para abrir todos os seus workspaces em outro computador seu, com controle total. Use só em computador seu.", "Makes a link that opens all your workspaces on another computer of yours, with full control. Only for your own computer.")), false, button(pick(app, "Criar link", "Make a link")))) {
        let link = c.invite(Scope::Computer);
        copy(ui, &link);
        app.coop.pair = Some(link);
    }
    if let Some(link) = app.coop.pair.clone() {
        let top = f.item(84.0);
        made(app, ui, Id::new("coop-pair"), f.left, f.width(), top, &link);
    }
    if clicked(crate::ui::row(app, ui, f, pick(app, "Entrar em um workspace", "Join a workspace"), Some(pick(app, "Cole o link que outro computador criou.", "Paste the link another computer made.")), false, button(pick(app, "Colar link", "Paste a link")))) { ask_join(app); }
    for g in c.guests() {
        let k = g.known();
        let (status, _) = word(app, &g.status());
        // One not reached yet lists no workspaces: it goes by its own name.
        let host = Some(called(app, &k.computer())).filter(|n| !n.is_empty()).unwrap_or(k.host);
        if clicked(crate::ui::row(app, ui, f, &host, Some(&status), false, button(pick(app, "Esquecer", "Forget")))) { c.forget(&k.key); }
    }
    let present = c.host.present();
    for (id, m) in c.host.book().members {
        let on = if present.iter().any(|p| p.member == id) { pick(app, "conectado agora", "connected now") } else { pick(app, "fora do ar", "offline") };
        let scope = match &m.scope {
            Scope::Computer => pick(app, "Seu outro PC: todos os workspaces, controle total", "Your other PC: every workspace, full control").to_owned(),
            Scope::Workspaces(list) => list.iter().map(|(w, caps)| {
                let name = app.store.state.workspaces.iter().find(|x| x["id"] == w.as_str()).and_then(|x| x["name"].as_str()).unwrap_or("?").to_owned();
                format!("{name}: {}", what(app, *caps))
            }).collect::<Vec<_>>().join(" · "),
        };
        if clicked(crate::ui::row(app, ui, f, &m.name, Some(&format!("{scope} · {on}")), false, button(pick(app, "Desconectar", "Disconnect")))) { c.host.remove(&id); }
    }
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
