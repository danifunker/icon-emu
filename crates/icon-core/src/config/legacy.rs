//! The keys older versions wrote, each declared once in [`OLD_KEYS`] and
//! folded into its current form as a file is read (after IRIS's
//! `config/legacy.rs`). A file written by any earlier version loads; the next
//! save writes the current spellings.
//!
//! The first entries are the desktop app's `settings.json`, which held the
//! network's settings before this file existed: the app hands that file's
//! keys to [`super::NetworkConfig::from_table`], and they fold from here.

use toml::{Table, Value};

/// An older key: where it was (at the top of the file), what it became, and
/// how to fold its value in.
pub struct OldKey {
    pub key: &'static str,
    /// What it is called now, for the note.
    pub now: &'static str,
    pub fold: fn(&mut Table, Value) -> Result<(), String>,
}

fn section<'a>(t: &'a mut Table, name: &str) -> Result<&'a mut Table, String> {
    t.entry(name).or_insert_with(|| Value::Table(Table::new())).as_table_mut().ok_or_else(|| format!("[{name}] is not a table"))
}

fn workstation(t: &mut Table, i: usize) -> Result<&mut Table, String> {
    let list = t.entry("workstation").or_insert_with(|| Value::Array(Vec::new())).as_array_mut().ok_or("workstation is not a list")?;
    while list.len() <= i {
        list.push(Value::Table(Table::from_iter([("kind".to_string(), Value::String("icon".into()))])));
    }
    list[i].as_table_mut().ok_or_else(|| "a workstation is not a table".into())
}

fn to(section_name: &'static str, key: &'static str) -> impl Fn(&mut Table, Value) -> Result<(), String> {
    move |t, v| {
        section(t, section_name)?.entry(key).or_insert(v);
        Ok(())
    }
}

macro_rules! moved {
    ($key:literal => $section:literal . $now:literal) => {
        OldKey { key: $key, now: concat!($section, ".", $now), fold: |t, v| to($section, $now)(t, v) }
    };
}

/// Every older key, in the order they fold (a count before what it counts).
pub const OLD_KEYS: &[OldKey] = &[
    // The desktop app's settings.json (before the network file).
    moved!("rom" => "network"."rom"),
    moved!("fs_rom" => "network"."fileserver_rom"),
    moved!("ws_rom" => "network"."workstation_rom"),
    moved!("ram_kb" => "network"."ram_kb"),
    moved!("hard_disk" => "fileserver"."hard_disk"),
    moved!("floppy" => "fileserver"."diskette"),
    moved!("printer_online" => "fileserver"."printer_online"),
    OldKey {
        key: "workstations",
        now: "[[workstation]] (one per workstation)",
        fold: |t, v| {
            let n = v.as_integer().ok_or("workstations is not a number")?.clamp(0, 64) as usize;
            if n > 0 {
                workstation(t, n - 1)?;
            }
            Ok(())
        },
    },
    OldKey {
        key: "nvram",
        now: "fileserver.nvram and workstation.nvram",
        fold: |t, v| {
            let map = v.as_table().ok_or("nvram is not a table of slots")?.clone();
            for (slot, hex) in map {
                let slot: usize = slot.parse().map_err(|_| format!("nvram: \"{slot}\" is not a slot number"))?;
                let target = if slot == 0 { section(t, "fileserver")? } else { workstation(t, slot - 1)? };
                target.entry("nvram").or_insert(hex);
            }
            Ok(())
        },
    },
];

/// Fold every older key in `t`; one note for what was translated.
pub fn fold(t: &mut Table) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    for old in OLD_KEYS {
        // A current key of the same name (as `[network]` has none at the top) is never folded.
        if let Some(v) = t.get(old.key).filter(|v| !v.is_table() || old.key == "nvram").cloned() {
            t.remove(old.key);
            (old.fold)(t, v)?;
            done.push(format!("{} → {}", old.key, old.now));
        }
    }
    Ok(if done.is_empty() { Vec::new() } else { vec![format!("Read the settings of an earlier version ({}); they are saved in the current form.", done.join(", "))] })
}
