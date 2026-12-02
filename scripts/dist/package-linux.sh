#!/usr/bin/env bash
# Build and package the ICON emulator's command-line programs for Linux:
# icon-cli and icon-ci, with the bundled Rel 2.11 boot ROM, in
# ICON-emu-cli-linux-<arch>-<version>.tar.gz (arch: x64, arm64).
#
#   scripts/dist/package-linux.sh [options]
#
# Build on the oldest glibc you want to support: CI uses ubuntu-24.04.
source "$(dirname "$0")/lib.sh"

parse_common_args "$@"
set -- ${REST[@]+"${REST[@]}"}
case "${1:-}" in
    -h|--help) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; common_usage; exit 0 ;;
    "") ;;
    *) die "unknown option: $1" ;;
esac
case "$TARGET" in
    x86_64-unknown-linux-*)  ARCH=x64 ;;
    aarch64-unknown-linux-*) ARCH=arm64 ;;
    *) die "package-linux.sh does not package $TARGET" ;;
esac

WORK=$(stage_dir)
trap 'rm -rf "$WORK"' EXIT

build_cli "$TARGET"
for b in "${CLI_BINS[@]}"; do
    cp "$(release_dir "$TARGET")/$b" "$WORK/$b"
done
stage_cli_extras "$WORK"
CLI="$OUT_DIR/${PRODUCT}-cli-linux-${ARCH}-${VERSION}.tar.gz"
tar -C "$WORK" -czf "$CLI" "${CLI_BINS[@]}" "${CLI_EXTRAS[@]}"
verify_members "$CLI" "${CLI_BINS[@]}" "${CLI_EXTRAS[@]}"

log "done:"; ls -lh "$OUT_DIR" >&2
