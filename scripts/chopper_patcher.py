#!/usr/bin/env python3
"""Chopper Canada and U.S.A. (1986) licence-check patcher.

The program /mindflight/cn/menu contains the licence validator at code
offset 0x534D.  It opens /config/keys, checks the 64-byte product record
(product id 16, name "chopper_can_usa", min/max node, stub fields, date,
time and serial string) and then uses the 16-byte key to decrypt/load the
program.  This patcher makes the comparison branches always continue so
any key record is accepted; the key is still used for the normal load.

Works on an extracted menu file or directly on a disk image.

Usage:
  python3 scripts/chopper_patcher.py --file menu
  python3 scripts/chopper_patcher.py --image DISK.img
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

# Code-segment offsets of the conditional branches in the validator.
# Each entry is (code_offset, original_bytes, replacement_bytes).
PATCHES = [
    (0x53B9, bytes.fromhex("741d"), bytes.fromhex("eb1d")),  # product id found
    (0x53F1, bytes.fromhex("7510"), bytes.fromhex("9090")),  # min_nid
    (0x53F9, bytes.fromhex("7508"), bytes.fromhex("9090")),  # max_nid
    (0x5401, bytes.fromhex("7419"), bytes.fromhex("eb19")),  # node range
    (0x5422, bytes.fromhex("7523"), bytes.fromhex("9090")),  # stub_num
    (0x542A, bytes.fromhex("751b"), bytes.fromhex("9090")),  # stub_data_size
    (0x5432, bytes.fromhex("7513"), bytes.fromhex("9090")),  # date
    (0x5445, bytes.fromhex("7419"), bytes.fromhex("eb19")),  # time
    (0x5467, bytes.fromhex("7209"), bytes.fromhex("9090")),  # node >= min
    (0x5470, bytes.fromhex("7624"), bytes.fromhex("eb24")),  # node <= max
    (0x54A6, bytes.fromhex("7518"), bytes.fromhex("eb18")),  # serial open
    (0x54D0, bytes.fromhex("7418"), bytes.fromhex("eb18")),  # serial read
    (0x54FB, bytes.fromhex("7418"), bytes.fromhex("eb18")),  # serial compare
]


def patch_file(path: str):
    data = bytearray(open(path, "rb").read())
    records = parse_load_file(data)
    for code_off, old, new in PATCHES:
        fo = map_load_offset(records, 0, code_off)
        if data[fo:fo + len(old)] != old:
            raise ValueError(
                f"unexpected bytes at code offset 0x{code_off:X} "
                f"(file offset 0x{fo:X}): {data[fo:fo + len(old)].hex()}"
            )
        data[fo:fo + len(new)] = new
    with open(path, "wb") as f:
        f.write(data)
    print(f"patched {path} ({len(PATCHES)} branches)")


def patch_image(image_path: str, path: str = "/mindflight/cn/menu"):
    img = bytearray(open(image_path, "rb").read())
    vol_off = find_volume_offset(img)
    entry = find_path(img, vol_off, path)
    file_data = bytearray(read_chain(img, vol_off, entry[1]))
    records = parse_load_file(file_data)
    for code_off, old, new in PATCHES:
        fo = map_load_offset(records, 0, code_off)
        if file_data[fo:fo + len(old)] != old:
            raise ValueError(
                f"unexpected bytes at code offset 0x{code_off:X} "
                f"(file offset 0x{fo:X}): {file_data[fo:fo + len(old)].hex()}"
            )
        file_data[fo:fo + len(new)] = new
    write_chain(img, vol_off, entry[1], bytes(file_data))
    with open(image_path, "wb") as f:
        f.write(img)
    print(f"patched {path} in {image_path} ({len(PATCHES)} branches)")


def main():
    p = argparse.ArgumentParser(description="Chopper Canada and U.S.A. licence patcher")
    g = p.add_mutually_exclusive_group(required=True)
    g.add_argument("--file", help="extracted /mindflight/cn/menu file")
    g.add_argument("--image", help="disk image containing /mindflight/cn/menu")
    p.add_argument("--path", default="/mindflight/cn/menu",
                   help="path inside the image (default /mindflight/cn/menu)")
    args = p.parse_args()
    if args.file:
        patch_file(args.file)
    else:
        patch_image(args.image, args.path)


if __name__ == "__main__":
    main()
