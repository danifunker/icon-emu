#!/bin/sh
# Build a clean release 5.00 system disk for the emulated LEXICON from the
# system folders of an existing 5.00 hard disk (docs/PLAN-icon2.md, task A6).
#
#   scripts/make-500-disk.sh SOURCE.img OUT.img [MB]
#
# Optional: USERS, MENU_SOURCES, MENU_TOOLS, MENU_DROP, MENU_DOS, MENU_TITLES and
# EXTRA (below);
# scripts/make-courseware-disk.sh sets them all.
#
# SOURCE is any hard-disk image with a release 5.00 QNX volume (for example a
# PC fileserver's disk); it is only read. OUT gets an empty MB-megabyte disk
# (default 256), the system and application folders below, the release's own
# fresh user and hardware databases (root / superuser), the default network
# configuration of a one-fileserver network, and a LEXICON boot loader.
#
# Nothing personal or site-specific is copied: no /user, no password or user
# database, no network, node or printer configuration, no per-node start-up
# files, no ICON-LOOK welcome message, classes or enrolments. The result is
# still the 5.00.02 release, which is not ours to share:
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
# The same per-node files again, as a site kept them in /config/init.
for f in $(disk "$TMP" ls /config/init 2>/dev/null | awk '{print $NF}' | grep -E '^u_(sys|dfs)\.'); do
    disk "$TMP" rm "/config/init/$f" >/dev/null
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

# Anything more to copy (make-courseware-disk.sh): a shell file run here,
# with $TMP the disk being built and disk() the image tool.
if [ -n "${EXTRA:-}" ]; then
    . "$EXTRA"
fi

# The release's own owners and permissions, and the folders it lists
# (/spool/parallel and /spool/serial, which WPRO's spooler writes to; /tmp
# open to all), from its distribution file, /config/rdf_os.
disk "$TMP" get /config/rdf_os "$work/rdf_os" >/dev/null
disk "$TMP" rdf "$work/rdf_os"

# ICON-LOOK users (scripts/icon_look_users.py), name:password:type
# [:group.member]: by default admin / admin, a site administrator, and
# student / student. Also gives the hardware database its fileserver,
# node 1, which ICON-LOOK's own user tools check.
USERS=${USERS:-admin:admin:4 student:student:1}
db=$(mkdir -p "$work/db" && echo "$work/db")
for f in $(disk "$TMP" ls /config | awk '{print $NF}' | grep -E '^(user|hw)_dbase\.(dat|kds|ky[a-d])$'); do
    disk "$TMP" get "/config/$f" "$db/$f" >/dev/null
done
disk "$TMP" get /util/new_user "$db/new_user" >/dev/null
python3 "$(dirname "$0")/icon_look_users.py" "$db" "$db/new_user" $USERS | tee "$work/users.txt"
for f in $(ls "$db" | grep -E '^(user|hw)_dbase\.'); do
    disk "$TMP" put "$db/$f" "/config/$f" --replace >/dev/null
done
# Each home folder belongs to its user, as maintain_users makes it, and
# holds the STUDENT_SPACE file it writes (the name, then the folder, fixed
# width): without it ICON-LOOK cannot load the user's lists, and the
# courseware keeps its work and scratch files in the home folder.
names=""
for u in $USERS; do
    n=${u%%:*}
    names="$names $n"
    gm=$(sed -n "s/^$n: .*group.member \([0-9.]*\)$/\1/p" "$work/users.txt")
    disk "$TMP" mkdir "/user/$n" >/dev/null 2>&1 || true
    printf '%-25s%-100s\036' "$n" "/user/$n" > "$work/space"
    disk "$TMP" put "$work/space" "/user/$n/STUDENT_SPACE" --replace >/dev/null
    disk "$TMP" chown "/user/$n" "$gm" >/dev/null
    disk "$TMP" chown "/user/$n/STUDENT_SPACE" "$gm" >/dev/null
done
# /tmp is open to everyone, as on the release's own disks.
disk "$TMP" chmod /tmp rc-m rc rc >/dev/null

# ICON-LOOK's menus (scripts/icon_look_menus.py), made afresh: the source's
# tools, then those of each MENU_SOURCES image, and MENU_TOOLS
# (DIR/NAME:TITLE:LIKE, one a line); one class, holding the users. The source's own
# classes and enrolments name its school's teachers and pupils.
mkdir -p "$work/icon_look"
disk "$TMP" get /config/icon_look "$work/icon_look" >/dev/null
i=0
srcs=""
for img in "$SRC" ${MENU_SOURCES:-}; do
    i=$((i + 1))
    disk "$img" get /config/icon_look "$work/src$i" >/dev/null
    srcs="$srcs $work/src$i"
done
set --
nl='
'
old_ifs=$IFS
IFS=$nl
for t in ${MENU_TOOLS:-}; do
    set -- "$@" --tool "$t"
done
IFS=$old_ifs
for t in ${MENU_DROP:-}; do
    set -- "$@" --drop "$t"
done
for t in ${MENU_DOS:-}; do     # DOS tools (/dos_cmds) to keep, by name
    set -- "$@" --dos "$t"
done
IFS=$nl
for t in ${MENU_TITLES:-}; do  # NAME:TITLE, one a line: a tool's new title
    set -- "$@" --title "$t"
done
IFS=$old_ifs
ICON_CLI="$ICON_CLI" python3 "$(dirname "$0")/icon_look_menus.py" "$work" "$TMP" $srcs "$@" \
    --users "$db/user_dbase" --enrol $names
for f in $(ls "$work/icon_look" | grep -E '_DBASE\.|^GLOBALS\.'); do
    disk "$TMP" put "$work/icon_look/$f" "/config/icon_look/$f" --replace >/dev/null
done
for f in $(ls "$work/if"); do
    disk "$TMP" put "$work/if/$f" "/icon_look/if/$f" --replace >/dev/null
done
disk "$TMP" rm '/user/16$' >/dev/null 2>&1 || true
disk "$TMP" mkdir '/user/16$' >/dev/null
for f in DISPLAY_SPACE STUDENT_LIST; do
    disk "$TMP" put "$work/class/$f" "/user/16\$/$f" >/dev/null
done
# The class folder is open to its members, as maintain_classes leaves it.
disk "$TMP" chmod '/user/16$' rc-m rc rc >/dev/null
disk "$TMP" chmod '/user/16$/DISPLAY_SPACE' rwa-m rwa-m rwa-m >/dev/null

# Everything onto a fresh disk: what was deleted or replaced above (the
# source's user database, the class lists in its courseware) is still in
# this one's free blocks and directory slots. Folders first, while the disk
# is empty: a folder's first block must lie in the first 32 MB, as its
# children keep its block number in 16 bits.
if [ -n "${BLANK:-}" ]; then
    cp "$BLANK" "$TMP.2"
else
    disk "$TMP.2" new --mb "$MB" --replace >/dev/null
fi
disk "$TMP" get / "$work/all" >/dev/null
(cd "$work/all" && find . -mindepth 1 -type d | sed 's/^\.//' | sort) | while read -r d; do
    disk "$TMP.2" mkdir "$d" >/dev/null
done
disk "$TMP" cp / "$TMP.2" / --replace >/dev/null
mv "$TMP.2" "$TMP"
rm -r "$work"

disk "$TMP" lexicon "$OUT" --replace
rm "$TMP"
disk "$OUT" check
