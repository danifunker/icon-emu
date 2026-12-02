//! The Printer window: the fileserver's printer and its tray of printouts,
//! a view of `AppController::printer()`, shown exactly while the controller
//! has it open.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{sel, AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSImage, NSImageScaling, NSImageView,
    NSLayoutAttribute, NSPopUpButton, NSStackView, NSTextField, NSUserInterfaceItemIdentification, NSUserInterfaceLayoutOrientation, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize};

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::printer::PrinterView;

use crate::ui::{button, label, manual, ns, Target};

/// How wide pages are drawn (pixels); the view scales them to fit.
const PAGE_PIXELS: u32 = 1020;

pub struct PrinterWindow {
    pub window: Retained<NSWindow>,
    list: Retained<NSPopUpButton>,
    page_label: Retained<NSTextField>,
    status: Retained<NSTextField>,
    image: Retained<NSImageView>,
    empty: Retained<NSTextField>,
    buttons: Vec<(&'static str, Retained<NSButton>)>,
    _close: Retained<crate::files_window::CloseDelegate>,
    shown: Option<PrinterView>,
}

fn stack(mtm: MainThreadMarker, vertical: bool) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::new(), mtm);
    s.setOrientation(if vertical { NSUserInterfaceLayoutOrientation::Vertical } else { NSUserInterfaceLayoutOrientation::Horizontal });
    s.setSpacing(8.0);
    s.setAlignment(if vertical { NSLayoutAttribute::Leading } else { NSLayoutAttribute::CenterY });
    s
}

fn checkbox(mtm: MainThreadMarker, title: &str, id: &str, target: &Target) -> Retained<NSButton> {
    let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(title), Some(target), Some(sel!(act:)), mtm) };
    b.setIdentifier(Some(&ns(id)));
    b
}

impl PrinterWindow {
    pub fn new(mtm: MainThreadMarker, target: &Target) -> Self {
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable | NSWindowStyleMask::Miniaturizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(760.0, 900.0)),
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&ns("Printer — Panasonic KX-P1091 on the fileserver"));
        window.setIdentifier(Some(&ns(ids::PRINTER_WINDOW)));

        let mut buttons = Vec::new();
        let status = label(mtm, "", 12.0);
        let printer_row = stack(mtm, false);
        let online = checkbox(mtm, "On-line", cmd::PRINT_ONLINE, target);
        online.setToolTip(Some(&ns("Off-line, the ICON waits for the printer, as for a real one")));
        printer_row.addArrangedSubview(&online);
        printer_row.addArrangedSubview(&status);
        buttons.push((cmd::PRINT_ONLINE, online));

        let tray = stack(mtm, false);
        let list = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);
        list.setIdentifier(Some(&ns(ids::PRINTER_LIST)));
        unsafe {
            list.setTarget(Some(target));
            list.setAction(Some(sel!(printoutChosen:)));
        }
        tray.addArrangedSubview(&list);
        for (title, id) in [("Save as PDF…", cmd::PRINT_SAVE_PDF), ("Delete", cmd::PRINT_DELETE), ("Throw Away All…", cmd::PRINT_CLEAR)] {
            let b = button(mtm, title, id, target, sel!(act:));
            tray.addArrangedSubview(&b);
            buttons.push((id, b));
        }

        let look = stack(mtm, false);
        look.addArrangedSubview(&label(mtm, "Look for new printouts:", 12.0));
        for (title, id) in [
            ("Clean (Courier on Letter)", cmd::PRINT_CLEAN),
            ("Green-bar paper", cmd::PRINT_GREEN_BAR),
            ("Worn ribbon", cmd::PRINT_WORN),
            ("Keep sprocket strips", cmd::PRINT_TRACTOR),
        ] {
            let b = checkbox(mtm, title, id, target);
            look.addArrangedSubview(&b);
            buttons.push((id, b));
        }

        let restyle = button(mtm, "Give This Printout That Look", cmd::PRINT_RESTYLE, target, sel!(act:));
        restyle.setToolTip(Some(&ns("Each printout keeps the look it came out with, like paper; this redraws the selected one")));
        look.addArrangedSubview(&restyle);
        buttons.push((cmd::PRINT_RESTYLE, restyle));
        let pages = stack(mtm, false);
        for (title, id) in [("◀", cmd::PRINT_PREV), ("▶", cmd::PRINT_NEXT)] {
            let b = button(mtm, title, id, target, sel!(act:));
            pages.addArrangedSubview(&b);
            buttons.push((id, b));
        }
        let page_label = label(mtm, "", 12.0);
        pages.addArrangedSubview(&page_label);

        let image = NSImageView::new(mtm);
        image.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        image.setIdentifier(Some(&ns(ids::PRINTER_PAGE)));
        manual(&image);
        let empty = label(mtm, "No printouts yet. Print on the ICON (for example `print /config/boot_message`) and the pages appear here.", 12.0);
        empty.setTextColor(Some(&NSColor::secondaryLabelColor()));

        let content = stack(mtm, true);
        content.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 12.0, bottom: 12.0, right: 12.0 });
        for v in [&*printer_row, &*tray, &*look, &*pages] {
            content.addArrangedSubview(v);
        }
        content.addArrangedSubview(&empty);
        content.addArrangedSubview(&image);
        image.widthAnchor().constraintEqualToAnchor_constant(&content.widthAnchor(), -24.0).setActive(true);
        image.heightAnchor().constraintGreaterThanOrEqualToConstant(500.0).setActive(true);
        window.setContentView(Some(&content));
        let close = crate::files_window::close_delegate_for(mtm, 2);
        window.setDelegate(Some(ProtocolObject::from_ref(&*close)));
        window.center();
        window.makeKeyAndOrderFront(None);
        Self { window, list, page_label, status, image, empty, buttons, _close: close, shown: None }
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.printer() else { return };
        for (id, b) in &self.buttons {
            if let Some(a) = app.action_for(id) {
                let e = app.enabled(&a);
                b.setEnabled(e.is_yes());
                b.setToolTip(e.reason().map(ns).as_deref());
            }
            b.setState(if app.checked(id) { NSControlStateValueOn } else { NSControlStateValueOff });
        }
        let status = match (view.powered, view.online, view.busy) {
            (false, _, _) => "Printer: off (the fileserver is off)",
            (true, false, _) => "Printer: off-line",
            (true, true, true) => "Printer: printing…",
            (true, true, false) => "Printer: ready",
        };
        self.status.setStringValue(&ns(status));
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        let old = self.shown.take();
        if old.as_ref().is_none_or(|o| o.printouts != view.printouts || o.selected != view.selected) {
            self.list.removeAllItems();
            for p in &view.printouts {
                self.list.addItemWithTitle(&ns(&p.caption));
                if let Some(item) = self.list.lastItem() {
                    item.setTag(p.id as isize);
                }
            }
            if let Some(id) = view.selected {
                self.list.selectItemWithTag(id as isize);
            }
        }
        let row = view.selected_row().cloned();
        self.empty.setHidden(row.is_some());
        self.image.setHidden(row.is_none());
        match &row {
            Some(r) => self.page_label.setStringValue(&ns(&format!("Page {} of {}", view.page + 1, r.pages))),
            None => self.page_label.setStringValue(&ns("")),
        }
        let redraw = old.as_ref().is_none_or(|o| o.selected != view.selected || o.page != view.page || o.look != view.look || o.printouts != view.printouts);
        if redraw {
            let img = row.and_then(|r| app.printout_page(r.id, view.page, PAGE_PIXELS)).and_then(|(w, h, px)| {
                let cg = crate::display::rgba_image(w as usize, h as usize, &px)?;
                Some(NSImage::initWithCGImage_size(NSImage::alloc(), &cg, NSSize::new(w as f64, h as f64)))
            });
            self.image.setImage(img.as_deref());
        }
        self.shown = Some(view);
    }
}

/// The tray's pop-up changed: select that printout.
pub fn chosen(list: &NSPopUpButton) {
    if let Some(item) = list.selectedItem() {
        crate::app::send(AppAction::PrintoutSelect(item.tag() as u32));
    }
}
