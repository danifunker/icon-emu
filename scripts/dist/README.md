# Distribution builds

Every file a release publishes is made by a script in this directory, as in
IRIS. The GitHub workflows install toolchains and call these scripts with
explicit options, so a local run with the same options produces the same
files. Output goes to `dist/` unless you pass `--out`.

| Script | Makes |
|---|---|
| `package-macos.sh` | `ICON-emu-gui-macos-universal-V.dmg` and `.zip` (the desktop app, "ICON Emulator.app") and `ICON-emu-cli-macos-universal-V.tar.gz` (`icon-cli`, `icon-ci`), all universal; signs and notarizes when credentials are set |
| `macos-app.sh` | just the app bundle around an `icon-appkit` binary: Info.plist, the icon, the ROM in `Contents/Resources` |
| `package-linux.sh` | `ICON-emu-cli-linux-{x64,arm64}-V.tar.gz` |
| `package-windows.sh` | `ICON-emu-cli-windows-{x64,x86,arm64}-V.zip`, the desktop app as `ICON-emu-gui-windows-{x64,x86,arm64}-V.zip` (`icon-win32.exe`) and its installer `ICON-emu-Setup-windows-{x64,x86,arm64}-V.exe` (Inno Setup, from `icon-emu.iss`; run from Git Bash) |
| `smoke-test.sh ARCHIVE` | unpacks an archive and checks that it runs here: the server finds the bundled ROM, `icon-ci` reaches it, the ROM runs its diagnostics. For the macOS app, runs it with its `ICON_APPKIT_SCRIPT` test hook and checks the ROM draws its screen; for the Windows app, the same with `ICON_WIN32_SCRIPT`, keeping window shots in `$SMOKE_SHOTS` |
| `version.sh` | the version string: `nightly.YYYY.MM.DD`, `X.Y.Z`, or `dev.<commit>` |
| `release-notes.sh` | the release body with the downloads table, and the list of expected files |
| `publish-github.sh` | replaces a GitHub release with the files in a directory (IRIS's, unchanged) |

The app's icon is `crates/icon-appkit/assets/AppIcon.icns`, made from the
web page's icon by `crates/icon-appkit/assets/make-icon.sh` (committed, so
packaging needs no ImageMagick). The Windows app's is
`crates/icon-win32/assets/AppIcon.ico`, made by `make-icon.py` beside it
(Python and Pillow; also committed).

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
  and checks that every file the downloads table links to exists. It runs on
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
