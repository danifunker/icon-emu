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
    /// A standard AppKit action sent down the responder chain.
    Std(&'static str, Sel, &'static str),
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
        Item::Std(title, action, key) => unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(*action), &ns(key)) },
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

pub fn install(mtm: MainThreadMarker, target: &Target) {
    use Item::{Cmd, Sep, Std};
    let bar = NSMenu::new(mtm);
    let app = submenu(
        mtm,
        target,
        &bar,
        "ICON Emulator",
        &[
            Std("About ICON Emulator", sel!(orderFrontStandardAboutPanel:), ""),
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
            Cmd("Open Hard Disk Image…", cmd::OPEN_HARD_DISK, "o"),
            Cmd("New 10 MB Hard Disk (blank)…", cmd::NEW_HARD_DISK_10, ""),
            Cmd("New 64 MB Hard Disk (factory-formatted)…", cmd::NEW_HARD_DISK_64, ""),
            Cmd("Save a Copy of the Hard Disk…", cmd::SAVE_HARD_DISK_AS, ""),
            Cmd("Detach Hard Disk", cmd::DETACH_HARD_DISK, ""),
            Sep,
            Cmd("Insert Diskette…", cmd::INSERT_FLOPPY, "i"),
            Cmd("New Blank Diskette…", cmd::NEW_FLOPPY, ""),
            Cmd("Save a Copy of the Diskette…", cmd::SAVE_FLOPPY_AS, ""),
            Cmd("Eject Diskette", cmd::EJECT_FLOPPY, "e"),
            Sep,
            Std("Close Window", sel!(performClose:), "w"),
        ],
    );
    submenu(
        mtm,
        target,
        &bar,
        "Machine",
        &[
            Cmd("Power On or Off", cmd::POWER, "p"),
            Cmd("Capture Keyboard and Mouse", cmd::CAPTURE, "k"),
            Sep,
            Cmd("Add Workstation", cmd::ADD_WORKSTATION, ""),
            Cmd("Remove Last Workstation", cmd::REMOVE_WORKSTATION, ""),
            Sep,
            Cmd("Choose Boot ROM…", cmd::CHOOSE_ROM, ""),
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
