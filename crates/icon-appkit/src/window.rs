//! The main window, after IRIS: the machine library in a sidebar on the left
//! (only for choosing a machine, plus adding and removing workstations), and
//! on the right the selected machine: its summary while it is off, its screen
//! while it runs, with the status bar's device lights underneath. The
//! toolbar holds the machine's controls.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSMenuDelegate, NSWindowDelegate, 
    NSBackingStoreType, NSBezelStyle, NSButton, NSColor, NSControlSize, NSControlTextEditingDelegate, NSFont, NSImageView, NSLayoutAttribute, NSScrollView, NSSplitViewController,
    NSSplitViewItem, NSStackView, NSStackViewGravity, NSTableColumn, NSTableView, NSTableViewDataSource, NSTableViewDelegate, NSTableViewStyle,
    NSTextField, NSToolbar, NSUserInterfaceItemIdentification, NSUserInterfaceLayoutOrientation, NSView, NSViewController, NSWindow,
    NSWindowStyleMask, NSWindowToolbarStyle,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSIndexSet, NSNotification, NSPoint, NSRect, NSSize};

use icon_gui_core::controller::app::AppController;
use icon_gui_core::controller::app::LibraryItem;
use icon_gui_core::controller::chrome::{Icon, Light, MachineRow, Summary};
use icon_gui_core::controller::ids::{self, cmd};

use crate::display::DisplayView;
use crate::ui::{button, label, manual, ns, Target};

fn stack(mtm: MainThreadMarker, vertical: bool, spacing: f64) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::new(), mtm);
    s.setOrientation(if vertical { NSUserInterfaceLayoutOrientation::Vertical } else { NSUserInterfaceLayoutOrientation::Horizontal });
    s.setSpacing(spacing);
    s.setAlignment(if vertical { NSLayoutAttribute::Leading } else { NSLayoutAttribute::CenterY });
    s
}

/// Pin `v` to all four edges of `to`.
fn fill(v: &NSView, to: &NSView) {
    manual(v);
    v.leadingAnchor().constraintEqualToAnchor(&to.leadingAnchor()).setActive(true);
    v.trailingAnchor().constraintEqualToAnchor(&to.trailingAnchor()).setActive(true);
    v.topAnchor().constraintEqualToAnchor(&to.topAnchor()).setActive(true);
    v.bottomAnchor().constraintEqualToAnchor(&to.bottomAnchor()).setActive(true);
}

// ---- The library -----------------------------------------------------------------

pub struct LibraryIvars {
    rows: RefCell<Vec<LibraryItem>>,
    syncing: Cell<bool>,
    table: RefCell<Option<Retained<NSTableView>>>,
}

define_class!(
    /// The machine list's data source and delegate.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONLibrary"]
    #[ivars = LibraryIvars]
    pub struct Library;

    unsafe impl NSObjectProtocol for Library {}

    unsafe impl NSTableViewDataSource for Library {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _table: &NSTableView) -> isize {
            self.ivars().rows.borrow().len() as isize
        }
    }

    unsafe impl NSControlTextEditingDelegate for Library {}

    unsafe impl NSMenuDelegate for Library {
        /// A right-click on a machine: its menu, from `AppController::machine_menu`.
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &objc2_app_kit::NSMenu) {
            menu.removeAllItems();
            let Some(table) = self.ivars().table.borrow().clone() else { return };
            let row = table.clickedRow();
            let Some(item) = (row >= 0).then(|| self.ivars().rows.borrow().get(row as usize).cloned()).flatten() else { return };
            let which = match item {
                LibraryItem::Network { row, .. } => crate::app::ContextMenu::Network(row.id),
                LibraryItem::Machine { network, row } => {
                    if crate::app::open_network().as_deref() == Some(network.as_str()) {
                        crate::app::ContextMenu::Machine(row.slot)
                    } else {
                        crate::app::ContextMenu::Network(network)
                    }
                }
            };
            if let Some(model) = crate::app::context_menu(which) {
                crate::menu::fill(self.mtm(), &crate::app::target(), menu, &model);
            }
        }
    }

    unsafe impl NSTableViewDelegate for Library {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for(&self, _table: &NSTableView, _column: Option<&NSTableColumn>, row: isize) -> Option<Retained<NSView>> {
            let rows = self.ivars().rows.borrow();
            rows.get(row as usize).map(|r| match r {
                LibraryItem::Network { row, expanded, running, .. } => network_row(self.mtm(), row, *expanded, *running),
                LibraryItem::Machine { row, .. } => machine_row(self.mtm(), row),
            })
        }

        #[unsafe(method(tableView:heightOfRow:))]
        fn height(&self, _table: &NSTableView, row: isize) -> f64 {
            match self.ivars().rows.borrow().get(row as usize) {
                Some(LibraryItem::Network { .. }) => 40.0,
                _ => 42.0,
            }
        }

        /// Networks are headings, not selections: clicking one folds it.
        #[unsafe(method(tableView:shouldSelectRow:))]
        fn should_select(&self, _table: &NSTableView, row: isize) -> bool {
            matches!(self.ivars().rows.borrow().get(row as usize), Some(LibraryItem::Machine { .. }))
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selection_changed(&self, note: &NSNotification) {
            if self.ivars().syncing.get() {
                return;
            }
            let Some(table) = note.object().and_then(|o| o.downcast::<NSTableView>().ok()) else { return };
            let row = table.selectedRow();
            let item = (row >= 0).then(|| self.ivars().rows.borrow().get(row as usize).cloned()).flatten();
            if let Some(LibraryItem::Machine { row, .. }) = item {
                crate::app::command(&row.id);
            }
        }
    }

    impl Library {
        /// A click on a network heading folds it or shows its machines.
        #[unsafe(method(rowClicked:))]
        fn row_clicked(&self, sender: Option<&objc2::runtime::AnyObject>) {
            let Some(table) = sender.and_then(|s| s.downcast_ref::<NSTableView>()) else { return };
            let row = table.clickedRow();
            let item = (row >= 0).then(|| self.ivars().rows.borrow().get(row as usize).cloned()).flatten();
            if let Some(LibraryItem::Network { toggle, .. }) = item {
                crate::app::command(&toggle);
            }
        }

        /// A double-click on a network heading opens it.
        #[unsafe(method(rowDoubleClicked:))]
        fn row_double_clicked(&self, sender: Option<&objc2::runtime::AnyObject>) {
            let Some(table) = sender.and_then(|s| s.downcast_ref::<NSTableView>()) else { return };
            let row = table.clickedRow();
            let item = (row >= 0).then(|| self.ivars().rows.borrow().get(row as usize).cloned()).flatten();
            if let Some(LibraryItem::Network { row, .. }) = item {
                crate::app::command(&row.widget);
            }
        }
    }
);

/// A network heading: its fold chevron, name (in the accent colour while
/// open), what it is, and a green dot while its machines run.
fn network_row(mtm: MainThreadMarker, n: &icon_gui_core::controller::app::NetworkRow, expanded: bool, running: bool) -> Retained<NSView> {
    let chevron = NSImageView::new(mtm);
    let symbol = if expanded { "chevron.down" } else { "chevron.right" };
    chevron.setImage(objc2_app_kit::NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(symbol), Some(&ns(if expanded { "Fold" } else { "Show" }))).as_deref());
    chevron.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
    manual(&chevron);
    chevron.widthAnchor().constraintEqualToConstant(12.0).setActive(true);
    let pic = NSImageView::new(mtm);
    pic.setImage(crate::glyphs::image(Icon::Network, &n.name, 15.0).as_deref());
    pic.setContentTintColor(Some(&*(if running { NSColor::systemGreenColor() } else if n.current { NSColor::controlAccentColor() } else { NSColor::secondaryLabelColor() })));
    let name = label(mtm, &n.name, 12.5);
    name.setFont(Some(&NSFont::boldSystemFontOfSize(12.5)));
    if !n.current {
        name.setTextColor(Some(&NSColor::secondaryLabelColor()));
    }
    let sub = label(mtm, &if n.current { format!("{} · open", n.summary) } else { n.summary.clone() }, 10.5);
    sub.setTextColor(Some(&NSColor::tertiaryLabelColor()));
    let lines = stack(mtm, true, 0.0);
    lines.addArrangedSubview(&name);
    lines.addArrangedSubview(&sub);
    let row = stack(mtm, false, 6.0);
    row.setEdgeInsets(NSEdgeInsets { top: 2.0, left: 0.0, bottom: 2.0, right: 4.0 });
    row.addArrangedSubview(&chevron);
    row.addArrangedSubview(&pic);
    row.addArrangedSubview(&lines);
    row.setIdentifier(Some(&ns(&n.widget)));
    Retained::into_super(row)
}

fn machine_tint(r: &MachineRow) -> Retained<NSColor> {
    if r.trouble {
        NSColor::systemRedColor()
    } else if r.running {
        NSColor::systemGreenColor()
    } else {
        NSColor::secondaryLabelColor()
    }
}

/// A library row: the machine's picture (tinted green while it runs, red
/// with its trouble light on), its name and its node.
fn machine_row(mtm: MainThreadMarker, r: &MachineRow) -> Retained<NSView> {
    let pic = NSImageView::new(mtm);
    pic.setImage(crate::glyphs::image(r.icon, &r.name, 20.0).as_deref());
    pic.setContentTintColor(Some(&machine_tint(r)));
    manual(&pic);
    pic.widthAnchor().constraintEqualToConstant(28.0).setActive(true);
    let name = label(mtm, &r.name, 13.0);
    name.setFont(Some(&NSFont::boldSystemFontOfSize(13.0)));
    let sub = label(mtm, &if r.running { format!("{} · running", r.subtitle) } else { r.subtitle.clone() }, 11.0);
    sub.setTextColor(Some(&NSColor::secondaryLabelColor()));
    let lines = stack(mtm, true, 1.0);
    lines.addArrangedSubview(&name);
    lines.addArrangedSubview(&sub);
    let row = stack(mtm, false, 8.0);
    row.setEdgeInsets(NSEdgeInsets { top: 4.0, left: 22.0, bottom: 4.0, right: 4.0 });
    row.addArrangedSubview(&pic);
    row.addArrangedSubview(&lines);
    row.setIdentifier(Some(&ns(&r.id)));
    Retained::into_super(row)
}

// ---- Keeping the screen at 4:3 -------------------------------------------------

thread_local! {
    /// The page the screen fills and the sidebar beside it, for sizing the window.
    static FIT: RefCell<Option<(Retained<NSView>, Retained<NSSplitViewItem>)>> = const { RefCell::new(None) };
}

/// The window size nearest `width` whose page is exactly 4:3, given how much
/// of the window is not the page (sidebar, title bar, toolbar, status bar),
/// and no taller than the screen allows (then narrower instead).
fn fitted_size(window: &NSWindow, width: f64) -> Option<NSSize> {
    FIT.with(|f| {
        let f = f.borrow();
        let (page, side) = f.as_ref()?;
        let side_w = if side.isCollapsed() { 0.0 } else { side.viewController(MainThreadMarker::from(window)).view().frame().size.width };
        let chrome_h = window.frame().size.height - page.frame().size.height;
        let max_h = window.screen().map(|s| s.visibleFrame().size.height).unwrap_or(f64::MAX);
        let mut page_w = (width - side_w).max(320.0);
        if page_w * 3.0 / 4.0 + chrome_h > max_h {
            page_w = (max_h - chrome_h) * 4.0 / 3.0;
        }
        Some(NSSize::new((side_w + page_w).round(), (page_w * 3.0 / 4.0 + chrome_h).round()))
    })
}

define_class!(
    /// The main window's delegate: resizing keeps the screen 4:3, and losing
    /// the keyboard (another window or app in front) lets go of held keys.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONMainWindowDelegate"]
    pub struct WindowDelegate;

    unsafe impl NSObjectProtocol for WindowDelegate {}

    unsafe impl NSWindowDelegate for WindowDelegate {
        #[unsafe(method(windowWillResize:toSize:))]
        fn will_resize(&self, window: &NSWindow, to: NSSize) -> NSSize {
            fitted_size(window, to.width).unwrap_or(to)
        }

        #[unsafe(method(windowDidResignKey:))]
        fn did_resign_key(&self, _note: &NSNotification) {
            crate::app::send(icon_gui_core::controller::app::AppAction::FocusLost);
        }
    }
);

// ---- The window ------------------------------------------------------------------

pub struct MainWindow {
    pub window: Retained<NSWindow>,
    pub display: Retained<DisplayView>,
    target: Retained<Target>,
    toolbar: Retained<NSToolbar>,
    /// The toolbar's items need validating (`take_validate`).
    validate: bool,
    _toolbar_delegate: Retained<crate::toolbar::Delegate>,
    _split: Retained<NSSplitViewController>,
    library: Retained<NSTableView>,
    library_data: Retained<Library>,
    screen: Retained<NSView>,
    summary: Retained<NSView>,
    summary_shown: Option<Summary>,
    state: Retained<NSTextField>,
    toast: Retained<NSTextField>,
    toast_until: Option<std::time::Instant>,
    lights: Retained<NSStackView>,
    light_buttons: Vec<(&'static str, Retained<NSButton>)>,
    lights_shown: Vec<Light>,
    /// When the status bar's text (it has the program counter, new every
    /// frame) was last set.
    state_at: Option<std::time::Instant>,
    /// The exit keys, always shown in the status bar.
    exit_keys: Retained<NSTextField>,
    _delegate: Retained<WindowDelegate>,
    /// The capture / full-screen reminder over the screen.
    hint: crate::display::HintPill,
}

impl MainWindow {
    /// The test hook's `shot:`: this window, with its screen showing `picture`.
    pub fn shot(&self, picture: &icon_gui_core::controller::app::Picture, path: &std::path::Path) -> Result<(), String> {
        let screen = crate::shot::Screen { view: &self.display, picture, pill: Some(self.hint.view()) };
        crate::shot::save(&self.window, Some(screen), &[&self.library], path)
    }

    /// The test hook's `size:`: resize the window as a drag would, so it
    /// keeps the screen 4:3. Says the sizes it got.
    pub fn resize(&self, width: f64, height: f64) -> String {
        let size = fitted_size(&self.window, width).unwrap_or(NSSize::new(width, height));
        let mut frame = self.window.frame();
        frame.origin.y += frame.size.height - size.height;
        frame.size = size;
        self.window.setFrame_display(frame, true);
        let d = self.display.frame().size;
        format!("window {}x{}, screen {}x{}", self.window.frame().size.width, self.window.frame().size.height, d.width, d.height)
    }

    pub fn new(mtm: MainThreadMarker, target: Retained<Target>, app: &AppController) -> Self {
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::FullSizeContentView;
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1120.0, 720.0));
        let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(mtm.alloc(), rect, style, NSBackingStoreType::Buffered, false) };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setAcceptsMouseMovedEvents(true);
        window.setIdentifier(Some(&ns(ids::WINDOW)));
        window.setMinSize(NSSize::new(720.0, 420.0));
        window.setToolbarStyle(NSWindowToolbarStyle::Unified);

        // ---- Sidebar: the machines.
        let library_data: Retained<Library> = {
            let this = mtm.alloc::<Library>().set_ivars(LibraryIvars { rows: RefCell::default(), syncing: Cell::new(false), table: RefCell::default() });
            unsafe { msg_send![super(this), init] }
        };
        let library = NSTableView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        let col = NSTableColumn::initWithIdentifier(mtm.alloc(), &ns("machine"));
        library.addTableColumn(&col);
        library.setHeaderView(None);
        library.setStyle(NSTableViewStyle::SourceList);
        library.setIdentifier(Some(&ns("library")));
        unsafe {
            library.setDataSource(Some(ProtocolObject::from_ref(&*library_data)));
            library.setDelegate(Some(ProtocolObject::from_ref(&*library_data)));
        }
        *library_data.ivars().table.borrow_mut() = Some(library.clone());
        unsafe {
            library.setTarget(Some(&library_data));
            library.setAction(Some(sel!(rowClicked:)));
            library.setDoubleAction(Some(sel!(rowDoubleClicked:)));
        }
        let menu = objc2_app_kit::NSMenu::new(mtm);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*library_data)));
        unsafe { library.setMenu(Some(&menu)) };
        let scroll = NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        scroll.setDocumentView(Some(&library));
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        let small = |icon: Icon, what: &str, id: &str| {
            let b = unsafe { NSButton::buttonWithImage_target_action(&crate::glyphs::image(icon, what, 12.0).expect("SF Symbol"), Some(&*target), Some(sel!(act:)), mtm) };
            b.setBordered(false);
            b.setIdentifier(Some(&ns(id)));
            b.setToolTip(Some(&ns(what)));
            b
        };
        let foot = stack(mtm, false, 10.0);
        foot.setEdgeInsets(NSEdgeInsets { top: 6.0, left: 12.0, bottom: 8.0, right: 12.0 });
        foot.addArrangedSubview(&small(Icon::Add, "New network…", cmd::NEW_NETWORK));
        let side = NSView::new(mtm);
        side.addSubview(&scroll);
        side.addSubview(&foot);
        manual(&scroll);
        manual(&foot);
        scroll.topAnchor().constraintEqualToAnchor(&side.safeAreaLayoutGuide().topAnchor()).setActive(true);
        scroll.leadingAnchor().constraintEqualToAnchor(&side.leadingAnchor()).setActive(true);
        scroll.trailingAnchor().constraintEqualToAnchor(&side.trailingAnchor()).setActive(true);
        scroll.bottomAnchor().constraintEqualToAnchor(&foot.topAnchor()).setActive(true);
        foot.leadingAnchor().constraintEqualToAnchor(&side.leadingAnchor()).setActive(true);
        foot.bottomAnchor().constraintEqualToAnchor(&side.bottomAnchor()).setActive(true);
        let side_vc = NSViewController::new(mtm);
        side_vc.setView(&side);

        // ---- Content: the summary or the screen, and the status bar.
        let content = NSView::new(mtm);
        let page = NSView::new(mtm);
        let screen = NSView::new(mtm);
        screen.setWantsLayer(true);
        if let Some(l) = screen.layer() {
            l.setBackgroundColor(Some(&objc2_core_graphics::CGColor::new_generic_gray(0.0, 1.0)));
        }
        let display = DisplayView::new(mtm);
        display.setIdentifier(Some(&ns(ids::DISPLAY)));
        screen.addSubview(&display);
        manual(&display);
        display.centerXAnchor().constraintEqualToAnchor(&screen.centerXAnchor()).setActive(true);
        display.centerYAnchor().constraintEqualToAnchor(&screen.centerYAnchor()).setActive(true);
        display.widthAnchor().constraintEqualToAnchor_multiplier(&display.heightAnchor(), 4.0 / 3.0).setActive(true);
        display.widthAnchor().constraintLessThanOrEqualToAnchor(&screen.widthAnchor()).setActive(true);
        display.heightAnchor().constraintLessThanOrEqualToAnchor(&screen.heightAnchor()).setActive(true);
        let grow_w = display.widthAnchor().constraintEqualToAnchor(&screen.widthAnchor());
        grow_w.setPriority(490.0);
        grow_w.setActive(true);
        let grow_h = display.heightAnchor().constraintEqualToAnchor(&screen.heightAnchor());
        grow_h.setPriority(490.0);
        grow_h.setActive(true);
        let hint = crate::display::HintPill::new(mtm, &screen);
        let summary = NSView::new(mtm);
        page.addSubview(&screen);
        page.addSubview(&summary);
        fill(&screen, &page);
        fill(&summary, &page);

        let bar = stack(mtm, false, 10.0);
        bar.setEdgeInsets(NSEdgeInsets { top: 4.0, left: 12.0, bottom: 4.0, right: 12.0 });
        let state = label(mtm, "", 11.0);
        state.setIdentifier(Some(&ns(ids::STATUS)));
        state.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let toast = label(mtm, "", 11.0);
        // Long text is cut short; it must never push the window wider.
        for (l, keep) in [(&state, 300.0), (&toast, 250.0)] {
            l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
            l.setContentCompressionResistancePriority_forOrientation(keep, objc2_app_kit::NSLayoutConstraintOrientation::Horizontal);
        }
        bar.addView_inGravity(&state, NSStackViewGravity::Leading);
        bar.addView_inGravity(&toast, NSStackViewGravity::Leading);
        let exit_keys = label(mtm, "", 11.0);
        exit_keys.setFont(Some(&NSFont::boldSystemFontOfSize(11.0)));
        exit_keys.setTextColor(Some(&NSColor::secondaryLabelColor()));
        bar.addView_inGravity(&exit_keys, NSStackViewGravity::Trailing);
        let lights = stack(mtm, false, 8.0);
        bar.addView_inGravity(&lights, NSStackViewGravity::Trailing);
        manual(&bar);
        manual(&page);
        content.addSubview(&page);
        content.addSubview(&bar);
        page.topAnchor().constraintEqualToAnchor(&content.safeAreaLayoutGuide().topAnchor()).setActive(true);
        page.leadingAnchor().constraintEqualToAnchor(&content.leadingAnchor()).setActive(true);
        page.trailingAnchor().constraintEqualToAnchor(&content.trailingAnchor()).setActive(true);
        page.bottomAnchor().constraintEqualToAnchor(&bar.topAnchor()).setActive(true);
        bar.leadingAnchor().constraintEqualToAnchor(&content.leadingAnchor()).setActive(true);
        bar.trailingAnchor().constraintEqualToAnchor(&content.trailingAnchor()).setActive(true);
        bar.bottomAnchor().constraintEqualToAnchor(&content.bottomAnchor()).setActive(true);
        bar.heightAnchor().constraintEqualToConstant(28.0).setActive(true);
        let content_vc = NSViewController::new(mtm);
        content_vc.setView(&content);

        let split = NSSplitViewController::new(mtm);
        let side_item = NSSplitViewItem::sidebarWithViewController(&side_vc);
        side_item.setMinimumThickness(210.0);
        side_item.setMaximumThickness(320.0);
        split.addSplitViewItem(&side_item);
        FIT.with(|f| *f.borrow_mut() = Some((page.clone(), side_item.clone())));
        split.addSplitViewItem(&NSSplitViewItem::splitViewItemWithViewController(&content_vc));
        window.setContentViewController(Some(&split));
        window.setContentSize(NSSize::new(1120.0, 720.0));

        let (toolbar, toolbar_delegate) = crate::toolbar::new(mtm, app.toolbar(), &target);
        window.setToolbar(Some(&toolbar));
        // Open with the screen at 960 x 720, a 4:3 page.
        window.layoutIfNeeded();
        let side_w = side_item.viewController(mtm).view().frame().size.width;
        if let Some(size) = fitted_size(&window, side_w + 960.0) {
            let mut f = window.frame();
            f.size = size;
            window.setFrame_display(f, false);
        }
        window.center();
        let delegate: Retained<WindowDelegate> = unsafe { msg_send![WindowDelegate::alloc(mtm), init] };
        window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

        let mut w = Self {
            window,
            display,
            target,
            toolbar,
            _toolbar_delegate: toolbar_delegate,
            _split: split,
            library,
            library_data,
            screen,
            summary,
            summary_shown: None,
            state,
            toast,
            toast_until: None,
            state_at: None,
            validate: true,
            lights,
            light_buttons: Vec::new(),
            lights_shown: Vec::new(),
            exit_keys,
            _delegate: delegate,
            hint,
        };
        w.refresh(app);
        w.window.makeKeyAndOrderFront(None);
        w
    }

    /// Rebuild the summary page from the controller's model.
    fn build_summary(&mut self, app: &AppController, s: &Summary) {
        let mtm = MainThreadMarker::from(&*self.window);
        for v in self.summary.subviews().iter() {
            v.removeFromSuperview();
        }
        let t = &*self.target;
        let col = stack(mtm, true, 10.0);
        col.setAlignment(NSLayoutAttribute::CenterX);
        // The screen as it was when the machine was switched off, as IRIS
        // shows a stopped machine; else the machine's picture.
        let last = app.last_screen(app.selected()).and_then(|(px, _)| crate::display::rgba_image(icon_gui_core::controller::app::SCREEN_W, icon_gui_core::controller::app::SCREEN_H, px));
        match (last, &s.last_screen) {
            (Some(cg), Some(caption)) => {
                let img = objc2_app_kit::NSImage::initWithCGImage_size(
                    <objc2_app_kit::NSImage as objc2::AllocAnyThread>::alloc(),
                    &cg,
                    NSSize::new(480.0, 360.0),
                );
                let view = NSImageView::new(mtm);
                view.setImage(Some(&img));
                view.setImageScaling(objc2_app_kit::NSImageScaling::ScaleAxesIndependently);
                view.setAlphaValue(0.55);
                view.setWantsLayer(true);
                if let Some(l) = view.layer() {
                    l.setCornerRadius(8.0);
                    l.setMasksToBounds(true);
                    l.setMagnificationFilter(unsafe { objc2_quartz_core::kCAFilterNearest });
                }
                manual(&view);
                view.widthAnchor().constraintEqualToConstant(400.0).setActive(true);
                view.heightAnchor().constraintEqualToConstant(300.0).setActive(true);
                col.addArrangedSubview(&view);
                let c = label(mtm, caption, 11.0);
                c.setTextColor(Some(&NSColor::tertiaryLabelColor()));
                col.addArrangedSubview(&c);
            }
            _ => {
                let pic = NSImageView::new(mtm);
                pic.setImage(crate::glyphs::image(s.icon, &s.title, 56.0).as_deref());
                pic.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
                col.addArrangedSubview(&pic);
            }
        }
        let title = label(mtm, &s.title, 24.0);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(24.0)));
        col.addArrangedSubview(&title);
        let sub = label(mtm, &s.subtitle, 13.0);
        sub.setTextColor(Some(&NSColor::secondaryLabelColor()));
        col.addArrangedSubview(&sub);
        if let Some(w) = &s.warning {
            let l = label(mtm, w, 12.0);
            l.setTextColor(Some(&NSColor::systemOrangeColor()));
            col.addArrangedSubview(&l);
        }
        let power = button(mtm, "Power On", cmd::POWER, t, sel!(act:));
        power.setBezelStyle(NSBezelStyle::Push);
        power.setControlSize(NSControlSize::Large);
        power.setKeyEquivalent(&ns("\r"));
        col.addArrangedSubview(&power);
        col.setCustomSpacing_afterView(18.0, &power);

        let grid = stack(mtm, true, 8.0);
        for r in &s.rows {
            let line = stack(mtm, false, 10.0);
            let name = label(mtm, r.label, 12.0);
            name.setTextColor(Some(&NSColor::secondaryLabelColor()));
            name.setAlignment(objc2_app_kit::NSTextAlignment::Right);
            manual(&name);
            name.widthAnchor().constraintEqualToConstant(90.0).setActive(true);
            line.addArrangedSubview(&name);
            let value = label(mtm, &r.value, 12.0);
            if r.label == "Location" {
                crate::ui::show_whole(&value, 420.0);
            } else {
                value.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
            }
            manual(&value);
            value.widthAnchor().constraintLessThanOrEqualToConstant(420.0).setActive(true);
            line.addArrangedSubview(&value);
            if let Some((title, id)) = &r.action {
                let b = button(mtm, title, id, t, sel!(act:));
                b.setBezelStyle(NSBezelStyle::Badge);
                b.setControlSize(NSControlSize::Small);
                line.addArrangedSubview(&b);
            }
            grid.addArrangedSubview(&line);
        }
        col.addArrangedSubview(&grid);
        self.summary.addSubview(&col);
        manual(&col);
        col.centerXAnchor().constraintEqualToAnchor(&self.summary.centerXAnchor()).setActive(true);
        col.centerYAnchor().constraintEqualToAnchor(&self.summary.centerYAnchor()).setActive(true);
    }

    fn build_lights(&mut self, lights: &[Light]) {
        let mtm = MainThreadMarker::from(&*self.window);
        for (_, b) in self.light_buttons.drain(..) {
            self.lights.removeArrangedSubview(&b);
            b.removeFromSuperview();
        }
        for l in lights {
            let img = crate::glyphs::image(l.icon, &l.tooltip, 13.0).expect("SF Symbol");
            let b = unsafe { NSButton::buttonWithImage_target_action(&img, Some(&*self.target), Some(sel!(act:)), mtm) };
            b.setBordered(false);
            b.setIdentifier(Some(&ns(l.id)));
            self.lights.addArrangedSubview(&b);
            self.light_buttons.push((l.id, b));
        }
    }

    /// Everything but the screen's pixels, after an action changed state.
    pub fn refresh(&mut self, app: &AppController) {
        // The library.
        let rows = app.library();
        let iv = self.library_data.ivars();
        if *iv.rows.borrow() != rows {
            *iv.rows.borrow_mut() = rows;
            iv.syncing.set(true);
            self.library.reloadData();
            iv.syncing.set(false);
        }
        // The selected machine of the open network.
        let want = iv.rows.borrow().iter().position(|i| matches!(i, LibraryItem::Machine { network, row } if network == app.network_id() && row.slot == app.selected()));
        if want.map(|w| w as isize) != Some(self.library.selectedRow()).filter(|r| *r >= 0) {
            iv.syncing.set(true);
            match want {
                Some(w) => self.library.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(w), false),
                None => unsafe { self.library.deselectAll(None) },
            }
            iv.syncing.set(false);
        }
        // The page: the screen while on, the summary while off.
        let on = app.is_on(app.selected());
        self.screen.setHidden(!on);
        self.summary.setHidden(on);
        if !on {
            let s = app.summary();
            if self.summary_shown.as_ref() != Some(&s) {
                self.build_summary(app, &s);
                self.summary_shown = Some(s);
            }
        }
        self.window.setTitle(&ns(&app.machine_label(app.selected())));
        self.window.setSubtitle(&ns(&format!("{} · {}", if on { "Running" } else { "Off" }, app.network_name())));
        crate::toolbar::refresh(&self.toolbar, app.toolbar());
        self.validate = true;
        self.state_at = None;
        self.draw_status(app);
    }

    /// The toolbar, if its items need validating since the last call. The
    /// caller does it once the shell is no longer borrowed: validation asks
    /// the controller (`app::state_of`), and while it is borrowed every item
    /// would come out disabled.
    pub fn take_validate(&mut self) -> Option<Retained<NSToolbar>> {
        std::mem::take(&mut self.validate).then(|| self.toolbar.clone())
    }

    fn draw_status(&mut self, app: &AppController) {
        self.hint.show(if app.full_screen() { None } else { app.capture_hint() });
        let bar = app.status_bar();
        let rebuilt = self.lights_shown.iter().map(|l| l.id).ne(bar.lights.iter().map(|l| l.id));
        if rebuilt {
            self.build_lights(&bar.lights);
        }
        for (i, ((_, b), l)) in self.light_buttons.iter().zip(&bar.lights).enumerate() {
            if !rebuilt && self.lights_shown.get(i) == Some(l) {
                continue;
            }
            b.setEnabled(l.enabled);
            b.setToolTip(Some(&ns(&l.tooltip)));
            let tint = if l.fault {
                NSColor::systemRedColor()
            } else if l.active && l.enabled {
                NSColor::systemGreenColor()
            } else if l.enabled {
                NSColor::secondaryLabelColor()
            } else {
                NSColor::tertiaryLabelColor()
            };
            b.setContentTintColor(Some(&tint));
        }
        self.lights_shown = bar.lights;
        // Ten times a second is plenty to read, and each change lays the bar out.
        let now = std::time::Instant::now();
        if self.state_at.is_none_or(|t| now.duration_since(t).as_millis() >= 100) {
            self.state_at = Some(now);
            self.state.setStringValue(&ns(&bar.state));
        }
        if self.exit_keys.stringValue().to_string() != bar.exit_keys {
            self.exit_keys.setStringValue(&ns(&bar.exit_keys));
        }
    }

    /// Bring the open network's machines in the library up to date without
    /// reading the other networks' files. The trouble light blinks with the
    /// machine's work, so it only re-tints the row's picture. False when
    /// something else changed and the library needs a `refresh`.
    fn sync_machines(&self, app: &AppController) -> bool {
        let mut rows = self.library_data.ivars().rows.borrow_mut();
        let machines = app.machines();
        let mut seen = 0;
        for (i, item) in rows.iter_mut().enumerate() {
            let LibraryItem::Machine { network, row } = item else { continue };
            if network != app.network_id() {
                continue;
            }
            let Some(now) = machines.get(seen) else { return false };
            seen += 1;
            if row == now {
                continue;
            }
            if *row != (MachineRow { trouble: row.trouble, ..now.clone() }) {
                return false;
            }
            row.trouble = now.trouble;
            // No view: the row is scrolled out, and is built from `rows` when it shows.
            let view = self.library.viewAtColumn_row_makeIfNecessary(0, i as isize, false);
            if let Some(pic) = view.and_then(|v| v.subviews().iter().find_map(|s| s.downcast::<NSImageView>().ok())) {
                pic.setContentTintColor(Some(&machine_tint(row)));
            }
        }
        // None listed: the network is folded.
        seen == 0 || seen == machines.len()
    }

    /// The per-frame part: the screen, the library's dots and the status bar.
    pub fn draw(&mut self, app: &AppController) {
        if app.is_on(app.selected()) {
            self.display.show(&app.picture());
        }
        if !self.sync_machines(app) || self.screen.isHidden() == app.is_on(app.selected()) {
            self.refresh(app);
        } else {
            self.draw_status(app);
        }
        if self.toast_until.is_some_and(|t| std::time::Instant::now() >= t) {
            self.toast_until = None;
            self.toast.setStringValue(&ns(""));
        }
    }

    pub fn toast(&mut self, text: &str) {
        self.toast.setStringValue(&ns(text));
        self.toast_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(6));
    }

    pub fn focus_display(&self) {
        self.window.makeFirstResponder(Some(&self.display));
    }
}
