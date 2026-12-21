//! The main window's view models on [`AppController`] (see `controller::chrome`).

use icon_core::network::FILESERVER;

use super::AppController;
use crate::controller::chrome::{Icon, Light, MachineRow, StatusBar, Summary, SummaryRow, ToolItem, Toolbar};
use crate::controller::ids::{self, cmd, light};
use crate::controller::keys::STRIP;
use crate::model::paths::REVEAL_LABEL;

/// How Ctrl (Cmd) + Shift + `key` is written in a tooltip.
fn shortcut(key: char) -> String {
    format!("{}{key}", if cfg!(target_os = "macos") { "⇧⌘" } else { "Ctrl+Shift+" })
}

/// The summary's line under a disk: its image file's full path, and a button
/// that shows the file.
fn location(path: Option<String>, show: &str) -> Option<SummaryRow> {
    path.map(|value| SummaryRow { label: "Location", value, action: Some((REVEAL_LABEL, show.into())) })
}

impl AppController {
    /// The toolbar for the selected machine.
    pub fn toolbar(&self) -> Toolbar {
        let s = self.selected();
        let on = self.is_on(s);
        let mut keys: Vec<(String, String)> = STRIP.iter().map(|k| (format!("{}  ({})", k.label, k.host), k.id.to_string())).collect();
        keys.push((String::new(), String::new()));
        keys.push(("Type Text…".into(), cmd::TYPE_TEXT.into()));
        let diskette = vec![
            ("Insert Diskette…".to_string(), cmd::INSERT_FLOPPY.to_string()),
            ("New Blank Diskette…".into(), cmd::NEW_FLOPPY.into()),
            ("New Blank 1.44 MB Diskette…".into(), cmd::NEW_FLOPPY_1440.into()),
            ("Eject".into(), cmd::EJECT_FLOPPY.into()),
            (String::new(), String::new()),
            ("Save a Copy of the Diskette…".into(), cmd::SAVE_FLOPPY_AS.into()),
        ];
        let mut display: Vec<(String, String)> = self.display_entries().map(|(l, id)| (l.to_string(), id.to_string())).into();
        display.push((String::new(), String::new()));
        display.push(("Display Settings…".into(), cmd::DISPLAY.into()));
        Toolbar {
            leading: vec![
                ToolItem {
                    id: cmd::POWER,
                    icon: Icon::Power,
                    label: "Power",
                    tooltip: if on { format!("Power off {}", self.machine_label(s)) } else { format!("Power on {}", self.machine_label(s)) },
                    menu: Vec::new(),
                },
                ToolItem {
                    id: cmd::CAPTURE,
                    icon: Icon::Capture,
                    label: "Capture",
                    tooltip: format!("Exclusive mode: keyboard and mouse go to the ICON. {} exits. Clicking the screen does it too.", Self::release_keys()),
                    menu: Vec::new(),
                },
                ToolItem {
                    id: cmd::FULL_SCREEN,
                    icon: Icon::FullScreen,
                    label: "Full Screen",
                    tooltip: format!("Full screen ({} leaves)", Self::release_keys()),
                    menu: Vec::new(),
                },
                ToolItem { id: ids::toolbar::DISPLAY, icon: Icon::Monitor, label: "Display", tooltip: "How the screen looks: real monitor look, corrected colours".into(), menu: display },
                ToolItem {
                    id: cmd::COPY_SCREENSHOT,
                    icon: Icon::CopyScreenshot,
                    label: "Copy Screenshot",
                    tooltip: format!("Copy a screenshot of {} ({})", self.machine_label(s), shortcut('C')),
                    menu: Vec::new(),
                },
                ToolItem {
                    id: cmd::SAVE_SCREENSHOT,
                    icon: Icon::SaveScreenshot,
                    label: "Save Screenshot",
                    tooltip: format!("Save a screenshot of {} in Pictures/ICON Emulator ({})", self.machine_label(s), shortcut('S')),
                    menu: Vec::new(),
                },
                ToolItem {
                    id: cmd::RECORD,
                    icon: if self.recording().is_some() { Icon::Stop } else { Icon::Record },
                    label: "Record",
                    tooltip: match self.recording() {
                        Some(r) => format!("Stop recording {} ({})", self.machine_label(r), shortcut('R')),
                        None => format!("Record {}'s screen and sound in {}/ICON Emulator ({})", self.machine_label(s), if cfg!(target_os = "macos") { "Movies" } else { "Videos" }, shortcut('R')),
                    },
                    menu: Vec::new(),
                },
                ToolItem { id: ids::toolbar::KEYS, icon: Icon::Keys, label: "Keys", tooltip: "ICON keys this keyboard lacks, and Type Text".into(), menu: keys },
                ToolItem {
                    id: ids::toolbar::DISKETTE,
                    icon: Icon::Diskette,
                    label: "Diskette",
                    tooltip: format!("The fileserver's diskette: {}", self.floppy_path().unwrap_or_else(|| "none".into())),
                    menu: diskette,
                },
            ],
            trailing: vec![
                ToolItem { id: cmd::FILES, icon: Icon::Files, label: "Files", tooltip: "Files on the hard disk and diskette".into(), menu: Vec::new() },
                ToolItem { id: cmd::PRINTER, icon: Icon::Printer, label: "Printer", tooltip: "The fileserver's printer and its printouts".into(), menu: Vec::new() },
                ToolItem {
                    id: cmd::NVRAM,
                    icon: Icon::Nvram,
                    label: "NVRAM",
                    tooltip: format!("{}'s NVRAM settings: boot order, node, memory test, monitor…", self.machine_label(s)),
                    menu: Vec::new(),
                },
                ToolItem {
                    id: cmd::PROPERTIES,
                    icon: Icon::Properties,
                    label: "Properties",
                    tooltip: format!("{}'s properties: boot ROM, memory, disks, printer", self.machine_label(s)),
                    menu: Vec::new(),
                },
            ],
        }
    }

    /// The machines, for the sidebar.
    pub fn machines(&self) -> Vec<MachineRow> {
        (0..self.slots())
            .map(|slot| MachineRow {
                slot,
                id: ids::machine(slot),
                icon: if slot == FILESERVER && !self.settings.solo { Icon::Fileserver } else { Icon::Workstation },
                name: self.machine_label(slot),
                // A joined network's fileserver is its link to the hub.
                subtitle: match self.link_short().filter(|_| slot == FILESERVER) {
                    Some(link) => format!("node {} · {link}", self.node(slot)),
                    None => format!("node {}", self.node(slot)),
                },
                running: self.is_on(slot),
                trouble: self.lights(slot).trouble || (slot == FILESERVER && self.joined().is_some() && !self.connected()),
            })
            .collect()
    }

    /// The page for the selected machine while it is off.
    pub fn summary(&self) -> Summary {
        let s = self.selected();
        let fs = s == FILESERVER;
        let icon2 = self.net.kind(s) == icon_core::network::ICON2;
        let mut rows = vec![if icon2 {
            SummaryRow { label: "Boot ROM", value: "icon-emu's own ICON2 ROM (built in)".into(), action: None }
        } else {
            SummaryRow { label: "Boot ROM", value: self.rom_label(), action: Some(("Choose…", cmd::CHOOSE_ROM.into())) }
        }];
        if !icon2 {
            rows.push(SummaryRow {
                label: "Memory",
                value: if self.ram_kb() == 1024 { "1 MB (CEMCORP upgrade card)".into() } else { "512 KB".into() },
                action: None,
            });
        }
        if fs && icon2 {
            rows.push(SummaryRow {
                label: "Hard disk",
                value: self.hard_disk().map(|d| format!("{d}, on the Disk card")).unwrap_or_else(|| "none".into()),
                action: Some(if self.hard_disk().is_some() { ("Files…", cmd::FILES.into()) } else { ("Open…", cmd::OPEN_HARD_DISK.into()) }),
            });
            rows.extend(location(self.hard_disk_path(), cmd::SHOW_HARD_DISK));
        } else if fs {
            rows.push(SummaryRow {
                label: "Hard disk",
                value: self.hard_disk().unwrap_or_else(|| "none".into()),
                action: Some(if self.hard_disk().is_some() { ("Files…", cmd::FILES.into()) } else { ("Open…", cmd::OPEN_HARD_DISK.into()) }),
            });
            rows.extend(location(self.hard_disk_path(), cmd::SHOW_HARD_DISK));
            rows.push(SummaryRow {
                label: "Diskette",
                value: self.floppy().unwrap_or_else(|| "none".into()),
                action: Some(if self.floppy().is_some() { ("Eject", cmd::EJECT_FLOPPY.into()) } else { ("Insert…", cmd::INSERT_FLOPPY.into()) }),
            });
            rows.extend(location(self.floppy_path(), cmd::SHOW_FLOPPY));
            rows.push(SummaryRow {
                label: "Printer",
                value: format!("Panasonic KX-P1091, {}", if self.settings.printer_online { "on-line" } else { "off-line" }),
                action: Some(("Printer…", cmd::PRINTER.into())),
            });
        }
        let boots = self
            .nvram_summary(s)
            .unwrap_or_else(|| "built-in settings".into());
        rows.push(SummaryRow {
            label: "NVRAM",
            value: format!("{}{}", if self.net.has_own_nvram(s) { "its own · " } else { "built-in · " }, boots),
            action: Some(("NVRAM Settings…", ids::nvram(s))),
        });
        Summary {
            icon: if fs && !self.settings.solo { Icon::Fileserver } else { Icon::Workstation },
            title: self.machine_label(s),
            subtitle: if self.settings.solo && icon2 {
                format!("standalone · node {} · {} · off", self.node(s), self.network_name())
            } else if self.settings.solo {
                format!("standalone · {} · off", self.network_name())
            } else {
                format!("ICONET node {} · {} · off", self.node(s), self.network_name())
            },
            rows,
            warning: (!icon2 && self.roms[if fs { 0 } else { 1 }].is_none())
                .then(|| "No boot ROM: choose the ICON's 32 KB boot ROM image before powering on.".to_string()),
            last_screen: self.last_screen(s).map(|(_, when)| format!("The screen when it was switched off, {when}")),
        }
    }

    /// "boots from network (server node 1) · Roland Colour CC-141"
    pub(super) fn nvram_summary(&self, slot: usize) -> Option<String> {
        let image = self.net.nvram(slot);
        if image.len() == icon_core::icon2nv::FILE_LEN {
            let fields = icon_core::icon2nv::fields(&icon_core::icon2nv::from_bin(&image).ok()?);
            let get = |n: &str| fields.iter().find(|f| f.name == n).map(|f| f.meaning.clone()).unwrap_or_default();
            return Some(format!("{} · {}", get("card"), get("monitor")));
        }
        let words = icon_core::nvconfig::from_bin(&image).ok()?;
        let fields = icon_core::nvconfig::fields(&words);
        let get = |n: &str| fields.iter().find(|f| f.name == n).map(|f| f.value.clone()).unwrap_or_default();
        let loaders = get("loaders").replace(',', ", then ").replace("hd", "hard disk");
        let server = get("server");
        let boots = if loaders.contains("network") && server != self.node(slot).to_string() {
            format!("boots from {loaders} (server node {server})")
        } else {
            format!("boots from {loaders}")
        };
        Some(format!("{boots} · {}", icon_core::nvconfig::monitor(&words).1))
    }

    /// The monitor a machine's NVRAM says it has, as nv_config names it.
    pub(super) fn monitor_label(&self, slot: usize) -> String {
        let image = self.net.nvram(slot);
        if let (true, Ok(w)) = (image.len() == icon_core::icon2nv::FILE_LEN, icon_core::icon2nv::from_bin(&image)) {
            return icon_core::icon2nv::fields(&w).into_iter().find(|f| f.name == "monitor").map(|f| f.meaning.replace("Monitor: ", "")).unwrap_or_default();
        }
        icon_core::nvconfig::from_bin(&image).map(|w| icon_core::nvconfig::monitor(&w).1.to_string()).unwrap_or_default()
    }

    /// The status bar for the selected machine.
    pub fn status_bar(&self) -> StatusBar {
        let s = self.selected();
        let on = self.is_on(s);
        let l = self.lights(s);
        let mut state = match self.net.node(s) {
            Some(n) if on => format!("Running · node {n}"),
            _ => "Off".to_string(),
        };
        state += &format!(" · {} packets", self.net.packets());
        // A joined network without its hub: no fileserver, whatever is selected.
        let lost = match self.link_short() {
            Some(link) if !self.connected() => Some(link),
            _ => None,
        };
        if let Some(link) = lost {
            state += &format!(" · shared network {link}");
        }
        let mut lights = Vec::new();
        if let Some(t) = self.recording_text() {
            state = format!("● Recording {t} · {state}");
            lights.push(Light { id: light::RECORDING, icon: Icon::Stop, enabled: true, active: true, fault: true, tooltip: "Recording — click to stop".into() });
        }
        if s == FILESERVER {
            lights.push(Light {
                id: light::HARD_DISK,
                icon: Icon::HardDisk,
                enabled: on && self.hard_disk.is_some(),
                active: l.hard_disk,
                fault: false,
                tooltip: match self.hard_disk_path() {
                    Some(p) => format!("Hard disk: {p} — click for its files"),
                    None => "Hard disk: none".into(),
                },
            });
            lights.push(Light {
                id: light::DISKETTE,
                icon: Icon::Diskette,
                enabled: on,
                active: l.floppy,
                fault: false,
                tooltip: match self.floppy_path() {
                    Some(f) => format!("Diskette: {f} — click for its files"),
                    None => "No diskette — click to insert one".into(),
                },
            });
            lights.push(Light {
                id: light::PRINTER,
                icon: Icon::Printer,
                enabled: on && self.settings.printer_online,
                active: self.net.printer_busy(FILESERVER),
                fault: false,
                tooltip: format!(
                    "Printer: {} — click for the printouts",
                    if !self.settings.printer_online { "off-line" } else if self.net.printer_busy(FILESERVER) { "printing" } else { "ready" }
                ),
            });
        }
        lights.push(Light {
            id: light::NETWORK,
            icon: Icon::Network,
            enabled: on,
            active: self.net_busy.get(s).copied().unwrap_or(false),
            fault: lost.is_some(),
            tooltip: format!(
                "ICONET: node {}, {}; {} packets on the segment{}",
                self.node(s),
                if l.network_ready { "receiver armed" } else { "not listening" },
                self.net.packets(),
                match (lost, self.link_short()) {
                    (Some(link), _) => format!(". The shared network: {link} (its fileserver's Properties > Shared Network)"),
                    (None, Some(link)) => format!(". The shared network: {link}"),
                    _ => String::new(),
                }
            ),
        });
        lights.push(Light {
            id: light::CAPTURE,
            icon: Icon::Capture,
            enabled: on,
            active: self.captured.is_some(),
            fault: false,
            tooltip: if self.captured.is_some() {
                format!("Exclusive mode — {} exits", Self::release_keys())
            } else {
                "Click for exclusive mode (keyboard and mouse go to the ICON)".into()
            },
        });
        lights.push(Light {
            id: light::TROUBLE,
            icon: Icon::Trouble,
            enabled: on,
            active: l.working,
            fault: l.trouble,
            tooltip: if l.trouble {
                "Trouble light: lit by the self-test (it blinks an error code if a test fails)".into()
            } else if l.working {
                "Trouble light: the running system uses it to show it is working".into()
            } else {
                "Trouble light: off".into()
            },
        });
        StatusBar { state, lights, exit_keys: self.exit_keys() }
    }
}
