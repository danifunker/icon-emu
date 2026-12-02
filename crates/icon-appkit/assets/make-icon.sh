#!/usr/bin/env bash
# Make the Mac app icon from the web page's icon (web/icons/icon-512.png, the
# red Unisys ICON tile): the artwork on Apple's icon grid (an 824-point
# rounded square in a 1024-point canvas), as AppIcon.png (the Dock icon the
# app sets at run time) and AppIcon.icns (the bundle's icon).
#
# Needs ImageMagick (`magick`) and iconutil. The outputs are committed, so
# packaging does not run this; run it again when the web icon changes.
set -euo pipefail
cd "$(dirname "$0")"
SRC=../../../web/icons/icon-512.png
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

magick "$SRC" -filter Lanczos -resize 824x824 "$WORK/art.png"
magick -size 824x824 xc:none -fill white -draw "roundrectangle 0,0 823,823 185,185" "$WORK/mask.png"
magick "$WORK/art.png" "$WORK/mask.png" -alpha off -compose CopyOpacity -composite "$WORK/tile.png"
magick -size 1024x1024 xc:none "$WORK/tile.png" -gravity center -composite AppIcon.png

SET="$WORK/AppIcon.iconset"
mkdir "$SET"
for s in 16 32 128 256 512; do
    magick AppIcon.png -filter Lanczos -resize ${s}x${s} "$SET/icon_${s}x${s}.png"
    magick AppIcon.png -filter Lanczos -resize $((s * 2))x$((s * 2)) "$SET/icon_${s}x${s}@2x.png"
done
iconutil -c icns -o AppIcon.icns "$SET"
ls -l AppIcon.png AppIcon.icns
