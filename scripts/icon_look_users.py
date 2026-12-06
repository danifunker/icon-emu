#!/usr/bin/env python3
"""Set up a release 5.00 system disk's databases for ICON-LOOK, offline.

    icon_look_users.py DIR NEW_USER name:password:type[:group.member] ...

DIR holds copies of the disk's /config/user_dbase.* and /config/hw_dbase.*
(dat, kds and the ky? indexes); NEW_USER is a copy of the disk's
/util/new_user, whose data segment holds the password tables. The script

  * gives hw_dbase one record, node 1 as the fileserver ("F001", type 1):
    new_user and update_wf_user refuse a user's cluster without it;
  * adds each user to user_dbase as /icon_look/cmds/maintain_users would
    (type 1 = student, 2 = teacher, 4 = site administrator), or makes an
    existing one an ICON-LOOK user; group.member defaults to 0.n, the
    first free n from 3;
  * moves user_dbase's next user number past the users it added;
  * rebuilds every index of both databases from their key descriptors.

Formats, all from disassembly (docs/icon2_hardware.md §12):
  .dat  u32 free record (1-based, 0 = none; free records chain through their
        first u32), u32 next record number, u16 record size, u16; records.
  .kds  u16 size, "BD", ..., u16 key count at +6, u32 next number at +0Ch
        (set_next_number); after 16 + 2*keys bytes,
        per key: u16, u16 segments, then (offset, count, type) words;
        type 0 = bytes, 2 = u32 stored big-endian, 4 = byte inverted.
  .ky?  block 0: u32 root, u16 key length, u16 entries per block, u32 free
        block, u32 blocks, u16 (kept), u16 1, u16 0, u16 height; then
        512-byte blocks: u16 count at +0Eh, u32 first child at +10h, entries
        of key + 00 + u32 record number from +14h; more blocks under a
        root when one is not enough (write_index).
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


def set_next_number(base, step=1):
    """Move a dbase's next number (.kds +0Ch) past its highest record.

    The database administrator numbers a new record (its first u32) with
    this counter times step, then adds 1 to it, also when the insert fails
    because the number is taken ("Unique key already exists"). step is 16
    for CLASS_DBASE, whose classes are 16, 32, ..., and 1 for the users,
    tools and access records. ENROL_DBASE, LOC_DBASE, GLOBALS and hw_dbase
    don't number their records.
    """
    dat, free, nxt, size = read_dat(base)
    nums = {n: struct.unpack_from('<I', dat, 12 + (n - 1) * size)[0] for n in range(1, nxt)}
    while free:
        free = nums.pop(free)
    kds = bytearray(open(base + '.kds', 'rb').read())
    struct.pack_into('<I', kds, 0x0C, max(nums.values(), default=0) // step + 1)
    open(base + '.kds', 'wb').write(kds)


def key_segments(base):
    """The key descriptors of a dbase: one list of (offset, count, type) per key."""
    kds = open(base + '.kds', 'rb').read()
    nkeys = struct.unpack_from('<H', kds, 6)[0]
    p, keys = 16 + 2 * nkeys, []
    for _ in range(nkeys):
        nseg = struct.unpack_from('<H', kds, p + 2)[0]
        keys.append([struct.unpack_from('<HHH', kds, p + 4 + 6 * s) for s in range(nseg)])
        p += 4 + 6 * nseg
    return keys


def key_bytes(r, segs, base=''):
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


def write_index(name, klen, flags, entries):
    """Write a .ky? B-tree holding entries, sorted (key, record) pairs.

    Blocks are 512 bytes: u16 level (0 = leaf), u32 parent, u32 previous and
    u32 next block on the level, u16 count, u32 at +10h, entries from +14h of
    key + 00 + u32. A leaf's entries point at records. An interior block's
    point at the child to their right, +10h is its leftmost child, and the
    record of an interior entry is at +10h of the child it points to (a
    leftmost leaf has 0 there). One leaf, or leaves under one root: enough
    for these databases. Leaves are filled to three quarters, to leave room
    for dbase_admin's own inserts.
    """
    per = (512 - 0x14) // (klen + 5)
    n = len(entries)
    if not n:
        # Empty: the header alone, with no root, as the release ships its
        # empty databases. Given an empty leaf instead, dbase_admin stores
        # the first record it adds under a key of zeros.
        hdr = bytearray(512)
        struct.pack_into('<IHHIIHHHH', hdr, 0, 0, klen, per, 0, 1, flags, 0, 0, 0)
        open(name, 'wb').write(hdr)
        return
    if n <= per:
        groups, seps = [entries], []
    else:
        fill = max(1, per * 3 // 4)
        m = -(-(n + 1) // (fill + 1))
        if m - 1 > per:
            raise SystemExit(f'{name}: {n} entries need a deeper tree')
        q, r = divmod(n - (m - 1), m)
        groups, seps, i = [], [], 0
        for g in range(m):
            size = q + (g < r)
            groups.append(entries[i:i + size])
            i += size
            if g < m - 1:
                seps.append(entries[i])
                i += 1
    m = len(groups)
    root = 1 if m == 1 else m + 1
    hdr = bytearray(512)
    struct.pack_into('<IHHIIHHHH', hdr, 0, root, klen, per, 0, root + 1,
                     flags, 1, 0, 1 if m == 1 else 2)

    def block(level, parent, prev, nxt, p0, ents):
        b = bytearray(512)
        struct.pack_into('<HIIIHI', b, 0, level, parent, prev, nxt, len(ents), p0)
        q = 0x14
        for kb, v in ents:
            b[q:q + klen] = kb
            struct.pack_into('<BI', b, q + klen, 0, v)
            q += klen + 5
        return bytes(b)

    out = bytes(hdr)
    for g, ents in enumerate(groups):
        if m == 1:
            out += block(0, 0, 0, 0, 0, ents)
        else:
            out += block(0, root, g, g + 2 if g < m - 1 else 0,
                         seps[g - 1][1] if g else 0, ents)
    if m > 1:
        out += block(1, 0, 0, 0, 1, [(kb, g + 2) for g, (kb, _) in enumerate(seps)])
    open(name, 'wb').write(out)


def reindex(base):
    """Rebuild every index of a dbase from its records and key descriptors."""
    dat, free, nxt, size = read_dat(base)
    recs = {n: dat[12 + (n - 1) * size:12 + n * size] for n in range(1, nxt)}
    while free:
        free = struct.unpack_from('<I', recs.pop(free), 0)[0]
    for k, segs in enumerate(key_segments(base)):
        name = base + '.ky' + chr(ord('a') + k)
        klen = sum(c * (4 if t == 2 else 1) for _, c, t in segs)
        try:
            old = open(name, 'rb').read(0x18)
            oklen, flags = struct.unpack_from('<H', old, 4)[0], struct.unpack_from('<H', old, 0x10)[0]
            if oklen != klen:
                raise SystemExit(f'{name}: key length {oklen}, descriptors say {klen}')
        except FileNotFoundError:
            flags = 4 if k == 0 else 0
        write_index(name, klen, flags, sorted((key_bytes(r, segs, base), n) for n, r in recs.items()))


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


def put_string(r, at, s):
    """Write s and a NUL at r[at], clearing what is left of the old string."""
    n = max(len(bytes(r[at:]).split(b'\0')[0]), len(s)) + 1
    r[at:at + n] = s.ljust(n, b'\0')


def add_users(base, new_user, users):
    """Make each name:password:type[:group.member] an ICON-LOOK user; a user
    already in the database (the release's own "teacher", say) is turned into
    one. Returns {name: (user number, type)}."""
    seg = load_data_segment(new_user)
    t1, t2 = seg[0x28B6:0x28CA], seg[0x28CA:0x28D4]
    dat, free, nxt, size = read_dat(base)
    if size != REC_SIZE_USER:
        raise SystemExit(f'{base}: record size {size:#x}, expected {REC_SIZE_USER:#x}')
    recs = {n: bytearray(dat[12 + (n - 1) * size:12 + n * size]) for n in range(1, nxt)}
    f = free
    while f:
        f = struct.unpack_from('<I', recs.pop(f), 0)[0]
    by_name = {bytes(r[6:0x17]).split(b'\0')[0]: n for n, r in recs.items()}
    uid = max(struct.unpack_from('<I', r, 0)[0] for r in recs.values()) + 1
    members = {(r[4], r[5]) for r in recs.values()}
    out = {}
    for spec in users:
        name, password, typ, *gm = spec.split(':')
        nb = name.encode()
        n = by_name.get(nb)
        r = recs[n] if n else bytearray(size)
        if n:
            members.discard((r[4], r[5]))
        else:
            struct.pack_into('<I', r, 0, uid)
            uid += 1
        if gm:
            g, m = (int(x) for x in gm[0].split('.'))
        else:
            g, m = 0, next(m for m in range(3, 254) if (0, m) not in members)
        members.add((g, m))
        r[4], r[5] = g, m
        r[6:0x17] = nb.ljust(0x11, b'\0')           # login name (key b)
        r[0x17:0x2D] = nb.ljust(0x16, b'\0')        # name as shown
        r[0x2D] = int(typ)                           # ICON-LOOK type: login runs _ilStart
        r[0x2E:0x34] = b'[1]1'.ljust(6, b'\0')      # cluster
        r[0x39:0x4D] = encrypt(password.encode(), t1, t2)
        put_string(r, 0x63, b'/user/' + nb)          # home
        put_string(r, 0xB4, b'!/icon_look/cmds/_ilStart ' + nb)
        r[0x17D] = 1
        if n:
            dat[12 + (n - 1) * size:12 + n * size] = r
        else:
            add_record(dat, r)
            by_name[nb] = None
        out[name] = (struct.unpack_from('<I', r, 0)[0], int(typ))
        print(f'{name}: {"made an ICON-LOOK user" if n else "added"}, type {typ}, group.member {g}.{m}')
    open(base + '.dat', 'wb').write(dat)
    return out


if __name__ == '__main__':
    if len(sys.argv) < 3:
        raise SystemExit(__doc__)
    folder, new_user, users = sys.argv[1], sys.argv[2], sys.argv[3:]
    fileserver_record(folder + '/hw_dbase')
    reindex(folder + '/hw_dbase')
    add_users(folder + '/user_dbase', new_user, users)
    set_next_number(folder + '/user_dbase')
    reindex(folder + '/user_dbase')
