#!/usr/bin/env python3
"""Curriculum Crosswords 3.2 keycode generator.

The program /school_board/tandocwv3eeng checks a 10-hex-digit keycode
(5 bytes) against the fileserver serial number.  The keycode is a
40-bit value split into four 10-bit words (w8,w7,w6,w5).  w8 must equal
0x35; the remaining bits are a fixed point of the pack/unpack routines
in the executable.

Usage:
  python3 scripts/crosswords_keygen.py 940910865
  python3 scripts/crosswords_keygen.py 707-940910-865
  python3 scripts/crosswords_keygen.py --hex 0x38152911
"""

import argparse
import sys

# Base values for the unpack routine (w8,w7,w6-0x56,w5) at input 0.
UNPACK_BASE = [0, 0, 0, 0]

# For each input bit j (0..39), the XOR delta applied to each output word.
UNPACK_COLS = [
    [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0],
    [0, 0, 0, 1], [0, 0, 1, 0], [0, 1, 0, 0], [1, 0, 0, 0],
    [0, 0, 0, 0], [0, 0, 0, 0], [0, 4, 0, 0], [4, 0, 0, 0],
    [0, 0, 0, 2], [0, 0, 2, 0], [0, 2, 0, 0], [2, 0, 0, 0],
    [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0],
    [0, 16, 0, 0], [16, 0, 0, 0], [0, 8, 0, 0], [8, 0, 0, 0],
    [0, 0, 0, 0], [0, 0, 0, 0], [0, 64, 0, 0], [64, 0, 0, 0],
    [0, 0, 0, 4], [0, 0, 4, 0], [0, 32, 0, 0], [32, 0, 0, 0],
    [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0],
    [0, 0, 0, 8], [0, 0, 8, 0], [0, 128, 0, 0], [128, 0, 0, 0],
]

# Pack routine contributions: (word index 0..7, bit) -> 40-bit output mask.
PACK_COLS = {
    (0, 0): 0x1, (0, 1): 0x200, (0, 2): 0x100, (0, 3): 0x80000,
    (0, 4): 0x10000, (0, 5): 0x1000000, (0, 6): 0x100000000,
    (1, 0): 0x2, (1, 1): 0x20000, (1, 2): 0x2000000, (1, 3): 0x200000000,
    (2, 0): 0x4, (2, 1): 0x40000, (2, 2): 0x400000000,
    (3, 0): 0x8, (3, 1): 0x800000000,
    (4, 0): 0x10, (4, 1): 0x1000, (4, 2): 0x10000000, (4, 3): 0x1000000000,
    (5, 0): 0x20, (5, 1): 0x2000, (5, 2): 0x20000000, (5, 3): 0x2000000000,
    (6, 0): 0x40, (6, 1): 0x4000, (6, 2): 0x400, (6, 3): 0x400000,
    (6, 4): 0x100000, (6, 5): 0x40000000, (6, 6): 0x4000000, (6, 7): 0x4000000000,
    (7, 0): 0x80, (7, 1): 0x8000, (7, 2): 0x800, (7, 3): 0x800000,
    (7, 4): 0x200000, (7, 5): 0x80000000, (7, 6): 0x8000000, (7, 7): 0x8000000000,
}


def unpack_v(k):
    """Unpack 40-bit keycode into [w8, w7, v6, v5] (v6 = w6 - 0x56)."""
    out = list(UNPACK_BASE)
    for j in range(40):
        if (k >> j) & 1:
            for i in range(4):
                out[i] ^= UNPACK_COLS[j][i]
    return out


def pack(w1, w2, w3, w4, v5, v6, v7, w8):
    """Pack eight words into the 40-bit keycode."""
    ws = [w1, w2, w3, w4, v5, v6, v7, w8]
    out = 0
    for wi, w in enumerate(ws):
        for bit in range(16):
            if (w >> bit) & 1:
                out ^= PACK_COLS.get((wi, bit), 0)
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


def keygen(serial):
    w1, w2, w3, w4 = fields(serial)

    def p_of_k(k):
        w8, w7, v6, v5 = unpack_v(k)
        return pack(w1, w2, w3, w4, v5, v6, w7, w8)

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

    # First check: w8 must equal 0x35.
    w8_0 = unpack_v(0)[0]
    w8_cols = [unpack_v(1 << j)[0] ^ w8_0 for j in range(40)]
    for i in range(8):
        mask = 0
        for j in range(40):
            if (w8_cols[j] >> i) & 1:
                mask |= 1 << j
        rows.append((mask, ((0x35 >> i) & 1) ^ ((w8_0 >> i) & 1)))

    return solve_to_bytes(solve_linear(rows))


def solve_to_bytes(k):
    return k.to_bytes(5, "little")


def parse_serial(s):
    s = s.strip()
    if "-" in s:
        parts = s.split("-")
        if len(parts) == 3 and len(parts[1]) == 6 and len(parts[2]) == 3:
            return int(parts[1] + parts[2])
        raise ValueError(f"cannot parse serial {s!r}")
    return int(s, 0)


def main():
    p = argparse.ArgumentParser(description="Curriculum Crosswords 3.2 keycode generator")
    p.add_argument("serial", help="fileserver serial (decimal, hex, or 707-940910-865)")
    p.add_argument("--hex", action="store_true", help="serial argument is hex")
    args = p.parse_args()
    serial = parse_serial(args.serial) if not args.hex else int(args.serial, 16)
    k = keygen(serial)
    print(k.hex().upper())


if __name__ == "__main__":
    main()
