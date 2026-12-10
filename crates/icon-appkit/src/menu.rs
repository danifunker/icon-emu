//! The menu bar. Every item that drives the emulator carries a widget id and
//! reports to the shared target; the controller says whether it is enabled
//! and checked (`validateMenuItem:`).

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{sel, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem, NSUserInterfaceItemIdentification};

use icon_gui_core::controller::ids::cmd;

use crate::ui::{ns, Target};

enum Item {
    /// A controller command: title, widget id, key equivalent.
    Cmd(&'static str, &'static str, &'static str),
    /// The same with Control held too.
    CmdCtrl(&'static str, &'static str, &'static str),
    /// A standard AppKit action sent down the responder chain.
    Std(&'static str, Sel, &'static str),
    /// An action of the shell's own, sent to the shared target.
    Own(&'static str, Sel, &'static str),
    Sep,
}

fn item(mtm: MainThreadMarker, target: &Target, it: &Item) -> Retained<NSMenuItem> {
    match it {
        Item::Cmd(title, id, key) => {
            let m = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(sel!(act:)), &ns(key)) };
            unsafe { m.setTarget(Some(target)) };
            m.setIdentifier(Some(&ns(id)));
            m
        }
        Item::CmdCtrl(title, id, key) => {
            let m = item(mtm, target, &Item::Cmd(title, id, key));
            m.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Control);
            m
        }
        Item::Std(title, action, key) => unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(*action), &ns(key)) },
        Item::Own(title, action, key) => {
            let m = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(*action), &ns(key)) };
            unsafe { m.setTarget(Some(target)) };
            m
        }
        Item::Sep => NSMenuItem::separatorItem(mtm),
    }
}

fn submenu(mtm: MainThreadMarker, target: &Target, bar: &NSMenu, title: &str, items: &[Item]) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(mtm.alloc(), &ns(title));
    for it in items {
        menu.addItem(&item(mtm, target, it));
    }
    let host = NSMenuItem::new(mtm);
    host.setSubmenu(Some(&menu));
    bar.addItem(&host);
    menu
}

/// A shell-drawn menu from the controller's model (right-click menus):
/// sections between separators, then submenus. Entries are enabled as the
/// model says, not by validation.
pub fn build(mtm: MainThreadMarker, target: &Target, model: &icon_gui_core::controller::properties::Menu) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    fill(mtm, target, &menu, model);
    menu
}

/// Put `model`'s entries into `menu` (emptied first).
pub fn fill(mtm: MainThreadMarker, target: &Target, menu: &NSMenu, model: &icon_gui_core::controller::properties::Menu) {
    use icon_gui_core::controller::properties::MenuEntry;
    menu.removeAllItems();
    menu.setAutoenablesItems(false);
    let entry = |e: &MenuEntry| {
        let action = if e.id.starts_with("key.") { sel!(strip:) } else { sel!(act:) };
        let it = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(&e.label), Some(action), &ns("")) };
        unsafe { it.setTarget(Some(target)) };
        it.setIdentifier(Some(&ns(&e.id)));
        it.setEnabled(e.enabled.is_yes());
        if let Some(why) = e.enabled.reason() {
            it.setToolTip(Some(&ns(why)));
        }
        if e.checked {
            it.setState(objc2_app_kit::NSControlStateValueOn);
        }
        it
    };
    for (i, section) in model.sections.iter().enumerate() {
        if i > 0 {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        for e in section {
            menu.addItem(&entry(e));
        }
    }
    for (title, entries) in &model.submenus {
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let sub = NSMenu::initWithTitle(mtm.alloc(), &ns(title));
        sub.setAutoenablesItems(false);
        for e in entries {
            sub.addItem(&entry(e));
        }
        let host = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), None, &ns("")) };
        host.setSubmenu(Some(&sub));
        menu.addItem(&host);
    }
}

pub fn install(mtm: MainThreadMarker, target: &Target) {
    use Item::{Cmd, CmdCtrl, Own, Sep, Std};
    let bar = NSMenu::new(mtm);
    let app = submenu(
        mtm,
        target,
        &bar,
        "ICON Emulator",
        &[
            Own("About ICON Emulator", sel!(about:), ""),
            Sep,
            Std("Hide ICON Emulator", sel!(hide:), "h"),
            Std("Hide Others", sel!(hideOtherApplications:), "h"),
            Std("Show All", sel!(unhideAllApplications:), ""),
            Sep,
            Std("Quit ICON Emulator", sel!(terminate:), "q"),
        ],
    );
    // Hide Others is Option-Command-H.
    if let Some(others) = app.itemAtIndex(3) {
        others.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    }
    submenu(
        mtm,
        target,
        &bar,
        "File",
        &[
            Cmd("New Network…", cmd::NEW_NETWORK, "n"),
            Cmd("Delete This Network…", cmd::DELETE_NETWORK, ""),
            Sep,
            Cmd("Open Hard Disk Image…", cmd::OPEN_HARD_DISK, "o"),
            Cmd("New 10 MB Hard Disk (blank)…", cmd::NEW_HARD_DISK_10, ""),
            Cmd("New 64 MB Hard Disk (factory-formatted)…", cmd::NEW_HARD_DISK_64, ""),
            Cmd("New 256 MB Hard Disk (release 5.00, empty)…", cmd::NEW_HARD_DISK_LARGE, ""),
            Cmd("Save a Copy of the Hard Disk…", cmd::SAVE_HARD_DISK_AS, ""),
            Cmd("Detach Hard Disk", cmd::DETACH_HARD_DISK, ""),
            Sep,
            Cmd("Insert Diskette…", cmd::INSERT_FLOPPY, ""),
            Cmd("New Blank Diskette…", cmd::NEW_FLOPPY, ""),
            Cmd("New Blank 1.44 MB Diskette…", cmd::NEW_FLOPPY_1440, ""),
            Cmd("Save a Copy of the Diskette…", cmd::SAVE_FLOPPY_AS, ""),
            Cmd("Eject Diskette", cmd::EJECT_FLOPPY, "e"),
            Sep,
            Cmd("Files on the Disks…", cmd::FILES, "F"),
            Cmd("Printer and Printouts…", cmd::PRINTER, "P"),
            Sep,
            Cmd("Reset All Settings…", cmd::RESET_SETTINGS, ""),
            Sep,
            Std("Close Window", sel!(performClose:), "w"),
        ],
    );
    submenu(
        mtm,
        target,
        &bar,
        "Edit",
        &[
            Std("Cut", sel!(cut:), "x"),
            Std("Copy", sel!(copy:), "c"),
            Std("Paste", sel!(paste:), "v"),
            Std("Select All", sel!(selectAll:), "a"),
            Sep,
            Cmd("Type Text…", cmd::TYPE_TEXT, "t"),
        ],
    );
    submenu(
        mtm,
        target,
        &bar,
        "Machine",
        &[
            Cmd("Power On", cmd::POWER, "p"),
            Cmd("Capture Keyboard and Mouse", cmd::CAPTURE, "k"),
            CmdCtrl("Full Screen", cmd::FULL_SCREEN, "f"),
            Cmd("Real Monitor Look", cmd::REAL_MONITOR, ""),
            Cmd("Corrected Colours (Math Maze, iPaint II)", cmd::CORRECTED_COLOURS, ""),
            Cmd("NVRAM Settings…", cmd::NVRAM, ""),
            Cmd("Properties…", cmd::PROPERTIES, "i"),
            Sep,
            Cmd("Copy Screenshot", cmd::COPY_SCREENSHOT, "C"),
            Cmd("Save Screenshot", cmd::SAVE_SCREENSHOT, "S"),
            Cmd("Show Screenshots in Finder", cmd::SHOW_SCREENSHOTS, ""),
            Cmd("Name and Time on Screenshots", cmd::SCREENSHOT_STAMP, ""),
            Cmd("Start Recording", cmd::RECORD, "R"),
            Cmd("Show Last Recording in Finder", cmd::SHOW_RECORDING, ""),
            Sep,
            Cmd("Add Workstation", cmd::ADD_WORKSTATION, ""),
            Cmd("Add ICON2 Workstation (release 5.00)", cmd::ADD_ICON2_WORKSTATION, ""),
            Cmd("Remove Last Workstation", cmd::REMOVE_WORKSTATION, ""),
            Sep,
            Cmd("Choose Boot ROM…", cmd::CHOOSE_ROM, ""),
            Cmd("Choose the Fileserver's Boot ROM…", cmd::CHOOSE_ROM_FS, ""),
            Cmd("Choose the Workstations' Boot ROM…", cmd::CHOOSE_ROM_WS, ""),
            Cmd("Use the Same Boot ROM for Every Machine", cmd::SAME_ROM, ""),
            Cmd("Use the Built-in Boot ROM", cmd::BUNDLED_ROM, ""),
            Sep,
            Cmd("Memory: 512 KB", cmd::RAM_512, ""),
            Cmd("Memory: 1 MB (CEMCORP upgrade card)", cmd::RAM_1024, ""),
            Sep,
            Cmd("Sound", cmd::SOUND, ""),
        ],
    );
    let window = submenu(
        mtm,
        target,
        &bar,
        "Window",
        &[Std("Minimize", sel!(performMiniaturize:), "m"), Std("Zoom", sel!(performZoom:), "")],
    );
    let app_ns = NSApplication::sharedApplication(mtm);
    app_ns.setMainMenu(Some(&bar));
    app_ns.setWindowsMenu(Some(&window));
}
