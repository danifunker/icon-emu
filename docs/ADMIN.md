# Running an ICON network: administrator notes

**New to the system?** Start with the [ICON system guides](guide/README.md), for students, teachers and administrators, on releases 4.10.05 and 5.00. This page has the emulator's extras and the technical details.

These notes cover running ICON system software 4.10 once it is installed (see [the rebuild guide](REBUILD.md)). The administrator's login is **`root`**, password **`superuser`**.

Items marked ⚠ come from the manuals and haven't been tried in the emulator yet. Everything else has.

## Paths and drives

QNX 2 has no `/home`. Paths name a node and a drive:

```
[1]1:/user/alice/.login
 │ │ └ path on that drive
 │ └ drive 1
 └ node 1 (the fileserver)
```

- `[1]` can be left out on a one-fileserver network: `1:/user/alice`.
- `cd 1:/user`, `pwd`, `files` (with block counts and dates), `ls`, `cat FILE`, `edit FILE`.

| Drive | What it is |
|---|---|
| 1 | Hard disk, first volume: the system, `/user` home directories |
| 2 | The fileserver's floppy, when it has booted from its hard disk |
| 3 | Second 32 MB volume of a 64 MB disk |

| Directory | Contents |
|---|---|
| `/user/<login>` | Home directories, each with a `.login` |
| `/cmds`, `/util` | Commands: QNX, and Unisys/CEMCORP tools (`new_user`, `house`, `edit`, …) |
| `/config` | `net.config`, the user and hardware databases, `sys.init`, printer setup |
| `/dos` | QDOS pseudo-disks: `MSDOS.pf` (MS-DOS 3.2 boot), `work.ph` (student work disk) |
| `/sys`, `/boot` | System tasks and network boot images |

## Moving files in and out

### With the Files panel (easiest)

Open **Files** below the machines on the web page. It shows the files on the diskette or the hard disk, and copies them to and from your computer directly.

1. Pick **Diskette** or **Hard disk** in the menu. Click a folder to open it, **Up** to go back.
2. **Download** copies a file to your computer. **Upload…** copies files from your computer into the folder you're in. **New folder** makes a folder. **Copy to…** copies a file or folder to another disk or folder, keeping its permissions, owner and dates, so programs stay runnable (for example Logo from the Logo diskette image to the hard disk).
3. Click **Edit** to edit or delete. Each file gets **Edit**, which opens it in a text editor on the page, and **Delete**. Deleting a folder deletes everything in it; the page first says how many files and folders that is. Click **Done editing** when you're finished.
4. Keep **convert text** ticked. ICON text differs from ordinary text in three ways, and the panel converts all of them, both ways:
   - lines end with an RS character (0x1E) instead of a newline;
   - French accents are stored as Telidon sequences (é is `0x19 0x42 e`), as the ICON's editor and keyboard write them;
   - bytes 128 to 255 are the IBM PC character set (code page 437), except `0x99` and `0x9A`, which switch underline on and off.

   On your computer you get ordinary UTF-8 text. Binary files are left alone.

The text editor shows accents as letters, and underlined text between **⟦** and **⟧**. Saving keeps the file's own line ends and accent style; you can change them with the two menus. Characters the ICON can't store (emoji, most non-Latin scripts) are refused, and the editor names them.

Rules:
- **The diskette** can be changed at any time. The page takes it out, makes the change and puts it back, like swapping diskettes by hand. Don't do it while the ICON is writing to the diskette.
- **The hard disk** can only be changed while **every machine is off**. The fileserver keeps parts of the disk in memory and would write over the change, and a running workstation may be using it. While anything is on, the panel and the editor are read-only, showing the disk as last saved.
- **Names** must fit QNX: up to 16 letters, digits, `_`, `.` or `$`. Other characters become `_`, and long names are shortened. The panel says when it renames something.
- Files you upload or save are dated with the emulated ICON clock: today's date in 1994, as files the ICON writes itself (see [Dates](#dates)). Files you **copy** between disks keep their original dates.
- A new file uploaded from your computer gets QNX's default permissions, which don't include "execute". If it is a program, mark it runnable on the ICON with `chattr 1:/path/name a=+e pg=+e po=+e`, or copy it from an ICON disk with **Copy to…** instead. Replacing an existing file keeps that file's permissions.

To give a student a file, upload it straight into their home folder on the hard disk (`/user/<login>`) with every machine off. Or put it on a diskette and have them `copy [1]2:/name name`.

### With diskette images

Diskette images also work with other tools, such as [RustyBackup](https://github.com/danifunker/rusty-backup)'s `rb-cli`.

1. Under the fileserver, click **New blank**. This inserts an empty 640K diskette that is already formatted.
2. Copy files onto it. From a workstation the diskette is `[1]2:`. Give the copy a file name, not just the drive:
   ```
   copy 1:/user/alice/story [1]2:/story
   files [1]2:/
   ```
3. Click the diskette's **Download .img** to save it to your computer.
4. Read it, or add files to it, with `rb-cli`:
   ```
   rb-cli ls blank-640k.img /
   rb-cli get --rs-to-lf blank-640k.img /story story.txt
   ```
5. To bring files in, **Insert…** the diskette image, then `copy [1]2:/name 1:/user/alice/name`.

To prepare a blank diskette yourself instead of using **New blank**, insert any empty 640K image and run `dinit 2` on the fileserver. Press Enter when it asks you to place the disk in the drive.

## User accounts

**Once after install,** run `verify_net`. Without it, `new_user` rejects every cluster ID with "Invalid cluster id". If it asks about switched-off workstations, answer **n**.

**Add a user** with `new_user`. The prompts:

| Prompt | Usual answer |
|---|---|
| Enter new login name | up to 16 characters, e.g. `alice` (Ctrl-C quits) |
| Type new password / Retype password | up to 20 characters, or Enter for none |
| Should the user be a Privileged User? | `n` for students |
| Please enter new group number | the class's group, e.g. `1`. Students in one group share a group number; the member number is assigned for you |
| Type user's cluster id | Enter. This is the fileserver the user's workstation boots from: node 1 |
| Should the user's home directory be different? | `n` (`[1]1:/user/<login>`) |
| Should the entry program be different? | `n` (`.login`); or `y` and `/util/house` to make House the login program ⚠ |
| Should the user's `.login` file be different? | `n` (an empty `.login` is created) |
| Should this user be added? | `y` |

- **Remove a user:** `delete_user`. A home directory with files in it stays.
- **Change a password:** `new_password`.
- **User IDs** are group.member. Students use groups 1–254. A classroom administrator is member 255 of a group. The site administrator is 255.255.

## Start-up for a user: `.login`

`.login` is a shell script that runs each time the user logs in. To start them in House and log them off when they leave it:

```
house
logoff
```

Write it from root, then check it:

```
echo house >1:/user/alice/.login
echo logoff >>1:/user/alice/.login     (append; or use: edit 1:/user/alice/.login)
cat 1:/user/alice/.login
```

`echo … >` and `>>` work. House's key icon leaves House, and the user is logged off.

House has its own QNX shell window, so this keeps students out of the prompt *after* House but not inside it. Setting `/util/house` as the entry program in `new_user` avoids the shell altogether ⚠.

## User interfaces

- **The shell:** the `$` prompt. This is the default.
- **House** (`house`, which is `/util/house` running `/sys/ui`): the doors-and-notebooks desktop from system software 3.00 onwards. Rooms and doors are directories, notebooks are files. It's built on the Cemcorp Window Manager.
- **ICON_LOOK** is the later graphical login and desktop (about 1991). 4.10.01's `sys.init` supports it, but the package is **not** in the YorkU set. Release 5.00's package [runs on 4.10.05](REBUILD.md#icon-look-on-41005).
- **Full-screen programs** you can launch from either: `edit`, `logo` (and the French version), the languages, and `qdos` (MS-DOS).

### Using House

House acts when you **release** ACTION, not when you press it. A quick tap does nothing, which looks as if ACTION is broken.

- **Open a notebook or go through a door:** point at it and **hold ACTION**. A menu appears: `do nothing` / `edit NAME` for a notebook, `do nothing` / `enter NAME` for a door. Roll the trackball down to the second line and release.
- **Make a new notebook:** point just to the **right** of the blank notebook icon, where a name would be, and start typing. A *new notebook name* box appears with what you type; press Enter. The blank door next to it makes a new room the same way. ACTION on the blank icons does nothing.
- **In the editor:** the pencil icon (top right) works the same way: hold ACTION on it, roll to an option such as *edit new notebook* or *exit editor*, and release. To get help on an option, keep ACTION held and tap HELP.

How it works: House puts its terminal in editor mode, where ACTION sends `80h` (left) and `8Dh` (right), and `A0h`/`ADh` on release. A press on an item opens the pop-up (`ui:42B8`), and the item opens only if the release lands on its second line. Keys other than ACTION, typed with the pointer on an item's name area, go to the new-item routine (`ui:58AE`).

On a fileserver, House's editor (`/util/edit`) stops with SHARED LIBRARY NOT MOUNTED unless the fileserver kernel is patched; see [icon/fileserver](../icon/fileserver/README.md).

## Network

- The fileserver is always **node 1**. Workstations boot from it over ICONET as nodes 16, 17, …
- `/config/net.config` lists the nodes. `verify_net` checks it against the network and fills in the hardware database.
- If the network hangs, the fileserver may have run out of virtual circuits. `kill_vcs`, or reboot the fileserver and then every workstation ⚠.

## Changing the NVRAM from the ICON: `nvram`

Each ICON keeps its settings in its NVRAM chip: boot order, node number, the fileserver it boots from, memory, monitor and so on. `nv_config` only shows them. **`nvram`** ([icon/nvram](../icon/nvram/README.md)) shows them and changes them while the machine runs. It works on real ICONs and in the emulator, and each machine reads and writes its own chip. Log in as `root`.

```
nvram                          show the settings and the 16 words
nvram node=20 server=1         change settings: it lists the changes and asks y/n
nvram loaders=network +y       change them without asking
nvram +h                       list every setting
```

- The names are those of `icon-cli nvram`: `loaders` (any of `floppy,network,hd,rom`, or `none`), `board`, `ram`, `local-floppy`, `serial-ports`, `rtc`, `keyboard`, `speech` (`yes`/`no`), `node`, `server`, `boot-file`, `hw-serial` and `sw-serial` (e.g. `707-870712-867`). `wN=HEX` sets raw word N (0 to 15), and `wN.B=0|1` sets one bit.
- **Screen:** `monitor` is `rgb`, `icon-colour`, `roland-colour`, `icon-mono` or `roland-mono`. `palette` is four hex digits, the colours the ROM loads at power-on, low digit first: the usual `f4f4` is white on dark blue, and `2f2f` is green on white. Each digit is an RGBI colour (as on a CGA). `crtc` is the screen timing, R0 to R9 as ten hex bytes separated by commas (`38,28,2c,44,41,00,3c,3c,00,03`). With `icon-mono` or `roland-mono` the emulator shows a black-and-white monitor from the next power-on, and each palette digit is then a grey level from `0` (black) to `f` (white): `f4f4` is white on dark grey.
- After writing, it reads every word back and reports any that didn't take.
- **The ROM reads the NVRAM at power-on**, so most changes apply at the next restart. Programs that ask the kernel, such as `nv_config`, see them straight away.
- **Be careful with `loaders`, `ram`, `node` and the CRTC words.** A wrong value can stop the machine from booting. On a real ICON you then need a chip programmer to put the NVRAM right. In the emulator, use the web page's NVRAM panel or `icon-ci nvram SLOT set`.
- **In the emulator, changes are kept like on the real chip.** A machine on the built-in settings gets its own NVRAM the first time the ICON writes a value that differs from them (its NVRAM button turns amber). The web page keeps it in the browser; `icon-cli serve` keeps it until the server stops (`icon-ci nvram SLOT save FILE` saves it).

**Installing it.** Unzip `icon/nvram/nvram.zip`. Put `nvram` on a diskette (the Files panel, or `put fd nvram /nvram`), then on the fileserver:

```
chattr 1:/cmds a=+c
copy 2:/nvram 1:/cmds/nvram
chattr 1:/cmds/nvram a=+e
chattr 1:/cmds a=-c
```

Files copied in from your computer aren't executable until `chattr … a=+e`. System 4.10.01 doesn't let even `root` create files in `/cmds` until `a=+c` is set, which the last line turns off again. To build it yourself you need the C compiler; see [icon/nvram](../icon/nvram/README.md).

## Printing

The fileserver has a dot-matrix printer (a Panasonic KX-P1091) on its parallel port. Set it up once, as `root` on the fileserver: `attach_printer n=1 d=3 t=p1091`. If that says `Node 1 not found in network`, run `verify_net` first (answer `n` to removing nodes). Then `print FILE` prints from any machine, and `/sys/print_screen` prints the screen. Printouts come out as PDFs; see [the printer notes](printer.md).

## Dates

The ICON stores dates with a 4-bit year, so it can only hold **1980 to 1995**. The emulator therefore runs the ICON's clock on **today's month, day and time, in 1994**. On 29 February, which 1994 doesn't have, it uses **1992**. 1994 sorts after all the ICON system software (the last release is from 1991), and a machine left running past New Year's Eve moves into 1995, which the ICON can still store.

The ICON's clock has no time zone; the emulator gives it **your local time**, both on the web page and in headless mode. Dates copied out to your computer (`icon-cli disk get`) are read the same way, so a file the ICON dated 5:04 pm shows 5:04 pm on your computer.

**Check the date when a machine starts.** The login screen shows the date the ICON is using, for example `October 29 1994  4:35 pm`. Everything QNX writes, and every file you upload or save in the Files panel, gets that date. Files copied between ICON disks keep their original dates. The same rule is used by RustyBackup and the `qnx2fs` crate when they write modern files to ICON disks.

## Sending a message to everyone

`apb` ("all-points bulletin") sends a one-line message, up to 63 characters, to every screen on the network:

```
apb Lunch is ready - please log off
```

Each user sees it the next time they press Enter at the shell prompt, as `** APB (16:36): Lunch is ready - please log off **`. A second `apb` before then replaces the first. Users in a full-screen program such as House or the editor see it when they come back to the shell.

## Turning it off

There is no shutdown command. The manual's order:

1. Workstations first: `logoff` (or Ctrl-D), then power off.
2. Cluster or storage fileservers, if any.
3. The network fileserver (node 1) last, once nothing is running and the **disk light has been off for a few seconds**. It keeps a RAM disk cache.

Power on in reverse order: the fileserver first, then the workstations once it shows `Login:`.

After an unclean stop, run `chkfsys 1` (and `chkfsys 3` on a 64 MB disk). It should end with "Rebuilt bitmap agrees with existing bitmap".

In the browser, the hard disk is saved to browser storage every 5 seconds and again when the fileserver is switched off. **Download .img** makes a copy you can keep.

## Sound

An ICON2 has a sound chip of its own besides the speaker, and release 5.00 has demonstrations for it. Log in on an ICON2 as `root`:

```
cd /sound_demos
demo
```

It plays a piece by Bach. For others, start the sound administrator first (`speech_stop`, then `sound_start`): `tgen all_tones` plays a scale up from C2. The scores, `bach` and `all_tones`, are text files. They work only on an ICON2; an original ICON has the speaker and the speech chip (below).

## MIDI music

Musicland, Melody Manipulations and Conduct play a MIDI synthesizer, which needed extra hardware: a Helicon connector on an ICON2, a Roland MPU-401 on an original ICON. In the emulator every ICON has an MPU-401 and every ICON2 workstation the connector, with a synthesizer heard in the machine's other sound. There is nothing to set up on your computer.

- **Musicland:** choose **Run Musicland**, then **play** under any of the blocks. On an original ICON it refuses to run with 1 MB ("Sorry, Musicland does not run on a 1 megabyte ICON1"). With the workstation off, set its **Memory** to **512 KB** in its **NVRAM** settings; the fileserver keeps its 1 MB.
- **Melody Manipulations:** choose **Run the program**, then press **5** until the bottom line reads "MIDI Music Synthesizer connected". **4**, Polyphony Producer, is then in the menu.
- **Conduct** must be told about the synthesizer once for each workstation. Log in there as `root` and run `music_config`:
  1. Press Enter at "No Music System Previously Installed".
  2. Press **Ctrl-I**, then Enter to take the node number it offers, this machine's. Choose **Roland MPU-401** (for an ICON2, **ICON2 Interface**), then **OK**.
  3. Press **Ctrl-D**, choose **GENERIC_SYNTH**, then **OK**.
  4. Hold ACTION on the ♪ at the top left, roll down to **Quit** and let go. Choose **OK** to save; **Cancel** is the one already picked.

  Conduct has no music of its own: it plays what you record from a MIDI keyboard (below). Start it with `conduct` or from the class menu. **Ctrl-R** starts a recording and ends it; the phrase appears as "Record.1", and clicking its **Off** plays it.

  On an ICON2, Conduct also needs the interface's driver, which its own diskettes lack: as `root`, `copy /oess/musicland/SCC_MIDI.slib /sys/SCC_MIDI.slib`. Its text is unreadable on an ICON2 in the emulator, `music_config`'s too. You can set the ICON2 up from an ICON: press **Ctrl-N** in `music_config` there and give the ICON2's node number first.

**A MIDI keyboard** connected to your computer plays into the machine on display, and you hear it from that machine. The desktop app listens to every one connected, also those plugged in later, once a machine is on. On the web page, tick **MIDI keyboard** at the top; the browser asks for permission. (Safari can't do it, so the box isn't there.)

On an ICON2 the connector is part of the **I/O card**, which workstations have by default. One you gave NVRAM settings of its own before that was the default may still have the Video card: switch it off, open its **NVRAM** settings and set **Expansion card** to **I/O card (SCSI, MIDI, serial, parallel)**. A standalone ICON2 has the Disk card instead, so it has no MIDI.

The sounds are simple ones, chosen by program number, and won't match a particular synthesizer.

## Speech

ICON workstations have a TI TMS5220C speech chip; the emulator plays it through the page's sound. Fileservers have none. The Speech Administrator (`/sys/speech`) starts automatically on a workstation.

- `say FILE …` speaks phrase files.
- **The phrase file format** is a series of 12-byte frames: energy, pitch, k1–k10, each a parameter index (energy 0–15, where 15 is a stop frame; pitch 0–63, where 0 is unvoiced). `decode_phrase <FILE` lists a file as one frame per line, and `encode_phrase <TEXT >FILE` turns such a listing back into a file. `convert_phrase` converts old TMS5220 "codepack" bitstreams.
- **No phrase files ship with 4.10.01** or anywhere in the YorkU disk set. To try speech, make one:

```
echo 10 49 20 13 3 6 11 11 12 5 3 3 >1:/tmp/a.txt
echo 14 44 24 19 8 2 5 8 9 6 3 4 >>1:/tmp/a.txt
(repeat those two lines a few times for a longer sound)
encode_phrase <1:/tmp/a.txt >1:/tmp/a.sp
say 1:/tmp/a.sp
```

Those two frames are the voiced sound the boot ROM's speech self-test plays. Each frame lasts 25 ms.

**Making real words** from a recording. This runs on your own computer, in a copy of the emulator's source code, and needs Python with numpy, and sox:

```
say -v Daniel -o hello.aiff hello            # any recording works; macOS's say is handy
sox hello.aiff -r 8000 -c 1 -b 16 hello.wav  # 8 kHz mono 16-bit
python3 scripts/lpc_encode.py hello.wav > hello.txt                  # the frame listing
target/release/icon-cli lpc-render hello.txt hello-tms.wav           # preview through the emulated chip
python3 scripts/lpc_encode.py hello.wav --paste hello > hello.paste.txt
```

Open **Type text into the selected machine** on the web page, paste `hello.paste.txt`, click a logged-in workstation, then **Type it**. It writes `1:/tmp/hello.txt` line by line with `echo`, runs `encode_phrase` and `say`.

`lpc_encode.py` is a plain LPC-10 analysis (pre-emphasis, autocorrelation, Levinson-Durbin, autocorrelation pitch), with each parameter rounded to the nearest entry in the chip's tables. `--gain` sets the loudness; the default 0.5 avoids clipping the chip's 8-bit output. `--pitch-shift` raises or lowers the voice. The ICON's own `say` produces the same audio as `lpc-render`.

## 1.44 MB diskettes (an emulator extra)

A real ICON's diskette drive takes 640K or 800K diskettes. Release 5.00's `fdformat` also offers `+1200k` and `+1440k`, for Unisys's other fileservers, but the ICON fileserver's diskette driver (`/boot/auxi/icon1_fd.auxi`) only accepts up to 10 sectors per track and treats anything bigger as a 640K diskette.

On a release 5.00 disk, the emulator can raise that limit to 18 sectors. The fileserver then uses 1.2 MB and 1.44 MB diskette images like any other: `fdformat 2 +1440k`, `dinit 2`, `copy`, `backup`, `query 2` and `chkfsys 2` all work, and 640K diskettes still do.
- In the apps, with every machine off: the fileserver's **1.44 MB Diskettes On/Off** button. **New Blank 1.44 MB Diskette…** in the menus (or **New 1.44 MB…** under the fileserver) makes a blank one, already formatted.
- Headless: `icon-cli disk IMAGE hd-diskettes on` (or `off`), and `icon-cli disk BLANK.img new-diskette --kb 1440` or `icon-ci floppy-new 1440`.

It changes three bytes in the driver, in `/boot/auxi/icon1_fd.auxi` (keeping its date and permissions) and in the boot image the LEXICON loads it from. Turning it off puts back release 5.00's own bytes. A real ICON has no high-density drive, so turn it off before copying a disk to real hardware.

A 1.44 MB QNX diskette is what `dinit` leaves on a 2880-block disk, plus `fdformat`'s geometry record at the end of block 1 (offset 1EEh: `12 34`, four zero bytes, 2880 blocks, 36 per cylinder, 18 sectors per track, first sector 1), which the driver reads.

## Adventure Ontario on an ICON2

Adventure Ontario (`/oess/ao.exe`, 1991) works on an ICON. On an ICON2 it stops at an **empty box** as soon as you answer a question, and the machine has to be switched off. The game divides by zero while laying out the message. The ICON's system lets the number through unchanged, and it happens to be the right one; the ICON2's system loses it. The same system software runs on a real ICON2, so it should stop there too. The fix changes 9 bytes, works on both machines, and keeps the file's permissions and date:
- in the apps and on the web page, open `/oess` in **Files** with every machine off, and click **Fix** in the notice;
- headless: `icon-cli disk IMAGE fix-adventure`.

## Watcom Pascal and the `wedit` editor

The Watcom Pascal 3.00 diskette (in the YUCoM `Programming` folder) installs with `install_software`. It provides `pascal`, a full-screen Pascal editor and interpreter, and `wedit`, Watcom's general editor, with help in `/util/watcom/wedit/help`.

**Fix them first on system 4.10.** Watcom's 1987 programs show a **blank blue screen** on system 4.10. They keep working, but everything is drawn dark blue on dark blue. They read the screen colours from a kernel setting whose format changed between system 4.01 and 4.10, and they set all four colours to the background's dark blue. This happens on real ICONs too, not just in the emulator. The fix changes one byte in each program, works on both 4.01 and 4.10, and keeps the files' permissions and dates:
- on the web page, open `/util` in **Files**. A notice names the affected programs; click **Fix** (with every machine off, for the hard disk);
- headless: `icon-cli disk IMAGE fix-watcom`.

**Using `wedit`:** type `wedit FILE`. It's a command-line editor; each file is a "workspace".

| Command | Does |
|---|---|
| `i` | input mode: type lines, end with a line holding only `.` |
| `*` | list the whole file; `3` or `1,5` lists lines |
| `/word/` | find the next line with "word" (`-/word/` backwards) |
| `c/old/new/` | change "old" to "new" on the current line (`*c/old/new/` everywhere) |
| `p` | save, and stay in the editor |
| `exit` | save and leave; `quit` leaves without saving |
| `help`, `help change` | list the commands, or explain one (full command names) |
| `pf 1 text` | make Shift+F1 type "text" (Shift+F1 to F10) |
| `shell` | open a QNX shell; Ctrl-D comes back |
| `run` | run the program (with Pascal) |

In input mode, a cursor or function key switches to screen editing, and the **Scrn/Cmd** key (F9) switches back. In `pascal`, the bottom line shows the function keys (F10 is Help).

## OESS programs: Tour of the Universe

OESS programs (the Ontario educational software, installed under `/oess`) were written to start from the OESS menu, under Ambience, with the window manager already running. That menu isn't part of system 4.10. **Start the window manager first**, then the program, from a workstation:

```
/sys/win_mgr &
/oess/tour/tourmain
```

The `&` matters: `win_mgr` is a server that never finishes, so without it the shell waits for ever (power the workstation off and on to get out). With it, the shell prints the new task's ID and gives you the prompt back.

**Without that first step Tour shows a broken title screen** (the lettering and a frame, a small empty box at the top right, no text) and goes no further. Tour then starts the window manager itself, which QNX loads just after Tour's data. When Tour's buffers grow, QNX moves its data segment in the middle of Tour's start-up, and Tour puts back a segment register (ES) it saved before the move. The window library builds every request through ES, so the window manager gets zeros and refuses to make Tour's window. It prints `create_window returned -24`, and then the wrong error text: Tour's own message table is off by one, so window-create failures say `set_window_coord()` and coordinate failures say `load_icon()`. This is the program's behaviour, not the emulator's.

`/oess/tourcntrl`, the OESS launcher, just returns to the prompt when run from the shell (it wants the menu's arguments: `TASK` or `PERS`, as ICON-LOOK passes them). The courseware disk (docs/REBUILD.md) starts the tour from ICON-LOOK through `/oess/tour_start`, which runs `/sys/win_mgr &` first. It plays the same way on an ICON2 under release 5.00. Tour asks for white on dark blue. It never tells the window manager the monitor type itself, so the window manager uses the one it read from NVRAM word 13 at start-up (bit 0 set = monochrome; see [the NVRAM notes](nvram_rtc_disk_install.md)). If a machine's NVRAM has that bit set, the window manager turns each colour into a grey level, and Tour's dark blue becomes palette value 3, which shows as olive. The built-in NVRAM has the bit clear, as real ICONs do.

## QDOS (MS-DOS)

- Pseudo-disks are ordinary QNX files: `.pf` files are 160–360K floppy images, `.ph` files are hard-disk images up to 32 MB.
- **Start it by naming the disks.** Each of `a=`, `b=`, `c=` and `d=` takes a pseudo-disk and its access, `,r` (read-only) or `,rw`. Plain `qdos` stops with "QDOS: Unable to access disk: 1". This is the form `install_dos_pgm` writes into its start-up scripts:
  ```
  qdos a=[1]/dos/MSDOS.pf,r
  qdos a=[1]/dos/MSDOS.pf,r b=[1]/dos/GWBASIC.pf,r
  ```
  `[1]/dos/…` (no drive number) is looked up along the fileserver's search path. `qnx` at the DOS prompt goes back to QNX.
- **A DOS diskette image is already a pseudo-floppy.** A 360K image, such as the YUCoM MS-DOS GW-BASIC 3.2 diskette, works as `b=` once you copy it to the hard disk with a `.pf` name (with the Files panel, every machine off). `qdos … b=[1]/dos/GWBASIC.pf,r`, then `b:` and `gwbasic`, runs GW-BASIC.
- `install_dos_pgm` installs DOS applications onto pseudo-disks ⚠.
- On an original ICON, QDOS is **monochrome** and runs only programs that go through the BIOS. CGA graphics and the trackball as a mouse need the ICON2.
- **On a solo ICON** (a fileserver on its own) with 4.10.05, MS-DOS shows its output only with the `int 10h` kernel patch, which the app's solo set-up applies (see [the fileserver patches](../icon/fileserver/README.md#patch_int10py-ms-doss-screen-on-the-fileserver)). Without it, DOS runs but the screen stays on "Beginning execution...".
