# ICON2 hardware: reverse-engineering notes

Status: groundwork for an ICON2 machine in icon-emu. No ICON2 boot ROM has been dumped (FW-3 in `icon_icon2_research/gaps.md`), so everything here comes from the ICON2 software on the 4.10.01 disks and, in §10, release 5.00.02. Each claim is marked **[C]** (CONFIRMED: read directly from code or data) or **[I]** (INFERRED).

## 0. Sources and offsets

All files are on `disks/lexicon-4.10.01-64mb.img`. Extract them with `icon-cli disk <img> get /path <out>`.

| File | Size | What it is |
|---|---|---|
| `/boot/ws2_high_boot` | 98 069 | ICON2 workstation kernel, boot types 16 and 18 (MD5 7fd8aea4…) |
| `/boot/ws2_fsys_boot`, `ws2_hd_boot` | | ICON2 kernels for type 20 and for a local hard disk (not examined here) |
| `/boot/ws2_emul_nologin` | 85 773 | ICON2 kernel that the ICON3 runs under `icon2_emul` |
| `/drivers/ws2_fd`, `/drivers/ws2_hd` | 3 803 / 3 588 | ICON2 floppy and hard-disk drivers (QNX 2 load files) |
| `/sys/machine_test`, `/sys/check_machine` | | Machine identification (QNX 2 load files) |
| `/sys/icon2_emul` | 28 329 | "Icon Emulator task for the Icon 3": runs an ICON2 kernel on an ICON3 and traps its ports |

**Decompressing `ws2_high_boot` [C].** The format is the same as `ws_boot` (docs/input_video.md §0). The file has a 0x40-byte header. Everything from file 0x40 on is loaded at **D7A8:0000** (the load segment is the word at file 0x142). The stub at file 0x40 copies the image down to 07A8:0000, moves itself to 5000:0000, and expands the 0x9D-RLE stream (file 0x180 onwards) back up to **D7A8:0000**. It then jumps far to **D7D4:0000** (= D7A8:02C0). The decompressed image is 0x1FD80 bytes. The "high" in the name means the kernel lives at 0xD7A80–0xF7800.

Offsets below are into the decompressed image ("img"). For the kernel (task admin), `kern:XXXX` is the IP in CS = D7D4, so img = XXXX + 0x2C0. The image's task table (img 0x138 + 0x40·n, word +8 = CS paragraph, base = para·16 + 0x100) gives:

| Task | img base |
|---|---|
| task admin (kernel) | 0x2C0 |
| fsys admin | 0xAD10 |
| dev admin (console, keyboard, serial, printer) | 0x10870 |
| idle | 0x1A740 |
| net admin | 0x1AFE0 |
| shared lib | 0x1DB90 |

---

## 1. CPU and clock

- **80186-class, not 286 [C/I].** The kernel uses 186 instructions (`shr ax,4`, `pusha`, `insw` in `ws2_hd`) and no 286 system instructions. It programs an **80186 peripheral control block relocated to F600h**: interrupt controller F620–F63E, timer 0 F650–F656, DMA 0 F6C0–F6CA, DMA 1 F6D0–F6DA, all at their 80186 offsets. `machine_test +c` returns the same CPU code (1) for the ICON and the ICON2 (§8). **This closes HW-1.**
- **Clock as the ICON [I].** Timer 0 (kern:779D) is set to max count A = B = 0xAEA7, control E003h (continuous, alternating). That is 89 422 counts per A+B cycle. The ICON kernel uses A = FFFFh, B = 5D50h, which is 89 423 counts. So the timer input, and very likely the CPU clock, is the same 7.16 MHz as the ICON's.

## 2. Memory map

| Range | Use | Status |
|---|---|---|
| 00000–EFFFF | RAM. The kernel sits at D7A80–F7800, so a 1 MB machine has RAM up to at least EF955 | [C] load address; [I] RAM top |
| F7800–F7FFF | **ARCNET packet RAM** (COM9026 buffer), segment F780, 512-byte pages | [C] net admin img 0x1C816/0x1C843: `rep movsb` to/from F780:page·0x200 |
| F8000?–FFFFF | Boot ROM. The kernel reads **F000:FFE2** (a pointer into a ROM data table, §4) | [C] pointer; [I] ROM size |
| frame buffer | In RAM, at the segment in port F708 (§6) | [C] |

## 3. I/O map

The ICON2 uses **none** of the ICON's ports (F880–FAxx, FFxx). Ports are reached with `mov dx,imm` and also through `inb`/`outb` helpers (`push port; call`), so a `mov dx` scan alone misses about half of them.

| Port(s) | Device | Evidence | Status |
|---|---|---|---|
| **F020 / F022 / F024** | Parallel printer: data, status (bit 7 = busy), control (bit 0 = strobe). PC LPT 378/379/37A is used instead when the board probe returns 3 | dev admin img 0x17510–0x175F1 | [C] use; [I] bit names |
| **F030–F036** | 8255-type PPI #1. F036 = control (80h = all outputs). F032/F034 drive a **4-bit-bus real-time clock** (MSM5832-like: address and data nibbles on F032, strobes on F034 bits 4–7) | kern:59B7–5B5E, BCD conversion at kern:5A2E | [C] use; [I] part |
| **F040 / F042 / F044 / F046** | PPI #2 / interrupt latches. F040 bits 0–2 = SK, DI, CE# of a **serial RTC** (8-bit BCD registers: write `A0h\|reg` then data; read `reg` then 8 bits from **F042 bit 6**; idle F040 = 07h). F042 = interrupt request bits, F044 = interrupt mask/polarity (§5). F046 is the board-probe register (§7) | kern:5C71–5CFE, kern:5E1D–5F8F | [C] protocol; [I] that it is an RTC chip |
| **F050 / F054** | **Z8530-class SCC**, control registers of channels B and A, data at F052 / F056 (the MIDI driver `SCC_MIDI.slib` writes F052 [C]). Channel B is the modem port, where Helicon's MIDI connector goes: docs/PLAN-icon2.md, Goal C. The init writes WR9 = 42h / 82h (channel reset), then WR4, 6, 7, 3, 5, 10–15, 1 | dev admin img 0x13503–0x13650 | [C] register order; [I] part and data ports |
| **F080** | DMA I/O address of the floppy controller (80186 DMA 1 source or destination) | `ws2_fd` code 0x3D7, 0x435 | [C] |
| F600–F6FF | **80186 PCB** (relocated): F622 EOI, F628 mask, F63A/F63C/F63E INT1/INT2/INT3 control, F650–F656 timer 0, F660–F666 timer 2, F6C0–F6CA DMA 0, F6D0–F6DA DMA 1 | throughout | [C] |
| **F700** | Video mode. `icon2_emul` keeps bits 0, 1, 2 and 5 (mask 27h). Bit 7 is read as a status bit: kern:553B returns ¬bit 7; the reboot path passes it on to the ROM | kern:553B, img 0x17193; `icon2_emul` handler 0x2390 | [C] |
| **F702** | Video register, cleared on reboot (scroll / start?) | img 0x1710A | [C] write; [I] meaning |
| F706, F70A | Video registers (`icon2_emul` shadows them) | `icon2_emul` port table | [C] exist |
| **F708** | **Display base segment** (read/write). The 16-byte header at seg:0000 holds the palette words; the reboot path writes FFF0h at seg:0002 | kern:5476, img 0x17185 | [C] |
| F710–F71E | Eight video registers, probably the 16-entry palette (`icon2_emul` shadows them) | `icon2_emul` port table | [I] |
| F720 / F722 | **I/O-trap registers**, used by the ICON emulator `icon_emul` (docs/input_video.md §5) | `icon2_emul` port table, `icon_emul` | [C] exist |
| **F7E0** | Sound. The kernel beep toggles bit 4 (18h / 08h) 150 times with a delay loop. `icon2_emul` passes F7E0 through and also traps DMA 0, so samples probably go to F7E0 by DMA 0 (YM3014 DAC) | dev admin img 0x142E5 | [C] beep; [I] DMA |
| **F7EC** | ARCNET node ID register (read, compared with the wanted ID, rewritten) | net admin img 0x1CA9A | [C] use; [I] meaning |
| **F7EE / F7EF** | **COM9026 ARCNET**: F7EE = status / interrupt mask, F7EF = command. The ISR masks status with 95h (RI, POR, RECON, TA) and acknowledges POR/RECON with command 1Eh | net admin img 0x1CB84–0x1CC0C | [C] |
| F7F8 | ARCNET control: bits 0–1 set to enable, cleared to disable or reset | net admin img 0x1CA7F, 0x1CB5F | [C] use; [I] meaning |
| **F7F0 / F7F2** | **Keyboard and trackball interface**, AT-keyboard-like. F7F0 = control / status (bit 4 = byte ready; commands written 06h, 07h, 08h, 0Ch, 0Eh, 80h). F7F2 = data. The kernel sends bytes and expects FAh (ACK) or FEh (resend). Received bytes F1h–F4h start multi-byte packets, probably the trackball | dev admin img 0x1622D–0x164C1, 0x17022 | [C] use; [I] protocol |
| F7F4 | Keyboard interface, written 80h at init | img 0x1702F | [C] write |
| **F7FC** | Interrupt status for 80186 INT1: bits 0–1 → keyboard (int 61h), bit 2 → int 5Dh | kern:5E7B | [C] |
| 3F2 / 3F4 / 3F5 / 3F7 | **PC-style 765-class floppy controller** (DOR, MSR, data, DIR / data rate), with DMA through 80186 DMA 1 and the F080 port | `ws2_fd`, kern:55C7–5700 (the probe when the board returns 3) | [C] |
| base+0…7, 3F6 | **AT task-file hard-disk controller**: READ SECTORS 20h, SDH = A0h \| drive·10h, `insw` PIO of 256 words, device control at 3F6. The base comes from the driver's mount arguments | `ws2_hd` code 0x7B2–0x8EF | [C]; base [I] (1F0?) |

## 4. The ROM interface: what a replacement ROM must provide

**4.1 Handoff [C].** The netboot protocol is the ICON's (ICON_firmware.md §6). The fileserver's `bootsnd` serves types 16/18 → `ws2_high_boot` and 20 → `ws2_fsys_boot` from `/config/boot_config`. On an ICON the ROM enters the image with **ES:BX = load segment:0000** (captured in icon-emu: ES:BX = 0070:0000 for `ws_boot`). The ICON2 stub saves AX, ES and BX and restores them before jumping to the kernel. At kern:0000 the kernel does:

- `[ES:BX+48h] := AX`. So the ROM passes the **boot server's node ID in AX** (Rel 2.11 ICON ROMs store it at +48h themselves).
- SS := `[ES:BX+6]`. ES:BX is the start of the image (D7A8:0000), its "sysblock". The kernel keeps a far pointer to it at **0000:0180**.

**4.2 ROM data table [C].** The kernel reads `T = word [F000:FFE2]` and then:

| Read | Use |
|---|---|
| `[F000:T−6]` | The **int 5Ch handler**. The vector is set to `(F000 + [T−6]>>4) : 0000` (kern:002D–0048) |
| `[F000:T−2]` | Offset in segment F000 of the ROM's **8 × 10 font**, laid out like the files in `/fonts`: a 20h-byte header, then 256 glyphs of 10 bytes, bottom row first. The 5.00 kernel sets sysblock +72h := F000h and +74h := `[T−2]` as it starts (icon2_ws_boot file 0x915E), and int 5Ch 46h returns them. Conduct, `music_config` and `top_line` add 20h and draw with it. icon-emu's ROM has no font of its own, so it copies in the kernel's when `[T−2]` is read (`Board::fill_rom_font`) |
| `[F000:T−4]` | Base of the **keyboard translation tables** in ROM. dev admin builds sub-table pointers by adding the sizes at its DS:25BF, and looks up scan codes in 4-byte entries (img 0x16563–0x16600) |
| `[F000:T−4Eh]` | **Warm-boot entry**. The reboot path (img 0x170DB) clears RAM, sets F700 = 20h, and jumps far through it with BP bit 13 = F700 bit 7 |
| `[F000:T + n]` | Any word: a kernel call returns it to user programs (kern:5514). Which offsets programs ask for is not known yet |

**4.3 int 5Ch [C].** The kernel hooks int 5Ch (kern:582B). It serves functions **4Ah–64h** itself (table kern:5858: 4A/4B = RTC read/set, 4C, 4D, 4E, 60–64) and passes **everything below 4Ah to the ROM handler**. On the ICON these low functions live in the kernel, so their meanings can be taken from the ICON kernel (`ws_boot` dispatcher at kern:72E7) and from docs/nvram_rtc_disk_install.md §1.2. The ICON2 software calls:

| fn | Meaning (from the ICON kernel) | ICON value | ICON2 value needed |
|---|---|---|---|
| 12h | constant | 2 | unknown |
| **13h** | **machine kind** (§8) | 1 | **3** |
| 15h | write sysblock word: `[sys + a] := b`, a ≤ 9Fh | | same |
| 1Bh | read sysblock word `[sys + a]` | | same |
| 1Ch / 1Dh, 24h / 25h | read / write sysblock +6Eh / +70h | | same |
| 46h (&seg, &off) | the console font's address, sysblock +72h / +74h | | F000h, `[T−2]` (§4.2) |
| 2Ch / 2Dh | NVRAM write (needs the key) / read word n | | same, from the ICON2 NVRAM |
| 33h–3Ah, 3Ch, 3Eh–41h | NVRAM field accessors (boot type, node, server, loader nibble, serial numbers, monitor) | | same |
| 3Dh | constant | FF00h | unknown |
| **48h** | NVRAM health. `check_machine` prints "NVRAM malfunction" if it returns FFFFh | 0 | 0 if OK |
| 49h | set the NVRAM write key (sysblock +56h) | | same |

Calling convention [C]: the caller does `mov ax,fn ; int 5Ch` inside a near stub, so the C arguments are at [BP+10h] and [BP+12h] in the handler (after it pushes ES, BX and BP).

**4.4 What else the ROM must have done [I].** It must relocate the PCB to F600, set up the display (F708, F700, palette header), and load the image by netboot. Like the ICON loader, it probably also leaves the 16-byte first boot packet (server node, server task, poller node) at 0060:0000.

## 5. Interrupts [C]

| 80186 source | Vector | Handler | Devices |
|---|---|---|---|
| Timer 0 | 08h | kern:77F9 | system tick (§1) |
| INT1 (F63A) | 0Dh | kern:5E7B | F7FC dispatcher: keyboard (int 61h), bit 2 → int 5Dh. EOI 0Dh |
| INT2 (F63C) | 0Eh | net admin img 0x1CB84 | COM9026 ARCNET (the same code also hooks int 79h, purpose [I] unknown) |
| INT3 (F63E) | 0Fh | three variants, chosen by the board probe (§7) | F042/F044 latches. EOI 0Fh |

The INT3 variants:

- **Probe 3** (kern:5F0E): request = F042 & ¬F044. Bit 0 → int 66h, 1 → 54h, 2 and 3 → 5Eh, 4 → 5Bh (the active-high latches).
- **Probe 1** (kern:5EB2): F042 | F044 is active low. Bit 2 → 66h, 3 → 5Fh, 0 → 5Eh, 1 → 5Bh.
- **Otherwise** (kern:5F81): F044 = FFh and everything goes to int 5Eh.

The kernel unmasks INT1 and INT3 by `F628 &= FF5Fh`. `ws2_hd` and `ws2_fd` hook their interrupts through F044.

## 6. Display (partial)

- The frame buffer is ordinary RAM at the segment in **F708**. A kernel call (kern:5476) sets F708 and writes the 16-byte header (palette words) at seg:0000 [C].
- F700 low bits select the mode. docs/input_video.md §5 has the `icon_emul` facts: F700 low 3 bits, F708 = segment − 2 with a 4-word palette header, and the ICON→ICON2 colour table [C].
- The manual gives 640×240×1, 320×240×2 and ×2/×4 bit-planes with 16 of 4096 colours [Man]. The exact bit layouts are open (§9).

## 7. Board variants: the kernel's probe (kern:7988) [C]

The same kernel adapts to three boards:

1. Read **F046**. If `F046 & FEh` = FEh (nothing there), program PPI #1 (F036 = 80h), write 0Ch to F034 and read it back. If it echoes, the result is **2**.
2. Otherwise write ABh to PC LPT port **378h**. If it echoes, the result is **3**; if not, **1**.

The result sets sysblock +9Eh bits 0–2 (`machine_test +b`, and `+s` wants 3), the printer ports, the INT3 handler and the RTC driver:
- Result 3: a PC LPT at 378 and the PC FDC at 3F2 are probed (kern:55A3), which sets sysblock +5Eh bits 2 and 6. The RTC is the serial one on F040.
- Results 1 and 2: the 4-bit RTC on F030 (kern:58E6).

Which variant a stock ICON2, an ICON2 with the I/O Module, or the ICON3 running `icon2_emul` reports is not known (§9).

## 8. Machine identification [C]

`machine_test` (v91.08) calls int 5Ch **fn 13h** for the machine kind *k* and maps it:

| *k* | Machine | `+t` | `+c` |
|---|---|---|---|
| 1 | ICON | 0 | 1 |
| 2 | — | "not implemented on this machine" | — |
| **3** | **ICON2** | **1** | **1** |
| 4 | ICONNET 286 | 2 | 2 |
| 5 | ICONNET 386 | 2 | 3 |
| 6 | ICON3 | 3 | 3 |

The other options read sysblock words through fn 1Bh (sysblock = the image start, far pointer at 0:0180):

- **+5Eh** (from kernel word [637h], kern:5456): bits 0–2 = base machine type (`+b`), 3–5 = keyboard type (`+k`), 6–7 = drive 1 (1 = floppy `+F1`, 2 = ST-506 `+H1`), 8–9 = drive 2 (`+F2` / `+H2`). *machine_test 2.01 (5.00.02) reads these differently; see §10.5.* On *k* = 3 these answers are given only if NVRAM w0 bits 12–15 = 2.
- **+9Eh** (from kernel word [639h], kern:545D): bits 0–2 = board probe (§7). `+m` = ((v & F8h)>>3 + (v>>8)) · 64 KB.
- **+4Ah**: must be ≥ F0h for `+f` / `+b` (unchanged from the ICON).
- **`+s` (solo ICON2)** = *k* = 3, +9Eh bits 0–2 = 3 and own node = 1. `check_machine` uses the same test.

## 9. Open questions that block emulation

1. **The ROM keyboard tables** at `[T−4]` (§4.2). dev admin translates every scan code through them, so a replacement ROM has to supply them. They have to be rebuilt from the sub-table sizes at dev admin DS:25BF and the lookup code (img 0x165D7–0x16793), plus a scan-code set.
2. **The rest of the ROM data table.** The keyboard tables and warm boot are known. Which `[T+n]` words do user programs read through kern:5514?
3. **int 5Ch fn 12h and 3Dh on an ICON2**, and whether the ICON2 NVRAM has the same 16-word layout (`machine_test` wants w0 bits 12–15 = 2 on an ICON2).
4. **Keyboard / trackball protocol** on F7F0/F7F2/F7F4: the command bytes, the F1–F4 packets and the trackball scaling.
5. **Video:** the meaning of the F700 bits, F702/F706/F70A, F710–F71E and the header at F708:0000, and the 1/2/4 bpp frame-buffer layouts. The `icon2_emul` port handlers (its data segment 0xE2C onwards: port, shadow, in-byte, in-word, out-byte, out-word) model these and are the best next source.
6. **Which board variant (§7) is a stock ICON2**, what F046 is, and the bit assignments of F042/F044 and F7FC bit 2.
7. **Sound:** the F7E0 bits and the DMA 0 sample format (YM3014).
8. **ARCNET details:** F7EC/F7F8 semantics and the reset sequence. The COM9026 itself can reuse `devices/arcnet.rs`.
9. ~~**The hard-disk base port**~~ answered in §10.1: 1F0. Still open: the `ws2_fd` writes to F040 bit 7 and F050 around DMA setup. (Was: the base port for `ws2_hd` (from its mount arguments in `ws2_hd_boot` or `sys.init`), and the `ws2_fd` writes to F040 bit 7 and F050 around DMA setup.
10. **`ws2_fsys_boot` and `ws2_hd_boot`**: check that they use the same port map.

A dump of the real ICON2 ROM (FW-3) would answer 1–3 at once. Under 5.00.02 question 1 may not matter (§10.2).

## 10. What release 5.00.02 adds

Source: the 5.00.02 system folders (December 1993) on two PC-fileserver disks, not in this repository; docs/atp_fileserver.md describes them. "img" for a 5.00 kernel is `file[0x40:0x240]` followed by the expanded RLE stream from file 0x340, so img 0 = 0060:0000.

| 5.00.02 | 4.10.01 | Notes |
|---|---|---|
| `boot/icon2_ws_boot` (types 16, 18) | `ws2_high_boot` | new kernel format (below) |
| `boot/icon2_dcio_boot` (type 20) | `ws2_fsys_boot` / `ws2_hd_boot` | links disk drivers in as auxi files |
| `boot/icon2_sm_boot` (type 17, new) | `ws2_high_boot` | old format, version field 19Ah; starts `/sys/_si` instead of `/cmds/sh`. "sm" unknown |
| `drivers/icon2_hd`, `icon2_fd` (+ `.auxi`) | `ws2_hd`, `ws2_fd` | same port code |
| `boot/auxi/misl.icon2` | int 5Ch code inside the 4.10 kernel | separate file (§10.3) |

### 10.1 Load, handoff and ports

- **Loaded low [C].** Header +02 = 0060 (load segment), +08:+0A = 0070:0000 (entry), +0C:+0E = 28D2:0000 (ES:BX). `bootsnd` 2.04 sends exactly these. A stub moves the image up, expands it, appends the auxi files that follow the kernel, then a relocating loader (img 0x180–0x2AA) moves kernel + auxi so they **end at F780:0**, just below the ARCNET RAM, patches the task table at 0060:0000 (20h bytes per entry: segment, size, name) and jumps to the kernel.
- **Kernel entry [C]** (img 0x6E0): `[ES:BX+48h] := AX` as before. New: if AL = AH, CL → sysblock +A0h and CH → sysblock +A8h, so the ROM may pass CX [meaning I]. SS comes from the task table. **ES:BX** points at a built-in auxi block of kind 100h (the sysblock, img 0x28710), no longer the image start.
- **First packet [C].** `bootsnd` sends a new 20h-byte packet at 0060:00E0 when the kernel header's version word (+14h) is ≥ 1F4h (5.00); otherwise the old 1Eh-byte one at 0060:0000.
- **Hard-disk base: 1F0 [C].** The driver header word at file 0x2E is the default port: 01F0 in `ws2_hd`, `icon2_hd`, `atp_hd`, `ipcr_hd`; FAA0 in `icon1_hd`; 03F0 in the floppy drivers. The HD driver also uses 3F6, issues command 10h (restore) and masks its interrupt with F044 bit 0.
- **Timers [C]** (img 0x8A0): all three 80186 timers are stopped first (4000h to F656/F65E/F666). Timer 0's count is now variable (AEA7h / n).
- **Serial port by card [C]** (also in 4.10, img 0x1CEEF–0x1D011): I/O card = Z8530 with data at **F052 / F056**, int 5Fh, F044 bit 3, modem lines on F030; Video card = 8250-style UART at F050, stride 2, int 5Eh; Disk card = PC UART at 2F8.
- **Disk-activity box [C]** (`icon2_hd` 0xD2B): frame buffer at segment [F708] + 2; bytes per line by F700 & 7: 0 → 50h, 1 → A0h, 2 → 140h, 5 → A0h, others 50h. A lead for open question 5.

### 10.2 The ROM data table under 5.00 [C]

The 5.00 kernel reads only `[T−6]` (int 5Ch handler, img 0x963E), `[T−4Eh]` (warm boot, img 0x1F06A) and the generic `[T+n]` call (img 0x90BC). **It no longer reads `[T−4]`:** dev admin translates scan codes through its own tables (img 0x1F13D, 0x1EB6D). So a replacement ROM for 5.00 may not need keyboard tables [I]. The kernel stores the ROM's int 5Ch handler in misl's chain pointer (img 0x9672–0x9687).

### 10.3 int 5Ch and misl [C]

`misl.icon2` (an auxi of kind 101h, vector 5Ch; format in docs/atp_fileserver.md §3) serves 4Ah–64h and chains everything below 4Ah to the ROM. It returns: 4Ch = sysblock +4Ah, the OS version (19Ah = 4.10, 1F4h = 5.00); 60h = 1; 61h = 1; **62h = 3**; 63h, 64h = FFFFh; 4Fh–5Fh unsupported. Programs call fn 62h for the machine kind when 4Ch ≥ 19Ah, otherwise fn 13h. The RTC code (4-bit RTC on F030–F034, serial RTC on F040/F042, registers 20h–26h) moved here from the kernel. The ROM must still provide 12h, 13h (= 3), 2Ch, 2Dh, 3Dh, 48h and the other low functions in §4.3.

Machine kinds by misl file:

| misl | fn 13h | fn 62h | fn 12h | fn 3Dh | fn 60h |
|---|---|---|---|---|---|
| icon1 | 1 | 1 | 2 | FF00h | 0 |
| icon2 | ROM | 3 | ROM | ROM | 1 |
| icon3, ipc | 4 | 6 | 8 | 0 | computed |
| icon3r (IPCR) | **3** | 6 | 4 | F600h | 1 |
| atp | 4 or 5 (386 test) | 4 or 5 | CMOS 14h | 0 | — |

### 10.4 Types 17 and 20, and SCSI

- **Type 20 (`icon2_dcio_boot`) [C/I]** is an ICON2 with the **Disk card** and a local disk: `machine_test +e` ("external card on an ICON2") reads sysblock +9Eh bits 0–2, the §7 probe, as **1 = I/O card, 2 = Video card, 3 = Disk card**. A solo ICON2 is kind 3 + card 3 + node 1.
- **SCSI only with the I/O card [C].** `/sys/scsi_admin_icon` ("SCSI administrator for ICON2 with I/O card") needs kind 3. The controller is a **WD33C93-style** chip: F000 = address / auxiliary status, F002 = data; registers 00 (own ID = NVRAM w5 bits 0–2), 12–14 count, 15 destination ID, 17 status, 18 command, 19 data. Interrupt **int 66h**, enabled by F044 bit 2 (0 = unmasked). DMA through 80186 DMA 1 and F080. F030 bit 7 pulsed low, probably SCSI reset [I]. No ICON2 boot type loads scsi_admin, so it was probably for CD-ROM or tape (`_si` starts `cd_server`) [I].
- **How 5.00 drives it, as emulated (plan B13) [C by running].** `/sys/scsi_admin` starts `scsi_admin_icon` on kind 3 only if NVRAM **w0 bits 12–15 and w1 bit 0 are all clear** (fn 2Dh, scsi_admin 0x12B–0x155); otherwise "SCSI support not installed on this machine". icon-emu clears them when the board has the I/O card and leaves w0's 2 there on the others (machine_test wants it) [I: what these bits mean on an ICON2]. The administrator resets the chip (command 00 → status 00; then writes 16h = 80h, 02h = 10h). A client (`cd_server`, `cd_label`, `scsi_config`) makes it scan IDs 0–6, LUNs 0–7, with INQUIRY: select (06h) → 11h then 8Ah; 6 command bytes by programmed I/O (20h, polling aux bit 0, writing reg 19h) → 19h; data in by DMA (01h bit 7 set, count 64h, transfer info 20h) → 1Bh with the count left in 12h–14h; status and message by single-byte transfers (A0h) → 1Fh, then 20h; 03h → 85h (disconnect). Unused IDs time out (42h); the host itself is ID 7 ("UNISYS CA 4700 4PO" in `scsi_config`). `cd_server` then issues TEST UNIT READY and READ(6) of 2048-byte blocks, and `cd_label` reads an ISO 9660 volume label.

### 10.5 machine_test 2.01 [C]

- `+t`/`+c` use fn 13h, `+b` fn 62h, `+k` fn 60h (handler table IP 0x64C).
- Sysblock +5Eh: bits 0–2 and 3–5 are the **floppy types** (`+F1`, `+F2`), not base machine and keyboard; bits 6–7 and 8–9 are the hard disks (1 = ST-506, **2 = SCSI**; `+S1`, `+S2`); bit 10 = 8087.

### 10.6 Still open

CX at handoff; the cfg words (20h / 40h / FEh); the full 0060:00E0 packet; ROM fn 12h and 3Dh on an ICON2; whether any program reads `[T−4]` through `[T+n]`; F030/F040 bit names on the I/O card; what NVRAM w0 bits 12–15 and w1 bit 0 mean on an ICON2; whether ICON2 SCSI disks were ever mounted.

## 11. What `icon2_emul` shows: display, keyboard, trackball (plan task B1)

Source: `/sys/icon2_emul` (4.10.01; 5.00.02 has the same logic, port table at data 0xE6A), the ICON3's task that runs an ICON2 kernel in V86 mode. **The ICON3 is a 386 with a Paradise/WD VGA and an 8042 keyboard controller**; `icon2_emul` programs the VGA with one register set per ICON2 mode and maps the ICON2 frame-buffer pages straight onto VGA memory, so its tables describe the ICON2 layout directly. Offsets are into its 4.10 code/data ("ie") or the expanded `icon2_ws_boot` ("img").

**Port table [C]** (ie data 0xE2C–0x10B4, 12-byte entries: port, shadow, in8, in16, out8, out16). Unlisted ports read FFh and ignore writes. Plain shadows: F702, F706, F70A, F710–F71E, F720, F722, F7EC. F7FC is not listed (reads FFh), so the kernel runs both int 5Dh and int 61h on every INT1.

**F700 [C]** (handler ie 0x2390): bits 0–2 = mode, **bit 5 = video enable** (0 blanks to black). Modes 3, 6, 7 are not emulated. Reads return the shadow (initially E0h); bit 7's meaning is still unknown.

**F708 [C]:** the frame buffer starts at (F708 + 2) · 16; the 16 bytes at F708:0000 are **16 palette words**, word *i* = the colour of pixel value *i*, format **`0xBGR0`** (bits 4–7 red, 8–11 green, 12–15 blue; ×4 for a 6-bit DAC). `icon_emul` writes the ICON's F900–F906 to words 0–3 (swapping F902/F906 in 1 bpp).

| F700 & 7 | Mode | Bytes/line | Size |
|---|---|---|---|
| 0 | 640×240×1 | 80 | 4B00h |
| 1 | 640×240×2 | 160 | 9600h |
| 2 | 640×240×4 | 320 | 12C00h |
| 4 | 320×240×2 | 80 | 4B00h |
| 5 | 320×240×4 | 160 | 9600h |

All modes are **packed and linear**: lines top-down and contiguous (no interleave), each scanned twice for 480 lines [C]. **Pixel order [I, strong]:** least significant bits leftmost (1 bpp: pixel x = bit x & 7; 2 bpp: leftmost pixel = bits 1:0; 4 bpp: low nibble = left), from the bit-reversing attribute palettes and `icon_emul` showing ICON frame buffers (LSB left) as they are. `icon_emul` uses mode 0 for the ICON's 1 bpp and **mode 4 for its 2 bpp**.

**F702, F706, F704, F720–F728 are the I/O-trap NMI, not video [C]:** F702 bit 1 enables the trap NMI, F706 = 3 at start and 2 to acknowledge, F704 bit 1 = trap pending, F720 = trap control (C002h on), F722 = FFFFh re-arm, F724 = trapped port, F726 bit 6 = direction, F728 = data. F70A and F710–F71E: no behaviour known.

**Keyboard [C]:** F7F0 writes: 80h reset, then 08h, 0Ch, 0Eh (0Eh = normal interrupt-driven receive, restored after each command); to send, F7F2 = 0, F7F0 = 07h, F7F2 = byte. F7F0 reads: bit 4 = byte ready, bit 5 = parity error (the kernel answers FEh), bit 0 = error. F7F4 is written 80h at init. Each command byte is answered FAh (ACK) or FEh (resend). Commands used: ED + LEDs (bit 0 Scroll, 1 Num, 2 Caps) and F0 04/05/01 (keyboard modes 1/2/3). **The byte stream: make = key number 00–76h, break = F0h + key number**; typematic repeats are filtered per key. The key map (5.00 img 0x220EB; normal, shift, ctrl, alt sub-tables of 77h entries) is in the B1 report: for example 02–0D = `1234567890-=`, 10–1B = `qwertyuiop[]`, 1C = `\`, 1E–28 = `asdfghjkl;'`, 29 = CR, 2B–34 = `zxcvbnm,./`, 38 = space, 39 = Caps Lock, 44 = Esc, 4A–53 = F1–F10, 57 = Num Lock, 5A–68 = keypad; 1D Ctrl, 2A/35 Shift, 37 Alt.

**Trackball [C]:** 3-byte packets `Fn a b`: F1 = +a +b, F2 = +a −b, F3 = −a −b, F4 = −a +b; a is added to sysblock +82h and b to +80h (which is X is unknown); no scaling. The buttons are keys **49h (left ACTION, code FBh) and 56h (right, FDh)**, released with F0; 54h and 55h are the two unlabelled keys (F1h, F3h), 43h is HELP. icon-emu pairs the ICON's keys with the ICON2's by the codes the two 5.00 kernels give them (`icon2::from_icon_key`).

**F7E0 [C]:** bit 4 = speaker; bit 0 = DMA sample enable (`icon2_emul` plays the 80186 DMA0 buffer through PC DMA when it is set); the sample format is unknown.

**F700 bit 7 [C use, I meaning]** must read 1 for 640 x 240 x 4: `ui_mgr`'s `GL_start_graphics` (code 0xFB40) and `misl.icon3r` refuse that mode without it, and `icon2_emul` keeps it set. Probably "enough video memory for mode 2". The emulator always reads it as 1.

**int 5Ch display functions [C, from 5.00 misl.icon3r 06EF-07CC]**: 0Fh (bpp, width, height, seg) sets the mode (height must be F0h; 640: bpp 1/2/4 = mode 0/1/2; 320: bpp 2/4 = mode 4/5; F700 = (F700 & F8h) | mode) and fills sysblock +66h width, +6Ah bpp, +64h bytes per line, +68h height; a non-zero seg moves the palette header to seg-2 and sets +62h. 16h-1Ah read +6Ah, +64h, +66h, +68h, +62h. 0Eh (i, r, g, b) sets palette word i from (arg & 7800h) into bits 4-7, 8-11, 12-15; 11h reverses it; 10h (i) = bit 1 of word i. 46h stores sysblock +72h and +74h through its two pointer arguments. The replacement ROM implements these for the ICON2.

**ROM keyboard tables for release 4.10 [C, ws2_high_boot dev admin, DS base img 0x17E00].** `[F000:T−4]` is a 16-bit offset in segment F000 to 14 contiguous tables whose sizes the kernel holds itself (DS:25BF: 18h, 6Ah × 5, D0h, 68h, 6Ah × 5; P13 is used only below key 6Ah). P0 = 6 special-key entries `{key, type, mask, action}` (type 1: on make with `(mods & 0Bh) == mask`; type 2: always; action 2 = Alt, 0 = interrupt, 1 = compose, others sent as a character). P1 = per-key flags (08h repeat, 04h Caps Lock shifts, 02h Num Lock shifts, 10h/20h/40h ctrl/shift/normal result extended, 80h/01h break codes). P2 = Alt / break, P3 normal, P4 shift, P5 ctrl, P6 compose pairs (68h × 2), P7 their results, P8 break codes, P9–P13 the tables of the other tty modes; one byte per key number, FFh = nothing. Shift (2Ah/35h), Ctrl (1Dh), Caps Lock (39h) and Num Lock (57h) are handled in the kernel; Shift+Ctrl+Alt+68h jumps through `[T−4Eh]`. icon-emu's ROM carries tables built from its own key map (`icon2::keyboard_tables`).

**Console colours come from NVRAM words 15 and 16 [C, icon2_ws_boot img 0x91E9-0x92A8].** The 5.00 kernel reads w10 low byte → sysblock +6Eh, w6 low byte → +6Fh, **w15 → +9Ah (background) and w16 → +9Ch (text)**, as palette words (`0xBGR0`), and writes them to the header; when the NVRAM can't be read, or the two are equal, it uses **F000h (blue) and FFF0h (white)**, which confirms the `0xBGR0` order. So the ICON2's NVRAM has more than the ICON's 16 words. icon-emu's ROM keeps 32, with w15 = B000h (the ICON's dark blue) and w16 = FFF0h.

## 12. ICON-LOOK users and the trackball under release 5.00 (plan B10, B6)

All of this is read from the 5.00.02 programs' code (offsets are into their code or data segments); nothing below was guessed from behaviour alone.

**Who gets ICON-LOOK [C].** `/cmds/login` (code 0xA1C–0xA7D) runs `/icon_look/cmds/_ilStart NAME` instead of the user's entry program when byte **+2Dh** of the user record is non-zero. `_ilStart` (0x119–0x15A, 0x3CC–0x40A) accepts 1, 2 and 4 and sets `U_TYPE` to `S`, `T` or `A`; anything else is "Not an ICON-LOOK user". `_uiLogin` (0x1BE1) and `_ilStart` (0x26E, table at data 190h) then start `/icon_look/cmds/site_admin` for `A`, `/icon_look/cmds/class_admin` for `S` and `T`, and the desktop otherwise. A student with no class enrolment gets the desktop and "The lists for this screen could not be loaded".

**User record (user_dbase.dat, 17Eh bytes) [C].** +0 u32 user number; +4 group, +5 member; +6 login name; +17h name as shown (20 bytes); +2Ch, +2Dh ICON-LOOK type; +2Eh cluster (`[1]1`); +39h encrypted password (20 bytes; `/util/new_user` 0x4009: rotate/XOR with a 20-byte table, swap with a 10-byte table, chained XOR; reproduces root's stored `superuser`); +63h home directory; +B4h entry program (`!/icon_look/cmds/_ilStart NAME` for ICON-LOOK users, as `maintain_users` 0x22DE writes it); +17Dh 1. `/util/new_user` and `update_wf_user` (Watfile import, `+a`/`+m`/`+d`, one option at a time) never set +2Dh for an existing user, and both refuse a cluster that the hardware database doesn't list as a fileserver (record byte 0 = node, byte 2 = 1; new_user 0x80D, update_wf_user 0xF8C).

**The database files [C].** `.dat`: u32 first free record (1-based; free records chain through their first u32), u32 next record number, u16 record size, u16; then the records. `.kds`: the key descriptors, u16 key count at +6, u32 **next number at +0Ch** (the administrator gives it to a new user, tool or access record, times 16 to a new class, and adds 1 even when the insert fails, "Unique key already exists"; `set_next_number` in `scripts/icon_look_users.py`); an empty index is its header block alone, root 0 and height 0: given an empty leaf, the administrator stores the first record under a key of zeros; each key is (offset, count, type) segments, type 0 = bytes, 2 = u32 kept big-endian, 4 = a byte inverted (descending). User keys: a = user number; b = login name; c = ~type, +2Ch, name as shown, user number; d = group, member. Hardware keys: a = bytes 0–2, b = byte 2, bytes 0–1; c = the 16-byte name at +3. `.ky?`: a 512-byte header (root block, key length, entries per block, free block, block count, height at +16h), then 512-byte B-tree blocks: count at +0Eh, first child at +10h, entries of key, 00, u32 record number. `scripts/icon_look_users.py` rebuilds all four user indexes byte for byte from the records. Changing a keyed byte without rebuilding (for example +2Dh, part of key c) makes the login fail with "Incorrect user id or password".

**Bigger indexes [I, from the files dbase_admin wrote, and booting ours].** When one 512-byte block is not enough, a `.ky?` file is a B-tree: each block starts u16 level (0 = leaf), u32 parent block, u32 previous and u32 next block on its level, u16 entry count, and a u32 at +10h; entries (key, 00, u32) follow from +14h, (512 − 14h) / (key length + 5) to a block. In a leaf the u32 is a record number. In an interior block it is the child block to the entry's right, +10h is the leftmost child, and the entry's own record number is at +10h of that right child (0 in a leftmost leaf). Header +10h is 4 for a unique key and 0 for one with duplicates. Walking the trees on two schools' disks this way finds every record once, in key order; `scripts/icon_look_users.py` writes them as leaves under one root, and ICON-LOOK reads them.

**ICON-LOOK's menus [C, from the records; checked by booting].** In `/config/icon_look`: **TOOL_DBASE** (C9h bytes) one record per tool: +0 u32 id, +4 type, +5 program name (17), +16h title (36), +3Ah parameter, +82h flags, +84h–+87h settings, +89h description file, +9Ah bag file, +ABh folder (21), +C0h node (`[001]1`); the program is folder/name. **LOC_DBASE** (Fh): tool id, node. **CLASS_DBASE** (4Dh): u32 id, name (35), +28h the class folder's name, id + `$` (its folder is `/user/16$` for class 16), +39h node, +44h 1. **AXES_DBASE** (75h): which tools a class has: u32 id, class, tool id, +0Ch name, +1Dh title, +41h node, +4Ah parameter, +73h 2. **ENROL_DBASE** (9): class, user number, type (1 student, 2 teacher, 4 administrator). Toolboxes and commands (`/icon_look/tboxes`, `/icon_look/cmds`) come by user type and are in no class. Each home folder needs **STUDENT_SPACE** (the login name to 25 characters, the home folder to 100, RS) as `maintain_users` writes it: without it the desktop stops on "A system logic error has occured. The lists for this screen could not be loaded". The class folder holds DISPLAY_SPACE (the class name, the folder; same widths) and STUDENT_LIST (per member: name 25, home 35, group 5, member 15, RS). A tool starts on a double click.

**The trackball [C].** The kernel's packet handler (icon2_ws_boot img 0x1EB59, CS E512:82B9 at run time) takes `F1`–`F4` through a table at img 0x227CC: F1 = +a +b, F2 = +a −b, F3 = −a −b, F4 = −a +b. Normally it adds a to sysblock +82h and b to +80h, then sets the event for task slot **15h** (`mov byte [BF1Dh],15h`, AH = 4). Only while a program has taken raw input with `int 5Ah` (vector E512:826E; misl.icon3r fn 47h issues it, and only `/sys/xtm`, the PC terminal, calls 47h) does the kernel instead store a subscriber in word BF23h and raise `int 80h` with CX = a, DX = b. Slot 15h belongs to the trackball manager: release 5.00's `misl.icon3r` answers int 5Ch **2Eh** (start the trackball) by claiming it with `int 70h` fn 4, zeroing +80h/+82h and returning **15h**; **2Fh** reports the slot through `int 70h` fn 5; **32h** returns +82h and +80h through its two pointer arguments, in that order. `/sys/tball_mgr` calls 2Eh, waits on the slot's proxy (task 1500h, `int 70h` fn 1Eh, re-armed with fn 18h), reads the position with 32h and moves the pointer; `ui_mgr` starts it when the slot is empty (0x92FC). With icon-emu's ROM doing 2Eh, 2Fh and 32h the same way, the ICON-LOOK pointer moves: **a is X (positive = right), b is Y (positive = up)**, measured on the login screen (a = +90 moved it about 41 pixels right, b = +90 about 31 lines up). The front ends' movement is scaled to keep up with the host's pointer (`Board::host_motion`). `tball_mgr` misses the event for a packet that arrives while it is still drawing, so the pointer stops short until the next packet (measured: three packets of 80 in 50 ms moved it 32 pixels, and one more count the other 65); icon-emu sends one empty packet 80 ms after movement ends.

## 13. The ICON2's NVRAM, as release 5.00 reads it (plan B5, B11)

Read from `/util/nv_config` 1.10 (5.00.02, its ICON2 branch at 0x636–0x6F1 and the report at 0x9AF–0xC02) and `misl.icon2`; icon-emu's model is `crates/icon-core/src/icon2nv.rs`. Checked by running nv_config on the emulated ICON2 with each card.

| Word / bits | Meaning | Source |
|---|---|---|
| w0 bits 12–15 | Expansion card: **0 = I/O card** (lists SCSI, serial, parallel ports), **1** = one serial port (the Video card [I]), **2 = Disk card** (serial 1 and 2, parallel, floppy port, hard disk port, hard disk). `/sys/scsi_admin` wants 0; machine_test's ICON2 test wants 2 | nv_config 0x663–0x692, scsi_admin 0x12B |
| w0 bit 0 | 1 = 512 KB, 0 = 1024 KB | 0x636 |
| w0 bit 1 | 0 = keyboard present | 0x64D |
| w0 bit 4 | 0 = numeric co-processor present | 0x658 |
| w1 | The card's ports, each **installed when clear**: bit 0 SCSI, 1 serial (1), 2 parallel, 5 serial 2, 6 floppy port, 7 hard disk port, 8 hard disk | 0x697–0x6EE |
| w1 bit 3 | Set: **no real-time clock**. misl.icon2's int 5Ch 4Ah/4Bh then answer FFFFh without reading a clock (0x67–0x77); nv_config doesn't show it | misl.icon2 |
| w2 bit 8 | 1 = workstation, 0 = fileserver: `misl.icon2` answers int 5Ch 4Dh with it (0x4D9); on the ICON it is w0 bit 2 | misl.icon2 |
| w10, w12, w13 | Node / boot server, boot type (the bundled ROM netboots with bits 0–4: 16 = `icon2_ws_boot`), monitor `(w13 >> 2) & 3`: 1 = Composite, 2 = Standard Analog | int 5Ch 34h/35h/33h/40h |
| w12 bits 8–11 | **Loaders disabled** (bit 0 network, 1 diskette, 2 hard disk), as int 5Ch 39h gives them to nv_config (0x129F), which lists diskette, fileserver, hard disk. The ICON keeps this nibble in w0 bits 12–15, the card on an ICON2; **where the real ICON2 ROM keeps it isn't known: w12 is icon-emu's choice** | nv_config |
| w15, w16 | Console background and text colours (§11) | kernel |

**Serial numbers [C].** int 5Ch 3Bh and 3Ch take a pointer to a long and store the number there (high word at +2), as every 5.00 misl does (misl.icon1 0x699: w1:w2 and w3:w4); nv_config reads the variable, not AX, and shows the ICON2's as a nine-digit number. On an ICON2, w1 holds the ports, so the real ROM must keep its hardware serial elsewhere. **icon-emu's ROM uses w17–w18** (a choice, not a finding) and still returns the number in DX:AX.

**In icon-emu.** Each ICON2 slot in the app and on the web page has its own 32-word NVRAM (64-byte image, words low byte first), edited in the NVRAM window. The card fitted at power-on is the one the NVRAM names. `icon-ci icon2 K on NODE io|video|disk` builds the NVRAM for that card. With the Disk card it netboots release 5.00 to the login (§14).

## 14. The Disk card (plan B4)

Read from the 5.00.02 kernel's Disk-card paths and `misl.icon2`, and checked by booting it; icon-emu models the parts below in `devices/fdc765.rs` and `devices/serial_rtc.rs`.

- **Floppy controller [C]**: a PC-style µPD765 at 3F2 (digital output), 3F4 (main status), 3F5 (data), 3F7. The kernel's probe sends Sense Interrupt Status (08h) and reads result bytes while the status says busy, so an absent controller (FFh) hangs it; then Specify (03h DF 0E: DMA mode) and Recalibrate drive 0. With no drive, the recalibrate ends in equipment check (ST0 70h). How the card does floppy DMA isn't known yet.
- **Hard disk [C]**: the kernel then reads 1F1 (AT error register) and 3F7; both FFh means no AT disk. `icon2_hd.auxi` drives an AT (WD1003/IDE) task file at 1F0–1F7 and 3F6 by programmed I/O (`rep insw`/`outsw`), sectors numbered from 1. It reads the ICON drive record from cylinder 0, head 0, sector "first" (requires +10h = 2 and +2Fh = 3), takes the geometry from +14h/+18h/+1Ch/+1Eh, writes 8 to 3F6 when +13h (heads) ≥ 8, and reads the partition table. Its interrupt is F042/F044 **bit 0** (INT3 → int 66h, handler returns 6); it waits with `int 70h` fn 6 on slot 6, which only blocks for the slot's owner, so in practice it polls BSY. Its handler inverts the top-left character cell as an activity light.
- **Floppy interrupt [C]**: F042/F044 **bit 1** (INT3 → int 54h; `icon2_fd.auxi`'s handler returns 7). FSYS owns slot 7 and blocks on it after resetting the controller, so without the interrupt a disk boot stops before mounting anything.
- **Serial ports and printer [C]**: PC UARTs at 3F8 and 2F8 (the kernel probes them with writes it reads back) and the PC printer port 378–37A. icon-emu leaves the UARTs absent.
- **INT3 [C]** (kernel CEEE:8F09 under 5.00): requests are F042 AND NOT F044, **active high**: bit 0 → int 66h, 1 → int 54h, 2 and 3 → int 5Eh (the serial ports), 4 → int 5Bh. The kernel unmasks bits 2–4 (F044 = E3h). None of these devices interrupts in icon-emu yet.
- **Serial real-time clock [C]**: F040 bit 2 = chip select (low), bit 1 = data to the clock, bit 0 = shift clock; data back on F042 bit 6. A command byte MSB first, taken on rising edges: register | 00h reads (8 bits back, one after each falling edge), register | A0h writes 8 more bits. Registers 20h–26h: seconds, minutes, hours (bit 7 = 12-hour mode, bit 5 = PM), weekday + 1, date, month, two-digit year, **BCD** (misl.icon2 0x31B–0x4B4; a disk-booted kernel shows 20 h stored as 14h as 2 pm). The chip isn't identified.
- **What hung the netboot**: with no clock (NVRAM w1 bit 3 set) the Disk card's `/sys/timer` asks the fileserver for the time over and over (thousands of 65-byte requests from 57 s), and `ui_mgr`'s first message to the fileserver over its virtual circuit never goes out, so the login never draws. With the clock present, the Disk card boots to the graphical login and ICON-LOOK, and `nv_config` lists its two serial ports, parallel, floppy and hard disk ports.
- **Booting from the hard disk [C for the kernel, our design for the ROM]**: boot type 20 is `icon2_dcio_boot` with `ws_icon2.cfg`, `misl.icon2`, `icon2_hd.auxi` and `icon2_fd.auxi`. A 5.00 kernel mounts its root from the hand-off: AX = node:node, CX = 0102h (hard disk, partition 1), 0060:00FD = 1; netbooted with AX = node:server it mounts nothing from the disk. icon-emu's ROM boots the AT disk the way the ICON ROM boots the WD1002: drive record in sector 0, loader at +2 (1-based block) for +4 sectors to 7000:0000, a near call to POP AX at its start, far call with DS = SS = 7000. `atload.asm` (MIT, lexload's parameter block) reads the kernel image and hands over. `icon-cli disk IMG icon2 OUT` installs it (sectors from 1, type 20). Made for node 1, with the NVRAM booting the hard disk only, the ICON2 runs standalone: no fileserver on the network, its own cluster, login, ICON-LOOK files, writes kept on its disk.
- **Not done**: the floppy's DMA path (no drive is attached), the UARTs and the printer port.

## 15. The I/O-trap unit and ICON programs (plan B14)

Release 5.00 runs the ICON's own programs (the OESS courseware, anything ICON-LOOK starts with the `+icon1` transform in its `/icon_look/if/PROGRAM` interface file) under `/sys/icon_emul`, which answers the ICON's I/O ports in software. It gets them through the ICON2's trap hardware; this is how its NMI handler (icon_emul 0x314) and its port handlers use it [C], and how icon-emu models it (`icon2::Board::trap`):

| Port | Use |
|---|---|
| F720 | Trapping on (C002h) or off (0) |
| F722 | Written FFFFh at the end of each NMI: clears the trapped accesses |
| F702 bit 1 | Lets a trapped access raise the NMI (vector 2), after the instruction |
| F704 | Read in the NMI: bit 1 = a trapped access is waiting (bit 0 set: not a trap, chain to the old handler) |
| F706 | Written 3 at start, 2 at the end of each NMI |
| F724 + 6k | Record k: port; +2 status (bit 7 valid, bit 6 an IN); +4 data. A byte at an odd port is on the high byte lane |

For an IN the handler writes the answer into the interrupted program's saved AX. icon_emul's table (0x2D2) handles the PPI (F981–F987: vertical sync, toggled on every read of F985 bit 7; the Microwire NVRAM and trackball counters; the display page; the speaker), the palette (F900–F906), the keyboard (F920) and the 80186 control block (FF20–FFFF, forwarded to port − 900h, the ICON2's PCB at F600) [C]. Which ports the hardware traps is inferred from that table: icon-emu traps F900–F9FF and FF00–FFFF while F720 is non-zero [I]. Before this the OESS programs stopped at "please wait...", waiting for F985 bit 7 to change, and their palettes were lost. icon_emul drives the counters from int 5Ch 30h (X) and 31h (Y), which the ROM now answers from sysblock +82h/+80h.

**When the NMI comes [I, strong].** Right after a trapped IN, but one instruction after a trapped write: the CPU hands a write to the bus and goes on. icon_emul depends on it. When a program reads a trackball counter chip bit by bit, icon_emul finishes the read for it (0x9A7): it looks for port F987h on the program's stack at the place it has once the C library's `out` has popped BP, the instruction after the OUT, then returns the whole count to the library's caller. With the NMI one instruction early the port is never there, icon_emul goes on bit by bit, and its bits come one clock late: the program gets each count shifted down by one, with the last read's final bit on top, and iPaint II's cross leapt from edge to edge. The delay also explains the queue of records: a second access can come before the NMI. It joins the queue and raises no other NMI (Ernie's Big Splash writes two CGA ports in a row).

**int 5Ch 30h and 31h count from 8000h in icon-emu's ROM.** icon_emul halves them as unsigned numbers (0x963, 0x985), so with a position counted from 0, as misl.icon3r returns it, each move across 0 is a step of 32767 counts for a program that reads the chips itself. What the ICON2's own ROM returned is not known. `/sys/gtask` uses them too; on an ICON it makes the same value from two free-running counters, so only differences can matter to it.

**int 5Ch 32h leaves Y in AX [C].** Besides storing X (+82h) and Y (+80h) through its two pointers, misl.icon3r's 32h returns with AX = Y, the last value it stored. The ICON programs' `/sys/win_mgr` (5.00, code 35ED–35F3) takes its new Y from that AX, not from the second pointer, so with AX = 0 the window manager's pointer moved only sideways on the ICON2 (Tour of the Universe; ICON-LOOK's tball_mgr reads the pointers and was not affected). icon-emu's ROM now leaves Y in AX.

## 16. QDOS on the ICON2: `/sys/xtm`, the PC

Release 5.00's `qdos` (the front end, `/cmds/qdos` 5.00) runs MS-DOS on an ICON2 by starting `/sys/xtm`, the "XT emulator", and `/cmds/qdos.bin`, which boots DOS from the `a=` pseudo-floppy and serves its BIOS calls (disk, keyboard, printer) from QNX. Before it starts them it stops what would compete for memory and the keyboard (`/util/icon_emul_stop`, `qnx_tty_stop`, `speech_stop`, `stop_dbase`), and it starts them again afterwards. xtm is loaded at 0070:0000 and makes the ICON2 look like a PC XT with a CGA, with the I/O-trap unit of §15 and a few board registers. Offsets below are xtm's code at run time (CS = 0070) [C unless marked].

**Trapping (xtm 0x352–0x3AA, NMI handler 0x141D).** xtm writes F722 = FFFFh, **F720 = 0102h**, F706 = 3 and sets F702 bit 1. It clears F720 bit 1 whenever it writes an interrupt vector itself (int 09h, 16h, 33h; 0x3DF, 0x484, 0x4DB, 0x15EB) and sets it again after, so **bit 1 turns trapping on** and bit 8 selects what xtm needs: the PC's ports, and memory writes to some interrupt vectors. Its handler reads up to **four records** (F724 + 6k, k < 4) and dispatches on the status word:

| Status bit | Meaning |
|---|---|
| 7 | the record is valid |
| 6 | an IN (the handler answers through the saved AX) |
| 5 | a **memory write**; the record's "port" is the address, and its low four status bits must be 0 (the address's bits 16–19, inferred) |
| 4 | a **byte** access (the 0024–0027 handler stores AL alone; at an odd address AH) |

Port table (0x13C9, port range and handler): 03F8–03FF COM1 (0x2754), 0061 PPI port B: speaker (0x150A), 03D4–03D5 CRTC: cursor (0x23AD), 03D8 CGA mode (0x161C), 03D9 colour select (0x18A4), 03DA status: toggles retrace bits 0 and 3 on every read (0x18DC), 0060 keyboard data (0x1B12), 0062 (0x1555), 0040–0043 PIT (0x2470), 0020 PIC (0x15B0). Memory table (0x1405): 0024–0027 (int 09h: DOS's keyboard handler, which xtm calls with each scan code), 0044–0047 (int 11h), 0030–0033 (int 0Ch: copied to int 5Fh at 017Ch), 0180–0188 (the kernel's sysblock pointer: put back from xtm's copy). At the end of each NMI it writes F706 = 2 and **F722 = 012Ah**.

icon-emu traps, while F720 bit 1 is set: with bits 14–15 the ICON's F9xx and FFxx (§15); with bit 8 ports 0000–03FFh (except the Disk card's own: 1F0–1F7, 2F8–2FF, 378–37A, 3F0–3F7) and memory writes to 0024–0027, 0030–0033, 0044–0047 and 0180–018F, which are made as well as recorded [I: the address decode]. Not the neighbouring vectors: xtm's int 0Ch handler writes 017Ch and its speaker code writes int 0Ah's vector (0028h) with trapping on, so on the real board those cannot trap.

**F722 [C use, I meaning].** A write clears the trapped records when bit 1 is set (icon_emul FFFFh, xtm 012Ah) and a "CGA written" flag when bit 7 is set (xtm writes 80h after each redraw). Reading it, bit 7 is that flag: xtm redraws the DOS screen only when it is set (0x193B, 0x1A92). icon-emu sets it on any write to B8000–BFFFF.

**The DOS screen.** On a write to 03D8 xtm sets the ICON2 mode through int 5Ch 0Fh (0x3E2F, which refuses 4 bpp unless F700 bit 7 reads 1): 40 × 25 text → 320 × 240 × 4, 80 × 25 text → 640 × 240 × 4, 320 × 200 graphics → **320 × 240 × 2** (mode 4), 640 × 200 → 640 × 240 × 1; DOS's picture fills the top 200 lines. It then redraws from its **int 5Dh** handler (0x190C, hooked at 0000:0174), at most every third frame: text from B800 with its own 8 × 8 font, comparing against a shadow copy and drawing only the changed cells; graphics by copying the CGA's two interleaved banks (B800:0000 even lines, B800:2000 odd) line by line into the frame buffer (0x1AA8–0x1AE5), **with F700 bit 3 set** during the copy. A CGA byte has its leftmost pixel in the high bits and the ICON2's in the low bits (§11), and xtm copies the bytes unchanged, so **F700 bit 3 makes the board store bytes written to the frame buffer with their bits reversed** [I, strong]. All eight bits, not just the order of the pixels: that swaps the two bits of each CGA pixel, so colours 1 and 2 change places, and xtm loads the palette to match [C, 0x17D1]: cyan (0Bh) in entry 2 and magenta (0Dh) in entry 1. Crosscountry Canada's flag is then magenta and white on a cyan sky, and Big Splash's Ernie is orange with a red nose. At the end of int 5Dh xtm writes F7FC.

**The frame interrupt.** int 5Dh comes from **INT1 with F7FC bit 2**: the INT1 handlers (the kernel's and xtm's 0x1C0D) read F7FC, call int 5Dh if bit 2 is set and take a keyboard byte if bit 0 or 1 is. The kernel's own int 5Dh is a bare IRET, and its handler never acknowledges bit 2, so reading F7FC must take it (or INT1 is edge-triggered) [I]. icon-emu raises it 60 times a second, clears it when F7FC is read or written, and reads bits 0–1 as "a keyboard byte is waiting"; before this F7FC was a plain latch, read back as whatever xtm had last written (80h), so xtm never saw a key and never redrew.

**The keyboard.** xtm sends the keyboard `ED 00` and **`F0 01`** through the kernel (0x430–0x466: message F5h to dev admin, repeated until it answers FAh) and `F0 04` when DOS ends. After `F0 01` the keyboard sends **PC XT scan codes** (make = code, break = code | 80h): xtm's port 60h handler returns F7F2 as it is (0x1B12), and its INT1 handler passes the byte to DOS's int 09h. F7F2 keeps its byte after it is read: the kernel reads it first, then xtm. icon-emu translates its ICON2 key numbers to scan codes in XT mode (`icon2::xt_scan_code`: the main keys, the arrows, Esc, F1–F10, Ctrl, Shift, Alt, Caps and Num Lock, and the trackball's buttons, below); the trackball's packets pass through.

**The machine type.** QDOS's MS-DOS boot disk (`MSDOS.pf`) runs `HRDTYP.EXE` from AUTOEXEC.BAT, and programs' `GO.BAT` files choose by its exit code. It reads the PC model byte at **F000:FFFE**: FFh is an ICON (then int 5Ch 3Eh bit 11 for 1 MB: exit 0 or 3), **FBh an ICON2 (exit 1)**, FCh a PW300 or ICON3 (by 0000:0170 bit 0: 4 or 2), anything else 255. icon-emu's ROM has FBh there. With FFh, Ernie's Big Splash's GO.BAT takes the 512K ICON branch, which does nothing, and goes straight back to QNX.

**Memory.** On the standalone ICON2 (Disk card, release 5.00, logged in as root) DOS's first memory block is at segment 3E70h and its memory ends at the frame buffer (A530h): CHKDSK says 675,840 bytes total and 400,416 free with the boot disk's FILES=40 and BUFFERS=20 (they take 15,344 bytes), 406,752 free with FILES=20 and BUFFERS=10.

**Pseudo hard disks.** A `.ph` is a FAT12 volume with its boot sector first, no partition table. The release's own (BigSplash.ph, work.ph) have the OEM name `IBM  2.0`, 4 or 2 sectors a track, 2 or 1 heads and **one hidden sector**; a volume made with 17 sectors, 4 heads and no hidden sectors mounts as C: but DOS finds its root folder empty [C by running]. `scripts/dos_disk.py` makes them with the release's layout.

**Sound (xtm 0x2470 PIT, 0x150A port 61h, 0x2602) [C; I where marked].** A PC makes sound with PIT channel 2 gated by port 61h bits 0–1, or by toggling bit 1 itself. xtm keeps both:
- Bit 1 alone (the program toggles the speaker): F7E0 |= 08h and F7E0 bit 4 toggles: **F7E0 bit 4 is the speaker**.
- Bits 0 and 1 (a tone from channel 2): xtm turns the PIT divisor *d* (port 42h) into a **sample stream**. It picks a 64-word square-wave table with 1, 2 or 4 cycles (data 0D62h for *d*/16 > FCh, 0DE2h above 71h, 0E62h above 38h; lower *d* is silence), writes **F7E4 = d/16, /32 or /64**, F7E2 = 0Fh and F7E6 = 2 × F7E4, points **DMA channel 0** at the table (control 77A7h: words, memory to I/O port **F7E8**, destination-synchronised, interrupt at the end) and sets **F7E0 bit 0**. Its int 0Ah handler (0x26F5, hooked at 0000:0028) re-arms the channel at each end of the table, so the tone plays until port 61h changes. The table words are ±4000h: **F7E8 is a signed DAC**. Writing F7E0 = 0 stops it.
- **The sound clock [C, release 5.00 `/sys/sound_admin` 0xC90–0xD9B and its constants].** Three dividers, each written as the divisor − 1: **F7E2** divides a **20 MHz** clock (19 gives 1 MHz), **F7E4** divides that into the sample rate (82 for its 12,000 a second), and **F7E6** sets the output filter, 200 kHz / cutoff (49 for 4 kHz; a third of the rate when a program sets its own). icon-emu raises DMA0's request at that rate while F7E0 bit 0 is set and plays each sample at the next tick; the filter is not modelled. Checked with the ICON's own `/sound_demos` (as `root` on an ICON2: `cd /sound_demos`, then `demo`): the 56 notes compared of `bach` are the ones in its score, and `all_tones` starts at C2 = 65.4 Hz. (xtm sets F7E2 = 15, so its tones come out about 4% sharp of a PC's.)
- **icon-emu does not play xtm's version of the PC speaker.** xtm goes no lower than 73 Hz, starts its table afresh at every new divisor, and copies the CGA picture with interrupts off (13 ms, at most every fifth frame), during which nothing refills the DMA. A real ICON2 very likely sounds like that: Crosscountry Canada's engine, a sweep from 18 to 48 Hz, becomes a 650 Hz whine, and its tunes have holes. While xtm's trapping is on, icon-emu plays what the program wrote to ports 42h, 43h and 61h (`icon2::PcSpeaker`).

**The DOS clock [C].** `qdos.bin` answers int 1Ah from QNX's time of day, in seconds × 182 / 10 (its 0x327F), so the tick count moves 18 at a time, once a second. int 1Ch comes from the kernel's 50 ms tick, 20 times a second. A DOS program that waits for int 1Ah to pass a time works, coarsely; one that waits for it to *equal* a time can wait for ever, on a real ICON2 too. Crosscountry Canada's music does (`scripts/crosscountry_music.py` patches it).

**The DOS mouse (xtm int 33h at 0x0A37) [C].** xtm is a Microsoft-compatible mouse driver (reset returns FFFFh and 2 buttons; 640 × 200, 8 and 16 mickeys per 8 pixels) unless QDOS is started with `-ms_mouse`, which passes it a flag that turns it off (xtm 0x0DA–0x0F9). In XT mode the keyboard still sends the **trackball's packets** (F1h–F4h, then the two counts, as in §12), mixed with the scan codes; xtm's INT1 handler passes bytes ≥ E1h and the packets' bytes to its own decoder (0x06DC: F1h = +X −Y … F4h = −X +Y in DOS's sense), not to DOS. The **buttons** come as scan codes: **58h (or 6Bh) is the left button, 57h (or 6Ah) the right** (make 0x0941/0x09BC, break with bit 7); without the mouse driver they type Enter. icon-emu sends the ICON2's button keys 56h and 49h as 58h and 57h in XT mode and passes the packets through. A DOS program calling int 33h sees the pointer move with the trackball and both buttons.

Checked in icon-emu (standalone ICON2, release 5.00): MS-DOS 3.20 boots (`ver`, `dir`, `chkdsk`), `qnx` goes back to QNX and the shell, Ernie's Big Splash (Children's Television Workshop, 1987; CGA 320 × 200) draws its scene, answers its keys and plays its tunes, Crosscountry Canada (Didatech, 1991) plays and saves games, and a DOS program reading int 33h follows the trackball and its buttons. Not looked at yet: COM1 (03F8–03FF, xtm 0x2754).
