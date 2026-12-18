//! Own (owner request 2026-12-18, coop): a terminal seen from another Orkestri. On the host a watcher is given the screen
//! as it is and then everything that changes it, with nothing missed or repeated between the two. On the guest the same
//! terminal is a session with no process, fed by what the watcher sends, so it is drawn, searched and selected as any.
use std::sync::Weak;

use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape};

use crate::manager::{Inner, Listener};

/// What a watcher is told, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    /// The whole screen, as what a terminal of `cols` x `rows` is written to show it: the start, a new size, or a program
    /// that left its full screen (what was under it is drawn again).
    Screen { cols: u16, rows: u16, data: String },
    Output(String),
    Ended(Option<i64>),
}
pub type Tell = Box<dyn Fn(Seen) + Send + Sync>;

fn color(out: &mut String, c: Color, base: u16) {
    use std::fmt::Write;
    let _ = match c {
        Color::Spec(rgb) => write!(out, ";{};2;{};{};{}", base + 8, rgb.r, rgb.g, rgb.b),
        Color::Indexed(i) => write!(out, ";{};5;{i}", base + 8),
        Color::Named(n) => match n as usize {
            i @ 0..=7 => write!(out, ";{}", base as usize + i),
            i @ 8..=15 => write!(out, ";{}", base as usize + 60 + i - 8),
            _ => Ok(()), // the default ink and paper: what the reset before it leaves
        },
    };
}

/// The attributes of `cell`, from none.
fn pen(out: &mut String, cell: &Cell) {
    use std::fmt::Write;
    out.push_str("\x1b[0");
    for (flag, code) in [(Flags::BOLD, "1"), (Flags::DIM, "2"), (Flags::ITALIC, "3"), (Flags::UNDERLINE, "4"), (Flags::DOUBLE_UNDERLINE, "4:2"), (Flags::UNDERCURL, "4:3"),
        (Flags::DOTTED_UNDERLINE, "4:4"), (Flags::DASHED_UNDERLINE, "4:5"), (Flags::INVERSE, "7"), (Flags::HIDDEN, "8"), (Flags::STRIKEOUT, "9")] {
        if cell.flags.contains(flag) { out.push(';'); out.push_str(code); }
    }
    color(out, cell.fg, 30);
    color(out, cell.bg, 40);
    let _ = match cell.underline_color() {
        Some(Color::Spec(c)) => write!(out, ";58;2;{};{};{}", c.r, c.g, c.b),
        Some(Color::Indexed(i)) => write!(out, ";58;5;{i}"),
        _ => Ok(()),
    };
    out.push('m');
}

const LOOK: Flags = Flags::BOLD.union(Flags::DIM).union(Flags::ITALIC).union(Flags::ALL_UNDERLINES).union(Flags::INVERSE).union(Flags::HIDDEN).union(Flags::STRIKEOUT);
fn same_pen(a: &Cell, b: &Cell) -> bool {
    a.fg == b.fg && a.bg == b.bg && a.flags & LOOK == b.flags & LOOK && a.underline_color() == b.underline_color()
}
fn blank(cell: &Cell) -> bool {
    cell.c == ' ' && same_pen(cell, &Cell::default()) && cell.zerowidth().is_none() && !cell.flags.contains(Flags::WIDE_CHAR_SPACER)
}

/// What a cell shows: a character of its own, or nothing because a wide character beside it (or on the next row, with no
/// room at the end of this one) takes its place. Half of a wide character whose other half was written over is a space.
enum Shows { Char(char), Taken }
fn shows(grid: &Grid<Cell>, y: i32, x: usize) -> Shows {
    let cell = &grid[Line(y)][Column(x)];
    let wide = |y: i32, x: usize| {
        x + 1 < grid.columns() && grid[Line(y)][Column(x)].flags.contains(Flags::WIDE_CHAR) && grid[Line(y)][Column(x + 1)].flags.contains(Flags::WIDE_CHAR_SPACER)
    };
    if cell.flags.contains(Flags::WIDE_CHAR) {
        return Shows::Char(if wide(y, x) { cell.c } else { ' ' });
    }
    let taken = (cell.flags.contains(Flags::WIDE_CHAR_SPACER) && x > 0 && wide(y, x - 1))
        || (cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) && cell.flags.contains(Flags::WRAPLINE) && y + 1 < grid.screen_lines() as i32 && wide(y + 1, 0));
    if taken { Shows::Taken } else { Shows::Char(if cell.c == '\t' { ' ' } else { cell.c }) }
}

/// What a fresh terminal of the same size is written to show `screen`: its history, rows, colours, cursor and modes.
/// ponytail: the screen under a full-screen program, its scroll region and a drawing charset left on are not in it; the
/// first is sent when the program leaves, the others are set again by the programs that use them.
pub fn ansi(screen: &Term<Listener>) -> String {
    use std::fmt::Write;
    let (grid, mode) = (screen.grid(), *screen.mode());
    let mut out = String::from("\x1bc");
    for i in 0..256 {
        if let Some(c) = screen.colors()[i] { let _ = write!(out, "\x1b]4;{i};rgb:{:02x}/{:02x}/{:02x}\x07", c.r, c.g, c.b); }
    }
    if mode.contains(TermMode::ALT_SCREEN) { out.push_str("\x1b[?1049h"); }
    let mut last = Cell::default();
    let mut link = None;
    let mut goes_on = false;
    let (first, end) = (-(grid.history_size() as i32), grid.screen_lines() as i32);
    for y in first..end {
        let row = &grid[Line(y)];
        let columns = grid.columns();
        let wrapped = row[Column(columns - 1)].flags.contains(Flags::WRAPLINE) && y + 1 < end;
        let used = if wrapped { columns } else { (0..columns).rev().find(|x| !blank(&row[Column(*x)])).map_or(0, |x| x + 1) };
        // A row goes on into the next one only when something is written there, and the new row takes the paper of the pen:
        // it is written whole.
        let used = if goes_on { columns } else { used };
        goes_on = wrapped;
        for x in 0..used {
            let cell = &row[Column(x)];
            let Shows::Char(c) = shows(grid, y, x) else { continue };
            if !same_pen(cell, &last) { pen(&mut out, cell); last = cell.clone(); }
            let to = cell.hyperlink();
            if to != link {
                let _ = match &to { Some(l) => write!(out, "\x1b]8;id={};{}\x07", l.id(), l.uri()), None => write!(out, "\x1b]8;;\x07") };
                link = to;
            }
            out.push(c);
            out.extend(cell.zerowidth().into_iter().flatten());
        }
        if !wrapped && y + 1 < end {
            // A new row takes the paper of the pen.
            if !same_pen(&last, &Cell::default()) { out.push_str("\x1b[0m"); last = Cell::default(); }
            out.push_str("\r\n");
        }
    }
    if link.is_some() { out.push_str("\x1b]8;;\x07"); }
    let go = |out: &mut String, line: i32, column: usize| { let _ = write!(out, "\x1b[{};{}H", line + 1, column + 1); };
    let saved = &grid.saved_cursor;
    go(&mut out, saved.point.line.0, saved.point.column.0);
    pen(&mut out, &saved.template);
    out.push_str("\x1b7");
    let cursor = &grid.cursor;
    if cursor.input_needs_wrap {
        // Past the last column: the last character written again leaves it there.
        let row = &grid[cursor.point.line];
        let at = cursor.point.column;
        let (at, c) = match shows(grid, cursor.point.line.0, at.0) { Shows::Char(c) => (at, c), Shows::Taken => (Column(at.0.saturating_sub(1)), row[Column(at.0.saturating_sub(1))].c) };
        go(&mut out, cursor.point.line.0, at.0);
        pen(&mut out, &row[at]);
        out.push(c);
        out.extend(row[at].zerowidth().into_iter().flatten());
    } else {
        go(&mut out, cursor.point.line.0, cursor.point.column.0);
    }
    pen(&mut out, &cursor.template);
    for (flag, on) in [(TermMode::APP_CURSOR, "\x1b[?1h"), (TermMode::APP_KEYPAD, "\x1b="), (TermMode::MOUSE_REPORT_CLICK, "\x1b[?1000h"), (TermMode::MOUSE_DRAG, "\x1b[?1002h"),
        (TermMode::MOUSE_MOTION, "\x1b[?1003h"), (TermMode::FOCUS_IN_OUT, "\x1b[?1004h"), (TermMode::UTF8_MOUSE, "\x1b[?1005h"), (TermMode::SGR_MOUSE, "\x1b[?1006h"),
        (TermMode::BRACKETED_PASTE, "\x1b[?2004h"), (TermMode::INSERT, "\x1b[4h"), (TermMode::LINE_FEED_NEW_LINE, "\x1b[20h")] {
        if mode.contains(flag) { out.push_str(on); }
    }
    for (flag, off) in [(TermMode::SHOW_CURSOR, "\x1b[?25l"), (TermMode::LINE_WRAP, "\x1b[?7l"), (TermMode::ALTERNATE_SCROLL, "\x1b[?1007l")] {
        if !mode.contains(flag) { out.push_str(off); }
    }
    let style = screen.cursor_style();
    let shape = match style.shape { CursorShape::Underline => 4, CursorShape::Beam => 6, _ => 2 };
    let _ = write!(out, "\x1b[{} q", shape - style.blinking as i32);
    out
}

/// Where an attached terminal is fed from: the guest's side of a `Tell`.
pub struct Feed { pub(crate) inner: Weak<Inner>, pub(crate) id: String, pub(crate) token: u64 }
impl Feed {
    pub fn tell(&self, seen: Seen) {
        let Some(inner) = self.inner.upgrade() else { return };
        match seen {
            Seen::Screen { cols, rows, data } => inner.redraw(&self.id, self.token, cols, rows, &data),
            Seen::Output(data) => inner.data(&self.id, self.token, &data),
            Seen::Ended(code) => inner.finish(&self.id, self.token, code),
        }
    }
}

pub(crate) struct Watcher { pub key: u64, pub tell: Tell }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::{Manager, ManagerOptions, Pty, StartSpec};
    use crate::testkit::fake_spawn;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::vte::ansi::Processor;
    use std::sync::{Arc, Mutex};

    fn term(cols: usize, rows: usize, data: &str) -> Term<Listener> {
        let mut t = Term::new(Config { scrolling_history: 1000, ..Config::default() }, &TermSize::new(cols, rows), Listener::default());
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut t, data.as_bytes());
        t
    }
    /// All that is drawn, and what the next output depends on.
    fn facts(t: &Term<Listener>) -> Vec<String> {
        let g = t.grid();
        let mut out: Vec<String> = (-(g.history_size() as i32)..g.screen_lines() as i32).map(|y| (0..g.columns()).map(|x| {
            let c = &g[Line(y)][Column(x)];
            let shown = match shows(g, y, x) { Shows::Char(c) => format!("{c:?}"), Shows::Taken if c.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) => "' '".into(), Shows::Taken => "taken".into() };
            format!("{shown}{:?}{:?}{:?}{}{:?}{:?}|", c.fg, c.bg, c.flags & LOOK, c.flags.contains(Flags::WRAPLINE), c.zerowidth(), c.underline_color())
        }).collect()).collect();
        out.push(format!("{:?} {} {:?} {:?} {:?}", g.cursor.point, g.cursor.input_needs_wrap, g.cursor.template.fg, g.cursor.template.bg, g.saved_cursor.point));
        out.push(format!("{:?} {:?}", t.mode(), t.cursor_style()));
        out
    }
    fn same(t: &Term<Listener>, cols: usize, rows: usize, why: &str) {
        let again = term(cols, rows, &ansi(t));
        for (i, (a, b)) in facts(t).iter().zip(&facts(&again)).enumerate() { assert_eq!(a, b, "row {i} of {why}"); }
        assert_eq!(facts(t).len(), facts(&again).len(), "{why}");
    }

    #[test]
    fn a_screen_written_again_is_the_same_screen() {
        for (why, data) in [("nothing", String::new()), ("words", "ola\r\n\x1b[1;31mção\x1b[0m fim".into()), ("full row", "0123456789".into()), ("wrapped", "0123456789abc\r\nx".into()),
            ("wide at the edge", "123456789漢字漢字漢字x".into()), ("accents apart", "e\u{301}a\u{303}".into()), ("history", (0..1300).map(|i| format!("\x1b[3{}m{i}\r\n", i % 8)).collect()),
            ("a full-screen program", "antes\x1b[?1049h\x1b[2J\x1b[3;4H\x1b[44mvim\x1b[?25l\x1b[?1h\x1b[?1002h\x1b[?1006h\x1b[?2004h".into()), ("paper to the end", "\x1b[42mab\x1b[K\x1b[0m\r\nc".into()),
            ("colours", "\x1b[38;5;200;48;2;1;2;3;4:3;58;2;9;8;7mx\x1b[7;9;2;3my\x1b[0m\x1b]4;1;rgb:10/20/30\x07".into()), ("tab", "a\tb".into()), ("saved", "ab\x1b7\r\ncd".into()), ("no wrap", "\x1b[?7l0123456789abc".into()), ("bar cursor", "\x1b[5 qx".into())] {
            same(&term(10, 4, &data), 10, 4, why);
        }
    }

    /// Random programs (a small generator of its own, the same each run).
    #[test]
    fn whatever_was_printed_the_screen_written_again_is_the_same() {
        let mut seed = 11u64;
        let mut roll = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
        for run in 0..1500 {
            let (cols, rows) = (2 + roll(12), 1 + roll(6));
            let mut data = String::new();
            for _ in 0..roll(60) {
                match roll(16) {
                    0 => data += "\r\n", 1 => data += "漢", 2 => data += "e\u{301}", 3 => data += &format!("\x1b[{};{}H", 1 + roll(rows), 1 + roll(cols)), 4 => data += &format!("\x1b[{}m", roll(50)),
                    5 => data += &format!("\x1b[{}J", roll(3)), 6 => data += &format!("\x1b[{}K", roll(3)), 7 => data += &format!("\x1b[38;5;{};48;5;{}m", roll(256), roll(256)), 8 => data += "\x1b[0m",
                    9 => data += &"x".repeat(roll(20)), 10 => data += &format!("\x1b[{}@\x1b[{}P", roll(4), roll(4)), 11 => data += "\x1b7", 12 => data += &format!("\x1b[{}L\x1b[{}M", roll(3), roll(3)),
                    13 => data += "\x08", _ => data.push((b'a' + roll(26) as u8) as char),
                }
            }
            same(&term(cols, rows, &data), cols, rows, &format!("run {run}, {cols}x{rows}: {data:?}"));
        }
    }

    fn manager() -> (Manager, Arc<Mutex<Vec<Arc<crate::testkit::Fake>>>>) {
        let (spawn, ptys) = fake_spawn(|_| (7, Box::new(|_, _| {}), Box::new(|| {})));
        (Manager::new(ManagerOptions { spawn: Some(spawn), ..ManagerOptions::default() }), ptys)
    }
    struct Typed(Mutex<String>);
    impl Pty for Typed {
        fn write(&self, data: &str) { self.0.lock().unwrap().push_str(data); }
        fn resize(&self, _: u16, _: u16) {}
        fn kill(&self) { self.0.lock().unwrap().push_str("<killed>"); }
    }
    fn screen(m: &Manager, id: &str) -> Vec<String> { m.with_screen(id, facts).unwrap() }

    #[test]
    fn a_watched_terminal_is_the_same_on_both_sides_from_any_moment_on() {
        let (host, ptys) = manager();
        host.start("T", StartSpec { command: "x".into(), cwd: std::env::temp_dir().to_string_lossy().into(), cols: 20, rows: 5, ..StartSpec::default() }).unwrap();
        let pty = ptys.lock().unwrap()[0].clone();
        pty.data("antes \x1b[31mver");
        let (guest, _) = manager();
        let typed = Arc::new(Typed(Mutex::default()));
        let feed = guest.attach("coop:T", typed.clone()).unwrap();
        let writer = { let pty = pty.clone(); std::thread::spawn(move || for i in 0..400 { pty.data(&format!("linha {i} \x1b[3{}m\r\n", i % 8)); }) };
        let key = host.watch("T", Box::new(move |seen| feed.tell(seen))).unwrap();
        writer.join().unwrap();
        pty.data("melho\x1b[0m\r\nfim");
        assert_eq!(screen(&guest, "coop:T"), screen(&host, "T"));
        host.resize("T", 31, 7).unwrap();
        assert_eq!(screen(&guest, "coop:T"), screen(&host, "T"), "a new size");
        pty.data("\x1b[?1049h\x1b[2Jcheia\x1b[c");
        assert_eq!(screen(&guest, "coop:T"), screen(&host, "T"));
        pty.data("\x1b[?1049lvoltou");
        assert_eq!(screen(&guest, "coop:T"), screen(&host, "T"), "what was under the full screen");
        assert_eq!(*typed.0.lock().unwrap(), "", "the guest's screen answers the program nothing: the host's did");
        guest.write("coop:T", "ls\r").unwrap();
        assert_eq!(*typed.0.lock().unwrap(), "ls\r");
        // Not its own to end.
        assert!(guest.kill_all().is_empty() && guest.is_running("coop:T") && guest.pid("coop:T").is_none());
        host.unwatch("T", key);
        pty.data("sem ninguem vendo");
        assert_ne!(screen(&guest, "coop:T"), screen(&host, "T"));
        guest.detach("coop:T");
        assert!(!guest.is_running("coop:T") && *typed.0.lock().unwrap() == "ls\r");
    }

    #[test]
    fn a_terminal_that_ends_says_so_to_who_watches_it() {
        let (host, ptys) = manager();
        assert!(host.watch("T", Box::new(|_| {})).is_none(), "not running");
        host.start("T", StartSpec { command: "x".into(), cwd: std::env::temp_dir().to_string_lossy().into(), ..StartSpec::default() }).unwrap();
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let kept = seen.clone();
        host.watch("T", Box::new(move |s| kept.lock().unwrap().push(s))).unwrap();
        let pty = ptys.lock().unwrap()[0].clone();
        pty.exit(Some(3));
        assert_eq!(seen.lock().unwrap().last(), Some(&Seen::Ended(Some(3))));
    }
}
