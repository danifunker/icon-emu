#!/usr/bin/env python3
"""Extract the Pursuit of Knowledge (1990) pkv1.lza archive.

Archive entry format (no global header):
  filename terminated by 0x1E
  4-byte little-endian uncompressed length
  RLE-compressed data

RLE escape byte is 0xE4.  On 0xE4, the next byte is the repeated value and
the following byte is the repeat count; the value is written count times.
All other bytes are literal.

Usage:
  python3 scripts/pursuit_extract.py pkv1.lza OUTDIR
"""

import argparse
import os
import struct


def extract(archive_path: str, outdir: str):
    data = open(archive_path, "rb").read()
    off = 0
    count = 0
    while off < len(data):
        end = data.find(b"\x1e", off)
        if end < 0:
            raise ValueError(f"unterminated filename at 0x{off:X}")
        name = data[off:end].decode("latin1")
        off = end + 1
        if off + 4 > len(data):
            raise ValueError(f"short length field for {name!r}")
        length = struct.unpack_from("<I", data, off)[0]
        off += 4
        out = bytearray()
        while len(out) < length:
            if off >= len(data):
                raise ValueError(f"truncated data for {name!r}")
            b = data[off]
            off += 1
            if b != 0xE4:
                out.append(b)
            else:
                if off + 2 > len(data):
                    raise ValueError(f"truncated RLE escape for {name!r}")
                value = data[off]
                repeat = data[off + 1]
                off += 2
                out.extend([value] * repeat)
        if len(out) != length:
            raise ValueError(f"{name!r}: declared {length}, decoded {len(out)}")
        path = os.path.join(outdir, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(out)
        count += 1
    print(f"extracted {count} files to {outdir}")


def main():
    p = argparse.ArgumentParser(description="Extract a Pursuit of Knowledge pkv1.lza archive")
    p.add_argument("archive", help="pkv1.lza file")
    p.add_argument("outdir", help="output directory")
    args = p.parse_args()
    extract(args.archive, args.outdir)


if __name__ == "__main__":
    main()
