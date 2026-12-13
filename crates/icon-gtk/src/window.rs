//! The main window, as the macOS and Windows apps': the library of networks
//! and their machines in a sidebar on the left; the toolbar of icon buttons
//! in the header bar; the selected machine on the right (its summary while
//! it is off, its screen while it runs); the status bar with its device
//! lights and the exclusive-mode exit keys underneath. The window keeps the
//! screen area at 4:3: it opens so the screen is 960 x 720 (or as tall as the
//! monitor allows), and after a resize it settles back to 4:3.
//!
//! Also the registry of the app's windows by id, for the test hook's
//! `shot:ID@FILE` and widget-id steps.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;
use gtk4 as gtk;
use libadwaita as adw;

use icon_gui_core::controller::app::{AppController, LibraryItem};
use icon_gui_core::controller::chrome::{self, Glyph, Icon, Summary, Toolbar};
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::properties::Menu;
use icon_gui_core::controller::Enabled;

use crate::app;
use crate::display::ScreenView;
use crate::glyphs;

/// The sidebar's width (logical pixels).
const SIDE_W: f64 = 270.0;
/// The narrowest window: the narrow layout's header bar and status bar
/// over a 320 x 240 screen (measured, see `sizes`).
const MIN_W: i32 = 480;
const MIN_H: i32 = 360;

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    split: adw::OverlaySplitView,
    title: adw::WindowTitle,
    /// The toolbar's two groups in the header bar: the machine's controls
    /// after the sidebar toggle, the windows before the menu.
    leading: gtk::Box,
    trailing: gtk::Box,
    tools: Vec<(String, gtk::Widget)>,
    tool_ids: Vec<(&'static str, Icon)>,
    list: gtk::ListBox,
    /// What the library shows, by row.
    rows: Rc<RefCell<Vec<LibraryItem>>>,
    syncing: Rc<Cell<bool>>,
    stack: gtk::Stack,
    summary_box: gtk::Box,
    summary: Option<Summary>,
    pub screen: ScreenView,
    /// The screen is shown (the selected machine runs).
    on: Option<bool>,
    state: gtk::Label,
    exit_keys: gtk::Label,
    lights_box: gtk::Box,
    lights: Vec<(&'static str, gtk::Button)>,
    toast: Option<(String, Instant)>,
}

impl MainWindow {
    pub fn new(gapp: &adw::Application, ctl: &AppController) -> Self {
        // ---- The sidebar: the networks and their machines.
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.add_css_class("navigation-sidebar");
        list.set_widget_name("main.library");
        list.update_property(&[gtk::accessible::Property::Label("Networks and machines")]);
        let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build();
        let side_header = adw::HeaderBar::builder().show_end_title_buttons(false).show_start_title_buttons(false).build();
        side_header.set_title_widget(Some(&adw::WindowTitle::new("Networks", "")));
        let add = button_with(Some(glyphs::image(Icon::Add, 16, "")), "New Network…", cmd::NEW_NETWORK);
        add.set_tooltip_text(Some("Make a new network: a fileserver and workstations, or a solo ICON"));
        add.add_css_class("flat");
        add.set_margin_start(6);
        add.set_margin_end(6);
        add.set_margin_bottom(6);
        add.set_margin_top(4);
        let side = adw::ToolbarView::new();
        side.add_top_bar(&side_header);
        side.set_content(Some(&scroll));
        side.add_bottom_bar(&add);

        // ---- The header bar: the toolbar.
        let header = adw::HeaderBar::new();
        let title = adw::WindowTitle::new("ICON Emulator", "");
        header.set_title_widget(Some(&title));
        let sidebar_btn = gtk::ToggleButton::builder().child(&glyphs::glyph(Glyph::Sidebar, 16)).active(true).tooltip_text("Show or hide the machines").build();
        sidebar_btn.set_widget_name("window.sidebar");
        header.pack_start(&sidebar_btn);
        let leading = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        header.pack_start(&leading);
        let trailing = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let primary = gtk::MenuButton::builder().icon_name("open-menu-symbolic").tooltip_text("Menu").primary(true).build();
        // Built each time it opens, from the controller's state.
        primary.set_create_popup_func(|mb| mb.set_popover(Some(&crate::menu::primary())));
        primary.set_widget_name("main.menu");
        header.pack_end(&primary);
        header.pack_end(&trailing);

        // ---- The page: the summary, or the screen.
        let summary_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
        summary_box.set_valign(gtk::Align::Center);
        summary_box.set_halign(gtk::Align::Center);
        summary_box.set_margin_top(24);
        summary_box.set_margin_bottom(24);
        summary_box.set_margin_start(24);
        summary_box.set_margin_end(24);
        let summary_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&summary_box).build();
        summary_scroll.set_widget_name("main.summary");
        let screen = ScreenView::live();
        let stack = gtk::Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        stack.add_named(&summary_scroll, Some("summary"));
        stack.add_named(&screen, Some("screen"));

        // ---- The status bar.
        let state = gtk::Label::new(None);
        state.set_xalign(0.0);
        state.set_hexpand(true);
        state.set_ellipsize(gtk::pango::EllipsizeMode::End);
        state.add_css_class("dim-label");
        state.set_widget_name("main.status.state");
        let exit_keys = gtk::Label::new(None);
        exit_keys.add_css_class("heading");
        // Always shown: in a narrow window it gives up its start, never the
        // way out at its end.
        exit_keys.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        exit_keys.set_width_chars(14);
        exit_keys.set_widget_name("main.status.exit-keys");
        let lights_box = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let status = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        status.add_css_class("icon-status");
        status.set_widget_name(ids::STATUS);
        status.append(&state);
        status.append(&exit_keys);
        status.append(&lights_box);

        let content = adw::ToolbarView::new();
        content.add_top_bar(&header);
        content.set_content(Some(&stack));
        content.add_bottom_bar(&status);

        let split = adw::OverlaySplitView::builder().sidebar(&side).content(&content).min_sidebar_width(SIDE_W).max_sidebar_width(SIDE_W).build();
        // Narrower than the sidebar and a full header bar: the sidebar slides
        // over the screen instead of beside it (the toggle shows it).
        // Narrower still: the title, and the window buttons that the menu
        // also has (Files, Printer, NVRAM, Properties), make way.
        let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MaxWidth, 1000.0, adw::LengthUnit::Sp));
        breakpoint.add_setter(&split, "collapsed", Some(&true.into()));
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MaxWidth, 700.0, adw::LengthUnit::Sp));
        narrow.add_setter(&split, "collapsed", Some(&true.into()));
        narrow.add_setter(&trailing, "visible", Some(&false.into()));
        narrow.add_setter(&title, "visible", Some(&false.into()));

        let window = adw::ApplicationWindow::builder().application(gapp).title("ICON Emulator").default_width(1240).default_height(840).content(&split).build();
        window.set_icon_name(Some("icon-gtk"));
        window.add_breakpoint(breakpoint);
        window.add_breakpoint(narrow);
        // With breakpoints the window takes no minimum from its content
        // (narrower, the content is clipped): this is the narrowest layout's.
        window.set_size_request(MIN_W, MIN_H);
        window.set_widget_name(ids::WINDOW);
        register(ids::WINDOW, &window);
        window.connect_close_request(|_| app::close_requested());
        window.connect_is_active_notify(|w| {
            if w.is_active() {
                app::window_active();
            } else {
                app::window_inactive();
            }
        });
        sidebar_btn.connect_toggled(glib::clone!(
            #[weak]
            split,
            move |b| split.set_show_sidebar(b.is_active())
        ));
        split.connect_show_sidebar_notify(glib::clone!(
            #[weak]
            sidebar_btn,
            move |s| sidebar_btn.set_active(s.shows_sidebar())
        ));

        let rows: Rc<RefCell<Vec<LibraryItem>>> = Rc::default();
        let syncing = Rc::new(Cell::new(false));
        wire_library(&list, &rows, &syncing);

        let mut w = Self {
            window,
            split,
            title,
            leading,
            trailing,
            tools: Vec::new(),
            tool_ids: Vec::new(),
            list,
            rows,
            syncing,
            stack,
            summary_box,
            summary: None,
            screen,
            on: None,
            state,
            exit_keys,
            lights_box,
            lights: Vec::new(),
            toast: None,
        };
        w.build_toolbar(&ctl.toolbar());
        w
    }

    /// Show the window, then size it so the screen is 960 x 720 (or fits the
    /// monitor), and keep it 4:3 from then on.
    pub fn show(&mut self, ctl: &AppController) {
        self.refresh(ctl);
        self.window.present();
        let sizer = Rc::new(Sizer::default());
        let window = self.window.clone();
        let stack = self.stack.clone();
        // Once laid out: the chrome around the screen is known.
        glib::timeout_add_local_once(Duration::from_millis(150), glib::clone!(
            #[strong]
            sizer,
            #[strong]
            window,
            #[strong]
            stack,
            move || {
                sizer.open(&window, &stack);
            }
        ));
        glib::timeout_add_local(Duration::from_millis(200), move || {
            sizer.watch(&window, &stack);
            glib::ControlFlow::Continue
        });
        self.focus_screen();
    }

    pub fn activate(&self) {
        self.window.present();
        self.focus_screen();
    }

    pub fn focus_screen(&self) {
        if self.on == Some(true) {
            self.screen.grab_focus();
        }
    }

    /// The window's size and its screen area's, for the test hook's log.
    pub fn sizes(&self) -> String {
        let (pw, ph) = (self.stack.width(), self.stack.height());
        let min = self.window.content().map(|c| c.measure(gtk::Orientation::Horizontal, -1).0).unwrap_or(0);
        format!("window {}x{} (narrowest {min}), screen area {pw}x{ph} ({})", self.window.width(), self.window.height(), if (pw * 3 - ph * 4).abs() <= 4 { "4:3" } else { "not 4:3" })
    }

    pub fn toggle_sidebar(&self) {
        self.split.set_show_sidebar(!self.split.shows_sidebar());
    }

    fn build_toolbar(&mut self, model: &Toolbar) {
        for (_, w) in self.tools.drain(..) {
            w.unparent();
        }
        for it in &model.leading {
            let w = tool(it.id, it.icon, !it.menu.is_empty());
            self.leading.append(&w);
            self.tools.push((it.id.to_string(), w));
        }
        for it in &model.trailing {
            let w = tool(it.id, it.icon, !it.menu.is_empty());
            self.trailing.append(&w);
            self.tools.push((it.id.to_string(), w));
        }
        self.tool_ids = model.leading.iter().chain(&model.trailing).map(|i| (i.id, i.icon)).collect();
    }

    /// Everything but the screen's pixels, after an action changed state.
    pub fn refresh(&mut self, ctl: &AppController) {
        // The toolbar: tooltips, enabled, pressed.
        let model = ctl.toolbar();
        // The icons too: Record becomes Stop.
        if !model.leading.iter().chain(&model.trailing).map(|i| (i.id, i.icon)).eq(self.tool_ids.iter().copied()) {
            self.build_toolbar(&model);
        }
        for it in model.leading.iter().chain(&model.trailing) {
            let Some((_, w)) = self.tools.iter().find(|(i, _)| i == it.id) else { continue };
            let (enabled, on) = ctl.state(it.id);
            set_enabled(w, &enabled, &it.tooltip);
            if on {
                w.add_css_class("icon-on");
            } else {
                w.remove_css_class("icon-on");
            }
        }

        // The library.
        let rows = ctl.library();
        if *self.rows.borrow() != rows {
            *self.rows.borrow_mut() = rows;
            self.rebuild_library();
        }
        self.select_in_library(ctl);

        // The page: the screen while on, the summary while off.
        let on = ctl.is_on(ctl.selected());
        if self.on != Some(on) {
            self.on = Some(on);
            self.stack.set_visible_child_name(if on { "screen" } else { "summary" });
            if on {
                self.screen.grab_focus();
            } else {
                self.summary = None;
            }
        }
        if !on {
            let s = ctl.summary();
            if self.summary.as_ref() != Some(&s) {
                self.build_summary(ctl, s);
            } else {
                self.enable_summary_buttons(ctl);
            }
        } else {
            self.screen.set_frame(&ctl.picture());
        }
        self.title.set_title(&ctl.machine_label(ctl.selected()));
        self.title.set_subtitle(&format!("{} · {}", if on { "Running" } else { "Off" }, ctl.network_name()));
        self.window.set_title(Some(&ctl.window_title()));
        self.draw_status(ctl);
    }

    /// The per-frame part: the screen and the status bar; the rest (the
    /// library reads the network files) only every half second.
    pub fn draw(&mut self, ctl: &AppController, every: bool) {
        let on = ctl.is_on(ctl.selected());
        if Some(on) != self.on || every {
            return self.refresh(ctl);
        }
        if on {
            self.screen.set_frame(&ctl.picture());
        }
        self.draw_status(ctl);
    }

    fn draw_status(&mut self, ctl: &AppController) {
        self.screen.set_hint(if ctl.full_screen() { None } else { ctl.capture_hint() });
        let bar = ctl.status_bar();
        if !self.lights.iter().map(|(i, _)| *i).eq(bar.lights.iter().map(|l| l.id)) {
            for (_, b) in self.lights.drain(..) {
                self.lights_box.remove(&b);
            }
            for l in &bar.lights {
                let b = gtk::Button::builder().child(&glyphs::image(l.icon, 16, "")).build();
                b.add_css_class("flat");
                b.set_widget_name(l.id);
                let id = l.id;
                b.connect_clicked(move |_| app::later(move || app::command(id)));
                self.lights_box.append(&b);
                self.lights.push((l.id, b));
            }
        }
        for ((_, b), l) in self.lights.iter().zip(&bar.lights) {
            for c in ["icon-good", "icon-bad", "dim-label", "icon-faint"] {
                b.remove_css_class(c);
            }
            b.add_css_class(if l.fault {
                "icon-bad"
            } else if l.active && l.enabled {
                "icon-good"
            } else if l.enabled {
                "dim-label"
            } else {
                "icon-faint"
            });
            // Greyed while the device is not there or the machine is off;
            // still clickable, and the tooltip says what it is either way.
            if b.tooltip_text().as_deref() != Some(l.tooltip.as_str()) {
                b.set_tooltip_text(Some(&l.tooltip));
                let name = l.tooltip.split([':', '—']).next().unwrap_or("").trim();
                b.update_property(&[gtk::accessible::Property::Label(name)]);
            }
        }
        if self.toast.as_ref().is_some_and(|(_, t)| Instant::now() >= *t) {
            self.toast = None;
        }
        let (text, toast) = match &self.toast {
            Some((t, _)) => (t.clone(), true),
            None => (bar.state.clone(), false),
        };
        if self.state.label() != text {
            self.state.set_label(&text);
            self.state.set_tooltip_text(Some(&text));
        }
        if toast {
            self.state.remove_css_class("dim-label");
            self.state.add_css_class("icon-toast");
        } else {
            self.state.add_css_class("dim-label");
            self.state.remove_css_class("icon-toast");
        }
        if self.exit_keys.label() != bar.exit_keys {
            self.exit_keys.set_label(&bar.exit_keys);
        }
    }

    pub fn toast(&mut self, text: &str) {
        self.toast = Some((text.to_string(), Instant::now() + Duration::from_secs(6)));
        self.state.set_label(text);
        self.state.add_css_class("icon-toast");
    }

    // ---- The library ------------------------------------------------------------------

    fn rebuild_library(&self) {
        self.syncing.set(true);
        crate::form::clear(&self.list);
        for item in self.rows.borrow().iter() {
            self.list.append(&library_row(item));
        }
        self.syncing.set(false);
    }

    /// Select the open network's selected machine.
    fn select_in_library(&self, ctl: &AppController) {
        let want = self.rows.borrow().iter().position(|i| matches!(i, LibraryItem::Machine { network, row } if network == ctl.network_id() && row.slot == ctl.selected()));
        let have = self.list.selected_row().map(|r| r.index() as usize);
        if want == have {
            return;
        }
        self.syncing.set(true);
        match want.and_then(|i| self.list.row_at_index(i as i32)) {
            Some(r) => self.list.select_row(Some(&r)),
            None => self.list.unselect_all(),
        }
        self.syncing.set(false);
    }

    /// The test hook's `menu:`: the right-click menu, popped up where a
    /// right click would put it.
    pub fn popup_menu_for(&self, id: &str, model: &Menu) {
        if id == "screen" {
            return crate::menu::popup(&self.screen, model, 40.0, 40.0);
        }
        if id == "files" {
            if let Some(list) = find(ids::FILES_TABLE) {
                return crate::menu::popup(&list, model, 60.0, 30.0);
            }
        }
        let row = self.rows.borrow().iter().position(|i| match i {
            LibraryItem::Network { row, .. } => row.widget == id,
            LibraryItem::Machine { row, .. } => row.id == id,
        });
        // On the list, not the row: a refresh may rebuild the rows under it.
        let at = row.and_then(|i| self.list.row_at_index(i as i32)).and_then(|r| r.compute_bounds(&self.list));
        match at {
            Some(b) => crate::menu::popup(&self.list, model, 60.0, (b.y() + b.height() / 2.0) as f64),
            None => crate::menu::popup(&self.list, model, 20.0, 20.0),
        }
    }

    // ---- The summary page -----------------------------------------------------------------

    fn build_summary(&mut self, ctl: &AppController, s: Summary) {
        let b = &self.summary_box;
        crate::form::clear(b);
        // The screen as it was when the machine was switched off, dimmed.
        match (ctl.last_screen(ctl.selected()), &s.last_screen) {
            (Some((px, _)), Some(caption)) => {
                let pic = ScreenView::picture(px, 400);
                pic.set_opacity(0.55);
                pic.set_widget_name("main.last-screen");
                pic.update_property(&[gtk::accessible::Property::Label(caption)]);
                b.append(&pic);
                let cap = gtk::Label::new(Some(caption));
                cap.add_css_class("dim-label");
                cap.add_css_class("caption");
                b.append(&cap);
            }
            _ => {
                let icon = glyphs::image(s.icon, 64, "");
                icon.add_css_class("dim-label");
                b.append(&icon);
            }
        }
        let title = gtk::Label::new(Some(&s.title));
        title.add_css_class("title-1");
        b.append(&title);
        let sub = gtk::Label::new(Some(&s.subtitle));
        sub.add_css_class("dim-label");
        b.append(&sub);
        if let Some(w) = &s.warning {
            let l = gtk::Label::new(Some(w));
            l.add_css_class("warning");
            l.set_wrap(true);
            l.set_max_width_chars(60);
            l.set_justify(gtk::Justification::Center);
            b.append(&l);
        }
        let power = button_with(Some(glyphs::image(Icon::Power, 16, "")), "Power On", cmd::POWER);
        power.add_css_class("suggested-action");
        power.add_css_class("pill");
        power.set_halign(gtk::Align::Center);
        power.set_margin_top(6);
        power.set_margin_bottom(10);
        b.append(&power);
        let grid = gtk::Grid::builder().column_spacing(12).row_spacing(6).halign(gtk::Align::Center).build();
        for (i, row) in s.rows.iter().enumerate() {
            let k = gtk::Label::new(Some(row.label));
            k.set_xalign(1.0);
            k.add_css_class("icon-key");
            grid.attach(&k, 0, i as i32, 1, 1);
            let v = gtk::Label::new(Some(&row.value));
            v.set_xalign(0.0);
            if row.label == "Location" {
                // The whole path, on as many lines as it takes.
                v.set_wrap(true);
                v.set_wrap_mode(gtk::pango::WrapMode::Char);
            } else {
                v.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            v.set_max_width_chars(48);
            v.set_selectable(true);
            v.set_tooltip_text(Some(&row.value));
            grid.attach(&v, 1, i as i32, 1, 1);
            if let Some((title, id)) = &row.action {
                let btn = button_with(None, title, id);
                grid.attach(&btn, 2, i as i32, 1, 1);
            }
        }
        b.append(&grid);
        self.summary = Some(s);
        self.enable_summary_buttons(ctl);
        // Enter powers the machine on, as the page's default button.
        self.window.set_default_widget(Some(&power));
        // Unless the user is moving through the library with the keyboard.
        let in_library = gtk::prelude::GtkWindowExt::focus(&self.window).is_some_and(|f| f.root().is_some() && f.is_ancestor(&self.list));
        if self.window.is_active() && !in_library {
            power.grab_focus();
        }
    }

    /// The summary's buttons, enabled as the controller says.
    fn enable_summary_buttons(&self, ctl: &AppController) {
        for_each_button(self.summary_box.upcast_ref(), &mut |b| {
            let id = b.widget_name();
            if let Some(a) = ctl.action_for(&id) {
                set_enabled(b.upcast_ref(), &ctl.enabled(&a), "");
            }
        });
    }
}

// ---- Widgets ---------------------------------------------------------------------------

/// A button with an optional glyph and a label; clicking it does its widget id.
pub fn button_with(image: Option<gtk::Image>, label: &str, id: &str) -> gtk::Button {
    let b = match image {
        Some(img) => {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.append(&img);
            row.append(&gtk::Label::new(Some(label)));
            gtk::Button::builder().child(&row).build()
        }
        None => gtk::Button::with_label(label),
    };
    b.set_widget_name(id);
    b.update_property(&[gtk::accessible::Property::Label(label)]);
    // A click leaves the keyboard where it is. Taking it would end a text
    // field's editing on the press, and the form that sends it is built
    // again, button and all, before the release: the click was lost
    // (typing a password in New Network, then clicking Create, did nothing).
    b.set_focus_on_click(false);
    let id = id.to_string();
    b.connect_clicked(move |b| {
        send_editing(b.upcast_ref());
        let id = id.clone();
        app::later(move || app::command(&id));
    });
    b
}

/// The text field being typed in, in `w`'s window, sends its text: a
/// button acts on what was typed, as it does on the Mac and Windows.
fn send_editing(w: &gtk::Widget) {
    let Some(f) = w.root().and_then(|r| r.focus()) else { return };
    let Some(e) = f.ancestor(gtk::Entry::static_type()).and_then(|e| e.downcast::<gtk::Entry>().ok()) else { return };
    let id = e.widget_name();
    if !id.is_empty() && !id.starts_with("Gtk") {
        app::value(&id, icon_gui_core::controller::ControlValue::Text(e.text().to_string()));
    }
}

/// Enabled or not, with the reason as the tooltip (else `tip`).
///
/// Not GTK's insensitive state: GTK gives an insensitive widget no pointer
/// events, so its tooltip would never show. A disabled control looks
/// disabled and says so to assistive technology; clicking it does nothing
/// but repeat the reason (the controller refuses the action with a toast).
pub fn set_enabled(w: &gtk::Widget, e: &Enabled, tip: &str) {
    let off = !e.is_yes();
    if off != w.has_css_class("icon-disabled") {
        if off {
            w.add_css_class("icon-disabled");
        } else {
            w.remove_css_class("icon-disabled");
        }
        w.update_state(&[gtk::accessible::State::Disabled(off)]);
    }
    let text = e.reason().unwrap_or(tip);
    let want = (!text.is_empty()).then_some(text);
    if w.tooltip_text().as_deref() != want {
        w.set_tooltip_text(want);
    }
}

fn for_each_button(w: &gtk::Widget, f: &mut impl FnMut(&gtk::Button)) {
    let mut c = w.first_child();
    while let Some(child) = c {
        if let Some(b) = child.downcast_ref::<gtk::Button>() {
            f(b);
        } else {
            for_each_button(&child, f);
        }
        c = child.next_sibling();
    }
}

/// A toolbar item: an icon button, or an icon with a drop-down menu (built
/// from `AppController::toolbar_menu` each time it opens).
fn tool(id: &'static str, icon: Icon, menu: bool) -> gtk::Widget {
    let img = glyphs::image(icon, 18, "");
    if menu {
        let mb = gtk::MenuButton::builder().child(&img).build();
        mb.set_always_show_arrow(true);
        mb.set_widget_name(id);
        mb.set_create_popup_func(move |mb| {
            if let Some(m) = app::with(|s| s.app.toolbar_menu(id)).flatten() {
                mb.set_popover(Some(&crate::menu::popover(&m)));
            }
        });
        mb.upcast()
    } else {
        let b = gtk::Button::builder().child(&img).build();
        b.set_widget_name(id);
        b.connect_clicked(move |_| app::later(move || app::command(id)));
        b.upcast()
    }
}

fn library_row(item: &LibraryItem) -> gtk::ListBoxRow {
    let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row_box.set_margin_top(3);
    row_box.set_margin_bottom(3);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    let (row, tip) = match item {
        LibraryItem::Network { row, expanded, running, .. } => {
            let chev = glyphs::glyph(if *expanded { Glyph::ChevronDown } else { Glyph::ChevronRight }, 12);
            chev.add_css_class("dim-label");
            row_box.append(&chev);
            let name = gtk::Label::new(Some(&if row.current { format!("{}  · open", row.name) } else { row.name.clone() }));
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.add_css_class("heading");
            if row.current {
                name.add_css_class("icon-accent");
            }
            let sum = gtk::Label::new(Some(&row.summary));
            sum.set_xalign(0.0);
            sum.set_ellipsize(gtk::pango::EllipsizeMode::End);
            sum.add_css_class("dim-label");
            sum.add_css_class("caption");
            text.append(&name);
            text.append(&sum);
            row_box.append(&text);
            if *running {
                row_box.append(&dot("A machine on this network is running"));
            }
            let r = gtk::ListBoxRow::builder().child(&row_box).selectable(false).activatable(true).build();
            r.set_widget_name(&row.widget);
            (r, format!("{} — {}. Click to fold or show its machines; double-click to open it.", row.name, row.summary))
        }
        LibraryItem::Machine { row, .. } => {
            row_box.set_margin_start(18);
            let pic = glyphs::image(row.icon, 22, "");
            pic.add_css_class(if row.trouble {
                "icon-bad"
            } else if row.running {
                "icon-good"
            } else {
                "dim-label"
            });
            row_box.append(&pic);
            let name = gtk::Label::new(Some(&row.name));
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            let sub = gtk::Label::new(Some(&if row.running { format!("{} · running", row.subtitle) } else { row.subtitle.clone() }));
            sub.set_xalign(0.0);
            sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
            sub.add_css_class("dim-label");
            sub.add_css_class("caption");
            text.append(&name);
            text.append(&sub);
            row_box.append(&text);
            if row.running {
                row_box.append(&dot("Running"));
            }
            let r = gtk::ListBoxRow::builder().child(&row_box).build();
            r.set_widget_name(&row.id);
            (r, format!("{} — {}", row.name, row.subtitle))
        }
    };
    row.set_tooltip_text(Some(&tip));
    row.update_property(&[gtk::accessible::Property::Label(&tip)]);
    row
}

/// A running machine's (or network's) green dot.
fn dot(tip: &str) -> gtk::Image {
    let d = glyphs::glyph(Glyph::Dot, 10);
    d.add_css_class("icon-good");
    d.set_valign(gtk::Align::Center);
    d.set_tooltip_text(Some(tip));
    d
}

/// The library's clicks: a machine row selects it (opening its network if
/// need be), a click on a network folds it or shows its machines, a double
/// click opens it, and a right click shows the row's menu.
fn wire_library(list: &gtk::ListBox, rows: &Rc<RefCell<Vec<LibraryItem>>>, syncing: &Rc<Cell<bool>>) {
    list.set_activate_on_single_click(true);
    list.connect_row_selected(glib::clone!(
        #[strong]
        rows,
        #[strong]
        syncing,
        move |_, row| {
            if syncing.get() || app::busy() {
                return;
            }
            let Some(r) = row else { return };
            if let Some(LibraryItem::Machine { row, .. }) = rows.borrow().get(r.index() as usize) {
                let id = row.id.clone();
                app::later(move || app::command(&id));
            }
        }
    ));
    list.connect_row_activated(glib::clone!(
        #[strong]
        rows,
        move |_, r| {
            if let Some(LibraryItem::Network { toggle, .. }) = rows.borrow().get(r.index() as usize) {
                let id = toggle.clone();
                app::later(move || app::command(&id));
            }
        }
    ));
    let double = gtk::GestureClick::new();
    double.set_button(gtk::gdk::BUTTON_PRIMARY);
    double.connect_pressed(glib::clone!(
        #[strong]
        rows,
        #[weak]
        list,
        move |_, n, _, y| {
            if n != 2 {
                return;
            }
            let Some(r) = list.row_at_y(y as i32) else { return };
            if let Some(LibraryItem::Network { row, .. }) = rows.borrow().get(r.index() as usize) {
                let id = row.widget.clone();
                app::later(move || app::command(&id));
            }
        }
    ));
    list.add_controller(double);
    let right = gtk::GestureClick::new();
    right.set_button(gtk::gdk::BUTTON_SECONDARY);
    right.connect_pressed(glib::clone!(
        #[strong]
        rows,
        #[weak]
        list,
        move |g, _, x, y| {
            let Some(r) = list.row_at_y(y as i32) else { return };
            g.set_state(gtk::EventSequenceState::Claimed);
            let id = match rows.borrow().get(r.index() as usize) {
                Some(LibraryItem::Network { row, .. }) => row.widget.clone(),
                Some(LibraryItem::Machine { row, .. }) => row.id.clone(),
                None => return,
            };
            app::later(move || {
                if let Some(m) = app::context_menu_for(&id).and_then(app::context_menu) {
                    crate::menu::popup(&list, &m, x, y);
                }
            });
        }
    ));
    list.add_controller(right);
}

// ---- Keeping the screen 4:3 ----------------------------------------------------------------

/// A resize of ours: what was asked for, the size wanted, and when.
type OwnResize = ((i32, i32), (i32, i32), Instant);

/// Opens the window at its size and settles it back to 4:3 after resizes.
#[derive(Default)]
struct Sizer {
    /// The window has been given its opening size.
    opened: Cell<bool>,
    last: Cell<(i32, i32)>,
    /// A resize was seen and has not settled yet: which way it went.
    moving: Cell<Option<bool>>,
    /// Our own resize: what was asked for, the size wanted, and when. Not
    /// the user's.
    ours: Cell<Option<OwnResize>>,
    /// What a size asked for comes out larger by (the window's decorations,
    /// in some GTK versions): learned from our own resizes.
    delta: Cell<(i32, i32)>,
}

impl Sizer {
    /// The window's space on its monitor, less a margin for the desktop's panels.
    /// Never less than the window has now: a monitor that reports no
    /// usable size (some X servers) must not shrink it.
    fn space(window: &adw::ApplicationWindow) -> (f64, f64) {
        let display = gtk::prelude::WidgetExt::display(window);
        let mon = window.surface().and_then(|s| display.monitor_at_surface(&s));
        let (w, h) = match mon.map(|m| m.geometry()) {
            Some(g) if g.width() >= 640 && g.height() >= 480 => (g.width() as f64 - 16.0, g.height() as f64 - 72.0),
            _ => (1920.0, 1080.0),
        };
        (w.max(window.width() as f64), h.max(window.height() as f64))
    }

    fn log(what: &str, window: &adw::ApplicationWindow, page: &gtk::Stack, space: (f64, f64), to: (f64, f64)) {
        if std::env::var_os("ICON_GTK_FPS").is_some() {
            eprintln!(
                "size: {what}: window {}x{}, screen area {}x{}, space {}x{} -> {}x{}",
                window.width(),
                window.height(),
                page.width(),
                page.height(),
                space.0,
                space.1,
                to.0,
                to.1
            );
        }
    }

    /// The chrome around the screen: the window less the page.
    fn chrome(window: &adw::ApplicationWindow, page: &gtk::Stack) -> Option<(f64, f64)> {
        let (ww, wh) = (window.width(), window.height());
        let (pw, ph) = (page.width(), page.height());
        (pw > 0 && ph > 0 && ww >= pw && wh >= ph).then_some(((ww - pw) as f64, (wh - ph) as f64))
    }

    fn set(&self, window: &adw::ApplicationWindow, w: f64, h: f64) {
        let (w, h) = (w as i32, h as i32);
        if (w, h) != (window.width(), window.height()) {
            let (dw, dh) = self.delta.get();
            let ask = (w + dw, h + dh);
            self.ours.set(Some((ask, (w, h), Instant::now())));
            window.set_default_size(ask.0, ask.1);
        }
    }

    /// Size the window for a 960 x 720 screen (or what fits); `false` while
    /// it is not laid out yet.
    fn open(&self, window: &adw::ApplicationWindow, page: &gtk::Stack) -> bool {
        if self.opened.get() {
            return true;
        }
        let Some((cw, ch)) = Self::chrome(window, page) else { return false };
        let (sw, sh) = Self::space(window);
        let (w, h) = chrome::window_for_screen(720.0, cw, ch, sw, sh);
        Self::log("open", window, page, (sw, sh), (w, h));
        self.set(window, w, h);
        self.opened.set(true);
        true
    }

    /// Every 200 ms: a size that changed and then held still is snapped to 4:3.
    fn watch(&self, window: &adw::ApplicationWindow, page: &gtk::Stack) {
        if !window.is_visible() || window.is_maximized() || window.is_fullscreen() {
            return;
        }
        // Not laid out when the window opened (a slow start): open it now.
        if !self.opened.get() {
            self.open(window, page);
            return;
        }
        let now = (window.width(), window.height());
        let last = self.last.replace(now);
        if now != last {
            // Our own resize landed: learn how what was asked for and what
            // the window reports differ, so the next one lands exactly.
            if let Some((ask, want, _)) = self.ours.take().filter(|(_, _, at)| at.elapsed() < Duration::from_secs(1)) {
                let d = (ask.0 - now.0, ask.1 - now.1);
                if d.0.abs() <= 64 && d.1.abs() <= 64 && d != self.delta.get() {
                    self.delta.set(d);
                    // Once more, now that the difference is known.
                    if now != want {
                        self.set(window, want.0 as f64, want.1 as f64);
                    }
                }
                return;
            }
            let by_width = (now.0 - last.0).abs() >= (now.1 - last.1).abs();
            self.moving.set(Some(by_width));
            return;
        }
        let Some(by_width) = self.moving.take() else { return };
        let Some((cw, ch)) = Self::chrome(window, page) else { return };
        // Already 4:3 (to a pixel): leave it.
        let (pw, ph) = (now.0 as f64 - cw, now.1 as f64 - ch);
        if (pw * 3.0 - ph * 4.0).abs() <= 4.0 {
            return;
        }
        let (sw, sh) = Self::space(window);
        let (w, h) = chrome::snap_to_4_3(now.0 as f64, now.1 as f64, cw, ch, by_width, sw, sh);
        Self::log("snap", window, page, (sw, sh), (w, h));
        self.set(window, w, h);
    }
}

// ---- Windows by id ----------------------------------------------------------------------

thread_local! {
    static WINDOWS: RefCell<HashMap<String, gtk::Widget>> = RefCell::default();
}

/// A window (or a popover: a surface of its own) by id.
pub fn register(id: &str, w: &impl IsA<gtk::Widget>) {
    WINDOWS.with(|m| m.borrow_mut().insert(id.to_string(), w.clone().upcast()));
}

pub fn unregister(id: &str) {
    WINDOWS.with(|m| m.borrow_mut().remove(id));
}

pub fn registered(id: &str) -> Option<gtk::Widget> {
    WINDOWS.with(|m| m.borrow().get(id).cloned())
}

/// Draw a window (or popover) into a PNG, as it is on screen: through its
/// own GSK renderer, so it needs no compositor permission and no screenshot
/// tool.
pub fn shoot(window: &gtk::Widget, path: &Path) -> Result<(), String> {
    let renderer = window.native().and_then(|n| n.renderer()).ok_or("the window has no renderer yet")?;
    let (w, h) = (window.width() as f64, window.height() as f64);
    if w < 1.0 || h < 1.0 {
        return Err("the window has no size yet".into());
    }
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, w, h);
    let node = snapshot.to_node().ok_or("the window drew nothing")?;
    renderer.render_texture(&node, None).save_to_png(path).map_err(|e| e.to_string())
}

thread_local! {
    /// Shots asked for and not taken yet (the test hook's `quit` waits).
    static PENDING_SHOTS: Cell<u32> = const { Cell::new(0) };
}

pub fn shots_pending() -> bool {
    PENDING_SHOTS.get() > 0
}

/// Shoot `w` just after it next paints: a widget's picture is its last
/// render, which a running screen throws away every frame, so between
/// frames there may be none.
pub fn shoot_after_paint(w: gtk::Widget, path: std::path::PathBuf) {
    let report = |r: Result<(), String>, path: &Path| match r {
        Ok(()) => eprintln!("script: saved {}", path.display()),
        Err(e) => eprintln!("script: {}: {e}", path.display()),
    };
    let Some(clock) = w.frame_clock() else { return report(shoot(&w, &path), &path) };
    PENDING_SHOTS.set(PENDING_SHOTS.get() + 1);
    let handler: Rc<RefCell<Option<glib::SignalHandlerId>>> = Rc::default();
    let h = handler.clone();
    let target = w.clone();
    let id = clock.connect_after_paint(move |clock| {
        let Some(id) = h.borrow_mut().take() else { return };
        clock.disconnect(id);
        PENDING_SHOTS.set(PENDING_SHOTS.get().saturating_sub(1));
        report(shoot(&target, &path), &path);
    });
    *handler.borrow_mut() = Some(id);
    w.queue_draw();
}

fn find_named(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if w.widget_name() == name {
        return Some(w.clone());
    }
    let mut c = w.first_child();
    while let Some(child) = c {
        if let Some(found) = find_named(&child, name) {
            return Some(found);
        }
        c = child.next_sibling();
    }
    None
}

/// The widget named `id` in any of the app's windows.
pub fn find(id: &str) -> Option<gtk::Widget> {
    let mut wins: Vec<gtk::Widget> = WINDOWS.with(|m| m.borrow().values().cloned().collect());
    if let Some(app) = app::application() {
        wins.extend(app.windows().into_iter().map(|w| w.upcast()));
    }
    wins.iter().find_map(|w| find_named(w, id))
}

/// The test hook: click the control named `id` where it is. `false` when
/// there is none.
pub fn click_by_id(id: &str) -> bool {
    let Some(w) = find(id) else { return false };
    if let Some(b) = w.downcast_ref::<gtk::CheckButton>() {
        b.set_active(!b.is_active());
    } else if let Some(b) = w.downcast_ref::<gtk::ToggleButton>() {
        b.set_active(!b.is_active());
    } else if let Some(b) = w.downcast_ref::<gtk::Button>() {
        b.emit_clicked();
    } else if let Some(b) = w.downcast_ref::<gtk::MenuButton>() {
        b.popup();
    } else if let Some(s) = w.downcast_ref::<gtk::Switch>() {
        s.set_active(!s.is_active());
    } else {
        return w.activate();
    }
    true
}
