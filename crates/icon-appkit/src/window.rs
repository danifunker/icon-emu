//! The main window, after IRIS's layout: the machines on the left (each with
//! its power switch and lights), the selected machine on the right (its
//! screen, the ICON keys a Mac keyboard lacks, and its disks), a status line
//! at the bottom.

use objc2::rc::Retained;
use objc2::{sel, MainThreadMarker};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSButtonType, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSLayoutAttribute, NSStackView,
    NSStackViewGravity, NSTextField, NSUserInterfaceItemIdentification, NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize};

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::keys::STRIP;

use crate::display::DisplayView;
use crate::ui::{button, label, manual, ns, Target};

struct Row {
    stack: Retained<NSStackView>,
    select: Retained<NSButton>,
    power: Retained<NSButton>,
    lights: Retained<NSTextField>,
}

pub struct MainWindow {
    pub window: Retained<NSWindow>,
    pub display: Retained<DisplayView>,
    target: Retained<Target>,
    machines: Retained<NSStackView>,
    rows: Vec<Row>,
    power: Retained<NSButton>,
    capture: Retained<NSButton>,
    strip: Vec<Retained<NSButton>>,
    hard_disk: Retained<NSTextField>,
    floppy: Retained<NSTextField>,
    rom: Retained<NSTextField>,
    status: Retained<NSTextField>,
    toast: Retained<NSTextField>,
    toast_until: Option<std::time::Instant>,
    activity: Vec<u64>,
}

fn stack(mtm: MainThreadMarker, vertical: bool, spacing: f64) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::new(), mtm);
    s.setOrientation(if vertical { NSUserInterfaceLayoutOrientation::Vertical } else { NSUserInterfaceLayoutOrientation::Horizontal });
    s.setSpacing(spacing);
    s.setAlignment(if vertical { NSLayoutAttribute::Leading } else { NSLayoutAttribute::CenterY });
    s
}

impl MainWindow {
    pub fn new(mtm: MainThreadMarker, target: Retained<Target>, app: &AppController) -> Self {
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable;
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(980.0, 640.0));
        let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(mtm.alloc(), rect, style, NSBackingStoreType::Buffered, false) };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&ns("ICON Emulator"));
        window.setAcceptsMouseMovedEvents(true);
        window.setIdentifier(Some(&ns(ids::WINDOW)));
        window.setMinSize(NSSize::new(900.0, 600.0));

        // ---- Sidebar: the machines.
        let sidebar = stack(mtm, true, 8.0);
        sidebar.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 12.0, bottom: 12.0, right: 12.0 });
        sidebar.addArrangedSubview(&label(mtm, "ICONET segment", 13.0));
        let machines = stack(mtm, true, 10.0);
        sidebar.addArrangedSubview(&machines);
        let add = button(mtm, "Add Workstation", cmd::ADD_WORKSTATION, &target, sel!(act:));
        let remove = button(mtm, "Remove Last", cmd::REMOVE_WORKSTATION, &target, sel!(act:));
        let node_buttons = stack(mtm, false, 6.0);
        node_buttons.addArrangedSubview(&add);
        node_buttons.addArrangedSubview(&remove);
        sidebar.addView_inGravity(&node_buttons, NSStackViewGravity::Bottom);
        manual(&sidebar);
        sidebar.widthAnchor().constraintEqualToConstant(250.0).setActive(true);

        // ---- The selected machine.
        let main = stack(mtm, true, 8.0);
        main.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 8.0, bottom: 10.0, right: 12.0 });
        main.setAlignment(NSLayoutAttribute::Leading);
        let top = stack(mtm, false, 8.0);
        let power = button(mtm, "Power", cmd::POWER, &target, sel!(act:));
        power.setButtonType(NSButtonType::PushOnPushOff);
        let capture = button(mtm, "Capture Mouse", cmd::CAPTURE, &target, sel!(act:));
        capture.setButtonType(NSButtonType::PushOnPushOff);
        capture.setToolTip(Some(&ns(&format!(
            "The mouse becomes the trackball and its buttons the ACTION keys. {} releases. Clicking the screen captures too.",
            AppController::release_keys()
        ))));
        top.addArrangedSubview(&power);
        top.addArrangedSubview(&capture);
        top.addArrangedSubview(&button(mtm, "Insert Diskette…", cmd::INSERT_FLOPPY, &target, sel!(act:)));
        top.addArrangedSubview(&button(mtm, "Eject", cmd::EJECT_FLOPPY, &target, sel!(act:)));
        main.addArrangedSubview(&top);

        let display = DisplayView::new(mtm);
        display.setIdentifier(Some(&ns(ids::DISPLAY)));
        manual(&display);
        main.addArrangedSubview(&display);
        // 640x240 shown at 4:3, at least 1:1 in width.
        display.widthAnchor().constraintEqualToAnchor_multiplier(&display.heightAnchor(), 4.0 / 3.0).setActive(true);
        display.widthAnchor().constraintGreaterThanOrEqualToConstant(640.0).setActive(true);
        display.widthAnchor().constraintEqualToAnchor_constant(&main.widthAnchor(), -20.0).setActive(true);

        let strip_row = stack(mtm, false, 4.0);
        let mut strip = Vec::new();
        for k in STRIP {
            let b = button(mtm, k.label, k.id, &target, sel!(strip:));
            b.setToolTip(Some(&ns(&format!("{} (on this keyboard: {})", k.help, k.host))));
            b.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(11.0)));
            if k.lock {
                b.setButtonType(NSButtonType::PushOnPushOff);
            }
            strip_row.addArrangedSubview(&b);
            strip.push(b);
        }
        main.addArrangedSubview(&strip_row);

        let hard_disk = label(mtm, "", 12.0);
        let floppy = label(mtm, "", 12.0);
        let rom = label(mtm, "", 12.0);
        for l in [&hard_disk, &floppy, &rom] {
            l.setTextColor(Some(&NSColor::secondaryLabelColor()));
            main.addArrangedSubview(l);
        }

        let status_row = stack(mtm, false, 12.0);
        let status = label(mtm, "", 11.0);
        status.setIdentifier(Some(&ns(ids::STATUS)));
        let toast = label(mtm, "", 11.0);
        toast.setTextColor(Some(&NSColor::secondaryLabelColor()));
        status_row.addArrangedSubview(&status);
        status_row.addArrangedSubview(&toast);
        main.addView_inGravity(&status_row, NSStackViewGravity::Bottom);

        let content = stack(mtm, false, 0.0);
        content.setAlignment(NSLayoutAttribute::Top);
        content.addArrangedSubview(&sidebar);
        content.addArrangedSubview(&main);
        sidebar.heightAnchor().constraintEqualToAnchor(&content.heightAnchor()).setActive(true);
        main.heightAnchor().constraintEqualToAnchor(&content.heightAnchor()).setActive(true);
        window.setContentView(Some(&content));
        window.center();

        let mut w = Self {
            window,
            display,
            target,
            machines,
            rows: Vec::new(),
            power,
            capture,
            strip,
            hard_disk,
            floppy,
            rom,
            status,
            toast,
            toast_until: None,
            activity: Vec::new(),
        };
        w.refresh(app);
        w.window.makeKeyAndOrderFront(None);
        w.window.makeFirstResponder(Some(&w.display));
        w
    }

    fn rebuild_rows(&mut self, app: &AppController) {
        let mtm = MainThreadMarker::from(&*self.window);
        for r in self.rows.drain(..) {
            self.machines.removeArrangedSubview(&r.stack);
            r.stack.removeFromSuperview();
        }
        for slot in 0..app.slots() {
            let row = stack(mtm, false, 6.0);
            let power = button(mtm, "⏻", &ids::power(slot), &self.target, sel!(act:));
            power.setButtonType(NSButtonType::PushOnPushOff);
            power.setToolTip(Some(&ns("Power on or off")));
            let select = button(mtm, &format!("{} · node {}", app.machine_label(slot), app.node(slot)), &ids::machine(slot), &self.target, sel!(act:));
            select.setButtonType(NSButtonType::PushOnPushOff);
            let lights = label(mtm, "", 11.0);
            let col = stack(mtm, true, 2.0);
            col.addArrangedSubview(&select);
            col.addArrangedSubview(&lights);
            row.addArrangedSubview(&power);
            row.addArrangedSubview(&col);
            self.machines.addArrangedSubview(&row);
            self.rows.push(Row { stack: row, select, power, lights });
        }
        self.activity = vec![0; app.slots()];
    }

    /// Everything but the screen, after an action changed state.
    pub fn refresh(&mut self, app: &AppController) {
        if self.rows.len() != app.slots() {
            self.rebuild_rows(app);
        }
        let on = |b: bool| if b { NSControlStateValueOn } else { NSControlStateValueOff };
        for (slot, r) in self.rows.iter().enumerate() {
            r.select.setState(on(app.selected() == slot));
            r.power.setState(on(app.is_on(slot)));
        }
        let s = app.selected();
        self.power.setState(on(app.is_on(s)));
        self.power.setTitle(&ns(if app.is_on(s) { "Power Off" } else { "Power On" }));
        self.capture.setState(on(app.captured().is_some()));
        self.capture.setEnabled(app.is_on(s));
        for (b, k) in self.strip.iter().zip(STRIP) {
            b.setEnabled(app.is_on(s));
            if k.lock {
                b.setState(on(app.lock_on(s, k.code)));
            }
        }
        self.hard_disk.setStringValue(&ns(&format!("Hard disk: {}", app.hard_disk().unwrap_or_else(|| "none (File > Open Hard Disk Image…)".into()))));
        self.floppy.setStringValue(&ns(&format!("Diskette: {}", app.floppy().unwrap_or_else(|| "none".into()))));
        self.rom.setStringValue(&ns(&format!("Boot ROM: {} · memory {} KB", app.rom_label(), app.ram_kb())));
        self.window.setTitle(&ns(&format!("ICON Emulator — {}", app.machine_label(s))));
        for slot in 0..app.slots() {
            if let Some(m) = app.enabled(&AppAction::Power(slot)).reason() {
                self.rows[slot].power.setToolTip(Some(&ns(m)));
            }
        }
    }

    /// The per-frame part: the screen, the lights and the status line.
    pub fn draw(&mut self, app: &AppController) {
        self.display.show(&app.screen(app.selected()));
        for (slot, r) in self.rows.iter().enumerate() {
            let l = app.lights(slot);
            let a = app.activity(slot);
            let net = a != self.activity[slot];
            self.activity[slot] = a;
            let dot = |b: bool| if b { "●" } else { "○" };
            let text = if app.is_on(slot) {
                if slot == 0 {
                    format!("{} trouble  {} HD  {} FD  {} net", dot(l.trouble), dot(l.hard_disk), dot(l.floppy), dot(net))
                } else {
                    format!("{} trouble  {} net", dot(l.trouble), dot(net))
                }
            } else {
                "off".to_string()
            };
            r.lights.setStringValue(&ns(&text));
            let color = if l.trouble { NSColor::systemRedColor() } else { NSColor::secondaryLabelColor() };
            r.lights.setTextColor(Some(&color));
        }
        self.status.setStringValue(&ns(&app.status_line()));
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

    #[allow(dead_code)]
    pub fn view(&self) -> &NSView {
        &self.display
    }
}
