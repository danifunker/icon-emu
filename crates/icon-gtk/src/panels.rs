//! The Properties window, the New Network wizard and the Type Text window:
//! views of `AppController::properties()`, `new_network()` and `typing()`,
//! shown exactly while the controller has them.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;

use icon_gui_core::controller::app::{AppAction, AppController, NewNetworkView};
use icon_gui_core::controller::ids::{self, cmd, newnet};
use icon_gui_core::controller::properties::{PropertiesView, Section};
use icon_gui_core::controller::ControlValue;

use crate::app;
use crate::form;
use crate::window::{button_with, set_enabled};

fn form_grid() -> gtk::Grid {
    gtk::Grid::builder().column_spacing(14).row_spacing(14).valign(gtk::Align::Start).build()
}

// ---- Properties ------------------------------------------------------------------------

/// The Properties window: the sections on the left (icon, title, one-line
/// summary), the chosen section's form on the right, from the top.
pub struct PropsWindow {
    pub slot: usize,
    window: adw::Window,
    list: gtk::ListBox,
    scroll: gtk::ScrolledWindow,
    shown: Rc<RefCell<Option<PropertiesView>>>,
}

impl PropsWindow {
    pub fn new(slot: usize) -> Self {
        let (window, view) = form::panel("Properties", ids::PROPERTIES_WINDOW, 940, 640, AppAction::CloseProperties);
        let list = gtk::ListBox::new();
        list.add_css_class("navigation-sidebar");
        list.set_widget_name(ids::PROPERTIES_SECTIONS);
        list.set_size_request(250, -1);
        list.connect_row_selected(|_, r| {
            if app::busy() {
                return;
            }
            if let Some(r) = r {
                app::value(ids::PROPERTIES_SECTIONS, ControlValue::Index(r.index() as usize));
            }
        });
        let side = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&list).build();
        let scroll = gtk::ScrolledWindow::builder().hexpand(true).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
        let paned = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        paned.append(&side);
        paned.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        paned.append(&scroll);
        view.set_content(Some(&paned));
        Self { slot, window, list, scroll, shown: Rc::default() }
    }

    pub fn refresh(&mut self, ctl: &AppController) {
        let Some(view) = ctl.properties() else { return };
        if self.shown.borrow().as_ref() == Some(&view) {
            return;
        }
        self.window.set_title(Some(&view.title));
        let old = self.shown.borrow_mut().take();
        if old.as_ref().is_none_or(|o| o.sections.iter().map(|s| (&s.title, &s.summary)).ne(view.sections.iter().map(|s| (&s.title, &s.summary)))) {
            crate::form::clear(&self.list);
            for s in &view.sections {
                self.list.append(&section_row(s));
            }
        }
        if self.list.selected_row().map(|r| r.index() as usize) != Some(view.selected) {
            if let Some(r) = self.list.row_at_index(view.selected as i32) {
                self.list.select_row(Some(&r));
            }
        }
        let changed = old.as_ref().is_none_or(|o| o.selected != view.selected || o.sections.get(o.selected) != view.sections.get(view.selected));
        if changed {
            if let Some(section) = view.sections.get(view.selected) {
                let keep = old.as_ref().is_some_and(|o| o.selected == view.selected).then(|| self.scroll.vadjustment().value());
                let focus = focused_name(&self.window);
                let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
                page.set_valign(gtk::Align::Start);
                page.set_margin_top(18);
                page.set_margin_bottom(18);
                page.set_margin_start(18);
                page.set_margin_end(18);
                let title = gtk::Label::new(Some(section.title));
                title.set_xalign(0.0);
                title.add_css_class("title-2");
                page.append(&title);
                let grid = form_grid();
                let mut row = 0;
                form::fields(&grid, &mut row, ctl, &section.fields);
                page.append(&grid);
                self.scroll.set_child(Some(&page));
                if let Some(v) = keep {
                    self.scroll.vadjustment().set_value(v);
                }
                refocus(&self.window, focus);
            }
        }
        *self.shown.borrow_mut() = Some(view);
    }

    /// A refresh nobody asked for (the link's status, which changes on
    /// its own): not while a list is open or a field is being typed in.
    pub fn refresh_idle(&mut self, ctl: &AppController) {
        let fields = self.shown.borrow().as_ref().and_then(|v| v.sections.get(v.selected)).map(|s| s.fields.clone()).unwrap_or_default();
        if !busy(&self.window, &fields) {
            self.refresh(ctl);
        }
    }

    pub fn close(self) {
        form::close_panel(&self.window, ids::PROPERTIES_WINDOW);
    }
}

fn section_row(s: &Section) -> gtk::ListBoxRow {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.add_css_class("icon-section-row");
    let icon = crate::glyphs::image(s.icon, 20, "");
    icon.add_css_class("icon-accent");
    b.append(&icon);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let title = gtk::Label::new(Some(s.title));
    title.set_xalign(0.0);
    let sum = gtk::Label::new(Some(&s.summary));
    sum.set_xalign(0.0);
    sum.set_ellipsize(gtk::pango::EllipsizeMode::End);
    sum.add_css_class("dim-label");
    sum.add_css_class("caption");
    t.append(&title);
    t.append(&sum);
    b.append(&t);
    let r = gtk::ListBoxRow::builder().child(&b).build();
    r.set_widget_name(&format!("props.section.{}", s.id));
    r.set_tooltip_text(Some(&s.summary));
    r
}

/// The widget name of what has the keyboard in `w`, to give it back after a rebuild.
fn focused_name(w: &adw::Window) -> Option<String> {
    let f = gtk::prelude::GtkWindowExt::focus(w)?;
    // A text field's focus is its inner GtkText; its name is the entry's.
    let named = if f.is::<gtk::Text>() { f.parent()? } else { f };
    let n = named.widget_name().to_string();
    (!n.is_empty() && !n.starts_with("Gtk")).then_some(n)
}

/// Someone is busy with `w`'s form: a pop-up's list is open (the keyboard
/// is in its popover), or a text field holds text not yet sent (it differs
/// from its value in `fields`). Building the form again now would close
/// the list or lose what is being typed.
fn busy(w: &adw::Window, fields: &[icon_gui_core::controller::properties::Field]) -> bool {
    use icon_gui_core::controller::properties::FieldKind;
    let Some(f) = gtk::prelude::GtkWindowExt::focus(w) else { return false };
    if f.ancestor(gtk::Popover::static_type()).is_some() {
        return true;
    }
    let Some(entry) = f.ancestor(gtk::Entry::static_type()).and_then(|e| e.downcast::<gtk::Entry>().ok()) else { return false };
    let name = entry.widget_name();
    match fields.iter().find(|x| x.id == name.as_str()).map(|x| &x.kind) {
        Some(FieldKind::Text { value, .. }) => *value != entry.text().as_str(),
        _ => true,
    }
}

fn refocus(w: &adw::Window, name: Option<String>) {
    if let Some(n) = name {
        if let Some(target) = crate::window::find(&n).filter(|t| t.root().is_some_and(|r| r == *w.upcast_ref::<gtk::Root>())) {
            target.grab_focus();
        }
    }
}

// ---- New Network ---------------------------------------------------------------------------

/// The New Network wizard: the controller's fields, then Cancel and Create.
pub struct NewNetworkWindow {
    window: adw::Window,
    scroll: gtk::ScrolledWindow,
    shown: Option<NewNetworkView>,
}

impl NewNetworkWindow {
    pub fn new() -> Self {
        let (window, view) = form::panel("New Network", newnet::WINDOW, 780, 560, AppAction::CloseNewNetwork);
        let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
        view.set_content(Some(&scroll));
        Self { window, scroll, shown: None }
    }

    pub fn refresh(&mut self, ctl: &AppController) {
        let Some(view) = ctl.new_network() else { return };
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        let first = self.shown.is_none();
        let focus = focused_name(&self.window);
        let pos = self.scroll.vadjustment().value();
        let page = gtk::Box::new(gtk::Orientation::Vertical, 14);
        page.set_valign(gtk::Align::Start);
        page.set_margin_top(18);
        page.set_margin_bottom(18);
        page.set_margin_start(18);
        page.set_margin_end(18);
        self.window.set_title(Some(view.title));
        page.append(&form::text(view.intro, &[]));
        let grid = form_grid();
        let mut row = 0;
        form::fields(&grid, &mut row, ctl, &view.fields);
        page.append(&grid);
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.set_halign(gtk::Align::End);
        let cancel = button_with(None, view.cancel, newnet::CANCEL);
        let create = button_with(None, "Create", newnet::CREATE);
        create.add_css_class("suggested-action");
        set_enabled(create.upcast_ref(), &view.create, "");
        if let Some(why) = view.create.reason() {
            let l = form::text(why, &["dim-label", "caption"]);
            l.set_hexpand(true);
            l.set_xalign(1.0);
            buttons.append(&l);
        }
        buttons.append(&cancel);
        buttons.append(&create);
        page.append(&buttons);
        self.scroll.set_child(Some(&page));
        self.scroll.vadjustment().set_value(pos);
        self.window.set_default_widget(Some(&create));
        if first {
            if let Some(e) = crate::window::find(newnet::NAME).and_then(|w| w.downcast::<gtk::Entry>().ok()) {
                e.grab_focus();
            }
        } else {
            refocus(&self.window, focus);
        }
        self.shown = Some(view);
    }

    /// A refresh nobody asked for (networks found on the local network).
    pub fn refresh_idle(&mut self, ctl: &AppController) {
        let fields = self.shown.as_ref().map(|v| v.fields.as_slice()).unwrap_or_default();
        if !busy(&self.window, fields) {
            self.refresh(ctl);
        }
    }

    pub fn close(self) {
        form::close_panel(&self.window, newnet::WINDOW);
    }
}

// ---- Type Text ---------------------------------------------------------------------------------

pub struct TypingWindow {
    window: adw::Window,
    text: gtk::TextView,
    status: gtk::Label,
    stop: gtk::Button,
}

impl TypingWindow {
    pub fn new() -> Self {
        let (window, view) = form::panel("Type Text", ids::TYPING_WINDOW, 620, 440, AppAction::CloseTyping);
        let col = gtk::Box::new(gtk::Orientation::Vertical, 8);
        col.set_margin_top(12);
        col.set_margin_bottom(12);
        col.set_margin_start(12);
        col.set_margin_end(12);
        col.append(&form::text("Each line is typed into the selected machine followed by Enter, waiting for the ICON to take it before the next.", &["dim-label", "caption"]));
        let text = gtk::TextView::new();
        text.set_monospace(true);
        text.set_widget_name(ids::TYPING_TEXT);
        text.update_property(&[gtk::accessible::Property::Label("Text to type")]);
        let scroll = gtk::ScrolledWindow::builder().vexpand(true).child(&text).build();
        scroll.add_css_class("card");
        col.append(&scroll);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let go = button_with(None, "Type", ids::TYPING_GO);
        go.add_css_class("suggested-action");
        let stop = button_with(None, "Stop", cmd::TYPE_STOP);
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_hexpand(true);
        status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        status.set_widget_name("typing.status");
        row.append(&go);
        row.append(&stop);
        row.append(&status);
        col.append(&row);
        view.set_content(Some(&col));
        text.grab_focus();
        Self { window, text, status, stop }
    }

    pub fn refresh(&mut self, ctl: &AppController) {
        let Some((status, busy)) = ctl.typing() else { return };
        if self.status.label() != status {
            self.status.set_label(status);
        }
        let e = if busy { icon_gui_core::controller::Enabled::Yes } else { ctl.enabled(&AppAction::StopTyping) };
        set_enabled(self.stop.upcast_ref(), &e, "");
    }

    pub fn text(&self) -> String {
        let b = self.text.buffer();
        b.text(&b.start_iter(), &b.end_iter(), false).to_string()
    }

    pub fn close(self) {
        form::close_panel(&self.window, ids::TYPING_WINDOW);
    }
}
