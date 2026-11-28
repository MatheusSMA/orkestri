#![cfg_attr(windows, windows_subsystem = "windows")]
//! OrkestriSetup.exe: installs the packed app (dist/orkestri, embedded by build.rs) for the current user into
//! %LOCALAPPDATA%\Programs\Orkestri\orkestri-next (or `<folder>\Orkestri\orkestri-next` for a folder the person picks; an
//! upgrade stays where the install it replaces is), with Start Menu and Desktop shortcuts and an entry in Installed apps.
//! Copied into that root as uninstall.exe, it uninstalls. The data (`profiles`, beside the app folder) is made by the app
//! and never touched unless the user asks the uninstaller to delete it. Its window is the library's (lib.rs).
//! `/S`: silent. `--root <dir>` (tests only): installs there as "Orkestri (teste)", shortcuts under <dir>\shortcuts.

// Own (BUGS #353): the installer is Windows' own; Linux runs the AppImage as it is.
#[cfg(not(windows))]
fn main() {
    eprintln!("OrkestriSetup is for Windows; on Linux run the Orkestri AppImage.");
}

#[cfg(windows)]
mod setup_windows;
#[cfg(windows)]
fn main() {
    setup_windows::main()
}
