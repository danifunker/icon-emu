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
