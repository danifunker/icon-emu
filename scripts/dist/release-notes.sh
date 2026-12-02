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
    for a in x64 x86 arm64; do echo "${P}-cli-windows-${a}-${V}.zip"; done
    echo "${P}-cli-macos-universal-${V}.tar.gz"
    for a in x64 arm64; do echo "${P}-cli-linux-${a}-${V}.tar.gz"; done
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

| Platform | Command line |
|---|---|
| Windows x64 | $(dl zip "${P}-cli-windows-x64-${V}.zip") |
| Windows x86 (32-bit) | $(dl zip "${P}-cli-windows-x86-${V}.zip") |
| Windows arm64 | $(dl zip "${P}-cli-windows-arm64-${V}.zip") |
| macOS, Apple silicon and Intel | $(dl tar.gz "${P}-cli-macos-universal-${V}.tar.gz") |
| Linux x64 | $(dl tar.gz "${P}-cli-linux-x64-${V}.tar.gz") |
| Linux arm64 | $(dl tar.gz "${P}-cli-linux-arm64-${V}.tar.gz") |

Each archive holds \`icon-cli\`, the emulator (headless: \`icon-cli serve\` runs an ICON network), and \`icon-ci\`, the client for its control socket. \`README.md\` inside explains both. To use the emulator in your browser instead, open [the web version](https://danifunker.github.io/icon-emu/).

The archives include the ICON's **Rel 2.11** boot ROM, generously donated by [vintagecomputer.ca](https://vintagecomputer.ca/the-burroughs-icon-computer/); the programs use it unless you give \`--rom\`. It is copyright CEMCORP/Burroughs/Unisys and is shared for preservation and emulation; the MIT and BSD licenses in the archive do not cover it. With this ROM, workstations need system software 4.10.05 on the fileserver.

No system software or disk images are included.
NOTES
} > "${OUT:-/dev/stdout}"
