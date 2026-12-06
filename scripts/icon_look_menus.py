#!/usr/bin/env python3
"""Build fresh ICON-LOOK menus for a release 5.00 disk, offline.

    icon_look_menus.py WORK IMAGE SOURCE_DIR... [--tool DIR/NAME:TITLE:LIKE[:BAG[:MEMORY]]]...
                       [--drop NAME]... [--dos NAME]... [--title NAME:TITLE]...
                       [--users USER_DBASE --enrol NAME...]

WORK/icon_look holds copies of the new disk's /config/icon_look databases;
they are rewritten here, keeping only their key descriptors and headers.
IMAGE is the new disk, read (with icon-cli, ICON_CLI) to check that every
tool's program is on it. Each SOURCE_DIR holds another disk's
/config/icon_look; their tools are merged in order, the first of a name
kept, leaving out DOS programs (/dos_cmds) but those named with --dos,
tools whose program is missing and a second tool of the same title. A DOS
tool's interface file runs /icon_look/cmds/check_dos with its /dos_cmds
script, which starts QDOS with the program's pseudo-disks. --title gives
tool NAME a new title, in its tool record and in the class's.

  TOOL_DBASE   the merged tools, numbered from 1, and each --tool: a
               program DIR/NAME titled TITLE, set up like the tool LIKE,
               with its bag file and memory (OESS_LIST's last number);
  LOC_DBASE    every tool on the fileserver, [001]1;
  CLASS_DBASE  one class, "Icon-Look Class" (number 16: its folder is
               /user/16$), the class ICON-LOOK's own first disks shipped;
  AXES_DBASE   the class gets every tool but the toolboxes and commands
               (/icon_look/tboxes, /icon_look/cmds), which ICON-LOOK gives
               by user type; a source's own entry for a tool is kept;
  ENROL_DBASE  each user named after --enrol in the class, with its type
               in USER_DBASE (1 student, 2 teacher, 4 administrator);
  GLOBALS      the first source's (boot logo and welcome message paths).

It also writes WORK/class/DISPLAY_SPACE and STUDENT_LIST, the class
folder's files as maintain_classes keeps them, and WORK/if/NAME for each
class tool the disk has no /icon_look/if/NAME for: the interface file
maintain_applics writes, which ICON-LOOK's start_appl runs to start the
program (with ICON1 graphics, +icon1 +gtask); without it a tool quits at
once. It rebuilds every index and sets the databases' next numbers.
Record layouts: docs/icon2_hardware.md §12.
"""
import os
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from icon_look_users import read_dat, reindex, set_next_number  # noqa: E402

CLASS_ID = 16
CLASS_NAME = b'Icon-Look Class'
NODE = b'[001]1'


def cstr(b):
    return bytes(b).split(b'\0')[0]


def records(base):
    dat, free, nxt, size = read_dat(base)
    recs = {n: bytearray(dat[12 + (n - 1) * size:12 + n * size]) for n in range(1, nxt)}
    while free:
        free = struct.unpack_from('<I', recs.pop(free), 0)[0]
    return [recs[n] for n in sorted(recs)]


def write_dat(base, recs, size):
    hdr = bytearray(open(base + '.dat', 'rb').read(12))
    struct.pack_into('<IIH', hdr, 0, 0, len(recs) + 1, size)
    with open(base + '.dat', 'wb') as f:
        f.write(hdr)
        for r in recs:
            assert len(r) == size, (base, len(r), size)
            f.write(r)
    reindex(base)


def put(r, at, width, s):
    r[at:at + width] = s[:width - 1].ljust(width, b'\0')


class Disk:
    def __init__(self, image):
        self.image, self.cli, self.dirs = image, os.environ.get('ICON_CLI', 'target/release/icon-cli'), {}

    def has(self, path):
        d, _, name = path.rpartition('/')
        if d not in self.dirs:
            p = subprocess.run([self.cli, 'disk', self.image, 'ls', d or '/'],
                               capture_output=True, text=True, errors='replace')
            self.dirs[d] = {line.split()[-1].rstrip('/') for line in p.stdout.splitlines() if line.split()} \
                if p.returncode == 0 else set()
        return name in self.dirs[d]


def main(argv):
    pos, tools_extra, enrol_names, user_db, drop, dos, retitle = [], [], [], None, set(), set(), {}
    it = iter(argv)
    for a in it:
        if a == '--tool':
            tools_extra.append(next(it))
        elif a == '--drop':
            drop.add(next(it).encode())
        elif a == '--dos':
            dos.add(next(it).encode())
        elif a == '--title':
            n, _, t = next(it).partition(':')
            retitle[n.encode()] = t.encode('latin1')
        elif a == '--users':
            user_db = next(it)
        elif a == '--enrol':
            enrol_names = list(it)
        else:
            pos.append(a)
    if len(pos) < 3:
        raise SystemExit(__doc__)
    work, image, sources = pos[0], pos[1], pos[2:]
    out = os.path.join(work, 'icon_look')
    disk = Disk(image)

    # Tools: name +5 [17], title +16h [36], parameter +3Ah, description
    # +89h, bag +9Ah, folder +ABh [21], node +C0h; id +0, type +4.
    tools, by_name, titles, size_t = [], {}, set(), None
    axes_src = {}
    for src in sources:
        for r in records(os.path.join(src, 'TOOL_DBASE')):
            size_t = len(r)
            name, folder = cstr(r[5:22]), cstr(r[0xAB:0xC0])
            if name in by_name:
                continue
            by_name[name] = r
            if name in drop:
                print(f'  left out {name.decode()}: asked to (--drop)')
                continue
            if folder == b'/dos_cmds' and name not in dos:
                print(f'  left out {name.decode()}: a DOS program')
                continue
            if not disk.has((folder + b'/' + name).decode('latin1')):
                print(f'  left out {name.decode()}: {folder.decode()}/{name.decode()} is not on the disk')
                continue
            title = cstr(r[0x16:0x3A]).strip()
            if title in titles:
                print(f'  left out {name.decode()}: another tool is called {title.decode("latin1")}')
                continue
            titles.add(title)
            tools.append(r)
        for a in records(os.path.join(src, 'AXES_DBASE')):
            axes_src.setdefault(cstr(a[12:29]), a)
    for spec in tools_extra:
        path, title, like, *more = spec.split(':')
        folder, _, name = path.rpartition('/')
        if not disk.has(path):
            raise SystemExit(f'--tool {path}: not on the disk')
        r = bytearray(by_name[like.encode()])
        put(r, 5, 17, name.encode())
        put(r, 0x16, 36, title.encode('latin1'))
        r[0x3A:0x82] = bytes(0x82 - 0x3A)                    # no parameter
        r[0x89:0xAB] = bytes(0xAB - 0x89)                    # no description or bag
        put(r, 0xAB, 21, folder.encode())
        if more and more[0]:
            put(r, 0x9A, 17, more[0].encode())
        if len(more) > 1:
            struct.pack_into('<H', r, 0x85, int(more[1]))      # memory, as OESS_LIST gives it
        tools.append(r)
    for r in tools:
        if cstr(r[5:22]) in retitle:
            put(r, 0x16, 36, retitle[cstr(r[5:22])])
    for i, r in enumerate(tools, 1):
        struct.pack_into('<I', r, 0, i)
        put(r, 0xC0, 9, NODE)
    write_dat(os.path.join(out, 'TOOL_DBASE'), tools, size_t)
    set_next_number(os.path.join(out, 'TOOL_DBASE'))
    print(f'  {len(tools)} tools')

    # Where each tool runs: id, node [8], 00 01 00.
    loc = []
    for r in tools:
        l = bytearray(15)
        l[0:4] = r[0:4]
        put(l, 4, 8, NODE)
        l[0xD] = 1
        loc.append(l)
    write_dat(os.path.join(out, 'LOC_DBASE'), loc, 15)

    # The class: id, name +4 [35], folder name +28h, node +39h, 01 at +44h.
    c = bytearray(0x4D)
    struct.pack_into('<I', c, 0, CLASS_ID)
    put(c, 4, 35, CLASS_NAME)
    put(c, 0x28, 17, b'%d$' % CLASS_ID)
    put(c, 0x39, 9, NODE)
    c[0x44] = 1
    write_dat(os.path.join(out, 'CLASS_DBASE'), [c], 0x4D)
    set_next_number(os.path.join(out, 'CLASS_DBASE'), CLASS_ID)

    # Access: id, class, tool id, name +0Ch [17], title +1Dh [36], node +41h,
    # parameter +4Ah, 02 00 at the end.
    axes = []
    for r in tools:
        name, folder = cstr(r[5:22]), cstr(r[0xAB:0xC0])
        if folder in (b'/icon_look/tboxes', b'/icon_look/cmds'):
            continue
        a = axes_src.get(name)
        if a is None:
            a = bytearray(0x75)
            put(a, 12, 17, name)
            a[29:65] = r[0x16:0x3A]
            put(a, 0x41, 9, NODE)
            a[0x4A:0x73] = r[0x3A:0x63]
            a[0x73] = 2
        a = bytearray(a)
        if name in retitle:
            a[29:65] = r[0x16:0x3A]
        struct.pack_into('<III', a, 0, len(axes) + 1, CLASS_ID, struct.unpack_from('<I', r, 0)[0])
        axes.append(a)
    write_dat(os.path.join(out, 'AXES_DBASE'), axes, 0x75)
    set_next_number(os.path.join(out, 'AXES_DBASE'))

    # Interface files for the class's tools that have none.
    ifdir = os.path.join(work, 'if')
    os.makedirs(ifdir, exist_ok=True)
    for a in axes:
        tool = next(r for r in tools if r[0:4] == a[8:12])
        name, folder = cstr(tool[5:22]).decode('latin1'), cstr(tool[0xAB:0xC0]).decode('latin1')
        if not disk.has('/icon_look/if/' + name):
            lines = ['"ICON_LOOK', 'swr QNX_R -ui -dbase +icon1 +gtask +speech $SNAP', '/cmds/stty -edit -echo',
                     f'!{folder}/{name} $R_SPACE $U_TYPE $C_FILE $W_FILE']
            open(os.path.join(ifdir, name), 'wb').write(''.join(l + '\x1e' for l in lines).encode('latin1'))
            print(f'  wrote the interface file for {name}')
    print(f'  {len(axes)} tools for the class')

    # Enrolment: class, user number, type.
    enrol, members = [], []
    known = {cstr(u[6:0x17]).decode(): u for u in records(user_db)} if user_db else {}
    for name in enrol_names:
        if name not in known:
            raise SystemExit(f'--enrol {name}: not in {user_db}')
        u = known[name]
        e = bytearray(9)
        struct.pack_into('<IIB', e, 0, CLASS_ID, struct.unpack_from('<I', u, 0)[0], u[0x2D])
        enrol.append(e)
        if u[0x2D] in (1, 2):
            members.append((name, '%d.%d' % (u[4], u[5])))
    write_dat(os.path.join(out, 'ENROL_DBASE'), enrol, 9)

    g = records(os.path.join(sources[0], 'GLOBALS'))
    write_dat(os.path.join(out, 'GLOBALS'), g[:1], len(g[0]))

    # The class folder: fixed-width lines ending in RS.
    cdir = os.path.join(work, 'class')
    os.makedirs(cdir, exist_ok=True)
    folder = '/user/%d$' % CLASS_ID
    with open(os.path.join(cdir, 'DISPLAY_SPACE'), 'wb') as f:
        f.write((CLASS_NAME.decode().ljust(25) + folder.ljust(100)).encode() + b'\x1e')
    with open(os.path.join(cdir, 'STUDENT_LIST'), 'wb') as f:
        for name, gm in members:
            grp, mem = gm.split('.')
            line = name.ljust(25) + ('/user/' + name).ljust(35) + grp.ljust(5) + mem.ljust(15)
            f.write(line.encode() + b'\x1e')


if __name__ == '__main__':
    main(sys.argv[1:])
