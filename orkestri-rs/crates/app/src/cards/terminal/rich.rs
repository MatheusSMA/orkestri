// Own (owner request 2026-11-23, BUGS #169): an agent's message in the chat view drawn as what it is, in the theme's
// colours: Markdown (headings; paragraphs with bold, italic, strike, inline code and links; lists and task boxes; quotes;
// rules; tables), fenced code with its language and a copy button (a diff in the theme's green and red), a Mermaid
// diagram drawn (mermaid-rs-renderer to SVG, resvg to a texture, once per diagram), a table of numbers with a small bar chart per number column
// under it, and pictures (a Markdown image, or a picture's path alone on a line) as thumbnails. A link opens in the
// system (a web page in the browser, a file in its program).
// Own (BUGS #172): HTML as what it means (bold, italic, strike, code and kbd, links, pictures, line breaks, list items,
// details and summary; other tags dropped, entities read); math: a formula alone ($$ … $$ or \[ … \]) drawn as math
// (latex-rust, its own STIX Two Math), one in a sentence ($ … $ or \( … \)) as italic text with its symbols; code in
// colour by kind of word (keywords, strings, comments, numbers).
// ponytail: footnotes are plain text; a formula in a sentence is not laid out in two dimensions (a fraction reads a/b);
// the code colours come from one word list for every language, no grammar.
use crate::draw::{mono, sans};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Vec2, text::{LayoutJob, TextFormat}};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// A run of text with one style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Para(Vec<Span>),
    List { start: Option<u64>, items: Vec<Item> },
    Quote(Vec<Block>),
    Code { lang: String, text: String },
    Table { head: Vec<Vec<Span>>, rows: Vec<Vec<Vec<Span>>> },
    Rule,
    Image(String),
    /// A formula alone, in LaTeX.
    Math(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// A task box: checked or not.
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

type Events<'a> = std::iter::Peekable<Parser<'a>>;

/// The blocks of a Markdown text (CommonMark with GFM tables, strikethrough and task lists).
pub fn parse(text: &str) -> Vec<Block> {
    let text = dollars(text);
    let mut events = Parser::new_ext(&text, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_MATH).peekable();
    blocks(&mut events, &|_| false, &mut None)
}

/// LaTeX's own delimiters as Markdown's: `\[ \]` as `$$`, `\( \)` as `$`, outside fenced code.
fn dollars(text: &str) -> String {
    let mut fenced = false;
    text.split_inclusive('\n').map(|line| {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if fenced || !line.contains('\\') { line.to_owned() } else { line.replace("\\[", "$$").replace("\\]", "$$").replace("\\(", "$").replace("\\)", "$") }
    }).collect()
}

/// A formula as text: its commands as their symbols (latex-rust's table), `^` and `_` as raised and lowered characters
/// where Unicode has them, `\frac{a}{b}` as a/b, braces dropped.
pub fn unicode_math(src: &str) -> String {
    const SUP: [(char, char); 14] = [('0', '⁰'), ('1', '¹'), ('2', '²'), ('3', '³'), ('4', '⁴'), ('5', '⁵'), ('6', '⁶'), ('7', '⁷'), ('8', '⁸'), ('9', '⁹'), ('+', '⁺'), ('-', '⁻'), ('n', 'ⁿ'), ('i', 'ⁱ')];
    const SUB: [(char, char); 12] = [('0', '₀'), ('1', '₁'), ('2', '₂'), ('3', '₃'), ('4', '₄'), ('5', '₅'), ('6', '₆'), ('7', '₇'), ('8', '₈'), ('9', '₉'), ('+', '₊'), ('-', '₋')];
    let chars: Vec<char> = src.chars().collect();
    let group = |i: usize| -> (String, usize) {
        match chars.get(i) {
            Some('{') => {
                let mut depth = 0;
                for j in i..chars.len() {
                    match chars[j] {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                return (chars[i + 1..j].iter().collect(), j + 1);
                            }
                        }
                        _ => {}
                    }
                }
                (chars[i + 1..].iter().collect(), chars.len())
            }
            Some(c) => (c.to_string(), i + 1),
            None => (String::new(), i),
        }
    };
    let (mut out, mut i) = (String::new(), 0);
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_alphabetic() {
                    j += 1;
                }
                let name: String = chars[i..j.max(i + 2).min(chars.len())].iter().collect();
                if name == "\\frac" {
                    let (a, k) = group(j);
                    let (b, k) = group(k);
                    out.push_str(&format!("{}/{}", unicode_math(&a), unicode_math(&b)));
                    i = k;
                    continue;
                }
                match latex_rust::lookup(&name) {
                    Some(symbol) if !symbol.glyph.trim().is_empty() => out.push_str(symbol.glyph),
                    _ => out.push_str(name.trim_start_matches('\\')),
                }
                i = j.max(i + 2);
            }
            '^' | '_' => {
                let (g, k) = group(i + 1);
                let g = unicode_math(&g);
                let table: &[(char, char)] = if chars[i] == '^' { &SUP } else { &SUB };
                let mapped: Option<String> = g.chars().map(|c| table.iter().find(|(a, _)| *a == c).map(|(_, b)| *b)).collect();
                match mapped {
                    Some(m) => out.push_str(&m),
                    None => out.push_str(&format!("{}({g})", chars[i])),
                }
                i = k;
            }
            '{' | '}' => i += 1,
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// A text the plain bubble shows as well: one paragraph of unstyled text.
pub fn is_plain(text: &str) -> bool {
    match parse(text).as_slice() {
        [Block::Para(spans)] => spans.iter().all(|s| !s.bold && !s.italic && !s.code && !s.strike && s.link.is_none()),
        [] => true,
        _ => false,
    }
}

/// The style being read: what the open tags give the text in them.
#[derive(Default)]
struct Ink {
    spans: Vec<Span>,
    bold: u32,
    italic: u32,
    strike: u32,
    link: Option<String>,
    image: Option<String>,
    images: Vec<String>,
    /// Inside an HTML `<code>` or `<kbd>`.
    code: u32,
    /// The formulas alone met in the paragraph.
    displays: Vec<String>,
}

/// HTML's entities as their characters.
fn entities(text: &str) -> String {
    text.replace("&nbsp;", "\u{a0}").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// The value of attribute `name` in an HTML tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let at = tag.to_ascii_lowercase().find(&format!("{name}="))? + name.len() + 1;
    let rest = &tag[at..];
    let value = match rest.chars().next()? {
        q @ ('"' | '\'') => rest[1..].split(q).next()?,
        _ => rest.split([' ', '>', '/']).next()?,
    };
    Some(entities(value))
}

impl Ink {
    /// HTML: its text (whitespace as one space, entities read) and what its tags mean.
    fn html(&mut self, raw: &str) {
        let mut rest = raw;
        while !rest.is_empty() {
            let (text, tag) = match rest.find('<') {
                Some(0) => {
                    let end = rest.find('>').map_or(rest.len(), |e| e + 1);
                    let tag = &rest[..end];
                    rest = &rest[end..];
                    ("", tag)
                }
                Some(i) => {
                    let text = &rest[..i];
                    rest = &rest[i..];
                    (text, "")
                }
                None => (std::mem::take(&mut rest), ""),
            };
            if !text.is_empty() {
                // HTML's whitespace: any run is one space; a run alone between tags is one only within a line.
                let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let text = if words.is_empty() {
                    if text.contains('\n') { String::new() } else { " ".to_owned() }
                } else {
                    let (lead, trail) = (text.starts_with(char::is_whitespace), text.ends_with(char::is_whitespace));
                    entities(&format!("{}{words}{}", if lead { " " } else { "" }, if trail { " " } else { "" }))
                };
                if !text.is_empty() {
                    self.push(&text, false);
                }
            }
            if tag.is_empty() {
                continue;
            }
            let closing = tag.starts_with("</");
            let name: String = tag.trim_start_matches(['<', '/']).chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
            let step = |n: &mut u32| if closing { *n = n.saturating_sub(1) } else { *n += 1 };
            match name.as_str() {
                "b" | "strong" | "summary" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "th" => {
                    step(&mut self.bold);
                    if closing && !matches!(name.as_str(), "b" | "strong" | "th") {
                        self.push("\n", false);
                    }
                }
                "i" | "em" | "cite" => step(&mut self.italic),
                "s" | "del" | "strike" => step(&mut self.strike),
                "code" | "kbd" | "samp" | "tt" => step(&mut self.code),
                "a" => self.link = if closing { None } else { attribute(tag, "href") },
                "img" => self.images.extend(attribute(tag, "src")),
                "br" | "hr" => self.push("\n", false),
                "li" if !closing => self.push("• ", false),
                "td" if !closing => self.push("  ", false),
                "p" | "div" | "li" | "tr" | "ul" | "ol" | "table" | "blockquote" | "details" | "pre" if closing => self.push("\n", false),
                _ => {}
            }
        }
    }
    fn push(&mut self, text: &str, code: bool) {
        if self.image.is_some() {
            return; // an image's alt text
        }
        let code = code || self.code > 0;
        let span = Span { text: text.to_owned(), bold: self.bold > 0, italic: self.italic > 0, code, strike: self.strike > 0, link: self.link.clone() };
        match self.spans.last_mut() {
            Some(last) if !code && !last.code && Span { text: String::new(), ..last.clone() } == Span { text: String::new(), ..span.clone() } => last.text.push_str(text),
            _ => self.spans.push(span),
        }
    }
    /// One inline event read; false when it is none.
    fn read(&mut self, event: &Event) -> bool {
        match event {
            Event::Text(t) => self.push(t, false),
            Event::Html(t) | Event::InlineHtml(t) => self.html(t),
            Event::Code(t) => self.push(t, true),
            Event::InlineMath(t) => {
                self.italic += 1;
                self.push(&unicode_math(t), false);
                self.italic -= 1;
            }
            Event::DisplayMath(t) => self.displays.push(t.trim().to_owned()),
            Event::SoftBreak => self.push(" ", false),
            Event::HardBreak => self.push("\n", false),
            Event::FootnoteReference(t) => self.push(&format!("[{t}]"), false),
            Event::Start(Tag::Strong) => self.bold += 1,
            Event::End(TagEnd::Strong) => self.bold = self.bold.saturating_sub(1),
            Event::Start(Tag::Emphasis) => self.italic += 1,
            Event::End(TagEnd::Emphasis) => self.italic = self.italic.saturating_sub(1),
            Event::Start(Tag::Strikethrough) => self.strike += 1,
            Event::End(TagEnd::Strikethrough) => self.strike = self.strike.saturating_sub(1),
            Event::Start(Tag::Link { dest_url, .. }) => self.link = Some(dest_url.to_string()),
            Event::End(TagEnd::Link) => self.link = None,
            Event::Start(Tag::Image { dest_url, .. }) => self.image = Some(dest_url.to_string()),
            Event::End(TagEnd::Image) => self.images.extend(self.image.take()),
            _ => return false,
        }
        true
    }
    /// The paragraph read: its pictures alone, a picture's path alone, or its text.
    fn finish(mut self, out: &mut Vec<Block>) {
        // An HTML block's last tag leaves a line break the paragraph does not need.
        while let Some(last) = self.spans.last_mut() {
            let kept = last.text.trim_end_matches('\n').len();
            last.text.truncate(kept);
            if !last.text.is_empty() {
                break;
            }
            self.spans.pop();
        }
        let displays = std::mem::take(&mut self.displays);
        self.finish_text(out);
        out.extend(displays.into_iter().map(Block::Math));
    }
    fn finish_text(self, out: &mut Vec<Block>) {
        let text: String = self.spans.iter().map(|s| s.text.as_str()).collect();
        if !self.images.is_empty() && text.trim().is_empty() {
            out.extend(self.images.into_iter().map(Block::Image));
        } else if self.images.is_empty() && is_picture_path(text.trim()) && !text.trim().contains(' ') {
            out.push(Block::Image(text.trim().to_owned()));
        } else if !text.trim().is_empty() {
            out.push(Block::Para(self.spans));
        }
    }
}

fn is_picture_path(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"].iter().any(|e| lower.ends_with(e)) && (lower.contains('/') || lower.contains('\\'))
}

/// Inline events up to the end `until` names, as spans.
fn inlines(events: &mut Events, until: &dyn Fn(&TagEnd) -> bool) -> Vec<Span> {
    let mut ink = Ink::default();
    for event in events.by_ref() {
        if matches!(&event, Event::End(end) if until(end)) {
            break;
        }
        ink.read(&event);
    }
    ink.spans
}

/// Blocks up to the end `until` names; a task box met on the way is told through `task`.
fn blocks(events: &mut Events, until: &dyn Fn(&TagEnd) -> bool, task: &mut Option<bool>) -> Vec<Block> {
    let mut out = vec![];
    let mut loose = Ink::default(); // the text of a tight list's item, outside any paragraph
    while let Some(event) = events.next() {
        if loose.read(&event) {
            continue;
        }
        let flush = |loose: &mut Ink, out: &mut Vec<Block>| std::mem::take(loose).finish(out);
        match event {
            Event::End(end) if until(&end) => break,
            Event::Start(Tag::Paragraph) => {
                flush(&mut loose, &mut out);
                let mut ink = Ink::default();
                for event in events.by_ref() {
                    if matches!(event, Event::End(TagEnd::Paragraph)) {
                        break;
                    }
                    ink.read(&event);
                }
                ink.finish(&mut out);
            }
            Event::Start(Tag::Heading { level, .. }) => {
                flush(&mut loose, &mut out);
                out.push(Block::Heading(level as u8, inlines(events, &|e| matches!(e, TagEnd::Heading(_)))));
            }
            Event::Start(Tag::BlockQuote(_)) => {
                flush(&mut loose, &mut out);
                out.push(Block::Quote(blocks(events, &|e| matches!(e, TagEnd::BlockQuote(_)), &mut None)));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                flush(&mut loose, &mut out);
                let lang = match kind { CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or_default().to_ascii_lowercase(), CodeBlockKind::Indented => String::new() };
                let mut text = String::new();
                for event in events.by_ref() {
                    match event {
                        Event::End(TagEnd::CodeBlock) => break,
                        Event::Text(t) => text.push_str(&t),
                        _ => {}
                    }
                }
                out.push(Block::Code { lang, text: text.trim_end_matches('\n').to_owned() });
            }
            Event::Start(Tag::List(start)) => {
                flush(&mut loose, &mut out);
                let mut items = vec![];
                while let Some(event) = events.next() {
                    match event {
                        Event::Start(Tag::Item) => {
                            let mut task = None;
                            let blocks = blocks(events, &|e| matches!(e, TagEnd::Item), &mut task);
                            items.push(Item { task, blocks });
                        }
                        Event::End(TagEnd::List(_)) => break,
                        _ => {}
                    }
                }
                out.push(Block::List { start, items });
            }
            Event::Start(Tag::Table(_)) => {
                flush(&mut loose, &mut out);
                let (mut head, mut rows, mut row) = (vec![], vec![], vec![]);
                let mut in_head = false;
                while let Some(event) = events.next() {
                    match event {
                        Event::Start(Tag::TableHead) => in_head = true,
                        Event::End(TagEnd::TableHead) => in_head = false,
                        Event::Start(Tag::TableCell) => {
                            let cell = inlines(events, &|e| matches!(e, TagEnd::TableCell));
                            if in_head { head.push(cell) } else { row.push(cell) }
                        }
                        Event::End(TagEnd::TableRow) => rows.push(std::mem::take(&mut row)),
                        Event::End(TagEnd::Table) => break,
                        _ => {}
                    }
                }
                out.push(Block::Table { head, rows });
            }
            Event::Rule => {
                flush(&mut loose, &mut out);
                out.push(Block::Rule);
            }
            Event::TaskListMarker(checked) => *task = Some(checked),
            _ => {}
        }
    }
    loose.finish(&mut out);
    out
}

/// A cell's number: digits with a sign, separators, a unit or a currency around them ("1.234,5", "12%", "R$ 30").
pub fn number(text: &str) -> Option<f64> {
    let t: String = text.trim().trim_start_matches("R$").trim_start_matches(['$', '€', '£']).trim_end_matches(['%', 'x', 's']).trim().chars().filter(|c| *c != '_' && *c != ' ').collect();
    if t.is_empty() || !t.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    // "1.234,5" (comma decimal) or "1,234.5" (dot decimal): the last separator is the decimal one.
    let normal = match (t.rfind(','), t.rfind('.')) {
        (Some(c), Some(d)) if c > d => t.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => t.replace(',', ""),
        (Some(c), None) if t.len() - c - 1 != 3 => t.replace(',', "."),
        (Some(_), None) => t.replace(',', ""),
        _ => t,
    };
    normal.parse().ok()
}

/// The columns of a table whose every cell is a number (the first column names the rows), when it has two rows or more.
pub fn chart_columns(head: &[Vec<Span>], rows: &[Vec<Vec<Span>>]) -> Vec<usize> {
    if rows.len() < 2 {
        return vec![];
    }
    let text = |cell: &Vec<Span>| cell.iter().map(|s| s.text.as_str()).collect::<String>();
    (1..head.len()).filter(|&c| rows.iter().all(|r| r.get(c).is_some_and(|cell| number(&text(cell)).is_some()))).collect()
}

// ---- Drawing -----------------------------------------------------------------------------------------------------

/// The theme's colours for a message.
pub struct Look {
    pub ink: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub paper: Color32,
    pub head: Color32,
    pub border: Color32,
    pub success: Color32,
    pub destructive: Color32,
    pub dark: bool,
    pub series: [Color32; 6],
}

/// What a drawing does besides painting: the code's copy button and its label.
pub struct Tools<'a> {
    pub copy: &'a mut dyn FnMut(&egui::Ui, Pos2, f32, Color32),
    pub code: &'a str,
    pub copy_code: &'a str,
}

const BODY: f32 = 13.0;
const LINE: f32 = 1.4;
const GAP: f32 = 8.0;

/// Draws `blocks` from `at`, `width` wide, at zoom `z` (only measured when `paint` is false): their height.
pub fn show(ui: &egui::Ui, blocks: &[Block], at: Pos2, width: f32, z: f32, look: &Look, paint: bool, tools: &mut Tools, id: egui::Id) -> f32 {
    let mut y = at.y;
    for (n, block) in blocks.iter().enumerate() {
        if n > 0 {
            y += GAP * z;
        }
        let id = id.with(n);
        y += match block {
            Block::Heading(level, spans) => {
                let size = BODY * match level { 1 => 1.5, 2 => 1.3, 3 => 1.15, _ => 1.0 };
                let bold: Vec<Span> = spans.iter().map(|s| Span { bold: true, ..s.clone() }).collect();
                text(ui, &bold, Pos2::new(at.x, y), width, size * z, z, look, paint, id)
            }
            Block::Para(spans) => text(ui, spans, Pos2::new(at.x, y), width, BODY * z, z, look, paint, id),
            Block::List { start, items } => {
                let mut h = 0.0;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        h += 3.0 * z;
                    }
                    let indent = 18.0 * z;
                    let top = y + h;
                    if paint {
                        let line = BODY * LINE * z;
                        match (item.task, start) {
                            (Some(checked), _) => {
                                let b = Rect::from_center_size(Pos2::new(at.x + 6.0 * z, top + line / 2.0), Vec2::splat(11.0 * z));
                                if checked {
                                    ui.painter().rect_filled(b, 3.0 * z, look.accent);
                                    ui.painter().line(vec![b.left_center() + Vec2::new(2.5, 0.0) * z, b.center_bottom() + Vec2::new(-1.0, -3.0) * z, b.right_top() + Vec2::new(-2.5, 3.0) * z], Stroke::new(1.5 * z, Color32::WHITE));
                                } else {
                                    ui.painter().rect_stroke(b, 3.0 * z, Stroke::new(z, look.muted), StrokeKind::Inside);
                                }
                            }
                            (None, Some(first)) => {
                                ui.painter().text(Pos2::new(at.x + indent - 5.0 * z, top + line / 2.0), Align2::RIGHT_CENTER, format!("{}.", first + i as u64), FontId::new(BODY * z, FontFamily::Name("w400".into())), look.muted);
                            }
                            (None, None) => {
                                ui.painter().circle_filled(Pos2::new(at.x + 6.0 * z, top + line / 2.0), 2.5 * z, look.muted);
                            }
                        }
                    }
                    h += show(ui, &item.blocks, Pos2::new(at.x + indent, top), width - indent, z, look, paint, tools, id.with(i));
                }
                h
            }
            Block::Quote(inner) => {
                let h = show(ui, inner, Pos2::new(at.x + 12.0 * z, y), width - 12.0 * z, z, &Look { ink: look.muted, ..*look }, paint, tools, id);
                if paint {
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(at.x, y), Vec2::new(3.0 * z, h)), 1.5 * z, look.border);
                }
                h
            }
            Block::Code { lang, text } if lang == "mermaid" => match diagram(ui, text, look) {
                Some((texture, size)) => {
                    let w = (size.x * z).min(width);
                    let h = size.y * w / size.x;
                    if paint {
                        let r = Rect::from_min_size(Pos2::new(at.x, y), Vec2::new(w, h));
                        ui.painter().rect_filled(r.expand(4.0 * z), 8.0 * z, look.paper);
                        ui.painter().image(texture.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    }
                    h + 8.0 * z
                }
                None => code(ui, lang, text, Pos2::new(at.x, y), width, z, look, paint, tools, id),
            },
            Block::Code { lang, text } => code(ui, lang, text, Pos2::new(at.x, y), width, z, look, paint, tools, id),
            Block::Math(src) => match formula(ui, src, look) {
                Some((texture, size)) => {
                    let w = (size.x * z).min(width);
                    let h = size.y * w / size.x;
                    if paint {
                        let r = Rect::from_min_size(Pos2::new(at.x + (width - w) / 2.0, y), Vec2::new(w, h));
                        ui.painter().image(texture.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    }
                    h
                }
                None => text(ui, &[Span { text: unicode_math(src), italic: true, ..Default::default() }], Pos2::new(at.x, y), width, BODY * 1.15 * z, z, look, paint, id),
            },
            Block::Table { head, rows } => {
                let h = table(ui, head, rows, Pos2::new(at.x, y), width, z, look, paint, id);
                let columns = chart_columns(head, rows);
                if columns.is_empty() { h } else { h + GAP * z + chart(ui, head, rows, &columns, Pos2::new(at.x, y + h + GAP * z), width, z, look, paint) }
            }
            Block::Rule => {
                if paint {
                    ui.painter().hline(at.x..=at.x + width, y + 4.0 * z, Stroke::new(z, look.border));
                }
                8.0 * z
            }
            Block::Image(path) => match picture(ui, path) {
                Some((texture, size)) => {
                    let w = (size.x * z).min(width).min(360.0 * z);
                    let h = size.y * w / size.x;
                    if paint {
                        let r = Rect::from_min_size(Pos2::new(at.x, y), Vec2::new(w, h));
                        ui.painter().image(texture.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        if ui.interact(r, id.with("picture"), Sense::click()).on_hover_text(path).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(path));
                        }
                    }
                    h
                }
                None => text(ui, &[Span { text: path.clone(), code: true, ..Default::default() }], Pos2::new(at.x, y), width, BODY * z, z, look, paint, id),
            },
        };
    }
    y - at.y
}

fn format(span: &Span, size: f32, z: f32, look: &Look) -> TextFormat {
    let font_id = if span.code { FontId::new(size * 0.9, FontFamily::Monospace) } else { FontId::new(size, sans(size, if span.bold { 700.0 } else { 400.0 }).family()) };
    let color = if span.link.is_some() { look.accent } else { look.ink };
    TextFormat {
        font_id,
        color,
        italics: span.italic,
        line_height: Some(size * LINE),
        background: if span.code { look.head } else { Color32::TRANSPARENT },
        strikethrough: if span.strike { Stroke::new(z, look.ink) } else { Stroke::NONE },
        underline: if span.link.is_some() { Stroke::new(z, look.accent) } else { Stroke::NONE },
        ..Default::default()
    }
}

/// Own (owner request 2026-11-28, BUGS #385): where a link pressed in the chat view this frame is left (egui's temp
/// data); the terminal opens a portal at it, connected to itself.
pub const LINK: &str = "ork-chat-link";

/// Own (BUGS #385): the plain web addresses (http or https) in `text`, as char ranges: a bare address is a link too.
/// A trailing `.`, `,`, `;`, `:`, `!`, `?`, quote or closing bracket ends the sentence, not the address.
pub fn addresses(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        let rest: String = chars[i..chars.len().min(i + 8)].iter().collect::<String>().to_ascii_lowercase();
        let starts = (rest.starts_with("http://") || rest.starts_with("https://")) && (i == 0 || !chars[i - 1].is_alphanumeric());
        if !starts {
            i += 1;
            continue;
        }
        let mut end = i;
        while end < chars.len() && !chars[end].is_whitespace() && !matches!(chars[end], '<' | '>' | '"' | '`') {
            end += 1;
        }
        while end > i && matches!(chars[end - 1], '.' | ',' | ';' | ':' | '!' | '?' | '\'' | ')' | ']' | '}') {
            end -= 1;
        }
        let url: String = chars[i..end].iter().collect();
        if url.split("://").nth(1).is_some_and(|r| !r.is_empty()) {
            out.push((i..end, url));
        }
        i = end.max(i + 1);
    }
    out
}

/// Own (BUGS #385): `galley` painted at `at` as selectable text (a drag selects, Ctrl+C or the menu copies, as a label);
/// a press on one of `links` (char ranges) leaves its address at `LINK`.
pub fn selectable(ui: &egui::Ui, galley: Arc<egui::Galley>, at: Pos2, ink: Color32, links: &[(std::ops::Range<usize>, String)], id: egui::Id) {
    let rect = Rect::from_min_size(at, galley.size());
    let response = ui.interact(rect, id.with("select"), Sense::click_and_drag());
    let link_at = |p: Pos2| {
        let c = galley.cursor_from_pos(p - at).index.0;
        links.iter().find(|(r, _)| r.contains(&c)).map(|(_, l)| l.clone())
    };
    match response.hover_pos().and_then(link_at) {
        Some(link) => {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if response.clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(LINK), link));
            }
        }
        None if response.hovered() => ui.ctx().set_cursor_icon(egui::CursorIcon::Text),
        None => {}
    }
    egui::text_selection::LabelSelectionState::label_text_selection(ui, &response, at, galley, ink, Stroke::NONE);
}

/// Wrapped styled text: its height; selectable, a press on a link (a Markdown one or a bare address) opens it in a
/// portal (BUGS #385).
#[allow(clippy::too_many_arguments)]
/// Own (owner request 2026-12-14, BUGS #554): the width of the widest line when every block is a paragraph or a heading,
/// for the bubble to end with the words; None when anything else (a list, code, a table) fills the width.
pub fn fit(ui: &egui::Ui, blocks: &[Block], width: f32, z: f32, look: &Look) -> Option<f32> {
    let mut widest = 0.0f32;
    for block in blocks {
        let (spans, size) = match block {
            Block::Para(spans) => (spans.clone(), BODY),
            Block::Heading(level, spans) => (spans.iter().map(|s| Span { bold: true, ..s.clone() }).collect(), BODY * match level { 1 => 1.5, 2 => 1.3, 3 => 1.15, _ => 1.0 }),
            _ => return None,
        };
        widest = widest.max(galley(ui, &spans, width, size * z, z, look).0.size().x);
    }
    Some(widest)
}

fn text(ui: &egui::Ui, spans: &[Span], at: Pos2, width: f32, size: f32, z: f32, look: &Look, paint: bool, id: egui::Id) -> f32 {
    let (galley, links) = galley(ui, spans, width, size, z, look);
    let h = galley.size().y;
    if paint {
        selectable(ui, galley, at, look.ink, &links, id);
    }
    h
}

/// The spans laid out `width` wide, with the ranges of their links.
fn galley(ui: &egui::Ui, spans: &[Span], width: f32, size: f32, z: f32, look: &Look) -> (Arc<egui::Galley>, Vec<(std::ops::Range<usize>, String)>) {
    let mut job = LayoutJob::default();
    let mut links = vec![];
    for span in spans {
        if span.link.is_none() && !span.code && !addresses(&span.text).is_empty() {
            // A bare address inside the span: its pieces, the address styled as a link.
            let mut last = 0;
            let chars: Vec<char> = span.text.chars().collect();
            for (r, url) in addresses(&span.text) {
                job.append(&chars[last..r.start].iter().collect::<String>(), 0.0, format(span, size, z, look));
                let from = job.text.chars().count();
                job.append(&url, 0.0, format(&Span { link: Some(url.clone()), ..span.clone() }, size, z, look));
                links.push((from..job.text.chars().count(), url));
                last = r.end;
            }
            job.append(&chars[last..].iter().collect::<String>(), 0.0, format(span, size, z, look));
            continue;
        }
        let from = job.text.chars().count();
        job.append(&span.text, 0.0, format(span, size, z, look));
        if let Some(link) = &span.link {
            links.push((from..job.text.chars().count(), link.clone()));
        }
    }
    job.wrap.max_width = width.max(1.0);
    (ui.fonts_mut(|f| f.layout_job(job)), links)
}

/// A fenced block: a head with its language and a copy button, the lines in mono (a diff's in green and red).
#[allow(clippy::too_many_arguments)]
fn code(ui: &egui::Ui, lang: &str, text: &str, at: Pos2, width: f32, z: f32, look: &Look, paint: bool, tools: &mut Tools, id: egui::Id) -> f32 {
    let lines: Vec<&str> = text.split('\n').collect();
    let (head, line) = (26.0 * z, 16.1 * z);
    let h = head + 8.0 * z + lines.len() as f32 * line + 8.0 * z;
    if paint {
        let block = Rect::from_min_size(at, Vec2::new(width, h));
        let radius = CornerRadius::same((10.0 * z).round() as u8);
        ui.painter().rect_filled(block, radius, look.paper);
        ui.painter().rect_filled(Rect::from_min_size(block.min, Vec2::new(width, head)), CornerRadius { nw: radius.nw, ne: radius.ne, sw: 0, se: 0 }, look.head);
        ui.painter().rect_stroke(block, radius, Stroke::new(z, look.border), StrokeKind::Inside);
        let label = if lang.is_empty() { tools.code } else { lang };
        ui.painter().text(Pos2::new(block.left() + 10.0 * z, block.top() + head / 2.0), Align2::LEFT_CENTER, label, FontId::new(11.0 * z, sans(11.0, 400.0).family()), look.muted);
        let copy = Rect::from_min_size(Pos2::new(block.right() - 26.0 * z, block.top() + 5.0 * z), Vec2::splat(16.0 * z));
        (tools.copy)(ui, copy.min + Vec2::splat(2.5 * z), 11.0 * z, look.muted);
        if ui.interact(copy, id.with("copy"), Sense::click()).on_hover_text(tools.copy_code).clicked() {
            ui.ctx().copy_text(text.to_owned());
        }
        let diff = lang == "diff" || lang == "patch";
        let painter = ui.painter().with_clip_rect(block.shrink(z).intersect(ui.clip_rect()));
        for (n, l) in lines.iter().enumerate() {
            let color = match l.chars().next() {
                Some('+') if diff => look.success,
                Some('-') if diff => look.destructive,
                Some('@') if diff => look.accent,
                _ => look.ink,
            };
            let font = FontId::new(11.5 * z, mono(11.5).family());
            let mut job = LayoutJob::default();
            // Own (BUGS #172): a diff's lines in one colour each, other code coloured by kind of word.
            let parts = if diff { vec![(0..l.len(), Tok::Plain)] } else { tokens(lang, l) };
            for (range, kind) in parts {
                let ink = match kind {
                    Tok::Plain => color,
                    Tok::Keyword => look.accent,
                    Tok::String => look.success,
                    Tok::Comment => look.muted,
                    Tok::Number => look.series[2],
                };
                job.append(&l[range], 0.0, TextFormat { font_id: font.clone(), color: ink, ..Default::default() });
            }
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            painter.galley(Pos2::new(block.left() + 10.0 * z, block.top() + head + 8.0 * z + n as f32 * line), galley, color);
        }
    }
    h
}

/// A table: columns as wide as their text needs, narrowed in proportion when that is too wide; a shaded head.
#[allow(clippy::too_many_arguments)]
fn table(ui: &egui::Ui, head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], at: Pos2, width: f32, z: f32, look: &Look, paint: bool, id: egui::Id) -> f32 {
    let columns = head.len().max(rows.iter().map(Vec::len).max().unwrap_or(0));
    if columns == 0 {
        return 0.0;
    }
    let (px, py) = (8.0 * z, 5.0 * z);
    let size = 12.0 * z;
    let bold = |cell: &Vec<Span>| cell.iter().map(|s| Span { bold: true, ..s.clone() }).collect::<Vec<_>>();
    let all: Vec<Vec<Vec<Span>>> = std::iter::once(head.iter().map(bold).collect()).chain(rows.iter().cloned()).collect();
    let natural = |cell: &[Span]| {
        let mut job = LayoutJob::default();
        for s in cell {
            job.append(&s.text, 0.0, format(s, size, z, look));
        }
        ui.fonts_mut(|f| f.layout_job(job)).size().x
    };
    let mut widths = vec![0.0f32; columns];
    for row in &all {
        for (c, cell) in row.iter().enumerate().take(columns) {
            widths[c] = widths[c].max(natural(cell) + 2.0 * px).min(360.0 * z);
        }
    }
    let total: f32 = widths.iter().sum();
    if total > width {
        widths.iter_mut().for_each(|w| *w *= width / total);
    }
    let mut y = at.y;
    for (r, row) in all.iter().enumerate() {
        let h = (0..columns).map(|c| row.get(c).map_or(0.0, |cell| text(ui, cell, Pos2::ZERO, widths[c] - 2.0 * px, size, z, look, false, id))).fold(size * LINE, f32::max) + 2.0 * py;
        if paint {
            let line = Rect::from_min_size(Pos2::new(at.x, y), Vec2::new(widths.iter().sum(), h));
            if r == 0 {
                ui.painter().rect_filled(line, CornerRadius { nw: (6.0 * z) as u8, ne: (6.0 * z) as u8, sw: 0, se: 0 }, look.head);
            }
            ui.painter().hline(line.x_range(), line.bottom(), Stroke::new(z, look.border));
            let mut x = at.x;
            for (c, w) in widths.iter().enumerate() {
                if let Some(cell) = row.get(c) {
                    text(ui, cell, Pos2::new(x + px, y + py), w - 2.0 * px, size, z, look, true, id.with((r, c)));
                }
                x += w;
            }
        }
        y += h;
    }
    if paint {
        let all_rect = Rect::from_min_size(at, Vec2::new(widths.iter().sum(), y - at.y));
        ui.painter().rect_stroke(all_rect, 6.0 * z, Stroke::new(z, look.border), StrokeKind::Inside);
    }
    y - at.y
}

/// A small bar chart per number column, side by side, each on its own scale (a count beside a total stays readable):
/// its name and largest value above, a bar per row, the first column's names under them.
#[allow(clippy::too_many_arguments)]
fn chart(ui: &egui::Ui, head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], columns: &[usize], at: Pos2, width: f32, z: f32, look: &Look, paint: bool) -> f32 {
    let (title, plot, labels) = (18.0 * z, 90.0 * z, 16.0 * z);
    let h = title + plot + labels;
    if !paint {
        return h;
    }
    let text = |cell: Option<&Vec<Span>>| cell.map(|c| c.iter().map(|s| s.text.as_str()).collect::<String>()).unwrap_or_default();
    let gap = 16.0 * z;
    let each = ((width - gap * (columns.len() - 1) as f32) / columns.len() as f32).min(80.0 * z * rows.len() as f32).min(320.0 * z);
    let font = FontId::new(10.0 * z, sans(10.0, 400.0).family());
    for (i, &c) in columns.iter().enumerate() {
        let left = at.x + i as f32 * (each + gap);
        let color = look.series[i % look.series.len()];
        let values: Vec<f64> = rows.iter().map(|r| number(&text(r.get(c))).unwrap_or(0.0)).collect();
        let max = values.iter().fold(0.0f64, |m, v| m.max(*v)).max(f64::MIN_POSITIVE);
        let name = crate::draw::galley(ui, &text(head.get(c)), sans(11.0 * z, 600.0), look.ink, Some(each * 0.7));
        ui.painter().galley(Pos2::new(left, at.y), name, look.ink);
        ui.painter().text(Pos2::new(left + each, at.y + 2.0 * z), Align2::RIGHT_TOP, format!("{}", (max * 100.0).round() / 100.0), font.clone(), look.muted);
        let base = at.y + title + plot;
        ui.painter().hline(left..=left + each, base, Stroke::new(z, look.border));
        let slot = each / rows.len() as f32;
        let bar = (slot * 0.6).min(36.0 * z);
        for (r, v) in values.iter().enumerate() {
            let x = left + r as f32 * slot + (slot - bar) / 2.0;
            let top = base - (plot - 6.0 * z) * (v.max(0.0) / max) as f32;
            ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bar, base)), CornerRadius { nw: (3.0 * z) as u8, ne: (3.0 * z) as u8, sw: 0, se: 0 }, color);
            let label = crate::draw::galley(ui, &text(rows[r].first()), sans(10.0 * z, 400.0), look.muted, Some(slot - 2.0 * z));
            let w = label.size().x;
            ui.painter().galley(Pos2::new(left + r as f32 * slot + (slot - w) / 2.0, base + 3.0 * z), label, look.muted);
        }
    }
    h
}

thread_local! {
    /// Diagrams and pictures as textures, made once: their key, the texture and its size in points (None: not drawable).
    static TEXTURES: RefCell<HashMap<String, Option<(TextureHandle, Vec2)>>> = RefCell::default();
}

/// A Mermaid diagram in the theme's light or dark colours, as a texture and its size in points.
fn diagram(ui: &egui::Ui, source: &str, look: &Look) -> Option<(TextureHandle, Vec2)> {
    let key = format!("mermaid {} {}", look.dark, ork_core::sha256_hex(source.as_bytes()));
    TEXTURES.with_borrow_mut(|cache| {
        cache.entry(key.clone()).or_insert_with(|| {
            let mut theme = if look.dark { mermaid_rs_renderer::Theme::dark() } else { mermaid_rs_renderer::Theme::modern() };
            theme.font_family = "Geist".into();
            theme.background = "transparent".into();
            let options = mermaid_rs_renderer::RenderOptions { theme, ..Default::default() };
            let svg = std::panic::catch_unwind(|| mermaid_rs_renderer::render_with_options(source, options)).ok()?.ok()?;
            let pixmap = crate::cards::board::raster_on(&svg, 2.0, 2048, None).ok()?;
            let size = Vec2::new(pixmap.width() as f32 / 2.0, pixmap.height() as f32 / 2.0);
            let image = egui::ColorImage::from_rgba_premultiplied([pixmap.width() as usize, pixmap.height() as usize], pixmap.data());
            Some((ui.ctx().load_texture(key, image, egui::TextureOptions::LINEAR), size))
        }).clone()
    })
}

/// Own (BUGS #172): a formula alone drawn as math in the message's ink (latex-rust: STIX Two Math outlines in SVG), as a
/// texture and its size in points; None when latex-rust cannot read it.
fn formula(ui: &egui::Ui, source: &str, look: &Look) -> Option<(TextureHandle, Vec2)> {
    let key = format!("math {:?} {}", look.ink, ork_core::sha256_hex(source.as_bytes()));
    TEXTURES.with_borrow_mut(|cache| {
        cache.entry(key.clone()).or_insert_with(|| {
            static FONT: std::sync::OnceLock<Option<latex_rust::MathFont>> = std::sync::OnceLock::new();
            let font = FONT.get_or_init(|| latex_rust::MathFont::stix_two_math().ok()).as_ref()?;
            let [r, g, b, _] = look.ink.to_srgba_unmultiplied();
            let mut options = latex_rust::SvgOptions::new();
            (options.font_size_pt, options.color, options.display) = (latex_rust::Dim::from_i64(13), latex_rust::Color::rgb(r, g, b), true);
            let svg = std::panic::catch_unwind(|| latex_rust::latex_to_svg(source, font, &options)).ok()?.ok()?;
            let pixmap = crate::cards::board::raster_on(&svg, 2.0, 2048, None).ok()?;
            let size = Vec2::new(pixmap.width() as f32 / 2.0, pixmap.height() as f32 / 2.0);
            let image = egui::ColorImage::from_rgba_premultiplied([pixmap.width() as usize, pixmap.height() as usize], pixmap.data());
            Some((ui.ctx().load_texture(key, image, egui::TextureOptions::LINEAR), size))
        }).clone()
    })
}

/// Own (BUGS #172): what a word of code is, for its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tok {
    Plain,
    Keyword,
    String,
    Comment,
    Number,
}

const KEYWORDS: &[&str] = &[
    "fn", "let", "mut", "pub", "use", "mod", "struct", "enum", "impl", "trait", "match", "if", "else", "for", "while", "loop", "return", "break",
    "continue", "const", "static", "async", "await", "def", "class", "import", "from", "as", "in", "is", "not", "and", "or", "with", "try",
    "except", "finally", "raise", "lambda", "yield", "pass", "None", "True", "False", "self", "Self", "var", "function", "new", "this", "typeof",
    "instanceof", "export", "default", "extends", "interface", "type", "public", "private", "protected", "void", "null", "undefined", "true",
    "false", "package", "func", "go", "defer", "select", "chan", "map", "range", "switch", "case", "where", "unsafe", "crate", "super", "dyn",
    "ref", "move", "elif", "then", "fi", "do", "done", "esac", "local", "echo", "catch", "throw", "throws", "final", "abstract", "readonly",
    "SELECT", "FROM", "WHERE", "INSERT", "INTO", "UPDATE", "DELETE", "JOIN", "ON", "GROUP", "BY", "ORDER", "CREATE", "TABLE", "VALUES", "AND", "OR", "NOT",
];

/// The kinds of a line of code: keywords, strings, comments and numbers, the rest plain; byte ranges in order.
pub fn tokens(lang: &str, line: &str) -> Vec<(std::ops::Range<usize>, Tok)> {
    let comments: &[&str] = match lang {
        "py" | "python" | "sh" | "bash" | "zsh" | "shell" | "ruby" | "rb" | "yaml" | "yml" | "toml" | "ps1" | "powershell" | "r" | "dockerfile" | "make" => &["#"],
        "sql" | "lua" | "haskell" | "hs" => &["--"],
        "rust" | "rs" | "js" | "javascript" | "ts" | "typescript" | "tsx" | "jsx" | "c" | "cpp" | "c++" | "h" | "java" | "go" | "cs" | "csharp" | "kotlin" | "swift" | "scala" | "dart" | "json" | "jsonc" => &["//"],
        _ => &["//", "#"],
    };
    let bytes = line.as_bytes();
    let (mut out, mut i, mut plain) = (vec![], 0, 0);
    let emit = |out: &mut Vec<(std::ops::Range<usize>, Tok)>, plain: &mut usize, from: usize, to: usize, kind: Tok| {
        if *plain < from {
            out.push((*plain..from, Tok::Plain));
        }
        out.push((from..to, kind));
        *plain = to;
    };
    while i < bytes.len() {
        let c = bytes[i];
        if comments.iter().any(|m| line[i..].starts_with(m)) {
            emit(&mut out, &mut plain, i, line.len(), Tok::Comment);
            return out;
        }
        if c == b'"' || c == b'`' || (c == b'\'' && !(lang.starts_with("rs") || lang == "rust") ) || (c == b'\'' && (bytes.get(i + 2) == Some(&b'\'') || bytes.get(i + 1) == Some(&b'\\'))) {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] != c {
                j += if bytes[j] == b'\\' { 2 } else { 1 };
            }
            let end = (j + 1).min(bytes.len());
            emit(&mut out, &mut plain, i, end, Tok::String);
            i = end;
            continue;
        }
        let word_before = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if c.is_ascii_digit() && !word_before {
            let mut j = i;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'.' || bytes[j] == b'_') {
                j += 1;
            }
            emit(&mut out, &mut plain, i, j, Tok::Number);
            i = j;
            continue;
        }
        if (c.is_ascii_alphabetic() || c == b'_') && !word_before {
            let mut j = i;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            if KEYWORDS.contains(&&line[i..j]) {
                emit(&mut out, &mut plain, i, j, Tok::Keyword);
            }
            i = j;
            continue;
        }
        i += line[i..].chars().next().map_or(1, char::len_utf8);
    }
    if plain < line.len() {
        out.push((plain..line.len(), Tok::Plain));
    }
    out
}

/// A picture file as a texture (at most 720 pixels wide) and its size in points.
fn picture(ui: &egui::Ui, path: &str) -> Option<(TextureHandle, Vec2)> {
    let key = format!("picture {path}");
    TEXTURES.with_borrow_mut(|cache| {
        cache.entry(key.clone()).or_insert_with(|| {
            let image = image::open(path).ok()?.thumbnail(720, 720).to_rgba8();
            let (w, h) = image.dimensions();
            let size = Vec2::new(w as f32, h as f32);
            Some((ui.ctx().load_texture(key, egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &image), egui::TextureOptions::LINEAR), size / 1.5))
        }).clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Span {
        Span { text: text.into(), ..Default::default() }
    }

    // BUGS #169: what Claude Code and Codex write, read as blocks.
    #[test]
    fn markdown_is_read_as_blocks() {
        let blocks = parse("# Title\n\nSome **bold** and `code` and [a link](https://x.y).\n\n- [x] done\n- [ ] todo\n\n1. one\n2. two\n\n> said\n\n---\n\n```rust\nfn a() {}\n```\n\n| Name | Total |\n| --- | --- |\n| a | 1 |\n| b | 2,5 |\n");
        assert_eq!(blocks[0], Block::Heading(1, vec![plain("Title")]));
        let Block::Para(spans) = &blocks[1] else { panic!("{:?}", blocks[1]) };
        assert!(spans.iter().any(|s| s.bold && s.text == "bold"));
        assert!(spans.iter().any(|s| s.code && s.text == "code"));
        assert!(spans.iter().any(|s| s.link.as_deref() == Some("https://x.y") && s.text == "a link"));
        let Block::List { start: None, items } = &blocks[2] else { panic!("{:?}", blocks[2]) };
        assert_eq!((items[0].task, items[1].task), (Some(true), Some(false)));
        assert_eq!(items[0].blocks, vec![Block::Para(vec![plain("done")])]);
        assert!(matches!(&blocks[3], Block::List { start: Some(1), items } if items.len() == 2));
        assert_eq!(blocks[4], Block::Quote(vec![Block::Para(vec![plain("said")])]));
        assert_eq!(blocks[5], Block::Rule);
        assert_eq!(blocks[6], Block::Code { lang: "rust".into(), text: "fn a() {}".into() });
        let Block::Table { head, rows } = &blocks[7] else { panic!("{:?}", blocks[7]) };
        assert_eq!((head.len(), rows.len()), (2, 2));
        assert_eq!(chart_columns(head, rows), vec![1], "a column of numbers is charted");
    }

    #[test]
    fn pictures_and_plain_text() {
        assert_eq!(parse("![shot](C:/a/b.png)"), vec![Block::Image("C:/a/b.png".into())]);
        assert_eq!(parse("C:\\Users\\a\\shot.PNG"), vec![Block::Image("C:\\Users\\a\\shot.PNG".into())]);
        assert!(is_plain("just a sentence."));
        assert!(!is_plain("a **bold** one"));
        assert!(!is_plain("one\n\ntwo"));
    }

    #[test]
    fn numbers_in_cells() {
        assert_eq!(number("1.234,5"), Some(1234.5));
        assert_eq!(number("1,234.5"), Some(1234.5));
        assert_eq!(number("2,5"), Some(2.5));
        assert_eq!(number("12%"), Some(12.0));
        assert_eq!(number("R$ 30"), Some(30.0));
        assert_eq!(number("-3"), Some(-3.0));
        assert_eq!(number("abc"), None);
        assert_eq!(number(""), None);
    }

    // BUGS #172: HTML the agents write is drawn as what it means.
    #[test]
    fn html_is_read_as_styles() {
        let blocks = parse("Press <kbd>Ctrl</kbd>+<b>S</b><br>then <a href=\"https://x.y\">go</a> &amp; <i>wait</i>");
        let Block::Para(spans) = &blocks[0] else { panic!("{blocks:?}") };
        assert!(spans.iter().any(|s| s.code && s.text == "Ctrl"));
        assert!(spans.iter().any(|s| s.bold && s.text == "S"));
        assert!(spans.iter().any(|s| s.text.contains('\n')));
        assert!(spans.iter().any(|s| s.link.as_deref() == Some("https://x.y") && s.text == "go"));
        assert!(spans.iter().any(|s| s.italic && s.text == "wait"));
        assert!(spans.iter().all(|s| !s.text.contains('<') && !s.text.contains("&amp;")));
        let blocks = parse("<details>\n<summary>More</summary>\n\nHidden text\n</details>");
        let text: String = blocks.iter().map(|b| format!("{b:?}")).collect();
        assert!(text.contains("More") && text.contains("Hidden text") && !text.contains("<summary>"), "{text}");
    }

    // BUGS #172: math: a formula alone is drawn as math ($$ … $$ or \[ … \]); one in a sentence reads as text with its
    // symbols ($ … $ or \( … \)).
    #[test]
    fn math_is_read() {
        assert_eq!(parse("$$\\frac{a}{b}$$"), vec![Block::Math("\\frac{a}{b}".into())]);
        assert_eq!(parse("\\[\nx^2\n\\]"), vec![Block::Math("x^2".into())]);
        let Block::Para(spans) = &parse("so $\\alpha + \\beta$ holds")[0] else { panic!() };
        assert!(spans.iter().any(|s| s.italic && s.text.contains('α') && s.text.contains('β')), "{spans:?}");
        let Block::Para(spans) = &parse("and \\(\\pi r^2\\) too")[0] else { panic!() };
        assert!(spans.iter().any(|s| s.text.contains('π') && s.text.contains('²')), "{spans:?}");
        let font = latex_rust::MathFont::stix_two_math().unwrap();
        assert!(latex_rust::latex_to_svg("\\frac{1}{2}", &font, &latex_rust::SvgOptions::new()).unwrap().contains("<path"));
    }

    // BUGS #172: code in colour: keywords, strings, comments, numbers.
    #[test]
    fn code_is_coloured_by_its_kind() {
        let kinds = |line: &str, lang: &str| tokens(lang, line).into_iter().map(|(r, k)| (line[r].to_owned(), k)).filter(|(_, k)| *k != Tok::Plain).collect::<Vec<_>>();
        assert_eq!(kinds("let x = \"hi\"; // note", "rust"), vec![("let".into(), Tok::Keyword), ("\"hi\"".into(), Tok::String), ("// note".into(), Tok::Comment)]);
        assert_eq!(kinds("def f(): return 42  # done", "python"), vec![("def".into(), Tok::Keyword), ("return".into(), Tok::Keyword), ("42".into(), Tok::Number), ("# done".into(), Tok::Comment)]);
        assert_eq!(kinds("const a = 'b' // c", "js"), vec![("const".into(), Tok::Keyword), ("'b'".into(), Tok::String), ("// c".into(), Tok::Comment)]);
        assert!(kinds("plain words here", "").is_empty());
    }

    #[test]
    fn a_mermaid_diagram_becomes_svg() {
        let svg = mermaid_rs_renderer::render("flowchart LR\n  A[Start] --> B[End]").unwrap();
        assert!(svg.contains("<svg"));
    }

    // BUGS #385: bare addresses in the chat become links, the sentence's punctuation left out.
    #[test]
    fn bare_addresses_are_links() {
        let found = super::addresses("veja https://x.com/a?b=1. e (http://y.dev) ou https://");
        assert_eq!(found.iter().map(|(_, u)| u.as_str()).collect::<Vec<_>>(), ["https://x.com/a?b=1", "http://y.dev"]);
        assert_eq!(found[0].0, 5..24);
        assert!(super::addresses("semhttps://x.com").is_empty());
    }
}
