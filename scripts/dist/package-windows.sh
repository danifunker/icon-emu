#!/usr/bin/env bash
# Build and package the ICON emulator's command-line programs for Windows:
# icon-cli.exe and icon-ci.exe, with the bundled Rel 2.11 boot ROM, in
# ICON-emu-cli-windows-<arch>-<version>.zip (arch: x64, x86, arm64).
#
#   scripts/dist/package-windows.sh [options]
#
# Run from Git Bash (as CI does). Needs 7z or zip. The control socket is an
# AF_UNIX socket, which Windows has from Windows 10 version 1803.
source "$(dirname "$0")/lib.sh"

parse_common_args "$@"
set -- ${REST[@]+"${REST[@]}"}
case "${1:-}" in
    -h|--help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; common_usage; exit 0 ;;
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
trap 'rm -rf "$WORK"' EXIT

build_cli "$TARGET"
EXES=()
for b in "${CLI_BINS[@]}"; do
    cp "$(release_dir "$TARGET")/$b.exe" "$WORK/$b.exe"
    EXES+=("$b.exe")
done
stage_cli_extras "$WORK"
CLI="$OUT_DIR/${PRODUCT}-cli-windows-${ARCH}-${VERSION}.zip"
rm -f "$CLI"
if command -v 7z >/dev/null 2>&1; then
    (cd "$WORK" && 7z a -tzip -bd "$CLI" "${EXES[@]}" "${CLI_EXTRAS[@]}" >/dev/null)
else
    need zip
    (cd "$WORK" && zip -q "$CLI" "${EXES[@]}" "${CLI_EXTRAS[@]}")
fi
verify_members "$CLI" "${EXES[@]}" "${CLI_EXTRAS[@]}"

log "done:"; ls -lh "$OUT_DIR" >&2
