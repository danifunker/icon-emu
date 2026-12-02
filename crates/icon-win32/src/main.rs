//! The ICON emulator's native Windows app: a pure view over
//! `icon_gui_core::controller`, laid out like the macOS app (machines on the
//! left, the selected machine's screen on the right) and built after IRIS's
//! Win32 shell.
//!
//! Nothing here emulates or decides anything: it renders, maps input to
//! actions and carries out effects. Win32 and its common controls for the
//! windows, menus and dialogs; GDI for what is drawn.

// A release build is a Windows program with no console behind it; a debug
// build keeps the console for the script hook's output.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod display;
#[cfg(windows)]
mod effects;
#[cfg(windows)]
mod files;
#[cfg(windows)]
mod form;
#[cfg(windows)]
mod glyphs;
#[cfg(windows)]
mod keys;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod nvram;
#[cfg(windows)]
mod panels;
#[cfg(windows)]
mod printer;
#[cfg(windows)]
mod shot;
#[cfg(windows)]
mod uia;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() {
    std::process::exit(app::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("icon-win32 runs on Windows; use icon-appkit on macOS.");
}
