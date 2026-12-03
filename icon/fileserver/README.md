# Fileserver patches (system software 4.10.05)

Two changes for running a LEXICON / ICON fileserver on its own, with a hard disk and no workstations. Both have been tested in icon-emu only, not yet on real hardware.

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

## `sys.init.solo`: start a fileserver like a standalone ICON

`/config/sys.init` with two changes:

- **Workstation tasks:** every fileserver also runs the workstation tasks (`ws_tasks`), which load the floating-point library and start the environment manager.
- **Solo extras:** fileservers then run the extras from `/config/solo.sys.init`: `/sys/speech`, `snap_admin` and `/util/qnx_tty_stop` (ICON keyboard mode, which OESS programs such as Tour of the Universe need). Delete the `qnx_tty_stop` line to keep the QNX key codes at the shell.

This doesn't fix the editor: that needs the kernel patch above. With both, a solo ICON needs the 1 MB memory card for the editor: with 512 KB it starts and logs in, but the editor stops with **No memory** (the workstation tasks take the room). icon-gui-core's tests check all three cases on a real disk (`ICON_TEST_DISK`). QNX text files end lines with RS (`1Eh`), so convert before copying it in:

```bash
tr '\n' '\036' < icon/fileserver/sys.init.solo > sys.init.qnx
rb-cli put --force IMG@1 sys.init.qnx /config/sys.init
```
