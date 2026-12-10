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
    CopyScreenshot,
    SaveScreenshot,
    Record,
    /// Stop recording.
    Stop,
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
    /// "Running · node 16 · 1653 packets"
    pub state: String,
    /// How to leave exclusive mode or full screen: always shown.
    pub exit_keys: String,
    pub lights: Vec<Light>,
}

macro_rules! svg {
    ($stem:literal) => {
        include_str!(concat!("../../assets/icons/", $stem, ".svg"))
    };
}

impl Icon {
    /// The meaning's glyph in the shared line-art set (`assets/icons`), for
    /// shells that draw SVG.
    pub fn svg(self) -> &'static str {
        match self {
            Icon::Power => svg!("power"),
            Icon::Capture => svg!("capture"),
            Icon::FullScreen => svg!("full-screen"),
            Icon::Keys => svg!("keys"),
            Icon::Diskette => svg!("diskette"),
            Icon::HardDisk => svg!("hard-disk"),
            Icon::Files => svg!("files"),
            Icon::Printer => svg!("printer"),
            Icon::Nvram => svg!("nvram"),
            Icon::Network => svg!("network"),
            Icon::Trouble => svg!("trouble"),
            Icon::Fileserver => svg!("fileserver"),
            Icon::Workstation => svg!("workstation"),
            Icon::Add => svg!("add"),
            Icon::Remove => svg!("remove"),
            Icon::Rom => svg!("rom"),
            Icon::Monitor => svg!("monitor"),
            Icon::Properties => svg!("properties"),
            Icon::CopyScreenshot => svg!("copy-screenshot"),
            Icon::SaveScreenshot => svg!("save-screenshot"),
            Icon::Record => svg!("record"),
            Icon::Stop => svg!("stop"),
        }
    }
}

/// Glyphs that are not icon meanings: the window's own furniture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glyph {
    /// Show or hide the sidebar.
    Sidebar,
    /// A network folded open, or shut.
    ChevronDown,
    ChevronRight,
    /// A running machine.
    Dot,
    /// A checked menu entry.
    Check,
    /// The Files window's rows and buttons.
    Folder,
    File,
    TextFile,
    Up,
    Refresh,
}

impl Glyph {
    pub fn svg(self) -> &'static str {
        match self {
            Glyph::Sidebar => svg!("sidebar"),
            Glyph::ChevronDown => svg!("chevron-down"),
            Glyph::ChevronRight => svg!("chevron-right"),
            Glyph::Dot => svg!("dot"),
            Glyph::Check => svg!("check"),
            Glyph::Folder => svg!("folder"),
            Glyph::File => svg!("file"),
            Glyph::TextFile => svg!("text-file"),
            Glyph::Up => svg!("up"),
            Glyph::Refresh => svg!("refresh"),
        }
    }
}

// ---- The application menu -------------------------------------------------------

/// Shell-level commands in the application menu: no controller action, each
/// shell carries them out itself (they are about its windows, not the ICON).
pub mod app_menu {
    /// Help > About.
    pub const ABOUT: &str = "app.about";
    /// Quit (File > Exit on Windows): asks the controller, as the close box does.
    pub const QUIT: &str = "app.quit";
    /// Close the window in front.
    pub const CLOSE_WINDOW: &str = "app.close-window";
    /// Show or hide the sidebar.
    pub const SIDEBAR: &str = "app.sidebar";
    /// Edit menu items for the text field with the keyboard.
    pub const CUT: &str = "edit.cut";
    pub const COPY: &str = "edit.copy";
    pub const SELECT_ALL: &str = "edit.select-all";
}

/// A keyboard shortcut: the primary modifier (Ctrl; Cmd on a Mac) with
/// Shift and Alt as given, and a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub shift: bool,
    pub alt: bool,
    /// An upper-case letter, or `'\n'` for Enter.
    pub key: char,
}

impl Shortcut {
    const fn ctrl(key: char) -> Option<Self> {
        Some(Self { shift: false, alt: false, key })
    }
    const fn ctrl_shift(key: char) -> Option<Self> {
        Some(Self { shift: true, alt: false, key })
    }
    const fn ctrl_alt(key: char) -> Option<Self> {
        Some(Self { shift: false, alt: true, key })
    }

    /// How the shortcut is written beside a menu item on Windows and Linux:
    /// "Ctrl+Shift+F".
    pub fn label(&self) -> String {
        let mut s = String::from("Ctrl+");
        if self.alt {
            s += "Alt+";
        }
        if self.shift {
            s += "Shift+";
        }
        if self.key == '\n' {
            s += "Enter";
        } else {
            s.push(self.key);
        }
        s
    }
}

/// One item of the application menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    /// A command by widget id (`AppController::action_for`, or an
    /// [`app_menu`] id). `check`: it shows a checkmark (`AppController::checked`).
    Command { label: &'static str, id: &'static str, shortcut: Option<Shortcut>, check: bool },
    Separator,
}

/// One menu of the application menu (a menu bar's, or a primary menu's
/// submenu where there is no menu bar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuBarMenu {
    pub title: &'static str,
    pub items: Vec<MenuItem>,
}

/// The application menu for Windows and Linux (the Mac has its own App menu
/// around the same File, Edit and Machine menus).
pub fn menu_bar() -> Vec<MenuBarMenu> {
    use super::ids::cmd;
    let c = |label, id, shortcut| MenuItem::Command { label, id, shortcut, check: false };
    let check = |label, id, shortcut| MenuItem::Command { label, id, shortcut, check: true };
    use MenuItem::Separator as Sep;
    vec![
        MenuBarMenu {
            title: "File",
            items: vec![
                c("New Network…", cmd::NEW_NETWORK, Shortcut::ctrl('N')),
                c("Delete This Network…", cmd::DELETE_NETWORK, None),
                Sep,
                c("Open Hard Disk Image…", cmd::OPEN_HARD_DISK, Shortcut::ctrl('O')),
                c("New 10 MB Hard Disk (blank)…", cmd::NEW_HARD_DISK_10, None),
                c("New 64 MB Hard Disk (factory-formatted)…", cmd::NEW_HARD_DISK_64, None),
                c("New 256 MB Hard Disk (release 5.00, empty)…", cmd::NEW_HARD_DISK_LARGE, None),
                c("Save a Copy of the Hard Disk…", cmd::SAVE_HARD_DISK_AS, None),
                c("Detach Hard Disk", cmd::DETACH_HARD_DISK, None),
                Sep,
                c("Insert Diskette…", cmd::INSERT_FLOPPY, None),
                c("New Blank Diskette…", cmd::NEW_FLOPPY, None),
                c("New Blank 1.44 MB Diskette…", cmd::NEW_FLOPPY_1440, None),
                c("Save a Copy of the Diskette…", cmd::SAVE_FLOPPY_AS, None),
                c("Eject Diskette", cmd::EJECT_FLOPPY, Shortcut::ctrl('E')),
                Sep,
                c("Files on the Disks…", cmd::FILES, Shortcut::ctrl_shift('F')),
                c("Printer and Printouts…", cmd::PRINTER, Shortcut::ctrl_shift('P')),
                Sep,
                c("Reset All Settings…", cmd::RESET_SETTINGS, None),
                Sep,
                c("Close Window", app_menu::CLOSE_WINDOW, Shortcut::ctrl('W')),
                c("Quit", app_menu::QUIT, Shortcut::ctrl('Q')),
            ],
        },
        MenuBarMenu {
            title: "Edit",
            items: vec![
                c("Cut", app_menu::CUT, Shortcut::ctrl('X')),
                c("Copy", app_menu::COPY, Shortcut::ctrl('C')),
                c("Paste", cmd::PASTE, Shortcut::ctrl('V')),
                c("Select All", app_menu::SELECT_ALL, Shortcut::ctrl('A')),
                Sep,
                c("Type Text…", cmd::TYPE_TEXT, Shortcut::ctrl('T')),
            ],
        },
        MenuBarMenu {
            title: "Machine",
            items: vec![
                // These two say what they do now (`AppController::menu_label`).
                c("Power On or Off", cmd::POWER, Shortcut::ctrl('P')),
                check("Capture Keyboard and Mouse", cmd::CAPTURE, Shortcut::ctrl('K')),
                check("Full Screen", cmd::FULL_SCREEN, Shortcut::ctrl_alt('F')),
                check("Real Monitor Look", cmd::REAL_MONITOR, None),
                check("Corrected Colours (Math Maze, iPaint II)", cmd::CORRECTED_COLOURS, None),
                c("NVRAM Settings…", cmd::NVRAM, None),
                c("Properties…", cmd::PROPERTIES, Shortcut::ctrl('I')),
                Sep,
                c("Copy Screenshot", cmd::COPY_SCREENSHOT, Shortcut::ctrl_shift('C')),
                c("Save Screenshot", cmd::SAVE_SCREENSHOT, Shortcut::ctrl_shift('S')),
                c("Show Screenshots", cmd::SHOW_SCREENSHOTS, None),
                check("Name and Time on Screenshots", cmd::SCREENSHOT_STAMP, None),
                c("Start or Stop Recording", cmd::RECORD, Shortcut::ctrl_shift('R')),
                c("Show Last Recording", cmd::SHOW_RECORDING, None),
                Sep,
                c("Add Workstation", cmd::ADD_WORKSTATION, None),
                c("Add ICON2 Workstation (release 5.00)", cmd::ADD_ICON2_WORKSTATION, None),
                c("Remove Last Workstation", cmd::REMOVE_WORKSTATION, None),
                Sep,
                c("Choose Boot ROM…", cmd::CHOOSE_ROM, None),
                c("Choose the Fileserver's Boot ROM…", cmd::CHOOSE_ROM_FS, None),
                c("Choose the Workstations' Boot ROM…", cmd::CHOOSE_ROM_WS, None),
                c("Use the Same Boot ROM for Every Machine", cmd::SAME_ROM, None),
                c("Use the Built-in Boot ROM", cmd::BUNDLED_ROM, None),
                Sep,
                check("Memory: 512 KB", cmd::RAM_512, None),
                check("Memory: 1 MB (CEMCORP upgrade card)", cmd::RAM_1024, None),
                Sep,
                check("Sound", cmd::SOUND, None),
            ],
        },
        MenuBarMenu {
            title: "View",
            items: vec![c("Show or Hide the Machines", app_menu::SIDEBAR, Shortcut::ctrl_alt('S'))],
        },
        MenuBarMenu { title: "Help", items: vec![c("About ICON Emulator", app_menu::ABOUT, None)] },
    ]
}

/// Who made the emulator, shown in every About box (and on the web page).
pub const CREDITS: &str = "Developed by Dani Sarfati, with special thanks to Alan Steremberg.\n\nThis would not have been possible without the help of Zbigniew Stachniak (YorkU), Hannah Chafe (University of Toronto Mississauga) and Santo Nucifora (vintagecomputer.ca).";

/// The emulator's GitHub page, linked from every About box.
pub const PROJECT_URL: &str = "https://github.com/danifunker/icon-emu";

/// Help > About's text without the version line, for About boxes that show
/// the version themselves (the macOS standard panel).
pub fn about_body() -> String {
    format!(
        "An emulator of the Unisys/CEMCORP ICON workstation and its LEXICON fileserver.\n\n{CREDITS}\n\nThe Rel 2.11 boot ROM is copyright CEMCORP/Burroughs/Unisys, donated by vintagecomputer.ca for preservation and emulation.\n\nSource code, releases and issues: {PROJECT_URL}"
    )
}

/// Help > About's text.
pub fn about_text(version: &str) -> String {
    format!("Version {version}\n\n{}", about_body())
}

// ---- The screen's shape ------------------------------------------------------------

/// The largest 4:3 rectangle in a `w` x `h` area, centred: (x, y, width, height).
pub fn fit_4_3(w: f64, h: f64) -> (f64, f64, f64, f64) {
    let (fw, fh) = if w * 3.0 > h * 4.0 { (h * 4.0 / 3.0, h) } else { (w, w * 3.0 / 4.0) };
    ((w - fw) / 2.0, (h - fh) / 2.0, fw, fh)
}

/// The window size that gives the screen area exactly 4:3, given the window's
/// chrome around it (`chrome_w` beside, `chrome_h` above and below) and the
/// space there is for the whole window. The screen is `want_h` tall if it
/// fits (960 x 720 when the window opens); on a monitor too short for that it
/// fits by height, and too narrow, by width. Never smaller than 320 x 240.
pub fn window_for_screen(want_h: f64, chrome_w: f64, chrome_h: f64, space_w: f64, space_h: f64) -> (f64, f64) {
    let mut ph = want_h.min(space_h - chrome_h);
    let mut pw = ph * 4.0 / 3.0;
    if pw + chrome_w > space_w {
        pw = space_w - chrome_w;
        ph = pw * 3.0 / 4.0;
    }
    // Whole pixels both ways: the height a multiple of 3.
    ph = (ph.floor() / 3.0).floor() * 3.0;
    pw = ph * 4.0 / 3.0;
    if ph < 240.0 {
        ph = 240.0;
        pw = 320.0;
    }
    (pw + chrome_w, ph + chrome_h)
}

/// After the user resized the window: the size that makes its screen area
/// 4:3 again, following the edge they moved (`by_width`: the width leads).
/// The edge that was moved keeps its length (the window may be at its
/// narrowest), and the other is rounded to the nearest pixel; only when that
/// would not fit the space does it shrink to fit.
pub fn snap_to_4_3(win_w: f64, win_h: f64, chrome_w: f64, chrome_h: f64, by_width: bool, space_w: f64, space_h: f64) -> (f64, f64) {
    let (pw, ph) = (win_w - chrome_w, win_h - chrome_h);
    let (pw, ph) = if by_width { (pw, (pw * 3.0 / 4.0).round()) } else { ((ph * 4.0 / 3.0).round(), ph) };
    if pw + chrome_w <= space_w && ph + chrome_h <= space_h && ph >= 240.0 {
        return (pw + chrome_w, ph + chrome_h);
    }
    window_for_screen(ph, chrome_w, chrome_h, space_w, space_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_and_glyph_is_an_svg() {
        use Icon::*;
        for i in [Power, Capture, FullScreen, Keys, Diskette, HardDisk, Files, Printer, Nvram, Network, Trouble, Fileserver, Workstation, Add, Remove, Rom, Monitor, Properties, CopyScreenshot, SaveScreenshot, Record, Stop] {
            assert!(i.svg().starts_with("<svg") && i.svg().contains("viewBox=\"0 0 24 24\""), "{i:?}");
        }
        use Glyph as G;
        for g in [G::Sidebar, G::ChevronDown, G::ChevronRight, G::Dot, G::Check, G::Folder, G::File, G::TextFile, G::Up, G::Refresh] {
            assert!(g.svg().starts_with("<svg"), "{g:?}");
        }
    }

    #[test]
    fn the_menu_bar_has_one_of_each_command() {
        let mut seen = std::collections::HashSet::new();
        let mut keys = std::collections::HashSet::new();
        for m in menu_bar() {
            for it in m.items {
                if let MenuItem::Command { id, shortcut, .. } = it {
                    assert!(seen.insert(id), "{id} twice");
                    if let Some(s) = shortcut {
                        assert!(keys.insert((s.shift, s.alt, s.key)), "{} twice", s.label());
                    }
                }
            }
        }
        assert_eq!(Shortcut::ctrl_shift('F').unwrap().label(), "Ctrl+Shift+F");
    }

    #[test]
    fn the_screen_is_the_largest_centred_4_3() {
        assert_eq!(fit_4_3(800.0, 600.0), (0.0, 0.0, 800.0, 600.0));
        assert_eq!(fit_4_3(1000.0, 600.0), (100.0, 0.0, 800.0, 600.0));
        assert_eq!(fit_4_3(800.0, 700.0), (0.0, 50.0, 800.0, 600.0));
    }

    #[test]
    fn the_window_opens_at_960_by_720_or_fits_a_short_monitor_by_height() {
        // 260 of sidebar, 100 of bars.
        assert_eq!(window_for_screen(720.0, 260.0, 100.0, 1920.0, 1080.0), (1220.0, 820.0));
        // A 768-pixel-tall monitor: the screen is as tall as fits, still 4:3.
        let (w, h) = window_for_screen(720.0, 260.0, 100.0, 1366.0, 768.0);
        assert!((765.0..=768.0).contains(&h), "{h}");
        assert_eq!((w - 260.0) * 3.0, (h - 100.0) * 4.0);
        // Narrow: by width.
        let (w, h) = window_for_screen(720.0, 260.0, 100.0, 900.0, 1080.0);
        assert!((896.0..=900.0).contains(&w), "{w}");
        assert_eq!((w - 260.0) * 3.0, (h - 100.0) * 4.0);
    }

    #[test]
    fn a_resized_window_snaps_back_to_4_3() {
        let (w, h) = snap_to_4_3(1060.0, 700.0, 260.0, 100.0, true, 1920.0, 1080.0);
        assert_eq!((w, h), (1060.0, 700.0));
        let (w, h) = snap_to_4_3(1300.0, 700.0, 260.0, 100.0, true, 1920.0, 1080.0);
        assert_eq!((w, h), (1300.0, 880.0));
        let (w, h) = snap_to_4_3(900.0, 901.0, 260.0, 100.0, false, 1920.0, 1080.0);
        assert_eq!((w, h), (260.0 + 1068.0, 901.0));
        // At its narrowest the width stays, and the height is to the pixel.
        assert_eq!(snap_to_4_3(470.0, 428.0, 0.0, 77.0, true, 1920.0, 1080.0), (470.0, 77.0 + 353.0));
        // Too tall for the space: it shrinks to fit, still 4:3.
        let (w, h) = snap_to_4_3(1900.0, 700.0, 260.0, 100.0, true, 1920.0, 1080.0);
        assert!(h <= 1080.0 && ((w - 260.0) * 3.0 - (h - 100.0) * 4.0).abs() < 4.0, "{w}x{h}");
    }
}
