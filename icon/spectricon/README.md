# Spectron 2.11A licence tools (QNX-native)

These are the QNX 2 C versions of the Spectron licence keygen and patcher.
They run **inside QNX on the ICON** (or in the icon-emu emulator), not on
the host computer.

## Files

- `spectron_keygen.c` — builds a Spectron 2.11A licence record for a file's
  directory-entry fingerprint and a fileserver serial number.
- `spectron_patcher.c` — patches an existing `CONTROL.EXE` licence record
  (fingerprint, serial, checksum) and optionally bypasses the validator.

## Build instructions (icon-emu)

### 1. Start the emulator server

From the repo root:

```sh
target/release/icon-cli serve \
  --socket /tmp/icon.sock \
  --rom web/rom/icon1_rom_rel2.11_combined.bin \
  --hd disks/courseware-500-lexicon-2026-12-22.img \
  --ram-kb 1024
```

Leave it running. The socket is `/tmp/icon.sock`.

### 2. Power on and log in

```sh
target/release/icon-ci --socket /tmp/icon.sock power 0
target/release/icon-ci --socket /tmp/icon.sock login 0 root superuser
```

### 3. Put the C sources onto the ICON disk

Power off first, then put:

```sh
target/release/icon-ci --socket /tmp/icon.sock power 0 off
target/release/icon-ci --socket /tmp/icon.sock put hd \
  icon/spectron/spectron_keygen.c /tmp/skeygen.c --text --replace
target/release/icon-ci --socket /tmp/icon.sock put hd \
  icon/spectron/spectron_patcher.c /tmp/spatcher.c --text --replace
target/release/icon-ci --socket /tmp/icon.sock power 0
target/release/icon-ci --socket /tmp/icon.sock login 0 root superuser
```

QNX 2 filenames are limited to **16 characters**, so use short names such
as `skeygen.c` and `spatcher.c`.

### 4. Compile on the ICON

```sh
target/release/icon-ci --socket /tmp/icon.sock run --timeout 120 \
  'cc /tmp/skeygen.c c=/tmp/skeygen'

target/release/icon-ci --socket /tmp/icon.sock run --timeout 120 \
  'cc /tmp/spatcher.c c=/tmp/spatcher'
```

### 5. Copy results back to the host

```sh
target/release/icon-ci --socket /tmp/icon.sock get hd \
  /tmp/CTLCOPY.EXE /tmp/CTLCOPY.EXE
```

### 6. Save the disk image

```sh
target/release/icon-ci --socket /tmp/icon.sock hd-save /tmp/courseware-patched.img
```

### Useful checks

```sh
target/release/icon-ci --socket /tmp/icon.sock status
target/release/icon-ci --socket /tmp/icon.sock transcript 0
```

## Usage instructions

### `spectron_keygen`

```
spectron_keygen [file] [serial] [outfile]
```

- `file` — path to the program whose directory entry is fingerprinted.
  Default: `/spectron/progs/CONTROL.EXE`.
- `serial` — expected fileserver serial number, decimal or `0x` hex.
  Default: `0`.
- `outfile` — if given, the 0x117-byte licence record is written there.
  If omitted, the record is printed as hex on stdout.

Examples:

```sh
/tmp/skeygen /spectron/progs/CONTROL.EXE 940910865
/tmp/skeygen /spectron/progs/CONTROL.EXE 940910865 /tmp/record.bin
```

The record layout is documented in `docs/spectron_resume.md` and
`docs/spectron_patch.txt`.

### `spectron_patcher`

```
spectron_patcher [file] [serial] [--bypass]
```

- `file` — path to `CONTROL.EXE`. Default: `/spectron/progs/CONTROL.EXE`.
- `serial` — expected fileserver serial number, decimal or `0x` hex.
  Default: `0`.
- `--bypass` — also patch the validator to return 0 and skip the optional
  user-count check.

Examples:

```sh
/tmp/spatcher /tmp/CTLCOPY.EXE 940910865
/tmp/spatcher /tmp/CTLCOPY.EXE 940910865 --bypass
```

The patcher updates the embedded licence record at file offset `0x9FE7`:
it reads the file's own directory entry with `get_dir_entry()`, writes the
current first/last extent block numbers into the record's fingerprint
fields, writes the supplied serial number, and recomputes the checksum.

With `--bypass`, it also patches:
- code offset `0xAA22` (file offset `0xAEE6`) to `31 C0 C3`
  (`xor ax, ax; ret`), making the validator always return 0.
- code offset `0xA95A` (file offset `0xAE1E`) to `EB 17`, skipping the
  optional user-count check.

## Known issue

The patcher currently uses `fopen(file, "r")` to read the whole binary,
which returns `NULL` on `CONTROL.EXE` / `CTLCOPY.EXE`.  `open(path, 0x2be)`
+ `fdopen(fd, "r")` works for `get_dir_entry()`, but plain `read()` on the
binary returned 0 bytes.  The next step is to fix binary file reading and
writing in `spectron_patcher.c`.
