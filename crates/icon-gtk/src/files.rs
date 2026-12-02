//! The Files window (the disk browser) and the text editor: views of
//! `AppController::files()` and `editor()`, shown exactly while the
//! controller has them. Host files dropped on the list are imported.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;
use libadwaita as adw;

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::chrome::Glyph;
use icon_gui_core::controller::files::{FilesView, ACCENTS, COLUMNS, FOLDER_BUTTONS, HINT, NEWLINES, TOP_FOLDER, UNDERLINE_OFF, UNDERLINE_ON, VOLUME_BUTTONS};
use icon_gui_core::controller::ids::{self, cmd};

use crate::app;
use crate::form;
use crate::glyphs;
use crate::window::{button_with, set_enabled};

/// Column widths for size, date and attributes (the name takes the rest).
const WIDTHS: [i32; 3] = [90, 150, 220];

pub struct FilesWindow {
    window: adw::Window,
    source: gtk::Box,
    buttons: Vec<gtk::Button>,
    path: gtk::Label,
    watcom: gtk::Box,
    watcom_text: gtk::Label,
    copy: gtk::Box,
    tree: gtk::ListBox,
    list: gtk::ListBox,
    info: gtk::Label,
    /// The tree's paths and the list's names, by row.
    paths: Rc<RefCell<Vec<String>>>,
    names: Rc<RefCell<Vec<String>>>,
    shown: Option<FilesView>,
}

impl FilesWindow {
    pub fn new(ctl: &AppController) -> Self {
        let (window, view) = form::panel("Files", ids::FILES_WINDOW, 1100, 680, AppAction::CloseFiles);
        let col = gtk::Box::new(gtk::Orientation::Vertical, 8);
        col.set_margin_top(10);
        col.set_margin_bottom(10);
        col.set_margin_start(12);
        col.set_margin_end(12);

        // The volume and the image buttons; then what is done to the folder.
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let source = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        top.append(&source);
        let mut buttons = Vec::new();
        for (t, id) in VOLUME_BUTTONS {
            let b = button_with(None, t, id);
            top.append(&b);
            buttons.push(b);
        }
        col.append(&top);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        for (t, id) in FOLDER_BUTTONS {
            let img = match *id {
                cmd::FILES_UP => Some(glyphs::glyph(Glyph::Up, 14)),
                _ => None,
            };
            let b = button_with(img, t, id);
            actions.append(&b);
            buttons.push(b);
        }
        col.append(&actions);
        let path = gtk::Label::new(Some("/"));
        path.set_xalign(0.0);
        path.add_css_class("icon-mono");
        path.set_selectable(true);
        path.set_widget_name("files.path");
        col.append(&path);

        // The Watcom notice and its Fix button.
        let watcom = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let watcom_text = form::text("", &["warning", "caption"]);
        watcom_text.set_hexpand(true);
        watcom_text.set_widget_name("files.watcom");
        let fix = button_with(None, "Fix", cmd::FILES_FIX_WATCOM);
        watcom.append(&watcom_text);
        watcom.append(&fix);
        watcom.set_visible(false);
        buttons.push(fix);
        col.append(&watcom);

        // The copy bar, while a copy is being set up.
        let copy = gtk::Box::new(gtk::Orientation::Vertical, 4);
        col.append(&copy);

        // The folder tree, and the open folder's files.
        let tree = gtk::ListBox::new();
        tree.set_widget_name(ids::FILES_TREE);
        tree.add_css_class("navigation-sidebar");
        let tree_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Automatic).child(&tree).build();
        tree_scroll.set_size_request(240, -1);
        let list = gtk::ListBox::new();
        list.set_widget_name(ids::FILES_TABLE);
        list.set_activate_on_single_click(false);
        list.update_property(&[gtk::accessible::Property::Label("Files")]);
        // The column titles: a row of a list of their own, so they line up
        // with the rows below.
        let header = gtk::ListBox::new();
        header.set_selection_mode(gtk::SelectionMode::None);
        header.append(&gtk::ListBoxRow::builder().child(&file_row_box(&COLUMNS.map(String::from), None, true)).activatable(false).selectable(false).build());
        let list_col = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list_col.append(&header);
        list_col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        list_col.append(&gtk::ScrolledWindow::builder().vexpand(true).hexpand(true).child(&list).build());
        let paned = gtk::Paned::builder().orientation(gtk::Orientation::Horizontal).start_child(&tree_scroll).end_child(&list_col).position(250).vexpand(true).build();
        paned.add_css_class("card");
        col.append(&paned);
        let info = gtk::Label::new(None);
        info.set_xalign(0.0);
        info.add_css_class("dim-label");
        info.add_css_class("caption");
        info.set_widget_name("files.info");
        col.append(&info);
        col.append(&form::text(HINT, &["dim-label", "caption"]));
        view.set_content(Some(&col));

        let paths: Rc<RefCell<Vec<String>>> = Rc::default();
        let names: Rc<RefCell<Vec<String>>> = Rc::default();
        wire(&tree, &list, &paths, &names);
        let mut w = Self { window, source, buttons, path, watcom, watcom_text, copy, tree, list, info, paths, names, shown: None };
        w.refresh(ctl);
        w
    }

    pub fn close(self) {
        form::close_panel(&self.window, ids::FILES_WINDOW);
    }

    pub fn refresh(&mut self, ctl: &AppController) {
        let Some(view) = ctl.files() else { return };
        for b in &self.buttons {
            let (e, _) = ctl.state(&b.widget_name());
            set_enabled(b.upcast_ref(), &e, "");
        }
        if self.shown.as_ref() == Some(view) {
            return;
        }
        let old = self.shown.take();
        if old.as_ref().is_none_or(|o| o.sources != view.sources || o.source != view.source) {
            while let Some(c) = self.source.first_child() {
                self.source.remove(&c);
            }
            let d = form::choice(ids::FILES_SOURCE, &view.sources, (!view.sources.is_empty()).then_some(view.source));
            d.set_size_request(300, -1);
            self.source.append(&d);
        }
        self.path.set_label(&view.path);
        if old.as_ref().is_none_or(|o| o.tree != view.tree) {
            self.fill_tree(view);
        }
        self.watcom_text.set_label(view.watcom.as_deref().unwrap_or(""));
        self.watcom.set_visible(view.watcom.is_some());
        if old.as_ref().is_none_or(|o| o.copy != view.copy || o.sources != view.sources) {
            self.build_copy_bar(ctl, view);
        }
        if old.as_ref().is_none_or(|o| o.entries != view.entries || o.path != view.path || o.source != view.source) {
            while let Some(c) = self.list.first_child() {
                self.list.remove(&c);
            }
            for e in &view.entries {
                let glyph = if e.is_dir {
                    Glyph::Folder
                } else if e.text {
                    Glyph::TextFile
                } else {
                    Glyph::File
                };
                let row = gtk::ListBoxRow::builder().child(&file_row_box(&e.columns(), Some(glyph), false)).build();
                row.set_widget_name(&format!("files.row.{}", e.name));
                row.update_property(&[gtk::accessible::Property::Label(&e.name)]);
                self.list.append(&row);
            }
            *self.names.borrow_mut() = view.entries.iter().map(|e| e.name.clone()).collect();
        }
        let want = view.selected.as_ref().and_then(|n| view.entries.iter().position(|e| &e.name == n));
        if self.list.selected_row().map(|r| r.index() as usize) != want {
            match want.and_then(|i| self.list.row_at_index(i as i32)) {
                Some(r) => self.list.select_row(Some(&r)),
                None => self.list.unselect_all(),
            }
        }
        self.info.set_label(&view.info_line());
        self.shown = Some(view.clone());
    }

    /// The folder tree from the controller's flat list (depth-first, as far
    /// as it is expanded): click a folder to open it, its chevron to fold it.
    fn fill_tree(&self, view: &FilesView) {
        while let Some(c) = self.tree.first_child() {
            self.tree.remove(&c);
        }
        for t in &view.tree {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            b.set_margin_start(t.depth as i32 * 14);
            if t.has_children {
                let chev = gtk::Button::builder().child(&glyphs::glyph(if t.expanded { Glyph::ChevronDown } else { Glyph::ChevronRight }, 10)).build();
                chev.add_css_class("flat");
                chev.add_css_class("circular");
                chev.set_widget_name(&format!("files.toggle.{}", t.path));
                chev.set_tooltip_text(Some(if t.expanded { "Fold away its folders" } else { "Show its folders" }));
                let p = t.path.clone();
                chev.connect_clicked(move |_| {
                    let p = p.clone();
                    app::later(move || app::send(AppAction::FilesToggleFolder(p)));
                });
                b.append(&chev);
            } else {
                let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                spacer.set_size_request(26, -1);
                b.append(&spacer);
            }
            b.append(&glyphs::glyph(Glyph::Folder, 14));
            let l = gtk::Label::new(Some(if t.path == "/" { TOP_FOLDER } else { &t.name }));
            l.set_xalign(0.0);
            b.append(&l);
            let row = gtk::ListBoxRow::builder().child(&b).build();
            row.set_widget_name(&format!("files.folder.{}", t.path));
            self.tree.append(&row);
        }
        *self.paths.borrow_mut() = view.tree.iter().map(|t| t.path.clone()).collect();
        if let Some(i) = view.tree.iter().position(|t| t.current) {
            if let Some(r) = self.tree.row_at_index(i as i32) {
                self.tree.select_row(Some(&r));
            }
        }
    }

    fn build_copy_bar(&self, ctl: &AppController, view: &FilesView) {
        while let Some(c) = self.copy.first_child() {
            self.copy.remove(&c);
        }
        let Some(c) = &view.copy else { return };
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        bar.append(&gtk::Label::new(Some(&format!("Copy {} to", c.what))));
        bar.append(&form::choice(ids::COPY_DEST, &view.sources, Some(c.dest)));
        bar.append(&form::choice(ids::COPY_DIR, &c.dirs, c.dirs.iter().position(|d| *d == c.dest_dir)));
        bar.append(&form::check(cmd::COPY_REPLACE, "Replace", c.replace));
        let go = button_with(None, "Copy", cmd::COPY_GO);
        go.add_css_class("suggested-action");
        set_enabled(go.upcast_ref(), &ctl.enabled(&AppAction::CopyGo), "");
        bar.append(&go);
        bar.append(&button_with(None, "Cancel", cmd::COPY_CANCEL));
        self.copy.append(&bar);
        if let Some(why) = &c.blocked {
            let l = form::text(why, &["warning", "caption"]);
            l.set_widget_name("copy.blocked");
            self.copy.append(&l);
        }
    }
}

/// A file row (or the header): glyph, name, size, date, attributes.
fn file_row_box(cols: &[String; 4], glyph: Option<Glyph>, header: bool) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.set_margin_start(6);
    b.set_margin_end(6);
    b.set_margin_top(2);
    b.set_margin_bottom(2);
    match glyph {
        Some(g) => b.append(&glyphs::glyph(g, 14)),
        None => {
            let s = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            s.set_size_request(14, -1);
            b.append(&s);
        }
    }
    for (i, text) in cols.iter().enumerate() {
        let l = gtk::Label::new(Some(text));
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if header {
            l.add_css_class("dim-label");
            l.add_css_class("caption-heading");
        }
        if i == 0 {
            l.set_xalign(0.0);
            l.set_hexpand(true);
        } else {
            // A fixed width: the natural width is no wider than the request.
            l.set_size_request(WIDTHS[i - 1], -1);
            l.set_max_width_chars(1);
            l.set_xalign(if i == 1 { 1.0 } else { 0.0 });
            if !header && i == 3 {
                l.add_css_class("icon-mono");
                l.add_css_class("caption");
            }
        }
        b.append(&l);
    }
    b
}

/// The tree's and the list's clicks, the list's right-click menu and drops.
fn wire(tree: &gtk::ListBox, list: &gtk::ListBox, paths: &Rc<RefCell<Vec<String>>>, names: &Rc<RefCell<Vec<String>>>) {
    tree.connect_row_selected(glib::clone!(
        #[strong]
        paths,
        move |_, r| {
            if app::busy() {
                return;
            }
            if let Some(p) = r.and_then(|r| paths.borrow().get(r.index() as usize).cloned()) {
                app::later(move || app::send(AppAction::FilesGo(p)));
            }
        }
    ));
    list.connect_row_selected(glib::clone!(
        #[strong]
        names,
        move |_, r| {
            if app::busy() {
                return;
            }
            let name = r.and_then(|r| names.borrow().get(r.index() as usize).cloned());
            app::later(move || {
                // Only a real change (not the refresh's own).
                let same = app::with(|s| s.app.files().map(|f| f.selected.clone()) == Some(name.clone())).unwrap_or(true);
                if !same {
                    app::send(AppAction::FilesSelect(name));
                }
            });
        }
    ));
    list.connect_row_activated(glib::clone!(
        #[strong]
        names,
        move |_, r| {
            if let Some(name) = names.borrow().get(r.index() as usize).cloned() {
                app::later(move || app::send(AppAction::FilesOpen(name)));
            }
        }
    ));
    let right = gtk::GestureClick::new();
    right.set_button(gdk::BUTTON_SECONDARY);
    right.connect_pressed(glib::clone!(
        #[strong]
        names,
        #[weak]
        list,
        move |g, _, x, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            let name = list.row_at_y(y as i32).and_then(|r| names.borrow().get(r.index() as usize).cloned());
            app::later(move || {
                // Select the row clicked first, then the controller's menu.
                if let Some(n) = name {
                    app::send(AppAction::FilesSelect(Some(n)));
                }
                if let Some(m) = app::context_menu(app::ContextMenu::Files) {
                    crate::menu::popup(&list, &m, x, y);
                }
            });
        }
    ));
    list.add_controller(right);
    // Host files dropped on the list are imported into the open folder.
    let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    drop.connect_drop(|_, value, _, _| {
        let Ok(files) = value.get::<gdk::FileList>() else { return false };
        let paths: Vec<PathBuf> = files.files().iter().filter_map(|f| f.path()).collect();
        app::later(move || {
            dropped(paths);
        });
        true
    });
    list.add_controller(drop);
}

/// Host files dropped on the Files window's list (or the test hook's
/// `drop:`): imported into the open folder. `false` when the window is not open.
pub fn dropped(paths: Vec<PathBuf>) -> bool {
    if !app::with(|s| s.app.files().is_some()).unwrap_or(false) {
        return false;
    }
    let files: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file()).collect();
    if !files.is_empty() {
        app::send(AppAction::FilesImportPaths(files));
    }
    true
}

// ---- The editor ------------------------------------------------------------------------

pub struct EditorWindow {
    window: adw::Window,
    text: gtk::TextView,
    save: gtk::Button,
    note: gtk::Label,
    newline: gtk::Box,
    accents: gtk::Box,
    title: String,
    /// The text as the controller last gave it (saved).
    clean: RefCell<String>,
}

impl EditorWindow {
    pub fn new(ctl: &AppController) -> Option<Self> {
        let doc = ctl.editor()?;
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        let window = adw::Window::builder().title(&doc.title).default_width(780).default_height(600).content(&view).build();
        if let Some(main) = app::main_window() {
            window.set_transient_for(Some(&main));
        }
        window.set_widget_name(ids::EDITOR_WINDOW);
        crate::window::register(ids::EDITOR_WINDOW, &window);
        window.connect_close_request(|_| {
            app::later(app::editor_request_close);
            glib::Propagation::Stop
        });
        // Ctrl+S saves.
        let keys = gtk::ShortcutController::new();
        keys.set_scope(gtk::ShortcutScope::Local);
        keys.add_shortcut(gtk::Shortcut::new(gtk::ShortcutTrigger::parse_string("<Primary>s"), Some(gtk::CallbackAction::new(|_, _| {
            app::later(|| app::command(ids::EDITOR_SAVE));
            glib::Propagation::Stop
        }))));
        window.add_controller(keys);

        let col = gtk::Box::new(gtk::Orientation::Vertical, 8);
        col.set_margin_top(10);
        col.set_margin_bottom(10);
        col.set_margin_start(12);
        col.set_margin_end(12);
        let text = gtk::TextView::new();
        text.set_monospace(true);
        text.set_widget_name("editor.text");
        text.buffer().set_text(&doc.text);
        col.append(&gtk::ScrolledWindow::builder().vexpand(true).child(&text).css_classes(["card"]).build());
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let save = button_with(None, "Save to Disk", ids::EDITOR_SAVE);
        save.add_css_class("suggested-action");
        let newline = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let accents = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let underline = button_with(None, "Underline", ids::EDITOR_UNDERLINE);
        underline.set_tooltip_text(Some("Mark the selection as underlined (the ICON's underline codes, shown as ⟦ ⟧)"));
        row.append(&save);
        row.append(&newline);
        row.append(&accents);
        row.append(&underline);
        col.append(&row);
        let note = form::text("", &["dim-label", "caption"]);
        note.set_widget_name("editor.note");
        col.append(&note);
        view.set_content(Some(&col));
        window.present();
        text.grab_focus();
        let mut w = Self { window, text, save, note, newline, accents, title: doc.title.clone(), clean: RefCell::new(doc.text.clone()) };
        w.refresh(ctl);
        Some(w)
    }

    /// Same file still open?
    pub fn shows(&self, ctl: &AppController) -> bool {
        ctl.editor().is_some_and(|d| d.title == self.title)
    }

    pub fn refresh(&mut self, ctl: &AppController) {
        let Some(doc) = ctl.editor() else { return };
        set_enabled(self.save.upcast_ref(), &ctl.enabled(&AppAction::EditorSave(String::new())), "Save the text to the disk (Ctrl+S)");
        self.text.set_editable(doc.read_only.is_none());
        for (holder, id, items, sel) in [
            (&self.newline, ids::EDITOR_NEWLINE, NEWLINES.iter().map(|(_, l)| l.to_string()).collect::<Vec<_>>(), doc.newline),
            (&self.accents, ids::EDITOR_ACCENTS, ACCENTS.iter().map(|(_, l)| l.to_string()).collect::<Vec<_>>(), doc.accents),
        ] {
            let current = holder.first_child().and_then(|c| c.downcast::<gtk::DropDown>().ok());
            match current {
                Some(d) if d.selected() as usize == sel => {}
                Some(d) => d.set_selected(sel as u32),
                None => holder.append(&form::choice(id, &items, Some(sel))),
            }
        }
        let note = match &doc.read_only {
            Some(why) => format!("{} · read-only: {why}", doc.note),
            None => doc.note.clone(),
        };
        self.note.set_label(&note);
        if doc.warn {
            self.note.add_css_class("warning");
        } else {
            self.note.remove_css_class("warning");
        }
        *self.clean.borrow_mut() = doc.text.clone();
    }

    /// Unsaved changes in the text.
    pub fn dirty(&self) -> bool {
        self.text() != *self.clean.borrow()
    }

    /// Wrap the selection in the underline marks.
    pub fn underline(&self) {
        if !self.text.is_editable() {
            return;
        }
        let b = self.text.buffer();
        let (mut a, mut z) = b.selection_bounds().unwrap_or_else(|| {
            let i = b.iter_at_mark(&b.get_insert());
            (i, i)
        });
        let inner = b.text(&a, &z, false).to_string();
        b.delete(&mut a, &mut z);
        b.insert(&mut a, &format!("{UNDERLINE_ON}{inner}{UNDERLINE_OFF}"));
        self.text.grab_focus();
    }

    pub fn text(&self) -> String {
        let b = self.text.buffer();
        b.text(&b.start_iter(), &b.end_iter(), false).to_string()
    }

    pub fn close(self) {
        crate::window::unregister(ids::EDITOR_WINDOW);
        self.window.destroy();
    }
}
