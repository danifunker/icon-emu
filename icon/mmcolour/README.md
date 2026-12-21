# `mmcolour`: Math Maze in its pictures' own colours

A QNX 2 program for the ICON, and for the ICON2 with its ICON emulator. Math Maze gives all its pictures the same few colours and ignores the four stored in each picture's file, so its green dragon comes out grey and its knight violet. `mmcolour` runs beside the game, sees which screen is up and loads the colours to suit. The game's files are not changed.

| Screen | Colours |
|---|---|
| Characters, monsters, treasure | black, red, dark green, white (their files') |
| The castle | blue, grey, dark green, dark blue (its file's) |
| The skull cave | dark grey, red, dark red, black (its file's) |
| The maze's map | black, grey, dark green, white (chosen here) |
| Words only | white on blue, or on black in the maze (chosen here) |

Lettering shares a colour number with the knight's red plume, so where both are on screen the lettering is red. Until December 10, 2026 `mmcolour` turned it white in the screen's memory, which took about 60% of the processor on the choice of character and slowed the game; without it that is about 1%.

It writes the colour registers (F900-F906) directly, as iPaint II does, so the NVRAM's monitor type makes no difference. It ends by itself 15 seconds after the game does.

## Using it

```
/oess/start/mmcolour >$null &
/oess/maze_control OESS S /oess/maze_game
```

It has run on emulated ICONs (4.10.05 and 5.00) and up to the choice of character on an emulated ICON2, not yet on a real machine.

icon-emu's own Corrected Colours option draws the game's pictures by the same rules without it, with white lettering.

The game runs at priority 4 and never waits, so `mmcolour` runs at 4 too.

## Building

As [`nvram`](../nvram/README.md#building), with `icon/mmcolour/build.txt`; on an ICON with the compiler, `cc mmcolour.c c=mmcolour` as root. `mmcolour.zip` holds the built program (1,727 bytes, SHA-256 `3aac4f8878932beb0e8e21c70907509a6b59fd2840773f44eda03ba835494b23`), which contains Quantum's C start-up and library code.
