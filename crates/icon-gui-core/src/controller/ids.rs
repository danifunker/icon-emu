//! Stable widget ids. Each shell sets them as accessibility identifiers, so
//! scripts and tests find a control the same way on every platform.

pub const WINDOW: &str = "main.window";
pub const DISPLAY: &str = "main.display";
pub const STATUS: &str = "main.status";

/// A machine's row in the sidebar.
pub fn machine(slot: usize) -> String {
    format!("machine.{slot}")
}

/// A machine's power switch.
pub fn power(slot: usize) -> String {
    format!("power.{slot}")
}

pub mod cmd {
    pub const POWER: &str = "cmd.power";
    pub const ADD_WORKSTATION: &str = "cmd.add-workstation";
    pub const REMOVE_WORKSTATION: &str = "cmd.remove-workstation";
    pub const CAPTURE: &str = "cmd.capture";
    pub const OPEN_HARD_DISK: &str = "cmd.hd-open";
    pub const NEW_HARD_DISK_10: &str = "cmd.hd-new-10";
    pub const NEW_HARD_DISK_64: &str = "cmd.hd-new-64";
    pub const SAVE_HARD_DISK_AS: &str = "cmd.hd-save-as";
    pub const DETACH_HARD_DISK: &str = "cmd.hd-detach";
    pub const INSERT_FLOPPY: &str = "cmd.fd-insert";
    pub const NEW_FLOPPY: &str = "cmd.fd-new";
    pub const SAVE_FLOPPY_AS: &str = "cmd.fd-save-as";
    pub const EJECT_FLOPPY: &str = "cmd.fd-eject";
    pub const CHOOSE_ROM: &str = "cmd.rom-choose";
    pub const BUNDLED_ROM: &str = "cmd.rom-bundled";
    pub const RAM_512: &str = "cmd.ram-512";
    pub const RAM_1024: &str = "cmd.ram-1024";
    pub const SOUND: &str = "cmd.sound";
}
