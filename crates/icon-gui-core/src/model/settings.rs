//! The app's settings, kept as JSON in [`super::paths::data_dir`].

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// A boot ROM the user chose; `None` uses the one shipped with the app.
    pub rom: Option<PathBuf>,
    /// 512, or 1024 for the CEMCORP 1 MB upgrade card (needs Rel 2.11).
    pub ram_kb: u32,
    /// ICON workstations on the segment (slots 1..=workstations).
    pub workstations: usize,
    pub sound: bool,
    /// The fileserver's hard disk image, written back as the ICON changes it.
    pub hard_disk: Option<PathBuf>,
    /// The diskette in the fileserver's drive.
    pub floppy: Option<PathBuf>,
    /// Each slot's own NVRAM (32 bytes as hex), where it has one.
    pub nvram: BTreeMap<usize, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { rom: None, ram_kb: 512, workstations: 1, sound: true, hard_disk: None, floppy: None, nvram: BTreeMap::new() }
    }
}

pub const MAX_WORKSTATIONS: usize = 8;

impl Settings {
    pub fn file() -> PathBuf {
        super::paths::data_dir().join("settings.json")
    }

    /// The saved settings, or the defaults when there are none (or they
    /// cannot be read).
    pub fn load_from(path: &Path) -> Self {
        let mut s: Settings = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        s.workstations = s.workstations.clamp(1, MAX_WORKSTATIONS);
        if s.ram_kb != 1024 {
            s.ram_kb = 512;
        }
        s
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("settings serialize"))?;
        std::fs::rename(tmp, path)
    }
}

pub fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}
