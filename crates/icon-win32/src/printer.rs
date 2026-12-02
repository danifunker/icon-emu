//! The Printer window: the fileserver's printer and its tray of printouts, a
//! view of `AppController::printer()`, shown exactly while the controller
//! has it open.

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{DT_CENTER, DT_WORDBREAK, HDC};

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::printer::PrinterView;

use crate::app;
use crate::win::{self, Kind, Tone, F};

/// How wide pages are drawn (pixels); the preview scales them to fit.
const PAGE_PIXELS: u32 = 1020;

const TRAY: [(&str, &str); 3] = [("Save as PDF…", cmd::PRINT_SAVE_PDF), ("Delete", cmd::PRINT_DELETE), ("Throw Away All…", cmd::PRINT_CLEAR)];
const LOOKS: [(&str, &str); 4] = [
    ("Clean (Courier on Letter)", cmd::PRINT_CLEAN),
    ("Green-bar paper", cmd::PRINT_GREEN_BAR),
    ("Worn ribbon", cmd::PRINT_WORN),
    ("Keep sprocket strips", cmd::PRINT_TRACTOR),
];

/// The page shown: width, height, BGRA.
type Page = Option<(i32, i32, Vec<u8>)>;

struct Ui {
    hwnd: HWND,
    online: HWND,
    status: HWND,
    list: HWND,
    tray: Vec<HWND>,
    look_label: HWND,
    looks: Vec<HWND>,
    restyle: HWND,
    prev: HWND,
    next: HWND,
    page_label: HWND,
    preview: HWND,
    page: RefCell<Page>,
}

pub struct PrinterWindow {
    ui: Rc<Ui>,
    buttons: Vec<(&'static str, HWND)>,
    shown: Option<PrinterView>,
}

fn layout(ui: &Ui, w: i32, h: i32) {
    let d = win::dpi(ui.hwnd);
    let s = |v| win::sc(d, v);
    let pad = s(12);
    let bh = s(28);
    let mut y = pad;
    let ow = win::measure(d, F::Body, "On-line", None).0 + s(28);
    win::place(ui.online, pad, y + s(4), ow, s(20));
    win::place(ui.status, pad + ow + s(12), y + s(5), w - ow - 3 * pad, s(20));
    y += bh + s(8);
    win::place(ui.list, pad, y + s(1), s(320), s(300));
    let mut x = pad + s(328);
    for b in &ui.tray {
        let bw = win::button_width(d, &win::get_text(*b));
        win::place(*b, x, y, bw, bh);
        x += bw + s(6);
    }
    y += bh + s(8);
    let lw = win::measure(d, F::Body, "Look for new printouts:", None).0 + s(4);
    win::place(ui.look_label, pad, y + s(5), lw, s(20));
    let mut x = pad + lw + s(8);
    for c in &ui.looks {
        let cw = win::measure(d, F::Body, &win::get_text(*c), None).0 + s(28);
        if x + cw > w - pad {
            x = pad + lw + s(8);
            y += s(26);
        }
        win::place(*c, x, y + s(4), cw, s(20));
        x += cw + s(8);
    }
    y += bh + s(4);
    let rw = win::button_width(d, "Give This Printout That Look");
    win::place(ui.restyle, pad, y, rw, bh);
    win::place(ui.prev, pad + rw + s(16), y, s(36), bh);
    win::place(ui.next, pad + rw + s(16) + s(40), y, s(36), bh);
    win::place(ui.page_label, pad + rw + s(16) + s(84), y + s(5), s(200), s(20));
    y += bh + s(10);
    win::place(ui.preview, pad, y, w - 2 * pad, h - y - pad);
}

fn paint_preview(ui: &Ui, hwnd: HWND, hdc: HDC, rc: RECT) {
    let th = win::theme();
    win::fill(hdc, &rc, th.side);
    let d = win::dpi(hwnd);
    match ui.page.borrow().as_ref() {
        Some((w, h, px)) => {
            let (aw, ah) = (rc.right - rc.left, rc.bottom - rc.top);
            let scale = (aw as f64 / *w as f64).min(ah as f64 / *h as f64);
            let (dw, dh) = ((*w as f64 * scale) as i32, (*h as f64 * scale) as i32);
            let x = (aw - dw) / 2;
            let y = (ah - dh) / 2;
            crate::display::blit(hdc, RECT { left: x, top: y, right: x + dw, bottom: y + dh }, px, *w, *h, true);
        }
        None => {
            let r = RECT { left: rc.left + win::sc(d, 40), top: rc.top + win::sc(d, 60), right: rc.right - win::sc(d, 40), bottom: rc.bottom };
            win::draw_text(hdc, d, F::Body, th.dim, "No printouts yet. Print on the ICON (for example `print /config/boot_message`) and the pages appear here.", r, DT_CENTER | DT_WORDBREAK);
        }
    }
}

impl PrinterWindow {
    pub fn new(main: HWND, app: &AppController) -> Self {
        let cell: Rc<RefCell<Option<Rc<Ui>>>> = Rc::default();
        let (c1, c2) = (cell.clone(), cell.clone());
        let handlers = win::Handlers {
            size: Some(Box::new(move |_, w, h| {
                if let Some(ui) = c1.borrow().as_ref() {
                    layout(ui, w, h);
                }
            })),
            close: Some(Box::new(|| app::post(|| app::send(AppAction::ClosePrinter)))),
            ..Default::default()
        };
        let hwnd = win::top_panel(Some(main), "Printer — Panasonic KX-P1091 on the fileserver", ids::PRINTER_WINDOW, 780, 900, handlers);
        let mut buttons = Vec::new();
        let online = win::control(hwnd, Kind::Check, "On-line", cmd::PRINT_ONLINE);
        win::tip(online, "Off-line, the ICON waits for the printer, as for a real one");
        buttons.push((cmd::PRINT_ONLINE, online));
        let status = win::control(hwnd, Kind::Label(Tone::Text), "", "printer.status");
        let list = win::control(hwnd, Kind::Combo, "", ids::PRINTER_LIST);
        let tray: Vec<HWND> = TRAY
            .iter()
            .map(|(t, id)| {
                let b = win::control(hwnd, Kind::Button, t, id);
                buttons.push((id, b));
                b
            })
            .collect();
        let look_label = win::control(hwnd, Kind::Label(Tone::Text), "Look for new printouts:", "");
        let looks: Vec<HWND> = LOOKS
            .iter()
            .map(|(t, id)| {
                let b = win::control(hwnd, Kind::Check, t, id);
                buttons.push((id, b));
                b
            })
            .collect();
        let restyle = win::control(hwnd, Kind::Button, "Give This Printout That Look", cmd::PRINT_RESTYLE);
        buttons.push((cmd::PRINT_RESTYLE, restyle));
        let prev = win::control(hwnd, Kind::Button, "◀", cmd::PRINT_PREV);
        let next = win::control(hwnd, Kind::Button, "▶", cmd::PRINT_NEXT);
        buttons.push((cmd::PRINT_PREV, prev));
        buttons.push((cmd::PRINT_NEXT, next));
        let page_label = win::control(hwnd, Kind::Label(Tone::Text), "", "printer.page-number");
        let preview = win::child_panel(
            hwnd,
            win::Handlers {
                paint: Some(Box::new(move |h, hdc, rc| {
                    if let Some(ui) = c2.borrow().as_ref() {
                        paint_preview(ui, h, hdc, rc);
                    }
                })),
                ..Default::default()
            },
        );
        win::set_automation_id(preview, ids::PRINTER_PAGE);
        let ui = Rc::new(Ui { hwnd, online, status, list, tray, look_label, looks, restyle, prev, next, page_label, preview, page: RefCell::default() });
        *cell.borrow_mut() = Some(ui.clone());
        let (w, h) = win::client_size(hwnd);
        layout(&ui, w, h);
        let mut p = Self { ui, buttons, shown: None };
        p.refresh(app);
        p
    }

    /// Called after every action and every frame: cheap when nothing changed.
    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.printer() else { return };
        let ui = self.ui.clone();
        for (id, b) in &self.buttons {
            if let Some(a) = app.action_for(id) {
                let tip = if *id == cmd::PRINT_ONLINE { Some("Off-line, the ICON waits for the printer, as for a real one") } else { None };
                win::set_enabled(*b, &app.enabled(&a), tip);
            }
            if ui.looks.contains(b) || *b == ui.online {
                win::set_check(*b, app.checked(id));
            }
        }
        let status = match (view.powered, view.online, view.busy) {
            (false, _, _) => "Printer: off (the fileserver is off)",
            (true, false, _) => "Printer: off-line",
            (true, true, true) => "Printer: printing…",
            (true, true, false) => "Printer: ready",
        };
        win::set_text(ui.status, status);
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        let old = self.shown.take();
        let captions: Vec<String> = view.printouts.iter().map(|p| p.caption.clone()).collect();
        win::set_combo(ui.list, &captions, view.selected.and_then(|id| view.printouts.iter().position(|p| p.id == id)));
        let row = view.selected_row().cloned();
        match &row {
            Some(r) => win::set_text(ui.page_label, &format!("Page {} of {}", view.page + 1, r.pages)),
            None => win::set_text(ui.page_label, ""),
        }
        let redraw = old.as_ref().is_none_or(|o| o.selected != view.selected || o.page != view.page || o.look != view.look || o.printouts != view.printouts);
        if redraw {
            let page = row.and_then(|r| app.printout_page(r.id, view.page, PAGE_PIXELS)).map(|(w, h, px)| {
                let mut bgra = px;
                for p in bgra.as_chunks_mut::<4>().0 {
                    p.swap(0, 2);
                }
                (w as i32, h as i32, bgra)
            });
            *ui.page.borrow_mut() = page;
            win::invalidate(ui.preview);
        }
        self.shown = Some(view);
    }

    pub fn close(self) {
        win::destroy(self.ui.hwnd);
    }
}
