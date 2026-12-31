//! What the NVRAM window shows: one machine's 16-word settings chip (boot
//! order, node number, memory, monitor...) as fields, raw words and
//! nv_config's report. The state and actions live on
//! [`super::app::AppController`] (`AppAction::Nvram*`), as the web page's
//! NVRAM panel does it. Field labels and choices are data here, so every
//! shell builds the same form.

/// How a field is edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvKind {
    /// The boot order: a set of [`LOADERS`].
    Loaders,
    /// "yes" or "no".
    Check,
    /// One of these (value, label).
    Select(&'static [(&'static str, &'static str)]),
    /// A number from 0 to max.
    Number(u32),
    /// Free text (hex words, serial numbers).
    Text,
}

pub struct NvFieldSpec {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: NvKind,
}

/// The boot loaders, in the order the ROM tries them: (value, label).
pub const LOADERS: &[(&str, &str)] = &[("floppy", "floppy"), ("network", "network"), ("hd", "hard disk"), ("rom", "ROM slot")];

pub const FIELDS: &[NvFieldSpec] = &[
    NvFieldSpec { name: "loaders", label: "Boot from", kind: NvKind::Loaders },
    NvFieldSpec {
        name: "board",
        label: "Board",
        kind: NvKind::Select(&[("fileserver", "Fileserver (floppy through the WD1002-05)"), ("workstation", "Workstation (floppy through the 1797)")]),
    },
    NvFieldSpec {
        name: "ram",
        label: "Memory",
        kind: NvKind::Select(&[("128", "128 KB"), ("256", "256 KB"), ("384", "384 KB"), ("512", "512 KB"), ("1024", "1 MB (CEMCORP card)")]),
    },
    NvFieldSpec { name: "local-floppy", label: "Local floppy", kind: NvKind::Check },
    NvFieldSpec { name: "serial-ports", label: "Serial ports", kind: NvKind::Check },
    NvFieldSpec { name: "rtc", label: "Real-time clock", kind: NvKind::Check },
    NvFieldSpec { name: "keyboard", label: "Keyboard", kind: NvKind::Check },
    NvFieldSpec { name: "speech", label: "Speech chip", kind: NvKind::Check },
    NvFieldSpec { name: "node", label: "Node number", kind: NvKind::Number(255) },
    NvFieldSpec { name: "server", label: "Boot server", kind: NvKind::Number(255) },
    NvFieldSpec { name: "boot-file", label: "Boot file type", kind: NvKind::Number(15) },
    NvFieldSpec {
        name: "monitor",
        label: "Monitor",
        kind: NvKind::Select(&[
            ("rgb", "Colour RGB"),
            ("icon-colour", "ICON Colour"),
            ("roland-colour", "Roland Colour CC-141"),
            ("icon-mono", "ICON Monochrome"),
            ("roland-mono", "Roland Monochrome MB-121A"),
        ]),
    },
    NvFieldSpec { name: "hw-serial", label: "Hardware serial", kind: NvKind::Text },
    NvFieldSpec { name: "sw-serial", label: "Software serial", kind: NvKind::Text },
    NvFieldSpec { name: "palette", label: "Palette", kind: NvKind::Text },
    NvFieldSpec { name: "crtc", label: "CRTC R0–R9", kind: NvKind::Text },
];

/// One field as the chip has it now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NvRow {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: NvKind,
    pub value: String,
    /// What nv_config says it means.
    pub meaning: String,
}

impl NvRow {
    /// For a loaders row: whether `loader` is in the boot order.
    pub fn has_loader(&self, loader: &str) -> bool {
        self.value.split(',').any(|l| l == loader)
    }
}

/// The NVRAM window's contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NvramView {
    pub slot: usize,
    pub title: String,
    pub rows: Vec<NvRow>,
    pub words: [u16; 16],
    /// Bits no field covers, if any.
    pub other: Option<String>,
    /// nv_config's report.
    pub report: String,
    /// Where this NVRAM comes from and what changing it does.
    pub note: String,
    /// The note warns (a mismatch, or the last change was refused).
    pub warn: bool,
    /// The slot has its own NVRAM rather than the built-in settings.
    pub own: bool,
    /// How the Settings page groups the rows: [`GROUPS`] for an ICON,
    /// [`ICON2_GROUPS`] for an ICON2.
    pub groups: &'static [(&'static str, &'static [&'static str])],
}

/// How the NVRAM window groups the fields on its Settings page: (heading,
/// field names). The raw words and the report are on its Advanced page.
pub const GROUPS: &[(&str, &[&str])] = &[
    ("Boot", &["loaders", "board", "boot-file"]),
    ("Network", &["node", "server"]),
    ("Hardware", &["ram", "local-floppy", "serial-ports", "rtc", "keyboard", "speech"]),
    ("Display", &["monitor", "palette", "crtc"]),
    ("Identity", &["hw-serial", "sw-serial"]),
];

/// An ICON2's settings, as release 5.00's nv_config reads them
/// (`icon_core::icon2nv`). The card fitted follows the card setting.
pub const ICON2_FIELDS: &[NvFieldSpec] = &[
    NvFieldSpec { name: "loaders", label: "Boot from", kind: NvKind::Loaders },
    NvFieldSpec {
        name: "card",
        label: "Expansion card",
        kind: NvKind::Select(&[("io", "I/O card (SCSI, MIDI, serial, parallel)"), ("video", "Video card"), ("disk", "Disk card (floppy and hard disk ports, two serial)")]),
    },
    NvFieldSpec { name: "board", label: "Board", kind: NvKind::Select(&[("workstation", "Workstation"), ("fileserver", "Fileserver")]) },
    NvFieldSpec { name: "ram", label: "Memory", kind: NvKind::Select(&[("512", "512 KB"), ("1024", "1 MB")]) },
    NvFieldSpec { name: "keyboard", label: "Keyboard", kind: NvKind::Check },
    NvFieldSpec { name: "fpu", label: "Numeric co-processor", kind: NvKind::Check },
    NvFieldSpec { name: "rtc", label: "Real-time clock", kind: NvKind::Check },
    NvFieldSpec { name: "scsi", label: "SCSI port", kind: NvKind::Check },
    NvFieldSpec { name: "serial1", label: "Serial port (1)", kind: NvKind::Check },
    NvFieldSpec { name: "serial2", label: "Serial port 2", kind: NvKind::Check },
    NvFieldSpec { name: "parallel", label: "Parallel port", kind: NvKind::Check },
    NvFieldSpec { name: "floppy-port", label: "Floppy drive port", kind: NvKind::Check },
    NvFieldSpec { name: "hd-port", label: "Hard disk port", kind: NvKind::Check },
    NvFieldSpec { name: "hard-disk", label: "Hard disk", kind: NvKind::Check },
    NvFieldSpec { name: "node", label: "Node number", kind: NvKind::Number(255) },
    NvFieldSpec { name: "server", label: "Boot server", kind: NvKind::Number(255) },
    NvFieldSpec { name: "boot-file", label: "Boot file type", kind: NvKind::Number(31) },
    NvFieldSpec { name: "monitor", label: "Monitor", kind: NvKind::Select(&[("composite", "Composite"), ("analog", "Standard Analog")]) },
    NvFieldSpec { name: "background", label: "Console background", kind: NvKind::Text },
    NvFieldSpec { name: "text", label: "Console text", kind: NvKind::Text },
    NvFieldSpec { name: "serial", label: "Serial number", kind: NvKind::Text },
];

pub const ICON2_GROUPS: &[(&str, &[&str])] = &[
    ("Board", &["card", "loaders", "board", "boot-file"]),
    ("Network", &["node", "server"]),
    ("Hardware", &["ram", "keyboard", "fpu", "rtc"]),
    ("Card ports", &["scsi", "serial1", "serial2", "parallel", "floppy-port", "hd-port", "hard-disk"]),
    ("Display", &["monitor", "background", "text"]),
    ("Identity", &["serial"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every field is in exactly one group, and every field is one the
    /// decoder reports.
    #[test]
    fn icon2_fields_and_groups_agree_with_the_decoder() {
        let decoded = icon_core::icon2nv::fields(&icon_core::icon2nv::workstation(24, 1, icon_core::icon2::Variant::Video));
        for f in ICON2_FIELDS {
            assert_eq!(ICON2_GROUPS.iter().filter(|(_, n)| n.contains(&f.name)).count(), 1, "{}", f.name);
            assert!(decoded.iter().any(|d| d.name == f.name), "{} is not decoded", f.name);
        }
        for (_, names) in ICON2_GROUPS {
            for n in *names {
                assert!(ICON2_FIELDS.iter().any(|f| f.name == *n), "{n} has no field");
            }
        }
    }
}

