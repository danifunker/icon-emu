#!/usr/bin/env python3
"""English 1 (1990) licence-check patcher.

The validator lives in /p.ep/l.bin/ll_task (and a copy in inst_perm) at
code offset 0x439D.  This patcher replaces the entry of the validator with
`mov ax, 0xFFFF; ret` (B8 FF FF C3) so every permission/expiry check
succeeds.  It works on an extracted ll_task file or directly on a disk image
by locating /p.ep/l.bin/ll_task through the QNX directory tree.

Usage:
  python3 scripts/english1_patcher.py ll_task
  python3 scripts/english1_patcher.py --image disk.img
"""

import argparse
import struct
import sys

# Code-segment offsets in ll_task.
VALIDATOR_OFFSET = 0x439D
PATCH = bytes.fromhex("b8ffffc3")  # mov ax, 0xFFFF ; ret


def parse_load_file(data):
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


def map_load_offset(records, seg, off):
    for s, o, l, data_off in records:
        if s == seg and o <= off < o + l:
            return data_off + (off - o)
    raise ValueError(f"offset {off:#x} not in segment {seg}")


def patch_file(path):
    data = bytearray(open(path, "rb").read())
    records = parse_load_file(data)
    fo = map_load_offset(records, 0, VALIDATOR_OFFSET)
    data[fo:fo + len(PATCH)] = PATCH
    with open(path, "wb") as f:
        f.write(data)
    print(f"patched {path} at file offset {fo:#x}")


# --- minimal QNX 2 volume reader (same layout as spectricon_license.py) ---

def find_volume_offset(img):
    if len(img) >= 512 and img[510:512] == b"\x55\xaa":
        for i in range(4):
            e = 0x1BE + 16 * i
            ptype = img[e + 4]
            start_lba = struct.unpack_from("<I", img, e + 8)[0]
            sectors = struct.unpack_from("<I", img, e + 12)[0]
            if ptype == 0x07 and sectors:
                return start_lba * 512
    return 0


def read_block(img, vol_off, n):
    start = vol_off + (n - 1) * 512
    return img[start:start + 512]


def read_chain(img, vol_off, first):
    out = bytearray()
    at = first
    seen = set()
    while at and at not in seen:
        seen.add(at)
        b = read_block(img, vol_off, at)
        prev, next_, size, bound = struct.unpack_from("<IIII", b, 0)
        raw = bytearray()
        for k in range(bound + 1):
            raw += read_block(img, vol_off, at + k)
        out += raw[16:16 + size]
        at = next_
    return bytes(out)


def parse_dir(img, vol_off, first):
    data = read_chain(img, vol_off, first)
    parent, diridx = struct.unpack_from("<HH", data, 0)
    hdr = 6 if (diridx & 0x8000) else 4
    entries = []
    for off in range(hdr, len(data), 48):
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


def find_path(img, vol_off, path):
    parts = [p for p in path.strip("/").split("/") if p]
    root_first = struct.unpack_from("<I", read_block(img, vol_off, 1)[68:68 + 48], 1)[0]
    current_first = root_first
    for i, part in enumerate(parts):
        entries = parse_dir(img, vol_off, current_first)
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


def write_chain(img, vol_off, first, data):
    at = first
    pos = 0
    seen = set()
    while at and at not in seen:
        seen.add(at)
        b = read_block(img, vol_off, at)
        prev, next_, size, bound = struct.unpack_from("<IIII", b, 0)
        chunk = data[pos:pos + size]
        if len(chunk) != size:
            raise ValueError("file data length does not match extent chain")
        raw = bytearray()
        for k in range(bound + 1):
            raw += read_block(img, vol_off, at + k)
        raw[16:16 + size] = chunk
        for k in range(bound + 1):
            start = vol_off + (at + k - 1) * 512
            img[start:start + 512] = raw[k * 512:(k + 1) * 512]
        pos += size
        at = next_


def patch_image(image_path, path="/p.ep/l.bin/ll_task"):
    """Patch the file inside a disk image using icon-cli disk get/put."""
    import os
    import subprocess
    import tempfile
    cli = os.environ.get("ICON_CLI", "target/release/icon-cli")
    if not os.path.exists(cli):
        cli = "icon-cli"
    with tempfile.TemporaryDirectory() as td:
        local = os.path.join(td, "ll_task")
        subprocess.check_call([cli, "disk", image_path, "get", path, local])
        patch_file(local)
        subprocess.check_call([cli, "disk", image_path, "put", local, path, "--replace"])
    print(f"patched {path} in {image_path}")


def main():
    ap = argparse.ArgumentParser(description="English 1 licence-check patcher")
    ap.add_argument("file", nargs="?", help="extracted ll_task file")
    ap.add_argument("--image", help="disk image containing /p.ep/l.bin/ll_task")
    ap.add_argument("--path", default="/p.ep/l.bin/ll_task",
                    help="path inside the image (default /p.ep/l.bin/ll_task)")
    args = ap.parse_args()
    if args.image:
        patch_image(args.image, args.path)
    elif args.file:
        patch_file(args.file)
    else:
        ap.error("provide a file or --image")


if __name__ == "__main__":
    main()
