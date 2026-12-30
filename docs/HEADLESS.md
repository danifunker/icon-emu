# Headless mode (`icon-cli serve` + `icon-ci`)

Headless mode runs an emulated ICON network with no window: a LEXICON fileserver in slot 0 and workstations in slots 1 and up. You drive it with commands from the `icon-ci` client, or from any program, through a Unix socket.

Emulated time only advances while a command runs, so a script gives the same result every time. That makes it useful for automated tests, and for tools such as RustyBackup that need a real ICON system to check the disks they write.

## Get it

Download the archive for your computer from the [releases](https://github.com/danifunker/icon-emu/releases): Windows (x64, x86, arm64), macOS (Apple silicon and Intel, one universal archive) or Linux (x64, arm64). It holds `icon-cli`, `icon-ci` and the **Rel 2.11** boot ROM, donated by [vintagecomputer.ca](https://vintagecomputer.ca/the-burroughs-icon-computer/). With this ROM, workstations need system software 4.10.05 on the fileserver (see [the rebuild guide](REBUILD.md)). No system software or disk images are included.

Or build from source:

```
make cli          # target/release/icon-cli and target/release/icon-ci
```

**The boot ROM.** Give one with `--rom FILE` (or `ICON_ROM=FILE`): the 32 KB image, which is the two 16 KB EPROMs interleaved (5053-1 holds the even bytes, 5053-2 the odd). Without either, the programs use `icon1_rom_rel2.11_combined.bin` from their own folder, as the release archives ship it.

**Windows.** The control socket is an AF_UNIX socket, which Windows has from Windows 10 version 1803; the default is `icon.sock` in your temp folder.

## Start the server

```
icon-cli serve [--socket /tmp/icon.sock] [--rom FILE] [--fs-rom FILE] [--ws-rom FILE] [--hd IMG] [--floppy IMG] [--workstations N] [--ram-kb 512|1024] [--nvram SLOT=FILE ...] [--hub ADDR:PORT [--identity FILE] | --join HOST:PORT]
```

- The socket can also be set with `ICON_CI_SOCKET`. Keep the path short, because Unix socket paths are limited to about 100 bytes.
- `--rom` is the boot ROM for every machine. `--fs-rom` and `--ws-rom` give the fileserver or the workstations a different one.
- The server reads `--hd` into memory. Your file is never written unless you send `hd-save`.
- `--floppy` and `icon-ci floppy` accept raw images, Applesauce A2R and ImageDisk IMD. A2R and IMD are write-protected. Check the server log for sector warnings.
- With no floppy, the fileserver boots from the hard disk. With a boot floppy, it boots from the floppy, and the hard-disk partitions become drives 2 and 3.
- `--ram-kb 1024` gives every machine the 1 MB upgrade card. It needs the Rel 2.11 ROM.
- `--hub ADDR:PORT` or `--join HOST:PORT` makes this server's machines part of a larger network, with other processes or computers (ARCNET over IP, encrypted; see [NETWORK.md](NETWORK.md)). Time then runs with the clock. `--identity FILE` keeps a hub's identity between runs (made if missing).

## Drive it

```
icon-ci [--socket PATH] COMMAND ...
icon-ci script FILE [--keep-going]     # one command per line, '#' comments
```

| Command | What it does |
|---|---|
| `ping`, `status` | Liveness check; slots, which are powered, packets, emulated seconds |
| `hd-load IMG`, `hd-new [10mb\|64mb\|NNNmb]` | Disk used at the next fileserver power-on (`hd-new 64mb` is a blank drive; use `disks/hd64-factory.bin` + `hd-load` for a prepared one; a larger size such as `256mb` is an empty release 5.00 disk, see docs/REBUILD.md) |
| `floppy IMG`, `eject` | Insert or eject the fileserver's diskette (takes effect immediately if it is on) |
| `floppy-new [640\|1200\|1440]` | Insert a blank diskette, already formatted for QNX (default 640K; 1.2 and 1.44 MB need `icon-cli disk IMG hd-diskettes on` on the fileserver's hard disk) |
| `power SLOT [off] [--no-wait]` | Power a node on and wait for `Login:` (or turn it off) |
| `add-workstation` | Add a workstation slot; it becomes node 15 + slot |
| `login [SLOT] [USER] [PASS]` | Default `root` / `superuser`; waits for the shell prompt |
| `run [--slot N] [--timeout S] COMMAND…` | Type a shell command, wait for the next prompt, print what it output |
| `type SLOT 'TEXT'` | Raw typing (`\r` = Enter, `\e` = Esc) |
| `key SLOT HEX` | Raw ICON key code (bit 7 = release), e.g. `45` = left ACTION |
| `mouse SLOT DX DY`, `click SLOT left\|right` | Trackball |
| `wait-text SLOT TEXT [TIMEOUT]` | Wait until the text appears on that screen |
| `idle SECONDS` | Let emulated time pass |
| `screen SLOT`, `transcript SLOT` | Decoded console: the current screen, or everything since power-on (scrolling merged) |
| `screenshot SLOT FILE.ppm [corrected]` | Screen image (`corrected`: with the apps' Corrected Colours): 640×240, each line written twice (640×480 PPM), the monitor's 4:3 picture |
| `hd-save IMG`, `floppy-save IMG` | Write the fileserver's disks, including everything QNX wrote |
| `nvram SLOT` | The machine's NVRAM settings, as the ICON's `nv_config` reports them, and its 16 words |
| `nvram SLOT set NAME=VALUE…` | Change settings, e.g. `nvram 1 set node=20 loaders=network`. The ROM reads them at the next power-on |
| `nvram SLOT load FILE`, `save FILE`, `reset` | Use a 32-byte image, save one, or go back to the built-in settings |
| `audio SLOT start`, `audio SLOT save FILE.wav` | Record an ICON's sound (speaker, speech and MIDI): `start` drops what was played so far, `save` writes what was played since, 16-bit mono at 22050 Hz |
| `midi SLOT` | The last MIDI bytes an ICON's MPU-401 sent, each with its time in seconds |
| `midi-in SLOT HEX…`, `icon2-midi-in K HEX…` | Play the machine's MIDI keyboard: MIDI bytes, e.g. `midi-in 1 90 3C 64` (middle C down) |
| `printouts` | Finished print jobs: index, slot, pages, bytes |
| `printout N FILE.pdf [--style clean\|authentic] [--green-bar] [--worn] [--tractor]` | Save print job N as a PDF (authentic: torn-off 8.5 × 11 sheets unless `--tractor`) |
| `printout-raw N FILE` | Save print job N's bytes, as the ICON sent them |
| `printer SLOT [on\|off]` | Attach or remove a printer (the fileserver has one) |
| `quit` | Stop the server |

### ICON2 workstations

ICON2s have their own slots (0, 1, …) on the same network and boot the bundled MIT replacement ROM. They need a release 5.00 fileserver (docs/REBUILD.md, "Release 5.00 on a large disk") with `--ram-kb 1024`.

| Command | What it does |
|---|---|
| `icon2 K on [NODE [io\|video\|disk [IMG]]]`, `icon2 K off` | Power ICON2 K (default node 24, I/O card; it boots from node 1). The graphical login appears after about 100 emulated seconds. With the I/O card, `IMG` becomes a CD-ROM drive at SCSI ID 1 (see below); with the Disk card, `IMG` is its AT hard disk and it boots from it (below) |
| `icon2-hd-save K FILE` | Write the Disk card's hard disk to `FILE` |
| `icon2-type K 'TEXT'` | Type (`\r` = Enter) |
| `icon2-audio K start`, `icon2-audio K save FILE.wav` | Record the ICON2's sound (speaker, DAC and, with the I/O card, MIDI; docs/icon2_hardware.md §16): `start` drops what was played so far, `save` writes what was played since, 16-bit mono at 22050 Hz |
| `icon2-key K HEX[,HEX…]` | Press keys by ICON2 key number (docs/icon2_hardware.md §11): one number is pressed and released (`4A` = F1, `53` = F10, `38` = Space, `56` and `49` the trackball's buttons); several are sent as given, bit 7 = a release |
| `icon2-debug K watch HEX,…` / `profile` / `dump` / `mem SEG:OFF[:LEN]` / `regs` / `video` / `atlog` / `traps` / `midi` / `poke SEG:OFF:HEX` | Debugging a stuck ICON2: log the registers each time the CPU reaches a linear address (the ROM's int 5Ch entry is `FF000`), count where it runs, then `dump` both; read memory or the registers; the video and trap registers; the AT disk's last commands; the I/O accesses trapped for `icon_emul`; the last MIDI bytes sent, each with its time in seconds |
| `icon2-mouse K DX DY [click]` | Move the trackball (+DY moves down; the pointer accelerates, so move in steps of about 100 and look) and, with `click`, press its button. A double click is two `click`s in a row |
| `icon2-screenshot K FILE.ppm [corrected]` | Its screen (`corrected`: as above): 640×240, each line written twice (640×480), the monitor's 4:3 picture |

```
power 0
icon2 0 on
idle 110
icon2-type 0 'root\r'
idle 10
icon2-type 0 'superuser\r'
idle 40
icon2-type 0 'ls /boot\r'
icon2-screenshot 0 shot.ppm
```

A standalone ICON2: the Disk card booting release 5.00 from its own hard disk, no fileserver needed. Make the disk with `icon-cli disk lexicon-500.img icon2 icon2-solo.img --node 1` (docs/REBUILD.md), then:

```
icon2 0 on 1 disk icon2-solo.img
idle 100
icon2-type 0 'root\r'
idle 10
icon2-type 0 'superuser\r'
idle 40
icon2-hd-save 0 icon2-solo.img
```

A CD-ROM on the I/O card's SCSI bus (release 5.00; any ISO 9660 image). `cd_label` should list the disc's volume label:

```
icon2 0 on 24 io disc.iso
idle 110
icon2-type 0 'root\r'
idle 10
icon2-type 0 'superuser\r'
idle 40
icon2-type 0 '/sys/scsi_admin &\r'
idle 20
icon2-type 0 '/sys/cd_server &\r'
idle 30
icon2-type 0 '/util/cd_label +verbose\r'
idle 20
icon2-screen 0
```

### Files on the fileserver's disks

These copy files between your computer and the ICON's disks directly, without typing commands into QNX. Useful in CI to load test data before booting, and to collect results afterwards.

| Command | What it does |
|---|---|
| `ls DISK [PATH]` | List a folder (default `/`) |
| `get DISK PATH HOSTFILE [--text]` | Copy a file to your computer |
| `put DISK HOSTFILE PATH [--text] [--replace]` | Copy a file onto the disk |
| `mkdir DISK PATH`, `rm DISK PATH` | Make a folder; delete a file, or a folder with everything in it |
| `cp DISK PATH TODISK DIR [--replace]` | Copy a file or folder into `DIR` on a disk, keeping permissions, owners and dates (e.g. `cp fd /util hd /util`) |

- `DISK` is `fd` (the diskette), `hd` (the hard disk's first partition), or `hd2` / `hd3` (its other partitions on a 64 MB disk).
- **Reading** works while the machine runs. It sees the disk as QNX has written it so far; something QNX still holds in memory may not be there yet.
- **Writing a raw diskette** works at any time. The server takes the diskette out, changes it and puts it back, like swapping it by hand. Don't do it while QNX is writing to it.
- **Writing the hard disk** only works while **every machine is off** (`power N off`, or before the first `power`). The fileserver caches the disk and would overwrite the change, so the server refuses while anything is on, and says which slots are.
- `--text` converts text both ways: UTF-8 with LF line ends on your side; RS (0x1E) line ends, Telidon accents (é is `0x19 0x42 e`), code page 437 and the underline codes `0x99` / `0x9A` on the ICON's. Characters the ICON can't store are refused. Binary files are left alone.
- File names must fit QNX: 1 to 16 of `A-Z a-z 0-9 _ . $`.
- Files are dated with the emulated clock: today's date in 1994, or 1992 on 29 February, at your local time (see the administrator notes, Dates). Files copied with `cp` keep their dates.
- `floppy-new` gives you a formatted diskette to `put` files on.

### Without a running machine: `icon-cli disk`

`icon-cli disk` does the same on a disk image file directly, with no server and no ROM. Changes are written back to the image.

```
icon-cli disk IMAGE [--part N] ls [PATH]
icon-cli disk IMAGE [--part N] cat PATH
icon-cli disk IMAGE [--part N] get PATH HOSTFILE [--text]
icon-cli disk IMAGE [--part N] put HOSTFILE PATH [--text] [--replace]
icon-cli disk IMAGE [--part N] mkdir PATH
icon-cli disk IMAGE [--part N] rm PATH
icon-cli disk IMAGE [--part N] check
icon-cli disk IMAGE [--part N] cp PATH TO_IMAGE DIR [--to-part N] [--replace]
icon-cli disk IMAGE [--part N] fix-watcom
icon-cli disk IMAGE [--part N] fix-adventure
icon-cli disk IMAGE [--part N] hd-diskettes [on|off]
icon-cli disk IMAGE new [--mb N]
icon-cli disk IMAGE new-diskette [--kb 640|1200|1440]
icon-cli disk IMAGE [--part N] lexicon OUT [--node N] [--type N] [--replace]
icon-cli disk IMAGE [--part N] solo OUT [--replace]
icon-cli disk IMAGE fix-starts OUT [--to one-based|zero-based] [--replace]
```

`fix-watcom` patches Watcom Pascal 3.00's `wedit` and `pascal_m`, which show a blank screen on system 4.10, and `fix-adventure` patches Adventure Ontario, which hangs on an ICON2 (see the administrator notes for both).

`hd-diskettes on` lets a release 5.00 fileserver use 1.2 MB and 1.44 MB diskettes, `off` puts its own driver back, and with neither it says which is set (see the administrator notes, 1.44 MB diskettes). `new-diskette` makes a blank QNX diskette image of 640K (the default), 1200K or 1440K.

`cp` copies between two images (or within one), keeping permissions, owners and dates. `get` gives the saved file the ICON file's date.

`ls -l` adds owners and permissions; `chown PATH G.M` and `chmod PATH OWNER GROUP OTHER` (QNX letters, `rwaem` / `rcbm`) change them; `rdf FILE` applies a release distribution file such as `/config/rdf_os`. `new` creates an empty release 5.00 hard disk (default 256 MB, up to 1024): 8 heads x 32 sectors, one QNX partition. `lexicon` writes a copy of a release 5.00 disk (a PC fileserver's, or one built on `new`) that boots on the emulated LEXICON; give the fileserver `--ram-kb 1024`. `solo` writes a copy of a fileserver's disk (4.10.05 or 5.00) set up for a LEXICON used on its own (icon/fileserver/README.md). `fix-starts` moves a volume's partition starts between release 4.10 (1-based) and release 5.00 (0-based); a 5.00 disk boots as it is. `scripts/make-500-disk.sh` combines them into a clean 5.00.02 system disk (docs/REBUILD.md).

`--part` picks a hard-disk partition (default the first). `cat` prints a text file decoded (accents, line ends). `check` checks the filesystem and exits with 1 if it finds errors. It is handy in CI to prepare a disk before `icon-cli serve --hd`, or to inspect one afterwards.

For example, to load data, run a program on it and fetch the result:

```
put hd input.txt /user/icon/input.txt --text
power 0
login
run 'sort 1:/user/icon/input.txt >1:/user/icon/sorted.txt'
get hd /user/icon/sorted.txt sorted.txt --text
```

### NVRAM

Each slot starts with built-in NVRAM settings (fileserver node 1; workstations node 15 + slot, booting from node 1). `--nvram SLOT=FILE` or `icon-ci nvram SLOT load|set` gives a slot its own NVRAM. It is used exactly as it is at power-on, so its node number, boot order and memory size apply. It keeps whatever the ICON writes to it across power cycles, for as long as the server runs. A slot on the built-in settings gets its own NVRAM when it powers off after the ICON wrote something different to its chip (with `nvram`, `node_info` or `set_boot_type`). Save it with `nvram SLOT save FILE`.

An image file is 32 bytes: 16 words, each **low byte first**, as an EPROM programmer saves the ICON's NMC9306 chip. `icon-cli nvram` reads and edits one with no machine running:

```
icon-cli nvram FILE                       # show the settings
icon-cli nvram FILE set node=1 server=1 loaders=floppy,hd
icon-cli nvram FILE new fileserver|workstation [NAME=VALUE ...] [--force]
icon-cli nvram FILE hex [W0 ... W15]      # print or replace the raw words
icon-cli nvram FILE diff OTHER            # what differs from another image
icon-cli nvram --fields                   # every NAME and its values
```

The names are `loaders` (any of `floppy,network,hd,rom`, tried in that order), `board` (`fileserver` or `workstation`), `ram`, `local-floppy`, `serial-ports`, `rtc`, `keyboard`, `speech`, `node`, `server`, `boot-file`, `monitor`, `hw-serial`, `sw-serial`, `palette` and `crtc`. `wN=HEX` sets a raw word and `wN.B=0|1` sets one bit. [NVRAM, clock and disk](nvram_rtc_disk_install.md) §1 has the full map.

### Printing

The fileserver has a Panasonic KX-P1091 (Epson-compatible) on its parallel port. After `attach_printer` on the ICON, `print FILE` jobs collect as printouts; `icon-ci printout 0 out.pdf` saves the first. `icon-cli printout JOB.bin OUT.pdf` renders saved job bytes with no server. [The printer notes](printer.md) cover setting it up and the two looks.

## Protocol

The protocol is one JSON object per line: `{"cmd":"run","args":{"slot":0,"command":"query"}}`. Each request gets one reply line, `{"ok":true,"data":…}` or `{"ok":false,"error":"…"}`. Any language can talk to the socket directly. Errors that are timeouts include the screen as decoded at that moment.

## Example

```
icon-cli serve --socket /tmp/icon.sock --hd disks/lexicon-4.10.01-10mb.img &
icon-ci script scripts/ci-smoke.txt
```

`scripts/ci-smoke.txt` boots the fileserver and a workstation and runs a few commands on each. It takes about 40 s of wall time.

From Rust, the same API is available in-process as `icon_core::session::Rig` (several nodes) and `Session` (just a fileserver). `icon-cli session --hd IMG --cmd "chkfsys 1"` runs one-shot commands with no server.

## How the console is read

Text is decoded from the frame buffer, not from a serial line:

- Each 8×10 cell is matched against the running kernel's font table, which is found in RAM. The ROM font is the fallback.
- Rows are located one at a time, because the workstation login screen puts its banner and its prompt on different line grids. The 4.10 workstation kernel also draws glyphs one pixel to the left.
- `?` marks a cell that couldn't be decoded, such as the cursor or graphics. A `_` may also be the cursor.
- `run` output therefore matches the real output exactly for plain text. Very fast scrolling can still drop or garble a line now and then, so tests should check short, deterministic commands (`query`, `date`, `files DIR`, `chkfsys N`) rather than long listings.
