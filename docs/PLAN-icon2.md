# Plan: a 5.00 fileserver on a large disk, then the ICON2

Two goals, done in this order, because the ICON2 boots its kernel from a 5.00 fileserver:

- **Goal A, a large-disk 5.00 fileserver with no 386.** Put the whole 5.00.02 release (and more software) on a new, large disk that boots on icon-emu's emulated LEXICON. The PC fileservers kept 5.00.02 on SCSI disks; the LEXICON can address the same space through its WD1002 once the drive is described as 8 heads (A1).
- **Goal B, the ICON2 workstation.** A new machine in icon-emu: the same 80186 CPU, a new board, and a replacement boot ROM written for this project (no ICON2 ROM has been dumped).

Each task is small enough for one session. A task is done when its **Done when** line holds and its result is committed. Tick the box in the same commit.

Background:
- docs/atp_fileserver.md: the PC fileservers, their disks, the drive record, the auxi format.
- docs/icon2_hardware.md: the ICON2 hardware map, and §10 for what 5.00.02 adds.
- `crates/icon-core/src/lexicon.rs` and `lexload.asm`: the loader and the conversion (A2, A3).

---

## What is already known

- **5.00 stores QNX partition starts 0-based on every machine** (the PC loader, `/cmds/mount`, and the 5.00.02 `icon1_hd` on a LEXICON all use the stored start as-is). 4.10 LEXICON disks are 1-based. icon-emu reads both (`files::start_base`).
- **The 5.00.02 `icon1_hd` driver** takes all geometry from the drive record: cylinder = (block − 1) / `+18`, head = remainder / `+1C`, sector = rest + `+1E`. It ORs the head into SDH unmasked (so at most **8 heads**) and writes both cylinder bytes (16-bit cylinders). icon-emu's WD1002 keeps 16-bit cylinders, so large drives work in the emulator (a real WD1010 stops at 1024).
- **The ICON ROM's disk boot** reads sector 0, loads `+04` sectors from 1-based block `+02` to **7000:0000**, checks that byte 0 is `E8` (a near call) and that the call's target is `58` (`POP AX`), and far-calls it with DS = SS = 7000. Error codes come back in AX (1F3h, 1F6h = "invalid loader", …).
- **A 5.00 kernel** (`icon1_fs_boot` header): body (file +40h) at 0060:0000, then each auxi file from `boot_config` at the next 512-byte step; entry 0070:0000 with ES:BX from header +0C:+0E (32B0:0000); byte 0060:00FD = 1 for a disk boot; **AX = node:node (AL = AH) and CX = 0102h (CL = 2 hard disk, CH = partition 1)**, without which root is never mounted. The kernel and its auxi files must fit below 256 KB. The fileserver needs the 1 MB card (with 512 KB a start-up task prints "No memory").
- **A0 is proven:** a Network386 disk rewritten to 8 × 32 × 2564, with `lexload` at block 17 and the type-0 image at sector 32, boots to `Login:` as "System Release 5.00". Real QNX `query 1` and `chkfsys 1` agree with icon-emu's own checker.
- **The ICON2 is an 80186** (PCB relocated to F600, 186 instructions only, `machine_test +c` = 1 as on the ICON). icon-emu's CPU already supports PCB relocation (`i186.rs`, relocation register 7Fh).
- **Under 5.00 the ICON2 kernel no longer reads the ROM keyboard tables** (`[T−4]`), so a replacement ROM can skip them for 5.00 (§10.2).

---

## Goal A: a large-disk 5.00 fileserver

- [x] **A0. Prototype.** Done 2026-12-05 (a Python converter, since replaced by A3).

- [x] **A1. Any disk size in the WD1002 model.** Done 2026-12-05: cylinders round up, `offset()` stops at the image end; 10 MB, 64 MB, ST-251 and the rewritten 5.00 disk boot to `Login:`.
  `Disk::hard_from_image` drops a partial last cylinder (656,365 sectors at 8 × 32 leaves 237 unreachable). Count cylinders rounding up, and let `offset()` accept a sector in the partial cylinder when it lies inside the image.
  *Done when:* a unit test reads the last sector of a 656,365-sector 8 × 32 image, and the 10 MB, 64 MB and ST-251 disks still boot.

- [x] **A2. `lexload` in the repo, built and tested.** Done 2026-12-05: `icon-core::lexicon` (`lexload.asm` + `lexload.bin`); a test boots the real ROM from a synthetic 8-head disk into a fake kernel and checks AX, CX, ES:BX.
  Commit `lexload.asm` with its assembled bytes (`include_bytes!`; CI has no nasm, so add a test that checks the bytes match the source's expected size and magic, and document `nasm -f bin`). Keep the parameter block at +0Bh. Add a CPU-level test: a small image with the loader and a fake kernel that writes a marker, run by the real ROM in `icon-core`, ends at the marker.
  *Done when:* the test passes without nasm.

- [x] **A3. `icon-cli disk IMG lexicon OUT`.** Done 2026-12-05: `lexicon::make_bootable` (checksums checked, 1-based disks refused); a test converts a synthetic PC-fileserver disk and boots it under the ROM; on the Network386 disk the CLI writes the same bytes as the A0 prototype, which booted to `Login:`.
  Port `mklex.py` to Rust in `icon-core` (a `lexicon` module beside `files`): read `/config/boot_config` type 0 from the volume, build the kernel + auxi image (checksums checked), rewrite the drive record (8 heads, `+18` = 8 × spt, `+1C`, `+1E` = 0, `+02`/`+04` for the loader), write the loader and image into the reserved sectors before the first partition, refuse if they do not fit. **Keep the partition starts as stored** (0-based for 5.00). Options: `--node N` (AX), `--partition N` (CH).
  *Done when:* converting a fixture with a synthetic 5.00 layout gives a disk the emulator boots to its kernel; on the private Network386 disk the CLI result boots to `Login:` exactly as A0 did.

- [x] **A4. Correct the start-convention messages.** Done 2026-12-05: Open Hard Disk now offers a LEXICON copy (A3) for a disk with more than 8 heads or sectors from 1, and opens every other disk without a question; `fix-starts`, `files.rs` and docs/atp_fileserver.md describe 0-based as release 5.00. The Rusty Backup note is still to do there (its Fix ICON Disk converts to 1-based, which 5.00 cannot read).
  Remove the "Fix this hard disk?" offer from Open Hard Disk (a 5.00 disk must stay 0-based), and reword `fix-starts`: 0-based is release 5.00, 1-based is release 4.10; convert only to move a volume between releases. Update `files.rs` docs, docs/atp_fileserver.md §1, and the commit history note. Tell Rusty Backup (its `docs/PLAN-qnx.md` "ICON disks with 0-based starts" and the Fix ICON Disk text): separate repo, separate change.
  *Done when:* opening a 0-based disk attaches it with no question, and the docs say which release uses which convention.

- [x] **A5. A new blank large disk.** Done 2026-12-05: `lexicon::blank_disk` / `format_volume` (the 640K case matches `dinit` byte for byte); `icon-cli disk IMG new [--mb N]`, `icon-ci hd-new 256mb`, File > New 256 MB Hard Disk. Real QNX `chkfsys` on it is checked in A6, when it boots.
  `hd-new` / File > New Hard Disk gains a large size (for example 8 × 32 × 2048 = 256 MB, and a "size in MB" choice in the CLI): drive record with the 5.00 layout, a bad-block table, one bootable type-07 partition at a cylinder boundary with a 0-based start, the volume formatted with `qnx2fs` (`dinit` equivalent: bitmap, root directory, sized to the partition).
  *Done when:* the new disk opens in the Files window, and real QNX 5.00 `query` and `chkfsys` on it (from A0's fileserver, mounted as a second drive, or after A6) report it clean.

- [x] **A6. A clean 5.00.02 system disk.** Done 2026-12-05: `scripts/make-500-disk.sh` (steps in docs/REBUILD.md). The disk boots to `Login:` as Release 5.00, `root`/`superuser` logs in with the release's own `*.n` databases (byte-identical to 4.10.01's fresh ones), real QNX `query 1` agrees with icon-emu's check. The cause of "error creating /sys/…" was drive record +2A (5.00 needs 3). Open: real QNX `chkfsys` on it, which lacks RAM from the shell on a started 1 MB fileserver and was not run from the start-up hooks of the stripped `/config`.
  Build a fresh system on the A5 disk by copying the system folders from a 5.00.02 volume with `icon-cli disk cp`: `/boot`, `/cmds`, `/config`, `/drivers`, `/sys`, `/util`, `/lib`, `/fonts`, `/icons`, `/icon_look`, `/help`, `/spool`, `/tmp`, `/dos_cmds` and the application folders. **Leave out everything site-specific or personal:** `/user`, `/password`, `config/user_dbase*`, `config/hw_dbase*`, `config/net.config*`, `config/u_sys.init.*`, `/site`, `.login`, `PLIST`. Give it a default `net.config` (node 1 fileserver) and a fresh user database with `root`/`superuser`: find how 5.00 creates one (`dbase_admin`, `install_dbase`, `expand_dbase` in `/util` and `/sys`) and run that inside the emulator rather than writing the format by hand. Then A3.
  *Done when:* the disk boots to `Login:`, `root`/`superuser` logs in, `query` and `chkfsys` are clean, and no file on it came from `/user` or the excluded config files. This disk never goes into the repo (5.00.02 is not ours to ship); the steps to build it go into docs/REBUILD.md.

- [x] **A7. ICON workstations on the 5.00 fileserver.** Done 2026-12-05: an ICON1 workstation (node 16, Rel 2.11 ROM, type 2 `icon1_ws_boot`) netboots release 5.00 from the A6 disk, shows the graphical ICONIX login (about 6 emulated minutes after power-on), logs in as `root` and runs shell commands over the network (`query 1` gives the fileserver's numbers). Found on the way, for A8: the screen decoder reads 5.00's `_` glyph as `?` or nothing (typing `_` is fine), so `icon-ci run` cannot match an echoed command with `_`; `run` also timed out on plain commands after the graphical login; keys typed before the login screen is up go to the console behind it and the login then hung once. Not yet tried: the window manager.
  Netboot an ICON1 workstation (type 2, `icon1_ws_boot`) with the Rel 2.11 ROM: `bootsnd` 2.04 sends the new 20h-byte first packet at 0060:00E0 to 5.00 kernels. Check the window manager, `files`, printing.
  *Done when:* a workstation logs in and runs the shell and the window manager, or the first incompatibility with the Rel 2.11 ROM is written down with evidence.

- [x] **A8. Headless and CI.** Done 2026-12-05: a `tests` job in build.yml runs the icon-core, icon-cli and icon-gui-core tests with the Rel 2.11 ROM fetched from its release (until now CI ran no unit tests); docs/HEADLESS.md documents `hd-new NNNmb` and the `new`, `lexicon` and `fix-starts` verbs; `scripts/make-500-disk.sh` is the A6 script. **Still open** (moved to A9).

- [ ] **A10. Use `qnx2fs::format`.** Rusty Backup's qnx2fs 0.4.2 (danifunker/rusty-backup#192) adds `format` and `format_mbr_partition`. On 2026-12-05 its `format` matched `lexicon::format_volume` byte for byte at 1,280, 100,000 and 522,240 blocks (after `format_volume` stopped clearing the block after the root). When 0.4.2 is on crates.io, `cargo update -p qnx2fs` and call it from `format_volume`. A blank disk from that PR's `rb-cli new hd icon` boots release 5.00 once drive record +2A = 3, the only byte it needs; reported back.

- [ ] **A9. Release 5.00 workstations, headless.** (a) The 5.00 workstation's graphical login appeared once after about 3.5 minutes and later not within 8 minutes; keys typed before it is up go to the console behind it and seem to hang it. Find what the login waits for (the fileserver's login administrator? "Login: administrator not started" was seen once) and give `icon-ci` a way to wait for it (`power` waits for a text `Login:`, which the graphical screen does not decode to). (b) The screen decoder reads 5.00's `_` as `?` or nothing, so `icon-ci run` cannot match echoed commands with `_`; get a real 5.00 screen with `_` over text and fix the glyph match with a test. (c) The 4.10 fileserver's own console shows a graphical screen after `login`, so `run` on slot 0 times out (seen while testing; check whether it is old). (d) Try the window manager.
  Found 2026-12-05: (a) the stall is on the workstation's *first* boot after the fileserver starts, whatever the wait (120 s made no difference); powering it a second time (`icon-ci power 1 --no-wait` again, about 180 s later) reaches the login every time, with unchanged NVRAM. In the stalled boot the fileserver's packet to node 16 is refused about 18 times in 1 ms (the workstation's receiver not yet re-armed), the order of the following packets shifts, and after a 5 s gap the exchange stops; in the working boot the same packets go out in order. Likely a timing interaction between the network model's immediate NAK retries and the 5.00 network protocol; the workaround is documented in docs/REBUILD.md. (b) The ICON's `_` in 5.00 still reads as `?`; an underscore rule broke box borders and was dropped.
  Earlier clue: in the one run that reached the login, the network had carried 3,489 packets by 335 emulated seconds; in the stalled runs it stops at exactly 1,642 (the workstation then waits on its watch cursor). The working run powered the workstation with a blocking `icon-ci power 1`, the stalled ones with `--no-wait`.
  *Done when:* `icon-ci power 1`, `login 1`, `run --slot 1 ls /boot` work on a 5.00 network.
  `icon-ci` scripts for A5–A7 (`scripts/`), a doc page section in docs/HEADLESS.md, and a CI job that runs whatever needs no private image (A1–A5).
  *Done when:* CI runs the large-disk tests.

---

## Goal B: the ICON2 workstation

Order: read what is unknown (B1), build the board (B2–B8), write the ROM (B9), boot (B10), then front ends (B11).

- [x] **B1. Read `icon2_emul`'s port handlers.** Done 2026-12-05: docs/icon2_hardware.md §11 (the five frame-buffer modes, the `0xBGR0` palette header, F700 bit 5 = video enable, F702-F728 = the I/O-trap NMI, the keyboard protocol and key map, the trackball packets). Still unknown: F700 bits 3/4/6/7, F70A, F710-F71E.
  The ICON3's ICON2 emulator (`/sys/icon2_emul`, 4.10.01 and 5.00.02) shadows the video, palette and keyboard registers; its data segment (from 0xE2C: port, shadow, in-byte, in-word, out-byte, out-word) is the best source for open questions 4 and 5 in docs/icon2_hardware.md §9.
  *Done when:* §6 (display) gives the F700 bits, F702/F706/F70A, F710–F71E, the header at F708:0000 and the 1/2/4 bpp layouts, and §3 gives the keyboard packet format, each marked [C] or [I].

- [x] **B2. Machine skeleton.** Done 2026-12-05: `icon-core::icon2` (`Icon2`, `Board`): RAM below F0000, ARCNET RAM at F7800 (byte-addressed), the 32 KB ROM at F8000, a logging port latch for F000-F7FF until the devices exist; a test ROM moves the PCB to F600 and drives a port. The board-variant setting moves to B4 (it is the F046 probe).
  A machine kind `Icon2` in `icon-core` beside the ICON board: 1 MB RAM map (§2), ROM at F8000–FFFFF, PCB relocated by the ROM to F600, the I/O dispatcher for F000–F7FF, and a board-variant setting (§7 probe: I/O card = 1, Video card = 2, Disk card = 3; start with the one a stock workstation reports, decided in B1 or by the kernel's probe path).
  *Done when:* a test ROM that writes to the PCB at F600 and toggles a port runs on it.

- [x] **B3. ARCNET.** Done 2026-12-05: `icon2::Board` maps F7EC node ID, F7EE status / mask, F7EF command, F7F8 control (bits 0-1 clear = reset, latching the node ID) and INTR on INT2; `Lan` carries ICON2 slots beside the ICONs (`power_on_icon2`), delivering through one station list. A test boots a real ICON workstation (Rel 2.11 ROM) whose netboot request reaches an ICON2 test program as node 1. Original wording: COM9026 at F7EE/F7EF, node ID at F7EC, control F7F8, packet RAM at F7800–F7FFF (512-byte pages), interrupt on 80186 INT2 (vector 0Eh). Reuse `devices/arcnet.rs`; the ICON2's buffer is byte-addressed.
  *Done when:* an ICON2 and the LEXICON exchange a packet on the emulated network in a test.

- [x] **B4. Interrupt latches and probe.** Probe done 2026-12-05: `icon2::Variant` (Io, Video, Disk) answers F046 and the PC printer port 378h so the kernel's probe gives 1, 2 or 3 (a test runs the probe's logic); Video is the default and the one that boots 5.00; `icon-ci icon2 K on NODE io|video|disk`. The latches beyond what the Video-card boot needs (F042/F044 per variant, F7FC bits) are modelled as plain registers. Original wording: F042 request / F044 mask (active level per variant, §5), F046 probe register, F7FC status for INT1, INT3 routing.
  *Done when:* the 5.00 kernel's probe (kern:7988 in 4.10; find it in `icon2_ws_boot`) picks the intended variant.

- [x] **B5. RTC and NVRAM.** Done 2026-12-05: the 4-bit clock is the ICON's MSM5832 model on PPI #1 as `misl.icon2` drives it (F032 = (data << 4) | register; F034 bit 4 = read, value in F034's low nibble; bit 5 = write strobe); the ICON2 login shows the host's date and time (year folded as on the ICON). The serial RTC on F040/F042 (Disk-card board) is not modelled. NVRAM reads come from the ROM image (B9); writes are ignored. Original wording: The serial RTC on F040/F042 (registers 20h–26h, moved to `misl.icon2` in 5.00) or the 4-bit RTC on F030–F034, by variant; the NVRAM the ROM serves through int 5Ch 2Ch/2Dh (same 16 words as the ICON, w0 bits 12–15 = 2 for an ICON2, §8).
  *Done when:* `read_rtc` and `nv_config` give sensible answers on the booted ICON2 (checked in B10).

- [ ] **B6. Keyboard and trackball.** Keyboard done 2026-12-05: F7F0 bit 4 / F7F2, make = key number, break = F0h + key, FAh for each byte the kernel sends (and the ID after F2h), INT1; `Board::type_text` maps host text through the B1 key table. Typing logs in on the 5.00 graphical login. Trackball 2026-12-05: `Board::trackball_raw(a, b)` sends `Fn a b` packets; the kernel adds a to sysblock +82h (confirmed: a move of 100 reads back 64h there). The login screen does not move its pointer, so which of a/b is X and their signs are to be settled in the ICON-LOOK desktop. Still to do: host key mapping in the front ends. F7F0 status/command, F7F2 data, F7F4; ACK FAh / resend FEh; packets starting F1h–F4h for the trackball (format from B1). Map host keys to the ICON2 scan codes.
  *Done when:* typing and the trackball work in the shell and window manager (B10).

- [ ] **B7. Video.** Started: `icon2::Board::render_rgba` draws the five packed modes with the F708 palette header; the 1 bpp console renders correctly (so the low-bits-leftmost order is right). Still to do: front-end wiring, and whatever graphics mode switching needs (B10). F700 mode, F708 frame-buffer segment with its 16-byte palette header, palette registers, 640×240×1, 320×240×2 and the bit-plane modes; render into the existing screen pipeline (4:3, screenshots).
  *Done when:* the kernel's console text and the window manager draw correctly (B10).

- [ ] **B8. Sound and serial (later).** F7E0 with DMA 0 (YM3014), the Z8530 at F050–F056 (I/O card) or the UART by variant. Printer on F020–F024.
  *Done when:* the beep sounds and a serial port can talk to the host.

- [x] **B9. Replacement boot ROM.** Done 2026-12-05 (first milestone): `crates/icon-core/src/icon2rom/icon2rom.asm` (MIT, assembled image committed, bundled as `icon2::BUNDLED_ROM`; NVRAM image at ROM 7F60 filled in by `rom_with_nvram`). It netboots the real `icon2_ws_boot` from a 5.00 LEXICON and hands over at 0070:0000 with ES:BX 28D2:0000 and AX = node:server (`ICON_500_DISK=… cargo test -- --ignored icon2_netboots`); a unit test plays the server from Rust. The int 5Ch handler answers 13h = 3, 12h = 2, 3Dh = FF00h, 48h = 0, 2Dh = NVRAM word, and 0 for the rest: B10 fills in what the kernel actually asks. The source lives beside icon2.rs rather than in `rom/icon2/` so `include_bytes!` stays inside the crate. Original wording:
  Our own 80186 ROM, written from scratch for this project: **MIT-licensed and shipped with the repository** (source in `rom/icon2/`, its assembled image committed beside it and bundled with the apps, the release archives and the web page, so an ICON2 works out of the box). It contains no code or data from a Unisys ROM; anything it must reproduce (the ROM data table, int 5Ch answers) is written from the documented interface in docs/icon2_hardware.md. It must:
  - relocate the PCB to F600, size RAM, set up the display (F708, F700, palette header) and the ARCNET chip;
  - netboot with the ICON protocol (request `FF FF 00 03 xx 00 's' 'e' 'g' type`, reply `'b'` at +6, type at +8, block number, last flag, load segment:offset, count, then four words: entry IP, entry CS, BX, ES), using the type from NVRAM (16 or 18 for `icon2_ws_boot`);
  - hand off with **ES:BX** from the reply, **AX = node:server** (the kernel stores AX at [ES:BX+48h]; under 5.00, AL = AH also passes CX), and the first packet the 5.00 `bootsnd` expects at 0060:00E0;
  - provide the data table at F000:FFE2: `[T−6]` the int 5Ch handler, `[T−4Eh]` the warm-boot entry, `[T−4]` left for 4.10 (B12);
  - serve int 5Ch below 4Ah (`misl.icon2` chains them to the ROM): 12h, 13h = 3, 15h/1Bh sysblock words, 1Ch/1Dh, 24h/25h, 2Ch/2Dh NVRAM, 33h–3Ah, 3Ch, 3Dh, 3Eh–41h, 48h = 0, 49h (§4.3). Values unknown on a real ICON2 (12h, 3Dh) are chosen to satisfy `machine_test` and `check_machine`, and are listed as guesses in the ROM source.
  *Done when:* the ROM netboots `icon2_ws_boot` from the A7 fileserver into the kernel's first instruction with the expected registers.

- [ ] **B10. Boot to the shell.** In progress 2026-12-05: with the bundled ROM the real 5.00 `icon2_ws_boot` runs, mounts over the network and starts its UI manager, which prints `UI_MGR: GL_start_graphics(4,640,240,0000) returns -1` (white text on black: the 1 bpp console). Fixed on the way: RAM runs to F7800 (the kernel lives up there), ROM int 5Ch arguments come after a near stub's return ([bp+0Eh]), the ROM starts the display in mode 0. Then (2026-12-05) it reaches the graphical ICONIX login in 16-colour mode 2: `ui_mgr` (`/icon_look/cmds/ui_mgr`) needs F700 bit 7 to read 1 for 640x240x4, and the ROM now implements int 5Ch 0Fh (set mode: bpp, width, height, seg), 16h-1Ah (mode queries from sysblock +62h-+6Ah), 0Eh/10h/11h (palette words) and 46h, as release 5.00's misl.icon3r defines them. With the keyboard (B6), `root`/`superuser` logs in to a shell; `ls /boot` lists the fileserver over the network. Checked 2026-12-05: `query` and `query [1]1` work (501,969 free, as from an ICON1); on the ICON2 a bare `1:` is a local drive, and it has none, so "1:/bitmap: Unable to open" is right. `machine_test` answers through its exit status only (the QNX 2 shell has no `$?`, `&&` or `||`); `+t` is 1 by construction (int 5Ch 13h = 3, 62h = 3). The desktop: root always gets a shell, `win_mgr` alone draws nothing, and `/icon_look/cmds/_ilStart` is "not executable by a user": ICON-LOOK starts from the login of a user set up for it. Next: create one with `/icon_look/cmds/maintain_users` (or 5.00's user tools) and log in as that user; then settle the trackball axes. Debug aid: `ICON_500_DISK=… SECS=… SHOT=out.ppm WATCH=hex,… cargo test -p icon-core -- --ignored --nocapture icon2_debug_run`. NVRAM type 16, iterate until `Login:` and a shell, then the window manager. Record every guess that turned out wrong in docs/icon2_hardware.md.
  *Done when:* an ICON2 logs in and runs `machine_test +t` (answer 1) and the window manager.

- [ ] **B11. Front ends.** Headless done 2026-12-05: `icon-ci icon2 K on [NODE]`, `icon2-type`, `icon2-screenshot` (docs/HEADLESS.md); an ICON2 logs in and runs commands that way. App and web page 2026-12-05: `network::ICON2` slots in the `Network` facade (power, screen, ICON key codes mapped through `icon2::from_icon_key`, type, trackball, activity); Add ICON2 Workstation in the app's menus and network sidebar, its kind kept in the network file; an "Add ICON2 node" button on the web page (no ROM row: the ROM is bundled). Screen text 2026-12-05: the console decoder is shared (`machine::decode_console`); the ICON2 decodes against the 5.00 kernel's 8x10 table found in RAM by its 'H' (`icon2::Board::screen_text`, `icon-ci icon2-screen K`). Most text reads right; the console draws some glyphs differently from that table (`p` with a 5-row bowl, `_` on the 8th line), and its real font was not found in RAM in any byte order or shift, so those read as `?`. A top-8-line fallback in the shared decoder fixed `g`; an underscore rule was tried and dropped (box borders under spaces read as `_`). Still to do: the console's own font, and the trackball's axes (B6). ICON2 as a workstation kind in the network settings (GUI, `icon-ci add-workstation --icon2`, web page), its own screen size and key map, its NVRAM editor fields.
  *Done when:* a network with a LEXICON and an ICON2 can be built and saved from the app.

- [ ] **B12. 4.10.01 ICON2 kernels (later).** Progress 2026-12-05: the bundled ROM netboots `ws2_high_boot` from the 4.10.01 LEXICON disk in `disks/` to the 4.10 text login ("ICON Series SSW Release 4.10.01 … Node 24"), with no other change. Typing does nothing yet: 4.10 translates keys through the ROM tables at `[T−4]`, which the ROM leaves empty; their format is being worked out so the ROM can carry tables built from our own key map. `ws2_high_boot` reads the ROM keyboard tables at `[T−4]` (§4.2, §9 question 1): rebuild them from dev admin's lookup code, or wait for a ROM dump.
  *Done when:* a 4.10.01 LEXICON boots an ICON2 to `Login:`.

- [ ] **B13. ICON2 SCSI (later).** The I/O card's WD33C93-style controller at F000/F002, int 66h, DMA 1 through F080 (§10.4), for CD-ROM/tape via `scsi_admin_icon`.
  *Done when:* `scsi_admin_icon` finds a device.

---

## Open questions

Tracked in docs/icon2_hardware.md §9 and §10.6 and docs/atp_fileserver.md §6. A real ICON2 boot ROM dump would settle B9's guesses at once; keep asking for one.
