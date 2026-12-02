# shellcheck shell=bash disable=SC2034
# Shared helpers for the scripts in scripts/dist/. Sourced, never run.
#
# Every distribution build (nightly, tagged release, a local build on your own
# machine) goes through these scripts. The GitHub workflows only install
# toolchains, call a script, and upload whatever it left in dist/, so anything
# CI builds you can build the same way locally.

set -euo pipefail

DIST_ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$DIST_ROOT"

# What every archive is called: ICON-emu-{cli,gui}-<os>-<arch>-<version>.<ext>.
PRODUCT="ICON-emu"
# The desktop app.
APP_NAME="ICON Emulator"
BUNDLE_ID="io.github.danifunker.icon-emu"

# The Rel 2.11 boot ROM, donated by vintagecomputer.ca. It is never in git:
# packaging downloads it from its own release and checks it, as the Pages
# workflow does. The programs find it next to themselves (crates/icon-cli/src/host.rs).
ROM_NAME="icon1_rom_rel2.11_combined.bin"
ROM_URL="https://github.com/danifunker/icon-emu/releases/download/rom-rel2.11/$ROM_NAME"
ROM_SHA1="3750cf6f203fe1a167b853e36d30114701b039eb"

log()  { printf '==> %s\n' "$*" >&2; }
warn() { if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::warning::$*" >&2; else printf 'warning: %s\n' "$*" >&2; fi; }
die()  { if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::error::$*" >&2; else printf 'error: %s\n' "$*" >&2; fi; exit 1; }

group_start() { if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::group::$*"; else log "$*"; fi; }
group_end()   { if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::endgroup::"; fi; }

need() {
    local cmd
    for cmd in "$@"; do
        command -v "$cmd" >/dev/null 2>&1 || die "'$cmd' is required but not installed"
    done
}

# The host's Rust target; before Rust is installed (appimage.sh --install-deps),
# the usual Linux one for this machine.
host_target() {
    if command -v rustc >/dev/null 2>&1; then
        rustc -vV | awk '/^host:/ {print $2}'
    else
        echo "$(uname -m)-unknown-linux-gnu"
    fi
}

# Make sure the toolchain cargo uses has the std for TARGET.
ensure_target() {
    command -v rustup >/dev/null 2>&1 || return 0
    rustup target list --installed 2>/dev/null | grep -qx "$1" && return 0
    log "adding rust target $1"
    rustup target add "$1"
}

sha1_of() { { shasum -a 1 2>/dev/null || sha1sum; } < "$1" | cut -d' ' -f1; }

# Print the path of a checked copy of the bundled ROM, downloading it once into
# target/rom/. ICON_DIST_ROM=FILE uses a local copy instead (still checked).
bundled_rom() {
    local f="${ICON_DIST_ROM:-$DIST_ROOT/target/rom/$ROM_NAME}"
    if [ ! -s "$f" ]; then
        [ -z "${ICON_DIST_ROM:-}" ] || die "ICON_DIST_ROM=$f does not exist"
        need curl
        mkdir -p "$(dirname "$f")"
        log "downloading $ROM_NAME"
        curl -fsSL --retry 3 --retry-all-errors -o "$f.part" "$ROM_URL" || die "could not download $ROM_URL"
        mv "$f.part" "$f"
    fi
    local got; got=$(sha1_of "$f")
    [ "$got" = "$ROM_SHA1" ] || die "$f has SHA-1 $got, expected $ROM_SHA1"
    echo "$f"
}

# Version string for package managers that need a leading digit (deb, rpm):
# 1.2.3 stays as it is, nightly.2026.10.17 becomes 0~nightly.2026.10.17 and
# dev.<commit> becomes 0~dev.<commit>, so a real release always sorts above.
pkg_version() {
    case "$1" in
        [0-9]*) echo "$1" ;;
        *) echo "0~$1" ;;
    esac
}

# Common option parsing. Sets VERSION, TARGET, OUT_DIR, SKIP_BUILD and leaves
# anything it does not recognise in REST.
VERSION=""
TARGET=""
OUT_DIR="$DIST_ROOT/dist"
SKIP_BUILD=0
REST=()

parse_common_args() {
    while [ $# -gt 0 ]; do
        case "$1" in
            --version)    VERSION="$2"; shift 2 ;;
            --target)     TARGET="$2"; shift 2 ;;
            --out)        OUT_DIR="$2"; shift 2 ;;
            --skip-build) SKIP_BUILD=1; shift ;;
            *)            REST+=("$1"); shift ;;
        esac
    done
    [ -n "$VERSION" ] || VERSION=$("$DIST_ROOT/scripts/dist/version.sh" dev)
    [ -n "$TARGET" ]  || TARGET=$(host_target)
    case "$OUT_DIR" in /*) ;; *) OUT_DIR="$DIST_ROOT/$OUT_DIR" ;; esac
    mkdir -p "$OUT_DIR"
    # crates/icon-cli/src/host.rs bakes this into --version.
    export RELEASE_VERSION="$VERSION"
}

common_usage() {
    cat <<EOF
Common options:
  --version V          version to stamp (default: dev.<commit>)
  --target TRIPLE      rust target (default: the host)
  --out DIR            where finished files go (default: dist/)
  --skip-build         package binaries already in target/ instead of building
EOF
}

release_dir() { echo "$DIST_ROOT/target/$1/release"; }

# The command-line programs: icon-cli (the emulator, headless) and icon-ci
# (the client for its control socket).
CLI_BINS=(icon-cli icon-ci)

build_cli() {  # <target>
    [ "$SKIP_BUILD" = 1 ] && return 0
    ensure_target "$1"
    group_start "cargo build icon-cli + icon-ci ($1)"
    cargo build --release --locked --target "$1" -p icon-cli
    group_end
}

# A native desktop app (crates/icon-appkit on macOS, icon-win32 on Windows,
# icon-gtk on Linux).
build_app() {  # <target> <package>
    [ "$SKIP_BUILD" = 1 ] && return 0
    ensure_target "$1"
    group_start "cargo build $2 ($1)"
    cargo build --release --locked --target "$1" -p "$2"
    group_end
}

# The files every CLI archive carries besides the programs.
stage_cli_extras() {  # <dir>
    cp "$(bundled_rom)" "$1/$ROM_NAME"
    chmod 644 "$1/$ROM_NAME"
    cp LICENSE "$1/LICENSE"
    cp THIRD_PARTY.md "$1/THIRD_PARTY.md"
    cp docs/HEADLESS.md "$1/README.md"
}
CLI_EXTRAS=("$ROM_NAME" LICENSE THIRD_PARTY.md README.md)

stage_dir() { mktemp -d "${TMPDIR:-/tmp}/icon-dist.XXXXXX"; }

# Fail if an archive is missing any of the given top-level members.
verify_members() {  # <archive> <member>...
    local archive="$1"; shift
    local listing want
    case "$archive" in
        *.zip) listing=$(unzip -Z1 "$archive" 2>/dev/null || 7z l -ba -slt "$archive" | sed -n 's/^Path = //p') ;;
        *)     listing=$(tar tzf "$archive") ;;
    esac
    for want in "$@"; do
        printf '%s\n' "$listing" | grep -qx "$want" \
            || die "$(basename "$archive") is missing member '$want'"
    done
}
