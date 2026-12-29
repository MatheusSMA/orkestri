// The screen of one terminal, in the place of xterm.js (6.0, DOM renderer) and @xterm/addon-fit (0.11) as
// ui/src/terminal-pool.js sets them up: the grid of the terminal's own screen (ork-pty keeps it, an alacritty Term)
// drawn in cells, the cursor, a selection, the scrollback under the wheel, and the keys typed sent as xterm sends them.
use eframe::egui::{
    self, Color32, CursorIcon, Event, FontFamily, FontId, Id, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
    text::{LayoutJob, TextFormat},
};
use ork_pty::Manager;
use ork_pty::alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line, Point},
    term::{Term, TermMode, cell::{Cell, Flags}, color::Colors},
    vte::ansi::{Color, CursorShape, NamedColor},
};

/// The width xterm keeps free for its scroll bar (addon-fit: `overviewRuler?.width || 14`).
pub const SCROLLBAR: f32 = 14.0;
// Cascadia Mono (OS/2 typo metrics, as draw.rs): the line box of a row and where the baseline sits in it.
const ASCENT: f32 = 1900.0 / 2048.0;
const DESCENT: f32 = 480.0 / 2048.0;
// xterm's defaults for what the pool's theme does not set: the cursor, the text under a block cursor, the selection.
const CURSOR: Color32 = Color32::WHITE;
const CURSOR_ACCENT: Color32 = Color32::BLACK;
const SELECTION: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 77);

/// The look of a screen: the pool's options for this terminal (its font size, the theme's paper and ink, the padding
/// preference, copy-on-select).
#[derive(Clone, Copy, Default)]
pub struct Look {
    pub font_size: f32,
    pub background: Color32,
    pub foreground: Color32,
    /// `terminalPadding` { horizontal, vertical }, css px.
    pub padding: Vec2,
    pub copy_on_select: bool,
    /// Own (BUGS #118): the paper is already painted (a backdrop lies under the text).
    pub bare: bool,
    /// Own (BUGS #164): the program pastes a picture on Alt+V (Claude Code on Windows), not on ^V.
    pub alt_image_paste: bool,
    /// Own (BUGS #640): it runs on another computer: what its program copies goes to that one's clipboard.
    pub far: bool,
}

/// What one screen keeps between frames (xterm's viewport and selection).
#[derive(Default)]
pub struct View {
    /// Rows above the live screen that are shown (xterm: ybase - ydisp).
    scroll: usize,
    /// The history size last seen: when output pushes rows into it, a scrolled view and the selection follow their rows.
    history: usize,
    /// The part of a row the wheel has moved and not yet scrolled.
    wheel: f32,
    /// The selection between two cell boundaries (anchor, head), in grid lines (history is negative).
    selection: Option<(Point, Point)>,
    /// When the cursor last started its blink (xterm restarts it with every row it draws again).
    blink: f64,
    scrolled_at: f64,
    focused: bool,
    /// xterm draws no cursor until the screen was first focused, typed in, or switched to the other screen
    /// (`isCursorInitialized`): the reference's terminals that were never pressed show none.
    cursor_shown: bool,
    /// The ink and paper last told to the terminal (what it answers a program asking for them).
    told: Option<(Color32, Color32)>,
    /// The cursor's cell on screen when last drawn (the picker of cards/terminal/mention.rs opens at it).
    cursor_cell: Option<Rect>,
    /// Own (BUGS #160): the text pressed with Ctrl (its logical line, and the char pressed), for a picture it names.
    pub ctrl_pressed: Option<(String, usize)>,
    /// Own (BUGS #180): Ctrl+V was down last frame; where copied files are read (the system's clipboard; a test's own).
    paste_down: bool,
    pub files: Option<fn() -> Vec<String>>,
    /// Own (BUGS #426): the cell the pointer's motion was last reported at (a program that asked for every motion).
    mouse_cell: Option<(usize, usize)>,
    /// Own (BUGS #635): the size last asked of the other computer, and when.
    sized: Option<((usize, usize), f64)>,
}

/// The id that holds a terminal's keyboard focus (pool.focus gives it).
/// Own (owner request 2026-11-24, BUGS #222): the rows of an agent's own input box at the bottom of its screen, so the
/// docked bar stands in for it and covers just those: Claude Code's box (its `❯` line between two rules of ─), Codex's
/// `›` block (the line and the blank lines round it). What is under them (the permission mode, the model, the chat's
/// name) stays. The lowest such line in the lower two thirds; a menu's choice (`❯ 1. Yes`, `› 2. Skip`) is not an
/// input, so a question on the screen stays seen.
pub fn agent_input_rows(lines: &[String], program: &str) -> Option<(usize, usize)> {
    let rows = lines.len();
    let choice = |rest: &str| rest.trim_start().chars().next().is_some_and(|c| c.is_ascii_digit()) && rest.trim_start().chars().nth(1).is_some_and(|c| c == '.' || c.is_ascii_digit());
    let (mark, boxed) = match program { "claude" => ('\u{276f}', true), "codex" => ('\u{203a}', false), _ => return None };
    let p = (0..rows).rev().find(|&r| lines[r].trim_start().strip_prefix(mark).is_some_and(|rest| !choice(rest)))?;
    let rule = |l: &str| { let t = l.trim(); t.chars().count() >= 10 && t.chars().all(|c| c == '\u{2500}') };
    let blank = |l: &str| l.trim().is_empty();
    let (top, bottom) = if boxed {
        (p.checked_sub(1).filter(|&a| rule(&lines[a]))?, (p + 1..rows).find(|&r| rule(&lines[r]))?)
    } else {
        let top = if p > 0 && blank(&lines[p - 1]) { p - 1 } else { p };
        (top, (p + 1..rows).find(|&r| blank(&lines[r])).unwrap_or(p))
    };
    (top >= rows / 3).then_some((top, bottom))
}

/// Own (owner report 2026-11-26, BUGS #330): a question an agent asks on its screen and waits on (Claude Code's
/// permission prompt and AskUserQuestion, Codex's approval, a trust prompt): the lines over its numbered choices, each
/// choice with the lines under it, and the one marked chosen (`❯` / `›`). The chat view and Wire show it as buttons.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub question: Vec<String>,
    pub choices: Vec<(String, String)>,
    pub at: usize,
    /// The question shown in Claude Code's row of questions (`View::painted_tab`), when the screen has that row.
    pub tab: Option<usize>,
}

/// The marks of Claude Code's row of questions ("← ☐ Um  ☒ Dois  ✔ Submit →"), one per question and one for Submit.
pub const TAB_MARKS: [char; 7] = ['☐', '□', '☒', '☑', '■', '✔', '✓'];

/// Own (owner report 2026-12-04, BUGS #504): the tab painted on a background in a row of questions, counted by its
/// marks: Claude Code tells the current one only by colour (`backgroundColor: "permission"`), never by its text.
pub fn painted_tab(cells: &[(char, bool)]) -> Option<usize> {
    let text: String = cells.iter().map(|c| c.0).collect();
    let tabs = tab_row(&text)?;
    let painted = cells.iter().position(|c| c.1 && !c.0.is_whitespace())?;
    tabs.iter().rposition(|t| t.2 <= painted)
}

/// Claude Code's row of questions: each question's name, whether it is answered and the column it starts at; Submit
/// last, its name cleared. Two shapes: "← ☐ Um  ☒ Dois  ✔ Submit →" and, since 2.1.3xx (owner report 2026-12-14,
/// BUGS #559), "Ask  Um ✔   Dois   Submit" (no marks, an answered one ends with ✔).
pub fn tab_row(line: &str) -> Option<Vec<(String, bool, usize)>> {
    let chars: Vec<char> = line.chars().collect();
    let t = line.trim();
    let mut tabs: Vec<(String, bool, usize)> = vec![];
    if t.starts_with('←') && t.ends_with('→') {
        for (i, c) in chars.iter().enumerate() {
            if TAB_MARKS.contains(c) { tabs.push((String::new(), !matches!(c, '☐' | '□'), i)); } else if *c != '→' && let Some(t) = tabs.last_mut() { t.0.push(*c); }
        }
    } else if t.starts_with("Ask  ") && t.ends_with("Submit") {
        // Words split by two spaces or more; the first, "Ask", is the row's title.
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == ' ' { i += 1; continue; }
            let start = i;
            while i < chars.len() && !(chars[i] == ' ' && chars.get(i + 1).is_none_or(|c| *c == ' ')) { i += 1; }
            let word: String = chars[start..i].iter().collect();
            let answered = word.ends_with(['✔', '✓']);
            tabs.push((word.trim_end_matches(['✔', '✓']).to_owned(), answered, start));
        }
        tabs.remove(0);
    } else {
        return None;
    }
    for t in &mut tabs { t.0 = t.0.trim().to_owned(); }
    if let Some(last) = tabs.last_mut().filter(|t| matches!(t.0.as_str(), "Submit" | "Enviar")) { last.0.clear(); }
    (tabs.len() > 1).then_some(tabs)
}

pub fn menu_on_screen(lines: &[String]) -> Option<Menu> {
    let clean = |l: &str| l.trim_matches(|c: char| c.is_whitespace() || "│┃".contains(c)).to_owned();
    // A frame or a drawing (rules, box edges, the welcome's art): few letters among its signs.
    let rule = |l: &str| {
        let t: Vec<char> = clean(l).chars().filter(|c| !c.is_whitespace()).collect();
        !t.is_empty() && (t.iter().all(|c| "─━═╭╮╰╯┌┐└┘-".contains(*c)) || (t.len() >= 4 && t.iter().filter(|c| c.is_alphanumeric()).count() * 3 < t.len()))
    };
    let choice = |l: &str| -> Option<(bool, usize, String)> {
        let t = clean(l);
        let (marked, rest) = match t.strip_prefix(['\u{276f}', '\u{203a}', '>']) { Some(r) => (true, r.trim_start()), None => (false, t.as_str()) };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let label = rest[digits.len()..].strip_prefix(". ")?.trim();
        if label.is_empty() { return None; }
        Some((marked, digits.parse().ok()?, label.to_owned()))
    };
    let (first, mut choices, at) = numbered(lines, &choice, &clean, &rule).or_else(|| plain(lines, &choice))?;
    // An input box under it: the menu is past, the agent waits on its prompt.
    if choices.len() < 2 || ["claude", "codex"].iter().any(|p| agent_input_rows(lines, p).is_some_and(|(_, bottom)| bottom >= first)) {
        return None;
    }
    // The last choice's lines: the keys' hint ("Enter to select · …") is not its own.
    if let Some(last) = choices.last_mut() {
        let lower = last.1.to_lowercase();
        if ["enter to", "esc to", "press enter"].iter().any(|k| lower.contains(k)) { last.1.clear(); }
    }
    // The question: the lines over the first choice, up to a frame or 10 lines.
    let mut question: Vec<String> = (first.saturating_sub(10)..first).rev().take_while(|&r| !rule(&lines[r])).map(|r| clean(&lines[r])).collect();
    question.reverse();
    while question.first().is_some_and(String::is_empty) { question.remove(0); }
    while question.last().is_some_and(String::is_empty) { question.pop(); }
    question.dedup_by(|a, b| a.is_empty() && b.is_empty());
    Some(Menu { question, choices, at, tab: None })
}

type Choice<'a> = &'a dyn Fn(&str) -> Option<(bool, usize, String)>;

/// Numbered choices (`❯ 1. Yes`): up to choice 1, then down while the numbers follow; other lines between are the
/// choice's own (at most 4). Answers the first choice's row, the choices, the marked one.
fn numbered(lines: &[String], choice: Choice, clean: &dyn Fn(&str) -> String, rule: &dyn Fn(&str) -> bool) -> Option<(usize, Vec<(String, String)>, usize)> {
    let marked = (lines.len() / 3..lines.len()).rev().find(|&r| choice(&lines[r]).is_some_and(|c| c.0))?;
    let mut first = marked;
    while choice(&lines[first]).is_some_and(|c| c.1 > 1) {
        first = (first.saturating_sub(5)..first).rev().find(|&r| choice(&lines[r]).is_some())?;
    }
    let (mut choices, mut at, mut r, mut gap) = (vec![], 0, first, 0);
    while r < lines.len() && gap <= 4 {
        match choice(&lines[r]) {
            Some((mark, n, label)) if n == choices.len() + 1 => {
                if mark { at = choices.len(); }
                choices.push((label, String::new()));
                gap = 0;
            }
            Some(_) => break,
            None if !rule(&lines[r]) && !clean(&lines[r]).is_empty() && gap < 4 => {
                let detail: &mut String = &mut choices.last_mut().unwrap().1;
                if !detail.is_empty() { detail.push(' '); }
                detail.push_str(&clean(&lines[r]));
                gap += 1;
            }
            None => gap += 1,
        }
        r += 1;
    }
    Some((first, choices, at))
}

/// A list without numbers (Claude Code's pickers: the theme, /model): the line marked `❯` / `›` and the lines next to it
/// whose text starts where its label does (after a `✓`), with no blank line between.
fn plain(lines: &[String], choice: Choice) -> Option<(usize, Vec<(String, String)>, usize)> {
    let start = |l: &str| l.chars().position(|c| !" │┃".contains(c));
    let marked = (lines.len() / 3..lines.len()).rev().find(|&r| {
        let t = lines[r].trim_start_matches([' ', '│', '┃']);
        t.starts_with(['\u{276f}', '\u{203a}']) && t.chars().nth(1) == Some(' ') && t.chars().skip(2).any(|c| !c.is_whitespace()) && choice(&lines[r]).is_none()
    })?;
    let chars: Vec<char> = lines[marked].chars().collect();
    let label = (start(&lines[marked])? + 1..chars.len()).find(|&i| chars[i] != ' ')?;
    let after_tick = if chars[label] == '\u{2713}' { (label + 1..chars.len()).find(|&i| chars[i] != ' ')? } else { label };
    let sibling = |r: usize| start(&lines[r]).is_some_and(|s| s == label || s == after_tick) && lines[r].trim_start_matches([' ', '│', '┃']).chars().next().is_some_and(|c| !"\u{276f}\u{203a}".contains(c));
    let first = (0..marked).rev().take_while(|&r| sibling(r)).last().unwrap_or(marked);
    let last = (marked + 1..lines.len()).take_while(|&r| sibling(r)).last().unwrap_or(marked);
    let name = |r: usize| lines[r].trim_matches(|c: char| c.is_whitespace() || "│┃\u{276f}\u{203a}".contains(c)).trim_start_matches('\u{2713}').trim().to_owned();
    Some((first, (first..=last).map(|r| (name(r), String::new())).collect(), marked - first))
}

/// Choice `pick` of a menu whose `at` is marked: the arrows to it, then Enter, a key at a time (an agent reads a chunk
/// of several keys as one unknown key).
/// Own (owner report 2026-11-27, BUGS #346): with `text`, the choice is one that takes words ("Type something."): the
/// arrows reach it, the words are typed into it, then Enter.
pub fn choose(manager: &Manager, id: &str, at: usize, pick: usize, text: Option<String>) {
    let (manager, id) = (manager.clone(), id.to_owned());
    std::thread::spawn(move || {
        let key = if pick < at { "\x1b[A" } else { "\x1b[B" };
        for _ in 0..pick.abs_diff(at) {
            let _ = manager.write(&id, key);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
            std::thread::sleep(std::time::Duration::from_millis(120));
            let _ = manager.write(&id, &text.replace(['\r', '\n'], " "));
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        let _ = manager.write(&id, "\r");
    });
}

pub fn focus_id(terminal_id: &str) -> Id {
    Id::NULL.with(("ork-terminal-screen", terminal_id))
}

/// The cell of `font_size` css px at `ppp` device pixels per css px: the font's own width cut to whole device pixels
/// (terminal-pool.js `wholeCells`), and the line of the font rounded to them.
/// Measured: the reference draws 13 px Cascadia Mono in cells of 7 by 15 at scale 1.
pub fn cell_size(ui: &egui::Ui, font_size: f32) -> Vec2 {
    let ppp = ui.ctx().pixels_per_point();
    let advance = ui.fonts_mut(|fonts| fonts.glyph_width(&FontId::new(font_size, FontFamily::Monospace), 'W'));
    cell_of(advance, font_size, ppp)
}

fn cell_of(advance: f32, font_size: f32, ppp: f32) -> Vec2 {
    let width = (advance * ppp).floor() / ppp;
    Vec2::new(if width > 0.0 { width } else { advance }, (font_size * (ASCENT + DESCENT) * ppp).round() / ppp)
}

/// addon-fit `proposeDimensions`: whole cells in the screen's box (css px, cut to whole px as `parseInt` does) less the
/// padding and the scroll bar; at least 2 columns and 1 row.
/// Own (BUGS #178): `size` comes from a rect on screen divided by the zoom, off by a float's error that
/// changes with where the canvas puts the card (1760 came back 1759.9999): rounded to 1/64 px before it is cut.
pub fn fit(size: Vec2, cell: Vec2, padding: Vec2) -> (usize, usize) {
    let size = (size * 64.0).round() / 64.0;
    let (width, height) = (size.x.max(0.0).trunc() - 2.0 * padding.x.trunc() - SCROLLBAR, size.y.trunc() - 2.0 * padding.y.trunc());
    ((width / cell.x).floor().max(2.0) as usize, (height / cell.y).floor().max(1.0) as usize)
}

/// What xterm sends for a key pressed with `m` (Keyboard.ts `evaluateKeyboardEvent`); None for a key it leaves to the
/// text it types (letters, digits, signs) or does nothing with. `app_cursor`: the program asked for application cursor keys.
pub fn key_bytes(key: Key, m: Modifiers, app_cursor: bool) -> Option<String> {
    let n = m.shift as u8 | (m.alt as u8) << 1 | (m.ctrl as u8) << 2;
    let esc = |s: &str| format!("\x1b{s}");
    let cursor = |c: char| if n > 0 { esc(&format!("[1;{}{c}", n + 1)) } else if app_cursor { esc(&format!("O{c}")) } else { esc(&format!("[{c}")) };
    let tilde = |code: u8| if n > 0 { esc(&format!("[{code};{}~", n + 1)) } else { esc(&format!("[{code}~")) };
    let function = |c: char| if n > 0 { esc(&format!("[1;{}{c}", n + 1)) } else { esc(&format!("O{c}")) };
    Some(match key {
        Key::Backspace => {
            let erase = if m.ctrl { "\x08" } else { "\x7f" };
            if m.alt { esc(erase) } else { erase.into() }
        }
        Key::Tab => if m.shift { esc("[Z") } else { "\t".into() },
        // Own (BUGS #170): Ctrl+Enter and Shift+Enter are Ctrl+J, the agents' new line.
        Key::Enter => if m.alt { esc("\r") } else if m.ctrl || m.shift { "\n".into() } else { "\r".into() },
        Key::Escape => if m.alt { esc("\x1b") } else { "\x1b".into() },
        Key::ArrowLeft => cursor('D'),
        Key::ArrowRight => cursor('C'),
        Key::ArrowUp => cursor('A'),
        Key::ArrowDown => cursor('B'),
        Key::Home => cursor('H'),
        Key::End => cursor('F'),
        Key::Insert if !m.shift && !m.ctrl => esc("[2~"),
        Key::Delete => tilde(3),
        Key::PageUp if !m.shift => if m.ctrl { tilde(5) } else { esc("[5~") },
        Key::PageDown if !m.shift => if m.ctrl { tilde(6) } else { esc("[6~") },
        Key::F1 => function('P'),
        Key::F2 => function('Q'),
        Key::F3 => function('R'),
        Key::F4 => function('S'),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        _ if m.ctrl && !m.shift && !m.alt => {
            let code = match key {
                Key::Space => 0,
                Key::Num8 => 0x7f,
                Key::OpenBracket => 0x1b,
                Key::Backslash => 0x1c,
                Key::CloseBracket => 0x1d,
                Key::Num3 | Key::Num4 | Key::Num5 | Key::Num6 | Key::Num7 => 27 + key.name().as_bytes()[0] - b'3',
                _ => match key.name().as_bytes() {
                    [letter @ b'A'..=b'Z'] => letter - 64,
                    _ => return None,
                },
            };
            (code as char).to_string()
        }
        _ => return None,
    })
}

/// A path as a shell and the agents read one.
pub fn quoted(path: &str) -> String { format!("'{}'", path.replace('\'', r"'\''")) }

/// What a paste sends (xterm `prepareTextForTerminal` + `bracketTextForPaste`): line ends as carriage returns, wrapped
/// in the paste brackets when the program asked for them.
pub fn paste_bytes(text: &str, bracketed: bool) -> String {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed { format!("\x1b[200~{text}\x1b[201~") } else { text }
}

/// Colour `index` of xterm's 256 (ork-pty keeps the table: it also answers programs that ask for a colour).
pub fn palette(index: u8) -> Color32 {
    let [r, g, b] = ork_pty::manager::palette(index);
    Color32::from_rgb(r, g, b)
}

struct Paint<'a> {
    look: &'a Look,
    colors: &'a Colors,
}

impl Paint<'_> {
    fn indexed(&self, index: usize) -> Color32 {
        match self.colors[index] {
            Some(rgb) => Color32::from_rgb(rgb.r, rgb.g, rgb.b),
            None => palette(index as u8),
        }
    }
    fn named(&self, named: NamedColor, fg: bool) -> Color32 {
        let own = self.colors[named as usize].map(|rgb| Color32::from_rgb(rgb.r, rgb.g, rgb.b));
        match named as usize {
            index @ 0..=15 => self.indexed(index),
            _ => own.unwrap_or(match named {
                NamedColor::Background => self.look.background,
                NamedColor::Cursor => CURSOR,
                _ if fg => self.look.foreground,
                _ => self.look.background,
            }),
        }
    }
    /// The ink and paper of a cell, as the DOM renderer gives them: bold text of the first eight colours in their bright
    /// ones (drawBoldTextInBrightColors), dim text at half its opacity, inverse swaps the two.
    fn colours(&self, cell: &Cell) -> (Color32, Color32) {
        let bold = cell.flags.contains(Flags::BOLD);
        let mut fg = match cell.fg {
            Color::Named(named) if bold && (named as usize) < 8 => self.indexed(named as usize + 8),
            Color::Named(named) => self.named(named, true),
            Color::Indexed(index) if bold && index < 8 => self.indexed(index as usize + 8),
            Color::Indexed(index) => self.indexed(index as usize),
            Color::Spec(rgb) => Color32::from_rgb(rgb.r, rgb.g, rgb.b),
        };
        let mut bg = match cell.bg {
            Color::Named(named) => self.named(named, false),
            Color::Indexed(index) => self.indexed(index as usize),
            Color::Spec(rgb) => Color32::from_rgb(rgb.r, rgb.g, rgb.b),
        };
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if cell.flags.contains(Flags::DIM) {
            fg = fg.gamma_multiply(0.5);
        }
        (fg, bg)
    }
}

fn ordered(a: Point, b: Point) -> (Point, Point) {
    if (a.line, a.column) <= (b.line, b.column) { (a, b) } else { (b, a) }
}

/// How much smaller a terminal of `whole` points is drawn to fit in `place`: 1 when it does.
fn whole_in(place: Vec2, whole: Vec2) -> f32 { (place.x / whole.x).min(place.y / whole.y).min(1.0) }

/// Whether a terminal two computers show is used on this one now: pressed, come back to, or typed in. Own (owner report
/// 2026-12-29, BUGS #671): `focused` is the keyboard's and the window's both. A window left behind with a terminal chosen
/// counted as in use on every frame, and took its size back after each key typed on the other computer.
fn used_here(pressed: bool, focused: bool, was_focused: bool, typed: bool) -> bool { pressed || focused && (!was_focused || typed) }

impl View {
    /// Draws the screen of terminal `id` in `rect` (on screen; `zoom` points per css px), fits the terminal to it, and
    /// while it has the keyboard sends what is typed. Nothing is drawn but the paper when the terminal does not run.
    /// The terminal sized to `rect` (its columns and rows); its cell's size. Own (owner report 2026-12-08, BUGS #531): all
    /// a terminal in chat mode needs of its screen, which the chat covers.
    pub fn fit_to(ui: &egui::Ui, rect: Rect, zoom: f32, id: &str, manager: &Manager, look: &Look) -> Vec2 {
        let cell = cell_size(ui, look.font_size);
        // The fit is computed in the card's own px, as the browser computes it under the canvas's scale.
        if rect.width() / zoom >= 20.0 && rect.height() / zoom >= 20.0 {
            let (cols, rows) = fit(rect.size() / zoom, cell, look.padding);
            let now = manager.with_screen(id, |term| (term.grid().columns(), term.grid().screen_lines()));
            if now.is_some_and(|now| now != (cols, rows)) && !crate::coop::sized(id, manager) {
                let _ = manager.resize(id, cols as i64, rows as i64);
            }
        }
        cell
    }

    /// Own (BUGS #635): a terminal two computers show has one size: of the last one to use it. Answers the zoom to draw it
    /// at: smaller where the other's size does not fit.
    fn shared(&mut self, ui: &egui::Ui, rect: Rect, zoom: f32, id: &str, manager: &Manager, look: &Look, cell: Vec2, keyboard: bool, response: &egui::Response) -> f32 {
        let far = crate::coop::of(id).is_some();
        if !far && !crate::coop::sized(id, manager) || rect.width() / zoom < 20.0 || rect.height() / zoom < 20.0 { return zoom; }
        let typed = ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { .. } | Event::Text(_) | Event::Paste(_))));
        let used = used_here(response.is_pointer_button_down_on(), response.has_focus(), self.focused, typed);
        if !far && used { crate::coop::unsize(id); return zoom; }
        let Some(now) = manager.with_screen(id, |term| (term.grid().columns(), term.grid().screen_lines())) else { return zoom };
        let here = fit(rect.size() / zoom, cell, look.padding);
        // A wider place (the simple view) takes its size at once; a smaller one only when used, or a look would shrink the
        // screen of who works there. A column of difference is the fonts' rounding.
        let time = ui.input(|i| i.time);
        let moved = self.sized.is_none_or(|(was, _)| was != here) && (keyboard || here.0 > now.0 + 2);
        if far && now != here && (used || moved) {
            if self.sized.is_none_or(|(_, at)| time - at > 0.15) {
                self.sized = Some((here, time));
                crate::coop::size(id, here.0, here.1);
            } else { ui.ctx().request_repaint_after(std::time::Duration::from_millis(160)); }
        }
        let whole = Vec2::new(now.0 as f32, now.1 as f32) * cell + look.padding * 2.0;
        zoom * whole_in(rect.size() / zoom, whole)
    }

    pub fn show(&mut self, ui: &mut egui::Ui, rect: Rect, zoom: f32, id: &str, manager: &Manager, look: &Look) -> egui::Response {
        let focus = focus_id(id);
        let response = ui.interact(rect, focus, Sense::click_and_drag()).on_hover_cursor(CursorIcon::Text);
        if !look.bare {
            ui.painter().rect_filled(rect, 0.0, look.background);
        }
        let cell = Self::fit_to(ui, rect, zoom, id, manager, look);
        if self.told != Some((look.foreground, look.background)) {
            self.told = Some((look.foreground, look.background));
            let rgb = |c: Color32| [c.r(), c.g(), c.b()];
            manager.set_theme(id, rgb(look.foreground), rgb(look.background));
        }
        let time = ui.input(|i| i.time);
        if (response.is_pointer_button_down_on() || response.clicked() || response.drag_started()) && !response.has_focus() {
            response.request_focus();
        }
        // The keyboard is the widget's (keys only come while the window has it); the cursor's look follows the window too.
        let keyboard = ui.memory(|m| m.has_focus(focus));
        let focused = response.has_focus();
        if keyboard {
            // Tab, the arrows and Escape belong to the terminal, not to egui's moving between widgets.
            ui.memory_mut(|m| m.set_focus_lock_filter(focus, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
            // Own (BUGS #204): egui locks them only from the frame after the focus came; a frame now, before the next key
            // (else the first arrow moved the focus to the composer's field).
            if !self.focused {
                ui.ctx().request_repaint();
            }
        }
        let zoom = self.shared(ui, rect, zoom, id, manager, look, cell, keyboard, &response);
        let screen = Rect::from_min_size(rect.min + look.padding.floor() * zoom, Vec2::ZERO);
        let painter = ui.painter_at(rect);
        let mut send = String::new();
        let mut copied = None;
        manager.with_screen(id, |term| {
            let grid = term.grid();
            let (cols, rows, history) = (grid.columns(), grid.screen_lines(), grid.history_size());
            let mode = *term.mode();
            // Output that pushed rows into the history moves what they hold up by as many rows.
            let pushed = history.saturating_sub(self.history);
            self.history = history;
            if self.scroll > 0 {
                self.scroll += pushed;
            }
            self.scroll = self.scroll.min(history);
            if let Some((a, b)) = &mut self.selection {
                a.line = Line(a.line.0 - pushed as i32);
                b.line = Line(b.line.0 - pushed as i32);
            }
            if keyboard || mode.contains(TermMode::ALT_SCREEN) {
                self.cursor_shown = true;
            }
            if focused != self.focused {
                self.focused = focused;
                self.blink = time;
                if mode.contains(TermMode::FOCUS_IN_OUT) {
                    send.push_str(if focused { "\x1b[I" } else { "\x1b[O" });
                }
            }
            let screen = Rect::from_min_size(screen.min, Vec2::new(cols as f32, rows as f32) * cell * zoom);
            let scroll = self.scroll as i32;
            let cursor = grid.cursor.point;
            self.cursor_cell = Some(Rect::from_min_size(screen.min + Vec2::new(cursor.column.0 as f32, (cursor.line.0 + scroll) as f32) * cell * zoom, cell * zoom));
            let at = |p: Pos2| {
                let column = ((p.x - screen.left()) / (cell.x * zoom)).round().clamp(0.0, cols as f32) as usize;
                let row = ((p.y - screen.top()) / (cell.y * zoom)).floor().clamp(0.0, rows as f32 - 1.0) as i32;
                Point::new(Line(row - scroll), Column(column))
            };
            let cell_at = |p: Point| Point::new(p.line, Column(p.column.0.min(cols - 1)));

            // Own (owner report 2026-11-30, BUGS #426): a program that asked for the mouse (htop, lazygit, a menu) gets a
            // click of the left or middle button as xterm reports it, where it was, each click of a double one too; a drag
            // stays the selection below (owner's choice: the agents' text is copied by dragging) and Shift keeps the click
            // the terminal's; asked for every motion (1003), it gets the pointer's moves, once per cell.
            let (shift, alt, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt, i.modifiers.ctrl));
            let mouse = mode.intersects(TermMode::MOUSE_MODE) && !shift;
            let report_cell = |p: Pos2| (((p.x - screen.left()) / (cell.x * zoom)).floor().clamp(0.0, cols as f32 - 1.0) as usize + 1,
                ((p.y - screen.top()) / (cell.y * zoom)).floor().clamp(0.0, rows as f32 - 1.0) as usize + 1);
            let held = if alt { 8 } else { 0 } + if ctrl { 16 } else { 0 };
            // Own (owner report 2026-12-22, BUGS #640): of another computer's terminal the drag, the word and the line are
            // selected here and copied to this computer: its program would copy them to its own.
            let own = look.far && (response.double_clicked() || response.triple_clicked());
            let clicks: Vec<u8> = [(PointerButton::Primary, 0), (PointerButton::Middle, 1)].into_iter().filter(|(b, _)| mouse && !own && response.clicked_by(*b)).map(|(_, n)| n + held).collect();
            if let Some(pos) = response.interact_pointer_pos().filter(|_| !clicks.is_empty()) {
                if look.far { self.selection = None; }
                let (col, row) = report_cell(pos);
                for button in clicks {
                    for release in [false, true] {
                        send.push_str(&mouse_report(mode.contains(TermMode::SGR_MOUSE), button, release, col, row).unwrap_or_default());
                    }
                }
            } else if mode.contains(TermMode::MOUSE_MOTION) && !shift && response.hovered() && !ui.input(|i| i.pointer.any_down())
                && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            {
                let at = report_cell(pos);
                if self.mouse_cell != Some(at) {
                    self.mouse_cell = Some(at);
                    send.push_str(&mouse_report(mode.contains(TermMode::SGR_MOUSE), 35 + held, false, at.0, at.1).unwrap_or_default());
                }
            }
            // Own (owner report 2026-12-16, BUGS #576): a program that asked for the drags too (1002, 1003: Codex selects and
            // copies its transcript itself, and scrolls it under the pointer) gets the left button's drag as xterm reports it:
            // the press where it began, each cell it moves to held (32), the release. The Orkestri selection laid over it
            // was never Codex's and stayed where the screen was when Codex scrolled the text under it.
            let drags = mouse && !look.far && mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION);
            if drags && (response.dragged_by(PointerButton::Primary) || response.drag_stopped_by(PointerButton::Primary))
                && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
            {
                let sgr = mode.contains(TermMode::SGR_MOUSE);
                if response.drag_started() {
                    let (col, row) = report_cell(ui.input(|i| i.pointer.press_origin()).unwrap_or(pos));
                    send.push_str(&mouse_report(sgr, held, false, col, row).unwrap_or_default());
                    self.mouse_cell = Some((col, row));
                    self.selection = None;
                }
                let (col, row) = report_cell(pos);
                if response.drag_stopped() {
                    send.push_str(&mouse_report(sgr, held, true, col, row).unwrap_or_default());
                } else if self.mouse_cell != Some((col, row)) {
                    self.mouse_cell = Some((col, row));
                    send.push_str(&mouse_report(sgr, 32 + held, false, col, row).unwrap_or_default());
                }
            }
            // The pointer: a press and drag selects, two presses a word, three a line; a press alone clears it.
            if let Some(pos) = response.interact_pointer_pos().filter(|_| !(mouse && !own && response.clicked()) && !(drags && (response.dragged() || response.drag_stopped()))) {
                if response.triple_clicked() {
                    let p = cell_at(at(pos));
                    self.selection = Some((term.line_search_left(p), Point::new(term.line_search_right(p).line, Column(cols))));
                } else if response.double_clicked() {
                    let p = cell_at(at(pos));
                    let right = term.semantic_search_right(p);
                    self.selection = Some((term.semantic_search_left(p), Point::new(right.line, Column(right.column.0 + 1))));
                } else if response.drag_started() {
                    // From where the button went down: egui calls it a drag only once the pointer moved a few points on.
                    let start = at(ui.input(|i| i.pointer.press_origin()).unwrap_or(pos));
                    self.selection = Some((start, at(pos)));
                } else if response.dragged() {
                    if let Some((_, head)) = &mut self.selection {
                        *head = at(pos);
                    }
                } else if response.clicked() {
                    self.selection = None;
                    if ui.input(|i| i.modifiers.command || i.events.iter().any(|e| matches!(e, Event::PointerButton { modifiers, .. } if modifiers.command))) {
                        let p = cell_at(at(pos));
                        let (from, to) = (term.line_search_left(p), term.line_search_right(p));
                        let offset = (p.line.0 - from.line.0).max(0) as usize * cols + p.column.0 - from.column.0.min(p.column.0);
                        self.ctrl_pressed = Some((term.bounds_to_string(from, to), offset));
                    }
                }
            }
            let ended = response.drag_stopped() || response.double_clicked() || response.triple_clicked();
            // Of another computer it is always copied: that one's preference, or its program, copied there.
            if ended && (look.copy_on_select || look.far) {
                copied = self.selected(term);
            }

            // The wheel scrolls the history; with no history (the other screen a program draws on) it is the arrow keys.
            // With Control (a trackpad's pinch too) it zooms the canvas instead (BUGS #512).
            if response.hovered() {
                let px: f32 = ui.input(|i| i.events.iter().map(|e| match e {
                    Event::MouseWheel { modifiers, .. } if modifiers.ctrl => 0.0,
                    Event::MouseWheel { unit: MouseWheelUnit::Line, delta, .. } => delta.y * 100.0,
                    Event::MouseWheel { unit: MouseWheelUnit::Page, delta, .. } => delta.y * rows as f32 * cell.y,
                    Event::MouseWheel { unit: MouseWheelUnit::Point, delta, .. } => delta.y / zoom,
                    _ => 0.0,
                }).sum());
                if px != 0.0 {
                    self.wheel += px / cell.y;
                    let whole = self.wheel.trunc();
                    self.wheel -= whole;
                    if mode.intersects(TermMode::MOUSE_MODE) && !shift {
                        if look.far { self.selection = None; } // the program moves the text under it
                        // Own (owner report 2026-11-23, BUGS #149): a program that asked for the mouse (Codex owns its transcript and
                        // scrolls it itself, vim, htop) gets the wheel as the report xterm sends, where the pointer is; with Shift
                        // held, as in xterm, the terminal keeps it.
                        let pointer = ui.input(|i| i.pointer.hover_pos()).unwrap_or(screen.min);
                        let col = ((pointer.x - screen.left()) / (cell.x * zoom)).floor().clamp(0.0, cols as f32 - 1.0) as usize + 1;
                        let row = ((pointer.y - screen.top()) / (cell.y * zoom)).floor().clamp(0.0, rows as f32 - 1.0) as usize + 1;
                        if let Some(report) = mouse_report(mode.contains(TermMode::SGR_MOUSE), if whole > 0.0 { 64 } else { 65 } + held, false, col, row) {
                            send.push_str(&report.repeat(whole.abs() as usize));
                        }
                    } else if mode.contains(TermMode::ALT_SCREEN) && !mode.intersects(TermMode::MOUSE_MODE) {
                        let arrow = if mode.contains(TermMode::APP_CURSOR) { 'O' } else { '[' };
                        for _ in 0..whole.abs() as usize {
                            send.push_str(&format!("\x1b{arrow}{}", if whole > 0.0 { 'A' } else { 'B' }));
                        }
                    } else {
                        self.scroll = (self.scroll as i64 + whole as i64).clamp(0, history as i64) as usize;
                        self.scrolled_at = time;
                    }
                }
            }

            // The keys, while this screen has the keyboard.
            if keyboard {
                let events = ui.input(|i| i.events.clone());
                let mut typed = String::new();
                let alt_v = |m: &Modifiers| look.far && look.alt_image_paste && m.alt && !m.ctrl;
                for event in &events {
                    match event {
                        // Own (BUGS #640): Claude Code's key for a picture, which would read the other computer's clipboard.
                        Event::Key { key: Key::V, pressed, modifiers, .. } if alt_v(modifiers) => if *pressed {
                            let files = self.files.unwrap_or(crate::desktop_host::os::clipboard_files)();
                            if files.is_empty() { ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste); } else { crate::coop::paste_files(id, manager, files); }
                        },
                        Event::Text(text) if text.eq_ignore_ascii_case("v") && ui.input(|i| alt_v(&i.modifiers)) => {}
                        Event::Key { key, pressed: true, modifiers, .. } => {
                            if modifiers.shift && matches!(key, Key::PageUp | Key::PageDown) {
                                let page = rows as i64 - 1;
                                let by = if *key == Key::PageUp { page } else { -page };
                                self.scroll = (self.scroll as i64 + by).clamp(0, history as i64) as usize;
                                self.scrolled_at = time;
                            } else if *key == Key::Space && modifiers.ctrl && !modifiers.alt && !modifiers.shift {
                                // Own (BUGS #224): Ctrl+Space is the dictation's (held, it records), not the terminal's.
                            } else if let Some(bytes) = key_bytes(*key, *modifiers, mode.contains(TermMode::APP_CURSOR)) {
                                typed.push_str(&bytes);
                            }
                        }
                        // Alt with a key types Escape and the key; Ctrl+Alt is AltGr, whose character is typed as it is.
                        Event::Text(text) => {
                            let m = ui.input(|i| i.modifiers);
                            if m.alt && !m.ctrl {
                                typed.push('\x1b');
                            }
                            typed.push_str(text);
                        }
                        Event::Ime(egui::ImeEvent::Commit(text)) => typed.push_str(text),
                        // egui turns Ctrl+C and Ctrl+X into these: xterm sends them to the program as their control codes.
                        Event::Copy => typed.push('\x03'),
                        Event::Cut => typed.push('\x18'),
                        // Own (BUGS #186): Ctrl+V and Shift+Insert paste the text, as Windows Terminal does (^V reached only a
                        // shell as a paste: Claude Code got nothing).
                        Event::Paste(text) if look.far && !crate::desktop_host::copied_files(text).is_empty() => crate::coop::paste_files(id, manager, crate::desktop_host::copied_files(text)),
                        Event::Paste(text) => typed.push_str(&paste_bytes(text, mode.contains(TermMode::BRACKETED_PASTE))),
                        // Own (BUGS #164): Ctrl+V of a picture: the program reads the clipboard on its paste-image key.
                        // Own (BUGS #634): of another computer's terminal: that clipboard is not this one; the picture goes there.
                        Event::PasteImage(image) if look.far => {
                            if let Some(file) = crate::cards::terminal::composer::png_in(&crate::coop::waiting_room(), image) { crate::coop::paste_files(id, manager, vec![file]); }
                        }
                        Event::PasteImage(_) => typed.push_str(if look.alt_image_paste { "\x1bv" } else { "\x16" }),
                        _ => {}
                    }
                }
                // Own (BUGS #180): Ctrl+V of copied files (egui hands over no event for them, as composer.rs reads them):
                // their paths, quoted, pasted.
                let injected = events.iter().any(|e| matches!(e, Event::Key { key: Key::V, pressed: true, modifiers, .. } if modifiers.command));
                let down = ui.input(|i| i.focused) && crate::desktop_host::os::paste_keys_down();
                let pasted = events.iter().any(|e| matches!(e, Event::Paste(_) | Event::PasteImage(_)));
                if ((down && !self.paste_down) || injected) && !pasted {
                    let files = self.files.unwrap_or(crate::desktop_host::os::clipboard_files)();
                    if !files.is_empty() && look.far { crate::coop::paste_files(id, manager, files); }
                    else if !files.is_empty() {
                        let quoted: Vec<String> = files.iter().map(|f| quoted(f)).collect();
                        typed.push_str(&paste_bytes(&quoted.join(" "), mode.contains(TermMode::BRACKETED_PASTE)));
                    }
                }
                self.paste_down = down;
                if !typed.is_empty() {
                    // A key goes to the live screen (scrollOnUserInput) and shows the cursor again.
                    self.scroll = 0;
                    self.blink = time;
                    send.push_str(&typed);
                }
            }
            self.paint(ui, &painter, term, screen, cell, zoom, look, focused, time);
        });
        if !send.is_empty() {
            let _ = manager.write(id, &send);
        }
        if let Some(text) = copied {
            ui.ctx().copy_text(text);
        }
        response
    }

    fn selected<T>(&self, term: &Term<T>) -> Option<String> {
        let (start, end) = ordered(self.selection?.0, self.selection?.1);
        if start == end {
            return None;
        }
        let cols = term.grid().columns();
        let last = if end.column.0 == 0 { Point::new(Line(end.line.0 - 1), Column(cols - 1)) } else { Point::new(end.line, Column(end.column.0 - 1)) };
        // Own (owner report 2026-11-25, BUGS #279: the app closed "do nada"): a selection begun past a line's end (column
        // == the width) or left from a wider or taller screen made alacritty index past the line (a panic of the whole
        // app); it starts on the next line and both ends are kept inside the grid.
        let start = if start.column.0 >= cols { Point::new(Line(start.line.0 + 1), Column(0)) } else { start };
        let (top, bottom) = (-(term.grid().history_size() as i32), term.grid().screen_lines() as i32 - 1);
        let fit = |p: Point| Point::new(Line(p.line.0.clamp(top, bottom)), Column(p.column.0.min(cols - 1)));
        let (start, last) = (fit(start), fit(last));
        (start <= last).then(|| term.bounds_to_string(start, last))
    }

    /// The text selected, for the clipboard; nothing when there is none (the menu's Copiar).
    pub fn selection_text(&self, id: &str, manager: &Manager) -> Option<String> {
        manager.with_screen(id, |term| self.selected(term)).flatten()
    }

    /// The whole buffer, history included (the menu's Selecionar Tudo); with `copy` (copy-on-select) its text for the
    /// clipboard, as xterm copies every new selection then.
    pub fn select_all(&mut self, id: &str, manager: &Manager, copy: bool) -> Option<String> {
        if let Some((history, rows, cols)) = manager.with_screen(id, |term| (term.grid().history_size(), term.grid().screen_lines(), term.grid().columns())) {
            self.selection = Some((Point::new(Line(-(history as i32)), Column(0)), Point::new(Line(rows as i32 - 1), Column(cols))));
        }
        copy.then(|| self.selection_text(id, manager)).flatten()
    }

    /// The cursor's cell on screen when the screen was last drawn.
    /// The view shows the live screen (not scrolled back into the history).
    pub fn at_bottom(&self) -> bool {
        self.scroll == 0
    }

    /// The rows of the live screen, as text.
    pub fn screen_text(id: &str, manager: &Manager) -> Vec<String> {
        manager.with_screen(id, |term| {
            let grid = term.grid();
            let (cols, rows) = (grid.columns(), grid.screen_lines());
            (0..rows).map(|r| (0..cols).map(|x| grid[Line(r as i32)][Column(x)].c).collect::<String>()).collect()
        }).unwrap_or_default()
    }

    /// The question painted current in Claude Code's row of questions on the screen (`painted_tab`), or None.
    pub fn current_tab(id: &str, manager: &Manager) -> Option<usize> {
        manager.with_screen(id, |term| {
            let grid = term.grid();
            (0..grid.screen_lines()).find_map(|r| {
                let row = &grid[Line(r as i32)];
                let painted = |cell: &Cell| cell.bg != Color::Named(NamedColor::Background) || cell.flags.contains(Flags::INVERSE);
                painted_tab(&(0..grid.columns()).map(|x| (row[Column(x)].c, painted(&row[Column(x)]))).collect::<Vec<_>>())
            })
        }).flatten()
    }

    pub fn cursor_cell(&self) -> Option<Rect> {
        self.cursor_cell
    }

    /// Text pasted from the menu: as a paste typed on the screen, bracketed when the program asked for it.
    pub fn paste(&mut self, id: &str, manager: &Manager, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(bracketed) = manager.with_screen(id, |term| term.mode().contains(TermMode::BRACKETED_PASTE)) {
            self.scroll = 0;
            let _ = manager.write(id, &paste_bytes(text, bracketed));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint<T>(&self, ui: &egui::Ui, painter: &egui::Painter, term: &Term<T>, screen: Rect, cell: Vec2, zoom: f32, look: &Look, focused: bool, time: f64) {
        let grid = term.grid();
        let (cols, rows) = (grid.columns(), grid.screen_lines());
        let paint = Paint { look, colors: term.colors() };
        let (cw, ch) = (cell.x * zoom, cell.y * zoom);
        let size = look.font_size * zoom;
        let font = FontId::new(size, FontFamily::Monospace);
        let advance = ui.fonts_mut(|fonts| fonts.glyph_width(&font, 'W'));
        // The DOM renderer spaces the letters so that each starts at its cell (letter-spacing = cell - font width).
        let spacing = cw - advance;
        // The baseline in a row's line box, as the browser places it (draw::text does the same).
        let baseline = (ch - (ASCENT + DESCENT) * size) / 2.0 + ASCENT * size;
        let cursor = grid.cursor.point;
        let cursor_row = cursor.line.0 + self.scroll as i32;
        let cursor_shown = self.cursor_shown && term.mode().contains(TermMode::SHOW_CURSOR) && (0..rows as i32).contains(&cursor_row);
        let blink_on = !focused || (time - self.blink).rem_euclid(1.0) < 0.5;
        if focused {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(0.5 - (time - self.blink).rem_euclid(0.5)));
        }
        let block = focused && blink_on && cursor_shown && term.cursor_style().shape == CursorShape::Block;
        // Own (BUGS #320): whether a sign is of another width than a cell, asked of the fonts once per sign a frame (it was
        // once per cell: a lock of the fonts for each `─` of Claude Code's rules, hundreds a row, every frame).
        let mut odd: std::collections::HashMap<char, bool> = Default::default();
        for r in 0..rows {
            let line = Line(r as i32 - self.scroll as i32);
            let row = &grid[line];
            let top = screen.top() + r as f32 * ch;
            // Segments of the row, each placed at its cell: a wide character is a segment of its own.
            // Own (BUGS #173): the cells of one colour are one section (a section a cell made a row 150 sections, laid out
            // and hashed again each frame: 92 ms a frame for 9 full screens), and the cells of one paper one rectangle,
            // painted first; the cursor, the lines and the text go over them (`over`).
            let mut job = LayoutJob::default();
            let mut start = 0;
            let mut over: Vec<Shape> = vec![];
            let flush = |job: &mut LayoutJob, start: usize, over: &mut Vec<Shape>| {
                if job.text.is_empty() {
                    return;
                }
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(std::mem::take(job)));
                let first = galley.rows.first().and_then(|row| row.glyphs.first().map(|g| row.pos.y + g.pos.y)).unwrap_or(baseline);
                over.push(Shape::galley(Pos2::new(screen.left() + start as f32 * cw, top + baseline - first), galley, look.foreground));
            };
            let (mut run, mut run_ink): (String, Option<Color32>) = (String::new(), None);
            let format = |ink: Color32| TextFormat { font_id: font.clone(), color: ink, extra_letter_spacing: spacing, ..Default::default() };
            let mut paper: Option<(usize, usize, Color32)> = None;
            let fill = |paper: Option<(usize, usize, Color32)>| {
                if let Some((from, to, color)) = paper {
                    painter.rect_filled(Rect::from_min_max(Pos2::new(screen.left() + from as f32 * cw, top), Pos2::new(screen.left() + to as f32 * cw, top + ch)), 0.0, color);
                }
            };
            for x in 0..cols {
                let cell = &row[Column(x)];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    continue;
                }
                let (mut fg, bg) = paint.colours(cell);
                let width = if cell.flags.contains(Flags::WIDE_CHAR) { 2.0 } else { 1.0 };
                let at = Rect::from_min_size(Pos2::new(screen.left() + x as f32 * cw, top), Vec2::new(width * cw, ch));
                match paper {
                    Some((_, ref mut to, color)) if color == bg && *to == x => *to = x + width as usize,
                    _ => {
                        fill(paper.take());
                        paper = (bg != look.background).then_some((x, x + width as usize, bg));
                    }
                }
                if block && cursor.line == line && cursor.column.0 == x {
                    over.push(Shape::rect_filled(at, 0.0, CURSOR));
                    fg = CURSOR_ACCENT;
                }
                if cell.flags.intersects(Flags::ALL_UNDERLINES) {
                    over.push(Shape::hline(at.x_range(), top + baseline + size * 0.1, Stroke::new(zoom, fg)));
                }
                if cell.flags.contains(Flags::STRIKEOUT) {
                    over.push(Shape::hline(at.x_range(), top + baseline - size * 0.3, Stroke::new(zoom, fg)));
                }
                // Own (BUGS #167): a sign of another width than a cell (a fallback font's: Claude Code's spinner) is a
                // segment of its own too, so the text after it starts at its cell.
                let wide = width > 1.0 || (!cell.c.is_ascii() && *odd.entry(cell.c).or_insert_with(|| (ui.fonts_mut(|fonts| fonts.glyph_width(&font, cell.c)) - advance).abs() > 0.01));
                if wide {
                    if let Some(ink) = run_ink.take() {
                        job.append(&std::mem::take(&mut run), 0.0, format(ink));
                    }
                    flush(&mut job, start, &mut over);
                    start = x;
                }
                let ink = if cell.flags.contains(Flags::HIDDEN) { Color32::TRANSPARENT } else { fg };
                if run_ink != Some(ink) {
                    if let Some(before) = run_ink {
                        job.append(&std::mem::take(&mut run), 0.0, format(before));
                    }
                    run_ink = Some(ink);
                }
                run.push(cell.c);
                run.extend(cell.zerowidth().unwrap_or(&[]));
                if wide {
                    job.append(&std::mem::take(&mut run), 0.0, format(ink));
                    run_ink = None;
                    flush(&mut job, start, &mut over);
                    start = x + width as usize;
                }
            }
            fill(paper);
            // The spaces that end a row draw nothing (an underline or a strike is drawn apart).
            if let Some(ink) = run_ink {
                let kept = run.trim_end_matches(' ').len();
                run.truncate(kept);
                if !run.is_empty() {
                    job.append(&run, 0.0, format(ink));
                }
            }
            flush(&mut job, start, &mut over);
            painter.extend(over);
        }
        // The cursor that is not a lit block: a bar or a line when the program asked for one, and the outline of its cell
        // while the screen has not the keyboard (cursorInactiveStyle 'outline').
        if cursor_shown && blink_on && !block {
            let at = Rect::from_min_size(Pos2::new(screen.left() + cursor.column.0 as f32 * cw, screen.top() + cursor_row as f32 * ch), Vec2::new(cw, ch));
            match term.cursor_style().shape {
                _ if !focused => {
                    painter.rect_stroke(at, 0.0, Stroke::new(zoom, CURSOR), StrokeKind::Inside);
                }
                CursorShape::Beam => {
                    painter.rect_filled(Rect::from_min_size(at.min, Vec2::new(zoom, ch)), 0.0, CURSOR);
                }
                CursorShape::Underline => {
                    painter.rect_filled(Rect::from_min_max(Pos2::new(at.left(), at.bottom() - zoom), at.max), 0.0, CURSOR);
                }
                _ => {
                    painter.rect_stroke(at, 0.0, Stroke::new(zoom, CURSOR), StrokeKind::Inside);
                }
            }
        }
        // Own (BUGS #176): while the screen has the keyboard it asks Windows for the input method, at its cursor: Win+V's
        // clipboard history (and an IME's candidates) go through it, so their arrows are theirs and not the program's.
        if focused {
            let row = cursor_row.clamp(0, rows as i32 - 1) as f32;
            let at = Rect::from_min_size(Pos2::new(screen.left() + cursor.column.0 as f32 * cw, screen.top() + row * ch), Vec2::new(cw, ch));
            ui.ctx().output_mut(|o| o.ime = Some(egui::output::IMEOutput { purpose: Default::default(), rect: screen, cursor_rect: at, should_interrupt_composition: false }));
        }
        if let Some((start, end)) = self.selection.map(|(a, b)| ordered(a, b)).filter(|(a, b)| a != b) {
            for line in start.line.0..=end.line.0 {
                let r = line + self.scroll as i32;
                if !(0..rows as i32).contains(&r) {
                    continue;
                }
                let from = if line == start.line.0 { start.column.0 } else { 0 };
                let to = if line == end.line.0 { end.column.0 } else { cols };
                let top = screen.top() + r as f32 * ch;
                painter.rect_filled(Rect::from_min_max(Pos2::new(screen.left() + from as f32 * cw, top), Pos2::new(screen.left() + to as f32 * cw, top + ch)), 0.0, SELECTION);
            }
        }
        // The scroll bar's slider, while the screen is hovered or was just scrolled (xterm's fading bar).
        let history = grid.history_size();
        if history > 0 && (ui.rect_contains_pointer(painter.clip_rect()) || time - self.scrolled_at < 0.8) {
            let bar = Rect::from_min_max(Pos2::new(painter.clip_rect().right() - SCROLLBAR * zoom, painter.clip_rect().top()), painter.clip_rect().max);
            let total = (rows + history) as f32;
            let height = (bar.height() * rows as f32 / total).max(10.0 * zoom);
            let top = bar.top() + (bar.height() - height) * (history - self.scroll) as f32 / history as f32;
            painter.rect_filled(Rect::from_min_size(Pos2::new(bar.left(), top), Vec2::new(bar.width(), height)), 0.0, look.foreground.gamma_multiply(0.2));
        }
    }
}

/// Own (BUGS #149, #426): a mouse event as xterm reports it to a program that asked for the mouse: `button` 0 (left), 1
/// (middle), 35 (a move with none held), 64 and 65 (a notch of the wheel up and down), 8 more with Alt, 16 with Ctrl, at
/// column `col` and row `row` (1 on), pressed or `release`d. SGR (`\x1b[?1006h`, what Codex and every modern program asks
/// for) writes them as numbers, a release ending in `m`; the old way writes each as one byte after 32, a release as button
/// 3, so only what stays ASCII (95 at most) is sent in it.
fn mouse_report(sgr: bool, button: u8, release: bool, col: usize, row: usize) -> Option<String> {
    if sgr {
        return Some(format!("\x1b[<{button};{col};{row}{}", if release { 'm' } else { 'M' }));
    }
    let button = if release { (button & !3) | 3 } else { button };
    (col <= 95 && row <= 95).then(|| format!("\x1b[M{}{}{}", (32 + button) as char, (32 + col as u8) as char, (32 + row as u8) as char))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BUGS #639: two computers' letters differ by a hair; the last columns of the other's size were cut off.
    #[test]
    fn the_other_computers_size_is_never_cut() {
        let place = Vec2::new(1000.0, 600.0);
        for whole in [Vec2::new(1010.0, 500.0), Vec2::new(990.0, 603.0), Vec2::new(2000.0, 1500.0)] {
            let drawn = whole * whole_in(place, whole);
            assert!(drawn.x <= place.x + 0.01 && drawn.y <= place.y + 0.01, "{whole:?} drawn {drawn:?}");
        }
        assert_eq!(whole_in(place, Vec2::new(990.0, 590.0)), 1.0, "what fits keeps its size");
    }

    // BUGS #222: the agents' own input box is found at the bottom, the lines under it left; a menu is not covered.
    #[test]
    fn the_agents_input_is_found_and_a_menu_is_not() {
        let lines = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let rule = "\u{2500}".repeat(40);
        let claude = lines(&["Claude Code", "\u{276f} lembre a palavra", "\u{25cf} ok", "", &rule, "\u{276f} ", &rule, "  bypass permissions on"]);
        assert_eq!(agent_input_rows(&claude, "claude"), Some((4, 6)));
        let menu = lines(&["Do you trust this folder?", "", "", "", "", "\u{276f} 1. Yes", "  2. No", "Enter to confirm"]);
        assert_eq!(agent_input_rows(&menu, "claude"), None);
        let codex = lines(&["Welcome", "", "\u{203a} oi", "\u{2022} ok", "", "\u{203a} Ask Codex", "", "  gpt-6 \u{b7} 100% left"]);
        assert_eq!(agent_input_rows(&codex, "codex"), Some((4, 6)));
        let login = lines(&["Welcome", "", "", "", "\u{203a} 1. Sign in with ChatGPT", "  2. Device code", "", ""]);
        assert_eq!(agent_input_rows(&login, "codex"), None);
    }

    // BUGS #504: the current question of Claude Code's row is the one on a background, counted by the marks.
    #[test]
    fn the_painted_tab_is_the_current_question() {
        let row = |text: &str, from: usize, to: usize| text.chars().enumerate().map(|(i, c)| (c, (from..to).contains(&i))).collect::<Vec<_>>();
        let line = "  ← ☒ Banco  ☐ Cor  ✔ Submit →";
        let at = |s: &str| line.chars().count() - line[line.find(s).unwrap()..].chars().count();
        assert_eq!(painted_tab(&row(line, at("☐ Cor") - 1, at("☐ Cor") + 6)), Some(1));
        assert_eq!(painted_tab(&row(line, at("✔") - 1, at("✔") + 9)), Some(2));
        assert_eq!(painted_tab(&row(line, 0, 0)), None);
        assert_eq!(painted_tab(&row("  ☐ Banco", 2, 9)), None);
        // BUGS #559: Claude Code 2.1.346's row, measured on its screen.
        let line = "  Ask  Alpha ✔   Beta   Submit";
        assert_eq!(painted_tab(&row(line, 16, 22)), Some(1));
        assert_eq!(painted_tab(&row(line, 6, 13)), Some(0));
        let tabs = tab_row(line).unwrap();
        assert_eq!(tabs.iter().map(|t| (t.0.as_str(), t.1)).collect::<Vec<_>>(), vec![("Alpha", true), ("Beta", false), ("", false)]);
        assert_eq!(tab_row("  Ask  Sala secreta   Rigel   Submit").unwrap()[0].0, "Sala secreta");
    }

    // BUGS #330: the question an agent waits on, read off its screen for the chat view and Wire.
    #[test]
    fn a_question_on_the_screen_is_read_with_its_choices() {
        let lines = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let rule = "\u{2500}".repeat(40);
        let claude = lines(&["\u{25cf} vou listar", &rule, " Bash command", "", "   ls -la", "   List files", "", " Do you want to proceed?",
            " \u{276f} 1. Yes", "   2. Yes, and don't ask again for ls", "   3. No, and tell Claude what to do differently (esc)", ""]);
        let menu = menu_on_screen(&claude).unwrap();
        assert_eq!(menu.question, vec!["Bash command", "", "ls -la", "List files", "", "Do you want to proceed?"]);
        assert_eq!(menu.choices.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), vec!["Yes", "Yes, and don't ask again for ls", "No, and tell Claude what to do differently (esc)"]);
        assert_eq!(menu.at, 0);
        let ask = lines(&["", "", &rule, " \u{2610} Banco", "", "Qual banco?", "", "  1. Postgres", "     Relacional", "\u{276f} 2. SQLite", "     Um arquivo",
            "  3. Type something.", "Enter to select \u{b7} \u{2191}/\u{2193} to navigate \u{b7} Esc to cancel"]);
        let menu = menu_on_screen(&ask).unwrap();
        assert_eq!((menu.question.clone(), menu.at), (vec!["\u{2610} Banco".to_owned(), "".into(), "Qual banco?".into()], 1));
        assert_eq!(menu.choices, vec![("Postgres".into(), "Relacional".into()), ("SQLite".into(), "Um arquivo".into()), ("Type something.".into(), String::new())]);
        let codex = lines(&["", "", "Would you like to run the following command?", "", "  $ cargo test", "", "\u{203a} 1. Yes, proceed (y)", "  2. No, and tell Codex what to do differently (esc)", "", "  Press enter to confirm or esc to cancel"]);
        assert_eq!(menu_on_screen(&codex).unwrap().question, vec!["Would you like to run the following command?", "", "$ cargo test"]);
        // Answered: the input box is back under it.
        let past = lines(&["", "", "", "\u{276f} 1. Yes", "  2. No", "\u{25cf} ok", &rule, "\u{276f} ", &rule, "  bypass permissions on"]);
        assert_eq!(menu_on_screen(&past), None);
        assert_eq!(menu_on_screen(&lines(&["", "", "", "\u{276f} oi", "\u{25cf} 1. um item da resposta"])), None);
        // A picker without numbers (Claude Code's first run), under its drawing.
        let theme = lines(&["  \u{2593}\u{2593}\u{2593}   *   \u{2588}\u{2588}", " ...........................", "", " Let's get started.", "", " Choose the text style that looks best with your terminal",
            " To change this later, run /theme", "", " \u{276f} \u{2713} Auto (match terminal)", "     Dark mode", "     Light mode", "", "  1 function greet() {", ""]);
        let menu = menu_on_screen(&theme).unwrap();
        assert_eq!(menu.question, vec!["Let's get started.", "", "Choose the text style that looks best with your terminal", "To change this later, run /theme"]);
        assert_eq!((menu.choices.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), menu.at), (vec!["Auto (match terminal)", "Dark mode", "Light mode"], 0));
        let input = lines(&["", "", "", "", &rule, "\u{276f} lembre disso", "  e daquilo", &rule]);
        assert_eq!(menu_on_screen(&input), None);
    }

    // BUGS #640 (owner, 2026-12-22): "nem copiar texto dos terminais de la pro meu pc": a program of another computer that
    // asked for the drags (Claude Code, Codex) copied to that one's clipboard; here the drag is ours and copied here.
    #[test]
    fn a_drag_on_another_computers_terminal_is_copied_here() {
        use egui::{OutputCommand, PointerButton, RawInput};
        let run_in = |modes: &str, far: bool, steps: &[(f32, Option<bool>)]| -> (Vec<String>, String) {
            let (manager, typed, sink) = stub();
            let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, far, ..Look::default() };
            let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 120.0)));
            let (mut cell, mut copies) = (Vec2::ZERO, vec![]);
            for i in 0..steps.len() + 2 {
                let events = i.checked_sub(1).and_then(|i| steps.get(i)).into_iter().flat_map(|(c, press)| {
                    let at = rect.min + Vec2::new(c * cell.x + 0.1, 0.5 * cell.y);
                    [Some(Event::PointerMoved(at)), press.map(|pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE })].into_iter().flatten()
                }).collect();
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(i as f64 * 0.05), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| { cell = cell_size(ui, 13.0); view.show(ui, rect, 1.0, "t", &manager, &look); });
                out.textures_delta.clear();
                copies.extend(out.platform_output.commands.into_iter().filter_map(|c| if let OutputCommand::CopyText(text) = c { Some(text) } else { None }));
                if i == 0 { sink.data(&format!("{modes}hello world")); }
            }
            let typed = typed.lock().unwrap().clone();
            (copies, typed)
        };
        let drag = [(0.0, None), (0.0, Some(true)), (5.0, None), (5.0, Some(false))];
        let run = |far: bool, steps: &[(f32, Option<bool>)]| run_in("\x1b[?1002h\x1b[?1006h", far, steps);
        assert_eq!((run_in("", true, &drag).0, run_in("", false, &drag).0), (vec!["hello".to_owned()], vec![]), "a plain shell too, with the preference off");
        let (copied, typed) = run(true, &drag);
        assert!(copied == ["hello"] && !typed.contains("\x1b[<"), "{copied:?} {typed:?}");
        let (copied, typed) = run(false, &drag);
        assert!(copied.is_empty() && typed.contains("\x1b[<32;"), "one of this computer hears it: {copied:?} {typed:?}");
        let twice = [(7.0, None), (7.0, Some(true)), (7.0, Some(false)), (7.0, Some(true)), (7.0, Some(false))];
        assert_eq!(run(true, &twice).0, ["world"], "two presses copy the word");
        let (copied, typed) = run(true, &twice[..3]);
        assert!(copied.is_empty() && typed.contains("\x1b[<0;8;1M"), "a press is still the program's: {typed:?}");
    }

    // BUGS #426 (owner, 2026-11-30): "TUIs q tem selecao via mouse no orkestri nao funcionam, se eu clico n funciona".
    // A program that asked for the mouse gets a click (left or middle) as xterm reports it, where it was; a drag stays the
    // Orkestri selection (owner's choice: the agents' text is copied by dragging); Shift keeps the click the terminal's; a
    // program that asked for every motion gets the pointer's moves; a shell that asked for nothing gets nothing.
    #[test]
    fn a_program_that_asked_for_the_mouse_gets_its_clicks() {
        use egui::{PointerButton, RawInput};
        // `modes`: what the program prints to ask; each frame: (column, row, the button pressed or released there, Shift).
        let run = |modes: &str, frames: &[Vec<(f32, f32, Option<(PointerButton, bool)>, bool)>]| -> String {
            let (manager, typed, sink) = stub();
            let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, ..Look::default() };
            let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 120.0)));
            let mut cell = Vec2::ZERO;
            let all = std::iter::once(vec![]).chain(frames.iter().cloned()).chain(std::iter::once(vec![]));
            for (i, frame) in all.enumerate() {
                let events: Vec<Event> = frame.iter().flat_map(|(c, r, button, shift)| {
                    let at = rect.min + Vec2::new((c + 0.5) * cell.x, (r + 0.5) * cell.y);
                    let modifiers = if *shift { Modifiers::SHIFT } else { Modifiers::NONE };
                    [Some(Event::PointerMoved(at)), button.map(|(button, pressed)| Event::PointerButton { pos: at, button, pressed, modifiers })].into_iter().flatten()
                }).collect();
                let shift = if frame.iter().any(|f| f.3) { Modifiers::SHIFT } else { Modifiers::NONE };
                let events = std::iter::once(Event::ModifiersChanged(shift)).chain(events).collect();
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(i as f64 * 0.05), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| { cell = cell_size(ui, 13.0); view.show(ui, rect, 1.0, "t", &manager, &look); });
                out.textures_delta.clear();
                if i == 0 {
                    sink.data(modes);
                    typed.lock().unwrap().clear();
                }
            }
            let typed = typed.lock().unwrap().clone();
            typed
        };
        let click = |c, r, b: PointerButton, shift| vec![vec![(c, r, None, shift)], vec![(c, r, Some((b, true)), shift)], vec![(c, r, Some((b, false)), shift)]];
        let left = |shift| click(3.0, 1.0, PointerButton::Primary, shift);
        let sgr = "\x1b[?1000h\x1b[?1006h";
        assert_eq!(run(sgr, &left(false)), "\x1b[<0;4;2M\x1b[<0;4;2m", "a click, at column 4, row 2");
        assert_eq!(run("\x1b[?1000h", &left(false)), "\x1b[M $\"\x1b[M#$\"", "the old encoding: one byte each, the release as button 3");
        assert_eq!(run(sgr, &click(3.0, 1.0, PointerButton::Middle, false)), "\x1b[<1;4;2M\x1b[<1;4;2m", "the middle button");
        assert_eq!(run(sgr, &left(true)), "", "with Shift the click stays the terminal's");
        assert_eq!(run("", &left(false)), "", "a shell that asked for nothing gets nothing");
        let drag = vec![vec![(0.0, 0.0, None, false)], vec![(0.0, 0.0, Some((PointerButton::Primary, true)), false)], vec![(5.0, 0.0, None, false)], vec![(5.0, 0.0, Some((PointerButton::Primary, false)), false)]];
        assert_eq!(run(sgr, &drag), "", "a drag is the Orkestri selection");
        // BUGS #576 (owner, 2026-12-16): "selecionar código no Codex tá zuado, nunca seleciona". A program that asked for the
        // drags (Codex selects its transcript itself) gets the press, the move held and the release; with Shift it stays ours.
        assert_eq!(run("\x1b[?1002h\x1b[?1006h", &drag), "\x1b[<0;1;1M\x1b[<32;6;1M\x1b[<0;6;1m", "a drag, to a program that tracks it");
        let shifted: Vec<_> = drag.iter().map(|f| f.iter().map(|&(c, r, b, _)| (c, r, b, true)).collect()).collect();
        assert_eq!(run("\x1b[?1002h\x1b[?1006h", &shifted), "", "with Shift the drag stays the Orkestri selection");
        let moves = vec![vec![(1.0, 0.0, None, false)], vec![(2.0, 0.0, None, false)], vec![(2.0, 0.0, None, false)]];
        assert_eq!(run("\x1b[?1003h\x1b[?1006h", &moves), "\x1b[<35;2;1M\x1b[<35;3;1M", "every motion, once per cell");
        assert_eq!(run(sgr, &moves), "", "a program that asked for clicks only gets no motion");
    }

    // BUGS #149: Codex asks for the mouse and scrolls its own transcript; the wheel reached it as nothing.
    #[test]
    fn the_wheel_is_reported_to_a_program_that_asked_for_the_mouse() {
        assert_eq!(mouse_report(true, 64, false, 12, 3).unwrap(), "\x1b[<64;12;3M");
        assert_eq!(mouse_report(true, 65, false, 1, 1).unwrap(), "\x1b[<65;1;1M");
        assert_eq!(mouse_report(true, 64 + 8 + 16, false, 5, 5).unwrap(), "\x1b[<88;5;5M", "Alt 8 and Ctrl 16 on the button");
        assert_eq!(mouse_report(false, 64, false, 12, 3).unwrap(), "\x1b[M`,#", "the old way: 32 + 64, 32 + 12, 32 + 3");
        assert!(mouse_report(false, 64, false, 200, 3).is_none() && mouse_report(true, 64, false, 200, 3).is_some());
    }

    #[test]
    fn cells_are_cut_to_whole_device_pixels() {
        // 13 px Cascadia Mono: 7.617 wide, 15.11 high.
        let advance = 13.0 * 1200.0 / 2048.0;
        assert_eq!(cell_of(advance, 13.0, 1.0), Vec2::new(7.0, 15.0));
        let at150 = cell_of(advance, 13.0, 1.5);
        assert!((at150.x - 11.0 / 1.5).abs() < 1e-4 && (at150.y - 23.0 / 1.5).abs() < 1e-4);
    }

    #[test]
    fn fit_as_the_addon_computes_it() {
        // The reference: a screen of 480 by 255.8 in cells of 7 by 15 holds 66 columns and 17 rows; 235.8 high holds 15.
        assert_eq!(fit(Vec2::new(480.0, 255.8), Vec2::new(7.0, 15.0), Vec2::ZERO), (66, 17));
        assert_eq!(fit(Vec2::new(480.0, 235.8), Vec2::new(7.0, 15.0), Vec2::ZERO), (66, 15));
        assert_eq!(fit(Vec2::new(480.0, 255.8), Vec2::new(7.0, 15.0), Vec2::new(10.0, 4.0)), (63, 16));
        assert_eq!(fit(Vec2::new(10.0, 5.0), Vec2::new(7.0, 15.0), Vec2::ZERO), (2, 1));
    }

    // Bug 178 (owner, 2026-11-24, video): a card of 1760 css px at zoom 0.73 with cells of 9 px fits 194 columns exactly; its
    // screen rect, rebuilt each frame at a new place while the canvas pans, came back 1759.9999 wide some frames, 193
    // columns, and Claude Code redrew at each flip.
    #[test]
    fn a_card_keeps_its_cells_wherever_the_canvas_puts_it() {
        let (zoom, size, cell) = (0.73f32, Vec2::new(1760.0, 1020.0), Vec2::new(9.0, 20.0));
        let fits: std::collections::HashSet<(usize, usize)> = (0..2000).map(|i| {
            let at = egui::pos2(-3000.0 + i as f32 * 3.137, 900.0 - i as f32 * 1.713);
            let r = Rect::from_min_size(at, size * zoom);
            let screen = Rect::from_min_max(egui::pos2(r.left(), r.top() + 28.0 * zoom), egui::pos2(r.right(), r.bottom() - 16.25 * zoom));
            fit(screen.size() / zoom, cell, Vec2::ZERO)
        }).collect();
        assert_eq!(fits.into_iter().collect::<Vec<_>>(), vec![(194, 48)]);
    }

    #[test]
    fn a_shared_terminal_in_a_window_left_behind_is_not_used_here() {
        assert!(!used_here(false, false, false, false), "chosen, its window behind (BUGS #671)");
        assert!(!used_here(false, true, true, false), "in front, nobody types");
        assert!(used_here(false, true, false, false) && used_here(false, true, true, true) && used_here(true, false, false, false));
    }

    // Owner checklist 2026-11-26: Claude Code redrawn over and over (its header copied up the scroll) — not by the canvas'
    // zoom: a card keeps its cells at every zoom, so zooming never resizes its terminal.
    #[test]
    fn a_card_keeps_its_cells_at_every_zoom() {
        let (size, cell) = (Vec2::new(1760.0, 1020.0), Vec2::new(9.0, 20.0));
        let fits: std::collections::HashSet<(usize, usize)> = (25..=300).map(|p| {
            let zoom = p as f32 / 100.0;
            let r = Rect::from_min_size(egui::pos2(-123.4, 56.7), size * zoom);
            let screen = Rect::from_min_max(egui::pos2(r.left(), r.top() + 28.0 * zoom), egui::pos2(r.right(), r.bottom() - 16.25 * zoom));
            fit(screen.size() / zoom, cell, Vec2::ZERO)
        }).collect();
        assert_eq!(fits.into_iter().collect::<Vec<_>>(), vec![(194, 48)]);
    }

    #[test]
    fn keys_as_xterm_sends_them() {
        let none = Modifiers::NONE;
        let ctrl = Modifiers::CTRL;
        let k = |key, m, app| key_bytes(key, m, app);
        assert_eq!(k(Key::Enter, none, false).as_deref(), Some("\r"));
        // Bug 170 (owner, 2026-11-23): Ctrl+Enter (and Shift+Enter) start a new line in Claude Code and Codex: their
        // newline key is Ctrl+J, a line feed, where Enter is a carriage return that sends.
        assert_eq!(k(Key::Enter, ctrl, false).as_deref(), Some("\n"));
        assert_eq!(k(Key::Enter, Modifiers::SHIFT, false).as_deref(), Some("\n"));
        assert_eq!(k(Key::Backspace, none, false).as_deref(), Some("\x7f"));
        assert_eq!(k(Key::Backspace, ctrl, false).as_deref(), Some("\x08"));
        assert_eq!(k(Key::Backspace, Modifiers::ALT, false).as_deref(), Some("\x1b\x7f"));
        assert_eq!(k(Key::Tab, Modifiers::SHIFT, false).as_deref(), Some("\x1b[Z"));
        assert_eq!(k(Key::ArrowUp, none, false).as_deref(), Some("\x1b[A"));
        assert_eq!(k(Key::ArrowUp, none, true).as_deref(), Some("\x1bOA"));
        assert_eq!(k(Key::ArrowLeft, ctrl, true).as_deref(), Some("\x1b[1;5D"));
        assert_eq!(k(Key::ArrowRight, Modifiers::SHIFT, false).as_deref(), Some("\x1b[1;2C"));
        assert_eq!(k(Key::Home, none, true).as_deref(), Some("\x1bOH"));
        assert_eq!(k(Key::Delete, none, false).as_deref(), Some("\x1b[3~"));
        assert_eq!(k(Key::Delete, ctrl, false).as_deref(), Some("\x1b[3;5~"));
        assert_eq!(k(Key::PageUp, none, false).as_deref(), Some("\x1b[5~"));
        assert_eq!(k(Key::PageDown, ctrl, false).as_deref(), Some("\x1b[6;5~"));
        assert_eq!(k(Key::PageUp, Modifiers::SHIFT, false), None);
        assert_eq!(k(Key::Insert, Modifiers::SHIFT, false), None);
        assert_eq!(k(Key::F1, none, false).as_deref(), Some("\x1bOP"));
        assert_eq!(k(Key::F4, ctrl, false).as_deref(), Some("\x1b[1;5S"));
        assert_eq!(k(Key::F5, none, false).as_deref(), Some("\x1b[15~"));
        assert_eq!(k(Key::F12, Modifiers::SHIFT, false).as_deref(), Some("\x1b[24;2~"));
        assert_eq!(k(Key::C, ctrl, false).as_deref(), Some("\x03"));
        assert_eq!(k(Key::A, ctrl, false).as_deref(), Some("\x01"));
        assert_eq!(k(Key::Space, ctrl, false).as_deref(), Some("\0"));
        assert_eq!(k(Key::Num3, ctrl, false).as_deref(), Some("\x1b"));
        assert_eq!(k(Key::Num7, ctrl, false).as_deref(), Some("\x1f"));
        assert_eq!(k(Key::Num8, ctrl, false).as_deref(), Some("\x7f"));
        assert_eq!(k(Key::OpenBracket, ctrl, false).as_deref(), Some("\x1b"));
        // A letter is typed by its text; Ctrl+Alt (AltGr) leaves it to the text too.
        assert_eq!(k(Key::A, none, false), None);
        assert_eq!(k(Key::Q, Modifiers::CTRL | Modifiers::ALT, false), None);
        assert_eq!(k(Key::Escape, Modifiers::ALT, false).as_deref(), Some("\x1b\x1b"));
    }

    #[test]
    fn paste_ends_lines_with_returns_and_brackets_when_asked() {
        assert_eq!(paste_bytes("a\r\nb\nc", false), "a\rb\rc");
        assert_eq!(paste_bytes("x", true), "\x1b[200~x\x1b[201~");
    }

    #[test]
    fn a_selection_reads_the_text_between_its_boundaries() {
        use ork_pty::alacritty_terminal::{event::VoidListener, term::{Config, test::TermSize}, vte::ansi::Processor};
        let mut term = Term::new(Config::default(), &TermSize::new(10, 3), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, b"hello\r\nworld");
        let mut view = View::default();
        view.selection = Some((Point::new(Line(1), Column(3)), Point::new(Line(0), Column(1))));
        assert_eq!(view.selected(&term).as_deref(), Some("ello\nwor"));
        view.selection = Some((Point::new(Line(0), Column(2)), Point::new(Line(0), Column(2))));
        assert_eq!(view.selected(&term), None);
        // BUGS #279: begun past the line's end (column == width) or left from a bigger screen: no panic.
        view.selection = Some((Point::new(Line(0), Column(10)), Point::new(Line(1), Column(3))));
        assert_eq!(view.selected(&term).as_deref(), Some("wor"));
        view.selection = Some((Point::new(Line(0), Column(30)), Point::new(Line(9), Column(40))));
        assert!(view.selected(&term).is_some());
    }

    struct Stub(std::sync::Arc<std::sync::Mutex<String>>);
    impl ork_pty::Pty for Stub {
        fn write(&self, data: &str) { self.0.lock().unwrap().push_str(data); }
        fn resize(&self, _: u16, _: u16) {}
        fn kill(&self) {}
    }
    /// Terminal "t" run by a stand-in program that records what is typed; what it prints goes in through the sink.
    fn stub() -> (Manager, std::sync::Arc<std::sync::Mutex<String>>, ork_pty::Sink) {
        use std::sync::{Arc, Mutex};
        let (typed, sink) = (Arc::new(Mutex::new(String::new())), Arc::new(Mutex::new(None)));
        let (t, s) = (typed.clone(), sink.clone());
        let manager = Manager::new(ork_pty::ManagerOptions { spawn: Some(Box::new(move |_, out| { *s.lock().unwrap() = Some(out); Ok((4242, Arc::new(Stub(t.clone())) as Arc<dyn ork_pty::Pty>)) })), ..Default::default() });
        manager.start("t", ork_pty::StartSpec { command: "C:\\stub\\shell.exe".into(), cwd: std::env::temp_dir().to_string_lossy().into_owned(), ..Default::default() }).unwrap();
        let sink = sink.lock().unwrap().take().unwrap();
        (manager, typed, sink)
    }

    // Bug 126 (owner, 2026-11-20): with "Copiar texto ao selecionar" on, a drag, a double click (the word) and a triple
    // click (the line) each put the selection on the clipboard, through egui's copy command (a test never touches the
    // system's clipboard); off, nothing is copied; Ctrl+C with a selection stays the program's ^C and copies nothing.
    #[test]
    fn copy_on_select_copies_drags_words_and_lines_and_leaves_ctrl_c_to_the_program() {
        use egui::{OutputCommand, PointerButton, RawInput};
        // Each step: the cell (column, row) the pointer is over, and a press (true) or release (false) there.
        let run = |copy_on_select: bool, steps: &[(f32, f32, Option<bool>)], last: Vec<Event>| -> (Vec<String>, String) {
            let (manager, typed, sink) = stub();
            let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, copy_on_select, ..Look::default() };
            let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 120.0)));
            let (mut cell, mut copies) = (Vec2::ZERO, vec![]);
            let frames = std::iter::once(vec![]).chain(steps.iter().map(|s| vec![*s])).chain(std::iter::once(vec![(0.0, 0.0, None)]));
            for (i, step) in frames.enumerate() {
                let mut events: Vec<Event> = step.iter().flat_map(|(c, r, press)| {
                    let at = rect.min + Vec2::new(c * cell.x + 0.1, (r + 0.5) * cell.y);
                    [Some(Event::PointerMoved(at)), press.map(|pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE })].into_iter().flatten()
                }).collect();
                if i == steps.len() + 1 { events = last.clone(); }
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(i as f64 * 0.05), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| { cell = cell_size(ui, 13.0); view.show(ui, rect, 1.0, "t", &manager, &look); });
                out.textures_delta.clear();
                copies.extend(out.platform_output.commands.into_iter().filter_map(|c| if let OutputCommand::CopyText(text) = c { Some(text) } else { None }));
                // The shell's output, once the first frame fitted the screen to the card.
                if i == 0 { sink.data("hello world\r\nsecond line"); }
            }
            let typed = typed.lock().unwrap().clone();
            (copies, typed)
        };
        let drag = [(0.0, 0.0, None), (0.0, 0.0, Some(true)), (5.0, 0.0, None), (5.0, 0.0, Some(false))];
        assert_eq!(run(true, &drag, vec![]).0, ["hello"]);
        assert_eq!(run(false, &drag, vec![]).0, Vec::<String>::new(), "off: nothing is copied");
        let click = |c: f32, r: f32, n: usize| std::iter::once((c, r, None)).chain((0..n).flat_map(|_| [(c, r, Some(true)), (c, r, Some(false))])).collect::<Vec<_>>();
        assert_eq!(run(true, &click(7.0, 0.0, 2), vec![]).0, ["world"], "a double click copies the word");
        let line = run(true, &click(3.0, 1.0, 3), vec![]).0;
        assert_eq!(line.last().map(|l| l.trim_end()), Some("second line"), "a triple click copies the line");
        assert_eq!(run(false, &click(3.0, 1.0, 3), vec![]).0, Vec::<String>::new());
        let (copied, typed) = run(false, &drag, vec![Event::Copy]);
        assert!(copied.is_empty() && typed.ends_with('\x03'), "Ctrl+C is the program's: {copied:?} {typed:?}");
        let (copied, typed) = run(true, &drag, vec![Event::Copy]);
        assert_eq!((copied, typed.ends_with('\x03')), (vec!["hello".to_owned()], true), "on: the drag copied once, Ctrl+C copies nothing more");
    }

    // Bug 164 (owner, 2026-11-23): Ctrl+V with a picture on the clipboard (egui hands it over as PasteImage, no text)
    // sent nothing; it is the agent's own paste-image key: Alt+V for Claude Code (its Windows binding), ^V otherwise.
    #[test]
    fn ctrl_v_of_a_picture_is_the_agents_paste_image_key() {
        use egui::{PointerButton, RawInput};
        let run = |alt_image_paste: bool| -> String {
            let (manager, typed, _) = stub();
            let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, alt_image_paste, ..Look::default() };
            let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 120.0)));
            let at = rect.center();
            let picture = egui::ColorImage::new([1, 1], vec![Color32::RED]);
            let frames = [vec![], vec![Event::PointerMoved(at), Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }],
                vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }], vec![Event::PasteImage(std::sync::Arc::new(picture))]];
            for (i, events) in frames.into_iter().enumerate() {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(i as f64 * 0.05), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| { view.show(ui, rect, 1.0, "t", &manager, &look); });
                out.textures_delta.clear();
            }
            
            typed.lock().unwrap().clone()
        };
        assert!(run(true).ends_with("\x1bv"), "Claude Code: Alt+V");
        assert!(run(false).ends_with('\x16'), "other programs: ^V");
    }

    // Bug 186 (owner, 2026-11-24): Ctrl+V of a copied address did nothing in Claude Code: the screen sent ^V, which only
    // a shell reads as paste. The text is pasted, as Windows Terminal does.
    #[test]
    fn ctrl_v_of_text_pastes_the_text() {
        use egui::{PointerButton, RawInput};
        let (manager, typed, _) = stub();
        let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, alt_image_paste: true, ..Look::default() };
        let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 120.0)));
        view.files = Some(Vec::new);
        let at = rect.center();
        let frames = [vec![], vec![Event::PointerMoved(at), Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }],
            vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }], vec![Event::Paste("https://github.com/x/y.git".into())]];
        for (i, events) in frames.into_iter().enumerate() {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(i as f64 * 0.05), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| { view.show(ui, rect, 1.0, "t", &manager, &look); });
            out.textures_delta.clear();
        }
        assert!(typed.lock().unwrap().ends_with("https://github.com/x/y.git"));
    }

    // Bug 180 (owner, 2026-11-24): Ctrl+V of a video copied in the file manager (or ShareX) sent nothing: egui hands over
    // no event for files. Their paths are pasted, quoted, one after the other (Claude Code makes `[Image #n]` of a
    // picture's path); a clipboard with no files pastes nothing more.
    #[test]
    fn ctrl_v_of_copied_files_pastes_their_paths() {
        use egui::{PointerButton, RawInput};
        let run = |files: fn() -> Vec<String>| -> String {
            let (manager, typed, _) = stub();
            let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, ..Look::default() };
            let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 120.0)));
            view.files = Some(files);
            let at = rect.center();
            let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
            let frames = [vec![], vec![Event::PointerMoved(at), Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }],
                vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }],
                vec![Event::Key { key: Key::V, physical_key: None, pressed: true, repeat: false, modifiers: ctrl }]];
            for (i, events) in frames.into_iter().enumerate() {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(i as f64 * 0.05), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| { view.show(ui, rect, 1.0, "t", &manager, &look); });
                out.textures_delta.clear();
            }
            
            typed.lock().unwrap().clone()
        };
        assert!(run(|| vec![r"C:\a b\Orkestri_Q.mp4".into()]).ends_with(r"'C:\a b\Orkestri_Q.mp4'"), "one video");
        assert!(run(|| vec![r"C:\a\x.png".into(), r"C:\it's\y.mp4".into()]).ends_with(r"'C:\a\x.png' 'C:\it'\''s\y.mp4'"), "two files");
        assert!(!run(Vec::new).contains('\''), "no files");
    }

    // Bug 167 (owner, 2026-11-23): Claude Code's spinner line ("✻ Photosynthesizing… (28m 49s)") went back and forth: the
    // spinner's signs come from a fallback font, wider or narrower than a cell, and pushed the rest of the row. Every
    // text starts at its own cell whatever the sign before it.
    #[test]
    fn a_sign_of_another_width_does_not_move_the_text_after_it() {
        use egui::RawInput;
        let at_word = |line: &str| -> f32 {
            let (manager, _, sink) = stub();
            let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, ..Look::default() };
            let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 120.0)));
            ctx.set_fonts(crate::fonts()); // the app's: Cascadia Mono, then Segoe UI and its symbols
            let mut found = None;
            for i in 0..2 {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(i as f64 * 0.05), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| { view.show(ui, rect, 1.0, "t", &manager, &look); });
                out.textures_delta.clear();
                if i == 0 { sink.data(line); }
                for s in &out.shapes {
                    if let egui::Shape::Text(t) = &s.shape
                        && let Some(glyph) = t.galley.rows.iter().flat_map(|r| r.glyphs.iter()).find(|g| g.chr == 'P') {
                            found = Some(t.pos.x + glyph.pos.x);
                        }
                }
            }
            found.expect("the word is drawn")
        };
        let plain = at_word("* Photosynthesizing");
        for sign in ["\u{273b}", "\u{273d}", "\u{2736}", "\u{00b7}", "\u{2722}"] {
            assert!((at_word(&format!("{sign} Photosynthesizing")) - plain).abs() < 0.5, "{sign}");
        }
    }

    // Bug 176 (owner, 2026-11-23): Win+V's clipboard history could not be moved with the arrows while typing in a
    // terminal (they went to the program): the screen never asked Windows for its input method, which that panel goes
    // through. While the screen has the keyboard it asks, at its cursor; without the keyboard it does not.
    #[test]
    fn the_screen_with_the_keyboard_asks_for_the_input_method() {
        use egui::{PointerButton, RawInput};
        let (manager, _, _) = stub();
        let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, ..Look::default() };
        let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 120.0)));
        let at = rect.center();
        let frames = [vec![], vec![Event::PointerMoved(at), Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }],
            vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }], vec![]];
        let mut asked = vec![];
        for (i, events) in frames.into_iter().enumerate() {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(i as f64 * 0.05), events, focused: true, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| { view.show(ui, rect, 1.0, "t", &manager, &look); });
            out.textures_delta.clear();
            asked.push(out.platform_output.ime.is_some_and(|ime| rect.contains_rect(ime.cursor_rect)));
        }
        assert_eq!(asked, [false, true, true, true], "asked once the screen has the keyboard, at its cursor");
    }

    // Bug 173 (owner, 2026-11-23): dragging the canvas with 17 terminals was not smooth (92 ms a frame for 9 full
    // screens): a row is one section per colour, not one per cell, and the spaces that end it are not laid out.
    #[test]
    fn a_row_of_one_colour_is_one_section() {
        use egui::RawInput;
        let (manager, _, sink) = stub();
        let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, ..Look::default() };
        let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(400.0, 120.0)));
        let mut sections = None;
        for i in 0..2 {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(i as f64 * 0.05), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| { view.show(ui, rect, 1.0, "t", &manager, &look); });
            out.textures_delta.clear();
            if i == 0 { sink.data("hello world \x1b[31mred\x1b[0m"); }
            for s in &out.shapes {
                if let egui::Shape::Text(t) = &s.shape
                    && t.galley.job.text.starts_with("hello") {
                        sections = Some((t.galley.job.sections.len(), t.galley.job.text.clone()));
                    }
            }
        }
        assert_eq!(sections, Some((2, "hello world red".to_owned())), "one section for the white words, one for the red");
    }

    // BUGS #320: a screen of Claude Code's rules (box signs) costs about what plain text costs: the width of a sign is
    // asked of the fonts once a frame, not once a cell. Prints the time a frame for both.
    #[test]
    fn rules_of_box_signs_cost_about_plain_text() {
        use egui::RawInput;
        let time = |text: &str| {
            let (manager, _, sink) = stub();
            let look = Look { font_size: 13.0, background: Color32::BLACK, foreground: Color32::WHITE, ..Look::default() };
            let (ctx, mut view, rect) = (egui::Context::default(), View::default(), Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1600.0, 900.0)));
            let run = |ctx: &egui::Context, view: &mut View, i: usize| {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1700.0, 1000.0))), time: Some(i as f64 * 0.05), ..Default::default() };
                ctx.run_ui(input, |ui| { view.show(ui, rect, 1.0, "t", &manager, &look); }).textures_delta.clear();
            };
            run(&ctx, &mut view, 0);
            sink.data(&(0..60).map(|_| text).collect::<Vec<_>>().join("
"));
            for i in 1..4 { run(&ctx, &mut view, i); }
            let t = std::time::Instant::now();
            for i in 4..24 { run(&ctx, &mut view, i); }
            t.elapsed() / 20
        };
        let plain = time(&"a".repeat(200));
        let rules = time(&"─".repeat(200));
        eprintln!("a frame: plain {plain:?}, box rules {rules:?}");
        assert!(rules < plain * 3 + std::time::Duration::from_micros(100), "rules {rules:?} vs plain {plain:?} (once a cell, it was 3.6 times)");
    }

    // Bug 126: the menu's Selecionar Tudo copies too while copy-on-select is on, as xterm copies every new selection.
    #[test]
    fn select_all_copies_only_with_copy_on_select() {
        let (manager, _, sink) = stub();
        sink.data("hello world\r\nsecond line");
        let mut view = View::default();
        assert_eq!(view.select_all("t", &manager, false), None);
        let all = view.select_all("t", &manager, true).unwrap_or_default();
        assert!(all.starts_with("hello world\nsecond line"), "{all:?}");
    }

    #[test]
    fn the_256_colours() {
        assert_eq!(palette(1), Color32::from_rgb(0xcc, 0, 0));
        assert_eq!(palette(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(palette(196), Color32::from_rgb(255, 0, 0));
        assert_eq!(palette(231), Color32::from_rgb(255, 255, 255));
        assert_eq!(palette(232), Color32::from_rgb(8, 8, 8));
        assert_eq!(palette(255), Color32::from_rgb(238, 238, 238));
    }
}
