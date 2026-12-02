#!/usr/bin/env bash
# Build and package the ICON emulator for Windows (arch: x64, x86, arm64):
#   ICON-emu-cli-windows-<arch>-<version>.zip    icon-cli.exe and icon-ci.exe
#   ICON-emu-gui-windows-<arch>-<version>.zip    the desktop app, icon-win32.exe
#   ICON-emu-Setup-windows-<arch>-<version>.exe  the app's installer (Inno Setup)
# Each with the bundled Rel 2.11 boot ROM beside the programs.
#
#   scripts/dist/package-windows.sh [options]
#
# Run from Git Bash (as CI does). Needs 7z or zip, and Inno Setup 6 for the
# installer (set ISCC to its compiler; without one the installer is skipped,
# unless REQUIRE_INSTALLER=1). The control socket is an AF_UNIX socket, which
# Windows has from Windows 10 version 1803.
source "$(dirname "$0")/lib.sh"

parse_common_args "$@"
set -- ${REST[@]+"${REST[@]}"}
case "${1:-}" in
    -h|--help) sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'; common_usage; exit 0 ;;
    "") ;;
    *) die "unknown option: $1" ;;
esac
case "$TARGET" in
    x86_64-pc-windows-*)  ARCH=x64 ;;
    i686-pc-windows-*)    ARCH=x86 ;;
    aarch64-pc-windows-*) ARCH=arm64 ;;
    *) die "package-windows.sh does not package $TARGET" ;;
esac

WORK=$(stage_dir)
GUI_WORK=$(stage_dir)
trap 'rm -rf "$WORK" "$GUI_WORK"' EXIT

zip_up() {  # <archive> <dir> <member>...
    local archive="$1" dir="$2"; shift 2
    rm -f "$archive"
    if command -v 7z >/dev/null 2>&1; then
        (cd "$dir" && 7z a -tzip -bd "$archive" "$@" >/dev/null)
    else
        need zip
        (cd "$dir" && zip -q "$archive" "$@")
    fi
    verify_members "$archive" "$@"
}

# ---- The command-line programs.
build_cli "$TARGET"
EXES=()
for b in "${CLI_BINS[@]}"; do
    cp "$(release_dir "$TARGET")/$b.exe" "$WORK/$b.exe"
    EXES+=("$b.exe")
done
stage_cli_extras "$WORK"
zip_up "$OUT_DIR/${PRODUCT}-cli-windows-${ARCH}-${VERSION}.zip" "$WORK" "${EXES[@]}" "${CLI_EXTRAS[@]}"

# ---- The desktop app: icon-win32.exe and what it needs beside it.
build_app "$TARGET" icon-win32
GUI_BIN="$(release_dir "$TARGET")/icon-win32.exe"
[ -f "$GUI_BIN" ] || die "$GUI_BIN was not built"
cp "$GUI_BIN" "$GUI_WORK/icon-win32.exe"
cp "$(bundled_rom)" "$GUI_WORK/$ROM_NAME"
cp LICENSE "$GUI_WORK/LICENSE"
cp THIRD_PARTY.md "$GUI_WORK/THIRD_PARTY.md"
GUI_MEMBERS=(icon-win32.exe "$ROM_NAME" LICENSE THIRD_PARTY.md)
zip_up "$OUT_DIR/${PRODUCT}-gui-windows-${ARCH}-${VERSION}.zip" "$GUI_WORK" "${GUI_MEMBERS[@]}"

# ---- Its installer.
ISCC="${ISCC:-/c/Program Files (x86)/Inno Setup 6/ISCC.exe}"
if [ -f "$ISCC" ] || command -v "$ISCC" >/dev/null 2>&1; then
    group_start "installer ($ARCH)"
    SETUP="${PRODUCT}-Setup-windows-${ARCH}-${VERSION}"
    winpath() { cygpath -w "$1"; }
    # Git Bash rewrites arguments that look like POSIX paths, and ISCC's /D,
    # /O and /F switches do; without this it takes them for script names.
    MSYS2_ARG_CONV_EXCL='*' "$ISCC" /Q "/DMyAppVersion=$VERSION" "/DTargetArch=$ARCH" \
        "/DSourceDir=$(winpath "$GUI_WORK")" \
        "/O$(winpath "$OUT_DIR")" "/F$SETUP" \
        "$(winpath "$DIST_ROOT/scripts/dist/icon-emu.iss")"
    [ -s "$OUT_DIR/$SETUP.exe" ] || die "the installer was not produced"
    group_end
elif [ "${REQUIRE_INSTALLER:-0}" = 1 ]; then
    die "Inno Setup's compiler was not found at '$ISCC' (choco install innosetup, or set ISCC)"
else
    warn "Inno Setup not found ('$ISCC'): no installer this time"
fi

log "done:"; ls -lh "$OUT_DIR" >&2
