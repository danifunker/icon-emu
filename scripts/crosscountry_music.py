#!/usr/bin/env python3
"""Make Crosscountry Canada's music play under QDOS.

    crosscountry_music.py FILE...   patch CCAN.EXE, in place

FILE is CCAN.EXE itself, a pseudo-disk holding it, or a hard disk image
(every copy on it, users' own included; nothing may be running from it).

The game changes notes in its int 1Ch handler, when int 1Ah's tick count
*equals* the time it worked out for the note's end. QDOS works int 1Ah out
from QNX's clock, which counts seconds, so the count moves 18 ticks at a time
and steps over that moment: the first note sounds until a key is pressed, on
a real ICON2 as well. Patched, the handler counts the note's ticks down
itself (int 1Ch comes 20 times a second under QNX, not 18.2, so the music is
a tenth faster than on a PC), and resuming after a pause leaves that count
alone. A patched copy is left as it is.
"""
import sys

# In the int 1Ch handler, after a note is started (SI = its number).
NOTE = bytes.fromhex(
    "b400 cd1a"        # mov ah,0 / int 1Ah
    "bb4102 8a08 b500" # cl = the note's length, ch = 0
    "8bda 03d9"        # bx = dx + cx
    "891e5e2c"         # [2C5E] = bx, when it ends
    "b400 cd1a"        # each tick: mov ah,0 / int 1Ah
    "3b165e2c 7516")   # not that moment yet: leave (else the next note)
NOTE_NEW = bytes.fromhex(
    "bb4102 8a08 b500" # cl = the note's length, ch = 0
    "890e5e2c"         # [2C5E] = cx, the ticks left
    "eb26"             # leave
    "909090909090"
    "ff0e5e2c"         # each tick: dec [2C5E]
    "9090 9090"
    "7516")            # ticks left: leave (else the next note)
# Resuming after a pause: [2C5E] = now + what was left.
RESUME = bytes.fromhex("b400 cd1a 0316692c 89165e2c")
RESUME_NEW = b"\x90" * len(RESUME)


def places(data, pattern):
    at = data.find(pattern)
    while at >= 0:
        yield at
        at = data.find(pattern, at + 1)


def patch(path):
    with open(path, "rb") as f:
        data = f.read()
    notes, resumes = list(places(data, NOTE)), list(places(data, RESUME))
    done = len(list(places(data, NOTE_NEW)))
    if len(notes) != len(resumes) or not (notes or done):
        sys.exit(f"{path}: not the Crosscountry Canada (1991) this patch knows")
    with open(path, "r+b") as f:
        for at, new in [(a, NOTE_NEW) for a in notes] + [(a, RESUME_NEW) for a in resumes]:
            f.seek(at)
            f.write(new)
    print(f"{path}: {len(notes)} patched, {done} already were")


assert len(NOTE) == len(NOTE_NEW)
if len(sys.argv) < 2:
    sys.exit(__doc__)
for path in sys.argv[1:]:
    patch(path)
