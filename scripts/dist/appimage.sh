#!/usr/bin/env bash
# Build icon-gtk, the GTK 4 app, as a self-contained AppImage with
# quick-sharun (from pkgforge-dev's Anylinux-AppImages), as IRIS does:
# ICON-emu-gui-linux-<arch>-<version>.AppImage (arch: x64, arm64), with the
# bundled Rel 2.11 boot ROM inside, where the app looks for it
# ($APPDIR/share/icon-emu).
#
#   scripts/dist/appimage.sh [options] [--install-deps]
#
# Meant for the Arch Linux container CI uses (ghcr.io/pkgforge-dev/archlinux):
# quick-sharun collects libraries from the running system, and it writes into
# /usr, so run it as root in a throwaway container, not on your desktop.
# --install-deps installs the pacman packages it needs first.
#
# ANYLINUX_REF picks the Anylinux-AppImages revision the tools come from
# (default refs/heads/main; quick-sharun sha256-pins what it downloads itself).
source "$(dirname "$0")/lib.sh"

INSTALL_DEPS=0
parse_common_args "$@"
set -- ${REST[@]+"${REST[@]}"}
while [ $# -gt 0 ]; do
    case "$1" in
        --install-deps) INSTALL_DEPS=1; shift ;;
        -h|--help) sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'; common_usage; exit 0 ;;
        *) die "unknown option: $1" ;;
    esac
done

case "$TARGET" in
    x86_64-*)  ARCH=x64 ;;
    aarch64-*) ARCH=arm64 ;;
    *) die "no AppImage for $TARGET" ;;
esac

ANYLINUX_REF="${ANYLINUX_REF:-refs/heads/main}"
TOOLS="https://raw.githubusercontent.com/pkgforge-dev/Anylinux-AppImages/${ANYLINUX_REF}/useful-tools"

if [ "$INSTALL_DEPS" = 1 ]; then
    group_start "pacman dependencies"
    pacman -Syu --noconfirm \
        base-devel rust clang alsa-lib gtk4 libadwaita pkgconf \
        adwaita-icon-theme \
        wget curl git \
        libxkbcommon libxkbcommon-x11 wayland wayland-protocols mesa vulkan-icd-loader \
        xorg-server-xvfb dbus file patchelf strace \
        desktop-file-utils shared-mime-info zsync
    group_end
fi
need wget

build_app "$TARGET" icon-gtk
ROM=$(bundled_rom)

WORK=$(stage_dir)
group_start "debloated runtime packages + quick-sharun"
wget --retry-connrefused --tries=30 -q "$TOOLS/get-debloated-pkgs.sh" -O "$WORK/get-debloated-pkgs.sh"
wget --retry-connrefused --tries=30 -q "$TOOLS/quick-sharun.sh" -O "$WORK/quick-sharun"
chmod +x "$WORK/get-debloated-pkgs.sh" "$WORK/quick-sharun"
(cd "$WORK" && ./get-debloated-pkgs.sh --add-common --add-mesa --prefer-nano)
group_end

# quick-sharun reads the app out of /usr, not out of target/.
install -Dm755 "$(release_dir "$TARGET")/icon-gtk" /usr/bin/icon-gtk
install -Dm644 crates/icon-gtk/assets/icon-256.png /usr/share/icons/hicolor/256x256/apps/icon-gtk.png
install -Dm644 crates/icon-gtk/icon-gtk.desktop /usr/share/applications/icon-gtk.desktop

group_start "AppImage"
# appimagetool reads OUTPATH/OUTNAME/VERSION, and emits the .zsync from
# GITHUB_REPOSITORY when that is set. Do not override APPIMAGETOOL_LINK:
# quick-sharun sha256-checks the appimagetool it ships with.
export OUTPATH="$OUT_DIR"
export OUTNAME="${PRODUCT}-gui-linux-${ARCH}-${VERSION}.AppImage"
export VERSION
export ICON=/usr/share/icons/hicolor/256x256/apps/icon-gtk.png
export DESKTOP=/usr/share/applications/icon-gtk.desktop
# libdbus is dlopened when a file dialog opens, so strace mode never sees it
# and it has to be named (as IRIS does): the portal stack around GTK's file
# dialog is not all GIO.
LIBDBUS=/usr/lib/libdbus-1.so.3
[ -e "$LIBDBUS" ] || die "$LIBDBUS not found (install dbus)"
# ALSA's own plugins are dlopened too (cpal reaches PipeWire or PulseAudio
# through them); carry the ones a desktop has.
ALSA_PLUGINS=""
if [ -d /usr/lib/alsa-lib ]; then
    ALSA_PLUGINS=$(find /usr/lib/alsa-lib -name 'libasound_module_*.so' | tr '\n' ' ')
fi
(cd "$WORK" && ./quick-sharun /usr/bin/icon-gtk "$LIBDBUS" $ALSA_PLUGINS)
find "$WORK/AppDir" -name 'libdbus-1.so.3*' | grep -q . \
    || die "libdbus-1.so.3 was not bundled; the file dialogs would not reach the portal"

# quick-sharun copies only the hicolor icon theme; GTK 4 and libadwaita draw
# their own controls from Adwaita, so carry it (a host without it shows
# broken-image boxes for the window buttons and the arrows).
ADWAITA=/usr/share/icons/Adwaita
[ -d "$ADWAITA" ] || die "$ADWAITA not found (install adwaita-icon-theme)"
mkdir -p "$WORK/AppDir/share/icons"
cp -r "$ADWAITA" "$WORK/AppDir/share/icons/"

# The boot ROM, where icon_gui_core::model::paths::bundled_rom looks inside
# a running AppImage.
install -Dm644 "$ROM" "$WORK/AppDir/share/icon-emu/$ROM_NAME"
install -Dm644 LICENSE "$WORK/AppDir/share/doc/icon-emu/LICENSE"
install -Dm644 THIRD_PARTY.md "$WORK/AppDir/share/doc/icon-emu/THIRD_PARTY.md"

(cd "$WORK" && ./quick-sharun --make-appimage)
group_end
rm -rf "$WORK"

[ -f "$OUT_DIR/$OUTNAME" ] || die "quick-sharun did not produce $OUTNAME"
# quick-sharun leaves its own notes beside it; the release ships the
# AppImage and its .zsync.
rm -f "$OUT_DIR/appinfo"
log "done:"; ls -lh "$OUT_DIR" >&2
