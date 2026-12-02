#!/usr/bin/env bash
# Unpack a CLI archive and check that it runs on this machine: icon-cli serve
# starts with no --rom (so it must find the bundled ROM next to itself),
# icon-ci reaches it over the control socket, and the fileserver's boot ROM
# runs its power-on diagnostics. There is no disk, so the ROM stops at its
# "Diagnostics Report" screen, which is what this waits for.
#
#   scripts/dist/smoke-test.sh ARCHIVE
[ -f "${1:-}" ] || { echo "usage: smoke-test.sh ARCHIVE" >&2; exit 2; }
ARCHIVE="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
source "$(dirname "$0")/lib.sh"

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
    HOME="$WORK/home" ICON_APPKIT_SCRIPT="power.0;wait:15;dump:$DUMP;quit" \
        "$APP/Contents/MacOS/icon-appkit" &
    APP_PID=$!
    for _ in $(seq 1 120); do kill -0 "$APP_PID" 2>/dev/null || break; sleep 0.5; done
    kill "$APP_PID" 2>/dev/null && die "the app did not quit by itself"
    [ -s "$DUMP" ] || die "the app wrote no screen dump"
    # The ROM's diagnostics screen is drawn: some pixels are not black.
    lit=$(tail -c +16 "$DUMP" | od -An -v -tu1 | tr -s ' ' '\n' | grep -cv '^0*$' || true)
    [ "${lit:-0}" -gt 1000 ] || die "the app's screen stayed dark ($lit lit bytes)"
    log "smoke test passed: $(basename "$ARCHIVE") ($lit lit bytes)"
    exit 0
fi

EXE=""
case "$ARCHIVE" in
    *.zip) EXE=.exe; (cd "$WORK" && { unzip -q "$ARCHIVE" 2>/dev/null || 7z x -bd "$ARCHIVE" >/dev/null; }) ;;
    *)     tar -C "$WORK" -xzf "$ARCHIVE" ;;
esac
CLI="$WORK/icon-cli$EXE"; CI="$WORK/icon-ci$EXE"
chmod +x "$CLI" "$CI" 2>/dev/null || true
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
