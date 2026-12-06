#!/usr/bin/env python3
"""QDOS pseudo-disks (.pf, .ph): plain FAT12 volumes, boot sector first.

    dos_disk.py clean IMG         zero the free clusters and deleted entries
    dos_disk.py make IMG KB DIR   a new pseudo hard disk of KB kilobytes
                                  holding DIR's files and folders
    dos_disk.py put IMG NAME FILE replace the root folder's file NAME with
                                  FILE, which must fit its clusters
    dos_disk.py rm IMG NAME       delete the root folder's file or folder
                                  NAME (a folder with all in it), zeroed

`clean` keeps every file and the boot sector as they are; what was deleted
on the disk before (another school's files, say) is gone afterwards.
`make` writes the layout of the release's own pseudo hard disks (BigSplash.ph:
512-byte sectors, 2 per cluster, one reserved, two FATs, 112 root entries,
media F8h, 4 sectors a track, 2 heads, 1 hidden sector), with DOS 8.3 names
upper-cased; KB must be a multiple of 4. QDOS mounts it with `c=FILE`.
"""
import os
import struct
import sys
import time


class Fat:
    def __init__(self, d):
        self.d = d
        (self.bps, self.spc, res, self.nf, self.nroot, tot, _md, self.spf) = struct.unpack_from('<HBHBHHBH', d, 11)
        self.fat = res * self.bps
        self.root = self.fat + self.nf * self.spf * self.bps
        self.data = self.root + (self.nroot * 32 + self.bps - 1) // self.bps * self.bps
        self.csize = self.spc * self.bps
        self.nclus = (tot * self.bps - self.data) // self.csize
        assert self.nclus < 4085, 'FAT12 only'

    def get(self, n):
        v = struct.unpack_from('<H', self.d, self.fat + n * 3 // 2)[0]
        return v >> 4 if n & 1 else v & 0xFFF

    def set(self, n, v):
        for k in range(self.nf):
            at = self.fat + k * self.spf * self.bps + n * 3 // 2
            w = struct.unpack_from('<H', self.d, at)[0]
            w = (w & 0x000F) | (v << 4) if n & 1 else (w & 0xF000) | v
            struct.pack_into('<H', self.d, at, w)

    def cluster(self, n):
        return self.data + (n - 2) * self.csize

    def dirs(self):
        """Every directory's byte ranges, the root first."""
        todo, out = [[(self.root, self.nroot * 32)]], []
        while todo:
            ranges = todo.pop()
            out.append(ranges)
            for at, n in ranges:
                for i in range(at, at + n, 32):
                    e = self.d[i:i + 32]
                    if e[0] in (0, 0xE5) or e[0] == 0x2E or e[11] == 0x0F or not e[11] & 0x10:
                        continue
                    c, sub = struct.unpack_from('<H', e, 26)[0], []
                    while 2 <= c < 0xFF8:
                        sub.append((self.cluster(c), self.csize))
                        c = self.get(c)
                    todo.append(sub)
        return out


def clean(path):
    d = bytearray(open(path, 'rb').read())
    f = Fat(d)
    zeroed = 0
    for n in range(2, f.nclus + 2):
        if f.get(n) == 0:
            a = f.cluster(n)
            if any(d[a:a + f.csize]):
                d[a:a + f.csize] = bytes(f.csize)
                zeroed += 1
    deleted = 0
    for ranges in f.dirs():
        for at, n in ranges:
            for i in range(at, at + n, 32):
                if d[i] == 0xE5:
                    d[i:i + 32] = b'\xe5' + bytes(31)
                    deleted += 1
    open(path, 'wb').write(d)
    print(f'{path}: zeroed {zeroed} free clusters and {deleted} deleted entries')


def put(path, name, src):
    d = bytearray(open(path, 'rb').read())
    f = Fat(d)
    data = open(src, 'rb').read()
    want = dos_name(name)
    for i in range(f.root, f.root + f.nroot * 32, 32):
        if d[i:i + 11] == want and not d[i + 11] & 0x18:
            c, chain = struct.unpack_from('<H', d, i + 26)[0], []
            while 2 <= c < 0xFF8:
                chain.append(c)
                c = f.get(c)
            if len(data) > len(chain) * f.csize:
                raise SystemExit(f'{src}: larger than {name}\'s {len(chain)} clusters')
            for k, c in enumerate(chain):
                a = f.cluster(c)
                d[a:a + f.csize] = data[k * f.csize:(k + 1) * f.csize].ljust(f.csize, b'\0')
            struct.pack_into('<I', d, i + 28, len(data))
            open(path, 'wb').write(d)
            print(f'{path}: {name} replaced ({len(data)} bytes)')
            return
    raise SystemExit(f'{path}: no {name} in the root folder')


def rm(path, name):
    d = bytearray(open(path, 'rb').read())
    f = Fat(d)
    want = dos_name(name)

    def free(c):
        while 2 <= c < 0xFF8:
            a = f.cluster(c)
            d[a:a + f.csize] = bytes(f.csize)
            nxt = f.get(c)
            f.set(c, 0)
            c = nxt

    def drop(i):
        c = struct.unpack_from('<H', d, i + 26)[0]
        if d[i + 11] & 0x10:            # a folder: its entries first
            k = c
            while 2 <= k < 0xFF8:
                a = f.cluster(k)
                for j in range(a, a + f.csize, 32):
                    if d[j] not in (0, 0xE5, 0x2E) and d[j + 11] != 0x0F:
                        drop(j)
                k = f.get(k)
        free(c)
        d[i:i + 32] = b'\xe5' + bytes(31)

    for i in range(f.root, f.root + f.nroot * 32, 32):
        if d[i:i + 11] == want:
            drop(i)
            open(path, 'wb').write(d)
            print(f'{path}: {name} deleted')
            return
    raise SystemExit(f'{path}: no {name} in the root folder')


def dos_name(name):
    base, _, ext = name.upper().partition('.')
    return base[:8].ljust(8).encode('ascii') + ext[:3].ljust(3).encode('ascii')


def make(path, kb, src):
    if kb % 4:
        raise SystemExit('KB must be a multiple of 4 (whole tracks)')
    sectors = kb * 2
    spf = 2
    while True:                     # FAT12 sectors per FAT for this size
        clusters = (sectors - 1 - 2 * spf - 7) // 2
        if (clusters + 2) * 3 // 2 <= spf * 512:
            break
        spf += 1
    d = bytearray(sectors * 512)
    # As the release's own (BigSplash.ph): no jump, 'IBM  2.0', 4 sectors
    # a track, 2 heads and one hidden sector (QDOS puts a partition table
    # in front of the volume); DOS finds no root folder otherwise.
    d[3:11] = b'IBM  2.0'
    struct.pack_into('<HBHBHHBHHHI', d, 11, 512, 2, 1, 2, 112, sectors, 0xF8, spf, 4, 2, 1)
    d[510:512] = b'\x55\xaa'
    f = Fat(d)
    f.set(0, 0xFF8)
    f.set(1, 0xFFF)
    nxt = [2]

    def alloc(data):
        n = max(1, (len(data) + f.csize - 1) // f.csize)
        first = nxt[0]
        if first + n > f.nclus + 2:
            raise SystemExit(f'{path}: {kb} KB is too small')
        for k in range(n):
            c = first + k
            f.set(c, c + 1 if k < n - 1 else 0xFFF)
            a = f.cluster(c)
            chunk = data[k * f.csize:(k + 1) * f.csize]
            d[a:a + len(chunk)] = chunk
        nxt[0] += n
        return first

    def entry(name, attr, cluster, size, path):
        t = time.localtime(os.path.getmtime(path))
        dt = (max(t.tm_year, 1980) - 1980) << 9 | t.tm_mon << 5 | t.tm_mday
        tm = t.tm_hour << 11 | t.tm_min << 5 | t.tm_sec // 2
        return name + bytes([attr]) + bytes(10) + struct.pack('<HHHI', tm, dt, cluster, size)

    def write_dir(folder, parent, own):
        ents = []
        for n in sorted(os.listdir(folder)):
            p = os.path.join(folder, n)
            if os.path.isdir(p):
                c = alloc(bytes(f.csize))          # filled in below
                ents.append((p, c, True))
            else:
                data = open(p, 'rb').read()
                c = alloc(data) if data else 0
                ents.append((p, c, False, len(data)))
        out = b''
        if own:
            out += entry(b'.          ', 0x10, own, 0, folder) + entry(b'..         ', 0x10, parent, 0, folder)
        for e in ents:
            name = dos_name(os.path.basename(e[0]))
            out += entry(name, 0x10, e[1], 0, e[0]) if e[2] else entry(name, 0x20, e[1], e[3], e[0])
        for e in ents:
            if e[2]:
                sub = write_dir(e[0], own, e[1])
                if len(sub) > f.csize:
                    raise SystemExit(f'{e[0]}: too many files for one cluster')
                a = f.cluster(e[1])
                d[a:a + len(sub)] = sub
        return out

    root = write_dir(src, 0, 0)
    if len(root) > 112 * 32:
        raise SystemExit(f'{src}: more than 112 entries')
    d[f.root:f.root + len(root)] = root
    open(path, 'wb').write(d)
    print(f'{path}: {kb} KB, {nxt[0] - 2} of {f.nclus} clusters used')


if __name__ == '__main__':
    a = sys.argv[1:]
    if a[:1] == ['clean'] and len(a) == 2:
        clean(a[1])
    elif a[:1] == ['make'] and len(a) == 4:
        make(a[1], int(a[2]), a[3])
    elif a[:1] == ['put'] and len(a) == 4:
        put(a[1], a[2], a[3])
    elif a[:1] == ['rm'] and len(a) == 3:
        rm(a[1], a[2])
    else:
        raise SystemExit(__doc__)
