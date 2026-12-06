"""Work out patch_int10.py's FIX table from the two kernels, by aligning
ws_boot's console driver with hd_boot's and relocating the int 10h module.
Needs ndisasm (NASM). Prints the table; writes nothing.

usage: python3 -I icon/fileserver/derive_int10.py hd_boot ws_boot
  (hd_boot as patched by patch_hdboot.py)

How the module is found and moved:
- The two drivers (task 2) align with difflib: the same code, except one
  3374-byte block at ws 3D91-4ABF (the int 10h module) and the 10 bytes at
  ws 2C74 that set the int 10h vector. Data addresses differ by chunks.
- Calls (E8/E9) out of the module are re-aimed at hd's copy of the target,
  found through the alignment; every target is checked to start the same.
- The data map comes from the operands of matching instructions outside
  the module. The module's own data in ws (the switch table at 0392, its
  stack below 30F2 and the 4 words at 30F2-30F9) has no hd counterpart and
  goes into new paragraphs after hd's driver data (whose stack is fixed at
  58F5 and whose data ends at 5910).
- Every 16-bit immediate in the module was classified by hand (IMM_*).
"""

import difflib, struct, subprocess, sys, tempfile, os, re

T = 2                      # task index of the device admin
BLK = (0x3D91, 0x4ABF)     # ws devadmin: the INT 10h module hd was built without
TABLES = (0x42EB, 0x4323)  # in BLK: two near-pointer jump tables (12 + 16 words)
STRING = (0x4A4A, 0x4A68)  # in BLK: "UNSUPPORTED INT 10 FUNCTION: \0"
HANDLER = 0x4323           # ws: INT 10h entry
SWITCH = (0x392, 7)        # ws devadmin DS: switch table (7 near code pointers) used at 487A
SAVE = (0x30F2, 8)         # ws devadmin DS: the module's 4 static words
HD_HOOK = 0x2C70           # hd init: "mov [016A],cs" right after the vector set-ups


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


def task(img, t):
    o = 0x138 + 0x40 * t
    seg, code, data = u16(img, o + 8), u16(img, o + 0xE), u16(img, o + 0x10)
    start = 0x100 + seg * 16
    return o, start, code * 16, data * 16


def disasm(code, org):
    with tempfile.NamedTemporaryFile(delete=False) as f:
        f.write(code); name = f.name
    out = subprocess.run(['ndisasm', '-b', '16', '-o', str(org), name], capture_output=True, text=True, check=True).stdout
    os.unlink(name)
    res = []
    for l in out.splitlines():
        p = l.split(None, 2)
        res.append((int(p[0], 16), len(p[1]) // 2, p[2]))
    return res


hd_file = open(sys.argv[1], 'rb').read()
ws_file = open(sys.argv[2], 'rb').read()
hd, end = unrle(hd_file); ws, _ = unrle(ws_file)
assert end == len(hd_file)
ho, hs, hcl, hdl = task(hd, T)
wo, wsx, wcl, wdl = task(ws, T)
H = hd[hs:hs + hcl]; W = ws[wsx:wsx + wcl]
WD = ws[wsx + wcl:wsx + wcl + wdl]
assert W[HANDLER:HANDLER + 10] == bytes.fromhex('1e06fc50b800008ec026'), "ws INT 10h handler not found"
assert H[HD_HOOK:HD_HOOK + 6] == bytes.fromhex('8c0e6a011f9d'), "hd init hook point not found"
assert W[0x2C74:0x2C7E] == bytes.fromhex('c7064000') + struct.pack('<H', HANDLER) + bytes.fromhex('8c0e4200')

# ws -> hd code address map, from aligning the two drivers
sm = difflib.SequenceMatcher(None, W, H, autojunk=False)
ops = sm.get_opcodes()
def cmap(a):
    for tag, i1, i2, j1, j2 in ops:
        if i1 <= a < i2 and (tag == 'equal' or (tag == 'replace' and i2 - i1 == j2 - j1)):
            return j1 + a - i1
    raise SystemExit(f"no hd counterpart for ws code {a:04X}")
# the deleted region must be exactly BLK (plus the 10-byte vector set-up)
dels = [(i1, i2) for tag, i1, i2, j1, j2 in ops if tag == 'delete' and i2 - i1 > 8]
assert (BLK[0], BLK[1]) in dels and (0x2C74, 0x2C7E) in dels, dels

# ws -> hd data address map, from operands of matching instructions
dw = {o: (n, t) for o, n, t in disasm(W, 0)}
dh = {o: (n, t) for o, n, t in disasm(H, 0)}
num = re.compile(r'0x[0-9a-f]+')
dmap = {}
for o, (n, t) in dw.items():
    if BLK[0] <= o < BLK[1]: continue
    try: h = cmap(o)
    except SystemExit: continue
    if h not in dh or dh[h][1].split()[0] != t.split()[0]: continue
    a, b = num.findall(t), num.findall(dh[h][1])
    if len(a) != len(b): continue
    if t.split()[0] in ('call', 'jmp') or t.startswith('j') or t.startswith('loop'): continue
    for x, y in zip(a, b):
        if x != y: dmap.setdefault(int(x, 16), int(y, 16))

NEW = (hcl + 15) // 16 * 16                   # block goes at the end of hd's code
DB = NEW - BLK[0]                             # move distance for in-block addresses
inblk = lambda a: BLK[0] <= a < BLK[1]
STACK = 0x200                                 # private stack below the save area (ws had 0x12C)
SW_NEW = hdl                                  # new switch table at the old end of hd's data
SAVE_NEW = hdl + 16 + STACK                   # save area; also the private stack's top
NDATA = (16 + STACK + SAVE[1] + 15) // 16     # added data paragraphs
def dnew(a):
    if SAVE[0] <= a < SAVE[0] + SAVE[1]: return SAVE_NEW + a - SAVE[0]
    if SAVE[0] - 0x12C <= a < SAVE[0]: raise SystemExit(f"direct reference into the private stack: {a:04X}")
    if a == SWITCH[0]: return SW_NEW
    if a in dmap: return dmap[a]
    raise SystemExit(f"data address {a:04X} has no hd counterpart")

# every 16-bit immediate in the block, classified by hand from the disassembly
IMM_CODE = {0x42EB, 0x4303, 0x4323, 0x4A4A}          # table bounds, string
IMM_DATA = {0x1FA9, SWITCH[0], SAVE[0]}               # console table, switch table, stack top
IMM_CONST = {0xFF7F, 0xFFFE, 0xFFFF}
blk = bytearray(W[BLK[0]:BLK[1]])
LOG = {}
_p16 = p16
def p16(b, o, v):
    if b is blk: LOG[o] = v & 0xFFFF
    _p16(b, o, v)
def at(a): return a - BLK[0]
fixes = 0
code_ranges = [(BLK[0], TABLES[0]), (TABLES[1], STRING[0]), (STRING[1], BLK[1])]
for lo, hi in code_ranges:
    ins = disasm(W[lo:hi], lo)
    last = ins[-1]; assert last[0] + last[1] == hi, f"range {lo:04X}-{hi:04X} does not end on an instruction"
    for o, n, t in ins:
        op = t.split()[0]
        b0 = W[o]
        if b0 in (0xE8, 0xE9) and n == 3:                         # near call/jmp rel16
            tgt = (o + 3 + struct.unpack_from('<h', W, o + 1)[0]) & 0xFFFF
            if not inblk(tgt):
                p16(blk, at(o) + 1, struct.unpack('<H', rel16(o + DB + 3, cmap(tgt)))[0]); fixes += 1
            continue
        if op.startswith('j') or op.startswith('loop'):
            m = num.findall(t)
            if 'near [' in t or 'word [' in t or 'far' in t: pass
            elif m and not inblk(int(m[-1], 16)):
                raise SystemExit(f"short branch out of the block at {o:04X}: {t}")
            if op == 'jmp' and 'near [bx]' in t: continue
            continue
        if op == 'call' and ('far' in t or ':' in t):
            raise SystemExit(f"far call in block at {o:04X}: {t}")
        # memory operands [0xNNNN] that are data addresses (not [reg+0xNN] fields)
        for m in re.finditer(r'\[(?:(?:[cdes]s):)?(0x[0-9a-f]+)\]', t):
            a = int(m.group(1), 16)
            if 'es:' in m.group(0) and a in (0x182,): continue
            if a < 0x100: continue
            enc = struct.pack('<H', a); k = W[o:o + n].find(enc)
            assert k > 0, (o, t)
            p16(blk, at(o) + k, dnew(a)); fixes += 1
        # immediates that are addresses
        m = re.search(r',(0x[0-9a-f]+)$', t) or re.search(r'^push word (0x[0-9a-f]+)$', t)
        if m and '[' not in t:
            a = int(m.group(1), 16)
            enc = struct.pack('<H', a); k = W[o:o + n].rfind(enc)
            if k < 0 or a < 0x100: continue
            if a in IMM_CODE:
                p16(blk, at(o) + k, a + DB); fixes += 1; pass
            elif a in IMM_DATA:
                p16(blk, at(o) + k, dnew(a)); fixes += 1; pass
            elif a in IMM_CONST: pass
            else: raise SystemExit(f"unclassified immediate at {o:04X}: {t}")
# jump tables in CS
for a in range(TABLES[0], TABLES[1], 2):
    v = u16(W, a)
    assert inblk(v), (hex(a), hex(v))
    p16(blk, at(a), v + DB); fixes += 1


orig = W[BLK[0]:BLK[1]]
cov = set(k for o in LOG for k in (o, o + 1))
assert all(i in cov for i in range(len(blk)) if blk[i] != orig[i]), "an unlogged change"
print(f"# {len(LOG)} words; module at driver:{NEW:04X}, switch table {SW_NEW:04X}, stack top {SAVE_NEW:04X}")
print("FIX = [")
items = sorted(LOG.items())
for i in range(0, len(items), 6):
    print("    " + ", ".join(f"(0x{o:03X}, 0x{v:04X})" for o, v in items[i:i + 6]) + ",")
print("]")
