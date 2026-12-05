# PC fileservers ("ATP", Network386): disks and boot

Status: reverse-engineering notes. icon-emu does not emulate these machines. It reads their disks (`icon-cli disk`, Files window), and runs their 5.00.02 system on the emulated LEXICON from a copy made with `icon-cli disk IMG lexicon OUT` (or the offer on Open Hard Disk; docs/PLAN-icon2.md goal A). Each claim is marked **[C]** (CONFIRMED: read directly from code or data) or **[I]** (INFERRED).

## 0. Sources

Two 336 MB hard disks from school-board ICON networks running system software **5.00.02** (December 1993, "Quantum Release 2.15G"). They hold users' files, so they are not in this repository. Their `/config/net.config` names fileserver 1 as model **Network386**; other nodes on the same networks are "Cluster", "Cluster386" and "Icon3". The 4.10.01 disks in `disks/` already carry ATP kernels and drivers (`hd_atp_boot`, `hd_atp_scsi_boot`, `ws_atp_boot`, `drivers/hd_atp`, `hd_atp_scsi`, `fd_atp`), so these machines predate 5.00.

Offsets below are into: the expanded sector-6 loader ("loader"), the expanded `atp_fs_boot` image ("kern"), and QNX load files by code IP.

## 1. The disk

**Sector 0 [C]** holds no x86 boot code (zeros up to 0x1BE). It is the ICON drive record, a bad-block record and a PC partition table:

| Offset | Field | LEXICON (WD1002) | Network386 (SCSI) |
|---|---|---|---|
| +02, +04 | boot loader: first block (1-based), length | 4, 14 | 7, 10 |
| +10, +2F | record markers | 02, 03 | 02, 03 |
| +11 | drive number (the loader wants 1) | 1 | 1 or 2 |
| +13 | heads | 4–8 | **64** |
| +14 | u32 total sectors | | 656,365 |
| +18 | u32 sectors per cylinder (= heads × sectors per track; the loader checks it) | 136 | 2048 |
| +1C | u16 sectors per track | 17 | **32** |
| +1E | u16 **first sector number on a track**: 0 for the WD1002, 1 for a PC BIOS | 0 | 1 |
| +20 | u32 base added to partition starts | 0 | 0 |
| +30–+3F | bad-block record: 02 at +30, count +31, spares +33, table start block +35, length +39, 03 at +3F | | 64 spares, 5-block table at block 2, all unused |
| +1BE | partition table | ICON fdisk's own CHS bytes | standard PC CHS (64 × 32 translation) |

64 heads × 32 sectors is the usual SCSI host-adapter BIOS translation [I].

**Partition starts are 0-based on these disks [C].** The QNX 2 volume's block 1 is the sector the entry names (LBA 2048, 63488). The loader adds the stored start unchanged (loader 0x467 `add ax,[0x2c31]`), then maps block N to sector N − 1 (loader 0x516). `/cmds/mount` stores the raw start as the volume offset (mount 0x14BE). The drivers convert block to sector the same way (`atp_hd` 0xBA7) [C], so at run time too the start is used as stored [I, strong]. That is the **release 5.00 convention on every machine**: the 5.00.02 ICON1 disk driver on an emulated LEXICON also reads the start as stored (a copy converted to 1-based is read one sector late and does not mount). Release 4.10 LEXICON disks store it 1-based. So the convention changed between releases, and neither is a modern tool's error. One disk also carries an empty MS-DOS 5 FAT16 partition, because these machines could boot DOS (§4).

## 2. The sector-6 loader [C]

A ROM (not identified; §6) loads sectors 6–15 and far-calls them. The loader:

1. Relocates itself to +4000h and expands a 0x9D-escaped RLE stream.
2. Checks the drive record: +10 = 2, +2F = 3, +11 = 1, and +13 × +1C = +18. Geometry comes from the record, never from int 13h AH=08.
3. Reads with **int 13h AH=02**, one sector per call, DL = 80h | (drive − 1), up to 5 tries with an AH=00 reset between them. Sector = remainder mod +1C, plus +1E.
4. Loads the bad-block table if +30 = 2, +3F = 3 and the count at +31 is nonzero (at most 5 blocks), and remaps reads through it.
5. Picks the first table entry with boot flag 80h. It ignores the type byte. Base = +20 + start; size = the entry's size (0 is an error). With no 55AA signature, base is 0 and the size is the record's total.
6. Reads the **machine type** from a serial EEPROM: it bit-bangs memory-mapped register **DC00:1780** (write 42h to enable, then poll bit 0; bit 4 = clock, bit 7 = data out, bit 0 = data in; command 80h | address, 16 data bits). Word 3 low byte is the type. Word 4 goes back to the caller. A 93C46-class part on the network card [I].
7. Finds the type in `/config/boot_config` and loads the files named there (§3). It writes 1 to 0060:00FD and returns by RETF with AL = 0 (or E8h–EBh on error). The entry point (0070:0000) and the values for ES:BX go into its caller's stack frame. How the caller turns those into registers is unknown.

## 3. boot_config and auxi files (5.00) [C]

`/config/boot_config` lines (RS line ends) are `type KB kernel [auxi ...]`, up to ten paths, each with an optional `N:` drive prefix. The loader and `bootsnd` both read it; the loader ignores the KB field. 4.10.01 lines had only the type and the kernel.

| Types | Kernel | auxi | Machine |
|---|---|---|---|
| 0 | icon1_fs_boot | fs_icon.cfg, misl.icon1, icon1_hd, icon1_fd | ICON1 fileserver (LEXICON) |
| 1, 2 | icon1_null_boot, icon1_ws_boot | | ICON1 workstations |
| 3, 6–8 | ipc_ws_boot | ws_ipc.cfg, misl.icon3 or misl.ipc, atp_fd, atp_hd or scsi_admin + atp_scsi_hd | ICON3 / IPC workstations, some with local disks |
| 9, 10, 23, 24 | atp_fs_boot | fs_atp.cfg, misl.ipc or misl.atp, atp_hd (9, 23) or scsi_admin + atp_scsi_hd (10, 24), atp_fd | **PC fileserver**, AT disk or SCSI |
| 12, 13, 15 | ipcr_ws_boot | ws_ipcr.cfg, misl.icon3r, ipcr_fd/hd | IPCR workstations |
| 16, 17, 18, 20 | icon2_* | | ICON2: docs/icon2_hardware.md §10 |
| 22 | atp_ws_boot | ws_atp.cfg, misl.atp | PC workstation |

**Kernel files** have a 0x40-byte header: +02 load segment (0060), +08:+0A entry (0070:0000), +0C:+0E ES:BX, +12 byte-sum checksum. A stub expands the RLE image.

**auxi files** follow the kernel, each 512-byte aligned. Each has a 16-byte header:

| Offset | Field |
|---|---|
| +0 | `"auxi"` |
| +4 | u16 body size (file size − 16) |
| +6 | u16 kind: 0 = cfg, 1 = disk driver, 100h = sysblock, **101h = misl** (int 5Ch extension), 102h = task (scsi_admin) |
| +0B | interrupt vector (5Ch for misl) |
| +0C | entry or chain offset |
| +0E | 16-bit byte sum of the body |

The `.cfg` bodies are a 0x254-byte structure: `fs_*.cfg` starts 00FE, 00A0; `ws_*.cfg` starts 0020, 00A0, 0001 (meaning unknown). **misl.\*** is the machine-specific half of int 5Ch: it serves the high functions and chains the rest to the ROM handler. On the PC machines misl.atp serves functions 0Ah–64h itself.

## 4. atp_fs_boot (the PC fileserver kernel) [C unless marked]

- **286 protected mode.** It enables A20 (8042 D1/DF and port 92h), sizes memory with int 15h AH=88h, builds descriptors and installs 286 interrupt gates through selector 10h. IRQ 8–15 appear at vectors F0h–F7h [I].
- **PC hardware, programmed directly:** PIT 40–43h, speaker 61h, PICs 20/21/A0/A1, keyboard 60/64h, CMOS 70/71h, video at B000/B800 with CRTC 3B4/3D4. It uses int 10h (1A00h, 12h/10h), int 11h and int 15h C0h for detection. Whether any BIOS call runs after the switch to protected mode is not known.
- **ARCNET card with a ROM.** kern 0x873C checks the card ROM's byte +6: 'I' or 'C' = I/O-mapped, found by scanning 260/290/2E0/2F0/300/350/380/3E0 for `inb(base+3) == base>>4`, with jumpers read at F688/F68A/F68C; ' ' = shared memory at DC00, an 8 KB window, IRQ 5 [I]; anything else prints "INVALID ROM SIGNATURE".
- **Disks.** `atp_hd` drives the AT task file directly (base 1F0 from its header at file 0x2E, 3F6, REP INSW/OUTSW, IRQ 14). `atp_scsi_hd` has no port I/O; it goes through `scsi_admin`. The kernel's adapter probe (kern 0xA458) knows three cards:
  1. ports 330–332, an Adaptec 154x [I];
  2. an option ROM in C800–DC00 containing "WD-ATXT", called through int 11h with SI = 6A6Ah;
  3. ports 140–152 or 340–352, a Future Domain card [I].
- **`set_boot_options`** sets boot menus, the default boot strategy (ICONET or NetWare), the default hard-disk boot (DOS or QNX) and DOS floppy boot. `config/bios.config` begins "Iconix International: Bios Custom Information Table" and names Phoenix. So a custom Phoenix BIOS on these machines most likely boots the ICON drive record itself [I].

## 5. What it would take to run one

A Network386 is a 386-class PC running QNX in 286 protected mode, with an ARCNET card and a SCSI adapter. That is a different machine from the ICON's 80186 boards, and its custom BIOS has not been dumped. icon-emu does not aim to emulate it. Its disks remain useful: their system folders hold the 5.00.02 release, including the ICON1 fileserver kernel `icon1_fs_boot`. A 5.00.02 LEXICON disk might be built from them by copying `/boot`, `/drivers`, `/config`, `/sys`, `/cmds` and `/util` onto a 64 MB image (`icon-cli disk cp`) [I, untested: the LEXICON's sector-6 loader would also have to come from 5.00.02].

## 6. Open questions

1. The ROM or BIOS that loads sectors 6–15, and how the loader's frame slots become registers at the kernel entry.
2. EEPROM word 4 and the flag at 0060:00FD.
3. The int 5Ch function set served by misl.atp, and sysblock parameters A9h–AFh (the network card's base and IRQ).
4. The exact SCSI adapter models, and the network card's register map.
5. The meaning of the `.cfg` words.
