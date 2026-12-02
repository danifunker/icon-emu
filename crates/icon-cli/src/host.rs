//! Host-specific defaults shared by `icon-cli` and `icon-ci`: the control
//! socket and where to find the boot ROM.

use std::path::{Path, PathBuf};

/// The version a distribution build is stamped with (scripts/dist/version.sh
/// sets RELEASE_VERSION); "dev" for a build from a checkout.
pub const VERSION: &str = match option_env!("RELEASE_VERSION") {
    Some(v) => v,
    None => "dev",
};

#[cfg(unix)]
#[allow(unused_imports)]
pub use std::os::unix::net::{UnixListener, UnixStream};
// Windows 10 1803 and later have AF_UNIX sockets; std only exposes them on Unix.
#[cfg(windows)]
#[allow(unused_imports)]
pub use uds_windows::{UnixListener, UnixStream};

/// The control socket when neither `--socket` nor `ICON_CI_SOCKET` names one.
pub fn default_socket() -> String {
    if cfg!(windows) {
        std::env::temp_dir().join("icon.sock").to_string_lossy().into_owned()
    } else {
        "/tmp/icon.sock".into()
    }
}

/// The ROM file the release archives ship next to the programs.
pub const BUNDLED_ROM: &str = "icon1_rom_rel2.11_combined.bin";

/// The boot ROM to use when no `--rom` is given: `ICON_ROM`, else the ROM
/// shipped with a release build (beside the program, in a macOS app's
/// Resources, or in `share/icon-emu` beside a Linux `bin`), else the
/// research checkout a developer machine has.
#[allow(dead_code)]
pub fn default_rom() -> String {
    if let Ok(p) = std::env::var("ICON_ROM") {
        return p;
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.canonicalize().ok()).and_then(|e| e.parent().map(Path::to_path_buf)) {
        let candidates: [PathBuf; 3] = [dir.join(BUNDLED_ROM), dir.join("../Resources").join(BUNDLED_ROM), dir.join("../share/icon-emu").join(BUNDLED_ROM)];
        if let Some(found) = candidates.iter().find(|p| p.is_file()) {
            return found.to_string_lossy().into_owned();
        }
    }
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    format!("{home}/repos/icon_icon2_research/firmware/ICON1/icon1_rom_combined.bin")
}
