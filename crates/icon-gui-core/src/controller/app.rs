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

use icon_core::network::{self, Network, FILESERVER, ICON, LEXICON};

use super::keys::{self, Key, Mapping};
use super::{Answer, Controller, Effect, Enabled, PickSpec, Severity};
use crate::model::disks::{self, DiskFile};
use crate::model::paths;
use crate::model::settings::{self, Settings, MAX_WORKSTATIONS};

/// Every user intent the main window can send.
#[derive(Debug, Clone, PartialEq)]
pub enum AppAction {
    /// Show this machine and give it the keyboard.
    Select(usize),
    /// Switch a machine on, or off.
    Power(usize),
    AddWorkstation,
    RemoveWorkstation,
    OpenHardDisk,
    /// Create a hard disk image file: blank 10 MB, or factory-formatted 64 MB.
    NewHardDisk { mb64: bool },
    SaveHardDiskCopy,
    DetachHardDisk,
    InsertFloppy,
    NewFloppy,
    SaveFloppyCopy,
    EjectFloppy,
    ChooseRom,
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
    Answer(Answer),
    /// Quit: write the disks back first.
    RequestQuit,
}

/// Front-panel lights, as `Network::lights` packs them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Lights {
    pub trouble: bool,
    pub hard_disk: bool,
    pub floppy: bool,
    pub network_ready: bool,
}

const PICK_HD_OPEN: &str = "hd-open";
const PICK_HD_NEW_10: &str = "hd-new-10";
const PICK_HD_NEW_64: &str = "hd-new-64";
const PICK_HD_COPY: &str = "hd-copy";
const PICK_FD_INSERT: &str = "fd-insert";
const PICK_FD_NEW: &str = "fd-new";
const PICK_FD_COPY: &str = "fd-copy";
const PICK_ROM: &str = "rom";

/// How often changed disks are written back while machines run.
const SYNC_EVERY: Duration = Duration::from_secs(5);
/// The keyboard's repeat tick for held keys.
const REPEAT_EVERY: Duration = Duration::from_millis(50);

/// Known boot ROM dumps, by SHA-1 of the 32 KB interleaved image.
const KNOWN_ROMS: &[(&str, &str)] = &[
    ("5d7f7b173f599edf1f0e8655852c3adafa61fd89", "stock 5053 ISS 2"),
    ("3750cf6f203fe1a167b853e36d30114701b039eb", "Rel 2.11"),
];

pub struct AppController {
    net: Network,
    settings: Settings,
    settings_path: PathBuf,
    selected: usize,
    /// The fileserver's hard disk; attached at its power-on.
    hard_disk: Option<DiskFile>,
    floppy: Option<DiskFile>,
    /// The boot ROM in use and what to call it.
    rom: Option<(Vec<u8>, String)>,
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
    #[cfg(feature = "audio")]
    audio: Option<crate::model::audio::Output>,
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
    /// The controller with the saved settings (`Settings::file()`).
    pub fn new() -> (Self, Vec<Effect>) {
        Self::with_settings_file(Settings::file())
    }

    /// The controller with settings kept in `path` (tests use a temporary file).
    pub fn with_settings_file(path: PathBuf) -> (Self, Vec<Effect>) {
        let settings = Settings::load_from(&path);
        let mut net = Network::new();
        while net.slots() < settings.workstations + 1 {
            net.add_node(ICON).expect("ICON nodes are emulated");
        }
        net.set_ram_kb(settings.ram_kb);
        for (slot, hex) in &settings.nvram {
            if let Some(b) = settings::from_hex(hex) {
                let _ = net.set_nvram(*slot, &b);
            }
        }
        let slots = net.slots();
        let mut app = Self {
            net,
            settings,
            settings_path: path,
            selected: FILESERVER,
            hard_disk: None,
            floppy: None,
            rom: None,
            host_held: HashMap::new(),
            held: HashMap::new(),
            locks: vec![HashSet::new(); slots],
            captured: None,
            mouse_acc: (0.0, 0.0),
            last_repeat: Instant::now(),
            last_sync: Instant::now(),
            sync_error_shown: false,
            #[cfg(feature = "audio")]
            audio: None,
        };
        let mut fx = Vec::new();
        app.load_rom(&mut fx);
        if let Some(p) = app.settings.hard_disk.clone() {
            match DiskFile::read(&p) {
                Ok(d) => app.hard_disk = Some(d),
                Err(e) => fx.push(alert("The hard disk image could not be opened", e)),
            }
        }
        if let Some(p) = app.settings.floppy.clone() {
            match DiskFile::read(&p) {
                Ok(d) => app.floppy = Some(d),
                Err(_) => app.settings.floppy = None,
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
        match self.net.kind(slot).as_str() {
            LEXICON => "LEXICON fileserver".into(),
            ICON => format!("ICON workstation {slot}"),
            k => format!("{k} {slot}"),
        }
    }

    /// The machine's ICONET node number: 1 for the fileserver, 15 + slot
    /// for a workstation (the built-in NVRAM presets).
    pub fn node(&self, slot: usize) -> usize {
        if slot == FILESERVER {
            1
        } else {
            15 + slot
        }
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

    pub fn lights(&self, slot: usize) -> Lights {
        let l = self.net.lights(slot);
        Lights { trouble: l & 1 != 0, hard_disk: l & 2 != 0, floppy: l & 4 != 0, network_ready: l & 8 != 0 }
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

    pub fn floppy(&self) -> Option<String> {
        self.floppy.as_ref().map(DiskFile::name)
    }

    /// The boot ROM in use, e.g. "Rel 2.11 (bundled)".
    pub fn rom_label(&self) -> String {
        self.rom.as_ref().map(|(_, n)| n.clone()).unwrap_or_else(|| "no boot ROM".into())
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
            AppAction::Power(slot) => Enabled::when(*slot < self.slots(), || "No such machine".into()),
            AppAction::Capture => Enabled::when(self.is_on(self.selected) && self.captured.is_none(), || "Power the machine on first".into()),
            AppAction::Release => Enabled::when(self.captured.is_some(), || "Nothing is captured".into()),
            AppAction::AddWorkstation => Enabled::when(self.slots() <= MAX_WORKSTATIONS, || format!("At most {MAX_WORKSTATIONS} workstations")),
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
            AppAction::SaveHardDiskCopy => Enabled::when(self.hard_disk.is_some(), || "No hard disk".into()),
            AppAction::SaveFloppyCopy | AppAction::EjectFloppy => Enabled::when(self.floppy.is_some(), || "No diskette".into()),
            AppAction::UseBundledRom => Enabled::when(paths::bundled_rom().is_some(), || "This build has no boot ROM of its own".into()),
            AppAction::SetRamKb(_) => Enabled::when((1..self.slots()).chain([FILESERVER]).all(|s| !self.is_on(s)), || "Power every machine off first".into()),
            AppAction::Select(_)
            | AppAction::InsertFloppy
            | AppAction::NewFloppy
            | AppAction::ChooseRom
            | AppAction::SetSound(_)
            | AppAction::KeyDown(_)
            | AppAction::KeyUp(_)
            | AppAction::StripKey { .. }
            | AppAction::MouseMoved { .. }
            | AppAction::MouseButton { .. }
            | AppAction::FocusLost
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
        Some(match id {
            cmd::POWER => AppAction::Power(self.selected),
            cmd::ADD_WORKSTATION => AppAction::AddWorkstation,
            cmd::REMOVE_WORKSTATION => AppAction::RemoveWorkstation,
            cmd::CAPTURE => {
                if self.captured.is_some() {
                    AppAction::Release
                } else {
                    AppAction::Capture
                }
            }
            cmd::OPEN_HARD_DISK => AppAction::OpenHardDisk,
            cmd::NEW_HARD_DISK_10 => AppAction::NewHardDisk { mb64: false },
            cmd::NEW_HARD_DISK_64 => AppAction::NewHardDisk { mb64: true },
            cmd::SAVE_HARD_DISK_AS => AppAction::SaveHardDiskCopy,
            cmd::DETACH_HARD_DISK => AppAction::DetachHardDisk,
            cmd::INSERT_FLOPPY => AppAction::InsertFloppy,
            cmd::NEW_FLOPPY => AppAction::NewFloppy,
            cmd::SAVE_FLOPPY_AS => AppAction::SaveFloppyCopy,
            cmd::EJECT_FLOPPY => AppAction::EjectFloppy,
            cmd::CHOOSE_ROM => AppAction::ChooseRom,
            cmd::BUNDLED_ROM => AppAction::UseBundledRom,
            cmd::RAM_512 => AppAction::SetRamKb(512),
            cmd::RAM_1024 => AppAction::SetRamKb(1024),
            cmd::SOUND => AppAction::SetSound(!self.settings.sound),
            _ => return None,
        })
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
        if let Some(k) = keys::STRIP.iter().find(|k| k.id == id && k.lock) {
            return self.lock_on(self.selected, k.code);
        }
        match id {
            cmd::RAM_512 => self.settings.ram_kb == 512,
            cmd::RAM_1024 => self.settings.ram_kb == 1024,
            cmd::SOUND => self.settings.sound,
            cmd::CAPTURE => self.captured.is_some(),
            cmd::POWER => self.is_on(self.selected),
            _ => false,
        }
    }

    /// Write every changed disk back; for the shell's terminate path.
    pub fn shutdown(&mut self) {
        let mut fx = Vec::new();
        self.sync_disks(&mut fx);
        self.save_settings();
    }

    // ---- Internals ----------------------------------------------------------

    fn save_settings(&self) {
        if let Err(e) = self.settings.save_to(&self.settings_path) {
            eprintln!("settings: {}: {e}", self.settings_path.display());
        }
    }

    /// Load the chosen ROM, or the bundled one.
    fn load_rom(&mut self, fx: &mut Vec<Effect>) {
        let (path, bundled) = match self.settings.rom.clone() {
            Some(p) => (Some(p), false),
            None => (paths::bundled_rom(), true),
        };
        self.rom = None;
        let Some(path) = path else { return };
        let data = match std::fs::read(&path) {
            Ok(d) => d,
            Err(e) => {
                fx.push(alert("The boot ROM could not be read", format!("{}: {e}", path.display())));
                return;
            }
        };
        if let Err(e) = network::check_rom(&data) {
            fx.push(alert("That is not an ICON boot ROM", e));
            return;
        }
        for kind in [LEXICON, ICON] {
            self.net.set_rom(kind, &data).expect("checked");
        }
        let what = known_rom(&data).map(str::to_string).unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned());
        let name = if bundled { format!("{what} (built in)") } else { what };
        self.rom = Some((data, name));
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
            fx.push(Effect::Toast("Keyboard and mouse released".into()));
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
            self.net.power_off(slot);
            self.locks[slot].clear();
            self.persist_nvram(slot);
            return;
        }
        if self.rom.is_none() {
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
        if slot == FILESERVER {
            if let Some(f) = &self.floppy {
                if let Err(e) = self.net.insert_floppy(&f.data) {
                    fx.push(alert("The diskette could not be inserted", e));
                }
            }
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
        fx.push(Effect::Toast(format!("Hard disk: {} (used at the fileserver's next power-on)", disk.name())));
        self.hard_disk = Some(disk);
        self.save_settings();
    }

    fn set_floppy(&mut self, disk: Option<DiskFile>, fx: &mut Vec<Effect>) {
        if self.net.is_on(FILESERVER) {
            match &disk {
                Some(d) => {
                    if let Err(e) = self.net.insert_floppy(&d.data) {
                        fx.push(alert("The diskette could not be inserted", e));
                        return;
                    }
                    self.net.take_floppy_dirty();
                }
                None => self.net.eject_floppy(),
            }
        }
        self.settings.floppy = disk.as_ref().map(|d| d.path.clone());
        self.floppy = disk;
        self.save_settings();
    }

    fn create_image(path: &Path, data: Vec<u8>) -> Result<DiskFile, String> {
        disks::write_atomic(path, &data)?;
        Ok(DiskFile { path: path.to_path_buf(), data })
    }

    fn answer(&mut self, answer: Answer, fx: &mut Vec<Effect>) {
        match answer {
            Answer::Picked { purpose, paths } => {
                let Some(path) = paths.into_iter().next() else { return };
                match purpose {
                    PICK_HD_OPEN => match DiskFile::read(&path) {
                        Ok(d) => self.set_hard_disk(d, fx),
                        Err(e) => fx.push(alert("The hard disk image could not be opened", e)),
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
                        self.sync_disks(fx);
                        match DiskFile::read(&path) {
                            Ok(d) => self.set_floppy(Some(d), fx),
                            Err(e) => fx.push(alert("The diskette image could not be opened", e)),
                        }
                    }
                    PICK_FD_NEW => {
                        self.sync_disks(fx);
                        match Self::create_image(&path, disks::blank_floppy_640k()) {
                            Ok(d) => self.set_floppy(Some(d), fx),
                            Err(e) => fx.push(alert("The diskette image could not be created", e)),
                        }
                    }
                    PICK_FD_COPY => {
                        self.sync_disks(fx);
                        if let Some(d) = &self.floppy {
                            match disks::write_atomic(&path, &d.data) {
                                Ok(()) => fx.push(Effect::Toast(format!("Saved a copy as {}", path.display()))),
                                Err(e) => fx.push(alert("The copy could not be saved", e)),
                            }
                        }
                    }
                    PICK_ROM => {
                        let before = self.settings.rom.replace(path);
                        self.load_rom(fx);
                        if self.rom.is_none() {
                            self.settings.rom = before;
                            self.load_rom(&mut Vec::new());
                        } else {
                            self.save_settings();
                            fx.push(Effect::Toast(format!("Boot ROM: {} (used at each machine's next power-on)", self.rom_label())));
                        }
                    }
                    _ => {}
                }
            }
            // Nothing asks yet; save panels confirm replacing a file themselves.
            Answer::Confirmed { .. } => {}
        }
    }
}

/// The display's size in ICON pixels. Shown at 4:3, so each pixel is twice
/// as tall as wide.
pub const SCREEN_W: usize = 640;
pub const SCREEN_H: usize = 240;

impl Controller for AppController {
    type Action = AppAction;

    fn apply(&mut self, action: AppAction) -> Vec<Effect> {
        let mut fx = Vec::new();
        if let Enabled::No(why) = self.enabled(&action) {
            fx.push(Effect::Toast(why));
            return fx;
        }
        match action {
            AppAction::Select(slot) => {
                if slot < self.slots() && slot != self.selected {
                    self.release_capture(&mut fx);
                    self.release_all();
                    self.selected = slot;
                }
            }
            AppAction::Power(slot) => self.power(slot, &mut fx),
            AppAction::AddWorkstation => {
                let slot = self.net.add_node(ICON).expect("ICON nodes are emulated");
                self.locks.push(HashSet::new());
                self.settings.workstations = slot;
                self.save_settings();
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
                }
            }
            AppAction::OpenHardDisk => fx.push(Effect::PickFile(image_filters(PickSpec::open(PICK_HD_OPEN, "Open Hard Disk Image")))),
            AppAction::NewHardDisk { mb64 } => {
                let (purpose, name, title) = if mb64 {
                    (PICK_HD_NEW_64, "lexicon-64mb.img", "New 64 MB Hard Disk (factory-formatted)")
                } else {
                    (PICK_HD_NEW_10, "lexicon-10mb.img", "New 10 MB Hard Disk (blank)")
                };
                fx.push(Effect::PickFile(PickSpec::save(purpose, title, name)));
            }
            AppAction::SaveHardDiskCopy => {
                let name = self.hard_disk.as_ref().map(|d| format!("copy of {}", d.name())).unwrap_or_default();
                fx.push(Effect::PickFile(PickSpec::save(PICK_HD_COPY, "Save a Copy of the Hard Disk", name)));
            }
            AppAction::DetachHardDisk => {
                self.hard_disk = None;
                self.settings.hard_disk = None;
                self.save_settings();
            }
            AppAction::InsertFloppy => fx.push(Effect::PickFile(image_filters(PickSpec::open(PICK_FD_INSERT, "Insert Diskette Image")))),
            AppAction::NewFloppy => fx.push(Effect::PickFile(PickSpec::save(PICK_FD_NEW, "New Blank Diskette (640K, QNX-formatted)", "blank-640k.img"))),
            AppAction::SaveFloppyCopy => {
                let name = self.floppy.as_ref().map(|d| format!("copy of {}", d.name())).unwrap_or_default();
                fx.push(Effect::PickFile(PickSpec::save(PICK_FD_COPY, "Save a Copy of the Diskette", name)));
            }
            AppAction::EjectFloppy => {
                self.sync_disks(&mut fx);
                self.set_floppy(None, &mut fx);
            }
            AppAction::ChooseRom => fx.push(Effect::PickFile(PickSpec::open(PICK_ROM, "Choose Boot ROM (32 KB image)").filter("ROM images", &["bin", "rom"]))),
            AppAction::UseBundledRom => {
                self.settings.rom = None;
                self.load_rom(&mut fx);
                self.save_settings();
                fx.push(Effect::Toast(format!("Boot ROM: {} (used at each machine's next power-on)", self.rom_label())));
            }
            AppAction::SetRamKb(kb) => {
                self.net.set_ram_kb(kb);
                self.settings.ram_kb = if kb == 1024 { 1024 } else { 512 };
                self.save_settings();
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
                // Ctrl+Alt (Control+Option) leaves capture, as on the web page.
                if self.captured.is_some() {
                    if let Mapping::Plain(c @ (keys::ICON_CTRL | keys::ICON_ALT)) = m {
                        let other = if c == keys::ICON_CTRL { keys::ICON_ALT } else { keys::ICON_CTRL };
                        if self.held.contains_key(&other) {
                            self.release_capture(&mut fx);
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
                self.captured = Some(self.selected);
                self.mouse_acc = (0.0, 0.0);
                fx.push(Effect::CaptureMouse(true));
                fx.push(Effect::Toast(format!(
                    "Keyboard and mouse captured: the mouse is the trackball, its buttons the ACTION keys. Press {} to release.",
                    Self::release_keys()
                )));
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
            AppAction::Answer(a) => self.answer(a, &mut fx),
            AppAction::RequestQuit => {
                self.release_capture(&mut fx);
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

    fn tick(&mut self) -> Vec<Effect> {
        let mut fx = Vec::new();
        if (0..self.slots()).all(|s| !self.is_on(s)) {
            return fx;
        }
        self.net.run_frame();
        #[cfg(feature = "audio")]
        {
            let rate = self.audio.as_ref().map(|a| a.rate()).unwrap_or(48_000);
            let samples = self.net.audio(rate);
            if let (Some(a), true) = (&self.audio, self.settings.sound) {
                a.push(&samples);
            }
        }
        #[cfg(not(feature = "audio"))]
        self.net.audio(48_000);
        let now = Instant::now();
        if now.duration_since(self.last_repeat) >= REPEAT_EVERY {
            self.last_repeat = now;
            let slots: HashSet<usize> = self.held.values().copied().collect();
            for s in slots {
                self.send(s, keys::REPEAT_TICK);
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> AppController {
        let dir = std::env::temp_dir().join(format!("icon-gui-core-test-{}-{:?}", std::process::id(), std::thread::current().id()));
        let (a, _) = AppController::with_settings_file(dir.join("settings.json"));
        a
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
            cmd::POWER, cmd::ADD_WORKSTATION, cmd::REMOVE_WORKSTATION, cmd::CAPTURE, cmd::OPEN_HARD_DISK,
            cmd::NEW_HARD_DISK_10, cmd::NEW_HARD_DISK_64, cmd::SAVE_HARD_DISK_AS, cmd::DETACH_HARD_DISK,
            cmd::INSERT_FLOPPY, cmd::NEW_FLOPPY, cmd::SAVE_FLOPPY_AS, cmd::EJECT_FLOPPY, cmd::CHOOSE_ROM,
            cmd::BUNDLED_ROM, cmd::RAM_512, cmd::RAM_1024, cmd::SOUND,
        ] {
            assert!(a.action_for(id).is_some(), "{id}");
        }
        assert_eq!(a.action_for("machine.1"), Some(AppAction::Select(1)));
        assert_eq!(a.action_for("power.0"), Some(AppAction::Power(0)));
    }

    #[test]
    fn power_without_rom_asks_for_one() {
        let mut a = app();
        a.rom = None;
        let fx = a.apply(AppAction::Power(0));
        assert!(matches!(fx.as_slice(), [Effect::Alert { .. }]));
        assert!(!a.is_on(0));
    }
}
