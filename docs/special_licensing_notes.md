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
