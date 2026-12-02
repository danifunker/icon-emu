//! The Files window (the disk browser) and the text editor: views of
//! `AppController::files()` and `editor()`, shown exactly while the
//! controller has them.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::Message;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSMenuDelegate, 
    NSBackingStoreType, NSButton, NSColor, NSControlTextEditingDelegate, NSFont, NSLayoutAttribute, NSPopUpButton, NSScrollView, NSStackView, NSTableColumn, NSTableView,
    NSTableViewDataSource, NSTableViewDelegate, NSTextDelegate, NSTextField, NSTextView, NSTextViewDelegate, NSUserInterfaceItemIdentification,
    NSTextInputClient, NSUserInterfaceLayoutOrientation, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSIndexSet, NSNotification, NSPoint, NSRect, NSSize, NSString};

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::files::{FilesView, ACCENTS, NEWLINES, UNDERLINE_OFF, UNDERLINE_ON};
use icon_gui_core::controller::ids::{self, cmd};

use crate::ui::{button, checkbox, label, manual, ns, popup, Target};

/// Which window a close delegate belongs to.
#[derive(Clone, Copy)]
enum Which {
    Files,
    Editor,
}

pub struct TableIvars {
    rows: RefCell<Vec<[String; 4]>>,
    /// Each row's file name (the tree: each row's folder path).
    names: RefCell<Vec<String>>,
    /// Set while the shell changes the selection itself.
    syncing: Cell<bool>,
    /// This is the folder tree, not the file list.
    tree: Cell<bool>,
    /// The editor's text changed since it was opened or saved.
    dirty: Cell<bool>,
    /// The table this serves (for the right-click menu's row).
    table: RefCell<Option<Retained<NSTableView>>>,
}

fn table_data(mtm: MainThreadMarker, tree: bool) -> Retained<TableData> {
    let this = mtm.alloc::<TableData>().set_ivars(TableIvars {
        rows: RefCell::default(),
        names: RefCell::default(),
        syncing: Cell::new(false),
        tree: Cell::new(tree),
        dirty: Cell::new(false),
        table: RefCell::default(),
    });
    unsafe { msg_send![super(this), init] }
}

define_class!(
    /// The file table's data source and delegate; holds its own copy of the rows.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONFilesTable"]
    #[ivars = TableIvars]
    pub struct TableData;

    unsafe impl NSObjectProtocol for TableData {}

    unsafe impl NSTableViewDataSource for TableData {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _table: &NSTableView) -> isize {
            self.ivars().rows.borrow().len() as isize
        }

        #[unsafe(method(tableView:objectValueForTableColumn:row:))]
        fn object_value(&self, _table: &NSTableView, column: Option<&NSTableColumn>, row: isize) -> *mut AnyObject {
            let rows = self.ivars().rows.borrow();
            let (Some(col), Some(r)) = (column, rows.get(row as usize)) else { return std::ptr::null_mut() };
            let i = match col.identifier().to_string().as_str() {
                "name" => 0,
                "size" => 1,
                "date" => 2,
                _ => 3,
            };
            let s: Retained<AnyObject> = Retained::into_super(Retained::into_super(NSString::from_str(&r[i])));
            Retained::autorelease_return(s)
        }
    }

    unsafe impl NSControlTextEditingDelegate for TableData {}

    unsafe impl NSTextDelegate for TableData {
        #[unsafe(method(textDidChange:))]
        fn text_did_change(&self, _note: &NSNotification) {
            self.ivars().dirty.set(true);
        }
    }

    unsafe impl NSTextViewDelegate for TableData {}

    unsafe impl NSMenuDelegate for TableData {
        /// A right-click in the file list: select the row clicked, then the
        /// controller's menu (`AppController::files_menu`).
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &objc2_app_kit::NSMenu) {
            menu.removeAllItems();
            let Some(table) = self.ivars().table.borrow().clone() else { return };
            let row = table.clickedRow();
            if let Some(name) = (row >= 0).then(|| self.ivars().names.borrow().get(row as usize).cloned()).flatten() {
                crate::app::send(AppAction::FilesSelect(Some(name)));
            }
            if let Some(model) = crate::app::context_menu(crate::app::ContextMenu::Files) {
                crate::menu::fill(self.mtm(), &crate::app::target(), menu, &model);
            }
        }
    }

    unsafe impl NSTableViewDelegate for TableData {
        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selection_changed(&self, note: &NSNotification) {
            if self.ivars().syncing.get() {
                return;
            }
            let Some(table) = note.object().and_then(|o| o.downcast::<NSTableView>().ok()) else { return };
            let row = table.selectedRow();
            let name = (row >= 0).then(|| self.ivars().names.borrow().get(row as usize).cloned()).flatten();
            if self.ivars().tree.get() {
                if let Some(path) = name {
                    crate::app::send(AppAction::FilesGo(path));
                }
            } else {
                crate::app::send(AppAction::FilesSelect(name));
            }
        }
    }

    impl TableData {
        #[unsafe(method(doubleClicked:))]
        fn double_clicked(&self, sender: Option<&AnyObject>) {
            let Some(table) = sender.and_then(|s| s.downcast_ref::<NSTableView>()) else { return };
            let row = table.clickedRow();
            if let Some(name) = (row >= 0).then(|| self.ivars().names.borrow().get(row as usize).cloned()).flatten() {
                crate::app::send(if self.ivars().tree.get() { AppAction::FilesToggleFolder(name) } else { AppAction::FilesOpen(name) });
            }
        }

        #[unsafe(method(sourceChanged:))]
        fn source_changed(&self, sender: Option<&AnyObject>) {
            if let Some(p) = sender.and_then(|s| s.downcast_ref::<NSPopUpButton>()) {
                crate::app::send(AppAction::FilesSource(p.indexOfSelectedItem().max(0) as usize));
            }
        }

        #[unsafe(method(saveText:))]
        fn save_text(&self, _sender: Option<&AnyObject>) {
            crate::app::editor_save();
        }
    }
);

pub struct CloseIvars {
    which: Cell<u8>,
}

define_class!(
    /// Closing a window tells the controller; the window follows it.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONFilesClose"]
    #[ivars = CloseIvars]
    pub struct CloseDelegate;

    unsafe impl NSObjectProtocol for CloseDelegate {}

    unsafe impl NSWindowDelegate for CloseDelegate {
        /// The editor asks the controller first (unsaved changes), and closes
        /// when the controller drops the file.
        #[unsafe(method(windowShouldClose:))]
        fn should_close(&self, _w: &NSWindow) -> bool {
            let editor = self.ivars().which.get() == 1;
            if editor {
                crate::app::editor_request_close();
            }
            !editor
        }

        #[unsafe(method(windowWillClose:))]
        fn will_close(&self, _note: &NSNotification) {
            crate::app::send(match self.ivars().which.get() {
                0 => AppAction::CloseFiles,
                1 => AppAction::EditorClose,
                2 => AppAction::ClosePrinter,
                3 => AppAction::CloseNvram,
                5 => AppAction::CloseProperties,
                6 => AppAction::CloseNewNetwork,
                _ => AppAction::CloseTyping,
            });
        }
    }
);

fn close_delegate(mtm: MainThreadMarker, which: Which) -> Retained<CloseDelegate> {
    close_delegate_for(mtm, matches!(which, Which::Editor) as u8)
}

/// A close delegate: 0 the Files window, 1 the editor, 2 the Printer window,
/// 3 the NVRAM window, 4 the Type Text window, 5 the Properties window.
pub fn close_delegate_for(mtm: MainThreadMarker, which: u8) -> Retained<CloseDelegate> {
    let this = mtm.alloc::<CloseDelegate>().set_ivars(CloseIvars { which: Cell::new(which) });
    unsafe { msg_send![super(this), init] }
}

fn new_window(mtm: MainThreadMarker, size: NSSize, title: &str, id: &str) -> Retained<NSWindow> {
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable | NSWindowStyleMask::Miniaturizable;
    let w = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(mtm.alloc(), NSRect::new(NSPoint::new(0.0, 0.0), size), style, NSBackingStoreType::Buffered, false)
    };
    unsafe { w.setReleasedWhenClosed(false) };
    w.setTitle(&ns(title));
    w.setIdentifier(Some(&ns(id)));
    w.center();
    w
}

fn stack(mtm: MainThreadMarker, vertical: bool) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::new(), mtm);
    s.setOrientation(if vertical { NSUserInterfaceLayoutOrientation::Vertical } else { NSUserInterfaceLayoutOrientation::Horizontal });
    s.setSpacing(8.0);
    s.setAlignment(if vertical { NSLayoutAttribute::Leading } else { NSLayoutAttribute::CenterY });
    s
}

fn human(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

pub struct FilesWindow {
    pub window: Retained<NSWindow>,
    target: Retained<Target>,
    source: Retained<NSPopUpButton>,
    path: Retained<NSTextField>,
    table: Retained<NSTableView>,
    tree: Retained<NSTableView>,
    tree_data: Retained<TableData>,
    info: Retained<NSTextField>,
    /// The Watcom notice and its Fix button.
    watcom: Retained<NSStackView>,
    watcom_text: Retained<NSTextField>,
    /// The copy bar, rebuilt while a copy is set up.
    copy_bar: Retained<NSStackView>,
    buttons: Vec<(&'static str, Retained<NSButton>)>,
    data: Retained<TableData>,
    _close: Retained<CloseDelegate>,
    shown: Option<FilesView>,
}

impl FilesWindow {
    pub fn new(mtm: MainThreadMarker, target: &Target) -> Self {
        let window = new_window(mtm, NSSize::new(1100.0, 640.0), "Files", ids::FILES_WINDOW);
        let data = table_data(mtm, false);

        let top = stack(mtm, false);
        let source = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);
        source.setIdentifier(Some(&ns(ids::FILES_SOURCE)));
        unsafe {
            source.setTarget(Some(&data));
            source.setAction(Some(sel!(sourceChanged:)));
        }
        top.addArrangedSubview(&source);
        let mut buttons = Vec::new();
        for (title, id) in [("Open Image…", cmd::FILES_OPEN_IMAGE), ("Close Image", cmd::FILES_CLOSE_IMAGE), ("Refresh", cmd::FILES_REFRESH)] {
            let b = button(mtm, title, id, target, sel!(act:));
            top.addArrangedSubview(&b);
            buttons.push((id, b));
        }
        let actions = stack(mtm, false);
        for (title, id) in [
            ("Up", cmd::FILES_UP),
            ("Open in Editor", cmd::FILES_EDIT),
            ("Export…", cmd::FILES_EXPORT),
            ("Import…", cmd::FILES_IMPORT),
            ("Copy To…", cmd::FILES_COPY),
            ("New Folder…", cmd::FILES_NEW_FOLDER),
            ("Delete…", cmd::FILES_DELETE),
        ] {
            let b = button(mtm, title, id, target, sel!(act:));
            actions.addArrangedSubview(&b);
            buttons.push((id, b));
        }
        let path = label(mtm, "/", 13.0);
        path.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(12.0, 0.0)));

        let table = NSTableView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        for (id, title, width) in [("name", "Name", 220.0), ("size", "Size", 90.0), ("date", "Modified", 150.0), ("attrs", "Permissions and owner", 200.0)] {
            let c = NSTableColumn::initWithIdentifier(mtm.alloc(), &ns(id));
            c.setTitle(&ns(title));
            c.setWidth(width);
            table.addTableColumn(&c);
        }
        table.setUsesAlternatingRowBackgroundColors(true);
        table.setIdentifier(Some(&ns(ids::FILES_TABLE)));
        unsafe {
            table.setDataSource(Some(ProtocolObject::from_ref(&*data)));
            table.setDelegate(Some(ProtocolObject::from_ref(&*data)));
            table.setTarget(Some(&data));
            table.setDoubleAction(Some(sel!(doubleClicked:)));
        }
        *data.ivars().table.borrow_mut() = Some(table.clone());
        let menu = objc2_app_kit::NSMenu::new(mtm);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*data)));
        unsafe { table.setMenu(Some(&menu)) };
        let scroll = NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        scroll.setDocumentView(Some(&table));
        scroll.setHasVerticalScroller(true);
        manual(&scroll);

        // The folder tree: click a folder to open it, double-click to expand or collapse.
        let tree_data = table_data(mtm, true);
        let tree = NSTableView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        let col = NSTableColumn::initWithIdentifier(mtm.alloc(), &ns("name"));
        col.setTitle(&ns("Folders"));
        col.setWidth(220.0);
        tree.addTableColumn(&col);
        tree.setIdentifier(Some(&ns(ids::FILES_TREE)));
        unsafe {
            tree.setDataSource(Some(ProtocolObject::from_ref(&*tree_data)));
            tree.setDelegate(Some(ProtocolObject::from_ref(&*tree_data)));
            tree.setTarget(Some(&tree_data));
            tree.setDoubleAction(Some(sel!(doubleClicked:)));
        }
        let tree_scroll = NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        tree_scroll.setDocumentView(Some(&tree));
        tree_scroll.setHasVerticalScroller(true);
        manual(&tree_scroll);
        tree_scroll.widthAnchor().constraintEqualToConstant(240.0).setActive(true);
        let panes = stack(mtm, false);
        panes.setAlignment(NSLayoutAttribute::Top);
        panes.addArrangedSubview(&tree_scroll);
        panes.addArrangedSubview(&scroll);
        tree_scroll.heightAnchor().constraintEqualToAnchor(&scroll.heightAnchor()).setActive(true);

        let watcom = stack(mtm, false);
        let watcom_text = label(mtm, "", 11.0);
        watcom_text.setTextColor(Some(&NSColor::systemOrangeColor()));
        watcom_text.setPreferredMaxLayoutWidth(900.0);
        let fix = button(mtm, "Fix", cmd::FILES_FIX_WATCOM, target, sel!(act:));
        buttons.push((cmd::FILES_FIX_WATCOM, fix.clone()));
        watcom.addArrangedSubview(&watcom_text);
        watcom.addArrangedSubview(&fix);
        watcom.setHidden(true);
        let copy_bar = stack(mtm, false);
        copy_bar.setHidden(true);

        let info = label(mtm, "", 11.0);
        info.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let hint = label(mtm, "Double-click a folder to open it, a text file to edit it.", 11.0);
        hint.setTextColor(Some(&NSColor::secondaryLabelColor()));

        let content = stack(mtm, true);
        content.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 12.0, bottom: 12.0, right: 12.0 });
        content.addArrangedSubview(&top);
        content.addArrangedSubview(&actions);
        content.addArrangedSubview(&path);
        content.addArrangedSubview(&watcom);
        content.addArrangedSubview(&copy_bar);
        content.addArrangedSubview(&panes);
        content.addArrangedSubview(&info);
        content.addArrangedSubview(&hint);
        panes.widthAnchor().constraintEqualToAnchor_constant(&content.widthAnchor(), -24.0).setActive(true);
        scroll.heightAnchor().constraintGreaterThanOrEqualToConstant(300.0).setActive(true);
        window.setContentView(Some(&content));
        let close = close_delegate(mtm, Which::Files);
        window.setDelegate(Some(ProtocolObject::from_ref(&*close)));
        window.makeKeyAndOrderFront(None);
        Self {
            window,
            target: target.retain(),
            source,
            path,
            table,
            tree,
            tree_data,
            info,
            watcom,
            watcom_text,
            copy_bar,
            buttons,
            data,
            _close: close,
            shown: None,
        }
    }

    fn rebuild_copy_bar(&self, app: &AppController, view: &FilesView) {
        for v in self.copy_bar.arrangedSubviews().iter() {
            self.copy_bar.removeArrangedSubview(&v);
            v.removeFromSuperview();
        }
        let Some(c) = &view.copy else {
            self.copy_bar.setHidden(true);
            return;
        };
        let mtm = MainThreadMarker::from(&*self.window);
        let t = &*self.target;
        self.copy_bar.setHidden(false);
        self.copy_bar.addArrangedSubview(&label(mtm, &format!("Copy {} to", c.what), 12.0));
        let dests: Vec<(String, bool)> = view.sources.iter().enumerate().map(|(i, s)| (s.clone(), i == c.dest)).collect();
        self.copy_bar.addArrangedSubview(&popup(mtm, ids::COPY_DEST, &dests, t));
        let dirs: Vec<(String, bool)> = c.dirs.iter().map(|d| (d.clone(), *d == c.dest_dir)).collect();
        self.copy_bar.addArrangedSubview(&popup(mtm, ids::COPY_DIR, &dirs, t));
        self.copy_bar.addArrangedSubview(&checkbox(mtm, "Replace", cmd::COPY_REPLACE, c.replace, t, sel!(act:)));
        let go = button(mtm, "Copy", cmd::COPY_GO, t, sel!(act:));
        let e = app.enabled(&AppAction::CopyGo);
        go.setEnabled(e.is_yes());
        go.setToolTip(e.reason().map(ns).as_deref());
        self.copy_bar.addArrangedSubview(&go);
        self.copy_bar.addArrangedSubview(&button(mtm, "Cancel", cmd::COPY_CANCEL, t, sel!(act:)));
        if let Some(why) = &c.blocked {
            let l = label(mtm, why, 11.0);
            l.setTextColor(Some(&NSColor::systemOrangeColor()));
            self.copy_bar.addArrangedSubview(&l);
        }
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.files() else { return };
        for (id, b) in &self.buttons {
            let e = app.action_for(id).map(|a| app.enabled(&a));
            b.setEnabled(e.as_ref().is_none_or(|e| e.is_yes()));
            b.setToolTip(e.as_ref().and_then(|e| e.reason()).map(ns).as_deref());
        }
        if self.shown.as_ref() == Some(view) {
            return;
        }
        let iv = self.data.ivars();
        let reload = self.shown.as_ref().is_none_or(|s| s.entries != view.entries || s.path != view.path || s.source != view.source);
        if self.shown.as_ref().is_none_or(|s| s.sources != view.sources || s.source != view.source) {
            self.source.removeAllItems();
            for s in &view.sources {
                self.source.addItemWithTitle(&ns(s));
            }
            if !view.sources.is_empty() {
                self.source.selectItemAtIndex(view.source as isize);
            }
        }
        self.path.setStringValue(&ns(&view.path));
        // The tree.
        if self.shown.as_ref().is_none_or(|s| s.tree != view.tree) {
            let tv = self.tree_data.ivars();
            *tv.rows.borrow_mut() = view
                .tree
                .iter()
                .map(|t| {
                    let mark = if !t.has_children { "  " } else if t.expanded { "▾ " } else { "▸ " };
                    let name = if t.path == "/" { "/ (top)".to_string() } else { t.name.clone() };
                    [format!("{}{mark}{name}", "    ".repeat(t.depth)), String::new(), String::new(), String::new()]
                })
                .collect();
            *tv.names.borrow_mut() = view.tree.iter().map(|t| t.path.clone()).collect();
            tv.syncing.set(true);
            self.tree.reloadData();
            if let Some(i) = view.tree.iter().position(|t| t.current) {
                self.tree.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(i), false);
                self.tree.scrollRowToVisible(i as isize);
            }
            tv.syncing.set(false);
        }
        // The Watcom notice.
        self.watcom.setHidden(view.watcom.is_none());
        self.watcom_text.setStringValue(&ns(view.watcom.as_deref().unwrap_or("")));
        // The copy bar.
        if self.shown.as_ref().is_none_or(|s| s.copy != view.copy || s.sources != view.sources) {
            self.rebuild_copy_bar(app, view);
        }
        if reload {
            *iv.rows.borrow_mut() = view
                .entries
                .iter()
                .map(|e| {
                    [
                        if e.is_dir { format!("{}/", e.name) } else { e.name.clone() },
                        if e.is_dir { String::new() } else { human(e.size) },
                        e.date.clone(),
                        e.attrs.clone(),
                    ]
                })
                .collect();
            *iv.names.borrow_mut() = view.entries.iter().map(|e| e.name.clone()).collect();
            iv.syncing.set(true);
            self.table.reloadData();
            iv.syncing.set(false);
        }
        let want = view.selected.as_ref().and_then(|n| view.entries.iter().position(|e| &e.name == n));
        if want.map(|w| w as isize) != Some(self.table.selectedRow()).filter(|r| *r >= 0) {
            iv.syncing.set(true);
            match want {
                Some(i) => {
                    self.table.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(i), false);
                    self.table.scrollRowToVisible(i as isize);
                }
                None => unsafe { self.table.deselectAll(None) },
            }
            iv.syncing.set(false);
        }
        let info = match (&view.problem, &view.read_only) {
            (Some(p), _) => p.clone(),
            (None, ro) => {
                let space = format!("{} free of {}", human(view.free_bytes), human(view.total_bytes));
                match ro {
                    Some(why) => format!("{space} · read-only: {why}"),
                    None => space,
                }
            }
        };
        self.info.setStringValue(&ns(&info));
        self.shown = Some(view.clone());
    }
}

pub struct EditorWindow {
    pub window: Retained<NSWindow>,
    text: Retained<NSTextView>,
    save: Retained<NSButton>,
    note: Retained<NSTextField>,
    newline: Retained<NSPopUpButton>,
    accents: Retained<NSPopUpButton>,
    data: Retained<TableData>,
    _close: Retained<CloseDelegate>,
    title: String,
}

impl EditorWindow {
    pub fn new(mtm: MainThreadMarker, app: &AppController, target: &Target) -> Option<Self> {
        let doc = app.editor()?;
        let window = new_window(mtm, NSSize::new(720.0, 560.0), &doc.title, ids::EDITOR_WINDOW);
        let scroll = NSTextView::scrollableTextView(mtm);
        let text = scroll.documentView().and_then(|d| d.downcast::<NSTextView>().ok()).expect("a scrollable text view holds a text view");
        text.setString(&ns(&doc.text));
        text.setFont(Some(&NSFont::userFixedPitchFontOfSize(13.0).unwrap_or_else(|| NSFont::systemFontOfSize(13.0))));
        text.setRichText(false);
        text.setAutomaticQuoteSubstitutionEnabled(false);
        text.setAutomaticDashSubstitutionEnabled(false);
        text.setAutomaticSpellingCorrectionEnabled(false);
        text.setAutomaticTextReplacementEnabled(false);
        text.setEditable(doc.read_only.is_none());
        manual(&scroll);
        let data = table_data(mtm, false);
        text.setDelegate(Some(ProtocolObject::from_ref(&*data)));
        let save = unsafe { NSButton::buttonWithTitle_target_action(&ns("Save to Disk"), Some(&data), Some(sel!(saveText:)), mtm) };
        save.setIdentifier(Some(&ns(ids::EDITOR_SAVE)));
        save.setKeyEquivalent(&ns("s"));
        save.setKeyEquivalentModifierMask(objc2_app_kit::NSEventModifierFlags::Command);
        let note = label(mtm, "", 11.0);
        note.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let newline = popup(mtm, ids::EDITOR_NEWLINE, &NEWLINES.iter().enumerate().map(|(i, (_, l))| (l.to_string(), i == doc.newline)).collect::<Vec<_>>(), target);
        let accents = popup(mtm, ids::EDITOR_ACCENTS, &ACCENTS.iter().enumerate().map(|(i, (_, l))| (l.to_string(), i == doc.accents)).collect::<Vec<_>>(), target);
        let underline = button(mtm, "Underline", ids::EDITOR_UNDERLINE, target, sel!(underline:));
        underline.setToolTip(Some(&ns("Mark the selection as underlined (the ICON's underline codes, shown as ⟦ ⟧)")));
        let bottom = stack(mtm, false);
        bottom.addArrangedSubview(&save);
        bottom.addArrangedSubview(&newline);
        bottom.addArrangedSubview(&accents);
        bottom.addArrangedSubview(&underline);
        let notes = stack(mtm, true);
        notes.addArrangedSubview(&bottom);
        notes.addArrangedSubview(&note);
        let content = stack(mtm, true);
        content.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 12.0, bottom: 12.0, right: 12.0 });
        content.addArrangedSubview(&scroll);
        content.addArrangedSubview(&notes);
        scroll.widthAnchor().constraintEqualToAnchor_constant(&content.widthAnchor(), -24.0).setActive(true);
        scroll.heightAnchor().constraintGreaterThanOrEqualToConstant(300.0).setActive(true);
        window.setContentView(Some(&content));
        let close = close_delegate(mtm, Which::Editor);
        window.setDelegate(Some(ProtocolObject::from_ref(&*close)));
        window.makeKeyAndOrderFront(None);
        note.setPreferredMaxLayoutWidth(680.0);
        let mut w = Self { window, text, save, note, newline, accents, data, _close: close, title: doc.title.clone() };
        w.refresh(app);
        Some(w)
    }

    /// Same file still open?
    pub fn shows(&self, app: &AppController) -> bool {
        app.editor().is_some_and(|d| d.title == self.title)
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some(doc) = app.editor() else { return };
        let ro = app.enabled(&AppAction::EditorSave(String::new()));
        self.save.setEnabled(ro.is_yes());
        self.text.setEditable(doc.read_only.is_none());
        self.newline.selectItemAtIndex(doc.newline as isize);
        self.accents.selectItemAtIndex(doc.accents as isize);
        self.note.setStringValue(&ns(&doc.note));
        self.note.setTextColor(Some(&*(if doc.warn { NSColor::systemOrangeColor() } else { NSColor::secondaryLabelColor() })));
        if self.text.string().to_string() == doc.text {
            self.data.ivars().dirty.set(false);
        }
    }

    /// Unsaved changes in the text.
    pub fn dirty(&self) -> bool {
        self.data.ivars().dirty.get()
    }

    /// Wrap the selection in the underline marks.
    pub fn underline(&self) {
        if !self.text.isEditable() {
            return;
        }
        let r = self.text.selectedRange();
        let all = self.text.string().to_string();
        let utf16: Vec<u16> = all.encode_utf16().collect();
        let start = r.location.min(utf16.len());
        let end = (r.location + r.length).min(utf16.len());
        let inner = String::from_utf16_lossy(&utf16[start..end]);
        let marked = format!("{UNDERLINE_ON}{inner}{UNDERLINE_OFF}");
        // SAFETY: a range within the text (clamped above).
        unsafe { self.text.insertText_replacementRange(&ns(&marked), r) };
        self.data.ivars().dirty.set(true);
    }

    pub fn text(&self) -> String {
        self.text.string().to_string()
    }
}
