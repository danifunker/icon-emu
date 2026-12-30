#!/usr/bin/env python3
"""Mindflight Admin and Utilities (1990) licence-check patcher.

The Diskette Utilities Install Program validates a keycode in the function
at code offset 0x624 (file offset 0x638) of /mindflight/formats and
/mindflight/ws_formats.  This patcher replaces the first bytes of that
function with `xor ax, ax; ret` (31 C0 C3), so the validator always
returns 0 (success).

Usage:
  python3 scripts/mindflight_patcher.py --file formats
  python3 scripts/mindflight_patcher.py --image MINDFLIGHT.img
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

CODE_FUNC_CHECK = 0x624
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
    for path in ("/mindflight/formats", "/mindflight/ws_formats"):
        try:
            entry = find_path(img, vol_off, path)
        except FileNotFoundError:
            print(f"skipped {path} (not found)")
            continue
        file_data = bytearray(read_chain(img, vol_off, entry[1]))
        records = parse_load_file(file_data)
        off = map_load_offset(records, 0, CODE_FUNC_CHECK)
        file_data[off:off + len(PATCH)] = PATCH
        write_chain(img, vol_off, entry[1], bytes(file_data))
        print(f"patched {image_path} ({path}) at file offset 0x{off:X}")
    with open(image_path, "wb") as f:
        f.write(img)


def main():
    p = argparse.ArgumentParser(description="Mindflight Admin and Utilities licence patcher")
    g = p.add_mutually_exclusive_group(required=True)
    g.add_argument("--file", help="extracted formats or ws_formats file")
    g.add_argument("--image", help="disk image containing /mindflight/formats")
    args = p.parse_args()
    if args.file:
        patch_file(args.file)
    else:
        patch_image(args.image)


if __name__ == "__main__":
    main()
