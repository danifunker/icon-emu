//! What every window of the shell shares: wide strings, sizes in
//! device-independent pixels, the light and dark theme, fonts, the native
//! controls (each carrying its widget id as its UI Automation id), tooltips
//! that also explain disabled controls, a scrolling page, and the generic
//! window ("panel") whose children's clicks and values go to the controller
//! by widget id.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use windows::core::{w, BOOL, PCSTR, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemServices::{SS_NOPREFIX, SS_NOTIFY, SS_RIGHT};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, GetKeyState, IsWindowEnabled, SetFocus, VK_CONTROL, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use icon_gui_core::controller::{ControlValue, Enabled};

/// Run what `app::post` queued.
pub const WM_APP_PUMP: u32 = WM_APP + 1;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn pcwstr(w: &[u16]) -> PCWSTR {
    PCWSTR(w.as_ptr())
}

pub fn hinst() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}

pub fn dpi(hwnd: HWND) -> u32 {
    unsafe { GetDpiForWindow(hwnd) }.max(96)
}

/// Pixels for `dip` device-independent pixels at `dpi`.
pub fn sc(dpi: u32, dip: i32) -> i32 {
    (dip as i64 * dpi as i64 / 96) as i32
}

/// Pixels for `dip` device-independent pixels in `hwnd`.
pub fn px(hwnd: HWND, dip: i32) -> i32 {
    sc(dpi(hwnd), dip)
}

pub fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    (rc.right - rc.left, rc.bottom - rc.top)
}

pub fn loword(v: usize) -> u16 {
    (v & 0xffff) as u16
}

pub fn hiword(v: usize) -> u16 {
    ((v >> 16) & 0xffff) as u16
}

pub fn get_text(hwnd: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd);
        let mut buf = vec![0u16; n as usize + 1];
        let got = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..got as usize])
    }
}

/// Set a window's text when it differs (no flicker, no caret jump).
pub fn set_text(hwnd: HWND, text: &str) {
    if get_text(hwnd) != text {
        let w = wide(text);
        unsafe {
            let _ = SetWindowTextW(hwnd, pcwstr(&w));
        }
    }
}

pub fn send(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(wp)), Some(LPARAM(lp))).0 }
}

pub fn place(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    unsafe {
        let _ = SetWindowPos(hwnd, None, x, y, w.max(0), h.max(0), SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn show(hwnd: HWND, on: bool) {
    unsafe {
        let visible = IsWindowVisible(hwnd).as_bool();
        if visible != on {
            let _ = ShowWindow(hwnd, if on { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

pub fn destroy(hwnd: HWND) {
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

pub fn invalidate(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub fn is_window(hwnd: HWND) -> bool {
    unsafe { IsWindow(Some(hwnd)).as_bool() }
}

// ---- The theme ---------------------------------------------------------------

/// The colours of the light or dark appearance, following the system's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// Window backgrounds.
    pub bg: COLORREF,
    /// The sidebar and lists.
    pub side: COLORREF,
    /// Edit fields and lists.
    pub field: COLORREF,
    pub text: COLORREF,
    pub dim: COLORREF,
    pub faint: COLORREF,
    pub accent: COLORREF,
    pub good: COLORREF,
    pub warn: COLORREF,
    pub bad: COLORREF,
    pub select: COLORREF,
    pub hover: COLORREF,
    pub line: COLORREF,
}

pub fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

fn reg_dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD, None, Some(&mut data as *mut u32 as *mut _), Some(&mut size)) };
    r.is_ok().then_some(data)
}

fn read_theme() -> Theme {
    // ICON_WIN32_THEME=light|dark overrides the system's (for testing both).
    let dark = match std::env::var("ICON_WIN32_THEME").ok().as_deref() {
        Some("dark") => true,
        Some("light") => false,
        _ => reg_dword(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme")) == Some(0),
    };
    // The user's accent colour (ABGR), else Windows 11's default blue.
    let accent = reg_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")).map(|c| COLORREF(c & 0x00ff_ffff));
    if dark {
        Theme {
            dark,
            bg: rgb(0x20, 0x20, 0x20),
            side: rgb(0x1a, 0x1a, 0x1a),
            field: rgb(0x2b, 0x2b, 0x2b),
            text: rgb(0xff, 0xff, 0xff),
            dim: rgb(0xb0, 0xb0, 0xb0),
            faint: rgb(0x70, 0x70, 0x70),
            accent: accent.map(|c| lighten(c, 0.45)).unwrap_or(rgb(0x4c, 0xc2, 0xff)),
            good: rgb(0x6c, 0xcb, 0x5f),
            warn: rgb(0xff, 0xa8, 0x3c),
            bad: rgb(0xff, 0x6b, 0x6b),
            select: rgb(0x3a, 0x3d, 0x41),
            hover: rgb(0x32, 0x32, 0x32),
            line: rgb(0x3c, 0x3c, 0x3c),
        }
    } else {
        Theme {
            dark,
            bg: rgb(0xf3, 0xf3, 0xf3),
            side: rgb(0xea, 0xea, 0xea),
            field: rgb(0xff, 0xff, 0xff),
            text: rgb(0x1b, 0x1b, 0x1b),
            dim: rgb(0x5c, 0x5c, 0x5c),
            faint: rgb(0xa0, 0xa0, 0xa0),
            accent: accent.unwrap_or(rgb(0x00, 0x67, 0xc0)),
            good: rgb(0x0f, 0x7b, 0x0f),
            warn: rgb(0xb3, 0x58, 0x00),
            bad: rgb(0xc4, 0x2b, 0x1c),
            select: rgb(0xd6, 0xe4, 0xf5),
            hover: rgb(0xe0, 0xe0, 0xe0),
            line: rgb(0xd5, 0xd5, 0xd5),
        }
    }
}

fn lighten(c: COLORREF, by: f32) -> COLORREF {
    let ch = |s: u32| -> u8 {
        let v = ((c.0 >> s) & 0xff) as f32;
        (v + (255.0 - v) * by) as u8
    };
    rgb(ch(0), ch(8), ch(16))
}

thread_local! {
    static THEME: Cell<Option<Theme>> = const { Cell::new(None) };
    static BRUSHES: RefCell<HashMap<u32, HBRUSH>> = RefCell::default();
    static FONTS: RefCell<HashMap<(F, u32), HFONT>> = RefCell::default();
    static CTLS: RefCell<HashMap<isize, Ctl>> = RefCell::default();
    static FRAMES: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    static TIP: RefCell<TipState> = RefCell::default();
    /// Windows where Enter in a field presses the default button (prompts).
    static ENTER_SUBMITS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    /// Top-level windows by widget id (the test hook's shots).
    static WINDOWS: RefCell<Vec<(String, HWND)>> = const { RefCell::new(Vec::new()) };
}

/// Remember a top-level window by its widget id (for the test hook's shots).
pub fn register_window(id: &str, hwnd: HWND) {
    WINDOWS.with(|w| w.borrow_mut().push((id.to_string(), hwnd)));
}

/// Enter in a field of `top` also presses its default button.
pub fn enter_submits(top: HWND) {
    ENTER_SUBMITS.with(|e| {
        let mut e = e.borrow_mut();
        e.retain(|h| is_window(*h));
        e.push(top);
    });
}

/// An open top-level window of ours by its widget id.
pub fn window_by_id(id: &str) -> Option<HWND> {
    WINDOWS.with(|w| w.borrow().iter().rev().find(|(i, h)| i == id && is_window(*h)).map(|(_, h)| *h))
}

pub fn theme() -> Theme {
    THEME.with(|t| {
        if let Some(th) = t.get() {
            return th;
        }
        let th = read_theme();
        t.set(Some(th));
        th
    })
}

/// The system's appearance may have changed: re-read it, and restyle every
/// window and control when it did.
pub fn theme_changed() {
    let new = read_theme();
    if THEME.with(|t| t.replace(Some(new))) == Some(new) {
        return;
    }
    set_app_dark(new.dark);
    let ctls: Vec<(HWND, Kind)> = CTLS.with(|c| c.borrow().iter().map(|(h, c)| (HWND(*h as *mut _), c.kind)).collect());
    for (h, k) in ctls {
        style_control(h, k);
    }
    for f in FRAMES.with(|f| f.borrow().clone()) {
        style_frame(f);
        unsafe {
            let _ = RedrawWindow(Some(f), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
        }
    }
}

/// A solid brush of `c`, kept for the life of the program.
pub fn brush(c: COLORREF) -> HBRUSH {
    BRUSHES.with(|b| *b.borrow_mut().entry(c.0).or_insert_with(|| unsafe { CreateSolidBrush(c) }))
}

pub fn fill(hdc: HDC, rc: &RECT, c: COLORREF) {
    unsafe {
        FillRect(hdc, rc, brush(c));
    }
}

/// Windows' own dark menus and scroll bars (uxtheme's unnamed exports, as
/// every Win32 program with a dark mode uses them).
pub fn set_app_dark(dark: bool) {
    unsafe {
        let Ok(ux) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        // SetPreferredAppMode(AllowDark = 1 / Default = 0), FlushMenuThemes.
        if let Some(f) = GetProcAddress(ux, PCSTR(135 as *const u8)) {
            let f: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(if dark { 2 } else { 3 });
        }
        if let Some(f) = GetProcAddress(ux, PCSTR(136 as *const u8)) {
            let f: extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}

/// A top-level window's frame: the dark title bar when the system is dark,
/// and the app's icon.
pub fn style_frame(hwnd: HWND) {
    unsafe {
        let dark: BOOL = theme().dark.into();
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
        let big = LoadImageW(Some(hinst()), PCWSTR(std::ptr::dangling::<u16>()), IMAGE_ICON, GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON), LR_DEFAULTCOLOR);
        let small = LoadImageW(Some(hinst()), PCWSTR(std::ptr::dangling::<u16>()), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR);
        if let Ok(i) = big {
            send(hwnd, WM_SETICON, ICON_BIG as usize, i.0 as isize);
        }
        if let Ok(i) = small {
            send(hwnd, WM_SETICON, ICON_SMALL as usize, i.0 as isize);
        }
    }
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        if !f.contains(&hwnd) {
            f.push(hwnd);
        }
    });
}

fn forget_frame(hwnd: HWND) {
    FRAMES.with(|f| f.borrow_mut().retain(|h| *h != hwnd));
}

/// Every top-level window of ours that is open.
pub fn frames() -> Vec<HWND> {
    FRAMES.with(|f| f.borrow().clone())
}

// ---- Fonts -------------------------------------------------------------------

/// The type ramp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum F {
    Body,
    Bold,
    Small,
    /// A group heading.
    Heading,
    /// A page's title.
    Title,
    /// The summary page's machine name.
    Huge,
    Mono,
    MonoSmall,
    /// The icon font at this many device-independent pixels.
    Glyph(i32),
}

pub fn font(f: F, dpi: u32) -> HFONT {
    FONTS.with(|fonts| {
        *fonts.borrow_mut().entry((f, dpi)).or_insert_with(|| {
            let pt = |p: f32| -((p * dpi as f32 / 72.0).round() as i32);
            let (h, weight, face) = match f {
                F::Body => (pt(9.0), 400, "Segoe UI"),
                F::Bold => (pt(9.0), 700, "Segoe UI"),
                F::Small => (pt(8.0), 400, "Segoe UI"),
                F::Heading => (pt(10.5), 700, "Segoe UI"),
                F::Title => (pt(15.0), 700, "Segoe UI"),
                F::Huge => (pt(18.0), 700, "Segoe UI"),
                F::Mono => (pt(10.0), 400, "Consolas"),
                F::MonoSmall => (pt(9.0), 400, "Consolas"),
                F::Glyph(dip) => (-sc(dpi, dip), 400, crate::glyphs::face()),
            };
            let face = wide(face);
            unsafe {
                CreateFontW(
                    h,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    0,
                    pcwstr(&face),
                )
            }
        })
    })
}

/// The size `text` takes in `f`, wrapped at `width` pixels when given.
pub fn measure(dpi: u32, f: F, text: &str, width: Option<i32>) -> (i32, i32) {
    unsafe {
        let hdc = GetDC(None);
        let old = SelectObject(hdc, font(f, dpi).into());
        let mut w: Vec<u16> = text.encode_utf16().collect();
        if w.is_empty() {
            w.push(' ' as u16);
        }
        let mut rc = RECT { left: 0, top: 0, right: width.unwrap_or(100_000), bottom: 0 };
        let flags = DT_CALCRECT | DT_NOPREFIX | DT_EXPANDTABS | if width.is_some() { DT_WORDBREAK } else { DT_SINGLELINE };
        DrawTextW(hdc, &mut w, &mut rc, flags);
        SelectObject(hdc, old);
        ReleaseDC(None, hdc);
        (rc.right - rc.left, rc.bottom - rc.top)
    }
}

/// Draw `text` in `rc` with `f` and colour `c`; `flags` are DrawText's.
pub fn draw_text(hdc: HDC, dpi: u32, f: F, c: COLORREF, text: &str, rc: RECT, flags: DRAW_TEXT_FORMAT) {
    unsafe {
        let old = SelectObject(hdc, font(f, dpi).into());
        SetTextColor(hdc, c);
        SetBkMode(hdc, TRANSPARENT);
        let mut w: Vec<u16> = text.encode_utf16().collect();
        let mut rc = rc;
        DrawTextW(hdc, &mut w, &mut rc, flags | DT_NOPREFIX);
        SelectObject(hdc, old);
    }
}

// ---- Controls ----------------------------------------------------------------

/// What a control is, for its colours and what it reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Button,
    /// The button Enter presses.
    DefaultButton,
    Check,
    Combo,
    /// A one-line text field; its text goes to the controller on Enter or
    /// when it loses the keyboard.
    Field,
    /// Several lines of text to edit (the editor, Type Text).
    Text,
    /// Read-only text that can be selected (reports, paths).
    ReadOnly,
    Label(Tone),
    List,
    Tree,
    /// An owner-drawn button (toolbar items, lights, tabs).
    Drawn,
    /// A list box (owner-drawn rows).
    ListBox,
}

/// A label's colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Text,
    Dim,
    Warn,
}

impl Tone {
    pub fn color(self, t: &Theme) -> COLORREF {
        match self {
            Tone::Text => t.text,
            Tone::Dim => t.dim,
            Tone::Warn => t.warn,
        }
    }
}

struct Ctl {
    id: String,
    kind: Kind,
    /// A field's text as the controller has it (what is committed).
    model: String,
}

/// What a control reported.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Click,
    Bool(bool),
    Index(usize),
    Text(String),
}

impl Val {
    pub fn control_value(self) -> Option<ControlValue> {
        match self {
            Val::Click => None,
            Val::Bool(b) => Some(ControlValue::Bool(b)),
            Val::Index(i) => Some(ControlValue::Index(i)),
            Val::Text(t) => Some(ControlValue::Text(t)),
        }
    }
}

/// A label's colour.
pub fn set_tone(hwnd: HWND, tone: Tone) {
    let changed = CTLS.with(|c| {
        let mut c = c.borrow_mut();
        let Some(ctl) = c.get_mut(&(hwnd.0 as isize)) else { return false };
        let k = Kind::Label(tone);
        (ctl.kind != k).then(|| ctl.kind = k).is_some()
    });
    if changed {
        invalidate(hwnd);
    }
}

/// The widget id a control was made with.
pub fn widget_id(hwnd: HWND) -> Option<String> {
    CTLS.with(|c| c.borrow().get(&(hwnd.0 as isize)).map(|c| c.id.clone()))
}

fn kind_of(hwnd: HWND) -> Option<Kind> {
    CTLS.with(|c| c.borrow().get(&(hwnd.0 as isize)).map(|c| c.kind))
}

/// Find a live control by its widget id under `root`.
pub fn find(root: HWND, id: &str) -> Option<HWND> {
    let found = CTLS.with(|c| c.borrow().iter().filter(|(_, c)| c.id == id).map(|(h, _)| HWND(*h as *mut _)).collect::<Vec<_>>());
    found.into_iter().find(|h| unsafe { IsChild(root, *h).as_bool() })
}

/// Click the visible control with this widget id (the test hook); `false`
/// when there is none.
pub fn click_by_id(id: &str) -> bool {
    let found = CTLS.with(|c| c.borrow().iter().filter(|(_, c)| c.id == id).map(|(h, _)| HWND(*h as *mut _)).collect::<Vec<_>>());
    let Some(h) = found.into_iter().find(|h| unsafe { IsWindowVisible(*h).as_bool() }) else { return false };
    send(h, BM_CLICK, 0, 0);
    true
}

/// Give `hwnd` its widget id as its UI Automation id (what scripts and
/// accessibility tools find it by, as AppKit's accessibility identifier).
pub fn set_automation_id(hwnd: HWND, id: &str) {
    crate::uia::set(hwnd, id);
}

/// A child control of `parent`, with its widget id (`""` for none).
pub fn control(parent: HWND, kind: Kind, text: &str, id: &str) -> HWND {
    let (class, style, ex): (PCWSTR, u32, u32) = match kind {
        Kind::Button => (w!("BUTTON"), BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 0),
        Kind::DefaultButton => (w!("BUTTON"), BS_DEFPUSHBUTTON as u32 | WS_TABSTOP.0, 0),
        Kind::Check => (w!("BUTTON"), BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 0),
        Kind::Combo => (w!("COMBOBOX"), CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | WS_TABSTOP.0, 0),
        Kind::Field => (w!("EDIT"), ES_AUTOHSCROLL as u32 | WS_TABSTOP.0, WS_EX_CLIENTEDGE.0),
        Kind::Text => (w!("EDIT"), (ES_MULTILINE | ES_AUTOVSCROLL | ES_AUTOHSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32 | WS_VSCROLL.0 | WS_HSCROLL.0 | WS_TABSTOP.0, WS_EX_CLIENTEDGE.0),
        Kind::ReadOnly => (w!("EDIT"), (ES_MULTILINE | ES_READONLY | ES_AUTOHSCROLL) as u32 | WS_TABSTOP.0, 0),
        Kind::Label(_) => (w!("STATIC"), SS_NOPREFIX.0 | SS_NOTIFY.0, 0),
        Kind::List => (WC_LISTVIEWW, (LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS) | WS_TABSTOP.0, WS_EX_CLIENTEDGE.0),
        Kind::Tree => (WC_TREEVIEWW, (TVS_HASBUTTONS | TVS_LINESATROOT | TVS_SHOWSELALWAYS | TVS_FULLROWSELECT) | WS_TABSTOP.0, 0),
        Kind::Drawn => (w!("BUTTON"), BS_OWNERDRAW as u32 | WS_TABSTOP.0, 0),
        Kind::ListBox => (w!("LISTBOX"), (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_VSCROLL.0 | WS_TABSTOP.0, 0),
    };
    let t = wide(text);
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(ex),
            class,
            pcwstr(&t),
            WINDOW_STYLE(style) | WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            10,
            10,
            Some(parent),
            None,
            Some(hinst()),
            None,
        )
        .unwrap_or_default()
    };
    CTLS.with(|c| c.borrow_mut().insert(hwnd.0 as isize, Ctl { id: id.to_string(), kind, model: text.to_string() }));
    let f = match kind {
        Kind::Label(_) => F::Body,
        Kind::Text | Kind::ReadOnly => F::Mono,
        _ => F::Body,
    };
    set_font(hwnd, f);
    if !id.is_empty() {
        set_automation_id(hwnd, id);
    }
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(ctl_proc), 1, 0);
    }
    match kind {
        Kind::List => {
            send(hwnd, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP) as isize);
        }
        Kind::Tree => {
            send(hwnd, TVM_SETEXTENDEDSTYLE, TVS_EX_DOUBLEBUFFER as usize, TVS_EX_DOUBLEBUFFER as isize);
        }
        Kind::Text => {
            send(hwnd, EM_SETLIMITTEXT, 0x7fff_fffe, 0);
        }
        _ => {}
    }
    style_control(hwnd, kind);
    hwnd
}

pub fn set_font(hwnd: HWND, f: F) {
    let parent = unsafe { GetParent(hwnd) }.unwrap_or(hwnd);
    send(hwnd, WM_SETFONT, font(f, dpi(parent)).0 as usize, 1);
}

/// A control's dark or light look.
fn style_control(hwnd: HWND, kind: Kind) {
    let th = theme();
    let theme_name = |name: PCWSTR| unsafe {
        let _ = SetWindowTheme(hwnd, name, PCWSTR::null());
    };
    match kind {
        // A themed check box draws its text black whatever the colours say:
        // in dark mode it is drawn unthemed, which takes them.
        Kind::Check => unsafe {
            if th.dark {
                let _ = SetWindowTheme(hwnd, w!(""), w!(""));
            } else {
                let _ = SetWindowTheme(hwnd, PCWSTR::null(), PCWSTR::null());
            }
        },
        Kind::Button | Kind::DefaultButton | Kind::Text | Kind::ReadOnly | Kind::ListBox => {
            theme_name(if th.dark { w!("DarkMode_Explorer") } else { w!("Explorer") })
        }
        Kind::Combo | Kind::Field => theme_name(if th.dark { w!("DarkMode_CFD") } else { w!("Explorer") }),
        Kind::List => {
            theme_name(if th.dark { w!("DarkMode_Explorer") } else { w!("Explorer") });
            send(hwnd, LVM_SETBKCOLOR, 0, th.field.0 as isize);
            send(hwnd, LVM_SETTEXTBKCOLOR, 0, th.field.0 as isize);
            send(hwnd, LVM_SETTEXTCOLOR, 0, th.text.0 as isize);
            let header = HWND(send(hwnd, LVM_GETHEADER, 0, 0) as *mut _);
            if !header.0.is_null() {
                unsafe {
                    let _ = SetWindowTheme(header, if th.dark { w!("DarkMode_ItemsView") } else { w!("ItemsView") }, PCWSTR::null());
                }
            }
        }
        Kind::Tree => {
            theme_name(if th.dark { w!("DarkMode_Explorer") } else { w!("Explorer") });
            send(hwnd, TVM_SETBKCOLOR, 0, th.field.0 as isize);
            send(hwnd, TVM_SETTEXTCOLOR, 0, th.text.0 as isize);
        }
        Kind::Label(_) | Kind::Drawn => {}
    }
    invalidate(hwnd);
}

/// Enable or disable a control; a disabled one explains why in its tooltip.
pub fn set_enabled(hwnd: HWND, e: &Enabled, tip_when_on: Option<&str>) {
    unsafe {
        let on = e.is_yes();
        if IsWindowEnabled(hwnd).as_bool() != on {
            let _ = EnableWindow(hwnd, on);
        }
    }
    match e.reason() {
        Some(why) => tip(hwnd, why),
        None => match tip_when_on {
            Some(t) => tip(hwnd, t),
            None => untip(hwnd),
        },
    }
}

pub fn set_check(hwnd: HWND, on: bool) {
    let want = if on { BST_CHECKED.0 } else { BST_UNCHECKED.0 };
    if send(hwnd, BM_GETCHECK, 0, 0) as u32 != want {
        send(hwnd, BM_SETCHECK, want as usize, 0);
    }
}

/// Fill a drop-down with `items` and select `selected`.
pub fn set_combo(hwnd: HWND, items: &[String], selected: Option<usize>) {
    let count = send(hwnd, CB_GETCOUNT, 0, 0).max(0) as usize;
    let same = count == items.len()
        && items.iter().enumerate().all(|(i, it)| {
            let n = send(hwnd, CB_GETLBTEXTLEN, i, 0).max(0) as usize;
            let mut buf = vec![0u16; n + 1];
            send(hwnd, CB_GETLBTEXT, i, buf.as_mut_ptr() as isize);
            String::from_utf16_lossy(&buf[..n]) == *it
        });
    if !same {
        send(hwnd, CB_RESETCONTENT, 0, 0);
        for it in items {
            let w = wide(it);
            send(hwnd, CB_ADDSTRING, 0, w.as_ptr() as isize);
        }
    }
    let sel = selected.map(|s| s as isize).unwrap_or(-1);
    if send(hwnd, CB_GETCURSEL, 0, 0) != sel {
        send(hwnd, CB_SETCURSEL, sel as usize, 0);
    }
}

/// A field's text as the controller has it: shown unless the user is
/// editing it, and what an unchanged commit is compared with.
pub fn set_field(hwnd: HWND, text: &str) {
    CTLS.with(|c| {
        if let Some(c) = c.borrow_mut().get_mut(&(hwnd.0 as isize)) {
            c.model = text.to_string();
        }
    });
    if unsafe { GetFocus() } != hwnd {
        set_text(hwnd, text);
    }
}

/// Text for an edit control: its line ends are CR LF.
pub fn to_edit(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

pub fn from_edit(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// A field's text, sent when it differs from the controller's.
fn commit(hwnd: HWND) {
    let text = get_text(hwnd);
    let changed = CTLS.with(|c| {
        let mut c = c.borrow_mut();
        let ctl = c.get_mut(&(hwnd.0 as isize))?;
        (ctl.model != text).then(|| {
            ctl.model = text.clone();
            ctl.id.clone()
        })
    });
    if let Some(id) = changed.filter(|i| !i.is_empty()) {
        crate::app::control(&id, Val::Text(text));
    }
}

unsafe extern "system" fn ctl_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let kind = kind_of(hwnd);
    match msg {
        WM_GETDLGCODE if kind == Some(Kind::Field) => {
            // Enter and Esc belong to the field, not the window's buttons.
            let m = lp.0 as *const MSG;
            if !m.is_null() && (*m).message == WM_KEYDOWN && ((*m).wParam.0 as u16 == VK_RETURN.0 || (*m).wParam.0 as u16 == VK_ESCAPE.0) {
                return LRESULT((DLGC_WANTALLKEYS | DLGC_HASSETSEL | DLGC_WANTCHARS) as isize);
            }
        }
        WM_KEYDOWN if kind == Some(Kind::Field) => {
            if wp.0 as u16 == VK_RETURN.0 {
                commit(hwnd);
                // In a prompt, Enter is also OK (in a form it only commits
                // the field: Create waits for the other answers).
                let top = top_of(hwnd);
                if ENTER_SUBMITS.with(|e| e.borrow().contains(&top)) {
                    if let Some(b) = default_button(top) {
                        let _ = PostMessageW(Some(GetParent(b).unwrap_or(top)), WM_COMMAND, WPARAM(1), LPARAM(0));
                    }
                }
                return LRESULT(0);
            }
            if wp.0 as u16 == VK_ESCAPE.0 {
                let model = CTLS.with(|c| c.borrow().get(&(hwnd.0 as isize)).map(|c| c.model.clone()));
                if let Some(m) = model {
                    set_text(hwnd, &m);
                }
                return LRESULT(0);
            }
        }
        WM_CHAR if kind == Some(Kind::Field) && matches!(wp.0, 13 | 27) => return LRESULT(0),
        WM_KILLFOCUS if kind == Some(Kind::Field) => commit(hwnd),
        // Ctrl+A selects everything, which an edit with several lines does
        // not do itself.
        WM_KEYDOWN if matches!(kind, Some(Kind::Text | Kind::ReadOnly | Kind::Field)) && wp.0 == b'A' as usize && GetKeyState(VK_CONTROL.0 as i32) < 0 => {
            send(hwnd, EM_SETSEL, 0, -1);
            return LRESULT(0);
        }
        WM_CHAR if wp.0 == 1 => return LRESULT(0),
        // A list's column headers in the theme's text colour.
        WM_NOTIFY if kind == Some(Kind::List) => {
            let nm = &*(lp.0 as *const NMHDR);
            if nm.code == NM_CUSTOMDRAW && nm.hwndFrom.0 as isize == send(hwnd, LVM_GETHEADER, 0, 0) {
                let cd = &*(lp.0 as *const NMCUSTOMDRAW);
                match cd.dwDrawStage {
                    CDDS_PREPAINT => return LRESULT(CDRF_NOTIFYITEMDRAW as isize),
                    CDDS_ITEMPREPAINT => {
                        SetTextColor(cd.hdc, theme().text);
                        return LRESULT(CDRF_DODEFAULT as isize);
                    }
                    _ => {}
                }
            }
        }
        // A one-line field passes the wheel to the page it is on.
        WM_MOUSEWHEEL if kind == Some(Kind::Field) || kind == Some(Kind::Combo) && send(hwnd, CB_GETDROPPEDSTATE, 0, 0) == 0 => {
            if let Ok(p) = GetParent(hwnd) {
                return SendMessageW(p, msg, Some(wp), Some(lp));
            }
        }
        WM_NCDESTROY => {
            CTLS.with(|c| c.borrow_mut().remove(&(hwnd.0 as isize)));
            untip(hwnd);
            crate::glyphs::forget(hwnd);
            let _ = RemoveWindowSubclass(hwnd, Some(ctl_proc), 1);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// The colours of a child control (WM_CTLCOLOR*).
fn ctl_color(msg: u32, hdc: HDC, child: HWND) -> Option<LRESULT> {
    let th = theme();
    let kind = kind_of(child);
    unsafe {
        match msg {
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                SetTextColor(hdc, th.text);
                SetBkColor(hdc, th.field);
                Some(LRESULT(brush(th.field).0 as isize))
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let fg = match kind {
                    Some(Kind::Label(t)) => t.color(&th),
                    _ => th.text,
                };
                SetTextColor(hdc, fg);
                SetBkColor(hdc, th.bg);
                SetBkMode(hdc, TRANSPARENT);
                Some(LRESULT(brush(th.bg).0 as isize))
            }
            _ => None,
        }
    }
}

// ---- Tooltips ------------------------------------------------------------------

#[derive(Default)]
struct TipState {
    hwnd: Option<HWND>,
    texts: HashMap<isize, String>,
    /// The control under the pointer and since when.
    over: Option<(isize, std::time::Instant)>,
    shown: Option<isize>,
    last_pt: (i32, i32),
}

/// Show `text` when the pointer rests on `hwnd` (also while it is disabled).
pub fn tip(hwnd: HWND, text: &str) {
    TIP.with(|t| {
        let mut t = t.borrow_mut();
        let key = hwnd.0 as isize;
        if t.texts.get(&key).map(String::as_str) == Some(text) {
            return;
        }
        t.texts.insert(key, text.to_string());
        if t.shown == Some(key) {
            t.shown = None;
        }
    });
}

pub fn untip(hwnd: HWND) {
    TIP.with(|t| {
        let mut t = t.borrow_mut();
        t.texts.remove(&(hwnd.0 as isize));
    });
}

/// The deepest visible window under a screen point, disabled ones included
/// (`WindowFromPoint` skips those).
fn deepest_at(pt: POINT) -> Option<HWND> {
    unsafe {
        let mut h = WindowFromPoint(pt);
        if h.0.is_null() {
            return None;
        }
        loop {
            let mut cp = pt;
            let _ = ScreenToClient(h, &mut cp);
            let c = ChildWindowFromPointEx(h, cp, CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT);
            if c.0.is_null() || c == h {
                return Some(h);
            }
            h = c;
        }
    }
}

/// Called every frame: show the tooltip of what the pointer rests on.
pub fn tips_tick() {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let under = deepest_at(pt);
    // Owner-drawn buttons light up under the pointer.
    crate::glyphs::set_hot(under.filter(|h| kind_of(*h) == Some(Kind::Drawn) && unsafe { IsWindowEnabled(*h).as_bool() }));
    // The control or one of its parents (a combo's inner edit) with a tip.
    let target = under.and_then(|mut h| {
        for _ in 0..3 {
            if TIP.with(|t| t.borrow().texts.contains_key(&(h.0 as isize))) {
                return Some(h);
            }
            h = unsafe { GetParent(h) }.ok()?;
        }
        None
    });
    let buttons_down = unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
        GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0
    };
    TIP.with(|t| {
        let mut t = t.borrow_mut();
        let key = target.map(|h| h.0 as isize);
        let moved = (pt.x, pt.y) != t.last_pt;
        t.last_pt = (pt.x, pt.y);
        if t.over.map(|o| o.0) != key {
            t.over = key.map(|k| (k, std::time::Instant::now()));
            hide_tip(&mut t);
        }
        if buttons_down {
            hide_tip(&mut t);
            t.over = key.map(|k| (k, std::time::Instant::now() + std::time::Duration::from_secs(3600)));
            return;
        }
        let Some((k, since)) = t.over else { return };
        let age = since.elapsed();
        if t.shown == Some(k) {
            if age > std::time::Duration::from_secs(12) {
                hide_tip(&mut t);
            }
            return;
        }
        if age < std::time::Duration::from_millis(550) || moved && age < std::time::Duration::from_millis(700) {
            return;
        }
        let Some(text) = t.texts.get(&k).cloned() else { return };
        show_tip(&mut t, k, &text, pt);
    });
}

fn tip_window(t: &mut TipState) -> HWND {
    if let Some(h) = t.hwnd.filter(|h| is_window(*h)) {
        return h;
    }
    unsafe {
        let h = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TRANSPARENT,
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WINDOW_STYLE(TTS_NOPREFIX | TTS_ALWAYSTIP) | WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst()),
            None,
        )
        .unwrap_or_default();
        let ti = TTTOOLINFOW {
            cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_TRACK | TTF_ABSOLUTE,
            hwnd: h,
            uId: 1,
            lpszText: windows::core::PWSTR(w!("").as_ptr() as *mut u16),
            ..Default::default()
        };
        send(h, TTM_ADDTOOLW, 0, &ti as *const _ as isize);
        send(h, TTM_SETMAXTIPWIDTH, 0, 420);
        t.hwnd = Some(h);
        h
    }
}

fn show_tip(t: &mut TipState, key: isize, text: &str, pt: POINT) {
    let h = tip_window(t);
    let mut w = wide(text);
    let ti = TTTOOLINFOW {
        cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
        uFlags: TTF_TRACK | TTF_ABSOLUTE,
        hwnd: h,
        uId: 1,
        lpszText: windows::core::PWSTR(w.as_mut_ptr()),
        ..Default::default()
    };
    send(h, TTM_UPDATETIPTEXTW, 0, &ti as *const _ as isize);
    let pos = ((pt.x + 4) as u16 as isize) | (((pt.y + 22) as u16 as isize) << 16);
    send(h, TTM_TRACKPOSITION, 0, pos);
    send(h, TTM_TRACKACTIVATE, 1, &ti as *const _ as isize);
    t.shown = Some(key);
}

fn hide_tip(t: &mut TipState) {
    if t.shown.take().is_some() {
        if let Some(h) = t.hwnd {
            let ti = TTTOOLINFOW { cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32, hwnd: h, uId: 1, ..Default::default() };
            send(h, TTM_TRACKACTIVATE, 0, &ti as *const _ as isize);
        }
    }
}

// ---- Panels: windows whose controls talk to the controller -----------------------

/// What a panel does besides routing its controls: all optional.
type SizeFn = Box<dyn Fn(HWND, i32, i32)>;
type PaintFn = Box<dyn Fn(HWND, HDC, RECT)>;
type MsgFn = Box<dyn Fn(HWND, u32, WPARAM, LPARAM) -> Option<LRESULT>>;
type ValFn = Box<dyn Fn(&str, &Val) -> bool>;

#[derive(Default)]
pub struct Handlers {
    /// The client area changed size (pixels).
    pub size: Option<SizeFn>,
    /// The close box, Esc or Alt+F4: tell the controller (the window closes
    /// when the controller's state says so). Without it the window closes.
    pub close: Option<Box<dyn Fn()>>,
    pub paint: Option<PaintFn>,
    /// Any message first; `Some` when it was dealt with.
    pub msg: Option<MsgFn>,
    /// A control reported; `true` when dealt with (else it goes to the
    /// controller by widget id).
    pub val: Option<ValFn>,
    /// The DPI changed (fonts and sizes must be made again).
    pub dpi: Option<Box<dyn Fn(HWND)>>,
    /// The background colour (default: the theme's window colour).
    pub bg: Option<Box<dyn Fn() -> COLORREF>>,
}

const PANEL: PCWSTR = w!("ICONPanel");
const SCROLL: PCWSTR = w!("ICONScroll");

pub fn register_classes() {
    unsafe {
        let procs: [(PCWSTR, WNDPROC); 2] = [(PANEL, Some(panel_proc)), (SCROLL, Some(scroll_proc))];
        for (name, proc) in procs {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: proc,
                hInstance: hinst(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
    }
}

/// A framed top-level window of `w` by `h` device-independent pixels of
/// content, owned by `owner` (it stays above it), centred on it. Shown.
pub fn top_panel(owner: Option<HWND>, title: &str, id: &str, w: i32, h: i32, handlers: Handlers) -> HWND {
    unsafe {
        let dpi = owner.map(dpi).unwrap_or(96);
        let style = WS_OVERLAPPEDWINDOW;
        let mut rc = RECT { left: 0, top: 0, right: sc(dpi, w), bottom: sc(dpi, h) };
        let _ = windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut rc, style, false, WS_EX_CONTROLPARENT, dpi);
        let (ww, wh) = (rc.right - rc.left, rc.bottom - rc.top);
        let (mut x, mut y) = (CW_USEDEFAULT, CW_USEDEFAULT);
        if let Some(o) = owner {
            let mut orc = RECT::default();
            if GetWindowRect(o, &mut orc).is_ok() {
                let mut work = RECT::default();
                let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut work as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
                x = (orc.left + ((orc.right - orc.left) - ww) / 2).clamp(work.left, (work.right - ww).max(work.left));
                y = (orc.top + ((orc.bottom - orc.top) - wh) / 2).clamp(work.top, (work.bottom - wh).max(work.top));
            }
        }
        let t = wide(title);
        let hwnd = CreateWindowExW(WS_EX_CONTROLPARENT, PANEL, pcwstr(&t), style | WS_CLIPCHILDREN, x, y, ww, wh, owner, None, Some(hinst()), None).unwrap_or_default();
        set_handlers(hwnd, handlers);
        if !id.is_empty() {
            set_automation_id(hwnd, id);
            WINDOWS.with(|w| w.borrow_mut().push((id.to_string(), hwnd)));
        }
        style_frame(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);
        hwnd
    }
}

/// A child panel (a page, a strip) of `parent`.
pub fn child_panel(parent: HWND, handlers: Handlers) -> HWND {
    unsafe {
        let hwnd = CreateWindowExW(WS_EX_CONTROLPARENT, PANEL, PCWSTR::null(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 10, 10, Some(parent), None, Some(hinst()), None)
            .unwrap_or_default();
        set_handlers(hwnd, handlers);
        hwnd
    }
}

fn set_handlers(hwnd: HWND, h: Handlers) {
    unsafe {
        let old = set_long(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(h)) as isize);
        if old != 0 {
            drop(Box::from_raw(old as *mut Handlers));
        }
    }
}

fn handlers<'a>(hwnd: HWND) -> Option<&'a Handlers> {
    unsafe {
        let p = get_long(hwnd, GWLP_USERDATA) as *const Handlers;
        p.as_ref()
    }
}

/// What a child control's notification reports, if anything.
fn command_val(child: HWND, code: u32) -> Option<Val> {
    let kind = kind_of(child)?;
    match (kind, code) {
        (Kind::Check, BN_CLICKED) => Some(Val::Bool(send(child, BM_GETCHECK, 0, 0) as u32 == BST_CHECKED.0)),
        (Kind::Button | Kind::DefaultButton | Kind::Drawn, BN_CLICKED) => Some(Val::Click),
        (Kind::Combo, CBN_SELCHANGE) => {
            let i = send(child, CB_GETCURSEL, 0, 0);
            (i >= 0).then_some(Val::Index(i as usize))
        }
        (Kind::ListBox, LBN_SELCHANGE) => {
            let i = send(child, LB_GETCURSEL, 0, 0);
            (i >= 0).then_some(Val::Index(i as usize))
        }
        _ => None,
    }
}

/// A control in `top`'s tree reported: the panel it sits on decides, else
/// the controller hears it by widget id.
fn route(panel: HWND, child: HWND, val: Val) {
    let Some(id) = widget_id(child) else { return };
    let mut p = Some(panel);
    while let Some(h) = p {
        if let Some(f) = handlers(h).and_then(|hs| hs.val.as_ref()) {
            if f(&id, &val) {
                return;
            }
        }
        p = unsafe { GetParent(h) }.ok().filter(|h| !h.0.is_null() && is_panel(*h));
    }
    if !id.is_empty() {
        crate::app::control(&id, val);
    }
}

fn is_panel(hwnd: HWND) -> bool {
    let mut buf = [0u16; 32];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n]) == "ICONPanel"
}

/// The top-level window `hwnd` is in.
pub fn top_of(hwnd: HWND) -> HWND {
    unsafe { GetAncestor(hwnd, GA_ROOT) }
}

unsafe extern "system" fn panel_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(f) = handlers(hwnd).and_then(|h| h.msg.as_ref()) {
        if let Some(r) = f(hwnd, msg, wp, lp) {
            return r;
        }
    }
    match msg {
        WM_COMMAND => {
            let child = HWND(lp.0 as *mut _);
            let code = hiword(wp.0) as u32;
            if !child.0.is_null() {
                if let Some(v) = command_val(child, code) {
                    route(hwnd, child, v);
                }
                return LRESULT(0);
            }
            match loword(wp.0) as i32 {
                // Esc in a dialog-like window: close it.
                2 /* IDCANCEL */ => {
                    let _ = PostMessageW(Some(top_of(hwnd)), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                // Enter: the default button.
                1 /* IDOK */ => {
                    if let Some(b) = default_button(hwnd) {
                        if IsWindowEnabled(b).as_bool() {
                            route(GetParent(b).unwrap_or(hwnd), b, Val::Click);
                        }
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            if let Some(r) = ctl_color(msg, HDC(wp.0 as *mut _), HWND(lp.0 as *mut _)) {
                if msg == WM_CTLCOLORSTATIC || msg == WM_CTLCOLORBTN {
                    let bg = handlers(hwnd).and_then(|h| h.bg.as_ref()).map(|f| f()).unwrap_or(theme().bg);
                    SetBkColor(HDC(wp.0 as *mut _), bg);
                    return LRESULT(brush(bg).0 as isize);
                }
                return r;
            }
        }
        WM_DRAWITEM => {
            let di = &*(lp.0 as *const DRAWITEMSTRUCT);
            if crate::glyphs::draw_item(di) {
                return LRESULT(1);
            }
        }
        WM_ERASEBKGND => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let bg = handlers(hwnd).and_then(|h| h.bg.as_ref()).map(|f| f()).unwrap_or(theme().bg);
            fill(HDC(wp.0 as *mut _), &rc, bg);
            return LRESULT(1);
        }
        WM_PAINT => {
            if let Some(f) = handlers(hwnd).and_then(|h| h.paint.as_ref()) {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                f(hwnd, hdc, rc);
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
        }
        WM_SIZE => {
            if let Some(f) = handlers(hwnd).and_then(|h| h.size.as_ref()) {
                f(hwnd, loword(lp.0 as usize) as i32, hiword(lp.0 as usize) as i32);
            }
            return LRESULT(0);
        }
        WM_GETMINMAXINFO => {
            if GetParent(hwnd).is_err() || get_long(hwnd, GWL_STYLE) as u32 & WS_CHILD.0 == 0 {
                let mm = &mut *(lp.0 as *mut MINMAXINFO);
                mm.ptMinTrackSize = POINT { x: px(hwnd, 420), y: px(hwnd, 260) };
                return LRESULT(0);
            }
        }
        WM_DPICHANGED => {
            let rc = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(hwnd, None, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, SWP_NOZORDER | SWP_NOACTIVATE);
            refont_children(hwnd);
            if let Some(f) = handlers(hwnd).and_then(|h| h.dpi.as_ref()) {
                f(hwnd);
            }
            return LRESULT(0);
        }
        WM_CLOSE => {
            if let Some(f) = handlers(hwnd).and_then(|h| h.close.as_ref()) {
                f();
                return LRESULT(0);
            }
        }
        WM_MOUSEWHEEL => {
            // A page passes the wheel to the scroller it is in.
            if let Ok(p) = GetParent(hwnd) {
                if !p.0.is_null() {
                    return SendMessageW(p, msg, Some(wp), Some(lp));
                }
            }
        }
        WM_SETTINGCHANGE => {
            crate::app::settings_changed();
        }
        WM_NCDESTROY => {
            forget_frame(hwnd);
            let p = set_long(hwnd, GWLP_USERDATA, 0) as *mut Handlers;
            if !p.is_null() {
                drop(Box::from_raw(p));
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// The enabled default push button under `root`, if there is one.
fn default_button(root: HWND) -> Option<HWND> {
    let all: Vec<HWND> = CTLS.with(|c| c.borrow().iter().filter(|(_, c)| c.kind == Kind::DefaultButton).map(|(h, _)| HWND(*h as *mut _)).collect());
    all.into_iter().find(|h| unsafe { IsChild(top_of(root), *h).as_bool() && IsWindowVisible(*h).as_bool() })
}

/// Give every control under `root` the fonts of its new DPI.
pub fn refont_children(root: HWND) {
    let all: Vec<(HWND, Kind)> = CTLS.with(|c| c.borrow().iter().map(|(h, c)| (HWND(*h as *mut _), c.kind)).collect());
    for (h, k) in all {
        if unsafe { IsChild(root, h).as_bool() } {
            let f = match k {
                Kind::Text | Kind::ReadOnly => F::Mono,
                _ => F::Body,
            };
            set_font(h, f);
        }
    }
}

// ---- A scrolling page --------------------------------------------------------------

/// A window with a vertical scroll bar holding one page (a child panel), as
/// tall as its content: forms longer than their window scroll.
pub fn scroller(parent: HWND, page_handlers: Handlers) -> (HWND, HWND) {
    unsafe {
        let s = CreateWindowExW(WS_EX_CONTROLPARENT, SCROLL, PCWSTR::null(), WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_CLIPCHILDREN, 0, 0, 10, 10, Some(parent), None, Some(hinst()), None)
            .unwrap_or_default();
        if theme().dark {
            let _ = SetWindowTheme(s, w!("DarkMode_Explorer"), PCWSTR::null());
        }
        let page = child_panel(s, page_handlers);
        (s, page)
    }
}

/// How tall the page is (pixels); the scroll bar follows.
pub fn set_page_height(scroll: HWND, h: i32) {
    set_long(scroll, GWLP_USERDATA, h as isize);
    relayout_scroll(scroll);
}

fn page_of(scroll: HWND) -> Option<HWND> {
    unsafe { GetWindow(scroll, GW_CHILD).ok() }
}

fn relayout_scroll(scroll: HWND) {
    unsafe {
        let (w, h) = client_size(scroll);
        let content = get_long(scroll, GWLP_USERDATA) as i32;
        let mut si = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, ..Default::default() };
        let _ = GetScrollInfo(scroll, SB_VERT, &mut si);
        let max_pos = (content - h).max(0);
        let pos = si.nPos.clamp(0, max_pos);
        let si = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: content.max(1) - 1,
            nPage: h.max(0) as u32,
            nPos: pos,
            nTrackPos: 0,
        };
        SetScrollInfo(scroll, SB_VERT, &si, true);
        if let Some(p) = page_of(scroll) {
            let _ = SetWindowPos(p, None, 0, -pos, w, content.max(h), SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

pub fn scroll_to(scroll: HWND, pos: i32) {
    unsafe {
        let si = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, nPos: pos, ..Default::default() };
        SetScrollInfo(scroll, SB_VERT, &si, true);
    }
    relayout_scroll(scroll);
}

pub fn scroll_pos(scroll: HWND) -> i32 {
    let mut si = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, ..Default::default() };
    unsafe {
        let _ = GetScrollInfo(scroll, SB_VERT, &mut si);
    }
    si.nPos
}

unsafe extern "system" fn scroll_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => {
            relayout_scroll(hwnd);
            return LRESULT(0);
        }
        WM_VSCROLL => {
            let mut si = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..Default::default() };
            let _ = GetScrollInfo(hwnd, SB_VERT, &mut si);
            let line = px(hwnd, 40);
            let pos = match SCROLLBAR_COMMAND(loword(wp.0) as i32) {
                SB_LINEUP => si.nPos - line,
                SB_LINEDOWN => si.nPos + line,
                SB_PAGEUP => si.nPos - si.nPage as i32,
                SB_PAGEDOWN => si.nPos + si.nPage as i32,
                SB_THUMBTRACK | SB_THUMBPOSITION => si.nTrackPos,
                SB_TOP => 0,
                SB_BOTTOM => si.nMax,
                _ => si.nPos,
            };
            scroll_to(hwnd, pos);
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = hiword(wp.0) as i16 as i32;
            scroll_to(hwnd, scroll_pos(hwnd) - delta * px(hwnd, 48) / 120);
            return LRESULT(0);
        }
        WM_ERASEBKGND => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            fill(HDC(wp.0 as *mut _), &rc, theme().bg);
            return LRESULT(1);
        }
        WM_COMMAND | WM_NOTIFY | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            if let Ok(p) = GetParent(hwnd) {
                return SendMessageW(p, msg, Some(wp), Some(lp));
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

// ---- Laying out a form -------------------------------------------------------------

/// Builds a page of controls top to bottom: each row placed at `y`, which
/// moves down past it. Sizes are device-independent pixels.
pub struct Flow {
    pub page: HWND,
    pub dpi: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
}

impl Flow {
    pub fn new(page: HWND, width_px: i32) -> Self {
        let dpi = dpi(page);
        Self { page, dpi, x: sc(dpi, 20), y: sc(dpi, 16), width: width_px - sc(dpi, 40) }
    }

    pub fn s(&self, dip: i32) -> i32 {
        sc(self.dpi, dip)
    }

    /// A label at (x, y), `w` wide (wrapping), in font `f` and tone `tone`;
    /// returns it and its height.
    #[allow(clippy::too_many_arguments)]
    pub fn label_at(&self, x: i32, y: i32, w: i32, text: &str, f: F, tone: Tone, right: bool) -> (HWND, i32) {
        let h = control(self.page, Kind::Label(tone), text, "");
        set_font(h, f);
        if right {
            let st = get_long(h, GWL_STYLE);
            set_long(h, GWL_STYLE, st | SS_RIGHT.0 as isize);
        }
        let (_, th) = measure(self.dpi, f, text, Some(w));
        place(h, x, y, w, th);
        (h, th)
    }

    /// A full-width label; moves down past it.
    pub fn text(&mut self, text: &str, f: F, tone: Tone) -> HWND {
        let (h, th) = self.label_at(self.x, self.y, self.width, text, f, tone, false);
        self.y += th + self.s(6);
        h
    }

    pub fn gap(&mut self, dip: i32) {
        self.y += self.s(dip);
    }

    /// Selectable fixed-width text (a report), as tall as its lines.
    pub fn report(&mut self, x: i32, text: &str, w: i32) -> HWND {
        let h = control(self.page, Kind::ReadOnly, &to_edit(text), "");
        set_font(h, F::MonoSmall);
        let lines = text.lines().count().max(1) as i32;
        let (_, lh) = measure(self.dpi, F::MonoSmall, "Xg", None);
        let height = lines * lh + self.s(6);
        place(h, x, self.y, w, height);
        self.y += height + self.s(6);
        h
    }
}

/// A push button `w` wide (0: as wide as its title needs).
pub fn button_width(dpi: u32, title: &str) -> i32 {
    measure(dpi, F::Body, title, None).0 + sc(dpi, 24)
}

pub fn control_height(dpi: u32) -> i32 {
    sc(dpi, 26)
}

/// Run messages until `done`, with every other window of ours unable to
/// take input: how an effect's dialog is modal (the frame timer still runs).
pub fn modal_loop(dialog: HWND, done: impl Fn() -> bool) {
    let others: Vec<HWND> = frames().into_iter().filter(|h| *h != dialog && unsafe { IsWindowEnabled(*h).as_bool() }).collect();
    unsafe {
        for h in &others {
            let _ = EnableWindow(*h, false);
        }
        let mut msg = MSG::default();
        while !done() && is_window(dialog) {
            let r = GetMessageW(&mut msg, None, 0, 0);
            if r.0 <= 0 {
                if r.0 == 0 {
                    PostQuitMessage(msg.wParam.0 as i32);
                }
                break;
            }
            if !IsDialogMessageW(dialog, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        for h in &others {
            if is_window(*h) {
                let _ = EnableWindow(*h, true);
            }
        }
    }
}

/// Keep the keyboard on `hwnd` (after rebuilding a page, the control that
/// had it is a new one).
pub fn focus(hwnd: HWND) {
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// The widget id of the control with the keyboard, if it is under `root`.
/// Someone is busy with a control under `root`: a field holds text not yet
/// committed, or a choice's list is open. Building the form again now would
/// commit half a word or close the list under the pointer.
pub fn editing(root: HWND) -> bool {
    let f = unsafe { GetFocus() };
    if f.0.is_null() || !unsafe { IsChild(root, f).as_bool() } {
        return false;
    }
    match kind_of(f) {
        Some(Kind::Field) => CTLS.with(|c| c.borrow().get(&(f.0 as isize)).is_some_and(|c| c.model != get_text(f))),
        Some(Kind::Combo) => send(f, CB_GETDROPPEDSTATE, 0, 0) != 0,
        _ => false,
    }
}

pub fn focused_id(root: HWND) -> Option<String> {
    let f = unsafe { GetFocus() };
    if f.0.is_null() || !unsafe { IsChild(root, f).as_bool() } {
        return None;
    }
    widget_id(f).or_else(|| unsafe { GetParent(f) }.ok().and_then(widget_id)).filter(|i| !i.is_empty())
}

// ---- The menu bar in dark mode ------------------------------------------------------

/// What Windows passes with WM_UAHDRAWMENU (undocumented; every Win32
/// program with a dark menu bar draws it this way).
#[repr(C)]
struct UahMenu {
    hmenu: HMENU,
    hdc: HDC,
    flags: u32,
}

#[repr(C)]
struct UahDrawMenuItem {
    dis: DRAWITEMSTRUCT,
    um: UahMenu,
    position: i32,
    _metrics: [u32; 8],
    _popup: [u32; 5],
}

const WM_UAHDRAWMENU: u32 = 0x0091;
const WM_UAHDRAWMENUITEM: u32 = 0x0092;

/// Draw the main window's menu bar dark while the theme is (the system
/// draws it light whatever the app's mode). `Some` when dealt with.
pub fn menubar_msg(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let th = theme();
    if !th.dark {
        return None;
    }
    unsafe {
        match msg {
            WM_UAHDRAWMENU => {
                let um = &*(lp.0 as *const UahMenu);
                let mut mbi = MENUBARINFO { cbSize: std::mem::size_of::<MENUBARINFO>() as u32, ..Default::default() };
                let _ = GetMenuBarInfo(hwnd, OBJID_MENU, 0, &mut mbi);
                let mut wr = RECT::default();
                let _ = GetWindowRect(hwnd, &mut wr);
                let mut r = mbi.rcBar;
                let _ = OffsetRect(&mut r, -wr.left, -wr.top);
                // One pixel lower: the line under the bar is ours too.
                r.bottom += 1;
                fill(um.hdc, &r, th.bg);
                Some(LRESULT(1))
            }
            WM_UAHDRAWMENUITEM => {
                let it = &*(lp.0 as *const UahDrawMenuItem);
                let mut buf = [0u16; 256];
                let mut mii = MENUITEMINFOW { cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_STRING, dwTypeData: windows::core::PWSTR(buf.as_mut_ptr()), cch: 255, ..Default::default() };
                let _ = GetMenuItemInfoW(it.um.hmenu, it.position as u32, true, &mut mii);
                let text = String::from_utf16_lossy(&buf[..mii.cch as usize]);
                let state = it.dis.itemState.0;
                let back = if state & (ODS_HOTLIGHT.0 | ODS_SELECTED.0) != 0 { th.hover } else { th.bg };
                fill(it.um.hdc, &it.dis.rcItem, back);
                let color = if state & (ODS_INACTIVE.0 | ODS_DISABLED.0 | ODS_GRAYED.0) != 0 { th.dim } else { th.text };
                let hide = if state & ODS_NOACCEL.0 != 0 { DT_HIDEPREFIX } else { DRAW_TEXT_FORMAT(0) };
                let old = SelectObject(it.um.hdc, GetStockObject(DEFAULT_GUI_FONT));
                let mf = menu_font(dpi(hwnd));
                SelectObject(it.um.hdc, mf.into());
                SetTextColor(it.um.hdc, color);
                SetBkMode(it.um.hdc, TRANSPARENT);
                let mut w: Vec<u16> = text.encode_utf16().collect();
                let mut rc = it.dis.rcItem;
                DrawTextW(it.um.hdc, &mut w, &mut rc, DT_CENTER | DT_SINGLELINE | DT_VCENTER | hide);
                SelectObject(it.um.hdc, old);
                Some(LRESULT(1))
            }
            WM_NCPAINT | WM_NCACTIVATE => {
                let r = DefWindowProcW(hwnd, msg, wp, lp);
                // The light line the system draws under the bar.
                let mut cr = RECT::default();
                let _ = GetClientRect(hwnd, &mut cr);
                let mut pts = [POINT { x: cr.left, y: cr.top }, POINT { x: cr.right, y: cr.bottom }];
                MapWindowPoints(Some(hwnd), None, &mut pts);
                let mut wr = RECT::default();
                let _ = GetWindowRect(hwnd, &mut wr);
                let line = RECT { left: pts[0].x - wr.left, top: pts[0].y - wr.top - 1, right: pts[1].x - wr.left, bottom: pts[0].y - wr.top };
                let hdc = GetWindowDC(Some(hwnd));
                fill(hdc, &line, th.bg);
                ReleaseDC(Some(hwnd), hdc);
                Some(r)
            }
            _ => None,
        }
    }
}

/// The menu font at this DPI.
fn menu_font(dpi: u32) -> HFONT {
    thread_local! {
        static MF: RefCell<HashMap<u32, HFONT>> = RefCell::default();
    }
    MF.with(|m| {
        *m.borrow_mut().entry(dpi).or_insert_with(|| unsafe {
            let mut ncm = NONCLIENTMETRICSW { cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
            let _ = windows::Win32::UI::HiDpi::SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, ncm.cbSize, Some(&mut ncm as *mut _ as *mut _), 0, dpi);
            CreateFontIndirectW(&ncm.lfMenuFont)
        })
    })
}

/// GetWindowLongPtrW, also on 32-bit Windows (where it is GetWindowLongW).
pub fn get_long(hwnd: HWND, index: WINDOW_LONG_PTR_INDEX) -> isize {
    #[allow(clippy::unnecessary_cast)]
    unsafe {
        GetWindowLongPtrW(hwnd, index) as isize
    }
}

/// SetWindowLongPtrW, also on 32-bit Windows; returns the old value.
pub fn set_long(hwnd: HWND, index: WINDOW_LONG_PTR_INDEX, value: isize) -> isize {
    #[allow(clippy::unnecessary_cast)]
    unsafe {
        SetWindowLongPtrW(hwnd, index, value as _) as isize
    }
}
