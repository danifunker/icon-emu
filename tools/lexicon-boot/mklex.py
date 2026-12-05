"""Prototype: turn a 5.00 disk (0-based partition starts, as written) into a
LEXICON boot disk: 8 heads, the lexload loader at block 17, and the type-0
kernel + auxi image from sector 32. Tested on a Network386 disk, 2026-12-05,
with --ax 0x0101 --cx 0x0102 (without them the kernel never mounts its root).
See docs/PLAN-icon2.md, task A2.

mklex.py IN OUT LOADER.bin SYSDIR [--ax N] [--cx N] [--heads 8] [--spt 32]
SYSDIR holds boot/icon1_fs_boot and boot/auxi/* extracted from the volume.
The loader is crates/icon-core/src/lexload.asm (assembled: lexload.bin).
"""
import shutil, struct, sys

args = sys.argv[1:]
opt = {"--ax": "0", "--heads": "8", "--spt": "32", "--cx": "0"}
pos = []
i = 0
while i < len(args):
    if args[i] in opt:
        opt[args[i]] = args[i + 1]
        i += 2
    else:
        pos.append(args[i])
        i += 1
src, out, loader_path, sysdir = pos
heads, spt = int(opt["--heads"]), int(opt["--spt"])
ax, cx = int(opt["--ax"], 0), int(opt["--cx"], 0)

LOADER_SECTOR = 16  # block 17
IMAGE_SECTOR = 32

kernel = open(f"{sysdir}/boot/icon1_fs_boot", "rb").read()
auxi = [open(f"{sysdir}/boot/auxi/{n}", "rb").read() for n in ("fs_icon.cfg", "misl.icon1", "icon1_hd.auxi", "icon1_fd.auxi")]
hdr = kernel[:0x40]
load_seg, = struct.unpack_from("<H", hdr, 2)
entry_ip, entry_cs, es_bx_bx, es_bx_es = struct.unpack_from("<HHHH", hdr, 8)

def pad(b):
    return b + bytes(-len(b) % 512)

image = bytearray(pad(kernel[0x40:]))
image[0xFD] = 1  # as the PC loader marks a disk boot at 0060:00FD
for a in auxi:
    assert a[:4] == b"auxi"
    image += pad(a)
nsec = len(image) // 512
assert load_seg * 16 + len(image) <= 0x40000, "image must fit below 256 KB"

shutil.copyfile(src, out)
with open(out, "r+b") as f:
    s0 = bytearray(f.read(512))
    assert s0[0x10] == 2 and s0[0x2F] == 3
    total, = struct.unpack_from("<I", s0, 0x14)
    struct.pack_into("<H", s0, 2, LOADER_SECTOR + 1)
    struct.pack_into("<H", s0, 4, 1)
    s0[0x13] = heads
    struct.pack_into("<I", s0, 0x18, heads * spt)
    struct.pack_into("<H", s0, 0x1C, spt)
    struct.pack_into("<H", s0, 0x1E, 0)
    f.seek(0)
    f.write(s0)
    # The reserved sectors must be free: the first partition starts after them.
    starts = [struct.unpack_from("<I", s0, 0x1BE + 16 * k + 8)[0] for k in range(4) if s0[0x1BE + 16 * k + 4]]
    assert IMAGE_SECTOR + nsec < min(starts) - 1, (nsec, starts)
    ld = bytearray(open(loader_path, "rb").read())
    assert ld[3:11] == b"LEXLOAD1"
    struct.pack_into("<12H", ld, 0x0B, IMAGE_SECTOR, nsec, load_seg, heads * spt, spt, 0,
                     entry_ip, entry_cs, es_bx_bx, es_bx_es, ax, cx)
    f.seek(LOADER_SECTOR * 512)
    f.write(pad(bytes(ld)))
    f.seek(IMAGE_SECTOR * 512)
    f.write(image)
print(f"image {nsec} sectors at {IMAGE_SECTOR}; entry {entry_cs:04X}:{entry_ip:04X} ES:BX {es_bx_es:04X}:{es_bx_bx:04X}; "
      f"geometry {heads}x{spt}, {total} sectors")
