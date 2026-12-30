//! The application controller: one ICONET segment (a LEXICON fileserver in
//! slot 0, ICON workstations in slots 1..), its disks, boot ROM and
//! settings, the keyboard and the captured mouse.
//!
//! The same behaviour as the web page (web/app.js), with the browser's
//! storage replaced by files: the hard disk and diskette are image files that
//! are written back as the ICON changes them, and settings and NVRAM live in
//! the app's data folder.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use icon_core::monitor;
use icon_core::network::{self, Network, FILESERVER, ICON, LEXICON};

#[path = "app_files.rs"]
mod app_files;
#[path = "app_printer.rs"]
mod app_printer;
#[path = "app_machine.rs"]
mod app_machine;
#[path = "app_media.rs"]
mod app_media;
#[path = "app_chrome.rs"]
mod app_chrome;
#[path = "app_props.rs"]
mod app_props;
#[path = "app_networks.rs"]
mod app_networks;
#[path = "app_link.rs"]
mod app_link;
pub use app_link::Found;
pub use app_networks::{LibraryItem, NetworkRow, NewNetworkView};
pub use app_props::on_machine;

use super::keys::{self, Key, Mapping};
use super::{Answer, ConfirmSpec, ControlValue, Controller, Effect, Enabled, PickSpec, Severity};
use crate::model::disks::{self, DiskFile};
use crate::model::paths;
use crate::model::library::Library;
use crate::model::settings::{self, Settings, MAX_WORKSTATIONS};
use icon_core::config::NetworkConfig;

/// Every user intent the main window can send.
#[derive(Debug, Clone, PartialEq)]
pub enum AppAction {
    /// Show this machine and give it the keyboard.
    Select(usize),
    /// Switch a machine on, or off.
    Power(usize),
    AddWorkstation,
    /// Add an ICON2 workstation (it needs a release 5.00 fileserver).
    AddIcon2Workstation,
    RemoveWorkstation,
    OpenHardDisk,
    /// Create a hard disk image file: blank 10 MB, or factory-formatted 64 MB.
    /// A new disk of 10, 64 or `lexicon::NEW_MB` MB.
    NewHardDisk { mb: u32 },
    SaveHardDiskCopy,
    DetachHardDisk,
    /// Show the hard disk's (or the diskette's) image file in the file manager.
    ShowHardDisk,
    ShowFloppy,
    InsertFloppy,
    NewFloppy,
    /// A blank 1.44 MB diskette.
    NewFloppy1440,
    SaveFloppyCopy,
    EjectFloppy,
    /// One boot ROM for every machine.
    ChooseRom,
    /// A boot ROM for the fileserver only, or the workstations only.
    ChooseRomFor { fileserver: bool },
    /// Drop the per-kind ROMs: every machine uses the same one again.
    UseSameRom,
    UseBundledRom,
    SetRamKb(u32),
    SetSound(bool),
    /// A host key went down or up (the shell drops auto-repeats).
    KeyDown(Key),
    KeyUp(Key),
    /// A key-strip button: an ICON key pressed or released directly.
    StripKey { code: u8, down: bool },
    /// Capture the mouse (as the trackball) for the selected machine.
    Capture,
    Release,
    /// Relative mouse motion in points while captured (+x right, +y down).
    MouseMoved { dx: f64, dy: f64 },
    /// A mouse button while captured: the ACTION keys.
    MouseButton { right: bool, down: bool },
    /// The window lost the keyboard: release every held key.
    FocusLost,
    /// Type text on the selected machine's keyboard (`\r` is Enter): paste.
    TypeText(String),
    Answer(Answer),
    /// Quit: write the disks back first.
    RequestQuit,
    // ---- The Files window (controller::files) ----
    OpenFiles,
    CloseFiles,
    FilesRefresh,
    /// Look at another volume (an index into `FilesView::sources`).
    FilesSource(usize),
    FilesSelect(Option<String>),
    /// Open a folder, or a file (text in the editor, anything else exported).
    FilesOpen(String),
    FilesUp,
    /// Open the selected text file in the editor.
    FilesEdit,
    /// Copy the selected file out (text files as UTF-8).
    FilesExport,
    /// Copy host files into the open folder (text gets the ICON's line ends).
    FilesImport,
    /// Copy these host files into the open folder (files dropped on the
    /// list): as if the import picker had chosen them, so clashes ask first.
    FilesImportPaths(Vec<PathBuf>),
    FilesNewFolder,
    /// Delete the selected file, or folder with everything in it.
    FilesDelete,
    /// Save the editor's text over its file.
    EditorSave(String),
    EditorClose,
    /// Close the editor; with unsaved changes (`dirty`) it asks first.
    EditorRequestClose { dirty: bool },
    /// Save with these line ends / accents (indices into `files::NEWLINES` / `ACCENTS`).
    EditorSetNewline(usize),
    EditorSetAccents(usize),
    /// Open other disk images in the Files window (changed in place).
    FilesOpenImage,
    /// Close the image the open volume is on.
    FilesCloseImage,
    /// Open this folder (from the tree).
    FilesGo(String),
    /// Expand or collapse a folder in the tree.
    FilesToggleFolder(String),
    /// Fix the programs the notice names: Watcom Pascal's in `/util`,
    /// Adventure Ontario in `/oess`.
    FilesFixWatcom,
    /// Start copying the selected file or folder somewhere.
    FilesCopyStart,
    /// Where the copy goes: a volume (index into `FilesView::sources`), a folder.
    CopyDest(usize),
    CopyDir(String),
    CopyReplace(bool),
    CopyGo,
    CopyCancel,
    // ---- The Printer window (controller::printer) ----
    OpenPrinter,
    ClosePrinter,
    PrintoutSelect(u32),
    /// Show this page (from 0) of the selected printout.
    PrintoutPage(usize),
    PrintoutSavePdf,
    PrintoutDelete,
    /// Throw away every printout (asks first).
    PrintoutClear,
    SetPrinterOnline(bool),
    /// The look new printouts get.
    SetPrintLook(crate::model::settings::PrintLook),
    /// Give the selected printout the current look.
    PrintoutRestyle,
    // ---- The NVRAM window (controller::nvram) ----
    OpenNvram(usize),
    CloseNvram,
    /// Change a field (`nvconfig::set`: a field name, `wN` or `wN.B`).
    NvramSet { name: String, value: String },
    /// Add or remove a boot loader ("floppy", "network", "hd", "rom").
    NvramToggleLoader(String),
    NvramLoad,
    NvramSave,
    /// Back to the slot's built-in settings.
    NvramReset,
    // ---- Typing text in ----
    OpenTyping,
    CloseTyping,
    /// Type each non-empty line followed by Enter, one at a time.
    TypeLines(String),
    /// Type text as it is (Edit > Paste), a line at a time.
    Paste(String),
    StopTyping,
    /// The selected machine's screen fills the display (or not).
    SetFullScreen(bool),
    /// Draw screens as the ICON's monitor shows them, or as sharp dots.
    SetRealMonitor(bool),
    /// Math Maze's and iPaint II's corrected colours, or what they set.
    SetCorrectedColours(bool),
    /// The selected machine's Properties, at the Display page.
    OpenDisplay,
    // ---- Screenshots and recording (controller::app_media) ----
    CopyScreenshot,
    SaveScreenshot,
    SetScreenshotStamp(bool),
    ShowScreenshots,
    /// Record the selected machine, or stop the recording there is.
    ToggleRecording,
    ShowRecording,
    // ---- Properties and right-click menus (controller::properties) ----
    OpenProperties(usize),
    CloseProperties,
    /// Show this page of the Properties window.
    PropertiesSection(usize),
    /// Select a machine, then do what the widget id stands for (a library row's menu).
    ForMachine(usize, String),
    // ---- Networks (model::library) ----
    /// Fold a network's machines away in the sidebar, or show them.
    ToggleNetwork(String),
    /// Open a network and select one of its machines (a machine row of a network that is not open).
    OpenNetworkMachine(String, usize),
    /// Open this network (every machine must be off).
    OpenNetwork(String),
    OpenNewNetwork,
    /// Its window was closed. The first launch's question stays open: it is
    /// asked again next time.
    CloseNewNetwork,
    /// Its Cancel, or Skip: an answer.
    CancelNewNetwork,
    /// The wizard's answers.
    NewNetworkSet { name: String, named: bool, kind: usize, workstations: usize, disk: usize, ram_kb: u32 },
    NewNetworkPickDisk,
    CreateNetwork,
    RenameNetwork(String),
    /// Delete a network's file (asks first). The open one can go too, once
    /// every machine is off; another network then opens.
    DeleteNetwork(String),
    /// Forget every network and preference (asks first) and start again with
    /// a new Default network. Disk images, ROMs and printouts stay.
    ResetSettings,
    /// Set the hard disk up to start like a solo ICON (`icon_core::solo`).
    PrepareSolo,
    /// Turn 1.2/1.44 MB diskettes on or off on the fileserver's hard disk.
    HdDiskettes,
    /// Publishing this network (ARCNET over IP): on or off, where, the port, the password.
    SetShare(icon_core::config::Share),
    /// A joined network's hub: its address, the password.
    SetHub(icon_core::config::Hub),
    /// Drop the link to the hub and connect again.
    Reconnect,
    /// The hub proved another identity than the one remembered: trust it.
    TrustHub,
    /// The New Network wizard's join answers: the network found (or past
    /// the list: typed), the address, the password, ICON2 workstations.
    NewNetworkJoinSet { found: usize, address: String, password: String, icon2: bool },
}

/// Front-panel lights, as `Network::lights` packs them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Lights {
    /// Lit by the ROM's self-test: an error code, or a test under way.
    pub trouble: bool,
    /// The same light, lit by the running system as it works.
    pub working: bool,
    pub hard_disk: bool,
    pub floppy: bool,
    pub network_ready: bool,
}

const PICK_HD_OPEN: &str = "hd-open";
const PICK_HD_NEW_10: &str = "hd-new-10";
const PICK_HD_NEW_64: &str = "hd-new-64";
const PICK_HD_NEW_LARGE: &str = "hd-new-large";
const PICK_HD_COPY: &str = "hd-copy";
const PICK_HD_LEXICON: &str = "hd-lexicon";
const CONFIRM_HD_LEXICON: &str = "hd-lexicon-copy";
const PICK_FD_INSERT: &str = "fd-insert";
const PICK_FD_NEW: &str = "fd-new";
const PICK_FD_NEW_1440: &str = "fd-new-1440";
const PICK_FD_COPY: &str = "fd-copy";
const PICK_ROM: &str = "rom";
const CONFIRM_CAPTURE: &str = "capture-intro";
const PICK_ROM_FS: &str = "rom-fileserver";
const PICK_ROM_WS: &str = "rom-workstations";

/// How often changed disks are written back while machines run.
const SYNC_EVERY: Duration = Duration::from_secs(5);
/// The keyboard's repeat tick for held keys.
const REPEAT_EVERY: Duration = Duration::from_millis(50);
/// How long the way out of exclusive mode shows over the screen.
pub(super) const HINT_TIME: Duration = Duration::from_secs(4);

/// Known boot ROM dumps, by SHA-1 of the 32 KB interleaved image.
const KNOWN_ROMS: &[(&str, &str)] = &[
    ("5d7f7b173f599edf1f0e8655852c3adafa61fd89", "stock 5053 ISS 2"),
    ("3750cf6f203fe1a167b853e36d30114701b039eb", "Rel 2.11"),
];

pub struct AppController {
    net: Network,
    /// Draws the selected screen while `settings.real_monitor` is on.
    monitor: std::cell::RefCell<monitor::Monitor>,
    settings: Settings,
    /// A file in the data folder (its parent is the folder).
    settings_path: PathBuf,
    /// The open network: its file's name, and the file as read (so what this
    /// version does not know is written back).
    network_id: String,
    config: icon_core::config::NetworkConfig,
    /// The New Network wizard, while it is open.
    new_network: Option<app_networks::NewNetwork>,
    /// A network a question is about (rename, delete).
    pending_network: Option<String>,
    /// Networks folded shut in the sidebar.
    collapsed: std::collections::BTreeSet<String>,
    selected: usize,
    /// The fileserver's hard disk; attached at its power-on.
    hard_disk: Option<DiskFile>,
    /// A hard disk just opened that the LEXICON cannot boot as it is,
    /// waiting on whether to save a LEXICON copy (`CONFIRM_HD_LEXICON`).
    hd_to_convert: Option<DiskFile>,
    floppy: Option<DiskFile>,
    loading_floppy: Option<std::thread::JoinHandle<Result<(DiskFile, Option<String>), String>>>,
    /// The boot ROM in use and what to call it: [fileserver, workstations].
    roms: [Option<(Vec<u8>, String)>; 2],
    /// Host keys down, with the slot and mapping they went to.
    host_held: HashMap<Key, (usize, Mapping)>,
    /// ICON keys down (from host keys, the strip or the mouse), per slot.
    held: HashMap<u8, usize>,
    /// Lock keys switched on, per slot.
    locks: Vec<HashSet<u8>>,
    captured: Option<usize>,
    mouse_acc: (f64, f64),
    last_repeat: Instant,
    last_sync: Instant,
    /// A disk write failed; said once until one succeeds again.
    sync_error_shown: bool,
    files: Option<app_files::FilesState>,
    editor: Option<app_files::EditorState>,
    /// Disk images opened in the Files window.
    images: Vec<DiskFile>,
    printer: app_printer::PrinterState,
    nvram_window: Option<app_machine::NvramState>,
    typing: app_machine::TypingState,
    full_screen: bool,
    /// When exclusive mode or full screen began (`capture_hint`).
    pub(super) hint_from: Instant,
    media: app_media::MediaState,
    props: Option<app_props::PropsState>,
    /// Each machine's screen when it last powered off, and when.
    last_screens: Vec<Option<(Vec<u8>, String)>>,
    /// Each node sent or received a packet in the last frame (its network light).
    net_busy: Vec<bool>,
    net_seen: Vec<u64>,
    /// ARCNET over IP: publishing this network, or the link to a hub.
    link: app_link::LinkState,
    #[cfg(feature = "audio")]
    audio: Option<crate::model::audio::Output>,
    /// The host's MIDI keyboards, from the first power-on, and the machine
    /// they last played.
    #[cfg(feature = "audio")]
    midi: Option<crate::model::midi::Keyboards>,
    #[cfg(feature = "audio")]
    midi_slot: usize,
}

fn local_now() -> f64 {
    chrono::Local::now().naive_local().and_utc().timestamp() as f64
}

fn sha1_hex(data: &[u8]) -> String {
    // A small SHA-1, only to name known ROM dumps.
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

fn known_rom(data: &[u8]) -> Option<&'static str> {
    let sum = sha1_hex(data);
    KNOWN_ROMS.iter().find(|(s, _)| *s == sum).map(|(_, n)| *n)
}

fn alert(title: impl Into<String>, message: impl Into<String>) -> Effect {
    Effect::Alert { severity: Severity::Warning, title: title.into(), message: message.into() }
}

fn image_filters(spec: PickSpec) -> PickSpec {
    spec.filter("Disk images", &["img", "ima", "dsk", "bin", "raw"])
}

impl AppController {
    /// The controller on the app's data folder (`paths::data_dir`).
    pub fn new() -> (Self, Vec<Effect>) {
        Self::open(paths::data_dir(), None)
    }

    /// The controller with its data folder beside `path` (tests use a
    /// temporary folder; `path` is any file in it).
    pub fn with_settings_file(path: PathBuf) -> (Self, Vec<Effect>) {
        Self::open(path.parent().map(PathBuf::from).unwrap_or_default(), None)
    }

    /// Open the data folder's network `want`, else the one open last, else
    /// the first; on the first run, the older `settings.json` becomes the
    /// first network (`Library::migrate`), or a new one is made.
    pub(super) fn open(dir: PathBuf, want: Option<String>) -> (Self, Vec<Effect>) {
        let lib = Library::new(&dir);
        let mut notes = Vec::new();
        if let Some((id, mut prefs, n)) = lib.migrate() {
            prefs.network = Some(id);
            let _ = lib.save_prefs(&prefs);
            notes.extend(n);
        }
        let mut prefs = lib.prefs();
        let list = lib.list();
        let id = want
            .into_iter()
            .chain(prefs.network.clone())
            .find(|id| list.iter().any(|n| &n.id == id))
            .or_else(|| list.first().map(|n| n.id.clone()))
            .unwrap_or_else(|| {
                let id = lib.new_id("Default network");
                let mut c = NetworkConfig::default();
                c.network.name = Some("Default network".into());
                let _ = lib.save(&id, &c);
                prefs.set_up = false; // a stand-in: ask what it should be
                id
            });
        let config = match lib.load(&id) {
            Ok(l) => {
                notes.extend(l.notes);
                l.config
            }
            Err(e) => {
                notes.push(format!("The network file could not be read ({e}); starting with a new one."));
                NetworkConfig::default()
            }
        };
        let settings = Settings::from_config(&config, &prefs);
        let path = dir.join("settings.json");
        let mut net = Network::new();
        while net.slots() < settings.workstations + 1 {
            // Kinds this version can't run (none today) come up as ICONs; the file keeps them.
            let kind = settings.kinds.get(net.slots() - 1).map(String::as_str).filter(|k| *k == icon_core::network::ICON2).unwrap_or(ICON);
            net.add_node(kind).expect("ICON and ICON2 nodes are emulated");
        }
        // The network starts with an ICON in slot 1: give it its saved kind too.
        if settings.kinds.first().is_some_and(|k| k == icon_core::network::ICON2) {
            let _ = net.set_kind(1, icon_core::network::ICON2);
        }
        if settings.solo {
            net.truncate(1);
            if settings.icon2 {
                // A standalone ICON2: the Disk card, the network's hard disk on it.
                let _ = net.set_kind(FILESERVER, icon_core::network::ICON2);
            }
        }
        net.set_ram_kb(settings.ram_kb);
        net.set_recolour(settings.corrected_colours);
        for (slot, hex) in &settings.nvram {
            if let Some(b) = settings::from_hex(hex) {
                let _ = net.set_nvram(*slot, &b);
            }
        }
        net.set_printer(FILESERVER, settings.printer_online);
        let slots = net.slots();
        let mut app = Self {
            net,
            settings,
            settings_path: path,
            network_id: id,
            config,
            new_network: None,
            pending_network: None,
            collapsed: prefs.collapsed.iter().cloned().collect(),
            selected: FILESERVER,
            hard_disk: None,
            hd_to_convert: None,
            floppy: None,
            loading_floppy: None,
            roms: [None, None],
            host_held: HashMap::new(),
            held: HashMap::new(),
            locks: vec![HashSet::new(); slots],
            captured: None,
            mouse_acc: (0.0, 0.0),
            last_repeat: Instant::now(),
            last_sync: Instant::now(),
            sync_error_shown: false,
            files: None,
            editor: None,
            images: Vec::new(),
            printer: Default::default(),
            nvram_window: None,
            typing: Default::default(),
            media: Default::default(),
            full_screen: false,
            hint_from: Instant::now(),
            props: None,
            last_screens: Vec::new(),
            monitor: Default::default(),
            net_busy: Vec::new(),
            net_seen: Vec::new(),
            link: Default::default(),
            #[cfg(feature = "audio")]
            audio: None,
            #[cfg(feature = "audio")]
            midi: None,
            #[cfg(feature = "audio")]
            midi_slot: 0,
        };
        let mut fx: Vec<Effect> = notes.into_iter().map(Effect::Toast).collect();
        app.save_settings();
        if !app.settings.set_up {
            app.ask_first_network();
        }
        app.load_rom(&mut fx);
        app.load_printouts();
        app.load_last_screens();
        if let Some(p) = app.settings.hard_disk.clone() {
            match DiskFile::read(&p) {
                Ok(d) => app.hard_disk = Some(d),
                Err(e) => fx.push(alert("The hard disk image could not be opened", e)),
            }
        }
        if let Some(p) = app.settings.floppy.clone() {
            match DiskFile::diskette(&p) {
                Ok((d, warning)) => {
                    app.floppy = Some(d);
                    if let Some(w) = warning { fx.push(alert("Diskette read errors", w)); }
                }
                Err(e) => {
                    app.settings.floppy = None;
                    fx.push(alert("The diskette could not be reopened", e));
                }
            }
        }
        (app, fx)
    }

    // ---- Read accessors (what a shell draws) -------------------------------

    pub fn slots(&self) -> usize {
        self.net.slots()
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// "LEXICON fileserver" or "ICON workstation N".
    pub fn machine_label(&self, slot: usize) -> String {
        if slot == FILESERVER {
            if let Some(h) = self.joined() {
                return format!("Shared fileserver: {}", h.network.clone().unwrap_or_else(|| h.address.clone()));
            }
        }
        match self.net.kind(slot).as_str() {
            LEXICON if self.settings.solo => "Solo ICON".into(),
            LEXICON => "LEXICON fileserver".into(),
            ICON => format!("ICON workstation {slot}"),
            icon_core::network::ICON2 if slot == FILESERVER => "Standalone ICON2".into(),
            icon_core::network::ICON2 => format!("ICON2 workstation {slot}"),
            k => format!("{k} {slot}"),
        }
    }

    /// The machine's ICONET node number, from its NVRAM (the built-in
    /// settings give the fileserver 1 and workstation N node 15 + N).
    pub fn node(&self, slot: usize) -> usize {
        self.nvram_node(slot).unwrap_or(if slot == FILESERVER { 1 } else { 15 + slot })
    }

    pub fn is_on(&self, slot: usize) -> bool {
        self.net.is_on(slot)
    }

    /// The display as 640x240 RGBA (black when off).
    pub fn screen(&self, slot: usize) -> Vec<u8> {
        let s = self.net.screen(slot);
        if s.is_empty() {
            let mut black = vec![0u8; SCREEN_W * SCREEN_H * 4];
            black.chunks_mut(4).for_each(|p| p[3] = 255);
            black
        } else {
            s
        }
    }

    /// The selected machine's screen as the shell draws it, filling 4:3.
    pub fn picture(&self) -> Picture {
        let rgba = self.screen(self.selected);
        if self.settings.real_monitor {
            let rgba = self.monitor.borrow_mut().draw(&rgba).to_vec();
            Picture { width: monitor::WIDTH, height: monitor::HEIGHT, rgba, smooth: true }
        } else {
            Picture { width: SCREEN_W, height: SCREEN_H, rgba, smooth: false }
        }
    }

    pub fn lights(&self, slot: usize) -> Lights {
        let l = self.net.lights(slot);
        Lights { trouble: l & 1 != 0, working: l & 16 != 0, hard_disk: l & 2 != 0, floppy: l & 4 != 0, network_ready: l & 8 != 0 }
    }

    /// Packets this node has sent or received (its coax light blinks on change).
    pub fn activity(&self, slot: usize) -> u64 {
        self.net.activity(slot) as u64
    }

    /// One line for the status bar: the selected machine and the segment.
    pub fn status_line(&self) -> String {
        let s = self.selected;
        let state = if self.is_on(s) { self.net.status(s) } else { "off".into() };
        format!("{} · {} · {} packets", self.machine_label(s), state, self.net.packets())
    }

    pub fn hard_disk(&self) -> Option<String> {
        self.hard_disk.as_ref().map(|d| format!("{} ({:.1} MB)", d.name(), d.data.len() as f64 / 1048576.0))
    }

    pub fn loading_floppy(&self) -> bool {
        self.loading_floppy.is_some()
    }

    pub fn floppy(&self) -> Option<String> {
        self.floppy.as_ref().map(|d| if d.write_protected { format!("{} (read-only)", d.name()) } else { d.name() })
    }

    /// Where the hard disk's image file is, in full.
    pub fn hard_disk_path(&self) -> Option<String> {
        self.hard_disk.as_ref().map(|d| d.path.display().to_string())
    }

    /// Where the diskette's image file is, in full.
    pub fn floppy_path(&self) -> Option<String> {
        self.floppy.as_ref().map(|d| d.path.display().to_string())
    }

    /// The boot ROM in use, e.g. "Rel 2.11 (bundled)".
    pub fn rom_label(&self) -> String {
        let name = |i: usize| self.roms[i].as_ref().map(|(_, n)| n.clone()).unwrap_or_else(|| "none".into());
        match (&self.roms[0], &self.roms[1]) {
            (None, None) => "no boot ROM".into(),
            (Some((a, _)), Some((b, _))) if a == b => name(0),
            _ => format!("fileserver {} · workstations {}", name(0), name(1)),
        }
    }

    /// Both ROMs are Rel 2.11 (the 1 MB card needs it).
    fn roms_are_rel211(&self) -> bool {
        self.roms.iter().all(|r| r.as_ref().is_some_and(|(_, n)| n.starts_with("Rel 2.11")))
    }

    pub fn ram_kb(&self) -> u32 {
        self.settings.ram_kb
    }

    pub fn sound(&self) -> bool {
        self.settings.sound
    }

    pub fn captured(&self) -> Option<usize> {
        self.captured
    }

    pub fn lock_on(&self, slot: usize, code: u8) -> bool {
        self.locks.get(slot).is_some_and(|l| l.contains(&code))
    }

    /// The reminder over the screen as exclusive mode or full screen begins:
    /// (headline, how to get out). It goes after `HINT_TIME`, so as not to
    /// cover the picture; the status bar goes on saying it (`exit_keys`).
    pub fn capture_hint(&self) -> Option<(String, String)> {
        if self.hint_from.elapsed() >= HINT_TIME {
            return None;
        }
        if self.captured.is_some() {
            Some(("Exclusive mode".into(), format!("{} exits", Self::release_keys())))
        } else if self.full_screen {
            Some(("Full screen".into(), format!("{} exits", Self::release_keys())))
        } else {
            None
        }
    }

    /// The exit keys, for the status bar, where they always show.
    pub fn exit_keys(&self) -> String {
        if self.captured.is_some() {
            format!("Exclusive mode · {} exits", Self::release_keys())
        } else if self.full_screen {
            format!("Full screen · {} exits", Self::release_keys())
        } else {
            format!("Click the screen for exclusive mode · {} exits", Self::release_keys())
        }
    }

    /// What the release hint says: Ctrl+Option on a Mac, Ctrl+Alt elsewhere.
    pub fn release_keys() -> &'static str {
        if cfg!(target_os = "macos") {
            "Control+Option"
        } else {
            "Ctrl+Alt"
        }
    }

    /// Whether an action can be taken now, and if not, why (menus and
    /// buttons show the reason as their tooltip).
    pub fn enabled(&self, action: &AppAction) -> Enabled {
        let fs_off = || Enabled::when(!self.is_on(FILESERVER), || "Power off the fileserver first".into());
        match action {
            AppAction::Power(slot) if *slot < self.slots() && !self.is_on(*slot) && self.joined().is_some() => {
                if *slot == FILESERVER {
                    Enabled::No(format!("This network's fileserver is on another computer ({})", self.joined().map(|h| h.address.clone()).unwrap_or_default()))
                } else if !self.connected() {
                    Enabled::No("Not connected to the shared network yet".into())
                } else if let Some(other) = (1..self.slots()).find(|&o| o != *slot && self.node(o) == self.node(*slot)) {
                    // Two stations on one node: each gets the other's packets.
                    Enabled::No(format!("{} has node {} too: connect again so the shared network gives it its own", self.machine_label(other), self.node(*slot)))
                } else {
                    Enabled::Yes
                }
            }
            AppAction::Power(slot) => Enabled::when(*slot < self.slots(), || "No such machine".into()),
            AppAction::Capture => Enabled::when(self.is_on(self.selected) && self.captured.is_none(), || "Power the machine on first".into()),
            AppAction::Release => Enabled::when(self.captured.is_some(), || "Nothing is captured".into()),
            AppAction::AddWorkstation | AppAction::AddIcon2Workstation => {
                if self.settings.solo {
                    Enabled::No(format!("A {} is on its own: make a network for workstations", if self.settings.icon2 { "standalone ICON2" } else { "solo ICON" }))
                } else {
                    Enabled::when(self.slots() <= MAX_WORKSTATIONS, || format!("At most {MAX_WORKSTATIONS} workstations"))
                }
            }
            AppAction::RemoveWorkstation => {
                let last = self.slots() - 1;
                if last <= 1 {
                    Enabled::No("The segment keeps one workstation".into())
                } else {
                    Enabled::when(!self.is_on(last), || format!("Power off workstation {last} first"))
                }
            }
            AppAction::OpenHardDisk | AppAction::NewHardDisk { .. } => fs_off(),
            AppAction::DetachHardDisk => {
                if self.hard_disk.is_none() {
                    Enabled::No("No hard disk".into())
                } else {
                    fs_off()
                }
            }
            AppAction::SaveHardDiskCopy | AppAction::ShowHardDisk => Enabled::when(self.hard_disk.is_some(), || "No hard disk".into()),
            AppAction::SaveFloppyCopy | AppAction::EjectFloppy | AppAction::ShowFloppy => Enabled::when(self.floppy.is_some(), || "No diskette".into()),
            AppAction::UseBundledRom => Enabled::when(paths::bundled_rom().is_some(), || "This build has no boot ROM of its own".into()),
            AppAction::UseSameRom => {
                Enabled::when(self.settings.fs_rom.is_some() || self.settings.ws_rom.is_some(), || "Every machine already uses the same ROM".into())
            }
            AppAction::SetRamKb(_) => Enabled::when((1..self.slots()).chain([FILESERVER]).all(|s| !self.is_on(s)), || "Power every machine off first".into()),
            AppAction::FilesUp => Enabled::when(self.files().is_some_and(|f| f.path != "/"), || "This is the top folder".into()),
            AppAction::FilesExport => match self.files().and_then(|f| f.selected_row()) {
                Some(r) if !r.is_dir => Enabled::Yes,
                _ => Enabled::No("Select a file".into()),
            },
            AppAction::FilesEdit => match self.files().and_then(|f| f.selected_row()) {
                Some(r) if r.text => Enabled::Yes,
                _ => Enabled::No("Select a text file".into()),
            },
            AppAction::FilesImport | AppAction::FilesImportPaths(_) | AppAction::FilesNewFolder => self.files_writable(),
            AppAction::FilesDelete => match self.files().and_then(|f| f.selected_row()) {
                None => Enabled::No("Select a file or folder".into()),
                Some(r) if r.system => Enabled::No("QNX's free-space map: deleting it would break the disk".into()),
                Some(_) => self.files_writable(),
            },
            AppAction::FilesCopyStart => Enabled::when(self.files().and_then(|f| f.selected_row()).is_some(), || "Select a file or folder".into()),
            AppAction::FilesCloseImage => Enabled::when(self.files().is_some_and(|f| f.image), || "This is not an opened image".into()),
            AppAction::FilesFixWatcom => {
                if self.files().is_some_and(|f| f.watcom.is_some()) {
                    self.files_writable()
                } else {
                    Enabled::No("Nothing to fix here".into())
                }
            }
            AppAction::CopyGo => match self.files().and_then(|f| f.copy.as_ref()) {
                None => Enabled::No("Nothing is being copied".into()),
                Some(c) => match &c.blocked {
                    Some(why) => Enabled::No(why.clone()),
                    None => Enabled::Yes,
                },
            },
            AppAction::EditorSave(_) => match self.editor() {
                Some(d) => match &d.read_only {
                    Some(why) => Enabled::No(why.clone()),
                    None => Enabled::Yes,
                },
                None => Enabled::No("No file is open".into()),
            },
            AppAction::OpenNvram(slot) => Enabled::when(*slot < self.slots(), || "No such machine".into()),
            AppAction::NvramSet { .. } | AppAction::NvramToggleLoader(_) | AppAction::NvramLoad | AppAction::NvramSave => {
                Enabled::when(self.nvram_window.is_some(), || "The NVRAM window is closed".into())
            }
            AppAction::NvramReset => match self.nvram_window.as_ref() {
                Some(st) => Enabled::when(self.net.has_own_nvram(st.slot), || "This machine already has the built-in settings".into()),
                None => Enabled::No("The NVRAM window is closed".into()),
            },
            AppAction::TypeLines(_) | AppAction::Paste(_) => {
                Enabled::when(self.is_on(self.key_slot()), || "Power the machine on (and select it) first".into())
            }
            AppAction::StopTyping => Enabled::when(self.typing.job.is_some(), || "Nothing is being typed".into()),
            AppAction::CopyScreenshot
            | AppAction::SaveScreenshot
            | AppAction::SetScreenshotStamp(_)
            | AppAction::ShowScreenshots
            | AppAction::ToggleRecording
            | AppAction::ShowRecording => self.media_enabled(action),
            AppAction::OpenDisplay | AppAction::SetRealMonitor(_) | AppAction::SetCorrectedColours(_) => Enabled::Yes,
            AppAction::SetFullScreen(on) => Enabled::when(!*on || self.is_on(self.selected), || "Power the machine on first".into()),
            AppAction::CloseNvram | AppAction::OpenTyping | AppAction::CloseTyping => Enabled::Yes,
            AppAction::OpenProperties(slot) | AppAction::ForMachine(slot, _) => Enabled::when(*slot < self.slots(), || "No such machine".into()),
            AppAction::CloseProperties | AppAction::PropertiesSection(_) => Enabled::Yes,
            AppAction::OpenNetwork(id) => {
                if *id == self.network_id {
                    Enabled::Yes
                } else {
                    Enabled::when((0..self.slots()).all(|s| !self.is_on(s)), || "Power every machine off before opening another network".into())
                }
            }
            AppAction::CreateNetwork => self.new_network().map(|w| w.create).unwrap_or(Enabled::No("The wizard is closed".into())),
            AppAction::DeleteNetwork(id) => {
                if *id == self.network_id {
                    Enabled::when((0..self.slots()).all(|s| !self.is_on(s)), || "Power every machine off first".into())
                } else {
                    Enabled::Yes
                }
            }
            AppAction::ResetSettings => Enabled::when((0..self.slots()).all(|s| !self.is_on(s)), || "Power every machine off first".into()),
            AppAction::PrepareSolo | AppAction::HdDiskettes => {
                if self.hard_disk.is_none() {
                    Enabled::No("No hard disk".into())
                } else {
                    Enabled::when((0..self.slots()).all(|s| !self.is_on(s)), || "Power every machine off first".into())
                }
            }
            AppAction::OpenNetworkMachine(id, _) => {
                if *id == self.network_id {
                    Enabled::Yes
                } else {
                    Enabled::when((0..self.slots()).all(|s| !self.is_on(s)), || "Power every machine off before opening another network".into())
                }
            }
            AppAction::OpenNewNetwork
            | AppAction::CloseNewNetwork
            | AppAction::CancelNewNetwork
            | AppAction::NewNetworkSet { .. }
            | AppAction::NewNetworkJoinSet { .. }
            | AppAction::NewNetworkPickDisk
            | AppAction::RenameNetwork(_)
            | AppAction::SetShare(_)
            | AppAction::SetHub(_)
            | AppAction::Reconnect
            | AppAction::ToggleNetwork(_) => Enabled::Yes,
            AppAction::TrustHub => Enabled::when(self.link.changed.is_some(), || "The other computer's identity hasn't changed".into()),
            AppAction::PrintoutSavePdf | AppAction::PrintoutDelete | AppAction::PrintoutRestyle => {
                Enabled::when(self.printer().and_then(|p| p.selected).is_some(), || "Select a printout".into())
            }
            AppAction::PrintoutClear => Enabled::when(self.printer().is_some_and(|p| !p.printouts.is_empty()), || "The tray is empty".into()),
            AppAction::PrintoutPage(page) => {
                let pages = self.printer().and_then(|p| p.selected_row().map(|r| r.pages)).unwrap_or(0);
                Enabled::when(*page < pages, || "No such page".into())
            }
            AppAction::OpenPrinter
            | AppAction::ClosePrinter
            | AppAction::PrintoutSelect(_)
            | AppAction::SetPrinterOnline(_)
            | AppAction::SetPrintLook(_) => Enabled::Yes,
            AppAction::OpenFiles
            | AppAction::CloseFiles
            | AppAction::FilesRefresh
            | AppAction::FilesSource(_)
            | AppAction::FilesSelect(_)
            | AppAction::FilesOpen(_)
            | AppAction::EditorClose
            | AppAction::EditorRequestClose { .. }
            | AppAction::EditorSetNewline(_)
            | AppAction::EditorSetAccents(_)
            | AppAction::FilesOpenImage
            | AppAction::FilesGo(_)
            | AppAction::FilesToggleFolder(_)
            | AppAction::CopyDest(_)
            | AppAction::CopyDir(_)
            | AppAction::CopyReplace(_)
            | AppAction::CopyCancel => Enabled::Yes,
            AppAction::Select(_)
            | AppAction::InsertFloppy
            | AppAction::NewFloppy
            | AppAction::NewFloppy1440
            | AppAction::ChooseRom
            | AppAction::ChooseRomFor { .. }
            | AppAction::SetSound(_)
            | AppAction::KeyDown(_)
            | AppAction::KeyUp(_)
            | AppAction::StripKey { .. }
            | AppAction::MouseMoved { .. }
            | AppAction::MouseButton { .. }
            | AppAction::FocusLost
            | AppAction::TypeText(_)
            | AppAction::Answer(_)
            | AppAction::RequestQuit => Enabled::Yes,
        }
    }

    /// The action a control stands for, by its widget id ([`super::ids`]):
    /// shells give every button and menu item an id and send what this
    /// returns. Key-strip ids (`key.*`) are not here: they press and release
    /// (`AppAction::StripKey`, see [`keys::STRIP`]).
    pub fn action_for(&self, id: &str) -> Option<AppAction> {
        use super::ids::cmd;
        if let Some(n) = id.strip_prefix("machine.") {
            return n.parse().ok().map(AppAction::Select);
        }
        if let Some(n) = id.strip_prefix("power.") {
            return n.parse().ok().map(AppAction::Power);
        }
        if let Some(n) = id.strip_prefix("nvram.").and_then(|r| r.parse::<usize>().ok()) {
            return Some(AppAction::OpenNvram(n));
        }
        if let Some(n) = id.strip_prefix("network.") {
            return Some(AppAction::OpenNetwork(n.to_string()));
        }
        if let Some(n) = id.strip_prefix("network-toggle.") {
            return Some(AppAction::ToggleNetwork(n.to_string()));
        }
        if let Some((net, slot)) = id.strip_prefix("netmachine.").and_then(|r| r.rsplit_once('.')) {
            return Some(AppAction::OpenNetworkMachine(net.to_string(), slot.parse().ok()?));
        }
        if let Some(n) = id.strip_prefix("network-rename.") {
            return Some(AppAction::RenameNetwork(n.to_string()));
        }
        if let Some(n) = id.strip_prefix("network-delete.") {
            return Some(AppAction::DeleteNetwork(n.to_string()));
        }
        if let Some(n) = id.strip_prefix("props.").and_then(|r| r.parse::<usize>().ok()) {
            return Some(AppAction::OpenProperties(n));
        }
        if let Some((n, rest)) = id.strip_prefix("on.").and_then(|r| r.split_once('/')) {
            return Some(AppAction::ForMachine(n.parse().ok()?, rest.to_string()));
        }
        if let Some(k) = id.strip_prefix("nvram.loader.") {
            return Some(AppAction::NvramToggleLoader(k.to_string()));
        }
        Some(match id {
            cmd::POWER => AppAction::Power(self.selected),
            cmd::ADD_WORKSTATION => AppAction::AddWorkstation,
            cmd::ADD_ICON2_WORKSTATION => AppAction::AddIcon2Workstation,
            cmd::REMOVE_WORKSTATION => AppAction::RemoveWorkstation,
            cmd::DELETE_NETWORK => AppAction::DeleteNetwork(self.network_id.clone()),
            cmd::RESET_SETTINGS => AppAction::ResetSettings,
            cmd::CAPTURE => {
                if self.captured.is_some() {
                    AppAction::Release
                } else {
                    AppAction::Capture
                }
            }
            cmd::OPEN_HARD_DISK => AppAction::OpenHardDisk,
            cmd::NEW_HARD_DISK_10 => AppAction::NewHardDisk { mb: 10 },
            cmd::NEW_HARD_DISK_64 => AppAction::NewHardDisk { mb: 64 },
            cmd::NEW_HARD_DISK_LARGE => AppAction::NewHardDisk { mb: icon_core::lexicon::NEW_MB },
            cmd::SAVE_HARD_DISK_AS => AppAction::SaveHardDiskCopy,
            cmd::DETACH_HARD_DISK => AppAction::DetachHardDisk,
            cmd::SHOW_HARD_DISK => AppAction::ShowHardDisk,
            cmd::SHOW_FLOPPY => AppAction::ShowFloppy,
            cmd::INSERT_FLOPPY => AppAction::InsertFloppy,
            cmd::NEW_FLOPPY => AppAction::NewFloppy,
            cmd::SAVE_FLOPPY_AS => AppAction::SaveFloppyCopy,
            cmd::EJECT_FLOPPY => AppAction::EjectFloppy,
            cmd::CHOOSE_ROM => AppAction::ChooseRom,
            cmd::BUNDLED_ROM => AppAction::UseBundledRom,
            cmd::CHOOSE_ROM_FS => AppAction::ChooseRomFor { fileserver: true },
            cmd::CHOOSE_ROM_WS => AppAction::ChooseRomFor { fileserver: false },
            cmd::SAME_ROM => AppAction::UseSameRom,
            cmd::RAM_512 => AppAction::SetRamKb(512),
            cmd::RAM_1024 => AppAction::SetRamKb(1024),
            cmd::COPY_SCREENSHOT => AppAction::CopyScreenshot,
            cmd::SAVE_SCREENSHOT => AppAction::SaveScreenshot,
            cmd::SCREENSHOT_STAMP => AppAction::SetScreenshotStamp(!self.settings.screenshot_stamp),
            cmd::SHOW_SCREENSHOTS => AppAction::ShowScreenshots,
            cmd::RECORD | super::ids::light::RECORDING => AppAction::ToggleRecording,
            cmd::SHOW_RECORDING => AppAction::ShowRecording,
            cmd::DISPLAY => AppAction::OpenDisplay,
            cmd::REAL_MONITOR => AppAction::SetRealMonitor(!self.settings.real_monitor),
            cmd::CORRECTED_COLOURS => AppAction::SetCorrectedColours(!self.settings.corrected_colours),
            cmd::SOUND => AppAction::SetSound(!self.settings.sound),
            cmd::FILES => AppAction::OpenFiles,
            cmd::FILES_UP => AppAction::FilesUp,
            cmd::FILES_REFRESH => AppAction::FilesRefresh,
            cmd::FILES_EDIT => AppAction::FilesEdit,
            cmd::FILES_EXPORT => AppAction::FilesExport,
            cmd::FILES_IMPORT => AppAction::FilesImport,
            cmd::FILES_NEW_FOLDER => AppAction::FilesNewFolder,
            cmd::FILES_DELETE => AppAction::FilesDelete,
            cmd::FILES_OPEN_IMAGE => AppAction::FilesOpenImage,
            cmd::FILES_CLOSE_IMAGE => AppAction::FilesCloseImage,
            cmd::FILES_COPY => AppAction::FilesCopyStart,
            cmd::FILES_FIX_WATCOM => AppAction::FilesFixWatcom,
            cmd::COPY_GO => AppAction::CopyGo,
            cmd::COPY_CANCEL => AppAction::CopyCancel,
            cmd::COPY_REPLACE => AppAction::CopyReplace(!self.files().and_then(|f| f.copy.as_ref()).is_some_and(|c| c.replace)),
            cmd::PRINTER => AppAction::OpenPrinter,
            cmd::NVRAM => AppAction::OpenNvram(self.selected),
            cmd::PROPERTIES => AppAction::OpenProperties(self.selected),
            cmd::NEW_NETWORK => AppAction::OpenNewNetwork,
            cmd::PREPARE_SOLO => AppAction::PrepareSolo,
            super::ids::HUB_RECONNECT => AppAction::Reconnect,
            super::ids::HUB_TRUST => AppAction::TrustHub,
            cmd::HD_DISKETTES => AppAction::HdDiskettes,
            cmd::NEW_FLOPPY_1440 => AppAction::NewFloppy1440,
            super::ids::newnet::PICK => AppAction::NewNetworkPickDisk,
            super::ids::newnet::CREATE => AppAction::CreateNetwork,
            super::ids::newnet::CANCEL => AppAction::CancelNewNetwork,
            cmd::FILES_OPEN => AppAction::FilesOpen(self.files()?.selected.clone()?),
            cmd::NVRAM_LOAD => AppAction::NvramLoad,
            cmd::NVRAM_SAVE => AppAction::NvramSave,
            cmd::NVRAM_RESET => AppAction::NvramReset,
            cmd::TYPE_TEXT => AppAction::OpenTyping,
            cmd::TYPE_STOP => AppAction::StopTyping,
            cmd::FULL_SCREEN => AppAction::SetFullScreen(!self.full_screen),
            super::ids::light::HARD_DISK => AppAction::OpenFiles,
            super::ids::light::DISKETTE => {
                if self.floppy.is_some() {
                    AppAction::OpenFiles
                } else {
                    AppAction::InsertFloppy
                }
            }
            super::ids::light::PRINTER => AppAction::OpenPrinter,
            super::ids::light::CAPTURE => {
                if self.captured.is_some() {
                    AppAction::Release
                } else {
                    AppAction::Capture
                }
            }
            cmd::PRINT_SAVE_PDF => AppAction::PrintoutSavePdf,
            cmd::PRINT_DELETE => AppAction::PrintoutDelete,
            cmd::PRINT_CLEAR => AppAction::PrintoutClear,
            cmd::PRINT_RESTYLE => AppAction::PrintoutRestyle,
            // On the first page there is no previous one: a page that does not exist (disabled).
            cmd::PRINT_PREV => AppAction::PrintoutPage(self.printer.page.checked_sub(1).unwrap_or(usize::MAX)),
            cmd::PRINT_NEXT => AppAction::PrintoutPage(self.printer.page + 1),
            cmd::PRINT_ONLINE => AppAction::SetPrinterOnline(!self.settings.printer_online),
            cmd::PRINT_CLEAN | cmd::PRINT_GREEN_BAR | cmd::PRINT_WORN | cmd::PRINT_TRACTOR => {
                let mut look = self.settings.print_look;
                match id {
                    cmd::PRINT_CLEAN => look.clean = !look.clean,
                    cmd::PRINT_GREEN_BAR => look.green_bar = !look.green_bar,
                    cmd::PRINT_WORN => look.worn_ribbon = !look.worn_ribbon,
                    _ => look.tractor = !look.tractor,
                }
                AppAction::SetPrintLook(look)
            }
            _ => return None,
        })
    }

    /// The action a value-carrying control stands for, by its widget id: the
    /// NVRAM window's fields and words, the editor's format pop-ups, the copy
    /// destination, the Files window's volume and the printout tray.
    pub fn value_action(&self, id: &str, value: ControlValue) -> Option<AppAction> {
        use super::ids;
        use super::nvram::{NvKind, FIELDS};
        if let Some(name) = id.strip_prefix("nvram.field.") {
            let spec = FIELDS.iter().find(|f| f.name == name)?;
            let value = match (spec.kind, value) {
                (NvKind::Check, ControlValue::Bool(b)) => if b { "yes" } else { "no" }.to_string(),
                (NvKind::Select(options), ControlValue::Index(i)) => {
                    // A value the table does not know is listed first (see `select_options`).
                    let current = self.nvram()?.rows.into_iter().find(|r| r.name == name)?.value;
                    let known = options.iter().any(|(k, _)| *k == current);
                    let i = if known { i } else { i.checked_sub(1)? };
                    options.get(i)?.0.to_string()
                }
                (_, ControlValue::Text(t)) => t.trim().to_string(),
                _ => return None,
            };
            return Some(AppAction::NvramSet { name: name.to_string(), value });
        }
        if let (Some(n), ControlValue::Text(t)) = (id.strip_prefix("nvram.word."), &value) {
            return Some(AppAction::NvramSet { name: format!("w{n}"), value: t.trim().to_string() });
        }
        if id.starts_with("newnet.") {
            return self.newnet_value(id, &value);
        }
        if id.starts_with("share.") || id.starts_with("hub.") {
            return self.link_value(id, &value);
        }
        if let (Some(k), ControlValue::Bool(b)) = (id.strip_prefix("nvram.loader."), &value) {
            let on = self.nvram()?.rows.into_iter().find(|r| r.name == "loaders")?.has_loader(k);
            return (on != *b).then(|| AppAction::NvramToggleLoader(k.to_string()));
        }
        if let ControlValue::Bool(b) = value {
            let mut look = self.settings.print_look;
            return match id {
                ids::cmd::SOUND => Some(AppAction::SetSound(b)),
                ids::cmd::REAL_MONITOR => Some(AppAction::SetRealMonitor(b)),
                ids::cmd::CORRECTED_COLOURS => Some(AppAction::SetCorrectedColours(b)),
                ids::cmd::PRINT_ONLINE => Some(AppAction::SetPrinterOnline(b)),
                ids::cmd::PRINT_CLEAN => {
                    look.clean = b;
                    Some(AppAction::SetPrintLook(look))
                }
                ids::cmd::PRINT_GREEN_BAR => {
                    look.green_bar = b;
                    Some(AppAction::SetPrintLook(look))
                }
                ids::cmd::PRINT_WORN => {
                    look.worn_ribbon = b;
                    Some(AppAction::SetPrintLook(look))
                }
                ids::cmd::PRINT_TRACTOR => {
                    look.tractor = b;
                    Some(AppAction::SetPrintLook(look))
                }
                ids::cmd::COPY_REPLACE => Some(AppAction::CopyReplace(b)),
                _ => None,
            };
        }
        match (id, value) {
            (ids::PROP_RAM, ControlValue::Index(i)) => Some(AppAction::SetRamKb(if i == 1 { 1024 } else { 512 })),
            (ids::PROPERTIES_SECTIONS, ControlValue::Index(i)) => Some(AppAction::PropertiesSection(i)),
            (ids::EDITOR_NEWLINE, ControlValue::Index(i)) => Some(AppAction::EditorSetNewline(i)),
            (ids::EDITOR_ACCENTS, ControlValue::Index(i)) => Some(AppAction::EditorSetAccents(i)),
            (ids::FILES_SOURCE, ControlValue::Index(i)) => Some(AppAction::FilesSource(i)),
            (ids::COPY_DEST, ControlValue::Index(i)) => Some(AppAction::CopyDest(i)),
            (ids::COPY_DIR, ControlValue::Index(i)) => {
                Some(AppAction::CopyDir(self.files()?.copy.as_ref()?.dirs.get(i)?.clone()))
            }
            (ids::PRINTER_LIST, ControlValue::Index(i)) => Some(AppAction::PrintoutSelect(self.printer()?.printouts.get(i)?.id)),
            _ => None,
        }
    }

    /// A select field's pop-up items: a value the table does not know comes
    /// first, as "unknown (VALUE)", so it stays shown until changed.
    pub fn select_options(row: &super::nvram::NvRow) -> Vec<(String, bool)> {
        let super::nvram::NvKind::Select(options) = row.kind else { return Vec::new() };
        let mut out = Vec::new();
        if !options.iter().any(|(k, _)| *k == row.value) {
            out.push((format!("unknown ({})", row.value), true));
        }
        out.extend(options.iter().map(|(k, l)| (l.to_string(), *k == row.value)));
        out
    }

    /// Whether a toggle-like control shows as on (a menu checkmark, a
    /// pressed button), by widget id.
    pub fn checked(&self, id: &str) -> bool {
        use super::ids::cmd;
        if let Some(n) = id.strip_prefix("machine.") {
            return n.parse() == Ok(self.selected);
        }
        if let Some(n) = id.strip_prefix("power.") {
            return n.parse().is_ok_and(|s| self.is_on(s));
        }
        if let Some(k) = id.strip_prefix("nvram.loader.") {
            return self.nvram().and_then(|v| v.rows.into_iter().find(|r| r.name == "loaders")).is_some_and(|r| r.has_loader(k));
        }
        if let Some(n) = id.strip_prefix("nvram.").and_then(|r| r.parse::<usize>().ok()) {
            return self.net.has_own_nvram(n);
        }
        if let Some(k) = keys::STRIP.iter().find(|k| k.id == id && k.lock) {
            return self.lock_on(self.selected, k.code);
        }
        match id {
            cmd::RAM_512 => self.settings.ram_kb == 512,
            cmd::RAM_1024 => self.settings.ram_kb == 1024,
            cmd::SOUND => self.settings.sound,
            cmd::CAPTURE => self.captured.is_some(),
            cmd::POWER => self.is_on(self.selected),
            cmd::RECORD => self.recording().is_some(),
            cmd::SCREENSHOT_STAMP => self.settings.screenshot_stamp,
            cmd::REAL_MONITOR => self.settings.real_monitor,
            cmd::CORRECTED_COLOURS => self.settings.corrected_colours,
            cmd::PRINT_ONLINE => self.settings.printer_online,
            cmd::FULL_SCREEN => self.full_screen,
            cmd::COPY_REPLACE => self.files().and_then(|f| f.copy.as_ref()).is_some_and(|c| c.replace),
            cmd::PRINT_CLEAN => self.settings.print_look.clean,
            cmd::PRINT_GREEN_BAR => self.settings.print_look.green_bar,
            cmd::PRINT_WORN => self.settings.print_look.worn_ribbon,
            cmd::PRINT_TRACTOR => self.settings.print_look.tractor,
            _ => false,
        }
    }

    /// Whether the open volume can be changed now.
    fn files_writable(&self) -> Enabled {
        match self.files() {
            None => Enabled::No("The Files window is closed".into()),
            Some(f) if f.problem.is_some() => Enabled::No(f.problem.clone().unwrap_or_default()),
            Some(f) => match &f.read_only {
                Some(why) => Enabled::No(why.clone()),
                None => Enabled::Yes,
            },
        }
    }

    /// Write every changed disk back; for the shell's terminate path.
    pub fn shutdown(&mut self) {
        let mut fx = Vec::new();
        self.stop_recording();
        self.finish_recordings(true, &mut fx);
        self.sync_disks(&mut fx);
        self.save_settings();
    }

    // ---- Internals ----------------------------------------------------------

    /// The data folder (networks, preferences, printouts, last screens).
    pub(super) fn data_dir(&self) -> PathBuf {
        self.settings_path.parent().map(PathBuf::from).unwrap_or_default()
    }

    /// Write the open network's file (keeping what this version does not
    /// know) and the app's preferences.
    fn save_settings(&self) {
        let lib = Library::new(self.data_dir());
        let mut c = self.config.clone();
        self.settings.apply_to(&mut c);
        if let Err(e) = lib.save(&self.network_id, &c) {
            eprintln!("network {}: {e}", self.network_id);
        }
        if let Err(e) = lib.save_prefs(&self.settings.prefs(&self.network_id, self.collapsed.iter().cloned().collect())) {
            eprintln!("preferences: {e}");
        }
    }

    /// Load each kind's ROM: its own, else the one for every machine, else
    /// the bundled one.
    fn load_rom(&mut self, fx: &mut Vec<Effect>) {
        let mut said: Vec<PathBuf> = Vec::new();
        for (i, kind, own) in [(0, LEXICON, self.settings.fs_rom.clone()), (1, ICON, self.settings.ws_rom.clone())] {
            self.roms[i] = None;
            let (path, bundled) = match own.or_else(|| self.settings.rom.clone()) {
                Some(p) => (Some(p), false),
                None => (paths::bundled_rom(), true),
            };
            let Some(path) = path else { continue };
            let loaded = std::fs::read(&path)
                .map_err(|e| ("The boot ROM could not be read", format!("{}: {e}", path.display())))
                .and_then(|d| network::check_rom(&d).map(|_| d).map_err(|e| ("That is not an ICON boot ROM", e)));
            match loaded {
                Ok(data) => {
                    self.net.set_rom(kind, &data).expect("checked");
                    let what = known_rom(&data).map(str::to_string).unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned());
                    self.roms[i] = Some((data, if bundled { format!("{what} (built in)") } else { what }));
                }
                Err((title, msg)) => {
                    if !said.contains(&path) {
                        said.push(path);
                        fx.push(alert(title, msg));
                    }
                }
            }
        }
    }

    fn send(&mut self, slot: usize, code: u8) {
        if self.net.is_on(slot) {
            self.net.key(slot, code);
        }
    }

    fn release_all(&mut self) {
        let held: Vec<(u8, usize)> = self.held.drain().collect();
        for (k, s) in held {
            self.send(s, k | keys::RELEASE);
        }
        self.host_held.clear();
    }

    fn press(&mut self, slot: usize, code: u8) {
        self.send(slot, code);
        self.held.insert(code, slot);
    }

    fn unpress(&mut self, code: u8) {
        if let Some(slot) = self.held.remove(&code) {
            self.send(slot, code | keys::RELEASE);
        }
    }

    /// The machine the keyboard goes to.
    fn key_slot(&self) -> usize {
        self.captured.unwrap_or(self.selected)
    }

    fn release_capture(&mut self, fx: &mut Vec<Effect>) {
        if self.captured.take().is_some() {
            self.release_all();
            fx.push(Effect::CaptureMouse(false));
            fx.push(Effect::Toast("Left exclusive mode".into()));
        }
    }

    /// Write a changed hard disk and diskette back to their files.
    fn sync_disks(&mut self, fx: &mut Vec<Effect>) {
        let mut errors = Vec::new();
        if self.net.is_on(FILESERVER) {
            if self.hard_disk.is_some() && self.net.take_hard_disk_dirty() {
                let data = self.net.hard_disk_image();
                if let Some(Err(e)) = self.hard_disk.as_mut().map(|d| d.write(data)) {
                    errors.push(e);
                }
            }
            if self.floppy.is_some() && self.net.take_floppy_dirty() {
                let data = self.net.floppy_image();
                if !data.is_empty() {
                    if let Some(Err(e)) = self.floppy.as_mut().map(|d| d.write(data)) {
                        errors.push(e);
                    }
                }
            }
        }
        if errors.is_empty() {
            self.sync_error_shown = false;
        } else if !self.sync_error_shown {
            self.sync_error_shown = true;
            fx.push(alert("A disk image could not be saved", errors.join("\n")));
        }
    }

    fn power(&mut self, slot: usize, fx: &mut Vec<Effect>) {
        if slot >= self.slots() {
            return;
        }
        if self.net.is_on(slot) {
            if self.captured == Some(slot) {
                self.release_capture(fx);
            }
            if slot == FILESERVER {
                self.sync_disks(fx);
            }
            if self.recording() == Some(slot) {
                self.stop_recording();
            }
            self.keep_last_screen(slot);
            self.net.power_off(slot);
            self.locks[slot].clear();
            if slot == self.selected {
                self.full_screen = false;
            }
            self.persist_nvram(slot);
            return;
        }
        if self.net.kind(slot) != icon_core::network::ICON2 && self.roms[if slot == FILESERVER { 0 } else { 1 }].is_none() {
            fx.push(alert(
                "No boot ROM",
                "Choose the ICON's boot ROM (Machine > Choose Boot ROM…): the 32 KB image, the two 16 KB EPROMs interleaved.",
            ));
            return;
        }
        if let Err(e) = self.net.power_on(slot, local_now()) {
            fx.push(alert("The machine could not be switched on", e));
            return;
        }
        if slot == FILESERVER && !self.standalone_icon2() {
            if let Some(f) = &self.floppy {
                if let Err(e) = self.net.insert_floppy_with_protection(&f.data, f.write_protected) {
                    fx.push(alert("The diskette could not be inserted", e));
                }
            }
        }
        if slot == FILESERVER {
            if let Some(d) = &self.hard_disk {
                self.net.attach_hard_disk(&d.data);
                // Attaching is not a change by the ICON.
                self.net.take_hard_disk_dirty();
            }
        }
        #[cfg(feature = "audio")]
        if self.settings.sound && self.audio.is_none() {
            self.audio = crate::model::audio::Output::open();
        }
        #[cfg(feature = "audio")]
        if self.midi.is_none() {
            self.midi = crate::model::midi::Keyboards::open();
        }
        self.selected = slot;
    }

    fn persist_nvram(&mut self, slot: usize) {
        if self.net.has_own_nvram(slot) {
            self.settings.nvram.insert(slot, settings::to_hex(&self.net.nvram(slot)));
        } else {
            self.settings.nvram.remove(&slot);
        }
        self.save_settings();
    }

    fn set_hard_disk(&mut self, disk: DiskFile, fx: &mut Vec<Effect>) {
        self.settings.hard_disk = Some(disk.path.clone());
        let whose = if self.standalone_icon2() { "ICON2" } else { "fileserver" };
        fx.push(Effect::Toast(format!("Hard disk: {} (used at the {whose}'s next power-on)", disk.name())));
        // Release 5.00's fileserver needs the 1 MB card. With 512 KB it still
        // boots and logs workstations in, but they never get the ICONIX
        // picture above Login (found sharing a 5.00 disk from Linux).
        if !self.standalone_icon2() && self.settings.ram_kb < 1024 && has_release_500(&disk.data) {
            if (0..self.slots()).all(|s| !self.is_on(s)) && self.roms_are_rel211() {
                self.net.set_ram_kb(1024);
                self.settings.ram_kb = 1024;
                fx.push(Effect::Toast("Release 5.00 is on this disk: its fileserver needs the 1 MB memory card, so this network has it now".into()));
            } else {
                fx.push(Effect::Toast("Release 5.00 is on this disk: its fileserver needs the 1 MB memory card and the Rel 2.11 boot ROM (Properties)".into()));
            }
        }
        self.hard_disk = Some(disk);
        self.save_settings();
    }

    /// Open Hard Disk: a release 5.00 disk set up on a PC fileserver (more
    /// than 8 heads, or sectors numbered from 1) cannot boot on the LEXICON as
    /// it is, so it is offered a LEXICON copy first (`icon_core::lexicon`).
    /// The original is never changed, and Cancel uses it as it is.
    fn open_hard_disk(&mut self, disk: DiskFile, fx: &mut Vec<Effect>) {
        let laid_out = icon_core::devices::wd1002::Disk::hard_auto(disk.data.clone()).data;
        if self.standalone_icon2() {
            // The Disk card boots what atload finds (`icon-cli disk … icon2`).
            if icon_core::lexicon::boots_icon2(&laid_out) || icon_core::files::volumes(&laid_out).is_empty() {
                return self.set_hard_disk(disk, fx);
            }
            fx.push(Effect::Confirm(ConfirmSpec {
                purpose: CONFIRM_HD_LEXICON,
                title: "Make an ICON2 copy of this disk?".into(),
                message: format!(
                    "{} does not boot an ICON2. Save a copy that does and use that? The copy gets \
                     the ICON2 boot loader and release 5.00's Disk card kernel (boot_config type \
                     20) for node 1; its files are not touched, and the original file is not \
                     changed.\n\nCancel uses the disk as it is: the ICON2 cannot boot from it.",
                    disk.name()
                ),
                yes: "Save ICON2 Copy…".into(),
                destructive: false,
            }));
            self.hd_to_convert = Some(disk);
            return;
        }
        if icon_core::lexicon::boots_icon2(&laid_out) {
            // A standalone ICON2's disk (`icon-cli disk … icon2`): the LEXICON's
            // ROM can't start it, and its ICON2s would get a broken system.
            fx.push(Effect::Confirm(ConfirmSpec {
                purpose: CONFIRM_HD_LEXICON,
                title: "Make a LEXICON copy of this disk?".into(),
                message: format!(
                    "{} was set up for a standalone ICON2: it boots an ICON2 from its own Disk                      card, and the LEXICON can't boot from it.\n\nSave a copy that boots on                      the LEXICON and use that? The copy gets the LEXICON's boot loader and                      kernel; its files are not touched, and the original file is not changed.                      The fileserver needs the 1 MB memory card for release 5.00.\n\nCancel uses                      the disk as it is: the fileserver cannot boot from it.",
                    disk.name()
                ),
                yes: "Save LEXICON Copy…".into(),
                destructive: false,
            }));
            self.hd_to_convert = Some(disk);
            return;
        }
        if !icon_core::lexicon::needs_conversion(&laid_out) {
            return self.set_hard_disk(disk, fx);
        }
        fx.push(Effect::Confirm(ConfirmSpec {
            purpose: CONFIRM_HD_LEXICON,
            title: "Make a LEXICON copy of this disk?".into(),
            message: format!(
                "{} was set up on a PC fileserver: its drive has {} heads{}. The LEXICON's \
                 disk controller addresses at most 8, so it cannot boot from it as it is.\n\n\
                 Save a copy that boots on the LEXICON and use that? The copy describes the \
                 same sectors with 8 heads and gets a boot loader; its files are not touched, \
                 and the original file is not changed. The fileserver needs the 1 MB memory \
                 card for release 5.00.\n\nCancel uses the disk as it is: its files can be read, \
                 but the fileserver cannot boot from it.",
                disk.name(),
                laid_out[0x13],
                if u16::from_le_bytes([laid_out[0x1E], laid_out[0x1F]]) != 0 { " and numbers its sectors from 1" } else { "" }
            ),
            yes: "Save LEXICON Copy…".into(),
            destructive: false,
        }));
        self.hd_to_convert = Some(disk);
    }

    /// `data` made bootable on the LEXICON (`icon-cli disk … lexicon`), or
    /// for a standalone ICON2 on its Disk card (`icon-cli disk … icon2`).
    fn lexicon_copy(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        use icon_core::lexicon::{Options, Target};
        let mut laid_out = icon_core::devices::wd1002::Disk::hard_auto(data.to_vec()).data;
        let opts = if self.standalone_icon2() { Options { target: Target::Icon2Disk, boot_type: 20, ..Options::default() } } else { Options::default() };
        icon_core::lexicon::make_bootable(&mut laid_out, opts)?;
        Ok(laid_out)
    }

    /// A standalone ICON2: the network's one machine is an ICON2, whose
    /// Disk card has the network's hard disk.
    pub(super) fn standalone_icon2(&self) -> bool {
        self.net.kind(FILESERVER) == icon_core::network::ICON2
    }

    fn finish_floppy(&mut self, result: Result<(DiskFile, Option<String>), String>, fx: &mut Vec<Effect>) {
        match result {
            Ok((disk, warning)) => {
                let protected = disk.write_protected;
                self.set_floppy(Some(disk), fx);
                if protected { fx.push(Effect::Toast("Diskette inserted read-only".into())); }
                if let Some(w) = warning { fx.push(alert("Diskette read errors", w)); }
            }
            Err(e) => fx.push(alert("The diskette image could not be opened", e)),
        }
    }

    fn set_floppy(&mut self, disk: Option<DiskFile>, fx: &mut Vec<Effect>) {
        if self.net.is_on(FILESERVER) {
            match &disk {
                Some(d) => {
                    if let Err(e) = self.net.insert_floppy_with_protection(&d.data, d.write_protected) {
                        fx.push(alert("The diskette could not be inserted", e));
                        return;
                    }
                    self.net.take_floppy_dirty();
                }
                None => self.net.eject_floppy(),
            }
        }
        self.loading_floppy = None;
        self.settings.floppy = disk.as_ref().map(|d| d.path.clone());
        self.floppy = disk;
        self.save_settings();
    }

    fn create_image(path: &Path, data: Vec<u8>) -> Result<DiskFile, String> {
        disks::write_atomic(path, &data)?;
        Ok(DiskFile { path: path.to_path_buf(), data, write_protected: false })
    }

    fn answer(&mut self, answer: Answer, fx: &mut Vec<Effect>) {
        if self.files_answer(&answer, fx) || self.printer_answer(&answer, fx) || self.machine_answer(&answer, fx) || self.network_answer(&answer, fx) {
            return;
        }
        match answer {
            Answer::Picked { purpose, paths } => {
                let Some(path) = paths.into_iter().next() else { return };
                match purpose {
                    PICK_HD_OPEN => match DiskFile::read(&path) {
                        Ok(d) => self.open_hard_disk(d, fx),
                        Err(e) => fx.push(alert("The hard disk image could not be opened", e)),
                    },
                    PICK_HD_LEXICON => {
                        let Some(d) = self.hd_to_convert.take() else { return };
                        if std::fs::canonicalize(&path).ok() == std::fs::canonicalize(&d.path).ok() {
                            self.hd_to_convert = Some(d);
                            fx.push(alert("Pick another file", "Save the fixed copy as a new file; the original is never changed."));
                            return;
                        }
                        let what = if self.standalone_icon2() { "ICON2" } else { "LEXICON" };
                        match self.lexicon_copy(&d.data) {
                            Ok(data) => match Self::create_image(&path, data) {
                                Ok(copy) => self.set_hard_disk(copy, fx),
                                Err(e) => fx.push(alert(format!("The {what} copy could not be saved"), e)),
                            },
                            Err(e) => fx.push(alert(format!("A {what} copy of this disk could not be made"), e)),
                        }
                    }
                    PICK_HD_NEW_LARGE => match icon_core::lexicon::blank_disk(icon_core::lexicon::NEW_MB).and_then(|data| Self::create_image(&path, data)) {
                        Ok(d) => self.set_hard_disk(d, fx),
                        Err(e) => fx.push(alert("The hard disk image could not be created", e)),
                    },
                    PICK_HD_NEW_10 | PICK_HD_NEW_64 => {
                        let data = if purpose == PICK_HD_NEW_64 { disks::factory_hard_disk_64mb() } else { disks::blank_hard_disk_10mb() };
                        match Self::create_image(&path, data) {
                            Ok(d) => self.set_hard_disk(d, fx),
                            Err(e) => fx.push(alert("The hard disk image could not be created", e)),
                        }
                    }
                    PICK_HD_COPY => {
                        self.sync_disks(fx);
                        if let Some(d) = &self.hard_disk {
                            match disks::write_atomic(&path, &d.data) {
                                Ok(()) => fx.push(Effect::Toast(format!("Saved a copy as {}", path.display()))),
                                Err(e) => fx.push(alert("The copy could not be saved", e)),
                            }
                        }
                    }
                    PICK_FD_INSERT => {
                        // Keep the old disk mounted until decoding succeeds. A newer
                        // selection or eject discards the previous worker's result.
                        self.loading_floppy = None;
                        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("a2r")) {
                            fx.push(Effect::Toast("Reading A2R diskette…".into()));
                            self.loading_floppy = Some(std::thread::spawn(move || DiskFile::diskette(&path)));
                        } else {
                            self.sync_disks(fx);
                            self.finish_floppy(DiskFile::diskette(&path), fx);
                        }
                    }
                    PICK_FD_NEW | PICK_FD_NEW_1440 => {
                        self.sync_disks(fx);
                        let blank = if purpose == PICK_FD_NEW { disks::blank_floppy_640k() } else { disks::blank_floppy_1440k() };
                        match Self::create_image(&path, blank) {
                            Ok(d) => self.set_floppy(Some(d), fx),
                            Err(e) => fx.push(alert("The diskette image could not be created", e)),
                        }
                    }
                    PICK_FD_COPY => {
                        self.sync_disks(fx);
                        if let Some(d) = &self.floppy {
                            if d.write_protected && d.path == path {
                                fx.push(alert("The copy could not be saved", "Choose a new .img file for the diskette."));
                                return;
                            }
                            match disks::write_atomic(&path, &d.data) {
                                Ok(()) => fx.push(Effect::Toast(format!("Saved a copy as {}", path.display()))),
                                Err(e) => fx.push(alert("The copy could not be saved", e)),
                            }
                        }
                    }
                    PICK_ROM | PICK_ROM_FS | PICK_ROM_WS => {
                        let before = self.settings.clone();
                        let check = match purpose {
                            PICK_ROM => {
                                self.settings.rom = Some(path);
                                self.settings.fs_rom = None;
                                self.settings.ws_rom = None;
                                [0, 1].as_slice()
                            }
                            PICK_ROM_FS => {
                                self.settings.fs_rom = Some(path);
                                [0].as_slice()
                            }
                            _ => {
                                self.settings.ws_rom = Some(path);
                                [1].as_slice()
                            }
                        };
                        self.load_rom(fx);
                        if check.iter().any(|&i| self.roms[i].is_none()) {
                            self.settings = before;
                            self.load_rom(&mut Vec::new());
                        } else {
                            self.save_settings();
                            fx.push(Effect::Toast(format!("Boot ROM: {} (used at each machine's next power-on)", self.rom_label())));
                        }
                    }
                    _ => {}
                }
            }
            Answer::Confirmed { purpose: CONFIRM_HD_LEXICON, yes } => {
                if yes {
                    let name = self.hd_to_convert.as_ref().map(|d| d.path.file_stem().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_default();
                    let what = if self.standalone_icon2() { "icon2" } else { "lexicon" };
                    let title = format!("Save the {} Copy of the Hard Disk", what.to_uppercase());
                    fx.push(Effect::PickFile(PickSpec::save(PICK_HD_LEXICON, title, format!("{name}-{what}.img"))));
                } else if let Some(d) = self.hd_to_convert.take() {
                    self.set_hard_disk(d, fx);
                }
            }
            Answer::Confirmed { purpose: CONFIRM_CAPTURE, yes } => {
                if yes {
                    self.settings.capture_explained = true;
                    self.save_settings();
                    fx.extend(self.apply(AppAction::Capture));
                }
            }
            // Save panels confirm replacing a file themselves.
            Answer::Confirmed { .. } | Answer::Text { .. } => {}
        }
    }
}

/// A screen ready to draw over a 4:3 area.
#[derive(Debug, Clone)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    /// Scale it smoothly; otherwise as sharp dots.
    pub smooth: bool,
}

/// The display's size in ICON pixels. Shown at 4:3, so each pixel is twice
/// as tall as wide.
pub const SCREEN_W: usize = 640;
pub const SCREEN_H: usize = 240;

impl Controller for AppController {
    type Action = AppAction;

    fn apply(&mut self, action: AppAction) -> Vec<Effect> {
        let mut fx: Vec<Effect> = Vec::new();
        if let Enabled::No(why) = self.enabled(&action) {
            fx.push(Effect::Toast(why));
            return fx;
        }
        // Disks and power change what the Files window shows.
        let disks_change = matches!(
            action,
            AppAction::Power(_)
                | AppAction::OpenHardDisk
                | AppAction::DetachHardDisk
                | AppAction::EjectFloppy
                | AppAction::Answer(Answer::Picked { .. })
        );
        let fx = self.apply_inner(action, fx);
        if disks_change && self.files.is_some() {
            self.refresh_files();
        }
        fx
    }

    fn tick(&mut self) -> Vec<Effect> {
        self.link_tick();
        self.tick_frame()
    }
}

impl AppController {
    fn apply_inner(&mut self, action: AppAction, mut fx: Vec<Effect>) -> Vec<Effect> {
        match action {
            AppAction::Select(slot) => {
                if slot < self.slots() && slot != self.selected {
                    self.release_capture(&mut fx);
                    self.release_all();
                    self.selected = slot;
                }
            }
            AppAction::Power(slot) => self.power(slot, &mut fx),
            AppAction::AddWorkstation | AppAction::AddIcon2Workstation => {
                let kind = if matches!(action, AppAction::AddIcon2Workstation) { icon_core::network::ICON2 } else { ICON };
                let slot = self.net.add_node(kind).expect("ICON and ICON2 nodes are emulated");
                if kind == icon_core::network::ICON2 && !self.settings.icon2 {
                    // ICON2s need release 5.00 on the fileserver.
                    self.settings.icon2 = true;
                    fx.push(Effect::Toast("This is now an ICON2 network: its fileserver needs release 5.00".into()));
                }
                self.locks.push(HashSet::new());
                self.settings.workstations = slot;
                self.settings.kinds.resize(slot - 1, ICON.to_string());
                self.settings.kinds.push(kind.to_string());
                // On a joined network the others' nodes came from its
                // fileserver: take one none of them has until it gives one.
                if self.joined().is_some() {
                    let used: Vec<usize> = (1..slot).map(|o| self.node(o)).collect();
                    if let Some(n) = (16..=250).find(|n| !used.contains(n)) {
                        if n != self.node(slot) {
                            self.set_node(slot, n as u8);
                        }
                    }
                }
                self.save_settings();
                self.rejoin();
            }
            AppAction::RemoveWorkstation => {
                if self.net.remove_last_node() {
                    let gone = self.slots();
                    self.locks.truncate(gone);
                    self.settings.nvram.remove(&gone);
                    self.settings.workstations = gone - 1;
                    if self.selected >= gone {
                        self.selected = FILESERVER;
                    }
                    self.save_settings();
                    self.rejoin();
                }
            }
            AppAction::OpenHardDisk => fx.push(Effect::PickFile(image_filters(PickSpec::open(PICK_HD_OPEN, "Open Hard Disk Image")))),
            AppAction::NewHardDisk { mb } => {
                let (purpose, name, title) = match mb {
                    64 => (PICK_HD_NEW_64, "lexicon-64mb.img".to_string(), "New 64 MB Hard Disk (factory-formatted)".to_string()),
                    10 => (PICK_HD_NEW_10, "lexicon-10mb.img".into(), "New 10 MB Hard Disk (blank)".into()),
                    mb => (PICK_HD_NEW_LARGE, format!("lexicon-{mb}mb.img"), format!("New {mb} MB Hard Disk (release 5.00, empty)")),
                };
                fx.push(Effect::PickFile(PickSpec::save(purpose, title, name)));
            }
            AppAction::SaveHardDiskCopy => {
                let name = self.hard_disk.as_ref().map(|d| {
                    let mut name = PathBuf::from(format!("copy of {}", d.name()));
                    if d.write_protected { name.set_extension("img"); }
                    name.to_string_lossy().into_owned()
                }).unwrap_or_default();
                fx.push(Effect::PickFile(PickSpec::save(PICK_HD_COPY, "Save a Copy of the Hard Disk", name)));
            }
            AppAction::DetachHardDisk => {
                self.hard_disk = None;
                self.settings.hard_disk = None;
                self.save_settings();
            }
            AppAction::ShowHardDisk => fx.extend(self.hard_disk.as_ref().map(|d| Effect::Reveal(d.path.clone()))),
            AppAction::ShowFloppy => fx.extend(self.floppy.as_ref().map(|d| Effect::Reveal(d.path.clone()))),
            AppAction::InsertFloppy => fx.push(Effect::PickFile(PickSpec::open(PICK_FD_INSERT, "Insert Diskette Image").filter("Diskette images", &["img", "ima", "dsk", "bin", "raw", "imd", "a2r"]))),
            AppAction::NewFloppy => fx.push(Effect::PickFile(PickSpec::save(PICK_FD_NEW, "New Blank Diskette (640K, QNX-formatted)", "blank-640k.img"))),
            AppAction::NewFloppy1440 => fx.push(Effect::PickFile(PickSpec::save(PICK_FD_NEW_1440, "New Blank 1.44 MB Diskette (QNX-formatted)", "blank-1440k.img"))),
            AppAction::SaveFloppyCopy => {
                let name = self.floppy.as_ref().map(|d| {
                    let mut name = PathBuf::from(format!("copy of {}", d.name()));
                    if d.write_protected { name.set_extension("img"); }
                    name.to_string_lossy().into_owned()
                }).unwrap_or_default();
                fx.push(Effect::PickFile(PickSpec::save(PICK_FD_COPY, "Save a Copy of the Diskette", name)));
            }
            AppAction::EjectFloppy => {
                self.sync_disks(&mut fx);
                self.set_floppy(None, &mut fx);
            }
            AppAction::ChooseRom => fx.push(Effect::PickFile(PickSpec::open(PICK_ROM, "Choose Boot ROM (32 KB image)").filter("ROM images", &["bin", "rom"]))),
            AppAction::ChooseRomFor { fileserver } => {
                let (purpose, title) = if fileserver {
                    (PICK_ROM_FS, "Choose the Fileserver's Boot ROM (32 KB image)")
                } else {
                    (PICK_ROM_WS, "Choose the Workstations' Boot ROM (32 KB image)")
                };
                fx.push(Effect::PickFile(PickSpec::open(purpose, title).filter("ROM images", &["bin", "rom"])));
            }
            AppAction::UseSameRom => {
                self.settings.fs_rom = None;
                self.settings.ws_rom = None;
                self.load_rom(&mut fx);
                self.save_settings();
                fx.push(Effect::Toast(format!("Boot ROM: {} for every machine", self.rom_label())));
            }
            AppAction::UseBundledRom => {
                self.settings.rom = None;
                self.settings.fs_rom = None;
                self.settings.ws_rom = None;
                self.load_rom(&mut fx);
                self.save_settings();
                fx.push(Effect::Toast(format!("Boot ROM: {} (used at each machine's next power-on)", self.rom_label())));
            }
            AppAction::SetRamKb(kb) => {
                self.net.set_ram_kb(kb);
                self.settings.ram_kb = if kb == 1024 { 1024 } else { 512 };
                self.save_settings();
                if kb == 1024 && !self.roms_are_rel211() {
                    fx.push(Effect::Toast("The 1 MB card needs the Rel 2.11 boot ROM: with another ROM a machine stops before Login:".into()));
                }
            }
            AppAction::SetSound(on) => {
                self.settings.sound = on;
                #[cfg(feature = "audio")]
                if !on {
                    self.audio = None;
                } else if self.audio.is_none() && (0..self.slots()).any(|s| self.is_on(s)) {
                    self.audio = crate::model::audio::Output::open();
                }
                self.save_settings();
            }
            AppAction::KeyDown(key) => {
                if self.host_held.contains_key(&key) {
                    return fx;
                }
                let Some(m) = keys::mapping(key) else { return fx };
                let slot = self.key_slot();
                // Ctrl+Alt (Control+Option) leaves capture, then full screen, as on the web page.
                if self.captured.is_some() || self.full_screen {
                    if let Mapping::Plain(c @ (keys::ICON_CTRL | keys::ICON_ALT)) = m {
                        let other = if c == keys::ICON_CTRL { keys::ICON_ALT } else { keys::ICON_CTRL };
                        if self.held.contains_key(&other) {
                            if self.captured.is_some() {
                                self.release_capture(&mut fx);
                            } else {
                                self.release_all();
                                self.full_screen = false;
                            }
                            return fx;
                        }
                    }
                }
                match m {
                    Mapping::Plain(c) => self.press(slot, c),
                    Mapping::Arrow(c) => {
                        self.send(slot, keys::ICON_SHIFT);
                        self.press(slot, c);
                    }
                    Mapping::Lock(c) => {
                        let on = self.locks[slot].insert(c) || {
                            self.locks[slot].remove(&c);
                            false
                        };
                        self.send(slot, if on { c } else { c | keys::RELEASE });
                    }
                }
                self.host_held.insert(key, (slot, m));
            }
            AppAction::KeyUp(key) => {
                if let Some((slot, m)) = self.host_held.remove(&key) {
                    match m {
                        Mapping::Plain(c) => self.unpress(c),
                        Mapping::Arrow(c) => {
                            self.unpress(c);
                            self.send(slot, keys::ICON_SHIFT | keys::RELEASE);
                        }
                        Mapping::Lock(_) => {}
                    }
                }
            }
            AppAction::StripKey { code, down } => {
                let slot = self.selected;
                if keys::STRIP.iter().any(|k| k.code == code && k.lock) {
                    if down {
                        let on = self.locks[slot].insert(code) || {
                            self.locks[slot].remove(&code);
                            false
                        };
                        self.send(slot, if on { code } else { code | keys::RELEASE });
                    }
                } else if down {
                    self.press(slot, code);
                } else {
                    self.unpress(code);
                }
            }
            AppAction::Capture => {
                // The first time, say how to get out before going in (as MiSTerKVMs does).
                if !self.settings.capture_explained {
                    fx.push(Effect::Confirm(ConfirmSpec {
                        purpose: CONFIRM_CAPTURE,
                        title: "Going to exclusive mode".into(),
                        message: format!("{} exits.", Self::release_keys()),
                        yes: "Continue".into(),
                        destructive: false,
                    }));
                    return fx;
                }
                self.captured = Some(self.selected);
                self.hint_from = Instant::now();
                self.mouse_acc = (0.0, 0.0);
                fx.push(Effect::CaptureMouse(true));
            }
            AppAction::Release => self.release_capture(&mut fx),
            AppAction::MouseMoved { dx, dy } => {
                if let Some(slot) = self.captured {
                    self.mouse_acc.0 += dx;
                    self.mouse_acc.1 += dy;
                    let (x, y) = (self.mouse_acc.0.trunc(), self.mouse_acc.1.trunc());
                    if x != 0.0 || y != 0.0 {
                        self.net.trackball(slot, x as i32, y as i32);
                        self.mouse_acc.0 -= x;
                        self.mouse_acc.1 -= y;
                    }
                }
            }
            AppAction::MouseButton { right, down } => {
                if let Some(slot) = self.captured {
                    let code = if right { keys::ACTION_RIGHT } else { keys::ACTION_LEFT };
                    if down {
                        self.press(slot, code);
                    } else {
                        self.unpress(code);
                    }
                }
            }
            AppAction::FocusLost => self.release_all(),
            AppAction::TypeText(text) => {
                let slot = self.key_slot();
                if self.net.is_on(slot) {
                    self.net.type_text(slot, &text);
                }
            }
            AppAction::Answer(a) => self.answer(a, &mut fx),
            AppAction::OpenFiles
            | AppAction::CloseFiles
            | AppAction::FilesRefresh
            | AppAction::FilesSource(_)
            | AppAction::FilesSelect(_)
            | AppAction::FilesOpen(_)
            | AppAction::FilesUp
            | AppAction::FilesEdit
            | AppAction::FilesExport
            | AppAction::FilesImport
            | AppAction::FilesImportPaths(_)
            | AppAction::FilesNewFolder
            | AppAction::FilesDelete
            | AppAction::EditorSave(_)
            | AppAction::EditorClose
            | AppAction::EditorRequestClose { .. }
            | AppAction::EditorSetNewline(_)
            | AppAction::EditorSetAccents(_)
            | AppAction::FilesOpenImage
            | AppAction::FilesCloseImage
            | AppAction::FilesGo(_)
            | AppAction::FilesToggleFolder(_)
            | AppAction::FilesFixWatcom
            | AppAction::FilesCopyStart
            | AppAction::CopyDest(_)
            | AppAction::CopyDir(_)
            | AppAction::CopyReplace(_)
            | AppAction::CopyGo
            | AppAction::CopyCancel => self.files_action(action, &mut fx),
            AppAction::OpenPrinter
            | AppAction::ClosePrinter
            | AppAction::PrintoutSelect(_)
            | AppAction::PrintoutPage(_)
            | AppAction::PrintoutSavePdf
            | AppAction::PrintoutDelete
            | AppAction::PrintoutClear
            | AppAction::SetPrinterOnline(_)
            | AppAction::SetPrintLook(_)
            | AppAction::PrintoutRestyle => self.printer_action(action, &mut fx),
            AppAction::OpenNvram(_)
            | AppAction::CloseNvram
            | AppAction::NvramSet { .. }
            | AppAction::NvramToggleLoader(_)
            | AppAction::NvramLoad
            | AppAction::NvramSave
            | AppAction::NvramReset
            | AppAction::OpenTyping
            | AppAction::CloseTyping
            | AppAction::TypeLines(_)
            | AppAction::Paste(_)
            | AppAction::StopTyping
            | AppAction::SetFullScreen(_) => self.machine_action(action, &mut fx),
            AppAction::ToggleNetwork(id) => {
                if !self.collapsed.remove(&id) {
                    self.collapsed.insert(id);
                }
                self.save_settings();
            }
            AppAction::OpenNetworkMachine(id, slot) => {
                if id != self.network_id {
                    self.network_action(AppAction::OpenNetwork(id), &mut fx);
                }
                if slot < self.slots() {
                    fx.extend(self.apply(AppAction::Select(slot)));
                }
            }
            AppAction::OpenNetwork(_)
            | AppAction::OpenNewNetwork
            | AppAction::CloseNewNetwork
            | AppAction::CancelNewNetwork
            | AppAction::NewNetworkSet { .. }
            | AppAction::NewNetworkJoinSet { .. }
            | AppAction::NewNetworkPickDisk
            | AppAction::CreateNetwork
            | AppAction::RenameNetwork(_)
            | AppAction::DeleteNetwork(_)
            | AppAction::ResetSettings
            | AppAction::PrepareSolo
            | AppAction::HdDiskettes => self.network_action(action, &mut fx),
            AppAction::SetShare(s) => self.set_share(s),
            AppAction::SetHub(h) => self.set_hub(h),
            AppAction::Reconnect => self.reconnect(),
            AppAction::TrustHub => self.trust_hub(),
            AppAction::OpenProperties(slot) => self.open_properties(slot, "general"),
            AppAction::OpenDisplay => self.open_properties(self.selected, "display"),
            AppAction::CloseProperties => self.props = None,
            AppAction::PropertiesSection(i) => {
                if let Some(p) = &mut self.props {
                    p.section = i;
                }
            }
            AppAction::ForMachine(slot, id) => {
                if slot != self.selected {
                    fx.extend(self.apply(AppAction::Select(slot)));
                }
                if let Some(a) = self.action_for(&id) {
                    fx.extend(self.apply(a));
                }
            }
            AppAction::CopyScreenshot
            | AppAction::SaveScreenshot
            | AppAction::SetScreenshotStamp(_)
            | AppAction::ShowScreenshots
            | AppAction::ToggleRecording
            | AppAction::ShowRecording => self.media_action(action, &mut fx),
            AppAction::SetCorrectedColours(on) => {
                self.settings.corrected_colours = on;
                self.net.set_recolour(on);
                self.save_settings();
            }
            AppAction::SetRealMonitor(on) => {
                self.settings.real_monitor = on;
                self.save_settings();
            }
            AppAction::RequestQuit => {
                self.release_capture(&mut fx);
                self.stop_recording();
                self.finish_recordings(true, &mut fx);
                fx.retain(|e| !matches!(e, Effect::Toast(_)));
                self.sync_disks(&mut fx);
                for slot in 0..self.slots() {
                    if self.is_on(slot) {
                        self.persist_nvram(slot);
                    }
                }
                self.save_settings();
                fx.push(Effect::Quit);
            }
        }
        fx
    }

    /// The rate sound is mixed at: the output device's, if there is one.
    fn audio_rate(&self) -> u32 {
        #[cfg(feature = "audio")]
        if let Some(a) = &self.audio {
            return a.rate();
        }
        48_000
    }

    #[cfg(feature = "audio")]
    fn poll_midi(&mut self, fx: &mut Vec<Effect>) {
        use crate::model::midi::Event;
        let events: Vec<Event> = self.midi.iter().flat_map(|m| m.poll()).collect();
        for e in events {
            match e {
                Event::Played(bytes) => self.midi_in(&bytes),
                Event::Connected(name) => fx.push(Effect::Toast(format!("MIDI keyboard: {name}. It plays into the machine on display."))),
                // Whatever it was holding down.
                Event::Disconnected(_) => self.midi_release(),
            }
        }
    }

    /// What a MIDI keyboard played goes to the machine the keys go to.
    #[cfg(feature = "audio")]
    fn midi_in(&mut self, bytes: &[u8]) {
        let slot = self.key_slot();
        if slot != self.midi_slot {
            // The other machine won't hear the keys come up.
            self.midi_release();
            self.midi_slot = slot;
        }
        self.net.midi_in(slot, bytes);
    }

    #[cfg(feature = "audio")]
    fn midi_release(&mut self) {
        for channel in 0..16 {
            self.net.midi_in(self.midi_slot, &[0xB0 | channel, 123, 0]);
        }
    }

    fn tick_frame(&mut self) -> Vec<Effect> {
        let mut fx = Vec::new();
        if self.loading_floppy.as_ref().is_some_and(|job| job.is_finished()) {
            let result = self.loading_floppy.take().unwrap().join().unwrap_or_else(|_| Err("A2R decoding failed".into()));
            self.sync_disks(&mut fx);
            self.finish_floppy(result, &mut fx);
            if self.files.is_some() { self.refresh_files(); }
        }
        self.finish_recordings(false, &mut fx);
        if (0..self.slots()).all(|s| !self.is_on(s)) {
            return fx;
        }
        #[cfg(feature = "audio")]
        self.poll_midi(&mut fx);
        self.net.run_frame();
        let rate = self.audio_rate();
        let (_mix, of_recorded) = self.net.audio_and(rate, self.recording());
        self.record_frame(&of_recorded, rate);
        #[cfg(feature = "audio")]
        if let (Some(a), true) = (&self.audio, self.settings.sound) {
            a.push(&_mix);
        }
        let now = Instant::now();
        if now.duration_since(self.last_repeat) >= REPEAT_EVERY {
            self.last_repeat = now;
            // A real keyboard repeats the key being held, never a modifier: a
            // tick while only SHIFT, CTRL or ALT is down would repeat the
            // last letter typed.
            let slots: HashSet<usize> = self.held.iter().filter(|(k, _)| !keys::is_modifier(**k)).map(|(_, s)| *s).collect();
            for s in slots {
                self.send(s, keys::REPEAT_TICK);
            }
        }
        self.collect_printout(&mut fx);
        self.pump_typing();
        let n = self.slots();
        self.net_seen.resize(n, 0);
        self.net_busy.resize(n, false);
        for slot in 0..n {
            let a = self.activity(slot);
            self.net_busy[slot] = a != self.net_seen[slot];
            self.net_seen[slot] = a;
        }
        for slot in 0..self.slots() {
            if self.net.take_nvram_dirty(slot) {
                self.persist_nvram(slot);
            }
        }
        if now.duration_since(self.last_sync) >= SYNC_EVERY {
            self.last_sync = now;
            self.sync_disks(&mut fx);
        }
        fx
    }
}

/// Release 5.00 is on this disk image: its fileserver's diskette driver is.
fn has_release_500(data: &[u8]) -> bool {
    let mut img = icon_core::devices::wd1002::Disk::hard_auto(data.to_vec()).data;
    icon_core::files::select(&img, 0).is_ok_and(|off| icon_core::files::read_file(&mut img, off, "/boot/auxi/icon1_fd.auxi", false).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::ids;

    fn app() -> AppController {
        let dir = std::env::temp_dir().join(format!("icon-gui-core-test-{}-{:?}", std::process::id(), std::thread::current().id()));
        let (a, _) = AppController::with_settings_file(dir.join("settings.json"));
        a
    }

    #[test]
    fn archived_diskettes_stay_protected_across_reopen_and_failed_swaps() {
        let dir = temp_dir("archive");
        let path = dir.join("disk.IMD");
        let settings = dir.join("settings.json");
        let mut imd = b"IMD 1.18 test\x1a".to_vec();
        for c in 0..80 {
            for h in 0..2 {
                imd.extend([5, c, h, 8, 2, 1, 2, 3, 4, 5, 6, 7, 8]);
                for _ in 0..8 { imd.extend([2, 0xe5]); }
            }
        }
        std::fs::write(&path, &imd).unwrap();
        let (mut a, _) = AppController::with_settings_file(settings.clone());
        let insert = |p| AppAction::Answer(Answer::Picked { purpose: PICK_FD_INSERT, paths: vec![p] });
        a.apply(insert(path.clone()));
        assert_eq!(a.floppy.as_ref().unwrap().data.len(), 655360);
        a.shutdown();
        let (mut a, _) = AppController::with_settings_file(settings);
        assert!(a.floppy.as_mut().unwrap().write(Vec::new()).is_err());
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_FD_COPY, paths: vec![path.clone()] }));
        let broken = dir.join("broken.A2R");
        std::fs::write(&broken, b"A2R3").unwrap();
        a.apply(insert(broken));
        while !a.loading_floppy.as_ref().unwrap().is_finished() { std::thread::yield_now(); }
        assert!(a.tick_frame().iter().any(|e| matches!(e, Effect::Alert { .. })));
        assert_eq!(a.floppy.as_ref().unwrap().path, path);
        assert_eq!(std::fs::read(path).unwrap(), imd);
        a.apply(AppAction::EjectFloppy);
        assert!(a.floppy.is_none());
    }

    #[test]
    fn sha1_matches_a_known_vector() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn starts_with_a_fileserver_and_a_workstation() {
        let a = app();
        assert_eq!(a.slots(), 2);
        assert_eq!(a.machine_label(0), "LEXICON fileserver");
        assert_eq!(a.machine_label(1), "ICON workstation 1");
        assert!(!a.is_on(0));
        assert_eq!(a.screen(0).len(), SCREEN_W * SCREEN_H * 4);
    }

    #[test]
    fn last_workstation_stays() {
        let mut a = app();
        assert!(!a.enabled(&AppAction::RemoveWorkstation).is_yes());
        a.apply(AppAction::AddWorkstation);
        assert_eq!(a.slots(), 3);
        assert!(a.enabled(&AppAction::RemoveWorkstation).is_yes());
        a.apply(AppAction::RemoveWorkstation);
        assert_eq!(a.slots(), 2);
    }

    #[test]
    fn every_command_id_has_an_action() {
        use crate::controller::ids::cmd;
        let a = app();
        for id in [
            cmd::POWER, cmd::ADD_WORKSTATION, cmd::ADD_ICON2_WORKSTATION, cmd::REMOVE_WORKSTATION, cmd::CAPTURE, cmd::OPEN_HARD_DISK,
            cmd::NEW_HARD_DISK_10, cmd::NEW_HARD_DISK_64, cmd::NEW_HARD_DISK_LARGE, cmd::SAVE_HARD_DISK_AS, cmd::DETACH_HARD_DISK,
            cmd::SHOW_HARD_DISK, cmd::SHOW_FLOPPY, cmd::COPY_SCREENSHOT, cmd::SAVE_SCREENSHOT, cmd::SCREENSHOT_STAMP,
            cmd::SHOW_SCREENSHOTS, cmd::RECORD, cmd::SHOW_RECORDING, cmd::INSERT_FLOPPY, cmd::NEW_FLOPPY, cmd::NEW_FLOPPY_1440, cmd::HD_DISKETTES, cmd::SAVE_FLOPPY_AS, cmd::EJECT_FLOPPY, cmd::CHOOSE_ROM,
            cmd::BUNDLED_ROM, cmd::RAM_512, cmd::RAM_1024, cmd::SOUND, cmd::REAL_MONITOR, cmd::CORRECTED_COLOURS, cmd::DELETE_NETWORK, cmd::RESET_SETTINGS,
        ] {
            assert!(a.action_for(id).is_some(), "{id}");
        }
        assert_eq!(a.action_for("machine.1"), Some(AppAction::Select(1)));
        assert_eq!(a.action_for("power.0"), Some(AppAction::Power(0)));
    }

    /// A MIDI keyboard plays the machine on display; when another one comes
    /// on display, the first is not left with a note on.
    #[cfg(feature = "audio")]
    #[test]
    fn a_midi_keyboard_plays_the_machine_on_display() {
        let dir = std::env::temp_dir().join(format!("icon-gui-core-midi-{}-{:?}", std::process::id(), std::thread::current().id()));
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        a.apply(AppAction::AddIcon2Workstation);
        a.apply(AppAction::AddIcon2Workstation);
        let (one, two) = (a.slots() - 2, a.slots() - 1);
        a.net.power_on(one, 0.0).unwrap();
        a.net.power_on(two, 0.0).unwrap();
        let loud = |a: &mut AppController, slot: usize| {
            (0..30).for_each(|_| a.net.run_frame());
            a.net.audio_and(48_000, Some(slot)).1[14_000..].iter().fold(0.0f32, |m, x| m.max(x.abs()))
        };
        a.selected = one;
        a.midi_in(&[0xC0, 19]);
        a.midi_in(&[0x90, 60, 127]);
        assert!(loud(&mut a, one) > 0.1);
        a.selected = two;
        a.midi_in(&[0x90, 64, 127]);
        assert!(loud(&mut a, two) > 0.1);
        assert!(loud(&mut a, one) < 0.01, "released");
    }

    #[test]
    fn an_icon2_workstation_is_added_and_kept_in_the_network_file() {
        let dir = std::env::temp_dir().join(format!("icon-gui-icon2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        a.apply(AppAction::AddIcon2Workstation);
        let slot = a.slots() - 1;
        assert_eq!(a.net.kind(slot), icon_core::network::ICON2);
        drop(a);
        let (a, _) = AppController::with_settings_file(dir.join("settings.json"));
        assert_eq!(a.net.kind(a.slots() - 1), icon_core::network::ICON2, "kept across a reopen");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pc_fileserver_disk_is_offered_a_lexicon_copy() {
        let dir = std::env::temp_dir().join(format!("icon-gui-lexicon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        let img = icon_core::lexicon::example_pc_disk();
        let (orig, copy) = (dir.join("pc.img"), dir.join("pc-lexicon.img"));
        std::fs::write(&orig, &img).unwrap();

        let fx = a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_OPEN, paths: vec![orig.clone()] }));
        assert!(matches!(fx.as_slice(), [Effect::Confirm(c)] if c.purpose == CONFIRM_HD_LEXICON && c.message.contains("16 heads")), "{fx:?}");
        assert!(a.hard_disk.is_none());
        let fx = a.apply(AppAction::Answer(Answer::Confirmed { purpose: CONFIRM_HD_LEXICON, yes: true }));
        assert!(matches!(fx.as_slice(), [Effect::PickFile(p)] if p.file_name == "pc-lexicon.img"), "{fx:?}");
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_LEXICON, paths: vec![copy.clone()] }));
        assert_eq!(a.hard_disk.as_ref().map(|d| d.path.clone()), Some(copy.clone()));
        let out = std::fs::read(&copy).unwrap();
        assert_eq!(out[0x13], 8);
        assert!(!icon_core::lexicon::needs_conversion(&out));
        assert_eq!(std::fs::read(&orig).unwrap(), img, "the original is never changed");

        // Declining uses the disk as it is; a 0-based disk with a LEXICON geometry is never asked about.
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_OPEN, paths: vec![orig.clone()] }));
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: CONFIRM_HD_LEXICON, yes: false }));
        assert_eq!(a.hard_disk.as_ref().map(|d| d.path.clone()), Some(orig));
        let fx = a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_OPEN, paths: vec![copy.clone()] }));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Confirm(_))), "{fx:?}");
        let lex = dir.join("lex.img");
        std::fs::write(&lex, disks::factory_hard_disk_64mb()).unwrap();
        let fx = a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_OPEN, paths: vec![lex.clone()] }));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Confirm(_))), "{fx:?}");

        // A standalone ICON2's disk on the LEXICON: offered a LEXICON copy too.
        let mut i2 = icon_core::devices::wd1002::Disk::hard_auto(out.clone()).data;
        let opts = icon_core::lexicon::Options { target: icon_core::lexicon::Target::Icon2Disk, boot_type: 20, ..Default::default() };
        let vol = icon_core::files::select(&i2, 0).unwrap();
        let cfg = icon_core::files::read_file(&mut i2, vol, "/config/boot_config", false).unwrap();
        let mut cfg2 = cfg.clone();
        cfg2.extend_from_slice(&String::from_utf8_lossy(&cfg).replacen("0 ", "20 ", 1).into_bytes());
        icon_core::files::write_file(&mut i2, vol, "/config/boot_config", &cfg2, false, true, 0).unwrap();
        icon_core::lexicon::make_bootable(&mut i2, opts).unwrap();
        assert!(icon_core::lexicon::boots_icon2(&i2));
        let (i2_path, i2_copy) = (dir.join("icon2.img"), dir.join("icon2-lexicon.img"));
        std::fs::write(&i2_path, &i2).unwrap();
        let fx = a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_OPEN, paths: vec![i2_path] }));
        assert!(matches!(fx.as_slice(), [Effect::Confirm(c)] if c.message.contains("standalone ICON2")), "{fx:?}");
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: CONFIRM_HD_LEXICON, yes: true }));
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_LEXICON, paths: vec![i2_copy.clone()] }));
        assert!(!icon_core::lexicon::boots_icon2(&std::fs::read(&i2_copy).unwrap()), "the copy boots the LEXICON");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A release 5.00 disk on a 512 KB fileserver gives the network the 1 MB card.
    #[test]
    fn a_release_500_disk_gets_the_1mb_card() {
        let dir = std::env::temp_dir().join(format!("icon-gui-500-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        a.apply(AppAction::SetRamKb(512));
        let mut img = disks::factory_hard_disk_64mb();
        let off = icon_core::files::select(&img, 0).unwrap();
        {
            let mut vol = icon_core::files::open(&mut img, off).unwrap();
            let _ = vol.mkdir("/boot", &Default::default());
            vol.mkdir("/boot/auxi", &Default::default()).unwrap();
            vol.put("/boot/auxi/icon1_fd.auxi", b"auxi", &Default::default()).unwrap();
        }
        let (old, new) = (dir.join("410.img"), dir.join("500.img"));
        std::fs::write(&old, disks::factory_hard_disk_64mb()).unwrap();
        std::fs::write(&new, &img).unwrap();
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_OPEN, paths: vec![old] }));
        assert_eq!(a.ram_kb(), 512, "a disk without release 5.00 leaves it");
        // Without the Rel 2.11 ROM the card can't be used: only said.
        let fx = a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_OPEN, paths: vec![new.clone()] }));
        assert_eq!(a.ram_kb(), 512);
        assert!(fx.iter().any(|e| matches!(e, Effect::Toast(t) if t.contains("Rel 2.11"))), "{fx:?}");
        let rel211 = Some((vec![0u8; 32768], "Rel 2.11 (built in)".to_string()));
        a.roms = [rel211.clone(), rel211];
        let fx = a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_OPEN, paths: vec![new] }));
        assert_eq!(a.ram_kb(), 1024);
        assert!(fx.iter().any(|e| matches!(e, Effect::Toast(t) if t.contains("1 MB"))), "{fx:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_on_a_new_64mb_disk() {
        let dir = std::env::temp_dir().join(format!("icon-gui-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        let hd = dir.join("hd.img");
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_NEW_64, paths: vec![hd.clone()] }));
        a.apply(AppAction::OpenFiles);
        let f = a.files().unwrap();
        assert!(f.problem.is_none(), "{:?}", f.problem);
        assert!(f.sources[0].starts_with("Hard disk"), "{:?}", f.sources);
        assert!(f.read_only.is_none());

        // New folder, then go in.
        let fx = a.apply(AppAction::FilesNewFolder);
        assert!(matches!(fx.as_slice(), [Effect::AskText(_)]));
        a.apply(AppAction::Answer(Answer::Text { purpose: app_files::ASK_FOLDER, text: Some("notes".into()) }));
        assert!(a.files().unwrap().entries.iter().any(|e| e.name == "notes" && e.is_dir));
        a.apply(AppAction::FilesOpen("notes".into()));
        assert_eq!(a.files().unwrap().path, "/notes");

        // Import a host text file: it becomes an ICON text file.
        let host = dir.join("hello.txt");
        std::fs::write(&host, "Hello, ICON!\nSecond line\n").unwrap();
        a.apply(AppAction::Answer(Answer::Picked { purpose: app_files::PICK_IMPORT, paths: vec![host] }));
        let row = a.files().unwrap().entries.iter().find(|e| e.name == "hello.txt").cloned().expect("imported");
        assert!(row.text);

        // Edit and save it, then export it as UTF-8.
        a.apply(AppAction::FilesSelect(Some("hello.txt".into())));
        a.apply(AppAction::FilesEdit);
        assert_eq!(a.editor().unwrap().text, "Hello, ICON!\nSecond line\n");
        let fx = a.apply(AppAction::EditorSave("Changed\n".into()));
        assert!(matches!(fx.as_slice(), [Effect::Toast(_)]), "{fx:?}");
        let out = dir.join("out.txt");
        a.apply(AppAction::Answer(Answer::Picked { purpose: app_files::PICK_EXPORT, paths: vec![out.clone()] }));
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "Changed\n");

        // The change is in the image file itself.
        let (mut b, _) = AppController::with_settings_file(dir.join("settings.json"));
        b.apply(AppAction::OpenFiles);
        b.apply(AppAction::FilesOpen("notes".into()));
        assert!(b.files().unwrap().entries.iter().any(|e| e.name == "hello.txt"));

        // Delete the folder from the top.
        a.apply(AppAction::FilesUp);
        a.apply(AppAction::FilesSelect(Some("notes".into())));
        let fx = a.apply(AppAction::FilesDelete);
        assert!(matches!(fx.as_slice(), [Effect::Confirm(_)]));
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: app_files::CONFIRM_DELETE, yes: true }));
        assert!(!a.files().unwrap().entries.iter().any(|e| e.name == "notes"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn dropped_files_import_like_picked_ones() {
        let dir = std::env::temp_dir().join(format!("icon-gui-drop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        // With the Files window closed there is nowhere to drop them.
        assert!(!a.enabled(&AppAction::FilesImportPaths(Vec::new())).is_yes());
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_NEW_64, paths: vec![dir.join("hd.img")] }));
        a.apply(AppAction::OpenFiles);
        let host = dir.join("dropped.txt");
        std::fs::write(&host, "dropped\n").unwrap();
        let fx = a.apply(AppAction::FilesImportPaths(vec![host.clone()]));
        assert!(matches!(fx.as_slice(), [Effect::Toast(_)]), "{fx:?}");
        assert!(a.files().unwrap().entries.iter().any(|e| e.name == "dropped.txt" && e.text));
        // Dropping it again asks before replacing.
        let fx = a.apply(AppAction::FilesImportPaths(vec![host]));
        assert!(matches!(fx.as_slice(), [Effect::Confirm(c)] if c.destructive), "{fx:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn hard_disk_is_read_only_while_a_machine_runs() {
        let mut a = app();
        let rom = ["../../web/rom/icon1_rom_rel2.11_combined.bin"].iter().find_map(|p| std::fs::read(p).ok());
        let Some(rom) = rom else { return }; // no ROM in this checkout
        let dir = std::env::temp_dir().join(format!("icon-gui-ro-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        a.net.set_rom(ICON, &rom).unwrap();
        a.roms = [Some((rom.clone(), "test".into())), Some((rom, "test".into()))];
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_NEW_64, paths: vec![dir.join("hd.img")] }));
        a.apply(AppAction::OpenFiles);
        assert!(a.enabled(&AppAction::FilesNewFolder).is_yes());
        a.apply(AppAction::Power(1));
        assert!(a.is_on(1));
        let why = a.enabled(&AppAction::FilesNewFolder).reason().unwrap_or_default().to_string();
        assert!(why.contains("every machine is off"), "{why}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn printouts_tray() {
        let dir = std::env::temp_dir().join(format!("icon-gui-print-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("printouts")).unwrap();
        std::fs::write(dir.join("printouts/1.prn"), b"Hello from the ICON\r\n\x0cPage two\r\n\x0c").unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        assert!(a.printer().is_none());
        a.apply(AppAction::OpenPrinter);
        let p = a.printer().unwrap();
        assert_eq!(p.printouts.len(), 1);
        assert_eq!(p.selected, Some(1));
        assert_eq!(p.printouts[0].pages, 2);
        let (w, h, px) = a.printout_page(1, 0, 400).unwrap();
        assert_eq!((w as usize) * (h as usize) * 4, px.len());
        a.apply(AppAction::PrintoutPage(1));
        assert_eq!(a.printer().unwrap().page, 1);
        assert!(!a.enabled(&AppAction::PrintoutPage(2)).is_yes());

        let pdf = dir.join("out.pdf");
        a.apply(AppAction::Answer(Answer::Picked { purpose: app_printer::PICK_PDF, paths: vec![pdf.clone()] }));
        assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));

        let mut look = a.printer().unwrap().look;
        look.clean = true;
        a.apply(AppAction::SetPrintLook(look));
        assert!(a.checked(crate::controller::ids::cmd::PRINT_CLEAN));
        // The printout keeps the look it was printed with until restyled.
        assert!(!a.printer().unwrap().printouts[0].look.clean);
        a.apply(AppAction::PrintoutRestyle);
        assert!(a.printer().unwrap().printouts[0].look.clean);
        assert!(dir.join("printouts/1.json").exists());

        a.apply(AppAction::PrintoutDelete);
        assert!(a.printer().unwrap().printouts.is_empty());
        assert!(!dir.join("printouts/1.prn").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn nvram_editor() {
        let mut a = app();
        assert!(a.nvram().is_none());
        a.apply(AppAction::OpenNvram(1));
        let v = a.nvram().unwrap();
        assert!(!v.own);
        assert_eq!(v.rows.iter().find(|r| r.name == "node").unwrap().value, "16");
        assert!(!a.enabled(&AppAction::NvramReset).is_yes());

        a.apply(AppAction::NvramSet { name: "node".into(), value: "21".into() });
        let v = a.nvram().unwrap();
        assert!(v.own);
        assert_eq!(a.node(1), 21);
        assert_eq!(a.machine_label(1), "ICON workstation 1");
        assert!(a.settings.nvram.contains_key(&1), "kept in the settings");

        // A loader toggles in and out of the boot order.
        let had = v.rows.iter().find(|r| r.name == "loaders").unwrap().has_loader("floppy");
        a.apply(AppAction::NvramToggleLoader("floppy".into()));
        assert_eq!(a.nvram().unwrap().rows.iter().find(|r| r.name == "loaders").unwrap().has_loader("floppy"), !had);

        // A refused change says why and changes nothing.
        a.apply(AppAction::NvramSet { name: "node".into(), value: "banana".into() });
        let v = a.nvram().unwrap();
        assert!(v.warn && v.note.starts_with("Not changed"), "{}", v.note);
        assert_eq!(a.node(1), 21);

        a.apply(AppAction::NvramReset);
        assert!(!a.nvram().unwrap().own);
        assert_eq!(a.node(1), 16);
    }

    #[test]
    fn typing_is_split_into_lines() {
        let mut a = app();
        let fx = a.apply(AppAction::TypeLines("ls\n".into()));
        assert!(matches!(fx.as_slice(), [Effect::Toast(_)]), "needs a running machine: {fx:?}");
        let Some(rom) = std::fs::read("../../web/rom/icon1_rom_rel2.11_combined.bin").ok() else { return };
        a.net.set_rom(LEXICON, &rom).unwrap();
        a.roms = [Some((rom.clone(), "test".into())), Some((rom, "test".into()))];
        a.apply(AppAction::Power(0));
        a.apply(AppAction::TypeLines("ls\n\n  \ndate\n".into()));
        assert_eq!(a.typing.job.as_ref().unwrap().pieces, ["ls\r", "date\r"]);
        a.apply(AppAction::Paste("one\ntwo".into()));
        assert_eq!(a.typing.job.as_ref().unwrap().pieces, ["one\r", "two"]);
        a.apply(AppAction::StopTyping);
        assert!(a.typing.job.is_none());
        // Full screen works now the machine is on, and power-off leaves it.
        a.apply(AppAction::SetFullScreen(true));
        assert!(a.full_screen());
        a.apply(AppAction::Power(0));
        assert!(!a.full_screen());
    }

    #[test]
    fn full_screen_needs_a_running_machine() {
        let mut a = app();
        a.apply(AppAction::SetFullScreen(true));
        assert!(!a.full_screen());
        assert!(a.enabled(&AppAction::SetFullScreen(false)).is_yes());
    }

    #[test]
    fn files_images_copy_tree_and_editor_formats() {
        let dir = std::env::temp_dir().join(format!("icon-gui-more-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_HD_NEW_64, paths: vec![dir.join("hd.img")] }));
        a.apply(AppAction::OpenFiles);
        // The root bitmap can't be deleted.
        a.apply(AppAction::FilesSelect(Some("bitmap".into())));
        if a.files().unwrap().selected_row().is_some() {
            assert!(!a.enabled(&AppAction::FilesDelete).is_yes());
        }

        // Make a folder with a text file in it.
        a.apply(AppAction::Answer(Answer::Text { purpose: app_files::ASK_FOLDER, text: Some("docs".into()) }));
        a.apply(AppAction::FilesOpen("docs".into()));
        std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
        a.apply(AppAction::Answer(Answer::Picked { purpose: app_files::PICK_IMPORT, paths: vec![dir.join("a.txt")] }));

        // The tree shows the open folder under the root.
        let tree = &a.files().unwrap().tree;
        assert_eq!(tree[0].path, "/");
        assert!(tree.iter().any(|t| t.path == "/docs" && t.current && t.depth == 1));
        a.apply(AppAction::FilesGo("/".into()));
        assert_eq!(a.files().unwrap().path, "/");
        a.apply(AppAction::FilesToggleFolder("/".into()));

        // Open a diskette image beside it, and copy the folder onto it.
        std::fs::write(dir.join("fd.img"), disks::blank_floppy_640k()).unwrap();
        a.apply(AppAction::Answer(Answer::Picked { purpose: app_files::PICK_IMAGE, paths: vec![dir.join("fd.img")] }));
        let v = a.files().unwrap();
        assert!(v.image && v.sources.iter().any(|s| s.starts_with("fd.img")), "{:?}", v.sources);
        let fd = v.source;
        a.apply(AppAction::FilesSource(0));
        a.apply(AppAction::FilesSelect(Some("docs".into())));
        a.apply(AppAction::FilesCopyStart);
        a.apply(AppAction::CopyDest(fd));
        assert!(a.files().unwrap().copy.as_ref().unwrap().dirs.contains(&"/".to_string()));
        let fx = a.apply(AppAction::CopyGo);
        assert!(matches!(fx.as_slice(), [Effect::Toast(_)]), "{fx:?}");
        assert!(a.files().unwrap().copy.is_none());
        // On the image file itself.
        let fd_bytes = std::fs::read(dir.join("fd.img")).unwrap();
        let mut img = fd_bytes.clone();
        let mut vol = icon_core::files::open(&mut img, 0).unwrap();
        assert!(vol.list("/docs").unwrap().iter().any(|e| e.name == "a.txt"));

        // The editor saves with the line ends chosen.
        a.apply(AppAction::FilesSource(fd));
        a.apply(AppAction::FilesOpen("docs".into()));
        a.apply(AppAction::FilesSelect(Some("a.txt".into())));
        a.apply(AppAction::FilesEdit);
        assert_eq!(a.editor().unwrap().newline, 0);
        a.apply(AppAction::EditorSetNewline(1));
        a.apply(AppAction::EditorSave("one\ntwo\n".into()));
        let mut img = std::fs::read(dir.join("fd.img")).unwrap();
        assert_eq!(icon_core::files::read_file(&mut img, 0, "/docs/a.txt", false).unwrap(), b"one\ntwo\n");
        // Unsaved changes are asked about.
        let fx = a.apply(AppAction::EditorRequestClose { dirty: true });
        assert!(matches!(fx.as_slice(), [Effect::Confirm(_)]));
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: app_files::CONFIRM_DISCARD, yes: true }));
        assert!(a.editor().is_none());

        a.apply(AppAction::FilesCloseImage);
        assert!(!a.files().unwrap().sources.iter().any(|s| s.starts_with("fd.img")));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rom_per_machine_kind() {
        let dir = std::env::temp_dir().join(format!("icon-gui-rom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        let rom_a = dir.join("a.bin");
        let rom_b = dir.join("b.bin");
        std::fs::write(&rom_a, vec![0xAAu8; 0x8000]).unwrap();
        std::fs::write(&rom_b, vec![0xBBu8; 0x8000]).unwrap();
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_ROM, paths: vec![rom_a.clone()] }));
        assert_eq!(a.rom_label(), "a.bin");
        assert!(!a.enabled(&AppAction::UseSameRom).is_yes());
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_ROM_WS, paths: vec![rom_b] }));
        assert_eq!(a.rom_label(), "fileserver a.bin · workstations b.bin");
        assert!(a.enabled(&AppAction::UseSameRom).is_yes());
        // Not a ROM: refused, and the old one stays.
        std::fs::write(dir.join("bad.bin"), b"short").unwrap();
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_ROM_FS, paths: vec![dir.join("bad.bin")] }));
        assert_eq!(a.rom_label(), "fileserver a.bin · workstations b.bin");
        a.apply(AppAction::UseSameRom);
        assert_eq!(a.rom_label(), "a.bin");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn window_view_models() {
        let mut a = app();
        let tb = a.toolbar();
        assert_eq!(tb.leading[0].id, crate::controller::ids::cmd::POWER);
        assert!(tb.leading.iter().any(|t| t.id == crate::controller::ids::toolbar::KEYS && t.menu.len() > 4));
        let m = a.machines();
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].subtitle, "node 16");
        let s = a.summary();
        assert_eq!(s.title, "LEXICON fileserver");
        assert!(s.rows.iter().any(|r| r.label == "Hard disk"));
        a.apply(AppAction::Select(1));
        assert!(!a.summary().rows.iter().any(|r| r.label == "Hard disk"));
        let bar = a.status_bar();
        assert!(bar.state.starts_with("Off"));
        assert!(bar.lights.iter().all(|l| !l.enabled), "greyed out while off");
        // Every light that does something maps to an action.
        assert_eq!(a.action_for(crate::controller::ids::light::PRINTER), Some(AppAction::OpenPrinter));
        assert_eq!(a.action_for(crate::controller::ids::light::DISKETTE), Some(AppAction::InsertFloppy));
    }

    #[test]
    fn properties_and_menus() {
        use crate::controller::ids::cmd;
        let mut a = app();
        assert_eq!(a.action_for(crate::controller::ids::cmd::PROPERTIES), Some(AppAction::OpenProperties(0)));
        let fx = a.apply(AppAction::OpenProperties(0));
        assert!(fx.is_empty(), "{fx:?}");
        let p = a.properties().expect("open");
        let ids: Vec<&str> = p.sections.iter().map(|s| s.id).collect();
        assert_eq!(ids, ["general", "display", "rom", "storage", "printer", "sharing"]);
        a.apply(AppAction::PropertiesSection(2));
        assert_eq!(a.properties().unwrap().selected, 2);
        // NVRAM is its own window, beside Properties.
        a.apply(AppAction::OpenNvram(0));
        let a2 = a.value_action("nvram.field.node", ControlValue::Text("7".into())).unwrap();
        a.apply(a2);
        assert_eq!(a.node(0), 7);
        assert!(a.properties().is_some());
        // The display's options: the page, its tick boxes and the toolbar's menu.
        a.apply(a.action_for(cmd::DISPLAY).unwrap());
        assert_eq!(a.properties().unwrap().sections[a.properties().unwrap().selected].id, "display");
        for (id, on) in [(cmd::REAL_MONITOR, false), (cmd::CORRECTED_COLOURS, true)] {
            assert_eq!(a.checked(id), on);
            let act = a.value_action(id, ControlValue::Bool(!on)).unwrap();
            a.apply(act);
            assert_eq!(a.checked(id), !on);
            let menu = a.toolbar_menu(crate::controller::ids::toolbar::DISPLAY).unwrap();
            assert_eq!(menu.sections[0].iter().find(|e| e.id == id).unwrap().checked, !on);
            assert!(a.screen_menu().sections.iter().flatten().any(|e| e.id == id && e.checked != on));
        }
        // Workstations have no storage or printer pages.
        a.apply(AppAction::OpenProperties(1));
        assert!(!a.properties().unwrap().sections.iter().any(|s| s.id == "storage"));
        a.apply(AppAction::CloseProperties);
        assert!(a.properties().is_none());
        // Menus.
        let m = a.machine_menu(0);
        assert_eq!(m.sections[0][0].label, "Power On");
        assert!(!m.sections[0][1].enabled.is_yes(), "capture needs a running machine");
        let last = m.sections.last().unwrap();
        assert_eq!(a.action_for(&last[0].id), Some(AppAction::OpenNvram(0)));
        assert_eq!(a.action_for(&last[1].id), Some(AppAction::OpenProperties(0)));
        assert_eq!(a.action_for(&on_machine(1, crate::controller::ids::cmd::CAPTURE)), Some(AppAction::ForMachine(1, "cmd.capture".into())));
        assert_eq!(a.screen_menu().submenus[0].1.len(), crate::controller::keys::STRIP.len());
    }

    #[test]
    fn the_disks_full_paths_are_shown_and_lead_to_the_files() {
        use crate::controller::ids::cmd;
        let dir = temp_dir("paths");
        let mut a = app();
        assert!(!a.enabled(&AppAction::ShowHardDisk).is_yes());
        assert!(!a.summary().rows.iter().any(|r| r.label == "Location"));
        let hd = dir.join("a-disk.img");
        std::fs::write(&hd, disks::blank_hard_disk_10mb()).unwrap();
        a.hard_disk = Some(DiskFile::read(&hd).unwrap());
        let full = hd.display().to_string();
        let row = a.summary().rows.into_iter().find(|r| r.label == "Location").unwrap();
        assert_eq!((row.value.as_str(), row.action.unwrap().1.as_str()), (full.as_str(), cmd::SHOW_HARD_DISK));
        a.apply(AppAction::OpenProperties(0));
        let storage = a.properties().unwrap().sections.into_iter().find(|s| s.id == "storage").unwrap();
        assert!(storage.fields.iter().any(|f| matches!(&f.kind, crate::controller::properties::FieldKind::Path { value, .. } if *value == full)));
        assert!(a.status_bar().lights[0].tooltip.contains(&full));
        assert_eq!(a.apply(AppAction::ShowHardDisk), vec![Effect::Reveal(hd)]);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The bundled ROM's self-test is enough of a picture to capture.
    #[test]
    fn screenshots_and_recordings_of_a_running_machine() {
        use crate::controller::ids::{cmd, light};
        let dir = temp_dir("media");
        let (mut a, _) = AppController::with_settings_file(dir.join("data/settings.json"));
        a.media.screenshots = dir.join("pics");
        a.media.recordings = dir.join("films");
        // Off: nothing to capture, and the reason is said.
        for id in [cmd::COPY_SCREENSHOT, cmd::SAVE_SCREENSHOT, cmd::RECORD, cmd::SHOW_RECORDING] {
            assert!(!a.state(id).0.is_yes(), "{id}");
        }
        assert_eq!((a.menu_label(cmd::POWER), a.menu_label(cmd::RECORD)), (Some("Power On"), Some("Start Recording")));
        // An ICON2 boots the ROM built into icon-core, so this needs no file.
        a.apply(AppAction::AddIcon2Workstation);
        let slot = a.slots() - 1;
        a.apply(AppAction::Select(slot));
        a.apply(AppAction::Power(slot));
        assert!(a.is_on(slot));
        assert_eq!(a.menu_label(cmd::POWER), Some("Power Off"));
        for _ in 0..30 {
            a.tick_frame();
        }
        let fx = a.apply(AppAction::CopyScreenshot);
        assert!(matches!(&fx[..], [Effect::CopyImage(s)] if (s.width, s.height) == (1280, 1008)), "{fx:?}");
        a.apply(AppAction::SetScreenshotStamp(false));
        assert_eq!((a.picture().width, a.picture().height, a.picture().smooth), (640, 240, false));
        a.apply(AppAction::SetRealMonitor(true));
        assert!(a.checked(cmd::CORRECTED_COLOURS), "on from the start");
        a.apply(AppAction::SetCorrectedColours(false));
        let p = a.picture();
        assert_eq!((p.width, p.height, p.rgba.len(), p.smooth), (1280, 960, 1280 * 960 * 4, true));
        let fx = a.apply(AppAction::CopyScreenshot);
        assert!(matches!(&fx[..], [Effect::CopyImage(s)] if s.rgb[..3] == p.rgba[..3] && (s.width, s.height) == (1280, 960)), "{fx:?}");
        a.apply(AppAction::SaveScreenshot);
        a.apply(AppAction::SaveScreenshot);
        let pics: Vec<_> = std::fs::read_dir(dir.join("pics")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(pics.len(), 2, "{pics:?}");
        assert!(pics.iter().all(|p| p.starts_with("ICON2 workstation") && p.ends_with(".png")), "{pics:?}");

        let fx = a.apply(AppAction::ToggleRecording);
        if a.recording().is_none() {
            assert!(matches!(&fx[..], [Effect::Alert { message, .. }] if message.contains("ffmpeg")), "{fx:?}");
            std::fs::remove_dir_all(&dir).ok();
            return; // Linux or Windows without ffmpeg
        }
        for _ in 0..90 {
            a.tick_frame();
        }
        assert_eq!(a.menu_label(cmd::RECORD), Some("Stop Recording"));
        assert!(a.status_bar().state.starts_with("● Recording 0:01 · "));
        assert_eq!(a.status_bar().lights[0].id, light::RECORDING);
        // It stays with its machine, and ends when that is switched off.
        a.apply(AppAction::Select(0));
        assert!(a.recording_text().unwrap().contains("ICON2 workstation"));
        assert!(a.state(cmd::RECORD).0.is_yes(), "it can be stopped from here");
        a.apply(AppAction::Power(slot));
        assert_eq!(a.recording(), None);
        let mut fx = Vec::new();
        a.finish_recordings(true, &mut fx);
        assert!(matches!(&fx[..], [Effect::Toast(t)] if t.starts_with("Saved ICON2 workstation")), "{fx:?}");
        let fx = a.apply(AppAction::ShowRecording);
        assert!(matches!(&fx[..], [Effect::Reveal(p)] if p.starts_with(dir.join("films")) && std::fs::metadata(p).unwrap().len() > 1000), "{fx:?}");
        // The preference is kept.
        drop(a);
        let (a, _) = AppController::with_settings_file(dir.join("data/settings.json"));
        assert!(!a.checked(cmd::SCREENSHOT_STAMP));
        assert!(a.checked(cmd::REAL_MONITOR));
        assert!(!a.checked(cmd::CORRECTED_COLOURS));
        std::fs::remove_dir_all(&dir).ok();
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("icon-gui-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn old_settings_json_becomes_the_first_network() {
        let dir = temp_dir("migrate");
        std::fs::write(
            dir.join("settings.json"),
            r#"{"rom": null, "ram_kb": 1024, "workstations": 3, "sound": false, "hard_disk": "/disks/hd.img", "floppy": null, "nvram": {"2": "aabb"}, "printer_online": false}"#,
        )
        .unwrap();
        let (a, fx) = AppController::with_settings_file(dir.join("x"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Toast(t) if t.starts_with("Read the settings of an earlier version"))), "{fx:?}");
        assert_eq!(a.network_name(), "Default network");
        assert_eq!(a.slots(), 4);
        assert_eq!(a.ram_kb(), 1024);
        assert!(!a.sound(), "an app preference, moved to gui.json");
        assert_eq!(a.settings.hard_disk.as_deref(), Some(std::path::Path::new("/disks/hd.img")));
        assert!(dir.join("settings.json").exists(), "the old file is left alone");
        let text = std::fs::read_to_string(dir.join("networks/default-network.toml")).unwrap();
        assert!(text.contains("[[workstation]]") && !text.contains("sound"), "{text}");
    }

    #[test]
    fn a_newer_network_file_keeps_its_settings_when_the_app_saves_it() {
        let dir = temp_dir("newer");
        std::fs::create_dir_all(dir.join("networks")).unwrap();
        std::fs::write(
            dir.join("networks/lab.toml"),
            "format = 9\nfuture_flag = true\n[network]\nname = \"Lab\"\nram_kb = 512\nbridge = \"en0\"\n[fileserver]\nkind = \"lexicon\"\ntape = \"/t.tap\"\n[[workstation]]\nkind = \"icon\"\nglow = 2\n",
        )
        .unwrap();
        let (mut a, fx) = AppController::with_settings_file(dir.join("x"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Toast(t) if t.contains("newer version"))), "{fx:?}");
        assert_eq!(a.network_name(), "Lab");
        a.apply(AppAction::SetRamKb(1024));
        let back = icon_core::config::NetworkConfig::load(&dir.join("networks/lab.toml")).unwrap().unwrap().config;
        assert_eq!(back.network.ram_kb, 1024);
        assert_eq!(back.format, 9);
        assert_eq!(back.unknown_keys(), ["future_flag", "network.bridge", "fileserver.tape", "workstation[1].glow"]);
    }

    #[test]
    fn networks_wizard_switch_rename_delete() {
        let dir = temp_dir("networks");
        let (mut a, _) = AppController::with_settings_file(dir.join("x"));
        a.apply(AppAction::CancelNewNetwork); // past the first launch
        assert_eq!(a.networks().len(), 1);
        let first = a.network_id.clone();

        a.apply(AppAction::OpenNewNetwork);
        let v = a.new_network().unwrap();
        assert!(v.fields.iter().any(|f| f.id == ids::newnet::WORKSTATIONS));
        // Three workstations, no disk, named.
        let set = a.value_action(ids::newnet::WORKSTATIONS, ControlValue::Index(2)).unwrap();
        a.apply(set);
        let set = a.value_action(ids::newnet::DISK, ControlValue::Index(3)).unwrap();
        a.apply(set);
        let set = a.value_action(ids::newnet::NAME, ControlValue::Text("Lab 3".into())).unwrap();
        a.apply(set);
        assert!(a.enabled(&AppAction::CreateNetwork).is_yes());
        a.apply(AppAction::CreateNetwork);
        assert_eq!(a.network_name(), "Lab 3");
        assert_eq!(a.slots(), 4);
        assert_eq!(a.networks().len(), 2);
        assert!(a.new_network().is_none());

        // An existing disk must be chosen before Create.
        a.apply(AppAction::OpenNewNetwork);
        let set = a.value_action(ids::newnet::DISK, ControlValue::Index(2)).unwrap();
        a.apply(set);
        assert!(!a.enabled(&AppAction::CreateNetwork).is_yes());
        a.apply(AppAction::CloseNewNetwork);

        // The sidebar: both networks, each with its own machines; one folds away.
        use super::app_networks::LibraryItem;
        let lib = a.library();
        let heads: Vec<&str> = lib.iter().filter_map(|i| if let LibraryItem::Network { row, .. } = i { Some(row.name.as_str()) } else { None }).collect();
        assert_eq!(heads, ["Default network", "Lab 3"]);
        assert_eq!(lib.iter().filter(|i| matches!(i, LibraryItem::Machine { .. })).count(), 2 + 4, "each network's fileserver and workstations");
        let lab = a.network_id.clone();
        a.apply(AppAction::ToggleNetwork(first.clone()));
        assert_eq!(a.library().iter().filter(|i| matches!(i, LibraryItem::Machine { .. })).count(), 4);
        a.apply(AppAction::ToggleNetwork(first.clone()));
        // A machine of the other network: opens it, selects the machine.
        a.apply(AppAction::OpenNetworkMachine(first.clone(), 1));
        assert_eq!(a.network_id, first);
        assert_eq!(a.selected(), 1);
        a.apply(AppAction::OpenNetwork(lab.clone()));

        // Back to the first, rename the other, delete it.
        a.apply(AppAction::OpenNetwork(first.clone()));
        assert_eq!(a.network_id, first);
        assert_eq!(a.slots(), 2);
        a.apply(AppAction::RenameNetwork(lab.clone()));
        a.apply(AppAction::Answer(Answer::Text { purpose: "network-rename", text: Some("Lab Three".into()) }));
        assert!(a.networks().iter().any(|n| n.name == "Lab Three"));
        a.apply(AppAction::DeleteNetwork(lab));
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: "network-delete", yes: true }));
        assert_eq!(a.networks().len(), 1);

        // The open network, from File > Delete This Network: the last one
        // gives way to a new, empty Default network.
        a.apply(AppAction::RenameNetwork(first.clone()));
        a.apply(AppAction::Answer(Answer::Text { purpose: "network-rename", text: Some("Old lab".into()) }));
        let del = a.action_for(ids::cmd::DELETE_NETWORK).unwrap();
        assert_eq!(del, AppAction::DeleteNetwork(first.clone()));
        assert!(a.enabled(&del).is_yes(), "every machine is off");
        a.apply(del);
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: "network-delete", yes: true }));
        let names: Vec<String> = a.networks().into_iter().map(|n| n.name).collect();
        assert_eq!(names, ["Default network"]);
        assert_eq!(a.network_name(), "Default network");
    }

    #[test]
    fn reset_settings_starts_again_with_one_default_network() {
        let dir = temp_dir("reset");
        std::fs::write(dir.join("settings.json"), br#"{"workstations": 3}"#).unwrap();
        std::fs::create_dir_all(dir.join("printouts")).unwrap();
        std::fs::write(dir.join("printouts/keep.txt"), b"x").unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("x"));
        assert_eq!(a.slots(), 4, "the old settings.json became the first network");
        a.apply(AppAction::OpenNewNetwork);
        a.apply(AppAction::CloseNewNetwork);
        a.apply(AppAction::RenameNetwork(a.network_id.clone()));
        a.apply(AppAction::Answer(Answer::Text { purpose: "network-rename", text: Some("Mine".into()) }));
        assert!(a.enabled(&AppAction::ResetSettings).is_yes());
        a.apply(AppAction::ResetSettings);
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: "reset-settings", yes: false }));
        assert_eq!(a.network_name(), "Mine", "No changes nothing");
        a.apply(a.action_for(ids::cmd::RESET_SETTINGS).unwrap());
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: "reset-settings", yes: true }));
        let names: Vec<String> = a.networks().into_iter().map(|n| n.name).collect();
        assert_eq!(names, ["Default network"]);
        assert_eq!(a.slots(), 2, "a new network: the fileserver and one workstation");
        assert!(!dir.join("settings.json").exists(), "else it would come back as the first network");
        assert!(dir.join("printouts/keep.txt").exists(), "printouts stay");
    }

    #[test]
    fn a_solo_network_is_one_machine_on_its_own() {
        let dir = temp_dir("solo");
        let (mut a, _) = AppController::with_settings_file(dir.join("x"));
        a.apply(AppAction::OpenNewNetwork);
        let set = a.value_action(ids::newnet::KIND, ControlValue::Index(1)).unwrap();
        a.apply(set);
        assert!(!a.new_network().unwrap().fields.iter().any(|f| f.id == ids::newnet::WORKSTATIONS), "no workstations to ask about");
        let set = a.value_action(ids::newnet::DISK, ControlValue::Index(2)).unwrap();
        a.apply(set);
        let disk = std::env::var_os("ICON_TEST_DISK").map(PathBuf::from);
        let copy = dir.join("solo.img");
        let fx = if let Some(d) = &disk {
            std::fs::copy(d, &copy).unwrap();
            a.apply(AppAction::Answer(Answer::Picked { purpose: "newnet-existing-disk", paths: vec![copy.clone()] }));
            a.apply(AppAction::CreateNetwork)
        } else {
            let set = a.value_action(ids::newnet::DISK, ControlValue::Index(3)).unwrap();
            a.apply(set);
            a.apply(AppAction::CreateNetwork)
        };
        assert_eq!(a.slots(), 1);
        assert_eq!(a.machine_label(0), "Solo ICON");
        assert!(!a.enabled(&AppAction::AddWorkstation).is_yes());
        let text = std::fs::read_to_string(dir.join(format!("networks/{}.toml", a.network_id))).unwrap();
        assert!(text.contains("solo = true") && !text.contains("[[workstation]]"), "{text}");
        if disk.is_some() {
            // The wizard set the disk up: the kernel patched, the original kept.
            assert!(fx.iter().any(|e| matches!(e, Effect::Alert { title, .. } if title == "The disk is set up for solo use")), "{fx:?}");
            let mut img = icon_core::devices::wd1002::Disk::hard_auto(std::fs::read(&copy).unwrap()).data;
            let off = icon_core::files::select(&img, 0).unwrap();
            assert!(icon_core::solo::is_patched(&icon_core::files::read_file(&mut img, off, "/boot/hd_boot", false).unwrap()));
            assert!(icon_core::files::read_file(&mut img, off, "/boot/hd_boot.orig", false).is_ok());
        }
        drop(a);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Make a solo network on a copy of `ICON_TEST_DISK` through the wizard
    /// (which sets the disk up), with the original kernel put back when
    /// `unpatch` (the README's undo), boot it with `ram` KB, log in as root
    /// and start House's editor; the screen after 15 seconds. `None` without
    /// a disk or a ROM.
    /// The disk copy (68 MB) is deleted before it returns.
    fn boot_and_edit(tag: &str, ram: u32, unpatch: bool) -> Option<String> {
        boot_and_run(tag, ram, unpatch, &["/util/edit\r"], 15, None)
    }

    /// [`boot_and_edit`] with other commands: each typed in turn, `seconds`
    /// apart; `None` also when the disk has no `need` file.
    fn boot_and_run(tag: &str, ram: u32, unpatch: bool, cmds: &[&str], seconds: u32, need: Option<&str>) -> Option<String> {
        let disk = std::env::var_os("ICON_TEST_DISK").map(PathBuf::from)?;
        let rom_path = std::env::var_os("ICON_TEST_ROM").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("../../web/rom/icon1_rom_rel2.11_combined.bin"));
        let Ok(rom) = std::fs::read(&rom_path) else {
            eprintln!("no ROM at {}: set ICON_TEST_ROM", rom_path.display());
            return None;
        };
        let dir = temp_dir(tag);
        let (mut a, _) = AppController::with_settings_file(dir.join("x"));
        a.apply(AppAction::OpenNewNetwork);
        for (id, v) in [(ids::newnet::KIND, 1), (ids::newnet::DISK, 2), (ids::newnet::RAM, (ram == 1024) as usize)] {
            let set = a.value_action(id, ControlValue::Index(v)).unwrap();
            a.apply(set);
        }
        let copy = dir.join("disk.img");
        std::fs::copy(&disk, &copy).unwrap();
        if let Some(need) = need {
            let mut img = icon_core::devices::wd1002::Disk::hard_auto(std::fs::read(&copy).unwrap()).data;
            let off = icon_core::files::select(&img, 0).unwrap();
            if icon_core::files::read_file(&mut img, off, need, false).is_err() {
                eprintln!("{tag}: the test disk has no {need}");
                let _ = std::fs::remove_dir_all(&dir);
                return None;
            }
        }
        a.apply(AppAction::Answer(Answer::Picked { purpose: "newnet-existing-disk", paths: vec![copy] }));
        let fx = a.apply(AppAction::CreateNetwork);
        assert!(fx.iter().any(|e| matches!(e, Effect::Alert { title, .. } if title == "The disk is set up for solo use")), "the disk was not set up: {fx:?}");
        if unpatch {
            let d = a.hard_disk.as_mut().unwrap();
            let mut img = icon_core::devices::wd1002::Disk::hard_auto(d.data.clone()).data;
            let off = icon_core::files::select(&img, 0).unwrap();
            let orig = icon_core::files::read_file(&mut img, off, "/boot/hd_boot.orig", false).unwrap();
            assert!(!icon_core::solo::is_patched(&orig));
            icon_core::files::write_file(&mut img, off, "/boot/hd_boot", &orig, false, true, 0).unwrap();
            d.write(img).unwrap();
        }
        a.net.set_rom(LEXICON, &rom).unwrap();
        a.roms = [Some((rom.clone(), "Rel 2.11".into())), Some((rom, "Rel 2.11".into()))];
        a.apply(AppAction::Power(0));
        assert!(a.is_on(0));
        // Run the machine until the screen shows `want` (60 frames a second).
        let wait = |a: &mut AppController, want: &dyn Fn(&str) -> bool, what: &str, seconds: u32| {
            for _ in 0..seconds * 60 {
                a.tick();
                if want(&a.net.screen_text(0)) {
                    return;
                }
            }
            panic!("no {what} after {seconds} s; the screen:\n{}", a.net.screen_text(0));
        };
        let prompt = |s: &str| s.lines().rfind(|l| !l.trim().is_empty()).is_some_and(|l| l.trim_end().ends_with('$'));
        wait(&mut a, &|s| s.lines().any(|l| l.trim_start().starts_with("Login:")), "Login:", 240);
        a.apply(AppAction::TypeText("root\r".into()));
        wait(&mut a, &|s| s.contains("Password:") || prompt(s), "Password: or a prompt", 60);
        if a.net.screen_text(0).contains("Password:") {
            a.apply(AppAction::TypeText("superuser\r".into()));
            wait(&mut a, &prompt, "a prompt", 60);
        }
        for cmd in cmds {
            a.apply(AppAction::TypeText(cmd.to_string()));
            for _ in 0..seconds * 60 {
                a.tick();
            }
        }
        // ICON_TEST_SHOT=DIR: the screen as it is, to look at.
        if let Some(dir) = std::env::var_os("ICON_TEST_SHOT") {
            std::fs::write(PathBuf::from(dir).join(format!("{tag}.ppm")), crate::controller::script::ppm(&a.screen(0), SCREEN_W, SCREEN_H)).unwrap();
        }
        let screen = a.net.screen_text(0);
        drop(a);
        let _ = std::fs::remove_dir_all(&dir);
        Some(screen)
    }

    /// With a real 4.10.05 disk (`ICON_TEST_DISK`; a copy is used) and the
    /// Rel 2.11 ROM (`ICON_TEST_ROM`, or the web page's copy): the wizard's
    /// solo network patches `/boot/hd_boot` and installs the solo
    /// `sys.init`; with the 1 MB card the solo ICON boots to `Login:` and
    /// House's editor starts (its screen is graphics: no shell prompt left
    /// on it, no error).
    #[test]
    fn a_solo_disk_boots_and_runs_the_editor() {
        let Some(screen) = boot_and_edit("solo-boot", 1024, false) else { return };
        assert!(!screen.contains("SHARED LIBRARY NOT MOUNTED") && !screen.contains("No memory"), "the editor did not start:\n{screen}");
        assert!(!screen.contains("/util/edit"), "the shell is still on the screen:\n{screen}");
    }

    /// The same, with the fileserver's original kernel put back: the editor
    /// stops with SHARED LIBRARY NOT MOUNTED. What the kernel patch is for.
    #[test]
    fn an_unpatched_fileserver_cannot_run_the_editor() {
        let Some(screen) = boot_and_edit("unpatched-boot", 1024, true) else { return };
        assert!(screen.contains("SHARED LIBRARY NOT MOUNTED"), "expected the unpatched kernel's error:\n{screen}");
    }

    /// With 512 KB a solo ICON boots, but the workstation tasks it also runs
    /// leave too little memory for House's editor: QNX says so.
    #[test]
    fn a_solo_icon_with_512_kb_runs_out_of_memory_for_the_editor() {
        let Some(screen) = boot_and_edit("solo-512", 512, false) else { return };
        assert!(screen.contains("No memory"), "{screen}");
    }

    /// With QDOS installed on the test disk: MS-DOS on a solo ICON prints to
    /// its screen, through the int 10h the wizard's kernel patch adds (the
    /// fileserver's own console driver has none, and DOS showed nothing).
    #[test]
    fn qdos_shows_ms_dos_on_a_solo_icon() {
        let cmds = ["qdos a=[1]/dos/MSDOS.pf,r\r", "ver\r"];
        let Some(screen) = boot_and_run("solo-qdos", 1024, false, &cmds, 40, Some("/cmds/qdos")) else { return };
        assert!(screen.contains("MS-DOS Version 3.20") && screen.contains("A:\\>"), "no DOS output:\n{screen}");
    }

    #[test]
    fn the_first_capture_explains_how_to_get_out() {
        let mut a = app();
        let Some(rom) = std::fs::read("../../web/rom/icon1_rom_rel2.11_combined.bin").ok() else { return };
        a.net.set_rom(LEXICON, &rom).unwrap();
        a.roms = [Some((rom.clone(), "test".into())), Some((rom, "test".into()))];
        a.apply(AppAction::Power(0));
        let fx = a.apply(AppAction::Capture);
        assert!(matches!(fx.as_slice(), [Effect::Confirm(_)]), "{fx:?}");
        assert!(a.captured().is_none() && a.capture_hint().is_none());
        let fx = a.apply(AppAction::Answer(Answer::Confirmed { purpose: CONFIRM_CAPTURE, yes: true }));
        assert!(fx.contains(&Effect::CaptureMouse(true)), "{fx:?}");
        assert!(a.capture_hint().unwrap().1.contains("exits"));
        a.hint_from = Instant::now() - HINT_TIME;
        assert!(a.capture_hint().is_none(), "it goes after a few seconds");
        assert!(a.status_bar().exit_keys.starts_with("Exclusive mode"));
        // Holding only a modifier sends no repeat ticks (they would repeat the last letter).
        a.apply(AppAction::KeyDown(Key::ShiftLeft));
        a.net.run_frame();
        let before = a.net.keys_pending(0);
        a.last_repeat = Instant::now() - REPEAT_EVERY;
        a.tick();
        assert_eq!(a.net.keys_pending(0), before, "no tick for SHIFT alone");
        a.apply(AppAction::KeyUp(Key::ShiftLeft));
        // Next time it captures straight away.
        a.apply(AppAction::Release);
        let fx = a.apply(AppAction::Capture);
        assert!(fx.contains(&Effect::CaptureMouse(true)));
    }

    #[test]
    fn power_without_rom_asks_for_one() {
        let mut a = app();
        a.roms = [None, None];
        let fx = a.apply(AppAction::Power(0));
        assert!(matches!(fx.as_slice(), [Effect::Alert { .. }]));
        assert!(!a.is_on(0));
    }
}

#[cfg(test)]
mod nvram_groups {
    #[test]
    fn every_field_is_in_one_group() {
        use crate::controller::nvram::{FIELDS, GROUPS};
        for f in FIELDS {
            assert_eq!(GROUPS.iter().filter(|(_, names)| names.contains(&f.name)).count(), 1, "{}", f.name);
        }
    }
}
