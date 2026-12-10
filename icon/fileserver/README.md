# Fileserver patches: a LEXICON on its own

The first three are for system software 4.10.05; [release 5.00](#release-500) needs no kernel patch.

Three changes for running a LEXICON / ICON fileserver on its own, with a hard disk and no workstations. All three have been tested in icon-emu only, not yet on real hardware.

## `patch_hdboot.py`: large programs on the fileserver

On a fileserver, `/util/edit` (House's editor), `edite`, `configure`, `install_software`, `install_dos_pgm` and `win_mgr2` stop with **SHARED LIBRARY NOT MOUNTED** (the editor at `…:FD98`). These programs have a second code segment and reach it through `int 6Ch`.

The workstation kernel (`/boot/ws_boot`) installs an `int 6Ch` handler at start-up (`kern:5C8D`, handler `kern:5CBB`). The fileserver kernel (`/boot/hd_boot`) was built without it: at `kern:222F` it calls an empty stub (`kern:5C4B`), so the vector stays on the default handler that prints the error. Both kernels come from the same source and match byte for byte up to `kern:4CB4`.

The script copies the handler (435 bytes) from `ws_boot` into `hd_boot` right after the kernel's code. It points the stub at a small installer, moves the later tasks up by 30 paragraphs (task table and segment list), and re-compresses the image (0x9D RLE). It then fixes the boot-file header: the size at `0x16`, the byte sum of the file from `0x40` at `0x12`, and the byte sum of the image at `0x152`. The handler's overlay paths are not ported; they go to the same abort as before.

```bash
rb-cli get IMG@1 /boot/hd_boot hd_boot
rb-cli get IMG@1 /boot/ws_boot ws_boot
python3 -I icon/fileserver/patch_hdboot.py hd_boot ws_boot hd_boot.patched
rb-cli put IMG@1 hd_boot /boot/hd_boot.orig
rb-cli put --force IMG@1 hd_boot.patched /boot/hd_boot
```

- **Input:** the 4.10.05 `hd_boot` has MD5 `47768b8c65b1ce4721a934de54a48293` and is the same on every 4.10.05 disk; the patched file is `cd2ad3e3e21079e43478c71c30fdfa05`.
- **4.10.01:** the script also accepts the 4.10.01 pair, but that build hasn't been booted.
- **Undo:** copy `/boot/hd_boot.orig` back over `/boot/hd_boot`.
- **Not for ICONNET servers:** they boot `hd_atp_boot`, which this doesn't change.

## `patch_int10.py`: MS-DOS's screen on the fileserver

On a fileserver, `qdos` starts MS-DOS and takes keys, but shows nothing after "Beginning execution...". MS-DOS prints through `int 10h` (the PC video BIOS). On a workstation the console driver (task 2, the device admin, in `ws_boot`) serves it; the fileserver's driver in `hd_boot` was built without that module, so the vector stays on the kernel's bare `iret` and every character is lost. The two drivers are otherwise the same code: one 3374-byte block (ws `3D91`–`4ABF`) and the 10 bytes that set the vector (ws `2C74`) are all `hd_boot` lacks. Their data addresses differ by chunks.

The script copies that block from `ws_boot` to the end of the fileserver driver's code. It re-aims the block's 111 calls into the rest of the driver at the fileserver's copies of those routines. It moves its jump tables and code constants, and maps its data addresses to the fileserver driver's (the console table `1FA9` is `3FBF` there). The block's own data has no counterpart in `hd_boot`: a 7-entry switch table, a private stack (the handler switches to it) and 4 words. It goes in 34 new paragraphs after the driver's data, past its fixed stack (`58F5`). The driver's start-up, after it sets its other vectors, calls a small installer for `int 10h`. The driver grows by 212 code paragraphs, and the later tasks move up (task table, segment list). The boot file is re-coded and its sizes and sums fixed as for the `int 6Ch` patch.

```bash
python3 -I icon/fileserver/patch_int10.py hd_boot.patched ws_boot hd_boot.int10
rb-cli put --force IMG@1 hd_boot.int10 /boot/hd_boot
```

- **Input:** the output of `patch_hdboot.py` (MD5 `cd2ad3e3e21079e43478c71c30fdfa05`) and the 4.10.05 `ws_boot` (MD5 `0a5474ce17ea2fbc09e53cdb364cd457`); the script checks both drivers and refuses anything else. The result is `75612296ad88604d5e2d0d66e64eabbb`.
- **The table:** the script carries the 179 words it writes into the block. `derive_int10.py` works them out again from the two files (it needs `ndisasm`): it aligns the drivers, finds each call's target and the data map, and checks that every target starts the same in both.
- **Tested** in icon-emu only: on a solo ICON, `qdos a=[1]/dos/MSDOS.pf,r` shows MS-DOS, `dir`, `ver` and GW-BASIC work, and `qnx` returns to QNX. House, House's editor and Tour of the Universe still run, and workstations still start from it and run QDOS.
- **Undo:** copy `/boot/hd_boot.orig` back (this also undoes the `int 6Ch` patch).
- **After QDOS** the screen stays black and white until something sets the palette again. A workstation does the same; it is QDOS's behaviour.

## `sys.init.solo`: start a fileserver like a standalone ICON

`/config/sys.init` with three changes:

- **Workstation tasks:** every fileserver also runs the workstation tasks (`ws_tasks`), which load the floating-point library and start the environment manager.
- **Solo extras:** fileservers then run the extras from `/config/solo.sys.init`: `/sys/speech`, `snap_admin` and `/util/qnx_tty_stop` (ICON keyboard mode, which OESS programs such as Tour of the Universe need). Delete the `qnx_tty_stop` line to keep the QNX key codes at the shell.

- **No disk cache:** with 1 MB the original runs `/sys/add_cache n=35`, about 300K that nothing gives back. Beside it ICON-LOOK ([on 4.10.05](../../docs/REBUILD.md#icon-look-on-41005)) has too little memory: after a good password it ends at once and the login returns. It happens with the settings read from a real ICON, whose speech chip keeps `/sys/speech` loaded, and with realistic disk delays even without the chip; icon-emu's own fileserver settings have no speech chip, which hid it. Without the cache the largest free block is 359K instead of 134K.

This doesn't fix the editor: that needs the kernel patch above. With both, a solo ICON needs the 1 MB memory card for the editor: with 512 KB it starts and logs in, but the editor stops with **No memory** (the workstation tasks take the room). icon-gui-core's tests check all three cases on a real disk (`ICON_TEST_DISK`). QNX text files end lines with RS (`1Eh`), so convert before copying it in:

```bash
tr '\n' '\036' < icon/fileserver/sys.init.solo > sys.init.qnx
rb-cli put --force IMG@1 sys.init.qnx /config/sys.init
```

## Release 5.00

`icon-cli disk IMG solo OUT` (or the app's **Prepare the Disk for Solo Use**) makes the changes; `crates/icon-core/src/solo.rs` has them. 5.00's fileserver kernel, `icon1_fs_boot`, runs the large programs and shows MS-DOS as it is. What keeps ICON-LOOK off a fileserver's console is the start-up program, `/sys/_si`, which replaced `/config/sys.init`:

- **The environment manager.** `_si` starts `/sys/env_mgr` on workstations and standalone ICON2s only. Without it the console has the text login, and an ICON-LOOK user gets "Cluster not changed." and `Login:` again (`_ilStart`: "Environment Manager is not running"). `_si` does run `/config/user_fs_sys.init` on a fileserver if it is there (or `/config/u_sys.init.N` for node N, which wins), so the solo disk has one that starts `env_mgr` on an ICON. `_si` then goes on to the graphical login by itself. A site's own commands in the file are kept, after these.
- **The floating-point library.** `_si` mounts `/config/float.slib` on workstations only. Without it a program that calculates stops with "NO-SLIB exception 0040": Offshore Fishing does when the ship leaves port. The solo `/config/user_fs_sys.init` mounts it. Disks set up before December 8, 2026 lack it; run `solo` on them again.
- **The disk cache.** With 820K to 1.6 MB of memory `_si` always runs `/sys/add_cache n=35 t=17` on a fileserver: about 300K, which nothing gives back (`add_cache` only adds). `root` can log in beside it, but ICON-LOOK's desktop ends at once and the login returns. `_si` only starts the program, so on the solo disk `/sys/add_cache` is a program that ends at once (the release's `/sys/net_blink_on` with one jump changed); the original is `/sys/add_cache.orig`. Disks set up before December 7, 2026 have `net_blink_on` unchanged, which prints its syntax and makes `_si` say "System Initialization Error: error creating /sys/add_cache", then carry on; run `solo` on them again. Disk access is slower without the cache.
- **The database.** `/util/stop_dbase` is not executable, so QDOS leaves ICON-LOOK's database administrator running (docs/REBUILD.md).

It needs the 1 MB memory card. Tested in icon-emu only, with no workstation on the network: `student`, `teacher`, `admin` and `root` log in, the editor and courseware run, Tour of the Universe plays its opening, and MS-DOS starts from ICON-LOOK and comes back to it. Undo: copy `/sys/add_cache.orig` back and take the lines out of `/config/user_fs_sys.init`.
