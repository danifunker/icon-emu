//! The NVRAM window: one machine's settings chip as `AppController::nvram()`
//! has it, in two tabs. Settings: each field in its group with its control
//! (only valid values offered) in a fixed-width column, so what each one
//! means lines up beside it. Advanced: the 16 raw words, the bits with no
//! known meaning, Load / Save / Back to Built-in Settings, and nv_config's
//! report.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows::Win32::Foundation::HWND;

use icon_gui_core::controller::app::{AppAction, AppController};
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::nvram::{NvKind, NvramView, GROUPS, LOADERS};

use crate::app;
use crate::glyphs::{self, Bg, Drawn, Tint};
use crate::win::{self, Flow, Kind, Tone, Val, F};

const TAB_SETTINGS: &str = "nvram.tab.settings";
const TAB_ADVANCED: &str = "nvram.tab.advanced";

struct Ui {
    hwnd: HWND,
    tabs: [HWND; 2],
    scrolls: [HWND; 2],
    pages: [HWND; 2],
    /// The tab shown: 0 Settings, 1 Advanced.
    tab: Cell<usize>,
    shown: RefCell<Option<NvramView>>,
}

pub struct NvramWindow {
    pub slot: usize,
    ui: Rc<Ui>,
}

fn layout(ui: &Ui, w: i32, h: i32) {
    let s = |d| win::px(ui.hwnd, d);
    let tw = s(110);
    let x0 = (w - tw * 2 - s(4)) / 2;
    win::place(ui.tabs[0], x0, s(10), tw, s(30));
    win::place(ui.tabs[1], x0 + tw + s(4), s(10), tw, s(30));
    for (i, sc) in ui.scrolls.iter().enumerate() {
        win::place(*sc, 0, s(48), w, h - s(48));
        win::show(*sc, i == ui.tab.get());
    }
    for (i, t) in ui.tabs.iter().enumerate() {
        let title = if i == 0 { "Settings" } else { "Advanced" };
        glyphs::set(*t, Drawn { glyph: None, text: title.into(), tint: Tint::Normal, menu: false, on: i == ui.tab.get(), size: 12, bg: Bg::Window });
    }
}

impl NvramWindow {
    pub fn new(main: HWND, slot: usize) -> Self {
        let cell: Rc<RefCell<Option<Rc<Ui>>>> = Rc::default();
        let (c1, c2, c3) = (cell.clone(), cell.clone(), cell.clone());
        let handlers = win::Handlers {
            size: Some(Box::new(move |_, w, h| {
                if let Some(ui) = c1.borrow().as_ref() {
                    layout(ui, w, h);
                }
            })),
            close: Some(Box::new(|| app::post(|| app::send(AppAction::CloseNvram)))),
            // The tabs are the window's own business.
            val: Some(Box::new(move |id, v| {
                let tab = match (id, v) {
                    (TAB_SETTINGS, Val::Click) => 0,
                    (TAB_ADVANCED, Val::Click) => 1,
                    _ => return false,
                };
                if let Some(ui) = c2.borrow().as_ref() {
                    ui.tab.set(tab);
                    let (w, h) = win::client_size(ui.hwnd);
                    layout(ui, w, h);
                }
                true
            })),
            dpi: Some(Box::new(move |_| {
                if let Some(ui) = c3.borrow().as_ref() {
                    *ui.shown.borrow_mut() = None;
                }
                app::post(app::refresh_all);
            })),
            ..Default::default()
        };
        let hwnd = win::top_panel(Some(main), "NVRAM", ids::NVRAM_WINDOW, 960, 720, handlers);
        let tabs = [win::control(hwnd, Kind::Drawn, "Settings", TAB_SETTINGS), win::control(hwnd, Kind::Drawn, "Advanced", TAB_ADVANCED)];
        let (s0, p0) = win::scroller(hwnd, win::Handlers::default());
        let (s1, p1) = win::scroller(hwnd, win::Handlers::default());
        let ui = Rc::new(Ui { hwnd, tabs, scrolls: [s0, s1], pages: [p0, p1], tab: Cell::new(0), shown: RefCell::default() });
        *cell.borrow_mut() = Some(ui.clone());
        let (w, h) = win::client_size(hwnd);
        layout(&ui, w, h);
        Self { slot, ui }
    }

    /// Rebuild the pages when what they show changed (after an edit took).
    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.nvram() else { return };
        if self.ui.shown.borrow().as_ref() == Some(&view) {
            return;
        }
        let ui = self.ui.clone();
        let first = ui.shown.borrow().is_none();
        win::set_text(ui.hwnd, &view.title);
        let focus = win::focused_id(ui.hwnd);
        let pos = [win::scroll_pos(ui.scrolls[0]), win::scroll_pos(ui.scrolls[1])];
        settings_page(&ui, &view);
        advanced_page(&ui, app, &view);
        for (&scroll, &at) in ui.scrolls.iter().zip(&pos) {
            win::scroll_to(scroll, if first { 0 } else { at });
        }
        if let Some(h) = focus.and_then(|id| win::find(ui.hwnd, &id)) {
            win::focus(h);
        }
        *ui.shown.borrow_mut() = Some(view);
    }

    pub fn close(self) {
        win::destroy(self.ui.hwnd);
    }
}

fn clear(page: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindow, GW_CHILD, GW_HWNDNEXT};
    let mut kids = Vec::new();
    unsafe {
        let mut c = GetWindow(page, GW_CHILD).ok();
        while let Some(h) = c.filter(|h| !h.0.is_null()) {
            kids.push(h);
            c = GetWindow(h, GW_HWNDNEXT).ok();
        }
    }
    for k in kids {
        win::destroy(k);
    }
}

fn settings_page(ui: &Ui, view: &NvramView) {
    let page = ui.pages[0];
    clear(page);
    let (w, _) = win::client_size(ui.scrolls[0]);
    let mut flow = Flow::new(page, w);
    let fdpi = flow.dpi;
    let s = |d| win::sc(fdpi, d);
    flow.text(&view.note, F::Body, if view.warn { Tone::Warn } else { Tone::Dim });
    flow.gap(4);
    let label_w = s(130);
    let col_x = flow.x + label_w + s(12);
    let col_w = s(330);
    let mean_x = col_x + col_w + s(12);
    let mean_w = (flow.x + flow.width - mean_x).max(s(160));
    let ch = win::control_height(flow.dpi);
    for (heading, names) in GROUPS {
        flow.text(heading, F::Heading, Tone::Text);
        for row in view.rows.iter().filter(|r| names.contains(&r.name)) {
            let y = flow.y;
            flow.label_at(flow.x, y + s(5), label_w, row.label, F::Body, Tone::Dim, true);
            let mut control_h = ch;
            match row.kind {
                NvKind::Loaders => {
                    let mut x = col_x;
                    for (key, title) in LOADERS {
                        let c = win::control(page, Kind::Check, title, &ids::nvram_loader(key));
                        let cw = win::measure(flow.dpi, F::Body, title, None).0 + s(26);
                        win::place(c, x, y + s(3), cw, s(20));
                        win::set_check(c, row.has_loader(key));
                        x += cw + s(10);
                    }
                }
                NvKind::Check => {
                    let c = win::control(page, Kind::Check, "", &ids::nvram_field(row.name));
                    win::place(c, col_x, y + s(3), s(22), s(20));
                    win::set_check(c, row.value == "yes");
                }
                NvKind::Select(_) => {
                    let opts = AppController::select_options(row);
                    let c = win::control(page, Kind::Combo, "", &ids::nvram_field(row.name));
                    win::place(c, col_x, y, col_w, s(300));
                    let items: Vec<String> = opts.iter().map(|(t, _)| t.clone()).collect();
                    win::set_combo(c, &items, opts.iter().position(|(_, on)| *on));
                }
                NvKind::Number(_) | NvKind::Text => {
                    let c = win::control(page, Kind::Field, &row.value, &ids::nvram_field(row.name));
                    win::set_font(c, F::Mono);
                    win::place(c, col_x, y, if row.name == "crtc" { col_w } else { s(130) }, ch);
                    win::set_field(c, &row.value);
                }
            }
            let (_, mh) = flow.label_at(mean_x, y + s(5), mean_w, &row.meaning, F::Small, Tone::Dim, false);
            control_h = control_h.max(mh + s(8));
            flow.y = y + control_h + s(6);
        }
        flow.gap(12);
    }
    win::set_page_height(ui.scrolls[0], flow.y + s(12));
}

fn advanced_page(ui: &Ui, app: &AppController, view: &NvramView) {
    let page = ui.pages[1];
    clear(page);
    let (w, _) = win::client_size(ui.scrolls[1]);
    let mut flow = Flow::new(page, w);
    let fdpi = flow.dpi;
    let s = |d| win::sc(fdpi, d);
    let ch = win::control_height(flow.dpi);
    flow.text("The chip's 16 words (hex). Edit one and press Enter.", F::Bold, Tone::Text);
    for half in 0..2 {
        let mut x = flow.x;
        for (i, word) in view.words.iter().enumerate().skip(half * 8).take(8) {
            flow.label_at(x, flow.y + s(5), s(28), &format!("w{i}"), F::Small, Tone::Dim, false);
            let e = win::control(page, Kind::Field, &format!("{word:04X}"), &ids::nvram_word(i));
            win::set_font(e, F::Mono);
            win::place(e, x + s(28), flow.y, s(58), ch);
            win::set_field(e, &format!("{word:04X}"));
            x += s(28) + s(58) + s(10);
        }
        flow.y += ch + s(8);
    }
    if let Some(other) = &view.other {
        flow.text(other, F::Small, Tone::Dim);
    }
    flow.gap(4);
    let y = flow.y;
    let h = crate::form::button_row(&flow, app, flow.x, y, &[("Load…".into(), cmd::NVRAM_LOAD.into()), ("Save…".into(), cmd::NVRAM_SAVE.into()), ("Back to Built-in Settings".into(), cmd::NVRAM_RESET.into())]);
    flow.y = y + h + s(14);
    flow.text("nv_config's report", F::Bold, Tone::Text);
    let x = flow.x;
    let width = flow.width;
    flow.report(x, &view.report, width);
    win::set_page_height(ui.scrolls[1], flow.y + s(12));
}
