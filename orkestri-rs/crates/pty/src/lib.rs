//! Port of orkestri/desktop/pty/* (manager, terminal-service), desktop/activity.cjs and desktop/resume/*.
//! Pseudo-terminals are ConPTY; the screen of each terminal is an alacritty_terminal `Term`.
pub mod activity;
mod conpty;
#[cfg(unix)]
mod unixpty;
pub mod manager;
#[cfg(test)]
mod manager_tests;
pub mod resume;
#[cfg(test)]
#[allow(clippy::type_complexity)]
mod resume_tests;
pub mod service;
#[cfg(test)]
mod service_tests;
#[cfg(test)]
#[allow(clippy::type_complexity)]
mod testkit;
pub mod watch;
pub mod wsl;

pub use alacritty_terminal;
pub use manager::{KillReport, Left, Line, Listener, Manager, ManagerOptions, Pty, Sink, Spawn, SpawnFn, StartSpec};
pub use ork_proc::{Helper, Identity, Process, Provider, Root, Snapshot};
pub use resume::{Decided, Harvested, Resume};
pub use service::{Host, ServiceOptions, TerminalResume, TerminalService};

/// A refusal as the bridge carries it: `{ code, detail }`. `message` is the JS error's message.
#[derive(Clone, Debug, PartialEq)]
pub struct Error { pub code: String, pub message: String }

impl Error {
    /// `Orkestri terminal: <code> (<detail>)`, as the JS `fail` / `refuse`.
    pub fn terminal(code: &str, detail: &str) -> Self {
        let detail = if detail.is_empty() { String::new() } else { format!(" ({detail})") };
        Error { code: code.into(), message: format!("Orkestri terminal: {code}{detail}") }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.message) }
}
impl std::error::Error for Error {}
