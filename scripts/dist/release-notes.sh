#!/usr/bin/env bash
# Write the GitHub release body (with the downloads table) for a version, or
# check that a directory holds every file that table links to.
#
#   scripts/dist/release-notes.sh --version V --tag TAG [--channel nightly|release]
#                                 [--repo owner/name] [--commit SHA] [-o FILE]
#   scripts/dist/release-notes.sh --version V --check DIR
#
# The asset list below is the single source of truth for what a release ships;
# build.yml checks the built files against it before anything is published.
source "$(dirname "$0")/lib.sh"

CHANNEL=release
TAG=""
REPO="${GITHUB_REPOSITORY:-danifunker/icon-emu}"
COMMIT=""
OUT=""
CHECK=""
while [ $# -gt 0 ]; do
    case "$1" in
        --version) VERSION="$2"; shift 2 ;;
        --tag)     TAG="$2"; shift 2 ;;
        --channel) CHANNEL="$2"; shift 2 ;;
        --repo)    REPO="$2"; shift 2 ;;
        --commit)  COMMIT="$2"; shift 2 ;;
        -o)        OUT="$2"; shift 2 ;;
        --check)   CHECK="$2"; shift 2 ;;
        -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown option: $1" ;;
    esac
done
[ -n "$VERSION" ] || die "--version is required"
V="$VERSION"
P="$PRODUCT"

assets() {
    local a
    for a in x64 x86 arm64; do
        echo "${P}-cli-windows-${a}-${V}.zip"
        echo "${P}-gui-windows-${a}-${V}.zip"
        echo "${P}-Setup-windows-${a}-${V}.exe"
    done
    echo "${P}-gui-macos-universal-${V}.dmg"
    echo "${P}-gui-macos-universal-${V}.zip"
    echo "${P}-cli-macos-universal-${V}.tar.gz"
    for a in x64 arm64; do
        echo "${P}-gui-linux-${a}-${V}.AppImage"
        echo "${P}-gui-linux-${a}-${V}.deb"
        echo "${P}-gui-linux-${a}-${V}.rpm"
        echo "${P}-gui-linux-${a}-${V}.pkg.tar.zst"
        echo "${P}-cli-linux-${a}-${V}.tar.gz"
    done
    echo "${P}-gui-linux-riscv64-${V}.deb"
    echo "${P}-gui-linux-riscv64-${V}.rpm"
    echo "${P}-gui-linux-riscv64-${V}.tar.gz"
    echo "${P}-cli-linux-riscv64-${V}.tar.gz"
}

if [ -n "$CHECK" ]; then
    missing=0
    while read -r f; do
        if [ ! -s "$CHECK/$f" ]; then
            echo "missing: $f" >&2
            missing=$((missing + 1))
        fi
    done < <(assets)
    [ "$missing" = 0 ] || die "$missing expected release file(s) missing from $CHECK"
    log "all $(assets | wc -l | tr -d ' ') release files present"
    exit 0
fi

[ -n "$TAG" ] || die "--tag is required"
D="https://github.com/${REPO}/releases/download/${TAG}"
dl() { echo "[$1](${D}/$2)"; }

{
if [ "$CHANNEL" = nightly ]; then
    echo "**Version \`${V}\`**${COMMIT:+, built from [\`${COMMIT:0:8}\`](https://github.com/${REPO}/commit/${COMMIT})}"
else
    echo "**Version \`${V}\`**"
fi
cat <<NOTES

## Downloads

| Platform | Desktop app | Command line |
|---|---|---|
| macOS, Apple silicon and Intel | $(dl dmg "${P}-gui-macos-universal-${V}.dmg") · $(dl zip "${P}-gui-macos-universal-${V}.zip") | $(dl tar.gz "${P}-cli-macos-universal-${V}.tar.gz") |
| Windows x64 | $(dl installer "${P}-Setup-windows-x64-${V}.exe") · $(dl zip "${P}-gui-windows-x64-${V}.zip") | $(dl zip "${P}-cli-windows-x64-${V}.zip") |
| Windows x86 (32-bit) | $(dl installer "${P}-Setup-windows-x86-${V}.exe") · $(dl zip "${P}-gui-windows-x86-${V}.zip") | $(dl zip "${P}-cli-windows-x86-${V}.zip") |
| Windows arm64 | $(dl installer "${P}-Setup-windows-arm64-${V}.exe") · $(dl zip "${P}-gui-windows-arm64-${V}.zip") | $(dl zip "${P}-cli-windows-arm64-${V}.zip") |
| Linux x64 | $(dl AppImage "${P}-gui-linux-x64-${V}.AppImage") · $(dl deb "${P}-gui-linux-x64-${V}.deb") · $(dl rpm "${P}-gui-linux-x64-${V}.rpm") · $(dl "Arch pkg" "${P}-gui-linux-x64-${V}.pkg.tar.zst") | $(dl tar.gz "${P}-cli-linux-x64-${V}.tar.gz") |
| Linux arm64 | $(dl AppImage "${P}-gui-linux-arm64-${V}.AppImage") · $(dl deb "${P}-gui-linux-arm64-${V}.deb") · $(dl rpm "${P}-gui-linux-arm64-${V}.rpm") · $(dl "Arch pkg" "${P}-gui-linux-arm64-${V}.pkg.tar.zst") | $(dl tar.gz "${P}-cli-linux-arm64-${V}.tar.gz") |
| Linux riscv64 | $(dl deb "${P}-gui-linux-riscv64-${V}.deb") · $(dl rpm "${P}-gui-linux-riscv64-${V}.rpm") · $(dl tar.gz "${P}-gui-linux-riscv64-${V}.tar.gz") | $(dl tar.gz "${P}-cli-linux-riscv64-${V}.tar.gz") |

Not sure which to pick? On Windows take the installer, on macOS the dmg, on Linux the AppImage.

**ICON Emulator** (the macOS app; on Windows the installer adds it to the Start menu, and the zip runs from any folder; on Linux the AppImage runs as it is, and the packages add it to the applications menu) runs a LEXICON fileserver and ICON workstations in one window: open a hard disk image (it is written back as the ICON changes it), insert diskettes, and click a screen to use the mouse as the trackball.

Each command-line archive holds \`icon-cli\`, the emulator (headless: \`icon-cli serve\` runs an ICON network), and \`icon-ci\`, the client for its control socket. \`README.md\` inside explains both. To use the emulator in your browser instead, open [the web version](https://danifunker.github.io/icon-emu/).

The app and the archives include the ICON's **Rel 2.11** boot ROM, generously donated by [vintagecomputer.ca](https://vintagecomputer.ca/the-burroughs-icon-computer/); the programs use it unless you give \`--rom\`. It is copyright CEMCORP/Burroughs/Unisys and is shared for preservation and emulation; the MIT and BSD licenses in the archive do not cover it. With this ROM, workstations need system software 4.10.05 on the fileserver.

No system software or disk images are included.
NOTES
} > "${OUT:-/dev/stdout}"
