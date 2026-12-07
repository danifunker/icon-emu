//! The networks the app knows ("environments"), after IRIS's machine
//! library: one `icon_core::config` file each in `networks/` under the data
//! folder, plus the app's own preferences (`gui.json`: which network is open,
//! sound, how printouts look). A network file holds only the network, so it
//! stays readable by any version (see `icon_core::config`).

use std::path::{Path, PathBuf};

use icon_core::config::{Loaded, Machine, NetworkConfig};
use serde::{Deserialize, Serialize};

use super::settings::{self, PrintLook, Settings};

/// The app's own preferences, apart from any network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The network that is open (its file's name without `.toml`).
    pub network: Option<String>,
    pub sound: bool,
    pub print_look: PrintLook,
    /// Networks folded shut in the sidebar.
    pub collapsed: Vec<String>,
    /// The capture notice has been shown and answered once.
    pub capture_explained: bool,
    /// Screenshots get a bar with the machine's name and the time.
    pub screenshot_stamp: bool,
    /// Draw screens as the ICON's monitor shows them (`icon_core::monitor`).
    pub real_monitor: bool,
    /// Math Maze's and iPaint II's corrected colours (`icon_core::recolour`).
    pub corrected_colours: bool,
    /// False from the first launch until the user has answered what network
    /// to set up: until then the one there is a stand-in.
    pub set_up: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { network: None, sound: true, print_look: PrintLook::default(), collapsed: Vec::new(), capture_explained: false, screenshot_stamp: true, real_monitor: false, corrected_colours: true, set_up: true }
    }
}

/// The layout of `gui.json` this version writes. Raise it when the meaning
/// of an existing key changes; a file from a newer version keeps its number.
pub const PREFS_FORMAT: u64 = 1;

/// One network in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkEntry {
    pub id: String,
    pub name: String,
    /// "2 workstations · lexicon-64mb.img"
    pub summary: String,
}

pub struct Library {
    pub dir: PathBuf,
}

impl Library {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn networks(&self) -> PathBuf {
        self.dir.join("networks")
    }

    pub fn file(&self, id: &str) -> PathBuf {
        self.networks().join(format!("{id}.toml"))
    }

    fn prefs_file(&self) -> PathBuf {
        self.dir.join("gui.json")
    }

    pub fn prefs(&self) -> Prefs {
        std::fs::read(self.prefs_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// Write the preferences. Keys this version does not know (a newer
    /// one's) are kept as they are in the file, and its `format` never goes
    /// down, as in the network files (`icon_core::config`).
    pub fn save_prefs(&self, p: &Prefs) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let path = self.prefs_file();
        let mut out = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| match v {
                serde_json::Value::Object(m) => Some(m),
                _ => None,
            })
            .unwrap_or_default();
        let had = out.get("format").and_then(serde_json::Value::as_u64).unwrap_or(0);
        if let serde_json::Value::Object(known) = serde_json::to_value(p).expect("prefs serialize") {
            out.extend(known);
        }
        out.insert("format".into(), had.max(PREFS_FORMAT).into());
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&out).expect("prefs serialize")).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    /// Every network, by name.
    pub fn list(&self) -> Vec<NetworkEntry> {
        let Ok(rd) = std::fs::read_dir(self.networks()) else { return Vec::new() };
        let mut out: Vec<NetworkEntry> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension()? == "toml").then_some(())?;
                let id = p.file_stem()?.to_str()?.to_string();
                let c = NetworkConfig::load(&p).ok().flatten()?.config;
                Some(NetworkEntry { name: name_of(&c, &id), summary: summary_of(&c), id })
            })
            .collect();
        out.sort_by_key(|n| n.name.to_lowercase());
        out
    }

    pub fn load(&self, id: &str) -> Result<Loaded, String> {
        NetworkConfig::load(&self.file(id))?.ok_or_else(|| format!("no network \"{id}\""))
    }

    pub fn save(&self, id: &str, c: &NetworkConfig) -> Result<(), String> {
        c.save(&self.file(id))
    }

    /// Remove a network's file (its disk images stay where they are).
    pub fn delete(&self, id: &str) -> Result<(), String> {
        std::fs::remove_file(self.file(id)).map_err(|e| e.to_string())
    }

    /// Forget every network and the app's preferences: the network files,
    /// `gui.json`, the older `settings.json` (else it would come back as the
    /// first network) and the saved last screens. Printouts stay, and disk
    /// images and ROMs are never in this folder.
    pub fn reset(&self) -> Result<(), String> {
        let mut failed = Vec::new();
        for d in [self.networks(), self.dir.join("screens")] {
            if let Err(e) = std::fs::remove_dir_all(&d) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    failed.push(format!("{}: {e}", d.display()));
                }
            }
        }
        for f in [self.prefs_file(), self.dir.join("settings.json")] {
            if let Err(e) = std::fs::remove_file(&f) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    failed.push(format!("{}: {e}", f.display()));
                }
            }
        }
        if failed.is_empty() { Ok(()) } else { Err(failed.join("\n")) }
    }

    /// A file name for a new network called `name`, not yet taken.
    pub fn new_id(&self, name: &str) -> String {
        let base: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let base = if base.is_empty() { "network".to_string() } else { base };
        let mut id = base.clone();
        let mut n = 2;
        while self.file(&id).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    /// The app's settings from before networks (`settings.json`), as the
    /// first network: its keys fold through `icon_core::config::legacy`. The
    /// old file is left as it is. Returns the new network's id and notes.
    pub fn migrate(&self) -> Option<(String, Prefs, Vec<String>)> {
        if !self.list().is_empty() {
            return None;
        }
        let old = self.dir.join("settings.json");
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&old).ok()?).ok()?;
        let mut table = match json_to_toml(&json)? {
            toml::Value::Table(t) => t,
            _ => return None,
        };
        // The app's own preferences go to gui.json, not into the network.
        let prefs = Prefs {
            network: None,
            sound: table.remove("sound").and_then(|v| v.as_bool()).unwrap_or(true),
            print_look: table.remove("print_look").and_then(|v| v.try_into().ok()).unwrap_or_default(),
            collapsed: Vec::new(),
            capture_explained: false,
            screenshot_stamp: true,
            real_monitor: false,
            corrected_colours: true,
            set_up: true,
        };
        let mut loaded = NetworkConfig::from_table(table).ok()?;
        loaded.config.network.name = Some("Default network".into());
        let id = self.new_id("Default network");
        self.save(&id, &loaded.config).ok()?;
        Some((id, prefs, loaded.notes))
    }
}

fn name_of(c: &NetworkConfig, id: &str) -> String {
    c.network.name.clone().unwrap_or_else(|| id.to_string())
}

/// "2 workstations · lexicon-64mb.img"
pub fn summary_of(c: &NetworkConfig) -> String {
    let n = c.workstations.len();
    let disk = c.fileserver.hard_disk.as_deref().and_then(|p| Path::new(p).file_name()).map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "no hard disk".into());
    if c.network.solo {
        return format!("{} · {disk}", if c.network.icon2 { "standalone ICON2" } else { "solo ICON" });
    }
    let disk = c.fileserver.hard_disk.as_deref().and_then(|p| Path::new(p).file_name()).map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "no hard disk".into());
    format!("{n} {}workstation{} · {disk}", if c.network.icon2 { "ICON2 " } else { "" }, if n == 1 { "" } else { "s" })
}

fn json_to_toml(v: &serde_json::Value) -> Option<toml::Value> {
    use serde_json::Value as J;
    Some(match v {
        J::Null => return None,
        J::Bool(b) => toml::Value::Boolean(*b),
        J::Number(n) => n.as_i64().map(toml::Value::Integer).or_else(|| n.as_f64().map(toml::Value::Float))?,
        J::String(s) => toml::Value::String(s.clone()),
        J::Array(a) => toml::Value::Array(a.iter().filter_map(json_to_toml).collect()),
        J::Object(o) => toml::Value::Table(o.iter().filter_map(|(k, v)| Some((k.clone(), json_to_toml(v)?))).collect()),
    })
}

impl Settings {
    /// The working settings for a network file and the app's preferences.
    pub fn from_config(c: &NetworkConfig, prefs: &Prefs) -> Settings {
        let mut nvram = std::collections::BTreeMap::new();
        if let Some(h) = &c.fileserver.nvram {
            nvram.insert(0, h.clone());
        }
        for (i, w) in c.workstations.iter().enumerate() {
            if let Some(h) = &w.nvram {
                nvram.insert(i + 1, h.clone());
            }
        }
        Settings {
            rom: c.network.rom.as_ref().map(PathBuf::from),
            fs_rom: c.network.fileserver_rom.as_ref().map(PathBuf::from),
            ws_rom: c.network.workstation_rom.as_ref().map(PathBuf::from),
            ram_kb: if c.network.ram_kb == 1024 { 1024 } else { 512 },
            workstations: if c.network.solo { 0 } else { c.workstations.len().clamp(1, settings::MAX_WORKSTATIONS) },
            kinds: c.workstations.iter().map(|w| w.kind.clone()).collect(),
            solo: c.network.solo,
            icon2: c.network.icon2 || c.fileserver.kind == icon_core::network::ICON2 || c.workstations.iter().any(|w| w.kind == icon_core::network::ICON2),
            sound: prefs.sound,
            hard_disk: c.fileserver.hard_disk.as_ref().map(PathBuf::from),
            floppy: c.fileserver.diskette.as_ref().map(PathBuf::from),
            nvram,
            printer_online: c.fileserver.printer_online,
            print_look: prefs.print_look,
            capture_explained: prefs.capture_explained,
            set_up: prefs.set_up,
            screenshot_stamp: prefs.screenshot_stamp,
            real_monitor: prefs.real_monitor,
            corrected_colours: prefs.corrected_colours,
        }
    }

    /// Put the working settings back into the network file, keeping
    /// everything else it holds (unknown keys, machine kinds).
    pub fn apply_to(&self, c: &mut NetworkConfig) {
        let path = |p: &Option<PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned());
        c.network.rom = path(&self.rom);
        c.network.fileserver_rom = path(&self.fs_rom);
        c.network.workstation_rom = path(&self.ws_rom);
        c.network.ram_kb = self.ram_kb;
        c.network.solo = self.solo;
        c.network.icon2 = self.icon2;
        c.fileserver.kind = if self.solo && self.icon2 { icon_core::network::ICON2 } else { icon_core::network::LEXICON }.into();
        c.fileserver.hard_disk = path(&self.hard_disk);
        c.fileserver.diskette = path(&self.floppy);
        c.fileserver.printer_online = self.printer_online;
        c.fileserver.nvram = self.nvram.get(&0).cloned();
        c.workstations.resize_with(self.workstations, Machine::workstation);
        for (i, w) in c.workstations.iter_mut().enumerate() {
            w.nvram = self.nvram.get(&(i + 1)).cloned();
            if let Some(k) = self.kinds.get(i) {
                w.kind = k.clone();
            }
        }
    }

    pub fn prefs(&self, network: &str, collapsed: Vec<String>) -> Prefs {
        Prefs { network: Some(network.to_string()), sound: self.sound, print_look: self.print_look, collapsed, capture_explained: self.capture_explained, screenshot_stamp: self.screenshot_stamp, real_monitor: self.real_monitor, corrected_colours: self.corrected_colours, set_up: self.set_up }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gui_json_keeps_what_a_newer_version_wrote() {
        let dir = std::env::temp_dir().join(format!("icon-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("gui.json"), br#"{"format": 7, "window": {"w": 900}, "sound": false, "collapsed": ["lab"]}"#).unwrap();
        let lib = Library::new(&dir);
        let mut p = lib.prefs();
        assert!(!p.sound);
        assert_eq!(p.collapsed, vec!["lab".to_string()]);
        p.collapsed.clear();
        p.sound = true;
        lib.save_prefs(&p).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("gui.json")).unwrap()).unwrap();
        assert_eq!(v["format"], 7);
        assert_eq!(v["window"]["w"], 900);
        assert_eq!(v["sound"], true);
        assert_eq!(v["collapsed"], serde_json::json!([]));
        // A fresh file gets this version's format.
        std::fs::remove_file(dir.join("gui.json")).unwrap();
        lib.save_prefs(&Prefs::default()).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("gui.json")).unwrap()).unwrap();
        assert_eq!(v["format"], PREFS_FORMAT);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
