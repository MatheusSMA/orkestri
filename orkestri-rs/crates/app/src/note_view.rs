//! Own (owner request 2026-12-22, BUGS #629): the note as Anytype's page: the first line is its title, large; every line a
//! block with a handle at its left; `/` opens the kinds of block; a selection shows its bar. It draws a `note_doc::Doc` and
//! hears the mouse and the keyboard over all of it (one field, so a selection goes across blocks).
//!
//! `show` paints the editor of a note (`App::editors`), whose `text` stays the Markdown: what was typed is written there and
//! stored by `editor::frame` as before, and a text put there by another (an agent, a coop guest) is read again.
//! ponytail: an input method's text shows when it is committed, not while it is composed.
use crate::cards::tools::{self, pick};
use crate::draw::{self, sans};
use crate::menu::Item;
use crate::note_doc::{Block, Doc, Kind, Pos, Sel, Tag, inline, urls};
use crate::{App, editor};
use eframe::egui::{self, Align2, Color32, CursorIcon, Event, FontId, Id, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
    text::{CCursor, CharIndex, LayoutJob, TextFormat}};
use std::ops::Range;
use std::sync::{Arc, Mutex};

/// How the note is drawn: its face, size and colours, and what may be done in it.
pub struct Look<'a> {
    pub font: Option<&'a str>,
    pub size: f32,
    pub ink: Color32,
    /// The ink is light (a dark paper).
    pub light: bool,
    /// Only read: no caret, no handles.
    pub reading: bool,
    /// Nothing in it changes, not even a task.
    pub locked: bool,
}

/// The `/` being typed: its block and place, and the row picked.
struct Slash {
    block: u64,
    at: usize,
    row: usize,
}

#[derive(PartialEq)]
enum Bar {
    Tools,
    Colors,
    Link(String),
}

pub struct NoteView {
    pub doc: Doc,
    goal: Option<f32>,
    slash: Option<Slash>,
    bar: Bar,
    /// The keyboard comes back to the text once the press that took it is over.
    refocus: bool,
    /// The block the handle carries.
    drag: Option<u64>,
    /// The block whose menu is open.
    menu: u64,
    heights: Heights,
    /// The last time the caret moved: it does not blink then, and is scrolled to once.
    moved: f64,
    follow: bool,
}

/// The blocks of the last copy made in a note, beside the text it put on the clipboard.
static COPIED: Mutex<Option<(String, Vec<Block>)>> = Mutex::new(None);

/// The colours of words and grounds: what the file holds, and the same on a dark paper.
const INKS: [(u32, u32, &str, &str); 9] = [
    (0x7d7a75, 0xa8a6a2, "Cinza", "Grey"), (0x9a6a3a, 0xc9a27c, "Marrom", "Brown"), (0xc2600c, 0xf0a15a, "Laranja", "Orange"),
    (0x947000, 0xe6c44d, "Amarelo", "Yellow"), (0x2f7d4f, 0x6fcf97, "Verde", "Green"), (0x2a6fc9, 0x7fb2f5, "Azul", "Blue"),
    (0x7a4fd0, 0xb79bf5, "Roxo", "Purple"), (0xc23b84, 0xf08abf, "Rosa", "Pink"), (0xcf3a33, 0xf58a84, "Vermelho", "Red"),
];

fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn hex(v: u32) -> String {
    format!("#{v:06x}")
}

/// The colour a mark names, as it reads on this paper.
fn ink_of(name: &str, light: bool) -> Option<Color32> {
    match INKS.iter().find(|c| hex(c.0) == name) {
        Some(c) => Some(rgb(if light { c.1 } else { c.0 })),
        None => draw::css_color(name),
    }
}

/// What a row of the `/` menu does.
#[derive(Clone, PartialEq, Debug)]
enum Act {
    Turn(Kind),
    File,
}

/// The rows of the `/` menu that go with what was typed after it: (name, glyph, what it does).
fn rows(filter: &str, english: bool) -> Vec<(&'static str, &'static str, Act)> {
    let all = [
        ("Texto", "Text", "type", Act::Turn(Kind::Text)),
        ("Título", "Title", "heading-1", Act::Turn(Kind::Head(1))),
        ("Subtítulo", "Heading", "heading-2", Act::Turn(Kind::Head(2))),
        ("Título pequeno", "Subheading", "heading-3", Act::Turn(Kind::Head(3))),
        ("Lista", "Bulleted list", "list", Act::Turn(Kind::Bullet)),
        ("Lista numerada", "Numbered list", "list-ordered", Act::Turn(Kind::Number(1))),
        ("Tarefa", "Task", "list-checks", Act::Turn(Kind::Task(false))),
        ("Recolhível", "Toggle", "chevron-right", Act::Turn(Kind::Toggle(true))),
        ("Citação", "Quote", "text-quote", Act::Turn(Kind::Quote)),
        ("Destaque", "Callout", "lightbulb", Act::Turn(Kind::Callout)),
        ("Código", "Code", "code", Act::Turn(Kind::Code(String::new()))),
        ("Divisor", "Divider", "minus", Act::Turn(Kind::Rule)),
        ("Imagem ou arquivo", "Image or file", "image", Act::File),
    ];
    let wanted = plain(filter);
    all.into_iter().filter(|(pt, en, _, _)| plain(pt).contains(&wanted) || plain(en).contains(&wanted)).map(|(pt, en, glyph, act)| (if english { en } else { pt }, glyph, act)).collect()
}

/// Lower case and without accents.
fn plain(text: &str) -> String {
    text.to_lowercase().chars().map(|c| match c { 'á' | 'à' | 'â' | 'ã' => 'a', 'é' | 'ê' => 'e', 'í' => 'i', 'ó' | 'ô' | 'õ' => 'o', 'ú' | 'ü' => 'u', 'ç' => 'c', c => c }).collect()
}

/// The place a word before `c` starts, and the one the next word starts after it.
fn word_back(text: &str, c: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut i = c.min(chars.len());
    while i > 0 && !chars[i - 1].is_alphanumeric() { i -= 1 }
    while i > 0 && chars[i - 1].is_alphanumeric() { i -= 1 }
    i
}

fn word_on(text: &str, c: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut i = c;
    while i < chars.len() && chars[i].is_alphanumeric() { i += 1 }
    while i < chars.len() && !chars[i].is_alphanumeric() { i += 1 }
    i
}

/// The word at `c`.
fn word_at(text: &str, c: usize) -> Range<usize> {
    let chars: Vec<char> = text.chars().collect();
    let word = |i: usize| chars.get(i).is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let (mut a, mut b) = (c, c);
    while a > 0 && word(a - 1) { a -= 1 }
    while word(b) { b += 1 }
    a..b
}

// ---- layout ----------------------------------------------------------------------------------------------------------

/// A block as laid out: the band it takes, where its text starts, and its text.
struct Line {
    b: usize,
    band: Rect,
    at: Pos2,
    galley: Option<Arc<egui::Galley>>,
    /// A table drawn as one: its cells (place, text) and its columns and rows.
    grid: Option<Grid>,
    /// Font size on the screen: what its marker is sized and placed by.
    size: f32,
}

struct Grid {
    rect: Rect,
    cells: Vec<(Pos2, Arc<egui::Galley>)>,
    columns: Vec<f32>,
    rows: Vec<f32>,
}

const MONO: &str = "Cascadia Mono";

fn format(ui: &Ui, look: &Look, tags: &[&Tag], size: f32, bold: bool, line: f32, mono: bool, color: Color32) -> TextFormat {
    let code = mono || tags.contains(&&Tag::Code);
    let bold = bold || tags.contains(&&Tag::Bold);
    let em = tags.contains(&&Tag::Italic);
    let font = if code { MONO } else { look.font.unwrap_or(editor::NOTE_FONT) };
    let (family, _) = editor::family(ui, font, bold as usize + 2 * em as usize);
    let mut out = TextFormat { font_id: FontId::new(if code { size * 0.92 } else { size }, family), color, line_height: Some(line), ..Default::default() };
    // The interface's sans has no italic of its own: it is leaned.
    out.italics = em && font == editor::SANS;
    let rule = (size / 15.0).max(0.5);
    for t in tags {
        match t {
            Tag::Ink(c) => if let Some(c) = ink_of(c, look.light) { out.color = c },
            Tag::Under => out.underline = Stroke::new(rule, out.color),
            Tag::Link(_) => out.underline = Stroke::new(rule, out.color.gamma_multiply(0.55)),
            Tag::Strike => out.strikethrough = Stroke::new(rule, out.color),
            _ => {}
        }
    }
    out
}

/// The words of a block with their marks. `done`: a ticked task, faded and struck.
#[allow(clippy::too_many_arguments)]
fn words(ui: &Ui, look: &Look, text: &str, marks: &[crate::note_doc::Mark], size: f32, bold: bool, height: f32, wrap: f32, done: bool) -> Arc<egui::Galley> {
    let color = if done { look.ink.gamma_multiply(0.45) } else { look.ink };
    let mut marks = marks.to_vec();
    marks.extend(urls(text).into_iter().map(|(r, u)| crate::note_doc::Mark { from: r.start, to: r.end, tag: Tag::Link(u) }));
    let bytes: Vec<usize> = text.char_indices().map(|(b, _)| b).chain([text.len()]).collect();
    let n = bytes.len() - 1;
    let mut cuts: Vec<usize> = marks.iter().flat_map(|m| [m.from.min(n), m.to.min(n)]).chain([0, n]).collect();
    cuts.sort();
    cuts.dedup();
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap.max(1.0);
    for w in cuts.windows(2) {
        let tags: Vec<&Tag> = marks.iter().filter(|m| m.from <= w[0] && m.to >= w[1]).map(|m| &m.tag).collect();
        let mut f = format(ui, look, &tags, size, bold, size * height, false, color);
        if done { f.strikethrough = Stroke::new((size / 15.0).max(0.5), color) }
        job.append(&text[bytes[w[0]]..bytes[w[1]]], 0.0, f);
    }
    if n == 0 {
        job.append("", 0.0, format(ui, look, &[], size, bold, size * height, false, color));
    }
    let ruled = job.sections.iter().any(|s| s.format.underline != Stroke::NONE || s.format.strikethrough != Stroke::NONE);
    let mut galley = ui.fonts_mut(|f| f.layout_job(job));
    if ruled { editor::lines_by_the_font(Arc::make_mut(&mut galley), height) }
    galley
}

/// Code, coloured by kind of word (a table's Markdown: plain).
fn code(ui: &Ui, look: &Look, text: &str, lang: Option<&str>, size: f32, wrap: f32) -> Arc<egui::Galley> {
    use crate::cards::terminal::rich::{Tok, tokens};
    let shade = |i: usize| rgb(if look.light { INKS[i].1 } else { INKS[i].0 });
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap.max(1.0);
    let f = |color| format(ui, look, &[], size, false, size * 1.45, true, color);
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 { job.append("\n", 0.0, f(look.ink)) }
        match lang {
            Some(lang) => for (r, kind) in tokens(lang, line) {
                job.append(&line[r], 0.0, f(match kind { Tok::Plain => look.ink, Tok::Keyword => shade(6), Tok::String => shade(4), Tok::Comment => shade(0), Tok::Number => shade(2) }));
            },
            None => job.append(line, 0.0, f(look.ink)),
        }
    }
    if text.is_empty() { job.append("", 0.0, f(look.ink)) }
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The size of a block's text beside the note's, whether it is bold, and its line height.
fn scale(kind: &Kind, title: bool) -> (f32, bool, f32) {
    match kind {
        _ if title => (1.75, true, 1.25),
        Kind::Head(1) => (1.5, true, 1.3),
        Kind::Head(2) => (1.28, true, 1.3),
        Kind::Head(3) => (1.12, true, 1.35),
        Kind::Head(_) => (1.0, true, 1.45),
        _ => (1.0, false, 1.5),
    }
}

fn grid(ui: &Ui, look: &Look, text: &str, at: Pos2, wide: f32, z: f32) -> Grid {
    let split = |line: &str| -> Vec<String> {
        let line = line.trim();
        let line = line.strip_prefix('|').unwrap_or(line);
        let line = if line.ends_with("\\|") { line } else { line.strip_suffix('|').unwrap_or(line) };
        let mut out = vec![String::new()];
        let mut before = ' ';
        for c in line.chars() {
            if c == '|' && before != '\\' { out.push(String::new()) } else { out.last_mut().unwrap().push(c) }
            before = c;
        }
        out.iter().map(|c| c.trim().replace("\\|", "|")).collect()
    };
    let rows: Vec<Vec<String>> = text.split('\n').enumerate().filter(|(i, _)| *i != 1).map(|(_, l)| split(l)).collect();
    let count = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let size = look.size * 0.94 * z;
    let (px, py) = (8.0 * z, 5.0 * z);
    let cell = |r: usize, c: usize, wrap: f32| { let (t, m) = inline(rows[r].get(c).map_or("", String::as_str)); words(ui, look, &t, &m, size, r == 0, 1.4, wrap, false) };
    let natural: Vec<f32> = (0..count).map(|c| (0..rows.len()).map(|r| cell(r, c, f32::INFINITY).size().x).fold(24.0 * z, f32::max) + 2.0 * px).collect();
    let sum: f32 = natural.iter().sum();
    let columns: Vec<f32> = if sum <= wide { natural } else { natural.iter().map(|w| w * wide / sum).collect() };
    let (mut cells, mut heights, mut y) = (vec![], vec![], 0.0);
    for r in 0..rows.len() {
        let mut x = 0.0;
        let made: Vec<_> = (0..count).map(|c| { let g = cell(r, c, columns[c] - 2.0 * px); let p = at + Vec2::new(x + px, y + py); x += columns[c]; (p, g) }).collect();
        let h = made.iter().map(|(_, g)| g.size().y).fold(size * 1.4, f32::max) + 2.0 * py;
        cells.extend(made);
        heights.push(h);
        y += h;
    }
    Grid { rect: Rect::from_min_size(at, Vec2::new(columns.iter().sum(), y)), cells, columns, rows: heights }
}

/// How high each block was the last time its words were laid, by its id: (all that its height comes from, the height).
/// A long note lays only what is near the view (3000 lines took 30 ms of every frame of the canvas).
type Heights = std::collections::HashMap<u64, (u64, f32)>;

/// The blocks that show, one under the other from `area`'s top. `open`: the block with the caret (its table shows as text).
#[allow(clippy::too_many_arguments)]
fn lay(ui: &Ui, doc: &Doc, heights: &mut Heights, look: &Look, area: Rect, gutter: f32, z: f32, open: Option<usize>) -> (Vec<Line>, f32) {
    let hidden = doc.hidden();
    let mut out: Vec<Line> = vec![];
    let mut y = area.top() + 10.0 * z;
    let right = area.right() - 14.0 * z;
    let near = ui.clip_rect().expand2(Vec2::new(0.0, ui.clip_rect().height().max(400.0)));
    let head = doc.sel.head.b;
    if heights.len() > 2 * doc.blocks.len() + 64 { heights.clear() }
    for (b, block) in doc.blocks.iter().enumerate().filter(|(b, _)| !hidden[*b]) {
        let title = b == 0 && doc.title();
        let (k, bold, height) = scale(&block.kind, title);
        let size = look.size * k * z;
        if matches!(block.kind, Kind::Head(_)) && b > 0 { y += look.size * 0.55 * z }
        let left = area.left() + gutter + block.depth as f32 * 22.0 * z;
        // Where its words start, and the room over and under them.
        let (inset, pad) = match block.kind {
            _ if title => (0.0, 0.0),
            Kind::Bullet | Kind::Number(_) | Kind::Task(_) | Kind::Toggle(_) => (22.0, 0.0),
            Kind::Quote => (14.0, 1.0),
            Kind::Callout => (34.0, 9.0),
            Kind::Code(_) => (12.0, 10.0),
            Kind::Table if open == Some(b) => (12.0, 10.0),
            _ => (0.0, 0.0),
        };
        let at = Pos2::new(left + inset * z, y + pad * z);
        let end = if pad > 1.0 { right - 10.0 * z } else { right };
        let wide = (end - at.x).max(20.0 * z);
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::hash::DefaultHasher::new();
            (&block.text, title, open == Some(b), look.font, [size, wide, z, ui.pixels_per_point()].map(f32::to_bits)).hash(&mut h);
            (&block.kind, &block.marks).hash(&mut h);
            h.finish()
        };
        let known = heights.get(&block.id).filter(|k| k.0 == key).map(|k| k.1).filter(|h| b.abs_diff(head) > 1 && !near.y_range().intersects(egui::Rangef::new(y, y + h)));
        let (mut galley, mut table) = (None, None);
        let high = known.unwrap_or_else(|| match &block.kind {
            Kind::Rule => 18.0 * z,
            Kind::Picture => match editor::image_line(&block.text) {
                Some(p) => editor::picture_room(&p, editor::image_width(&block.text), wide, z).y.max(18.0 * z) + 8.0 * z,
                None => 34.0 * z,
            },
            Kind::Table if open != Some(b) => { let g = grid(ui, look, &block.text, at, wide, z); let h = g.rect.height(); table = Some(g); h }
            Kind::Table => { let g = code(ui, look, &block.text, None, size * 0.92, wide); let h = g.size().y; galley = Some(g); h }
            Kind::Code(lang) => { let g = code(ui, look, &block.text, Some(lang), size * 0.96, wide); let h = g.size().y; galley = Some(g); h }
            kind => { let g = words(ui, look, &block.text, &block.marks, size, bold, height, wide, *kind == Kind::Task(true)); let h = g.size().y; galley = Some(g); h }
        } + 2.0 * pad * z);
        // A picture may be another one next time: its file says.
        if block.kind != Kind::Picture { heights.insert(block.id, (key, high)); }
        out.push(Line { b, band: Rect::from_min_max(Pos2::new(area.left(), y), Pos2::new(area.right(), y + high)), at, galley, grid: table, size });
        y += high + if title { 8.0 } else if pad > 1.0 { 6.0 } else { 3.0 } * z;
    }
    (out, y - area.top() + 10.0 * z)
}

/// A place of a laid text. Where a line wraps, one index is both the end of a row and the start of the next: it is the
/// start here (else an arrow down from the left edge never leaves the row), and the end of the row is one letter before.
fn at(c: usize) -> CCursor {
    CCursor { index: CharIndex(c), prefer_next_row: true }
}

fn place(g: &egui::Galley, c: CCursor) -> usize {
    let mut from = 0;
    for (i, row) in g.rows.iter().enumerate() {
        let end = from + row.row.char_count_excluding_newline().0;
        if !c.prefer_next_row && c.index.0 == end && end > from && !row.ends_with_newline && i + 1 < g.rows.len() { return end - 1 }
        from = end + row.ends_with_newline as usize;
    }
    c.index.0
}

fn hit(lines: &[Line], p: Pos2) -> Pos {
    let Some(l) = lines.iter().find(|l| p.y < l.band.bottom()).or(lines.last()) else { return Pos::default() };
    Pos { b: l.b, c: l.galley.as_ref().map_or(0, |g| place(g, g.cursor_from_pos(p - l.at))) }
}

fn caret(lines: &[Line], p: Pos) -> Option<Rect> {
    let l = lines.iter().find(|l| l.b == p.b)?;
    Some(match &l.galley {
        Some(g) => g.pos_from_cursor(at(p.c)).translate(l.at.to_vec2()),
        None => Rect::from_min_size(Pos2::new(l.at.x, l.band.top()), Vec2::new(0.0, l.band.height())),
    })
}

/// Where chars `r` of a laid text stand, a box for each row of them; `on`: they go on in the next block.
fn spans(l: &Line, g: &egui::Galley, r: &Range<usize>, on: bool, z: f32) -> Vec<Rect> {
    let mut out = vec![];
    let mut from = 0;
    for row in &g.rows {
        let n = row.row.char_count_excluding_newline().0;
        let (a, b) = (r.start.max(from), r.end.min(from + n));
        let further = r.end > from + n || on && b == from + n;
        if a <= b && (a < b || further) {
            let x = |c: usize| l.at.x + row.pos.x + row.row.x_offset(CharIndex(c - from));
            let y = l.at.y + row.pos.y;
            // A line break taken in shows as a little past the words.
            let past = if further && (row.ends_with_newline || on) || n == 0 { 4.0 * z } else { 0.0 };
            out.push(Rect::from_min_max(Pos2::new(x(a), y), Pos2::new(x(b) + past, y + row.row.height())));
        }
        from += n + row.ends_with_newline as usize;
    }
    out
}

/// The place a row over or under `p`, at the x the caret started from.
fn beside(lines: &[Line], p: Pos, down: bool, goal: f32) -> Option<Pos> {
    let i = lines.iter().position(|l| l.b == p.b)?;
    let (l, r) = (&lines[i], caret(lines, p)?);
    let to = |l: &Line, y: f32| Pos { b: l.b, c: l.galley.as_ref().map_or(0, |g| place(g, g.cursor_from_pos(Vec2::new(goal - l.at.x, y)))) };
    if let Some(g) = &l.galley {
        let y = if down { r.bottom() + r.height() / 2.0 } else { r.top() - r.height() / 2.0 } - l.at.y;
        if y > 0.0 && y < g.size().y {
            return Some(to(l, y));
        }
    }
    let next = if down { lines.get(i + 1) } else { i.checked_sub(1).map(|i| &lines[i]) }?;
    let high = next.galley.as_ref().map_or(0.0, |g| g.size().y);
    Some(to(next, if down { 1.0 } else { high - 1.0 }))
}

/// The link under the pointer.
fn link_at(doc: &Doc, lines: &[Line], p: Pos2) -> Option<String> {
    let at = hit(lines, p);
    let r = caret(lines, at)?;
    if !r.y_range().contains(p.y) || (r.left() - p.x).abs() > r.height() {
        return None;
    }
    // The place is the nearest side of the letter: the letter itself is the one at its left or its right.
    doc.link(if p.x < r.left() { Pos { c: at.c.checked_sub(1)?, ..at } } else { at }).map(|l| l.1)
}

/// A link of a note: a page or an address in the person's browser, a file of this computer in its program (one that runs
/// is shown in its folder, and none is opened while a workspace of another computer shows: as a checklist's, BUGS #627).
fn follow_link(url: &str) {
    let lower = url.to_ascii_lowercase();
    if ["https://", "http://", "mailto:"].iter().any(|s| lower.starts_with(s)) {
        let _ = crate::desktop_host::open_as_person(url);
        return;
    }
    let path = url.strip_prefix("file:///").unwrap_or(url).replace("%20", " ");
    if crate::coop::showing() || !std::path::Path::new(&path).is_absolute() {
        return;
    }
    let target = if ork_desktop::attachments::runs(&path) { std::path::Path::new(&path).parent().map(|p| p.to_string_lossy().into_owned()) } else { Some(path) };
    if let Some(target) = target {
        let _ = crate::desktop_host::open_as_person(&target);
    }
}

// ---- the editor --------------------------------------------------------------------------------------------------------

impl NoteView {
    fn new(text: &str) -> Self {
        NoteView { doc: Doc::read(text), goal: None, slash: None, bar: Bar::Tools, refocus: false, drag: None, menu: 0, heights: Heights::new(), moved: 0.0, follow: false }
    }

    fn at(&self, id: u64) -> Option<usize> {
        self.doc.blocks.iter().position(|b| b.id == id)
    }

    fn go(&mut self, to: Pos, keep: bool, now: f64) {
        let to = self.doc.clamp(to);
        self.doc.sel = if keep { Sel { head: to, ..self.doc.sel } } else { Sel::at(to) };
        self.doc.pending = None;
        (self.moved, self.follow) = (now, true);
    }

    /// What was typed after the `/`, while its menu is open.
    fn filter(&self) -> Option<String> {
        let s = self.slash.as_ref()?;
        let head = self.doc.sel.head;
        let block = self.doc.blocks.get(head.b).filter(|b| b.id == s.block && self.doc.sel.empty() && head.c > s.at)?;
        let text: String = block.text.chars().skip(s.at).take(head.c - s.at).collect();
        text.strip_prefix('/').map(str::to_owned)
    }

    fn choose(&mut self, act: Act, now: f64) -> bool {
        let head = self.doc.sel.head;
        if let Some(s) = self.slash.take() {
            self.doc.take_back(s.at..head.c, now);
        }
        match act {
            Act::Turn(kind) => { self.doc.turn(kind, now); false }
            Act::File => true,
        }
    }

    /// One event of the keyboard. True when the text changed.
    fn key(&mut self, ui: &Ui, lines: &[Line], event: &Event, look: &Look, english: bool, files: &mut bool) -> bool {
        let now = ui.input(|i| i.time);
        let head = self.doc.sel.head;
        let edits = !look.reading && !look.locked;
        match event {
            Event::Copy | Event::Cut => {
                if !self.doc.sel.empty() {
                    let text = self.doc.copied();
                    *COPIED.lock().unwrap() = Some((text.clone(), self.doc.fragment()));
                    ui.ctx().copy_text(text);
                    if *event == Event::Cut && edits {
                        self.doc.erase_selected(now);
                        return true;
                    }
                }
                false
            }
            Event::Paste(text) if edits && !text.is_empty() => {
                let same = |a: &str| a.replace("\r\n", "\n") == text.replace("\r\n", "\n");
                let kept = COPIED.lock().unwrap().as_ref().filter(|(t, _)| same(t)).map(|(_, b)| b.clone());
                self.doc.paste(text, kept, now);
                true
            }
            Event::Text(text) | Event::Ime(egui::ImeEvent::Commit(text)) if edits && !text.is_empty() && text != "\n" && text != "\r" => {
                self.doc.type_text(text, now);
                let Pos { b, c } = self.doc.sel.head;
                let block = &self.doc.blocks[b];
                let before = c.checked_sub(2).and_then(|i| block.text.chars().nth(i));
                if text == "/" && !block.kind.raw() && before.is_none_or(char::is_whitespace) && block.text.chars().nth(c.wrapping_sub(1)) == Some('/') {
                    self.slash = Some(Slash { block: block.id, at: c - 1, row: 0 });
                } else if let Some(s) = &mut self.slash {
                    s.row = 0;
                }
                true
            }
            Event::Key { key, pressed: true, modifiers: m, .. } => {
                if let Some(filter) = self.filter() {
                    let list = rows(&filter, english);
                    let row = self.slash.as_ref().map_or(0, |s| s.row);
                    match key {
                        Key::Escape => { self.slash = None; return false }
                        Key::ArrowDown | Key::ArrowUp if !list.is_empty() => {
                            let n = list.len();
                            self.slash.as_mut().unwrap().row = if *key == Key::ArrowDown { (row + 1) % n } else { (row + n - 1) % n };
                            return false;
                        }
                        Key::Enter | Key::Tab if !list.is_empty() => {
                            *files = self.choose(list[row.min(list.len() - 1)].2.clone(), now);
                            return true;
                        }
                        _ => {}
                    }
                }
                let word = m.command || m.alt;
                let text = &self.doc.blocks[head.b].text;
                let row_edge = |end: bool| {
                    let l = lines.iter().find(|l| l.b == head.b)?;
                    let g = l.galley.as_ref()?;
                    let c = at(head.c);
                    Some(Pos { b: head.b, c: place(g, if end { g.cursor_end_of_row(&c) } else { g.cursor_begin_of_row(&c) }) })
                };
                if !matches!(key, Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown) { self.goal = None }
                match key {
                    // As code editors have them: Alt moves the lines, Shift+Alt doubles them, Ctrl+Shift+K takes them out.
                    Key::ArrowUp | Key::ArrowDown if m.alt && m.shift && !m.command && edits => { let r = self.doc.lines(); self.doc.duplicate(r, *key == Key::ArrowDown, now); return true }
                    Key::ArrowUp | Key::ArrowDown if (m.alt != m.command) && (m.alt || m.shift) && edits => { self.doc.nudge(*key == Key::ArrowDown, now); return true }
                    Key::ArrowLeft | Key::ArrowRight if !m.shift && !self.doc.sel.empty() => {
                        let (a, b) = self.doc.sel.ends();
                        self.go(if *key == Key::ArrowLeft { a } else { b }, false, now);
                    }
                    Key::ArrowLeft => {
                        let to = if head.c > 0 { Pos { b: head.b, c: if word { word_back(text, head.c) } else { head.c - 1 } } } else { self.doc.beside(head.b, false).map_or(head, |b| Pos { b, c: self.doc.blocks[b].len() }) };
                        self.go(to, m.shift, now);
                    }
                    Key::ArrowRight => {
                        let to = if head.c < self.doc.blocks[head.b].len() { Pos { b: head.b, c: if word { word_on(text, head.c) } else { head.c + 1 } } } else { self.doc.beside(head.b, true).map_or(head, |b| Pos { b, c: 0 }) };
                        self.go(to, m.shift, now);
                    }
                    Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => {
                        let down = matches!(key, Key::ArrowDown | Key::PageDown);
                        let goal = *self.goal.get_or_insert_with(|| caret(lines, head).map_or(0.0, |r| r.left()));
                        let mut to = head;
                        for _ in 0..if matches!(key, Key::PageUp | Key::PageDown) { 12 } else { 1 } {
                            let edge = Pos { b: to.b, c: if down { self.doc.blocks[to.b].len() } else { 0 } };
                            to = beside(lines, to, down, goal).unwrap_or(edge);
                        }
                        self.go(to, m.shift, now);
                    }
                    Key::Home => self.go(if m.command { Pos::default() } else { row_edge(false).unwrap_or(head) }, m.shift, now),
                    Key::End => self.go(if m.command { self.doc.end() } else { row_edge(true).unwrap_or(head) }, m.shift, now),
                    Key::A if m.command && !m.alt => {
                        // The block first, then all of it.
                        let len = self.doc.blocks[head.b].len();
                        let whole = Sel { anchor: Pos { b: head.b, c: 0 }, head: Pos { b: head.b, c: len } };
                        self.doc.sel = if len > 0 && self.doc.sel != whole && self.doc.sel.anchor.b == head.b { whole } else { Sel { anchor: Pos::default(), head: self.doc.end() } };
                    }
                    _ if !edits => return false,
                    Key::Enter if m.command => { self.doc.tick(head.b, now); return true }
                    Key::Enter => { self.doc.enter(m.shift, now); return true }
                    Key::Backspace => { let w = word.then(|| word_back(text, head.c)); self.doc.backspace(w, now); return true }
                    Key::Delete => { let w = word.then(|| word_on(text, head.c)); self.doc.delete(w, now); return true }
                    Key::Tab => { self.doc.indent(!m.shift, now); return true }
                    Key::Z if m.command && !m.alt => { if m.shift { self.doc.redo() } else { self.doc.undo() } return true }
                    Key::Y if m.command && !m.alt => { self.doc.redo(); return true }
                    Key::B if m.command && !m.alt => { self.doc.toggle(Tag::Bold, now); return true }
                    Key::I if m.command && !m.alt => { self.doc.toggle(Tag::Italic, now); return true }
                    Key::U if m.command && !m.alt => { self.doc.toggle(Tag::Under, now); return true }
                    Key::S if m.command && m.shift && !m.alt => { self.doc.toggle(Tag::Strike, now); return true }
                    Key::E if m.command && !m.alt => { self.doc.toggle(Tag::Code, now); return true }
                    Key::K if m.command && m.shift && !m.alt => { let r = self.doc.lines(); self.doc.remove_lines(r, now); return true }
                    Key::K if m.command && !m.alt && !self.doc.sel.empty() => self.bar = Bar::Link(self.address()),
                    Key::D if m.command && !m.alt => { let r = self.doc.lines(); self.doc.duplicate(r, true, now); return true }
                    _ => {}
                }
                false
            }
            _ => false,
        }
    }

    /// The address the selection already links to.
    fn address(&self) -> String {
        self.doc.link(self.doc.sel.ends().0).map(|l| l.1).unwrap_or_default()
    }
}

/// Puts `lines` (Markdown) where the caret of the note `key` is (at the end when it was never in it).
pub fn insert(app: &mut App, key: &str, lines: &str, now: f64) {
    let Some(e) = app.editors.open.get_mut(key).filter(|e| e.loaded) else { return };
    let mut view = e.note.take().filter(|v| v.doc.source == e.text).unwrap_or_else(|| { let mut v = Box::new(NoteView::new(&e.text)); v.doc.sel = Sel::at(v.doc.end()); v });
    view.doc.paste(lines, None, now);
    store(e, &mut view.doc, now);
    (view.refocus, view.follow, view.moved) = (true, true, now);
    e.note = Some(view);
}

/// What the blocks say goes to the editor's text, to be stored as what is typed is.
fn store(e: &mut editor::Editor, doc: &mut Doc, now: f64) {
    let text = doc.write();
    if text != e.text {
        doc.source = text.clone();
        e.text = text;
        e.unsaved = Some(now);
        e.dirty = true;
    }
}

/// What the menu of a block's handle asks.
#[derive(Clone)]
enum Ask {
    Turn(Kind),
    Ink(Option<u32>),
    Back(Option<u32>),
    Duplicate,
    Delete,
}

/// Paints the note `key` filling `rect` and takes what is done in it. True when it asks for a picture or a file.
pub fn show(app: &mut App, ui: &mut Ui, key: &str, rect: Rect, z: f32, look: &Look) -> bool {
    let asked = app.editors.focus.as_deref() == Some(key);
    if asked { app.editors.focus = None }
    let Some(e) = app.editors.open.get_mut(key) else { return false };
    editor::seen(e);
    let mut view = e.note.take().unwrap_or_else(|| Box::new(NoteView::new(&e.text)));
    view.refocus |= asked && !look.reading;
    if view.doc.source != e.text {
        // Another wrote it: its blocks, the caret where it was.
        let sel = view.doc.sel;
        view.doc = Doc::read(&e.text);
        view.doc.sel = Sel { anchor: view.doc.clamp(sel.anchor), head: view.doc.clamp(sel.head) };
        view.slash = None;
    }
    let look = &Look { locked: look.locked || !e.loaded, ..*look };
    let id = Id::NULL.with(("editor", key));
    if view.refocus {
        // egui takes the keyboard from a field a press lands outside of: given back in a frame with none.
        if ui.input(|i| i.pointer.any_click() || i.pointer.any_down()) { ui.ctx().request_repaint() } else { ui.memory_mut(|m| m.request_focus(id)); view.refocus = false }
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(("editor-ui", key)));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.style_mut().spacing.scroll.floating = true;
    let mut out = (false, false, 0.0, false);
    egui::ScrollArea::vertical().id_salt(("editor-scroll", key)).auto_shrink([false, false]).show(&mut child, |ui| {
        out = field(app, ui, &mut view, key, id, rect, z, look);
    });
    let now = ui.input(|i| i.time);
    let Some(e) = app.editors.open.get_mut(key) else { return false };
    (e.over, e.focused) = (out.2 - rect.height(), out.3);
    if out.0 { store(e, &mut view.doc, now) }
    e.note = Some(view);
    out.1
}

/// The text itself inside its scroll: (changed, a file asked for, its height, has the keyboard).
#[allow(clippy::too_many_arguments)]
fn field(app: &mut App, ui: &mut Ui, view: &mut NoteView, key: &str, id: Id, rect: Rect, z: f32, look: &Look) -> (bool, bool, f32, bool) {
    let edits = !look.reading && !look.locked;
    let gutter = if !edits { 14.0 } else if rect.width() < 230.0 * z { 22.0 } else { 38.0 } * z;
    let origin = ui.max_rect().min;
    let area = Rect::from_min_size(origin, Vec2::new(rect.width(), rect.height()));
    let english = app.texts.english;
    let now = ui.input(|i| i.time);
    let (mut changed, mut files, mut clicked_below) = (false, false, false);
    let mut focused = ui.memory(|m| m.has_focus(id));
    let open = |view: &NoteView, focused: bool| (focused && edits).then_some(view.doc.sel.head.b);
    let at_open = open(view, focused);
    let (mut lines, mut high) = lay(ui, &view.doc, &mut view.heights, look, area, gutter, z, at_open);
    let mut shown_table = open(view, focused).filter(|b| view.doc.blocks[*b].kind == Kind::Table);
    let full = Rect::from_min_size(origin, Vec2::new(rect.width(), high.max(rect.height())));
    ui.allocate_rect(full, Sense::hover());
    let response = ui.interact(full, id, Sense::click_and_drag());

    // The mouse.
    let pointer = ui.input(|i| i.pointer.latest_pos()).filter(|_| response.contains_pointer() || response.dragged());
    let (pressed, down, shift, ctrl) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers.shift, i.modifiers.command));
    let link = pointer.filter(|_| response.contains_pointer()).and_then(|p| link_at(&view.doc, &lines, p));
    if let Some(p) = pointer {
        // A press let go within one frame (a tap) is one too.
        if response.is_pointer_button_down_on() && down || pressed && response.clicked() {
            let to = hit(&lines, p);
            if pressed {
                (view.goal, view.slash, view.bar) = (None, None, Bar::Tools);
                view.go(to, shift && focused, now);
                view.follow = false;
            } else if view.doc.sel.head != to {
                view.go(to, true, now);
            }
        }
        if response.clicked() {
            match &link {
                Some(url) if ctrl || look.reading => follow_link(url),
                // Under the last block: a new line there, as a page goes on.
                _ if edits && lines.last().is_some_and(|l| p.y > l.band.bottom() + 4.0 * z) => {
                    let last = &view.doc.blocks[view.doc.end().b];
                    if last.kind != Kind::Text || !last.text.is_empty() {
                        view.doc.add_after(view.doc.family(0).end.max(view.doc.blocks.len()) - 1, now);
                        let n = view.doc.blocks.len() - 1;
                        view.doc.blocks[n].depth = 0;
                        (changed, clicked_below) = (true, true);
                    }
                    let end = view.doc.end();
                    view.go(end, false, now);
                }
                _ => {}
            }
            if !focused { ui.memory_mut(|m| m.request_focus(id)); focused = true }
        }
        if response.double_clicked() {
            let at = hit(&lines, p);
            let r = word_at(&view.doc.blocks[at.b].text, at.c);
            view.doc.sel = Sel { anchor: Pos { b: at.b, c: r.start }, head: Pos { b: at.b, c: r.end } };
        } else if response.triple_clicked() {
            let at = hit(&lines, p);
            view.doc.sel = Sel { anchor: Pos { b: at.b, c: 0 }, head: Pos { b: at.b, c: view.doc.blocks[at.b].len() } };
        }
    }
    if response.drag_started() && !focused { ui.memory_mut(|m| m.request_focus(id)); focused = true }
    if response.hovered() {
        ui.ctx().set_cursor_icon(if link.is_some() && (ctrl || look.reading) { CursorIcon::PointingHand } else { CursorIcon::Text });
        if let Some(url) = &link {
            let how = if look.reading { String::new() } else { format!("\n{}", if english { "Ctrl+click to open" } else { "Ctrl+clique para abrir" }) };
            response.clone().on_hover_text_at_pointer(format!("{url}{how}"));
        }
    }

    // The keyboard.
    if focused {
        let filter = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: view.slash.is_some() || view.bar != Bar::Tools };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
        for event in ui.input(|i| i.filtered_events(&filter)) {
            if view.key(ui, &lines, &event, look, english, &mut files) {
                changed = true;
                (view.moved, view.follow, view.goal) = (now, true, None);
                // The next key of this frame finds its way by where the text is now.
                let at_open = open(view, true);
                (lines, high) = lay(ui, &view.doc, &mut view.heights, look, area, gutter, z, at_open);
                shown_table = open(view, true).filter(|b| view.doc.blocks[*b].kind == Kind::Table);
            }
        }
        if view.slash.is_some() && view.filter().is_none_or(|f| rows(&f, english).is_empty()) { view.slash = None }
    }
    // The caret that moved opens a table, or closes one: laid again only then.
    let tables = |v: &NoteView| open(v, focused).filter(|b| v.doc.blocks[*b].kind == Kind::Table);
    if pressed || clicked_below || tables(view) != shown_table {
        let at_open = open(view, focused);
        (lines, high) = lay(ui, &view.doc, &mut view.heights, look, area, gutter, z, at_open)
    }

    changed |= markers(app, ui, key, view, &lines, id, z, look, now);
    if edits { changed |= handles(app, ui, view, &lines, key, id, gutter, area, z, look, now) }

    // The selection, the text over it, the caret.
    let active = focused || view.refocus || matches!(view.bar, Bar::Link(_));
    if active && !view.doc.sel.empty() {
        let ground = app.theme.accent.gamma_multiply(0.3);
        for (b, r) in view.doc.selected() {
            let Some(l) = lines.iter().find(|l| l.b == b) else { continue };
            let Some(g) = &l.galley else {
                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(l.at.x, l.band.top()), Pos2::new(l.band.right() - 14.0 * z, l.band.bottom())), 3.0 * z, ground);
                continue;
            };
            for s in spans(l, g, &r, b < view.doc.sel.ends().1.b, z) { ui.painter().rect_filled(s, 0.0, ground); }
        }
    }
    let clip = ui.clip_rect();
    for l in lines.iter().filter(|l| l.band.expand(40.0 * z).intersects(clip)) {
        if let Some(g) = &l.galley {
            for m in &view.doc.blocks[l.b].marks {
                let ground = match &m.tag { Tag::Code => look.ink.gamma_multiply(0.1), Tag::Back(c) => match ink_of(c, look.light) { Some(c) => c.gamma_multiply(0.3), None => continue }, _ => continue };
                for s in spans(l, g, &(m.from..m.to), false, z) {
                    ui.painter().rect_filled(Rect::from_center_size(s.center(), Vec2::new(s.width() + 3.0 * z, l.size * 1.3)), 3.0 * z, ground);
                }
            }
            ui.painter().galley(l.at, g.clone(), look.ink);
        }
        hint(ui, view, l, look, focused && edits, english);
    }
    if focused && edits && let Some(r) = caret(&lines, view.doc.sel.head) {
        let block = &view.doc.blocks[view.doc.sel.head.b];
        let whole = block.kind.whole();
        let beat = (now - view.moved) % 1.2;
        if whole {
            ui.painter().rect_stroke(Rect::from_min_max(Pos2::new(r.left() - 4.0 * z, r.top()), Pos2::new(area.right() - 10.0 * z, r.bottom())), 5.0 * z, Stroke::new(1.5 * z, app.theme.accent), StrokeKind::Inside);
        } else if beat < 0.6 && view.doc.sel.empty() {
            let size = lines.iter().find(|l| l.b == view.doc.sel.head.b).map_or(r.height(), |l| l.size);
            ui.painter().vline(r.left(), egui::Rangef::new(r.center().y - size * 0.62, r.center().y + size * 0.62), Stroke::new(1.5 * z, look.ink));
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(if beat < 0.6 { 0.6 - beat } else { 1.2 - beat } + 0.01));
        ui.ctx().output_mut(|o| o.ime = Some(egui::output::IMEOutput { purpose: Default::default(), rect: full, cursor_rect: r, should_interrupt_composition: false }));
        if std::mem::take(&mut view.follow) { ui.scroll_to_rect(r.expand2(Vec2::new(0.0, 10.0 * z)), None) }
    }

    if edits && focused | view.refocus { files |= slash_menu(app, ui, view, &lines, id, clip, now, &mut changed) }
    if edits && active && !view.doc.sel.empty() && (!down || view.bar != Bar::Tools) { changed |= bar(app, ui, view, &lines, id, clip, now) }
    let text = view.doc.source.clone();
    response.widget_info(|| egui::WidgetInfo::text_edit(edits, &text, &text, ""));
    (changed, files, high, focused)
}

/// The words an empty block shows: the title's, and on the caret's line what can be done there.
fn hint(ui: &Ui, view: &NoteView, l: &Line, look: &Look, typing: bool, english: bool) {
    let block = &view.doc.blocks[l.b];
    if !block.text.is_empty() || block.kind.whole() || look.locked {
        return;
    }
    let title = l.b == 0 && view.doc.title();
    let here = typing && view.doc.sel.head.b == l.b;
    let (pt, en) = match block.kind {
        _ if title => ("Sem título", "Untitled"),
        Kind::Text if here || view.doc.blocks.len() == 2 && l.b == 1 && !look.reading => ("Digite / para ver os blocos", "Type / for blocks"),
        Kind::Head(1) => ("Título", "Title"),
        Kind::Head(2) => ("Subtítulo", "Heading"),
        Kind::Head(_) => ("Título pequeno", "Subheading"),
        Kind::Task(_) if here => ("Tarefa", "Task"),
        Kind::Toggle(_) if here => ("Recolhível", "Toggle"),
        Kind::Bullet | Kind::Number(_) if here => ("Lista", "List"),
        Kind::Quote if here => ("Citação", "Quote"),
        Kind::Callout if here => ("Destaque", "Callout"),
        Kind::Code(_) => ("Código", "Code"),
        _ => return,
    };
    let faint = Look { ink: look.ink.gamma_multiply(0.36), ..*look };
    let (_, bold, height) = scale(&block.kind, title);
    let g = words(ui, &faint, if english { en } else { pt }, &[], l.size, bold, height, f32::INFINITY, false);
    let clip = ui.clip_rect().intersect(Rect::everything_left_of(l.band.right() - 6.0));
    ui.painter().with_clip_rect(clip).galley(l.at, g, faint.ink);
}

/// What stands beside or under the words of each block: bullets, numbers, boxes, folds, bars, grounds, pictures, tables.
#[allow(clippy::too_many_arguments)]
fn markers(app: &mut App, ui: &mut Ui, key: &str, view: &mut NoteView, lines: &[Line], id: Id, z: f32, look: &Look, now: f64) -> bool {
    let numbers = view.doc.numbers();
    let clip = ui.clip_rect();
    let mut tick = None;
    let mut wide = None;
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| l.band.intersects(clip)) {
        let block = &view.doc.blocks[l.b];
        if l.b == 0 && view.doc.title() { continue }
        let mid = l.at.y + l.galley.as_ref().and_then(|g| g.rows.first()).map_or(0.0, |r| r.row.height()) / 2.0;
        let right = l.band.right() - 14.0 * z;
        let soft = look.ink.gamma_multiply(0.07);
        let press = |ui: &mut Ui, r: Rect| ui.interact(r, id.with(("mark", block.id)), Sense::click());
        match &block.kind {
            Kind::Bullet => {
                let c = Pos2::new(l.at.x - 11.0 * z, mid);
                let r = look.size * 0.17 * z;
                match block.depth % 3 {
                    0 => { ui.painter().circle_filled(c, r, look.ink); }
                    1 => { ui.painter().circle_stroke(c, r, Stroke::new(1.2 * z, look.ink)); }
                    _ => { ui.painter().rect_filled(Rect::from_center_size(c, Vec2::splat(1.8 * r)), 0.0, look.ink); }
                }
            }
            Kind::Number(_) => {
                let g = words(ui, look, &format!("{}.", numbers[l.b]), &[], l.size, false, 1.5, f32::INFINITY, false);
                ui.painter().galley(Pos2::new(l.at.x - 5.0 * z - g.size().x, l.at.y), g, look.ink);
            }
            Kind::Task(on) => {
                let r = Rect::from_center_size(Pos2::new(l.at.x - 13.0 * z, mid), Vec2::splat((look.size * 1.02 * z).round()));
                if *on {
                    ui.painter().rect_filled(r, 4.0 * z, editor::TASK);
                    let p = |x: f32, y: f32| r.min + Vec2::new(x, y) * r.width();
                    ui.painter().line(vec![p(0.25, 0.52), p(0.43, 0.7), p(0.77, 0.32)], Stroke::new(1.7 * z, Color32::WHITE));
                } else {
                    ui.painter().rect_stroke(r, 4.0 * z, Stroke::new(1.4 * z, look.ink.gamma_multiply(0.55)), StrokeKind::Inside);
                }
                if !look.locked && press(ui, r.expand(3.0 * z)).on_hover_cursor(CursorIcon::PointingHand).clicked() { tick = Some(l.b) }
            }
            Kind::Toggle(shown) => {
                let r = Rect::from_center_size(Pos2::new(l.at.x - 12.0 * z, mid), Vec2::splat(18.0 * z));
                let hit = press(ui, r).on_hover_cursor(CursorIcon::PointingHand);
                if hit.hovered() { draw::fill(ui, r, 5.0 * z, look.ink.gamma_multiply(0.1)) }
                app.glyphs.paint(ui, if *shown { "chevron-down" } else { "chevron-right" }, r.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.2, look.ink.gamma_multiply(0.8));
                if !look.locked && hit.clicked() { tick = Some(l.b) }
            }
            Kind::Quote => {
                // Quotes one under the other are one.
                let next = lines.get(i + 1).filter(|n| view.doc.blocks[n.b].kind == Kind::Quote && view.doc.blocks[n.b].depth == block.depth);
                let bottom = next.map_or(l.band.bottom(), |n| n.band.top());
                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(l.at.x - 14.0 * z, l.band.top()), Pos2::new(l.at.x - 11.0 * z, bottom)), 1.5 * z, look.ink.gamma_multiply(0.75));
            }
            Kind::Callout => {
                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(l.at.x - 34.0 * z, l.band.top()), Pos2::new(right, l.band.bottom())), 8.0 * z, soft);
                app.glyphs.paint(ui, "lightbulb", Pos2::new(l.at.x - 24.0 * z, mid - 8.0 * z), 16.0 * z, 2.0, editor::TASK);
            }
            Kind::Code(_) | Kind::Table if l.galley.is_some() => {
                let r = Rect::from_min_max(Pos2::new(l.at.x - 12.0 * z, l.band.top()), Pos2::new(right, l.band.bottom()));
                ui.painter().rect_filled(r, 8.0 * z, soft);
                if ui.rect_contains_pointer(r) && !block.text.is_empty() && block.kind != Kind::Table {
                    let b = Rect::from_min_size(Pos2::new(r.right() - 26.0 * z, r.top() + 4.0 * z), Vec2::splat(22.0 * z));
                    let hit = press(ui, b).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(pick(app, "Copiar código", "Copy code"));
                    draw::fill(ui, b, 5.0 * z, look.ink.gamma_multiply(if hit.hovered() { 0.16 } else { 0.08 }));
                    app.glyphs.paint(ui, "copy", b.center() - Vec2::splat(6.5 * z), 13.0 * z, 2.0, look.ink.gamma_multiply(0.75));
                    if hit.clicked() { ui.ctx().copy_text(block.text.clone()) }
                }
            }
            Kind::Table => if let Some(g) = &l.grid {
                let line = Stroke::new(z.max(0.5), look.ink.gamma_multiply(0.22));
                ui.painter().rect_filled(Rect::from_min_size(g.rect.min, Vec2::new(g.rect.width(), g.rows[0])), egui::CornerRadius { nw: (6.0 * z) as u8, ne: (6.0 * z) as u8, sw: 0, se: 0 }, soft);
                ui.painter().rect_stroke(g.rect, 6.0 * z, line, StrokeKind::Inside);
                let mut x = g.rect.left();
                for w in &g.columns[..g.columns.len() - 1] { x += w; ui.painter().vline(x, g.rect.y_range(), line); }
                let mut y = g.rect.top();
                for h in &g.rows[..g.rows.len() - 1] { y += h; ui.painter().hline(g.rect.x_range(), y, line); }
                for (p, t) in &g.cells { ui.painter().galley(*p, t.clone(), look.ink); }
            },
            Kind::Rule => { ui.painter().hline(l.at.x..=right, l.band.center().y, Stroke::new(z.max(0.5), look.ink.gamma_multiply(0.3))); }
            Kind::Picture => match editor::image_line(&block.text).and_then(|p| editor::picture(ui, &p).map(|t| (p, t))) {
                Some((path, texture)) => {
                    let r = Rect::from_min_size(Pos2::new(l.at.x, l.band.top() + 4.0 * z), editor::picture_room(&path, editor::image_width(&block.text), right - l.at.x, z));
                    ui.painter().add(egui::epaint::RectShape::filled(r, draw::radius_of(6.0 * z), Color32::WHITE).with_texture(texture.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
                    if !look.locked && !look.reading {
                        // Its bottom right corner sizes it (the width goes into its line, `|300`: BUGS #243).
                        let grip = ui.interact(Rect::from_center_size(r.right_bottom(), Vec2::splat(18.0 * z)), id.with(("size", block.id)), Sense::drag()).on_hover_cursor(CursorIcon::ResizeNwSe);
                        if grip.hovered() || grip.dragged() || ui.rect_contains_pointer(r) {
                            ui.painter().rect_filled(Rect::from_center_size(r.right_bottom() - Vec2::splat(5.0 * z), Vec2::splat(9.0 * z)), 2.0 * z, look.ink);
                        }
                        if grip.dragged() && let Some(p) = grip.interact_pointer_pos() {
                            wide = Some((l.b, editor::with_width(&block.text, ((p.x - r.left()) / z).clamp(40.0, 2400.0))));
                        }
                    }
                }
                None => {
                    // A picture that is not here: its name (one of another computer is asked for).
                    if let Some(path) = editor::image_target(&block.text) && crate::coop::of(key).is_some() {
                        ui.ctx().request_repaint_after(if crate::coop::bring(key, path) { std::time::Duration::ZERO } else { crate::coop::AGAIN });
                    }
                    let name = block.text.trim_start_matches("![").split(['|', ']']).next().unwrap_or_default().to_owned();
                    let r = Rect::from_min_max(Pos2::new(l.at.x, l.band.top() + 2.0 * z), Pos2::new(right, l.band.bottom() - 2.0 * z));
                    ui.painter().rect_filled(r, 6.0 * z, soft);
                    app.glyphs.paint(ui, "image", Pos2::new(r.left() + 9.0 * z, r.center().y - 7.0 * z), 14.0 * z, 2.0, look.ink.gamma_multiply(0.6));
                    let g = words(ui, look, if name.is_empty() { pick(app, "Imagem", "Picture") } else { &name }, &[], look.size * 0.9 * z, false, 1.3, f32::INFINITY, false);
                    ui.painter().with_clip_rect(r.intersect(clip)).galley(Pos2::new(r.left() + 30.0 * z, r.center().y - g.size().y / 2.0), g, look.ink);
                }
            },
            _ => {}
        }
    }
    if let Some((b, line)) = wide && line != view.doc.blocks[b].text {
        view.doc.reline(b, line, now);
        return true;
    }
    if let Some(b) = tick {
        view.doc.tick(b, now);
        // The press took the keyboard: Ctrl+Z after it is still the note's.
        view.refocus |= !look.reading;
        return true;
    }
    false
}

/// `+` and `⋮⋮` beside the block under the pointer: a new line under it; its menu, or a carry to another place.
#[allow(clippy::too_many_arguments)]
fn handles(app: &mut App, ui: &mut Ui, view: &mut NoteView, lines: &[Line], key: &str, id: Id, gutter: f32, area: Rect, z: f32, look: &Look, now: f64) -> bool {
    let menu = format!("note-block:{key}");
    let mut changed = false;
    let p = ui.input(|i| i.pointer.latest_pos());
    let inside = p.filter(|p| ui.clip_rect().contains(*p) && ui.ctx().layer_id_at(*p).is_none_or(|l| l == ui.layer_id()));
    let shown = view.drag.or(app.editors.menus.contains_key(&menu).then_some(view.menu)).and_then(|b| view.at(b))
        .or_else(|| inside.filter(|_| !ui.input(|i| i.pointer.primary_down())).and_then(|p| lines.iter().find(|l| l.band.expand2(Vec2::new(0.0, 1.6 * z)).contains(p))).map(|l| l.b));
    // A press on them keeps them while it lasts.
    let held = ui.data(|d| d.get_temp::<usize>(id.with("held"))).filter(|_| ui.input(|i| i.pointer.primary_down()));
    if let Some(l) = shown.or(held).and_then(|b| lines.iter().find(|l| l.b == b)) {
        let b = l.b;
        ui.data_mut(|d| d.insert_temp(id.with("held"), b));
        let mid = match l.galley.as_ref().and_then(|g| g.rows.first()) { Some(r) => l.at.y + r.row.height() / 2.0, None => l.band.top() + 13.0 * z };
        let left = l.at.x.min(area.left() + gutter + view.doc.blocks[b].depth as f32 * 22.0 * z) - 3.0 * z;
        let grip = Rect::from_center_size(Pos2::new(left - 8.0 * z, mid), Vec2::new(14.0, 20.0) * z);
        let faint = look.ink.gamma_multiply(0.42);
        let hit = ui.interact(grip, id.with("grip"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::Grab).on_hover_text(pick(app, "Arraste para mover (Alt+setas), clique para opções", "Drag to move (Alt+arrows), click for options"));
        if hit.hovered() || hit.dragged() { draw::fill(ui, grip, 4.0 * z, look.ink.gamma_multiply(0.1)) }
        app.glyphs.paint(ui, "grip-vertical", grip.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, faint);
        if gutter > 30.0 * z {
            let plus = grip.translate(Vec2::new(-15.0 * z, 0.0));
            let add = ui.interact(plus, id.with("add"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(pick(app, "Novo bloco abaixo", "New block below"));
            if add.hovered() { draw::fill(ui, plus, 4.0 * z, look.ink.gamma_multiply(0.1)) }
            app.glyphs.paint(ui, "plus", plus.center() - Vec2::splat(6.5 * z), 13.0 * z, 2.0, faint);
            if add.clicked() {
                view.doc.add_after(b, now);
                let head = view.doc.sel.head;
                view.doc.type_text("/", now);
                view.slash = Some(Slash { block: view.doc.blocks[head.b].id, at: 0, row: 0 });
                (view.refocus, view.follow, view.moved) = (true, true, now);
                return true;
            }
        }
        if hit.drag_started() { view.drag = Some(view.doc.blocks[b].id) }
        if hit.clicked() {
            view.menu = view.doc.blocks[b].id;
            tools::open_menu(app, &menu, Pos2::new(grip.right() + 2.0, grip.top()));
        }
    }
    if let Some(from) = view.drag.and_then(|d| view.at(d)) {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let y = p.map_or(0.0, |p| p.y);
        let before = lines.iter().find(|l| y < l.band.center().y);
        let to = before.map_or(view.doc.blocks.len(), |l| l.b);
        let family = view.doc.family(from);
        let line = before.map_or_else(|| lines.last().map_or(area.top(), |l| l.band.bottom() + 1.5 * z), |l| l.band.top() - 1.5 * z);
        let ground = lines.iter().filter(|l| family.contains(&l.b)).fold(Rect::NOTHING, |r, l| r.union(l.band));
        ui.painter().rect_filled(ground.shrink2(Vec2::new(gutter - 4.0 * z, 0.0)), 4.0 * z, look.ink.gamma_multiply(0.08));
        let moves = !family.contains(&to) && to != family.end;
        if moves {
            let x = area.left() + gutter + view.doc.blocks.get(to).map_or(0, |b| b.depth) as f32 * 22.0 * z;
            ui.painter().hline(x..=area.right() - 14.0 * z, line, Stroke::new(2.5 * z, app.theme.accent));
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            view.drag = None;
            if moves {
                view.doc.carry(from, to, now);
                changed = true;
            }
            view.refocus = true;
        }
    }
    let english = app.texts.english;
    let turn: Vec<Item<Ask>> = rows("", english).into_iter().filter_map(|(name, glyph, act)| match act { Act::Turn(k) if k != Kind::Rule => Some(Item::row(name, Ask::Turn(k)).icon(glyph)), _ => None }).collect();
    let colors = |of: fn(Option<u32>) -> Ask| -> Vec<Item<Ask>> { std::iter::once(Item::row(if english { "Default" } else { "Padrão" }, of(None))).chain(INKS.iter().map(|c| Item::row(if english { c.3 } else { c.2 }, of(Some(c.0))))).collect() };
    let items = [
        Item::sub(pick(app, "Transformar em", "Turn into"), turn).icon("refresh-cw"),
        Item::sub(pick(app, "Cor do texto", "Text colour"), colors(Ask::Ink)).icon("palette"),
        Item::sub(pick(app, "Cor do fundo", "Background"), colors(Ask::Back)).icon("paint-bucket"),
        Item::separator(),
        Item::row(pick(app, "Duplicar (Ctrl+D)", "Duplicate (Ctrl+D)"), Ask::Duplicate).icon("copy"),
        Item::row(pick(app, "Excluir (Ctrl+Shift+K)", "Delete (Ctrl+Shift+K)"), Ask::Delete).icon("trash-2").danger(),
    ];
    let was = app.editors.menus.contains_key(&menu);
    if let Some(ask) = tools::menu(app, ui, &menu, &items)
        && let Some(b) = view.at(view.menu)
    {
        let whole = Sel { anchor: Pos { b, c: 0 }, head: Pos { b, c: view.doc.blocks[b].len() } };
        view.doc.sel = whole;
        match ask {
            Ask::Turn(kind) => view.doc.turn(kind, now),
            Ask::Ink(c) => view.doc.set(&Tag::Ink(String::new()), c.map(|c| Tag::Ink(hex(c))), now),
            Ask::Back(c) => view.doc.set(&Tag::Back(String::new()), c.map(|c| Tag::Back(hex(c))), now),
            Ask::Duplicate => view.doc.duplicate(view.doc.family(b), true, now),
            Ask::Delete => view.doc.remove_lines(view.doc.family(b), now),
        }
        view.doc.sel = Sel::at(view.doc.clamp(view.doc.sel.head));
        changed = true;
    }
    if was && !app.editors.menus.contains_key(&menu) { view.refocus = true }
    changed
}

/// A small box of the app's own at `rect`, over everything.
fn panel<R>(app: &mut App, ui: &mut Ui, id: Id, rect: Rect, body: impl FnOnce(&mut App, &mut Ui, Rect) -> R) -> Option<R> {
    tools::floating(app, ui, id, rect, Rect::EVERYTHING, body)
}

/// The kinds of block, under the `/`. True when a file was asked for.
#[allow(clippy::too_many_arguments)]
fn slash_menu(app: &mut App, ui: &mut Ui, view: &mut NoteView, lines: &[Line], id: Id, clip: Rect, now: f64, changed: &mut bool) -> bool {
    const ROW: f32 = 30.0;
    let english = app.texts.english;
    let Some(list) = view.filter().map(|f| rows(&f, english)).filter(|l| !l.is_empty()) else { return false };
    let (at, row) = view.slash.as_ref().map_or((0, 0), |s| (s.at, s.row.min(list.len() - 1)));
    let Some(r) = caret(lines, Pos { b: view.doc.sel.head.b, c: at }).filter(|r| clip.expand(4.0).intersects(*r)) else { return false };
    let window = ui.ctx().content_rect();
    let high = (list.len() as f32 * ROW).min(9.0 * ROW) + 10.0;
    let y = if r.bottom() + 6.0 + high > window.bottom() - 4.0 { (r.top() - 6.0 - high).max(window.top() + 4.0) } else { r.bottom() + 6.0 };
    let rect = Rect::from_min_size(Pos2::new(r.left().min(window.right() - 244.0).max(4.0).round(), y.round()), Vec2::new(240.0, high));
    let t = app.theme;
    let moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
    let picked = panel(app, ui, id.with("slash"), rect, |app, ui, r| {
        let mut picked = None;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(5.0)));
        child.style_mut().spacing.scroll.floating = true;
        egui::ScrollArea::vertical().id_salt("slash").show(&mut child, |ui| {
            let min = ui.max_rect().min;
            for (i, (name, glyph, act)) in list.iter().enumerate() {
                let line = Rect::from_min_size(min + Vec2::new(0.0, i as f32 * ROW), Vec2::new(r.width() - 10.0, ROW));
                let hit = ui.allocate_rect(line, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                if hit.hovered() && moved { picked = Some((i, None)) }
                if i == row {
                    draw::fill(ui, line, 6.0, t.bg_hover);
                    if !hit.hovered() { ui.scroll_to_rect(line, None) }
                }
                app.glyphs.paint(ui, glyph, Pos2::new(line.left() + 9.0, line.center().y - 8.0), 16.0, 1.8, t.fg_muted);
                tools::text(ui, line.left() + 35.0, line.center().y - 9.0, 18.0, name, sans(13.0, 450.0), t.fg, Align2::LEFT_TOP, None);
                if hit.clicked() { picked = Some((i, Some(act.clone()))) }
            }
        });
        picked
    }).flatten();
    match picked {
        Some((_, Some(act))) => {
            view.refocus = true;
            *changed = true;
            (view.follow, view.moved) = (true, now);
            view.choose(act, now)
        }
        Some((i, None)) => { if let Some(s) = &mut view.slash { s.row = i } false }
        None => false,
    }
}

/// The bar over a selection: bold, italic, underline, struck, code; link; colours.
fn bar(app: &mut App, ui: &mut Ui, view: &mut NoteView, lines: &[Line], id: Id, clip: Rect, now: f64) -> bool {
    let (a, b) = view.doc.sel.ends();
    let (Some(first), Some(last)) = (caret(lines, a), caret(lines, b)) else { return false };
    if !clip.expand(4.0).intersects(first.union(last)) || view.doc.selected().iter().all(|(i, r)| r.is_empty() || view.doc.blocks[*i].kind.raw()) {
        return false;
    }
    let window = ui.ctx().content_rect();
    let size = match view.bar { Bar::Tools => Vec2::new(7.0 * 30.0 + 9.0 + 8.0, 36.0), Bar::Colors => Vec2::new(10.0 * 27.0 + 12.0, 68.0), Bar::Link(_) => Vec2::new(300.0, 38.0) };
    let top = first.top().max(clip.top()) - 8.0 - size.y;
    let y = if top < window.top() + 4.0 { (last.bottom() + 8.0).min(window.bottom() - 4.0 - size.y) } else { top };
    let x = if a.b == b.b && first.top() == last.top() { (first.left() + last.left() - size.x) / 2.0 } else { first.left() - 20.0 };
    let rect = Rect::from_min_size(Pos2::new(x.min(window.right() - 4.0 - size.x).max(4.0).round(), y.round()), size);
    let t = app.theme;
    let light = crate::theme::light_ink(t.fg);
    let worn = view.doc.worn();
    let address = view.address();
    let NoteView { bar, doc, refocus, .. } = view;
    let mut changed = false;
    let mut next = None;
    panel(app, ui, id.with("bar"), rect, |app, ui, r| {
        match bar {
            Bar::Tools => {
                let tools = [
                    ("bold", "Negrito (Ctrl+B)", "Bold (Ctrl+B)", Some(Tag::Bold)), ("italic", "Itálico (Ctrl+I)", "Italic (Ctrl+I)", Some(Tag::Italic)),
                    ("underline", "Sublinhado (Ctrl+U)", "Underline (Ctrl+U)", Some(Tag::Under)), ("strikethrough", "Riscado (Ctrl+Shift+S)", "Strikethrough (Ctrl+Shift+S)", Some(Tag::Strike)),
                    ("code", "Código (Ctrl+E)", "Code (Ctrl+E)", Some(Tag::Code)), ("link", "Link (Ctrl+K)", "Link (Ctrl+K)", None), ("palette", "Cor", "Colour", None),
                ];
                let mut x = r.left() + 4.0;
                for (i, (glyph, pt, en, tag)) in tools.into_iter().enumerate() {
                    if i == 5 {
                        ui.painter().vline(x + 4.0, r.y_range().shrink(9.0), Stroke::new(1.0, t.border));
                        x += 9.0;
                    }
                    let b = Rect::from_min_size(Pos2::new(x + 1.0, r.top() + 4.0), Vec2::splat(28.0));
                    x += 30.0;
                    let on = tag.as_ref().is_some_and(|t| worn.contains(t)) || i == 5 && !address.is_empty();
                    let hit = ui.interact(b, id.with(("bar", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(pick(app, pt, en));
                    if on || hit.hovered() { draw::fill(ui, b, 6.0, if on { t.bg_active } else { t.bg_hover }) }
                    app.glyphs.paint(ui, glyph, b.center() - Vec2::splat(8.0), 16.0, 2.0, if on { t.accent_text() } else { t.fg });
                    if hit.clicked() {
                        match (tag, i) {
                            (Some(tag), _) => { doc.toggle(tag, now); changed = true; *refocus = true }
                            (None, 5) => next = Some(Bar::Link(address.clone())),
                            _ => { next = Some(Bar::Colors); *refocus = true }
                        }
                    }
                }
            }
            Bar::Colors => {
                for (line, ground) in [false, true].into_iter().enumerate() {
                    for i in 0..=INKS.len() {
                        let c = i.checked_sub(1).map(|i| INKS[i]);
                        let b = Rect::from_min_size(r.min + Vec2::new(6.0 + i as f32 * 27.0, 6.0 + line as f32 * 28.0), Vec2::splat(27.0));
                        let shade = c.map(|c| rgb(if light { c.1 } else { c.0 }));
                        let what = if ground { pick(app, "Fundo", "Background") } else { pick(app, "Texto", "Text") };
                        let name = c.map_or(pick(app, "padrão", "default").to_owned(), |c| pick(app, c.2, c.3).to_lowercase());
                        let hit = ui.interact(b, id.with(("shade", ground, i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(format!("{what}: {name}"));
                        if hit.hovered() { draw::fill(ui, b, 6.0, t.bg_hover) }
                        let s = b.shrink(4.0);
                        if ground { draw::rounded(ui, s, 4.0, shade.map_or(Color32::TRANSPARENT, |c| c.gamma_multiply(0.35)), Stroke::new(1.0, t.border)) }
                        tools::text(ui, s.center().x, s.center().y - 9.0, 18.0, "A", sans(13.0, 600.0), shade.filter(|_| !ground).unwrap_or(t.fg), Align2::CENTER_TOP, None);
                        if hit.clicked() {
                            let tag = c.map(|c| if ground { Tag::Back(hex(c.0)) } else { Tag::Ink(hex(c.0)) });
                            doc.set(&if ground { Tag::Back(String::new()) } else { Tag::Ink(String::new()) }, tag, now);
                            (changed, *refocus, next) = (true, true, Some(Bar::Tools));
                        }
                    }
                }
            }
            Bar::Link(url) => {
                let field = id.with("link");
                let first = !ui.memory(|m| m.has_focus(field)) && !ui.data(|d| d.get_temp::<bool>(field)).unwrap_or(false);
                ui.data_mut(|d| d.insert_temp(field, true));
                app.glyphs.paint(ui, "link", Pos2::new(r.left() + 11.0, r.center().y - 7.0), 14.0, 2.0, t.fg_muted);
                let line = Rect::from_min_max(Pos2::new(r.left() + 32.0, r.top()), Pos2::new(r.right() - 10.0, r.bottom()));
                let hit = crate::dialog::input(ui, field, line, 0.0, url, sans(13.0, 450.0), 18.0, t.fg, pick(app, "Cole ou digite o endereço", "Paste or type an address"), t.fg_subtle, 2000, first);
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                if enter || hit.lost_focus() {
                    let to = url.trim();
                    // `site.com` is an address too.
                    let to = if to.is_empty() || to.contains("://") || to.starts_with("mailto:") || to.contains(['/', '\\', ':']) && !to.contains('.') { to.to_owned() } else if std::path::Path::new(to).is_absolute() { to.to_owned() } else { format!("https://{to}") };
                    if enter {
                        doc.set(&Tag::Link(String::new()), (!to.is_empty()).then_some(Tag::Link(to)), now);
                        changed = true;
                    }
                    (*refocus, next) = (true, Some(Bar::Tools));
                    ui.data_mut(|d| d.remove::<bool>(field));
                }
            }
        }
    });
    if let Some(n) = next { view.bar = n }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_finds_a_block_in_both_languages_without_accents() {
        let names = |f: &str, en: bool| rows(f, en).into_iter().map(|r| r.0).collect::<Vec<_>>();
        assert_eq!(names("cod", false), ["Código"]);
        assert_eq!(names("citacao", false), ["Citação"]);
        assert_eq!(names("task", false), ["Tarefa"]);
        assert_eq!(names("lista", true), ["Bulleted list", "Numbered list"]);
        assert_eq!(rows("", false).len(), 13);
        assert!(rows("zzz", false).is_empty());
    }

    #[test]
    fn words_are_walked_and_picked() {
        let t = "olá, mundo novo";
        assert_eq!((word_back(t, 10), word_back(t, 5), word_on(t, 0), word_on(t, 11)), (5, 0, 5, 15));
        assert_eq!((word_at(t, 7), word_at(t, 4)), (5..10, 4..4));
    }

    #[test]
    fn arrows_and_end_walk_every_row_of_a_wrapped_line() {
        let ctx = egui::Context::default();
        let mut galley = None;
        ctx.run_ui(Default::default(), |ui| {
            galley = Some(ui.fonts_mut(|f| f.layout("um texto comprido que quebra em varias linhas aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(), FontId::proportional(14.0), Color32::BLACK, 90.0)));
        }).textures_delta.clear();
        let g = galley.unwrap();
        let rows = g.rows.len();
        assert!(rows > 4);
        let line = [Line { b: 0, band: Rect::from_min_size(Pos2::ZERO, g.size()), at: Pos2::ZERO, galley: Some(g.clone()), grid: None, size: 14.0 }];
        let mut p = Pos::default();
        for _ in 1..rows {
            let next = beside(&line, p, true, 0.0).unwrap();
            assert!(caret(&line, next).unwrap().top() > caret(&line, p).unwrap().top());
            // The end of a row shows on that row.
            let end = Pos { b: 0, c: place(&g, g.cursor_end_of_row(&at(p.c))) };
            assert_eq!(caret(&line, end).unwrap().top(), caret(&line, p).unwrap().top());
            p = next;
        }
        for _ in 1..rows { p = beside(&line, p, false, 0.0).unwrap() }
        assert_eq!(p.c, 0);
    }
}
