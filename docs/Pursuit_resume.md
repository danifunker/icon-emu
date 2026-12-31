# Resume Prompt: Pursuit of Knowledge (1990)

You are continuing reverse-engineering of the 1990 ICON software title **Pursuit of Knowledge** from `/Users/dani/Documents/3_Special_Licensing`, with the goal of documenting its licensing/restrictions and adding host-side Python patchers/keygens under `/Users/dani/repos/icon-emu/scripts/`.

## Environment and working files

- Original disk images: `/Users/dani/Documents/3_Special_Licensing/`
- Extracted working copies of all six disks: `/tmp/lic/<disk-name>/`
- Session notes: `/Users/dani/repos/icon-emu/docs/special_licensing_notes.md`
- Pursuit of Knowledge extracted disk directory: `/tmp/lic/PURSUIT_OF_KNOWLEDGE_(ICON)/`
- Main compressed archive: `/tmp/lic/PURSUIT_OF_KNOWLEDGE_(ICON)/school_board/tando/pkv1/pkv1.lza` (580,742 bytes)
- Decompressor stub: `/tmp/lic/PURSUIT_OF_KNOWLEDGE_(ICON)/school_board/tandopkv1exec` (7,577 bytes)
- Disassembly of stub code segment: `/tmp/pkv1exec_seg0.asm`
- Extracted stub data segment: `/tmp/pkv1exec_seg1.bin` (47,412 bytes)
- Python LZW decompressor already written: `/tmp/decomp.py`
- Decompressed archive output: `/tmp/decomp.py` writes `/tmp/pkv1.arc` (1,059,950 bytes)

## What is known about Pursuit of Knowledge

- Disk inventory notes say the title explicitly shows **“EXPIRES_DEC-90”** on disk 2.
- The main program is stored inside `pkv1.lza`.
- `tandopkv1exec` is the decompressor stub. It reads the compressed archive and writes `pkv1.arc`.
- The stub’s decompression routine starts at code offset `0x34b`.
- Key routines/addresses in the stub:
  - Main decode loop: `0x3a4`
  - Bit reader: `0x4c3`
  - Tree builder: `0x63c`
  - Output-byte routine: `0x68f`
  - Queue pop routine: `0x6c1`
  - Queue storage: `0x7ea`
  - Input buffer pointer: `0x57a0`
  - Tree table: `0x57a2`
  - Variables: `[0xb7c0]`, `[0xb7c2]`, `[0xb7c4]`, `[0xb7c6]`, `[0xb7c8]`, `[0xb7ca]`, `[0xb7ce]`, `[0xb7d0]`, `[0xb7d1]`, `[0xb7d2]`
  - Initial state: `[0xb7ce] = 9`, `[0xb7c8] = 0x200`, `[0xb7c6] = 0x102`
- The decompression algorithm is LZW-style:
  - Initial code width is 9 bits.
  - Clear code is `0x100`.
  - End code is `0x101`.
  - Dictionary entries begin at code `0x102`.
  - Code width increases from 9 up to 13 bits as the dictionary grows.
  - Bitstream is read LSB-first from a little-endian 3-byte window.
  - The mask table at `0xb7d2` supplies masks for widths 9–13.
- `/tmp/decomp.py` implements this decoder and successfully produces `/tmp/pkv1.arc`.
- The decompressed archive begins with bytes:

```text
39 37 1e 6e 04 00 00 e4 20 50 00 e4 20 50 00 ...
```

- Archive format observations:
  - There appears to be a global header of `0x42` bytes before the first entry.
  - At offset `0x42` the first filename is `Gw_Tron`, terminated by `0x1e`.
  - Immediately after the filename is a 4-byte little-endian uncompressed length (`4594` for the first entry).
  - Entry data is RLE-compressed:
    - Escape byte is `0xe4`.
    - After `0xe4`, the next byte is the repeated value, and the following byte is the repeat count.
  - The first entry decodes to a QNX load file beginning with:

```text
01 80 87 0f c3 06 5b 02 00 00 e8 03 00 00 ...
```

  - After decoding the first entry, the next bytes are:

```text
6f 0b 52 65 67 69 73 74 65 72 5f 46 69 6c 65 1e ...
```

  - This may mean a 2-byte prefix precedes each entry name, or the RLE decode consumed two bytes too few. This alignment detail is unresolved.
  - Subsequent apparent names include `Register_File`, `XTF`, `bag`, `count`, `delete_files`, `group`, `grp_file`, `icons`, `messsstud0`, etc., but some names may be shifted due to the unresolved alignment issue.

## Current blocker / open question

The LZW decompression itself appears correct, but archive entry parsing is slightly misaligned after the first entry. Determine whether:

1. Each entry has a fixed 2-byte prefix before the filename, or
2. The RLE decoder should consume additional bytes at the end of the first entry, or
3. The archive header/entry structure uses another field layout.

## Immediate next steps

1. Resolve the archive entry alignment and extract all files from `/tmp/pkv1.arc` into a working directory.
2. Identify the main executable and any licence/keycode/expiry-check code in the extracted files.
3. Look specifically for the “EXPIRES_DEC-90” check and any fileserver-serial validation.
4. Implement the appropriate host-side Python patcher/keygen under `scripts/`.
5. Test against a copy of the disk image and, if useful, in the emulator.
6. Update `docs/special_licensing_notes.md` with the Pursuit of Knowledge findings and tool usage.

## Existing completed tools for reference

- `scripts/crosswords_keygen.py`
- `scripts/crosswords_patcher.py`
- `scripts/across_canada_patcher.py`
- `scripts/mindflight_keygen.py`
- `scripts/mindflight_patcher.py`
- `scripts/spectricon_license.py` — useful QNX load-file/volume parsing helpers.
