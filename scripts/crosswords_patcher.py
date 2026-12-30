#!/usr/bin/env python3
"""Curriculum Crosswords 3.2 licence-check patcher.

Patches the validator function at code offset 0x14DA in
/school_board/tandwv3eeng to `xor ax, ax; ret`, so the keycode check
always succeeds.  Works on an extracted file or directly on a disk image.

Usage:
  python3 scripts/crosswords_patcher.py --file tandocwv3eeng
  python3 scripts/crosswords_patcher.py --image DISK.img
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from spectricon_license import (
    find_volume_offset,
    find_path,
    read_chain,
    write_chain,
    parse_load_file,
    map_load_offset,
)

CODE_FUNC_CHECK = 0x14DA
PATCH = bytes.fromhex("31c0c3")  # xor ax, ax ; ret


def patch_file(path: str):
    data = bytearray(open(path, "rb").read())
    records = parse_load_file(data)
    off = map_load_offset(records, 0, CODE_FUNC_CHECK)
    data[off:off + len(PATCH)] = PATCH
    with open(path, "wb") as f:
        f.write(data)
    print(f"patched {path} at file offset 0x{off:X}")


def patch_image(image_path: str):
    img = bytearray(open(image_path, "rb").read())
    vol_off = find_volume_offset(img)
    entry = find_path(img, vol_off, "/school_board/tandocwv3eeng")
    file_data = bytearray(read_chain(img, vol_off, entry[1]))
    records = parse_load_file(file_data)
    off = map_load_offset(records, 0, CODE_FUNC_CHECK)
    file_data[off:off + len(PATCH)] = PATCH
    write_chain(img, vol_off, entry[1], bytes(file_data))
    with open(image_path, "wb") as f:
        f.write(img)
    print(f"patched {image_path} (/school_board/tandocwv3eeng) at file offset 0x{off:X}")


def main():
    p = argparse.ArgumentParser(description="Curriculum Crosswords 3.2 licence patcher")
    g = p.add_mutually_exclusive_group(required=True)
    g.add_argument("--file", help="extracted tandocwv3eeng file")
    g.add_argument("--image", help="disk image containing /school_board/tandocwv3eeng")
    args = p.parse_args()
    if args.file:
        patch_file(args.file)
    else:
        patch_image(args.image)


if __name__ == "__main__":
    main()
