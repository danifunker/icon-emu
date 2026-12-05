#!/bin/sh
# Build a clean release 5.00 system disk for the emulated LEXICON from the
# system folders of an existing 5.00 hard disk (docs/PLAN-icon2.md, task A6).
#
#   scripts/make-500-disk.sh SOURCE.img OUT.img [MB]
#
# SOURCE is any hard-disk image with a release 5.00 QNX volume (for example a
# PC fileserver's disk); it is only read. OUT gets an empty MB-megabyte disk
# (default 256), the system and application folders below, the release's own
# fresh user and hardware databases (root / superuser), the default network
# configuration of a one-fileserver network, and a LEXICON boot loader.
#
# Nothing personal or site-specific is copied: no /user, no password or user
# database, no network, node or printer configuration, no per-node start-up
# files, no ICON-LOOK welcome message. The result is still the 5.00.02 release, which is not ours to share:
# keep it out of the repository.
set -eu

ICON_CLI=${ICON_CLI:-target/release/icon-cli}
SRC=$1
OUT=$2
MB=${3:-256}
TMP=${OUT}.build
REF=${REF:-disks/lexicon-4.10.01-64mb.img}   # its /config/net.config is the default network

# System folders, then application folders that hold only programs and their data.
SYSTEM="boot cmds config drivers sys util lib fonts icons icon_look help dos_cmds"
APPS="wpro fwpro qterm tkitlib sm_tkitlib mathlib demo_lib develop_lib sound_demos spectricon public_domain"

# Site-specific or personal files in /config.
EXCLUDE="user_dbase.dat user_dbase.kds user_dbase.kya user_dbase.kyb user_dbase.kyc user_dbase.kyd
hw_dbase.dat hw_dbase.kds hw_dbase.kya hw_dbase.kyb hw_dbase.kyc
net.config net.config.old net.config.serv net.config_ net.step.2 node1 node2 node3
p1 p2 p3 p4 p5 pd1 pd2 pd3 pd4 pd5 pdbase pass pass.cluster solo.pass jblconfig msg
printerlist print_errors dos_license.cfg user_fs_sys.init"

disk() { "$ICON_CLI" disk "$@"; }

if [ -n "${BLANK:-}" ]; then
    cp "$BLANK" "$TMP"          # an empty disk made elsewhere (BLANK=...), e.g. by rb-cli new hd icon
else
    disk "$TMP" new --mb "$MB" --replace >/dev/null
fi
for d in $SYSTEM $APPS; do
    if disk "$SRC" ls "/$d" >/dev/null 2>&1; then
        disk "$SRC" cp "/$d" "$TMP" / >/dev/null
        echo "copied /$d"
    else
        echo "no /$d on the source; skipped"
    fi
done
for d in user tmp spool; do
    disk "$TMP" mkdir "/$d" 2>/dev/null || true
done

# /config: drop what is site-specific, then install the release's own defaults.
for f in $EXCLUDE; do
    disk "$TMP" rm "/config/$f" >/dev/null 2>&1 || true
done
for f in $(disk "$TMP" ls /config | awk '{print $NF}' | grep -E '^(u_sys|u_dfs)\.'); do
    disk "$TMP" rm "/config/$f" >/dev/null
done
work=$(mktemp -d)
for f in user_dbase.dat user_dbase.kds user_dbase.kya user_dbase.kyb user_dbase.kyc user_dbase.kyd \
         hw_dbase.dat hw_dbase.kds hw_dbase.kya hw_dbase.kyb hw_dbase.kyc; do
    disk "$TMP" get "/config/$f.n" "$work/$f" >/dev/null
    disk "$TMP" put "$work/$f" "/config/$f" --replace >/dev/null
done
disk "$REF" get /config/net.config "$work/net.config" >/dev/null
disk "$TMP" put "$work/net.config" /config/net.config --replace >/dev/null
# CD-ROM application licences: one "<VOLUME LABEL> users" line per title
# (install_dos_pgm writes them; cd_server matches the disc's ISO volume label,
# upper case, and lets any other title have 24 users). cd_server warns
# "Can't read license info" without the file, and wants at least one line.
printf '<SAMPLE CD> 24\n' > "$work/dos_license.cfg"
disk "$TMP" put "$work/dos_license.cfg" /config/dos_license.cfg --text --replace >/dev/null
# ICON-LOOK's welcome text is the site's own: a generic one instead.
printf 'Welcome to ICON-LOOK!\n' > "$work/system_message"
disk "$TMP" put "$work/system_message" /config/icon_look/system_message --text --replace >/dev/null

# ICON-LOOK users (scripts/icon_look_users.py): admin / admin, a site
# administrator, and student / student. Also gives the hardware database its
# fileserver, node 1, which ICON-LOOK's own user tools check.
db=$(mkdir -p "$work/db" && echo "$work/db")
for f in $(disk "$TMP" ls /config | awk '{print $NF}' | grep -E '^(user|hw)_dbase\.(dat|kds|ky[a-d])$'); do
    disk "$TMP" get "/config/$f" "$db/$f" >/dev/null
done
disk "$TMP" get /util/new_user "$db/new_user" >/dev/null
python3 "$(dirname "$0")/icon_look_users.py" "$db" "$db/new_user" admin:admin:4 student:student:1
for f in $(ls "$db" | grep -E '^(user|hw)_dbase\.'); do
    disk "$TMP" put "$db/$f" "/config/$f" --replace >/dev/null
done
for u in admin student; do
    disk "$TMP" mkdir "/user/$u" >/dev/null 2>&1 || true
done
rm -r "$work"

disk "$TMP" lexicon "$OUT" --replace
rm "$TMP"
disk "$OUT" check
