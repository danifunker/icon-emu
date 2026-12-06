"""Patch an ICON 4.10.05 /boot/hd_boot, already patched by patch_hdboot.py, so
the fileserver's console driver serves int 10h (the PC video BIOS calls that
QDOS's MS-DOS prints through), which ws_boot's driver has and hd_boot's had
compiled out.

usage: python3 -I icon/fileserver/patch_int10.py hd_boot ws_boot out_hd_boot

hd_boot is the output of patch_hdboot.py (MD5 cd2ad3e3e21079e43478c71c30fdfa05);
ws_boot is the 4.10.05 one (MD5 0a5474ce17ea2fbc09e53cdb364cd457). The result
has MD5 75612296ad88604d5e2d0d66e64eabbb. derive_int10.py, which needs ndisasm,
works the FIX table out again from the two files.
"""
import struct, sys

KBASE, STUB = 0x2C0, 0x5C4B   # as in patch_hdboot.py: hd_boot's patched stub
T = 2                         # task 2, the device admin (console driver)
WS_CODE, WS_DATA = 0x6A30, 0x3A30
HD_CODE, HD_DATA = 0x5CF0, 0x5910
WS_FNV, HD_FNV = 0xCCEF9EC9, 0x7621F77A   # FNV-1a of each driver's code
BLK = (0x3D91, 0x4ABF)        # ws: the int 10h module hd_boot's driver lacks
HANDLER = 0x4323              # ws: its entry
HD_HOOK = 0x2C70              # hd init: "mov [016A],cs", after the other vectors
SWITCH = (0x392, 7)           # ws data: the module's switch table (7 code pointers)
STACK, SAVE = 0x200, 8        # new data: the module's private stack, then its 4 words
NEW = HD_CODE                 # the module goes right after hd's driver code
DB = NEW - BLK[0]

# Words to write into the copied module (offset in the module, value): its
# calls into the rest of the driver re-aimed at hd's copies of those routines,
# its jump tables and code constants moved by DB, and its data addresses
# mapped to hd's driver data (the console table 1FA9 -> 3FBF, the switch
# table 0392 -> 5910, the stack top / save words 30F2.. -> 5B20..).
FIX = [
    (0x001, 0xA334), (0x041, 0xE0D2), (0x087, 0xE7B9), (0x08D, 0xA2B3), (0x090, 0xA2A5), (0x155, 0xDFBE),
    (0x1B2, 0xE6E7), (0x1F1, 0xE64F), (0x1F7, 0xA149), (0x201, 0xE63F), (0x207, 0xA139), (0x20A, 0xA12B),
    (0x22B, 0xE0AC), (0x24E, 0xA0F2), (0x251, 0xA0E4), (0x2D8, 0xDE3B), (0x337, 0xE562), (0x361, 0xE4DF),
    (0x367, 0x9FD9), (0x371, 0xE4CF), (0x377, 0x9FC9), (0x37A, 0x9FBB), (0x3A7, 0x9F99), (0x3AA, 0x9F8B),
    (0x3C7, 0x9F79), (0x3EC, 0x9F54), (0x3EF, 0x9F46), (0x416, 0xE483), (0x42B, 0xE415), (0x431, 0x9F0F),
    (0x434, 0x9F01), (0x443, 0xE482), (0x449, 0x9EF7), (0x459, 0xE49C), (0x45F, 0x9EE1), (0x462, 0x9ED3),
    (0x4C7, 0x9E79), (0x4CA, 0x9E6B), (0x4E7, 0x9E59), (0x4EA, 0x9E4B), (0x4FF, 0xDF87), (0x505, 0x9E3B),
    (0x508, 0x9E2D), (0x522, 0xE01F), (0x54F, 0xE2F1), (0x558, 0x9DE8), (0x55A, 0x5CF0), (0x55C, 0x5D7F),
    (0x55E, 0x5EF9), (0x560, 0x5F40), (0x562, 0x6069), (0x564, 0x6099), (0x566, 0x60DE), (0x568, 0x6123),
    (0x56A, 0x6151), (0x56C, 0x61B9), (0x56E, 0x61D9), (0x570, 0x61F7), (0x572, 0x6357), (0x574, 0x6389),
    (0x576, 0x638F), (0x578, 0x63D4), (0x57A, 0x6814), (0x57C, 0x63F7), (0x57E, 0x6402), (0x580, 0x6462),
    (0x582, 0x64C2), (0x584, 0x6524), (0x586, 0x662E), (0x588, 0x680E), (0x58A, 0x6814), (0x58C, 0x6814),
    (0x58E, 0x670A), (0x590, 0x67EE), (0x5B7, 0x3FBF), (0x5DC, 0x5B26), (0x5E2, 0x5B26), (0x5F4, 0x624A),
    (0x5F8, 0x6262), (0x614, 0x5B22), (0x618, 0x5B20), (0x61F, 0x5B20), (0x629, 0x5B24), (0x62C, 0x3FBF),
    (0x63C, 0x5B26), (0x646, 0x6262), (0x64A, 0x6282), (0x65D, 0x5B20), (0x661, 0x5B22), (0x668, 0x9CCD),
    (0x66C, 0x5B26), (0x66F, 0x5B24), (0x682, 0xE3F4), (0x691, 0xE1AF), (0x697, 0x9CA9), (0x69A, 0x9C9B),
    (0x69D, 0x9CA3), (0x6A0, 0x9C95), (0x6A4, 0x5B26), (0x6A7, 0x5B24), (0x6AD, 0xE1EC), (0x6DC, 0xE164),
    (0x6E2, 0x9C5E), (0x6E5, 0x9C50), (0x6E9, 0x5B26), (0x6EC, 0x5B24), (0x705, 0x9C3B), (0x708, 0x9C2D),
    (0x70B, 0x5B24), (0x710, 0x9C30), (0x713, 0x9C22), (0x717, 0x5B26), (0x71A, 0x5B24), (0x720, 0xE179),
    (0x763, 0xE438), (0x76A, 0xE0D6), (0x770, 0x9BD0), (0x773, 0x9BC2), (0x777, 0x5B26), (0x77A, 0x5B24),
    (0x780, 0xE119), (0x7C3, 0xE3D8), (0x7CA, 0xE076), (0x7D0, 0x9B70), (0x7D3, 0x9B62), (0x7DB, 0x5B26),
    (0x7DE, 0x5B24), (0x7F7, 0xDB7D), (0x80D, 0x9B33), (0x832, 0x9B0E), (0x835, 0x9B00), (0x83D, 0x5B26),
    (0x840, 0x5B24), (0x8C8, 0xD84B), (0x924, 0xD7EF), (0x936, 0xDF0A), (0x93C, 0x9A04), (0x93F, 0x99F6),
    (0x947, 0x5B26), (0x94A, 0x5B24), (0x9A6, 0xD76D), (0xA00, 0xD713), (0xA12, 0xDE2E), (0xA18, 0x9928),
    (0xA1B, 0x991A), (0xA1F, 0x5B26), (0xA22, 0x5B24), (0xA2F, 0xCC98), (0xA32, 0x990E), (0xA36, 0xDE63),
    (0xA5D, 0xDDE3), (0xA63, 0x98DD), (0xA67, 0xDE32), (0xA76, 0xDF0B), (0xA85, 0xDDBB), (0xA8B, 0x98B5),
    (0xA8F, 0xDE0A), (0xA9A, 0xDDA6), (0xAA0, 0x98A0), (0xAA8, 0xD5ED), (0xABF, 0xDEC2), (0xADE, 0xDD62),
    (0xAE4, 0x985C), (0xAEA, 0x5910), (0xAFC, 0x9844), (0xAFF, 0x9836), (0xB03, 0x5B26), (0xB06, 0x5B24),
    (0xB1C, 0x9824), (0xB1F, 0x9816), (0xB22, 0x981E), (0xB25, 0x9810), (0xB2D, 0x5B26), (0xB30, 0x5B24),
    (0xB4C, 0x69A9), (0xBA8, 0xD56B), (0xBCE, 0xD545), (0xBF4, 0xD51F), (0xC1D, 0x9723),
]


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


def u16(b, o): return struct.unpack_from('<H', b, o)[0]
def p16(b, o, v): struct.pack_into('<H', b, o, v & 0xFFFF)
def rel16(nxt, to): return struct.pack('<h', (to - nxt + 0x8000) % 0x10000 - 0x8000)


def fnv(b):
    h = 0x811C9DC5
    for x in b: h = ((h ^ x) * 0x01000193) & 0xFFFFFFFF
    return h


def task(img):
    o = 0x138 + 0x40 * T
    return o, 0x100 + u16(img, o + 8) * 16, u16(img, o + 0xE) * 16, u16(img, o + 0x10) * 16


hd_file = open(sys.argv[1], 'rb').read()
ws_file = open(sys.argv[2], 'rb').read()
hd, end = unrle(hd_file)
ws, _ = unrle(ws_file)
assert end == len(hd_file), "data after the end mark"
assert hd[KBASE + STUB] == 0xE8, "run patch_hdboot.py first"
ho, hs, hcl, hdl = task(hd)
wo, wss, wcl, wdl = task(ws)
assert (hcl, hdl) == (HD_CODE, HD_DATA), "already patched, or not the 4.10.05 hd_boot"
assert (wcl, wdl) == (WS_CODE, WS_DATA), "not the 4.10.05 ws_boot"
H, W, WD = hd[hs:hs + hcl], ws[wss:wss + wcl], ws[wss + wcl:wss + wcl + wdl]
assert fnv(H) == HD_FNV, "not the 4.10.05 hd_boot's console driver"
assert fnv(W) == WS_FNV, "not the 4.10.05 ws_boot's console driver"

blk = bytearray(W[BLK[0]:BLK[1]])
for o, v in FIX:
    p16(blk, o, v)
stub_off = NEW + len(blk)
stub = bytes.fromhex('8c0e6a01')                                   # mov [016A],cs
stub += b'\xc7\x06\x40\x00' + struct.pack('<H', HANDLER + DB)       # mov word [0040],handler
stub += bytes.fromhex('8c0e4200c3')                                # mov [0042],cs ; ret
new = bytes(blk) + stub
ncode = (len(new) + 15) // 16
code = bytearray(H + new.ljust(ncode * 16, b'\x90'))
code[HD_HOOK:HD_HOOK + 4] = b'\xe8' + rel16(HD_HOOK + 3, stub_off) + b'\x90'

sw = b''.join(struct.pack('<H', u16(WD, SWITCH[0] + 2 * i) + DB) for i in range(SWITCH[1]))
ndata = (16 + STACK + SAVE + 15) // 16
data = (sw.ljust(16, b'\0') + bytes(STACK + SAVE)).ljust(ndata * 16, b'\0')

img = bytearray(hd[:hs] + bytes(code) + hd[hs + hcl:hs + hcl + hdl] + data + hd[hs + hcl + hdl:])
# the driver's code and data grow; the later tasks move up
p16(img, ho + 0xE, u16(img, ho + 0xE) + ncode)
p16(img, ho + 0x10, u16(img, ho + 0x10) + ndata)
for t in range(T + 1, 6):
    o = 0x138 + 0x40 * t + 8
    p16(img, o, u16(img, o) + ncode + ndata)
p16(img, 0xE, u16(img, 0xE) + ncode)                # the driver's data segment
for o in (0x12, 0x16):                              # tasks 3 and 4's data segments
    p16(img, o, u16(img, o) + ncode + ndata)

body = rle(bytes(img))
out = bytearray(hd_file[:0x180]) + body
size = len(out) - 0x40
for base in (0x0, 0x140):
    p16(out, base + 0x16, size & 0xFFFF); p16(out, base + 0x18, size >> 16)
p16(out, 0x152, sum(img))
p16(out, 0x12, sum(out[0x40:]))
open(sys.argv[3], 'wb').write(out)
assert unrle(bytes(out))[0] == bytes(img)
print(f"int 10h module at driver:{NEW:04X}, handler {HANDLER + DB:04X}; +{ncode} code, +{ndata} data paragraphs; "
      f"file {len(hd_file)} -> {len(out)} bytes")
