//! The app's working settings: the open network (`icon_core::config`, see
//! `super::library`) and the app's preferences, as the controller uses them.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// A boot ROM the user chose for every machine; `None` uses the one
    /// shipped with the app.
    pub rom: Option<PathBuf>,
    /// The fileserver's and the workstations' own ROMs, where they differ.
    pub fs_rom: Option<PathBuf>,
    pub ws_rom: Option<PathBuf>,
    /// 512, or 1024 for the CEMCORP 1 MB upgrade card (needs Rel 2.11).
    pub ram_kb: u32,
    /// ICON workstations on the segment (slots 1..=workstations); none for a solo ICON.
    pub workstations: usize,
    /// Each workstation's kind ("icon" or "icon2"), slot 1 first; missing = "icon".
    pub kinds: Vec<String>,
    /// A solo ICON: the one machine, on its own.
    pub solo: bool,
    /// An ICON2 network (release 5.00); with `solo`, a standalone ICON2.
    pub icon2: bool,
    pub sound: bool,
    /// The fileserver's hard disk image, written back as the ICON changes it.
    pub hard_disk: Option<PathBuf>,
    /// The diskette in the fileserver's drive.
    pub floppy: Option<PathBuf>,
    /// Each slot's own NVRAM (32 bytes as hex), where it has one.
    pub nvram: BTreeMap<usize, String>,
    /// The fileserver's printer is switched on-line (with it off-line the
    /// ICON waits, as for a real printer).
    pub printer_online: bool,
    /// How printouts look on screen and in PDFs.
    pub print_look: PrintLook,
    /// The capture notice has been shown and answered once.
    #[serde(default)]
    pub capture_explained: bool,
    /// The user has answered what to set up (`Prefs::set_up`).
    pub set_up: bool,
    /// Screenshots get a bar with the machine's name and the time.
    pub screenshot_stamp: bool,
    /// Draw screens as the ICON's monitor shows them.
    pub real_monitor: bool,
    /// Math Maze's and iPaint II's corrected colours.
    pub corrected_colours: bool,
}

/// How a printout looks (`icon_printer::Options`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PrintLook {
    /// Courier on Letter rather than authentic dot-matrix ink.
    pub clean: bool,
    /// Authentic only: green-bar paper.
    pub green_bar: bool,
    /// Authentic only: a ribbon near the end of its life.
    pub worn_ribbon: bool,
    /// Authentic only: keep the sprocket strips on.
    pub tractor: bool,
}

impl Default for PrintLook {
    fn default() -> Self {
        Self { clean: false, green_bar: true, worn_ribbon: false, tractor: false }
    }
}

impl PrintLook {
    /// A few words for a caption, e.g. "dot matrix, green bar".
    pub fn describe(&self) -> String {
        if self.clean {
            return "clean".into();
        }
        let mut parts = vec!["dot matrix"];
        if self.green_bar {
            parts.push("green bar");
        }
        if self.worn_ribbon {
            parts.push("worn ribbon");
        }
        if self.tractor {
            parts.push("sprocket strips");
        }
        parts.join(", ")
    }

    pub fn options(&self) -> icon_printer::Options {
        icon_printer::Options {
            style: if self.clean { icon_printer::Style::Clean } else { icon_printer::Style::Authentic },
            green_bar: self.green_bar,
            worn_ribbon: self.worn_ribbon,
            tractor: self.tractor,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            rom: None,
            fs_rom: None,
            ws_rom: None,
            ram_kb: 512,
            workstations: 1,
            kinds: Vec::new(),
            solo: false,
            icon2: false,
            sound: true,
            hard_disk: None,
            floppy: None,
            nvram: BTreeMap::new(),
            printer_online: true,
            print_look: PrintLook::default(),
            capture_explained: false,
            set_up: true,
            screenshot_stamp: true,
            real_monitor: false,
            corrected_colours: true,
        }
    }
}

pub const MAX_WORKSTATIONS: usize = 8;

pub fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}
