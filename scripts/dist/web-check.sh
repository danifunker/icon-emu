#!/usr/bin/env bash
# Build the web page's WebAssembly module as the Pages workflow does, and
# check it: every name web/app.js takes from it is still there, and the
# fileserver's boot ROM runs to its diagnostics screen in it (under Node).
# The page itself is published from main by pages.yml; this catches an
# icon-core or icon-web change that would break it before it gets there.
#
#   scripts/dist/web-check.sh [--out DIR]
#
# --out DIR also leaves a servable copy of the page there (web/ with pkg/),
# without the ROM. Needs wasm-bindgen at the version in Cargo.lock
# (`cargo install --locked wasm-bindgen-cli --version V`) and Node.
source "$(dirname "$0")/lib.sh"

OUT=""
while [ $# -gt 0 ]; do
    case "$1" in
        --out) OUT="$2"; shift 2 ;;
        *) die "unknown argument $1" ;;
    esac
done

need node cargo
WB=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/[^0-9.]/, ""); print; exit }' Cargo.lock)
[ -n "$WB" ] || die "no wasm-bindgen in Cargo.lock"
WB_BIN=$(command -v wasm-bindgen || echo "$HOME/.cargo/bin/wasm-bindgen")
[ -x "$WB_BIN" ] || die "wasm-bindgen $WB is not installed: cargo install --locked wasm-bindgen-cli --version $WB"
GOT=$("$WB_BIN" --version | awk '{print $2}')
[ "$GOT" = "$WB" ] || die "wasm-bindgen is $GOT, Cargo.lock has $WB: cargo install --locked wasm-bindgen-cli --version $WB"

group_start "cargo build icon-web (wasm32-unknown-unknown)"
ensure_target wasm32-unknown-unknown
cargo build --release -p icon-web --target wasm32-unknown-unknown
group_end

PKG=$(stage_dir)/pkg
trap 'rm -rf "$(dirname "$PKG")"' EXIT
"$WB_BIN" --target web --no-typescript --out-dir "$PKG" target/wasm32-unknown-unknown/release/icon_web.wasm
log "icon_web.wasm: $(wc -c < "$PKG/icon_web_bg.wasm") bytes"

group_start "boot test"
node "$DIST_ROOT/scripts/dist/web-boot.mjs" "$PKG" "$DIST_ROOT/web/app.js" "$(bundled_rom)"
group_end

if [ -n "$OUT" ]; then
    mkdir -p "$OUT"
    cp -R web/index.html web/app.js web/manifest.webmanifest web/icons "$PKG" "$OUT/"
    log "the page is in $OUT"
fi
log "web check passed"
