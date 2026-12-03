//! A form drawn from the controller's fields
//! (`controller::properties::Field`): the Properties window and the New
//! Network wizard share it. Each field is a row: its label on the left, the
//! control, then its help (wrapping) and why it is disabled. Also the panel
//! windows' common frame.

use adw::prelude::*;
use gtk::glib;
use gtk4 as gtk;
use libadwaita as adw;

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::ids;
use icon_gui_core::controller::properties::{Field, FieldKind};
use icon_gui_core::controller::{ControlValue, Enabled};

use crate::app;
use crate::window::{button_with, set_enabled};

/// A panel window: a header bar over `content`, transient for the main
/// window; closing it sends `close` (the controller decides, and the shell
/// takes the window away when the controller says it is closed).
pub fn panel(title: &str, id: &str, width: i32, height: i32, close: AppAction) -> (adw::Window, adw::ToolbarView) {
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    let window = adw::Window::builder().title(title).default_width(width).default_height(height).content(&view).build();
    if let Some(main) = app::main_window() {
        window.set_transient_for(Some(&main));
    }
    window.set_widget_name(id);
    window.set_icon_name(Some("icon-gtk"));
    crate::window::register(id, &window);
    window.connect_close_request(move |_| {
        let a = close.clone();
        app::later(move || app::send(a));
        glib::Propagation::Stop
    });
    window.present();
    (window, view)
}

/// Close a panel for good (the controller has closed it).
pub fn close_panel(window: &adw::Window, id: &str) {
    crate::window::unregister(id);
    window.destroy();
}

/// Take every child out of a box or list, except popovers hanging on it (a
/// right-click menu): those are not its children to remove, and asking
/// would leave them first in line for ever.
pub fn clear(container: &impl IsA<gtk::Widget>) {
    let container = container.as_ref();
    let mut c = container.first_child();
    let mut kids = Vec::new();
    while let Some(w) = c {
        c = w.next_sibling();
        if !w.is::<gtk::Popover>() {
            kids.push(w);
        }
    }
    for w in kids {
        if let Some(list) = container.downcast_ref::<gtk::ListBox>() {
            list.remove(&w);
        } else if let Some(b) = container.downcast_ref::<gtk::Box>() {
            b.remove(&w);
        } else {
            w.unparent();
        }
    }
}

/// A label that wraps, left-aligned.
pub fn text(s: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::new(Some(s));
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    for c in classes {
        l.add_css_class(c);
    }
    l
}

/// Fixed-width, selectable text (a report).
pub fn report(s: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(s));
    l.set_xalign(0.0);
    l.set_yalign(0.0);
    l.set_selectable(true);
    l.add_css_class("icon-mono");
    l.add_css_class("card");
    l.set_margin_top(2);
    l
}

/// A row of buttons, each enabled as the controller says; it wraps rather
/// than widen the window.
pub fn button_row(ctl: &AppController, buttons: &[(String, String)]) -> gtk::FlowBox {
    let row = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(6).row_spacing(6).max_children_per_line(8).homogeneous(false).build();
    for (title, id) in buttons {
        let b = button_with(None, title, id);
        let (e, _) = ctl.state(id);
        set_enabled(b.upcast_ref(), &e, "");
        row.insert(&b, -1);
        // The button takes the keyboard, not the cell around it.
        if let Some(cell) = b.parent() {
            cell.set_focusable(false);
        }
    }
    row
}

/// A pop-up of `options` with `selected` chosen, reporting `Index` under `id`.
pub fn choice(id: &str, options: &[String], selected: Option<usize>) -> gtk::DropDown {
    let strs: Vec<&str> = options.iter().map(String::as_str).collect();
    let d = gtk::DropDown::from_strings(&strs);
    d.set_widget_name(id);
    d.set_selected(selected.map(|s| s as u32).unwrap_or(gtk::INVALID_LIST_POSITION));
    let id = id.to_string();
    d.connect_selected_notify(move |d| {
        if app::busy() || d.selected() == gtk::INVALID_LIST_POSITION {
            return;
        }
        app::value(&id, ControlValue::Index(d.selected() as usize));
    });
    d
}

/// A checkbox reporting `Bool` under `id`.
pub fn check(id: &str, label: &str, on: bool) -> gtk::CheckButton {
    let c = if label.is_empty() { gtk::CheckButton::new() } else { gtk::CheckButton::with_label(label) };
    c.set_active(on);
    c.set_widget_name(id);
    if !label.is_empty() {
        c.update_property(&[gtk::accessible::Property::Label(label)]);
    }
    let id = id.to_string();
    c.connect_toggled(move |c| {
        if app::busy() {
            return;
        }
        app::value(&id, ControlValue::Bool(c.is_active()));
    });
    c
}

/// A text field reporting `Text` under `id` when editing ends (Enter, or
/// the keyboard leaving it changed).
pub fn entry(id: &str, value: &str, mono: bool) -> gtk::Entry {
    let e = gtk::Entry::new();
    e.set_text(value);
    e.set_widget_name(id);
    if mono {
        e.add_css_class("icon-mono");
    }
    let (id1, id2) = (id.to_string(), id.to_string());
    let shown = value.to_string();
    e.connect_activate(move |e| app::value(&id1, ControlValue::Text(e.text().to_string())));
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave(glib::clone!(
        #[weak]
        e,
        move |_| {
            if e.text() != shown {
                // A refresh may be taking the field away: the value is still
                // what was typed (app::value waits for the refresh).
                app::value(&id2, ControlValue::Text(e.text().to_string()));
            }
        }
    ));
    e.add_controller(focus);
    e
}

/// The 16 NVRAM words, each a hex field (`nvram.word.N`).
pub fn words(words: &[u16; 16], enabled: bool) -> gtk::Grid {
    let g = gtk::Grid::builder().column_spacing(6).row_spacing(6).build();
    for (i, w) in words.iter().enumerate() {
        let (r, c) = ((i / 8) as i32, (i % 8) as i32);
        let l = gtk::Label::new(Some(&format!("w{i}")));
        l.add_css_class("dim-label");
        l.add_css_class("caption");
        let e = entry(&ids::nvram_word(i), &format!("{w:04X}"), true);
        e.set_width_chars(5);
        e.set_max_width_chars(5);
        e.set_sensitive(enabled);
        let cell = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        cell.append(&l);
        cell.append(&e);
        g.attach(&cell, c, r, 1, 1);
    }
    g
}

/// Lay `fields` out down `grid` from `row`.
pub fn fields(grid: &gtk::Grid, row: &mut i32, ctl: &AppController, fields: &[Field]) {
    for f in fields {
        field_row(grid, row, ctl, f);
    }
}

fn field_row(grid: &gtk::Grid, row: &mut i32, ctl: &AppController, f: &Field) {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    col.set_hexpand(true);
    let on = f.enabled.is_yes();
    match &f.kind {
        FieldKind::Choice { options, selected } => {
            let d = choice(&f.id, options, Some(*selected));
            d.set_halign(gtk::Align::Start);
            d.set_sensitive(on);
            col.append(&d);
        }
        FieldKind::Toggle(v) => {
            let c = check(&f.id, "", *v);
            c.set_sensitive(on);
            col.append(&c);
        }
        FieldKind::Text { value, monospace } => {
            let e = entry(&f.id, value, *monospace);
            e.set_width_chars(32);
            e.set_halign(gtk::Align::Start);
            e.set_sensitive(on);
            col.append(&e);
        }
        FieldKind::Path { value, buttons } => {
            let v = text(value, &[]);
            v.set_selectable(true);
            col.append(&v);
            col.append(&button_row(ctl, buttons));
        }
        FieldKind::Toggles(items) => {
            let flow = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(12).max_children_per_line(6).build();
            for (title, id, v) in items {
                let c = check(id, title, *v);
                c.set_sensitive(on);
                flow.insert(&c, -1);
            }
            col.append(&flow);
        }
        FieldKind::Words(w) => col.append(&words(w, on)),
        FieldKind::Note { text: t, warn } => col.append(&text(t, if *warn { &["warning"] } else { &["dim-label"] })),
        FieldKind::Report(t) => col.append(&report(t)),
        FieldKind::Buttons(buttons) => col.append(&button_row(ctl, buttons)),
    }
    if let Some(h) = f.help.as_ref().filter(|h| !h.is_empty()) {
        col.append(&text(h, &["dim-label", "caption"]));
    }
    if let Enabled::No(why) = &f.enabled {
        col.append(&text(why, &["warning", "caption"]));
    }
    let label = gtk::Label::new(Some(&f.label));
    label.set_xalign(1.0);
    label.set_yalign(0.0);
    label.set_valign(gtk::Align::Start);
    label.set_margin_top(6);
    label.add_css_class("dim-label");
    grid.attach(&label, 0, *row, 1, 1);
    grid.attach(&col, 1, *row, 1, 1);
    *row += 1;
}
