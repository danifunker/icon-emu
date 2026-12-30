# Spectricon licence - comprehensive resume prompt

## Goal

Reverse-engineer the Spectron 2.11A copy protection on the school's ICON
hard disk, then build a **keygen** and a **patcher** that run **inside QNX**
(on the ICON itself), not on the host computer.

## Target

- Program: `/spectron/progs/CONTROL.EXE` (67,501 bytes).
- Licence record: embedded in the executable at **file offset `0x9FE7`**,
  length **`0x117` bytes**.
- Validator: code-segment offset **`0xAA22`** (file offset `0xAEE6`),
  called from `0xA93D`.
- Serial-number routine: code-segment offset **`0xC30D`** (file offset
  `0xC85C`).

## Record layout (little-endian)

| Offset | Size | Meaning |
|---|---|---|
| `+0x00` | 4 | magic `95 A6 6A 59` |
| `+0x04` | 26 | `"SPECTRICON 2.11A 10/14/93\0"` |
| `+0x1E` | 59 | zero padding |
| `+0x59` | 81 | base path `"[1]1:/spectron/\0"` |
| `+0xAA` | 91 | relative path `"progs/CONTROL.EXE\0"` |
| `+0xFB` | 2 | demo flag (1 = demo expiry check enabled) |
| `+0xFD` | 4 | demo start time (32-bit) |
| `+0x101` | 4 | demo end time (32-bit) |
| `+0x105` | 4 | directory-entry fingerprint word 1 (first extent block) |
| `+0x109` | 4 | directory-entry fingerprint word 2 (last extent block) |
| `+0x10D` | 2 | optional user-count / licence-server check flag |
| `+0x10F` | 2 | argument passed to serial-number routine (node number) |
| `+0x111` | 4 | expected fileserver serial number |
| `+0x115` | 2 | checksum: signed 16-bit byte sum of bytes `0..0x114` |

Checksum algorithm:

```
sum = 0
for each byte b in rec[0 .. 0x114]:
    if b & 0x80: sum -= 256 - (b & 0xff)
    else:        sum += b
checksum = sum & 0xffff
```

## Validator algorithm (pseudo-code)

```
check_license(rec):
    cx = 0

    # 1. checksum
    if signed_byte_sum(rec[0 .. 0x114]) != rec[0x115]:
        cx |= 0x02                      # invalid checksum

    # 2. path present
    if rec[0xAA] == 0:
        cx |= 0x01                      # program not installed
    else:
        path = ""
        if rec[0xAA] != '/':
            path = rec[0x59]            # "[1]1:/spectron/"
        path += rec[0xAA]               # "progs/CONTROL.EXE"
        # => "[1]1:/spectron/progs/CONTROL.EXE"

        # 3. directory-entry fingerprint
        if read_dir_entry(path, buf) fails:
            cx |= 0x04                  # no access to run unit file
        else:
            if buf[1..8] != rec[0x105..0x10C]:
                cx |= 0x08              # no access to run unit file

    # 4. fileserver serial number
    serial = get_server_serial(rec[0x10F])   # node 1
    if serial != rec[0x111..0x114]:
        cx |= 0x10                      # mismatch in fileserver serial numbers

    # 5. demo expiry
    if rec[0xFB] == 1:
        now = get_time()
        if now < rec[0xFD..0x100]:
            cx |= 0x20                  # demo expired
        if now > rec[0x101..0x104]:
            cx |= 0x40                  # demo expired

    return cx
```

Caller error messages:

- `0x02` -> invalid checksum
- `0x01` -> program not installed
- `0x0C` (0x04|0x08) -> no access to run unit file
- `0x10` -> mismatch in fileserver serial numbers
- `0x60` -> "Your demonstration version has expired."
- otherwise -> program is corrupt

## Directory-entry fingerprint

The fingerprint is **bytes 1..8 of the file's 48-byte QNX directory entry**:
the file's first extent block (u32) and last extent block (u32).

On the original school disk the record expects:

```
first extent = 0x0001BB8E = 113,550
last  extent = 0x0001BB8E = 113,550
```

On the courseware image `disks/courseware-500-lexicon-2026-12-22.img` the
file is at block `0x4E6D`-`0x4EED` (20077-20205), so the record does not
match.  That mismatch is why a copied Spectron stops with "no access to run
unit file".

## Fileserver serial number

The serial routine at code offset `0xC30D` opens device 3 on the node
argument, then reads two 16-byte records with request byte `0xFC` and
subcommands 1 and 2.  It extracts:

- from the first record, word at `+1`:
  - year  = `((w1 & 0xF0) >> 4) + 80`
  - month = `w1 & 0x0F`
- from the second record, word at `+1`:
  - day       = `(w2 & 0x7C00) >> 10`
  - sequence  = `w2 & 0x03FF`

Then computes:

```
serial = year * 10,000,000
       + month * 100,000
       + day * 1,000
       + sequence
```

This matches the NVRAM serial packing
(`a<<28 | b<<24 | (year-80)<<20 | month<<16 | day<<10 | seq`), except
Spectron only checks the last 9 digits (year/month/day/sequence) and
ignores the leading a/b digits.

The record's expected value `0x38152911` = `940,910,865` decodes as:

```
year = 94, month = 9, day = 10, sequence = 865
```

## QNX 2 load-file format (needed for code-offset patching)

- 14-byte header:
  - `u8 01`
  - `u8 flags` (`0x80` = large model, multi-record)
  - `u16 code_size`
  - `u16 data_size` (incl. bss)
  - `u16 init_data_end`
  - `u16 0`
  - `u16 stack` (`0x3E8`)
  - `u16 0`
- Then records `02 <seg> <u16 offset> <u16 len> <bytes...>`.
  - Seg 0 = code, seg 1 = data, seg 8 = a second code segment.
  - A 4-byte `03 01 <u16>` record can come first.
- The data segment's first `0x80` bytes are the OS-filled prefix
  (`/lib/magic.h`).  `[DS:0x65]` = `My_nid` (inferred from use).

## QNX 2 C compiler / environment

- Compiler: Quantum C 3.00 (`/cmds/cc`, `cc1`, `cc2`, `cpp`, `asm`, `link`, `make`).
- Compile command: `cc file.c c=output`.
- Requires 1 MB RAM; with 512K RAM link fails with
  `LINK: Unable to allocate name memory (b= option)`.
- Headers in `/lib`: `stdio.h`, `fcntl.h`, `routines.h`, `fsys.h`,
  `magic.h`, `io.h`, etc.
- `fsys.h` defines `struct dir_entry`:
  `fstat`, `ffirst_xtnt`, `ext_ffirst_xtnt`, `flast_xtnt`,
  `ext_flast_xtnt`, `fnum_blks`, `ext_fnum_blks`, `fnum_xtnt`,
  `fowner`, `fgroup`, `fspare[6]`, `ftype`, `fgperms`, `fperms`,
  `fattr`, `fdate[2]`, `fname[17]`.
- `io.h` defines `struct iocb` (typedef `FILE`):
  `_link`, `_unchar`, `_dev_type`, `_cmd_stat`, `_arg[2]`, `_flags`,
  `_dev_no`, `_index`, `_length`, `_drive_number`, `_iocb_spare`,
  `_admin_tid`, `_buffer[0]`.
  Offsets: `_dev_type` at 3, `_dev_no` at 0xa, `_admin_tid` at 0x11.
- `routines.h` defines library function numbers:
  `OPEN=1`, `CLOSE=2`, `CALLOC=3`, `CFREE=4`, `GETC=5`, `PUTC=6`,
  `FLUSH=7`, `UNGETC=8`, `FPRINTF=9`, `FGET=10`, `FPUT=11`, `SEEK=12`,
  `REWIND=13`, `FORWARD=14`, `BREAKABLE=15`, `UNBREAKABLE=16`,
  `STRCMP=17`, `STRCPY=18`, `STRLEN=19`, `STRCAT=20`, `INIT_USER=21`,
  `ABORT=22`, `EXIT=23`, `STK_OVERFLOW=24`, `MALLOC=25`, `REALLOC=26`.
  Stubs in binaries are `mov ax,<num>; int 0x72; ret`.
- `get_dir_entry.o` disassembly:
  - checks `byte [arg1+3] == 0`; if not, calls abort with
    `"get_dir_entry: not a file"`.
  - sets msg byte `0x15`, copies `byte [arg1+0xa]` into msg+1.
  - pushes 2, `&msg`, `&msg`; if global >= 0xc reads word `[arg1+0x11]`
    else 2; calls send.
  - copies `0x30` bytes from local buffer to `arg2`.
  - returns `byte [bp-0x32]`.

## What we tested in the emulator

- `open(path, 0x2be)` returns fd=3 for `CONTROL.EXE`.
- `fdopen(fd, "r")` returns a `FILE *`.
- `get_dir_entry(fp, buf)` returns 0 and fills `buf` with the directory
  entry.  Example for `CTLCOPY.EXE`:

```
c0 3f 92 01 00 3f 92 01 00 00 00 00 00 01 00 ff ff 00 00 46 27 31 1c
00 01 01 17 36 ec 46 74 43 54 4c 43 4f 50 59 2e 45 58 45 00 00 00 00
00 00
```

  Fingerprint bytes 1..8 = `3f 92 01 00 3f 92 01 00` = `0x0001923f` both.

- `fopen(path, "r")` returns 0 (NULL) on `CONTROL.EXE` / `CTLCOPY.EXE`,
  but works on `/cmds/ls`.
- `read(fd, buf, 16)` on `CONTROL.EXE` returned 0 bytes, but works on text
  files and `/cmds/ls`.
- `lseek(fd, 0x9fe7L, 0)` returned -1 on `CONTROL.EXE`.

## Files already written

Host-side Python tools:

- `scripts/spectron_license.py` - shared implementation with `info`,
  `keygen`, `patch` subcommands; includes QNX 2 load-file parsing and
  volume parsing.
- `scripts/spectron_keygen.py` - wrapper for `keygen`.
- `scripts/spectron_patcher.py` - wrapper for `patch`.
- `docs/spectron_patch.txt` - detailed reverse-engineering notes.

QNX-native C tools (created, compiled successfully in the emulator):

- `icon/spectron/spectron_keygen.c`
- `icon/spectron/spectron_patcher.c`

Build on the ICON with Quantum C 3.00:

```
cc spectron_keygen.c c=spectron_keygen
cc spectron_patcher.c c=spectron_patcher
```

## Current state / open issue

The C tools compile and run.  `spectron_keygen` prints the record and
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
  --rom web/rom/icon1_rom_rel2.11_combined.bin \
  --hd disks/courseware-500-lexicon-2026-12-22.img --ram-kb 1024

icon-ci --socket /tmp/icon.sock power 0 off
icon-ci --socket /tmp/icon.sock put hd HOSTFILE /tmp/NAME --text --replace
icon-ci --socket /tmp/icon.sock power 0
icon-ci --socket /tmp/icon.sock login 0 root superuser
icon-ci --socket /tmp/icon.sock run --timeout 60 'cc /tmp/NAME.c c=/tmp/NAME'
```

Note: QNX 2 file names are limited to 16 characters, so use short names
such as `skeygen.c` and `spatcher.c`.

## Useful file offsets

- Licence record: file offset `0x9FE7`, size `0x117`.
- Validator function: code offset `0xAA22`, file offset `0xAEE6`.
- JNZ error patch: code offset `0xA95A`, file offset `0xAE1E`.
- Serial routine: code offset `0xC30D`, file offset `0xC85C`.
- `get_dir_entry` object: `/lib/get_dir_entry.o`.
- `get_dir_entry` takes `(FILE *fp, char *buf)` and fills 48 bytes.
- `open` flags used successfully: `0x2be`.
- `fdopen(fd, "r")` works; `fopen(path, "r")` fails on the binary.

## Known constants

- Magic: `95 A6 6A 59`
- Name: `"SPECTRICON 2.11A 10/14/93"`
- Base path: `"[1]1:/spectron/"`
- Relative path: `"progs/CONTROL.EXE"`
- Expected serial: `0x38152911` = `940,910,865`
- Expected fingerprint: `0x0001BB8E` (both first and last extent)
