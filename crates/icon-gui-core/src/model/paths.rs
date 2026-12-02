//! Where the app keeps its files, and where a release keeps the boot ROM.

use std::path::{Path, PathBuf};

/// The app's own folder: settings and the like (never the user's disk
/// images, which stay where the user put them).
///
/// - macOS: `~/Library/Application Support/ICON Emulator`
/// - Windows: `%APPDATA%\ICON Emulator`
/// - elsewhere: `$XDG_DATA_HOME/icon-emu` (`~/.local/share/icon-emu`)
pub fn data_dir() -> PathBuf {
    let home = || std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/ICON Emulator")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(home).join("ICON Emulator")
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share")).join("icon-emu")
    }
}

/// The ROM file a release ships (scripts/dist/lib.sh ROM_NAME).
pub const BUNDLED_ROM: &str = "icon1_rom_rel2.11_combined.bin";

/// The boot ROM shipped with this build, if there is one: beside the
/// program, in a macOS app's `Contents/Resources`, or in `share/icon-emu`
/// beside a Linux `bin` (the same places `icon-cli` looks).
pub fn bundled_rom() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let dir = exe.parent().map(Path::to_path_buf)?;
    [dir.join(BUNDLED_ROM), dir.join("../Resources").join(BUNDLED_ROM), dir.join("../share/icon-emu").join(BUNDLED_ROM)]
        .into_iter()
        .find(|p| p.is_file())
}
