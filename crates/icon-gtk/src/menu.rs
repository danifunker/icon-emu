//! The application menu and the right-click menus.
//!
//! GNOME has no menu bar: the application menu (`chrome::menu_bar`, the same
//! File, Edit, Machine, View and Help as on Windows) lives in the header
//! bar's primary menu, as `gio::Menu` submenus. Each item runs one
//! `GSimpleAction` of its own, greyed out from the controller's
//! `AppController::state` and checked from `checked`, and its shortcut is a
//! GTK accelerator, switched off while the ICON has the keyboard.
//!
//! Right-click menus and the toolbar's drop-downs are popovers built from
//! the controller's `Menu` model: a button per entry, its widget id as its
//! name, and a disabled entry's reason as its tooltip.

use std::cell::RefCell;
use std::collections::HashMap;

use adw::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use libadwaita as adw;

use icon_gui_core::controller::app::AppController;
use icon_gui_core::controller::chrome::{app_menu, menu_bar, Glyph, MenuItem, Shortcut};
use icon_gui_core::controller::ids::cmd;
use icon_gui_core::controller::properties::{Menu, MenuEntry};
use icon_gui_core::controller::Enabled;

use crate::app;

struct Action {
    name: String,
    action: gio::SimpleAction,
    accels: Vec<String>,
}

thread_local! {
    /// command id -> its action.
    static ACTIONS: RefCell<HashMap<String, Action>> = RefCell::default();
}

fn action_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect()
}

/// A shortcut as GTK writes an accelerator.
fn accel(s: Shortcut) -> String {
    let mut a = String::from("<Primary>");
    if s.alt {
        a += "<Alt>";
    }
    if s.shift {
        a += "<Shift>";
    }
    if s.key == '\n' {
        a += "Return";
    } else {
        a.push(s.key.to_ascii_lowercase());
    }
    a
}

/// Register the action for every item of the application menu, with its
/// shortcut. Cut, Copy and Select All have none of ours: the text fields
/// have their own, and on the screen Ctrl+C and the rest are the ICON's.
pub fn install(app: &adw::Application) {
    for m in menu_bar() {
        for it in m.items {
            let (id, shortcut, check) = match it {
                MenuItem::Command { id, shortcut, check, .. } => (id, shortcut, check),
                MenuItem::Separator => continue,
            };
            let name = action_name(id);
            let action = if check { gio::SimpleAction::new_stateful(&name, None, &false.to_variant()) } else { gio::SimpleAction::new(&name, None) };
            let owned = id.to_string();
            action.connect_activate(move |_, _| app::menu_command(&owned));
            app.add_action(&action);
            let mut accels: Vec<String> = match (id, shortcut) {
                (app_menu::CUT | app_menu::COPY | app_menu::SELECT_ALL, _) => Vec::new(),
                (_, Some(s)) => vec![accel(s)],
                (_, None) => Vec::new(),
            };
            // Alt+Enter toggles full screen too, as on Windows.
            if id == cmd::FULL_SCREEN {
                accels.push("<Alt>Return".into());
            }
            ACTIONS.with(|a| a.borrow_mut().insert(id.to_string(), Action { name, action, accels }));
        }
    }
    shortcuts(true);
}

/// The primary menu: the application menu's menus as submenus.
pub fn primary() -> gio::Menu {
    let menu = gio::Menu::new();
    for m in menu_bar() {
        let sub = gio::Menu::new();
        let mut section = gio::Menu::new();
        for it in m.items {
            match it {
                MenuItem::Separator => {
                    sub.append_section(None, &section);
                    section = gio::Menu::new();
                }
                MenuItem::Command { label, id, .. } => {
                    let item = gio::MenuItem::new(Some(label), Some(&format!("app.{}", action_name(id))));
                    section.append_item(&item);
                }
            }
        }
        sub.append_section(None, &section);
        menu.append_submenu(Some(m.title), &sub);
    }
    menu
}

/// The application's shortcuts on or off (off while the ICON has the keyboard).
pub fn shortcuts(on: bool) {
    let Some(gapp) = app::application() else { return };
    ACTIONS.with(|a| {
        for act in a.borrow().values() {
            let accels: Vec<&str> = if on { act.accels.iter().map(String::as_str).collect() } else { Vec::new() };
            gapp.set_accels_for_action(&format!("app.{}", act.name), &accels);
        }
    });
}

/// Each item enabled and checked as the controller says.
pub fn refresh(ctl: &AppController) {
    let text = focused_text().is_some();
    ACTIONS.with(|a| {
        for (id, act) in a.borrow().iter() {
            let enabled = match id.as_str() {
                app_menu::ABOUT | app_menu::QUIT | app_menu::CLOSE_WINDOW | app_menu::SIDEBAR => true,
                app_menu::CUT | app_menu::COPY | app_menu::SELECT_ALL => text,
                // Paste goes into a text field, or types into a running ICON.
                cmd::PASTE => text || ctl.state(id).0.is_yes(),
                _ => ctl.state(id).0.is_yes(),
            };
            if act.action.is_enabled() != enabled {
                act.action.set_enabled(enabled);
            }
            if act.action.state().is_some() {
                let on = ctl.checked(id);
                if act.action.state().and_then(|v| v.get::<bool>()) != Some(on) {
                    act.action.set_state(&on.to_variant());
                }
            }
        }
    });
}

/// The text widget with the keyboard in the window in front, if one has it.
fn focused_text() -> Option<gtk::Widget> {
    let w = app::application()?.active_window()?;
    let f = gtk::prelude::GtkWindowExt::focus(&w)?;
    (f.is::<gtk::Text>() || f.is::<gtk::TextView>()).then_some(f)
}

/// Edit > Cut, Copy, Select All: the focused text field's own.
pub fn edit(id: &str) {
    let Some(f) = focused_text() else { return };
    let action = match id {
        app_menu::CUT => "clipboard.cut",
        app_menu::COPY => "clipboard.copy",
        _ => "selection.select-all",
    };
    let _ = f.activate_action(action, None);
}

/// Edit > Paste into the focused text field; `false` when none has the keyboard.
pub fn edit_paste() -> bool {
    match focused_text() {
        Some(f) => {
            let _ = f.activate_action("clipboard.paste", None);
            true
        }
        None => false,
    }
}

// ---- Popovers from the controller's menus ------------------------------------------

fn entry_button(popover: &gtk::Popover, e: &MenuEntry) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mark = crate::glyphs::glyph(Glyph::Check, 14);
    mark.set_opacity(if e.checked { 1.0 } else { 0.0 });
    row.append(&mark);
    let label = gtk::Label::new(Some(&e.label));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    row.append(&label);
    let b = gtk::Button::builder().child(&row).build();
    b.add_css_class("flat");
    b.set_widget_name(&e.id);
    b.update_property(&[gtk::accessible::Property::Label(&e.label)]);
    if let Enabled::No(why) = &e.enabled {
        b.set_sensitive(false);
        b.set_tooltip_text(Some(why));
    }
    let id = e.id.clone();
    b.connect_clicked(glib::clone!(
        #[weak]
        popover,
        move |_| {
            popover.popdown();
            let id = id.clone();
            app::later(move || app::command(&id));
        }
    ));
    b
}

/// A popover drawn from a controller menu: sections between lines, then each
/// submenu under its heading.
pub fn popover(model: &Menu) -> gtk::Popover {
    let popover = gtk::Popover::new();
    popover.set_has_arrow(false);
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.add_css_class("icon-menu");
    let mut first = true;
    for section in model.sections.iter().filter(|s| !s.is_empty()) {
        if !first {
            col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        first = false;
        for e in section {
            col.append(&entry_button(&popover, e));
        }
    }
    for (title, entries) in &model.submenus {
        if !first {
            col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        first = false;
        let h = gtk::Label::new(Some(title));
        h.set_xalign(0.0);
        h.add_css_class("icon-menu-heading");
        col.append(&h);
        for e in entries {
            col.append(&entry_button(&popover, e));
        }
    }
    popover.set_child(Some(&col));
    popover
}

/// Pop `model` up over `widget` at (x, y) in its coordinates.
pub fn popup(widget: &impl IsA<gtk::Widget>, model: &Menu, x: f64, y: f64) {
    // One right-click menu at a time.
    if let Some(open) = crate::window::registered("menu.popover").and_then(|w| w.downcast::<gtk::Popover>().ok()) {
        open.popdown();
    }
    let p = popover(model);
    p.set_parent(widget);
    p.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    p.set_position(gtk::PositionType::Bottom);
    p.set_halign(gtk::Align::Start);
    p.connect_closed(|p| {
        // Unparented once closed, after its click has run.
        crate::window::unregister("menu.popover");
        let p = p.clone();
        app::later(move || p.unparent());
    });
    p.popup();
    // The test hook's `shot:menu.popover@FILE` draws it.
    crate::window::register("menu.popover", &p);
}
