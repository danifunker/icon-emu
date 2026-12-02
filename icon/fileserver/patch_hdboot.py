"""Patch an ICON 4.10.05 /boot/hd_boot so the fileserver kernel serves int 6Ch
(large-model far calls), which ws_boot has and hd_boot had compiled out.

usage: python3 -I icon/fileserver/patch_hdboot.py hd_boot ws_boot out_hd_boot
"""
import struct, sys

KBASE = 0x2C0           # kernel CS offset 0 in the image
HD_KCODE = 0x6D50       # hd_boot kernel code size (0x6D5 paragraphs)
WS_HANDLER = (0x5CBB, 0x5E6E)   # int 6Ch handler in ws_boot's kernel
DEFAULT_TRAP = 0x01DC   # kernel's "SHARED LIBRARY NOT MOUNTED" handler (both kernels)
STUB = 0x5C4B           # hd_boot's empty stand-in for the installer, called at kern:222F


def unrle(d, i=0x180):
    o = bytearray()
    while True:
        b = d[i]; i += 1
        if b == 0x9D:
            n = d[i]; i += 1
            if n == 0: o.append(0x9D)
            elif n == 1: return bytes(o), i
            else: o.extend(b'\0' * n)
        else:
            o.append(b)


def rle(o):
    out = bytearray(); i = 0
    while i < len(o):
        b = o[i]
        if b == 0:
            j = i
            while j < len(o) and o[j] == 0 and j - i < 255: j += 1
            n = j - i
            if n >= 2: out += bytes([0x9D, n]); i = j; continue
            out.append(0); i += 1; continue
        if b == 0x9D: out += b'\x9d\x00'
        else: out.append(b)
        i += 1
    return bytes(out + b'\x9d\x01')


def rel16(frm_next, to):
    return struct.pack('<h', (to - frm_next + 0x8000) % 0x10000 - 0x8000)


hd_file = open(sys.argv[1], 'rb').read()
ws_file = open(sys.argv[2], 'rb').read()
hd, end = unrle(hd_file)
ws, _ = unrle(ws_file)
assert end == len(hd_file), "data after the end marker"
assert unrle(hd_file[:0x180] + rle(hd))[0] == hd, "RLE round trip"
assert hd[KBASE + STUB:KBASE + STUB + 7] == bytes.fromhex('558bec8be55dc3'), "stub not found"
assert struct.unpack_from('<H', hd, 0x138 + 0xE)[0] * 16 == HD_KCODE

# --- new code, placed at kernel offset HD_KCODE (right after the old code) ---
K = HD_KCODE
handler_off = K + 0x20
h = bytearray(ws[KBASE + WS_HANDLER[0]:KBASE + WS_HANDLER[1]])
hbase = WS_HANDLER[0]
err_off = handler_off + len(h)          # ERR: jmp DEFAULT_TRAP
# slow-path helper calls (overlay modes) -> ERR
for at in (0x5D11, 0x5D37, 0x5D63, 0x5DA3, 0x5DFA, 0x5E3A):
    i = at - hbase
    assert h[i] == 0xE8
    h[i + 1:i + 3] = rel16(handler_off + i + 3, err_off)
# error exit "call 6E53 / ret" -> "pop ax / jmp DEFAULT_TRAP"
i = 0x5E6A - hbase
assert h[i:i + 4] == bytes.fromhex('e8e60fc3')
h[i:i + 4] = b'\x58\xe9' + rel16(handler_off + i + 4, DEFAULT_TRAP)

inst = bytearray()
inst += b'\xfa\x06\x31\xc0\x8e\xc0'                                   # cli; push es; xor ax,ax; mov es,ax
inst += b'\x26\xc7\x06\xb0\x01' + struct.pack('<H', handler_off)      # mov word [es:01B0],handler
inst += b'\x26\x8c\x0e\xb2\x01'                                       # mov [es:01B2],cs
inst += b'\x07\xfb\xc3'                                               # pop es; sti; ret
assert len(inst) <= 0x20
blob = bytes(inst).ljust(0x20, b'\x90') + bytes(h)
blob += b'\xe9' + rel16(err_off + 3, DEFAULT_TRAP)
blob = blob.ljust((len(blob) + 15) // 16 * 16, b'\x90')
N = len(blob) // 16

img = bytearray(hd[:KBASE + K] + blob + hd[KBASE + K:])
# stub -> call installer
s = KBASE + STUB
img[s:s + 7] = b'\xe8' + rel16(STUB + 3, K) + b'\xc3\x90\x90\x90'
# layout: kernel code grows by N paragraphs, everything after moves up by N
struct.pack_into('<H', img, 0x138 + 0xE, struct.unpack_from('<H', img, 0x138 + 0xE)[0] + N)
for t in range(1, 6):
    o = 0x138 + 0x40 * t + 0x8
    struct.pack_into('<H', img, o, struct.unpack_from('<H', img, o)[0] + N)
for o in (0x6, 0xA, 0xE, 0x12, 0x16):
    struct.pack_into('<H', img, o, struct.unpack_from('<H', img, o)[0] + N)

# rebuild the boot file
body = rle(bytes(img))
out = bytearray(hd_file[:0x180]) + body
size = len(out) - 0x40
for base in (0x0, 0x140):
    struct.pack_into('<H', out, base + 0x16, size & 0xFFFF)
    struct.pack_into('<H', out, base + 0x18, size >> 16)
struct.pack_into('<H', out, 0x152, sum(img) & 0xFFFF)
struct.pack_into('<H', out, 0x12, sum(out[0x40:]) & 0xFFFF)
open(sys.argv[3], 'wb').write(out)
assert unrle(bytes(out))[0] == bytes(img)
print(f"added {N} paragraphs; handler at kern:{handler_off:04X}, ERR at {err_off:04X}; "
      f"file {len(hd_file)} -> {len(out)} bytes")
