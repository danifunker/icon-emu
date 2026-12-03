#!/usr/bin/env bash
# Unpack an archive and check that it runs on this machine: icon-cli serve
# starts with no --rom (so it must find the bundled ROM next to itself),
# icon-ci reaches it over the control socket, and the fileserver's boot ROM
# runs its power-on diagnostics. There is no disk, so the ROM stops at its
# "Diagnostics Report" screen, which is what this waits for.
#
#   scripts/dist/smoke-test.sh ARCHIVE
#
# The desktop apps' archives (macOS zip, Windows zip, and on Linux the
# AppImage, .deb, .rpm and GUI tarball) are run with their test hook instead.
#
# SMOKE_EMULATOR runs the Linux programs under an emulator (the riscv64 job's
# `qemu-riscv64`); SMOKE_WAIT is how long the app runs before its screen is
# read (default 15 seconds; longer under an emulator).
[ -f "${1:-}" ] || { echo "usage: smoke-test.sh ARCHIVE" >&2; exit 2; }
ARCHIVE="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
source "$(dirname "$0")/lib.sh"
# An emulator in front of the Linux programs, when they are another arch's.
EMU=()
[ -z "${SMOKE_EMULATOR:-}" ] || read -r -a EMU <<< "$SMOKE_EMULATOR"
SMOKE_WAIT="${SMOKE_WAIT:-15}"

WORK=$(stage_dir)

# The macOS app: run its binary with the test script hook. It must find the
# ROM in its own Resources, power the fileserver on and draw the ROM's screen.
if [[ "$ARCHIVE" == *-gui-macos-*.zip ]]; then
    trap 'rm -rf "$WORK"' EXIT
    ditto -x -k "$ARCHIVE" "$WORK"
    APP=$(ls -d "$WORK"/*.app)
    codesign --verify --deep "$APP"
    mkdir -p "$WORK/home"
    DUMP="$WORK/screen.ppm"
    SHOTS="${SMOKE_SHOTS:-$WORK/shots}"
    mkdir -p "$SHOTS"
    SHOTS=$(cd "$SHOTS" && pwd)
    NAME=$(basename "$ARCHIVE" .zip)
    HOME="$WORK/home" ICON_APPKIT_SCRIPT="wait:1;shot:$SHOTS/$NAME-off.png;power.0;wait:15;dump:$DUMP;shot:$SHOTS/$NAME.png;size:900x600;wait:1;shot:$SHOTS/$NAME-resized.png;quit" \
        "$APP/Contents/MacOS/icon-appkit" 2>"$WORK/app.log" &
    APP_PID=$!
    for _ in $(seq 1 120); do kill -0 "$APP_PID" 2>/dev/null || break; sleep 0.5; done
    kill "$APP_PID" 2>/dev/null && die "the app did not quit by itself"
    [ -s "$DUMP" ] || die "the app wrote no screen dump"
    # The ROM's diagnostics screen is drawn: some pixels are not black.
    lit=$(tail -c +16 "$DUMP" | od -An -v -tu1 | tr -s ' ' '\n' | grep -cv '^0*$' || true)
    [ "${lit:-0}" -gt 1000 ] || die "the app's screen stayed dark ($lit lit bytes)"
    grep '^script:' "$WORK/app.log" >&2 || true
    for f in "$NAME-off" "$NAME" "$NAME-resized"; do
        [ -s "$SHOTS/$f.png" ] || die "the app saved no window shot $f.png"
    done
    log "smoke test passed: $(basename "$ARCHIVE") ($lit lit bytes; shots in $SHOTS)"
    exit 0
fi

# The Windows app: run icon-win32.exe from the unpacked zip with its test
# hook and an empty data folder. It must find the ROM beside itself, power
# the fileserver on, draw the ROM's screen, and quit by itself. The window
# shot goes to $SMOKE_SHOTS (CI keeps it as an artifact).
if [[ "$ARCHIVE" == *-gui-windows-*.zip ]]; then
    trap 'rm -rf "$WORK"' EXIT
    (cd "$WORK" && { unzip -q "$ARCHIVE" 2>/dev/null || 7z x -bd "$ARCHIVE" >/dev/null; })
    [ -f "$WORK/icon-win32.exe" ] || die "the zip holds no icon-win32.exe"
    [ -f "$WORK/$ROM_NAME" ] || die "the zip holds no boot ROM"
    mkdir -p "$WORK/appdata"
    SHOTS="${SMOKE_SHOTS:-$WORK/shots}"
    mkdir -p "$SHOTS"
    SHOTS=$(cd "$SHOTS" && pwd)
    NAME=$(basename "$ARCHIVE" .zip)
    DUMP="$WORK/screen.ppm"
    w() { cygpath -w "$1"; }
    # Started from elsewhere, so it can only find the ROM beside itself.
    (cd / && APPDATA="$(w "$WORK/appdata")"         ICON_WIN32_SCRIPT="wait:1;shot:$(w "$SHOTS/$NAME-off.png");power.0;wait:15;dump:$(w "$DUMP");shot:$(w "$SHOTS/$NAME.png");quit"         "$WORK/icon-win32.exe") &
    APP_PID=$!
    for _ in $(seq 1 120); do kill -0 "$APP_PID" 2>/dev/null || break; sleep 0.5; done
    if kill -0 "$APP_PID" 2>/dev/null; then
        kill "$APP_PID" 2>/dev/null
        taskkill //F //IM icon-win32.exe >/dev/null 2>&1 || true
        die "the app did not quit by itself"
    fi
    wait "$APP_PID" || die "the app exited with an error"
    [ -s "$DUMP" ] || die "the app wrote no screen dump"
    # The ROM's diagnostics screen is drawn: some pixels are not black.
    lit=$(tail -c +16 "$DUMP" | od -An -v -tu1 | tr -s ' ' '
' | grep -cv '^0*$' || true)
    [ "${lit:-0}" -gt 1000 ] || die "the app's screen stayed dark ($lit lit bytes)"
    [ -s "$SHOTS/$NAME.png" ] || die "the app saved no window shot"
    # Its data folder is the same layout as on macOS.
    [ -f "$WORK/appdata/ICON Emulator/gui.json" ] || die "no gui.json in the app's data folder"
    ls "$WORK/appdata/ICON Emulator/networks/"*.toml >/dev/null 2>&1 || die "no network file in the app's data folder"
    log "smoke test passed: $(basename "$ARCHIVE") ($lit lit bytes; shots in $SHOTS)"
    exit 0
fi

# The Linux app: unpack the AppImage, the .deb, the .rpm or the GUI tarball,
# then run icon-gtk under Xvfb (and a D-Bus session of its own) with the test
# hook, a temporary HOME and XDG folders. It must find the ROM where that
# package puts it (beside itself, /usr/share/icon-emu, or inside the
# AppImage), power the fileserver on, draw the ROM's screen and quit by
# itself. The window shots go to $SMOKE_SHOTS (CI keeps them).
linux_gui() {  # <program> <name>
    local prog="$1" name="$2"
    need xvfb-run dbus-run-session
    trap 'rm -rf "$WORK"' EXIT
    local shots="${SMOKE_SHOTS:-$WORK/shots}"
    mkdir -p "$shots" "$WORK/home"
    shots=$(cd "$shots" && pwd)
    local dump="$WORK/screen.ppm" log="$WORK/app.log"
    # Started from elsewhere, so it can only find the ROM where it was put.
    # X11 under Xvfb, even when run from a Wayland session.
    (cd / && env -u WAYLAND_DISPLAY GDK_BACKEND=x11 HOME="$WORK/home" XDG_DATA_HOME="$WORK/home/.local/share" XDG_CONFIG_HOME="$WORK/home/.config" \
        XDG_CACHE_HOME="$WORK/home/.cache" XDG_RUNTIME_DIR="$WORK/run" \
        ICON_GTK_SCRIPT="wait:1;shot:$shots/$name-off.png;power.0;wait:$SMOKE_WAIT;dump:$dump;shot:$shots/$name.png;quit" \
        timeout $((SMOKE_WAIT * 4 + 120)) xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- ${EMU[@]+"${EMU[@]}"} "$prog" >"$log" 2>&1) &
    local pid=$!
    mkdir -p "$WORK/run" && chmod 700 "$WORK/run"
    wait "$pid" || { cat "$log" >&2; die "the app exited with an error (or did not quit by itself)"; }
    grep '^script:' "$log" >&2 || true
    [ -s "$dump" ] || { cat "$log" >&2; die "the app wrote no screen dump"; }
    # The ROM's diagnostics screen is drawn: some pixels are not black.
    lit=$(tail -c +16 "$dump" | od -An -v -tu1 | tr -s ' ' '\n' | grep -cv '^0*$' || true)
    [ "${lit:-0}" -gt 1000 ] || { cat "$log" >&2; die "the app's screen stayed dark ($lit lit bytes)"; }
    [ -s "$shots/$name.png" ] || die "the app saved no window shot"
    # Its data folder is the same layout as on macOS and Windows.
    [ -f "$WORK/home/.local/share/icon-emu/gui.json" ] || die "no gui.json in the app's data folder"
    ls "$WORK/home/.local/share/icon-emu/networks/"*.toml >/dev/null 2>&1 || die "no network file in the app's data folder"
    log "smoke test passed: $(basename "$ARCHIVE") ($lit lit bytes; shots in $shots)"
    exit 0
}
case "$ARCHIVE" in
    *-gui-linux-*.AppImage)
        chmod +x "$ARCHIVE"
        (cd "$WORK" && "$ARCHIVE" --appimage-extract >/dev/null)
        [ -x "$WORK/squashfs-root/AppRun" ] || die "the AppImage did not extract"
        [ -s "$WORK/squashfs-root/share/icon-emu/$ROM_NAME" ] || die "the AppImage holds no boot ROM"
        # As the AppImage's runtime does when it mounts itself.
        export APPDIR="$WORK/squashfs-root" APPIMAGE="$ARCHIVE"
        linux_gui "$WORK/squashfs-root/AppRun" "$(basename "$ARCHIVE" .AppImage)" ;;
    *-gui-linux-*.deb)
        dpkg-deb -x "$ARCHIVE" "$WORK/root"
        [ -s "$WORK/root/usr/share/icon-emu/$ROM_NAME" ] || die "the deb holds no boot ROM"
        linux_gui "$WORK/root/usr/bin/icon-gtk" "$(basename "$ARCHIVE" .deb)" ;;
    *-gui-linux-*.rpm)
        mkdir -p "$WORK/root"
        (cd "$WORK/root" && rpm2cpio "$ARCHIVE" | cpio -id --quiet)
        [ -s "$WORK/root/usr/share/icon-emu/$ROM_NAME" ] || die "the rpm holds no boot ROM"
        linux_gui "$WORK/root/usr/bin/icon-gtk" "$(basename "$ARCHIVE" .rpm)" ;;
    *-gui-linux-*.tar.gz)
        tar -C "$WORK" -xzf "$ARCHIVE"
        [ -s "$WORK/$ROM_NAME" ] || die "the tarball holds no boot ROM"
        linux_gui "$WORK/icon-gtk" "$(basename "$ARCHIVE" .tar.gz)" ;;
esac

EXE=""
case "$ARCHIVE" in
    *.zip) EXE=.exe; (cd "$WORK" && { unzip -q "$ARCHIVE" 2>/dev/null || 7z x -bd "$ARCHIVE" >/dev/null; }) ;;
    *)     tar -C "$WORK" -xzf "$ARCHIVE" ;;
esac
CLI="$WORK/icon-cli$EXE"; CI="$WORK/icon-ci$EXE"
chmod +x "$CLI" "$CI" 2>/dev/null || true
if [ ${#EMU[@]} -gt 0 ]; then
    # Through the emulator: little scripts in front of the programs.
    for p in icon-cli icon-ci; do
        mv "$WORK/$p" "$WORK/$p.bin"
        printf '#!/bin/sh\nexec %s "%s" "$@"\n' "${EMU[*]}" "$WORK/$p.bin" > "$WORK/$p"
        chmod +x "$WORK/$p"
    done
    # The ROM stays beside the real program, where it looks.
fi
"$CLI" --version
"$CI" --version

# Unix socket paths are limited to about 100 bytes: keep it short.
if [ -n "$EXE" ]; then
    SOCK="$(cygpath -w "${RUNNER_TEMP:-$WORK}" 2>/dev/null || echo "$WORK")\\icon-smoke.sock"
else
    SOCK="/tmp/icon-smoke-$$.sock"
fi
LOG="$WORK/serve.log"
# Started from elsewhere, so it can only find the ROM beside itself.
(cd / && "$CLI" serve --socket "$SOCK" > "$LOG" 2>&1) &
SERVER=$!
cleanup() { kill "$SERVER" 2>/dev/null || true; rm -rf "$WORK"; }
trap cleanup EXIT

for _ in $(seq 1 50); do
    "$CI" --socket "$SOCK" status >/dev/null 2>&1 && break
    sleep 0.2
done
"$CI" --socket "$SOCK" status || { cat "$LOG" >&2; die "icon-ci could not reach icon-cli serve"; }
"$CI" --socket "$SOCK" power 0 --no-wait
if ! "$CI" --socket "$SOCK" wait-text 0 "Rev 2.11" 120; then
    "$CI" --socket "$SOCK" screen 0 >&2 || true
    die "the fileserver's boot ROM did not reach its diagnostics screen"
fi
"$CI" --socket "$SOCK" screen 0
"$CI" --socket "$SOCK" quit
wait "$SERVER" || true
log "smoke test passed: $(basename "$ARCHIVE")"
