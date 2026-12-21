//! Right-click menus, the Properties window and each machine's last screen,
//! on [`AppController`] (see `controller::properties`).

use std::path::PathBuf;

use icon_core::network::FILESERVER;

use super::{AppAction, AppController, SCREEN_H, SCREEN_W};
use crate::controller::chrome::Icon;
use crate::controller::ids::{self, cmd};
use crate::controller::keys::STRIP;
use crate::controller::properties::{Field, FieldKind, Menu, MenuEntry, PropertiesView, Section};
use crate::controller::Enabled;
use crate::model::paths::REVEAL_LABEL;

/// The Properties window's state.
#[derive(Debug, Clone, Default)]
pub(super) struct PropsState {
    pub(super) slot: usize,
    pub(super) section: usize,
}

/// An id that does `id` on machine `slot` (selecting it first).
pub fn on_machine(slot: usize, id: &str) -> String {
    format!("on.{slot}/{id}")
}

impl AppController {
    fn entry(&self, id: impl Into<String>, label: impl Into<String>) -> MenuEntry {
        let id = id.into();
        let (enabled, checked) = match self.action_for(&id) {
            Some(a) => (self.enabled(&a), self.checked(&id)),
            None => (Enabled::Yes, false),
        };
        MenuEntry { id, label: label.into(), enabled, checked }
    }

    fn entry_if(&self, id: impl Into<String>, label: impl Into<String>, ok: bool, why: &str) -> MenuEntry {
        let mut e = self.entry(id, label);
        if !ok {
            e.enabled = Enabled::No(why.into());
        }
        e
    }

    /// Whether the control with widget id `id` can be used now (and why
    /// not), and whether it shows as checked: menus, toolbar drop-downs and
    /// buttons ask this. ICON keys (`key.*`) and Paste need a machine that
    /// is on; ids with no action are always enabled.
    pub fn state(&self, id: &str) -> (Enabled, bool) {
        let on = || Enabled::when(self.is_on(self.selected()), || "Power it on first".into());
        if id.starts_with("key.") || id == cmd::PASTE {
            return (on(), self.checked(id));
        }
        match self.action_for(id) {
            Some(a) => (self.enabled(&a), self.checked(id)),
            None => (Enabled::Yes, self.checked(id)),
        }
    }

    /// A toolbar item's drop-down (Keys, Diskette) as a menu: its
    /// `ToolItem::menu` with each entry's state.
    pub fn toolbar_menu(&self, id: &str) -> Option<Menu> {
        let tb = self.toolbar();
        let item = tb.leading.iter().chain(&tb.trailing).find(|i| i.id == id)?;
        if item.menu.is_empty() {
            return None;
        }
        let mut m = Menu::default();
        let mut section = Vec::new();
        for (label, id) in &item.menu {
            if label.is_empty() {
                m.sections.push(std::mem::take(&mut section));
                continue;
            }
            let (enabled, checked) = self.state(id);
            section.push(MenuEntry { id: id.clone(), label: label.clone(), enabled, checked });
        }
        m.sections.push(section);
        Some(m)
    }

    /// The main window's title: "ICON workstation 1 — Running · Lab 3".
    pub fn window_title(&self) -> String {
        let s = self.selected();
        format!("{} — {} · {}", self.machine_label(s), if self.is_on(s) { "Running" } else { "Off" }, self.network_name())
    }

    /// A machine's right-click menu in the library.
    pub fn machine_menu(&self, slot: usize) -> Menu {
        if slot >= self.slots() {
            return Menu::default();
        }
        let on = self.is_on(slot);
        let mut m = Menu::default();
        // The label says what it does; a checkmark beside "Power Off" while
        // the machine runs would read as "it is off".
        let mut power = self.entry(ids::power(slot), if on { "Power Off" } else { "Power On" });
        power.checked = false;
        m.sections.push(vec![
            power,
            self.entry_if(on_machine(slot, cmd::CAPTURE), "Capture Keyboard and Mouse", on, "Power it on first"),
            self.entry_if(on_machine(slot, cmd::FULL_SCREEN), "Full Screen", on, "Power it on first"),
        ]);
        if slot == FILESERVER {
            m.sections.push(vec![
                self.entry(cmd::FILES, "Files on the Disks…"),
                self.entry(cmd::PRINTER, "Printer and Printouts…"),
                self.entry(cmd::INSERT_FLOPPY, "Insert Diskette…"),
                self.entry(cmd::EJECT_FLOPPY, "Eject Diskette"),
                self.entry(cmd::SHOW_HARD_DISK, format!("Hard Disk: {REVEAL_LABEL}")),
            ]);
        }
        m.sections.push(vec![self.entry(ids::nvram(slot), "NVRAM Settings…"), self.entry(ids::properties(slot), "Properties…")]);
        if slot > 1 && slot + 1 == self.slots() {
            m.sections.push(vec![self.entry(cmd::REMOVE_WORKSTATION, "Remove This Workstation")]);
        }
        m
    }

    /// The display's options, as the toolbar and the screen's menu list them.
    pub(super) fn display_entries(&self) -> [(&'static str, &'static str); 2] {
        [("Real Monitor Look", cmd::REAL_MONITOR), ("Corrected Colours (Math Maze, iPaint II)", cmd::CORRECTED_COLOURS)]
    }

    /// The screen's right-click menu (while the mouse is not captured).
    pub fn screen_menu(&self) -> Menu {
        let s = self.selected();
        let mut m = Menu::default();
        m.sections.push(vec![self.entry_if(cmd::PASTE, "Paste", self.is_on(s), "Power it on first"), self.entry(cmd::TYPE_TEXT, "Type Text…")]);
        m.sections.push(vec![self.entry(cmd::CAPTURE, "Capture Keyboard and Mouse"), self.entry(cmd::FULL_SCREEN, "Full Screen")]);
        m.sections.push(self.display_entries().into_iter().map(|(label, id)| self.entry(id, label)).collect());
        let mut record = self.entry(cmd::RECORD, self.menu_label(cmd::RECORD).unwrap_or_default());
        record.checked = false; // the label says it
        m.sections.push(vec![self.entry(cmd::COPY_SCREENSHOT, "Copy Screenshot"), self.entry(cmd::SAVE_SCREENSHOT, "Save Screenshot"), record]);
        m.sections.push(vec![self.entry(ids::nvram(s), "NVRAM Settings…"), self.entry(ids::properties(s), "Properties…")]);
        m.submenus.push(("ICON Keys".into(), STRIP.iter().map(|k| self.entry_if(k.id, format!("{}  ({})", k.label, k.host), self.is_on(s), "Power it on first")).collect()));
        m
    }

    /// The Files window's right-click menu on its file list.
    pub fn files_menu(&self) -> Menu {
        let mut m = Menu::default();
        if self.files().and_then(|f| f.selected_row()).is_some() {
            m.sections.push(vec![
                self.entry(cmd::FILES_OPEN, "Open"),
                self.entry(cmd::FILES_EDIT, "Open in Editor"),
                self.entry(cmd::FILES_EXPORT, "Export…"),
                self.entry(cmd::FILES_COPY, "Copy To…"),
                self.entry(cmd::FILES_DELETE, "Delete…"),
            ]);
        }
        m.sections.push(vec![
            self.entry(cmd::FILES_IMPORT, "Import Files…"),
            self.entry(cmd::FILES_NEW_FOLDER, "New Folder…"),
            self.entry(cmd::FILES_REFRESH, "Refresh"),
        ]);
        m
    }

    // ---- Properties -------------------------------------------------------------

    /// The Properties window's contents, while it is open.
    pub fn properties(&self) -> Option<PropertiesView> {
        let st = self.props.as_ref()?;
        let slot = st.slot;
        let fs = slot == FILESERVER;
        let mut sections = Vec::new();

        // General.
        let general = vec![
            Field::new("prop.machine", "Machine", FieldKind::Note { text: self.machine_label(slot), warn: false }),
            Field::new(
                "prop.nvram",
                "Node",
                FieldKind::Path { value: format!("node {} · {}", self.node(slot), self.nvram_summary(slot).unwrap_or_default()), buttons: vec![("NVRAM Settings…".into(), ids::nvram(slot))] },
            )
            .help("The node number, boot order, monitor and the rest live in the machine's NVRAM chip."),
            Field::new(
                ids::PROP_RAM,
                "Memory",
                FieldKind::Choice { options: vec!["512 KB".into(), "1 MB (CEMCORP upgrade card)".into()], selected: (self.ram_kb() == 1024) as usize },
            )
            .help("For every machine, from its next power-on. 1 MB needs the Rel 2.11 boot ROM.")
            .enabled(self.enabled(&AppAction::SetRamKb(1024))),
            Field::new(cmd::SOUND, "Sound", FieldKind::Toggle(self.sound())).help("The speakers and the speech chip, for the whole app."),
        ];
        sections.push(Section {
            id: "general",
            title: "General",
            summary: format!("node {} · {}", self.node(slot), if self.ram_kb() == 1024 { "1 MB" } else { "512 KB" }),
            icon: if fs { Icon::Fileserver } else { Icon::Workstation },
            fields: general,
        });

        // Display.
        sections.push(Section {
            id: "display",
            title: "Display",
            summary: if self.settings.real_monitor { "like a real monitor" } else { "sharp dots" }.into(),
            icon: Icon::Monitor,
            fields: vec![
                Field::new(cmd::REAL_MONITOR, "Real monitor look", FieldKind::Toggle(self.settings.real_monitor))
                    .help("Dots run together and colours are softer, as on the ICON's own monitor. Off: every dot is sharp. For every machine, at once."),
                Field::new(cmd::CORRECTED_COLOURS, "Corrected colours", FieldKind::Toggle(self.settings.corrected_colours))
                    .help("Math Maze's pictures in the colours stored in their files, with white text, and iPaint II's title in green and black. Off: the purple the programs ask for. Other programs are not changed."),
                Field::new(
                    "prop.monitor",
                    "Monitor",
                    FieldKind::Path { value: self.monitor_label(slot), buttons: vec![("Change in NVRAM Settings…".into(), ids::nvram(slot))] },
                )
                .help("The kind of monitor this machine's NVRAM says it has. Programs get the wrong colours when it is the wrong one: with Colour RGB, set_colour's dark blue comes out red."),
            ],
        });

        // Boot ROM: an ICON2 always has icon-emu's own; the ICON ROMs are for
        // the ICONs and the LEXICON.
        if self.net.kind(slot) == icon_core::network::ICON2 {
            sections.push(Section {
                id: "rom",
                title: "Boot ROM",
                summary: "ICON2 ROM (built in)".into(),
                icon: Icon::Rom,
                fields: vec![Field::new(
                    "prop.rom",
                    "Boot ROM",
                    FieldKind::Note {
                        text: "icon-emu's own ICON2 ROM, built in: written for icon-emu, under the MIT licence. It boots from the fileserver, or from the Disk card's hard disk, as the NVRAM says. The ICON boot ROMs chosen here are for the ICONs and the LEXICON; an ICON2 doesn't use them.".into(),
                        warn: false,
                    },
                )],
            });
        } else {
            let own = if fs { (cmd::CHOOSE_ROM_FS, "Choose for the Fileserver…") } else { (cmd::CHOOSE_ROM_WS, "Choose for the Workstations…") };
            sections.push(Section {
                id: "rom",
                title: "Boot ROM",
                summary: self.rom_label(),
                icon: Icon::Rom,
                fields: vec![Field::new(
                    "prop.rom",
                    "Boot ROM",
                    FieldKind::Path {
                        value: self.rom_label(),
                        buttons: vec![
                            ("Choose for Every Machine…".into(), cmd::CHOOSE_ROM.into()),
                            (own.1.into(), own.0.into()),
                            ("Same for Every Machine".into(), cmd::SAME_ROM.into()),
                            ("Built-in".into(), cmd::BUNDLED_ROM.into()),
                        ],
                    },
                )
                .help("The 32 KB image, the two 16 KB EPROMs interleaved. Machines pick a new ROM up at their next power-on.")],
            });
        }

        if fs {
            let at = |id: &str, path: Option<String>, show: &str| path.map(|value| Field::new(id, "Location", FieldKind::Path { value, buttons: vec![(REVEAL_LABEL.into(), show.into())] }));
            sections.push(Section {
                id: "storage",
                title: "Storage",
                summary: self.hard_disk().unwrap_or_else(|| "no hard disk".into()),
                icon: Icon::HardDisk,
                fields: [
                    Some(Field::new(
                        "prop.hard-disk",
                        "Hard disk",
                        FieldKind::Path {
                            value: self.hard_disk().unwrap_or_else(|| "none".into()),
                            buttons: vec![
                                ("Open…".into(), cmd::OPEN_HARD_DISK.into()),
                                ("New 10 MB…".into(), cmd::NEW_HARD_DISK_10.into()),
                                ("New 64 MB…".into(), cmd::NEW_HARD_DISK_64.into()),
                                (format!("New {} MB…", icon_core::lexicon::NEW_MB), cmd::NEW_HARD_DISK_LARGE.into()),
                                ("Save a Copy…".into(), cmd::SAVE_HARD_DISK_AS.into()),
                                ("Detach".into(), cmd::DETACH_HARD_DISK.into()),
                            ],
                        },
                    )
                    .help("An image file; what the ICON writes is written back to it. Changed only while the fileserver is off.")),
                    at("prop.hard-disk-at", self.hard_disk_path(), cmd::SHOW_HARD_DISK),
                    Some(Field::new(
                        "prop.diskette",
                        "Diskette",
                        FieldKind::Path {
                            value: self.floppy().unwrap_or_else(|| "none".into()),
                            buttons: vec![
                                ("Insert…".into(), cmd::INSERT_FLOPPY.into()),
                                ("New Blank…".into(), cmd::NEW_FLOPPY.into()),
                                ("New 1.44 MB…".into(), cmd::NEW_FLOPPY_1440.into()),
                                ("Eject".into(), cmd::EJECT_FLOPPY.into()),
                                ("Save a Copy…".into(), cmd::SAVE_FLOPPY_AS.into()),
                            ],
                        },
                    )),
                    at("prop.diskette-at", self.floppy_path(), cmd::SHOW_FLOPPY),
                    Some(Field::new(
                        "prop.files",
                        "",
                        FieldKind::Buttons(if self.settings.solo {
                            vec![
                                ("Files on the Disks…".into(), cmd::FILES.into()),
                                ("Prepare the Disk for Solo Use".into(), cmd::PREPARE_SOLO.into()),
                                ("1.44 MB Diskettes On/Off".into(), cmd::HD_DISKETTES.into()),
                            ]
                        } else {
                            vec![("Files on the Disks…".into(), cmd::FILES.into()), ("1.44 MB Diskettes On/Off".into(), cmd::HD_DISKETTES.into())]
                        }),
                    )
                    .help(if self.settings.solo {
                        "Solo use (4.10.05): patches the fileserver kernel so House's editor and other large programs run and QDOS shows MS-DOS, and starts the workstation tasks, speech and ICON keyboard mode. Release 5.00 (1 MB): starts ICON-LOOK on this machine, without the 300K disk cache. The originals are kept. 1.44 MB Diskettes On/Off (release 5.00, an emulator extra): lets the fileserver use 1.2 and 1.44 MB diskettes."
                    } else {
                        "1.44 MB Diskettes On/Off (release 5.00, an emulator extra; no real ICON has the drive): lets the fileserver use 1.2 and 1.44 MB diskettes. Power every machine off first."
                    })),
                ]
                .into_iter()
                .flatten()
                .collect(),
            });
            let look = self.settings.print_look;
            let count = self.printer.printouts.len();
            sections.push(Section {
                id: "printer",
                title: "Printer",
                summary: format!("{} · {count} printout{}", if self.settings.printer_online { "on-line" } else { "off-line" }, if count == 1 { "" } else { "s" }),
                icon: Icon::Printer,
                fields: vec![
                    Field::new(cmd::PRINT_ONLINE, "On-line", FieldKind::Toggle(self.settings.printer_online))
                        .help("Panasonic KX-P1091 (Epson FX-80) on the parallel port. Off-line, the ICON waits, as for a real printer."),
                    Field::new(
                        "prop.look",
                        "New printouts",
                        FieldKind::Toggles(vec![
                            ("Clean (Courier)".into(), cmd::PRINT_CLEAN.into(), look.clean),
                            ("Green-bar paper".into(), cmd::PRINT_GREEN_BAR.into(), look.green_bar),
                            ("Worn ribbon".into(), cmd::PRINT_WORN.into(), look.worn_ribbon),
                            ("Sprocket strips".into(), cmd::PRINT_TRACTOR.into(), look.tractor),
                        ]),
                    ),
                    Field::new("prop.printouts", "", FieldKind::Buttons(vec![("Printer and Printouts…".into(), cmd::PRINTER.into())])),
                ],
            });
        }

        // ARCNET over IP: publishing this network, or the hub it joined.
        if fs {
            if let Some(hub) = self.joined() {
                sections.push(Section {
                    id: "shared",
                    title: "Shared Network",
                    summary: if self.connected() { "connected".into() } else { "not connected".into() },
                    icon: Icon::Network,
                    fields: vec![
                        Field::new("hub.status", "Status", FieldKind::Note { text: self.link_status(), warn: !self.connected() }),
                        Field::new(ids::HUB_ADDRESS, "Address", FieldKind::Text { value: hub.address.clone(), monospace: true })
                            .help("The computer that has this network's fileserver: its name or IP address, and :port if it isn't 7400."),
                        Field::new(ids::HUB_PASSWORD, "Password", FieldKind::Text { value: hub.password.clone().unwrap_or_default(), monospace: false })
                            .help("If that network has one. Saved in this network's file, unencrypted."),
                        Field::new(
                            "hub.buttons",
                            "",
                            FieldKind::Buttons(if self.link.changed.is_some() {
                                vec![("Connect Again".into(), ids::HUB_RECONNECT.into()), ("Trust the New Identity".into(), ids::HUB_TRUST.into())]
                            } else {
                                vec![("Connect Again".into(), ids::HUB_RECONNECT.into())]
                            }),
                        ),
                    ],
                });
            } else if !self.settings.solo {
                let share = self.config.network.share.clone().unwrap_or_default();
                let on = share.enabled;
                let off = |f: Field| if on { f } else { f.enabled(Enabled::No("Share the network first".into())) };
                sections.push(Section {
                    id: "sharing",
                    title: "Sharing",
                    summary: if on { "shared".into() } else { "not shared".into() },
                    icon: Icon::Network,
                    fields: vec![
                        Field::new(ids::SHARE_ON, "Share this network", FieldKind::Toggle(on))
                            .help("Other computers running the ICON emulator can join it: their workstations boot from this fileserver (ARCNET over IP)."),
                        off(Field::new(ids::SHARE_WHERE, "Who can join", FieldKind::Choice { options: vec!["Only this computer".into(), "Computers on the local network".into()], selected: share.local_network as usize })
                            .help("On the local network it is announced, so others find it in New Network. Don't open it to the internet: the disks hold the Unisys system software.")),
                        off(Field::new(ids::SHARE_PORT, "Port", FieldKind::Text { value: share.port.to_string(), monospace: true }).help("TCP port, 7400 unless something else uses it.")),
                        off(Field::new(ids::SHARE_PASSWORD, "Password", FieldKind::Text { value: share.password.clone().unwrap_or_default(), monospace: false })
                            .help("Asked of every computer that joins; empty for none. Saved in this network's file, unencrypted.")),
                        Field::new("share.status", "Status", FieldKind::Note { text: if on { self.link_status() } else { "Only this computer's machines use this network.".into() }, warn: false }),
                    ],
                });
            }
        }

        let selected = st.section.min(sections.len() - 1);
        Some(PropertiesView { slot, title: format!("{} — Properties", self.machine_label(slot)), sections, selected })
    }

    /// Open Properties for `slot` at the section named `section`.
    pub(super) fn open_properties(&mut self, slot: usize, section: &str) {
        if slot >= self.slots() {
            return;
        }
        self.props = Some(PropsState { slot, section: 0 });
        let at = self.properties().and_then(|v| v.sections.iter().position(|s| s.id == section)).unwrap_or(0);
        if let Some(p) = &mut self.props {
            p.section = at;
        }
    }

    // ---- The last screen ----------------------------------------------------------

    fn screens_dir(&self) -> PathBuf {
        self.data_dir().join("screens").join(&self.network_id)
    }

    /// Keep what a machine's screen showed as it powers off. A blank screen
    /// (it was still starting, say) does not replace an earlier picture.
    pub(super) fn keep_last_screen(&mut self, slot: usize) {
        let px = self.net.screen(slot);
        if px.len() != SCREEN_W * SCREEN_H * 4 {
            return;
        }
        if self.last_screen(slot).is_some() && px.chunks_exact(4).all(|p| p == &px[..4]) {
            return;
        }
        let dir = self.screens_dir();
        let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join(format!("slot-{slot}.rgba")), &px));
        let when = chrono::Local::now().format("%b %-d, %H:%M").to_string();
        if self.last_screens.len() <= slot {
            self.last_screens.resize(slot + 1, None);
        }
        self.last_screens[slot] = Some((px, when));
    }

    pub(super) fn load_last_screens(&mut self) {
        let dir = self.screens_dir();
        self.last_screens = (0..self.slots())
            .map(|slot| {
                let p = dir.join(format!("slot-{slot}.rgba"));
                let px = std::fs::read(&p).ok().filter(|b| b.len() == SCREEN_W * SCREEN_H * 4)?;
                let when = std::fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%b %-d, %H:%M").to_string())
                    .unwrap_or_default();
                Some((px, when))
            })
            .collect();
    }

    /// What a machine's screen showed when it was last powered off (640x240
    /// RGBA), and when.
    pub fn last_screen(&self, slot: usize) -> Option<(&[u8], &str)> {
        self.last_screens.get(slot)?.as_ref().map(|(px, w)| (px.as_slice(), w.as_str()))
    }
}
