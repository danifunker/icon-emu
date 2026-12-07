//! Icon meanings (from the controller) to glyphs of Windows' icon font
//! (Segoe Fluent Icons on Windows 11, Segoe MDL2 Assets on Windows 10, which
//! share these code points): the only place the Windows app picks glyphs.
//! Also the owner-drawn buttons that show them (toolbar items, status-bar
//! lights, the Properties and NVRAM tabs).

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED, ODT_BUTTON};

use icon_gui_core::controller::chrome::Icon;

use crate::win::{self, F};

/// The icon font this system has.
pub fn face() -> &'static str {
    thread_local! {
        static FACE: &'static str = pick_face();
    }
    FACE.with(|f| *f)
}

fn pick_face() -> &'static str {
    for name in ["Segoe Fluent Icons", "Segoe MDL2 Assets"] {
        if font_exists(name) {
            return name;
        }
    }
    // Neither (Windows Server Core): glyphs fall back to letters.
    "Segoe UI Symbol"
}

fn font_exists(name: &str) -> bool {
    unsafe extern "system" fn found(_lf: *const LOGFONTW, _tm: *const TEXTMETRICW, _t: u32, lp: LPARAM) -> i32 {
        *(lp.0 as *mut bool) = true;
        0
    }
    let mut lf = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
    for (i, c) in name.encode_utf16().take(31).enumerate() {
        lf.lfFaceName[i] = c;
    }
    let mut yes = false;
    unsafe {
        let hdc = GetDC(None);
        EnumFontFamiliesExW(hdc, &lf, Some(found), LPARAM(&mut yes as *mut bool as isize), 0);
        ReleaseDC(None, hdc);
    }
    yes
}

/// Whether the icon font is a real icon font (else draw letters).
fn have_icons() -> bool {
    face() != "Segoe UI Symbol"
}

/// Copy Screenshot: a clipboard, on which `draw_glyph` puts a camera, as
/// MiSTerKVMS has it.
const CLIPBOARD: char = '\u{E77F}';
const CAMERA: char = '\u{E722}';

/// The glyph for `icon`.
pub fn glyph(icon: Icon) -> char {
    let c = match icon {
        Icon::Power => '\u{E7E8}',
        Icon::Capture => '\u{E962}',
        Icon::FullScreen => '\u{E740}',
        Icon::Keys => '\u{E765}',
        Icon::Diskette => '\u{E74E}',
        Icon::HardDisk => '\u{EDA2}',
        Icon::Files => '\u{E8B7}',
        Icon::Printer => '\u{E749}',
        Icon::Nvram => '\u{E964}',
        Icon::Network => '\u{E8CE}',
        Icon::Trouble => '\u{E7BA}',
        Icon::Fileserver => '\u{E968}',
        Icon::Workstation => '\u{E7F4}',
        Icon::Add => '\u{E710}',
        Icon::Remove => '\u{E738}',
        Icon::Rom => '\u{E950}',
        Icon::Monitor => '\u{EC4E}',
        Icon::Properties => '\u{E713}',
        Icon::CopyScreenshot => CLIPBOARD,
        Icon::SaveScreenshot => '\u{E896}',
        Icon::Record => '\u{E7C8}',
        Icon::Stop => '\u{E71A}',
    };
    if have_icons() {
        c
    } else {
        letter(icon)
    }
}

/// Without an icon font: a letter for each meaning.
fn letter(icon: Icon) -> char {
    match icon {
        Icon::Power => 'P',
        Icon::Capture => 'C',
        Icon::FullScreen => 'F',
        Icon::Keys => 'K',
        Icon::Diskette => 'D',
        Icon::HardDisk => 'H',
        Icon::Files => 'f',
        Icon::Printer => 'p',
        Icon::Nvram => 'N',
        Icon::Network => 'n',
        Icon::Trouble => '!',
        Icon::Fileserver => 'S',
        Icon::Workstation => 'W',
        Icon::Add => '+',
        Icon::Remove => '-',
        Icon::Rom => 'R',
        Icon::Monitor => 'M',
        Icon::Properties => 'i',
        Icon::CopyScreenshot => 'c',
        Icon::SaveScreenshot => 's',
        Icon::Record => 'r',
        Icon::Stop => 'x',
    }
}

/// Glyphs that are not icon meanings: the sidebar toggle, chevrons.
pub mod extra {
    pub const SIDEBAR: char = '\u{E700}';
    pub const CHEVRON_DOWN: char = '\u{E70D}';
    pub const CHEVRON_RIGHT: char = '\u{E76C}';
    pub const CHEVRON_SMALL_DOWN: char = '\u{E96E}';
    pub const DOT: char = '\u{E91F}';
}

/// What an owner-drawn button shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    /// A glyph, or text (a tab).
    pub glyph: Option<char>,
    pub text: String,
    pub tint: Tint,
    /// A drop-down: a small chevron beside the glyph.
    pub menu: bool,
    /// Drawn pressed (a selected tab, a checked toggle).
    pub on: bool,
    /// Glyph size in device-independent pixels.
    pub size: i32,
    /// The background it sits on.
    pub bg: Bg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Normal,
    Dim,
    Faint,
    Good,
    Bad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bg {
    Window,
    Side,
}

thread_local! {
    static DRAWN: RefCell<HashMap<isize, Drawn>> = RefCell::default();
    static HOT: RefCell<Option<isize>> = const { RefCell::new(None) };
}

/// Make or change what an owner-drawn button shows.
pub fn set(hwnd: HWND, d: Drawn) {
    let changed = DRAWN.with(|m| {
        let mut m = m.borrow_mut();
        let k = hwnd.0 as isize;
        if m.get(&k) == Some(&d) {
            return false;
        }
        m.insert(k, d);
        true
    });
    if changed {
        win::invalidate(hwnd);
    }
}

pub fn forget(hwnd: HWND) {
    DRAWN.with(|m| m.borrow_mut().remove(&(hwnd.0 as isize)));
}

/// The owner-drawn button under the pointer (drawn highlighted).
pub fn set_hot(hwnd: Option<HWND>) {
    let k = hwnd.map(|h| h.0 as isize);
    let old = HOT.with(|h| h.replace(k));
    if old != k {
        for x in [old, k].into_iter().flatten() {
            if DRAWN.with(|m| m.borrow().contains_key(&x)) {
                win::invalidate(HWND(x as *mut _));
            }
        }
    }
}

pub fn tint_color(t: Tint, th: &win::Theme) -> COLORREF {
    match t {
        Tint::Normal => th.text,
        Tint::Dim => th.dim,
        Tint::Faint => th.faint,
        Tint::Good => th.good,
        Tint::Bad => th.bad,
    }
}

/// Draw a glyph centred in `rc`.
pub fn draw_glyph(hdc: HDC, dpi: u32, g: char, size: i32, c: COLORREF, rc: RECT) {
    let mut buf = [0u16; 2];
    let s = g.encode_utf16(&mut buf);
    let f = if have_icons() || !g.is_ascii() { F::Glyph(size) } else { F::Bold };
    win::draw_text(hdc, dpi, f, c, &String::from_utf16_lossy(s), rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    if g == CLIPBOARD {
        let down = win::sc(dpi, size) / 8;
        draw_glyph(hdc, dpi, CAMERA, size / 2, c, RECT { top: rc.top + down, bottom: rc.bottom + down, ..rc });
    }
}

/// WM_DRAWITEM for our owner-drawn buttons; `false` when not ours.
pub fn draw_item(di: &DRAWITEMSTRUCT) -> bool {
    if di.CtlType != ODT_BUTTON {
        return false;
    }
    let Some(d) = DRAWN.with(|m| m.borrow().get(&(di.hwndItem.0 as isize)).cloned()) else { return false };
    let th = win::theme();
    let dpi = win::dpi(di.hwndItem);
    let hdc = di.hDC;
    let rc = di.rcItem;
    let pressed = di.itemState.0 & ODS_SELECTED.0 != 0;
    let disabled = di.itemState.0 & ODS_DISABLED.0 != 0;
    let hot = HOT.with(|h| *h.borrow() == Some(di.hwndItem.0 as isize));
    let base = match d.bg {
        Bg::Window => th.bg,
        Bg::Side => th.side,
    };
    let back = if pressed || d.on {
        th.select
    } else if hot && !disabled {
        th.hover
    } else {
        base
    };
    win::fill(hdc, &rc, base);
    unsafe {
        let r = win::sc(dpi, 5);
        let pen = CreatePen(PS_NULL, 0, COLORREF(0));
        let old_pen = SelectObject(hdc, pen.into());
        let old_brush = SelectObject(hdc, win::brush(back).into());
        let _ = RoundRect(hdc, rc.left + 1, rc.top + 1, rc.right, rc.bottom, r * 2, r * 2);
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        let _ = DeleteObject(pen.into());
    }
    let color = if disabled { th.faint } else { tint_color(d.tint, &th) };
    let mut area = rc;
    if d.menu {
        let w = win::sc(dpi, 12);
        let arrow = RECT { left: rc.right - w - win::sc(dpi, 3), top: rc.top, right: rc.right - win::sc(dpi, 3), bottom: rc.bottom };
        draw_glyph(hdc, dpi, extra::CHEVRON_SMALL_DOWN, 8, color, arrow);
        area.right -= w;
    }
    match d.glyph {
        Some(g) if d.text.is_empty() => draw_glyph(hdc, dpi, g, d.size, color, area),
        Some(g) => {
            let gw = win::sc(dpi, d.size + 8);
            let (tw, _) = win::measure(dpi, F::Body, &d.text, None);
            let left = area.left + ((area.right - area.left) - gw - tw) / 2;
            draw_glyph(hdc, dpi, g, d.size, color, RECT { left, top: area.top, right: left + gw, bottom: area.bottom });
            win::draw_text(hdc, dpi, F::Body, color, &d.text, RECT { left: left + gw, top: area.top, right: area.right, bottom: area.bottom }, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        }
        None => {
            let f = if d.on { F::Bold } else { F::Body };
            win::draw_text(hdc, dpi, f, color, &d.text, area, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
    }
    if di.itemState.0 & ODS_FOCUS.0 != 0 && keyboard_cues() {
        let mut f = rc;
        f.left += 2;
        f.top += 2;
        f.right -= 2;
        f.bottom -= 2;
        unsafe {
            let _ = DrawFocusRect(hdc, &f);
        }
    }
    true
}

fn keyboard_cues() -> bool {
    // Focus rectangles only after the keyboard was used (as Windows does).
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETKEYBOARDCUES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
    let mut on = windows::core::BOOL(0);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETKEYBOARDCUES, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    on.as_bool()
}
