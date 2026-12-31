# Special Licensing investigation notes

Source disks: `/Users/danii/Documents/3_Special_Licensing` (actually `/Users/dani/Documents/3_Special_Licensing`)
Extracted working copies: `/tmp/lic/<disk-name>/`

## Overall plan

1. Inventory each disk and identify its licensing/restriction mechanism.
2. Reverse-engineer one title at a time (static disassembly of QNX 2 load files + emulator checks).
3. For each title, add a host-side Python patcher/keygen under `scripts/` and, where useful, a QNX-native tool under `icon/`.
4. Test each tool against a copy of the disk image and boot/run the app in the emulator.
5. Record findings and usage here.

## Inventory

| Year | Disk | Files | Initial observations |
|---|---|---|---|
| 1986 | FUNCTION_WORKSHOP ... DISK_1 | READ_ME, load_fn_work, locksmith, oess/fn_ws/* | `locksmith` (155 B) called by `load_fn_work`; checks exit status `#? == 0001` |
| 1986 | FUNCTION_WORKSHOP ... DISK_2 | READ_ME, load_fn_work, locksmith, oess/fn_ws/tutor/* | `locksmith` (155 B) present |
| 1989 | ACROSS_CANADA | READ_ME, LOAD, DELETE, MANAGER, school_board/ac/*, user_cmds/* | Launcher checks fileserver serial against two 32-bit values at DS:0xca/0xce |
| 1990 | CURRICULUM_CROSSWORDS_EXPIRES_DEC-90 | install/remove/update, schoolboard/tando/cwv3/* | Explicitly "expires Dec-90"; keycode tied to fileserver serial/date |
| 1990 | ENGLISH_1 ... DISK_1..5 | install guide, `.001`..`.005` archives | Check install/licence checks in installer/archives |
| 1990 | MINDFLIGHT_ADMIN_AND_UTILITIES_MAR_1990 | mindflight/*, install, mtipass | `mtipass` likely password/licence tool |
| 1990 | PURSUIT_OF_KNOWLEDGE_(ICON) | install/remove/charger, schoolboard/tando/pkv1/* | Explicitly "EXPIRES_DEC-90" on disk 2 |
| 1986 | CHOPPER_CANADA_AND_USA_BOXED | mindflight/cn/*, util/install, install/install2, chopper | Key file /config/keys, product id 16, 16-byte key; menu validates and decrypts |
| 1989 | METEO_PROD_NO_850101226 | school_board/meteo_en/*, user_cmds/METEO_ENG, MANAGER | No keycode/expiry check found; 20-test limit message only |

## Work log

- 2026-12-30: Extracted all disks with `rb-cli get`; started reverse engineering.
- 2026-12-30: Plan set; starting with Function Workshop (1986) `locksmith`.

### Function Workshop (1986)

- `load_fn_work` calls `2:/locksmith 2:/id_list` (disk 1) and `2:/locksmith 2:/id_list /oess/fn_ws/config/id` (disk 2), then checks `#? == 0001`.
- `locksmith` is a 155-byte QNX load file (code 0x87 bytes). Disassembly:
  - calls `INIT_USER` (int 72h fn 0x15)
  - tests bit 0x20 of byte `[DS:0x60]`; if set, exits with 0 (failure)
  - otherwise calls a tiny helper that calls `EXIT(1)` (int 72h fn 0x17)
- In the emulator, `2:/load_fn_work` printed `OK to proceed.` and proceeded to load. So the shipped `locksmith` already returns 1 on the emulated fileserver; no keygen needed unless the check is bypassed/patched for another server.
- `oess/fn_ws/config/id` contains `abcd ` + 0x1E (6 bytes); appears to be a data file, not a licence record.

### Next: Curriculum Crosswords 3.2 (1990)

- Program: `/school_board/tandwv3eeng` (16003 bytes).
- Validator at code offset `0x14DA` (file offset `0x14F4` in the load file).
- Keycode is 10 hex digits (5 bytes). It is parsed as five 2-hex-digit fields.
- The validator:
  1. Parses the 5 bytes.
  2. Calls `0x1A7F` on string `"98f1"` (at DS:0x5D2), producing three words; first word = `0x35`.
  3. Calls `0x1BD1` to unpack the 5 keycode bytes into four words `[w8,w7,w6,w5]`.
  4. Requires `w8 == 0x35`.
  5. Computes four decimal chunks from the fileserver serial: `w1 = serial % 1000`, `w2 = (serial/1000) % 100`, `w3 = (serial/100000) % 100`, `w4 = serial/10000000`.
  6. Calls `0x1DAD` to pack `[w1,w2,w3,w4,w5,w6,w7,w8]` into 5 bytes and compares to the keycode.
- Implemented pure-Python keygen: `scripts/crosswords_keygen.py`.
  - Example: serial `940910865` -> keycode `850822810B`.
  - Verified against the emulated validator for several serials (returns 0).
- Implemented patcher: `scripts/crosswords_patcher.py` patches code offset `0x14DA` to `31 C0 C3` (xor ax,ax; ret) in a file or disk image.

### Across Canada (1989)

- Launcher: `/user_cmds/across` and `/school_board/ac/across` (10674 bytes, identical).
- It checks the fileserver serial against two hard-coded 32-bit values at DS:0xCA and DS:0xCE:
  - `0x3220F354` = 841020244 (84-10-20-244)
  - `0x32161D5E` = 840310110 (84-03-10-110)
- Code offsets: comparisons at `0x1BF` (`jnz`) and `0x1C4` (`jnz`), then `jmp 0x25B` marks valid.
- Implemented patcher: `scripts/across_canada_patcher.py`
  - `--bypass` NOPs both JNZ checks (accept any serial).
  - `--serial N` replaces both allowed serial values with N.
  - Works on extracted file or disk image (patches both copies if present).

### Mindflight Admin and Utilities (1990)

- Programs: `/mindflight/formats` and `/mindflight/ws_formats` (the Diskette Format Program / Diskette Utilities Install Program).
- Both files contain the same keycode validator at code offset `0x624` (file offset `0x638` in the load file).
- Validator behaviour (same structure as Curriculum Crosswords):
  1. Copies the keycode string to a local buffer and parses it as five 2-hex-digit fields into five bytes.
  2. Calls `0xC46` with the string `"b4b0"`; it returns three constant words `[0x33, 0x58, 0x05]`. The first word (`0x33`) is the check value.
  3. Calls `0xDA6` to unpack the five keycode bytes into four words `[D1, D2, D3, D4]`. The routine adds `0x56` to D3.
  4. Requires `D1 == 0x33`.
  5. Splits the 32-bit fileserver serial into four decimal chunks:
     `w1 = serial % 1000`, `w2 = (serial/1000) % 100`,
     `w3 = (serial/100000) % 100`, `w4 = serial/10000000`.
  6. Calls `0xF8C` to pack `[D1, D2, D3-0x56, D4, w4, w3, w2, w1]` back into five bytes and compares them with the keycode bytes.
- The unpack and pack routines are affine over GF(2), so the keycode is found by solving a 40-bit linear system over GF(2).
- Implemented pure-Python keygen: `scripts/mindflight_keygen.py`.
  - Example: serial `940910865` -> keycode `858022810B` (also verified with the emulator validator; returns 0).
  - Verified for serials `940910865`, `841020244`, `840310110`, `123456789`, `707940910`, `999999999`.
- Implemented patcher: `scripts/mindflight_patcher.py` patches code offset `0x624` to `31 C0 C3` (xor ax,ax; ret) in both `/mindflight/formats` and `/mindflight/ws_formats`, either as extracted files or directly in a disk image.

### Next: Pursuit of Knowledge (1990)

### Pursuit of Knowledge (1990)

- Archive: `/tmp/lic/PURSUIT_OF_KNOWLEDGE_(ICON)/school_board/tando/pkv1/pkv1.lza`
  (580,742 bytes compressed; 1,059,127 bytes decompressed).
- The archive has **no global header**.  Each entry is:
  - filename terminated by `0x1E`
  - 4-byte little-endian uncompressed length
  - RLE-compressed data
- RLE format: `0xE4` is the escape byte, followed by the repeated value byte and
  a **one-byte** repeat count.  The value is written `count` times.  All other
  bytes are literal.  (The earlier misalignment came from treating the count as
  a 16-bit value; the first entry `97` is 14 groups of `E4 20 50 00`, i.e.
  14 × 80 spaces + 14 literal NULs = 1134 bytes.)
- Implemented extractor: `scripts/pursuit_extract.py`.
  - `python3 scripts/pursuit_extract.py pkv1.lza OUTDIR`
  - Extracts all 490 files, preserving directory names.
- Installed main launcher: `/school_board/tandopkv1exec` (48,200 bytes; archive
  file `tando`).  It is a QNX 2 load file with overlay segment 8 loaded at
  `0x5CC9`.
- Licence/keycode code in segment 8:
  - `0x70A9`: licence-date file check.  Parses the hex string at `0x1CC6` to a
    16-bit value, formats it as binary (`%.16b`), permutes the 16 bits with the
    table at `DS:0x2234`, and parses it with `%8b%4b%4b` into
    `[0x1623]`, `[0x161F]`, `[0x1621]`.  Requires `[0x1623] == 'S'` and the
    encoded date to be later than the current date.  Returns 1 for valid,
    4 for invalid.
  - `0x6CA0`: keycode validator.  Calls `0x6DC7` to decode the keycode, sets
    `[0x1624] = 9`, calls `0x6ED9` to re-encode it, and compares the result with
    the input keycode.  If equal, it checks the decoded expiry month/day
    (`[0x1628]`/`[0x162A]`) against the current date (`[0x162C]`/`[0x162E]`).
    It then checks the current date against the lower bound `9/1`
    (`[0x1CEF] = 9`, `[0x1CF1] = 1`).  Return values: 1 valid, 3 bad keycode,
    5 expired, 6 too early, 7 other error.
  - `0x6DC7`: decode keycode.  Parses `%4x%4x%4x%2x` into four words, formats
    them as a 56-bit binary string (`%.16b%.16b%.16b%.8b`), rotates right by
    `rot = ([0x1624] + serial % 1000) % 55`, applies the inverse permutation
    `output[PERM[i]] = input[i]`, then parses
    `%8b%8b%4b%4b%2b%3b%4b%7b%16b` into the nine fields.
  - `0x6ED9`: encode keycode.  Builds the 56-bit string from:
    - `f24` (8 bits) = 9
    - `f26` (8 bits) = 0
    - expiry month (4 bits)
    - expiry day (4 bits)
    - serial chunk 4 mod 4 (2 bits)
    - serial chunk 3 mod 8 (3 bits)
    - serial chunk 2 mod 16 (4 bits)
    - serial chunk 1 mod 128 (7 bits)
    - `f30` (16 bits) = 0xFFFF
    It permutes `output[i] = input[PERM[i]]`, rotates left by
    `rot = (9 + serial % 1000) % 55`, and prints the result as lowercase
    `%4x%4x%4x%2x`.
  - Serial chunks are decimal: `chunk1 = serial % 1000`,
    `chunk2 = (serial / 1000) % 100`, `chunk3 = (serial / 100000) % 100`,
    `chunk4 = serial / 10000000`.
  - Permutation table at `DS:0x21C4` (56 bytes):
    `07 0f 13 17 19 1c 20 27 06 0e 12 16 05 0d 26 25 04 0c 03 0b 24 1b 1f 23
     02 0a 11 15 01 09 1e 22 00 08 10 14 18 1a 1d 21 33 28 2e 36 31 2a 35 2c
     29 37 30 2d 32 2b 2f 34`.
- Implemented pure-Python keycode generator: `scripts/pursuit_keycode.py`.
  - Example: serial `870712867` -> keycode `fce81421197fff` (lowercase, as the
    validator compares against lowercase hex).
  - `--decode CODE --serial N` prints the nine decoded fields.
  - The day field is 4 bits, so `--day` must be in 0–15.
- Implemented patcher: `scripts/pursuit_patcher.py`.
  - Patches segment 8 function `0x70A9` (file offset `0x866F`) and `0x6CA0`
    (file offset `0x8266`) to `B8 01 00 C3` (`mov ax, 1; ret`), making both
    licence checks always succeed.
  - Works on an extracted `tandopkv1exec` file or directly on a disk image.
  - Tested on a copy of the installed image; the image boots and the launcher
    starts.

### English 1 (1990)

- Installed under `/p.ep/`.  Main programs are in `/p.ep/l.bin/`:
  `e1` (6340 bytes), `e1_parser` (37026 bytes), `ll_task` (28884 bytes),
  `inst_perm` (8622 bytes), `dump_perm` (7978 bytes), `key_scanner`
  (4814 bytes), `new_e1_user` (3752 bytes), `reset_perms` (1913 bytes),
  `start_e1_lex` (1461 bytes), `timeout` (1441 bytes).
- Licence/permission record: `/p.ep/l.config/screen/layout`, 18 bytes
  (nine little-endian 16-bit words):
  - `w0` release date
  - `w1` activate date
  - `w2` deactivate date (expiry)
  - `w3` install date
  - `w4` last-used date (updated on each run)
  - `w5` code1
  - `w6` code2
  - `w7` serial low word
  - `w8` serial high word
- Date encoding: `((year - 80) << 12) | (month << 8) | (day << 1)`.
  The date string format used by the installer is `%2d%2d%2d`, e.g.
  `891130` for 1989-11-30.
- The record is stored obfuscated.  The read/write helper at `0x7AA` in
  `inst_perm` (and the matching routine in `ll_task`) first swaps the low
  nibble of byte `i` with the high nibble of byte `17-i` for `i = 0..8`,
  then XORs bytes `0..8` with `0xA5` and bytes `9..17` with `0x5A`.
  The same transform is its own inverse, so applying it to the file
  yields the plaintext record.
- Validator in `ll_task` at code offset `0x439D` (file offset `0x456E`):
  - Reads the layout record and checks the date ordering:
    `w4 <= current`, `w1 <= current`, `w2 >= current`, `w3 <= current`,
    `w3 <= w2`, `w3 >= w0`, `w1 >= w0`, `w2 >= w0`.
  - Computes `checksum = f3d0(w0) ^ f449(w1) ^ f3d0(w2) ^ f449(w3)
    ^ f3d0(w7) ^ f449(w8)`.
    `f3d0` (code offset `0x3D0`) and `f449` (code offset `0x449`) are
    16-bit bit-mixing routines that return a 32-bit value.
  - Computes `value = (w5 << 16) | w6` (code1/code2) and requires
    `checksum ^ value` to be non-zero; the low three bits of that XOR
    are the permission flags (`e=1`, `d=2`, `t=4`).
  - The installer `inst_perm` takes `code1 code2 expiry_date flags` and
    writes the record with `w2 = expiry_date`, `w3 = w4 = current date`,
    `w5 = code1`, `w6 = code2`, `w7/w8 = fileserver serial`.
- Serial packing (from the display routine at `0x2A4` in `inst_perm`):
  the serial string is `PPP-YYMMDD-SSS` (prefix, date, sequence).  The
  two words are:
  - `w7 = ((YY & 0xF) << 12) | ((PPP // 100) << 8) | ((YY - 0x50) << 4) | MM`
  - `w8 = (DD << 10) | (SSS & 0x3FF)`
  Example: `707-940910-865` -> `w7 = 0x77E9`, `w8 = 0x2B61`.
- Implemented pure-Python keycode generator: `scripts/english1_keycode.py`.
  - Example: `python3 scripts/english1_keycode.py --serial 707-940910-865 \
      --deactivate 951130 --flags t --verify`
  - Outputs `code1` and `code2` (and the combined keycode).
- Implemented patcher: `scripts/english1_patcher.py`.
  - Patches the validator entry at code offset `0x439D` to
    `B8 FF FF C3` (`mov ax, 0xFFFF; ret`), making the check always succeed.
  - Works on an extracted `ll_task` file or directly on a disk image
    (`--image disk.img`, default path `/p.ep/l.bin/ll_task`).

### Chopper Canada and U.S.A. (1986)

- Disk layout: `install` (shell script), `install2` (shell script),
  `util/install` (6686-byte QNX load file), `util/flush_stdin`,
  `chopper` (shell script), and `mindflight/cn/*` (program data).
- `install` copies the `mindflight` tree to `/mindflight` and then runs
  `install2 #1`.  `install2` runs
  `2:/util/install 2:/mindflight/cn/menu 1:/mindflight/cn/menu 16 #1 +r`.
  The arguments are: source menu file, destination menu file, product id
  (16), serial number, and `+r` (replace).
- `util/install` is a generic Mindflight product installer.  It reads the
  64-byte product record from the source file, prompts for the 16-byte key
  (16 two-digit hex numbers), writes the record to `/config/keys`, and
  updates the destination file.  The record layout is:
  - `+0x00` word: product id (16)
  - `+0x02` string: product name (`chopper_can_usa`)
  - `+0x13` word: min node id (16)
  - `+0x15` word: max node id (255)
  - `+0x17` word: stub number (5)
  - `+0x19` word: stub data size (0x2010 = 8208)
  - `+0x1b` word: date (encoded as `((year-80)<<12)|(month<<8)|(day<<1)`)
  - `+0x1d` word: time (seconds since midnight)
  - `+0x1f` string: serial number string (e.g. `940910865`)
  - `+0x2f` 16 bytes: key
- The shipped template record at DS:0x252 in `/mindflight/cn/menu`
  contains the key `67 ab ca 20 75 47 f3 bd d8 93 81 af d5 56 ff 23`
  (verify against the file; the validator uses the key from `/config/keys`).
- The menu program validates the record in its loader routine at code
  offset `0x534D`.  It opens `/config/keys`, reads the 64-byte record,
  checks the product id, name, min/max node, stub fields, date/time and
  serial string, then calls `0x5C10` with the key and serial string to
  build the decryption schedule and calls `0x5571` to load the program.
- Implemented patcher: `scripts/chopper_patcher.py`.
  - It makes the 13 comparison branches in the validator always continue,
    so any key record is accepted while the normal load/decrypt path still
    runs.
  - Works on an extracted `menu` file or directly on a disk image
    (`--image disk.img`, default path `/mindflight/cn/menu`).
  - Example:
    ```sh
    python3 scripts/chopper_patcher.py --image CHOPPER_CANADA_AND_USA_BOXED.img
    python3 scripts/chopper_patcher.py --file menu
    ```

### METEO (1989)

- Disk layout: `MANAGER` (9524-byte loader menu), `LOAD`, `DELETE`,
  `READ_ME`, and `school_board/meteo_en/*` (program data, including
  `exec_meteo` 85538 bytes, `MET_E` 14264 bytes, `pi` 13706 bytes).
- `LOAD` creates `/user_cmds/cfo/meteo_en` and copies the files from the
  diskette; `DELETE` removes them.  `MANAGER` is the interactive
  install/run menu.
- No keycode, serial-number or expiry check was found in `exec_meteo`,
  `MET_E`, `pi`, or `MANAGER`: there is no `/config/keys` reference and no
  "serial"/"licence" strings.  The only restriction-like message is
  `20 TESTS.  AN UPDATE IS NECESSARY.` in `exec_meteo`, which appears to be
  an internal test counter rather than a licence check.  No patcher is
  required for METEO.

## Keygen usage

All keygens are pure Python 3 scripts under `scripts/` and accept the
fileserver serial either as a decimal integer, a hex value, or the full
`PPP-YYMMDD-SSS` form (e.g. `707-940910-865`).

### Curriculum Crosswords 3.2

```sh
python3 scripts/crosswords_keygen.py 940910865
python3 scripts/crosswords_keygen.py 707-940910-865
python3 scripts/crosswords_keygen.py --hex 0x38152911   # if serial is hex
```

Outputs a 10-hex-digit keycode (uppercase).  Example:
`940910865` -> `850822810B`.

### Mindflight Admin and Utilities

```sh
python3 scripts/mindflight_keygen.py 940910865
python3 scripts/mindflight_keygen.py 707-940910-865
python3 scripts/mindflight_keygen.py --hex 0x38152911
```

Outputs a 10-hex-digit keycode (uppercase).  Example:
`940910865` -> `858022810B`.

### Pursuit of Knowledge

```sh
python3 scripts/pursuit_keycode.py 870712867
python3 scripts/pursuit_keycode.py 707-940910-865 --month 12 --day 1
python3 scripts/pursuit_keycode.py --decode 123456789ABCDE --serial 870712867
```

Outputs a 14-hex-digit keycode (lowercase).  Example:
`870712867` -> `fce81421197fff`.
The expiry day field is 4 bits, so `--day` must be in 0..15.

### Spectricon 2.11A

```sh
python3 scripts/spectricon_keygen.py --first 113550 --last 113550 \
    --serial 940910865 --out record.bin
python3 scripts/spectricon_license.py info --image DISK.img
python3 scripts/spectricon_license.py patch --image DISK.img --serial 940910865
```

`spectricon_keygen.py` is a wrapper around `spectricon_license.py keygen`
and writes the 0x117-byte licence record.

### English 1

```sh
python3 scripts/english1_keycode.py --serial 707-940910-865 \
    --deactivate 951130 --flags t --verify
python3 scripts/english1_keycode.py --serial 940910865 \
    --release 891130 --activate 891130 --install 891130 \
    --deactivate 951130 --flags edt
```

Outputs `code1` and `code2` (four hex digits each).  `--flags` is any
combination of `e` (English), `d` (dictionary) and `t` (thesaurus).
`--verify` runs the same date/checksum checks as the validator.
