//! The main window, as the macOS app's: the toolbar of icon buttons, the
//! library of networks and their machines in a sidebar on the left, and on
//! the right the selected machine: its summary while it is off, its screen
//! while it runs, with the status bar and its device lights underneath. The
//! window keeps the screen area at 4:3 as it is resized.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;

use icon_gui_core::controller::app::{AppController, LibraryItem, SCREEN_H, SCREEN_W};
use icon_gui_core::controller::chrome::{Icon, Summary, Toolbar};
use icon_gui_core::controller::ids::{self, cmd};
use icon_gui_core::controller::Enabled;

use crate::app;
use crate::glyphs::{self, Bg, Drawn, Tint};
use crate::win::{self, wide, Kind, F};

/// The toolbar's sidebar toggle (a view matter: no controller action).
pub const SIDEBAR: &str = "window.sidebar";

const CLASS: PCWSTR = w!("ICONMain");

/// Heights and widths in device-independent pixels.
const TOOLBAR_H: i32 = 44;
const STATUS_H: i32 = 30;
const SIDE_W: i32 = 260;
const ROW_H: i32 = 42;

struct Ui {
    hwnd: HWND,
    toolbar: HWND,
    side: HWND,
    tree: HWND,
    add: HWND,
    page: HWND,
    status: HWND,
    sidebar_btn: HWND,
    tools: RefCell<Vec<(String, HWND)>>,
    lights: RefCell<Vec<(String, HWND)>>,
    sidebar: Cell<bool>,
    rows: RefCell<Vec<LibraryItem>>,
    syncing: Cell<bool>,
    /// The screen is shown (the selected machine runs).
    on: Cell<bool>,
    summary: RefCell<Option<Summary>>,
    /// The last screen dimmed for the summary page (BGRA), when there is one.
    last: RefCell<Option<Vec<u8>>>,
    summary_buttons: RefCell<Vec<HWND>>,
    toolbar_model: RefCell<Option<Toolbar>>,
    state: RefCell<String>,
    exit_keys: RefCell<String>,
    toast: RefCell<Option<(String, Instant)>>,
    hint: RefCell<Option<(String, String)>>,
}

thread_local! {
    static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) };
}

fn ui() -> Option<Rc<Ui>> {
    UI.with(|u| u.borrow().clone())
}

pub fn register() {
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(main_proc),
            hInstance: win::hinst(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    }
}

pub struct MainWindow {
    pub hwnd: HWND,
    ui: Rc<Ui>,
}

impl MainWindow {
    pub fn new(app: &AppController) -> Self {
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_CONTROLPARENT,
                CLASS,
                w!("ICON Emulator"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1200,
                800,
                None,
                Some(crate::menu::bar()),
                Some(win::hinst()),
                None,
            )
            .unwrap_or_default()
        };
        win::set_automation_id(hwnd, ids::WINDOW);
        win::style_frame(hwnd);

        // ---- Toolbar
        let toolbar = win::child_panel(hwnd, win::Handlers { size: Some(Box::new(|_, w, h| layout_toolbar(w, h))), ..Default::default() });
        let sidebar_btn = win::control(toolbar, Kind::Drawn, SIDEBAR, SIDEBAR);
        glyphs::set(sidebar_btn, Drawn { glyph: Some(glyphs::extra::SIDEBAR), text: String::new(), tint: Tint::Dim, menu: false, on: false, size: 16, bg: Bg::Window });
        win::tip(sidebar_btn, "Show or hide the machines");

        // ---- Sidebar: the networks and their machines
        let side = win::child_panel(
            hwnd,
            win::Handlers {
                size: Some(Box::new(|_, w, h| layout_side(w, h))),
                msg: Some(Box::new(side_msg)),
                bg: Some(Box::new(|| win::theme().side)),
                ..Default::default()
            },
        );
        let tree = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WC_TREEVIEWW,
                w!("Machines"),
                WINDOW_STYLE(TVS_SHOWSELALWAYS | TVS_FULLROWSELECT | TVS_NOHSCROLL | TVS_TRACKSELECT) | WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL,
                0,
                0,
                10,
                10,
                Some(side),
                None,
                Some(win::hinst()),
                None,
            )
            .unwrap_or_default()
        };
        win::set_automation_id(tree, "main.library");
        win::send(tree, TVM_SETEXTENDEDSTYLE, TVS_EX_DOUBLEBUFFER as usize, TVS_EX_DOUBLEBUFFER as isize);
        let add = win::control(side, Kind::Drawn, "New Network…", cmd::NEW_NETWORK);
        glyphs::set(add, Drawn { glyph: Some(glyphs::glyph(Icon::Add)), text: "New Network…".into(), tint: Tint::Dim, menu: false, on: false, size: 12, bg: Bg::Side });
        win::tip(add, "Make a new network: a fileserver and workstations, or a solo ICON");

        // ---- The page: the summary, or the screen
        let page = win::child_panel(
            hwnd,
            win::Handlers {
                size: Some(Box::new(|_, w, h| layout_summary(w, h))),
                msg: Some(Box::new(page_msg)),
                paint: Some(Box::new(paint_page)),
                bg: Some(Box::new(|| if ui().is_some_and(|u| u.on.get()) { win::rgb(0, 0, 0) } else { win::theme().bg })),
                ..Default::default()
            },
        );
        win::set_automation_id(page, ids::DISPLAY);
        crate::display::add_screen(page);

        // ---- Status bar
        let status = win::child_panel(
            hwnd,
            win::Handlers { size: Some(Box::new(|_, w, h| layout_status(w, h))), paint: Some(Box::new(paint_status)), ..Default::default() },
        );
        win::set_automation_id(status, ids::STATUS);

        let ui = Rc::new(Ui {
            hwnd,
            toolbar,
            side,
            tree,
            add,
            page,
            status,
            sidebar_btn,
            tools: RefCell::default(),
            lights: RefCell::default(),
            sidebar: Cell::new(true),
            rows: RefCell::default(),
            syncing: Cell::new(false),
            on: Cell::new(false),
            summary: RefCell::default(),
            last: RefCell::default(),
            summary_buttons: RefCell::default(),
            toolbar_model: RefCell::default(),
            state: RefCell::default(),
            exit_keys: RefCell::default(),
            toast: RefCell::default(),
            hint: RefCell::default(),
        });
        UI.with(|u| *u.borrow_mut() = Some(ui.clone()));
        let w = Self { hwnd, ui };
        w.restyle();
        w.build_toolbar(&app.toolbar());
        w.initial_size();
        w
    }

    /// Open the window so the screen area is 960 x 720 (or as tall as the
    /// work area allows, at 4:3), centred.
    fn initial_size(&self) {
        unsafe {
            let d = win::dpi(self.hwnd);
            let mon = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut mi);
            let work = mi.rcWork;
            let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let _ = windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut rc, WS_OVERLAPPEDWINDOW, true, WS_EX_CONTROLPARENT, d);
            let (ncw, nch) = (rc.right - rc.left, rc.bottom - rc.top);
            let chrome_w = ncw + win::sc(d, SIDE_W);
            let chrome_h = nch + win::sc(d, TOOLBAR_H + STATUS_H);
            let mut ph = win::sc(d, 720);
            if ph + chrome_h > work.bottom - work.top {
                ph = work.bottom - work.top - chrome_h;
            }
            let mut pw = ph * 4 / 3;
            if pw + chrome_w > work.right - work.left {
                pw = work.right - work.left - chrome_w;
                ph = pw * 3 / 4;
            }
            let (ww, wh) = (pw + chrome_w, ph + chrome_h);
            let x = work.left + ((work.right - work.left) - ww) / 2;
            let y = work.top + ((work.bottom - work.top) - wh) / 2;
            let _ = SetWindowPos(self.hwnd, None, x, y, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);
            // The menu bar may wrap: correct with the real sizes.
            let mut r = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut r);
            fit(&mut r, WMSZ_RIGHT);
            let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.focus_screen();
    }

    pub fn activate(&self) {
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.focus_screen();
    }

    pub fn focus_screen(&self) {
        unsafe {
            let _ = SetFocus(Some(self.ui.page));
        }
    }

    /// Colours for the current appearance.
    pub fn restyle(&self) {
        let th = win::theme();
        win::send(self.ui.tree, TVM_SETBKCOLOR, 0, th.side.0 as isize);
        win::send(self.ui.tree, TVM_SETTEXTCOLOR, 0, th.text.0 as isize);
        unsafe {
            let _ = SetWindowTheme(self.ui.tree, if th.dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, PCWSTR::null());
        }
        win::send(self.ui.tree, TVM_SETITEMHEIGHT, win::px(self.hwnd, ROW_H) as usize, 0);
        unsafe {
            let _ = RedrawWindow(Some(self.hwnd), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
        }
    }

    fn build_toolbar(&self, model: &Toolbar) {
        let mut tools = self.ui.tools.borrow_mut();
        for (_, h) in tools.drain(..) {
            win::destroy(h);
        }
        for it in model.leading.iter().chain(&model.trailing) {
            let h = win::control(self.ui.toolbar, Kind::Drawn, it.label, it.id);
            tools.push((it.id.to_string(), h));
        }
        drop(tools);
        *self.ui.toolbar_model.borrow_mut() = Some(model.clone());
        let (w, h) = win::client_size(self.ui.toolbar);
        layout_toolbar(w, h);
    }

    /// Everything but the screen's pixels, after an action changed state.
    pub fn refresh(&mut self, app: &AppController) {
        let ui = self.ui.clone();
        // The toolbar: tooltips, enabled, pressed.
        let model = app.toolbar();
        let same_items = ui.toolbar_model.borrow().as_ref().is_some_and(|m| {
            m.leading.iter().chain(&m.trailing).map(|i| i.id).eq(model.leading.iter().chain(&model.trailing).map(|i| i.id))
        });
        if !same_items {
            self.build_toolbar(&model);
        }
        for it in model.leading.iter().chain(&model.trailing) {
            let Some(h) = ui.tools.borrow().iter().find(|(i, _)| i == it.id).map(|(_, h)| *h) else { continue };
            let enabled = match app.action_for(it.id) {
                Some(a) => app.enabled(&a),
                None => Enabled::Yes,
            };
            glyphs::set(
                h,
                Drawn { glyph: Some(glyphs::glyph(it.icon)), text: String::new(), tint: Tint::Normal, menu: !it.menu.is_empty(), on: app.checked(it.id), size: 16, bg: Bg::Window },
            );
            win::set_enabled(h, &enabled, Some(&it.tooltip));
        }
        *ui.toolbar_model.borrow_mut() = Some(model);
        glyphs::set(ui.sidebar_btn, Drawn { glyph: Some(glyphs::extra::SIDEBAR), text: String::new(), tint: Tint::Dim, menu: false, on: false, size: 16, bg: Bg::Window });

        // The library.
        let rows = app.library();
        if *ui.rows.borrow() != rows {
            *ui.rows.borrow_mut() = rows;
            rebuild_tree(&ui);
        }
        select_in_tree(&ui, app);

        // The page: the screen while on, the summary while off.
        let on = app.is_on(app.selected());
        if ui.on.replace(on) != on {
            win::invalidate(ui.page);
        }
        for b in ui.summary_buttons.borrow().iter() {
            win::show(*b, !on);
        }
        if !on {
            let s = app.summary();
            if ui.summary.borrow().as_ref() != Some(&s) {
                build_summary(&ui, app, s);
            }
        } else {
            crate::display::set_frame(&app.screen(app.selected()));
        }
        let title = format!("{} — {} · {}", app.machine_label(app.selected()), if on { "Running" } else { "Off" }, app.network_name());
        win::set_text(self.hwnd, &title);
        self.draw_status(app);
        if on {
            crate::display::present(ui.page, ui.hint.borrow().as_ref());
        }
    }

    fn draw_status(&mut self, app: &AppController) {
        let ui = &self.ui;
        let hint = if app.full_screen() { None } else { app.capture_hint() };
        *ui.hint.borrow_mut() = hint;
        let bar = app.status_bar();
        let ids_now: Vec<&str> = bar.lights.iter().map(|l| l.id).collect();
        let same = ui.lights.borrow().iter().map(|(i, _)| i.as_str()).eq(ids_now.iter().copied());
        if !same {
            for (_, h) in ui.lights.borrow_mut().drain(..) {
                win::destroy(h);
            }
            let made: Vec<(String, HWND)> = bar.lights.iter().map(|l| (l.id.to_string(), win::control(ui.status, Kind::Drawn, l.id, l.id))).collect();
            *ui.lights.borrow_mut() = made;
            let (w, h) = win::client_size(ui.status);
            layout_status(w, h);
        }
        for ((_, h), l) in ui.lights.borrow().iter().zip(&bar.lights) {
            let tint = if l.fault {
                Tint::Bad
            } else if l.active && l.enabled {
                Tint::Good
            } else if l.enabled {
                Tint::Dim
            } else {
                Tint::Faint
            };
            glyphs::set(*h, Drawn { glyph: Some(glyphs::glyph(l.icon)), text: String::new(), tint, menu: false, on: false, size: 14, bg: Bg::Window });
            // Its name for accessibility: what it is ("Hard disk", "ICONET").
            let name = l.tooltip.split([':', '—']).next().unwrap_or("").trim();
            win::set_text(*h, name);
            // Greyed while the device is not there or the machine is off;
            // the tooltip says what it is either way.
            let e = if l.enabled { Enabled::Yes } else { Enabled::No(l.tooltip.clone()) };
            win::set_enabled(*h, &e, Some(&l.tooltip));
        }
        let mut changed = false;
        if *ui.state.borrow() != bar.state {
            *ui.state.borrow_mut() = bar.state;
            changed = true;
        }
        if *ui.exit_keys.borrow() != bar.exit_keys {
            *ui.exit_keys.borrow_mut() = bar.exit_keys;
            changed = true;
        }
        if ui.toast.borrow().as_ref().is_some_and(|(_, t)| Instant::now() >= *t) {
            *ui.toast.borrow_mut() = None;
            changed = true;
        }
        if changed {
            win::invalidate(ui.status);
        }
    }

    /// The per-frame part: the screen, and the status bar; the library
    /// (which reads the network files) only every half second.
    pub fn draw(&mut self, app: &AppController, every: bool) {
        let on = app.is_on(app.selected());
        if on != self.ui.on.get() || every {
            self.refresh(app);
            return;
        }
        if on {
            crate::display::set_frame(&app.screen(app.selected()));
            crate::display::present(self.ui.page, self.ui.hint.borrow().as_ref());
        }
        self.draw_status(app);
    }

    pub fn toast(&mut self, text: &str) {
        *self.ui.toast.borrow_mut() = Some((text.to_string(), Instant::now() + Duration::from_secs(6)));
        win::invalidate(self.ui.status);
    }

    /// A toolbar drop-down (Keys, Diskette): its menu under its button.
    pub fn drop_down(&self, id: &str) {
        let items = self.ui.toolbar_model.borrow().as_ref().and_then(|m| m.leading.iter().chain(&m.trailing).find(|i| i.id == id).map(|i| i.menu.clone()));
        let Some(items) = items else { return };
        let Some(h) = self.ui.tools.borrow().iter().find(|(i, _)| i == id).map(|(_, h)| *h) else { return };
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(h, &mut r);
        }
        let hwnd = self.hwnd;
        // After this message: the menu runs its own loop.
        app::post(move || crate::menu::dropdown(&items, POINT { x: r.left, y: r.bottom }, hwnd));
    }

    /// Show or hide the sidebar, keeping the screen's size.
    pub fn toggle_sidebar(&mut self) {
        let ui = &self.ui;
        let shown = !ui.sidebar.get();
        ui.sidebar.set(shown);
        win::show(ui.side, shown);
        unsafe {
            let mut r = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut r);
            if !IsZoomed(self.hwnd).as_bool() {
                let side = win::px(self.hwnd, SIDE_W);
                r.right += if shown { side } else { -side };
                // Still 4:3 if the screen could not keep its size (the work
                // area's edge).
                fit(&mut r, WMSZ_BOTTOMRIGHT);
                let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        let (w, h) = win::client_size(self.hwnd);
        layout(w, h);
    }
}

// ---- Layout -------------------------------------------------------------------------

fn layout(w: i32, h: i32) {
    let Some(ui) = ui() else { return };
    let s = |d| win::px(ui.hwnd, d);
    let tb = s(TOOLBAR_H);
    let sb = s(STATUS_H);
    let side = if ui.sidebar.get() { s(SIDE_W) } else { 0 };
    win::place(ui.toolbar, 0, 0, w, tb);
    if side > 0 {
        win::place(ui.side, 0, tb, side, h - tb - sb);
    }
    win::place(ui.page, side, tb, w - side, h - tb - sb);
    win::place(ui.status, 0, h - sb, w, sb);
}

fn layout_toolbar(w: i32, h: i32) {
    let Some(ui) = ui() else { return };
    let s = |d| win::px(ui.hwnd, d);
    let bh = s(34);
    let y = (h - bh) / 2;
    let mut x = s(8);
    win::place(ui.sidebar_btn, x, y, s(38), bh);
    x += s(38) + s(14);
    let model = ui.toolbar_model.borrow();
    let Some(m) = model.as_ref() else { return };
    let tools = ui.tools.borrow();
    let width = |menu: bool| if menu { s(52) } else { s(40) };
    for it in &m.leading {
        if let Some((_, hb)) = tools.iter().find(|(i, _)| i == it.id) {
            let bw = width(!it.menu.is_empty());
            win::place(*hb, x, y, bw, bh);
            x += bw + s(4);
        }
    }
    let mut x = w - s(8);
    for it in m.trailing.iter().rev() {
        if let Some((_, hb)) = tools.iter().find(|(i, _)| i == it.id) {
            let bw = width(!it.menu.is_empty());
            x -= bw;
            win::place(*hb, x, y, bw, bh);
            x -= s(4);
        }
    }
}

fn layout_side(w: i32, h: i32) {
    let Some(ui) = ui() else { return };
    let s = |d| win::px(ui.hwnd, d);
    let bh = s(32);
    win::place(ui.tree, 0, 0, w, h - bh - s(10));
    win::place(ui.add, s(8), h - bh - s(5), w - s(16), bh);
}

fn layout_status(w: i32, h: i32) {
    let Some(ui) = ui() else { return };
    let s = |d| win::px(ui.hwnd, d);
    let bw = s(28);
    let mut x = w - s(6);
    for (_, l) in ui.lights.borrow().iter().rev() {
        x -= bw;
        win::place(*l, x, (h - s(24)) / 2, bw, s(24));
    }
    win::invalidate(ui.status);
}

/// Where the status bar's right-hand text ends (the lights' left edge).
fn lights_left(ui: &Ui, w: i32) -> i32 {
    let n = ui.lights.borrow().len() as i32;
    w - win::px(ui.hwnd, 6) - n * win::px(ui.hwnd, 28)
}

/// Keep the screen area 4:3 while the window is resized (WM_SIZING),
/// allowing for the sidebar, the toolbar, the status bar and the frame, and
/// no larger than the work area.
fn fit(r: &mut RECT, edge: u32) {
    let Some(ui) = ui() else { return };
    unsafe {
        let mut wr = RECT::default();
        let _ = GetWindowRect(ui.hwnd, &mut wr);
        let (cw, ch) = win::client_size(ui.hwnd);
        let d = win::dpi(ui.hwnd);
        let side = if ui.sidebar.get() { win::sc(d, SIDE_W) } else { 0 };
        let chrome_w = (wr.right - wr.left - cw) + side;
        let chrome_h = (wr.bottom - wr.top - ch) + win::sc(d, TOOLBAR_H + STATUS_H);
        let mon = MonitorFromRect(r, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let work = mi.rcWork;
        let min_w = win::sc(d, 320);
        let (mut pw, mut ph);
        if edge == WMSZ_TOP || edge == WMSZ_BOTTOM {
            ph = (r.bottom - r.top - chrome_h).max(min_w * 3 / 4);
            pw = ph * 4 / 3;
        } else {
            pw = (r.right - r.left - chrome_w).max(min_w);
            ph = pw * 3 / 4;
        }
        if ph + chrome_h > work.bottom - work.top {
            ph = work.bottom - work.top - chrome_h;
            pw = ph * 4 / 3;
        }
        let (ww, wh) = (pw + chrome_w, ph + chrome_h);
        match edge {
            WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT => r.left = r.right - ww,
            _ => r.right = r.left + ww,
        }
        match edge {
            WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT => r.top = r.bottom - wh,
            _ => r.bottom = r.top + wh,
        }
    }
}

// ---- The library ---------------------------------------------------------------------

fn rebuild_tree(ui: &Ui) {
    ui.syncing.set(true);
    win::send(ui.tree, WM_SETREDRAW, 0, 0);
    win::send(ui.tree, TVM_DELETEITEM, 0, TVI_ROOT.0);
    let rows = ui.rows.borrow();
    let mut parent = TVI_ROOT;
    let mut expand = Vec::new();
    for (i, item) in rows.iter().enumerate() {
        let (text, is_net) = match item {
            LibraryItem::Network { row, .. } => (row.name.clone(), true),
            LibraryItem::Machine { row, .. } => (row.name.clone(), false),
        };
        let mut t = wide(&text);
        let ins = TVINSERTSTRUCTW {
            hParent: if is_net { TVI_ROOT } else { parent },
            hInsertAfter: TVI_LAST,
            Anonymous: TVINSERTSTRUCTW_0 {
                item: TVITEMW {
                    mask: TVIF_TEXT | TVIF_PARAM | TVIF_CHILDREN,
                    pszText: windows::core::PWSTR(t.as_mut_ptr()),
                    lParam: LPARAM(i as isize),
                    cChildren: TVITEMEXW_CHILDREN(is_net as i32),
                    ..Default::default()
                },
            },
        };
        let h = HTREEITEM(win::send(ui.tree, TVM_INSERTITEMW, 0, &ins as *const _ as isize));
        if let LibraryItem::Network { expanded, .. } = item {
            parent = h;
            if *expanded {
                expand.push(h);
            }
        }
    }
    drop(rows);
    for h in expand {
        win::send(ui.tree, TVM_EXPAND, TVE_EXPAND.0 as usize, h.0);
    }
    win::send(ui.tree, WM_SETREDRAW, 1, 0);
    win::invalidate(ui.tree);
    ui.syncing.set(false);
}

/// Select the open network's selected machine in the tree.
fn select_in_tree(ui: &Ui, app: &AppController) {
    let want = ui
        .rows
        .borrow()
        .iter()
        .position(|i| matches!(i, LibraryItem::Machine { network, row } if network == app.network_id() && row.slot == app.selected()));
    let Some(want) = want else { return };
    let current = win::send(ui.tree, TVM_GETNEXTITEM, TVGN_CARET as usize, 0);
    if current != 0 && item_row(ui, HTREEITEM(current)) == Some(want) {
        return;
    }
    if let Some(h) = find_item(ui, want) {
        ui.syncing.set(true);
        win::send(ui.tree, TVM_SELECTITEM, TVGN_CARET as usize, h.0);
        ui.syncing.set(false);
    }
}

fn item_row(ui: &Ui, h: HTREEITEM) -> Option<usize> {
    let mut it = TVITEMW { mask: TVIF_PARAM, hItem: h, ..Default::default() };
    (win::send(ui.tree, TVM_GETITEMW, 0, &mut it as *mut _ as isize) != 0).then_some(it.lParam.0 as usize)
}

fn find_item(ui: &Ui, row: usize) -> Option<HTREEITEM> {
    let mut h = win::send(ui.tree, TVM_GETNEXTITEM, TVGN_ROOT as usize, 0);
    while h != 0 {
        if item_row(ui, HTREEITEM(h)) == Some(row) {
            return Some(HTREEITEM(h));
        }
        let mut c = win::send(ui.tree, TVM_GETNEXTITEM, TVGN_CHILD as usize, h);
        while c != 0 {
            if item_row(ui, HTREEITEM(c)) == Some(row) {
                return Some(HTREEITEM(c));
            }
            c = win::send(ui.tree, TVM_GETNEXTITEM, TVGN_NEXT as usize, c);
        }
        h = win::send(ui.tree, TVM_GETNEXTITEM, TVGN_NEXT as usize, h);
    }
    None
}

fn hit_row(ui: &Ui) -> Option<(usize, POINT)> {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let screen = pt;
    let mut cp = pt;
    unsafe {
        let _ = ScreenToClient(ui.tree, &mut cp);
    }
    let mut hit = TVHITTESTINFO { pt: cp, ..Default::default() };
    let h = win::send(ui.tree, TVM_HITTEST, 0, &mut hit as *mut _ as isize);
    (h != 0).then(|| item_row(ui, HTREEITEM(h))).flatten().map(|r| (r, screen))
}

/// The sidebar's messages: the tree's notifications.
fn side_msg(_hwnd: HWND, msg: u32, _wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if msg != WM_NOTIFY {
        return None;
    }
    let ui = ui()?;
    let nm = unsafe { &*(lp.0 as *const NMHDR) };
    if nm.hwndFrom != ui.tree {
        return None;
    }
    let row_item = |r: usize| ui.rows.borrow().get(r).cloned();
    match nm.code {
        NM_CUSTOMDRAW => Some(LRESULT(custom_draw(&ui, lp) as isize)),
        // A click on a network folds it or shows its machines.
        NM_CLICK => {
            if let Some((r, _)) = hit_row(&ui) {
                if let Some(LibraryItem::Network { toggle, .. }) = row_item(r) {
                    app::post(move || app::command(&toggle));
                    return Some(LRESULT(1));
                }
            }
            Some(LRESULT(0))
        }
        // A double-click on a network opens it.
        NM_DBLCLK => {
            if let Some((r, _)) = hit_row(&ui) {
                if let Some(LibraryItem::Network { row, .. }) = row_item(r) {
                    let id = row.widget.clone();
                    app::post(move || app::command(&id));
                }
            }
            Some(LRESULT(1))
        }
        NM_RCLICK => {
            if let Some((r, pt)) = hit_row(&ui) {
                let open = app::with(|s| s.app.network_id().to_string());
                let which = match row_item(r) {
                    Some(LibraryItem::Network { row, .. }) => Some(app::ContextMenu::Network(row.id)),
                    Some(LibraryItem::Machine { network, row }) => {
                        if open.as_deref() == Some(network.as_str()) {
                            Some(app::ContextMenu::Machine(row.slot))
                        } else {
                            Some(app::ContextMenu::Network(network))
                        }
                    }
                    None => None,
                };
                let owner = ui.hwnd;
                if let Some(which) = which {
                    app::post(move || {
                        if let Some(model) = app::context_menu(which) {
                            crate::menu::popup(&model, pt, owner);
                        }
                    });
                }
            }
            Some(LRESULT(1))
        }
        TVN_SELCHANGEDW => {
            if ui.syncing.get() {
                return Some(LRESULT(0));
            }
            let nmtv = unsafe { &*(lp.0 as *const NMTREEVIEWW) };
            if nmtv.action == TVC_BYMOUSE || nmtv.action == TVC_BYKEYBOARD {
                if let Some(LibraryItem::Machine { row, .. }) = row_item(nmtv.itemNew.lParam.0 as usize) {
                    app::post(move || app::command(&row.id));
                }
            }
            Some(LRESULT(0))
        }
        // The arrow keys fold and unfold through the controller.
        TVN_ITEMEXPANDINGW => {
            if ui.syncing.get() {
                return Some(LRESULT(0));
            }
            let nmtv = unsafe { &*(lp.0 as *const NMTREEVIEWW) };
            if let Some(LibraryItem::Network { toggle, .. }) = row_item(nmtv.itemNew.lParam.0 as usize) {
                app::post(move || app::command(&toggle));
            }
            Some(LRESULT(1))
        }
        _ => None,
    }
}

/// Draw a library row: a network's chevron, name (in the accent colour while
/// open), what it is and a green dot while it runs; a machine's picture
/// (green while it runs, red with its trouble light on), name and node.
fn custom_draw(ui: &Ui, lp: LPARAM) -> u32 {
    let cd = unsafe { &*(lp.0 as *const NMTVCUSTOMDRAW) };
    match cd.nmcd.dwDrawStage {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW,
        CDDS_ITEMPREPAINT => {
            let rows = ui.rows.borrow();
            let Some(item) = rows.get(cd.nmcd.lItemlParam.0 as usize) else { return CDRF_DODEFAULT };
            let hdc = cd.nmcd.hdc;
            let rc = cd.nmcd.rc;
            let th = win::theme();
            let d = win::dpi(ui.tree);
            let s = |v| win::sc(d, v);
            let selected = cd.nmcd.uItemState.0 & CDIS_SELECTED.0 != 0;
            let hot = cd.nmcd.uItemState.0 & CDIS_HOT.0 != 0;
            win::fill(hdc, &rc, th.side);
            let mut inner = rc;
            inner.left += s(6);
            inner.right -= s(6);
            inner.top += s(1);
            inner.bottom -= s(1);
            if selected || hot {
                let c = if selected && matches!(item, LibraryItem::Machine { .. }) { th.select } else { th.hover };
                unsafe {
                    let pen = CreatePen(PS_NULL, 0, windows::Win32::Foundation::COLORREF(0));
                    let op = SelectObject(hdc, pen.into());
                    let ob = SelectObject(hdc, win::brush(c).into());
                    let _ = RoundRect(hdc, inner.left, inner.top, inner.right, inner.bottom, s(10), s(10));
                    SelectObject(hdc, ob);
                    SelectObject(hdc, op);
                    let _ = DeleteObject(pen.into());
                }
            }
            let mid = (rc.top + rc.bottom) / 2;
            match item {
                LibraryItem::Network { row, expanded, running, .. } => {
                    let chev = if *expanded { glyphs::extra::CHEVRON_DOWN } else { glyphs::extra::CHEVRON_RIGHT };
                    glyphs::draw_glyph(hdc, d, chev, 10, th.dim, RECT { left: inner.left + s(4), top: rc.top, right: inner.left + s(22), bottom: rc.bottom });
                    let x = inner.left + s(26);
                    let name = if row.current { format!("{}  · open", row.name) } else { row.name.clone() };
                    let c = if row.current { th.accent } else { th.text };
                    win::draw_text(hdc, d, F::Bold, c, &name, RECT { left: x, top: rc.top + s(4), right: inner.right - s(18), bottom: mid + s(2) }, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_BOTTOM);
                    win::draw_text(hdc, d, F::Small, th.dim, &row.summary, RECT { left: x, top: mid + s(2), right: inner.right - s(6), bottom: rc.bottom - s(2) }, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_TOP);
                    if *running {
                        glyphs::draw_glyph(hdc, d, glyphs::extra::DOT, 8, th.good, RECT { left: inner.right - s(18), top: rc.top, right: inner.right - s(4), bottom: mid + s(4) });
                    }
                }
                LibraryItem::Machine { row, .. } => {
                    let x0 = inner.left + s(22);
                    let tint = if row.trouble {
                        th.bad
                    } else if row.running {
                        th.good
                    } else {
                        th.dim
                    };
                    glyphs::draw_glyph(hdc, d, glyphs::glyph(row.icon), 18, tint, RECT { left: x0, top: rc.top, right: x0 + s(28), bottom: rc.bottom });
                    let x = x0 + s(34);
                    win::draw_text(hdc, d, F::Body, th.text, &row.name, RECT { left: x, top: rc.top + s(4), right: inner.right - s(6), bottom: mid + s(1) }, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_BOTTOM);
                    let sub = if row.running { format!("{} · running", row.subtitle) } else { row.subtitle.clone() };
                    win::draw_text(hdc, d, F::Small, th.dim, &sub, RECT { left: x, top: mid + s(1), right: inner.right - s(6), bottom: rc.bottom - s(2) }, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_TOP);
                }
            }
            CDRF_SKIPDEFAULT
        }
        _ => CDRF_DODEFAULT,
    }
}

// ---- The summary page -------------------------------------------------------------------

/// Where each part of the summary goes, for drawing and for its buttons.
struct SumLayout {
    image: Option<RECT>,
    caption: Option<RECT>,
    icon: Option<RECT>,
    title: RECT,
    subtitle: RECT,
    warning: Option<RECT>,
    power: RECT,
    /// Per row: the label, the value and the button.
    rows: Vec<(RECT, RECT, Option<RECT>)>,
}

fn sum_layout(ui: &Ui, s: &Summary, w: i32, h: i32) -> SumLayout {
    let d = win::dpi(ui.page);
    let sc = |v| win::sc(d, v);
    let has_image = ui.last.borrow().is_some() && s.last_screen.is_some();
    let col_w = sc(640).min(w - sc(40)).max(sc(200));
    let mut heights = 0;
    let (img_w, img_h) = if has_image {
        let iw = sc(400).min(w - sc(40)).max(sc(120));
        (iw, iw * 3 / 4)
    } else {
        (0, 0)
    };
    let cap_h = win::measure(d, F::Small, "Xg", None).1;
    let title_h = win::measure(d, F::Huge, &s.title, None).1;
    let sub_h = win::measure(d, F::Body, &s.subtitle, None).1;
    let warn_h = s.warning.as_ref().map(|t| win::measure(d, F::Body, t, Some(col_w)).1).unwrap_or(0);
    let row_h = sc(28);
    if has_image {
        heights += img_h + sc(6) + cap_h + sc(10);
    } else {
        heights += sc(64) + sc(10);
    }
    heights += title_h + sc(4) + sub_h + sc(10);
    if warn_h > 0 {
        heights += warn_h + sc(10);
    }
    heights += sc(32) + sc(18);
    heights += s.rows.len() as i32 * row_h;
    let mut y = ((h - heights) / 2).max(sc(12));
    let cx = w / 2;
    let centred = |width: i32, y: i32, height: i32| RECT { left: cx - width / 2, top: y, right: cx + width / 2, bottom: y + height };
    let (image, caption, icon) = if has_image {
        let im = centred(img_w, y, img_h);
        y += img_h + sc(6);
        let cap = centred(col_w, y, cap_h);
        y += cap_h + sc(10);
        (Some(im), Some(cap), None)
    } else {
        let ic = centred(sc(64), y, sc(64));
        y += sc(64) + sc(10);
        (None, None, Some(ic))
    };
    let title = centred(col_w, y, title_h);
    y += title_h + sc(4);
    let subtitle = centred(col_w, y, sub_h);
    y += sub_h + sc(10);
    let warning = (warn_h > 0).then(|| {
        let r = centred(col_w, y, warn_h);
        y += warn_h + sc(10);
        r
    });
    let pw = win::button_width(d, "Power On").max(sc(120));
    let power = centred(pw, y, sc(32));
    y += sc(32) + sc(18);
    let label_w = sc(100);
    let value_w = col_w - label_w - sc(12) - sc(130);
    let left = cx - col_w / 2;
    let rows = s
        .rows
        .iter()
        .map(|r| {
            let lab = RECT { left, top: y, right: left + label_w, bottom: y + row_h };
            let val = RECT { left: left + label_w + sc(12), top: y, right: left + label_w + sc(12) + value_w, bottom: y + row_h };
            let btn = r.action.as_ref().map(|(t, _)| {
                let bw = win::button_width(d, t).max(sc(80));
                RECT { left: val.right + sc(8), top: y + sc(2), right: val.right + sc(8) + bw, bottom: y + row_h - sc(2) }
            });
            y += row_h;
            (lab, val, btn)
        })
        .collect();
    SumLayout { image, caption, icon, title, subtitle, warning, power, rows }
}

/// Rebuild the summary page from the controller's model.
fn build_summary(ui: &Ui, app: &AppController, s: Summary) {
    for b in ui.summary_buttons.borrow_mut().drain(..) {
        win::destroy(b);
    }
    // The screen as it was when the machine was switched off, dimmed.
    *ui.last.borrow_mut() = app.last_screen(app.selected()).map(|(px, _)| {
        let bg = win::theme().bg.0;
        let (br, bgc, bb) = (bg & 0xff, (bg >> 8) & 0xff, (bg >> 16) & 0xff);
        let mut out = vec![0u8; SCREEN_W * SCREEN_H * 4];
        for (d, p) in out.as_chunks_mut::<4>().0.iter_mut().zip(px.as_chunks::<4>().0) {
            let mix = |c: u8, b: u32| ((c as u32 * 55 + b * 45) / 100) as u8;
            d[0] = mix(p[2], bb);
            d[1] = mix(p[1], bgc);
            d[2] = mix(p[0], br);
            d[3] = 255;
        }
        out
    });
    let mut buttons = Vec::new();
    let power = win::control(ui.page, Kind::DefaultButton, "Power On", cmd::POWER);
    buttons.push(power);
    for r in &s.rows {
        if let Some((title, id)) = &r.action {
            let b = win::control(ui.page, Kind::Button, title, id);
            buttons.push(b);
        }
    }
    *ui.summary_buttons.borrow_mut() = buttons;
    *ui.summary.borrow_mut() = Some(s);
    let (w, h) = win::client_size(ui.page);
    layout_summary(w, h);
    win::invalidate(ui.page);
    // Enabled from the controller, with the reason as the tooltip.
    let btns = ui.summary_buttons.borrow().clone();
    for b in btns {
        if let Some(id) = win::widget_id(b) {
            if let Some(a) = app.action_for(&id) {
                win::set_enabled(b, &app.enabled(&a), None);
            }
        }
    }
}

fn layout_summary(w: i32, h: i32) {
    let Some(ui) = ui() else { return };
    let summary = ui.summary.borrow();
    let Some(s) = summary.as_ref() else { return };
    let l = sum_layout(&ui, s, w, h);
    let buttons = ui.summary_buttons.borrow();
    let mut it = buttons.iter();
    if let Some(p) = it.next() {
        win::place(*p, l.power.left, l.power.top, l.power.right - l.power.left, l.power.bottom - l.power.top);
    }
    for (_, _, b) in &l.rows {
        if let Some(r) = b {
            if let Some(h) = it.next() {
                win::place(*h, r.left, r.top, r.right - r.left, r.bottom - r.top);
            }
        }
    }
    win::invalidate(ui.page);
}

fn paint_page(hwnd: HWND, hdc: HDC, rc: RECT) {
    let Some(ui) = ui() else { return };
    if ui.on.get() {
        crate::display::paint(hwnd, hdc, ui.hint.borrow().as_ref());
        return;
    }
    let th = win::theme();
    // Drawn off screen, then copied: no flicker.
    unsafe {
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let mem = CreateCompatibleDC(Some(hdc));
        let bmp = CreateCompatibleBitmap(hdc, w.max(1), h.max(1));
        let old = SelectObject(mem, bmp.into());
        win::fill(mem, &rc, th.bg);
        paint_summary(&ui, mem, w, h);
        let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
    }
}

fn paint_summary(ui: &Ui, hdc: HDC, w: i32, h: i32) {
    let summary = ui.summary.borrow();
    let Some(s) = summary.as_ref() else { return };
    let th = win::theme();
    let d = win::dpi(ui.page);
    let l = sum_layout(ui, s, w, h);
    if let (Some(r), Some(px)) = (l.image, ui.last.borrow().as_ref()) {
        crate::display::blit(hdc, r, px, SCREEN_W as i32, SCREEN_H as i32, false);
    }
    if let (Some(r), Some(c)) = (l.caption, &s.last_screen) {
        win::draw_text(hdc, d, F::Small, th.faint, c, r, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    if let Some(r) = l.icon {
        glyphs::draw_glyph(hdc, d, glyphs::glyph(s.icon), 48, th.dim, r);
    }
    win::draw_text(hdc, d, F::Huge, th.text, &s.title, l.title, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    win::draw_text(hdc, d, F::Body, th.dim, &s.subtitle, l.subtitle, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    if let (Some(r), Some(t)) = (l.warning, &s.warning) {
        win::draw_text(hdc, d, F::Body, th.warn, t, r, DT_CENTER | DT_WORDBREAK);
    }
    for (row, (lab, val, _)) in s.rows.iter().zip(&l.rows) {
        win::draw_text(hdc, d, F::Body, th.dim, row.label, *lab, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        win::draw_text(hdc, d, F::Body, th.text, &row.value, *val, DT_LEFT | DT_VCENTER | DT_SINGLELINE | if row.label == "Location" { DT_PATH_ELLIPSIS } else { DT_END_ELLIPSIS });
    }
}

fn page_msg(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let on = ui().is_some_and(|u| u.on.get());
    // Enter on the summary page powers the machine on (its default button).
    if !on && msg == WM_KEYDOWN && wp.0 as u16 == windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN.0 {
        app::post(|| app::command(cmd::POWER));
        return Some(LRESULT(0));
    }
    if !on && matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
        unsafe {
            let _ = SetFocus(Some(hwnd));
        }
        return Some(LRESULT(0));
    }
    crate::display::input(hwnd, msg, wp, lp)
}

// ---- The status bar ------------------------------------------------------------------------

fn paint_status(hwnd: HWND, hdc: HDC, rc: RECT) {
    let Some(ui) = ui() else { return };
    let th = win::theme();
    let d = win::dpi(hwnd);
    let s = |v| win::sc(d, v);
    unsafe {
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let mem = CreateCompatibleDC(Some(hdc));
        let bmp = CreateCompatibleBitmap(hdc, w.max(1), h.max(1));
        let old = SelectObject(mem, bmp.into());
        win::fill(mem, &rc, th.bg);
        win::fill(mem, &RECT { left: 0, top: 0, right: w, bottom: s(1).max(1) }, th.line);
        let right = lights_left(&ui, w) - s(10);
        let exit = ui.exit_keys.borrow().clone();
        let (ew, _) = win::measure(d, F::Bold, &exit, None);
        let ex_left = (right - ew).max(s(200));
        win::draw_text(mem, d, F::Bold, th.text, &exit, RECT { left: ex_left, top: 0, right, bottom: h }, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        let (text, color) = match ui.toast.borrow().as_ref() {
            Some((t, _)) => (t.clone(), th.accent),
            None => (ui.state.borrow().clone(), th.dim),
        };
        win::draw_text(mem, d, F::Body, color, &text, RECT { left: s(12), top: 0, right: ex_left - s(12), bottom: h }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
    }
}

// ---- The window procedure ----------------------------------------------------------------

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = win::menubar_msg(hwnd, msg, wp, lp) {
        return r;
    }
    match msg {
        WM_SIZE => {
            layout(win::loword(lp.0 as usize) as i32, win::hiword(lp.0 as usize) as i32);
            return LRESULT(0);
        }
        WM_SIZING => {
            let r = &mut *(lp.0 as *mut RECT);
            fit(r, wp.0 as u32);
            return LRESULT(1);
        }
        WM_GETMINMAXINFO => {
            // The smallest window: a 320 x 240 screen with everything around it.
            let mm = &mut *(lp.0 as *mut MINMAXINFO);
            if let Some(u) = ui() {
                let mut wr = RECT::default();
                let _ = GetWindowRect(hwnd, &mut wr);
                let (cw, ch) = win::client_size(hwnd);
                let side = if u.sidebar.get() { win::px(hwnd, SIDE_W) } else { 0 };
                let ncw = (wr.right - wr.left) - cw;
                let nch = (wr.bottom - wr.top) - ch;
                mm.ptMinTrackSize = POINT { x: ncw + side + win::px(hwnd, 320), y: nch + win::px(hwnd, TOOLBAR_H + STATUS_H) + win::px(hwnd, 240) };
            }
            return LRESULT(0);
        }
        WM_TIMER if wp.0 == app::TIMER_FRAME => {
            app::on_timer();
            return LRESULT(0);
        }
        win::WM_APP_PUMP => {
            app::pump();
            return LRESULT(0);
        }
        WM_COMMAND if lp.0 == 0 && win::hiword(wp.0) == 0 => {
            crate::menu::command(win::loword(wp.0) as u32);
            return LRESULT(0);
        }
        WM_INITMENUPOPUP => {
            crate::menu::init_popup(HMENU(wp.0 as *mut _));
            return LRESULT(0);
        }
        WM_MENUSELECT => {
            let n = win::loword(wp.0) as u32;
            if let Some(why) = crate::menu::reason(n) {
                app::with(|s| s.main.toast(&why));
            }
        }
        WM_CLOSE => {
            app::post(app::request_quit);
            return LRESULT(0);
        }
        WM_ENDSESSION if wp.0 != 0 => {
            app::with(|s| s.app.shutdown());
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        WM_SETFOCUS => {
            if let Some(u) = ui() {
                let _ = SetFocus(Some(u.page));
            }
            return LRESULT(0);
        }
        WM_ACTIVATE => {
            if win::loword(wp.0) != 0 {
                if let Some(u) = ui() {
                    let f = GetFocus();
                    if f.0.is_null() || !IsChild(hwnd, f).as_bool() {
                        let _ = SetFocus(Some(u.page));
                    }
                }
            }
            return LRESULT(0);
        }
        WM_ACTIVATEAPP if wp.0 == 0 => {
            app::post(crate::display::lost_app);
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
            app::settings_changed();
        }
        WM_DPICHANGED => {
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            win::refont_children(hwnd);
            if let Some(u) = ui() {
                win::send(u.tree, TVM_SETITEMHEIGHT, win::px(hwnd, ROW_H) as usize, 0);
                *u.summary.borrow_mut() = None;
            }
            app::post(|| {
                app::with(|s| s.main.refresh(&s.app));
            });
            return LRESULT(0);
        }
        WM_ERASEBKGND => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            win::fill(HDC(wp.0 as *mut _), &rc, win::theme().bg);
            return LRESULT(1);
        }
        WM_DRAWITEM => {
            let di = &*(lp.0 as *const DRAWITEMSTRUCT);
            if glyphs::draw_item(di) {
                return LRESULT(1);
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
