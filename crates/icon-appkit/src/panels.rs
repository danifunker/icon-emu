//! The NVRAM window, the Type Text window and full screen: views of
//! `AppController::nvram()`, `typing()` and `full_screen()`, shown exactly
//! while the controller has them.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{sel, MainThreadMarker};
use objc2_app_kit::{
    NSApplication, NSApplicationPresentationOptions, NSBackingStoreType, NSColor, NSFont, NSLayoutAttribute, NSScreen, NSStackView,
    NSTextField, NSTextView, NSUserInterfaceItemIdentification, NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize};

use icon_gui_core::controller::app::AppController;
use icon_gui_core::controller::ids::{self, cmd};

use crate::display::DisplayView;
use crate::ui::{button, checkbox, field, label, manual, ns, popup, Target};
use icon_gui_core::controller::nvram::{NvKind, NvramView, LOADERS};
use objc2::Message;

fn stack(mtm: MainThreadMarker, vertical: bool, spacing: f64) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::new(), mtm);
    s.setOrientation(if vertical { NSUserInterfaceLayoutOrientation::Vertical } else { NSUserInterfaceLayoutOrientation::Horizontal });
    s.setSpacing(spacing);
    s.setAlignment(if vertical { NSLayoutAttribute::Leading } else { NSLayoutAttribute::CenterY });
    s
}

fn window(mtm: MainThreadMarker, size: NSSize, title: &str, id: &str, close: u8) -> (Retained<NSWindow>, Retained<crate::files_window::CloseDelegate>) {
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable | NSWindowStyleMask::Miniaturizable;
    let w = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(mtm.alloc(), NSRect::new(NSPoint::new(0.0, 0.0), size), style, NSBackingStoreType::Buffered, false)
    };
    unsafe { w.setReleasedWhenClosed(false) };
    w.setTitle(&ns(title));
    w.setIdentifier(Some(&ns(id)));
    let delegate = crate::files_window::close_delegate_for(mtm, close);
    w.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    w.center();
    (w, delegate)
}


// ---- NVRAM ---------------------------------------------------------------------

/// One machine's NVRAM, laid out as the web page's NVRAM panel: each setting
/// with its control (only valid values offered) and what it means, then the
/// raw words, the bits with no known meaning, nv_config's report, and
/// Load / Save / Back to Built-in Settings.
pub struct NvramWindow {
    pub window: Retained<NSWindow>,
    target: Retained<Target>,
    /// The Settings page (the fields, grouped) and the Advanced page (words, report).
    settings: Retained<NSView>,
    advanced: Retained<NSView>,
    _close: Retained<crate::files_window::CloseDelegate>,
    shown: Option<NvramView>,
}

/// A tab's page: a flipped view in a scroll view, so it starts at the top.
fn tab_page(mtm: MainThreadMarker, tabs: &objc2_app_kit::NSTabView, title: &str) -> Retained<NSView> {
    let page: Retained<NSView> = Retained::into_super(crate::ui::FlippedView::new(mtm));
    let scroll = objc2_app_kit::NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
    scroll.setDocumentView(Some(&page));
    scroll.setHasVerticalScroller(true);
    scroll.setDrawsBackground(false);
    manual(&page);
    page.widthAnchor().constraintEqualToAnchor(&scroll.contentView().widthAnchor()).setActive(true);
    page.topAnchor().constraintEqualToAnchor(&scroll.contentView().topAnchor()).setActive(true);
    let item = objc2_app_kit::NSTabViewItem::new();
    item.setLabel(&ns(title));
    item.setView(Some(&scroll));
    tabs.addTabViewItem(&item);
    page
}

/// Put `content` at the top of `page`, replacing what was there.
fn fill_page(page: &NSView, content: &NSView) {
    for v in page.subviews().iter() {
        v.removeFromSuperview();
    }
    page.addSubview(content);
    manual(content);
    content.topAnchor().constraintEqualToAnchor(&page.topAnchor()).setActive(true);
    content.leadingAnchor().constraintEqualToAnchor(&page.leadingAnchor()).setActive(true);
    content.bottomAnchor().constraintEqualToAnchor(&page.bottomAnchor()).setActive(true);
}

impl NvramWindow {
    pub fn new(mtm: MainThreadMarker, target: &Target) -> Self {
        let (window, close) = window(mtm, NSSize::new(900.0, 700.0), "NVRAM", ids::NVRAM_WINDOW, 3);
        let tabs = objc2_app_kit::NSTabView::new(mtm);
        let settings = tab_page(mtm, &tabs, "Settings");
        let advanced = tab_page(mtm, &tabs, "Advanced");
        window.setContentView(Some(&tabs));
        window.makeKeyAndOrderFront(None);
        Self { window, target: target.retain(), settings, advanced, _close: close, shown: None }
    }

    /// Same machine still shown?
    pub fn shows(&self, slot: usize) -> bool {
        self.shown.as_ref().is_none_or(|v| v.slot == slot)
    }

    /// Rebuild the pages when what they show changed (after an edit took).
    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.nvram() else { return };
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        let mtm = MainThreadMarker::from(&*self.window);
        let t = &*self.target;
        self.window.setTitle(&ns(&view.title));

        // ---- Settings: the fields, in groups, each with what it means.
        let content = stack(mtm, true, 8.0);
        content.setEdgeInsets(NSEdgeInsets { top: 16.0, left: 20.0, bottom: 20.0, right: 20.0 });
        let note = label(mtm, &view.note, 12.0);
        note.setTextColor(Some(&*(if view.warn { NSColor::systemOrangeColor() } else { NSColor::secondaryLabelColor() })));
        note.setPreferredMaxLayoutWidth(820.0);
        content.addArrangedSubview(&note);
        for (heading, names) in view.groups {
            let h = label(mtm, heading, 13.0);
            h.setFont(Some(&NSFont::boldSystemFontOfSize(13.0)));
            content.addArrangedSubview(&h);
            content.setCustomSpacing_afterView(4.0, &h);
            for row in view.rows.iter().filter(|r| names.contains(&r.name)) {
                let line = stack(mtm, false, 12.0);
                line.setAlignment(NSLayoutAttribute::FirstBaseline);
                let name = label(mtm, row.label, 12.0);
                name.setAlignment(objc2_app_kit::NSTextAlignment::Right);
                name.setTextColor(Some(&NSColor::secondaryLabelColor()));
                manual(&name);
                name.widthAnchor().constraintEqualToConstant(130.0).setActive(true);
                line.addArrangedSubview(&name);
                let control: Retained<NSView> = match row.kind {
                    NvKind::Loaders => {
                        let s = stack(mtm, false, 10.0);
                        for (key, title) in LOADERS {
                            s.addArrangedSubview(&checkbox(mtm, title, &ids::nvram_loader(key), row.has_loader(key), t, sel!(value:)));
                        }
                        Retained::into_super(s)
                    }
                    NvKind::Check => Retained::into_super(Retained::into_super(checkbox(mtm, "", &ids::nvram_field(row.name), row.value == "yes", t, sel!(value:)))),
                    NvKind::Select(_) => Retained::into_super(Retained::into_super(Retained::into_super(popup(mtm, &ids::nvram_field(row.name), &AppController::select_options(row), t)))),
                    NvKind::Number(_) | NvKind::Text => {
                        let f = field(mtm, &ids::nvram_field(row.name), &row.value, if row.name == "crtc" { 250.0 } else { 120.0 }, t);
                        f.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(12.0, 0.0)));
                        Retained::into_super(Retained::into_super(f))
                    }
                };
                // A fixed-width column, so the explanations line up.
                let column = stack(mtm, false, 0.0);
                column.addArrangedSubview(&control);
                manual(&column);
                column.widthAnchor().constraintEqualToConstant(320.0).setActive(true);
                line.addArrangedSubview(&column);
                let meaning = label(mtm, &row.meaning, 11.0);
                meaning.setTextColor(Some(&NSColor::secondaryLabelColor()));
                meaning.setPreferredMaxLayoutWidth(360.0);
                line.addArrangedSubview(&meaning);
                content.addArrangedSubview(&line);
            }
            content.setCustomSpacing_afterView(16.0, &content.arrangedSubviews().lastObject().expect("a row"));
        }
        fill_page(&self.settings, &content);

        // ---- Advanced: the words, unknown bits, the report, load and save.
        let adv = stack(mtm, true, 10.0);
        adv.setEdgeInsets(NSEdgeInsets { top: 16.0, left: 20.0, bottom: 20.0, right: 20.0 });
        let words_title = label(mtm, "The chip's 16 words (hex). Edit one and press Return.", 12.0);
        words_title.setFont(Some(&NSFont::boldSystemFontOfSize(12.0)));
        adv.addArrangedSubview(&words_title);
        for half in 0..2 {
            let words = stack(mtm, false, 6.0);
            for i in half * 8..half * 8 + 8 {
                words.addArrangedSubview(&label(mtm, &format!("w{i}"), 11.0));
                let f = field(mtm, &ids::nvram_word(i), &format!("{:04X}", view.words[i]), 52.0, t);
                f.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(12.0, 0.0)));
                words.addArrangedSubview(&f);
            }
            adv.addArrangedSubview(&words);
        }
        if let Some(other) = &view.other {
            let l = label(mtm, other, 11.0);
            l.setTextColor(Some(&NSColor::secondaryLabelColor()));
            adv.addArrangedSubview(&l);
        }
        let buttons = stack(mtm, false, 8.0);
        for (title, id) in [("Load…", cmd::NVRAM_LOAD), ("Save…", cmd::NVRAM_SAVE), ("Back to Built-in Settings", cmd::NVRAM_RESET)] {
            let b = button(mtm, title, id, t, sel!(act:));
            if let Some(a) = app.action_for(id) {
                let e = app.enabled(&a);
                b.setEnabled(e.is_yes());
                b.setToolTip(e.reason().map(ns).as_deref());
            }
            buttons.addArrangedSubview(&b);
        }
        adv.addArrangedSubview(&buttons);
        let rh = label(mtm, "nv_config's report", 12.0);
        rh.setFont(Some(&NSFont::boldSystemFontOfSize(12.0)));
        adv.addArrangedSubview(&rh);
        let report = label(mtm, &view.report, 10.5);
        report.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(10.5, 0.0)));
        report.setSelectable(true);
        adv.addArrangedSubview(&report);
        fill_page(&self.advanced, &adv);

        if self.shown.is_none() {
            self.settings.scrollPoint(NSPoint::new(0.0, 0.0));
        }
        self.shown = Some(view);
    }
}

// ---- New Network -------------------------------------------------------------

/// The New Network wizard: the controller's fields, then Cancel and Create.
pub struct NewNetworkWindow {
    pub window: Retained<NSWindow>,
    target: Retained<Target>,
    /// The form scrolls if the screen is too short for it.
    scroll: Retained<objc2_app_kit::NSScrollView>,
    /// The form's height the window was last fitted to.
    fitted: f64,
    _close: Retained<crate::files_window::CloseDelegate>,
    shown: Option<icon_gui_core::controller::app::NewNetworkView>,
}

impl NewNetworkWindow {
    pub fn new(mtm: MainThreadMarker, target: &Target) -> Self {
        let (window, close) = window(mtm, NSSize::new(760.0, 490.0), "New Network", ids::newnet::WINDOW, 6);
        let scroll = objc2_app_kit::NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        scroll.setHasVerticalScroller(true);
        scroll.setDrawsBackground(false);
        window.setContentView(Some(&scroll));
        window.makeKeyAndOrderFront(None);
        Self { window, target: target.retain(), scroll, fitted: 0.0, _close: close, shown: None }
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.new_network() else { return };
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        let mtm = MainThreadMarker::from(&*self.window);
        let t = &*self.target;
        let col = stack(mtm, true, 14.0);
        col.setEdgeInsets(NSEdgeInsets { top: 20.0, left: 24.0, bottom: 20.0, right: 24.0 });
        self.window.setTitle(&ns(view.title));
        let h = objc2_app_kit::NSTextField::wrappingLabelWithString(&ns(view.intro), mtm);
        h.setFont(Some(&NSFont::systemFontOfSize(13.0)));
        h.setSelectable(false);
        h.setPreferredMaxLayoutWidth(680.0);
        col.addArrangedSubview(&h);
        for f in &view.fields {
            col.addArrangedSubview(&crate::form::field_row(mtm, t, app, f, 760.0 - 48.0 - 120.0 - 14.0 - 8.0));
        }
        let buttons = stack(mtm, false, 10.0);
        buttons.addArrangedSubview(&button(mtm, view.cancel, ids::newnet::CANCEL, t, sel!(act:)));
        let create = button(mtm, "Create", ids::newnet::CREATE, t, sel!(act:));
        create.setKeyEquivalent(&ns("\r"));
        create.setEnabled(view.create.is_yes());
        create.setToolTip(view.create.reason().map(ns).as_deref());
        buttons.addArrangedSubview(&create);
        if let Some(why) = view.create.reason() {
            let l = label(mtm, why, 11.0);
            l.setTextColor(Some(&NSColor::secondaryLabelColor()));
            buttons.addArrangedSubview(&l);
        }
        col.addArrangedSubview(&buttons);
        // Flipped, so the form starts at the top of its scroll view.
        let page: Retained<NSView> = Retained::into_super(crate::ui::FlippedView::new(mtm));
        page.addSubview(&col);
        manual(&col);
        manual(&page);
        col.topAnchor().constraintEqualToAnchor(&page.topAnchor()).setActive(true);
        col.leadingAnchor().constraintEqualToAnchor(&page.leadingAnchor()).setActive(true);
        col.bottomAnchor().constraintEqualToAnchor(&page.bottomAnchor()).setActive(true);
        self.scroll.setDocumentView(Some(&page));
        let clip = self.scroll.contentView();
        page.widthAnchor().constraintEqualToAnchor(&clip.widthAnchor()).setActive(true);
        page.topAnchor().constraintEqualToAnchor(&clip.topAnchor()).setActive(true);
        // The window as tall as the form (a join's ICON form is longer than
        // an ICON2's, and was cut off below Create), within the screen; its
        // top stays where it is.
        col.layoutSubtreeIfNeeded();
        let want = col.fittingSize().height.ceil();
        if want != self.fitted {
            self.fitted = want;
            let max = self.window.screen().map(|s| s.visibleFrame().size.height - 60.0).unwrap_or(f64::MAX);
            let frame = self.window.frame();
            let top = frame.origin.y + frame.size.height;
            let width = self.window.contentRectForFrameRect(frame).size.width;
            self.window.setContentSize(NSSize::new(width, want.min(max).max(200.0)));
            let x = self.window.frame().origin.x;
            self.window.setFrameTopLeftPoint(NSPoint::new(x, top));
        }
        self.shown = Some(view);
    }

    /// A refresh nobody asked for (networks found on the local network).
    pub fn refresh_idle(&mut self, app: &AppController) {
        let fields = self.shown.as_ref().map(|v| v.fields.as_slice()).unwrap_or_default();
        if !crate::form::busy(&self.window, fields) {
            self.refresh(app);
        }
    }
}

// ---- Type Text -----------------------------------------------------------------

pub struct TypingWindow {
    pub window: Retained<NSWindow>,
    text: Retained<NSTextView>,
    status: Retained<NSTextField>,
    stop: Retained<objc2_app_kit::NSButton>,
    _close: Retained<crate::files_window::CloseDelegate>,
}

impl TypingWindow {
    pub fn new(mtm: MainThreadMarker, target: &Target) -> Self {
        let (window, close) = window(mtm, NSSize::new(620.0, 420.0), "Type Text", ids::TYPING_WINDOW, 4);
        let scroll = NSTextView::scrollableTextView(mtm);
        let text = scroll.documentView().and_then(|d| d.downcast::<NSTextView>().ok()).expect("a scrollable text view holds a text view");
        text.setFont(Some(&NSFont::userFixedPitchFontOfSize(13.0).unwrap_or_else(|| NSFont::systemFontOfSize(13.0))));
        text.setRichText(false);
        text.setAutomaticQuoteSubstitutionEnabled(false);
        text.setAutomaticDashSubstitutionEnabled(false);
        text.setAutomaticSpellingCorrectionEnabled(false);
        text.setAutomaticTextReplacementEnabled(false);
        text.setIdentifier(Some(&ns(ids::TYPING_TEXT)));
        manual(&scroll);
        let help = label(mtm, "Each line is typed into the selected machine followed by Enter, waiting for the ICON to take it before the next.", 11.0);
        help.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let go = button(mtm, "Type", ids::TYPING_GO, target, sel!(typeGo:));
        let stop = button(mtm, "Stop", cmd::TYPE_STOP, target, sel!(act:));
        let status = label(mtm, "", 12.0);
        let row = stack(mtm, false, 8.0);
        row.addArrangedSubview(&go);
        row.addArrangedSubview(&stop);
        row.addArrangedSubview(&status);
        let content = stack(mtm, true, 8.0);
        content.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 12.0, bottom: 12.0, right: 12.0 });
        content.addArrangedSubview(&help);
        content.addArrangedSubview(&scroll);
        content.addArrangedSubview(&row);
        scroll.widthAnchor().constraintEqualToAnchor_constant(&content.widthAnchor(), -24.0).setActive(true);
        scroll.heightAnchor().constraintGreaterThanOrEqualToConstant(240.0).setActive(true);
        window.setContentView(Some(&content));
        window.makeKeyAndOrderFront(None);
        Self { window, text, status, stop, _close: close }
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some((status, busy)) = app.typing() else { return };
        self.status.setStringValue(&ns(status));
        self.stop.setEnabled(busy);
    }

    pub fn text(&self) -> String {
        self.text.string().to_string()
    }
}

// ---- Full screen ---------------------------------------------------------------

/// The selected machine's screen over the whole display, on black, at 4:3.
pub struct FullScreen {
    pub window: Retained<NSWindow>,
    pub display: Retained<DisplayView>,
    pub hint: crate::display::HintPill,
}

impl FullScreen {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = NSScreen::mainScreen(mtm).map(|s| s.frame()).unwrap_or(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1280.0, 800.0)));
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(mtm.alloc(), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false)
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setBackgroundColor(Some(&NSColor::blackColor()));
        window.setAcceptsMouseMovedEvents(true);
        let content = NSView::new(mtm);
        let display = DisplayView::new(mtm);
        manual(&display);
        content.addSubview(&display);
        display.centerXAnchor().constraintEqualToAnchor(&content.centerXAnchor()).setActive(true);
        display.centerYAnchor().constraintEqualToAnchor(&content.centerYAnchor()).setActive(true);
        display.widthAnchor().constraintEqualToAnchor_multiplier(&display.heightAnchor(), 4.0 / 3.0).setActive(true);
        display.widthAnchor().constraintLessThanOrEqualToAnchor(&content.widthAnchor()).setActive(true);
        display.heightAnchor().constraintLessThanOrEqualToAnchor(&content.heightAnchor()).setActive(true);
        // As large as fits: try to fill the height (lower priority than the limits).
        let fill = display.heightAnchor().constraintEqualToAnchor(&content.heightAnchor());
        fill.setPriority(500.0);
        fill.setActive(true);
        let hint = crate::display::HintPill::new(mtm, &content);
        window.setContentView(Some(&content));
        let app = NSApplication::sharedApplication(mtm);
        app.setPresentationOptions(NSApplicationPresentationOptions::HideDock | NSApplicationPresentationOptions::HideMenuBar);
        window.makeKeyAndOrderFront(None);
        window.makeFirstResponder(Some(&display));
        Self { window, display, hint }
    }

    pub fn close(self) {
        let mtm = MainThreadMarker::from(&*self.window);
        NSApplication::sharedApplication(mtm).setPresentationOptions(NSApplicationPresentationOptions::Default);
        self.window.close();
    }
}
