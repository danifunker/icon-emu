//! The Properties window, after IRIS's settings: the sections on the left
//! (icon, title, one-line summary), the chosen section's form on the right,
//! drawn from `AppController::properties()`'s field kinds. Every control
//! reports to the controller by its widget id.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSControlTextEditingDelegate, NSFont, NSImageView, NSLayoutAttribute, NSScrollView, NSStackView, NSTableColumn,
    NSTableView, NSTableViewDataSource, NSTableViewDelegate, NSTableViewStyle, NSUserInterfaceItemIdentification,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSIndexSet, NSNotification, NSPoint, NSRect, NSSize};

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::ids;
use icon_gui_core::controller::properties::{PropertiesView, Section};

use crate::ui::{label, manual, ns, Target};

/// The sections list's width, and the window's narrowest.
const LIST: f64 = 230.0;
const MIN_WIDTH: f64 = 860.0;
/// What is left for a field's text: less the form's margins (24 each side),
/// the names (120), the gap after them (14) and a scroller (16).
const FORM_TEXT: f64 = MIN_WIDTH - LIST - 48.0 - 120.0 - 14.0 - 16.0;

fn stack(mtm: MainThreadMarker, vertical: bool, spacing: f64) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::new(), mtm);
    s.setOrientation(if vertical { NSUserInterfaceLayoutOrientation::Vertical } else { NSUserInterfaceLayoutOrientation::Horizontal });
    s.setSpacing(spacing);
    s.setAlignment(if vertical { NSLayoutAttribute::Leading } else { NSLayoutAttribute::CenterY });
    s
}

pub struct SectionsIvars {
    rows: RefCell<Vec<Section>>,
    syncing: Cell<bool>,
}

define_class!(
    /// The section list's data source and delegate.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONPropertySections"]
    #[ivars = SectionsIvars]
    pub struct Sections;

    unsafe impl NSObjectProtocol for Sections {}

    unsafe impl NSTableViewDataSource for Sections {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _table: &NSTableView) -> isize {
            self.ivars().rows.borrow().len() as isize
        }
    }

    unsafe impl NSControlTextEditingDelegate for Sections {}

    unsafe impl NSTableViewDelegate for Sections {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for(&self, _table: &NSTableView, _column: Option<&NSTableColumn>, row: isize) -> Option<Retained<NSView>> {
            let rows = self.ivars().rows.borrow();
            rows.get(row as usize).map(|s| section_row(self.mtm(), s))
        }

        #[unsafe(method(tableView:heightOfRow:))]
        fn height(&self, _table: &NSTableView, _row: isize) -> f64 {
            44.0
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selection_changed(&self, note: &NSNotification) {
            if self.ivars().syncing.get() {
                return;
            }
            let Some(table) = note.object().and_then(|o| o.downcast::<NSTableView>().ok()) else { return };
            let row = table.selectedRow();
            if row >= 0 {
                crate::app::send(AppAction::PropertiesSection(row as usize));
            }
        }
    }
);

fn section_row(mtm: MainThreadMarker, s: &Section) -> Retained<NSView> {
    let pic = NSImageView::new(mtm);
    pic.setImage(crate::glyphs::image(s.icon, s.title, 16.0).as_deref());
    pic.setContentTintColor(Some(&NSColor::controlAccentColor()));
    manual(&pic);
    pic.widthAnchor().constraintEqualToConstant(24.0).setActive(true);
    let title = label(mtm, s.title, 13.0);
    let sub = label(mtm, &s.summary, 10.5);
    sub.setTextColor(Some(&NSColor::secondaryLabelColor()));
    sub.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
    manual(&sub);
    sub.widthAnchor().constraintLessThanOrEqualToConstant(170.0).setActive(true);
    let lines = stack(mtm, true, 1.0);
    lines.addArrangedSubview(&title);
    lines.addArrangedSubview(&sub);
    let row = stack(mtm, false, 8.0);
    row.setEdgeInsets(NSEdgeInsets { top: 3.0, left: 4.0, bottom: 3.0, right: 4.0 });
    row.addArrangedSubview(&pic);
    row.addArrangedSubview(&lines);
    row.setIdentifier(Some(&ns(&format!("props.section.{}", s.id))));
    Retained::into_super(row)
}

pub struct PropertiesWindow {
    pub window: Retained<NSWindow>,
    target: Retained<Target>,
    list: Retained<NSTableView>,
    list_data: Retained<Sections>,
    form: Retained<NSView>,
    _close: Retained<crate::files_window::CloseDelegate>,
    shown: Option<PropertiesView>,
}

impl PropertiesWindow {
    pub fn new(mtm: MainThreadMarker, target: &Target) -> Self {
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable | NSWindowStyleMask::Miniaturizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(900.0, 600.0)),
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setIdentifier(Some(&ns(ids::PROPERTIES_WINDOW)));
        let close = crate::files_window::close_delegate_for(mtm, 5);
        window.setDelegate(Some(ProtocolObject::from_ref(&*close)));

        let list_data: Retained<Sections> = {
            let this = mtm.alloc::<Sections>().set_ivars(SectionsIvars { rows: RefCell::default(), syncing: Cell::new(false) });
            unsafe { msg_send![super(this), init] }
        };
        let list = NSTableView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        list.addTableColumn(&NSTableColumn::initWithIdentifier(mtm.alloc(), &ns("section")));
        list.setHeaderView(None);
        list.setStyle(NSTableViewStyle::SourceList);
        list.setIdentifier(Some(&ns(ids::PROPERTIES_SECTIONS)));
        unsafe {
            list.setDataSource(Some(ProtocolObject::from_ref(&*list_data)));
            list.setDelegate(Some(ProtocolObject::from_ref(&*list_data)));
        }
        let list_scroll = NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        list_scroll.setDocumentView(Some(&list));
        list_scroll.setDrawsBackground(false);
        manual(&list_scroll);
        list_scroll.widthAnchor().constraintEqualToConstant(LIST).setActive(true);

        // Flipped, so the form starts at the top of its scroll view.
        let form: Retained<NSView> = Retained::into_super(crate::ui::FlippedView::new(mtm));
        let form_scroll = NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        form_scroll.setDocumentView(Some(&form));
        form_scroll.setHasVerticalScroller(true);
        form_scroll.setDrawsBackground(false);
        manual(&form_scroll);
        manual(&form);
        form.widthAnchor().constraintEqualToAnchor(&form_scroll.contentView().widthAnchor()).setActive(true);
        form.topAnchor().constraintEqualToAnchor(&form_scroll.contentView().topAnchor()).setActive(true);

        let content = stack(mtm, false, 0.0);
        content.setAlignment(NSLayoutAttribute::Top);
        content.addArrangedSubview(&list_scroll);
        content.addArrangedSubview(&form_scroll);
        list_scroll.heightAnchor().constraintEqualToAnchor(&content.heightAnchor()).setActive(true);
        form_scroll.heightAnchor().constraintEqualToAnchor(&content.heightAnchor()).setActive(true);
        window.setContentView(Some(&content));
        // The scroll views have no size of their own: give the window one.
        content.widthAnchor().constraintGreaterThanOrEqualToConstant(MIN_WIDTH).setActive(true);
        content.heightAnchor().constraintGreaterThanOrEqualToConstant(560.0).setActive(true);
        window.center();
        window.makeKeyAndOrderFront(None);
        Self { window, target: target.retain(), list, list_data, form, _close: close, shown: None }
    }

    /// Whether this window shows `slot`'s properties.
    pub fn shows(&self, slot: usize) -> bool {
        self.shown.as_ref().is_none_or(|v| v.slot == slot)
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.properties() else { return };
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        self.window.setTitle(&ns(&view.title));
        let iv = self.list_data.ivars();
        if *iv.rows.borrow() != view.sections {
            *iv.rows.borrow_mut() = view.sections.clone();
            iv.syncing.set(true);
            self.list.reloadData();
            iv.syncing.set(false);
        }
        if self.list.selectedRow() != view.selected as isize {
            iv.syncing.set(true);
            self.list.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(view.selected), false);
            iv.syncing.set(false);
        }
        let changed = self.shown.as_ref().is_none_or(|s| s.selected != view.selected || s.sections.get(s.selected) != view.sections.get(view.selected));
        if changed {
            self.build_form(app, &view.sections[view.selected]);
        }
        self.shown = Some(view);
    }

    /// A refresh nobody asked for (the link's status, which changes on its
    /// own): not while a menu is open or a field is being typed in.
    pub fn refresh_idle(&mut self, app: &AppController) {
        let fields = self.shown.as_ref().and_then(|v| v.sections.get(v.selected)).map(|s| s.fields.as_slice()).unwrap_or_default();
        if !crate::form::busy(&self.window, fields) {
            self.refresh(app);
        }
    }

    fn build_form(&self, app: &AppController, section: &Section) {
        let mtm = MainThreadMarker::from(&*self.window);
        for v in self.form.subviews().iter() {
            v.removeFromSuperview();
        }
        let col = stack(mtm, true, 14.0);
        col.setEdgeInsets(NSEdgeInsets { top: 20.0, left: 24.0, bottom: 20.0, right: 24.0 });
        let heading = label(mtm, section.title, 20.0);
        heading.setFont(Some(&NSFont::boldSystemFontOfSize(20.0)));
        col.addArrangedSubview(&heading);
        for f in &section.fields {
            col.addArrangedSubview(&crate::form::field_row(mtm, &self.target, app, f, FORM_TEXT));
        }
        self.form.addSubview(&col);
        manual(&col);
        col.topAnchor().constraintEqualToAnchor(&self.form.topAnchor()).setActive(true);
        col.leadingAnchor().constraintEqualToAnchor(&self.form.leadingAnchor()).setActive(true);
        col.trailingAnchor().constraintLessThanOrEqualToAnchor(&self.form.trailingAnchor()).setActive(true);
        col.bottomAnchor().constraintEqualToAnchor(&self.form.bottomAnchor()).setActive(true);
    }

}
