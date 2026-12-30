#!/usr/bin/env python3
"""Across Canada (1989) licence patcher.

The launcher /user_cmds/across (and /school_board/ac/across) checks the
fileserver serial number against two hard-coded 32-bit values at
DS:0xCA (0x3220F354 = 841020244) and DS:0xCE (0x32161D5E = 840310110).

Modes:
  --bypass          NOP the two JNZ checks at code offsets 0x1BF and 0x1C4
                    so any fileserver serial is accepted.
  --serial N        Replace both allowed serial values with N.

Works on an extracted file or directly on a disk image.

Usage:
  python3 scripts/across_canada_patcher.py --file across --bypass
  python3 scripts/across_canada_patcher.py --image DISK.img --serial 940910865
"""

import argparse
import os
import struct
import sys
from typing import Optional

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from spectricon_license import (
    find_volume_offset,
    find_path,
    read_chain,
    write_chain,
    parse_load_file,
    map_load_offset,
)

CODE_JNZ1 = 0x1BF
CODE_JNZ2 = 0x1C4
DATA_SERIAL1 = 0xCA
DATA_SERIAL2 = 0xCE


def patch_file(path: str, bypass: bool, serial: Optional[int]):
    data = bytearray(open(path, "rb").read())
    records = parse_load_file(data)
    if bypass:
        for code in (CODE_JNZ1, CODE_JNZ2):
            off = map_load_offset(records, 0, code)
            data[off:off + 2] = b"\x90\x90"
    if serial is not None:
        for data_off in (DATA_SERIAL1, DATA_SERIAL2):
            off = map_load_offset(records, 1, data_off)
            struct.pack_into("<I", data, off, serial & 0xFFFFFFFF)
    with open(path, "wb") as f:
        f.write(data)
    print(f"patched {path}")


def patch_image(image_path: str, bypass: bool, serial: Optional[int]):
    img = bytearray(open(image_path, "rb").read())
    vol_off = find_volume_offset(img)
    for path in ("/user_cmds/across", "/school_board/ac/across"):
        try:
            entry = find_path(img, vol_off, path)
        except FileNotFoundError:
            continue
        file_data = bytearray(read_chain(img, vol_off, entry[1]))
        records = parse_load_file(file_data)
        if bypass:
            for code in (CODE_JNZ1, CODE_JNZ2):
                off = map_load_offset(records, 0, code)
                file_data[off:off + 2] = b"\x90\x90"
        if serial is not None:
            for data_off in (DATA_SERIAL1, DATA_SERIAL2):
                off = map_load_offset(records, 1, data_off)
                struct.pack_into("<I", file_data, off, serial & 0xFFFFFFFF)
        write_chain(img, vol_off, entry[1], bytes(file_data))
        print(f"patched {path} in {image_path}")
    with open(image_path, "wb") as f:
        f.write(img)


def main():
    p = argparse.ArgumentParser(description="Across Canada licence patcher")
    g = p.add_mutually_exclusive_group(required=True)
    g.add_argument("--file", help="extracted across launcher file")
    g.add_argument("--image", help="disk image")
    p.add_argument("--bypass", action="store_true", help="accept any fileserver serial")
    p.add_argument("--serial", help="replace allowed serial with this value")
    args = p.parse_args()
    serial = int(args.serial, 0) if args.serial is not None else None
    if not args.bypass and serial is None:
        p.error("give --bypass or --serial")
    if args.file:
        patch_file(args.file, args.bypass, serial)
    else:
        patch_image(args.image, args.bypass, serial)


if __name__ == "__main__":
    main()
