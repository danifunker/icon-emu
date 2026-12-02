#!/usr/bin/env bash
# Build and package the ICON emulator for Linux, as IRIS does:
#   - icon-gtk, the GTK 4 desktop app, with the bundled Rel 2.11 boot ROM in
#     /usr/share/icon-emu: ICON-emu-gui-linux-<arch>-<version>.deb, .rpm and
#     .pkg.tar.zst (Arch), and with --formats tar a plain .tar.gz (the app,
#     its .desktop file and icon, the ROM beside it);
#   - icon-cli and icon-ci, the command-line programs, with the ROM, in
#     ICON-emu-cli-linux-<arch>-<version>.tar.gz.
# arch: x64, arm64, riscv64. The AppImage is scripts/dist/appimage.sh's.
#
#   scripts/dist/package-linux.sh [options] [--formats deb,rpm,pkg,tar]
#
# Cross builds (any --target whose arch differs from the host) strip with
# <triple>-strip and read the rpm's library needs with <triple>-objdump,
# since the host tools cannot read a foreign ELF. They expect the cross linker
# and pkg-config environment to be set up already (see build.yml's riscv64 job).
#
# Build on the oldest glibc you want to support: CI uses ubuntu-24.04 (and
# Debian 13 for riscv64).
# Needs: cargo-deb, cargo-generate-rpm, dpkg-deb, rpm, zstd.
source "$(dirname "$0")/lib.sh"

FORMATS="deb,rpm,pkg"
parse_common_args "$@"
set -- ${REST[@]+"${REST[@]}"}
while [ $# -gt 0 ]; do
    case "$1" in
        --formats) FORMATS="$2"; shift 2 ;;
        -h|--help) sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'; common_usage; exit 0 ;;
        *) die "unknown option: $1" ;;
    esac
done

case "$TARGET" in
    x86_64-unknown-linux-*)  ARCH=x64;     DEB_ARCH=amd64;   PKG_ARCH=x86_64 ;;
    aarch64-unknown-linux-*) ARCH=arm64;   DEB_ARCH=arm64;   PKG_ARCH=aarch64 ;;
    riscv64*-linux-*)        ARCH=riscv64; DEB_ARCH=riscv64; PKG_ARCH=riscv64 ;;
    *) die "package-linux.sh does not package $TARGET" ;;
esac

HOST=$(host_target)
CROSS=0
[ "${HOST%%-*}" = "${TARGET%%-*}" ] || CROSS=1
if [ "$CROSS" = 1 ]; then
    TRIPLE_PREFIX="${TARGET%%-*}"; TRIPLE_PREFIX="${TRIPLE_PREFIX%gc}-linux-gnu"
    STRIP="${TRIPLE_PREFIX}-strip"
    OBJDUMP="${TRIPLE_PREFIX}-objdump"
else
    STRIP="strip"
    OBJDUMP="objdump"
fi

has_format() { case ",$FORMATS," in *",$1,"*) return 0 ;; *) return 1 ;; esac; }

build_cli "$TARGET"
build_app "$TARGET" icon-gtk

REL=$(release_dir "$TARGET")
GUI_BIN="$REL/icon-gtk"
[ -x "$GUI_BIN" ] || die "$GUI_BIN was not built"
for b in "${CLI_BINS[@]}"; do [ -x "$REL/$b" ] || die "$REL/$b was not built"; done
# Smaller packages: strip here, with a strip that can read this ELF, and
# tell the packagers not to strip again.
"$STRIP" "$GUI_BIN" "${CLI_BINS[@]/#/$REL/}"

# The packages take the ROM from target/rom/ (crates/icon-gtk/Cargo.toml's
# assets); bundled_rom keeps its checked copy there, or this puts one there.
ROM=$(bundled_rom)
mkdir -p "$DIST_ROOT/target/rom"
[ "$ROM" -ef "$DIST_ROOT/target/rom/$ROM_NAME" ] || cp "$ROM" "$DIST_ROOT/target/rom/$ROM_NAME"

PKGVER=$(pkg_version "$VERSION")
BASE="${PRODUCT}-gui-linux-${ARCH}-${VERSION}"
GTK_DIR=crates/icon-gtk
GUI_SHA=$(sha256sum "$GUI_BIN" | cut -d' ' -f1)

# cargo-deb and cargo-generate-rpm pick the binary out of the manifest's asset
# list themselves, and only rewrite a source path that starts with exactly
# `target/release/` to this build's target directory. Spell it any other way
# and they quietly package whatever sits in the host's target/release instead,
# which is a different (and on a cross build, a foreign) binary. Compare what
# came out with what we built, so that mistake fails here.
same_binary() {  # <extracted binary> <what produced it>
    local got
    got=$(sha256sum "$1" | cut -d' ' -f1)
    [ "$got" = "$GUI_SHA" ] || die "$2 holds a different icon-gtk than the one built for $TARGET ($got, expected $GUI_SHA); check the asset path in $GTK_DIR/Cargo.toml"
}

if has_format deb; then
    group_start "deb"
    need cargo-deb dpkg-deb
    cargo deb -p icon-gtk --target "$TARGET" --no-build --no-strip \
        --deb-version "$PKGVER" -o "$OUT_DIR/$BASE.deb"
    dpkg-deb -f "$OUT_DIR/$BASE.deb" Package Version Architecture Depends
    [ "$(dpkg-deb -f "$OUT_DIR/$BASE.deb" Architecture)" = "$DEB_ARCH" ] \
        || die "$BASE.deb is not Architecture: $DEB_ARCH"
    # cargo-deb only warns when $auto cannot resolve the shared-library deps,
    # and then ships an empty Depends. Catch that here.
    DEPENDS=$(dpkg-deb -f "$OUT_DIR/$BASE.deb" Depends)
    case "$DEPENDS" in *libc6*) ;; *) die "deb Depends did not resolve (no libc6): $DEPENDS" ;; esac
    case "$DEPENDS" in *-cross*) die "deb Depends names a cross-toolchain package: $DEPENDS" ;; esac
    case "$DEPENDS" in *libgtk-4*) ;; *) die "deb Depends does not name GTK 4; is this the GTK app? $DEPENDS" ;; esac
    D=$(stage_dir)
    dpkg-deb -x "$OUT_DIR/$BASE.deb" "$D"
    [ -x "$D/usr/bin/icon-gtk" ] || die "$BASE.deb does not install /usr/bin/icon-gtk"
    [ -s "$D/usr/share/icon-emu/$ROM_NAME" ] || die "$BASE.deb does not install the boot ROM"
    same_binary "$D/usr/bin/icon-gtk" "$BASE.deb"
    rm -rf "$D"
    group_end
fi

if has_format rpm; then
    group_start "rpm"
    need cargo-generate-rpm rpm
    META="version = \"$PKGVER\""
    RPM_ARGS=()
    if [ "$CROSS" = 1 ]; then
        # Auto-requires runs the host ldd, which cannot load a foreign ELF, so
        # list the soname()(64bit) requirements from the cross objdump instead.
        REQS=$("$OBJDUMP" -p "$GUI_BIN" \
            | awk '$1 == "NEEDED" { printf "%s\"%s()(64bit)\" = \"*\"", sep, $2; sep = ", " }')
        [ -n "$REQS" ] || die "no NEEDED entries in $GUI_BIN"
        META="$META
requires = { $REQS }"
        RPM_ARGS+=(--auto-req disabled)
    fi
    rm -rf "target/$TARGET/generate-rpm"
    # cargo-generate-rpm's -p is the crate's DIRECTORY, not its package name.
    cargo generate-rpm -p "$GTK_DIR" --target "$TARGET" --arch "$PKG_ARCH" \
        ${RPM_ARGS[@]+"${RPM_ARGS[@]}"} --set-metadata "$META"
    mv "target/$TARGET/generate-rpm/"*.rpm "$OUT_DIR/$BASE.rpm"
    rpm -qp --qf '%{NAME} %{VERSION} %{ARCH}\n' "$OUT_DIR/$BASE.rpm"
    [ "$(rpm -qp --qf '%{ARCH}' "$OUT_DIR/$BASE.rpm")" = "$PKG_ARCH" ] \
        || die "$BASE.rpm is not arch $PKG_ARCH"
    rpm -qpl "$OUT_DIR/$BASE.rpm" | grep -qx /usr/bin/icon-gtk \
        || die "$BASE.rpm does not install /usr/bin/icon-gtk"
    rpm -qpl "$OUT_DIR/$BASE.rpm" | grep -qx "/usr/share/icon-emu/$ROM_NAME" \
        || die "$BASE.rpm does not install the boot ROM"
    if command -v rpm2cpio >/dev/null && command -v cpio >/dev/null; then
        D=$(stage_dir)
        (cd "$D" && rpm2cpio "$OUT_DIR/$BASE.rpm" | cpio -id --quiet)
        [ -f "$D/usr/bin/icon-gtk" ] || die "$BASE.rpm did not unpack /usr/bin/icon-gtk"
        same_binary "$D/usr/bin/icon-gtk" "$BASE.rpm"
        rm -rf "$D"
    else
        warn "no rpm2cpio and cpio: not checking that $BASE.rpm holds the binary built"
    fi
    group_end
fi

if has_format pkg; then
    group_start "Arch pkg"
    need zstd
    S=$(stage_dir)
    install -Dm755 "$GUI_BIN" "$S/usr/bin/icon-gtk"
    for size in 64 128 256; do
        install -Dm644 "$GTK_DIR/assets/icon-${size}.png" "$S/usr/share/icons/hicolor/${size}x${size}/apps/icon-gtk.png"
    done
    install -Dm644 "$GTK_DIR/icon-gtk.desktop" "$S/usr/share/applications/icon-gtk.desktop"
    install -Dm644 "$DIST_ROOT/target/rom/$ROM_NAME" "$S/usr/share/icon-emu/$ROM_NAME"
    install -Dm644 LICENSE "$S/usr/share/licenses/icon-emu/LICENSE"
    install -Dm644 THIRD_PARTY.md "$S/usr/share/doc/icon-emu/THIRD_PARTY.md"
    # pacman's pkgver may not contain '-' or ':'; ours never do.
    cat > "$S/.PKGINFO" <<EOF
pkgname = icon-emu
pkgbase = icon-emu
pkgver = ${VERSION}-1
pkgdesc = ICON Emulator: the Unisys/CEMCORP ICON and its LEXICON fileserver
url = https://github.com/danifunker/icon-emu
builddate = $(date -u +%s)
packager = ICON emulator release builds
size = $(du -sb "$S/usr" | cut -f1)
arch = ${PKG_ARCH}
license = MIT
license = BSD-3-Clause
depend = gtk4
depend = libadwaita
depend = alsa-lib
EOF
    (cd "$S" && tar --zstd -cf "$OUT_DIR/$BASE.pkg.tar.zst" .PKGINFO usr)
    rm -rf "$S"
    INFO=$(tar --zstd -xOf "$OUT_DIR/$BASE.pkg.tar.zst" .PKGINFO)
    printf '%s\n' "$INFO" | grep -qx "arch = $PKG_ARCH" || die "$BASE.pkg.tar.zst .PKGINFO is not arch $PKG_ARCH"
    printf '%s\n' "$INFO" | grep -qx "depend = gtk4" || die "$BASE.pkg.tar.zst .PKGINFO does not depend on gtk4"
    printf '%s\n' "$INFO" | grep -qx "depend = libadwaita" || die "$BASE.pkg.tar.zst .PKGINFO does not depend on libadwaita"
    tar --zstd -tf "$OUT_DIR/$BASE.pkg.tar.zst" | grep -qx usr/bin/icon-gtk || die "$BASE.pkg.tar.zst does not install usr/bin/icon-gtk"
    group_end
fi

if has_format tar; then
    group_start "GUI tarball"
    S=$(stage_dir)
    GUI_MEMBERS=(icon-gtk icon-gtk.desktop icon-256.png "$ROM_NAME" LICENSE THIRD_PARTY.md)
    cp "$GUI_BIN" "$S/icon-gtk"
    cp "$GTK_DIR/icon-gtk.desktop" "$GTK_DIR/assets/icon-256.png" LICENSE THIRD_PARTY.md "$S/"
    # The app finds the ROM beside itself.
    cp "$DIST_ROOT/target/rom/$ROM_NAME" "$S/$ROM_NAME"
    chmod 644 "$S/$ROM_NAME"
    tar -C "$S" -czf "$OUT_DIR/$BASE.tar.gz" "${GUI_MEMBERS[@]}"
    rm -rf "$S"
    verify_members "$OUT_DIR/$BASE.tar.gz" "${GUI_MEMBERS[@]}"
    group_end
fi

group_start "CLI tarball"
WORK=$(stage_dir)
for b in "${CLI_BINS[@]}"; do
    cp "$REL/$b" "$WORK/$b"
done
stage_cli_extras "$WORK"
CLI="$OUT_DIR/${PRODUCT}-cli-linux-${ARCH}-${VERSION}.tar.gz"
tar -C "$WORK" -czf "$CLI" "${CLI_BINS[@]}" "${CLI_EXTRAS[@]}"
rm -rf "$WORK"
verify_members "$CLI" "${CLI_BINS[@]}" "${CLI_EXTRAS[@]}"
group_end

log "done:"; ls -lh "$OUT_DIR" >&2
