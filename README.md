# icon-emu

An emulator of the Unisys/CEMCORP **ICON**, the networked school computer used in Ontario in the 1980s, and its **LEXICON** fileserver. It runs in your web browser, or from the command line with no window.

It emulates the ICON's 80186 main board well enough to run the original boot ROM and the ICON's operating system (QNX 2, ICON system software 4.10). You can install the system onto a hard disk from the original diskettes, network-boot workstations from the fileserver, log in, and use the system as a school would have.

**Try it in your browser: <https://danifunker.github.io/icon-emu/>**

**Or as a desktop app**, "ICON Emulator", for macOS, Windows and Linux (an AppImage, and .deb, .rpm and Arch packages; x64, arm64 and riscv64): see [the nightly release](https://github.com/danifunker/icon-emu/releases/tag/nightly). It runs a whole network in one window, with the boot ROM included.

The first time it starts, the app asks what to set up: an **ICON network** (a LEXICON fileserver and ICON workstations, system 4.x), a **solo ICON**, an **ICON2 network** (a LEXICON fileserver and ICON2 workstations, release 5.00) or a **standalone ICON2**. ICON2s need a hard disk image with release 5.00 already on it. **Skip** gives you one fileserver and one ICON; close the window and it asks again next time. **File > New Network…** adds others later.

The desktop app keeps its networks and preferences in `~/Library/Application Support/ICON Emulator` (macOS), `%APPDATA%\ICON Emulator` (Windows) or `~/.local/share/icon-emu` (Linux). **File > Delete This Network…** removes the open network and its machines; any network can also be deleted from its right-click menu in the sidebar. **File > Reset All Settings…** deletes every network and preference and starts again as the first time. Neither one deletes your disk images, boot ROM files or printouts.

**Insert Diskette…** on the desktop accepts raw images, Applesauce A2R captures and ImageDisk IMD files. A2R and IMD mount read-only. Wait for the insertion message before using the drive. If any sectors are missing or unreliable, the app lists their locations and keeps the readable data available. For courseware, boot the fileserver first and then insert the diskette.

**Real Monitor Look** (the **Display** button in the toolbar, or **Display** in Properties; a tick box on the web page) draws the screen as the ICON's own monitor did. Programs mix their few colours with fine patterns of dots, which ran together on the tube into creams, oranges and mauves; normally you see every dot. It is matched to a photograph of an ICON2. Screenshots follow it; the desktop apps' recordings keep the sharp dots.

**Corrected Colours** (same places, on by default) draws Math Maze's pictures in the colours stored in their files, with white text, and iPaint II's title in green and black. The game reads those colours but never uses them, so without this its green dragon is grey and its knight purple. iPaint II's title does ask for its purple; green is how it is remembered from a school's ICON2s. Nothing on the disk changes. On a real ICON, the [`mmcolour`](icon/mmcolour/README.md) program does the same for Math Maze (tried in the emulator only so far).

**Screenshots and recordings.** The desktop app's toolbar, **Machine** menu and the screen's right-click menu can take a picture or a video of the machine on display:

| Command | Mac | Windows, Linux | Result |
|---|---|---|---|
| **Copy Screenshot** | ⇧⌘C | Ctrl+Shift+C | on the clipboard |
| **Save Screenshot** | ⇧⌘S | Ctrl+Shift+S | a PNG in `ICON Emulator` in your Pictures folder |
| **Start Recording** / **Stop Recording** | ⇧⌘R | Ctrl+Shift+R | an MP4, with the machine's sound, in `ICON Emulator` in your Movies (Mac) or Videos folder |

Screenshots have a bar giving the machine's name and the time, which the Machine menu can turn off. A recording stays with the machine it was started on, even if you look at another one, and ends when that machine is switched off. On Windows and Linux, recording needs [ffmpeg](https://ffmpeg.org/) (`winget install ffmpeg`, or your system's `ffmpeg` package); the Mac needs nothing extra. The web page has the same buttons under each machine.

**The boot ROM:** the page's **Download ROM** button loads the ICON's **Rel 2.11** boot ROM, generously donated by [vintagecomputer.ca](https://vintagecomputer.ca/the-burroughs-icon-computer/). It is kept in the [rom-rel2.11 release](https://github.com/danifunker/icon-emu/releases/tag/rom-rel2.11), not in the source. You can also load your own.

**No system software is included.** You need the ICON system diskettes, as disk images. The York University Computer Museum's set is the one these instructions follow.

## Getting started

1. Open the page and click **Download ROM**, or **Load ROM…** for your own (the 32 KB image, or both 16 KB EPROM files at once). The ROM stays in your browser.
2. Follow [the rebuild guide](docs/REBUILD.md) to install the system onto a hard disk and boot a workstation.
3. [The web page guide](docs/UI.md) explains every button, including **Files**, which copies files between your computer and the ICON's disks.

## Documentation

| Guide | What it covers |
|---|---|
| [Using the web page](docs/UI.md) | The controls: ROMs, memory, power, keyboard and trackball, diskettes, hard disks |
| [Rebuilding a network from scratch](docs/REBUILD.md) | Which diskettes to use, in which order, from an empty hard disk to a working network with student accounts |
| [Installing in detail](docs/INSTALL.md) | The install, step by step, for 10 MB and 64 MB hard disks, and adding packages |
| [ICON system guides](docs/guide/README.md) | Using, teaching with and administering releases 4.10.05 and 5.00: accounts, classes, files, printing, backups |
| [Administrator notes](docs/ADMIN.md) | Drives and paths, user accounts, moving files in and out, speech, MS-DOS, shutting down |
| [Headless mode](docs/HEADLESS.md) | Running and scripting the emulator from the command line |
| [ARCNET over IP](docs/NETWORK.md) | One ICON network across several computers: share a network from the fileserver's Properties, join one from New Network (found by name on the local network, or by address) |
| [Printer](docs/printer.md) | Printing to PDF: setting up the printer, the authentic and clean looks, the parallel port |

The hardware notes ([COM9026 network chip](docs/com9026.md), [keyboard, trackball and display](docs/input_video.md), [NVRAM, clock and disk](docs/nvram_rtc_disk_install.md)) are reference material for developers.

## Building it yourself

You need Rust, with the `wasm32-unknown-unknown` target and `wasm-bindgen-cli` for the web page.

```
make web        # build the web page into web/
make serve      # build it and serve it at http://localhost:8086
make cli        # build the command-line tools: target/release/icon-cli and icon-ci
make test       # run the tests
```

If you put your ROM at the path in the `Makefile`, `make web` copies it into the local page so you don't have to load it each time. It is never published.

## License

The emulator is released under the **MIT License**; see [LICENSE](LICENSE).

The 8086/80186 CPU core (`crates/icon-core/src/cpu/i86.rs`, `i186.rs`) and the TMS5220 speech chip (`crates/icon-core/src/devices/tms5220.rs`) are ports of MAME code. They remain under the **BSD 3-Clause License**; see [THIRD_PARTY.md](THIRD_PARTY.md). The printer's built-in characters (`crates/icon-printer/src/font.rs`) are Adafruit's classic 5×8 font, under a two-clause **BSD License**. The project as a whole is therefore `MIT AND BSD-3-Clause AND BSD-2-Clause`.

Neither license covers the ICON ROM, QNX, or any Unisys/CEMCORP software. The Rel 2.11 ROM in the release is copyright CEMCORP/Burroughs/Unisys, shared for preservation and emulation.
- `disks/hd64-factory.bin` is a blank, factory-prepared 64 MB disk template. It holds blocks written by the ICON's own `hdformat`/`fdisk` tools, including part of the QNX hard-disk loader, and is not covered by either license.
- The blank-diskette template (`crates/icon-core/src/devices/fd640_blank.bin`) is an empty QNX directory and bitmap, as `dinit` writes them.

## Credits

Developed by Dani Sarfati, with special thanks to Alan Steremberg.

This would not have been possible without the help of Zbigniew Stachniak (YorkU), Hannah Chafe (University of Toronto Mississauga) and Santo Nucifora (vintagecomputer.ca).

It also builds on:

- **MAME**: the 8086/80186 CPU core is ported from MAME's `src/devices/cpu/i86`.
  - Core author: Carl. Earlier i86 work: Bryan McPhail, Oliver Bergmann, Fabrice Frances and David Hedley.
  - 80186 peripherals: Phill Harvey-Smith (rmnimbus driver), building on the Leland sound driver by Aaron Giles and Paul Leaman.
  - The TMS5220C speech synthesizer is ported from MAME's `tms5220.cpp`: Frank Palazzolo, Aaron Giles, Jonathan Gevaryahu, Raphael Nabet, Couriersud and Michael Zapf.
  - <https://github.com/mamedev/mame>
- **SingleStepTests** by Daniel Balsom (MIT): the 8086/80286 test suites used to check the CPU core. They are downloaded by `scripts/fetch_cpu_tests.py` and not included. <https://github.com/SingleStepTests>
- **York University Computer Museum (YUCoM)**: preserved and supplied the ICON ROM dumps, manuals and system diskettes this work is based on.
- **Alan's Hyperion emulator** inspired the look of the web page, with each machine drawn in HTML/CSS. <https://github.com/alanswx/Hyperion>
- **Adafruit GFX library** (BSD): its classic 5×8 font gives the emulated printer its built-in characters. <https://github.com/adafruit/Adafruit-GFX-Library>
- **[pdf-writer](https://crates.io/crates/pdf-writer)** (MIT or Apache-2.0) writes the printouts' PDFs.
- **[midir](https://crates.io/crates/midir)** (MIT) listens to MIDI keyboards in the desktop apps.
- **[qnx2fs](https://crates.io/crates/qnx2fs)** (MIT) reads and writes the ICON's QNX 2 disks for the Files panel. It is shared with RustyBackup.
- **Standard Microsystems (SMSC)**: the COM9026 datasheet, used to model the network controller.

ICON, LEXICON and Unisys are trademarks of their respective owners. QNX is a trademark of BlackBerry Limited (originally Quantum Software Systems). This project is not affiliated with any of them.
