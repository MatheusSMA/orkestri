//! `orkestri computer`: Windows' own calls (computer_win.rs), or the X11 tools on Linux (computer_unix.rs, BUGS #353).
#[cfg(windows)]
#[path = "computer_win.rs"]
mod imp;
#[cfg(unix)]
#[path = "computer_unix.rs"]
mod imp;
pub use imp::{USAGE, run};
