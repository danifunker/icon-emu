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

/// What a new network is: the ICON's (system 4.x), then the ICON2's (release 5.00).
pub const KINDS: &[&str] = &[
    "ICON network: a LEXICON fileserver and ICON workstations (system 4.x)",
    "Solo ICON: one ICON on its own",
    "ICON2 network: a LEXICON fileserver and ICON2 workstations (release 5.00)",
    "Standalone ICON2: one ICON2 with the Disk card and its own hard disk",
    "Join a shared network: workstations here, the fileserver on another computer",
];
const KIND_ICON: usize = 0;
const KIND_SOLO: usize = 1;
const KIND_ICON2: usize = 2;
const KIND_STANDALONE_ICON2: usize = 3;
const KIND_JOIN: usize = 4;

/// The hard disk a new network starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiskChoice {
    New64,
    New10,
    Existing,
    None,
}

/// The hard disks each kind can start with: an ICON's can be made here; an
/// ICON2's needs release 5.00 on it already.
fn disk_choices(kind: usize) -> &'static [(&'static str, DiskChoice)] {
    const ICON: &[(&str, DiskChoice)] = &[
        ("New 64 MB disk (factory-formatted, ready for the system)", DiskChoice::New64),
        ("New 10 MB disk (blank)", DiskChoice::New10),
        ("An existing disk image…", DiskChoice::Existing),
        ("No hard disk yet", DiskChoice::None),
    ];
    const ICON2: &[(&str, DiskChoice)] = &[("An existing release 5.00 disk image…", DiskChoice::Existing), ("No hard disk yet", DiskChoice::None)];
    if kind >= KIND_ICON2 { ICON2 } else { ICON }
}

/// The wizard's answers so far.
#[derive(Debug, Clone)]
pub(super) struct NewNetwork {
    /// It becomes the app's first network, in place of the stand-in.
    first: bool,
    name: String,
    kind: usize,
    workstations: usize,
    disk: usize,
    existing: Option<PathBuf>,
    ram_kb: u32,
    /// Joining: the network found (past the list: an address typed), the
    /// address, the password, ICON2 workstations.
    found: usize,
    address: String,
    password: String,
    join_icon2: bool,
    /// The name was typed. Until it is, a network being joined is called
    /// what its owner calls it (or, at a typed address, that address).
    named: bool,
}

impl NewNetwork {
    fn solo(&self) -> bool {
        matches!(self.kind, KIND_SOLO | KIND_STANDALONE_ICON2)
    }
    fn icon2(&self) -> bool {
        if self.joining() { self.join_icon2 } else { self.kind >= KIND_ICON2 && self.kind <= KIND_STANDALONE_ICON2 }
    }
    pub(super) fn joining(&self) -> bool {
        self.kind == KIND_JOIN
    }
    fn disk(&self) -> DiskChoice {
        let c = disk_choices(self.kind);
        c[self.disk.min(c.len() - 1)].1
    }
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
    /// The window's title, and what it says above the fields.
    pub title: &'static str,
    pub intro: &'static str,
    /// The button that makes nothing: "Cancel", or "Skip" the first time.
    pub cancel: &'static str,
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
                    .and_then(|b| super::app_machine::node_in_image(&b))
                    .unwrap_or(if slot == 0 { 1 } else { 15 + slot })
            };
            out.push(LibraryItem::Machine {
                network: id.clone(),
                row: MachineRow {
                    slot: 0,
                    id: ids::network_machine(&id, 0),
                    icon: if c.network.solo { Icon::Workstation } else { Icon::Fileserver },
                    name: match (c.network.solo, c.fileserver.kind == icon_core::network::ICON2) {
                        (true, true) => "Standalone ICON2".into(),
                        (true, false) => "Solo ICON".into(),
                        _ => "LEXICON fileserver".into(),
                    },
                    subtitle: format!("node {}", node(&c.fileserver.nvram, 0)),
                    running: false,
                    trouble: false,
                },
            });
            for (i, w) in c.workstations.iter().enumerate().filter(|_| !c.network.solo) {
                let slot = i + 1;
                let name = match w.kind.as_str() {
                    icon_core::network::ICON => format!("ICON workstation {slot}"),
                    icon_core::network::ICON2 => format!("ICON2 workstation {slot}"),
                    k => format!("{k} {slot} (not emulated yet)"),
                };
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
        // What this network's machines can be: an ICON network takes ICONs; an
        // ICON2 network (release 5.00) ICON2s first, and ICONs.
        if current && !self.settings.solo {
            let icon2 = MenuEntry {
                id: cmd::ADD_ICON2_WORKSTATION.into(),
                label: "Add an ICON2 Workstation".into(),
                enabled: self.enabled(&AppAction::AddIcon2Workstation),
                checked: false,
            };
            let icon = MenuEntry {
                id: cmd::ADD_WORKSTATION.into(),
                label: if self.settings.icon2 || self.joined().is_some() { "Add an ICON Workstation" } else { "Add a Workstation" }.into(),
                enabled: self.enabled(&AppAction::AddWorkstation),
                checked: false,
            };
            // A joined network: the fileserver elsewhere may serve either.
            if self.settings.icon2 || self.joined().is_some() {
                add.extend([icon2, icon]);
            } else {
                add.push(icon);
            }
        }
        m.sections.push(add);
        m
    }

    /// The New Network wizard's form, while it is open: what each kind of
    /// network needs.
    pub fn new_network(&self) -> Option<NewNetworkView> {
        let w = self.new_network.as_ref()?;
        let kind_help = match w.kind {
            KIND_ICON => "Its machines talk to each other over their own ICONET segment, and to nothing else. Install system 4.x on the fileserver's disk from the installation diskettes.",
            KIND_SOLO => "One machine on its own, as schools without a LEXICON had. Today it is the LEXICON's board started like a standalone ICON (sys.init.solo on its disk); the workstation with its own floppy drive comes later.",
            KIND_ICON2 => "The LEXICON fileserver serves ICON2 workstations (and ICONs). You need a hard disk image with release 5.00 already on it.",
            KIND_JOIN => "Another computer's network: its fileserver serves these workstations over your local network or the internet (ARCNET over IP). That computer shares it from the fileserver's Properties > Sharing.",
            _ => "An ICON2 on its own, starting from its own hard disk, with no fileserver. You need a hard disk image with release 5.00 on it; if it was made for a fileserver, the app offers to make a copy for the ICON2.",
        };
        let mut fields = vec![
            Field::new(newnet::NAME, "Name", FieldKind::Text { value: self.newnet_name(w), monospace: false }).help(if w.joining() {
                "What you call this network. Unless you type another, it is called what its owner calls it."
            } else {
                "What you call this network: \"Lab 3\", \"4.10.05 with House\"."
            }),
            Field::new(newnet::KIND, "Kind", FieldKind::Choice { options: KINDS.iter().map(|s| s.to_string()).collect(), selected: w.kind }).help(kind_help),
        ];
        if w.joining() {
            return Some(self.join_view(w, fields));
        }
        if !w.solo() {
            let what = if w.icon2() { "ICON2" } else { "ICON" };
            fields.push(
                Field::new(
                    newnet::WORKSTATIONS,
                    "Workstations",
                    FieldKind::Choice {
                        options: (1..=MAX_WORKSTATIONS).map(|n| if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }).collect(),
                        selected: w.workstations - 1,
                    },
                )
                .help(if w.icon2() {
                    "ICON2 workstations on the segment, besides the LEXICON fileserver. More can be added later from the Machine menu, ICONs too."
                } else {
                    "ICON workstations on the segment (nodes 16 and up), besides the LEXICON fileserver. More can be added later."
                }),
            );
        }
        let choices = disk_choices(w.kind);
        fields.push(
            Field::new(newnet::DISK, "Hard disk", FieldKind::Choice { options: choices.iter().map(|(s, _)| s.to_string()).collect(), selected: w.disk.min(choices.len() - 1) }).help(match w.kind {
                KIND_STANDALONE_ICON2 => "The ICON2's own disk, on its Disk card. A release 5.00 disk that does not boot an ICON2 yet is offered an ICON2 copy.",
                KIND_ICON2 => "The fileserver's hard disk, with release 5.00 on it. A disk set up on a PC fileserver is offered a LEXICON copy.",
                _ => "The fileserver's hard disk. For a new one, Create asks where to save it; install the ICON system on it from the installation diskettes.",
            }),
        );
        if w.disk() == DiskChoice::Existing {
            fields.push(Field::new(
                newnet::DISK_PATH,
                "Image",
                FieldKind::Path {
                    value: w.existing.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "none chosen".into()),
                    buttons: vec![("Choose…".into(), newnet::PICK.into())],
                },
            ));
        }
        match w.kind {
            KIND_STANDALONE_ICON2 => fields.push(Field::new(
                "newnet.rom",
                "Boot ROM",
                FieldKind::Note { text: "icon-emu's own ICON2 ROM; its NVRAM boots from the hard disk as node 1.".into(), warn: false },
            )),
            KIND_ICON2 => {
                fields.push(Field::new("newnet.memory", "Memory", FieldKind::Note { text: "The fileserver gets 1 MB (CEMCORP upgrade card): release 5.00 needs it.".into(), warn: false }));
                fields.push(Field::new("newnet.rom", "Boot ROM", FieldKind::Note { text: format!("Fileserver: {}. ICON2s: icon-emu's own ICON2 ROM.", self.rom_label()), warn: false }));
            }
            _ => {
                fields.push(
                    Field::new(newnet::RAM, "Memory", FieldKind::Choice { options: vec!["512 KB".into(), "1 MB (CEMCORP upgrade card)".into()], selected: (w.ram_kb == 1024) as usize }).help(if w.solo() {
                        "1 MB needs the Rel 2.11 boot ROM (the built-in one) and system 4.10.05. A solo ICON also runs the workstation tasks: with 512 KB it starts, but large programs such as House's editor stop with No memory."
                    } else {
                        "For every machine. 1 MB needs the Rel 2.11 boot ROM (the built-in one) and system 4.10.05."
                    }),
                );
                fields.push(Field::new("newnet.rom", "Boot ROM", FieldKind::Note { text: format!("{} — change it later in Properties.", self.rom_label()), warn: false }));
            }
        }
        let create = if w.name.trim().is_empty() {
            Enabled::No("Give it a name".into())
        } else if w.disk() == DiskChoice::Existing && w.existing.is_none() {
            Enabled::No("Choose the disk image".into())
        } else {
            self.all_off()
        };
        let (title, intro, cancel) = if w.first {
            (
                "Set Up Your Network",
                "Welcome to the ICON Emulator. Choose the machines you want to start with: ICONs or ICON2s, on a network or on their own. You can add more machines and networks later. Skip gives you a LEXICON fileserver and one ICON, with no hard disk.",
                "Skip",
            )
        } else {
            ("New Network", "A new network: a LEXICON fileserver with its workstations, or one machine on its own. Its machines talk only to each other.", "Cancel")
        };
        Some(NewNetworkView { title, intro, cancel, fields, create })
    }

    /// The wizard joining another computer's network.
    fn join_view(&self, w: &NewNetwork, mut fields: Vec<Field>) -> NewNetworkView {
        let found = self.found_networks();
        let mut options: Vec<String> = found.iter().map(|f| f.label()).collect();
        options.push("Type an address…".into());
        let typed = w.found >= found.len();
        fields.push(
            Field::new(newnet::FOUND, "Network", FieldKind::Choice { options, selected: w.found.min(found.len()) }).help(if found.is_empty() {
                "Looking on the local network… A shared network shows up here; one elsewhere needs its address."
            } else {
                "Shared networks on the local network. Another, elsewhere: type its address."
            }),
        );
        if typed {
            fields.push(Field::new(newnet::ADDRESS, "Address", FieldKind::Text { value: w.address.clone(), monospace: true }).help("The computer's name or IP address, and :port if it isn't 7400: lab-pc.local, 192.168.1.20:7500."));
        }
        fields.push(Field::new(newnet::PASSWORD, "Password", FieldKind::Text { value: w.password.clone(), monospace: false }).help("If that network has one. Saved in this network's file, unencrypted."));
        let what = if w.join_icon2 { "ICON2" } else { "ICON" };
        fields.push(
            Field::new(newnet::JOIN_KIND, "Workstations are", FieldKind::Choice { options: vec!["ICONs".into(), "ICON2s (release 5.00 on its fileserver)".into()], selected: w.join_icon2 as usize })
                .help(if typed { "What that network's fileserver serves: ICONs with system 4.x, ICON2s with release 5.00." } else { "Set from what that network shares; change it if you know better." }),
        );
        fields.push(
            Field::new(
                newnet::WORKSTATIONS,
                "Workstations",
                FieldKind::Choice { options: (1..=MAX_WORKSTATIONS).map(|n| if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }).collect(), selected: w.workstations - 1 },
            )
            .help("Run here, on that network. Its fileserver gives them their node numbers when they join."),
        );
        if w.join_icon2 {
            fields.push(Field::new("newnet.rom", "Boot ROM", FieldKind::Note { text: "icon-emu's own ICON2 ROM (built in); it boots the ICON2s from that network's fileserver.".into(), warn: false }));
        } else {
            fields.push(
                Field::new(newnet::RAM, "Memory", FieldKind::Choice { options: vec!["512 KB".into(), "1 MB (CEMCORP upgrade card)".into()], selected: (w.ram_kb == 1024) as usize })
                    .help("For the workstations here. 1 MB needs the Rel 2.11 boot ROM (the built-in one) and system 4.10.05 on that fileserver."),
            );
            fields.push(Field::new("newnet.rom", "Boot ROM", FieldKind::Note { text: format!("{} — change it later in Properties.", self.rom_label()), warn: false }));
        }
        let create = if self.newnet_name(w).trim().is_empty() {
            Enabled::No("Give it a name".into())
        } else if typed && w.address.trim().is_empty() {
            Enabled::No("Type the address".into())
        } else {
            self.all_off()
        };
        let (title, intro, cancel) = if w.first {
            ("Set Up Your Network", "Welcome to the ICON Emulator. Join a network another computer shares: its fileserver serves the workstations you run here. Skip gives you a LEXICON fileserver and one ICON, with no hard disk.", "Skip")
        } else {
            ("New Network", "A new network: a LEXICON fileserver with its workstations, one machine on its own, or workstations on another computer's network.", "Cancel")
        };
        NewNetworkView { title, intro, cancel, fields, create }
    }

    /// The wizard's controls (`value_action`).
    pub(super) fn newnet_value(&self, id: &str, v: &ControlValue) -> Option<AppAction> {
        let w = self.new_network.as_ref()?;
        let mut w = w.clone();
        match (id, v) {
            (newnet::NAME, ControlValue::Text(t)) => {
                if *t == self.newnet_name(&w) {
                    return None; // not changed: still the network's own name, while joining
                }
                w.name = t.clone();
                w.named = true;
            }
            (newnet::KIND, ControlValue::Index(i)) => {
                let kind = (*i).min(KINDS.len() - 1);
                if (kind >= KIND_ICON2) != w.icon2() {
                    // The other family's disks: start from its first choice.
                    w.disk = 0;
                }
                w.kind = kind;
            }
            (newnet::WORKSTATIONS, ControlValue::Index(i)) => w.workstations = (i + 1).min(MAX_WORKSTATIONS),
            (newnet::DISK, ControlValue::Index(i)) => w.disk = (*i).min(disk_choices(w.kind).len() - 1),
            (newnet::RAM, ControlValue::Index(i)) => w.ram_kb = if *i == 1 { 1024 } else { 512 },
            (newnet::FOUND | newnet::ADDRESS | newnet::PASSWORD | newnet::JOIN_KIND, v) => {
                match (id, v) {
                    (newnet::FOUND, ControlValue::Index(i)) => {
                        w.found = *i;
                        if let Some(f) = self.found_networks().get(*i) {
                            w.join_icon2 = f.icon2;
                        }
                    }
                    (newnet::ADDRESS, ControlValue::Text(t)) => w.address = t.trim().to_string(),
                    (newnet::PASSWORD, ControlValue::Text(t)) => w.password = t.to_string(),
                    (newnet::JOIN_KIND, ControlValue::Index(i)) => w.join_icon2 = *i == 1,
                    _ => return None,
                }
                return Some(AppAction::NewNetworkJoinSet { found: w.found, address: w.address, password: w.password, icon2: w.join_icon2 });
            }
            _ => return None,
        }
        Some(AppAction::NewNetworkSet { name: w.name, named: w.named, kind: w.kind, workstations: w.workstations, disk: w.disk, ram_kb: w.ram_kb })
    }

    /// The wizard's name for the network: as typed, or while joining and
    /// none was, the shared network's (the one picked, else the address typed).
    fn newnet_name(&self, w: &NewNetwork) -> String {
        if !w.joining() || w.named {
            return w.name.clone();
        }
        match self.found_networks().get(w.found) {
            Some(f) => f.name.clone(),
            None if !w.address.trim().is_empty() => w.address.trim().to_string(),
            None => w.name.clone(),
        }
    }

    /// On the first launch (and after a reset, or when the last network was
    /// deleted): the wizard asks what the app's network should be.
    pub(super) fn ask_first_network(&mut self) {
        self.new_network = Some(NewNetwork { first: true, name: self.network_name(), kind: KIND_ICON, workstations: 1, disk: 0, existing: None, ram_kb: self.ram_kb(), found: 0, address: String::new(), password: String::new(), join_icon2: false, named: false });
    }

    /// Switch to network `id`: save this one, then open that one.
    fn switch_network(&mut self, id: &str, fx: &mut Vec<Effect>) {
        self.save_settings();
        let (next, more) = Self::open(self.data_dir(), Some(id.to_string()));
        self.become_network(next);
        fx.extend(more);
        fx.push(Effect::Toast(format!("Opened {}", self.network_name())));
    }

    /// Make the network the wizard describes, with `disk` as its hard disk.
    fn create_network(&mut self, disk: Option<PathBuf>, fx: &mut Vec<Effect>) {
        let Some(w) = self.new_network.take() else { return };
        let lib = self.lib();
        if w.first {
            // In place of the stand-in, and free to have its name.
            let _ = lib.delete(&self.network_id);
        }
        let name = self.newnet_name(&w).trim().to_string();
        let id = lib.new_id(&name);
        let mut c = NetworkConfig::default();
        c.network.name = Some(name);
        // Release 5.00 needs the 1 MB card on the fileserver.
        c.network.ram_kb = if w.kind == KIND_ICON2 || (w.joining() && w.join_icon2) { 1024 } else { w.ram_kb };
        c.network.solo = w.solo();
        c.network.icon2 = w.icon2();
        let ws = || {
            let mut m = Machine::workstation();
            if w.icon2() {
                m.kind = icon_core::network::ICON2.into();
            }
            m
        };
        c.workstations = if w.solo() { Vec::new() } else { (0..w.workstations).map(|_| ws()).collect() };
        if w.joining() {
            let found = self.found_networks().get(w.found).cloned();
            c.network.hub = Some(icon_core::config::Hub {
                address: found.as_ref().map(|f| f.address.clone()).unwrap_or_else(|| super::app_link::with_port(&w.address)),
                service: found.as_ref().map(|f| f.fullname.clone()),
                password: Some(w.password.clone()).filter(|p| !p.is_empty()),
                network: found.map(|f| f.name),
                key: None,
                unknown: Default::default(),
            });
            c.fileserver.printer = false;
        }
        if w.kind == KIND_STANDALONE_ICON2 {
            c.fileserver.kind = icon_core::network::ICON2.into();
            c.fileserver.printer = false;
        }
        // An ICON2 network's disk goes through Open Hard Disk once the network
        // is open: it may want a LEXICON or an ICON2 copy first.
        let later = if w.icon2() { disk.clone() } else { None };
        if !w.icon2() {
            c.fileserver.hard_disk = disk.map(|p| p.to_string_lossy().into_owned());
        }
        if let Err(e) = lib.save(&id, &c) {
            if w.first {
                self.new_network = Some(w);
                self.save_settings(); // the stand-in's file again
            }
            fx.push(alert("The network could not be saved", e));
            return;
        }
        if w.first {
            self.settings.set_up = true;
            let prefs = self.settings.prefs(&id, Vec::new());
            if let Err(e) = lib.save_prefs(&prefs) {
                eprintln!("preferences: {e}");
            }
            // Not switch_network: it would write the stand-in's file back.
            let (next, more) = Self::open(self.data_dir(), Some(id));
            self.become_network(next);
            fx.extend(more);
        } else {
            self.switch_network(&id, fx);
        }
        // A solo network on a disk with the system on it: set it up now.
        if w.kind == KIND_SOLO && w.disk() == DiskChoice::Existing {
            self.prepare_solo(fx);
        }
        if let Some(p) = later {
            match crate::model::disks::DiskFile::read(&p) {
                Ok(d) => self.open_hard_disk(d, fx),
                Err(e) => fx.push(alert("The hard disk image could not be opened", e)),
            }
        }
    }

    pub(super) fn network_action(&mut self, action: AppAction, fx: &mut Vec<Effect>) {
        match action {
            AppAction::OpenNetwork(id) => {
                if id != self.network_id {
                    self.switch_network(&id, fx);
                }
            }
            // While the first one is being asked for, that is the new network.
            AppAction::OpenNewNetwork if self.new_network.as_ref().is_some_and(|w| w.first) => {}
            AppAction::OpenNewNetwork if !self.settings.set_up => self.ask_first_network(),
            AppAction::OpenNewNetwork => {
                let n = self.networks().len() + 1;
                self.new_network = Some(NewNetwork { first: false, name: format!("Network {n}"), kind: KIND_ICON, workstations: 1, disk: 0, existing: None, ram_kb: self.ram_kb(), found: 0, address: String::new(), password: String::new(), join_icon2: false, named: false });
            }
            AppAction::CloseNewNetwork => self.new_network = None,
            AppAction::CancelNewNetwork => {
                if self.new_network.take().is_some_and(|w| w.first) {
                    self.settings.set_up = true; // skipped: the stand-in stays
                    self.save_settings();
                }
            }
            AppAction::NewNetworkSet { name, named, kind, workstations, disk, ram_kb } => {
                if let Some(w) = &mut self.new_network {
                    w.name = name;
                    w.named = named;
                    w.kind = kind;
                    w.workstations = workstations;
                    w.disk = disk;
                    w.ram_kb = ram_kb;
                }
            }
            AppAction::NewNetworkJoinSet { found, address, password, icon2 } => {
                if let Some(w) = &mut self.new_network {
                    w.found = found;
                    w.address = address;
                    w.password = password;
                    w.join_icon2 = icon2;
                }
            }
            AppAction::NewNetworkPickDisk => {
                let whose = if self.new_network.as_ref().is_some_and(|w| w.kind == KIND_STANDALONE_ICON2) { "ICON2" } else { "Fileserver" };
                fx.push(Effect::PickFile(PickSpec::open(PICK_EXISTING, format!("Choose the {whose}'s Hard Disk Image"))))
            }
            AppAction::CreateNetwork => {
                let Some(w) = self.new_network.clone() else { return };
                if w.joining() {
                    return self.create_network(None, fx);
                }
                match w.disk() {
                    d @ (DiskChoice::New64 | DiskChoice::New10) => {
                        let file = format!("{}.img", self.lib().new_id(&w.name));
                        let title = if d == DiskChoice::New64 { "Save the New 64 MB Hard Disk" } else { "Save the New 10 MB Hard Disk" };
                        fx.push(Effect::PickFile(PickSpec::save(PICK_NEW_DISK, title, file)));
                    }
                    DiskChoice::Existing => self.create_network(w.existing.clone(), fx),
                    DiskChoice::None => self.create_network(None, fx),
                }
            }
            AppAction::PrepareSolo => self.prepare_solo(fx),
            AppAction::HdDiskettes => self.toggle_hd_diskettes(fx),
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
                    "\n\nIt is the only network: you are asked what to set up in its place."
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
                message: "Every network, with its machines, settings and NVRAM, is deleted, and so are the app's preferences. The app starts again as it did the first time, asking what network to set up.\n\nDisk images, boot ROM files and printouts are not deleted.".into(),
                yes: "Reset".into(),
                destructive: true,
            })),
            _ => {}
        }
    }

    /// Set the hard disk up to start like a solo ICON: the patched kernel and
    /// the solo sys.init, originals kept beside them.
    /// Turn the fileserver's 1.2/1.44 MB diskette support on if it is off,
    /// off if it is on (release 5.00 disks only).
    pub(super) fn toggle_hd_diskettes(&mut self, fx: &mut Vec<Effect>) {
        let Some(d) = &self.hard_disk else { return };
        let mut img = icon_core::devices::wd1002::Disk::hard_auto(d.data.clone()).data;
        let result = icon_core::files::select(&img, 0).and_then(|off| {
            let on = icon_core::hd_diskettes::hd_diskettes(&mut img, off)
                .ok_or("This disk has no release 5.00 fileserver diskette driver (/boot/auxi/icon1_fd.auxi), so 1.44 MB diskettes can't be turned on.")?;
            icon_core::hd_diskettes::set_hd_diskettes(&mut img, off, !on).map(|done| (!on, done))
        });
        match result {
            Ok((on, done)) => match self.hard_disk.as_mut().map(|d| d.write(img)) {
                Some(Ok(())) => fx.push(Effect::Alert {
                    severity: crate::controller::Severity::Info,
                    title: if on { "1.44 MB diskettes are on".into() } else { "1.44 MB diskettes are off".into() },
                    message: if on {
                        format!("{done}.\n\nThe fileserver can now use 1.2 MB and 1.44 MB diskettes: New Blank 1.44 MB Diskette makes one, or format one on the ICON with  fdformat 2 +1440k  then  dinit 2.\n\nThis is an emulator extra: no real ICON has a high-density drive, so don't copy this disk to a real machine with it on. Click again to turn it off.")
                    } else {
                        format!("{done}.\n\nThe diskette driver is release 5.00's own again.")
                    },
                }),
                Some(Err(e)) => fx.push(alert("The disk image could not be saved", e)),
                None => {}
            },
            Err(e) => fx.push(alert("Can't change the diskette driver", e)),
        }
    }

    pub(super) fn prepare_solo(&mut self, fx: &mut Vec<Effect>) {
        let Some(d) = &self.hard_disk else { return };
        let mut img = icon_core::devices::wd1002::Disk::hard_auto(d.data.clone()).data;
        let mut undo = "copy /boot/hd_boot.orig over /boot/hd_boot and /config/sys.init.orig over /config/sys.init";
        let result = icon_core::files::select(&img, 0).and_then(|off| {
            if icon_core::solo::is_500(&mut img, off) {
                undo = "copy /sys/add_cache.orig over /sys/add_cache and take the first lines out of /config/user_fs_sys.init. Release 5.00 needs the 1 MB memory card";
            }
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
                        message: format!("{}.\n\nUndo: {undo}.", done.join(";\n")),
                    }),
                    Some(Err(e)) => fx.push(alert("The disk image could not be saved", e)),
                    None => {}
                }
            }
            Err(e) => fx.push(alert("Can't set this disk up for solo use", format!("{e}\n\nIt needs ICON system software 4.10.05 or 5.00 installed."))),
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
                let big = self.new_network.as_ref().is_some_and(|w| w.disk() == DiskChoice::New64);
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
                    self.become_network(next);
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
                    self.become_network(next);
                    fx.extend(more);
                    fx.push(Effect::Toast("Settings reset".into()));
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{Answer, Controller};
    use icon_core::network::FILESERVER;

    fn app(tag: &str) -> (AppController, PathBuf) {
        let dir = std::env::temp_dir().join(format!("icon-gui-newnet-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        a.apply(AppAction::CancelNewNetwork); // past the first launch
        (a, dir)
    }

    fn set(a: &mut AppController, id: &str, i: usize) {
        let act = a.value_action(id, ControlValue::Index(i)).unwrap();
        a.apply(act);
    }

    #[test]
    fn an_icon2_network_has_icon2_workstations_and_a_1_mb_fileserver() {
        let (mut a, dir) = app("icon2");
        a.apply(AppAction::OpenNewNetwork);
        set(&mut a, newnet::KIND, KIND_ICON2);
        let v = a.new_network().unwrap();
        let disk = v.fields.iter().find(|f| f.id == newnet::DISK).unwrap();
        assert!(matches!(&disk.kind, FieldKind::Choice { options, .. } if options.len() == 2), "an ICON2's disk can't be made here: {disk:?}");
        assert!(!v.fields.iter().any(|f| f.id == newnet::RAM), "the fileserver's memory is not a choice");
        set(&mut a, newnet::WORKSTATIONS, 1);
        set(&mut a, newnet::DISK, 1);
        a.apply(AppAction::CreateNetwork);
        assert_eq!(a.slots(), 3);
        assert!((1..3).all(|s| a.net.kind(s) == icon_core::network::ICON2));
        assert_eq!(a.machine_label(2), "ICON2 workstation 2");
        assert_eq!(a.ram_kb(), 1024);
        // Its sidebar menu offers ICON2s first, and ICONs.
        let m = a.network_menu(&a.network_id.clone());
        let labels: Vec<&str> = m.sections[1].iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["New Network…", "Add an ICON2 Workstation", "Add an ICON Workstation"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_standalone_icon2_is_one_icon2_on_its_disk_card() {
        let (mut a, dir) = app("standalone");
        a.apply(AppAction::OpenNewNetwork);
        set(&mut a, newnet::KIND, KIND_STANDALONE_ICON2);
        assert!(!a.new_network().unwrap().fields.iter().any(|f| f.id == newnet::WORKSTATIONS));
        // A release 5.00 disk that does not boot an ICON2 is offered a copy.
        // A release 5.00 disk whose boot_config has the Disk card's kernel (type 20).
        let mut disk = icon_core::lexicon::example_pc_disk();
        let off = icon_core::files::select(&disk, 0).unwrap();
        icon_core::files::write_file(&mut disk, off, "/config/boot_config", b"20  256 /boot/k1   1:/boot/auxi/a1\x1e", false, true, 0).unwrap();
        let orig = dir.join("five.img");
        std::fs::write(&orig, &disk).unwrap();
        a.apply(AppAction::Answer(Answer::Picked { purpose: PICK_EXISTING, paths: vec![orig.clone()] }));
        let fx = a.apply(AppAction::CreateNetwork);
        assert_eq!(a.slots(), 1);
        assert!(a.standalone_icon2());
        assert_eq!(a.machine_label(FILESERVER), "Standalone ICON2");
        assert!(a.enabled(&AppAction::AddIcon2Workstation) != Enabled::Yes);
        let nv = icon_core::icon2nv::from_bin(&a.net.nvram(FILESERVER)).unwrap();
        assert_eq!(icon_core::icon2nv::card(&nv), Some(icon_core::icon2::Variant::Disk));
        assert!(fx.iter().any(|e| matches!(e, Effect::Confirm(c) if c.title.contains("ICON2 copy"))), "{fx:?}");
        let fx = a.apply(AppAction::Answer(Answer::Confirmed { purpose: "hd-lexicon-copy", yes: true }));
        assert!(matches!(fx.as_slice(), [Effect::PickFile(p)] if p.file_name == "five-icon2.img"), "{fx:?}");
        let copy = dir.join("five-icon2.img");
        let fx = a.apply(AppAction::Answer(Answer::Picked { purpose: "hd-lexicon", paths: vec![copy.clone()] }));
        let out = std::fs::read(&copy).unwrap_or_default();
        assert!(icon_core::lexicon::boots_icon2(&out), "{fx:?}");
        assert_eq!(std::fs::read(&orig).unwrap(), disk, "the original is never changed");
        // Kept across a reopen.
        let id = a.network_id.clone();
        drop(a);
        let (a, _) = AppController::open(dir.clone(), Some(id));
        assert!(a.standalone_icon2() && a.slots() == 1);
        assert_eq!(a.hard_disk.as_ref().map(|d| d.path.clone()), Some(copy));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The first launch asks what to set up, and that is the only network;
    /// unanswered, it asks again; skipped, the ICON network stays.
    #[test]
    fn the_first_launch_sets_up_the_network_the_user_wants() {
        let dir = std::env::temp_dir().join(format!("icon-gui-first-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let start = || AppController::with_settings_file(dir.join("x")).0;
        assert!(start().new_network().is_some_and(|v| v.cancel == "Skip"));
        let mut a = start();
        a.apply(AppAction::CloseNewNetwork);
        let mut a = start();
        assert!(a.new_network().is_some(), "closed, not answered: asked again");
        a.apply(AppAction::OpenNewNetwork);
        assert_eq!(a.new_network().unwrap().cancel, "Skip", "New Network is the same question");
        set(&mut a, newnet::KIND, KIND_ICON2);
        set(&mut a, newnet::DISK, 1);
        a.apply(AppAction::CreateNetwork);
        assert!(a.new_network().is_none());
        let only = |a: &AppController| a.networks().into_iter().map(|n| (n.id, n.name)).collect::<Vec<_>>();
        assert_eq!(only(&a), [("default-network".to_string(), "Default network".to_string())]);
        assert_eq!((a.slots(), a.net.kind(1).as_str()), (2, icon_core::network::ICON2));
        let mut a = start();
        assert!(a.new_network().is_none(), "answered");
        assert_eq!(a.net.kind(1), icon_core::network::ICON2);

        // Under another name, after a reset; then the last network deleted, and skipped.
        a.apply(AppAction::ResetSettings);
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: CONFIRM_RESET, yes: true }));
        let name = a.value_action(newnet::NAME, ControlValue::Text("My ICON2".into())).unwrap();
        a.apply(name);
        set(&mut a, newnet::KIND, KIND_STANDALONE_ICON2);
        set(&mut a, newnet::DISK, 1);
        a.apply(AppAction::CreateNetwork);
        assert_eq!(only(&a), [("my-icon2".to_string(), "My ICON2".to_string())]);
        assert!(a.standalone_icon2());
        a.apply(AppAction::DeleteNetwork(a.network_id.clone()));
        a.apply(AppAction::Answer(Answer::Confirmed { purpose: CONFIRM_DELETE, yes: true }));
        assert!(a.new_network().is_some());
        a.apply(AppAction::CancelNewNetwork);
        let a = start();
        assert!(a.new_network().is_none(), "skipped");
        assert_eq!((only(&a).len(), a.net.kind(1).as_str()), (1, icon_core::network::ICON));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_icon2_added_to_an_icon_network_makes_it_an_icon2_network() {
        let (mut a, dir) = app("convert");
        let m = a.network_menu(&a.network_id.clone());
        assert!(!m.sections[1].iter().any(|e| e.id == cmd::ADD_ICON2_WORKSTATION), "an ICON network offers ICONs");
        let fx = a.apply(AppAction::AddIcon2Workstation);
        assert!(fx.iter().any(|e| matches!(e, Effect::Toast(t) if t.contains("ICON2 network"))), "{fx:?}");
        assert!(a.settings.icon2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
