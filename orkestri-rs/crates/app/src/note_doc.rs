//! Own (owner request 2026-12-22, BUGS #629: "muda a nota pra ficar igual do anytype", "segunda opção, não precisa ser a
//! mais fácil"): the text of a note as blocks (a title, texts, lists, tasks, a quote…), each with its words and the marks
//! over them, so what is edited never holds a `**` or a `#`. note_view.rs draws it and hears the keyboard.
//!
//! The file stays Markdown, one line a block (a fence and a table take theirs), so agents, the phone and the coop read and
//! write it as before. A block nobody changed is written back as it was read. What Markdown has no words for:
//! a foldable block is a list item that opens with `▸` (closed) or `▾` (open), a callout a quote that opens with 💡, a line
//! break inside a block is `<br>`, a colour `<span style="color:#rrggbb">`, an underline `<u>`.
//! Positions are characters, never bytes. Design: docs/superpowers/specs/2026-12-22-note-blocks-design.md.
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag as Md, TagEnd};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[derive(Clone, PartialEq, Debug, Hash)]
pub enum Kind {
    Text,
    /// 1 to 6.
    Head(u8),
    Bullet,
    /// The number it starts at when it is the first of its run.
    Number(u32),
    Task(bool),
    /// Whether its children show.
    Toggle(bool),
    Quote,
    Callout,
    /// Its text is the code, with its line breaks; the language of its fence.
    Code(String),
    Rule,
    /// Its text is the Markdown line of the picture.
    Picture,
    /// Its text is the Markdown of the table. ponytail: drawn as a table, edited as its Markdown; cells of their own when asked.
    Table,
}

impl Kind {
    /// What holds other blocks under it.
    pub fn holds(&self) -> bool {
        matches!(self, Kind::Bullet | Kind::Number(_) | Kind::Task(_) | Kind::Toggle(_))
    }
    /// No text of its own to put the caret in.
    pub fn whole(&self) -> bool {
        matches!(self, Kind::Rule | Kind::Picture)
    }
    /// Text without marks, its line breaks its own.
    pub fn raw(&self) -> bool {
        matches!(self, Kind::Code(_) | Kind::Table)
    }
    fn plain(&self) -> bool {
        !self.whole() && !self.raw()
    }
}

/// What is said of some words. The order is the one they nest in, the first outside.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Tag {
    Link(String),
    Ink(String),
    Back(String),
    Under,
    Strike,
    Bold,
    Italic,
    Code,
}

impl Tag {
    /// The same mark, whatever its colour or address.
    pub fn like(&self, other: &Tag) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

#[derive(Clone, PartialEq, Debug, Hash)]
pub struct Mark {
    pub from: usize,
    pub to: usize,
    pub tag: Tag,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub id: u64,
    pub kind: Kind,
    pub depth: usize,
    pub text: String,
    pub marks: Vec<Mark>,
    /// Its Markdown as read and the depth it had, while nothing in it changed.
    source: Option<(String, usize)>,
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Relaxed)
}

fn byte(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(b, _)| b)
}

/// The marks of one tag that touch become one; the empty ones go.
fn settled(mut marks: Vec<Mark>) -> Vec<Mark> {
    marks.retain(|m| m.to > m.from);
    marks.sort_by(|a, b| a.tag.cmp(&b.tag).then(a.from.cmp(&b.from)));
    let mut out: Vec<Mark> = vec![];
    for m in marks {
        match out.last_mut() {
            Some(l) if l.tag == m.tag && m.from <= l.to => l.to = l.to.max(m.to),
            _ => out.push(m),
        }
    }
    out
}

impl Block {
    pub fn new(kind: Kind, depth: usize, text: impl Into<String>) -> Self {
        Block { id: next_id(), kind, depth, text: text.into(), marks: vec![], source: None }
    }
    /// How many places the caret has after the first.
    pub fn len(&self) -> usize {
        if self.kind.whole() { 0 } else { self.text.chars().count() }
    }
    fn touch(&mut self) {
        self.source = None;
    }
    /// Chars `a..b` become `with`, wearing `tags`.
    fn splice(&mut self, a: usize, b: usize, with: &str, tags: &[Tag]) {
        self.touch();
        let (x, y) = (byte(&self.text, a), byte(&self.text, b));
        self.text.replace_range(x..y, with);
        let n = with.chars().count();
        for m in &mut self.marks {
            let cut = |p: usize| if p <= a { p } else if p >= b { p - (b - a) } else { a };
            (m.from, m.to) = (cut(m.from), cut(m.to));
            if m.from >= a {
                m.from += n;
                m.to += n;
            } else if m.to > a {
                m.to += n;
            }
        }
        self.marks.retain(|m| m.to > m.from);
        if n > 0 && self.kind.plain() {
            for v in [Tag::Link(String::new()), Tag::Ink(String::new()), Tag::Back(String::new()), Tag::Under, Tag::Strike, Tag::Bold, Tag::Italic, Tag::Code] {
                self.unmark(a..a + n, &v);
            }
            self.marks.extend(tags.iter().map(|t| Mark { from: a, to: a + n, tag: t.clone() }));
        }
        self.marks = settled(std::mem::take(&mut self.marks));
    }
    fn unmark(&mut self, r: Range<usize>, tag: &Tag) {
        self.touch();
        let mut out = vec![];
        for m in self.marks.drain(..) {
            if !m.tag.like(tag) || m.to <= r.start || m.from >= r.end {
                out.push(m);
                continue;
            }
            out.push(Mark { to: r.start.max(m.from), ..m.clone() });
            out.push(Mark { from: r.end.min(m.to), ..m });
        }
        self.marks = settled(out);
    }
    fn mark(&mut self, r: Range<usize>, tag: Tag) {
        self.unmark(r.clone(), &tag);
        self.marks.push(Mark { from: r.start, to: r.end, tag });
        self.marks = settled(std::mem::take(&mut self.marks));
    }
    /// What the words after place `at` wear when they are typed there: what is before it goes on, but a link and a code
    /// end where they end.
    fn tags_at(&self, at: usize) -> Vec<Tag> {
        self.marks.iter().filter(|m| m.from < at && (at < m.to || at == m.to && !matches!(m.tag, Tag::Link(_) | Tag::Code))).map(|m| m.tag.clone()).collect()
    }
    /// Its chars `a..b` alone.
    fn part(&self, a: usize, b: usize) -> Block {
        let mut out = Block { id: next_id(), ..self.clone() };
        if self.kind.whole() || a == 0 && b == self.len() {
            return out;
        }
        out.touch();
        out.text = self.text[byte(&self.text, a)..byte(&self.text, b)].to_owned();
        out.marks = settled(self.marks.iter().map(|m| Mark { from: m.from.clamp(a, b) - a, to: m.to.clamp(a, b) - a, tag: m.tag.clone() }).collect());
        out
    }
    fn append(&mut self, other: &Block) {
        self.touch();
        let n = self.len();
        self.text.push_str(&other.text);
        self.marks.extend(other.marks.iter().map(|m| Mark { from: m.from + n, to: m.to + n, tag: m.tag.clone() }));
        self.marks = settled(std::mem::take(&mut self.marks));
    }
}

// ---- Markdown to blocks --------------------------------------------------------------------------------------------

/// The value of `name` in a `style="…"` of the tag `html`.
fn styled(html: &str, name: &str) -> Option<String> {
    let style = html.split_once("style=\"")?.1.split_once('"')?.0;
    style.split(';').filter_map(|p| p.split_once(':')).find(|(k, _)| k.trim() == name).map(|(_, v)| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// The words of one line and what is said of them.
pub fn inline(src: &str) -> (String, Vec<Mark>) {
    if src.is_empty() {
        return Default::default();
    }
    inline_with(src, true).or_else(|| inline_with(src, false)).unwrap_or_else(|| (src.to_owned(), vec![]))
}

/// None when a tag of HTML it knows is opened and never closed: read again with the HTML as words.
fn inline_with(src: &str, html: bool) -> Option<(String, Vec<Mark>)> {
    // A no-break space at each end: Markdown takes it for a space beside a mark and never for the start of a block, and
    // the spaces of the line's end are kept.
    let padded = format!("\u{a0}{src}\u{a0}");
    let mut text = String::new();
    let mut n = 0;
    let mut marks: Vec<Mark> = vec![];
    let mut open: Vec<(usize, Tag)> = vec![];
    let mut tags: Vec<(String, usize, Vec<Tag>)> = vec![];
    let mut skip = 0;
    let mut put = |text: &mut String, n: &mut usize, s: &str| {
        text.push_str(s);
        *n += s.chars().count();
    };
    for (event, at) in Parser::new_ext(&padded, Options::ENABLE_STRIKETHROUGH).into_offset_iter() {
        if skip > 0 {
            match event {
                Event::Start(_) => skip += 1,
                Event::End(_) => skip -= 1,
                _ => {}
            }
            continue;
        }
        match event {
            Event::Text(s) => put(&mut text, &mut n, &s),
            Event::Code(s) => {
                let from = n;
                put(&mut text, &mut n, &s);
                marks.push(Mark { from, to: n, tag: Tag::Code });
            }
            Event::Start(Md::Strong) => open.push((n, Tag::Bold)),
            Event::Start(Md::Emphasis) => open.push((n, Tag::Italic)),
            Event::Start(Md::Strikethrough) => open.push((n, Tag::Strike)),
            Event::Start(Md::Link { dest_url, link_type, .. }) => {
                let url = if link_type == LinkType::Email { format!("mailto:{dest_url}") } else { dest_url.to_string() };
                open.push((n, Tag::Link(url)));
            }
            // A picture among words stays its Markdown.
            Event::Start(Md::Image { .. }) => {
                put(&mut text, &mut n, &padded[at]);
                skip = 1;
            }
            Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link) => {
                let (from, tag) = open.pop()?;
                marks.push(Mark { from, to: n, tag });
            }
            Event::InlineHtml(s) if html => {
                let name: String = s.trim_start_matches(['<', '/']).chars().take_while(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
                if name == "br" {
                    put(&mut text, &mut n, "\n");
                } else if s.starts_with("</") {
                    match tags.iter().rposition(|t| t.0 == name) {
                        Some(i) => {
                            let (_, from, all) = tags.remove(i);
                            marks.extend(all.into_iter().map(|tag| Mark { from, to: n, tag }));
                        }
                        None => put(&mut text, &mut n, &s),
                    }
                } else {
                    let all = match name.as_str() {
                        "b" | "strong" => vec![Tag::Bold],
                        "i" | "em" => vec![Tag::Italic],
                        "s" | "del" => vec![Tag::Strike],
                        "u" => vec![Tag::Under],
                        "code" => vec![Tag::Code],
                        "span" => styled(&s, "color").map(Tag::Ink).into_iter().chain(styled(&s, "background-color").map(Tag::Back)).collect(),
                        _ => vec![],
                    };
                    if all.is_empty() { put(&mut text, &mut n, &s) } else { tags.push((name, n, all)) }
                }
            }
            Event::InlineHtml(s) => put(&mut text, &mut n, &s),
            _ => {}
        }
    }
    if !tags.is_empty() {
        return None;
    }
    // Without the two spaces put around it.
    let text = text.strip_prefix('\u{a0}')?.strip_suffix('\u{a0}')?.to_owned();
    let n = n - 2;
    let marks = marks.into_iter().map(|m| Mark { from: m.from.saturating_sub(1).min(n), to: m.to.saturating_sub(1).min(n), tag: m.tag }).collect();
    Some((text, settled(marks)))
}

fn rule(body: &str) -> bool {
    let c = body.chars().next().unwrap_or(' ');
    "-*_".contains(c) && body.chars().all(|x| x == c || x == ' ') && body.chars().filter(|x| *x == c).count() >= 3
}

fn picture(body: &str) -> bool {
    let t = body.trim_end();
    t.starts_with("![") && t.ends_with(')') && t.matches("](").count() == 1 && !t[..t.len() - 1].contains(')') || t.starts_with("![") && t.ends_with(">)") && t.matches("](<").count() == 1 && t.matches("](").count() == 1
}

/// The fence a line opens: its mark, how many, and the language.
fn fence(body: &str) -> Option<(char, usize, String)> {
    let c = body.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = body.chars().take_while(|x| *x == c).count();
    let info = body[n..].trim();
    (n >= 3 && !(c == '`' && info.contains('`'))).then(|| (c, n, info.to_owned()))
}

fn pipes(line: &str) -> bool {
    let mut before = ' ';
    line.chars().any(|c| { let hit = c == '|' && before != '\\'; before = c; hit })
}

/// The line under a table's head: `|---|:--:|`.
fn delimiter(line: &str) -> bool {
    line.contains('-') && line.contains('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// What the start of a line says it is, and where its words begin (bytes).
fn start(body: &str) -> (Kind, usize) {
    let hashes = body.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && matches!(body.as_bytes().get(hashes), None | Some(b' ' | b'\t')) {
        return (Kind::Head(hashes as u8), (hashes + 1).min(body.len()));
    }
    if rule(body) {
        return (Kind::Rule, body.len());
    }
    if picture(body) {
        return (Kind::Picture, 0);
    }
    if let Some(rest) = body.strip_prefix('>') {
        let rest = rest.strip_prefix(' ').unwrap_or(rest);
        if let Some(words) = rest.strip_prefix('💡') {
            let words = words.strip_prefix('\u{fe0f}').unwrap_or(words);
            return (Kind::Callout, body.len() - words.strip_prefix(' ').unwrap_or(words).len());
        }
        return (Kind::Quote, body.len() - rest.len());
    }
    let task = |rest: &str| {
        let on = match rest.get(..3)? { "[ ]" => false, "[x]" | "[X]" => true, _ => return None };
        match rest.as_bytes().get(3) { None => Some((on, 3)), Some(b' ') => Some((on, 4)), _ => None }
    };
    if let Some(rest) = body.strip_prefix(['-', '*', '+']).and_then(|r| r.strip_prefix(' ')) {
        if let Some((on, n)) = task(rest) {
            return (Kind::Task(on), 2 + n);
        }
        for (sign, shown) in [('▸', false), ('▾', true)] {
            if let Some(words) = rest.strip_prefix(sign).filter(|w| w.is_empty() || w.starts_with(' ')) {
                return (Kind::Toggle(shown), body.len() - words.strip_prefix(' ').unwrap_or(words).len());
            }
        }
        return (Kind::Bullet, 2);
    }
    if let Some((on, n)) = task(body) {
        return (Kind::Task(on), n);
    }
    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits) && matches!(body.as_bytes().get(digits), Some(b'.' | b')')) && body.as_bytes().get(digits + 1) == Some(&b' ') {
        return (Kind::Number(body[..digits].parse().unwrap_or(1)), digits + 2);
    }
    (Kind::Text, 0)
}

/// The spaces a line opens with (a tab is four).
fn indent(line: &str) -> usize {
    line.chars().take_while(|c| matches!(c, ' ' | '\t')).map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

fn blocks_of(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<Block> = vec![];
    let mut under: Vec<usize> = vec![]; // the indents of the items a line may belong to
    let mut i = 0;
    while i < lines.len() {
        let (first, line) = (i, lines[i]);
        i += 1;
        let (w, body) = (indent(line), line.trim_start_matches([' ', '\t']));
        if body.is_empty() {
            out.push(Block { source: Some((line.to_owned(), 0)), ..Block::new(Kind::Text, 0, "") });
            continue;
        }
        while under.last().is_some_and(|u| w < u + 2) {
            under.pop();
        }
        let depth = under.len();
        let mut block = if let Some((c, n, lang)) = fence(body) {
            let mut code = vec![];
            while i < lines.len() {
                let l = lines[i];
                i += 1;
                let t = l.trim();
                if t.len() >= n && t.chars().all(|x| x == c) {
                    break;
                }
                code.push(&l[l.bytes().take(w).take_while(|b| matches!(b, b' ' | b'\t')).count()..]);
            }
            Block::new(Kind::Code(lang), depth, code.join("\n"))
        } else if pipes(line) && lines.get(i).is_some_and(|l| delimiter(l)) {
            while i < lines.len() && pipes(lines[i]) {
                i += 1;
            }
            Block::new(Kind::Table, depth, lines[first..i].iter().map(|l| l.trim_start_matches([' ', '\t'])).collect::<Vec<_>>().join("\n"))
        } else {
            let (kind, at) = start(body);
            let mut words = &body[at..];
            if let Kind::Head(_) = kind {
                // A closing run of # after a space.
                let kept = words.trim_end().trim_end_matches('#');
                if kept.len() < words.trim_end().len() && (kept.is_empty() || kept.ends_with(' ')) {
                    words = kept.trim_end();
                }
            }
            let mut block = Block::new(kind, depth, "");
            match block.kind {
                Kind::Rule => {}
                Kind::Picture => block.text = body.trim_end().to_owned(),
                // Not under an item, its spaces are its own.
                Kind::Text if depth == 0 => (block.text, block.marks) = inline(line),
                _ => (block.text, block.marks) = inline(words),
            }
            block
        };
        block.source = Some((lines[first..i].join("\n"), depth));
        if block.kind.holds() {
            under.push(w);
        }
        out.push(block);
    }
    out
}

// ---- blocks to Markdown --------------------------------------------------------------------------------------------

fn write_marked(text: &str, marks: &[Mark], escape: bool, html: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut cuts: Vec<usize> = marks.iter().flat_map(|m| [m.from, m.to]).chain([0, chars.len()]).collect();
    cuts.sort();
    cuts.dedup();
    let sign = |t: &Tag, close: bool| -> String {
        let named = |name: &str| format!("<{}{name}>", if close { "/" } else { "" });
        match t {
            Tag::Link(_) if !close => "[".into(),
            Tag::Link(url) if url.contains([' ', '(', ')', '<', '>']) => format!("](<{}>)", url.replace('<', "%3C").replace('>', "%3E")),
            Tag::Link(url) => format!("]({url})"),
            Tag::Ink(_) | Tag::Back(_) if close => "</span>".into(),
            Tag::Ink(c) => format!("<span style=\"color:{c}\">"),
            Tag::Back(c) => format!("<span style=\"background-color:{c}\">"),
            Tag::Under => named("u"),
            Tag::Strike => if html { named("s") } else { "~~".into() },
            Tag::Bold => if html { named("b") } else { "**".into() },
            Tag::Italic => if html { named("i") } else { "*".into() },
            Tag::Code => if html { named("code") } else { String::new() },
        }
    };
    let mut out = String::new();
    let mut open: Vec<&Tag> = vec![];
    for w in cuts.windows(2) {
        let mut tags: Vec<&Tag> = marks.iter().filter(|m| m.from <= w[0] && m.to >= w[1]).map(|m| &m.tag).collect();
        tags.sort();
        let kept = open.iter().zip(&tags).take_while(|(a, b)| a == b).count();
        for t in open.drain(kept..).rev() {
            out += &sign(t, true);
        }
        for t in &tags[kept..] {
            out += &sign(t, false);
        }
        let words: String = chars[w[0]..w[1]].iter().collect();
        if tags.contains(&&Tag::Code) && !html {
            let run = words.split(|c| c != '`').map(str::len).max().unwrap_or(0);
            let ticks = "`".repeat(run + 1);
            let pad = if words.starts_with('`') || words.ends_with('`') || words.starts_with(' ') && words.ends_with(' ') && !words.trim().is_empty() { " " } else { "" };
            out += &format!("{ticks}{pad}{words}{pad}{ticks}");
        } else {
            for c in words.chars() {
                match c {
                    '\n' => out += "<br>",
                    '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '&' | '~' if escape => out.extend(['\\', c]),
                    _ => out.push(c),
                }
            }
        }
        open = tags;
    }
    for t in open.iter().rev() {
        out += &sign(t, true);
    }
    out
}

/// Words and marks as Markdown: as little of it as reads back the same (no escapes; escapes; escapes and HTML tags).
fn write_inline(text: &str, marks: &[Mark]) -> String {
    // `** a**` is no bold: the spaces at the ends of a mark stay outside it.
    let chars: Vec<char> = text.chars().collect();
    let tight = settled(marks.iter().map(|m| {
        let mut m = m.clone();
        if matches!(m.tag, Tag::Bold | Tag::Italic | Tag::Strike) {
            while m.from < m.to && chars[m.from].is_whitespace() { m.from += 1 }
            while m.to > m.from && chars[m.to - 1].is_whitespace() { m.to -= 1 }
        }
        m
    }).collect());
    for escape in [false, true] {
        let out = write_marked(text, &tight, escape, false);
        if inline(&out) == (text.to_owned(), tight.clone()) {
            return out;
        }
    }
    write_marked(text, marks, true, true)
}

fn write_block(b: &Block, number: u32, after_item: bool, after_table: bool) -> String {
    let pad = "    ".repeat(b.depth);
    let words = if b.kind.plain() { write_inline(&b.text, &b.marks) } else { String::new() };
    let body = match &b.kind {
        Kind::Rule => "***".into(), // `---` under a line of text is a heading for other readers
        Kind::Picture => b.text.clone(),
        Kind::Table => return b.text.split('\n').map(|l| format!("{pad}{l}")).collect::<Vec<_>>().join("\n"),
        Kind::Code(lang) => {
            let run = b.text.split('\n').map(|l| l.trim_start().bytes().take_while(|c| *c == b'`').count()).max().unwrap_or(0);
            let ticks = "`".repeat((run + 1).max(3));
            let lines = b.text.split('\n').map(|l| if l.is_empty() { String::new() } else { format!("{pad}{l}") }).collect::<Vec<_>>().join("\n");
            return format!("{pad}{ticks}{lang}\n{lines}\n{pad}{ticks}");
        }
        Kind::Head(n) => {
            let words = match words.strip_suffix('#') { Some(w) => format!("{w}\\#"), None => words };
            format!("{} {words}", "#".repeat(*n as usize))
        }
        Kind::Bullet => if start(&format!("- {words}")).0 == Kind::Bullet { format!("- {words}") } else { format!("- \\{words}") },
        Kind::Number(_) => format!("{number}. {words}"),
        Kind::Task(on) => format!("- [{}] {words}", if *on { 'x' } else { ' ' }),
        Kind::Toggle(shown) => format!("- {} {words}", if *shown { '▾' } else { '▸' }),
        Kind::Quote => format!("> {words}"),
        Kind::Callout => format!("> 💡 {words}"),
        Kind::Text => {
            let body = words.trim_start_matches([' ', '\t']);
            let spaces = words.len() - body.len();
            let words = match start(body).0 {
                Kind::Number(_) => { let at = spaces + body.bytes().take_while(u8::is_ascii_digit).count(); format!("{}\\{}", &words[..at], &words[at..]) }
                Kind::Text if fence(body).is_none() && !delimiter(body) => words,
                _ => format!("{}\\{body}", &words[..spaces]),
            };
            let words = if after_table { words.replace('|', "\\|") } else { words };
            // Under an item, spaces would say it belongs to it.
            if words.starts_with(' ') && (after_item || b.depth > 0) { format!("&#32;{}", &words[1..]) } else { words }
        }
    };
    format!("{pad}{body}")
}

// ---- the document --------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Pos {
    pub b: usize,
    pub c: usize,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Sel {
    pub anchor: Pos,
    pub head: Pos,
}

impl Sel {
    pub fn at(p: Pos) -> Self {
        Sel { anchor: p, head: p }
    }
    pub fn empty(&self) -> bool {
        self.anchor == self.head
    }
    pub fn ends(&self) -> (Pos, Pos) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }
}

/// What an edit is, so typing on is undone as one.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Typing,
    Erasing,
    Other,
}

pub struct Doc {
    pub blocks: Vec<Block>,
    pub sel: Sel,
    /// The marks the next words wear, when they were asked for with nothing selected.
    pub pending: Option<Vec<Tag>>,
    /// The Markdown these blocks are (what the editor holds): another text there is another document.
    pub source: String,
    crlf: bool,
    undo: Vec<(Vec<Block>, Sel)>,
    redo: Vec<(Vec<Block>, Sel)>,
    step: Option<(Step, f64)>,
}

impl Doc {
    pub fn read(source: &str) -> Doc {
        let crlf = source.contains("\r\n");
        let blocks = if crlf { blocks_of(&source.replace("\r\n", "\n")) } else { blocks_of(source) };
        Doc { blocks, sel: Sel::default(), pending: None, source: source.to_owned(), crlf, undo: vec![], redo: vec![], step: None }
    }

    /// The number of each block that is a numbered item.
    pub fn numbers(&self) -> Vec<u32> {
        let mut runs: Vec<Option<u32>> = vec![];
        self.blocks.iter().map(|b| {
            runs.resize(b.depth + 1, None);
            let n = match b.kind { Kind::Number(first) => Some(runs[b.depth].map_or(first, |n| n + 1)), _ => None };
            runs[b.depth] = n;
            n.unwrap_or(0)
        }).collect()
    }

    /// The Markdown of the blocks as they are now.
    pub fn write(&self) -> String {
        let numbers = self.numbers();
        let mut under = false;
        let mut table = false;
        let out: Vec<String> = self.blocks.iter().zip(&numbers).map(|(b, n)| {
            let kept = b.source.as_ref().filter(|(s, was)| match b.kind {
                Kind::Number(_) => s.trim_start().starts_with(&format!("{n}.")) || s.trim_start().starts_with(&format!("{n})")),
                Kind::Code(_) | Kind::Table => b.depth == 0 && *was == 0,
                Kind::Text => !(under && b.depth == 0 && s.starts_with([' ', '\t']) && !b.text.is_empty()),
                _ => true,
            });
            // An item keeps its line, under its parent as every other is (four spaces a level).
            let line = match kept {
                Some((s, 0)) if b.depth == 0 => s.clone(),
                Some((s, _)) => format!("{}{}", "    ".repeat(b.depth), s.trim_start_matches([' ', '\t'])),
                None => write_block(b, *n, under, table),
            };
            table = b.kind == Kind::Table;
            if b.kind.holds() {
                under = true;
            } else if b.depth == 0 && !(b.kind == Kind::Text && b.text.is_empty()) {
                under = false;
            }
            line
        }).collect();
        let out = out.join("\n");
        if self.crlf { out.replace('\n', "\r\n") } else { out }
    }

    pub fn title(&self) -> bool {
        matches!(self.blocks[0].kind, Kind::Text | Kind::Head(1))
    }

    /// Which blocks a closed foldable hides.
    pub fn hidden(&self) -> Vec<bool> {
        let mut closed: Option<usize> = None;
        self.blocks.iter().map(|b| {
            if closed.is_some_and(|d| b.depth > d) {
                return true;
            }
            closed = (b.kind == Kind::Toggle(false)).then_some(b.depth);
            false
        }).collect()
    }

    /// Block `i` and what is under it.
    pub fn family(&self, i: usize) -> Range<usize> {
        let depth = self.blocks[i].depth;
        i..self.blocks[i + 1..].iter().position(|b| b.depth <= depth).map_or(self.blocks.len(), |n| i + 1 + n)
    }

    pub fn clamp(&self, p: Pos) -> Pos {
        let b = p.b.min(self.blocks.len() - 1);
        Pos { b, c: p.c.min(self.blocks[b].len()) }
    }

    pub fn end(&self) -> Pos {
        let b = self.hidden().iter().rposition(|h| !h).unwrap_or(0);
        Pos { b, c: self.blocks[b].len() }
    }

    /// The block that shows before or after `i`.
    pub fn beside(&self, i: usize, after: bool) -> Option<usize> {
        let hidden = self.hidden();
        if after { (i + 1..self.blocks.len()).find(|n| !hidden[*n]) } else { (0..i).rev().find(|n| !hidden[*n]) }
    }

    fn keep(&mut self, step: Step, now: f64) {
        let same = step != Step::Other && self.sel.empty() && self.step.is_some_and(|(s, at)| s == step && now - at < 1.0);
        if !same {
            self.undo.push((self.blocks.clone(), self.sel));
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.step = Some((step, now));
    }

    pub fn undo(&mut self) {
        if let Some(was) = self.undo.pop() {
            self.redo.push((std::mem::replace(&mut self.blocks, was.0), std::mem::replace(&mut self.sel, was.1)));
            (self.step, self.pending) = (None, None);
        }
    }

    pub fn redo(&mut self) {
        if let Some(was) = self.redo.pop() {
            self.undo.push((std::mem::replace(&mut self.blocks, was.0), std::mem::replace(&mut self.sel, was.1)));
            (self.step, self.pending) = (None, None);
        }
    }

    /// No block deeper than what is above it can hold.
    fn level(&mut self) {
        let mut under: Vec<()> = vec![];
        for b in &mut self.blocks {
            if b.depth > under.len() {
                b.depth = under.len();
            }
            under.truncate(b.depth);
            if b.kind.holds() {
                under.push(());
            }
        }
    }

    fn caret(&mut self, b: usize, c: usize) {
        self.sel = Sel::at(Pos { b, c });
    }

    fn drop_selected(&mut self) {
        let (a, b) = self.sel.ends();
        if a == b {
            return;
        }
        if a.b == b.b {
            self.blocks[a.b].splice(a.c, b.c, "", &[]);
        } else {
            let (first, last) = (&self.blocks[a.b], &self.blocks[b.b]);
            // Everything it held is gone: a plain line is left.
            let all = a.c == 0 && !first.kind.raw() && b.c == last.len() && a.b > 0 || a.b == 0 && a.c == 0 && b == self.end();
            let depth = first.depth;
            let head = (!first.kind.whole()).then(|| first.part(0, a.c));
            let tail = (!last.kind.whole()).then(|| last.part(b.c, last.len()));
            let left: Vec<Block> = match (head, tail) {
                _ if all => vec![Block::new(Kind::Text, depth, "")],
                (Some(mut h), Some(t)) if h.kind.plain() && t.kind.plain() => { h.append(&t); vec![h] }
                (h, t) => h.into_iter().chain(t).filter(|x| x.len() > 0).collect(),
            };
            let left = if left.is_empty() { vec![Block::new(Kind::Text, depth, "")] } else { left };
            self.blocks.splice(a.b..=b.b, left);
            self.level();
        }
        let c = a.c.min(self.blocks[a.b].len());
        self.caret(a.b, c);
    }

    pub fn erase_selected(&mut self, now: f64) {
        if !self.sel.empty() {
            self.keep(Step::Other, now);
            self.drop_selected();
        }
    }

    fn here(&self) -> Vec<Tag> {
        self.pending.clone().unwrap_or_else(|| self.blocks[self.sel.head.b].tags_at(self.sel.head.c))
    }

    /// The marks the whole selection wears (with none, the ones the next words would).
    pub fn worn(&self) -> Vec<Tag> {
        if self.sel.empty() {
            return self.here();
        }
        let mut all: Option<Vec<Tag>> = None;
        for (i, r) in self.selected() {
            if r.is_empty() || !self.blocks[i].kind.plain() {
                continue;
            }
            let on: Vec<Tag> = self.blocks[i].marks.iter().filter(|m| m.from <= r.start && m.to >= r.end).map(|m| m.tag.clone()).collect();
            all = Some(match all { None => on, Some(before) => before.into_iter().filter(|t| on.contains(t)).collect() });
        }
        all.unwrap_or_default()
    }

    /// The part of each block the selection covers.
    pub fn selected(&self) -> Vec<(usize, Range<usize>)> {
        let (a, b) = self.sel.ends();
        (a.b..=b.b).map(|i| (i, if i == a.b { a.c } else { 0 }..if i == b.b { b.c } else { self.blocks[i].len() })).collect()
    }

    pub fn type_text(&mut self, text: &str, now: f64) {
        self.keep(Step::Typing, now);
        let tags = if self.sel.empty() { self.here() } else { self.blocks[self.sel.ends().0.b].tags_at(self.sel.ends().0.c) };
        self.drop_selected();
        let Pos { b, c } = self.sel.head;
        if self.blocks[b].kind.whole() {
            self.blocks.insert(b + 1, Block::new(Kind::Text, self.blocks[b].depth, ""));
            self.caret(b + 1, 0);
            return self.type_text(text, now);
        }
        self.blocks[b].splice(c, c, text, &tags);
        self.caret(b, c + text.chars().count());
        self.pending = None;
        if self.blocks[b].kind.plain() {
            self.shorthand(now);
        }
    }

    /// Markdown typed becomes what it says: `- ` a list, `**x**` bold… Undone once, it is the characters again.
    fn shorthand(&mut self, now: f64) {
        let Pos { b, c } = self.sel.head;
        let typed: Vec<char> = self.blocks[b].text.chars().take(c).collect();
        let line: String = typed.iter().collect();
        if self.blocks[b].kind == Kind::Text && line == "---" && self.blocks[b].len() == 3 && b > 0 {
            self.keep(Step::Other, now);
            return self.put_rule(b);
        }
        if let Some(sign) = line.strip_suffix(' ') {
            let digits = sign.bytes().take_while(u8::is_ascii_digit).count();
            let kind = match sign {
                "-" | "*" | "+" => Some(Kind::Bullet),
                "[]" | "[ ]" => Some(Kind::Task(false)),
                "[x]" => Some(Kind::Task(true)),
                "#" => Some(Kind::Head(1)),
                "##" => Some(Kind::Head(2)),
                "###" => Some(Kind::Head(3)),
                ">" => Some(Kind::Quote),
                "```" => Some(Kind::Code(String::new())),
                _ if (1..=4).contains(&digits) && matches!(&sign[digits..], "." | ")") => Some(Kind::Number(sign[..digits].parse().unwrap_or(1))),
                _ => None,
            };
            let fits = self.blocks[b].kind == Kind::Text || self.blocks[b].kind == Kind::Bullet && matches!(kind, Some(Kind::Task(_)));
            if let Some(kind) = kind.filter(|_| fits) {
                self.keep(Step::Other, now);
                self.blocks[b].splice(0, c, "", &[]);
                self.blocks[b].kind = kind;
                self.caret(b, 0);
                self.level();
                return;
            }
        }
        if let Some((from, signs, tag)) = closed(&typed)
            && !self.blocks[b].marks.iter().any(|m| m.tag == Tag::Code && m.from < c && m.to > from)
        {
            self.keep(Step::Other, now);
            let (open, close) = signs;
            let block = &mut self.blocks[b];
            block.splice(c - close, c, "", &[]);
            block.splice(from, from + open, "", &[]);
            let to = c - close - open;
            block.mark(from..to, tag);
            self.caret(b, to);
            // What is typed next is outside it.
            self.pending = Some(self.blocks[b].tags_at(to).into_iter().filter(|t| !matches!(t, Tag::Bold | Tag::Italic | Tag::Strike)).collect());
        }
    }

    fn put_rule(&mut self, b: usize) {
        let depth = self.blocks[b].depth;
        self.blocks[b] = Block::new(Kind::Rule, depth, "");
        if self.blocks.get(b + 1).is_none_or(|n| n.kind != Kind::Text) {
            self.blocks.insert(b + 1, Block::new(Kind::Text, depth, ""));
        }
        self.level();
        self.caret(b + 1, 0);
    }

    /// Enter; `soft` (Shift+Enter) breaks the line inside the block.
    pub fn enter(&mut self, soft: bool, now: f64) {
        self.keep(Step::Other, now);
        self.drop_selected();
        self.pending = None;
        let Pos { b, c } = self.sel.head;
        let (kind, depth, len) = (self.blocks[b].kind.clone(), self.blocks[b].depth, self.blocks[b].len());
        let text = self.blocks[b].text.clone();
        if kind.whole() {
            self.blocks.insert(b + 1, Block::new(Kind::Text, depth, ""));
            return self.caret(b + 1, 0);
        }
        if kind.raw() {
            // An empty last line left behind: out of the block.
            if c == len && text.ends_with('\n') && !soft {
                self.blocks[b].splice(len - 1, len, "", &[]);
                self.blocks.insert(b + 1, Block::new(Kind::Text, depth, ""));
                return self.caret(b + 1, 0);
            }
            let line: String = text.chars().take(c).collect::<String>().rsplit('\n').next().unwrap_or_default().chars().take_while(|x| *x == ' ' || *x == '\t').collect();
            self.blocks[b].splice(c, c, &format!("\n{line}"), &[]);
            return self.caret(b, c + 1 + line.chars().count());
        }
        if kind == Kind::Text && c == len && let Some(('`', _, lang)) = fence(&text) {
            self.blocks[b].splice(0, len, "", &[]);
            self.blocks[b].kind = Kind::Code(lang);
            return self.caret(b, 0);
        }
        if soft {
            self.blocks[b].splice(c, c, "\n", &[]);
            return self.caret(b, c + 1);
        }
        if len == 0 && (depth > 0 || kind != Kind::Text) && b > 0 {
            // An empty item ends the list, a level at a time.
            if depth > 0 { self.shift(b, false) } else { self.blocks[b].kind = Kind::Text; self.blocks[b].touch() }
            self.level();
            return;
        }
        let next = match kind { Kind::Bullet | Kind::Number(_) => kind.clone(), Kind::Task(_) => Kind::Task(false), Kind::Toggle(_) => Kind::Toggle(false), _ => Kind::Text };
        if c == 0 && len > 0 && b > 0 {
            self.blocks.insert(b, Block::new(next, depth, ""));
            return self.caret(b + 1, 0);
        }
        let mut tail = self.blocks[b].part(c, len);
        tail.touch();
        self.blocks[b].splice(c, len, "", &[]);
        (tail.kind, tail.depth) = (next, depth);
        let family = self.family(b);
        let at = match kind {
            Kind::Toggle(true) => { (tail.kind, tail.depth) = (Kind::Text, depth + 1); b + 1 }
            Kind::Toggle(false) => family.end,
            // Its children stay its own: the new one is the first of them.
            _ if family.len() > 1 => { tail.depth = depth + 1; b + 1 }
            _ => b + 1,
        };
        self.blocks.insert(at, tail);
        self.caret(at, 0);
    }

    fn shift(&mut self, i: usize, deeper: bool) {
        for n in self.family(i) {
            let b = &mut self.blocks[n];
            b.depth = if deeper { b.depth + 1 } else { b.depth.saturating_sub(1) };
        }
    }

    /// Tab and Shift+Tab over the blocks selected.
    pub fn indent(&mut self, deeper: bool, now: f64) {
        let (a, b) = self.sel.ends();
        if a.b == b.b && matches!(self.blocks[a.b].kind, Kind::Code(_)) {
            if deeper { self.type_text("    ", now) }
            return;
        }
        self.keep(Step::Other, now);
        let mut i = a.b;
        while i <= b.b {
            let end = self.family(i).end;
            self.shift(i, deeper);
            i = end;
        }
        self.level();
    }

    /// Backspace, with `word` a word at a time.
    pub fn backspace(&mut self, word: Option<usize>, now: f64) {
        if !self.sel.empty() {
            return self.erase_selected(now);
        }
        self.pending = None;
        let Pos { b, c } = self.sel.head;
        if c > 0 {
            self.keep(Step::Erasing, now);
            let from = word.unwrap_or(c - 1).min(c - 1);
            self.blocks[b].splice(from, c, "", &[]);
            return self.caret(b, from);
        }
        self.keep(Step::Other, now);
        let block = &mut self.blocks[b];
        let kind = block.kind.clone();
        if kind.whole() {
            return self.remove(b..b + 1);
        }
        if kind != Kind::Text {
            if !kind.raw() || block.text.is_empty() {
                block.kind = Kind::Text;
                block.touch();
                self.level();
            }
            return;
        }
        if block.depth > 0 {
            self.shift(b, false);
            return self.level();
        }
        let Some(p) = self.beside(b, false) else { return };
        let before = &self.blocks[p];
        if before.kind == Kind::Rule || before.kind == Kind::Text && before.text.is_empty() && p + 1 == b {
            self.blocks.remove(p);
            self.level();
            return self.caret(b - 1, 0);
        }
        let end = before.len();
        if before.kind.plain() {
            let cut = self.blocks.remove(b);
            self.blocks[p].append(&cut);
            self.level();
        } else if self.blocks[b].text.is_empty() {
            self.blocks.remove(b);
            self.level();
        }
        self.caret(p, end);
    }

    /// Delete, with `word` up to the next word's start.
    pub fn delete(&mut self, word: Option<usize>, now: f64) {
        if !self.sel.empty() {
            return self.erase_selected(now);
        }
        self.pending = None;
        let Pos { b, c } = self.sel.head;
        let len = self.blocks[b].len();
        if self.blocks[b].kind.whole() {
            self.keep(Step::Other, now);
            return self.remove(b..b + 1);
        }
        if c < len {
            self.keep(Step::Erasing, now);
            self.blocks[b].splice(c, word.unwrap_or(c + 1).clamp(c + 1, len), "", &[]);
            return;
        }
        let Some(n) = self.beside(b, true) else { return };
        self.keep(Step::Other, now);
        if self.blocks[n].kind.whole() {
            self.blocks.remove(n);
        } else if len == 0 && self.blocks[b].kind == Kind::Text && n == b + 1 {
            self.blocks.remove(b);
        } else if self.blocks[b].kind.plain() && self.blocks[n].kind.plain() {
            let next = self.blocks.remove(n);
            self.blocks[b].append(&next);
        }
        self.level();
    }

    /// The blocks `r` go; the caret stands where they were.
    fn remove(&mut self, r: Range<usize>) {
        self.blocks.drain(r.clone());
        if self.blocks.is_empty() {
            self.blocks.push(Block::new(Kind::Text, 0, ""));
        }
        self.level();
        let b = r.start.saturating_sub(1).min(self.blocks.len() - 1);
        let c = self.blocks[b].len();
        self.caret(b, c);
    }

    /// The lines `r` go; the caret stands on the one that comes up in their place.
    pub fn remove_lines(&mut self, r: Range<usize>, now: f64) {
        self.keep(Step::Other, now);
        self.remove(r.clone());
        if r.start < self.blocks.len() { self.caret(r.start, 0) }
    }

    /// A copy of the lines `r` (the selection is in them), under them or over them; the selection goes with the copy.
    pub fn duplicate(&mut self, r: Range<usize>, down: bool, now: f64) {
        self.keep(Step::Other, now);
        let copy: Vec<Block> = self.blocks[r.clone()].iter().map(|b| Block { id: next_id(), ..b.clone() }).collect();
        self.blocks.splice(r.end..r.end, copy);
        if down {
            self.sel.anchor.b += r.len();
            self.sel.head.b += r.len();
        }
    }

    /// The blocks the selection touches become `kind`.
    pub fn turn(&mut self, kind: Kind, now: f64) {
        self.keep(Step::Other, now);
        let (a, b) = self.sel.ends();
        if kind == Kind::Rule {
            let at = if self.blocks[b.b].len() == 0 && !self.blocks[b.b].kind.whole() && b.b > 0 { b.b } else { self.blocks.insert(b.b + 1, Block::new(Kind::Text, 0, "")); b.b + 1 };
            return self.put_rule(at);
        }
        for i in a.b..=b.b {
            let block = &mut self.blocks[i];
            if block.kind.whole() || block.kind == Kind::Table {
                continue;
            }
            if kind.raw() {
                block.marks.clear();
            }
            block.kind = kind.clone();
            block.touch();
        }
        self.level();
    }

    pub fn tick(&mut self, i: usize, now: f64) {
        let kind = match self.blocks[i].kind { Kind::Task(on) => Kind::Task(!on), Kind::Toggle(shown) => Kind::Toggle(!shown), _ => return };
        self.keep(Step::Other, now);
        self.blocks[i].kind = kind;
        self.blocks[i].touch();
        // The caret does not stay in what a fold hides.
        if self.hidden()[self.sel.head.b] {
            let c = self.blocks[i].len();
            self.caret(i, c);
        }
    }

    /// `tag` over the selection, or off it when all of it wears it; with nothing selected, for the next words.
    pub fn toggle(&mut self, tag: Tag, now: f64) {
        let on = self.worn().contains(&tag);
        if self.sel.empty() {
            let mut next: Vec<Tag> = self.here().into_iter().filter(|t| !t.like(&tag)).collect();
            if !on { next.push(tag) }
            self.pending = Some(next);
            return;
        }
        self.set(&tag, (!on).then(|| tag.clone()), now);
    }

    /// The marks like `like` over the selection become `tag`, or go.
    pub fn set(&mut self, like: &Tag, tag: Option<Tag>, now: f64) {
        self.keep(Step::Other, now);
        for (i, r) in self.selected() {
            if r.is_empty() || !self.blocks[i].kind.plain() {
                continue;
            }
            match &tag {
                Some(t) => self.blocks[i].mark(r, t.clone()),
                None => self.blocks[i].unmark(r, like),
            }
        }
    }

    /// The address of the link at `p`, and where its words are.
    pub fn link(&self, p: Pos) -> Option<(Range<usize>, String)> {
        let b = &self.blocks[p.b];
        b.marks.iter().find_map(|m| match &m.tag { Tag::Link(u) if m.from <= p.c && p.c < m.to => Some((m.from..m.to, u.clone())), _ => None })
            .or_else(|| urls(&b.text).into_iter().find(|(r, _)| b.kind.plain() && r.contains(&p.c)))
    }

    /// Family `i` moves to stand before block `to` (the count: at the end), at the depth of what is there.
    pub fn carry(&mut self, i: usize, to: usize, now: f64) {
        let r = self.family(i);
        if r.contains(&to) || to == r.end {
            return;
        }
        self.relocate(r, to, self.blocks.get(to).map_or(0, |b| b.depth), now);
        self.sel = Sel::at(self.sel.head);
    }

    /// For each numbered item, the one its list starts at.
    fn leads(&self) -> Vec<Option<usize>> {
        let mut runs: Vec<Option<usize>> = vec![];
        self.blocks.iter().enumerate().map(|(i, b)| {
            runs.resize(b.depth + 1, None);
            let lead = matches!(b.kind, Kind::Number(_)).then(|| runs[b.depth].unwrap_or(i));
            runs[b.depth] = lead;
            lead
        }).collect()
    }

    /// The lines `r` stand before block `to`, the first of them at `depth`; the selection goes with them.
    fn relocate(&mut self, r: Range<usize>, to: usize, depth: usize, now: f64) {
        self.keep(Step::Other, now);
        let led: Vec<(u64, u64, Kind)> = self.leads().into_iter().enumerate().filter_map(|(i, l)| l.filter(|l| *l != i).map(|l| (self.blocks[i].id, self.blocks[l].id, self.blocks[l].kind.clone()))).collect();
        let was = self.blocks[r.start].depth;
        let mut moved: Vec<Block> = self.blocks.drain(r.clone()).collect();
        for b in &mut moved {
            b.depth = b.depth - was + depth;
        }
        let at = if to > r.start { to - r.len() } else { to };
        self.blocks.splice(at..at, moved);
        self.level();
        // The item that took the first place of a numbered list starts it at the same number.
        let leads = self.leads();
        let starts = |id: u64| self.blocks.iter().position(|b| b.id == id).is_some_and(|i| leads[i] == Some(i));
        let first: Vec<(usize, Kind)> = self.blocks.iter().enumerate().filter(|(i, _)| leads[*i] == Some(*i))
            .filter_map(|(i, b)| led.iter().find(|(id, lead, _)| *id == b.id && !starts(*lead)).map(|(_, _, kind)| (i, kind.clone()))).collect();
        for (i, kind) in first {
            self.blocks[i].kind = kind;
        }
        let gone = |p: Pos| r.contains(&p.b).then(|| Pos { b: p.b - r.start + at, c: p.c });
        let head = gone(self.sel.head).unwrap_or(Pos { b: at, c: 0 });
        self.sel = Sel { anchor: self.clamp(gone(self.sel.anchor).unwrap_or(head)), head: self.clamp(head) };
    }

    /// The lines the selection touches, with what is under them. One that ends at the start of a line leaves that line out.
    pub fn lines(&mut self) -> Range<usize> {
        let (a, mut b) = self.sel.ends();
        if b.b > a.b && b.c == 0 && !self.blocks[b.b].kind.whole() {
            b.b = self.beside(b.b, false).unwrap_or(a.b).max(a.b);
            b.c = self.blocks[b.b].len();
            self.sel = if self.sel.head > self.sel.anchor { Sel { anchor: a, head: b } } else { Sel { anchor: b, head: a } };
        }
        let least = self.blocks[a.b..=b.b].iter().map(|b| b.depth).min().unwrap_or(0);
        let start = (0..=a.b).rev().find(|i| self.blocks[*i].depth <= least).unwrap_or(0);
        let end = (b.b + 1..self.blocks.len()).find(|i| self.blocks[*i].depth <= least).unwrap_or(self.blocks.len());
        start..end
    }

    /// Alt+arrow: the lines selected go past the one beside them; the first and the last of an item leave it.
    pub fn nudge(&mut self, down: bool, now: f64) {
        let r = self.lines();
        let depth = self.blocks[r.start].depth;
        if !down {
            if let Some(p) = (0..r.start).rev().find(|p| self.blocks[*p].depth <= depth) { self.relocate(r, p, self.blocks[p].depth, now) }
        } else if self.blocks.get(r.end).is_some_and(|b| b.depth == depth) {
            self.relocate(r.clone(), self.family(r.end).end, depth, now);
        } else if depth > 0 {
            self.relocate(r.clone(), r.end, depth - 1, now);
        }
    }

    /// The blocks of the selection (its ends cut).
    pub fn fragment(&self) -> Vec<Block> {
        self.selected().into_iter().map(|(i, r)| self.blocks[i].part(r.start, r.end)).collect()
    }

    /// What a copy puts on the clipboard: the words of one block, or the Markdown of many.
    pub fn copied(&self) -> String {
        let part = self.fragment();
        if let [one] = &part[..] && !one.kind.whole() {
            return one.text.clone();
        }
        let mut doc = Doc::read("");
        doc.blocks = part;
        let least = doc.blocks.iter().map(|b| b.depth).min().unwrap_or(0);
        for b in &mut doc.blocks {
            b.depth -= least;
        }
        doc.level();
        doc.write()
    }

    /// A paste. `kept` are the blocks of the copy made here, when the clipboard still holds it.
    pub fn paste(&mut self, text: &str, kept: Option<Vec<Block>>, now: f64) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let (a, b) = self.sel.ends();
        let address = !text.trim().contains(char::is_whitespace) && (text.trim().starts_with("https://") || text.trim().starts_with("http://"));
        if a != b && a.b == b.b && address && self.blocks[a.b].kind.plain() {
            return self.set(&Tag::Link(String::new()), Some(Tag::Link(text.trim().to_owned())), now);
        }
        self.keep(Step::Other, now);
        self.drop_selected();
        self.pending = None;
        let Pos { b, c } = self.sel.head;
        if self.blocks[b].kind.raw() {
            self.blocks[b].splice(c, c, &text, &[]);
            return self.caret(b, c + text.chars().count());
        }
        let mut new = kept.unwrap_or_else(|| if text.contains('\n') { blocks_of(text.strip_suffix('\n').unwrap_or(&text)) } else { blocks_of(&text) });
        for n in &mut new {
            n.id = next_id();
        }
        if new.is_empty() {
            return;
        }
        let here = &self.blocks[b];
        let (depth, blank) = (here.depth, here.kind == Kind::Text && here.text.is_empty());
        let tail = here.part(c, here.len());
        // The first one goes on the caret's line; on an empty one it brings its own shape.
        let mut first = here.part(0, if here.kind.whole() { 0 } else { c });
        let mut rest = new.split_off(1);
        let lead = new.remove(0);
        if blank && b > 0 {
            first = Block { depth, ..lead };
        } else if first.kind.plain() && lead.kind.plain() {
            first.append(&lead);
        } else {
            rest.insert(0, lead);
        }
        for r in &mut rest {
            r.depth += depth;
        }
        let mut all = vec![first];
        all.append(&mut rest);
        let last = all.last_mut().unwrap();
        let end = last.len();
        let many = all.len();
        if tail.len() > 0 && !self.blocks[b].kind.whole() {
            let last = all.last_mut().unwrap();
            if last.kind.plain() { last.append(&tail) } else { all.push(Block { kind: Kind::Text, ..tail }) }
        }
        self.blocks.splice(b..=b, all);
        self.level();
        self.caret(b + many - 1, end);
    }

    /// A new empty line after family `i`, with the caret in it.
    pub fn add_after(&mut self, i: usize, now: f64) {
        self.keep(Step::Other, now);
        let at = if self.blocks[i].kind == Kind::Toggle(true) { i + 1 } else { self.family(i).end };
        let depth = self.blocks[i].depth;
        self.blocks.insert(at, Block::new(Kind::Text, depth, ""));
        self.level();
        self.caret(at, 0);
    }

    /// Chars `r` of the caret's block go (what was typed for the `/` menu).
    pub fn take_back(&mut self, r: Range<usize>, now: f64) {
        self.keep(Step::Other, now);
        let b = self.sel.head.b;
        self.blocks[b].splice(r.start, r.end, "", &[]);
        self.caret(b, r.start);
    }

    /// Its Markdown line, for a picture given another width.
    pub fn reline(&mut self, i: usize, line: String, now: f64) {
        self.keep(Step::Typing, now);
        self.blocks[i].text = line;
        self.blocks[i].touch();
    }
}

/// The mark a character just typed closes: where it opens, how many characters its two signs take, and the mark.
fn closed(typed: &[char]) -> Option<(usize, (usize, usize), Tag)> {
    let n = typed.len();
    let last = *typed.last()?;
    let edge = |a: usize, b: usize| b > a && !typed[a].is_whitespace() && !typed[b - 1].is_whitespace();
    match last {
        '`' => (0..n - 1).rev().find(|i| typed[*i] == '`').filter(|i| n - 1 > i + 1).map(|i| (i, (1, 1), Tag::Code)),
        '*' | '_' | '~' => {
            if n >= 2 && typed[n - 2] == last {
                let i = (0..n.saturating_sub(4)).rev().find(|i| typed[*i] == last && typed[i + 1] == last && edge(i + 2, n - 2))?;
                return Some((i, (2, 2), if last == '~' { Tag::Strike } else { Tag::Bold }));
            }
            if last == '~' {
                return None;
            }
            let i = (0..n - 1).rev().find(|i| typed[*i] == last)?;
            let alone = (i == 0 || typed[i - 1] != last && !typed[i - 1].is_alphanumeric()) && typed[i + 1] != last;
            (alone && edge(i + 1, n - 1)).then_some((i, (1, 1), Tag::Italic))
        }
        ')' => {
            let mid = (1..n - 1).rev().find(|i| typed[*i] == '(' && typed[i - 1] == ']')?;
            let url: String = typed[mid + 1..n - 1].iter().collect();
            let i = (0..mid - 1).rev().find(|i| typed[*i] == '[')?;
            let ok = !url.is_empty() && !url.contains(' ') && mid - 1 > i + 1 && (i == 0 || typed[i - 1] != '!');
            ok.then(|| (i, (1, n - mid + 1), Tag::Link(url)))
        }
        _ => None,
    }
}

/// The addresses written in `text` as they are (chars).
pub fn urls(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out = vec![];
    if !text.contains("://") {
        return out;
    }
    let mut at = 0;
    for word in text.split_inclusive(char::is_whitespace) {
        let n = word.chars().count();
        if let Some(b) = word.find("https://").or_else(|| word.find("http://")) {
            let url = word[b..].trim_end().trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '"', '\'', '>', '*', '_']);
            if url.len() > 8 {
                let from = at + word[..b].chars().count();
                out.push((from..from + url.chars().count(), url.to_owned()));
            }
        }
        at += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    type Shape = Vec<(Kind, usize, String, Vec<Mark>)>;
    fn shape(d: &Doc) -> Shape {
        d.blocks.iter().map(|b| (b.kind.clone(), b.depth, b.text.clone(), b.marks.clone())).collect()
    }
    fn doc(text: &str, b: usize, c: usize) -> Doc {
        let mut d = Doc::read(text);
        d.sel = Sel::at(Pos { b, c });
        d
    }
    fn typed(d: &mut Doc, text: &str) {
        for c in text.chars() {
            if c == '\n' { d.enter(false, 0.0) } else { d.type_text(&c.to_string(), 0.0) }
        }
    }

    #[test]
    fn a_file_nobody_changed_is_written_as_it_was() {
        for t in ["", "a", "a\n", "# T\n\ntexto *x* e __y__\n- um\n  - dois\n* tres\n1) a\n2) b\n", "```rs\nfn a() {}\n```\nfim", "| a | b |\n|---|---|\n| 1 | 2 |\n\nfim", "a\r\n- b\r\n", "```\naberta",
            "    recuado\n---\n***\n> cita\n>sem\n![x](<C:/a b.png>)\nC:\\pasta\\ e snake_case <div>x</div>\n## a ##", "- [ ] a\n- [x] b\n[ ] c\n- ▸ d\n    dentro"] {
            let d = Doc::read(t);
            // Only what is under an item may move (four spaces a level).
            assert_eq!(d.write().replace("    - dois", "  - dois"), t);
        }
    }

    #[test]
    fn lines_become_blocks() {
        let d = Doc::read("Titulo\n## Sub ##\n- a\n  - b\n\n- [x] c\n1. d\n> e\n> 💡 f\n- ▾ g\n    h\n---\n```py\nx = 1\n\ny\n```\n| a |\n|---|\n| b |\nfim");
        let kinds: Vec<(Kind, usize, &str)> = d.blocks.iter().map(|b| (b.kind.clone(), b.depth, b.text.as_str())).collect();
        assert_eq!(kinds, [
            (Kind::Text, 0, "Titulo"), (Kind::Head(2), 0, "Sub"), (Kind::Bullet, 0, "a"), (Kind::Bullet, 1, "b"), (Kind::Text, 0, ""), (Kind::Task(true), 0, "c"),
            (Kind::Number(1), 0, "d"), (Kind::Quote, 0, "e"), (Kind::Callout, 0, "f"), (Kind::Toggle(true), 0, "g"), (Kind::Text, 1, "h"), (Kind::Rule, 0, ""),
            (Kind::Code("py".into()), 0, "x = 1\n\ny"), (Kind::Table, 0, "| a |\n|---|\n| b |"), (Kind::Text, 0, "fim"),
        ]);
    }

    #[test]
    fn words_lose_their_signs_and_keep_what_they_said() {
        let m = |from, to, tag| Mark { from, to, tag };
        assert_eq!(inline("a **b** `c*` ~~d~~"), ("a b c* d".into(), vec![m(7, 8, Tag::Strike), m(2, 3, Tag::Bold), m(4, 6, Tag::Code)]));
        assert_eq!(inline("[x](https://a.b) y"), ("x y".into(), vec![m(0, 1, Tag::Link("https://a.b".into()))]));
        assert_eq!(inline("<span style=\"color:#cf3a33\">v</span><br><u>s</u>"), ("v\ns".into(), vec![m(0, 1, Tag::Ink("#cf3a33".into())), m(2, 3, Tag::Under)]));
        assert_eq!(inline("snake_case <b>aberto e 2 * 3 * 4  "), ("snake_case <b>aberto e 2 * 3 * 4  ".into(), vec![]));
        assert_eq!(inline("veja ![i](a.png) aqui").0, "veja ![i](a.png) aqui");
    }

    #[test]
    fn typing_markdown_makes_the_block() {
        let mut d = doc("", 0, 0);
        typed(&mut d, "Lista\n- um\ndois\n\n[] tarefa\n\n**forte** e _leve_ `cod`!\n1. a\nb");
        assert_eq!(d.write(), "Lista\n- um\n- dois\n- [ ] tarefa\n**forte** e *leve* `cod`!\n1. a\n2. b");
        // Undone once, what was typed is there as typed.
        let mut d = doc("t\n", 1, 0);
        typed(&mut d, "- ");
        assert_eq!(d.blocks[1].kind, Kind::Bullet);
        d.undo();
        assert_eq!((d.blocks[1].kind.clone(), d.blocks[1].text.as_str()), (Kind::Text, "- "));
        let mut d = doc("t\n", 1, 0);
        typed(&mut d, "---x");
        assert_eq!(d.write(), "t\n***\nx");
        let mut d = doc("t\n", 1, 0);
        typed(&mut d, "```rs\nlet a;\nb\n\nfim");
        assert_eq!(d.write(), "t\n```rs\nlet a;\nb\n```\nfim");
    }

    #[test]
    fn enter_and_backspace_go_through_the_list() {
        let mut d = doc("t\n- ab\n    - cd", 2, 1);
        d.enter(false, 0.0);
        assert_eq!(d.write(), "t\n- ab\n    - c\n    - d");
        d.backspace(None, 0.0); // out of the list, still under its parent
        assert_eq!((d.blocks[3].kind.clone(), d.blocks[3].depth), (Kind::Text, 1));
        d.backspace(None, 0.0);
        d.backspace(None, 0.0);
        assert_eq!(d.write(), "t\n- ab\n    - cd");
        assert_eq!(d.sel.head, Pos { b: 2, c: 1 });
        // A new item of one with children is the first of them; an empty one goes out a level at a time.
        let mut d = doc("t\n- ab\n    - cd", 1, 2);
        d.enter(false, 0.0);
        assert_eq!(d.write(), "t\n- ab\n    - \n    - cd");
        let mut d = doc("t\n- ab\n    - ", 2, 0);
        d.enter(false, 0.0);
        assert_eq!(d.write(), "t\n- ab\n- ");
        d.enter(false, 0.0);
        assert_eq!(d.write(), "t\n- ab\n");
    }

    #[test]
    fn a_fold_hides_what_is_under_it_and_its_enter_goes_inside() {
        let mut d = doc("t\n- ▾ a", 1, 1);
        typed(&mut d, "\ndentro");
        assert_eq!(d.write(), "t\n- ▾ a\n    dentro");
        d.tick(1, 0.0);
        assert_eq!((d.hidden(), d.sel.head), (vec![false, false, true], Pos { b: 1, c: 1 }));
        typed(&mut d, "\nb");
        assert_eq!(d.write(), "t\n- ▸ a\n    dentro\n- ▸ b");
    }

    #[test]
    fn a_selection_over_blocks_is_cut_marked_and_put_back() {
        let mut d = doc("abc\n- def\nghi", 0, 1);
        d.sel.head = Pos { b: 2, c: 1 };
        d.toggle(Tag::Bold, 0.0);
        assert_eq!(d.write(), "a**bc**\n- **def**\n**g**hi");
        assert_eq!(d.worn(), vec![Tag::Bold]);
        let (text, kept) = (d.copied(), d.fragment());
        assert_eq!(text, "**bc**\n- **def**\n**g**");
        d.erase_selected(0.0);
        assert_eq!((d.write().as_str(), d.sel.head), ("ahi", Pos { b: 0, c: 1 }));
        d.paste(&text, Some(kept), 0.0);
        assert_eq!(d.write(), "a**bc**\n- **def**\n**g**hi");
        d.toggle(Tag::Bold, 0.0);
        d.undo();
        d.undo();
        d.undo();
        assert_eq!(d.write(), "abc\n- def\nghi");
        d.redo();
        assert_eq!(d.write(), "a**bc**\n- **def**\n**g**hi");
    }

    #[test]
    fn a_paste_is_read_as_markdown_and_an_address_links_the_words() {
        let mut d = doc("t\n", 1, 0);
        d.paste("- a\n- **b**\n", None, 0.0);
        assert_eq!(d.write(), "t\n- a\n- **b**");
        let mut d = doc("veja isto", 0, 5);
        d.sel.head.c = 9;
        d.paste("https://a.b/c", None, 0.0);
        assert_eq!(d.write(), "veja [isto](https://a.b/c)");
        assert_eq!(d.link(Pos { b: 0, c: 6 }).unwrap().1, "https://a.b/c");
        assert_eq!(urls("em https://x.y/z, e"), vec![(3..16, "https://x.y/z".into())]);
    }

    #[test]
    fn a_block_moves_with_what_is_under_it() {
        let mut d = doc("t\n- a\n    - b\n- c\nfim", 1, 1);
        d.nudge(true, 0.0);
        assert_eq!((d.write().as_str(), d.sel.head), ("t\n- c\n- a\n    - b\nfim", Pos { b: 2, c: 1 }));
        d.nudge(false, 0.0);
        assert_eq!(d.write(), "t\n- a\n    - b\n- c\nfim");
        d.carry(3, 2, 0.0); // dropped among the children, it is one of them
        assert_eq!(d.write(), "t\n- a\n    - c\n    - b\nfim");
        d.carry(1, 5, 0.0);
        assert_eq!(d.write(), "t\nfim\n- a\n    - c\n    - b");
        let mut d = doc("t\n1. a\n2. b\n3. c", 1, 0);
        d.remove_lines(1..2, 0.0);
        assert_eq!(d.write(), "t\n2. b\n3. c");
        let mut d = doc("t\n- a\nb", 2, 0);
        d.indent(true, 0.0);
        assert_eq!(d.write(), "t\n- a\n    b");
    }

    #[test]
    fn the_lines_selected_move_double_and_go_together() {
        // The selection stays on them, and one that ends at the start of a line leaves that line out.
        let mut d = doc("t\na\nb\nc\nd", 1, 0);
        d.sel.head = Pos { b: 3, c: 0 };
        d.nudge(true, 0.0);
        assert_eq!((d.write().as_str(), d.sel), ("t\nc\na\nb\nd", Sel { anchor: Pos { b: 2, c: 0 }, head: Pos { b: 3, c: 1 } }));
        d.nudge(true, 0.0);
        d.nudge(true, 0.0); // at the end already
        assert_eq!(d.write(), "t\nc\nd\na\nb");
        d.undo();
        assert_eq!(d.write(), "t\nc\na\nb\nd");
        let r = d.lines();
        d.duplicate(r, false, 0.0);
        assert_eq!((d.write().as_str(), d.sel.head.b), ("t\nc\na\nb\na\nb\nd", 3));
        let r = d.lines();
        d.duplicate(r, true, 0.0);
        assert_eq!(d.sel.head.b, 5);
        let r = d.lines();
        d.remove_lines(r, 0.0);
        assert_eq!((d.write().as_str(), d.sel), ("t\nc\na\nb\na\nb\nd", Sel::at(Pos { b: 4, c: 0 })));
        // The last of an item leaves it, and so does the first.
        let mut d = doc("t\n- a\n    - b\n    - c\n- d", 3, 0);
        d.nudge(true, 0.0);
        assert_eq!(d.write(), "t\n- a\n    - b\n- c\n- d");
        d.nudge(true, 0.0);
        assert_eq!(d.write(), "t\n- a\n    - b\n- d\n- c");
        let mut d = doc("t\n- a\n    - b\n    - c", 2, 0);
        d.nudge(false, 0.0);
        assert_eq!(d.write(), "t\n- b\n- a\n    - c");
        // A numbered list keeps its first number.
        let mut d = doc("t\n1. a\n2. b\n3. c", 2, 0);
        d.nudge(false, 0.0);
        assert_eq!(d.write(), "t\n1. b\n2. a\n3. c");
        d.nudge(true, 0.0);
        assert_eq!(d.write(), "t\n1. a\n2. b\n3. c");
    }

    /// Any run of edits reads back from its file as it stands on the screen.
    #[test]
    fn what_is_written_reads_back_the_same() {
        let words = ["a", " ", "*", "_", "**", "`", "[", "](", ")", "<", "~~", "\\", "#", "- ", "1. ", ">", "|", "é", "&amp;", "https://a.b", "---", "```", "+ ", "[ ] ", "x"];
        let tags = [Tag::Bold, Tag::Italic, Tag::Strike, Tag::Code, Tag::Under, Tag::Link("https://a.b/(c)".into()), Tag::Ink("#cf3a33".into())];
        let kinds = [Kind::Text, Kind::Head(2), Kind::Bullet, Kind::Number(1), Kind::Task(true), Kind::Toggle(true), Kind::Quote, Kind::Callout, Kind::Code("rs".into())];
        let mut seed = 7u64;
        let mut roll = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
        for round in 0..400 {
            let mut d = Doc::read("Titulo\n- um\n  - dois\ntexto **forte** aqui\n\n1. a\n2. b\nfim");
            for _ in 0..25 {
                let b = roll(d.blocks.len());
                let c = roll(d.blocks[b].len() + 1);
                d.sel = Sel::at(Pos { b, c });
                if roll(3) == 0 {
                    let b = roll(d.blocks.len());
                    d.sel.head = Pos { b, c: roll(d.blocks[b].len() + 1) };
                }
                match roll(15) {
                    0 => d.enter(roll(4) == 0, 0.0),
                    1 => d.backspace(None, 0.0),
                    2 => d.delete(None, 0.0),
                    3 => d.indent(roll(2) == 0, 0.0),
                    4 => d.toggle(tags[roll(tags.len())].clone(), 0.0),
                    5 => d.turn(kinds[roll(kinds.len())].clone(), 0.0),
                    6 => { let to = roll(d.blocks.len() + 1); d.carry(b, to, 0.0) }
                    8 => d.nudge(roll(2) == 0, 0.0),
                    9 => { let r = d.lines(); d.duplicate(r, roll(2) == 0, 0.0) }
                    10 => { let r = d.lines(); d.remove_lines(r, 0.0) }
                    7 => d.paste("p1\n- p2\n    p3", None, 0.0),
                    _ => d.type_text(words[roll(words.len())], 0.0),
                }
                assert!(!d.blocks.is_empty() && d.clamp(d.sel.head) == d.sel.head && d.clamp(d.sel.anchor) == d.sel.anchor, "round {round}");
            }
            // What no line can say: the spaces at the ends of a mark, an empty line under an item, spaces alone.
            for b in &mut d.blocks {
                if b.text.trim().is_empty() && !b.kind.whole() { (b.text, b.marks) = (String::new(), vec![]); if b.kind == Kind::Text { b.depth = 0 } }
                if matches!(b.kind, Kind::Head(_)) || b.depth > 0 && b.kind == Kind::Text { let t = b.text.trim_matches(' ').to_owned(); if t != b.text { b.text = t; b.marks.clear(); b.touch() } }
            }
            d.level();
            let text = d.write();
            let mut back = Doc::read(&text);
            back.blocks.iter_mut().for_each(Block::touch);
            let numbers = |s: Shape| -> Shape { s.into_iter().map(|(k, d, t, m)| (if let Kind::Number(_) = k { Kind::Number(0) } else { k }, d, t, m)).collect() };
            let words = |s: Shape| -> Vec<(Kind, usize, String)> { numbers(s).into_iter().map(|(k, d, t, _)| (k, d, t)).collect() };
            assert_eq!(words(shape(&back)), words(shape(&d)), "round {round}\n{text}");
            // Every letter wears what it wore (the spaces at the ends of a bold do not).
            let worn = |d: &Doc| -> Vec<Vec<(char, Vec<Tag>)>> {
                d.blocks.iter().map(|b| b.text.chars().enumerate().filter(|(_, c)| !c.is_whitespace()).map(|(i, c)| {
                    let mut on: Vec<Tag> = b.marks.iter().filter(|m| m.from <= i && i < m.to).map(|m| m.tag.clone()).collect();
                    on.sort();
                    (c, on)
                }).collect()).collect()
            };
            assert_eq!(worn(&back), worn(&d), "round {round}\n{text}");
            assert_eq!(back.write(), Doc::read(&back.write()).write(), "round {round}\n{text}");
        }
    }
}
