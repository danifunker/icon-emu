//! The Printer window: the fileserver's printer and its tray of printouts, a
//! view of `AppController::printer()`, shown exactly while the controller
//! has it open. Each printout keeps the look it was printed with; the page
//! preview is drawn by the controller at `printer::PAGE_PIXELS` wide.

use adw::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::printer::{self as p, PrinterView};

use crate::form;
use crate::window::{button_with, set_enabled};

pub struct PrinterWindow {
    window: adw::Window,
    online: gtk::CheckButton,
    looks: Vec<gtk::CheckButton>,
    buttons: Vec<gtk::Button>,
    status: gtk::Label,
    tray: gtk::Box,
    page_label: gtk::Label,
    preview: gtk::Stack,
    picture: gtk::Picture,
    shown: Option<PrinterView>,
}

impl PrinterWindow {
    pub fn new(ctl: &AppController) -> Self {
        let (window, view) = form::panel(p::TITLE, ids::PRINTER_WINDOW, 800, 920, AppAction::ClosePrinter);
        let col = gtk::Box::new(gtk::Orientation::Vertical, 8);
        col.set_margin_top(10);
        col.set_margin_bottom(10);
        col.set_margin_start(12);
        col.set_margin_end(12);
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let online = form::check(cmd::PRINT_ONLINE, p::ONLINE, ctl.checked(cmd::PRINT_ONLINE));
        online.set_tooltip_text(Some(p::ONLINE_HELP));
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_widget_name("printer.status");
        top.append(&online);
        top.append(&status);
        col.append(&top);

        let tray_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let tray = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tray_row.append(&tray);
        let mut buttons = Vec::new();
        for (t, id) in p::TRAY_BUTTONS {
            let b = button_with(None, t, id);
            tray_row.append(&b);
            buttons.push(b);
        }
        col.append(&tray_row);

        let look_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        look_row.append(&gtk::Label::new(Some(p::LOOKS_LABEL)));
        let looks: Vec<gtk::CheckButton> = p::LOOKS.iter().map(|(t, id)| form::check(id, t, ctl.checked(id))).collect();
        for c in &looks {
            look_row.append(c);
        }
        col.append(&look_row);

        let page_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let restyle = button_with(None, p::RESTYLE, cmd::PRINT_RESTYLE);
        let prev = button_with(None, "◀", cmd::PRINT_PREV);
        prev.set_tooltip_text(Some("The page before"));
        let next = button_with(None, "▶", cmd::PRINT_NEXT);
        next.set_tooltip_text(Some("The page after"));
        let page_label = gtk::Label::new(None);
        page_label.set_widget_name("printer.page-number");
        page_row.append(&restyle);
        page_row.append(&prev);
        page_row.append(&next);
        page_row.append(&page_label);
        buttons.extend([restyle, prev, next]);
        col.append(&page_row);

        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_widget_name(ids::PRINTER_PAGE);
        picture.update_property(&[gtk::accessible::Property::Label("The printout's page")]);
        let empty = form::text(p::EMPTY, &["dim-label"]);
        empty.set_justify(gtk::Justification::Center);
        empty.set_xalign(0.5);
        empty.set_valign(gtk::Align::Center);
        let preview = gtk::Stack::new();
        preview.add_named(&picture, Some("page"));
        preview.add_named(&empty, Some("empty"));
        preview.set_vexpand(true);
        preview.add_css_class("icon-printout");
        col.append(&preview);
        view.set_content(Some(&col));
        let mut w = Self { window, online, looks, buttons, status, tray, page_label, preview, picture, shown: None };
        w.refresh(ctl);
        w
    }

    /// Called after every action and every frame: cheap when nothing changed.
    pub fn refresh(&mut self, ctl: &AppController) {
        let Some(view) = ctl.printer() else { return };
        for b in &self.buttons {
            let (e, _) = ctl.state(&b.widget_name());
            set_enabled(b.upcast_ref(), &e, "");
        }
        for c in self.looks.iter().chain([&self.online]) {
            let id = c.widget_name();
            let (e, on) = ctl.state(&id);
            set_enabled(c.upcast_ref(), &e, if id == cmd::PRINT_ONLINE { p::ONLINE_HELP } else { "" });
            if c.is_active() != on {
                c.set_active(on);
            }
        }
        if self.status.label() != view.status_line() {
            self.status.set_label(view.status_line());
        }
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        let old = self.shown.take();
        let captions: Vec<String> = view.printouts.iter().map(|p| p.caption.clone()).collect();
        let sel = view.selected.and_then(|id| view.printouts.iter().position(|p| p.id == id));
        if old.as_ref().is_none_or(|o| o.printouts.iter().map(|p| &p.caption).ne(captions.iter()) || o.selected != view.selected) {
            while let Some(c) = self.tray.first_child() {
                self.tray.remove(&c);
            }
            let d = form::choice(ids::PRINTER_LIST, &captions, sel);
            d.set_size_request(320, -1);
            d.set_sensitive(!captions.is_empty());
            self.tray.append(&d);
        }
        self.page_label.set_label(&view.page_label());
        let redraw = old.as_ref().is_none_or(|o| o.selected != view.selected || o.page != view.page || o.printouts != view.printouts);
        if redraw {
            let page = view.selected_row().and_then(|r| ctl.printout_page(r.id, view.page, p::PAGE_PIXELS));
            match page {
                Some((w, h, px)) => {
                    self.picture.set_paintable(Some(&crate::display::texture(&px, w as usize, h as usize)));
                    self.preview.set_visible_child_name("page");
                }
                None => {
                    self.picture.set_paintable(None::<&gtk::gdk::Paintable>);
                    self.preview.set_visible_child_name("empty");
                }
            }
        }
        self.shown = Some(view);
    }

    pub fn close(self) {
        form::close_panel(&self.window, ids::PRINTER_WINDOW);
    }
}
