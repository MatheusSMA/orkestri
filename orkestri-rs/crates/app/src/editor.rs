// ui/src/editor.js: the text editor of notes and files (CodeMirror there), here an egui TextEdit with an own layouter.
// What it is given is always text. Font, size and Markdown styling are given at each paint.
// The Markdown styling is the one of editor.js over the CommonMark parser of @lezer/markdown (no GFM there), plus
// the app's own (owner request 2026-11-18) GFM strikethrough and task boxes: headings 22/14 em, 1.35 em and 1.15 em, bold; strong bold; emphasis italic; links and urls
// underlined; every mark (heading closers, list, quote, link, emphasis and code marks) at four tenths of the ink; the
// marks that open an ATX heading, with the spaces after them, are not drawn.
// Lines are placed as Chromium places them (line-height 1.4, ascent and descent rounded, the leading split with its
// smaller half on top), so each row of the galley is moved to that place after egui laid it out.
// Own (owner report 2026-11-24, BUGS #231: a picture put in a note showed as its text): a line that is only
// `![name](path)` (a file of this computer) has its picture drawn under it, the room for it kept between the rows; in
// the preview the line itself is hidden and only the picture shows.
// ponytail: not drawn here, of editor.js: setext headings,
// indented code blocks and HTML (all plain text). A tab advances 4 spaces (egui's), not to the next stop, and the
// tab width of the file editor preference is not applied.
use crate::App;
use eframe::egui::{
    self, Color32, FontData, FontFamily, FontId, Id, Rect, Stroke, Ui, Vec2,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat},
    text_edit::TextEditState,
};
use std::{collections::HashMap, ops::Range, sync::{Arc, Mutex, OnceLock}};

/// One open editor: the text it holds, and what the card that owns it keeps beside it.
#[derive(Default)]
pub struct Editor {
    pub text: String,
    /// The text was read from its file; before that the editor takes no typing.
    pub loaded: bool,
    /// Typed and not stored yet: the time of the last key (a note stores 400 ms after it).
    pub unsaved: Option<f64>,
    /// A file editor: changed since it was read or saved.
    pub dirty: bool,
    /// What stores the text when the card closes (a note's `note.write`), with its workspace and node.
    pub closing: Option<(String, String)>,
    /// Painted this frame: an editor not painted is a closed card.
    seen: bool,
    /// Own (BUGS #494): how much taller (screen px) its text is than the field it was last shown in (negative: shorter).
    pub over: f32,
    /// The selection a tool left (chars): `show` gives the keyboard back to the text with it.
    caret: Option<Range<usize>>,
    /// The selection (chars) the field had the last time it held the keyboard: what a tool works on.
    pub kept: Option<Range<usize>>,
    /// Own (BUGS #567): it held the keyboard when last shown (its line's Markdown marks show only then).
    pub focused: bool,
    /// Own (BUGS #601): where its caret's line ends on the screen (left, bottom) the last time it held the keyboard: a
    /// cell's completion list opens there.
    pub caret_at: Option<egui::Pos2>,
}

/// `App::editors`: the open editors by key (the node id of a note, `file:<node>` of a file tree), and the menus the
/// cards keep open (cards/tools.rs `open_menu`).
#[derive(Default)]
pub struct Editors {
    pub open: HashMap<String, Editor>,
    pub menus: HashMap<String, crate::menu::Menu>,
    /// The pictures of attached files, decoded once (None: could not be read).
    pub images: HashMap<String, Option<egui::TextureHandle>>,
    /// The note whose editor takes the keyboard once it is drawn (a new page of a stack).
    pub focus: Option<String>,
}

/// How the text is drawn (editor.js `configure`).
#[derive(Clone, Copy)]
pub struct Look<'a> {
    /// A font installed on the computer, by name; None is the note font (`--font-note`, Consolas on Windows).
    pub font: Option<&'a str>,
    pub size: f32,
    pub wrap: bool,
    pub markdown: bool,
    pub read_only: bool,
    pub ink: Color32,
    /// `.cm-content` padding.
    pub padding: f32,
    /// line-height, a factor of the font size (1.4 in `.cm-scroller`).
    pub line: f32,
    /// Bold, italic and underline of the whole text (a text block's own, owner request 2026-11-18).
    pub base: Style,
    /// Own (owner request 2026-12-16, BUGS #567): Markdown styled while it is edited (no pictures, no task boxes), its
    /// marks hidden but on this line (the cursor's; `usize::MAX` none). The preview (`markdown`) hides them all.
    pub live: Option<usize>,
    /// Own (owner report 2026-12-17, BUGS #599): code coloured by kind of word (`rich::tokens`), in the colours of
    /// keywords, strings, comments and numbers; the language with them.
    pub code: Option<(&'a str, [Color32; 4])>,
}

// ---- fonts -------------------------------------------------------------------------------------------------------

/// The files of the fonts a note or a file can be drawn with: regular, bold, italic, bold italic (C:/Windows/Fonts).
const FILES: [(&str, [&str; 4]); 14] = [
    ("Consolas", ["consola.ttf", "consolab.ttf", "consolai.ttf", "consolaz.ttf"]),
    ("Cascadia Code", ["CascadiaCode.ttf", "", "CascadiaCodeItalic.ttf", ""]),
    ("Cascadia Mono", ["CascadiaMono.ttf", "", "CascadiaMonoItalic.ttf", ""]),
    ("Courier New", ["cour.ttf", "courbd.ttf", "couri.ttf", "courbi.ttf"]),
    ("Georgia", ["georgia.ttf", "georgiab.ttf", "georgiai.ttf", "georgiaz.ttf"]),
    ("Times New Roman", ["times.ttf", "timesbd.ttf", "timesi.ttf", "timesbi.ttf"]),
    ("Cambria", ["cambria.ttc", "cambriab.ttf", "cambriai.ttf", "cambriaz.ttf"]),
    ("Segoe UI", ["segoeui.ttf", "segoeuib.ttf", "segoeuii.ttf", "segoeuiz.ttf"]),
    ("Calibri", ["calibri.ttf", "calibrib.ttf", "calibrii.ttf", "calibriz.ttf"]),
    ("Arial", ["arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"]),
    ("Verdana", ["verdana.ttf", "verdanab.ttf", "verdanai.ttf", "verdanaz.ttf"]),
    ("Lucida Console", ["lucon.ttf", "", "", ""]),
    ("Segoe UI Symbol", ["seguisym.ttf", "", "", ""]),
    // Own (BUGS #193): the hand face of a note (OrkestraAI draws it with Caveat).
    ("Segoe Print", ["segoepr.ttf", "segoeprb.ttf", "", ""]),
];
pub const NOTE_FONT: &str = "Consolas";
/// The interface's own sans (Geist, main.rs `fonts`), by this name in `Look::font`.
pub const SANS: &str = "sans";

/// Ascent and descent in em, as Chromium reads them (OS/2: typo metrics when USE_TYPO_METRICS is set, else win).
fn metrics_of(bytes: &[u8]) -> Option<(f32, f32)> {
    let u16_at = |at: usize| bytes.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let mut offset = 0;
    if bytes.get(0..4) == Some(b"ttcf") {
        offset = u32::from_be_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
    }
    let tables = u16_at(offset + 4)? as usize;
    let table = |tag: &[u8]| (0..tables).find_map(|i| {
        let at = offset + 12 + i * 16;
        (bytes.get(at..at + 4)? == tag).then(|| u32::from_be_bytes(bytes[at + 8..at + 12].try_into().unwrap()) as usize)
    });
    let em = u16_at(table(b"head")? + 18)? as f32;
    let os2 = table(b"OS/2")?;
    if u16_at(os2 + 62)? & 128 != 0 {
        Some((u16_at(os2 + 68)? as i16 as f32 / em, -(u16_at(os2 + 70)? as i16 as f32) / em))
    } else {
        Some((u16_at(os2 + 74)? as f32 / em, u16_at(os2 + 76)? as f32 / em))
    }
}

fn metrics() -> &'static Mutex<HashMap<String, (f32, f32)>> {
    static M: OnceLock<Mutex<HashMap<String, (f32, f32)>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// The egui family of `font` in a style (0 regular, 1 bold, 2 italic, 3 bold italic), installed on first use. Until
/// egui has it (the frame after it was asked for) the plain monospace family stands in, and `false` says so.
pub fn family(ui: &Ui, font: &str, style: usize) -> (FontFamily, bool) {
    if font == SANS {
        return (FontFamily::Name(if style & 1 == 1 { "w700" } else { "w400" }.into()), true);
    }
    let Some((name, files)) = FILES.iter().find(|(n, _)| n.eq_ignore_ascii_case(font)) else { return family(ui, NOTE_FONT, style) };
    let style = if files[style].is_empty() { if style == 3 && !files[1].is_empty() { 1 } else { 0 } } else { style };
    let key = format!("ed:{name}:{style}");
    let wanted = FontFamily::Name(key.as_str().into());
    if ui.ctx().fonts(|f| f.definitions().families.contains_key(&wanted)) {
        return (wanted, true);
    }
    let mut known = metrics().lock().unwrap();
    if !known.contains_key(&key) {
        let bytes = crate::system_font(files[style]).unwrap_or_default();
        known.insert(key.clone(), metrics_of(&bytes).unwrap_or((0.92, 0.25)));
        if !bytes.is_empty() {
            use eframe::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
            ui.ctx().add_font(FontInsert::new(&key, FontData::from_owned(bytes), vec![InsertFontFamily { family: wanted.clone(), priority: FontPriority::Highest }]));
        }
    }
    (FontFamily::Monospace, false)
}

fn ascent_descent(ui: &Ui, font: &str, style: usize) -> (f32, f32) {
    if font == SANS {
        return (1.005, 0.295);
    }
    let (fam, _) = family(ui, font, style);
    let key = match &fam { FontFamily::Name(n) => n.to_string(), _ => String::new() };
    metrics().lock().unwrap().get(&key).copied().unwrap_or((0.9199, 0.2510))
}

// ---- Markdown ----------------------------------------------------------------------------------------------------

/// What one byte of the text is drawn as.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Style {
    /// 1 to 6 inside an ATX heading.
    pub heading: u8,
    pub strong: bool,
    pub em: bool,
    pub underline: bool,
    /// A mark of the syntax: the ink at four tenths.
    pub mark: bool,
    /// Not drawn (the marks that open a heading).
    pub hidden: bool,
    /// The `[ ]` / `[x]` of a task list item, drawn as a check box (`show`). Own (owner request 2026-11-18).
    pub task: bool,
    /// The text of a ticked task: struck through, at the ink of the marks. Own (owner request 2026-11-18).
    pub done: bool,
    /// Between `~~` (GFM strikethrough). Own (owner request 2026-11-18).
    pub strike: bool,
    /// The text of an unticked task: underlined in `TASK`. Own (owner request 2026-11-19).
    pub todo: bool,
}

/// The colour of a task's box and of the line under an open task (owner request 2026-11-19, "orange" as the original):
/// the Claude orange, which reads on every note paper where the warning token's #ff9500 fades on the yellow one.
pub const TASK: Color32 = Color32::from_rgb(0xcb, 0x7b, 0x51);

/// The style of each byte of `text`, by the CommonMark rules editor.js draws (see the top of this file).
pub fn styles(text: &str) -> Vec<Style> {
    let mut out = vec![Style::default(); text.len()];
    let mut fence: Option<(u8, usize)> = None;
    let mut at = 0;
    for line in text.split('\n') {
        let end = at + line.len();
        block(line, at, &mut out, &mut fence);
        at = end + 1;
    }
    out
}

fn block(line: &str, at: usize, out: &mut [Style], fence: &mut Option<(u8, usize)>) {
    let bytes = line.as_bytes();
    let indent = bytes.iter().take_while(|b| **b == b' ').count();
    let run = |from: usize, c: u8| bytes[from..].iter().take_while(|b| **b == c).count();
    // Inside a fenced block only its closing fence is a mark.
    if let Some((c, n)) = *fence {
        let len = if indent < 4 && indent < bytes.len() { run(indent, c) } else { 0 };
        if len >= n && bytes[indent + len..].iter().all(|b| *b == b' ' || *b == b'\t') {
            mark(out, at + indent..at + indent + len);
            *fence = None;
        }
        return;
    }
    if indent >= 4 || indent == bytes.len() {
        return inline(line, at, out, 0);
    }
    let first = bytes[indent];
    if first == b'`' || first == b'~' {
        let len = run(indent, first);
        if len >= 3 && !(first == b'`' && line[indent + len..].contains('`')) {
            mark(out, at + indent..at + indent + len);
            *fence = Some((first, len));
            return;
        }
    }
    // A thematic break is no mark and holds no inline text.
    if matches!(first, b'-' | b'*' | b'_') {
        let rest: Vec<u8> = bytes[indent..].iter().copied().filter(|b| *b != b' ' && *b != b'\t').collect();
        if rest.len() >= 3 && rest.iter().all(|b| *b == first) {
            return;
        }
    }
    if first == b'#' {
        let level = run(indent, b'#');
        let after = indent + level;
        if level <= 6 && (after == bytes.len() || bytes[after] == b' ' || bytes[after] == b'\t') {
            let content_start = after + bytes[after..].iter().take_while(|b| **b == b' ' || **b == b'\t').count();
            for s in &mut out[at..at + line.len()] {
                s.heading = level as u8;
            }
            for s in &mut out[at + indent..at + content_start] {
                s.hidden = true;
            }
            // A closing run of # (after a space, or the whole content) is a mark that stays drawn.
            let trimmed = line.trim_end_matches([' ', '\t']).len();
            let closer = trimmed - line[..trimmed].bytes().rev().take_while(|b| *b == b'#').count();
            let mut content_end = trimmed;
            if closer < trimmed && closer >= content_start && (closer == content_start || matches!(bytes[closer - 1], b' ' | b'\t')) {
                mark(out, at + closer..at + trimmed);
                content_end = closer;
            }
            if content_start < content_end {
                inline(&line[..content_end], at, out, content_start);
            }
            return;
        }
    }
    if first == b'>' {
        mark(out, at + indent..at + indent + 1);
        let skip = indent + 1 + usize::from(bytes.get(indent + 1) == Some(&b' '));
        return block(&line[skip..], at + skip, out, fence);
    }
    // Own (owner request 2026-11-18): a task at the start of a line, with no list marker before it.
    if let Some(after) = task(bytes, indent, at, out) {
        return inline(line, at, out, after);
    }
    let digits = bytes[indent..].iter().take_while(|b| b.is_ascii_digit()).count();
    let marker = if matches!(first, b'-' | b'+' | b'*') { 1 } else if (1..=9).contains(&digits) && matches!(bytes.get(indent + digits), Some(b'.' | b')')) { digits + 1 } else { 0 };
    if marker > 0 && matches!(bytes.get(indent + marker), None | Some(b' ' | b'\t')) {
        mark(out, at + indent..at + indent + marker);
        let skip = (indent + marker + 1).min(bytes.len());
        // Own (owner request 2026-11-18): a task list item (GFM, which editor.js does not draw) has its box.
        if let Some(after) = task(bytes, skip, at, out) {
            return inline(line, at, out, after);
        }
        return block(&line[skip..], at + skip, out, fence);
    }
    inline(line, at, out, indent)
}

/// `[ ]` or `[x]` at byte `from` of a line (text offset `at`), then a space or the end: its box, and the text of a
/// ticked one struck through. Answers where the item's text starts.
fn task(bytes: &[u8], from: usize, at: usize, out: &mut [Style]) -> Option<usize> {
    let rest = &bytes[from..];
    if !(rest.len() >= 3 && rest[0] == b'[' && matches!(rest[1], b' ' | b'x' | b'X') && rest[2] == b']' && matches!(rest.get(3), None | Some(b' ' | b'\t'))) {
        return None;
    }
    for s in &mut out[at + from..at + from + 3] {
        s.task = true;
    }
    let after = (from + 4).min(bytes.len());
    let ticked = rest[1] != b' ';
    for s in &mut out[at + after..at + bytes.len()] {
        (s.done, s.todo) = (ticked, !ticked);
    }
    Some(after)
}

fn mark(out: &mut [Style], range: Range<usize>) {
    for s in &mut out[range] {
        s.mark = true;
    }
}

/// Code spans, links and emphasis of one line from byte `from` (text offset `at`).
fn inline(line: &str, at: usize, out: &mut [Style], from: usize) {
    let b = line.as_bytes();
    let mut skip = vec![false; b.len()];      // code, escapes and urls: no emphasis there
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'\\' if i + 1 < b.len() && b[i + 1].is_ascii_punctuation() => { skip[i] = true; skip[i + 1] = true; i += 2; continue }
            b'`' => {
                let n = b[i..].iter().take_while(|c| **c == b'`').count();
                let mut j = i + n;
                let close = loop {
                    let Some(k) = line[j..].find('`').map(|k| j + k) else { break None };
                    let m = b[k..].iter().take_while(|c| **c == b'`').count();
                    if m == n { break Some(k) }
                    j = k + m;
                };
                match close {
                    Some(k) => {
                        mark(out, at + i..at + i + n);
                        mark(out, at + k..at + k + n);
                        skip[i..k + n].iter_mut().for_each(|s| *s = true);
                        i = k + n;
                    }
                    None => i += n,
                }
                continue;
            }
            b'[' => {
                let open = if i > from && b[i - 1] == b'!' && !skip[i - 1] { i - 1 } else { i };
                if let Some(link) = link_at(line, i) {
                    let (label_end, url, end) = link;
                    for s in &mut out[at + open..at + end] { s.underline = true; }
                    mark(out, at + open..at + i + 1);
                    mark(out, at + label_end..at + label_end + 2);
                    mark(out, at + end - 1..at + end);
                    skip[url.clone()].iter_mut().for_each(|s| *s = true);
                    skip[label_end..label_end + 2].iter_mut().for_each(|s| *s = true);
                    skip[end - 1] = true;
                    skip[open..=i].iter_mut().for_each(|s| *s = true);
                }
            }
            _ => {}
        }
        i += 1;
    }
    strike(b, at, out, from, &skip);
    emphasis(b, at, out, from, &skip);
}

/// GFM strikethrough, Own (owner request 2026-11-18: the bar's Tachado writes `~~`, and editor.js, on CommonMark, draws
/// nothing for it): a run of one or two tildes with no space after it opens; one with no space before it closes the
/// nearest opener of its length. The tildes are marks, the text between is struck through.
fn strike(b: &[u8], at: usize, out: &mut [Style], from: usize, skip: &[bool]) {
    let mut open: Vec<(usize, usize)> = vec![];
    let mut i = from;
    while i < b.len() {
        if b[i] != b'~' || skip[i] {
            i += 1;
            continue;
        }
        let n = b[i..].iter().take_while(|c| **c == b'~').count();
        if n <= 2 {
            let space_before = i == from || b[i - 1].is_ascii_whitespace();
            let space_after = i + n >= b.len() || b[i + n].is_ascii_whitespace();
            if let Some(k) = open.iter().rposition(|(_, m)| *m == n).filter(|_| !space_before) {
                let (o, _) = open[k];
                open.truncate(k);
                mark(out, at + o..at + o + n);
                mark(out, at + i..at + i + n);
                for st in &mut out[at + o + n..at + i] {
                    st.strike = true;
                }
            } else if !space_after {
                open.push((i, n));
            }
        }
        i += n;
    }
}

/// `[label](url)` starting at `open`: where the label ends (its `]`), the url and the end after `)`.
fn link_at(line: &str, open: usize) -> Option<(usize, Range<usize>, usize)> {
    let b = line.as_bytes();
    let mut depth = 0;
    let mut i = open;
    let close = loop {
        i += 1;
        match b.get(i)? {
            b'\\' => i += 1,
            b'[' => depth += 1,
            b']' if depth == 0 => break i,
            b']' => depth -= 1,
            _ => {}
        }
    };
    if b.get(close + 1) != Some(&b'(') {
        return None;
    }
    let end = close + 2 + line[close + 2..].find(')')?;
    Some((close, close + 2..end, end + 1))
}

/// CommonMark delimiter runs of * and _: left/right flanking, closers matched to the nearest opener of the same
/// character, two at a time for strong while both sides have two.
fn emphasis(b: &[u8], at: usize, out: &mut [Style], from: usize, skip: &[bool]) {
    struct Run { c: u8, start: usize, len: usize, open: bool, close: bool }
    let space = |i: Option<usize>| i.is_none_or(|i| b[i].is_ascii_whitespace());
    let punct = |i: Option<usize>| i.is_some_and(|i| b[i].is_ascii_punctuation());
    let mut runs: Vec<Run> = vec![];
    let mut i = from;
    while i < b.len() {
        if (b[i] == b'*' || b[i] == b'_') && !skip[i] {
            let c = b[i];
            let len = b[i..].iter().zip(&skip[i..]).take_while(|(x, s)| **x == c && !**s).count();
            let (before, after) = (i.checked_sub(1).filter(|p| *p >= from), Some(i + len).filter(|p| *p < b.len()));
            let left = !space(after) && (!punct(after) || space(before) || punct(before));
            let right = !space(before) && (!punct(before) || space(after) || punct(after));
            let (open, close) = if c == b'*' { (left, right) } else { (left && (!right || punct(before)), right && (!left || punct(after))) };
            runs.push(Run { c, start: i, len, open, close });
            i += len;
        } else {
            i += 1;
        }
    }
    let mut c = 0;
    while c < runs.len() {
        if !runs[c].close || runs[c].len == 0 {
            c += 1;
            continue;
        }
        let Some(o) = (0..c).rev().find(|&o| runs[o].open && runs[o].len > 0 && runs[o].c == runs[c].c
            && !((runs[o].close || runs[c].open) && (runs[o].len + runs[c].len).is_multiple_of(3) && !(runs[o].len.is_multiple_of(3) && runs[c].len.is_multiple_of(3)))) else { c += 1; continue };
        let n = if runs[o].len >= 2 && runs[c].len >= 2 { 2 } else { 1 };
        let open_end = runs[o].start + runs[o].len;
        let close_start = runs[c].start;
        mark(out, at + open_end - n..at + open_end);
        mark(out, at + close_start..at + close_start + n);
        for s in &mut out[at + open_end - n..at + close_start + n] {
            if n == 2 { s.strong = true } else { s.em = true }
        }
        runs[o].len -= n;
        runs[c].start += n;
        runs[c].len -= n;
        for r in &mut runs[o + 1..c] { r.len = 0; }
    }
}

// ---- layout ------------------------------------------------------------------------------------------------------

/// The file a line that is only a picture (`![name](<path>)` or `![name](path)`) shows, when it is on this computer.
pub fn image_line(line: &str) -> Option<String> {
    let t = line.trim();
    let rest = t.strip_prefix("![")?;
    let close = rest.find("](")?;
    let target = rest[close + 2..].strip_suffix(')')?;
    let path = target.strip_prefix('<').and_then(|p| p.strip_suffix('>')).unwrap_or(target).trim();
    // Own (BUGS #627): words of another computer do not lead this one to a third.
    if ork_coop::policy::far(path) && crate::coop::showing() {
        return None;
    }
    (!path.is_empty() && !path.contains("://") && std::path::Path::new(path).is_file()).then(|| path.to_owned())
}

/// Own (owner request 2026-11-25, BUGS #243): the width a picture line asks for, `![name|300](path)` (Obsidian's way).
pub fn image_width(line: &str) -> Option<f32> {
    let alt = line.trim().strip_prefix("![")?.split("](").next()?;
    alt.rsplit_once('|')?.1.trim().parse::<f32>().ok().filter(|w| *w >= 16.0)
}

/// `line` (a picture line) asking for `width` pixels.
pub fn with_width(line: &str, width: f32) -> String {
    let Some(rest) = line.trim_start().strip_prefix("![") else { return line.to_owned() };
    let Some((alt, tail)) = rest.split_once("](") else { return line.to_owned() };
    let name = alt.rsplit_once('|').filter(|(_, w)| w.trim().parse::<f32>().is_ok()).map_or(alt, |(n, _)| n);
    format!("![{name}|{}]({tail}", width.round() as i64)
}

/// A picture's size in its pixels, read once from its file's header.
fn picture_size(path: &str) -> Option<[u32; 2]> {
    static SIZES: OnceLock<Mutex<HashMap<String, Option<[u32; 2]>>>> = OnceLock::new();
    let mut sizes = SIZES.get_or_init(Default::default).lock().unwrap();
    *sizes.entry(path.to_owned()).or_insert_with(|| image::image_dimensions(path).ok().map(|(w, h)| [w, h]))
}

/// The room a picture line keeps under it: the picture at the width asked (else its own size, 420 px tall at most),
/// narrower to fit `wrap`.
fn picture_room(path: &str, asked: Option<f32>, wrap: f32, zoom: f32) -> Vec2 {
    let Some([w, h]) = picture_size(path).filter(|[w, h]| *w > 0 && *h > 0) else { return Vec2::ZERO };
    let width = (asked.unwrap_or(w as f32) * zoom).min(if wrap.is_finite() { wrap } else { f32::INFINITY }).max(1.0);
    let height = width * h as f32 / w as f32;
    let height = if asked.is_some() { height } else { height.min(420.0 * zoom) };
    Vec2::new(height * w as f32 / h as f32, height)
}

/// The text's lines that are pictures: (line index, path, width asked).
fn picture_lines(text: &str) -> Vec<(usize, String, Option<f32>)> {
    text.split('\n').enumerate().filter_map(|(i, l)| image_line(l).map(|p| (i, p, image_width(l)))).collect()
}

/// The galley of `text` drawn with `look` at `zoom`, its rows placed as Chromium places the lines.
pub fn galley(ui: &Ui, text: &str, look: &Look, zoom: f32, wrap: f32) -> Arc<egui::Galley> {
    let font = look.font.unwrap_or(NOTE_FONT);
    let mut styles = if look.markdown || look.live.is_some() { styles(text) } else { vec![Style::default(); text.len()] };
    // BUGS #567: "aparece **teste** em vez de ficar só negrito": the marks of bold, italic, struck text and headings.
    if look.markdown || look.live.is_some() {
        let mut at = 0;
        for (i, line) in text.split('\n').enumerate() {
            if look.live != Some(i) {
                for s in styles[at..at + line.len()].iter_mut().filter(|s| s.mark && (s.strong || s.em || s.strike || s.heading > 0)) {
                    s.hidden = true;
                }
            }
            at += line.len() + 1;
        }
    }
    // BUGS #231: in the preview a picture's line is not drawn (its picture is).
    let pictures = picture_lines(text);
    if look.markdown && !pictures.is_empty() {
        let mut at = 0;
        for (i, line) in text.split('\n').enumerate() {
            if pictures.iter().any(|(n, _, _)| *n == i) {
                for s in &mut styles[at..at + line.len()] {
                    s.hidden = true;
                }
            }
            at += line.len() + 1;
        }
    }
    let size_of = |s: &Style| look.size * match s.heading { 1 => 22.0 / 14.0, 2 => 1.35, 3 => 1.15, _ => 1.0 };
    let mut job = LayoutJob::default();
    job.wrap.max_width = if look.wrap { wrap } else { f32::INFINITY };
    // BUGS #599: code, each line coloured by kind of word. ponytail: line by line, so a string over lines (Python's
    // triple quotes) is coloured only on its first line.
    if let Some((lang, [keyword, string, comment, number])) = look.code {
        let (fam, _) = family(ui, font, 0);
        let format = |color| TextFormat { font_id: FontId::new(look.size * zoom, fam.clone()), color, line_height: Some(look.size * look.line * zoom), ..Default::default() };
        for (n, line) in text.split('\n').enumerate() {
            if n > 0 {
                job.append("\n", 0.0, format(look.ink));
            }
            for (range, kind) in crate::cards::terminal::rich::tokens(lang, line) {
                use crate::cards::terminal::rich::Tok;
                let color = match kind { Tok::Plain => look.ink, Tok::Keyword => keyword, Tok::String => string, Tok::Comment => comment, Tok::Number => number };
                job.append(&line[range], 0.0, format(color));
            }
        }
    }
    let mut start = 0;
    for i in 1..=if look.code.is_some() { 0 } else { text.len() } {
        if i < text.len() && (styles[i] == styles[start] || !text.is_char_boundary(i)) {
            continue;
        }
        let mut s = styles[start];
        (s.strong, s.em, s.underline) = (s.strong || look.base.strong, s.em || look.base.em, s.underline || look.base.underline);
        let size = size_of(&s);
        let bold = s.strong || s.heading > 0;
        let (fam, _) = family(ui, font, bold as usize + 2 * s.em as usize);
        let ink = if s.task { Color32::TRANSPARENT } else if s.mark || s.done { look.ink.gamma_multiply(0.4) } else { look.ink };
        let format = if s.hidden {
            TextFormat { font_id: FontId::new(0.1, fam), color: Color32::TRANSPARENT, line_height: Some(look.size * look.line * zoom), ..Default::default() }
        } else {
            TextFormat {
                font_id: FontId::new(size * zoom, fam),
                color: ink,
                line_height: Some(size * look.line * zoom),
                underline: if s.underline { Stroke::new(zoom, ink) } else if s.todo && !s.mark { Stroke::new(zoom, TASK) } else { Stroke::NONE },
                strikethrough: if (s.done || s.strike) && !s.task && !s.mark { Stroke::new(zoom, ink) } else { Stroke::NONE },
                ..Default::default()
            }
        };
        job.append(&text[start..i], 0.0, format);
        start = i;
    }
    if text.is_empty() {
        let (fam, _) = family(ui, font, look.base.strong as usize + 2 * look.base.em as usize);
        job.append("", 0.0, TextFormat { font_id: FontId::new(look.size * zoom, fam), line_height: Some(look.size * look.line * zoom), ..Default::default() });
    }
    let mut galley = ui.fonts_mut(|f| f.layout_job(job));
    let gaps: Vec<(usize, f32)> = pictures.iter().map(|(i, p, w)| { let y = picture_room(p, *w, wrap, zoom).y; (*i, y + if y > 0.0 { 8.0 * zoom } else { 0.0 }) }).collect();
    place_rows(Arc::make_mut(&mut galley), |size| {
        let bold = size > look.size + 0.01;
        let (a, d) = ascent_descent(ui, font, bold as usize);
        line_box(size, look.line, a, d)
    }, look.size, look.line, zoom, &gaps);
    lines_by_the_font(Arc::make_mut(&mut galley), look.line);
    galley
}

/// egui draws an underline at the bottom of the line box (over the next line at line-height 1.4) and a line-through in
/// its middle; CSS draws them by the font: the underline a tenth of the size under the baseline, the line-through .3 of
/// it above. ponytail: those fractions, not the font's own underline and strikeout positions. The lines are the
/// vertices egui adds after a row's glyphs; each goes with the nearer of the two places egui gave.
fn lines_by_the_font(galley: &mut egui::Galley, factor: f32) {
    for placed in &mut galley.rows {
        let row = Arc::make_mut(&mut placed.row);
        let Some(g) = row.glyphs.iter().max_by(|a, b| a.line_height.total_cmp(&b.line_height)).copied() else { continue };
        let size = g.line_height / factor;
        let under = g.pos.y - g.font_ascent + g.line_height;
        let middle = under - g.line_height / 2.0;
        let end = row.visuals.glyph_vertex_range.end;
        if end >= row.visuals.mesh.vertices.len() {
            continue;
        }
        for v in &mut row.visuals.mesh.vertices[end..] {
            v.pos.y += if (v.pos.y - under).abs() < (v.pos.y - middle).abs() { g.pos.y + 0.1 * size - under } else { g.pos.y - 0.3 * size - middle };
        }
        row.visuals.mesh_bounds = row.visuals.mesh.calc_bounds();
    }
}

/// Above and below the baseline of a line box of font size `size` (line-height `factor`), as Chromium rounds them.
pub fn line_box(size: f32, factor: f32, ascent: f32, descent: f32) -> (f32, f32) {
    let (a, d) = ((ascent * size).round(), (descent * size).round());
    let line = size * factor;
    let top = ((line - a - d) / 2.0).floor();
    (top + a, line - top - a)
}

/// Moves each row to where CSS puts its line: rows stacked by their unrounded line heights, each with the baseline of
/// its tallest text. `metrics(size)` gives above and below the baseline for a font size (unzoomed).
fn place_rows(galley: &mut egui::Galley, metrics: impl Fn(f32) -> (f32, f32), base: f32, factor: f32, zoom: f32, gaps: &[(usize, f32)]) {
    let mut y = 0.0;
    let mut line = 0;
    for placed in &mut galley.rows {
        let row = &placed.row;
        let mut sizes: Vec<f32> = row.glyphs.iter().map(|g| (g.line_height / zoom / factor * 100.0).round() / 100.0).collect();
        sizes.push(base);
        let (mut above, mut below) = (0.0f32, 0.0f32);
        for s in &sizes {
            let (a, b) = metrics(*s);
            above = above.max(a);
            below = below.max(b);
        }
        let egui_baseline = row.glyphs.iter().max_by(|a, b| a.line_height.total_cmp(&b.line_height)).map(|g| g.pos.y).unwrap_or(row.size.y * 0.75);
        let baseline = if row.glyphs.is_empty() { metrics(base).0 } else { above };
        placed.pos.y = y + baseline * zoom - egui_baseline;
        y += (above + below) * zoom;
        // BUGS #231: after the last row of a picture's line, the room for its picture.
        if placed.ends_with_newline {
            y += gaps.iter().find(|(n, _)| *n == line).map_or(0.0, |(_, g)| *g);
            line += 1;
        }
    }
    if let Some((_, g)) = gaps.iter().find(|(n, _)| *n == line) {
        y += g; // the text's last line is a picture
    }
    galley.rect.max.y = galley.rect.min.y + y;
    galley.mesh_bounds.max.y = galley.mesh_bounds.max.y.max(galley.rect.max.y);
}

// ---- the editor ----------------------------------------------------------------------------------------------------

/// Paints the editor `key` filling `rect` (scrolled when its text is taller) and takes the typing. Answers the response
/// of its field (`changed()` when the person typed). The editor must exist in `app.editors` (the card fills it).
pub fn show(app: &mut App, ui: &mut Ui, key: &str, rect: Rect, zoom: f32, look: &Look) -> Option<egui::Response> {
    let editor = app.editors.open.get_mut(key)?;
    editor.seen = true;
    let id = Id::NULL.with(("editor", key));
    // A tool changed the text (a format of the note's bar): the keyboard comes back here with the selection it left,
    // before the field is drawn, in a frame with no click (egui takes the keyboard from a field a click lands outside
    // of, and the tool's own press is such a click): so typing goes where the tool left the caret, whatever was
    // focused, hovered or selected in between.
    if editor.caret.is_some() {
        if ui.input(|i| i.pointer.any_click()) {
            ui.ctx().request_repaint();
        } else if let Some(range) = editor.caret.take() {
            let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(range.start), CCursor::new(range.end))));
            state.store(ui.ctx(), id);
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
    }
    let read_only = look.read_only || !editor.loaded;
    let mut response = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(("editor-ui", key)));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    {
        let focused = child.ctx().memory(|m| m.has_focus(id));
        editor.focused = focused;
        let style = child.style_mut();
        // CodeMirror's light theme (the editor is never given its dark one): selection, caret of 1.2 px blinking 1.2 s.
        style.visuals.selection.bg_fill = if focused { Color32::from_rgb(0xd7, 0xd4, 0xf0) } else { Color32::from_rgb(0xd9, 0xd9, 0xd9) };
        style.visuals.selection.stroke = Stroke::new(1.0, look.ink);
        style.visuals.text_cursor.stroke = Stroke::new(1.2 * zoom, look.ink);
        style.visuals.text_cursor.on_duration = 0.6;
        style.visuals.text_cursor.off_duration = 0.6;
        style.visuals.extreme_bg_color = Color32::TRANSPARENT;
        style.spacing.scroll.floating = true;
    }
    let pad = look.padding * zoom;
    egui::ScrollArea::vertical().id_salt(("editor-scroll", key)).auto_shrink([false, false]).show(&mut child, |ui| {
        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| galley(ui, text.as_str(), look, zoom, wrap);
        // A read-only editor (a `&str` buffer) can be selected and copied, never changed.
        let mut shown: &str;
        let buffer: &mut dyn egui::TextBuffer = if read_only { shown = editor.text.as_str(); &mut shown } else { &mut editor.text };
        let edit = egui::TextEdit::multiline(buffer)
            .id(id)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(pad.round() as i8)))
            .background_color(Color32::TRANSPARENT)
            .desired_width(rect.width())
            .min_size(Vec2::new(rect.width(), rect.height()))
            .lock_focus(true)
            .layouter(&mut layouter);
        let out = edit.show(ui);
        editor.over = out.galley.size().y + 2.0 * pad - rect.height();
        if ui.memory(|m| m.has_focus(id))
            && let Some(r) = out.cursor_range
        {
            let r = r.as_sorted_char_range();
            editor.kept = Some(r.start.0..r.end.0);
            editor.caret_at = Some(out.galley_pos + out.galley.pos_from_cursor(CCursor::new(r.end.0)).left_bottom().to_vec2());
        }
        if look.markdown {
            // Own (owner request 2026-11-18): the box of each task item, over its `[ ]` (drawn transparent); a click on
            // it ticks it (`[x]`) or unticks it, as typing would.
            let at = out.galley_pos.to_vec2();
            let press = ui.input(|i| i.pointer.interact_pos()).filter(|_| out.response.response.clicked() && !read_only);
            let mut chars = 0;
            let mut toggle = None;
            let ticked = styles(&editor.text);
            for (b, c) in editor.text.char_indices() {
                if ticked[b].task && c == '[' {
                    let (l, r) = (out.galley.pos_from_cursor(CCursor::new(chars)), out.galley.pos_from_cursor(CCursor::new(chars + 3)));
                    let side = (look.size * 0.85 * zoom).round();
                    let r = Rect::from_center_size(egui::pos2((l.left() + r.left()) / 2.0, l.center().y) + at, Vec2::splat(side));
                    let on = editor.text.as_bytes()[b + 1] != b' ';
                    let ink = TASK;
                    ui.painter().rect_stroke(r, 3.0 * zoom, Stroke::new(1.5 * zoom, ink), egui::StrokeKind::Inside);
                    if on {
                        let p = |x: f32, y: f32| r.min + Vec2::new(x, y) * r.width();
                        ui.painter().line(vec![p(0.24, 0.52), p(0.43, 0.72), p(0.78, 0.3)], Stroke::new(1.8 * zoom, ink));
                    }
                    if press.is_some_and(|p| r.expand(2.0 * zoom).contains(p)) {
                        toggle = Some((b + 1, on));
                    }
                }
                chars += 1;
            }
            if let Some((b, on)) = toggle {
                editor.text.replace_range(b..b + 1, if on { " " } else { "x" });
                editor.unsaved = Some(ui.input(|i| i.time));
                editor.dirty = true;
            }
        }
        // BUGS #231: the pictures, in the room kept under their lines.
        let pictures = picture_lines(&editor.text);
        if !pictures.is_empty() {
            let at = out.galley_pos.to_vec2();
            let wrap = rect.width() - 2.0 * pad;
            let (mut line, mut bottoms) = (0, vec![]);
            let rows = &out.galley.rows;
            for (r, placed) in rows.iter().enumerate() {
                if placed.ends_with_newline || r + 1 == rows.len() {
                    // The picture's top: under this row's line box (the next row starts after the room).
                    let next = rows.get(r + 1).map_or(out.galley.rect.max.y, |n| n.pos.y);
                    bottoms.push((line, next));
                    line += 1;
                }
            }
            let mut resized = None;
            for (n, path, asked) in pictures {
                let size = picture_room(&path, asked, wrap, zoom);
                let Some(&(_, next)) = bottoms.iter().find(|(l, _)| *l == n) else { continue };
                let top = if bottoms.last().is_some_and(|(l, _)| *l == n) { out.galley.rect.max.y - size.y - 8.0 * zoom } else { next - size.y - 8.0 * zoom };
                let key = format!("note-picture:{path}");
                let texture = app_images().lock().unwrap().get(&key).cloned();
                let texture = texture.unwrap_or_else(|| {
                    let made = image::open(&path).ok().map(|i| {
                        let i = i.thumbnail(1600, 1600).to_rgba8();
                        let pixels = egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i);
                        ui.ctx().load_texture(key.clone(), pixels, egui::TextureOptions::LINEAR)
                    });
                    app_images().lock().unwrap().insert(key.clone(), made.clone());
                    made
                });
                if let Some(t) = texture {
                    let r = Rect::from_min_size(egui::pos2(at.x, top + at.y + 4.0 * zoom), size);
                    ui.painter().image(t.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    // Own (BUGS #243): its bottom right corner resizes it (the width goes into the line, `|300`).
                    if !read_only {
                        // The pointer is read directly: the field under it takes every press egui gives out there.
                        let handle = Rect::from_center_size(r.right_bottom(), Vec2::splat(16.0 * zoom));
                        let grab = id.with(("picture-size", n)); // this note's own: two notes may show one picture
                        let (press, down, at) = ui.input(|i| (i.pointer.primary_pressed().then(|| i.pointer.press_origin()).flatten(), i.pointer.primary_down(), i.pointer.latest_pos()));
                        if press.is_some_and(|p| handle.contains(p)) {
                            ui.data_mut(|d| d.insert_temp(grab, true));
                        }
                        let grabbed = down && ui.data(|d| d.get_temp::<bool>(grab)).unwrap_or(false);
                        if !down {
                            ui.data_mut(|d| d.remove::<bool>(grab));
                        }
                        if at.is_some_and(|p| handle.contains(p)) || grabbed {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                        }
                        if grabbed || ui.rect_contains_pointer(r.expand(8.0 * zoom)) {
                            ui.painter().rect_stroke(r, 0.0, Stroke::new(zoom, look.ink.gamma_multiply(0.35)), egui::StrokeKind::Outside);
                            ui.painter().rect_filled(Rect::from_center_size(r.right_bottom(), Vec2::splat(9.0 * zoom)), 2.0 * zoom, look.ink);
                        }
                        if grabbed && let Some(p) = at {
                            resized = Some((n, ((p.x - r.left()) / zoom).clamp(40.0, 2400.0)));
                        }
                    }
                }
            }
            if let Some((n, width)) = resized {
                let lines: Vec<String> = editor.text.split('\n').enumerate().map(|(i, l)| if i == n { with_width(l, width) } else { l.to_owned() }).collect();
                let text = lines.join("\n");
                if text != editor.text {
                    editor.text = text;
                    editor.unsaved = Some(ui.input(|i| i.time));
                    editor.dirty = true;
                }
            }
        }
        response = Some(out.response.response);
    });
    if response.as_ref().is_some_and(|r| r.changed()) && !read_only {
        editor.unsaved = Some(ui.input(|i| i.time));
        editor.dirty = true;
    }
    response
}

/// The pictures of notes, decoded once (None: could not be read).
fn app_images() -> &'static Mutex<HashMap<String, Option<egui::TextureHandle>>> {
    static IMAGES: OnceLock<Mutex<HashMap<String, Option<egui::TextureHandle>>>> = OnceLock::new();
    IMAGES.get_or_init(Default::default)
}

/// The editor of `key`, made empty when it is not open yet.
pub fn open<'a>(app: &'a mut App, key: &str) -> &'a mut Editor {
    app.editors.open.entry(key.to_owned()).or_default()
}

/// The selected range of the editor in chars: the one a tool left (while `show` has not given it yet), else the last
/// one the field had while it held the keyboard, else the end of the text. Not the field's stored state: egui folds a
/// selection to its caret as soon as the field has lost the keyboard, which a press on a tool does.
fn selection(editor: &Editor) -> Range<usize> {
    let end = editor.text.chars().count();
    editor.caret.clone().or_else(|| editor.kept.clone()).map(|r| r.start.min(end)..r.end.min(end)).unwrap_or(end..end)
}

/// Own (BUGS #601): `with` in place of chars `range` (a completion taken), the caret after it.
pub fn put(ui: &Ui, editor: &mut Editor, range: Range<usize>, with: &str) {
    let (a, b) = (byte(&editor.text, range.start), byte(&editor.text, range.end));
    editor.text.replace_range(a..b.max(a), with);
    editor.unsaved = Some(ui.input(|i| i.time));
    editor.dirty = true;
    let end = range.start + with.chars().count();
    set_selection(ui, editor, end..end);
}

/// The selection a tool leaves: `show` gives the keyboard back to the text with it (see there).
fn set_selection(ui: &Ui, editor: &mut Editor, range: Range<usize>) {
    editor.caret = Some(range);
    ui.ctx().request_repaint();
}

fn byte(text: &str, char_index: usize) -> usize {
    text.char_indices().nth(char_index).map_or(text.len(), |(b, _)| b)
}

/// editor.js `surround`: `before` and `after` go around the selection; around text that already has them they are
/// taken away. Changes the text as typing does (so it is stored) and keeps the keyboard in the text.
pub fn surround(app: &mut App, ui: &Ui, key: &str, before: &str, after: &str) {
    let Some(editor) = app.editors.open.get_mut(key) else { return };
    let chars = selection(editor);
    let (text, range) = surrounded(&editor.text, byte(&editor.text, chars.start)..byte(&editor.text, chars.end), before, after);
    let start = text[..range.start].chars().count();
    let end = start + text[range].chars().count();
    editor.text = text;
    editor.unsaved = Some(ui.input(|i| i.time));
    editor.dirty = true;
    set_selection(ui, editor, start..end);
}

/// The text and the selection (bytes) after `surround`.
pub fn surrounded(text: &str, r: Range<usize>, before: &str, after: &str) -> (String, Range<usize>) {
    let inner = &text[r.clone()];
    if inner.len() >= before.len() + after.len() && inner.starts_with(before) && inner.ends_with(after) {
        let kept = &inner[before.len()..inner.len() - after.len()];
        return (format!("{}{kept}{}", &text[..r.start], &text[r.end..]), r.start..r.start + kept.len());
    }
    if text[..r.start].ends_with(before) && text[r.end..].starts_with(after) {
        let s = r.start - before.len();
        return (format!("{}{inner}{}", &text[..s], &text[r.end + after.len()..]), s..s + inner.len());
    }
    (format!("{}{before}{inner}{after}{}", &text[..r.start], &text[r.end..]), r.start + before.len()..r.end + before.len())
}

/// editor.js `startLines`: every selected line starts with `prefix`; a heading or list start it has is replaced.
pub fn start_lines(app: &mut App, ui: &Ui, key: &str, prefix: &str) {
    let Some(editor) = app.editors.open.get_mut(key) else { return };
    let chars = selection(editor);
    let r = byte(&editor.text, chars.start)..byte(&editor.text, chars.end);
    let text = started(&editor.text, r, prefix);
    // Every change is at the start of a line up to the cursor's: the cursor moves by what they added.
    let end = (chars.end + text.chars().count()).saturating_sub(editor.text.chars().count());
    editor.text = text;
    editor.unsaved = Some(ui.input(|i| i.time));
    editor.dirty = true;
    set_selection(ui, editor, end..end);
}

pub fn started(text: &str, r: Range<usize>, prefix: &str) -> String {
    // The lines from the one holding the selection's start to the one holding its end (a cursor at the end of the last
    // line included), as editor.js walks them with `lineAt`.
    let mut at = 0;
    text.split('\n').map(|line| {
        let (from, to) = (at, at + line.len());
        at = to + 1;
        if to >= r.start && from <= r.end { format!("{prefix}{}", &line[start_len(line)..]) } else { line.to_owned() }
    }).collect::<Vec<_>>().join("\n")
}

/// The heading or list start of a line: `#{1,6}\s+`, `[-*+] \[[ xX]\] ` or `[-*+] `.
fn start_len(line: &str) -> usize {
    let b = line.as_bytes();
    let hashes = b.iter().take_while(|c| **c == b'#').count();
    if (1..=6).contains(&hashes) {
        let spaces = b[hashes..].iter().take_while(|c| c.is_ascii_whitespace()).count();
        if spaces > 0 { return hashes + spaces }
    }
    if b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' ' {
        if b.len() >= 6 && b[2] == b'[' && matches!(b[3], b' ' | b'x' | b'X') && b[4] == b']' && b[5] == b' ' { return 6 }
        return 2;
    }
    0
}

/// The call of `App::ui`, after everything is painted: a note typed and quiet for 400 ms is stored, an editor whose card
/// was not painted is a closed card (what it holds is stored at once, then it is dropped).
pub fn frame(app: &mut App, ui: &mut Ui) {
    let now = ui.input(|i| i.time);
    let mut due = vec![];
    app.editors.open.retain(|_, editor| {
        let open = std::mem::take(&mut editor.seen);
        if let (Some(at), Some((workspace, node))) = (editor.unsaved, &editor.closing) {
            if !open || now - at >= 0.4 {
                due.push((workspace.clone(), node.clone(), editor.text.clone()));
                editor.unsaved = None;
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(0.4 - (now - at)));
            }
        }
        open
    });
    for (workspace, node, text) in due {
        if app.store.change("note.write", &workspace, vec![node.clone().into(), text.clone().into()]).is_err() {
            // What could not be stored stays to be stored: the next typing sends it again.
            if let Some(editor) = app.editors.open.get_mut(&node) {
                editor.unsaved.get_or_insert(f64::INFINITY);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(text: &str, pick: impl Fn(&Style) -> bool) -> String {
        styles(text).iter().zip(text.bytes()).map(|(s, b)| if pick(s) { b as char } else { '.' }).collect()
    }

    // BUGS #243: a picture line's width, read and written.
    #[test]
    fn a_picture_line_keeps_its_width() {
        assert_eq!(image_width("![shot|300](<C:/a b.png>)"), Some(300.0));
        assert_eq!(image_width("![shot](C:/a.png)"), None);
        assert_eq!(with_width("![shot](<C:/a b.png>)", 250.4), "![shot|250](<C:/a b.png>)");
        assert_eq!(with_width("![shot|300](C:/a.png)", 120.0), "![shot|120](C:/a.png)");
        assert_eq!(with_width("![a|b](C:/a.png)", 99.0), "![a|b|99](C:/a.png)");
    }

    #[test]
    fn headings_hide_their_opening_marks() {
        let t = "# Nota A\nReferência";
        assert_eq!(marked(t, |s| s.hidden), format!("# {}", ".".repeat(t.len() - 2)));
        assert_eq!(styles(t)[2].heading, 1);
        assert_eq!(styles(t)[t.len() - 1].heading, 0);
        assert_eq!(marked("## a ##", |s| s.mark), ".....##");
        assert_eq!(styles("#nope")[0].heading, 0);
    }

    #[test]
    fn list_quote_code_and_emphasis_marks() {
        assert_eq!(marked("- item um", |s| s.mark), "-........");
        assert_eq!(marked("1. a", |s| s.mark), "1...");
        assert_eq!(marked("a **b** c", |s| s.mark), "..**.**..");
        assert_eq!(marked("a **b** c", |s| s.strong), "..**b**..");
        assert_eq!(marked("*i*", |s| s.em), "*i*");
        assert_eq!(marked("`x*y*`", |s| s.mark), "`....`");
        assert_eq!(marked("`x*y*`", |s| s.em), "......");
        // GFM strikethrough (Own): the tildes are marks, the text between is struck through.
        assert_eq!(marked("~~s~~", |s| s.mark), "~~.~~");
        assert_eq!(marked("a ~~b c~~ d", |s| s.strike), "....b c....");
        assert_eq!(marked("~x~ ~~ y ~~ ~~~z~~~", |s| s.strike), ".x.................");
        assert_eq!(marked("`~~a~~`", |s| s.strike), ".......");
        assert_eq!(marked("[a](b)", |s| s.mark), "[.](.)");
        assert_eq!(marked("[a](b)", |s| s.underline), "[a](b)");
        assert_eq!(marked("> q", |s| s.mark), ">..");
        assert_eq!(marked("```\n*a*\n```", |s| s.mark), "```.....```");
        assert_eq!(marked("snake_case_name", |s| s.em), "...............");
        assert_eq!(marked("---", |s| s.mark), "...");
    }

    #[test]
    fn surround_adds_and_takes_away() {
        assert_eq!(surrounded("a b c", 2..3, "**", "**"), ("a **b** c".into(), 4..5));
        assert_eq!(surrounded("a **b** c", 4..5, "**", "**"), ("a b c".into(), 2..3));
        assert_eq!(surrounded("a **b** c", 2..7, "**", "**"), ("a b c".into(), 2..3));
        assert_eq!(surrounded("x", 1..1, "```\n", "\n```"), ("x```\n\n```".into(), 5..5));
    }

    #[test]
    fn start_lines_replaces_a_heading_or_list_start() {
        assert_eq!(started("# a\nb", 0..5, "- "), "- a\n- b");
        assert_eq!(started("- [ ] a", 0..0, "## "), "## a");
        assert_eq!(started("a\nb\nc", 2..3, ""), "a\nb\nc");
        assert_eq!(started("", 0..0, "- "), "- ");
        // The cursor at the end of the last line (the task tool on a line just typed).
        assert_eq!(started("abc", 3..3, "- [ ] "), "- [ ] abc");
        assert_eq!(started("a\nb", 1..1, "- [ ] "), "- [ ] a\nb");
        assert_eq!(started("a\n", 2..2, "- "), "a\n- ");
    }

    #[test]
    fn a_task_item_has_its_box_drawn_over_its_brackets() {
        assert_eq!(marked("- [ ] a", |s| s.task), "..[ ]..");
        assert_eq!(marked("- [x]", |s| s.task), "..[x]");
        assert_eq!(marked("1. [X] **b**", |s| s.task), "...[X]......");
        assert_eq!(marked("- [ ] **b**", |s| s.strong), "......**b**");
        assert_eq!(marked("- [ ]a", |s| s.task), "......");
        // A box at the start of a line, without a list marker (owner, round 3); a link there is no box.
        assert_eq!(marked("[ ] a", |s| s.task), "[ ]..");
        assert_eq!(marked("  [x] a", |s| s.task), "..[x]..");
        assert_eq!(marked("[x](u)", |s| s.task), "......");
        // A ticked item's text is struck through; an unticked one's is not.
        assert_eq!(marked("- [x] feito", |s| s.done), "......feito");
        assert_eq!(marked("[ ] a", |s| s.done), ".....");
        // An open task's text is underlined (owner, round 4); a ticked one's is not.
        assert_eq!(marked("- [ ] ab", |s| s.todo), "......ab");
        assert_eq!(marked("- [x] ab", |s| s.todo), "........");
    }

    #[test]
    fn lines_as_chromium_places_them() {
        // Consolas (win metrics .9199 / .2510): measured on the reference, a 14 px line of 19.6 has its text box 1 px
        // under its top, a 22 px heading line of 30.8 has it 2 px under.
        let (a, d) = (1884.0 / 2048.0, 514.0 / 2048.0);
        assert_eq!(line_box(14.0, 1.4, a, d), (14.0, 19.6 - 14.0));
        assert_eq!(line_box(22.0, 1.4, a, d).0, 22.0);
        let bytes = std::fs::read("C:/Windows/Fonts/consola.ttf").unwrap();
        let (ma, md) = metrics_of(&bytes).unwrap();
        assert!((ma - a).abs() < 1e-6 && (md - d).abs() < 1e-6);
    }
}
