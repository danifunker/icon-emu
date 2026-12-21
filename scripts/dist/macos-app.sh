#!/usr/bin/env bash
# Assemble "ICON Emulator.app" around an icon-appkit binary: Info.plist, the
# icon (crates/icon-appkit/assets/AppIcon.icns) and the bundled Rel 2.11 boot
# ROM in Contents/Resources, where the app looks for it. Signs it (ad hoc
# with --sign -).
#
#   scripts/dist/macos-app.sh --binary FILE --version V --out DIR [--sign IDENTITY]
source "$(dirname "$0")/lib.sh"

BINARY=""; OUT=""; SIGN="-"
while [ $# -gt 0 ]; do
    case "$1" in
        --binary)  BINARY="$2"; shift 2 ;;
        --version) VERSION="$2"; shift 2 ;;
        --out)     OUT="$2"; shift 2 ;;
        --sign)    SIGN="$2"; shift 2 ;;
        -h|--help) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown option: $1" ;;
    esac
done
[ -f "$BINARY" ] || die "--binary FILE is required"
[ -n "$VERSION" ] && [ -n "$OUT" ] || die "--version and --out are required"

APP="$OUT/$APP_NAME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BINARY" "$APP/Contents/MacOS/icon-appkit"
cp crates/icon-appkit/assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
cp "$(bundled_rom)" "$APP/Contents/Resources/$ROM_NAME"
chmod 644 "$APP/Contents/Resources/$ROM_NAME"
cp LICENSE THIRD_PARTY.md "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$APP_NAME</string>
    <key>CFBundleDisplayName</key><string>$APP_NAME</string>
    <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
    <key>CFBundleExecutable</key><string>icon-appkit</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
    <key>NSPrincipalClass</key><string>NSApplication</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSLocalNetworkUsageDescription</key><string>To share an ICON network with other computers, and to find networks they share (ARCNET over IP).</string>
    <key>NSBonjourServices</key><array><string>_icon-net._tcp</string></array>
    <key>NSHumanReadableCopyright</key><string>Emulator MIT and BSD-3-Clause; the Rel 2.11 boot ROM is copyright CEMCORP/Burroughs/Unisys, shared for preservation and emulation.</string>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist" >/dev/null
if [ "$SIGN" = "-" ]; then
    codesign --force --sign - "$APP"
else
    codesign --force --options runtime --timestamp --sign "$SIGN" "$APP"
fi
log "built $APP"
