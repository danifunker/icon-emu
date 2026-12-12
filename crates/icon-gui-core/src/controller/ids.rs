//! Stable widget ids. Each shell sets them as accessibility identifiers, so
//! scripts and tests find a control the same way on every platform.

pub const WINDOW: &str = "main.window";
pub const DISPLAY: &str = "main.display";
pub const STATUS: &str = "main.status";

/// A machine's row in the sidebar.
pub fn machine(slot: usize) -> String {
    format!("machine.{slot}")
}

/// A machine's NVRAM button.
pub fn nvram(slot: usize) -> String {
    format!("nvram.{slot}")
}

/// A network in the sidebar (clicking it opens it).
pub fn network(id: &str) -> String {
    format!("network.{id}")
}
/// A network's disclosure (fold its machines away, or show them).
pub fn network_toggle(id: &str) -> String {
    format!("network-toggle.{id}")
}
/// A machine of a network in the sidebar (opening that network if need be).
pub fn network_machine(id: &str, slot: usize) -> String {
    format!("netmachine.{id}.{slot}")
}
pub fn network_rename(id: &str) -> String {
    format!("network-rename.{id}")
}
pub fn network_delete(id: &str) -> String {
    format!("network-delete.{id}")
}

/// The New Network wizard.
pub mod newnet {
    pub const WINDOW: &str = "newnet.window";
    pub const NAME: &str = "newnet.name";
    pub const KIND: &str = "newnet.kind";
    pub const WORKSTATIONS: &str = "newnet.workstations";
    pub const DISK: &str = "newnet.disk";
    pub const DISK_PATH: &str = "newnet.disk-path";
    pub const PICK: &str = "newnet.pick";
    pub const RAM: &str = "newnet.ram";
    pub const CREATE: &str = "newnet.create";
    pub const FOUND: &str = "newnet.found";
    pub const ADDRESS: &str = "newnet.address";
    pub const PASSWORD: &str = "newnet.password";
    pub const JOIN_KIND: &str = "newnet.join-kind";
    pub const CANCEL: &str = "newnet.cancel";
}

/// A machine's Properties window.
pub fn properties(slot: usize) -> String {
    format!("props.{slot}")
}

/// A machine's power switch.
pub fn power(slot: usize) -> String {
    format!("power.{slot}")
}

pub mod cmd {
    pub const POWER: &str = "cmd.power";
    pub const ADD_WORKSTATION: &str = "cmd.add-workstation";
    pub const ADD_ICON2_WORKSTATION: &str = "cmd.add-icon2-workstation";
    pub const REMOVE_WORKSTATION: &str = "cmd.remove-workstation";
    pub const CAPTURE: &str = "cmd.capture";
    pub const OPEN_HARD_DISK: &str = "cmd.hd-open";
    pub const NEW_HARD_DISK_10: &str = "cmd.hd-new-10";
    pub const NEW_HARD_DISK_64: &str = "cmd.hd-new-64";
    pub const NEW_HARD_DISK_LARGE: &str = "cmd.hd-new-large";
    pub const SAVE_HARD_DISK_AS: &str = "cmd.hd-save-as";
    pub const DETACH_HARD_DISK: &str = "cmd.hd-detach";
    /// Show the image file in the Finder (Explorer, the file manager).
    pub const SHOW_HARD_DISK: &str = "cmd.hd-show";
    pub const INSERT_FLOPPY: &str = "cmd.fd-insert";
    pub const NEW_FLOPPY: &str = "cmd.fd-new";
    /// A blank 1.44 MB QNX diskette (an emulator extra; see HD_DISKETTES).
    pub const NEW_FLOPPY_1440: &str = "cmd.fd-new-1440";
    pub const SAVE_FLOPPY_AS: &str = "cmd.fd-save-as";
    pub const EJECT_FLOPPY: &str = "cmd.fd-eject";
    pub const SHOW_FLOPPY: &str = "cmd.fd-show";
    pub const CHOOSE_ROM: &str = "cmd.rom-choose";
    pub const BUNDLED_ROM: &str = "cmd.rom-bundled";
    pub const CHOOSE_ROM_FS: &str = "cmd.rom-fileserver";
    pub const CHOOSE_ROM_WS: &str = "cmd.rom-workstations";
    pub const SAME_ROM: &str = "cmd.rom-same";
    pub const RAM_512: &str = "cmd.ram-512";
    pub const RAM_1024: &str = "cmd.ram-1024";
    pub const SOUND: &str = "cmd.sound";
    pub const DELETE_NETWORK: &str = "cmd.network-delete";
    pub const RESET_SETTINGS: &str = "cmd.reset-settings";
    pub const FILES: &str = "cmd.files";
    pub const FILES_UP: &str = "files.up";
    pub const FILES_REFRESH: &str = "files.refresh";
    pub const FILES_EDIT: &str = "files.edit";
    pub const FILES_EXPORT: &str = "files.export";
    pub const FILES_IMPORT: &str = "files.import";
    pub const FILES_NEW_FOLDER: &str = "files.new-folder";
    pub const FILES_DELETE: &str = "files.delete";
    pub const FILES_OPEN_IMAGE: &str = "files.open-image";
    pub const FILES_CLOSE_IMAGE: &str = "files.close-image";
    pub const FILES_COPY: &str = "files.copy";
    pub const FILES_FIX_WATCOM: &str = "files.fix-watcom";
    pub const COPY_GO: &str = "copy.go";
    pub const COPY_CANCEL: &str = "copy.cancel";
    pub const COPY_REPLACE: &str = "copy.replace";
    pub const PRINTER: &str = "cmd.printer";
    pub const NVRAM: &str = "cmd.nvram";
    pub const NVRAM_LOAD: &str = "nvram.load";
    pub const NVRAM_SAVE: &str = "nvram.save";
    pub const NVRAM_RESET: &str = "nvram.reset";
    pub const TYPE_TEXT: &str = "cmd.type-text";
    pub const TYPE_STOP: &str = "typing.stop";
    /// Edit > Paste: the shell reads the clipboard and sends `AppAction::Paste`.
    pub const PASTE: &str = "cmd.paste";
    pub const FULL_SCREEN: &str = "cmd.full-screen";
    /// Draw the screen as the ICON's monitor shows it (a toggle).
    pub const REAL_MONITOR: &str = "cmd.real-monitor";
    /// Math Maze's and iPaint II's corrected colours (a toggle).
    pub const CORRECTED_COLOURS: &str = "cmd.corrected-colours";
    /// Properties, at the Display page.
    pub const DISPLAY: &str = "cmd.display";
    pub const COPY_SCREENSHOT: &str = "cmd.screenshot-copy";
    pub const SAVE_SCREENSHOT: &str = "cmd.screenshot-save";
    /// The machine's name and the time under each screenshot (a toggle).
    pub const SCREENSHOT_STAMP: &str = "cmd.screenshot-stamp";
    pub const SHOW_SCREENSHOTS: &str = "cmd.screenshots-show";
    /// Start or stop recording.
    pub const RECORD: &str = "cmd.record";
    pub const SHOW_RECORDING: &str = "cmd.recording-show";
    /// Properties of the selected machine.
    pub const PROPERTIES: &str = "cmd.properties";
    pub const FILES_OPEN: &str = "files.open";
    pub const NEW_NETWORK: &str = "cmd.new-network";
    pub const PREPARE_SOLO: &str = "cmd.prepare-solo";
    /// Turn the fileserver's 1.2/1.44 MB diskette support on or off.
    pub const HD_DISKETTES: &str = "cmd.hd-diskettes";
    pub const PRINT_SAVE_PDF: &str = "print.save-pdf";
    pub const PRINT_DELETE: &str = "print.delete";
    pub const PRINT_CLEAR: &str = "print.clear";
    pub const PRINT_RESTYLE: &str = "print.restyle";
    pub const PRINT_PREV: &str = "print.prev";
    pub const PRINT_NEXT: &str = "print.next";
    pub const PRINT_ONLINE: &str = "print.online";
    pub const PRINT_CLEAN: &str = "print.clean";
    pub const PRINT_GREEN_BAR: &str = "print.green-bar";
    pub const PRINT_WORN: &str = "print.worn";
    pub const PRINT_TRACTOR: &str = "print.tractor";
}

pub const PRINTER_WINDOW: &str = "printer.window";
pub const PRINTER_LIST: &str = "printer.list";
pub const PRINTER_PAGE: &str = "printer.page";

pub const FILES_WINDOW: &str = "files.window";
pub const FILES_TABLE: &str = "files.table";
pub const FILES_SOURCE: &str = "files.source";
pub const FILES_TREE: &str = "files.tree";
pub const COPY_DEST: &str = "copy.dest";
pub const COPY_DIR: &str = "copy.dir";
pub const EDITOR_NEWLINE: &str = "editor.newline";
pub const EDITOR_ACCENTS: &str = "editor.accents";
pub const EDITOR_UNDERLINE: &str = "editor.underline";
pub const EDITOR_WINDOW: &str = "editor.window";
pub const EDITOR_SAVE: &str = "editor.save";

pub const NVRAM_WINDOW: &str = "nvram.window";
pub const PROPERTIES_WINDOW: &str = "props.window";
pub const PROPERTIES_SECTIONS: &str = "props.sections";
/// The Memory choice in Properties.
pub const PROP_RAM: &str = "prop.ram";
/// Properties > Sharing (ARCNET over IP).
pub const SHARE_ON: &str = "share.on";
pub const SHARE_WHERE: &str = "share.where";
pub const SHARE_PORT: &str = "share.port";
pub const SHARE_PASSWORD: &str = "share.password";
pub const HUB_ADDRESS: &str = "hub.address";
pub const HUB_PASSWORD: &str = "hub.password";
pub const HUB_RECONNECT: &str = "hub.reconnect";
pub const HUB_TRUST: &str = "hub.trust";
/// An NVRAM field's control: `nvram.field.NAME` (loaders: `nvram.loader.KEY`).
pub fn nvram_field(name: &str) -> String {
    format!("nvram.field.{name}")
}
pub fn nvram_loader(key: &str) -> String {
    format!("nvram.loader.{key}")
}
/// An NVRAM word's field: `nvram.word.N`.
pub fn nvram_word(i: usize) -> String {
    format!("nvram.word.{i}")
}
pub const TYPING_WINDOW: &str = "typing.window";
pub const TYPING_TEXT: &str = "typing.text";
pub const TYPING_GO: &str = "typing.go";

/// Toolbar items that are menus, not commands.
pub mod toolbar {
    pub const KEYS: &str = "toolbar.keys";
    pub const DISKETTE: &str = "toolbar.diskette";
    pub const DISPLAY: &str = "toolbar.display";
}

/// The status bar's lights; clicking one does what `AppController::action_for` says.
pub mod light {
    pub const HARD_DISK: &str = "light.hard-disk";
    pub const DISKETTE: &str = "light.diskette";
    pub const PRINTER: &str = "light.printer";
    pub const NETWORK: &str = "light.network";
    pub const CAPTURE: &str = "light.capture";
    pub const TROUBLE: &str = "light.trouble";
    /// Only while recording; clicking it stops.
    pub const RECORDING: &str = "light.recording";
}
