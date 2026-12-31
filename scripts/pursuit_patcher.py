#!/usr/bin/env python3
"""Pursuit of Knowledge (1990) licence-check patcher.

The main launcher is /school_board/tandopkv1exec (the archive file named
`tando`).  Its overlay segment 8 is loaded at 0x5CC9.  Two functions in
that segment enforce the licence:

  0x70A9  checks the licence-date file (the "EXPIRES_DEC-90" check)
  0x6CA0  validates the keycode against the fileserver serial and date

Replacing the first bytes of both functions with `mov ax, 1; ret`
(B8 01 00 C3) makes both checks always succeed.

Usage:
  python3 scripts/pursuit_patcher.py --file tandopkv1exec
  python3 scripts/pursuit_patcher.py --image DISK.img
"""

import argparse
import os
import struct
import sys

# Segment 8 is loaded at 0x5CC9.
SEG8 = 8
CODE_FUNC_DATE = 0x70A9
CODE_FUNC_KEYCODE = 0x6CA0
PATCH = bytes.fromhex("b80100c3")  # mov ax, 1 ; ret


def parse_load_file(data: bytes):
    """Return a list of (segment, offset, length, file_data_offset)."""
    if len(data) < 14:
        raise ValueError("not a QNX 2 load file")
    records = []
    off = 14
    while off < len(data):
        t = data[off]
        if t == 2:
            seg = data[off + 1]
            o, l = struct.unpack_from("<HH", data, off + 2)
            records.append((seg, o, l, off + 6))
            off += 6 + l
        elif t == 3:
            off += 4
        else:
            break
    return records


def map_load_offset(records, seg: int, off: int) -> int:
    for s, o, l, data_off in records:
        if s == seg and o <= off < o + l:
            return data_off + (off - o)
    raise ValueError(f"offset {off:#x} not in segment {seg}")


def _looks_like_qnx2(img: bytes, vo: int) -> bool:
    if vo < 0 or vo + 512 > len(img):
        return False
    b = img[vo:vo + 512]
    # Block 1 holds the root directory's entry at byte 68.
    status = b[68]
    first = struct.unpack_from("<I", b, 69)[0]
    return bool(status & 0x40) and 1 <= first < len(img) // 512


def find_volume_offset(img: bytes) -> int:
    """Find the QNX 2 volume offset, handling 4.10's 1-based partition starts."""
    if len(img) >= 512 and img[510:512] == b"\x55\xaa":
        for i in range(4):
            e = 0x1BE + 16 * i
            ptype = img[e + 4]
            start_lba = struct.unpack_from("<I", img, e + 8)[0]
            sectors = struct.unpack_from("<I", img, e + 12)[0]
            if ptype in (0x07, 0x08, 0x09) and sectors:
                for vo in (start_lba * 512, (start_lba - 1) * 512):
                    if _looks_like_qnx2(img, vo):
                        return vo
    if _looks_like_qnx2(img, 0):
        return 0
    raise ValueError("no QNX 2 volume found")


def read_chain(img: bytes, vo: int, first: int) -> bytes:
    out = bytearray()
    at = first
    seen = set()
    while at and at not in seen:
        seen.add(at)
        off = vo + (at - 1) * 512
        prev, next_, size, bound = struct.unpack_from("<IIII", img, off)
        raw = bytearray()
        for k in range(bound + 1):
            raw += img[off + k * 512:off + (k + 1) * 512]
        out += raw[16:16 + size]
        at = next_
    return bytes(out)


def write_chain(img: bytearray, vo: int, first: int, data: bytes):
    at = first
    pos = 0
    seen = set()
    while at and at not in seen:
        seen.add(at)
        off = vo + (at - 1) * 512
        prev, next_, size, bound = struct.unpack_from("<IIII", img, off)
        raw = bytearray()
        for k in range(bound + 1):
            raw += img[off + k * 512:off + (k + 1) * 512]
        chunk = data[pos:pos + size]
        if len(chunk) != size:
            raise ValueError("file data length does not match extent chain")
        raw[16:16 + size] = chunk
        for k in range(bound + 1):
            start = off + k * 512
            img[start:start + 512] = raw[k * 512:(k + 1) * 512]
        pos += size
        at = next_


def parse_dir(img: bytes, vo: int, first: int):
    data = read_chain(img, vo, first)
    if len(data) < 4:
        return []
    entries = []
    for off in range(4, len(data), 48):
        e = data[off:off + 48]
        if len(e) < 48:
            break
        if e[0] & 0x40:
            name = e[31:47].split(b"\x00")[0].decode("latin1")
            first_e = struct.unpack_from("<I", e, 1)[0]
            last_e = struct.unpack_from("<I", e, 5)[0]
            blocks = struct.unpack_from("<I", e, 9)[0]
            attr = e[26]
            entries.append((name, first_e, last_e, blocks, attr, e))
    return entries


def find_path(img: bytes, vo: int, path: str):
    parts = [p for p in path.strip("/").split("/") if p]
    root_first = struct.unpack_from("<I", img, vo + 68 + 1)[0]
    current_first = root_first
    for i, part in enumerate(parts):
        entries = parse_dir(img, vo, current_first)
        match = None
        for name, f, l, b, attr, e in entries:
            if name == part:
                match = (name, f, l, b, attr, e)
                break
        if match is None:
            raise FileNotFoundError(f"{part!r} not found in {path}")
        if i == len(parts) - 1:
            return match
        current_first = match[1]
    raise FileNotFoundError(path)


def patch_file(path: str):
    data = bytearray(open(path, "rb").read())
    records = parse_load_file(data)
    for code in (CODE_FUNC_DATE, CODE_FUNC_KEYCODE):
        off = map_load_offset(records, SEG8, code)
        data[off:off + len(PATCH)] = PATCH
        print(f"patched {path} at file offset 0x{off:X} (segment 8 offset 0x{code:X})")
    with open(path, "wb") as f:
        f.write(data)


def patch_image(image_path: str):
    img = bytearray(open(image_path, "rb").read())
    vo = find_volume_offset(img)
    entry = find_path(img, vo, "/school_board/tandopkv1exec")
    file_data = bytearray(read_chain(img, vo, entry[1]))
    records = parse_load_file(file_data)
    for code in (CODE_FUNC_DATE, CODE_FUNC_KEYCODE):
        off = map_load_offset(records, SEG8, code)
        file_data[off:off + len(PATCH)] = PATCH
        print(f"patched {image_path} (/school_board/tandopkv1exec) at file offset 0x{off:X} (segment 8 offset 0x{code:X})")
    write_chain(img, vo, entry[1], bytes(file_data))
    with open(image_path, "wb") as f:
        f.write(img)


def main():
    p = argparse.ArgumentParser(description="Pursuit of Knowledge licence patcher")
    g = p.add_mutually_exclusive_group(required=True)
    g.add_argument("--file", help="extracted tandopkv1exec (archive `tando`) file")
    g.add_argument("--image", help="disk image containing /school_board/tandopkv1exec")
    args = p.parse_args()
    if args.file:
        patch_file(args.file)
    else:
        patch_image(args.image)


if __name__ == "__main__":
    main()
