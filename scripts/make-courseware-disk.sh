#!/bin/sh
# Build a release 5.00 courseware disk: the clean system of
# make-500-disk.sh, plus the courseware and applications of two release 5.00
# school disks and Tour of the Universe from a LEXICON disk, with ICON-LOOK
# menus for all of it and three users, password "password":
#
#   admin     the site administrator (ICON-LOOK type 4)
#   teacher   a teacher of the one class, "Icon-Look Class" (type 2)
#   student   a student of it (type 1)
#
#   scripts/make-courseware-disk.sh DISK1.img DISK2.img TOUR.img OUT.img [MB]
#
# DISK1 gives the system folders and both disks give the courseware, DISK1
# first and DISK2 replacing what they share (/oess, /french, /amb, the
# /school_board applications, the few /user_cmds the courseware runs and
# ICON-LOOK's interface files, /icon_look/if, which start each tool).
# TOUR is a LEXICON disk with /oess/tourcntrl and /oess/tour. Nothing of the
# schools' own is copied: no home folders or class folders, no class lists,
# class records or rosters the courseware kept, no DOS programs or disk
# images, no site programs (anything outside the lists below). OUT boots the
# emulated LEXICON as it is; `icon-cli disk OUT icon2 OUT2` makes an ICON2
# Disk card copy. The result holds the publishers' software and licences:
# keep it out of the repository.
set -eu

if [ "${COURSEWARE_PHASE:-}" = copy ]; then
    # Run by make-500-disk.sh (EXTRA): $TMP is the disk being built.
    has() { # IMAGE PATH
        disk "$1" ls "$(dirname "$2")" 2>/dev/null | awk '{sub("/$", "", $NF); print $NF}' | grep -qxF "$(basename "$2")"
    }
    rmq() { disk "$TMP" rm "$1" >/dev/null 2>&1 || true; }
    SCHOOL_BOARD="grolier showntell snt.bag snt.desc spectricon tando
        tandocc21beng tandocc21deng tandocc21eeng tandocwv3beng tandocwv3deng tandocwv3eeng
        ideaware journal_ctrl journal_desc journ_bag_file journal2_ctrl journal2_desc journ2_bag_file
        super_ctrl super_desc super_bag_file"
    USER_CMDS="amb_control sa_amb_control te_amb_control wp wpro wpro.spooler wpro.queue wpro.kill
        fwp fwpro fwpro.spooler fwpro.queue pdevice print_full_scr print_draw sp.dir"
    copies() { # what to copy from each disk, IMAGE PATH a line
        for img in "$CW_DISK1" "$CW_DISK2"; do
            for p in /oess /french /amb /icon_look/if; do echo "$img $p"; done
            for f in $SCHOOL_BOARD; do echo "$img /school_board/$f"; done
            for f in $USER_CMDS; do echo "$img /user_cmds/$f"; done
        done
        for f in tourcntrl tour tour_bag; do echo "$CW_TOUR /oess/$f"; done
    }
    # Every folder first, while the disk is still nearly empty: a folder's
    # first block must lie in the first 32 MB (its children store its block
    # number in 16 bits).
    disk "$TMP" mkdir /school_board >/dev/null 2>&1 || true
    disk "$TMP" mkdir /user_cmds >/dev/null 2>&1 || true
    copies | while read -r img p; do
        has "$img" "$p" || continue
        t="$work/tree$(echo "$img" | cksum | cut -d' ' -f1)$p"
        mkdir -p "$(dirname "$t")"
        disk "$img" get "$p" "$t" >/dev/null
        [ -d "$t" ] || continue
        (cd "$work/tree$(echo "$img" | cksum | cut -d' ' -f1)" && find ".$p" -type d | sed 's/^\.//') | sort |
            while read -r d; do disk "$TMP" mkdir "$d" >/dev/null 2>&1 || true; done
    done
    copies | while read -r img p; do
        has "$img" "$p" || continue
        disk "$img" cp "$p" "$TMP" "$(dirname "$p")" --replace >/dev/null
        echo "copied $p from $(basename "$img")"
    done
    # The tour needs the window manager running before it starts: started
    # by the tour itself it loads just after the tour's data, QNX moves that
    # data as it grows, and the tour's window requests arrive as zeros (no
    # window, no colours, no pointer; docs/ADMIN.md). start_appl waits for
    # each command of an interface file, so a two-line script starts it in
    # the background, then the tour's own launcher with ICON-LOOK's arguments.
    printf '/sys/win_mgr &\n/oess/tourcntrl #1 #2 #3 #4\n' > "$work/tour_start"
    disk "$TMP" put "$work/tour_start" /oess/tour_start --text --replace >/dev/null
    disk "$TMP" chmod /oess/tour_start rwaem re re >/dev/null
    printf '"ICON_LOOK\036swr QNX_R -ui -dbase +icon1 +gtask +speech $SNAP\036/cmds/stty -edit -echo\036!/cmds/sh /oess/tour_start $R_SPACE $U_TYPE $C_FILE $W_FILE\036' > "$work/tour_if"
    disk "$TMP" put "$work/tour_if" /icon_look/if/tourcntrl --replace >/dev/null
    # The tour's sources and build files.
    for f in $(disk "$TMP" ls /oess/tour | awk '{sub("/$", "", $NF); print $NF}' | grep -E '\.[cho]$|^(makefile|makedb|mktour|tlink|dialog\.new)$'); do
        rmq "/oess/tour/$f"
    done

    # What the schools' classes left in the courseware: class and student
    # lists, Greenhouse's class records, Puddles to Pondwater's rosters and
    # group work, Measuring II's per-student units.
    rmq /oess/STUDENT_LIST
    rmq /oess/CLASS_LIST
    if disk "$TMP" ls /oess/tando/ghv3/0 >/dev/null 2>&1; then
        rmq /oess/tando/ghv3/0
        disk "$TMP" mkdir /oess/tando/ghv3/0 >/dev/null
        for f in rec_group rec_gu rec_login rec_options rec_radish rec_seudo; do
            disk "$TMP" cp "/oess/tando/ghv3/$f" "$TMP" /oess/tando/ghv3/0 >/dev/null 2>&1 || true
        done
    fi
    for f in $(disk "$TMP" ls /oess/tando/ppv1 2>/dev/null | awk '{sub("/$", "", $NF); print $NF}' | grep -E '^[0-9]+$|^teacher\.|^(names|nam_file)$'); do
        rmq "/oess/tando/ppv1/$f"
    done
    for f in $(disk "$TMP" ls /oess/tando/m2v1/units 2>/dev/null | awk '{sub("/$", "", $NF); print $NF}' | grep -v '^file$'); do
        rmq "/oess/tando/m2v1/units/$f"
    done

    # The OESS menu (/amb's add_oess and classes read it): both disks'
    # programs and the tour, one line each, by title.
    i=0
    for img in "$CW_DISK1" "$CW_DISK2" "$CW_TOUR"; do
        i=$((i + 1))
        disk "$img" get /oess/OESS_LIST "$work/oess$i" >/dev/null 2>&1 || : > "$work/oess$i"
    done
    python3 - "$work" <<'EOF'
import sys
w = sys.argv[1]
lines = {}
for i in (1, 2, 3):
    for line in open(f'{w}/oess{i}', 'rb').read().split(b'\x1e'):
        if line.strip():
            if i == 3:
                line = b'TOUR OF THE UNIVERSE'.ljust(35) + line[35:]
            lines[line[35:50].strip()] = line
open(f'{w}/OESS_LIST', 'wb').write(b''.join(l + b'\x1e' for l in sorted(lines.values())))
EOF
    disk "$TMP" put "$work/OESS_LIST" /oess/OESS_LIST --replace >/dev/null
    return 0
fi

[ $# -ge 4 ] || { sed -n '2,24p' "$0"; exit 2; }
export COURSEWARE_PHASE=copy CW_DISK1="$1" CW_DISK2="$2" CW_TOUR="$3"
export EXTRA="$0" MENU_SOURCES="$2"
export USERS="admin:password:4:255.255 teacher:password:2:2.1 student:password:1:2.2"
# The tour (its interface file is written above). Foodfare (tandoffexec)
# is left out by itself: only an empty folder of it is on either disk.
export MENU_TOOLS="/oess/tourcntrl:TOUR OF THE UNIVERSE:micro_news:tour_bag:1045"
# Not on this disk: Grolier is a DOS program on CD-ROM (it wants a DOS work
# disk and QDOS); Show N' Tell's program, /user_cmds/snt, is on neither
# school disk; QSPREAD's language and font files (/elsid.lib/qss.txt.e,
# qss.txt.f, qss.font) are on neither either: it shows its credits, then
# "GETC: File not open for read". Spectricon (spec.exe in the first disk's
# menu, /school_board/spectricon on the disk) is copy-protected: its
# CONTROL.EXE carries a licence record with the fingerprint of its own
# directory entry and the school's fileserver serial number, so a copy says
# "no access to run unit file". It needs its installer to run elsewhere.
export MENU_DROP="grolier showntell qspread_ctl spec.exe"
exec "$(dirname "$0")/make-500-disk.sh" "$1" "$4" "${5:-256}"
