# `mmcolour`: Math Maze in its pictures' own colours

A QNX 2 program for the ICON, and for the ICON2 with its ICON emulator. Math Maze gives all its pictures the same few colours and ignores the four stored in each picture's file, so its green dragon comes out grey and its knight violet. `mmcolour` runs beside the game, sees which screen is up and loads the colours to suit. The game's files are not changed.

| Screen | Colours |
|---|---|
| Characters, monsters, treasure | black, red, dark green, white (their files') |
| The castle | blue, grey, dark green, dark blue (its file's) |
| The skull cave | dark grey, red, dark red, black (its file's) |
| The maze's map | black, grey, dark green, white (chosen here) |
| Words only | white on blue, or on black in the maze (chosen here) |

Lettering shares a colour number with the knight's red plume. Where both are on screen, `mmcolour` turns the lettering white in the screen's memory.

It writes the colour registers (F900-F906) directly, as iPaint II does, so the NVRAM's monitor type makes no difference. It ends by itself 15 seconds after the game does.

## Using it

```
/oess/start/mmcolour >$null &
/oess/maze_control OESS S /oess/maze_game
```

It has run on emulated ICONs (4.10.05 and 5.00) and up to the choice of character on an emulated ICON2, not yet on a real machine.

icon-emu's own Corrected Colours option draws the game by the same rules without it.

The game runs at priority 4 and never waits, so `mmcolour` runs at 4 too.

## Building

As [`nvram`](../nvram/README.md#building), with `icon/mmcolour/build.txt`; on an ICON with the compiler, `cc mmcolour.c c=mmcolour` as root. `mmcolour.zip` holds the built program (2,606 bytes, SHA-256 `c947848cc2960f54624fc83cae25bea0903903d8bd4b18a8f3785da1553b566b`), which contains Quantum's C start-up and library code.
