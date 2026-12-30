#!/usr/bin/env python3
"""Spectricon 2.11A licence record keygen and patcher.

The licence record is embedded in /spectricon/progs/CONTROL.EXE at file
offset 0x9FE7 (data-segment offset 0x153C), 0x117 bytes long.

Record layout (little-endian):
  +0x00  4   magic 95 A6 6A 59
  +0x04 26   "SPECTRICON 2.11A 10/14/93\\0"
  +0x1E 59   zero padding
  +0x59 81   base path "[1]1:/spectricon/\\0"
  +0xAA 91   relative path "progs/CONTROL.EXE\\0"
  +0xFB  2   demo flag (1 = demo expiry check enabled)
  +0xFD  4   demo start time (32-bit)
  +0x101 4   demo end time (32-bit)
  +0x105 4   directory-entry fingerprint word 1 (first extent block)
  +0x109 4   directory-entry fingerprint word 2 (last extent block)
  +0x10D 2   optional user-count / licence-server check flag
  +0x10F 2   argument passed to the serial-number routine (node number)
  +0x111 4   expected fileserver serial number
  +0x115 2   checksum: signed 16-bit byte sum of bytes 0..0x114

Usage:
  # Show the record and current fingerprint from a disk image
  python3 scripts/spectricon_license.py info --image DISK.img

  # Generate a record for a given fingerprint and serial
  python3 scripts/spectricon_license.py keygen --first 113550 --last 113550 \
      --serial 940910865 --out record.bin

  # Patch a CONTROL.EXE file or a disk image in place
  python3 scripts/spectricon_license.py patch --image DISK.img --serial 940910865
  python3 scripts/spectricon_license.py patch --file CONTROL.EXE --bypass
"""

import argparse
import os
import struct
import sys

RECORD_OFFSET = 0x9FE7
RECORD_SIZE = 0x117
MAGIC = bytes.fromhex("95a66a59")
NAME = b"SPECTRICON 2.11A 10/14/93\x00"
BASE_PATH = b"[1]1:/spectricon/\x00"
REL_PATH = b"progs/CONTROL.EXE\x00"

# Code-segment offsets in CONTROL.EXE.
CODE_FUNC_CHECK = 0xAA22  # licence validation function
CODE_FUNC_SERIAL = 0xC30D  # serial-number routine
CODE_JNZ_ERROR = 0xA953  # jnz to error handler after check_license


def signed_byte_sum(data: bytes) -> int:
    return sum((b if b < 128 else b - 256) for b in data) & 0xFFFF


def build_record(
    fp1: int,
    fp2: int,
    serial: int,
    demo_flag: int = 0,
    start_time: int = 0,
    end_time: int = 0,
    arg: int = 1,
    param55: int = 0x0D40,
    param57: int = 0x0003,
) -> bytearray:
    rec = bytearray(RECORD_SIZE)
    rec[0x00:0x04] = MAGIC
    rec[0x04:0x04 + len(NAME)] = NAME
    struct.pack_into("<H", rec, 0x55, param55)
    struct.pack_into("<H", rec, 0x57, param57)
    rec[0x59:0x59 + len(BASE_PATH)] = BASE_PATH
    rec[0xAA:0xAA + len(REL_PATH)] = REL_PATH
    struct.pack_into("<H", rec, 0xFB, demo_flag)
    struct.pack_into("<I", rec, 0xFD, start_time)
    struct.pack_into("<I", rec, 0x101, end_time)
    struct.pack_into("<I", rec, 0x105, fp1)
    struct.pack_into("<I", rec, 0x109, fp2)
    struct.pack_into("<H", rec, 0x10D, 0)
    struct.pack_into("<H", rec, 0x10F, arg)
    struct.pack_into("<I", rec, 0x111, serial)
    struct.pack_into("<H", rec, 0x115, signed_byte_sum(rec[:0x115]))
    return rec


def parse_record(rec: bytes) -> dict:
    if len(rec) < RECORD_SIZE:
        raise ValueError("record too short")
    return {
        "magic": rec[0x00:0x04].hex(),
        "name": rec[0x04:0x1E].split(b"\x00")[0].decode("latin1"),
        "base_path": rec[0x59:0xAA].split(b"\x00")[0].decode("latin1"),
        "param55": struct.unpack_from("<H", rec, 0x55)[0],
        "param57": struct.unpack_from("<H", rec, 0x57)[0],
        "rel_path": rec[0xAA:0x105].split(b"\x00")[0].decode("latin1"),
        "demo_flag": struct.unpack_from("<H", rec, 0xFB)[0],
        "start_time": struct.unpack_from("<I", rec, 0xFD)[0],
        "end_time": struct.unpack_from("<I", rec, 0x101)[0],
        "fp1": struct.unpack_from("<I", rec, 0x105)[0],
        "fp2": struct.unpack_from("<I", rec, 0x109)[0],
        "flag_10d": struct.unpack_from("<H", rec, 0x10D)[0],
        "arg_10f": struct.unpack_from("<H", rec, 0x10F)[0],
        "serial": struct.unpack_from("<I", rec, 0x111)[0],
        "checksum": struct.unpack_from("<H", rec, 0x115)[0],
        "computed_checksum": signed_byte_sum(rec[:0x115]),
    }


def parse_serial_arg(serial_str: str) -> int:
    """Accept a decimal number, or a full serial like 707-940910-865."""
    s = serial_str.strip()
    if "-" in s:
        parts = s.split("-")
        if len(parts) == 3:
            # %d%02d-%02d%02d%02d-%03d -> b a yy mm dd seq
            date = parts[1]
            seq = parts[2]
            if len(date) == 6 and len(seq) == 3:
                return int(date + seq)
        raise ValueError(f"cannot parse serial string {serial_str!r}")
    return int(s, 0)


def serial_from_ymd(year: int, month: int, day: int, seq: int) -> int:
    if year >= 100:
        year %= 100
    if not (80 <= year <= 95):
        raise ValueError("year must be 80-95 (or 1980-1995)")
    if not (0 <= month <= 15):
        raise ValueError("month must be 0-15")
    if not (0 <= day <= 31):
        raise ValueError("day must be 0-31")
    if not (0 <= seq <= 1023):
        raise ValueError("sequence must be 0-1023")
    return year * 10_000_000 + month * 100_000 + day * 1_000 + seq


# ---------------------------------------------------------------------------
# QNX 2 load-file parsing (CONTROL.EXE)
# ---------------------------------------------------------------------------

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
            # 03 01 <u16> record
            off += 4
        else:
            break
    return records


def map_load_offset(records, seg: int, off: int) -> int:
    for s, o, l, data_off in records:
        if s == seg and o <= off < o + l:
            return data_off + (off - o)
    raise ValueError(f"offset {off:#x} not in segment {seg}")


def patch_record_in_file(path: str, fp1: int, fp2: int, serial: int, **kw):
    data = bytearray(open(path, "rb").read())
    if data[RECORD_OFFSET:RECORD_OFFSET + 4] != MAGIC:
        raise ValueError(f"licence record magic not found at {RECORD_OFFSET:#x} in {path}")
    rec = build_record(fp1, fp2, serial, **kw)
    data[RECORD_OFFSET:RECORD_OFFSET + RECORD_SIZE] = rec
    with open(path, "wb") as f:
        f.write(data)


def bypass_in_file(path: str):
    data = bytearray(open(path, "rb").read())
    records = parse_load_file(data)
    func_off = map_load_offset(records, 0, CODE_FUNC_CHECK)
    # xor ax, ax ; ret -> check_license always returns 0
    data[func_off:func_off + 3] = bytes.fromhex("31c0c3")
    # jz 0xA973 -> jmp 0xA973: skip the optional user-count check
    jz_off = map_load_offset(records, 0, 0xA95A)
    data[jz_off:jz_off + 2] = bytes.fromhex("eb17")
    with open(path, "wb") as f:
        f.write(data)


# ---------------------------------------------------------------------------
# QNX 2 volume parsing (disk images)
# ---------------------------------------------------------------------------

def find_volume_offset(img: bytes) -> int:
    """Find the first QNX 2 partition from an MBR, or 0 for a bare volume."""
    if len(img) >= 512 and img[510:512] == b"\x55\xaa":
        for i in range(4):
            e = 0x1BE + 16 * i
            ptype = img[e + 4]
            start_lba = struct.unpack_from("<I", img, e + 8)[0]
            sectors = struct.unpack_from("<I", img, e + 12)[0]
            if ptype == 0x07 and sectors:
                return start_lba * 512
    return 0


def read_block(img: bytes, vol_off: int, n: int) -> bytes:
    start = vol_off + (n - 1) * 512
    return img[start:start + 512]


def read_chain(img: bytes, vol_off: int, first: int) -> bytes:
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


def write_chain(img: bytearray, vol_off: int, first: int, data: bytes):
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


def parse_dir(img: bytes, vol_off: int, first: int):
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


def find_path(img: bytes, vol_off: int, path: str):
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


def patch_record_in_image(image_path: str, fp1: int, fp2: int, serial: int, **kw):
    img = bytearray(open(image_path, "rb").read())
    vol_off = find_volume_offset(img)
    entry = find_path(img, vol_off, "/spectricon/progs/CONTROL.EXE")
    file_data = bytearray(read_chain(img, vol_off, entry[1]))
    if file_data[RECORD_OFFSET:RECORD_OFFSET + 4] != MAGIC:
        raise ValueError("licence record magic not found in CONTROL.EXE")
    rec = build_record(fp1, fp2, serial, **kw)
    file_data[RECORD_OFFSET:RECORD_OFFSET + RECORD_SIZE] = rec
    write_chain(img, vol_off, entry[1], bytes(file_data))
    with open(image_path, "wb") as f:
        f.write(img)


def read_record_from_image(image_path: str):
    img = bytearray(open(image_path, "rb").read())
    vol_off = find_volume_offset(img)
    entry = find_path(img, vol_off, "/spectricon/progs/CONTROL.EXE")
    file_data = read_chain(img, vol_off, entry[1])
    rec = file_data[RECORD_OFFSET:RECORD_OFFSET + RECORD_SIZE]
    return rec, entry


def read_record_from_file(path: str):
    data = open(path, "rb").read()
    rec = data[RECORD_OFFSET:RECORD_OFFSET + RECORD_SIZE]
    if rec[:4] != MAGIC:
        raise ValueError("licence record magic not found")
    return rec


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def cmd_info(args):
    if args.image:
        rec, entry = read_record_from_image(args.image)
        print(f"image: {args.image}")
        print(f"CONTROL.EXE entry: first=0x{entry[1]:X} last=0x{entry[2]:X} blocks={entry[3]}")
    elif args.file:
        rec = read_record_from_file(args.file)
    else:
        raise SystemExit("give --image or --file")
    info = parse_record(rec)
    for k, v in info.items():
        if isinstance(v, int) and k not in ("serial", "checksum", "computed_checksum"):
            print(f"{k}: {v} (0x{v:X})")
        elif k == "serial":
            print(f"serial: {v} (0x{v:X})")
        elif k in ("checksum", "computed_checksum"):
            print(f"{k}: 0x{v:04X}")
        else:
            print(f"{k}: {v}")
    if info["checksum"] != info["computed_checksum"]:
        print("WARNING: checksum mismatch")


def cmd_keygen(args):
    if args.image:
        rec, entry = _read_record_and_entry(args.image)
        fp1, fp2 = entry[1], entry[2]
    else:
        if args.first is None or args.last is None:
            raise SystemExit("give --first/--last or --image")
        fp1, fp2 = args.first, args.last

    if args.serial is not None:
        serial = parse_serial_arg(args.serial)
    elif args.year is not None:
        serial = serial_from_ymd(args.year, args.month, args.day, args.seq)
    else:
        raise SystemExit("give --serial or --year/--month/--day/--seq")

    rec = build_record(
        fp1, fp2, serial,
        demo_flag=args.demo_flag if args.demo_flag is not None else 0,
        start_time=args.start_time if args.start_time is not None else 0,
        end_time=args.end_time if args.end_time is not None else 0,
        arg=args.arg if args.arg is not None else 1,
        param55=args.param55 if args.param55 is not None else 0x0D40,
        param57=args.param57 if args.param57 is not None else 0x0003,
    )
    if args.out:
        with open(args.out, "wb") as f:
            f.write(rec)
        print(f"wrote {len(rec)} bytes to {args.out}")
    else:
        print(rec.hex())
    print(f"fingerprint: first=0x{fp1:X} last=0x{fp2:X}")
    print(f"serial: {serial} (0x{serial:X})")
    print(f"checksum: 0x{signed_byte_sum(rec[:0x115]):04X}")


def _read_record_and_entry(image_path):
    img = bytearray(open(image_path, "rb").read())
    vol_off = find_volume_offset(img)
    entry = find_path(img, vol_off, "/spectricon/progs/CONTROL.EXE")
    file_data = read_chain(img, vol_off, entry[1])
    rec = file_data[RECORD_OFFSET:RECORD_OFFSET + RECORD_SIZE]
    return rec, entry


def _record_fields_from_args(args, rec):
    """Fill record fields from CLI args, preserving existing values when omitted."""
    fp1 = args.first if args.first is not None else struct.unpack_from("<I", rec, 0x105)[0]
    fp2 = args.last if args.last is not None else struct.unpack_from("<I", rec, 0x109)[0]
    if args.serial is not None:
        serial = parse_serial_arg(args.serial)
    elif args.year is not None:
        serial = serial_from_ymd(args.year, args.month, args.day, args.seq)
    else:
        serial = struct.unpack_from("<I", rec, 0x111)[0]
    return {
        "fp1": fp1,
        "fp2": fp2,
        "serial": serial,
        "demo_flag": args.demo_flag if args.demo_flag is not None else struct.unpack_from("<H", rec, 0xFB)[0],
        "start_time": args.start_time if args.start_time is not None else struct.unpack_from("<I", rec, 0xFD)[0],
        "end_time": args.end_time if args.end_time is not None else struct.unpack_from("<I", rec, 0x101)[0],
        "arg": args.arg if args.arg is not None else struct.unpack_from("<H", rec, 0x10F)[0],
        "param55": args.param55 if args.param55 is not None else struct.unpack_from("<H", rec, 0x55)[0],
        "param57": args.param57 if args.param57 is not None else struct.unpack_from("<H", rec, 0x57)[0],
    }


def cmd_patch(args):
    if args.image:
        rec, entry = _read_record_and_entry(args.image)
        fields = _record_fields_from_args(args, rec)
        # Patch the record unless the user only asked for --bypass.
        record_requested = not args.bypass or any(
            v is not None for v in (args.first, args.last, args.serial, args.year)
        )
        if record_requested:
            patch_record_in_image(args.image, **fields)
            print(f"patched licence record in {args.image}")
            print(f"fingerprint: first=0x{fields['fp1']:X} last=0x{fields['fp2']:X}")
            print(f"serial: {fields['serial']} (0x{fields['serial']:X})")
        if args.bypass:
            # Patch the code in the file inside the image.
            img = bytearray(open(args.image, "rb").read())
            vol_off = find_volume_offset(img)
            file_data = bytearray(read_chain(img, vol_off, entry[1]))
            records = parse_load_file(file_data)
            func_off = map_load_offset(records, 0, CODE_FUNC_CHECK)
            file_data[func_off:func_off + 3] = bytes.fromhex("31c0c3")
            jz_off = map_load_offset(records, 0, 0xA95A)
            file_data[jz_off:jz_off + 2] = bytes.fromhex("eb17")
            write_chain(img, vol_off, entry[1], bytes(file_data))
            with open(args.image, "wb") as f:
                f.write(img)
            print("patched check_license to return 0 and skipped user-count check")
    elif args.file:
        if args.bypass:
            bypass_in_file(args.file)
            print(f"patched check_license in {args.file}")
        else:
            rec = read_record_from_file(args.file)
            fields = _record_fields_from_args(args, rec)
            patch_record_in_file(args.file, **fields)
            print(f"patched licence record in {args.file}")
            print(f"fingerprint: first=0x{fields['fp1']:X} last=0x{fields['fp2']:X}")
            print(f"serial: {fields['serial']} ({fields['serial']})")
    else:
        raise SystemExit("give --image or --file")


def main():
    p = argparse.ArgumentParser(description="Spectricon 2.11A licence keygen/patcher")
    sub = p.add_subparsers(dest="cmd", required=True)

    info = sub.add_parser("info", help="show licence record and fingerprint")
    info.add_argument("--image", help="disk image containing /spectricon/progs/CONTROL.EXE")
    info.add_argument("--file", help="CONTROL.EXE file")
    info.set_defaults(func=cmd_info)

    kg = sub.add_parser("keygen", help="generate a valid licence record")
    kg.add_argument("--image", help="disk image (fingerprint read from its directory entry)")
    kg.add_argument("--first", type=lambda s: int(s, 0), help="first extent block")
    kg.add_argument("--last", type=lambda s: int(s, 0), help="last extent block")
    kg.add_argument("--serial", help="serial number (decimal, hex, or 707-940910-865)")
    kg.add_argument("--year", type=int)
    kg.add_argument("--month", type=int)
    kg.add_argument("--day", type=int)
    kg.add_argument("--seq", type=int)
    kg.add_argument("--demo-flag", type=int, default=None)
    kg.add_argument("--start-time", type=lambda s: int(s, 0), default=None)
    kg.add_argument("--end-time", type=lambda s: int(s, 0), default=None)
    kg.add_argument("--arg", type=lambda s: int(s, 0), default=None)
    kg.add_argument("--param55", type=lambda s: int(s, 0), default=None)
    kg.add_argument("--param57", type=lambda s: int(s, 0), default=None)
    kg.add_argument("--out", help="write record bytes to this file")
    kg.set_defaults(func=cmd_keygen)

    pa = sub.add_parser("patch", help="patch a CONTROL.EXE file or disk image")
    pa.add_argument("--image", help="disk image to patch")
    pa.add_argument("--file", help="CONTROL.EXE file to patch")
    pa.add_argument("--first", type=lambda s: int(s, 0))
    pa.add_argument("--last", type=lambda s: int(s, 0))
    pa.add_argument("--serial")
    pa.add_argument("--year", type=int)
    pa.add_argument("--month", type=int)
    pa.add_argument("--day", type=int)
    pa.add_argument("--seq", type=int)
    pa.add_argument("--demo-flag", type=int, default=None)
    pa.add_argument("--start-time", type=lambda s: int(s, 0), default=None)
    pa.add_argument("--end-time", type=lambda s: int(s, 0), default=None)
    pa.add_argument("--arg", type=lambda s: int(s, 0), default=None)
    pa.add_argument("--param55", type=lambda s: int(s, 0), default=None)
    pa.add_argument("--param57", type=lambda s: int(s, 0), default=None)
    pa.add_argument("--bypass", action="store_true", help="patch check_license to return 0")
    pa.set_defaults(func=cmd_patch)

    args = p.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
