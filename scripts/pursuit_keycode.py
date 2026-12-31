#!/usr/bin/env python3
"""Pursuit of Knowledge (1990) keycode generator.

The keycode is a 14-hex-digit value (56 bits).  It is built from nine
fields:

    f24 (8 bits) = 9
    f26 (8 bits) = 0
    month (4 bits)
    day (4 bits)
    serial chunk 4 mod 4 (2 bits)
    serial chunk 3 mod 8 (3 bits)
    serial chunk 2 mod 16 (4 bits)
    serial chunk 1 mod 128 (7 bits)
    f30 (16 bits) = 0xffff

The serial is split into decimal chunks exactly as in the other ICON
titles:

    chunk1 = serial % 1000
    chunk2 = (serial / 1000) % 100
    chunk3 = (serial / 100000) % 100
    chunk4 = serial / 10000000

The 56-bit string is permuted with the table at DS:0x21C4, rotated left
by ((serial % 1000) + 9) % 55, then packed into three 16-bit words and
one 8-bit word and printed as 14 hex digits.

Usage:
  python3 scripts/pursuit_keycode.py 940910865
  python3 scripts/pursuit_keycode.py 707-940910-865 --month 12 --day 1
  python3 scripts/pursuit_keycode.py --decode 123456789ABCDE --serial 940910865
"""

import argparse

# Permutation table from DS:0x21C4 (56 bytes).
PERM = [
    7, 15, 19, 23, 25, 28, 32, 39, 6, 14, 18, 22, 5, 13, 38, 37,
    4, 12, 3, 11, 36, 27, 31, 35, 2, 10, 17, 21, 1, 9, 30, 34,
    0, 8, 16, 20, 24, 26, 29, 33, 51, 40, 46, 54, 49, 42, 53, 44,
    41, 55, 48, 45, 50, 43, 47, 52,
]

FIELD_WIDTHS = [8, 8, 4, 4, 2, 3, 4, 7, 16]


def bits(value: int, width: int) -> str:
    return format(value & ((1 << width) - 1), "0%db" % width)


def split_serial(serial: int):
    return (
        serial % 1000,
        (serial // 1000) % 100,
        (serial // 100000) % 100,
        serial // 10000000,
    )


def encode(serial: int, month: int = 12, day: int = 1,
           f24: int = 9, f26: int = 0, f30: int = 0xFFFF) -> str:
    if not 0 <= month <= 15:
        raise ValueError("month must fit in 4 bits (0-15)")
    if not 0 <= day <= 15:
        raise ValueError("day must fit in 4 bits (0-15)")
    c1, c2, c3, c4 = split_serial(serial)
    raw = (
        bits(f24, 8) + bits(f26, 8) +
        bits(month, 4) + bits(day, 4) +
        bits(c4, 2) + bits(c3, 3) + bits(c2, 4) + bits(c1, 7) +
        bits(f30, 16)
    )
    assert len(raw) == 56
    permuted = "".join(raw[PERM[i]] for i in range(56))
    rot = ((serial % 1000) + 9) % 55
    rotated = permuted[rot:] + permuted[:rot]
    w1 = int(rotated[0:16], 2)
    w2 = int(rotated[16:32], 2)
    w3 = int(rotated[32:48], 2)
    w4 = int(rotated[48:56], 2)
    # The validator compares against lowercase hex produced by %4x.
    return "%04x%04x%04x%02x" % (w1, w2, w3, w4)


def decode(code: str, serial: int):
    code = code.strip()
    if len(code) != 14:
        raise ValueError("keycode must be 14 hex digits")
    w1 = int(code[0:4], 16)
    w2 = int(code[4:8], 16)
    w3 = int(code[8:12], 16)
    w4 = int(code[12:14], 16)
    raw = bits(w1, 16) + bits(w2, 16) + bits(w3, 16) + bits(w4, 8)
    rot = ((serial % 1000) + 9) % 55
    rotated = raw[-rot:] + raw[:-rot] if rot else raw
    # Invert the permutation: encoder maps out[i] = in[PERM[i]].
    permuted = [""] * 56
    for i in range(56):
        permuted[PERM[i]] = rotated[i]
    raw2 = "".join(permuted)
    fields = []
    pos = 0
    for width in FIELD_WIDTHS:
        fields.append(int(raw2[pos:pos + width], 2))
        pos += width
    return fields


def parse_serial(s: str) -> int:
    s = s.strip()
    if "-" in s:
        parts = s.split("-")
        if len(parts) == 3 and len(parts[1]) == 6 and len(parts[2]) == 3:
            return int(parts[1] + parts[2])
        raise ValueError("cannot parse serial %r" % s)
    return int(s, 0)


def main():
    p = argparse.ArgumentParser(description="Pursuit of Knowledge keycode generator")
    p.add_argument("serial", nargs="?", help="fileserver serial (decimal, hex, or 707-940910-865)")
    p.add_argument("--month", type=int, default=12, help="expiry month, 0-15 (default 12)")
    p.add_argument("--day", type=int, default=1, help="expiry day, 0-15 (default 1)")
    p.add_argument("--decode", metavar="CODE", help="decode a 14-hex-digit keycode")
    p.add_argument("--serial", dest="serial_opt", help="serial when using --decode")
    args = p.parse_args()

    if args.decode:
        serial = parse_serial(args.serial_opt or args.serial or "0")
        fields = decode(args.decode, serial)
        names = ["f24", "f26", "month", "day", "chunk4", "chunk3", "chunk2", "chunk1", "f30"]
        for name, value in zip(names, fields):
            print("%-6s = %d (0x%X)" % (name, value, value))
        return

    if not args.serial:
        p.error("serial is required unless --decode is used")
    serial = parse_serial(args.serial)
    print(encode(serial, args.month, args.day))


if __name__ == "__main__":
    main()
