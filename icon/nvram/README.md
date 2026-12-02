# `nvram`: read and change the NVRAM from a running ICON

A QNX 2 program for the ICON itself. It reads and writes the NVRAM chip through the kernel's machine services (`int 5Ch`), as the ICON's own `nv_config` and `node_info` do. The same program therefore works on a real ICON and in icon-emu, on system 4.10.01 and 4.10.05. How to use it is in the [administrator notes](../../docs/ADMIN.md#changing-the-nvram-from-the-icon-nvram).

| File | What it is |
|---|---|
| `nvram.c` | The program, in K&R C for the ICON's Quantum C Compiler 3.00 |
| `nvstub.a` | Three assembler stubs: `nv_read(word)` (fn 2Dh), `nv_write(word, value)` (fn 2Ch) and `nv_key(0xADB0)` (fn 49h) |
| `build.txt` | An `icon-ci` script that compiles it in the emulator and copies the program out to `icon/nvram/nvram` |
| `nvram.zip` | The built program, ready to copy onto an ICON |

## Building

You need a system disk with the C compiler installed (`/cmds/cc`, `cc1`, `cc2`, `asm`, and `/lib`). From the repository:

```bash
icon-cli serve --socket /tmp/icon.sock --rom ROM --hd IMAGE-WITH-CC
```

```bash
icon-ci --socket /tmp/icon.sock script icon/nvram/build.txt
```

The server works on a copy of the image in memory, so your image file isn't changed. On an ICON with the compiler, copy `nvram.c` and `nvstub.a` to a folder and type `cc nvram.c nvstub.a c=nvram`.

## The built program

`nvram.zip` holds the program, built as above (11,818 bytes, SHA-256 `986b5018bb8a7d42bc058ac268de67cdd097285a4b6a64975469da2ee237e830`). It contains Quantum's C start-up and library code. Unzip it, copy `nvram` onto the ICON's disk (`icon-cli disk IMAGE put nvram /cmds/nvram`, or the Files panel), and make it runnable on the ICON with `chattr 1:/cmds/nvram a=+e`.
