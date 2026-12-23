//! Port of desktop/pty/manager.cjs. One pseudo-terminal per terminal card: starting, writing, the recent output,
//! the rendered screen, and the stop path.
//!
//! Stopping ends only what this app started and can still prove is its own:
//!   1. while the shell lives, its process tree is read and the shell's identity is checked;
//!   2. the pseudo-terminal is closed, which is how the shell and what runs in it are asked to end;
//!   3. after a wait, each remembered descendant that is still there is handed to the process helper,
//!      which ends it only if its identity and its live chain of parents up to the shell still match.
//!
//! The shell itself is never ended by the helper. Whatever cannot be confirmed stays running and is reported;
//! nothing is ended by name, by tree or by a bare process id.
//!
//! Each terminal has two records of what it wrote: the raw output (the tail of the text as it came) and the
//! rendered screen, a terminal of the same size that draws it and knows which rows are one line wrapped at the edge.
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line as GridLine};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{Processor, Rgb, Timeout};
use ork_proc::{Identity, Process, Provider, Root};
use serde::Serialize;

use crate::Error;
use crate::watch::{Feed, Seen, Tell, Watcher, ansi};

pub const SCROLLBACK_BYTES: usize = 1024 * 1024;
pub const SCREEN_ROWS_KEPT: usize = 1000; // rows of the rendered screen kept above the visible ones
pub const POLL_MS: u64 = 50;
pub const ENDED_BYTES: usize = 65536; // what is kept of terminals that have ended
pub const ENDED_TERMINALS: usize = 50;
const FILETIME_EPOCH: i128 = 116444736000000000;

fn created_ms(filetime: &str) -> i128 { (filetime.parse::<i128>().unwrap_or(0) - FILETIME_EPOCH) / 10000 }
fn dimension(value: i64, low: i64, high: i64) -> Result<u16, Error> {
    if value < low || value > high { return Err(Error::terminal("invalid-dimensions", "")); }
    Ok(value as u16)
}
/// JS string length: UTF-16 code units.
pub(crate) fn js_len(text: &str) -> usize { text.encode_utf16().count() }
fn tail(text: &str, max: usize) -> &str {
    if text.len() <= max { return text; }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) { start += 1; }
    &text[start..]
}
pub fn epoch_ms() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

/// What is handed to the pseudo-terminal.
#[derive(Clone, Debug)]
pub struct Spawn { pub program: String, pub args: Vec<String>, pub cols: u16, pub rows: u16, pub cwd: String, pub env: Vec<(String, String)> }

/// A started pseudo-terminal. ConPTY in the app, a stand-in in tests.
pub trait Pty: Send + Sync {
    fn write(&self, data: &str);
    fn resize(&self, cols: u16, rows: u16);
    /// Closes the input and the pseudo-console. Never ends a process by id.
    fn kill(&self);
}

/// Starts a pseudo-terminal; it reports what it writes and its exit through the `Sink`. Returns the shell's pid.
pub type OnData = Box<dyn Fn(&str, &str) + Send + Sync>;
pub type OnExit = Box<dyn Fn(&str, Option<i64>) + Send + Sync>;
pub type SpawnFn = Box<dyn Fn(&Spawn, Sink) -> std::io::Result<(u32, Arc<dyn Pty>)> + Send + Sync>;

/// Where a pseudo-terminal reports. Reports of an old session of the same terminal are ignored.
pub struct Sink { inner: Weak<Inner>, id: String, token: u64 }
impl Sink {
    pub fn data(&self, data: &str) { if let Some(inner) = self.inner.upgrade() { inner.data(&self.id, self.token, data); } }
    pub fn exit(&self, code: Option<i64>) { if let Some(inner) = self.inner.upgrade() { inner.finish(&self.id, self.token, code); } }
}

pub struct StartSpec {
    pub command: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub cols: i64,
    pub rows: i64,
    pub env: Vec<(String, String)>,
    /// A folder put at the head of the terminal's program search path.
    pub search_first: Option<String>,
}
impl Default for StartSpec {
    fn default() -> Self { StartSpec { command: String::new(), args: vec![], cwd: String::new(), cols: 80, rows: 24, env: vec![], search_first: None } }
}

/// `provider` is the process helper; without it nothing is ever force-ended. `spawn` None is the system's ConPTY.
pub struct ManagerOptions {
    pub provider: Option<Arc<dyn Provider>>,
    pub spawn: Option<SpawnFn>,
    pub on_data: OnData,
    pub on_exit: OnExit,
    /// Milliseconds since the epoch; when a terminal is registered.
    pub now: Box<dyn Fn() -> u64 + Send + Sync>,
    pub wait_ms: u64,
    /// The environment terminals start from; None is this process's own.
    pub base_env: Option<Vec<(String, String)>>,
}
impl Default for ManagerOptions {
    fn default() -> Self {
        ManagerOptions { provider: None, spawn: None, on_data: Box::new(|_, _| {}), on_exit: Box::new(|_, _| {}), now: Box::new(epoch_ms), wait_ms: 2000, base_env: None }
    }
}

type ColorReply = Arc<dyn Fn(Rgb) -> String + Send + Sync>;

/// Answers the screen's own replies (cursor position, device attributes, the colours asked with OSC 4/10/11/12) to the
/// program, as a terminal does.
#[derive(Clone, Default)]
pub struct Listener(Arc<Mutex<(String, Vec<(usize, ColorReply)>)>>);
impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let mut held = self.0.lock().unwrap();
        match event {
            Event::PtyWrite(text) => held.0.push_str(&text),
            Event::ColorRequest(index, reply) => held.1.push((index, reply)),
            _ => {}
        }
    }
}

// xterm's 16 colours (xterm.js DEFAULT_ANSI_COLORS).
const ANSI: [u32; 16] = [0x2e3436, 0xcc0000, 0x4e9a06, 0xc4a000, 0x3465a4, 0x75507b, 0x06989a, 0xd3d7cf, 0x555753, 0xef2929, 0x8ae234, 0xfce94f, 0x729fcf,
    0xad7fa8, 0x34e2e2, 0xeeeeec];

/// Colour `index` of xterm's 256: the 16, the 6x6x6 cube, the 24 greys.
pub fn palette(index: u8) -> [u8; 3] {
    match index {
        0..=15 => { let v = ANSI[index as usize]; [(v >> 16) as u8, (v >> 8) as u8, v as u8] }
        16..=231 => {
            let steps = [0, 95, 135, 175, 215, 255];
            let i = (index - 16) as usize;
            [steps[i / 36 % 6], steps[i / 6 % 6], steps[i % 6]]
        }
        _ => { let v = 8 + 10 * (index - 232); [v, v, v] }
    }
}

/// The colour a program asking for colour `index` is told (xterm.js answers OSC 4/10/11/12 from its theme): one the
/// program set itself, else the palette, the screen's ink (10) and paper (11), the white cursor (12).
fn asked_color(index: usize, own: Option<Rgb>, (ink, paper): (Rgb, Rgb)) -> Rgb {
    own.unwrap_or_else(|| match index {
        0..=255 => { let [r, g, b] = palette(index as u8); Rgb { r, g, b } }
        257 => paper,
        258 => Rgb { r: 255, g: 255, b: 255 },
        _ => ink,
    })
}

/// The pool's dark paper (terminal-pool.js PAPERS.dark), until the screen of a terminal says its own.
const DARK: (Rgb, Rgb) = (Rgb { r: 0xf5, g: 0xf5, b: 0xf7 }, Rgb { r: 0x1a, g: 0x1a, b: 0x1e });

struct Session {
    token: u64,
    pty: Arc<dyn Pty>,
    pid: u32,
    registered_at: u64,
    output: String,
    last_output_at: Instant,
    /// The text of the visible screen (a hash) and when it last changed: a repaint of the same text is no change.
    shown: u64,
    changed_at: Instant,
    screen: Term<Listener>,
    parser: Processor,
    replies: Listener,
    /// Own (coop): who sees it from another Orkestri; and whether it is itself a terminal of another one, shown here.
    watchers: Vec<Watcher>,
    attached: bool,
}

#[derive(Default)]
struct State { sessions: HashMap<String, Session>, ended: VecDeque<(String, String)>, next: u64, themes: HashMap<String, (Rgb, Rgb)> }

pub struct Inner {
    state: Mutex<State>,
    provider: Option<Arc<dyn Provider>>,
    spawn: SpawnFn,
    on_data: OnData,
    on_exit: OnExit,
    now: Box<dyn Fn() -> u64 + Send + Sync>,
    wait_ms: u64,
    base_env: Vec<(String, String)>,
}

/// One logical line of the rendered screen. `rows`: screen rows joined into it (more than one only at a recorded
/// wrap). `open`: the line may not be whole (its last row is filled to the last column and the next row is not a
/// recorded continuation, or the cursor is still on it); what ends it must never be taken as complete.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line { pub text: String, pub rows: usize, pub open: bool }

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Left { pub pid: u32, pub reason: &'static str }

/// What stopping did. `shell_left`: true once the shell is gone, false if still there after the wait, None if unknown.
/// `ended`: ids the helper ended after confirming them. `left`: descendants still there and not ended.
/// `unconfirmed`: why the tree could not be trusted.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KillReport {
    pub terminal_id: String,
    pub closed: bool,
    pub shell_left: Option<bool>,
    pub ended: Vec<u32>,
    pub left: Vec<Left>,
    pub unconfirmed: Option<&'static str>,
}
impl KillReport {
    pub fn json(&self) -> serde_json::Value { serde_json::to_value(self).unwrap() }
}

/// The full path of a program given by name, from the search path of `env`, or None. Done here because the
/// terminal library's own lookup skips the last entry of the search path (node-pty/src/win/path_util.cc).
fn find_program(name: &str, env: &[(String, String)]) -> Option<String> {
    let list = env.iter().find(|(key, _)| key.eq_ignore_ascii_case("path")).map_or("", |(_, value)| value.as_str());
    list.split(if cfg!(windows) { ';' } else { ':' }).filter(|folder| !folder.is_empty()).map(|folder| Path::new(folder).join(name)).find(|candidate| candidate.is_file())
        .map(|candidate| candidate.to_string_lossy().into_owned())
}

/// A terminal never inherits the integration variables of another app (another Orkestri, or the old product it started
/// from); its own are given in `env`.
pub fn clean_env(env: &[(String, String)]) -> Vec<(String, String)> {
    let old = ork_store::old_name().to_ascii_uppercase();
    env.iter().filter(|(name, _)| { let upper = name.to_ascii_uppercase(); !(upper.starts_with("ORKESTRI_") || upper.starts_with(&old)) }).cloned().collect()
}

/// A hash of the characters of the visible rows (not their colours, not the cursor).
fn shown_text(screen: &Term<Listener>) -> u64 {
    use std::hash::{Hash, Hasher};
    let (grid, mut h) = (screen.grid(), std::collections::hash_map::DefaultHasher::new());
    for y in 0..grid.screen_lines() as i32 {
        for x in 0..grid.columns() {
            grid[GridLine(y)][Column(x)].c.hash(&mut h);
        }
    }
    h.finish()
}

/// A JS object assignment: an existing key keeps its place.
fn set(env: &mut Vec<(String, String)>, key: &str, value: String) {
    match env.iter_mut().find(|(name, _)| name == key) { Some(entry) => entry.1 = value, None => env.push((key.into(), value)) }
}

impl Session {
    fn new(token: u64, pty: Arc<dyn Pty>, pid: u32, registered_at: u64, cols: u16, rows: u16) -> Session {
        let replies = Listener::default();
        let config = Config { scrolling_history: SCREEN_ROWS_KEPT, ..Config::default() };
        Session { token, pty, pid, registered_at, output: String::new(), last_output_at: Instant::now(), shown: 0, changed_at: Instant::now(),
            screen: Term::new(config, &TermSize::new(cols as usize, rows as usize), replies.clone()), parser: Processor::new(), replies, watchers: vec![], attached: false }
    }
    fn tell(&self, seen: impl Fn() -> Seen) { for w in &self.watchers { (w.tell)(seen()); } }
    fn seen(&self) -> Seen {
        let grid = self.screen.grid();
        Seen::Screen { cols: grid.columns() as u16, rows: grid.screen_lines() as u16, data: ansi(&self.screen) }
    }
}

impl Inner {
    /// Own (coop): an attached terminal's whole screen, in its size.
    pub(crate) fn redraw(&self, id: &str, token: u64, cols: u16, rows: u16, data: &str) {
        if !(2..=500).contains(&cols) || !(1..=200).contains(&rows) { return; }
        {
            let mut state = self.state.lock().unwrap();
            let Some(session) = state.sessions.get_mut(id).filter(|s| s.token == token) else { return };
            let fresh = Session::new(token, session.pty.clone(), 0, 0, cols, rows);
            *session = Session { attached: true, shown: session.shown, changed_at: session.changed_at, ..fresh };
        }
        self.data(id, token, data);
    }

    pub(crate) fn data(&self, id: &str, token: u64, data: &str) {
        let (pty, replies) = {
            let mut state = self.state.lock().unwrap();
            let theme = state.themes.get(id).copied().unwrap_or(DARK);
            let Some(session) = state.sessions.get_mut(id).filter(|s| s.token == token) else { return };
            session.output.push_str(data);
            if session.output.len() > SCROLLBACK_BYTES { session.output = tail(&session.output, SCROLLBACK_BYTES).to_string(); }
            let full = session.screen.mode().contains(TermMode::ALT_SCREEN);
            session.parser.advance(&mut session.screen, data.as_bytes());
            // The screen is always current, as the JS one: a synchronized update is drawn at once.
            if session.parser.sync_timeout().pending_timeout() { session.parser.stop_sync(&mut session.screen); }
            session.last_output_at = Instant::now();
            let shown = shown_text(&session.screen);
            if shown != session.shown { (session.shown, session.changed_at) = (shown, session.last_output_at); }
            // What a full-screen program covered is not in the screen a watcher was given: it is sent as the program leaves.
            let left = full && !session.screen.mode().contains(TermMode::ALT_SCREEN);
            if !session.watchers.is_empty() { session.tell(|| if left { session.seen() } else { Seen::Output(data.into()) }); }
            let (mut text, asked) = std::mem::take(&mut *session.replies.0.lock().unwrap());
            for (index, reply) in asked { text.push_str(&reply(asked_color(index, session.screen.colors()[index], theme))); }
            if session.attached { return; } // the host's own screen answers the program
            (session.pty.clone(), text)
        };
        if !replies.is_empty() { pty.write(&replies); }
        (self.on_data)(id, data);
    }

    // The one exit path: the session is removed and the exit reported exactly once.
    pub(crate) fn finish(&self, id: &str, token: u64, code: Option<i64>) {
        let attached = {
            let mut state = self.state.lock().unwrap();
            if !state.sessions.get(id).is_some_and(|s| s.token == token) { return; }
            let session = state.sessions.remove(id).unwrap();
            session.tell(|| Seen::Ended(code));
            // What a terminal that has ended wrote last, kept until it starts again: its card still shows those lines.
            // Bounded: the last 64 KB of each, for at most 50 terminals, in memory and for this run only.
            state.ended.retain(|(ended, _)| ended != id);
            state.ended.push_back((id.to_string(), tail(&session.output, ENDED_BYTES).to_string()));
            if state.ended.len() > ENDED_TERMINALS { state.ended.pop_front(); }
            session.attached
        };
        if !attached { (self.on_exit)(id, code); }
    }
}

#[derive(Clone)]
pub struct Manager { inner: Arc<Inner> }

struct Tree { shell: Process, descendants: Vec<Process> }

impl Manager {
    pub fn new(options: ManagerOptions) -> Manager {
        Manager { inner: Arc::new(Inner {
            state: Mutex::default(),
            provider: options.provider,
            spawn: options.spawn.unwrap_or_else(|| Box::new(crate::conpty::spawn)),
            on_data: options.on_data,
            on_exit: options.on_exit,
            now: options.now,
            wait_ms: options.wait_ms,
            base_env: options.base_env.unwrap_or_else(|| std::env::vars().collect()),
        }) }
    }

    /// Starts the pseudo-terminal of a terminal; returns the shell's pid.
    pub fn start(&self, terminal_id: &str, spec: StartSpec) -> Result<u32, Error> {
        if terminal_id.is_empty() { return Err(Error::terminal("invalid-terminal-id", "")); }
        let mut state = self.inner.state.lock().unwrap();
        if state.sessions.contains_key(terminal_id) { return Err(Error::terminal("already-running", terminal_id)); }
        if spec.command.trim().is_empty() || js_len(&spec.command) > 500 { return Err(Error::terminal("invalid-command", "")); }
        if spec.args.len() > 50 || spec.args.iter().any(|arg| js_len(arg) > 2000) { return Err(Error::terminal("invalid-arguments", "")); }
        let (cols, rows) = (dimension(spec.cols, 2, 500)?, dimension(spec.rows, 1, 200)?);
        if !Path::new(&spec.cwd).is_dir() { return Err(Error::terminal("invalid-working-directory", &spec.cwd)); }
        let base = &self.inner.base_env;
        let program = if spec.command.contains(['\\', '/']) { spec.command.clone() } else { find_program(&spec.command, base).unwrap_or(spec.command.clone()) };
        let search_key = base.iter().find(|(name, _)| name.eq_ignore_ascii_case("path")).map_or("Path".to_string(), |(name, _)| name.clone());
        let mut env = clean_env(base);
        set(&mut env, "TERM", "xterm-256color".into());
        if let Some(first) = &spec.search_first {
            let rest = base.iter().find(|(name, _)| *name == search_key).map_or("", |(_, value)| value.as_str());
            set(&mut env, &search_key, format!("{first}{}{rest}", if cfg!(windows) { ";" } else { ":" }));
        }
        for (key, value) in &spec.env { set(&mut env, key, value.clone()); }
        state.next += 1;
        let token = state.next;
        let sink = Sink { inner: Arc::downgrade(&self.inner), id: terminal_id.into(), token };
        // The lock is held while the pseudo-terminal starts: what it writes at once waits for its session.
        let (pid, pty) = (self.inner.spawn)(&Spawn { program, args: spec.args, cols, rows, cwd: spec.cwd, env }, sink)
            .map_err(|error| Error { code: "spawn-failed".into(), message: format!("Orkestri terminal: spawn-failed ({error})") })?;
        state.sessions.insert(terminal_id.into(), Session::new(token, pty, pid, (self.inner.now)(), cols, rows));
        Ok(pid)
    }

    /// The rendered screen as logical lines, oldest first, at most the last `count` that hold text; None when the
    /// terminal is not running.
    pub fn logical_lines(&self, terminal_id: &str, count: usize) -> Option<Vec<Line>> {
        let state = self.inner.state.lock().unwrap();
        let screen = &state.sessions.get(terminal_id)?.screen;
        let grid = screen.grid();
        let (top, last_column) = (-(grid.history_size() as i32), Column(grid.columns() - 1));
        let mut lines: Vec<(String, i32, i32)> = Vec::new();
        let padded_or_rule = |y: i32| {
            let row = &grid[GridLine(y)];
            let cols = grid.columns();
            (cols > 1 && row[last_column].c.is_whitespace() && row[Column(cols - 2)].c.is_whitespace())
                || (0..cols).all(|x| matches!(row[Column(x)].c, '\u{2500}' | '\u{2501}' | '\u{2550}'))
        };
        for y in top..grid.screen_lines() as i32 {
            // A row continues the one above it when that one recorded a wrap at the edge. Own (owner report 2026-11-27,
            // BUGS #345): not when that row was padded to the edge with spaces (Codex fills its rows so) or is a rule
            // across the screen (Claude Code's input box): the terminal records a wrap for them too, yet the next row
            // is a new line, not text that went on.
            let continues = y > top && grid[GridLine(y - 1)][last_column].flags.contains(Flags::WRAPLINE) && !padded_or_rule(y - 1);
            if !continues || lines.is_empty() { lines.push((String::new(), y, y)); }
            let line = lines.last_mut().unwrap();
            for x in 0..grid.columns() {
                let cell = &grid[GridLine(y)][Column(x)];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) { continue; }
                line.0.push(cell.c);
                line.0.extend(cell.zerowidth().unwrap_or(&[]));
            }
            line.2 = y;
        }
        let cursor = grid.cursor.point.line.0;
        // The second half of a wide character has no text of its own.
        let filled = |y: i32| { let cell = &grid[GridLine(y)][last_column]; cell.flags.contains(Flags::WIDE_CHAR_SPACER) || !cell.c.is_whitespace() };
        let mut out: Vec<Line> = lines.into_iter()
            .map(|(text, first, last)| Line { text: text.trim_end().to_string(), rows: (last - first + 1) as usize, open: filled(last) || (first..=last).contains(&cursor) })
            .filter(|line| !line.text.is_empty()).collect();
        let skip = out.len().saturating_sub(count);
        out.drain(..skip);
        Some(out)
    }

    /// Reads the screen of a running terminal, for drawing it: grid cells, cursor, history.
    pub fn with_screen<R>(&self, terminal_id: &str, read: impl FnOnce(&Term<Listener>) -> R) -> Option<R> {
        self.inner.state.lock().unwrap().sessions.get(terminal_id).map(|session| read(&session.screen))
    }

    // The shell of a session and what descends from it (leaves first), or the reason they cannot be trusted.
    fn tree(&self, pid: u32, registered_at: u64) -> Result<Tree, &'static str> {
        let provider = self.inner.provider.as_ref().ok_or("no-helper")?;
        let facts = provider.snapshot(&[pid]).map_err(|_| "no-helper")?;
        if facts.partial.contains(&pid) { return Err("unreadable-tree"); }
        let shell = facts.processes.iter().find(|item| item.pid == pid).ok_or("shell-gone")?.clone();
        // A process created after this session was registered is another process on a reused id.
        if created_ms(&shell.creation_time) > registered_at as i128 { return Err("reused-pid"); }
        let mut by_parent: HashMap<u32, Vec<&Process>> = HashMap::new();
        for item in &facts.processes { by_parent.entry(item.ppid).or_default().push(item); }
        fn walk(parent: &Process, by_parent: &HashMap<u32, Vec<&Process>>, seen: &mut HashSet<u32>, out: &mut Vec<Process>) {
            for &child in by_parent.get(&parent.pid).map(Vec::as_slice).unwrap_or(&[]) {
                let older = child.creation_time.parse::<i128>().unwrap_or(0) < parent.creation_time.parse::<i128>().unwrap_or(0);
                if seen.contains(&child.pid) || older { continue; } // older than its parent: not its child
                seen.insert(child.pid);
                walk(child, by_parent, seen, out);
                out.push(child.clone()); // leaves first
            }
        }
        let mut descendants = Vec::new();
        walk(&shell, &by_parent, &mut HashSet::from([shell.pid]), &mut descendants);
        Ok(Tree { shell, descendants })
    }

    // Whether that very process (same id and creation time) is still there. When it cannot be asked, yes.
    fn present(&self, item: &Process) -> bool {
        self.inner.provider.as_ref().unwrap().snapshot(&[item.pid])
            .map_or(true, |facts| facts.processes.iter().any(|found| found.pid == item.pid && found.creation_time == item.creation_time))
    }

    pub fn kill(&self, terminal_id: &str) -> KillReport {
        let mut report = KillReport { terminal_id: terminal_id.into(), closed: false, shell_left: None, ended: vec![], left: vec![], unconfirmed: None };
        let Some((token, pty, pid, registered_at)) = self.inner.state.lock().unwrap().sessions.get(terminal_id).filter(|s| !s.attached)
            .map(|s| (s.token, s.pty.clone(), s.pid, s.registered_at)) else { return report };
        let known = self.tree(pid, registered_at);
        pty.kill();
        self.inner.finish(terminal_id, token, None);
        report.closed = true;
        let known = match known { Ok(known) => known, Err(reason) => { report.unconfirmed = Some(reason); return report; } };
        // The shell and what ran in it get the wait to leave by themselves. The wait is a fixed number of looks.
        for _ in 0..self.inner.wait_ms.div_ceil(POLL_MS).max(1) {
            report.shell_left = Some(!self.present(&known.shell));
            if report.shell_left == Some(true) { break; }
            std::thread::sleep(Duration::from_millis(POLL_MS));
        }
        let root = Root { pid: known.shell.pid, creation_time: known.shell.creation_time.clone() };
        for item in &known.descendants {
            if !self.present(item) { continue; } // left by itself
            // Once the shell is gone nothing below it is offered to the helper. The system keeps the object of an ended
            // process for as long as anything holds it (its console host does), and the helper can still read the shell's
            // identity from that object: it would end the first descendant and refuse the next, by timing alone.
            let stopped = report.shell_left != Some(true)
                && self.inner.provider.as_ref().unwrap().terminate(&Identity { pid: item.pid, creation_time: item.creation_time.clone(), exe: item.exe.clone() }, &root);
            if stopped { report.ended.push(item.pid); } else if self.present(item) { report.left.push(Left { pid: item.pid, reason: "not-confirmed" }); }
        }
        report
    }

    /// Own (coop): `tell` is given the screen of a running terminal now and all that changes it from then on, in order, on
    /// the terminal's own thread and under its lock: it only passes it on. What `unwatch` takes to end it.
    pub fn watch(&self, terminal_id: &str, tell: Tell) -> Option<u64> {
        let mut state = self.inner.state.lock().unwrap();
        state.next += 1;
        let key = state.next;
        let session = state.sessions.get_mut(terminal_id)?;
        tell(session.seen());
        session.watchers.push(Watcher { key, tell });
        Some(key)
    }
    pub fn unwatch(&self, terminal_id: &str, key: u64) {
        if let Some(session) = self.inner.state.lock().unwrap().sessions.get_mut(terminal_id) { session.watchers.retain(|w| w.key != key); }
    }

    /// Whether anyone elsewhere watches it.
    pub fn watched(&self, terminal_id: &str) -> bool { self.inner.state.lock().unwrap().sessions.get(terminal_id).is_some_and(|s| !s.watchers.is_empty()) }

    /// Own (coop): a terminal of another Orkestri shown here: no process, its screen fed through what this returns and
    /// what is typed into it given to `pty`. Never ended, harvested or counted as this computer's.
    pub fn attach(&self, terminal_id: &str, pty: Arc<dyn Pty>) -> Result<Feed, Error> {
        let mut state = self.inner.state.lock().unwrap();
        if state.sessions.contains_key(terminal_id) { return Err(Error::terminal("already-running", terminal_id)); }
        state.next += 1;
        let token = state.next;
        state.sessions.insert(terminal_id.into(), Session { attached: true, ..Session::new(token, pty, 0, 0, 80, 24) });
        Ok(Feed { inner: Arc::downgrade(&self.inner), id: terminal_id.into(), token })
    }
    /// An attached terminal no longer shown.
    pub fn detach(&self, terminal_id: &str) {
        let mut state = self.inner.state.lock().unwrap();
        if state.sessions.get(terminal_id).is_some_and(|s| s.attached) { state.sessions.remove(terminal_id); }
    }

    pub fn kill_all(&self) -> Vec<KillReport> {
        let ids: Vec<String> = self.inner.state.lock().unwrap().sessions.iter().filter(|(_, s)| !s.attached).map(|(id, _)| id.clone()).collect();
        std::thread::scope(|scope| ids.iter().map(|id| scope.spawn(|| self.kill(id))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect())
    }

    /// The ink and paper the screen of a terminal is drawn in: what a program asking for them (OSC 10/11) is told.
    pub fn set_theme(&self, terminal_id: &str, ink: [u8; 3], paper: [u8; 3]) {
        let rgb = |[r, g, b]: [u8; 3]| Rgb { r, g, b };
        self.inner.state.lock().unwrap().themes.insert(terminal_id.into(), (rgb(ink), rgb(paper)));
    }

    pub fn is_running(&self, terminal_id: &str) -> bool { self.inner.state.lock().unwrap().sessions.contains_key(terminal_id) }
    pub fn list(&self) -> Vec<String> { self.inner.state.lock().unwrap().sessions.keys().cloned().collect() }
    pub fn pid(&self, terminal_id: &str) -> Option<u32> { self.inner.state.lock().unwrap().sessions.get(terminal_id).filter(|s| !s.attached).map(|s| s.pid) }
    pub fn scrollback(&self, terminal_id: &str) -> String {
        let state = self.inner.state.lock().unwrap();
        state.sessions.get(terminal_id).map(|s| s.output.clone())
            .or_else(|| state.ended.iter().find(|(id, _)| id == terminal_id).map(|(_, output)| output.clone())).unwrap_or_default()
    }
    /// Milliseconds since the terminal last wrote anything, or None when it is not running.
    pub fn quiet_ms(&self, terminal_id: &str) -> Option<u64> {
        self.inner.state.lock().unwrap().sessions.get(terminal_id).map(|s| s.last_output_at.elapsed().as_millis() as u64)
    }
    /// Own (owner report 2026-11-22, BUGS #140): milliseconds since the text of its visible screen last changed, or None
    /// when it is not running. An agent waiting at its prompt that repaints the same screen (a cursor, a status line
    /// drawn again) is still; one that streams, ticks a timer or turns a spinner is not. What "working" is read from.
    pub fn still_ms(&self, terminal_id: &str) -> Option<u64> {
        self.inner.state.lock().unwrap().sessions.get(terminal_id).map(|s| s.changed_at.elapsed().as_millis() as u64)
    }
    pub fn write(&self, terminal_id: &str, data: &str) -> Result<(), Error> {
        if js_len(data) > 100000 { return Err(Error::terminal("invalid-data", "")); }
        let pty = self.inner.state.lock().unwrap().sessions.get(terminal_id).map(|s| s.pty.clone()).ok_or_else(|| Error::terminal("not-running", terminal_id))?;
        pty.write(data);
        Ok(())
    }
    pub fn resize(&self, terminal_id: &str, cols: i64, rows: i64) -> Result<(), Error> {
        let (cols, rows) = (dimension(cols, 2, 500)?, dimension(rows, 1, 200)?);
        let pty = {
            let mut state = self.inner.state.lock().unwrap();
            let Some(session) = state.sessions.get_mut(terminal_id) else { return Ok(()) };
            // The screen follows the pseudo-terminal, or it would wrap rows at another column than the program does.
            if session.attached { return Ok(()); } // the host's size
            session.screen.resize(TermSize::new(cols as usize, rows as usize));
            if !session.watchers.is_empty() { session.tell(|| session.seen()); }
            session.pty.clone()
        };
        pty.resize(cols, rows);
        Ok(())
    }
}
