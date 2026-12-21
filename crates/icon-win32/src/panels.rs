//! The Properties window, the New Network wizard and the Type Text window:
//! views of `AppController::properties()`, `new_network()` and `typing()`,
//! shown exactly while the controller has them.

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LRESULT, RECT};
use windows::Win32::Graphics::Gdi::{DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED, ODT_LISTBOX};
use windows::Win32::UI::WindowsAndMessaging::*;

use icon_gui_core::controller::app::{AppAction, AppController, NewNetworkView};
use icon_gui_core::controller::ids::{self, cmd, newnet};
use icon_gui_core::controller::properties::{PropertiesView, Section};

use crate::app;
use crate::win::{self, Flow, Kind, Tone, F};

fn close_with(action: AppAction) -> Box<dyn Fn()> {
    Box::new(move || {
        let a = action.clone();
        app::post(move || app::send(a));
    })
}

/// Destroy every control on a page (before it is built again).
fn clear(page: HWND) {
    unsafe {
        let mut kids = Vec::new();
        let mut c = GetWindow(page, GW_CHILD).ok();
        while let Some(h) = c.filter(|h| !h.0.is_null()) {
            kids.push(h);
            c = GetWindow(h, GW_HWNDNEXT).ok();
        }
        for k in kids {
            win::destroy(k);
        }
    }
}

// ---- Properties ------------------------------------------------------------------------

struct PropsUi {
    hwnd: HWND,
    list: HWND,
    scroll: HWND,
    page: HWND,
    sections: RefCell<Vec<Section>>,
    shown: RefCell<Option<PropertiesView>>,
}

/// The Properties window: the sections on the left (icon, title, one-line
/// summary), the chosen section's form on the right.
pub struct PropsWindow {
    pub slot: usize,
    ui: Rc<PropsUi>,
}

const SECTIONS_W: i32 = 240;

impl PropsWindow {
    pub fn new(main: HWND, slot: usize) -> Self {
        let cell: Rc<RefCell<Option<Rc<PropsUi>>>> = Rc::default();
        let (c1, c2, c3) = (cell.clone(), cell.clone(), cell.clone());
        let handlers = win::Handlers {
            size: Some(Box::new(move |_, w, h| {
                if let Some(ui) = c1.borrow().as_ref() {
                    let s = |d| win::px(ui.hwnd, d);
                    win::place(ui.list, s(8), s(8), s(SECTIONS_W), h - s(16));
                    win::place(ui.scroll, s(SECTIONS_W) + s(16), 0, w - s(SECTIONS_W) - s(16), h);
                }
            })),
            close: Some(close_with(AppAction::CloseProperties)),
            msg: Some(Box::new(move |_, msg, _wp, lp| {
                let ui = c2.borrow().clone()?;
                if msg == WM_DRAWITEM {
                    let di = unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) };
                    if di.CtlType == ODT_LISTBOX && di.hwndItem == ui.list {
                        draw_section(&ui, di);
                        return Some(LRESULT(1));
                    }
                }
                None
            })),
            // Fonts and sizes change: build the form again.
            dpi: Some(Box::new(move |_| {
                if let Some(ui) = c3.borrow().as_ref() {
                    *ui.shown.borrow_mut() = None;
                    win::send(ui.list, LB_SETITEMHEIGHT, 0, win::px(ui.hwnd, 46) as isize);
                }
                app::post(app::refresh_all);
            })),
            ..Default::default()
        };
        let hwnd = win::top_panel(Some(main), "Properties", ids::PROPERTIES_WINDOW, 920, 620, handlers);
        let list = win::control(hwnd, Kind::ListBox, "", ids::PROPERTIES_SECTIONS);
        win::send(list, LB_SETITEMHEIGHT, 0, win::px(hwnd, 46) as isize);
        let (scroll, page) = win::scroller(hwnd, win::Handlers::default());
        let ui = Rc::new(PropsUi { hwnd, list, scroll, page, sections: RefCell::default(), shown: RefCell::default() });
        *cell.borrow_mut() = Some(ui.clone());
        let (w, h) = win::client_size(hwnd);
        win::send(hwnd, WM_SIZE, 0, ((h as isize) << 16) | (w as isize & 0xffff));
        Self { slot, ui }
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.properties() else { return };
        if self.ui.shown.borrow().as_ref() == Some(&view) {
            return;
        }
        let ui = self.ui.clone();
        win::set_text(ui.hwnd, &view.title);
        if *ui.sections.borrow() != view.sections {
            let titles_changed = ui.sections.borrow().iter().map(|s| s.title).ne(view.sections.iter().map(|s| s.title));
            *ui.sections.borrow_mut() = view.sections.clone();
            if titles_changed {
                win::send(ui.list, LB_RESETCONTENT, 0, 0);
                for s in &view.sections {
                    let w = win::wide(s.title);
                    win::send(ui.list, LB_ADDSTRING, 0, w.as_ptr() as isize);
                }
            }
            win::invalidate(ui.list);
        }
        if win::send(ui.list, LB_GETCURSEL, 0, 0) != view.selected as isize {
            win::send(ui.list, LB_SETCURSEL, view.selected, 0);
        }
        let old = self.ui.shown.borrow_mut().take();
        let same_page = old.as_ref().is_some_and(|o| o.selected == view.selected);
        let changed = old.as_ref().is_none_or(|s| s.selected != view.selected || s.sections.get(s.selected) != view.sections.get(view.selected));
        if changed {
            if let Some(section) = view.sections.get(view.selected) {
                let keep = if same_page { Some(win::scroll_pos(ui.scroll)) } else { None };
                let focus = win::focused_id(ui.page);
                build_form(&ui, app, section);
                if let Some(p) = keep {
                    win::scroll_to(ui.scroll, p);
                } else {
                    win::scroll_to(ui.scroll, 0);
                }
                if let Some(h) = focus.and_then(|id| win::find(ui.page, &id)) {
                    win::focus(h);
                }
            }
        }
        *self.ui.shown.borrow_mut() = Some(view);
    }

    /// A refresh nobody asked for (the link's status): not while a field is being typed in.
    pub fn refresh_idle(&mut self, app: &AppController) {
        if !win::editing(self.ui.page) {
            self.refresh(app);
        }
    }

    pub fn close(self) {
        win::destroy(self.ui.hwnd);
    }
}

fn build_form(ui: &PropsUi, app: &AppController, section: &Section) {
    clear(ui.page);
    let (w, _) = win::client_size(ui.scroll);
    let mut flow = Flow::new(ui.page, w);
    flow.x = flow.s(12);
    flow.width = w - flow.s(32);
    flow.y = flow.s(18);
    flow.text(section.title, F::Title, Tone::Text);
    flow.gap(6);
    crate::form::fields(&mut flow, app, &section.fields);
    win::set_page_height(ui.scroll, flow.y + flow.s(20));
}

fn draw_section(ui: &PropsUi, di: &DRAWITEMSTRUCT) {
    let sections = ui.sections.borrow();
    let Some(s) = sections.get(di.itemID as usize) else { return };
    let th = win::theme();
    let d = win::dpi(ui.list);
    let sc = |v| win::sc(d, v);
    let rc = di.rcItem;
    let selected = di.itemState.0 & ODS_SELECTED.0 != 0;
    win::fill(di.hDC, &rc, if selected { th.select } else { th.field });
    crate::glyphs::draw_glyph(di.hDC, d, crate::glyphs::glyph(s.icon), 16, th.accent, RECT { left: rc.left + sc(6), top: rc.top, right: rc.left + sc(36), bottom: rc.bottom });
    let x = rc.left + sc(42);
    let mid = (rc.top + rc.bottom) / 2;
    win::draw_text(di.hDC, d, F::Body, th.text, s.title, RECT { left: x, top: rc.top + sc(3), right: rc.right - sc(6), bottom: mid + sc(1) }, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    win::draw_text(di.hDC, d, F::Small, th.dim, &s.summary, RECT { left: x, top: mid, right: rc.right - sc(6), bottom: rc.bottom - sc(3) }, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
}

// ---- New Network ----------------------------------------------------------------------

/// The New Network wizard: the controller's fields, then Cancel and Create.
pub struct NewNetworkWindow {
    hwnd: HWND,
    scroll: HWND,
    page: HWND,
    shown: Option<NewNetworkView>,
}

impl NewNetworkWindow {
    pub fn new(main: HWND) -> Self {
        let scroll_cell: Rc<RefCell<HWND>> = Rc::default();
        let sc2 = scroll_cell.clone();
        let handlers = win::Handlers {
            size: Some(Box::new(move |_, w, h| win::place(*sc2.borrow(), 0, 0, w, h))),
            close: Some(close_with(AppAction::CloseNewNetwork)),
            ..Default::default()
        };
        let hwnd = win::top_panel(Some(main), "New Network", newnet::WINDOW, 780, 520, handlers);
        let (scroll, page) = win::scroller(hwnd, win::Handlers::default());
        *scroll_cell.borrow_mut() = scroll;
        let (w, h) = win::client_size(hwnd);
        win::place(scroll, 0, 0, w, h);
        Self { hwnd, scroll, page, shown: None }
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some(view) = app.new_network() else { return };
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        let focus = win::focused_id(self.page);
        let pos = win::scroll_pos(self.scroll);
        clear(self.page);
        let (w, _) = win::client_size(self.scroll);
        let mut flow = Flow::new(self.page, w);
        flow.y = flow.s(20);
        win::set_text(self.hwnd, view.title);
        flow.text(view.intro, F::Body, Tone::Text);
        flow.gap(8);
        crate::form::fields(&mut flow, app, &view.fields);
        let fdpi = flow.dpi;
    let s = |d| win::sc(fdpi, d);
        let cancel = win::control(self.page, Kind::Button, view.cancel, newnet::CANCEL);
        let create = win::control(self.page, Kind::DefaultButton, "Create", newnet::CREATE);
        let x = flow.x + s(144);
        win::place(cancel, x, flow.y, s(96), s(30));
        win::place(create, x + s(104), flow.y, s(96), s(30));
        win::set_enabled(create, &view.create, None);
        if let Some(why) = view.create.reason() {
            flow.label_at(x + s(212), flow.y + s(6), flow.width - s(212) - s(144), why, F::Small, Tone::Dim, false);
        }
        flow.y += s(30) + s(20);
        win::set_page_height(self.scroll, flow.y);
        win::scroll_to(self.scroll, pos);
        match focus.and_then(|id| win::find(self.page, &id)) {
            Some(h) => win::focus(h),
            None if self.shown.is_none() => {
                if let Some(h) = win::find(self.page, newnet::NAME) {
                    win::focus(h);
                    win::send(h, 0x00B1 /* EM_SETSEL */, 0, -1);
                }
            }
            None => {}
        }
        self.shown = Some(view);
    }

    /// A refresh nobody asked for (networks found on the local network).
    pub fn refresh_idle(&mut self, app: &AppController) {
        if !win::editing(self.page) {
            self.refresh(app);
        }
    }

    pub fn close(self) {
        win::destroy(self.hwnd);
    }
}

// ---- Type Text ---------------------------------------------------------------------------

pub struct TypingWindow {
    hwnd: HWND,
    text: HWND,
    status: HWND,
    stop: HWND,
}

impl TypingWindow {
    pub fn new(main: HWND) -> Self {
        let cell: Rc<RefCell<Vec<HWND>>> = Rc::default();
        let c1 = cell.clone();
        let handlers = win::Handlers {
            size: Some(Box::new(move |hwnd, w, h| {
                let v = c1.borrow();
                if v.len() < 5 {
                    return;
                }
                let s = |d| win::px(hwnd, d);
                let help_h = win::measure(win::dpi(hwnd), F::Small, &win::get_text(v[0]), Some(w - s(24))).1;
                win::place(v[0], s(12), s(10), w - s(24), help_h);
                let top = s(10) + help_h + s(8);
                win::place(v[1], s(12), top, w - s(24), h - top - s(54));
                let by = h - s(42);
                win::place(v[2], s(12), by, s(90), s(30));
                win::place(v[3], s(110), by, s(90), s(30));
                win::place(v[4], s(212), by + s(6), w - s(224), s(22));
            })),
            close: Some(close_with(AppAction::CloseTyping)),
            ..Default::default()
        };
        let hwnd = win::top_panel(Some(main), "Type Text", ids::TYPING_WINDOW, 620, 420, handlers);
        let help = win::control(hwnd, Kind::Label(Tone::Dim), "Each line is typed into the selected machine followed by Enter, waiting for the ICON to take it before the next.", "");
        win::set_font(help, F::Small);
        let text = win::control(hwnd, Kind::Text, "", ids::TYPING_TEXT);
        let go = win::control(hwnd, Kind::Button, "Type", ids::TYPING_GO);
        let stop = win::control(hwnd, Kind::Button, "Stop", cmd::TYPE_STOP);
        let status = win::control(hwnd, Kind::Label(Tone::Text), "", "typing.status");
        *cell.borrow_mut() = vec![help, text, go, stop, status];
        let (w, h) = win::client_size(hwnd);
        win::send(hwnd, WM_SIZE, 0, ((h as isize) << 16) | (w as isize & 0xffff));
        win::focus(text);
        Self { hwnd, text, status, stop }
    }

    pub fn refresh(&mut self, app: &AppController) {
        let Some((status, busy)) = app.typing() else { return };
        win::set_text(self.status, status);
        let e = app.enabled(&AppAction::StopTyping);
        win::set_enabled(self.stop, &if busy { icon_gui_core::controller::Enabled::Yes } else { e }, None);
    }

    pub fn text(&self) -> String {
        win::from_edit(&win::get_text(self.text))
    }

    pub fn close(self) {
        win::destroy(self.hwnd);
    }
}
