# `nvram`: read and change the NVRAM from a running ICON

A QNX 2 program for the ICON itself. It reads and writes the NVRAM chip through the kernel's machine services (`int 5Ch`), as the ICON's own `nv_config` and `node_info` do. The same program therefore works on a real ICON and in icon-emu, on system 4.10.01 and 4.10.05. How to use it is in the [administrator notes](../../docs/ADMIN.md#changing-the-nvram-from-the-icon-nvram).

| File | What it is |
|---|---|
| `nvram.c` | The program, in K&R C for the ICON's Quantum C Compiler 3.00 |
| `nvstub.a` | Three assembler stubs: `nv_read(word)` (fn 2Dh), `nv_write(word, value)` (fn 2Ch) and `nv_key(0xADB0)` (fn 49h) |
| `build.txt` | An `icon-ci` script that compiles it in the emulator and copies the program out to `icon/nvram/nvram` |

## Building

You need a system disk with the C compiler installed (`/cmds/cc`, `cc1`, `cc2`, `asm`, and `/lib`). From the repository:

```bash
icon-cli serve --socket /tmp/icon.sock --rom ROM --hd IMAGE-WITH-CC
```

```bash
icon-ci --socket /tmp/icon.sock script icon/nvram/build.txt
```

The server works on a copy of the image in memory, so your image file isn't changed. On an ICON with the compiler, copy `nvram.c` and `nvstub.a` to a folder and type `cc nvram.c nvstub.a c=nvram`.

The built program is about 10 KB. It contains Quantum's C start-up and library code, so it is not kept in the repository.
