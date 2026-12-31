#!/usr/bin/env python3
"""English 1 (1990) keycode generator.

English 1 stores an 18-byte permissions record in
/p.ep/l.config/screen/layout.  The record is nine little-endian 16-bit
words:

    w0  release date       (encoded YYMMDD, see below)
    w1  activate date
    w2  deactivate date    (expiry)
    w3  install date
    w4  last-used date     (updated by the program)
    w5  code1
    w6  code2
    w7  serial low word
    w8  serial high word

A date word is encoded as ((year - 80) << 12) | (month << 8) | (day << 1).
The serial number is the ICON fileserver serial string, e.g.
707-940910-865, packed into w7/w8 as described in serial_words().

The validator computes

    checksum = f3d0(w0) ^ f449(w1) ^ f3d0(w2) ^ f449(w3)
               ^ f3d0(w7) ^ f449(w8)

and requires (checksum ^ ((code1 << 16) | code2)) to be non-zero.
The low three bits of that XOR are the permission flags
(e=1, d=2, t=4).  The installer (inst_perm) writes the record with
w5=code1 and w6=code2.

Usage:
  python3 scripts/english1_keycode.py --serial 707-940910-865 \
      --deactivate 951130 --flags t
  python3 scripts/english1_keycode.py --serial 940910865 \
      --release 891130 --activate 891130 --install 891130 \
      --deactivate 951130 --flags edt
"""

import argparse

# Instruction streams for the two 16-bit bit-mixing routines used by the
# validator (0x3D0 and 0x449 in inst_perm/ll_task).
F3D0_INS = [
    "rcl bx,1", "rcl ah,1", "rcl bx,1", "rcl dh,1",
    "rcl bx,1", "rcl al,1", "rcl bx,1", "rcl dl,1",
    "clc", "rcl ah,1", "rcl dh,1", "rcl al,1", "rcl dl,1",
    "rcl bx,1", "rcl ah,1", "rcl bx,1", "rcl dh,1",
    "rcl bx,1", "rcl al,1", "rcl bx,1", "rcl dl,1",
    "clc", "rcl ah,1", "rcl dh,1", "rcl al,1", "rcl dl,1",
    "rcl bx,1", "rcl ah,1", "rcl bx,1", "rcl dh,1",
    "rcl bx,1", "rcl al,1", "rcl bx,1", "rcl dl,1",
    "clc", "rcl ah,1", "rcl dh,1", "rcl al,1", "rcl dl,1",
    "rcl bx,1", "rcl ah,1", "rcl bx,1", "rcl dh,1",
    "rcl bx,1", "rcl al,1", "rcl bx,1", "rcl dl,1",
    "clc", "rcl ah,1", "rcl dh,1", "rcl al,1", "rcl dl,1",
    "rol ax,1", "rol dx,1", "rol ax,1", "rol dx,1",
]

F449_INS = [
    "rcl bx,1", "rcl ah,1", "rcl bx,1", "rcl dh,1",
    "rcl bx,1", "rcl al,1", "rcl bx,1", "rcl dl,1",
    "clc", "rcl ah,1", "rcl dh,1", "rcl al,1", "rcl dl,1",
    "rcl bx,1", "rcl ah,1", "rcl bx,1", "rcl dh,1",
    "rcl bx,1", "rcl al,1", "rcl bx,1", "rcl dl,1",
    "clc", "rcl ah,1", "rcl dh,1", "rcl al,1", "rcl dl,1",
    "rcl bx,1", "rcl ah,1", "rcl bx,1", "rcl dh,1",
    "rcl bx,1", "rcl al,1", "rcl bx,1", "rcl dl,1",
    "clc", "rcl ah,1", "rcl dh,1", "rcl al,1", "rcl dl,1",
    "rcl bx,1", "rcl ah,1", "rcl bx,1", "rcl dh,1",
    "rcl bx,1", "rcl al,1", "rcl bx,1", "rcl dl,1",
    "clc", "rcl ah,1", "rcl dh,1", "rcl al,1", "rcl dl,1",
    "ror ax,1", "ror dx,1",
]


def _sim(ins, arg):
    ax = 0
    dx = 0
    bx = arg & 0xFFFF
    cf = 0

    def rcl(reg, width):
        nonlocal cf
        msb = (reg >> (width - 1)) & 1
        reg = ((reg << 1) | cf) & ((1 << width) - 1)
        cf = msb
        return reg

    def rol(reg, width):
        nonlocal cf
        msb = (reg >> (width - 1)) & 1
        reg = ((reg << 1) | msb) & ((1 << width) - 1)
        cf = msb
        return reg

    def ror(reg, width):
        nonlocal cf
        lsb = reg & 1
        reg = (reg >> 1) | (lsb << (width - 1))
        cf = lsb
        return reg

    for t in ins:
        if t == "rcl bx,1":
            bx = rcl(bx, 16)
        elif t == "rcl ah,1":
            ah = (ax >> 8) & 0xFF
            ah = rcl(ah, 8)
            ax = (ax & 0x00FF) | (ah << 8)
        elif t == "rcl dh,1":
            dh = (dx >> 8) & 0xFF
            dh = rcl(dh, 8)
            dx = (dx & 0x00FF) | (dh << 8)
        elif t == "rcl al,1":
            al = ax & 0xFF
            al = rcl(al, 8)
            ax = (ax & 0xFF00) | al
        elif t == "rcl dl,1":
            dl = dx & 0xFF
            dl = rcl(dl, 8)
            dx = (dx & 0xFF00) | dl
        elif t == "clc":
            cf = 0
        elif t == "rol ax,1":
            ax = rol(ax, 16)
        elif t == "rol dx,1":
            dx = rol(dx, 16)
        elif t == "ror ax,1":
            ax = ror(ax, 16)
        elif t == "ror dx,1":
            dx = ror(dx, 16)
    return (dx << 16) | ax


def f3d0(x):
    return _sim(F3D0_INS, x)


def f449(x):
    return _sim(F449_INS, x)


def date_word(year, month, day):
    if not 80 <= year <= 95:
        raise ValueError("year must be 80-95")
    if not 1 <= month <= 12:
        raise ValueError("month must be 1-12")
    if not 1 <= day <= 31:
        raise ValueError("day must be 1-31")
    return ((year - 80) << 12) | (month << 8) | (day << 1)


def parse_date(s):
    s = s.strip()
    if len(s) == 6 and s.isdigit():
        return date_word(int(s[0:2]), int(s[2:4]), int(s[4:6]))
    parts = s.replace("/", "-").split("-")
    if len(parts) == 3:
        y, m, d = int(parts[0]), int(parts[1]), int(parts[2])
        if y < 100:
            y += 1900
        return date_word(y % 100, m, d)
    raise ValueError(f"cannot parse date {s!r}; use YYMMDD or YYYY-MM-DD")


def serial_words(serial):
    """Pack an ICON fileserver serial into the two record words.

    Accepts a string like 707-940910-865 (prefix, YYMMDD, sequence) or an
    integer.  The display routine decodes w7/w8 as:

        arg1 = (w7 >> 8) & 0xF
        arg2 = (w7 >> 12) & 0xF
        arg3 = ((w7 >> 4) & 0xF) + 0x50
        arg4 = w7 & 0xF
        arg5 = (w8 >> 10) & 0x1F
        arg6 = w8 & 0x3FF

    and prints them as "%d%02d-%02d%02d%02d-%03d".
    """
    if isinstance(serial, str):
        s = serial.strip()
        if "-" in s:
            parts = s.split("-")
            if len(parts) == 3:
                prefix = int(parts[0])
                date = parts[1]
                seq = int(parts[2])
                if len(date) != 6:
                    raise ValueError("serial date must be YYMMDD")
                yy = int(date[0:2])
                mm = int(date[2:4])
                dd = int(date[4:6])
                arg1 = prefix // 100
                arg2 = prefix % 100
                if not 0 <= arg1 <= 0xF:
                    raise ValueError("serial prefix high digit must fit in 4 bits")
                if not 0 <= arg2 <= 0xF:
                    raise ValueError("serial prefix low digits must fit in 4 bits")
                if not 80 <= yy <= 95:
                    raise ValueError("serial year must be 80-95")
                if not 0 <= mm <= 0xF:
                    raise ValueError("serial month must fit in 4 bits")
                if not 0 <= dd <= 0x1F:
                    raise ValueError("serial day must fit in 5 bits")
                if not 0 <= seq <= 0x3FF:
                    raise ValueError("serial sequence must fit in 10 bits")
                w7 = (arg2 << 12) | (arg1 << 8) | ((yy - 0x50) << 4) | mm
                w8 = (dd << 10) | seq
                return w7, w8
        serial = int(s, 0)
    serial = int(serial)
    # Integer form: split into decimal chunks as in the other titles.
    c1 = serial % 1000
    c2 = (serial // 1000) % 100
    c3 = (serial // 100000) % 100
    c4 = serial // 10000000
    w7 = ((c4 & 0xF) << 12) | ((c3 & 0xF) << 8) | ((c2 & 0xF) << 4) | (c1 & 0xF)
    w8 = ((c2 & 0x1F) << 10) | (c1 & 0x3FF)
    return w7, w8


def serial_from_words(w7, w8):
    """Decode w7/w8 back to the display fields (for verification)."""
    a1 = (w7 >> 8) & 0xF
    a2 = (w7 >> 12) & 0xF
    a3 = ((w7 >> 4) & 0xF) + 0x50
    a4 = w7 & 0xF
    a5 = (w8 >> 10) & 0x1F
    a6 = w8 & 0x3FF
    return a1, a2, a3, a4, a5, a6


def checksum(w):
    return (f3d0(w[0]) ^ f449(w[1]) ^ f3d0(w[2]) ^ f449(w[3]) ^
            f3d0(w[7]) ^ f449(w[8]))


def make_codes(serial, release, activate, deactivate, install, flags):
    w7, w8 = serial_words(serial)
    w = [0] * 9
    w[0] = parse_date(release)
    w[1] = parse_date(activate)
    w[2] = parse_date(deactivate)
    w[3] = parse_date(install)
    w[4] = 0
    w[5] = 0
    w[6] = 0
    w[7] = w7
    w[8] = w8
    cs = checksum(w)
    target = flags & 7
    if target == 0:
        target = 8
    value = cs ^ target
    w[5] = (value >> 16) & 0xFFFF
    w[6] = value & 0xFFFF
    return w, w[5], w[6]


def verify(w, flags, current=None):
    """Mirror the validator's checks and return (ok, returned_flags)."""
    if current is None:
        current = date_word(94, 12, 31)
    if w[4] > current:
        return False, None
    if w[1] > current:
        return False, None
    if w[2] < current:
        return False, None
    if w[3] > current:
        return False, None
    if w[3] > w[2]:
        return False, None
    if w[3] < w[0]:
        return False, None
    if w[1] < w[0]:
        return False, None
    if w[2] < w[0]:
        return False, None
    cs = checksum(w)
    value = (w[5] << 16) | w[6]
    x = cs ^ value
    if (x & 0xFFF8) == 0 and (x & 7) == 0:
        return False, None
    return True, x & 7


def main():
    ap = argparse.ArgumentParser(description="English 1 keycode generator")
    ap.add_argument("serial", nargs="?", help="fileserver serial, e.g. 707-940910-865")
    ap.add_argument("--serial", dest="serial_opt", help="fileserver serial")
    ap.add_argument("--release", default="891130", help="release date YYMMDD (default 891130)")
    ap.add_argument("--activate", default="891130", help="activate date YYMMDD (default 891130)")
    ap.add_argument("--deactivate", "--expiry", dest="deactivate", default="951130",
                    help="deactivate/expiry date YYMMDD (default 951130)")
    ap.add_argument("--install", default="891130", help="install date YYMMDD (default 891130)")
    ap.add_argument("--flags", default="t", help="permission flags: any of e,d,t (default t)")
    ap.add_argument("--verify", action="store_true", help="verify the generated record")
    args = ap.parse_args()
    serial = args.serial_opt or args.serial
    if not serial:
        ap.error("serial number required")
    flags = 0
    for ch in args.flags:
        if ch == "e":
            flags |= 1
        elif ch == "d":
            flags |= 2
        elif ch == "t":
            flags |= 4
        else:
            ap.error(f"unknown flag {ch!r}")
    w, code1, code2 = make_codes(serial, args.release, args.activate,
                                 args.deactivate, args.install, flags)
    print(f"code1 = {code1:04x}")
    print(f"code2 = {code2:04x}")
    print(f"keycode = {code1:04x}{code2:04x}")
    if args.verify:
        ok, got = verify(w, flags)
        print(f"verify: ok={ok} flags={got} (expected {flags})")


if __name__ == "__main__":
    main()
