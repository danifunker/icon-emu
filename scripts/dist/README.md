# Distribution builds

Every file a release publishes is made by a script in this directory, as in
IRIS. The GitHub workflows install toolchains and call these scripts with
explicit options, so a local run with the same options produces the same
files. Output goes to `dist/` unless you pass `--out`.

| Script | Makes |
|---|---|
| `package-macos.sh` | `ICON-emu-gui-macos-universal-V.dmg` and `.zip` (the desktop app, "ICON Emulator.app") and `ICON-emu-cli-macos-universal-V.tar.gz` (`icon-cli`, `icon-ci`), all universal; signs and notarizes when credentials are set |
| `macos-app.sh` | just the app bundle around an `icon-appkit` binary: Info.plist, the icon, the ROM in `Contents/Resources` |
| `package-linux.sh` | the Linux desktop app (`icon-gtk`, GTK 4 and libadwaita) as `ICON-emu-gui-linux-{x64,arm64,riscv64}-V.deb` and `.rpm` (package `icon-emu`), `.pkg.tar.zst` (Arch) and, with `--formats tar`, a plain `.tar.gz`; and `ICON-emu-cli-linux-{x64,arm64,riscv64}-V.tar.gz` (`icon-cli`, `icon-ci`). `--formats deb,rpm,pkg,tar` picks the app's formats (default `deb,rpm,pkg`); `--target riscv64gc-unknown-linux-gnu` cross-builds |
| `appimage.sh` | `ICON-emu-gui-linux-{x64,arm64}-V.AppImage`, with quick-sharun from Anylinux-AppImages; run as root in the `ghcr.io/pkgforge-dev/archlinux` container (`--install-deps` installs what it needs) |
| `package-windows.sh` | `ICON-emu-cli-windows-{x64,x86,arm64}-V.zip`, the desktop app as `ICON-emu-gui-windows-{x64,x86,arm64}-V.zip` (`icon-win32.exe`) and its installer `ICON-emu-Setup-windows-{x64,x86,arm64}-V.exe` (Inno Setup, from `icon-emu.iss`; run from Git Bash) |
| `smoke-test.sh ARCHIVE` | unpacks an archive and checks that it runs here: the server finds the bundled ROM, `icon-ci` reaches it, the ROM runs its diagnostics. For the macOS app, runs it with its `ICON_APPKIT_SCRIPT` test hook and checks the ROM draws its screen; for the Windows app, the same with `ICON_WIN32_SCRIPT`; for the Linux app (AppImage, `.deb`, `.rpm`, GUI tarball), the same with `ICON_GTK_SCRIPT` under `xvfb-run` and `dbus-run-session` with a temporary HOME. Window shots go to `$SMOKE_SHOTS`; `SMOKE_EMULATOR=qemu-riscv64` runs the programs under qemu-user |
| `web-check.sh` | nothing to ship: builds the web page's WebAssembly module as `pages.yml` does, checks that every name `web/app.js` takes from it (imports and `Network` methods) still exists, and boots the fileserver's ROM in it under Node (`web-boot.mjs`) to its diagnostics screen. `--out DIR` also leaves a servable copy of the page. Needs Node and `wasm-bindgen` at the version in `Cargo.lock` |
| `version.sh` | the version string: `nightly.YYYY.MM.DD`, `X.Y.Z`, or `dev.<commit>` |
| `release-notes.sh` | the release body with the downloads table, and the list of expected files |
| `publish-github.sh` | replaces a GitHub release with the files in a directory (IRIS's, unchanged) |

The app's icon is `crates/icon-appkit/assets/AppIcon.icns`, made from the
web page's icon by `crates/icon-appkit/assets/make-icon.sh` (committed, so
packaging needs no ImageMagick). The Windows app's is
`crates/icon-win32/assets/AppIcon.ico`, made by `make-icon.py` beside it
(Python and Pillow; also committed). The Linux app's hicolor icons are
`crates/icon-gtk/assets/icon-{64,128,256}.png`, made by `make-icon.py`
beside them, and its menu entry is `crates/icon-gtk/icon-gtk.desktop`.

The Linux packages install the app as `/usr/bin/icon-gtk` and the ROM as
`/usr/share/icon-emu/icon1_rom_rel2.11_combined.bin`, where the app looks
(`../share/icon-emu` from its own folder); the AppImage carries it in
`share/icon-emu` inside itself (found through `$APPDIR`), and the GUI
tarball beside `icon-gtk`. deb and rpm versions need a leading digit, so a
nightly is packaged as `0~nightly.YYYY.MM.DD` and a dev build as
`0~dev.<commit>` (a release sorts above both). `package-linux.sh` checks
what it made: the deb's Architecture and its resolved Depends (libc6 and
libgtk-4, no `-cross` package), the rpm's arch and that it installs
`/usr/bin/icon-gtk`, that both carry the very binary built (`same_binary`,
a sha256), the Arch package's `.PKGINFO` (`depend = gtk4`, `libadwaita`),
and every tarball's members.

The Windows app and its installer carry the ROM beside `icon-win32.exe`,
where the app looks for it (`icon_gui_core::model::paths::bundled_rom`).
The installer needs Inno Setup 6 (`choco install innosetup`; `ISCC` names
another compiler); without it `package-windows.sh` skips the installer with
a warning, unless `REQUIRE_INSTALLER=1` (as in CI).

Every command-line archive holds the two programs, the **Rel 2.11 boot ROM**
(`icon1_rom_rel2.11_combined.bin`), `LICENSE`, `THIRD_PARTY.md`, and
`docs/HEADLESS.md` as `README.md`. The ROM is never in git: `lib.sh` downloads
it from the `rom-rel2.11` release into `target/rom/` and checks its SHA-1.
`ICON_DIST_ROM=FILE` uses a local copy instead. The programs look for it
beside themselves (see `crates/icon-cli/src/host.rs`); `--rom` and `ICON_ROM`
still override it.

The packaging scripts take the same options:

```
--version V          default dev.<commit>
--target TRIPLE      default the host (package-macos.sh always builds both slices)
--out DIR            default dist/
--skip-build         package what is already in target/
```

Examples:

```
scripts/dist/package-macos.sh
scripts/dist/smoke-test.sh dist/ICON-emu-cli-macos-universal-dev.*.tar.gz
scripts/dist/package-linux.sh --version 1.2.3
```

## Workflows

- `build.yml` builds every archive on its own platform, smoke-tests it there,
  and checks that every file the downloads table links to exists. Its Web
  page job runs `web-check.sh`, so a change that would break the page fails
  here rather than when `pages.yml` publishes from `main`. It runs on
  pull requests that change the code or the packaging; run it by hand to test
  any other branch.
- `nightly.yml` runs daily at 05:00 UTC, builds `main` as
  `nightly.YYYY.MM.DD`, and replaces the single `nightly` pre-release. It skips
  the day when `main` has not moved.
- `release.yml` runs when a `vX.Y.Z` tag is pushed and publishes release
  `X.Y.Z`.

Windows x86 is built and tested on the x64 runner, Windows arm64 on
`windows-11-arm`, Linux arm64 on `ubuntu-24.04-arm`. The Linux archives need
the glibc of Ubuntu 24.04 or later.

Linux, as IRIS does it, in three jobs:

- `linux` (x64 on `ubuntu-24.04`, arm64 on `ubuntu-24.04-arm`) makes the
  deb, rpm and Arch package and the CLI archive, and smoke-tests the deb's
  app and the CLI.
- `appimage` (x64 and arm64) builds the AppImage in the Arch container and
  smoke-tests it (extracted with `--appimage-extract`).
- `riscv64`, "Linux riscv64 (cross)": no GitHub runner is riscv64, so it
  cross-compiles in a `debian:trixie` container with the `:riscv64` GTK,
  libadwaita and ALSA development packages installed beside the host's,
  and makes the deb, rpm, GUI tarball and CLI archive (no AppImage: the
  sharun tooling has no riscv64 path). It checks that the programs are
  RISC-V (`file`), then smoke-tests the CLI archive and the GUI tarball
  under `qemu-riscv64` (user-mode emulation against the same multiarch
  libraries), the app under Xvfb with GTK's cairo renderer and a longer
  wait for the ROM's screen.

## macOS signing and notarization

`build.yml` signs and notarizes the macOS app and programs when these
repository secrets exist, and falls back to ad-hoc signing
with a warning when they do not:

| Secret | What it is |
|---|---|
| `MACOS_CERTIFICATE` | base64 of a .p12 holding the **Developer ID Application** certificate and its private key |
| `MACOS_CERTIFICATE_PWD` | the .p12 password |
| `MACOS_NOTARIZE_API_KEY_ID`, `MACOS_NOTARIZE_API_ISSUER`, `MACOS_NOTARIZE_API_KEY` | App Store Connect API key used for notarization: its key ID, issuer ID, and the .p8 file (its text as it is, or base64 of it). IRIS's names, `APP_STORE_CONNECT_KEY_ID` / `_ISSUER_ID` / `_PRIVATE_KEY`, work too |
| `MACOS_NOTARIZE_APPLE_ID`, `MACOS_NOTARIZE_PASSWORD`, `MACOS_TEAM_ID` | alternative to the API key: Apple ID, app-specific password, team ID |

Locally, `package-macos.sh` reads `MACOS_SIGN_IDENTITY` and either
`NOTARY_KEY_ID`/`NOTARY_ISSUER_ID`/`NOTARY_KEY_PATH` or
`NOTARY_APPLE_ID`/`NOTARY_PASSWORD`/`NOTARY_TEAM_ID`.
