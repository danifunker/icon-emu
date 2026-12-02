//! The NVRAM window: one machine's settings chip as `AppController::nvram()`
//! has it, in two tabs, as on the web page. Settings: each field in its group
//! with its control (only valid values offered) in a fixed-width column, and
//! what each one means beside it. Advanced: the 16 raw words, the bits with
//! no known meaning, Load / Save / Back to Built-in Settings, and nv_config's
//! report.

use adw::prelude::*;
use gtk::glib;
use gtk4 as gtk;
use libadwaita as adw;

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::nvram::{NvKind, NvramView, GROUPS, LOADERS};

use crate::form;

const TAB_SETTINGS: &str = "nvram.tab.settings";
const TAB_ADVANCED: &str = "nvram.tab.advanced";

pub struct NvramWindow {
    pub slot: usize,
    window: adw::Window,
    stack: gtk::Stack,
    scrolls: [gtk::ScrolledWindow; 2],
    shown: Option<NvramView>,
}

impl NvramWindow {
    pub fn new(slot: usize) -> Self {
        let (window, view) = form::panel("NVRAM", ids::NVRAM_WINDOW, 980, 720, AppAction::CloseNvram);
        let stack = gtk::Stack::new();
        let scrolls = [0, 1].map(|_| gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build());
        stack.add_named(&scrolls[0], Some("settings"));
        stack.add_named(&scrolls[1], Some("advanced"));
        // The tabs: two linked toggles in the header bar.
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tabs.add_css_class("linked");
        let settings = gtk::ToggleButton::with_label("Settings");
        settings.set_widget_name(TAB_SETTINGS);
        let advanced = gtk::ToggleButton::with_label("Advanced");
        advanced.set_widget_name(TAB_ADVANCED);
        advanced.set_group(Some(&settings));
        settings.set_active(true);
        for (b, page) in [(&settings, "settings"), (&advanced, "advanced")] {
            b.connect_toggled(glib::clone!(
                #[weak]
                stack,
                move |b| {
                    if b.is_active() {
                        stack.set_visible_child_name(page);
                    }
                }
            ));
            tabs.append(b);
        }
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&tabs));
        // The panel's own header bar gives way to the one with the tabs.
        let v = adw::ToolbarView::new();
        v.add_top_bar(&header);
        v.set_content(Some(&stack));
        window.set_content(Some(&v));
        drop(view);
        Self { slot, window, stack, scrolls, shown: None }
    }

    /// Rebuild the pages when what they show changed (after an edit took).
    pub fn refresh(&mut self, ctl: &AppController) {
        let Some(view) = ctl.nvram() else { return };
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        self.window.set_title(Some(&view.title));
        let pos = self.scrolls.each_ref().map(|s| s.vadjustment().value());
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window).and_then(|f| if f.is::<gtk::Text>() { f.parent() } else { Some(f) }).map(|f| f.widget_name().to_string());
        self.scrolls[0].set_child(Some(&settings_page(&view)));
        self.scrolls[1].set_child(Some(&advanced_page(ctl, &view)));
        if self.shown.is_some() {
            for (s, p) in self.scrolls.iter().zip(pos) {
                s.vadjustment().set_value(p);
            }
        }
        if let Some(target) = focus.and_then(|n| find_in(self.stack.upcast_ref(), &n)) {
            target.grab_focus();
        }
        self.shown = Some(view);
    }

    pub fn close(self) {
        form::close_panel(&self.window, ids::NVRAM_WINDOW);
    }
}

fn find_in(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if w.widget_name() == name {
        return Some(w.clone());
    }
    let mut c = w.first_child();
    while let Some(child) = c {
        if let Some(f) = find_in(&child, name) {
            return Some(f);
        }
        c = child.next_sibling();
    }
    None
}

fn page_box() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    b.set_valign(gtk::Align::Start);
    b.set_margin_top(16);
    b.set_margin_bottom(16);
    b.set_margin_start(18);
    b.set_margin_end(18);
    b
}

fn settings_page(view: &NvramView) -> gtk::Box {
    let page = page_box();
    page.append(&form::text(&view.note, if view.warn { &["warning"] } else { &["dim-label"] }));
    for (heading, names) in GROUPS {
        let h = gtk::Label::new(Some(heading));
        h.set_xalign(0.0);
        h.add_css_class("heading");
        h.set_margin_top(8);
        page.append(&h);
        let grid = gtk::Grid::builder().column_spacing(14).row_spacing(8).build();
        for (i, row) in view.rows.iter().filter(|r| names.contains(&r.name)).enumerate() {
            let i = i as i32;
            let label = gtk::Label::new(Some(row.label));
            label.set_xalign(1.0);
            label.set_valign(gtk::Align::Start);
            label.set_margin_top(6);
            label.set_size_request(130, -1);
            label.add_css_class("dim-label");
            grid.attach(&label, 0, i, 1, 1);
            let control: gtk::Widget = match row.kind {
                NvKind::Loaders => {
                    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                    for (key, title) in LOADERS {
                        b.append(&form::check(&ids::nvram_loader(key), title, row.has_loader(key)));
                    }
                    b.upcast()
                }
                NvKind::Check => form::check(&ids::nvram_field(row.name), "", row.value == "yes").upcast(),
                NvKind::Select(_) => {
                    let opts = AppController::select_options(row);
                    let items: Vec<String> = opts.iter().map(|(t, _)| t.clone()).collect();
                    form::choice(&ids::nvram_field(row.name), &items, opts.iter().position(|(_, on)| *on)).upcast()
                }
                NvKind::Number(_) | NvKind::Text => {
                    let e = form::entry(&ids::nvram_field(row.name), &row.value, true);
                    e.set_width_chars(if row.name == "crtc" { 34 } else { 14 });
                    e.upcast()
                }
            };
            // A fixed-width column, so the meanings line up.
            let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            cell.set_size_request(340, -1);
            control.set_halign(gtk::Align::Start);
            control.set_valign(gtk::Align::Start);
            cell.append(&control);
            grid.attach(&cell, 1, i, 1, 1);
            let meaning = form::text(&row.meaning, &["dim-label", "caption"]);
            meaning.set_hexpand(true);
            meaning.set_valign(gtk::Align::Start);
            meaning.set_margin_top(6);
            grid.attach(&meaning, 2, i, 1, 1);
        }
        page.append(&grid);
    }
    page
}

fn advanced_page(ctl: &AppController, view: &NvramView) -> gtk::Box {
    let page = page_box();
    let h = gtk::Label::new(Some("The chip's 16 words (hex). Edit one and press Enter."));
    h.set_xalign(0.0);
    h.add_css_class("heading");
    page.append(&h);
    page.append(&form::words(&view.words, true));
    if let Some(other) = &view.other {
        page.append(&form::text(other, &["dim-label", "caption"]));
    }
    page.append(&form::button_row(
        ctl,
        &[("Load…".into(), cmd::NVRAM_LOAD.into()), ("Save…".into(), cmd::NVRAM_SAVE.into()), ("Back to Built-in Settings".into(), cmd::NVRAM_RESET.into())],
    ));
    let r = gtk::Label::new(Some("nv_config's report"));
    r.set_xalign(0.0);
    r.add_css_class("heading");
    r.set_margin_top(8);
    page.append(&r);
    page.append(&form::report(&view.report));
    page
}
