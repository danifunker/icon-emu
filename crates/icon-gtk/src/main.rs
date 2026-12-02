//! The ICON emulator's native Linux app: a pure view over
//! `icon_gui_core::controller`, laid out like the macOS and Windows apps
//! (networks and their machines on the left, the selected machine's summary
//! or screen on the right, the status bar's lights underneath) and built
//! after IRIS's GTK shell.
//!
//! Nothing here emulates or decides anything: it renders the view models,
//! maps input to actions and carries out effects. GTK 4 and libadwaita for
//! the windows; the shared SVG icon set drawn with resvg.

#[cfg(target_os = "linux")]
mod app;
#[cfg(target_os = "linux")]
mod capture;
#[cfg(target_os = "linux")]
mod display;
#[cfg(target_os = "linux")]
mod effects;
#[cfg(target_os = "linux")]
mod files;
#[cfg(target_os = "linux")]
mod form;
#[cfg(target_os = "linux")]
mod glyphs;
#[cfg(target_os = "linux")]
mod keys;
#[cfg(target_os = "linux")]
mod menu;
#[cfg(target_os = "linux")]
mod nvram;
#[cfg(target_os = "linux")]
mod panels;
#[cfg(target_os = "linux")]
mod printer;
#[cfg(target_os = "linux")]
mod style;
#[cfg(target_os = "linux")]
mod window;

#[cfg(target_os = "linux")]
fn main() -> gtk4::glib::ExitCode {
    app::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("icon-gtk is the Linux app; use icon-appkit on macOS and icon-win32 on Windows.");
}
