#!/usr/bin/env python3
"""Mindflight Admin and Utilities (1990) keycode generator.

The Diskette Utilities Install Program (/mindflight/formats and
/mindflight/ws_formats) validates a 10-hex-digit keycode (5 bytes) against
the fileserver serial number.  The validator:

  1. Parses the keycode string into five bytes.
  2. Calls 0xC46("b4b0") which produces three constant words; the first
     (0x33) is used as a check value.
  3. Calls 0xDA6 to unpack the five keycode bytes into four words.
  4. Requires unpacked word 0 == 0x33.
  5. Splits the 32-bit serial into four decimal chunks (1000, 100, 100,
     remainder) and calls 0xF8C to pack those chunks together with the
     unpacked words back into five bytes.
  6. Compares the packed bytes with the original keycode bytes.

The unpack and pack routines are affine over GF(2) (the only arithmetic
is a constant +0x56/-0x56 that cancels), so the keycode is found by
solving a 40-bit linear system over GF(2).

Usage:
  python3 scripts/mindflight_keygen.py 940910865
  python3 scripts/mindflight_keygen.py 707-940910-865
"""

import argparse
import sys

BASE = 0x5555555555
DB = [0, 255, 0, 15]
DCOLS = [
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x1],
    [0x0, 0x0, 0x1, 0x0],
    [0x0, 0x1, 0x0, 0x0],
    [0x1, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x4, 0x0, 0x0],
    [0x4, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x2],
    [0x0, 0x0, 0x2, 0x0],
    [0x0, 0x2, 0x0, 0x0],
    [0x2, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x10, 0x0, 0x0],
    [0x10, 0x0, 0x0, 0x0],
    [0x0, 0x8, 0x0, 0x0],
    [0x8, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x40, 0x0, 0x0],
    [0x40, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x4],
    [0x0, 0x0, 0x4, 0x0],
    [0x0, 0x20, 0x0, 0x0],
    [0x20, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x0],
    [0x0, 0x0, 0x0, 0x8],
    [0x0, 0x0, 0x8, 0x0],
    [0x0, 0x80, 0x0, 0x0],
    [0x80, 0x0, 0x0, 0x0],
]
FCOLS = [
    [0x80, 0x8000, 0x800, 0x800000, 0x200000, 0x80000000, 0x8000000, 0x8000000000, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x40, 0x4000, 0x400, 0x400000, 0x100000, 0x40000000, 0x4000000, 0x4000000000, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x2000, 0x20000000, 0x2000000000, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x10, 0x1000, 0x10000000, 0x1000000000, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x8, 0x800000000, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x4, 0x40000, 0x400000000, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x2, 0x20000, 0x2000000, 0x200000000, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x1, 0x200, 0x100, 0x80000, 0x10000, 0x1000000, 0x100000000, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0],
]

def solve_linear(rows, n=40):
    pivots = {}
    for mask, rhs in rows:
        while mask:
            p = mask.bit_length() - 1
            if p in pivots:
                pm, pr = pivots[p]
                mask ^= pm
                rhs ^= pr
            else:
                pivots[p] = (mask, rhs)
                break
        else:
            if rhs:
                raise ValueError("inconsistent keycode equations")
    sol = 0
    for p in sorted(pivots):
        mask, rhs = pivots[p]
        val = rhs
        for j in range(p):
            if (mask >> j) & 1 and (sol >> j) & 1:
                val ^= 1
        if val:
            sol |= 1 << p
    return sol


def d_of_k(k):
    """Unpack a 40-bit keycode into the four words used by the validator."""
    out = list(DB)
    diff = k ^ BASE
    for j in range(40):
        if (diff >> j) & 1:
            for i in range(4):
                out[i] ^= DCOLS[j][i]
    return out


def f_of_words(ws):
    """Pack the eight validator words into a 40-bit keycode."""
    out = 0
    for wi, w in enumerate(ws):
        for bit in range(16):
            if (w >> bit) & 1:
                out ^= FCOLS[wi][bit]
    return out


def fields(serial):
    w1 = serial % 1000
    serial //= 1000
    w2 = serial % 100
    serial //= 100
    w3 = serial % 100
    serial //= 100
    w4 = serial
    return w1, w2, w3, w4


def keygen(serial):
    w1, w2, w3, w4 = fields(serial)

    def p_of_k(k):
        d = d_of_k(k)
        return f_of_words([d[0], d[1], d[2], d[3], w4, w3, w2, w1])

    p0 = p_of_k(0)
    cols = [p_of_k(1 << j) ^ p0 for j in range(40)]
    rows = []
    for i in range(40):
        mask = 0
        for j in range(40):
            if (cols[j] >> i) & 1:
                mask |= 1 << j
        mask ^= 1 << i
        rows.append((mask, (p0 >> i) & 1))

    # First check: unpacked word 0 must equal 0x33.
    d0 = d_of_k(0)
    dcols = [d_of_k(1 << j)[0] ^ d0[0] for j in range(40)]
    for i in range(16):
        mask = 0
        for j in range(40):
            if (dcols[j] >> i) & 1:
                mask |= 1 << j
        rows.append((mask, ((0x33 >> i) & 1) ^ ((d0[0] >> i) & 1)))

    return solve_linear(rows)


def parse_serial(s):
    s = s.strip()
    if "-" in s:
        parts = s.split("-")
        if len(parts) == 3 and len(parts[1]) == 6 and len(parts[2]) == 3:
            return int(parts[1] + parts[2])
        raise ValueError(f"cannot parse serial {s!r}")
    return int(s, 0)


def main():
    p = argparse.ArgumentParser(description="Mindflight Admin and Utilities keycode generator")
    p.add_argument("serial", help="fileserver serial (decimal, hex, or 707-940910-865)")
    p.add_argument("--hex", action="store_true", help="serial argument is hex")
    args = p.parse_args()
    serial = parse_serial(args.serial) if not args.hex else int(args.serial, 16)
    k = keygen(serial)
    print(k.to_bytes(5, "little").hex().upper())


if __name__ == "__main__":
    main()
