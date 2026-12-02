//! The main window's furniture as view models, after IRIS: the toolbar, the
//! machine library in the sidebar, the summary page shown while a machine is
//! off, and the status bar's lights. Every shell draws these; none decides
//! what is in them.
//!
//! Controls are icons with tooltips. The controller gives each an [`Icon`]
//! *meaning*; the shell picks the glyph (SF Symbols on macOS, the shared SVG
//! set elsewhere).

/// What an icon stands for; each shell maps it to a glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Power,
    Capture,
    FullScreen,
    Keys,
    Diskette,
    HardDisk,
    Files,
    Printer,
    Nvram,
    Network,
    Trouble,
    Fileserver,
    Workstation,
    Add,
    Remove,
    /// The boot ROM.
    Rom,
    /// The monitor.
    Monitor,
    /// A machine's Properties window.
    Properties,
}

/// A toolbar button, or a button with a menu (`menu` not empty).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolItem {
    pub id: &'static str,
    pub icon: Icon,
    /// Short label (shown under the icon when labels are on, and in the
    /// toolbar's customize sheet).
    pub label: &'static str,
    pub tooltip: String,
    /// For a menu item: (title, widget id) pairs; an empty title is a separator.
    pub menu: Vec<(String, String)>,
}

/// Where a toolbar item sits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toolbar {
    /// After the sidebar toggle: the machine's own controls.
    pub leading: Vec<ToolItem>,
    /// At the right: the windows.
    pub trailing: Vec<ToolItem>,
}

/// One machine in the sidebar library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineRow {
    pub slot: usize,
    pub id: String,
    pub icon: Icon,
    /// "LEXICON fileserver"
    pub name: String,
    /// "node 1" — no run-state word (IRIS): a dot shows a running machine.
    pub subtitle: String,
    pub running: bool,
    /// Its trouble light is on.
    pub trouble: bool,
}

/// A line on the summary page: label, value, and the widget id of what
/// clicking it does (empty for none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryRow {
    pub label: &'static str,
    pub value: String,
    pub action: Option<(&'static str, String)>,
}

/// The page shown while the selected machine is off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub icon: Icon,
    pub title: String,
    pub subtitle: String,
    pub rows: Vec<SummaryRow>,
    /// A problem to fix before it can start (no ROM), if any.
    pub warning: Option<String>,
    /// When the last screen was kept (`AppController::last_screen` has the
    /// pixels), if there is one.
    pub last_screen: Option<String>,
}

/// A status-bar light: a clickable icon with a state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Light {
    pub id: &'static str,
    pub icon: Icon,
    /// The device is there and the machine is on (else greyed out).
    pub enabled: bool,
    /// Busy right now (drawn highlighted).
    pub active: bool,
    /// A fault (drawn in red).
    pub fault: bool,
    /// What it is and what it is doing; also what clicking does.
    pub tooltip: String,
}

/// The status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBar {
    /// "Running · F800:07AD · 1,653 packets"
    pub state: String,
    /// How to leave exclusive mode or full screen: always shown.
    pub exit_keys: String,
    pub lights: Vec<Light>,
}
