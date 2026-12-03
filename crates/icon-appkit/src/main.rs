//! The ICON emulator's native macOS app: a pure view over
//! `icon_gui_core::controller`, laid out after IRIS's AppKit shell (machines
//! on the left, the selected machine's screen on the right).
//!
//! Nothing here emulates or decides anything: it renders, maps input to
//! actions and carries out effects.

#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod display;
#[cfg(target_os = "macos")]
mod effects;
#[cfg(target_os = "macos")]
mod files_window;
#[cfg(target_os = "macos")]
mod form;
#[cfg(target_os = "macos")]
mod glyphs;
#[cfg(target_os = "macos")]
mod keys;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "macos")]
mod panels;
#[cfg(target_os = "macos")]
mod printer_window;
#[cfg(target_os = "macos")]
mod props_window;
#[cfg(target_os = "macos")]
mod shot;
#[cfg(target_os = "macos")]
mod toolbar;
#[cfg(target_os = "macos")]
mod ui;
#[cfg(target_os = "macos")]
mod window;

#[cfg(target_os = "macos")]
fn main() {
    app::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("icon-appkit runs on macOS only.");
}
