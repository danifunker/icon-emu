# Rebuilding an ICON network from scratch

This guide takes you from an empty browser to a working school network: a fileserver running ICON system software 4.10, with on-line Help, MS-DOS, and student accounts. It takes about an hour, most of it waiting for diskettes to copy.

It uses the York University Computer Museum (YUCoM) disk set. The disk images are not included with the emulator.

If you haven't used the page before, read [Using the web page](UI.md) first. For more background on the install, see [Installing in detail](INSTALL.md). Day-to-day running (users, paths, shutting down) is in the [administrator notes](ADMIN.md).

Steps marked ⚠ are taken from the manuals and haven't been tried in the emulator yet. Everything else has.

## What you need

**The boot ROM.** Either ROM works:
- the original **5053 ISS 2** (two 16 KB EPROMs, or one 32 KB image);
- the later **Rel 2.11**. Its workstations need the 4.10.05 upgrade (step 3).

**These diskette images.** The folder names are those of the YUCoM set.

| Use | Folder | File name starts with |
|---|---|---|
| Starting the empty fileserver | `System 4.01.00` | `ICON_SERIES_ICON_FILESERVER_BOOT_DISKETTE_4.01.00` |
| Netcard boot disk (see step 2) | `System 4.10.01` | `ICON_SERIES_ICON_NETCARD_FILESERVER_BOOT_DISK_4.10.01` |
| Configuration | `System 4.10.01` | `ICON_SERIES_CONFIGURATION_DISKETTE_4.10.01` |
| System software, 5 diskettes | `System 4.10.01` | `ICON_SERIES_SYSTEM_SW_DISKETTE_4.10.01_..._DISK_1_OF_5` to `5_OF_5` |
| 4.10.05 upgrade (Rel 2.11 ROM only) | `System 4.10.01` | `ICON_SERIES_SYSTEM_SW_UPGRADE_DISKETTE_4.10.05` |
| On-line Help | `System 4.10.01` | `ICON_SERIES_HELP_DISKETTE_4.10.01` |
| QDOS | `QDOS` | `UNISYS_CANADA_INC._ICON_SERIES_QDOS_4.01.02` |
| MS-DOS 3.2 | `QDOS` | `ICON_SERIES_MS-DOS_BOOT_DISKETTE_LEVEL_3.2` |

Avoid:
- any image with **"(bad sectors)"** in its name. Most of the `System 4.10.01 (Copy 2)` folder is like that; use the copies in `System 4.10.01` instead.
- **`ISSW_4.10.01_Home_brew_fileserver_boot.img`**. Despite its name, it holds the older 4.01 system and can't start workstations.

The administrator's login is **`root`**, password **`superuser`**.

## 1. Choose a hard disk

Under the fileserver, click:
- **New 10 MB** for a small system, or
- **New 64 MB** for a school-sized one. It has two 32 MB volumes (drives 1 and 3).

## 2. Install the system software

1. Insert the **4.01 fileserver boot diskette** and click the fileserver's **Power**. Wait for `Login:` on its screen.
   With a 64 MB disk this takes longer. Wait until `Login:` appears before changing diskettes, or you get "Bad load file".
2. Insert the **4.10.01 Netcard boot disk**. Don't restart anything.
   This makes the fileserver send the newer 4.10 system to the workstation. The 4.01 system has a fault that makes `configure` fail with "old format disk: 16".
3. Click the workstation's **Power**. It starts over the network and shows `Login:`. Log in as `root` / `superuser`.
4. Insert the **Configuration diskette**. On the workstation, type `configure` and press Enter.
5. Click the workstation's screen to capture the mouse. The left mouse button is ACTION. Then:
   1. **OK** to "You will be configuring the NETWORK fileserver".
   2. **OK** to "Are all previously ATTACHED … switched on?".
   3. **Perform**, leaving the name blank.
6. What happens next depends on the disk:
   - **10 MB:** click **OK** on the warning that all files will be erased. The disk is formatted. When the title bar says *Press any key to continue*, press a key.
   - **64 MB:** it asks for System Software diskette 1, then for the Configuration diskette again. It then offers to initialise the volumes; answering **no** is fine. Click **Perform**.
7. Insert **System Software diskette 1 of 5** and click **OK**. Each time it says "Please insert Diskette N", insert the next one and press a key. Each takes a minute or so.
8. At "Installation … complete", press a key, then click **OK**.
9. Click **Eject**. Switch the fileserver off and on again: it now starts from its hard disk. Then switch the workstation off and on.
10. Click the hard disk's **Download .img** to keep a clean copy.

## 3. Upgrade to 4.10.05 (needed with the Rel 2.11 ROM)

Skip this with the original 5053 ROM; it's optional there. Workstations with the Rel 2.11 ROM crash after loading the 4.10.01 system, and the 4.10.05 upgrade fixes that.

The upgrade is installed with `configure`, which only runs when the fileserver has started from a boot diskette. It does **not** erase the hard disk.

1. Insert the **4.01 fileserver boot diskette** and switch the fileserver on, with your installed hard disk attached. Wait for `Login:`.
2. Insert the **4.10.01 Netcard boot disk**. Switch a workstation on and log in as `root`.
3. Insert the **Configuration diskette**. On the workstation, type `configure`.
4. **OK** on "You will be configuring the NETWORK fileserver".
5. When it asks for the first System Software diskette, insert the **4.10.05 upgrade diskette** and click **OK**.
6. When it asks for the Configuration diskette again, insert it and click **OK**.
7. Check that it says "The fileserver's first hard drive will NOT be initialized", then click **Perform**.
8. When it asks for the System Software diskette again, insert the **4.10.05 upgrade diskette** and click **OK**. It reports that Release 4.10.05 is installed.
9. Press a key, then click **OK** on "You have completed the configuration procedure".
10. **Eject**. Switch the fileserver off and on, then the workstations. Run `verify_net` (step 6) as `configure` asks.

## 4. Add on-line Help

1. Start the fileserver from its hard disk, with no diskette in the drive. Log in on the workstation as `root`.
2. Insert the **Help diskette** and type `install_software`.
3. Click the fileserver's line (network, node 1), then **Perform**, **OK**, **OK**. Press a key when asked, then click **OK** and **Quit**.

## 5. Add QDOS and MS-DOS 3.2

QDOS runs MS-DOS on the ICON.

1. Insert the **QDOS diskette**. Run `install_software`, click node 1, then **Perform**.
2. If you installed QDOS before, it asks whether you changed `MSDOS.pf`. Answer **n** to replace it.
3. When it asks for the hard drive number, type **1** (or **3** on a 64 MB disk).
4. When it asks for the MS-DOS 3.2 boot diskette, insert the **MS-DOS 3.2 diskette** and press Enter. It copies the whole diskette.
5. At the end you'll see **`GETC: Read Error`** and a box saying integrity can't be guaranteed. This is harmless: the install script tries to read its last lines from the QDOS diskette, which is no longer in the drive. Click **OK**.

To start MS-DOS, tell `qdos` which pseudo-disk is drive A, read-only (`,r`):

```
qdos a=[1]/dos/MSDOS.pf,r
```

Plain `qdos` stops with "QDOS: Unable to access disk: 1"; press Enter to get back to QNX. Type `qnx` at the DOS prompt to leave MS-DOS. On an original ICON, QDOS runs only simple DOS programs; the [administrator notes](ADMIN.md#qdos-ms-dos) have more. On an ICON2 (release 5.00) the same command runs MS-DOS 3.20 in colour, CGA graphics included ("DOS programs on the courseware disk", below).

## 6. Prepare for user accounts

Run this once, as `root`:

```
verify_net
```

Until you do, `new_user` refuses every cluster number. If `verify_net` asks about a workstation that is switched off, answer **n**. It finishes with `Done.`

## 7. Add students

Run `new_user` once for each student. The usual answers:
- a login name, then a password twice;
- **n** (not privileged);
- the class's group number;
- Enter (cluster 1);
- **n**, **n**, **n** to keep the usual home directory and start-up files;
- **y** to add the user.

The [administrator notes](ADMIN.md#user-accounts) explain each question, and how to start students in the House desktop ⚠.

## 8. Save it

Switch the workstations off first and the fileserver last, once its disk light has been off for a few seconds. Then click **Download .img**.

Keep a copy after each step above. Then a mistake costs you one step rather than the whole build.

## Release 5.00 on a large disk

Release 5.00.02 (December 1993) is newer than any diskette set above. The only copies known are on the hard disks of PC fileservers ("Network386"), which ran it from SCSI drives. Their system can run on the emulated LEXICON from a new, larger disk:

```
scripts/make-500-disk.sh PC-FILESERVER-DISK.img lexicon-500.img 256
```

The script makes an empty 256 MB disk (`icon-cli disk IMG new`), copies the system folders (`/boot`, `/cmds`, `/config`, `/drivers`, `/sys`, `/util`, `/lib`, `/fonts`, `/icons`, `/icon_look`, `/help`, `/dos_cmds`) and the program folders (`/wpro`, `/fwpro`, `/qterm`, the toolkits and demos) with `icon-cli disk cp`, and leaves out everything personal or site-specific: `/user`, the password and user databases, network, node and printer settings, the per-node start-up files, and ICON-LOOK's classes and enrolments. It installs the release's own fresh user and hardware databases (`*.n`; log in as `root` / `superuser`) with two ICON-LOOK users added, `admin` / `admin` (Site Administration) and `student` / `student` (`scripts/icon_look_users.py`, which needs `python3`), fresh ICON-LOOK menus with one class, "Icon-Look Class", holding them (`scripts/icon_look_menus.py`), a one-fileserver `net.config` and a generic `dos_license.cfg` (below). Last it copies every file onto a second empty disk, so nothing deleted or replaced on the way (the source's user database) is left in free blocks, and makes that one boot on the LEXICON (`icon-cli disk IMG lexicon OUT`).

Give the fileserver the 1 MB memory card (**Memory: 1 MB**, or `--ram-kb 1024`). Keep the result to yourself: it is still the 5.00.02 release.

**A courseware disk.** `scripts/make-courseware-disk.sh DISK1.img DISK2.img TOUR.img OUT.img` builds the same clean system and adds the courseware and applications of two release 5.00 school disks (`/oess`, `/french`, `/amb`, the `/school_board` applications and the few `/user_cmds` they run; the second disk's copy of a shared file wins), plus Tour of the Universe from a LEXICON disk that has it in `/oess/tour`. ICON-LOOK's menus list both disks' tools (tools whose program is missing are left out, and DOS programs but two, below) and the tour, all given to the one class. Three users, password `password`: `admin` (Site Administration), `teacher` (the class's teacher) and `student`. Nothing of the schools' own is copied: no home or class folders, no class or student lists, none of the rosters, class records and student work the courseware kept (Greenhouse, Puddles to Pondwater, Measuring II), no site programs. Check the result with your own list of the source schools' names before you share it with anyone; the publishers' licences and credits are part of the software and stay. `icon-cli disk OUT icon2 OUT2 --node 1` makes the standalone ICON2 copy (below); with `ICON2_OUT=OUT2` the script makes it too, with the same files (below). Launch a tool from ICON-LOOK with a double click. Each tool needs its interface file, `/icon_look/if/PROGRAM`, which starts it under the ICON emulator (`+icon1`); the script merges both disks' and writes the tour's. The ICON-era courseware runs on the ICON2 through `/sys/icon_emul` and icon-emu's model of the ICON2's I/O-trap hardware (docs/icon2_hardware.md §15). Programs keep their work and scratch files in the user's home folder, so each home belongs to its user, and the release's own owners and permissions (and the `/spool` folders WPRO's spooler writes to) come from its distribution file, `/config/rdf_os` (`icon-cli disk IMG rdf FILE`). Left out because they cannot run from these disks: Grolier (a DOS program on CD-ROM), Show N' Tell (its program, `/user_cmds/snt`, is on neither disk), Foodfare (only an empty folder of it is), QSPREAD (its language and font files, `/elsid.lib/qss.txt.e`, `qss.txt.f` and `qss.font`, are on neither disk: it shows its credits, then "GETC: File not open for read") and Spectricon (copy-protected: `CONTROL.EXE` holds a licence record with the fingerprint of its own directory entry and the school's fileserver serial number, so a copy stops with "no access to run unit file"; it needs its own installer). All 81 ICON tools left in the menus start, and the two DOS programs below. Tour of the Universe plays, on the ICON2 and on ICON workstations: it needs the window manager running before it starts (docs/ADMIN.md), so the script gives it a start-up script, `/oess/tour_start` (`/sys/win_mgr &`, then the tour's launcher), which its interface file runs. The LEXICON copy (`OUT.img`) serves the same desktop to ICON workstations: with the Rel 2.11 ROM an ICON netboots release 5.00 to the ICONIX login, ICON-LOOK runs (in the ICON's grey and white), and the courses start from it as on the ICON2. Started without the window manager already running, Tour of the Universe stops at its title on any machine (docs/ADMIN.md); with `/oess/tour_start` it plays.

**DOS programs on the courseware disk.** Release 5.00 runs MS-DOS on an ICON2 with QDOS: `qdos` starts `/sys/xtm`, which makes the ICON2 a PC XT with a CGA through its I/O-trap hardware (docs/icon2_hardware.md §16, modelled by icon-emu). A DOS tool in ICON-LOOK is a script in `/dos_cmds` (as `install_dos_pgm` writes them), whose interface file runs `/icon_look/cmds/check_dos $ADRIVE:/dos_cmds/NAME`; the script copies an empty DOS work disk (`/dos/work.ph`) into the user's folder the first time ("Do you want your DOS work disk created (y/n) ?": answer `y`, Enter) and starts `qdos` with the MS-DOS boot disk as A:, the program's pseudo hard disk as C: and the work disk as D:. MS-DOS's AUTOEXEC.BAT runs C:'s `GO.BAT`, and the program's exit runs `a:qnx`, which goes back to ICON-LOOK. Sound and the trackball work in DOS: QDOS plays PC speaker tones through the ICON2's sample player, and the trackball is a two-button Microsoft mouse for DOS programs (int 33h; `qdos -ms_mouse` turns it off). The script adds two:

- **Ernie's Big Splash** (Children's Television Workshop, 1987, CGA): `/dos_cmds/BigSplash`, `/dos/BigSplash.ph`, `/dos/MSDOS.pf` and `/dos/work.ph` from the second school disk, and nothing else of its `/dos`, which also holds the schools' own work disks. The pseudo-disks' free space and deleted entries are zeroed (`scripts/dos_disk.py clean`), so no deleted file comes along. The work disk template's `WORKS` folder (for Microsoft Works, which isn't on these disks) is removed (`dos_disk.py rm`): `check_dos` adds a desktop entry, "Microsoft Works 2.0 FILES", for each program folder it finds on a user's work disk. Its menu title is "Ernie's Big Splash" (the disk says "Big Splash": `MENU_TITLES`). Keys: F1 next, F3 clear, F5 run, F7 try, F9 pause, Space scan, F10 quit (then Y). Its tunes play through the ICON2's sound.
- **Crosscountry Canada** (Didatech Software, 1991, CGA), which was never an ICON title (it is in neither disk's OESS list, `/oess` or menus): give the script `CROSSCOUNTRY_ZIP=Crosscountry_Canada_1991.zip`, from [archive.org](https://archive.org/details/msdos_Crosscountry_Canada_1991) (295,156 bytes). The script puts its files in `C:\CROSSCOU` of a new pseudo hard disk, `/dos/CrossCanada.ph` (`scripts/dos_disk.py make`, the release's own layout), with a `GO.BAT`. CCAN.EXE stops ("requires at least 396K of RAM") unless DOS has about 390K free, and with the boot disk's `FILES=40` and `BUFFERS=20` (15K) it has a few K too little on the standalone ICON2, so it boots from a copy with `FILES=20` and `BUFFERS=10`, `/dos/MSDOSsmall.pf`. Below 488K it says so and asks for Enter to continue "with reduced response time"; press Enter. The script also patches its music (`scripts/crosscountry_music.py`): QDOS's clock moves a second at a time, the game waits for an exact tick, and without the patch the first note sounds until you press Enter, with the title screen deaf to everything else. A disk built before this can be patched as it is, users' own copies included: `python3 scripts/crosscountry_music.py DISK.img`, with nothing running from it. Its notice says it may not be distributed or sent over a network, which is one more reason the disk stays with you. It needs CGA graphics, which QDOS gives only on an ICON2: on an original ICON it gets as far as "Loading..." and then draws nothing, so its script stops there with "Crosscountry Canada needs CGA graphics: it runs on an ICON2." It keeps saved games (`save`, then a name) and its options in its own folder, so its `/dos_cmds` script copies the disk into the user's folder the first time ("Making your copy of Crosscountry Canada", 1 MB each) and mounts that copy read-write as C:.

`scripts/icon_look_menus.py` keeps the DOS tools named with `--dos` (`MENU_DOS`) and leaves out the others. Three changes make them start on the standalone ICON2: `/icon_look/cmds/check_dos` is made executable by everyone, as on the second school disk (the first disk's lets only its owner run it, and ICON-LOOK says "START_APPL: Perform Cmd returns error code -1"); the copied `/dos_cmds` scripts lose their first check, `/sys/machine_test +f`, which stops on a fileserver ("must be run on a workstation") and a standalone ICON2 is its own; and `/util/stop_dbase` is not executable, on both disks alike (the ICON2 copy is made from the LEXICON one, so the two hold the same files and permissions). QDOS stops a database administrator running on its own node before DOS and starts another afterwards; on a workstation the administrator is on the fileserver, but on the standalone ICON2 it is ICON-LOOK's own, and ICON-LOOK, still holding the old one, stops on "Error Number 13 ... Unable to read your database record". On the LEXICON disk QDOS would do the same at the fileserver's own console. The Backup toolbox's configuration restore and `/sys/env_mgr` run `stop_dbase` too; on these disks they leave the administrator running.

To build both disks with both programs:

```
CROSSCOUNTRY_ZIP=Crosscountry_Canada_1991.zip ICON2_OUT=disks/courseware-500-icon2.img \
    scripts/make-courseware-disk.sh DISK1.img DISK2.img TOUR.img disks/courseware-500-lexicon.img
```

On the LEXICON disk's ICON workstations (original ICONs, monochrome QDOS) both titles are in the student's menu as well: Big Splash's own start-up file has nothing for an original ICON and goes straight back to ICON-LOOK, and Crosscountry Canada says it needs an ICON2. At the LEXICON's console MS-DOS runs for `root` (`qdos a=[1]/dos/MSDOS.pf,r`), with 122K free; ICON-LOOK users can't log in there ("Cluster not changed."), unless the disk is set up for solo use (below).

Checked headless on the ICON2 copy (`icon-cli serve`, `icon2 0 on 1 disk disks/courseware-500-icon2.img`, log in as `student`): open Icon-Look Class and double-click the tool. Both start from the student's menu, draw in CGA colours and take keys; Big Splash plays its tunes (`icon-ci icon2-audio`) and its F10 and Y go back to the class list; Crosscountry Canada saves a game into the student's copy of its disk. For a test, give a scratch copy's tool a title that sorts first (an `!` in front, in TOOL_DBASE +16h and AXES_DBASE +1Dh, then rebuild the indexes with `scripts/icon_look_users.py`'s `reindex`): it is then row 2 of the class list, below Kill Print Request.

Two details found on the way, for anyone building such a disk by hand: release 5.00 keeps the QNX partition start as written (0-based), and it needs byte +2A of the drive record to be 3 (with 0, as release 4.10 disks have it, the start-up cannot create its system tasks: "System Initialization Error: error creating /sys/poll").

`/config/dos_license.cfg` lists the licensed users of each CD-ROM application, one line per title: `<VOLUME LABEL> users` (`install_dos_pgm` writes them; the label is the disc's ISO 9660 volume label, upper case, trailing spaces dropped). Without the file `cd_server` prints "WARNING - Can't read license info !"; with an empty one it can't build its table, so the script writes the single line `<SAMPLE CD> 24`. The numbers make no difference to `cd_server` 1.05: it reads the table but never stores how many entries it found (the count at data 0A0Bh is only ever read), so every title gets the default and maximum of 24.

**A LEXICON on its own (solo).** `icon-cli disk lexicon-500.img solo lexicon-500-solo.img` writes a copy for a LEXICON with no workstations: its own console has the graphical login and ICON-LOOK. It starts ICON-LOOK's environment manager, which 5.00 starts only on workstations, and leaves out the fileserver's 300K disk cache to make room ([how and why](../icon/fileserver/README.md#release-500)). It needs the 1 MB memory card. It is an original ICON, so of the two DOS programs above Crosscountry Canada says it needs an ICON2 and Big Splash goes straight back to ICON-LOOK. A standalone ICON2 disk (next) is already solo, and `solo` leaves its start-up alone: even a start-up file that does nothing there moves things in memory enough that Crosscountry Canada says it needs 396K.

**A standalone ICON2.** The same disk can boot an ICON2 with the Disk card on its own, from its AT hard disk: `icon-cli disk lexicon-500.img icon2 icon2-solo.img --node 1` writes a copy with icon-emu's ICON2 disk loader (`atload`, MIT) and the type 20 kernel (`icon2_dcio_boot` with both disk drivers), sectors numbered from 1 as an AT disk numbers them. Give it node 1, so the machine is its own cluster (`icon-ci`: `icon2 0 on 1 disk icon2-solo.img`); its NVRAM then boots the hard disk only. The volume itself is the same, so `icon-cli disk` reads and writes it as before.

Workstations netboot release 5.00 from it with the Rel 2.11 ROM (boot type 2, `icon1_ws_boot`). The 5.00 login is graphical (the ICONIX logo with Login and Password fields); type only once it is showing. A workstation's first boot after the fileserver starts can stop on the watch cursor: power it on a second time and it reaches the login (with `icon-ci`: `power 1 --no-wait`, `idle 180`, `power 1 --no-wait`, `idle 150`).

### ICON-LOOK on 4.10.05

System software 4.10.05 starts ICON-LOOK if it finds it, but its diskettes don't have the package. Release 5.00's works, with no 4.10.05 program replaced: the start-up script already runs `start_env_mgr`, and the two releases' user databases have the same layout. With every machine off, copy from a 5.00 disk made as above (`icon-cli disk 500.img cp PATH 410.img DIR`):

- `/icon_look` and `/config/icon_look` (3.3 MB);
- `/icons/il_icons` and `icons.SB`, without which every button is blank, and the fonts 4.10.05 lacks (`7x7`, `censored`, `countdown`, `drip`, `emphasized`, `primary`, `simple`, `spaces`);
- `/config/user_dbase.dat`, `.kds` and `.kya` to `.kyd`, and the users' home folders and the class folder, `/user/16$`. This **replaces** the 4.10.05 disk's own users.

Then rebuild the menus with `scripts/icon_look_menus.py`, so they list only programs the disk has, and copy each program's data too: several OESS programs need `/oess/ontsmall` or `/oess/sheridan`. Tour of the Universe's `/oess/tour_start` needs a last line, `/util/stop_win_mgr`: on 4.10.05 the window manager otherwise keeps the trackball and ICON-LOOK can't come back ("UI_MGR: Trackball already in use").

Checked in icon-emu with 1 MB machines, on an ICON workstation and on a LEXICON on its own (`icon-cli disk 410.img solo OUT`): the graphical login, the student's desktop and class list, Array Game, Bar Graphs and Tour of the Universe, Site Administration and its staff and student list. House still runs from root's shell. Not tried: changing users or classes there, DOS programs from its menus, 512 KB machines, or the ICON2.
