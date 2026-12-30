# Spectricon licence - resume prompt

## Goal

Reverse-engineer the Spectricon 2.11A copy protection on the school's ICON
hard disk, then build a **keygen** and a **patcher** that run **inside QNX**
(on the ICON itself), not on the host computer.

## What is already known

The app is `/spectricon/progs/CONTROL.EXE` (67,501 bytes).  Its licence
record is embedded in the executable at **file offset `0x9FE7`** and is
**`0x117` bytes** long.

Record layout (little-endian):

| Offset | Size | Meaning |
|---|---|---|
| `+0x00` | 4 | magic `95 A6 6A 59` |
| `+0x04` | 26 | `"SPECTRICON 2.11A 10/14/93\0"` |
| `+0x1E` | 59 | zero padding |
| `+0x59` | 81 | base path `"[1]1:/spectricon/\0"` |
| `+0xAA` | 91 | relative path `"progs/CONTROL.EXE\0"` |
| `+0xFB` | 2 | demo flag (1 = demo expiry check) |
| `+0xFD` | 4 | demo start time |
| `+0x101` | 4 | demo end time |
| `+0x105` | 4 | directory-entry fingerprint word 1 (first extent block) |
| `+0x109` | 4 | directory-entry fingerprint word 2 (last extent block) |
| `+0x10D` | 2 | optional user-count / licence-server check flag |
| `+0x10F` | 2 | argument passed to serial-number routine (node number) |
| `+0x111` | 4 | expected fileserver serial number |
| `+0x115` | 2 | checksum: signed 16-bit byte sum of bytes `0..0x114` |

The validator is at **code-segment offset `0xAA22`** (file offset
`0xAEE6`), called from `0xA93D`.  It checks:

1. checksum (`0x02` = invalid checksum)
2. path present (`0x01` = program not installed)
3. directory-entry fingerprint (`0x04`/`0x08` = no access to run unit file)
4. fileserver serial number (`0x10` = mismatch)
5. demo expiry (`0x20`/`0x40`)

The fingerprint is **bytes 1..8 of the file's 48-byte QNX directory entry**
(first and last extent block numbers).  On the original school disk the
record expects `0x0001BB8E` for both.  On the courseware image the file is
at block `0x4E6D`-`0x4EED`, so the record does not match.

The serial-number routine is at **code-segment offset `0xC30D`** (file
offset `0xC85C`).  It opens device 3 on the node argument and reads two
16-byte records with request byte `0xFC` and subcommands 1 and 2.  It
extracts year = `((w1 & 0xF0) >> 4) + 80`, month = `w1 & 0x0F`,
day = `(w2 & 0x7C00) >> 10`, sequence = `w2 & 0x03FF`, then computes
`serial = year*10,000,000 + month*100,000 + day*1,000 + sequence`.
The record expects `0x38152911` = `940,910,865` (94-09-10-865).

## Files already written

Host-side Python tools:

- `scripts/spectricon_license.py` - shared implementation with `info`,
  `keygen`, `patch` subcommands; includes QNX 2 load-file parsing and
  volume parsing.
- `scripts/spectricon_keygen.py` - wrapper for `keygen`.
- `scripts/spectricon_patcher.py` - wrapper for `patch`.
- `docs/spectron_patch.txt` - detailed reverse-engineering notes.

QNX-native C tools (created, compiled successfully in the emulator):

- `icon/spectricon/spectricon_keygen.c`
- `icon/spectricon/spectricon_patcher.c`

Build on the ICON with Quantum C 3.00:

```
cc spectricon_keygen.c c=spectricon_keygen
cc spectricon_patcher.c c=spectricon_patcher
```

## Current state / open issue

The C tools compile and run.  `spectricon_keygen` prints the record and
correctly reads the fingerprint via `open()` + `fdopen()` + `get_dir_entry()`.

The patcher currently uses `fopen(file, "r")` to read the whole file, but
`fopen(..., "r")` fails on `CONTROL.EXE` / `CTLCOPY.EXE` (returns 0), while
`open(path, 0x2be)` + `fdopen(fd, "r")` works for `get_dir_entry()`.
Plain `read(fd, buf, n)` on the binary file also returned 0 bytes, while it
worked on a text file.  Need to find the correct way to read/write the
binary file in QNX 2 C (possibly `fget`, `fread` with `fopen` mode, or
low-level `open` flags; check `open` flags and file permissions).

## Next steps

1. Fix binary file reading/writing in `spectron_patcher.c`:
   - Try `open(file, 0x2be)` + `fdopen(fd, "r")` + `fread`, or
     `open(file, 0x2be)` + `read` after `lseek`; check why `read` returned 0.
   - Try `fopen(file, "r")` on a copy with different permissions.
   - Inspect `unix3.o` / `fread.o` / `fopen.o` disassembly if needed.
2. Test patcher on a copy of `CONTROL.EXE`:
   - Verify fingerprint bytes 1..8 are updated.
   - Verify serial number is updated.
   - Verify checksum is recomputed.
   - Verify `--bypass` patches code offsets `0xAA22` -> `31 C0 C3` and
     `0xA95A` -> `EB 17` at the correct file offsets.
3. Run the patched `CONTROL.EXE` in the emulator and confirm it starts.
4. Add build scripts similar to `icon/nvram/build.txt` and document usage.

## Useful emulator commands

```
icon-cli serve --socket /tmp/icon.sock \
  --rom web/rom/icon1_rom_rl2.11_combined.bin \
  --hd disks/courseware-500-lexicon-2026-12-22.img --ram-kb 1024

icon-ci --socket /tmp/icon.sock power 0 off
icon-ci --socket /tmp/icon.sock put hd HOSTFILE /tmp/NAME --text --replace
icon-ci --socket /tmp/icon.sock power 0
icon-ci --socket /tmp/icon.sock login 0 root superuser
icon-ci --socket /tmp/icon.sock run --timeout 60 'cc /tmp/NAME.c c=/tmp/NAME'
```

Note: QNX 2 file names are limited to 16 characters, so use short names
such as `skeygen.c` and `spatcher.c`.
