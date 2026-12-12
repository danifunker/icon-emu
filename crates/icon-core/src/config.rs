//! The ICONET segment's configuration file: one TOML file holding what makes
//! up the network (memory, boot ROMs, the fileserver's disks and printer, each
//! workstation and every machine's NVRAM), read and written only here, after
//! IRIS's `iris::config`:
//!
//! - **One writer**, [`NetworkConfig::to_toml`]: every front end saves through it.
//! - **Backward compatible**: keys older versions wrote are each declared
//!   once in [`legacy::OLD_KEYS`] and folded into their current form as a
//!   file is read, so an old file keeps loading.
//! - **Forward compatible** (unlike IRIS, which refuses unknown keys): a key
//!   this version does not know is kept, wherever it is, and written back as
//!   it was. A file from a newer version loads; what only the newer version
//!   understands survives this version saving it.
//!
//! `format` says which version of the file's layout wrote it. Raise
//! [`FORMAT`] when the meaning of an existing key changes (not when one is
//! added: unknown keys are already kept), and add the old meaning's fold to
//! `legacy.rs`.

pub mod legacy;

use serde::{Deserialize, Serialize};

/// The layout this version writes.
pub const FORMAT: u32 = 1;

/// Settings this version does not know, kept as they are.
pub type Unknown = toml::Table;

/// The whole file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkConfig {
    /// The layout version that wrote it (the higher, once a newer version has).
    pub format: u32,
    pub network: Network,
    pub fileserver: Machine,
    /// The ICON workstations, slot 1 onwards.
    #[serde(rename = "workstation")]
    pub workstations: Vec<Machine>,
    #[serde(flatten)]
    pub unknown: Unknown,
}

/// What every machine shares.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Network {
    /// What the user calls this network ("Lab 3", "4.10.05 with House").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// A solo ICON: one machine on its own, no workstations and no network.
    /// (Today the LEXICON's board started as a standalone ICON with
    /// `sys.init.solo`; later the workstation with its own floppy drive.)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub solo: bool,
    /// An ICON2 network: a release 5.00 fileserver, ICON2 workstations; with
    /// `solo`, a standalone ICON2 (the Disk card and its own hard disk).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub icon2: bool,
    /// 512, or 1024 for the CEMCORP 1 MB upgrade card (needs Rel 2.11).
    pub ram_kb: u32,
    /// The boot ROM for every machine; none means the one shipped with the program.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rom: Option<String>,
    /// The fileserver's and the workstations' own ROMs, where they differ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fileserver_rom: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workstation_rom: Option<String>,
    /// Other computers may join this network (ARCNET over IP, docs/NETWORK.md).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<Share>,
    /// This network's fileserver is another computer's: it joined that one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hub: Option<Hub>,
    #[serde(flatten)]
    pub unknown: Unknown,
}

/// Publishing a network: its fileserver is the hub others join.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Share {
    pub enabled: bool,
    /// TCP port (default 7400).
    pub port: u16,
    /// Anyone on the local network, or only this computer.
    pub local_network: bool,
    /// Asked of every computer that joins; none: anyone may.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(flatten)]
    pub unknown: Unknown,
}

impl Default for Share {
    fn default() -> Self {
        Self { enabled: false, port: DEFAULT_PORT, local_network: true, password: None, unknown: Unknown::new() }
    }
}

/// The port a shared network uses unless told otherwise.
pub const DEFAULT_PORT: u16 = 7400;

/// A joined network's hub.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hub {
    /// `host` or `host:port`, as typed, or the last address found by name.
    pub address: String,
    /// Its mDNS instance name, if it was found that way: looked for first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// What the hub calls its network.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    /// The hub's identity (its public key, hex), remembered from the first
    /// link: a hub that can't prove it is refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(flatten)]
    pub unknown: Unknown,
}

/// One machine: the fileserver, or a workstation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Machine {
    /// The kind of machine ("lexicon" for the fileserver, "icon" for an ICON workstation).
    pub kind: String,
    /// Its own NVRAM (the 32-byte image as hex, words low byte first); none
    /// means the slot's built-in settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nvram: Option<String>,
    /// A printer on its parallel port.
    pub printer: bool,
    /// The printer is switched on-line.
    pub printer_online: bool,
    /// The fileserver's hard disk image.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hard_disk: Option<String>,
    /// The diskette in the fileserver's drive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diskette: Option<String>,
    #[serde(flatten)]
    pub unknown: Unknown,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self { format: FORMAT, network: Network::default(), fileserver: Machine::fileserver(), workstations: vec![Machine::workstation()], unknown: Unknown::new() }
    }
}

impl Default for Network {
    fn default() -> Self {
        Self { name: None, solo: false, icon2: false, ram_kb: 512, rom: None, fileserver_rom: None, workstation_rom: None, share: None, hub: None, unknown: Unknown::new() }
    }
}

impl Default for Machine {
    fn default() -> Self {
        Self::workstation()
    }
}

impl Machine {
    pub fn fileserver() -> Self {
        Self { kind: crate::network::LEXICON.into(), nvram: None, printer: true, printer_online: true, hard_disk: None, diskette: None, unknown: Unknown::new() }
    }

    pub fn workstation() -> Self {
        Self { kind: crate::network::ICON.into(), nvram: None, printer: false, printer_online: true, hard_disk: None, diskette: None, unknown: Unknown::new() }
    }
}

/// A loaded file and what is worth telling the user about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub config: NetworkConfig,
    /// Older keys turned into their current form, settings kept for a newer
    /// version, and the like: one line each.
    pub notes: Vec<String>,
}

impl NetworkConfig {
    /// Read a file's text: older keys folded into their current form,
    /// unknown keys kept.
    pub fn parse(text: &str) -> Result<Loaded, String> {
        let table: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        Self::from_table(table)
    }

    /// The same from a table already read (the app's older `settings.json`
    /// comes in this way).
    pub fn from_table(mut table: toml::Table) -> Result<Loaded, String> {
        let mut notes = legacy::fold(&mut table)?;
        // The fileserver's defaults differ from a workstation's: fill them in
        // where the file leaves them out, before the workstation defaults would.
        if let Some(fs) = table.get_mut("fileserver").and_then(|v| v.as_table_mut()) {
            let d = Machine::fileserver();
            fs.entry("kind").or_insert_with(|| toml::Value::String(d.kind));
            fs.entry("printer").or_insert(toml::Value::Boolean(d.printer));
        }
        let config: NetworkConfig = toml::Value::Table(table).try_into().map_err(|e: toml::de::Error| e.to_string())?;
        if config.format > FORMAT {
            notes.push(format!(
                "Written by a newer version of the emulator (format {}; this one reads {FORMAT}). Settings this version does not know are kept as they are.",
                config.format
            ));
        }
        let unknown = config.unknown_keys();
        if !unknown.is_empty() {
            notes.push(format!("Kept for another version: {}.", unknown.join(", ")));
        }
        Ok(Loaded { config, notes })
    }

    /// The file's text, the one way it is written. The format number never
    /// goes down: a file a newer version wrote keeps saying so.
    pub fn to_toml(&self) -> Result<String, String> {
        let mut c = self.clone();
        c.format = c.format.max(FORMAT);
        let body = toml::to_string(&c).map_err(|e| e.to_string())?;
        Ok(format!("# ICON emulator network (icon-emu). Settings this version does not know are kept.\n{body}"))
    }

    /// Every key this version does not know, as `section.key` paths.
    pub fn unknown_keys(&self) -> Vec<String> {
        let mut out: Vec<String> = self.unknown.keys().cloned().collect();
        out.extend(self.network.unknown.keys().map(|k| format!("network.{k}")));
        out.extend(self.fileserver.unknown.keys().map(|k| format!("fileserver.{k}")));
        for (i, w) in self.workstations.iter().enumerate() {
            out.extend(w.unknown.keys().map(|k| format!("workstation[{}].{k}", i + 1)));
        }
        out
    }

    /// Read a file; a missing file is `Ok(None)`.
    pub fn load(path: &std::path::Path) -> Result<Option<Loaded>, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map(Some).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Write the file (through a temporary file, so a crash never leaves half of it).
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let text = self.to_toml()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut c = NetworkConfig::default();
        c.network.ram_kb = 1024;
        c.fileserver.hard_disk = Some("/disks/hd.img".into());
        c.workstations.push(Machine { nvram: Some("00".repeat(32)), ..Machine::workstation() });
        let text = c.to_toml().unwrap();
        let back = NetworkConfig::parse(&text).unwrap();
        assert_eq!(back.config, c);
        assert!(back.notes.is_empty(), "{:?}", back.notes);
    }

    #[test]
    fn a_newer_file_loads_and_keeps_what_it_does_not_know() {
        let newer = r#"
format = 7
colour_scheme = "amber"

[network]
ram_kb = 512
ethernet_bridge = { enabled = true, device = "en0" }

[fileserver]
kind = "lexicon"
hard_disk = "/disks/hd.img"
tape_drive = "/tapes/backup.tap"

[[workstation]]
kind = "icon"
monitor_glow = 0.4

[[workstation]]
kind = "icon2"
"#;
        let l = NetworkConfig::parse(newer).unwrap();
        assert_eq!(l.config.fileserver.hard_disk.as_deref(), Some("/disks/hd.img"));
        assert_eq!(l.config.workstations[1].kind, "icon2", "a machine kind this version can't run is kept too");
        assert!(l.notes.iter().any(|n| n.contains("format 7")), "{:?}", l.notes);
        assert_eq!(
            l.config.unknown_keys(),
            ["colour_scheme", "network.ethernet_bridge", "fileserver.tape_drive", "workstation[1].monitor_glow"]
        );
        // Saved by this version: everything it did not know is still there, and the format stays 7.
        let mut c = l.config.clone();
        c.network.ram_kb = 1024;
        let again = NetworkConfig::parse(&c.to_toml().unwrap()).unwrap().config;
        assert_eq!(again.format, 7);
        assert_eq!(again.network.ram_kb, 1024);
        assert_eq!(again.unknown, l.config.unknown);
        assert_eq!(again.network.unknown, l.config.network.unknown);
        assert_eq!(again.fileserver.unknown, l.config.fileserver.unknown);
        assert_eq!(again.workstations[0].unknown, l.config.workstations[0].unknown);
    }

    #[test]
    fn the_apps_older_settings_fold_in() {
        let old = r#"
rom = "/roms/rel211.bin"
ram_kb = 1024
workstations = 2
hard_disk = "/disks/hd.img"
floppy = "/disks/fd.img"
printer_online = false
sound = true
[nvram]
"0" = "aa"
"2" = "bb"
"#;
        let l = NetworkConfig::parse(old).unwrap();
        let c = &l.config;
        assert_eq!(c.network.rom.as_deref(), Some("/roms/rel211.bin"));
        assert_eq!(c.network.ram_kb, 1024);
        assert_eq!(c.workstations.len(), 2);
        assert_eq!(c.fileserver.hard_disk.as_deref(), Some("/disks/hd.img"));
        assert_eq!(c.fileserver.diskette.as_deref(), Some("/disks/fd.img"));
        assert!(!c.fileserver.printer_online);
        assert_eq!(c.fileserver.nvram.as_deref(), Some("aa"));
        assert_eq!(c.workstations[1].nvram.as_deref(), Some("bb"));
        assert_eq!(c.fileserver.kind, "lexicon", "a [fileserver] the fold made keeps the fileserver's defaults");
        assert!(c.fileserver.printer);
        assert!(l.notes[0].starts_with("Read the settings of an earlier version"), "{:?}", l.notes);
        // Not a network setting: kept, untouched, for whoever reads it.
        assert!(c.unknown.contains_key("sound"));
        // Written in the current form, it reads back the same with no notes about old keys.
        let again = NetworkConfig::parse(&c.to_toml().unwrap()).unwrap();
        assert_eq!(&again.config, c);
    }

    #[test]
    fn an_empty_file_is_the_default_network() {
        let l = NetworkConfig::parse("").unwrap();
        assert_eq!(l.config, NetworkConfig::default());
    }
}
