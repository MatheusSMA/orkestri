// Own (owner request 2026-11-24, BUGS #197): the "Código" button's cards, each a module:
//   git        the workspace folder's repository: its branch and last commit, the changed files' count, refresh, pull,
//              push; a folder that is no repository says so ("Este workspace não é um repositório Git…").
//   diff       the changed files (git status) and, for the one picked, its diff (git diff HEAD), lines coloured.
//   apiClient  { name, requests: [{ id, name, method, url, headers, body }], picked }: requests sent with the system's
//              curl.exe, the status, time and body shown; Postman (v2) and OpenAPI (JSON) collections imported from a
//              file; a linked agent reads and writes it with `orkestri card` (facade.rs LIST_CARDS).
// Git and curl run on threads of the card (never in the frame); git is the person's own git (PATH).
use ork_os::NoWindow;
use super::tools::{self, pick};
use super::Card;
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
const HEADER: f32 = 28.0;
const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

pub fn create(kind: &str) -> ((f64, f64), Value) {
    match kind {
        "git" => ((760.0, 500.0), json!({ "name": "Git" })),
        "diff" => ((720.0, 480.0), json!({ "name": "Diff" })),
        _ => ((760.0, 520.0), json!({ "name": "Cliente de API", "requests": [], "picked": null })),
    }
}

pub fn glyph(kind: &str) -> &'static str {
    match kind {
        "git" => "git-branch",
        "diff" => "git-merge",
        _ => "send",
    }
}

fn label(app: &App, kind: &str) -> &'static str {
    match kind {
        "git" => "Git",
        "diff" => "Git",
        _ => pick(app, "Cliente de API", "API client"),
    }
}

/// Where git runs: the folder picked on the card (owner request 2026-11-25, BUGS #268), else the workspace's folder.
fn folder(app: &App, card: &Card) -> String {
    let kind = card.node["content"]["kind"].as_str().unwrap_or("git");
    if let Some(dir) = card.node["content"][kind]["dir"].as_str().filter(|d| !d.is_empty()) {
        return dir.to_owned();
    }
    app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id).and_then(|w| w["workingDirectory"].as_str()).unwrap_or_default().to_owned()
}

fn git(dir: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git").args(args).current_dir(dir).no_window().stdin(Stdio::null()).output().map_err(|e| format!("git: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() { Ok(text) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_owned()) }
}

/// What a card's thread found last, and whether one is running.
#[derive(Default, Clone)]
struct Found {
    value: Value,
    busy: bool,
    at: Option<std::time::Instant>,
}

thread_local! {
    static FOUND: std::cell::RefCell<HashMap<String, Arc<Mutex<Found>>>> = Default::default();
}

fn slot(node: &str) -> Arc<Mutex<Found>> {
    FOUND.with_borrow_mut(|f| f.entry(node.to_owned()).or_default().clone())
}

/// Runs `work` on a thread unless one runs for this card; its answer lands in the card's slot and asks for a frame.
fn spawn(node: &str, ctx: &egui::Context, work: impl FnOnce() -> Value + Send + 'static) {
    let s = slot(node);
    {
        let mut f = s.lock().unwrap();
        if f.busy {
            return;
        }
        f.busy = true;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let value = work();
        let mut f = s.lock().unwrap();
        *f = Found { value, busy: false, at: Some(std::time::Instant::now()) };
        ctx.request_repaint();
    });
}

/// The state of the repository at `dir`, or why there is none.
fn read_repo(dir: &str) -> Value {
    if dir.is_empty() {
        return json!({ "none": true });
    }
    if git(dir, &["rev-parse", "--is-inside-work-tree"]).is_err() {
        return json!({ "none": true });
    }
    let branch = git(dir, &["branch", "--show-current"]).unwrap_or_default().trim().to_owned();
    let last = git(dir, &["log", "-1", "--format=%h %s"]).unwrap_or_default().trim().to_owned();
    let status = git(dir, &["status", "--porcelain=v1", "-uall"]).unwrap_or_default();
    // Own (BUGS #268): each file's lines added and removed against HEAD (a new file: all its lines added).
    let mut counts: HashMap<String, (i64, i64)> = HashMap::new();
    for l in git(dir, &["diff", "HEAD", "--numstat"]).or_else(|_| git(dir, &["diff", "--cached", "--numstat"])).unwrap_or_default().lines() {
        let mut p = l.splitn(3, '\t');
        if let (Some(a), Some(d), Some(path)) = (p.next(), p.next(), p.next()) {
            counts.insert(path.to_owned(), (a.parse().unwrap_or(0), d.parse().unwrap_or(0)));
        }
    }
    let files: Vec<Value> = status.lines().filter(|l| l.len() > 3).map(|l| {
        let path = l[3..].trim_matches('"');
        let (add, del) = counts.get(path).copied().unwrap_or_else(|| if &l[..2] == "??" && std::fs::metadata(std::path::Path::new(dir).join(path)).is_ok_and(|m| m.len() < 1 << 20) { (std::fs::read_to_string(std::path::Path::new(dir).join(path)).map_or(0, |t| t.lines().count() as i64), 0) } else { (0, 0) });
        json!({ "state": l[..2].trim(), "path": path, "add": add, "del": del })
    }).collect();
    let ahead = git(dir, &["rev-list", "--left-right", "--count", "@{upstream}...HEAD"]).ok().and_then(|t| {
        let mut n = t.split_whitespace().map(|x| x.parse::<i64>().unwrap_or(0));
        Some((n.next()?, n.next()?))
    });
    json!({ "branch": branch, "last": last, "files": files, "behind": ahead.map(|a| a.0), "ahead": ahead.map(|a| a.1) })
}

fn header(app: &mut App, ui: &mut Ui, card: &Card, kind: &str) -> Rect {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let mid = r.top() + HEADER / 2.0 * z;
    app.glyphs.paint(ui, glyph(kind), Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, t.accent);
    draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, label(app, kind), sans(13.0 * z, 700.0), t.fg, Align2::LEFT_TOP, None);
    ui.painter().hline(r.x_range(), r.top() + HEADER * z, Stroke::new(z, t.border));
    let close = Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z));
    let node = card.node["id"].as_str().unwrap_or_default();
    super::close_x(app, ui, close, z, node);
    close
}

/// A small button of the title bar, right to left from `x`; answers it and the next `x`.
fn button(app: &mut App, ui: &mut Ui, card: &Card, x: f32, glyph: &str, tip: &str, busy: bool) -> (egui::Response, f32) {
    let (t, z) = (app.theme, card.zoom);
    let r = Rect::from_min_size(Pos2::new(x - 24.0 * z, card.rect.top() + 3.0 * z), Vec2::splat(22.0 * z));
    let hit = ui.interact(r, Id::NULL.with(("code-btn", card.node["id"].as_str(), glyph.to_owned())), Sense::click()).on_hover_text(tip);
    if hit.hovered() {
        draw::fill(ui, r, 6.0 * z, t.bg_hover);
    }
    app.glyphs.paint(ui, glyph, r.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, if busy { t.accent } else { t.fg_muted });
    (hit, r.left() - 2.0 * z)
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let kind = card.node["content"]["kind"].as_str().unwrap_or_default().to_owned();
    let close = header(app, ui, card, &kind);
    let body = Rect::from_min_max(Pos2::new(card.rect.left(), card.rect.top() + HEADER * card.zoom), card.rect.max);
    match kind.as_str() {
        "git" | "diff" => git_card(app, ui, card, body, close.left()),
        _ => api_card(app, ui, card, body, close.left()),
    }
}

// ---- git -----------------------------------------------------------------------------------------------------------
// Own (owner request 2026-11-25, BUGS #245): Git and Diff are one card: the branch and its sync at the top with Pull,
// Push, Fetch and refresh as named buttons; the changed files on the left (a commit of all of them under the list); the
// picked file's diff on the right. An old Diff card draws the same.

/// The repository as last read (read again every 5 s while the card is drawn, and on refresh).
fn repo(app: &App, ui: &Ui, card: &Card, force: bool) -> (Value, bool) {
    let node = card.node["id"].as_str().unwrap_or_default();
    let dir = folder(app, card);
    let found = slot(node).lock().unwrap().clone();
    if force || found.at.is_none_or(|a| a.elapsed() > std::time::Duration::from_secs(5)) {
        spawn(node, ui.ctx(), move || read_repo(&dir));
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(5));
    (found.value, found.busy)
}

/// Own (owner request 2026-11-25, BUGS #268): a folder that is no repository offers "Iniciar Git aqui" (git init) and
/// "Escolher pasta" (a folder with a repository, kept on the card).
fn none_note(app: &mut App, ui: &mut Ui, card: &Card, dir: &str, body: Rect, z: f32) {
    let t = app.theme;
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let title = if dir.is_empty() { pick(app, "Este workspace não tem pasta.", "This workspace has no folder.") } else { pick(app, "Esta pasta não é um repositório Git.", "This folder is not a Git repository.") };
    draw::text(ui, body.center().x, body.center().y - 46.0 * z, 18.0 * z, title, sans(12.0 * z, 600.0), t.fg, Align2::CENTER_TOP, Some(body.width() - 20.0 * z));
    draw::text(ui, body.center().x, body.center().y - 24.0 * z, 18.0 * z, dir, mono(10.5 * z), t.fg_muted, Align2::CENTER_TOP, Some(body.width() - 20.0 * z));
    let (init, choose) = (pick(app, "Iniciar Git aqui", "Start Git here"), pick(app, "Escolher pasta", "Choose folder"));
    let (wi, wc) = (named_width(ui, init) * z, named_width(ui, choose) * z);
    let total = if dir.is_empty() { wc } else { wi + 8.0 * z + wc };
    let mut x = body.center().x - total / 2.0;
    let y = body.center().y + 4.0 * z;
    if !dir.is_empty() {
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(wi, 28.0 * z));
        if named_button(app, ui, Id::NULL.with(("git-init", &node)), r, "git-branch", init, "git init", true, z).clicked() {
            let _ = git(dir, &["init"]);
            repo_refresh(&node, dir, ui.ctx());
        }
        x = r.right() + 8.0 * z;
    }
    let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(wc, 28.0 * z));
    if named_button(app, ui, Id::NULL.with(("git-choose", &node)), r, "folder", choose, pick(app, "Uma pasta com repositório para este card", "A folder with a repository for this card"), dir.is_empty(), z).clicked()
        && let Some(picked) = crate::desktop_host::os::open_dialog(&json!({ "properties": ["openDirectory"] })).ok().and_then(|p| p.into_iter().next())
    {
        let kind = card.node["content"]["kind"].as_str().unwrap_or("git");
        let _ = app.store.change("node.patch", card.workspace_id, vec![json!(node), json!({ "content": { "kind": kind, "patch": { "dir": picked } } })]);
        repo_refresh(&node, &picked, ui.ctx());
    }
}

/// A named button (glyph and word) at `rect`; `primary` fills it with the accent.
fn named_button(app: &mut App, ui: &mut Ui, id: Id, rect: Rect, glyph: &str, label: &str, tip: &str, primary: bool, z: f32) -> egui::Response {
    let t = app.theme;
    let hit = ui.interact(rect, id, Sense::click()).on_hover_text(tip);
    let (fill, ink) = if primary { (if hit.hovered() { t.accent.gamma_multiply(0.85) } else { t.accent }, Color32::WHITE) } else { (if hit.hovered() { t.bg_hover } else { t.fg.gamma_multiply(0.05) }, t.fg) };
    draw::rounded(ui, rect, 7.0 * z, fill, Stroke::new(z, if primary { Color32::TRANSPARENT } else { t.border }));
    app.glyphs.paint(ui, glyph, Pos2::new(rect.left() + 9.0 * z, rect.center().y - 6.5 * z), 13.0 * z, 2.0, ink);
    draw::text(ui, rect.left() + 27.0 * z, rect.center().y - 8.0 * z, 16.0 * z, label, sans(12.0 * z, 600.0), ink, Align2::LEFT_TOP, None);
    hit
}

fn named_width(ui: &Ui, label: &str) -> f32 {
    draw::width(ui, label, sans(12.0, 600.0)) + 38.0
}

/// Runs `git args` (each a step, stopping at the first that fails) on a thread; what it said is kept for the card.
fn run_git(ui: &Ui, action: Id, dir: &str, name: &str, steps: Vec<Vec<String>>) {
    let (dir, ctx, name) = (dir.to_owned(), ui.ctx().clone(), name.to_owned());
    ui.data_mut(|d| d.insert_temp(action, format!("{name}…")));
    let said = Arc::new(Mutex::new(None::<String>));
    let back = said.clone();
    std::thread::spawn(move || {
        let mut line = format!("{name}: ok");
        for step in &steps {
            let args: Vec<&str> = step.iter().map(String::as_str).collect();
            if let Err(e) = git(&dir, &args) {
                line = format!("{name}: {}", e.lines().last().unwrap_or(&e));
                break;
            }
        }
        *back.lock().unwrap() = Some(line);
        ctx.request_repaint();
    });
    ui.data_mut(|d| d.insert_temp(action.with("said"), said));
}

fn git_card(app: &mut App, ui: &mut Ui, card: &Card, body: Rect, close_left: f32) {
    let (t, z) = (app.theme, card.zoom);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let dir = folder(app, card);
    let action = Id::NULL.with(("git-action", &node));
    let (refresh, _) = button(app, ui, card, close_left, "rotate-cw", pick(app, "Atualizar", "Refresh"), false);
    let (repo, _) = repo(app, ui, card, refresh.clicked());
    if let Some(said) = ui.data(|d| d.get_temp::<Arc<Mutex<Option<String>>>>(action.with("said")))
        && let Some(line) = said.lock().unwrap().take() {
            ui.data_mut(|d| d.insert_temp(action, line));
            repo_refresh(&node, &dir, ui.ctx());
        }
    if repo["none"] == true {
        none_note(app, ui, card, &dir, body, z);
        return;
    }
    if repo.is_null() {
        draw::text(ui, body.center().x, body.center().y - 9.0 * z, 18.0 * z, pick(app, "Lendo o repositório…", "Reading the repository…"), sans(12.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
        return;
    }
    // The top: the branch, its sync with the remote, the last commit; Pull, Push and Fetch at the right.
    let top = Rect::from_min_size(body.min, Vec2::new(body.width(), 62.0 * z));
    ui.painter().hline(body.x_range(), top.bottom(), Stroke::new(z, t.border));
    let branch = repo["branch"].as_str().filter(|b| !b.is_empty()).map_or_else(|| pick(app, "HEAD destacado", "Detached HEAD").to_owned(), str::to_owned);
    app.glyphs.paint(ui, "git-branch", Pos2::new(top.left() + 14.0 * z, top.top() + 12.0 * z), 15.0 * z, 2.0, t.accent);
    draw::text(ui, top.left() + 36.0 * z, top.top() + 10.0 * z, 20.0 * z, &branch, sans(14.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(top.width() * 0.4));
    let mut chip_x = top.left() + 44.0 * z + draw::width(ui, &branch, sans(14.0 * z, 700.0)).min(top.width() * 0.4);
    if let (Some(a), Some(b)) = (repo["ahead"].as_i64(), repo["behind"].as_i64()) {
        for (text, on) in [(format!("↑ {a}"), a > 0), (format!("↓ {b}"), b > 0)] {
            let w = draw::width(ui, &text, mono(11.0 * z)) + 14.0 * z;
            let chip = Rect::from_min_size(Pos2::new(chip_x, top.top() + 10.0 * z), Vec2::new(w, 20.0 * z));
            draw::fill(ui, chip, 10.0 * z, if on { t.accent.gamma_multiply(0.2) } else { t.fg.gamma_multiply(0.06) });
            ui.painter().text(chip.center(), Align2::CENTER_CENTER, text, egui::FontId::monospace(11.0 * z), if on { t.fg } else { t.fg_muted });
            chip_x = chip.right() + 6.0 * z;
        }
    }
    let said: Option<String> = ui.data(|d| d.get_temp(action));
    let last = repo["last"].as_str().filter(|l| !l.is_empty()).unwrap_or(pick(app, "Sem commits", "No commits")).to_owned();
    let under = said.clone().unwrap_or(last);
    let mut bx = top.right() - 12.0 * z;
    let mut buttons = vec![];
    for (glyph, label, tip, primary) in [("arrow-up", "Push", pick(app, "Enviar os commits (git push)", "Send the commits (git push)"), repo["ahead"].as_i64().unwrap_or(0) > 0),
        ("arrow-down", "Pull", pick(app, "Trazer do remoto (git pull --ff-only)", "Bring from the remote (git pull --ff-only)"), repo["behind"].as_i64().unwrap_or(0) > 0),
        ("refresh-cw", "Fetch", pick(app, "Buscar o remoto sem mudar nada (git fetch)", "Look at the remote, changing nothing (git fetch)"), false)] {
        let w = named_width(ui, label) * z;
        let r = Rect::from_min_size(Pos2::new(bx - w, top.top() + 8.0 * z), Vec2::new(w, 26.0 * z));
        bx = r.left() - 6.0 * z;
        buttons.push((named_button(app, ui, Id::NULL.with(("git-named", &node, label)), r, glyph, label, tip, primary, z), label));
    }
    draw::text(ui, top.left() + 14.0 * z, top.top() + 38.0 * z, 16.0 * z, &under, mono(11.0 * z), t.fg_muted, Align2::LEFT_TOP, Some(top.width() - 28.0 * z));
    for (hit, label) in buttons {
        if hit.clicked() {
            let step: Vec<String> = match label { "Push" => vec!["push".into()], "Pull" => vec!["pull".into(), "--ff-only".into()], _ => vec!["fetch".into(), "--prune".into()] };
            run_git(ui, action, &dir, &label.to_lowercase(), vec![step]);
        }
    }
    // The changed files on the left; a commit of all of them under the list.
    let files: Vec<Value> = repo["files"].as_array().cloned().unwrap_or_default();
    let rest = Rect::from_min_max(Pos2::new(body.left(), top.bottom()), body.max);
    let wide = rest.width() >= 520.0 * z;
    let list = if wide { Rect::from_min_max(rest.min, Pos2::new(rest.left() + (rest.width() * 0.34).min(260.0 * z), rest.bottom())) } else { rest };
    if wide {
        ui.painter().vline(list.right(), list.y_range(), Stroke::new(z, t.border));
    }
    draw::text(ui, list.left() + 12.0 * z, list.top() + 10.0 * z, 16.0 * z, pick(app, "ALTERAÇÕES", "CHANGES"), sans(11.0 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
    let sum = |k: &str| files.iter().map(|f| f[k].as_i64().unwrap_or(0)).sum::<i64>();
    let mut tx = list.right() - 12.0 * z;
    for (text, ink) in [(format!("-{}", sum("del")), t.destructive), (format!("+{}", sum("add")), t.success), (format!("{} ·", files.len()), t.fg_muted)] {
        draw::text(ui, tx, list.top() + 10.0 * z, 16.0 * z, &text, mono(11.0 * z), ink, Align2::RIGHT_TOP, None);
        tx -= draw::width(ui, &text, mono(11.0 * z)) + 6.0 * z;
    }
    let commit_h = 70.0 * z;
    let rows = Rect::from_min_max(Pos2::new(list.left(), list.top() + 32.0 * z), Pos2::new(list.right(), list.bottom() - commit_h));
    let picked_id = Id::NULL.with(("diff-picked", &node));
    let mut picked: Option<String> = ui.data(|d| d.get_temp(picked_id));
    if files.is_empty() {
        draw::text(ui, rows.center().x, rows.top() + 6.0 * z, 16.0 * z, pick(app, "Nada a commitar", "Nothing to commit"), sans(11.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rows));
    child.set_clip_rect(rows.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().id_salt(("git-files", &node)).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for f in &files {
            let path = f["path"].as_str().unwrap_or_default();
            let (row, hit) = ui.allocate_exact_size(Vec2::new(rows.width(), 24.0 * z), Sense::click());
            let row = row.shrink2(Vec2::new(4.0 * z, 1.0 * z));
            let on = picked.as_deref() == Some(path);
            if on || hit.hovered() {
                draw::fill(ui, row, 5.0 * z, if on { t.accent.gamma_multiply(0.18) } else { t.bg_hover });
            }
            let state = f["state"].as_str().unwrap_or_default();
            let ink = match state { "M" | "MM" | "AM" => t.warning, "D" => t.destructive, _ => t.success };
            let badge = Rect::from_min_size(Pos2::new(row.left() + 4.0 * z, row.center().y - 8.0 * z), Vec2::new(18.0 * z, 16.0 * z));
            draw::fill(ui, badge, 4.0 * z, ink.gamma_multiply(0.18));
            ui.painter().text(badge.center(), Align2::CENTER_CENTER, if state.is_empty() || state == "??" { "U" } else { &state[..1] }, egui::FontId::monospace(10.0 * z), ink);
            let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
            let folder_of = path.len().saturating_sub(name.len()).checked_sub(1).map_or("", |n| &path[..n]);
            // Own (BUGS #268): the lines added and removed, at the right.
            let (a, d) = (f["add"].as_i64().unwrap_or(0), f["del"].as_i64().unwrap_or(0));
            let mut sx = row.right() - 6.0 * z;
            for (text, ink, show) in [(format!("-{d}"), t.destructive, d > 0), (format!("+{a}"), t.success, a > 0)] {
                if show {
                    draw::text(ui, sx, row.top() + 5.0 * z, 16.0 * z, &text, mono(10.5 * z), ink, Align2::RIGHT_TOP, None);
                    sx -= draw::width(ui, &text, mono(10.5 * z)) + 4.0 * z;
                }
            }
            let room = sx - row.left() - 32.0 * z;
            let nw = draw::width(ui, name, sans(11.5 * z, 500.0));
            draw::text(ui, row.left() + 28.0 * z, row.top() + 4.0 * z, 16.0 * z, name, sans(11.5 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(room));
            if !folder_of.is_empty() && nw + 40.0 * z < room {
                draw::text(ui, row.left() + 34.0 * z + nw, row.top() + 5.0 * z, 16.0 * z, folder_of, sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(room - 6.0 * z - nw));
            }
            if hit.on_hover_text(path).clicked() {
                picked = Some(path.to_owned());
            }
        }
    });
    // Commit: the message, then "Commit" (git add -A, git commit -m).
    let msg_rect = Rect::from_min_size(Pos2::new(list.left() + 10.0 * z, list.bottom() - commit_h + 8.0 * z), Vec2::new(list.width() - 20.0 * z, 24.0 * z));
    draw::rounded(ui, msg_rect, 6.0 * z, t.bg, Stroke::new(z, t.border));
    let msg_id = Id::NULL.with(("git-msg", &node));
    let mut msg: String = ui.data(|d| d.get_temp(msg_id)).unwrap_or_default();
    let edit = egui::TextEdit::singleline(&mut msg).id(msg_id.with("field")).frame(egui::Frame::NONE).font(egui::FontId::new(11.5 * z, crate::editor::family(ui, crate::editor::SANS, 0).0)).text_color(t.fg).desired_width(msg_rect.width() - 14.0 * z);
    ui.put(msg_rect.shrink2(Vec2::new(7.0 * z, 4.0 * z)), edit);
    if msg.is_empty() {
        draw::text(ui, msg_rect.left() + 8.0 * z, msg_rect.top() + 4.0 * z, 16.0 * z, pick(app, "Mensagem do commit", "Commit message"), sans(11.5 * z, 400.0), t.fg_muted.gamma_multiply(0.7), Align2::LEFT_TOP, None);
    }
    let commit_rect = Rect::from_min_size(Pos2::new(msg_rect.left(), msg_rect.bottom() + 6.0 * z), Vec2::new(msg_rect.width(), 26.0 * z));
    let can = !msg.trim().is_empty() && !files.is_empty();
    let commit = named_button(app, ui, Id::NULL.with(("git-commit", &node)), commit_rect, "git-commit-horizontal", pick(app, "Commit de tudo", "Commit all"), pick(app, "git add -A e git commit com a mensagem", "git add -A and git commit with the message"), can, z);
    if commit.clicked() && can {
        run_git(ui, action, &dir, "commit", vec![vec!["add".into(), "-A".into()], vec!["commit".into(), "-m".into(), msg.trim().to_owned()]]);
        msg.clear();
    }
    ui.data_mut(|d| d.insert_temp(msg_id, msg));
    if !wide {
        return;
    }
    // The picked file's diff.
    let view = Rect::from_min_max(Pos2::new(list.right() + 8.0 * z, rest.top() + 6.0 * z), rest.max - Vec2::splat(6.0 * z));
    let Some(path) = picked.filter(|p| files.iter().any(|f| f["path"] == p.as_str())) else {
        ui.data_mut(|d| d.remove::<String>(picked_id));
        draw::text(ui, view.center().x, view.center().y - 9.0 * z, 18.0 * z, pick(app, "Escolha um arquivo para ver o diff", "Pick a file to see its diff"), sans(12.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
        return;
    };
    ui.data_mut(|d| d.insert_temp(picked_id, path.clone()));
    diff_view(app, ui, &node, &dir, &path, &repo, view, z);
}

fn repo_refresh(node: &str, dir: &str, ctx: &egui::Context) {
    let dir = dir.to_owned();
    spawn(node, ctx, move || read_repo(&dir));
}

/// The diff of `path` (read on a thread when the file or the repository changed), lines coloured, a gutter of numbers.
fn diff_view(app: &App, ui: &mut Ui, node: &str, dir: &str, path: &str, repo: &Value, view: Rect, z: f32) {
    let t = app.theme;
    let key = Id::NULL.with(("diff-text", node));
    let want = format!("{path}\u{1}{}", repo["files"]);
    let (have, text): (String, Arc<Mutex<String>>) = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    if have != want {
        let out = Arc::new(Mutex::new(String::new()));
        let (back, dir, p, ctx) = (out.clone(), dir.to_owned(), path.to_owned(), ui.ctx().clone());
        std::thread::spawn(move || {
            let text = git(&dir, &["diff", "HEAD", "--", &p]).ok().filter(|t| !t.is_empty())
                .or_else(|| std::fs::read_to_string(std::path::Path::new(&dir).join(&p)).ok().map(|t| t.lines().map(|l| format!("+{l}\n")).collect()))
                .unwrap_or_default();
            *back.lock().unwrap() = text;
            ctx.request_repaint();
        });
        ui.data_mut(|d| d.insert_temp(key, (want, out)));
        return;
    }
    let text = text.lock().unwrap().clone();
    draw::rounded(ui, view, 6.0 * z, t.fg.gamma_multiply(0.03), Stroke::new(z, t.border));
    let inner = view.shrink(2.0 * z);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    let (add, del) = (t.success, t.destructive);
    egui::ScrollArea::both().id_salt(("diff-scroll", node)).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let (mut old_n, mut new_n) = (0i64, 0i64);
        for l in text.lines().take(4000) {
            if l.starts_with("diff --git") || l.starts_with("index ") || l.starts_with("--- ") || l.starts_with("+++ ") {
                continue;
            }
            let (ink, back, numbers) = match l.as_bytes().first() {
                Some(b'+') => { new_n += 1; (add, add.gamma_multiply(0.12), format!("{:>4} {new_n:>4}", "")) }
                Some(b'-') => { old_n += 1; (del, del.gamma_multiply(0.12), format!("{old_n:>4} {:>4}", "")) }
                Some(b'@') => {
                    // @@ -a,b +c,d @@: where the numbers start again.
                    let mut parts = l.split_whitespace().skip(1);
                    let n = |s: Option<&str>| s.and_then(|s| s[1..].split(',').next()?.parse::<i64>().ok()).unwrap_or(1) - 1;
                    old_n = n(parts.next());
                    new_n = n(parts.next());
                    (t.accent, t.accent.gamma_multiply(0.08), String::new())
                }
                _ => { old_n += 1; new_n += 1; (t.fg_muted, Color32::TRANSPARENT, format!("{old_n:>4} {new_n:>4}")) }
            };
            let galley = ui.fonts_mut(|f| f.layout_no_wrap(l.replace('\t', "    "), egui::FontId::monospace(11.0 * z), ink));
            let gutter = 74.0 * z;
            let (r, _) = ui.allocate_exact_size(Vec2::new((galley.size().x + gutter + 8.0 * z).max(inner.width()), 16.0 * z), Sense::hover());
            ui.painter().rect_filled(r, 0.0, back);
            ui.painter().text(r.min + Vec2::new(4.0 * z, 1.0 * z), Align2::LEFT_TOP, numbers, egui::FontId::monospace(10.0 * z), t.fg_muted.gamma_multiply(0.6));
            ui.painter().galley(r.min + Vec2::new(gutter, 1.0 * z), galley, ink);
        }
    });
}

// ---- API client ----------------------------------------------------------------------------------------------------
// Own (owner request 2026-11-25, BUGS #244): as Postman lays a request out: Params, Auth (Bearer, Basic, API Key),
// Headers, Body (JSON, text, form) and the collection's Variables ({{name}} in the address, headers, body and auth);
// the answer's Body and Headers apart, its status, time and size. Postman's auth, variables and form bodies are imported.

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "apiClient", "patch": fields } })]);
}

/// `{{name}}` replaced by the variable's value (`vars`: lines "name=value"); unknown names stay as they are.
fn fill(text: &str, vars: &str) -> String {
    let mut out = text.to_owned();
    for (k, v) in vars.lines().filter_map(|l| l.split_once('=')) {
        out = out.replace(&format!("{{{{{}}}}}", k.trim()), v.trim());
    }
    out
}

/// The curl arguments of `request` with the collection's `vars`: method, headers (auth's and the body's type added),
/// the body (on stdin) and the address. Answers (args, body).
fn curl_args(request: &Value, vars: &str) -> (Vec<String>, String) {
    let f = |k: &str| fill(request[k].as_str().unwrap_or_default(), vars);
    let a = |k: &str| fill(request["auth"][k].as_str().unwrap_or_default(), vars);
    let mut url = f("url");
    let mut args: Vec<String> = vec!["-X".into(), request["method"].as_str().unwrap_or("GET").into()];
    let mut headers: Vec<String> = f("headers").lines().map(str::trim).filter(|l| l.contains(':') && !l.starts_with('#')).map(str::to_owned).collect();
    let has = |headers: &[String], name: &str| headers.iter().any(|h| h.split(':').next().is_some_and(|k| k.trim().eq_ignore_ascii_case(name)));
    match request["auth"]["type"].as_str().unwrap_or("none") {
        "bearer" if !a("token").is_empty() => headers.push(format!("Authorization: Bearer {}", a("token"))),
        "basic" => args.extend(["-u".into(), format!("{}:{}", a("username"), a("password"))]),
        "apikey" if !a("key").is_empty() => {
            if request["auth"]["in"] == "query" {
                url.push(if url.contains('?') { '&' } else { '?' });
                url.push_str(&format!("{}={}", a("key"), a("value")));
            } else {
                headers.push(format!("{}: {}", a("key"), a("value")));
            }
        }
        _ => {}
    }
    let kind = request["bodyType"].as_str().unwrap_or("");
    let mut body = f("body");
    if kind == "none" || request["method"] == "GET" && body.trim().is_empty() {
        body.clear();
    }
    if !body.is_empty() && !has(&headers, "Content-Type") {
        let guess = match kind {
            "form" => "application/x-www-form-urlencoded",
            "text" => "text/plain",
            _ if kind == "json" || body.trim_start().starts_with(['{', '[']) => "application/json",
            _ => "",
        };
        if !guess.is_empty() {
            headers.push(format!("Content-Type: {guess}"));
        }
    }
    if kind == "form" {
        // Lines "name=value" joined with & (each part encoded as typed).
        body = body.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("&");
    }
    for h in headers {
        args.extend(["-H".into(), h]);
    }
    if !body.is_empty() {
        args.extend(["--data-binary".into(), "@-".into()]);
    }
    args.extend(["--".into(), url]);
    (args, body)
}

/// One request sent with the system's curl.exe: the status line, the time, the size and the body (headers kept apart).
fn send(request: &Value, vars: &str) -> Value {
    let exe = ork_os::system_tool("curl");
    let (args, body) = curl_args(request, vars);
    let mut c = Command::new(exe);
    c.no_window().args(["-s", "-S", "-i", "-L", "--max-time", "60", "-w", "\n\u{1}%{http_code} %{time_total}"]).args(&args);
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let started = std::time::Instant::now();
    let Ok(mut child) = c.spawn() else { return json!({ "error": "curl.exe não encontrado" }) };
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(body.as_bytes());
    }
    let Ok(out) = child.wait_with_output() else { return json!({ "error": "curl failed" }) };
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (response, tail) = text.rsplit_once('\u{1}').unwrap_or((&text, ""));
    let (status, time) = tail.trim().split_once(' ').unwrap_or(("", ""));
    // The last head (redirects bring several) and the body after it.
    let (mut head, mut rest) = ("", response);
    while let Some((h, b)) = rest.split_once("\r\n\r\n").filter(|(h, _)| h.starts_with("HTTP/")) {
        head = h;
        rest = b;
    }
    let rest = rest.trim_end_matches('\n');
    let error = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    json!({ "status": status, "time": time.parse::<f64>().unwrap_or_else(|_| started.elapsed().as_secs_f64()), "headers": head, "body": rest, "size": rest.len(), "error": error })
}

/// Postman's auth of a request or a collection: { type, token | username, password | key, value, in }.
fn postman_auth(auth: &Value) -> Value {
    let get = |list: &str, k: &str| auth[list].as_array().into_iter().flatten().find(|x| x["key"] == k).and_then(|x| x["value"].as_str()).unwrap_or("").to_owned();
    match auth["type"].as_str().unwrap_or("") {
        "bearer" => json!({ "type": "bearer", "token": get("bearer", "token") }),
        "basic" => json!({ "type": "basic", "username": get("basic", "username"), "password": get("basic", "password") }),
        "apikey" => json!({ "type": "apikey", "key": get("apikey", "key"), "value": get("apikey", "value"), "in": if get("apikey", "in") == "query" { "query" } else { "header" } }),
        _ => Value::Null,
    }
}

/// A Postman collection (v2) or an OpenAPI document (JSON): its requests and its variables ("name=value" lines).
pub fn import(text: &str) -> Result<(Vec<Value>, String), String> {
    let doc: Value = serde_json::from_str(text).map_err(|_| "Só JSON: uma coleção do Postman (v2) ou um OpenAPI em JSON".to_string())?;
    let id = || ork_core::random_uuid();
    let mut out = vec![];
    let mut vars = String::new();
    if doc["item"].is_array() {
        for v in doc["variable"].as_array().into_iter().flatten() {
            if let Some(k) = v["key"].as_str() {
                vars.push_str(&format!("{k}={}\n", v["value"].as_str().map_or_else(|| v["value"].to_string(), str::to_owned)));
            }
        }
        fn walk(items: &Value, inherited: &Value, out: &mut Vec<Value>, id: &dyn Fn() -> String) {
            for item in items.as_array().into_iter().flatten() {
                let own = postman_auth(&item["auth"]);
                let auth = if own.is_null() { inherited.clone() } else { own };
                if item["item"].is_array() {
                    walk(&item["item"], &auth, out, id);
                    continue;
                }
                let r = &item["request"];
                let auth = { let own = postman_auth(&r["auth"]); if own.is_null() { auth } else { own } };
                let url = r["url"]["raw"].as_str().or(r["url"].as_str()).unwrap_or_default();
                let headers: Vec<String> = r["header"].as_array().into_iter().flatten().filter(|h| h["disabled"] != true).map(|h| format!("{}: {}", h["key"].as_str().unwrap_or(""), h["value"].as_str().unwrap_or(""))).collect();
                let pairs = |k: &str| r["body"][k].as_array().into_iter().flatten().filter(|p| p["disabled"] != true).map(|p| format!("{}={}", p["key"].as_str().unwrap_or(""), p["value"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
                let (body, kind) = match r["body"]["mode"].as_str().unwrap_or(if r["body"]["raw"].is_string() { "raw" } else { "" }) {
                    "urlencoded" => (pairs("urlencoded"), "form"),
                    "formdata" => (pairs("formdata"), "form"),
                    "raw" => {
                        let raw = r["body"]["raw"].as_str().unwrap_or("").to_owned();
                        let json = r["body"]["options"]["raw"]["language"] == "json" || raw.trim_start().starts_with(['{', '[']);
                        (raw, if json { "json" } else { "text" })
                    }
                    _ => (String::new(), "none"),
                };
                out.push(json!({ "id": id(), "name": item["name"].as_str().unwrap_or(url), "method": r["method"].as_str().unwrap_or("GET"), "url": url, "headers": headers.join("\n"), "body": body, "bodyType": kind, "auth": if auth.is_null() { json!({ "type": "none" }) } else { auth } }));
            }
        }
        walk(&doc["item"], &postman_auth(&doc["auth"]), &mut out, &id);
    } else if let Some(paths) = doc["paths"].as_object() {
        let base = doc["servers"][0]["url"].as_str().map(str::to_owned).unwrap_or_else(|| {
            let scheme = doc["schemes"][0].as_str().unwrap_or("https");
            doc["host"].as_str().map_or(String::new(), |h| format!("{scheme}://{h}{}", doc["basePath"].as_str().unwrap_or("")))
        });
        vars = format!("baseUrl={base}\n");
        for (path, ops) in paths {
            for (method, op) in ops.as_object().into_iter().flatten() {
                let method = method.to_uppercase();
                if !METHODS.contains(&method.as_str()) {
                    continue;
                }
                let name = op["summary"].as_str().or(op["operationId"].as_str()).map_or_else(|| format!("{method} {path}"), str::to_owned);
                out.push(json!({ "id": id(), "name": name, "method": method, "url": format!("{{{{baseUrl}}}}{path}"), "headers": "", "body": "", "bodyType": "none", "auth": { "type": "none" } }));
            }
        }
    } else {
        return Err("Não é uma coleção do Postman (v2) nem um OpenAPI".into());
    }
    Ok((out, vars))
}

/// The query of `url` as "name=value" lines, and the address without it.
fn split_query(url: &str) -> (String, String) {
    match url.split_once('?') {
        Some((base, q)) => (base.to_owned(), q.split('&').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n")),
        None => (url.to_owned(), String::new()),
    }
}

fn api_card(app: &mut App, ui: &mut Ui, card: &Card, body: Rect, x: f32) {
    let (t, z) = (app.theme, card.zoom);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = card.node["content"]["apiClient"].clone();
    let mut requests: Vec<Value> = f["requests"].as_array().cloned().unwrap_or_default();
    let mut vars = f["variables"].as_str().unwrap_or_default().to_owned();
    let mut changed = false;
    // Own (owner request 2026-11-25, BUGS #263): a linked agent sends a request through the card: it writes
    // `{"send": "<request id or name>"}` (`orkestri card write`); the card sends it as Enviar does, shows it picked, and
    // keeps the answer in `lastResponse` (status, time, headers, body up to 20 000 characters) for the agent to read.
    let agent_id = Id::NULL.with(("api-agent", &node));
    if let Some(wanted) = f["send"].as_str().filter(|s| !s.is_empty()) {
        let found = requests.iter().find(|r| r["id"] == wanted || r["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(wanted))).cloned();
        let mut fields = json!({ "send": null });
        match found {
            Some(request) => {
                let rid = request["id"].as_str().unwrap_or_default().to_owned();
                let vars = vars.clone();
                spawn(&format!("{node}:{rid}"), ui.ctx(), move || send(&request, &vars));
                ui.data_mut(|d| d.insert_temp(agent_id, (rid.clone(), std::time::Instant::now())));
                fields["picked"] = json!(rid);
                fields["lastResponse"] = json!({ "request": wanted, "pending": true });
            }
            None => fields["lastResponse"] = json!({ "request": wanted, "error": "no request with that id or name in this card" }),
        }
        patch(app, card.workspace_id, &node, fields);
    }
    if let Some((rid, asked)) = ui.data(|d| d.get_temp::<(String, std::time::Instant)>(agent_id)) {
        let found = slot(&format!("{node}:{rid}")).lock().unwrap().clone();
        if !found.busy && found.at.is_some_and(|a| a >= asked) {
            ui.data_mut(|d| d.remove::<(String, std::time::Instant)>(agent_id));
            let v = &found.value;
            let body: String = v["body"].as_str().unwrap_or_default().chars().take(20_000).collect();
            patch(app, card.workspace_id, &node, json!({ "lastResponse": { "request": rid, "status": v["status"], "timeMs": (v["time"].as_f64().unwrap_or(0.0) * 1000.0).round(), "headers": v["headers"], "body": body, "error": v["error"] } }));
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
    // Import: a Postman or OpenAPI JSON picked from the disk.
    let (import_hit, _) = button(app, ui, card, x, "file-down", pick(app, "Importar coleção (Postman, OpenAPI)", "Import a collection (Postman, OpenAPI)"), false);
    let picking = Id::NULL.with(("api-import", &node));
    if import_hit.clicked() {
        ui.data_mut(|d| d.insert_temp(picking, true));
        app.store.post("composer.pickFiles", vec![]);
    }
    let note_id = Id::NULL.with(("api-note", &node));
    if ui.data(|d| d.get_temp::<bool>(picking)).unwrap_or(false)
        && let Some(answer) = app.store.answer("composer.pickFiles") {
            ui.data_mut(|d| d.remove::<bool>(picking));
            for path in answer.ok().as_ref().and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| import(&t)) {
                    Ok((found, more)) => {
                        let n = found.len();
                        requests.extend(found);
                        vars.push_str(&more);
                        changed = true;
                        ui.data_mut(|d| d.insert_temp(note_id, format!("{n} {}", pick(app, "requests importados", "requests imported"))));
                    }
                    Err(e) => { ui.data_mut(|d| d.insert_temp(note_id, e)); }
                }
            }
        }
    // The list on the left: REQUESTS, its count, + Adicionar request.
    let list = Rect::from_min_max(body.min, Pos2::new(body.left() + 220.0 * z, body.bottom()));
    ui.painter().vline(list.right(), list.y_range(), Stroke::new(z, t.border));
    draw::text(ui, list.left() + 12.0 * z, list.top() + 10.0 * z, 16.0 * z, "REQUESTS", sans(11.0 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
    draw::text(ui, list.right() - 12.0 * z, list.top() + 10.0 * z, 16.0 * z, &requests.len().to_string(), mono(11.0 * z), t.fg_muted, Align2::RIGHT_TOP, None);
    let picked = f["picked"].as_str().map(str::to_owned).filter(|p| requests.iter().any(|r| r["id"] == p.as_str()));
    let rows = Rect::from_min_max(Pos2::new(list.left(), list.top() + 32.0 * z), Pos2::new(list.right(), list.bottom() - 40.0 * z));
    if requests.is_empty() {
        draw::text(ui, list.center().x, rows.top() + 4.0 * z, 16.0 * z, pick(app, "Nenhum request nesta coleção", "No request in this collection"), sans(11.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(list.width() - 16.0 * z));
    }
    let mut pick_now = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rows));
    child.set_clip_rect(rows.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().id_salt(("api-rows", &node)).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for r in &requests {
            let (row, hit) = ui.allocate_exact_size(Vec2::new(rows.width(), 26.0 * z), Sense::click());
            let row = row.shrink2(Vec2::new(6.0 * z, 1.0 * z));
            let rid = r["id"].as_str().unwrap_or_default();
            let on = picked.as_deref() == Some(rid);
            if on || hit.hovered() {
                draw::fill(ui, row, 5.0 * z, if on { t.accent.gamma_multiply(0.18) } else { t.bg_hover });
            }
            let method = r["method"].as_str().unwrap_or("GET");
            draw::text(ui, row.left() + 6.0 * z, row.top() + 5.0 * z, 16.0 * z, method, mono(9.5 * z), method_color(&t, method), Align2::LEFT_TOP, None);
            draw::text(ui, row.left() + 54.0 * z, row.top() + 5.0 * z, 16.0 * z, r["name"].as_str().unwrap_or_default(), sans(11.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 60.0 * z));
            if hit.clicked() {
                pick_now = Some(rid.to_owned());
            }
        }
    });
    let add = Rect::from_min_size(Pos2::new(list.left() + 8.0 * z, list.bottom() - 34.0 * z), Vec2::new(list.width() - 16.0 * z, 26.0 * z));
    let hit = ui.interact(add, Id::NULL.with(("api-add", &node)), Sense::click());
    draw::rounded(ui, add, 6.0 * z, if hit.hovered() { t.bg_hover } else { Color32::TRANSPARENT }, Stroke::new(z, t.border));
    draw::text(ui, add.center().x, add.top() + 5.0 * z, 16.0 * z, &format!("+ {}", pick(app, "Adicionar request", "Add request")), sans(11.0 * z, 600.0), t.fg, Align2::CENTER_TOP, None);
    if hit.clicked() {
        let rid = ork_core::random_uuid();
        requests.push(json!({ "id": rid, "name": pick(app, "Novo request", "New request"), "method": "GET", "url": "", "headers": "", "body": "", "bodyType": "none", "auth": { "type": "none" } }));
        pick_now = Some(rid);
        changed = true;
    }
    let mut fields = json!({});
    if let Some(p) = &pick_now {
        fields["picked"] = json!(p);
    }
    let pane = Rect::from_min_max(Pos2::new(list.right() + 10.0 * z, body.top() + 10.0 * z), body.max - Vec2::splat(10.0 * z));
    let current = pick_now.or(picked);
    let Some(index) = current.as_ref().and_then(|p| requests.iter().position(|r| r["id"] == p.as_str())) else {
        if changed || pick_now_set(&fields) {
            fields["requests"] = json!(requests);
            fields["variables"] = json!(vars);
            patch(app, card.workspace_id, &node, fields);
        }
        if let Some(note) = ui.data(|d| d.get_temp::<String>(note_id)) {
            draw::text(ui, pane.left(), body.bottom() - 22.0 * z, 16.0 * z, &note, sans(11.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(pane.width()));
        }
        draw::text(ui, pane.center().x, pane.center().y - 9.0 * z, 18.0 * z, pick(app, "Escolha ou adicione um request", "Pick or add a request"), sans(12.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
        return;
    };
    let rid = requests[index]["id"].as_str().unwrap_or_default().to_owned();
    let field = |ui: &mut Ui, rect: Rect, key: &str, value: &mut String, multi: bool| -> bool {
        draw::rounded(ui, rect, 6.0 * z, t.fg.gamma_multiply(0.03), Stroke::new(z, t.border)); // see-through: the hint drawn before it shows (BUGS #244);
        let font = egui::FontId::monospace(11.5 * z);
        let edit = if multi { egui::TextEdit::multiline(value) } else { egui::TextEdit::singleline(value) };
        let edit = edit.id(Id::NULL.with(("api-field", rid.as_str(), key.to_owned()))).frame(egui::Frame::NONE).font(font).text_color(t.fg).desired_width(rect.width() - 12.0 * z);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(6.0 * z)));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        if multi {
            egui::ScrollArea::vertical().id_salt(("api-scroll", rid.as_str(), key.to_owned())).show(&mut child, |ui| ui.add(edit)).inner.changed()
        } else {
            child.add(edit).changed()
        }
    };
    let hint = |ui: &Ui, rect: Rect, text: &str| draw::text(ui, rect.left() + 8.0 * z, rect.top() + 6.0 * z, 16.0 * z, text, mono(11.0 * z), t.fg_muted.gamma_multiply(0.6), Align2::LEFT_TOP, Some(rect.width() - 16.0 * z));
    // The name, then the method, the address and Enviar.
    let mut name = requests[index]["name"].as_str().unwrap_or_default().to_owned();
    let name_rect = Rect::from_min_size(pane.min, Vec2::new(pane.width() - 70.0 * z, 22.0 * z));
    if field(ui, name_rect, "name", &mut name, false) {
        requests[index]["name"] = json!(name);
        changed = true;
    }
    let del = Rect::from_min_size(Pos2::new(pane.right() - 64.0 * z, pane.top()), Vec2::new(64.0 * z, 22.0 * z));
    let dh = ui.interact(del, Id::NULL.with(("api-del", rid.as_str())), Sense::click());
    draw::text(ui, del.center().x, del.top() + 4.0 * z, 16.0 * z, pick(app, "Excluir", "Delete"), sans(11.0 * z, 500.0), if dh.hovered() { t.destructive } else { t.fg_muted }, Align2::CENTER_TOP, None);
    let row = Rect::from_min_size(Pos2::new(pane.left(), name_rect.bottom() + 8.0 * z), Vec2::new(pane.width(), 30.0 * z));
    let method = requests[index]["method"].as_str().unwrap_or("GET").to_owned();
    let mrect = Rect::from_min_size(row.min, Vec2::new(84.0 * z, row.height()));
    let mh = ui.interact(mrect, Id::NULL.with(("api-method", rid.as_str())), Sense::click());
    draw::rounded(ui, mrect, 6.0 * z, if mh.hovered() { t.bg_hover } else { t.bg }, Stroke::new(z, t.border));
    draw::text(ui, mrect.left() + 10.0 * z, mrect.top() + 7.0 * z, 16.0 * z, &method, mono(11.5 * z), method_color(&t, &method), Align2::LEFT_TOP, None);
    app.glyphs.paint(ui, "chevron-down", Pos2::new(mrect.right() - 18.0 * z, mrect.center().y - 5.0 * z), 10.0 * z, 2.0, t.fg_muted);
    let key = format!("api-method:{rid}");
    if mh.clicked() {
        tools::open_menu(app, &key, Pos2::new(mrect.left(), mrect.bottom() + 4.0));
    }
    let items: Vec<crate::menu::Item<&str>> = METHODS.iter().map(|m| crate::menu::Item::row(m.to_string(), *m)).collect();
    if let Some(m) = tools::menu(app, ui, &key, &items) {
        requests[index]["method"] = json!(m);
        changed = true;
    }
    let send_rect = Rect::from_min_size(Pos2::new(row.right() - 92.0 * z, row.top()), Vec2::new(92.0 * z, row.height()));
    let mut url = requests[index]["url"].as_str().unwrap_or_default().to_owned();
    let url_rect = Rect::from_min_max(Pos2::new(mrect.right() + 6.0 * z, row.top()), Pos2::new(send_rect.left() - 6.0 * z, row.bottom()));
    if url.is_empty() {
        hint(ui, url_rect, "https://api.exemplo.com/v1/{{recurso}}");
    }
    if field(ui, url_rect, "url", &mut url, false) {
        requests[index]["url"] = json!(url);
        changed = true;
    }
    let answer_slot = slot(&format!("{node}:{rid}"));
    let found = answer_slot.lock().unwrap().clone();
    let sh = ui.interact(send_rect, Id::NULL.with(("api-send", rid.as_str())), Sense::click());
    draw::fill(ui, send_rect, 6.0 * z, if found.busy { t.fg_muted } else if sh.hovered() { t.accent.gamma_multiply(0.85) } else { t.accent });
    app.glyphs.paint(ui, "send", Pos2::new(send_rect.left() + 12.0 * z, send_rect.center().y - 6.5 * z), 13.0 * z, 2.0, Color32::WHITE);
    draw::text(ui, send_rect.left() + 32.0 * z, send_rect.top() + 7.0 * z, 16.0 * z, if found.busy { pick(app, "Enviando…", "Sending…") } else { pick(app, "Enviar", "Send") }, sans(12.0 * z, 700.0), Color32::WHITE, Align2::LEFT_TOP, None);
    let enter = ui.memory(|m| m.has_focus(Id::NULL.with(("api-field", rid.as_str(), "url".to_owned())))) && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
    if (sh.clicked() || enter) && !found.busy {
        let (request, vars) = (requests[index].clone(), vars.clone());
        spawn(&format!("{node}:{rid}"), ui.ctx(), move || send(&request, &vars));
    }
    // The tabs of the request: Params, Auth, Headers, Body, Variáveis, each with a count when it has something.
    let tab_id = Id::NULL.with(("api-tab", &node));
    let mut tab: String = ui.data(|d| d.get_temp(tab_id)).unwrap_or_else(|| "params".into());
    let auth_type = requests[index]["auth"]["type"].as_str().unwrap_or("none").to_owned();
    let (_, query) = split_query(&url);
    let count = |s: &str| s.lines().filter(|l| !l.trim().is_empty()).count();
    let tabs = [("params", "Params".to_owned(), count(&query)), ("auth", "Auth".to_owned(), usize::from(auth_type != "none")),
        ("headers", "Headers".to_owned(), count(requests[index]["headers"].as_str().unwrap_or(""))),
        ("body", "Body".to_owned(), usize::from(!requests[index]["body"].as_str().unwrap_or("").trim().is_empty())),
        ("vars", pick(app, "Variáveis", "Variables").to_owned(), count(&vars))];
    let mut tx = pane.left();
    let tabs_y = row.bottom() + 10.0 * z;
    for (k, label, n) in &tabs {
        let text = if *n > 0 && *k != "auth" && *k != "body" { format!("{label} {n}") } else if *n > 0 { format!("{label} •") } else { label.clone() };
        let w = draw::width(ui, &text, sans(12.0 * z, 600.0)) + 18.0 * z;
        let r = Rect::from_min_size(Pos2::new(tx, tabs_y), Vec2::new(w, 24.0 * z));
        tx = r.right() + 2.0 * z;
        let hit = ui.interact(r, Id::NULL.with(("api-tab", &node, *k)), Sense::click());
        let on = tab == *k;
        draw::text(ui, r.center().x, r.top() + 4.0 * z, 16.0 * z, &text, sans(12.0 * z, 600.0), if on || hit.hovered() { t.fg } else { t.fg_muted }, Align2::CENTER_TOP, None);
        if on {
            ui.painter().hline(r.left() + 6.0 * z..=r.right() - 6.0 * z, r.bottom() - 1.0 * z, Stroke::new(2.0 * z, t.accent));
        }
        if hit.clicked() {
            tab = (*k).to_owned();
        }
    }
    ui.data_mut(|d| d.insert_temp(tab_id, tab.clone()));
    ui.painter().hline(pane.x_range(), tabs_y + 24.0 * z, Stroke::new(z, t.border));
    let editor_h = ((pane.bottom() - tabs_y) * 0.42).max(80.0 * z);
    let area = Rect::from_min_size(Pos2::new(pane.left(), tabs_y + 30.0 * z), Vec2::new(pane.width(), editor_h - 30.0 * z));
    // A choice of pills (auth type, body type): answers the one pressed.
    let pills = |ui: &mut Ui, at: Pos2, key: &str, options: &[(&str, &str)], current: &str| -> (Option<String>, f32) {
        let mut px = at.x;
        let mut chosen = None;
        for (value, label) in options {
            let w = draw::width(ui, label, sans(11.0 * z, 600.0)) + 18.0 * z;
            let r = Rect::from_min_size(Pos2::new(px, at.y), Vec2::new(w, 22.0 * z));
            px = r.right() + 4.0 * z;
            let hit = ui.interact(r, Id::NULL.with(("api-pill", rid.as_str(), key.to_owned(), *value)), Sense::click());
            let on = current == *value;
            draw::rounded(ui, r, 11.0 * z, if on { t.accent.gamma_multiply(0.22) } else if hit.hovered() { t.bg_hover } else { Color32::TRANSPARENT }, Stroke::new(z, if on { t.accent } else { t.border }));
            draw::text(ui, r.center().x, r.top() + 4.0 * z, 14.0 * z, label, sans(11.0 * z, 600.0), if on { t.fg } else { t.fg_muted }, Align2::CENTER_TOP, None);
            if hit.clicked() {
                chosen = Some((*value).to_owned());
            }
        }
        (chosen, at.y + 30.0 * z)
    };
    match tab.as_str() {
        "params" => {
            let (base, mut q) = split_query(&url);
            if q.is_empty() {
                hint(ui, area, pick(app, "Um por linha: nome=valor (vai para o endereço depois do ?)", "One per line: name=value (goes into the address after ?)"));
            }
            if field(ui, area, "params", &mut q, true) {
                let joined: Vec<&str> = q.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                requests[index]["url"] = json!(if joined.is_empty() { base } else { format!("{base}?{}", joined.join("&")) });
                changed = true;
            }
        }
        "auth" => {
            let options = [("none", pick(app, "Nenhuma", "None")), ("bearer", "Bearer Token"), ("basic", "Basic Auth"), ("apikey", "API Key")];
            let (chosen, mut y) = pills(ui, area.min, "auth", &options, &auth_type);
            if let Some(c) = chosen {
                requests[index]["auth"]["type"] = json!(c);
                changed = true;
            }
            let one = |ui: &mut Ui, y: &mut f32, key: &str, label: &str, value: &mut String| -> bool {
                draw::text(ui, area.left(), *y + 4.0 * z, 16.0 * z, label, sans(11.0 * z, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
                let r = Rect::from_min_size(Pos2::new(area.left() + 90.0 * z, *y), Vec2::new((area.width() - 90.0 * z).min(420.0 * z), 24.0 * z));
                *y += 30.0 * z;
                field(ui, r, key, value, false)
            };
            let names: &[(&str, &str)] = match auth_type.as_str() {
                "bearer" => &[("token", "Token")],
                "basic" => &[("username", "Usuário"), ("password", "Senha")],
                "apikey" => &[("key", "Nome"), ("value", "Valor")],
                _ => &[],
            };
            if names.is_empty() {
                hint(ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 20.0 * z)), pick(app, "Sem autenticação. Use {{variável}} para não repetir o token em cada request.", "No auth. Use {{variable}} to keep a token in one place."));
            }
            for (k, label) in names {
                let mut v = requests[index]["auth"][*k].as_str().unwrap_or_default().to_owned();
                if one(ui, &mut y, &format!("auth-{k}"), label, &mut v) {
                    requests[index]["auth"][*k] = json!(v);
                    changed = true;
                }
            }
            if auth_type == "apikey" {
                let place = requests[index]["auth"]["in"].as_str().unwrap_or("header").to_owned();
                let (chosen, _) = pills(ui, Pos2::new(area.left() + 90.0 * z, y), "auth-in", &[("header", "Header"), ("query", "Query")], &place);
                if let Some(c) = chosen {
                    requests[index]["auth"]["in"] = json!(c);
                    changed = true;
                }
            }
        }
        "headers" => {
            let mut headers = requests[index]["headers"].as_str().unwrap_or_default().to_owned();
            if headers.is_empty() {
                hint(ui, area, "Accept: application/json\nX-Tenant: {{tenant}}");
            }
            if field(ui, area, "headers", &mut headers, true) {
                requests[index]["headers"] = json!(headers);
                changed = true;
            }
        }
        "body" => {
            let kind = requests[index]["bodyType"].as_str().unwrap_or(if requests[index]["body"].as_str().unwrap_or("").is_empty() { "none" } else { "json" }).to_owned();
            let (chosen, y) = pills(ui, area.min, "body", &[("none", pick(app, "Nenhum", "None")), ("json", "JSON"), ("text", pick(app, "Texto", "Text")), ("form", "Form")], &kind);
            if let Some(c) = chosen {
                requests[index]["bodyType"] = json!(c);
                changed = true;
            }
            if kind != "none" {
                let r = Rect::from_min_max(Pos2::new(area.left(), y), area.max);
                let mut b = requests[index]["body"].as_str().unwrap_or_default().to_owned();
                if b.is_empty() {
                    hint(ui, r, if kind == "form" { "nome=valor (um por linha)" } else { "{ \"chave\": \"valor\" }" });
                }
                if field(ui, r, "body", &mut b, true) {
                    requests[index]["body"] = json!(b);
                    changed = true;
                }
                if kind == "json" && !b.trim().is_empty() {
                    let ok = serde_json::from_str::<Value>(&fill(&b, &vars)).is_ok();
                    let pretty = Rect::from_min_size(Pos2::new(area.right() - 84.0 * z, y - 28.0 * z), Vec2::new(84.0 * z, 22.0 * z));
                    let ph = ui.interact(pretty, Id::NULL.with(("api-pretty", rid.as_str())), Sense::click());
                    draw::text(ui, pretty.right(), pretty.top() + 4.0 * z, 14.0 * z, if ok { pick(app, "Formatar", "Format") } else { pick(app, "JSON inválido", "Invalid JSON") }, sans(11.0 * z, 500.0), if !ok { t.destructive } else if ph.hovered() { t.fg } else { t.fg_muted }, Align2::RIGHT_TOP, None);
                    if ok && ph.clicked() && let Some(p) = serde_json::from_str::<Value>(&b).ok().and_then(|j| serde_json::to_string_pretty(&j).ok()) {
                        requests[index]["body"] = json!(p);
                        changed = true;
                    }
                }
            }
        }
        _ => {
            if vars.is_empty() {
                hint(ui, area, pick(app, "Da coleção, uma por linha: nome=valor. Use {{nome}} no endereço, headers, body e auth.", "The collection's, one per line: name=value. Use {{name}} in the address, headers, body and auth."));
            }
            if field(ui, area, "vars", &mut vars, true) {
                changed = true;
            }
        }
    }
    // The answer: status, time and size; Body and Headers.
    let answer = Rect::from_min_max(Pos2::new(pane.left(), area.bottom() + 10.0 * z), pane.max);
    draw::rounded(ui, answer, 6.0 * z, t.fg.gamma_multiply(0.04), Stroke::new(z, t.border));
    let v = &found.value;
    if v.is_null() {
        draw::text(ui, answer.center().x, answer.center().y - 8.0 * z, 16.0 * z, pick(app, "Envie o request para ver a resposta (Ctrl+Enter no endereço)", "Send the request to see the answer (Ctrl+Enter in the address)"), sans(11.5 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(answer.width() - 20.0 * z));
    } else {
        let status = v["status"].as_str().unwrap_or_default();
        let ink = match status.as_bytes().first() { Some(b'2') => t.success, Some(b'3') => t.accent, Some(b'4') => t.warning, _ => t.destructive };
        let line = if status.is_empty() || status == "000" { v["error"].as_str().filter(|e| !e.is_empty()).unwrap_or("erro").to_owned() } else { status.to_owned() };
        let badge_w = draw::width(ui, &line, mono(11.0 * z)) + 14.0 * z;
        let badge = Rect::from_min_size(answer.min + Vec2::new(8.0, 6.0) * z, Vec2::new(badge_w.min(answer.width() - 16.0 * z), 20.0 * z));
        draw::fill(ui, badge, 5.0 * z, ink.gamma_multiply(0.18));
        draw::text(ui, badge.left() + 7.0 * z, badge.top() + 3.0 * z, 14.0 * z, &line, mono(11.0 * z), ink, Align2::LEFT_TOP, Some(badge.width() - 10.0 * z));
        let size = v["size"].as_u64().unwrap_or(0);
        let size = if size >= 1024 { format!("{:.1} KB", size as f64 / 1024.0) } else { format!("{size} B") };
        draw::text(ui, badge.right() + 10.0 * z, badge.top() + 3.0 * z, 14.0 * z, &format!("{:.0} ms · {size}", v["time"].as_f64().unwrap_or(0.0) * 1000.0), mono(11.0 * z), t.fg_muted, Align2::LEFT_TOP, None);
        let shown_id = Id::NULL.with(("api-answer-tab", &node));
        let mut shown: String = ui.data(|d| d.get_temp(shown_id)).unwrap_or_else(|| "body".into());
        let mut ax = answer.right() - 8.0 * z;
        for (k, label) in [("headers", "Headers"), ("body", "Body")] {
            let w = draw::width(ui, label, sans(11.0 * z, 600.0)) + 16.0 * z;
            let r = Rect::from_min_size(Pos2::new(ax - w, badge.top()), Vec2::new(w, 20.0 * z));
            ax = r.left() - 2.0 * z;
            let hit = ui.interact(r, Id::NULL.with(("api-answer-tab", &node, k)), Sense::click());
            if shown == k {
                draw::fill(ui, r, 5.0 * z, t.fg.gamma_multiply(0.08));
            }
            draw::text(ui, r.center().x, r.top() + 3.0 * z, 14.0 * z, label, sans(11.0 * z, 600.0), if shown == k { t.fg } else { t.fg_muted }, Align2::CENTER_TOP, None);
            if hit.clicked() {
                shown = k.to_owned();
            }
        }
        ui.data_mut(|d| d.insert_temp(shown_id, shown.clone()));
        let text = if shown == "headers" { v["headers"].as_str().unwrap_or_default().replace("\r\n", "\n") } else {
            let b = v["body"].as_str().unwrap_or_default();
            serde_json::from_str::<Value>(b).ok().and_then(|j| serde_json::to_string_pretty(&j).ok()).unwrap_or_else(|| b.to_owned())
        };
        let inner = Rect::from_min_max(answer.min + Vec2::new(8.0, 32.0) * z, answer.max - Vec2::splat(6.0 * z));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        egui::ScrollArea::both().id_salt(("api-answer", rid.as_str(), shown.as_str())).auto_shrink([false, false]).show(&mut child, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(text.chars().take(200_000).collect::<String>()).font(egui::FontId::monospace(11.0 * z)).color(t.fg)).extend().selectable(true));
        });
    }
    if let Some(note) = ui.data(|d| d.get_temp::<String>(note_id)) {
        draw::text(ui, list.left() + 10.0 * z, list.bottom() - 54.0 * z, 14.0 * z, &note, sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(list.width() - 20.0 * z));
    }
    if dh.clicked() {
        requests.remove(index);
        changed = true;
    }
    if changed || pick_now_set(&fields) {
        fields["requests"] = json!(requests);
        fields["variables"] = json!(vars);
        patch(app, card.workspace_id, &node, fields);
    }
}

fn pick_now_set(fields: &Value) -> bool {
    fields.get("picked").is_some()
}

/// The method's colour, the theme's (BUGS #269): a store theme or a light one reads them as its own.
fn method_color(t: &crate::theme::Theme, method: &str) -> Color32 {
    match method {
        "GET" => t.success,
        "POST" => t.warning,
        "PUT" | "PATCH" => t.accent,
        "DELETE" => t.destructive,
        _ => t.fg_muted,
    }
}

// ---- tool bar ------------------------------------------------------------------------------------------------------



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postman_and_openapi_collections_give_their_requests() {
        let postman = r#"{"info":{"name":"c"},"item":[{"name":"Pasta","item":[{"name":"Listar","request":{"method":"GET","url":{"raw":"https://api.x/v1/a"},"header":[{"key":"Accept","value":"json"},{"key":"X","value":"1","disabled":true}]}}]},
            {"name":"Criar","request":{"method":"POST","url":"https://api.x/v1/a","body":{"raw":"{\"a\":1}"}}}]}"#;
        let (r, _) = import(postman).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!((r[0]["name"].clone(), r[0]["url"].clone(), r[0]["headers"].clone()), (json!("Listar"), json!("https://api.x/v1/a"), json!("Accept: json")));
        assert_eq!((r[1]["method"].clone(), r[1]["body"].clone()), (json!("POST"), json!("{\"a\":1}")));
        let openapi = r#"{"openapi":"3.0.0","servers":[{"url":"https://api.y"}],"paths":{"/pets":{"get":{"summary":"Pets"},"post":{"operationId":"addPet"},"parameters":[]}}}"#;
        let (r, vars) = import(openapi).unwrap();
        let mut names: Vec<_> = r.iter().map(|x| format!("{} {} {}", x["method"].as_str().unwrap(), x["name"].as_str().unwrap(), fill(x["url"].as_str().unwrap(), &vars))).collect();
        names.sort();
        assert_eq!(names, ["GET Pets https://api.y/pets", "POST addPet https://api.y/pets"]);
        assert!(import("nope").is_err() && import("{}").is_err());
    }

    // BUGS #244: Postman's auth (inherited from the collection), variables and form bodies; curl gets them filled.
    #[test]
    fn postman_auth_and_variables_reach_curl() {
        let doc = r#"{"auth":{"type":"bearer","bearer":[{"key":"token","value":"{{tk}}"}]},"variable":[{"key":"base","value":"https://a.b"},{"key":"tk","value":"s3"}],
            "item":[{"name":"Login","request":{"method":"POST","url":"{{base}}/login","body":{"mode":"urlencoded","urlencoded":[{"key":"u","value":"x"},{"key":"p","value":"y"}]}}},
            {"name":"Key","request":{"method":"GET","url":"{{base}}/k","auth":{"type":"apikey","apikey":[{"key":"key","value":"api_key"},{"key":"value","value":"9"},{"key":"in","value":"query"}]}}}]}"#;
        let (r, vars) = import(doc).unwrap();
        assert_eq!(vars, "base=https://a.b\ntk=s3\n");
        let (args, body) = curl_args(&r[0], &vars);
        assert_eq!(body, "u=x&p=y");
        assert!(args.contains(&"Authorization: Bearer s3".to_string()) && args.contains(&"Content-Type: application/x-www-form-urlencoded".to_string()));
        assert_eq!(args.last().unwrap(), "https://a.b/login");
        let (args, body) = curl_args(&r[1], &vars);
        assert!(body.is_empty() && !args.iter().any(|a| a.starts_with("Authorization")));
        assert_eq!(args.last().unwrap(), "https://a.b/k?api_key=9");
        let basic = json!({ "method": "GET", "url": "https://x", "auth": { "type": "basic", "username": "a", "password": "b" }, "body": "{\"a\":1}", "bodyType": "json" });
        let (args, body) = curl_args(&basic, "");
        assert!(args.windows(2).any(|w| w == ["-u", "a:b"]) && body == "{\"a\":1}" && args.contains(&"Content-Type: application/json".to_string()));
    }
}
