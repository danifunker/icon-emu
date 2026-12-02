#!/usr/bin/env bash
# Build and package the ICON emulator for macOS as universal (arm64 + x86_64)
# binaries, each with the bundled Rel 2.11 boot ROM:
#   ICON-emu-gui-macos-universal-<version>.dmg and .zip   "ICON Emulator.app"
#   ICON-emu-cli-macos-universal-<version>.tar.gz         icon-cli and icon-ci
#
#   scripts/dist/package-macos.sh [options]
#
# Signing and notarization run when their credentials are present and are
# skipped (ad-hoc signature, no notarization) when they are not:
#
#   MACOS_SIGN_IDENTITY   a "Developer ID Application: ..." identity in your
#                         keychain. Without it everything is signed ad hoc.
#   Notarization, either an App Store Connect API key
#     NOTARY_KEY_ID, NOTARY_ISSUER_ID, NOTARY_KEY_PATH (the .p8 file)
#   or an Apple ID
#     NOTARY_APPLE_ID, NOTARY_PASSWORD (app-specific), NOTARY_TEAM_ID
#
# Set REQUIRE_NOTARIZATION=1 to fail instead of shipping unnotarized files.
# --target is ignored: both slices are always built.
source "$(dirname "$0")/lib.sh"

parse_common_args "$@"
set -- ${REST[@]+"${REST[@]}"}
case "${1:-}" in
    -h|--help) sed -n '2,19p' "$0" | sed 's/^# \{0,1\}//'; common_usage; exit 0 ;;
    "") ;;
    *) die "unknown option: $1" ;;
esac
[ "$(uname -s)" = Darwin ] || die "package-macos.sh runs on macOS only"
need lipo codesign ditto hdiutil

IDENTITY="${MACOS_SIGN_IDENTITY:--}"
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)

NOTARY=()
if [ -n "${NOTARY_KEY_ID:-}" ] && [ -n "${NOTARY_ISSUER_ID:-}" ] && [ -n "${NOTARY_KEY_PATH:-}" ]; then
    NOTARY=(--key "$NOTARY_KEY_PATH" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID")
elif [ -n "${NOTARY_APPLE_ID:-}" ] && [ -n "${NOTARY_PASSWORD:-}" ] && [ -n "${NOTARY_TEAM_ID:-}" ]; then
    NOTARY=(--apple-id "$NOTARY_APPLE_ID" --password "$NOTARY_PASSWORD" --team-id "$NOTARY_TEAM_ID")
fi
if [ "$IDENTITY" = "-" ]; then
    NOTARY=()   # Apple refuses to notarize ad-hoc signatures
    msg="no Developer ID identity: signing ad hoc, not notarizing"
    [ "${REQUIRE_NOTARIZATION:-0}" = 1 ] && die "$msg"
    warn "$msg"
elif [ "${#NOTARY[@]}" = 0 ]; then
    msg="signing as '$IDENTITY' but no notarization credentials are set: not notarizing"
    [ "${REQUIRE_NOTARIZATION:-0}" = 1 ] && die "$msg"
    warn "$msg"
fi

# Submit a file and wait for Apple's verdict, printing Apple's log when it is
# not Accepted. The notary service sometimes drops a connection (a TLS error
# while `notarytool submit --wait` polls), which used to fail the build with
# the submission still in progress: submit, then poll, retrying both.
# Only notarytool's standard output is read as JSON (its warnings go to the
# log), and a status query that keeps failing (a revoked key, a wrong team)
# stops after a few minutes instead of spending the whole deadline.
notarize() {  # <file>
    [ "${#NOTARY[@]}" -gt 0 ] || return 0
    local out="" id="" status="" try deadline name err fails=0
    name=$(basename "$1")
    err=$(mktemp "${TMPDIR:-/tmp}/notarytool.XXXXXX")
    group_start "notarize $name"
    for try in 1 2 3; do
        if out=$(xcrun notarytool submit "$1" "${NOTARY[@]}" --output-format json 2>"$err"); then
            id=$(printf '%s' "$out" | plutil -extract id raw -o - - 2>/dev/null || true)
            [ -n "$id" ] && break
        fi
        warn "submitting $name for notarization failed (try $try): $out $(cat "$err")"
        [ "$try" -lt 3 ] && sleep 30
    done
    [ -n "$id" ] || { rm -f "$err"; die "could not submit $name for notarization"; }
    echo "submitted $name: $id"
    deadline=$(( $(date +%s) + 40 * 60 ))
    while :; do
        if out=$(xcrun notarytool info "$id" "${NOTARY[@]}" --output-format json 2>"$err"); then
            fails=0
            status=$(printf '%s' "$out" | plutil -extract status raw -o - - 2>/dev/null || true)
            [ -n "$status" ] && [ "$status" != "In Progress" ] && break
        else
            fails=$((fails + 1))
            warn "asking for the notarization status of $name failed ($fails in a row): $(cat "$err")"
            if [ "$fails" -ge 8 ]; then
                out=$(cat "$err"); rm -f "$err"
                die "the notarization status of $name ($id) could not be read: $out"
            fi
        fi
        [ "$(date +%s)" -lt "$deadline" ] || { rm -f "$err"; die "notarization of $name ($id) did not finish within 40 minutes"; }
        sleep 20
    done
    rm -f "$err"
    echo "$out"
    if [ "$status" != "Accepted" ]; then
        xcrun notarytool log "$id" "${NOTARY[@]}" || true
        die "notarization of $name finished as '${status:-unknown}'"
    fi
    group_end
}

sign_binary() {  # <file>
    if [ "$IDENTITY" = "-" ]; then
        codesign --force --sign - "$1"
    else
        codesign --force --options runtime --timestamp --sign "$IDENTITY" "$1"
    fi
}

WORK=$(stage_dir)
trap 'rm -rf "$WORK"' EXIT

for t in "${TARGETS[@]}"; do
    # The same floor for both slices, so the Intel one is not marked for an older system.
    MACOSX_DEPLOYMENT_TARGET=11.0 build_cli "$t"
    MACOSX_DEPLOYMENT_TARGET=11.0 build_app "$t" icon-appkit
done

# ── The app ──────────────────────────────────────────────────────────────────
lipo -create -output "$WORK/icon-appkit" \
    "$(release_dir aarch64-apple-darwin)/icon-appkit" "$(release_dir x86_64-apple-darwin)/icon-appkit"
lipo -info "$WORK/icon-appkit"
"$DIST_ROOT/scripts/dist/macos-app.sh" --binary "$WORK/icon-appkit" --version "$VERSION" --out "$WORK" --sign "$IDENTITY"
APP="$WORK/$APP_NAME.app"
if [ "${#NOTARY[@]}" -gt 0 ]; then
    ditto -c -k --keepParent "$APP" "$WORK/app-notarize.zip"
    notarize "$WORK/app-notarize.zip"
    xcrun stapler staple "$APP"
    rm -f "$WORK/app-notarize.zip"
fi
GUI_ZIP="$OUT_DIR/${PRODUCT}-gui-macos-universal-${VERSION}.zip"
GUI_DMG="$OUT_DIR/${PRODUCT}-gui-macos-universal-${VERSION}.dmg"
rm -f "$GUI_ZIP" "$GUI_DMG"
ditto -c -k --keepParent "$APP" "$GUI_ZIP"
mkdir -p "$WORK/dmg"
cp -R "$APP" "$WORK/dmg/"
ln -s /Applications "$WORK/dmg/Applications"
# Sized by hand: hdiutil's own estimate has come out too small on CI runners (IRIS).
DMG_KB=$(du -sk "$WORK/dmg" | cut -f1)
hdiutil create -volname "$APP_NAME" -srcfolder "$WORK/dmg" -fs HFS+ -size "$(( DMG_KB + DMG_KB / 5 + 20480 ))k" -ov -format UDZO "$GUI_DMG"
[ "$IDENTITY" = "-" ] || codesign --force --timestamp --sign "$IDENTITY" "$GUI_DMG"
notarize "$GUI_DMG"
[ "${#NOTARY[@]}" -gt 0 ] && xcrun stapler staple "$GUI_DMG"

# ── The command-line programs ────────────────────────────────────────────────
mkdir -p "$WORK/cli"
for b in "${CLI_BINS[@]}"; do
    lipo -create -output "$WORK/cli/$b" \
        "$(release_dir aarch64-apple-darwin)/$b" "$(release_dir x86_64-apple-darwin)/$b"
    lipo -info "$WORK/cli/$b"
    sign_binary "$WORK/cli/$b"
done
# Bare executables cannot carry a stapled ticket; notarizing still registers
# them, so Gatekeeper's online check passes.
ditto -c -k "$WORK/cli" "$WORK/cli-notarize.zip"
notarize "$WORK/cli-notarize.zip"
stage_cli_extras "$WORK/cli"
CLI="$OUT_DIR/${PRODUCT}-cli-macos-universal-${VERSION}.tar.gz"
tar -C "$WORK/cli" -czf "$CLI" "${CLI_BINS[@]}" "${CLI_EXTRAS[@]}"
verify_members "$CLI" "${CLI_BINS[@]}" "${CLI_EXTRAS[@]}"

log "done:"; ls -lh "$OUT_DIR" >&2
