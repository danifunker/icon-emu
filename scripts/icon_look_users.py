#!/usr/bin/env python3
"""Set up a release 5.00 system disk's databases for ICON-LOOK, offline.

    icon_look_users.py DIR NEW_USER name:password:type ...

DIR holds copies of the disk's /config/user_dbase.* and /config/hw_dbase.*
(dat, kds and the ky? indexes); NEW_USER is a copy of the disk's
/util/new_user, whose data segment holds the password tables. The script

  * gives hw_dbase one record, node 1 as the fileserver ("F001", type 1):
    new_user and update_wf_user refuse a user's cluster without it;
  * adds each user to user_dbase as /icon_look/cmds/maintain_users would
    (type 1 = student, 2 = teacher, 4 = site administrator);
  * rebuilds every index of both databases from their key descriptors.

Formats, all from disassembly (docs/icon2_hardware.md §12):
  .dat  u32 free record (1-based, 0 = none; free records chain through their
        first u32), u32 next record number, u16 record size, u16; records.
  .kds  u16 size, "BD", ..., u16 key count at +6; after 16 + 2*keys bytes,
        per key: u16, u16 segments, then (offset, count, type) words;
        type 0 = bytes, 2 = u32 stored big-endian, 4 = byte inverted.
  .ky?  block 0: u32 root, u16 key length, u16 entries per block, u32 free
        block, u32 blocks, u16 (kept), u16 1, u16 0, u16 height; then
        512-byte blocks: u16 count at +0Eh, u32 first child at +10h, entries
        of key + 00 + u32 record number from +14h.
Passwords: /util/new_user 0x4009 (20 bytes; tables at data 28B6h / 28CAh).
"""
import struct
import sys

REC_SIZE_USER = 0x17E


def load_data_segment(path):
    """The data segment of a QNX 2 load file (records of type 3 / 102h)."""
    d = open(path, 'rb').read()
    p, seg = 0x0E, bytearray()
    while p + 6 <= len(d):
        t, off, ln = struct.unpack_from('<HHH', d, p)
        if t not in (2, 3, 0x102):
            break
        if t in (3, 0x102):
            if len(seg) < off + ln:
                seg.extend(bytes(off + ln - len(seg)))
            seg[off:off + ln] = d[p + 6:p + 6 + ln]
        p += 6 + ln
    return bytes(seg)


def encrypt(password, t1, t2):
    b = bytearray(20)
    b[:len(password)] = password
    for i in range(20):
        if b[i] & 0x93 == 0:
            b[i] = ((b[i] >> 3) | (b[i] << 5)) & 0xFF
        b[i] ^= ((t1[i] << 3) | (t1[i] >> 5)) & 0xFF
    for i in range(10):
        j = t2[9 - i]
        b[i], b[j] = b[j], b[i]
    d, s = 0, 1
    for _ in range(5):
        for _ in range(3):
            b[s] ^= b[d]
            d += 1
            s += 1
        b[s - 4] ^= b[d]
        d += 1
        s += 1
    return bytes(b)


def read_dat(base):
    dat = bytearray(open(base + '.dat', 'rb').read())
    free, nxt, size, _ = struct.unpack_from('<IIHH', dat, 0)
    return dat, free, nxt, size


def add_record(dat, rec):
    free, nxt, size, _ = struct.unpack_from('<IIHH', dat, 0)
    if free:
        at = 12 + (free - 1) * size
        free = struct.unpack_from('<I', dat, at)[0]
        dat[at:at + size] = rec
    else:
        dat += rec
        nxt += 1
    struct.pack_into('<II', dat, 0, free, nxt)


def reindex(base):
    dat, free, nxt, size = read_dat(base)
    recs = {n: dat[12 + (n - 1) * size:12 + n * size] for n in range(1, nxt)}
    while free:
        free = struct.unpack_from('<I', recs.pop(free), 0)[0]
    kds = open(base + '.kds', 'rb').read()
    nkeys = struct.unpack_from('<H', kds, 6)[0]
    p = 16 + 2 * nkeys
    for k in range(nkeys):
        nseg = struct.unpack_from('<H', kds, p + 2)[0]
        segs = [struct.unpack_from('<HHH', kds, p + 4 + 6 * s) for s in range(nseg)]
        p += 4 + 6 * nseg

        def key(r):
            out = b''
            for off, cnt, typ in segs:
                if typ == 0:
                    out += r[off:off + cnt]
                elif typ == 4:
                    out += bytes(0xFF ^ x for x in r[off:off + cnt])
                elif typ == 2:
                    out += b''.join(r[off + 4 * i:off + 4 * i + 4][::-1] for i in range(cnt))
                else:
                    raise SystemExit(f'{base}: key type {typ} not handled')
            return out

        name = base + '.ky' + chr(ord('a') + k)
        hdr = bytearray(open(name, 'rb').read(512))
        klen = sum(c * (4 if t == 2 else 1) for _, c, t in segs)
        _, oklen, per_block = struct.unpack_from('<IHH', hdr, 0)
        if oklen != klen:
            raise SystemExit(f'{name}: key length {oklen}, descriptors say {klen}')
        entries = sorted((key(r), n) for n, r in recs.items())
        if len(entries) > per_block:
            raise SystemExit(f'{name}: {len(entries)} entries need more than one block')
        struct.pack_into('<IHHII', hdr, 0, 1, klen, per_block, 0, 2)
        struct.pack_into('<HHH', hdr, 0x12, 1, 0, 1)
        leaf = bytearray(512)
        struct.pack_into('<HI', leaf, 0x0E, len(entries), 0)
        q = 0x14
        for kb, n in entries:
            leaf[q:q + klen] = kb
            struct.pack_into('<BI', leaf, q + klen, 0, n)
            q += klen + 5
        open(name, 'wb').write(bytes(hdr) + bytes(leaf))


def fileserver_record(base, node=1):
    dat, free, nxt, size = read_dat(base)
    for n in range(1, nxt):
        r = dat[12 + (n - 1) * size:12 + n * size]
        if r[0] == node and r[2] == 1:
            return
    rec = bytearray(size)
    rec[0], rec[2] = node, 1
    name = b'F%03d' % node
    rec[3:3 + len(name)] = name
    add_record(dat, rec)
    open(base + '.dat', 'wb').write(dat)


def add_users(base, new_user, users):
    seg = load_data_segment(new_user)
    t1, t2 = seg[0x28B6:0x28CA], seg[0x28CA:0x28D4]
    dat, free, nxt, size = read_dat(base)
    if size != REC_SIZE_USER:
        raise SystemExit(f'{base}: record size {size:#x}, expected {REC_SIZE_USER:#x}')
    recs = [dat[12 + i * size:12 + (i + 1) * size] for i in range(nxt - 1)]
    names = {bytes(r[6:0x17]).split(b'\0')[0] for r in recs}
    uid = max(struct.unpack_from('<I', r, 0)[0] for r in recs) + 1
    members = {(r[4], r[5]) for r in recs}
    for spec in users:
        name, password, typ = spec.split(':')
        nb = name.encode()
        if nb in names:
            print(f'{name}: already a user, left as it is')
            continue
        member = next(m for m in range(3, 254) if (0, m) not in members)
        members.add((0, member))
        r = bytearray(size)
        struct.pack_into('<I', r, 0, uid)
        uid += 1
        r[4], r[5] = 0, member                       # group 0
        r[6:6 + len(nb)] = nb                        # login name (key b)
        r[0x17:0x17 + len(nb)] = nb                  # name as shown
        r[0x2D] = int(typ)                           # ICON-LOOK type: login runs _ilStart
        r[0x2E:0x32] = b'[1]1'                       # cluster
        r[0x39:0x4D] = encrypt(password.encode(), t1, t2)
        home = b'/user/' + nb
        r[0x63:0x63 + len(home)] = home
        entry = b'!/icon_look/cmds/_ilStart ' + nb
        r[0xB4:0xB4 + len(entry)] = entry
        r[0x17D] = 1
        add_record(dat, r)
        names.add(nb)
        print(f'{name}: added, type {typ}, group.member 0.{member}')
    open(base + '.dat', 'wb').write(dat)


if __name__ == '__main__':
    if len(sys.argv) < 3:
        raise SystemExit(__doc__)
    folder, new_user, users = sys.argv[1], sys.argv[2], sys.argv[3:]
    fileserver_record(folder + '/hw_dbase')
    reindex(folder + '/hw_dbase')
    add_users(folder + '/user_dbase', new_user, users)
    reindex(folder + '/user_dbase')
