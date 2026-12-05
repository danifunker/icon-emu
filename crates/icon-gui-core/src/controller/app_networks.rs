//! Networks ("environments") on [`AppController`]: the library of network
//! files (`model::library`), switching between them, and the New Network
//! wizard, whose form is drawn from the same field kinds as Properties.

use std::path::PathBuf;

use icon_core::config::{Machine, NetworkConfig};

use super::{alert, AppAction, AppController};
use crate::controller::ids::{self, cmd, newnet};
use crate::controller::properties::{Field, FieldKind, Menu, MenuEntry};
use crate::controller::{Answer, ConfirmSpec, ControlValue, Effect, Enabled, PickSpec, TextSpec};
use crate::model::disks;
use crate::model::library::Library;
use crate::model::settings::MAX_WORKSTATIONS;

const PICK_EXISTING: &str = "newnet-existing-disk";
const PICK_NEW_DISK: &str = "newnet-new-disk";
const ASK_RENAME: &str = "network-rename";
const CONFIRM_DELETE: &str = "network-delete";
const CONFIRM_RESET: &str = "reset-settings";

/// What a new network is.
pub const KINDS: &[&str] = &["A network: a LEXICON fileserver and ICON workstations", "A solo ICON: one machine on its own"];

/// The hard disk a new network starts with.
pub const DISK_CHOICES: &[&str] = &["New 64 MB disk (factory-formatted, ready for the system)", "New 10 MB disk (blank)", "An existing disk image…", "No hard disk yet"];

/// The wizard's answers so far.
#[derive(Debug, Clone)]
pub(super) struct NewNetwork {
    name: String,
    solo: bool,
    workstations: usize,
    disk: usize,
    existing: Option<PathBuf>,
    ram_kb: u32,
}

/// One network in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkRow {
    pub id: String,
    /// The row's widget id.
    pub widget: String,
    pub name: String,
    pub summary: String,
    /// The open one (its machines are listed under it).
    pub current: bool,
}

/// A row of the sidebar: a network (a group that folds), or one of its machines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryItem {
    Network { row: NetworkRow, expanded: bool, running: bool, toggle: String },
    Machine { network: String, row: crate::controller::chrome::MachineRow },
}

/// The New Network wizard's form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNetworkView {
    pub fields: Vec<Field>,
    /// Whether Create can be pressed, and if not, why.
    pub create: Enabled,
}

impl AppController {
    fn lib(&self) -> Library {
        Library::new(self.data_dir())
    }

    /// Every network, by name; the open one marked.
    pub fn networks(&self) -> Vec<NetworkRow> {
        self.lib()
            .list()
            .into_iter()
            .map(|n| NetworkRow { widget: ids::network(&n.id), current: n.id == self.network_id, id: n.id, name: n.name, summary: n.summary })
            .collect()
    }

    /// The sidebar: every network, each followed (unless folded) by its
    /// machines. Each network is its own segment: its machines only ever
    /// talk to each other.
    pub fn library(&self) -> Vec<LibraryItem> {
        use crate::controller::chrome::{Icon, MachineRow};
        let lib = self.lib();
        let mut out = Vec::new();
        for n in self.networks() {
            let expanded = !self.collapsed.contains(&n.id);
            let running = n.current && (0..self.slots()).any(|s| self.is_on(s));
            let id = n.id.clone();
            out.push(LibraryItem::Network { toggle: ids::network_toggle(&id), row: n.clone(), expanded, running });
            if !expanded {
                continue;
            }
            if n.current {
                out.extend(self.machines().into_iter().map(|row| LibraryItem::Machine { network: id.clone(), row }));
                continue;
            }
            let Ok(l) = lib.load(&id) else { continue };
            let c = l.config;
            let node = |hex: &Option<String>, slot: usize| {
                hex.as_deref()
                    .and_then(crate::model::settings::from_hex)
                    .and_then(|b| icon_core::nvconfig::from_bin(&b).ok())
                    .and_then(|w| icon_core::nvconfig::fields(&w).into_iter().find(|f| f.name == "node").and_then(|f| f.value.parse::<usize>().ok()))
                    .unwrap_or(if slot == 0 { 1 } else { 15 + slot })
            };
            out.push(LibraryItem::Machine {
                network: id.clone(),
                row: MachineRow {
                    slot: 0,
                    id: ids::network_machine(&id, 0),
                    icon: if c.network.solo { Icon::Workstation } else { Icon::Fileserver },
                    name: if c.network.solo { "Solo ICON".into() } else { "LEXICON fileserver".into() },
                    subtitle: format!("node {}", node(&c.fileserver.nvram, 0)),
                    running: false,
                    trouble: false,
                },
            });
            for (i, w) in c.workstations.iter().enumerate().filter(|_| !c.network.solo) {
                let slot = i + 1;
                let name = if w.kind == icon_core::network::ICON { format!("ICON workstation {slot}") } else { format!("{} {slot} (not emulated yet)", w.kind) };
                out.push(LibraryItem::Machine {
                    network: id.clone(),
                    row: MachineRow { slot, id: ids::network_machine(&id, slot), icon: Icon::Workstation, name, subtitle: format!("node {}", node(&w.nvram, slot)), running: false, trouble: false },
                });
            }
        }
        out
    }

    /// The open network's file name.
    pub fn network_id(&self) -> &str {
        &self.network_id
    }

    /// What the open network is called.
    pub fn network_name(&self) -> String {
        self.config.network.name.clone().unwrap_or_else(|| self.network_id.clone())
    }

    fn all_off(&self) -> Enabled {
        Enabled::when((0..self.slots()).all(|s| !self.is_on(s)), || "Power every machine off first".into())
    }

    /// A network's right-click menu in the sidebar.
    pub fn network_menu(&self, id: &str) -> Menu {
        let current = id == self.network_id;
        let mut open = MenuEntry { id: ids::network(id), label: "Open".into(), enabled: self.all_off(), checked: current };
        if current {
            open.enabled = Enabled::No("It is open".into());
        }
        let mut m = Menu::default();
        m.sections.push(vec![
            open,
            MenuEntry { id: ids::network_rename(id), label: "Rename…".into(), enabled: Enabled::Yes, checked: false },
            MenuEntry {
                id: ids::network_delete(id),
                label: "Delete…".into(),
                enabled: self.enabled(&AppAction::DeleteNetwork(id.to_string())),
                checked: false,
            },
        ]);
        let mut add = vec![MenuEntry { id: cmd::NEW_NETWORK.into(), label: "New Network…".into(), enabled: Enabled::Yes, checked: false }];
        if current {
            add.push(MenuEntry {
                id: cmd::ADD_WORKSTATION.into(),
                label: "Add a Workstation".into(),
                enabled: self.enabled(&AppAction::AddWorkstation),
                checked: false,
            });
            add.push(MenuEntry {
                id: cmd::ADD_ICON2_WORKSTATION.into(),
                label: "Add an ICON2 Workstation".into(),
                enabled: self.enabled(&AppAction::AddIcon2Workstation),
                checked: false,
            });
        }
        m.sections.push(add);
        m
    }

    /// The New Network wizard's form, while it is open.
    pub fn new_network(&self) -> Option<NewNetworkView> {
        let w = self.new_network.as_ref()?;
        let mut fields = vec![
            Field::new(newnet::NAME, "Name", FieldKind::Text { value: w.name.clone(), monospace: false }).help("What you call this network: \"Lab 3\", \"4.10.05 with House\"."),
            Field::new(
                newnet::KIND,
                "Kind",
                FieldKind::Choice { options: KINDS.iter().map(|s| s.to_string()).collect(), selected: w.solo as usize },
            )
            .help(if w.solo {
                "One machine on its own, as schools without a LEXICON had. Today it is the LEXICON's board started like a standalone ICON (sys.init.solo on its disk); the workstation with its own floppy drive comes later."
            } else {
                "Its machines talk to each other over their own ICONET segment, and to nothing else."
            }),
            Field::new(
                newnet::WORKSTATIONS,
                "Workstations",
                FieldKind::Choice {
                    options: (1..=MAX_WORKSTATIONS).map(|n| if n == 1 { "1 (node 16)".to_string() } else { format!("{n} (nodes 16–{})", 15 + n) }).collect(),
                    selected: w.workstations - 1,
                },
            )
            .help("ICON workstations on the segment, besides the LEXICON fileserver. More can be added later."),
            Field::new(newnet::DISK, "Hard disk", FieldKind::Choice { options: DISK_CHOICES.iter().map(|s| s.to_string()).collect(), selected: w.disk })
                .help("The fileserver's hard disk. For a new one, Create asks where to save it; install the ICON system on it from the installation diskettes."),
        ];
        if w.solo {
            fields.remove(2);
        }
        if w.disk == 2 {
            fields.push(Field::new(
                newnet::DISK_PATH,
                "Image",
                FieldKind::Path {
                    value: w.existing.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "none chosen".into()),
                    buttons: vec![("Choose…".into(), newnet::PICK.into())],
                },
            ));
        }
        fields.push(
            Field::new(newnet::RAM, "Memory", FieldKind::Choice { options: vec!["512 KB".into(), "1 MB (CEMCORP upgrade card)".into()], selected: (w.ram_kb == 1024) as usize })
                .help(if w.solo {
                    "1 MB needs the Rel 2.11 boot ROM (the built-in one) and system 4.10.05. A solo ICON also runs the workstation tasks: with 512 KB it starts, but large programs such as House's editor stop with No memory."
                } else {
                    "For every machine. 1 MB needs the Rel 2.11 boot ROM (the built-in one) and system 4.10.05."
                }),
        );
        fields.push(Field::new("newnet.rom", "Boot ROM", FieldKind::Note { text: format!("{} — change it later in Properties.", self.rom_label()), warn: false }));
        let create = if w.name.trim().is_empty() {
            Enabled::No("Give it a name".into())
        } else if w.disk == 2 && w.existing.is_none() {
            Enabled::No("Choose the disk image".into())
        } else {
            self.all_off()
        };
        Some(NewNetworkView { fields, create })
    }

    /// The wizard's controls (`value_action`).
    pub(super) fn newnet_value(&self, id: &str, v: &ControlValue) -> Option<AppAction> {
        let w = self.new_network.as_ref()?;
        let mut w = w.clone();
        match (id, v) {
            (newnet::NAME, ControlValue::Text(t)) => w.name = t.clone(),
            (newnet::KIND, ControlValue::Index(i)) => w.solo = *i == 1,
            (newnet::WORKSTATIONS, ControlValue::Index(i)) => w.workstations = (i + 1).min(MAX_WORKSTATIONS),
            (newnet::DISK, ControlValue::Index(i)) => w.disk = (*i).min(DISK_CHOICES.len() - 1),
            (newnet::RAM, ControlValue::Index(i)) => w.ram_kb = if *i == 1 { 1024 } else { 512 },
            _ => return None,
        }
        Some(AppAction::NewNetworkSet { name: w.name, solo: w.solo, workstations: w.workstations, disk: w.disk, ram_kb: w.ram_kb })
    }

    /// Switch to network `id`: save this one, then open that one.
    fn switch_network(&mut self, id: &str, fx: &mut Vec<Effect>) {
        self.save_settings();
        let (next, more) = Self::open(self.data_dir(), Some(id.to_string()));
        *self = next;
        fx.extend(more);
        fx.push(Effect::Toast(format!("Opened {}", self.network_name())));
    }

    /// Make the network the wizard describes, with `disk` as its hard disk.
    fn create_network(&mut self, disk: Option<PathBuf>, fx: &mut Vec<Effect>) {
        let Some(w) = self.new_network.take() else { return };
        let lib = self.lib();
        let id = lib.new_id(&w.name);
        let mut c = NetworkConfig::default();
        c.network.name = Some(w.name.trim().to_string());
        c.network.ram_kb = w.ram_kb;
        c.network.solo = w.solo;
        c.workstations = if w.solo { Vec::new() } else { (0..w.workstations).map(|_| Machine::workstation()).collect() };
        c.fileserver.hard_disk = disk.map(|p| p.to_string_lossy().into_owned());
        if let Err(e) = lib.save(&id, &c) {
            fx.push(alert("The network could not be saved", e));
            return;
        }
        self.switch_network(&id, fx);
        // A solo network on a disk with the system on it: set it up now.
        if w.solo && w.disk == 2 {
            self.prepare_solo(fx);
        }
    }

    pub(super) fn network_action(&mut self, action: AppAction, fx: &mut Vec<Effect>) {
        match action {
            AppAction::OpenNetwork(id) => {
                if id != self.network_id {
                    self.switch_network(&id, fx);
                }
            }
            AppAction::OpenNewNetwork => {
                let n = self.networks().len() + 1;
                self.new_network = Some(NewNetwork { name: format!("ICON network {n}"), solo: false, workstations: 1, disk: 0, existing: None, ram_kb: self.ram_kb() });
            }
            AppAction::CloseNewNetwork => self.new_network = None,
            AppAction::NewNetworkSet { name, solo, workstations, disk, ram_kb } => {
                if let Some(w) = &mut self.new_network {
                    w.name = name;
                    w.solo = solo;
                    w.workstations = workstations;
                    w.disk = disk;
                    w.ram_kb = ram_kb;
                }
            }
            AppAction::NewNetworkPickDisk => fx.push(Effect::PickFile(PickSpec::open(PICK_EXISTING, "Choose the Fileserver's Hard Disk Image"))),
            AppAction::CreateNetwork => {
                let Some(w) = self.new_network.clone() else { return };
                match w.disk {
                    0 | 1 => {
                        let file = format!("{}.img", self.lib().new_id(&w.name));
                        let title = if w.disk == 0 { "Save the New 64 MB Hard Disk" } else { "Save the New 10 MB Hard Disk" };
                        fx.push(Effect::PickFile(PickSpec::save(PICK_NEW_DISK, title, file)));
                    }
                    2 => self.create_network(w.existing.clone(), fx),
                    _ => self.create_network(None, fx),
                }
            }
            AppAction::PrepareSolo => self.prepare_solo(fx),
            AppAction::RenameNetwork(id) => {
                let name = self.networks().into_iter().find(|n| n.id == id).map(|n| n.name).unwrap_or_default();
                self.pending_network = Some(id);
                fx.push(Effect::AskText(TextSpec { purpose: ASK_RENAME, title: "Rename Network".into(), message: "Name:".into(), initial: name, ok: "Rename".into() }));
            }
            AppAction::DeleteNetwork(id) => {
                let name = self.networks().into_iter().find(|n| n.id == id).map(|n| n.name).unwrap_or_default();
                let then = if id != self.network_id {
                    ""
                } else if self.networks().len() > 1 {
                    "\n\nIt is open: another network opens in its place."
                } else {
                    "\n\nIt is the only network: a new, empty Default network takes its place."
                };
                self.pending_network = Some(id);
                fx.push(Effect::Confirm(ConfirmSpec {
                    purpose: CONFIRM_DELETE,
                    title: format!("Delete the network \"{name}\"?"),
                    message: format!("Its machines, settings and NVRAM are deleted. Its disk images are not: they stay where they are.{then}"),
                    yes: "Delete".into(),
                    destructive: true,
                }));
            }
            AppAction::ResetSettings => fx.push(Effect::Confirm(ConfirmSpec {
                purpose: CONFIRM_RESET,
                title: "Reset all settings?".into(),
                message: "Every network, with its machines, settings and NVRAM, is deleted, and so are the app's preferences. The app starts again with one new, empty Default network.\n\nDisk images, boot ROM files and printouts are not deleted.".into(),
                yes: "Reset".into(),
                destructive: true,
            })),
            _ => {}
        }
    }

    /// Set the hard disk up to start like a solo ICON: the patched kernel and
    /// the solo sys.init, originals kept beside them.
    pub(super) fn prepare_solo(&mut self, fx: &mut Vec<Effect>) {
        let Some(d) = &self.hard_disk else { return };
        let mut img = icon_core::devices::wd1002::Disk::hard_auto(d.data.clone()).data;
        let result = icon_core::files::select(&img, 0).and_then(|off| {
            icon_core::solo::prepare_disk(&mut img, off, icon_core::devices::rtc::icon_time(super::local_now() as i64))
        });
        match result {
            Ok(done) => {
                if done.iter().all(|d| d.contains("already")) {
                    fx.push(Effect::Toast("The disk is already set up for solo use".into()));
                    return;
                }
                match self.hard_disk.as_mut().map(|d| d.write(img)) {
                    Some(Ok(())) => fx.push(Effect::Alert {
                        severity: crate::controller::Severity::Info,
                        title: "The disk is set up for solo use".into(),
                        message: format!("{}.\n\nUndo: copy /boot/hd_boot.orig over /boot/hd_boot and /config/sys.init.orig over /config/sys.init.", done.join(";\n")),
                    }),
                    Some(Err(e)) => fx.push(alert("The disk image could not be saved", e)),
                    None => {}
                }
            }
            Err(e) => fx.push(alert("Can't set this disk up for solo use", format!("{e}\n\nIt needs ICON system software 4.10.05 installed."))),
        }
    }

    pub(super) fn network_answer(&mut self, answer: &Answer, fx: &mut Vec<Effect>) -> bool {
        match answer {
            Answer::Picked { purpose: PICK_EXISTING, paths } => {
                if let (Some(p), Some(w)) = (paths.first(), &mut self.new_network) {
                    w.existing = Some(p.clone());
                }
                true
            }
            Answer::Picked { purpose: PICK_NEW_DISK, paths } => {
                let Some(path) = paths.first().cloned() else { return true };
                let big = self.new_network.as_ref().is_some_and(|w| w.disk == 0);
                let data = if big { disks::factory_hard_disk_64mb() } else { disks::blank_hard_disk_10mb() };
                match disks::write_atomic(&path, &data) {
                    Ok(()) => self.create_network(Some(path), fx),
                    Err(e) => fx.push(alert("The hard disk image could not be created", e)),
                }
                true
            }
            Answer::Text { purpose: ASK_RENAME, text } => {
                let (Some(id), Some(name)) = (self.pending_network.take(), text.as_deref().map(str::trim).filter(|t| !t.is_empty())) else { return true };
                if id == self.network_id {
                    self.config.network.name = Some(name.to_string());
                    self.save_settings();
                } else {
                    let lib = self.lib();
                    if let Ok(mut l) = lib.load(&id) {
                        l.config.network.name = Some(name.to_string());
                        if let Err(e) = lib.save(&id, &l.config) {
                            fx.push(alert("The network could not be renamed", e));
                        }
                    }
                }
                true
            }
            Answer::Confirmed { purpose: CONFIRM_DELETE, yes } => {
                let Some(id) = self.pending_network.take() else { return true };
                if !*yes || !self.enabled(&AppAction::DeleteNetwork(id.clone())).is_yes() {
                    return true;
                }
                if let Err(e) = self.lib().delete(&id) {
                    fx.push(alert("The network could not be deleted", e));
                    return true;
                }
                let _ = std::fs::remove_dir_all(self.data_dir().join("screens").join(&id));
                if id == self.network_id {
                    // Not switch_network: saving first would write the file back.
                    let (next, more) = Self::open(self.data_dir(), None);
                    *self = next;
                    fx.extend(more);
                    fx.push(Effect::Toast(format!("Opened {}", self.network_name())));
                }
                true
            }
            Answer::Confirmed { purpose: CONFIRM_RESET, yes } => {
                if *yes && self.enabled(&AppAction::ResetSettings).is_yes() {
                    let dir = self.data_dir();
                    if let Err(e) = Library::new(&dir).reset() {
                        fx.push(alert("The settings could not all be reset", e));
                    }
                    let (next, more) = Self::open(dir, None);
                    *self = next;
                    fx.extend(more);
                    fx.push(Effect::Toast("Settings reset".into()));
                }
                true
            }
            _ => false,
        }
    }
}
