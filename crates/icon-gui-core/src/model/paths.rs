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

/// What the buttons and menus that call [`reveal`] say.
pub const REVEAL_LABEL: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in Explorer"
} else {
    "Open Its Folder"
};

/// Show `path` in the host's file manager: selected in its folder on macOS
/// and Windows, its folder opened elsewhere.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    use std::process::Command;
    let mut cmd;
    if cfg!(target_os = "macos") {
        cmd = Command::new("open");
        cmd.arg("-R").arg(path);
    } else if cfg!(windows) {
        cmd = Command::new("explorer");
        cmd.arg("/select,").arg(path);
    } else {
        cmd = Command::new("xdg-open");
        cmd.arg(path.parent().unwrap_or(path));
    }
    let mut child = cmd.spawn()?;
    // Waited for elsewhere, so it leaves no zombie and the window never stalls.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// The ROM file a release ships (scripts/dist/lib.sh ROM_NAME).
pub const BUNDLED_ROM: &str = "icon1_rom_rel2.11_combined.bin";

/// The boot ROM shipped with this build, if there is one: beside the
/// program (a plain archive), in a macOS app's `Contents/Resources`, in
/// `share/icon-emu` beside a Linux `bin` (`/usr/share/icon-emu` for the deb,
/// rpm and Arch packages), or inside a running AppImage (`$APPDIR`).
pub fn bundled_rom() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok().and_then(|e| e.canonicalize().ok());
    let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
    rom_in(exe.as_deref(), appdir.as_deref())
}

/// Where [`bundled_rom`] looks, for a program at `exe` (and an AppImage
/// mounted at `appdir`).
fn rom_places(exe: Option<&Path>, appdir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = exe.and_then(Path::parent) {
        out.push(dir.join(BUNDLED_ROM));
        out.push(dir.join("../Resources").join(BUNDLED_ROM));
        out.push(dir.join("../share/icon-emu").join(BUNDLED_ROM));
        // A cargo build (target/release, target/debug): where the dist
        // scripts download it, target/rom.
        out.push(dir.join("../rom").join(BUNDLED_ROM));
    }
    // quick-sharun runs the program from the AppImage's own `shared/bin`,
    // and its files sit under `$APPDIR/share`.
    if let Some(app) = appdir {
        out.push(app.join("share/icon-emu").join(BUNDLED_ROM));
        out.push(app.join("usr/share/icon-emu").join(BUNDLED_ROM));
    }
    out
}

fn rom_in(exe: Option<&Path>, appdir: Option<&Path>) -> Option<PathBuf> {
    rom_places(exe, appdir).into_iter().find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rom_is_found_beside_the_program_in_share_or_in_the_appimage() {
        let t = std::env::temp_dir().join(format!("icon-rom-{}", std::process::id()));
        let put = |p: &Path| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"rom").unwrap();
        };
        // A tarball: beside the program.
        let tar = t.join("tar");
        put(&tar.join(BUNDLED_ROM));
        assert_eq!(rom_in(Some(&tar.join("icon-gtk")), None), Some(tar.join(BUNDLED_ROM)));
        // A package: /usr/bin and /usr/share/icon-emu.
        let usr = t.join("usr");
        put(&usr.join("share/icon-emu").join(BUNDLED_ROM));
        // (`bin/..` resolves only where `bin` exists.)
        std::fs::create_dir_all(usr.join("bin")).unwrap();
        assert_eq!(rom_in(Some(&usr.join("bin/icon-gtk")), None), Some(usr.join("bin/../share/icon-emu").join(BUNDLED_ROM)));
        // An AppImage: the program elsewhere, the ROM under $APPDIR/share.
        let app = t.join("AppDir");
        put(&app.join("share/icon-emu").join(BUNDLED_ROM));
        assert_eq!(rom_in(Some(&app.join("shared/bin/icon-gtk")), Some(&app)), Some(app.join("share/icon-emu").join(BUNDLED_ROM)));
        assert_eq!(rom_in(Some(&t.join("nowhere/icon-gtk")), None), None);
        let _ = std::fs::remove_dir_all(&t);
    }
}
