//! The menu bar and the right-click menus. Every item that drives the
//! emulator carries a widget id; the controller says whether it is enabled
//! and checked (WM_INITMENUPOPUP), and a disabled item's reason shows in the
//! status bar while it is highlighted.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, GetKeyState, VK_CONTROL, VK_MENU, VK_RETURN, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

use icon_gui_core::controller::ids::cmd;
use icon_gui_core::controller::properties::{Menu, MenuEntry};

use crate::app;
use crate::win::{self, wide};

/// Help > About (not a controller command).
pub const ABOUT: &str = "app.about";
/// File > Exit.
pub const EXIT: &str = "app.exit";
/// Edit menu items for the focused text field.
const CUT: &str = "edit.cut";
const COPY: &str = "edit.copy";
const SELECT_ALL: &str = "edit.select-all";

/// A key combination: Ctrl, Shift, Alt and the virtual key.
#[derive(Clone, Copy)]
struct Keys(bool, bool, bool, u16);

enum Item {
    /// Title, widget id, shortcut.
    Cmd(&'static str, &'static str, Option<Keys>),
    Sep,
}

const fn ctrl(k: u8) -> Option<Keys> {
    Some(Keys(true, false, false, k as u16))
}
const fn ctrl_shift(k: u8) -> Option<Keys> {
    Some(Keys(true, true, false, k as u16))
}

fn menus() -> Vec<(&'static str, Vec<Item>)> {
    use Item::{Cmd, Sep};
    vec![
        (
            "&File",
            vec![
                Cmd("&New Network…", cmd::NEW_NETWORK, ctrl(b'N')),
                Cmd("&Delete This Network…", cmd::DELETE_NETWORK, None),
                Sep,
                Cmd("&Open Hard Disk Image…", cmd::OPEN_HARD_DISK, ctrl(b'O')),
                Cmd("New 10 MB Hard Disk (blank)…", cmd::NEW_HARD_DISK_10, None),
                Cmd("New 64 MB Hard Disk (factory-formatted)…", cmd::NEW_HARD_DISK_64, None),
                Cmd("New 256 MB Hard Disk (release 5.00, empty)…", cmd::NEW_HARD_DISK_LARGE, None),
                Cmd("Save a Copy of the Hard Disk…", cmd::SAVE_HARD_DISK_AS, None),
                Cmd("Detach Hard Disk", cmd::DETACH_HARD_DISK, None),
                Sep,
                Cmd("&Insert Diskette…", cmd::INSERT_FLOPPY, None),
                Cmd("New Blank Diskette…", cmd::NEW_FLOPPY, None),
                Cmd("New Blank 1.44 MB Diskette…", cmd::NEW_FLOPPY_1440, None),
                Cmd("Save a Copy of the Diskette…", cmd::SAVE_FLOPPY_AS, None),
                Cmd("&Eject Diskette", cmd::EJECT_FLOPPY, ctrl(b'E')),
                Sep,
                Cmd("&Files on the Disks…", cmd::FILES, ctrl_shift(b'F')),
                Cmd("&Printer and Printouts…", cmd::PRINTER, ctrl_shift(b'P')),
                Sep,
                Cmd("&Reset All Settings…", cmd::RESET_SETTINGS, None),
                Sep,
                Cmd("E&xit", EXIT, None),
            ],
        ),
        (
            "&Edit",
            vec![
                Cmd("Cu&t", CUT, ctrl(b'X')),
                Cmd("&Copy", COPY, ctrl(b'C')),
                Cmd("&Paste", cmd::PASTE, ctrl(b'V')),
                Cmd("Select &All", SELECT_ALL, ctrl(b'A')),
                Sep,
                Cmd("&Type Text…", cmd::TYPE_TEXT, ctrl(b'T')),
            ],
        ),
        (
            "&Machine",
            vec![
                Cmd("&Power On", cmd::POWER, ctrl(b'P')),
                Cmd("&Capture Keyboard and Mouse", cmd::CAPTURE, ctrl(b'K')),
                Cmd("&Full Screen", cmd::FULL_SCREEN, Some(Keys(true, false, true, b'F' as u16))),
                Cmd("Real &Monitor Look", cmd::REAL_MONITOR, None),
                Cmd("Corrected Colours (Math Maze, iPaint II)", cmd::CORRECTED_COLOURS, None),
                Cmd("&NVRAM Settings…", cmd::NVRAM, None),
                Cmd("P&roperties…", cmd::PROPERTIES, ctrl(b'I')),
                Sep,
                Cmd("Copy Screensho&t", cmd::COPY_SCREENSHOT, ctrl_shift(b'C')),
                Cmd("Sa&ve Screenshot", cmd::SAVE_SCREENSHOT, ctrl_shift(b'S')),
                Cmd("Show Screenshots", cmd::SHOW_SCREENSHOTS, None),
                Cmd("Name and Time on Screenshots", cmd::SCREENSHOT_STAMP, None),
                Cmd("Start Recor&ding", cmd::RECORD, ctrl_shift(b'R')),
                Cmd("Show &Last Recording", cmd::SHOW_RECORDING, None),
                Sep,
                Cmd("&Add Workstation", cmd::ADD_WORKSTATION, None),
                Cmd("Add ICON&2 Workstation (release 5.00)", cmd::ADD_ICON2_WORKSTATION, None),
                Cmd("&Remove Last Workstation", cmd::REMOVE_WORKSTATION, None),
                Sep,
                Cmd("Choose &Boot ROM…", cmd::CHOOSE_ROM, None),
                Cmd("Choose the Fileserver's Boot ROM…", cmd::CHOOSE_ROM_FS, None),
                Cmd("Choose the Workstations' Boot ROM…", cmd::CHOOSE_ROM_WS, None),
                Cmd("Use the Same Boot ROM for Every Machine", cmd::SAME_ROM, None),
                Cmd("Use the Built-in Boot ROM", cmd::BUNDLED_ROM, None),
                Sep,
                Cmd("Memory: 512 KB", cmd::RAM_512, None),
                Cmd("Memory: 1 MB (CEMCORP upgrade card)", cmd::RAM_1024, None),
                Sep,
                Cmd("&Sound", cmd::SOUND, None),
            ],
        ),
        ("&Help", vec![Cmd("&About ICON Emulator", ABOUT, None)]),
    ]
}

thread_local! {
    /// Menu command numbers to widget ids (index + FIRST).
    static IDS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Disabled reasons by command number, for the status bar.
    static REASONS: RefCell<std::collections::HashMap<u32, String>> = RefCell::default();
}

const FIRST: u32 = 1000;

fn number(id: &str) -> u32 {
    IDS.with(|ids| {
        let mut ids = ids.borrow_mut();
        if let Some(i) = ids.iter().position(|x| x == id) {
            return FIRST + i as u32;
        }
        ids.push(id.to_string());
        FIRST + ids.len() as u32 - 1
    })
}

/// The widget id of a menu command number.
pub fn id_of(n: u32) -> Option<String> {
    IDS.with(|ids| ids.borrow().get(n.checked_sub(FIRST)? as usize).cloned())
}

fn shortcut_text(k: Keys) -> String {
    let mut s = String::new();
    if k.0 {
        s += "Ctrl+";
    }
    if k.2 {
        s += "Alt+";
    }
    if k.1 {
        s += "Shift+";
    }
    s.push(k.3 as u8 as char);
    s
}

/// The menu bar.
pub fn bar() -> HMENU {
    unsafe {
        let bar = CreateMenu().unwrap_or_default();
        for (title, items) in menus() {
            let m = CreatePopupMenu().unwrap_or_default();
            for it in items {
                match it {
                    Item::Cmd(t, id, keys) => {
                        let mut label = t.to_string();
                        if let Some(k) = keys {
                            label = format!("{label}\t{}", shortcut_text(k));
                        }
                        if id == cmd::FULL_SCREEN {
                            label += " / Alt+Enter";
                        }
                        let w = wide(&label);
                        let _ = AppendMenuW(m, MF_STRING, number(id) as usize, win::pcwstr(&w));
                    }
                    Item::Sep => {
                        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
                    }
                }
            }
            let w = wide(title);
            let _ = AppendMenuW(bar, MF_POPUP, m.0 as usize, win::pcwstr(&w));
        }
        bar
    }
}

/// The label with the key that picks it in the Machine menu.
fn mnemonic(label: &str) -> String {
    label.replacen("Power", "&Power", 1).replacen("Recording", "Recor&ding", 1)
}

/// WM_INITMENUPOPUP: each item enabled and checked as the controller says.
pub fn init_popup(menu: HMENU) {
    unsafe {
        let n = GetMenuItemCount(Some(menu));
        for i in 0..n.max(0) {
            let cmd_n = GetMenuItemID(menu, i);
            if cmd_n == u32::MAX {
                continue;
            }
            let Some(id) = id_of(cmd_n) else { continue };
            let (enabled, checked) = match id.as_str() {
                ABOUT | EXIT => (icon_gui_core::controller::Enabled::Yes, false),
                CUT | COPY | SELECT_ALL => (edit_enabled(), false),
                cmd::PASTE => (
                    if edit_focused().is_some() {
                        icon_gui_core::controller::Enabled::Yes
                    } else {
                        icon_gui_core::controller::Enabled::when(
                            app::with(|s| s.app.is_on(s.app.selected())).unwrap_or(false),
                            || "Power the machine on first".into(),
                        )
                    },
                    false,
                ),
                _ => app::state_of(&id),
            };
            // "Power On" or "Power Off": the label says it, no check mark.
            let label = app::with(|s| s.app.menu_label(&id)).flatten();
            let checked = checked && label.is_none();
            if let Some(l) = label {
                let keys = menus().into_iter().flat_map(|(_, items)| items).find_map(|it| match it {
                    Item::Cmd(_, i, Some(k)) if i == id => Some(shortcut_text(k)),
                    _ => None,
                });
                let mut w = wide(&format!("{}{}", mnemonic(l), keys.map(|k| format!("\t{k}")).unwrap_or_default()));
                let info = MENUITEMINFOW { cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_STRING, dwTypeData: windows::core::PWSTR(w.as_mut_ptr()), ..Default::default() };
                let _ = SetMenuItemInfoW(menu, cmd_n, false, &info);
            }
            let _ = EnableMenuItem(menu, cmd_n, if enabled.is_yes() { MF_ENABLED } else { MF_GRAYED });
            let _ = CheckMenuItem(menu, cmd_n, if checked { MF_CHECKED.0 } else { MF_UNCHECKED.0 });
            REASONS.with(|r| {
                let mut r = r.borrow_mut();
                match enabled.reason() {
                    Some(why) => r.insert(cmd_n, why.to_string()),
                    None => r.remove(&cmd_n),
                };
            });
        }
    }
}

/// WM_MENUSELECT: why the highlighted item is disabled, if it is.
pub fn reason(cmd_n: u32) -> Option<String> {
    REASONS.with(|r| r.borrow().get(&cmd_n).cloned())
}

/// The edit control with the keyboard, if one has it.
fn edit_focused() -> Option<HWND> {
    let f = unsafe { GetFocus() };
    if f.0.is_null() {
        return None;
    }
    let mut buf = [0u16; 16];
    let n = unsafe { GetClassNameW(f, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n]).eq_ignore_ascii_case("edit").then_some(f)
}

fn edit_enabled() -> icon_gui_core::controller::Enabled {
    icon_gui_core::controller::Enabled::when(edit_focused().is_some(), || "No text field has the keyboard".into())
}

/// A menu command by number (WM_COMMAND from a menu).
pub fn command(n: u32) {
    let Some(id) = id_of(n) else { return };
    match id.as_str() {
        CUT | COPY | SELECT_ALL => {
            if let Some(e) = edit_focused() {
                match id.as_str() {
                    CUT => win::send(e, WM_CUT, 0, 0),
                    COPY => win::send(e, WM_COPY, 0, 0),
                    _ => win::send(e, 0x00B1 /* EM_SETSEL */, 0, -1),
                };
            }
        }
        cmd::PASTE => {
            if let Some(e) = edit_focused() {
                win::send(e, WM_PASTE, 0, 0);
            } else {
                app::post(app::paste_clipboard);
            }
        }
        _ => app::post(move || app::command(&id)),
    }
}

/// A menu shortcut, before the message is dispatched: only while the main
/// window (or full screen) is in front, and never while the ICON has the
/// keyboard and mouse. Alt+Enter and Ctrl+Alt+F toggle full screen.
pub fn shortcut(msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return false;
    }
    if msg.lParam.0 as u32 & (1 << 30) != 0 {
        // A held key repeating: not a new press.
        return false;
    }
    let Some(main) = app::main_hwnd() else { return false };
    let top = win::top_of(msg.hwnd);
    let full = app::full_screen();
    if top != main && !(full && crate::display::owns_keyboard(msg.hwnd)) {
        return false;
    }
    if app::captured() || app::in_modal() {
        return false;
    }
    let down = |vk: u16| unsafe { GetKeyState(vk as i32) } < 0;
    let (c, s, a) = (down(VK_CONTROL.0), down(VK_SHIFT.0), down(VK_MENU.0));
    let vk = msg.wParam.0 as u16;
    let on_screen = crate::display::owns_keyboard(msg.hwnd);
    let id: Option<String> = if a && !c && !s && vk == VK_RETURN.0 {
        Some(cmd::FULL_SCREEN.into())
    } else if full {
        (c && a && !s && vk == b'F' as u16).then(|| cmd::FULL_SCREEN.into())
    } else {
        let mut found = None;
        for (_, items) in menus() {
            for it in items {
                if let Item::Cmd(_, id, Some(k)) = it {
                    if k.0 == c && k.1 == s && k.2 == a && k.3 == vk {
                        found = Some(id.to_string());
                    }
                }
            }
        }
        // Cut, Copy, Paste and Select All belong to the text fields; on the
        // screen only Paste means something (type the clipboard).
        match found.as_deref() {
            Some(CUT | COPY | SELECT_ALL) => None,
            Some(cmd::PASTE) if !on_screen => None,
            _ => found,
        }
    };
    let Some(id) = id else { return false };
    if on_screen {
        let fx = app::with(|s| crate::display::shortcut_taken(&mut s.app)).unwrap_or_default();
        app::run_effects(fx);
    }
    app::post(move || app::command(&id));
    true
}

/// A right-click menu from the controller's model, at `pt` (screen
/// coordinates); the chosen entry is carried out.
pub fn popup(model: &Menu, pt: POINT, owner: HWND) {
    unsafe {
        let m = CreatePopupMenu().unwrap_or_default();
        let add = |menu: HMENU, e: &MenuEntry| {
            let mut flags = MF_STRING;
            if !e.enabled.is_yes() {
                flags |= MF_GRAYED;
            }
            if e.checked {
                flags |= MF_CHECKED;
            }
            let w = wide(&e.label);
            let n = number(&e.id);
            let _ = AppendMenuW(menu, flags, n as usize, win::pcwstr(&w));
            if let Some(why) = e.enabled.reason() {
                REASONS.with(|r| r.borrow_mut().insert(n, why.to_string()));
            }
        };
        for (i, section) in model.sections.iter().enumerate() {
            if i > 0 {
                let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
            }
            for e in section {
                add(m, e);
            }
        }
        for (title, entries) in &model.submenus {
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
            let sub = CreatePopupMenu().unwrap_or_default();
            for e in entries {
                add(sub, e);
            }
            let w = wide(title);
            let _ = AppendMenuW(m, MF_POPUP, sub.0 as usize, win::pcwstr(&w));
        }
        let _ = SetForegroundWindow(owner);
        let chosen = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY).0, pt.x, pt.y, owner, None);
        let _ = DestroyMenu(m);
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        if chosen.0 != 0 {
            if let Some(id) = id_of(chosen.0 as u32) {
                app::post(move || app::command(&id));
            }
        }
    }
}

/// A toolbar drop-down (Keys, Diskette): (title, widget id) pairs, an empty
/// title a separator; enabled and checked from the controller.
pub fn dropdown(items: &[(String, String)], pt: POINT, owner: HWND) {
    let mut model = Menu::default();
    let mut section = Vec::new();
    for (title, id) in items {
        if title.is_empty() {
            model.sections.push(std::mem::take(&mut section));
            continue;
        }
        let (enabled, checked) = if id.starts_with("key.") {
            (
                icon_gui_core::controller::Enabled::when(app::with(|s| s.app.is_on(s.app.selected())).unwrap_or(false), || "Power it on first".into()),
                app::state_of(id).1,
            )
        } else {
            app::state_of(id)
        };
        section.push(MenuEntry { id: id.clone(), label: title.clone(), enabled, checked });
    }
    model.sections.push(section);
    popup(&model, pt, owner);
}
