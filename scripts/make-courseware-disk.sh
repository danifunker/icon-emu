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
# With ICON2_OUT=FILE it also writes the standalone ICON2 copy (below); with
# CROSSCOUNTRY_ZIP=FILE it adds Crosscountry Canada (below).
#
# DISK1 gives the system folders and both disks give the courseware, DISK1
# first and DISK2 replacing what they share (/oess, /french, /amb, the
# /school_board applications, the few /user_cmds the courseware runs and
# ICON-LOOK's interface files, /icon_look/if, which start each tool).
# TOUR is a LEXICON disk with /oess/tourcntrl and /oess/tour. Nothing of the
# schools' own is copied: no home folders or class folders, no class lists,
# class records or rosters the courseware kept, no DOS work disks, no site
# programs (anything outside the lists below). Of the DOS programs only
# those in DOS_TOOLS come, with MS-DOS and an empty work disk. OUT boots the
# emulated LEXICON as it is; ICON2_OUT (or `icon-cli disk OUT icon2 OUT2`)
# is an ICON2 Disk card copy. The result holds the publishers' software and licences:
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
    # Puddles to Pondwater ends at its title ("File not open for read") without
    # a class list of exactly 1,347 bytes: a header, then 37 records of name
    # [17], login [17] and flags (2 = in use), the first unused. A generic one.
    if disk "$TMP" ls /oess/tando/ppv1 >/dev/null 2>&1; then
        python3 -c '
import struct, sys
b = bytearray(1347)
struct.pack_into("<HHH", b, 0, 1347, 0x322, 0x186)
struct.pack_into("<H", b, 13, 37)
struct.pack_into("<17s17sH", b, 15 + 36, b"student", b"student", 2)
open(sys.argv[1], "wb").write(b)' "$work/names"
        for f in names nam_file; do
            disk "$TMP" put "$work/names" "/oess/tando/ppv1/$f" --replace >/dev/null
            disk "$TMP" chmod "/oess/tando/ppv1/$f" rwam r r >/dev/null
        done
    fi
    for f in $(disk "$TMP" ls /oess/tando/m2v1/units 2>/dev/null | awk '{sub("/$", "", $NF); print $NF}' | grep -v '^file$'); do
        rmq "/oess/tando/m2v1/units/$f"
    done

    # DOS programs, which ICON-LOOK starts through QDOS (docs/REBUILD.md):
    # each one's /dos_cmds script and pseudo-disk, QDOS's MS-DOS boot disk
    # and the empty work disk the scripts copy into the user's folder. Only
    # these, from the second disk: its /dos also holds the schools' own DOS
    # work disks. Their free space is zeroed (dos_disk.py clean), so nothing
    # deleted on them comes along.
    disk "$TMP" mkdir /dos >/dev/null 2>&1 || true
    for f in MSDOS.pf work.ph $(for t in $DOS_TOOLS; do echo "$t.ph"; done); do
        disk "$CW_DISK2" get "/dos/$f" "$work/$f" >/dev/null
        python3 "$CW_SCRIPTS/dos_disk.py" clean "$work/$f" >/dev/null
        # The empty work disk holds a WORKS folder, for Microsoft Works, which
        # isn't on this disk; check_dos would add "Microsoft Works 2.0
        # FILES" to the user's desktop for it.
        if [ "$f" = work.ph ]; then
            python3 "$CW_SCRIPTS/dos_disk.py" rm "$work/$f" WORKS >/dev/null
        fi
        disk "$TMP" put "$work/$f" "/dos/$f" --replace >/dev/null
        disk "$TMP" chmod "/dos/$f" rwa-m r r >/dev/null
        echo "copied /dos/$f from $(basename "$CW_DISK2")"
    done
    # ICON-LOOK starts a DOS tool through /icon_look/cmds/check_dos, which
    # only the second disk lets everyone run (the first: its owner only).
    disk "$TMP" chmod /icon_look/cmds/check_dos rem e e >/dev/null
    # The scripts refuse to run on a fileserver (`/sys/machine_test +f`:
    # "must be run on a workstation"), and a standalone ICON2 is its own
    # fileserver, so that check is left out of the copies.
    for t in $DOS_TOOLS; do
        disk "$CW_DISK2" cp "/dos_cmds/$t" "$TMP" /dos_cmds --replace >/dev/null
        disk "$TMP" get "/dos_cmds/$t" "$work/dos_cmd" --text >/dev/null
        awk '$0 == "/sys/machine_test +f" { skip = 1 } !skip { print } skip && $1 == "endif" { skip = 0 }' \
            "$work/dos_cmd" > "$work/dos_cmd.new"
        disk "$TMP" put "$work/dos_cmd.new" "/dos_cmds/$t" --text --replace >/dev/null
        disk "$TMP" chmod "/dos_cmds/$t" rwaem re re >/dev/null
        echo "copied /dos_cmds/$t from $(basename "$CW_DISK2")"
    done
    # Crosscountry Canada (Didatech, 1991; never an ICON title on these
    # disks), from the archive.org zip in CROSSCOUNTRY_ZIP: its files in
    # C:\CROSSCOU of a new pseudo hard disk, with a GO.BAT, which MS-DOS's
    # AUTOEXEC.BAT runs from C:. CCAN.EXE stops unless DOS has 615Dh
    # paragraphs (about 390K) free; QDOS gives MS-DOS about 405K on an
    # ICON2, of which the boot disk's FILES=40 and BUFFERS=20 take 15K, so
    # it boots from a copy with FILES=20 and BUFFERS=10, MSDOSsmall.pf. With
    # less than 488K it asks for Enter ("reduced response time").
    if [ -n "${CROSSCOUNTRY_ZIP:-}" ]; then
        rm -rf "$work/ccan" "$work/ccanzip"
        mkdir -p "$work/ccan/CROSSCOU" "$work/ccanzip"
        unzip -q "$CROSSCOUNTRY_ZIP" -d "$work/ccanzip"
        (cd "$work/ccanzip/Crosscou" && cp -Rp AUTHOR.EXE C2.EXE CCAN.EXE CCANDEMO.EXE CCANPARM.DAT CONFIG.EXE \
            XDATA.DAT XGR.DAT CCANDAT "$work/ccan/CROSSCOU/")
        # Under QDOS its music stops on the first note without this.
        chmod u+w "$work/ccan/CROSSCOU/CCAN.EXE"
        python3 "$CW_SCRIPTS/crosscountry_music.py" "$work/ccan/CROSSCOU/CCAN.EXE"
        printf 'c:\r\ncd \\crosscou\r\nccan\r\na:qnx\r\n' > "$work/ccan/GO.BAT"
        python3 "$CW_SCRIPTS/dos_disk.py" make "$work/CrossCanada.ph" 1024 "$work/ccan" >/dev/null
        disk "$TMP" put "$work/CrossCanada.ph" /dos/CrossCanada.ph --replace >/dev/null
        disk "$TMP" chmod /dos/CrossCanada.ph rwa-m r r >/dev/null
        cp "$work/MSDOS.pf" "$work/MSDOSsmall.pf"
        printf 'device=ansi_con.sys\r\nfiles=20\r\nbuffers=10\r\n' > "$work/config.sys"
        python3 "$CW_SCRIPTS/dos_disk.py" put "$work/MSDOSsmall.pf" CONFIG.SYS "$work/config.sys" >/dev/null
        disk "$TMP" put "$work/MSDOSsmall.pf" /dos/MSDOSsmall.pf --replace >/dev/null
        disk "$TMP" chmod /dos/MSDOSsmall.pf rwa-m r r >/dev/null
        # Its /dos_cmds script, after install_dos_pgm's (BigSplash, without
        # the workstation check). The game keeps its saved games
        # (CCANDAT\*.UMG), options (CCANPARM.DAT) and TIMING.DAT in its own
        # folder, so each user gets a copy of its disk in their folder the
        # first time, mounted read-write as C:, as the work disks are.
        # It needs CGA graphics, which QDOS gives only on an ICON2 or later:
        # on an original ICON (machine_test +t: 0) it would draw nothing and
        # leave the user at a blank screen, so the script stops there.
        printf '%s\n' \
            '/sys/machine_test +t' \
            'if eq #? 0000 then' \
            ' type Crosscountry Canada needs CGA graphics: it runs on an ICON2.' \
            ' stype "Press Enter to go back. "' \
            ' exit' \
            'endif' \
            'if +f CrossCanada.ph goto have' \
            'type Making your copy of Crosscountry Canada, please wait.' \
            'copy [1]1:/dos/CrossCanada.ph CrossCanada.ph' \
            ':have' \
            '!qdos a=[1]/dos/MSDOSsmall.pf,r c=CrossCanada.ph,rw  p1=$sp,[1]/spool/parallel s1=$sp,[1]/spool/parallel #1 #2 #3 #4 #5 #6 #7 #8 #9' \
            > "$work/CrossCanada"
        disk "$TMP" put "$work/CrossCanada" /dos_cmds/CrossCanada --text --replace >/dev/null
        disk "$TMP" chmod /dos_cmds/CrossCanada rwaem re re >/dev/null
        printf '"ICON_LOOK\036swr QNX_R -ui\036!/icon_look/cmds/check_dos $ADRIVE:/dos_cmds/CrossCanada\036' > "$work/ccan_if"
        disk "$TMP" put "$work/ccan_if" /icon_look/if/CrossCanada --replace >/dev/null
        echo "made /dos/CrossCanada.ph and /dos/MSDOSsmall.pf from $(basename "$CROSSCOUNTRY_ZIP")"
    fi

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

[ $# -ge 4 ] || { sed -n '2,27p' "$0"; exit 2; }
export COURSEWARE_PHASE=copy CW_DISK1="$1" CW_DISK2="$2" CW_TOUR="$3"
export CW_SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
# DOS tools (/dos_cmds on the second disk) that run on the emulated ICON2:
# Ernie's Big Splash (Children's Television Workshop, 1987), CGA.
export DOS_TOOLS="BigSplash"
export MENU_DOS="$DOS_TOOLS"
# The second disk calls it "Big Splash".
export MENU_TITLES="BigSplash:Ernie's Big Splash"
# Optional, from outside: CROSSCOUNTRY_ZIP, Crosscountry_Canada_1991.zip
# from https://archive.org/details/msdos_Crosscountry_Canada_1991 (above).
export EXTRA="$0" MENU_SOURCES="$2"
export USERS="admin:password:4:255.255 teacher:password:2:2.1 student:password:1:2.2"
# The tour (its interface file is written above). Foodfare (tandoffexec)
# is left out by itself: only an empty folder of it is on either disk.
export MENU_TOOLS="/oess/tourcntrl:TOUR OF THE UNIVERSE:micro_news:tour_bag:1045"
if [ -n "${CROSSCOUNTRY_ZIP:-}" ]; then
    CROSSCOUNTRY_ZIP=$(cd "$(dirname "$CROSSCOUNTRY_ZIP")" && pwd)/$(basename "$CROSSCOUNTRY_ZIP")
    export CROSSCOUNTRY_ZIP
    MENU_TOOLS="$MENU_TOOLS
/dos_cmds/CrossCanada:Crosscountry Canada:BigSplash"
fi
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
"$(dirname "$0")/make-500-disk.sh" "$1" "$4" "${5:-256}"

# QDOS stops a database administrator (cem_dba) it finds on its own node
# (/util/stop_dbase) and starts a new one when DOS ends; ICON-LOOK keeps
# talking to the old one and says "Error Number 13 ... Unable to read your
# database record" for good. A workstation's administrator is on the
# fileserver and QDOS leaves it alone, but on the standalone ICON2 (and on
# the fileserver's own console) it is ICON-LOOK's own. So /util/stop_dbase
# is not executable on either disk, the same on both: QDOS goes on without
# it. (The Backup toolbox's configuration restore and /sys/env_mgr also run
# it; on these disks they leave the administrator running.) After the rdf
# step, which sets it back.
ICON_CLI=${ICON_CLI:-target/release/icon-cli}
"$ICON_CLI" disk "$4" chmod /util/stop_dbase rm - - >/dev/null

# ICON2_OUT: also the standalone ICON2 copy (the Disk card, node 1), made
# from OUT, so the two disks hold the same files.
if [ -n "${ICON2_OUT:-}" ]; then
    "$ICON_CLI" disk "$4" icon2 "$ICON2_OUT" --node 1 --replace
fi
