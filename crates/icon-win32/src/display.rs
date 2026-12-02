//! The ICON's screen: the 640x240 frame drawn at 4:3 with nearest-neighbour
//! pixels on black, the reminder pill over it, and where the keyboard and
//! the captured mouse go. Also exclusive mode (the cursor hidden and held,
//! relative motion from Raw Input, Win and Alt+Tab kept from Windows by a
//! low-level keyboard hook) and the full-screen window.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_F4, VK_LWIN, VK_RWIN, VK_TAB, VK_ESCAPE, VK_MENU, VK_CONTROL};
use windows::Win32::UI::Input::{GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_REMOVE, RID_INPUT, RIM_TYPEMOUSE};
use windows::Win32::UI::WindowsAndMessaging::*;

use icon_gui_core::controller::app::{AppAction, AppController, SCREEN_H, SCREEN_W};
use icon_gui_core::controller::{Controller, Effect};

use crate::app;
use crate::win::{self, F};

thread_local! {
    /// The last frame, as BGRA for GDI.
    static FRAME: RefCell<Vec<u8>> = RefCell::new(vec![0; SCREEN_W * SCREEN_H * 4]);
    /// Back buffers by window.
    static BUFFERS: RefCell<HashMap<isize, Back>> = RefCell::default();
    /// The windows that show the screen and take the keyboard.
    static SCREENS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    /// Exclusive mode: the window holding the mouse, and the keyboard hook.
    static CAPTURE: Cell<Option<HWND>> = const { Cell::new(None) };
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    /// The modifier keys the controller was told are down.
    static MODS: Cell<[bool; 6]> = const { Cell::new([false; 6]) };
    /// Modifiers down that the controller has not been told of yet: they
    /// go to the ICON with the next key or button, or as a tap when let go
    /// alone, and never when a menu shortcut takes the key (the Alt of
    /// Alt+Enter: the ICON takes a lone ALT as the start of a sequence).
    static PENDING: Cell<[bool; 6]> = const { Cell::new([false; 6]) };
    /// After a menu shortcut, or when a screen gets the keyboard with
    /// modifiers already down: they stay away from the ICON until all are
    /// released (Ctrl of Ctrl+V must not reach it while the paste types).
    static SWALLOW: Cell<bool> = const { Cell::new(false) };
}

struct Back {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}

pub fn register() {}

/// Mark `hwnd` as a screen (it takes the ICON's keyboard).
pub fn add_screen(hwnd: HWND) {
    SCREENS.with(|s| s.borrow_mut().push(hwnd.0 as isize));
}

pub fn remove_screen(hwnd: HWND) {
    SCREENS.with(|s| s.borrow_mut().retain(|h| *h != hwnd.0 as isize));
    BUFFERS.with(|b| {
        if let Some(bb) = b.borrow_mut().remove(&(hwnd.0 as isize)) {
            free(bb);
        }
    });
}

/// The keyboard message is for a screen (so no dialog navigation).
pub fn owns_keyboard(hwnd: HWND) -> bool {
    SCREENS.with(|s| s.borrow().contains(&(hwnd.0 as isize)))
}

/// A screen has the keyboard.
pub fn screen_focused() -> bool {
    owns_keyboard(unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() })
}

fn free(bb: Back) {
    unsafe {
        SelectObject(bb.dc, bb.old);
        let _ = DeleteObject(bb.bmp.into());
        let _ = DeleteDC(bb.dc);
    }
}

/// Keep the frame to draw (RGBA in, BGRA kept).
pub fn set_frame(rgba: &[u8]) {
    if rgba.len() != SCREEN_W * SCREEN_H * 4 {
        return;
    }
    FRAME.with(|f| {
        let mut f = f.borrow_mut();
        for (d, s) in f.as_chunks_mut::<4>().0.iter_mut().zip(rgba.as_chunks::<4>().0) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = 255;
        }
    });
}

/// The largest 4:3 rectangle in `rc`, centred.
pub fn fit43(rc: RECT) -> RECT {
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    let (fw, fh) = if w * 3 > h * 4 { (h * 4 / 3, h) } else { (w, w * 3 / 4) };
    let x = rc.left + (w - fw) / 2;
    let y = rc.top + (h - fh) / 2;
    RECT { left: x, top: y, right: x + fw, bottom: y + fh }
}

/// Draw `pixels` (BGRA, `w` by `h`) stretched into `dest` with square
/// nearest-neighbour pixels, or smoothed (`smooth`, for printouts).
pub fn blit(hdc: HDC, dest: RECT, pixels: &[u8], w: i32, h: i32, smooth: bool) {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        SetStretchBltMode(hdc, if smooth { HALFTONE } else { COLORONCOLOR });
        if smooth {
            let _ = SetBrushOrgEx(hdc, 0, 0, None);
        }
        StretchDIBits(hdc, dest.left, dest.top, dest.right - dest.left, dest.bottom - dest.top, 0, 0, w, h, Some(pixels.as_ptr() as *const _), &bmi, DIB_RGB_COLORS, SRCCOPY);
    }
}

fn back(hwnd: HWND, w: i32, h: i32) -> Option<(HDC, *mut u32)> {
    BUFFERS.with(|b| {
        let mut b = b.borrow_mut();
        let key = hwnd.0 as isize;
        if b.get(&key).is_some_and(|bb| bb.w != w || bb.h != h) {
            free(b.remove(&key).unwrap());
        }
        if let std::collections::hash_map::Entry::Vacant(e) = b.entry(key) {
            unsafe {
                let screen = GetDC(None);
                let dc = CreateCompatibleDC(Some(screen));
                ReleaseDC(None, screen);
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w.max(1),
                        biHeight: -h.max(1),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits = std::ptr::null_mut();
                let bmp = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
                let old = SelectObject(dc, bmp.into());
                e.insert(Back { dc, bmp, old, bits: bits as *mut u32, w, h });
            }
        }
        b.get(&key).map(|bb| (bb.dc, bb.bits))
    })
}

/// Draw the screen into `hdc` (the whole client area of `hwnd`): the frame
/// at 4:3 on black, and the pill when there is a hint.
pub fn paint(hwnd: HWND, hdc: HDC, hint: Option<&(String, String)>) {
    let (w, h) = win::client_size(hwnd);
    if w <= 0 || h <= 0 {
        return;
    }
    let Some((dc, bits)) = back(hwnd, w, h) else { return };
    let full = RECT { left: 0, top: 0, right: w, bottom: h };
    win::fill(dc, &full, win::rgb(0, 0, 0));
    let dest = fit43(full);
    FRAME.with(|f| blit(dc, dest, &f.borrow(), SCREEN_W as i32, SCREEN_H as i32, false));
    if let Some((title, detail)) = hint {
        unsafe {
            let _ = GdiFlush();
        }
        pill(hwnd, dc, bits, w, h, dest, title, detail);
    }
    unsafe {
        let _ = BitBlt(hdc, 0, 0, w, h, Some(dc), 0, 0, SRCCOPY);
    }
}

/// Draw the screen now (each frame), outside WM_PAINT.
pub fn present(hwnd: HWND, hint: Option<&(String, String)>) {
    unsafe {
        let hdc = GetDC(Some(hwnd));
        paint(hwnd, hdc, hint);
        ReleaseDC(Some(hwnd), hdc);
    }
}

/// The reminder over the screen: a dark rounded box top centre, a bold
/// headline over the way out.
#[allow(clippy::too_many_arguments)]
fn pill(hwnd: HWND, dc: HDC, bits: *mut u32, w: i32, h: i32, over: RECT, title: &str, detail: &str) {
    let dpi = win::dpi(hwnd);
    let s = |d| win::sc(dpi, d);
    let (tw, th) = win::measure(dpi, F::Bold, title, None);
    let (dw, dh) = win::measure(dpi, F::Body, detail, None);
    let pw = tw.max(dw) + s(32);
    let ph = th + dh + s(2) + s(16);
    let x0 = over.left + ((over.right - over.left) - pw) / 2;
    let y0 = over.top + s(14);
    let r = s(10);
    // Darken what is under the box (72% black), with rounded corners.
    for y in y0.max(0)..(y0 + ph).min(h) {
        for x in x0.max(0)..(x0 + pw).min(w) {
            let (dx, dy) = ((x - x0).min(x0 + pw - 1 - x), (y - y0).min(y0 + ph - 1 - y));
            if dx < r && dy < r {
                let (cx, cy) = (r - dx, r - dy);
                if cx * cx + cy * cy > r * r {
                    continue;
                }
            }
            unsafe {
                let p = bits.add((y * w + x) as usize);
                let v = *p;
                let dim = |c: u32| ((c & 0xff) * 28 / 100) & 0xff;
                *p = dim(v) | dim(v >> 8) << 8 | dim(v >> 16) << 16;
            }
        }
    }
    let white = win::rgb(255, 255, 255);
    win::draw_text(dc, dpi, F::Bold, white, title, RECT { left: x0, top: y0 + s(8), right: x0 + pw, bottom: y0 + s(8) + th }, DT_CENTER | DT_SINGLELINE);
    win::draw_text(dc, dpi, F::Body, white, detail, RECT { left: x0, top: y0 + s(8) + th + s(2), right: x0 + pw, bottom: y0 + ph }, DT_CENTER | DT_SINGLELINE);
}

// ---- Input -------------------------------------------------------------------------

/// A screen window's input: keys, the mouse, Raw Input. `Some` when dealt with.
pub fn input(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_GETDLGCODE => Some(LRESULT(DLGC_WANTALLKEYS as isize)),
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            key(msg, wp, lp);
            Some(LRESULT(0))
        }
        // Characters, and the menu Alt and F10 would open: the ICON has them.
        WM_CHAR | WM_SYSCHAR | WM_DEADCHAR | WM_SYSDEADCHAR => Some(LRESULT(0)),
        WM_SYSCOMMAND if (wp.0 & 0xfff0) as u32 == SC_KEYMENU => Some(LRESULT(0)),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
            app::post(|| {
                if app::captured() {
                    app::send_input(AppAction::MouseButton { right: false, down: true });
                } else if app::with(|s| s.app.is_on(s.app.selected())).unwrap_or(false) {
                    app::send(AppAction::Capture);
                }
            });
            Some(LRESULT(0))
        }
        WM_LBUTTONUP => {
            app::post(|| app::send_input(AppAction::MouseButton { right: false, down: false }));
            Some(LRESULT(0))
        }
        WM_RBUTTONDOWN => {
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
            }
            app::post(move || {
                if app::captured() {
                    app::send_input(AppAction::MouseButton { right: true, down: true });
                } else if let Some(model) = app::context_menu(app::ContextMenu::Screen) {
                    crate::menu::popup(&model, pt, hwnd);
                }
            });
            Some(LRESULT(0))
        }
        WM_RBUTTONUP => {
            app::post(|| app::send_input(AppAction::MouseButton { right: true, down: false }));
            Some(LRESULT(0))
        }
        WM_INPUT => {
            if let Some((dx, dy)) = raw_motion(lp) {
                if dx != 0 || dy != 0 {
                    app::post(move || app::send_input(AppAction::MouseMoved { dx: dx as f64, dy: dy as f64 }));
                }
            }
            None
        }
        WM_SETCURSOR if CAPTURE.with(|c| c.get()).is_some() && win::loword(lp.0 as usize) as u32 == HTCLIENT => {
            unsafe {
                SetCursor(None);
            }
            Some(LRESULT(1))
        }
        WM_SETFOCUS => {
            // Modifiers already down when the keyboard arrives (Ctrl+Alt that
            // just left full screen) are not the ICON's.
            let any = crate::keys::MODIFIERS.iter().any(|(_, vk)| unsafe { GetKeyState(*vk as i32) } < 0);
            if any {
                SWALLOW.with(|s| s.set(true));
            }
            None
        }
        WM_KILLFOCUS => {
            MODS.with(|m| m.set([false; 6]));
            PENDING.with(|p| p.set([false; 6]));
            app::post(|| app::send_input(AppAction::FocusLost));
            None
        }
        _ => None,
    }
}

fn key(msg: u32, wp: WPARAM, lp: LPARAM) {
    let l = lp.0 as u32;
    let scan = (l >> 16) & 0xff;
    let extended = l & (1 << 24) != 0;
    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    // Auto-repeat: the ICON's keyboard repeats by itself.
    if down && l & (1 << 30) != 0 {
        return;
    }
    let vk = wp.0 as u16;
    // Alt+F4 still closes the window, unless the ICON has the keyboard.
    if down && vk == VK_F4.0 && msg == WM_SYSKEYDOWN && !app::captured() && !app::full_screen() {
        app::post(app::request_quit);
        return;
    }
    let Some(k) = crate::keys::key(scan, extended, vk) else { return };
    if crate::keys::is_modifier(k) {
        app::post(|| {
            let fx = app::with(|s| sync_modifiers(&mut s.app)).unwrap_or_default();
            app::run_effects(fx);
        });
        return;
    }
    app::post(move || app::send_input(if down { AppAction::KeyDown(k) } else { AppAction::KeyUp(k) }));
}

/// Tell the controller about modifier keys whose real state (`GetKeyState`)
/// differs from what it was told: never counted from messages.
pub fn sync_modifiers(app: &mut AppController) -> Vec<Effect> {
    let mut fx = Vec::new();
    if !screen_focused() {
        return fx;
    }
    let mut told = MODS.with(|m| m.get());
    let mut pending = PENDING.with(|p| p.get());
    let real: Vec<bool> = crate::keys::MODIFIERS.iter().map(|(_, vk)| unsafe { GetKeyState(*vk as i32) } < 0).collect();
    if SWALLOW.with(|s| s.get()) {
        if real.iter().any(|d| *d) {
            return fx;
        }
        SWALLOW.with(|s| s.set(false));
        PENDING.with(|p| p.set([false; 6]));
        pending = [false; 6];
    }
    // Captured, every key is the ICON's at once (no shortcuts to wait for).
    let defer = app.captured().is_none();
    for (i, (k, _)) in crate::keys::MODIFIERS.iter().enumerate() {
        if real[i] && !told[i] && !pending[i] {
            if defer {
                pending[i] = true;
            } else {
                told[i] = true;
                fx.extend(tell(app, AppAction::KeyDown(*k)));
            }
        } else if !real[i] && pending[i] {
            // Pressed and let go alone: a tap.
            pending[i] = false;
            fx.extend(tell(app, AppAction::KeyDown(*k)));
            fx.extend(tell(app, AppAction::KeyUp(*k)));
        } else if !real[i] && told[i] {
            told[i] = false;
            fx.extend(tell(app, AppAction::KeyUp(*k)));
        }
    }
    MODS.with(|m| m.set(told));
    PENDING.with(|p| p.set(pending));
    // Ctrl and Alt together leave full screen: the controller must see them.
    let ctrl = pending[2] || pending[3];
    let alt = pending[4] || pending[5];
    if app.full_screen() && ctrl && alt {
        fx.extend(flush_pending(app));
    }
    fx
}

fn tell(app: &mut AppController, a: AppAction) -> Vec<Effect> {
    if std::env::var_os("ICON_WIN32_KEYLOG").is_some() {
        eprintln!("input: {a:?} (modifier state)");
    }
    app.apply(a)
}

/// A key or button is going to the ICON: the modifiers held for it first.
pub fn flush_pending(app: &mut AppController) -> Vec<Effect> {
    let pending = PENDING.with(|p| p.replace([false; 6]));
    let mut told = MODS.with(|m| m.get());
    let mut fx = Vec::new();
    for (i, (k, _)) in crate::keys::MODIFIERS.iter().enumerate() {
        if pending[i] && !told[i] {
            told[i] = true;
            fx.extend(tell(app, AppAction::KeyDown(*k)));
        }
    }
    MODS.with(|m| m.set(told));
    fx
}

/// A menu shortcut was taken from the screen: let go of every key on the
/// ICON, and keep the modifiers from it until they are all released.
pub fn shortcut_taken(app: &mut AppController) -> Vec<Effect> {
    MODS.with(|m| m.set([false; 6]));
    PENDING.with(|p| p.set([false; 6]));
    SWALLOW.with(|s| s.set(true));
    app.apply(AppAction::FocusLost)
}

fn raw_motion(lp: LPARAM) -> Option<(i32, i32)> {
    CAPTURE.with(|c| c.get())?;
    unsafe {
        let mut size = 0u32;
        let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        GetRawInputData(HRAWINPUT(lp.0 as *mut _), RID_INPUT, None, &mut size, header);
        if size == 0 || size as usize > std::mem::size_of::<RAWINPUT>() * 2 {
            return None;
        }
        let mut buf = vec![0u8; size as usize + 16];
        // Aligned for RAWINPUT.
        let off = buf.as_ptr().align_offset(8);
        let p = buf.as_mut_ptr().add(off);
        if GetRawInputData(HRAWINPUT(lp.0 as *mut _), RID_INPUT, Some(p as *mut _), &mut size, header) == u32::MAX {
            return None;
        }
        let raw = &*(p as *const RAWINPUT);
        if raw.header.dwType != RIM_TYPEMOUSE.0 {
            return None;
        }
        let m = raw.data.mouse;
        // Absolute devices (a tablet, a remote desktop) are not relative motion.
        if m.usFlags.0 & 1 != 0 {
            return None;
        }
        Some((m.lLastX, m.lLastY))
    }
}

/// Take the mouse as the trackball (hide the pointer, hold it on the
/// screen, read relative motion; keep Win and Alt+Tab from Windows), or
/// give it back.
pub fn capture(on: bool) {
    let target = if on { capture_target() } else { None };
    let was = CAPTURE.with(|c| c.replace(target));
    unsafe {
        if let Some(h) = target {
            let rid = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: Default::default(), hwndTarget: h };
            let _ = RegisterRawInputDevices(&[rid], std::mem::size_of::<RAWINPUTDEVICE>() as u32);
            if HOOK.with(|k| k.get()).is_none() {
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard), GetModuleHandleW(None).ok().map(|m| m.into()), 0).ok();
                HOOK.with(|k| k.set(hook));
            }
            let _ = SetFocus(Some(h));
            clip(h);
            SetCursor(None);
        } else {
            if was.is_some() {
                let rid = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_REMOVE, hwndTarget: HWND::default() };
                let _ = RegisterRawInputDevices(&[rid], std::mem::size_of::<RAWINPUTDEVICE>() as u32);
            }
            if let Some(hook) = HOOK.with(|k| k.take()) {
                let _ = UnhookWindowsHookEx(hook);
            }
            let _ = ClipCursor(None);
            SetCursor(LoadCursorW(None, IDC_ARROW).ok());
        }
    }
}

/// The window the captured mouse belongs to: full screen's, else the main
/// window's screen.
fn capture_target() -> Option<HWND> {
    let screens: Vec<HWND> = SCREENS.with(|s| s.borrow().iter().map(|h| HWND(*h as *mut _)).collect());
    // The last made is full screen's when it is up.
    screens.into_iter().rev().find(|h| unsafe { IsWindowVisible(*h).as_bool() })
}

fn clip(h: HWND) {
    unsafe {
        let (w, hh) = win::client_size(h);
        let r = fit43(RECT { left: 0, top: 0, right: w, bottom: hh });
        let mut a = POINT { x: r.left, y: r.top };
        let mut b = POINT { x: r.right, y: r.bottom };
        let _ = ClientToScreen(h, &mut a);
        let _ = ClientToScreen(h, &mut b);
        let _ = ClipCursor(Some(&RECT { left: a.x, top: a.y, right: b.x, bottom: b.y }));
    }
}

/// Each frame while captured: keep the cursor held (Windows lets go of the
/// clip when windows are activated), or let go when the app is not in front.
pub fn keep_clip() {
    let Some(h) = CAPTURE.with(|c| c.get()) else { return };
    unsafe {
        if win::top_of(GetForegroundWindow()) == win::top_of(h) {
            clip(h);
        }
    }
}

/// Win, Alt+Tab, Alt+Esc and Ctrl+Esc go to the ICON while it has the
/// keyboard and mouse, not to Windows. Only while captured and in front.
unsafe extern "system" fn ll_keyboard(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        if let Some(h) = CAPTURE.with(|c| c.get()) {
            let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
            let ours = win::top_of(GetForegroundWindow()) == win::top_of(h);
            let vk = k.vkCode as u16;
            let alt = k.flags.0 & LLKHF_ALTDOWN.0 != 0 || GetKeyState(VK_MENU.0 as i32) < 0;
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let take = vk == VK_LWIN.0 || vk == VK_RWIN.0 || (vk == VK_TAB.0 && alt) || (vk == VK_ESCAPE.0 && (alt || ctrl));
            if ours && take {
                let up = k.flags.0 & LLKHF_UP.0 != 0;
                let extended = k.flags.0 & LLKHF_EXTENDED.0 != 0;
                if let Some(key) = crate::keys::key(k.scanCode, extended, vk) {
                    app::post(move || app::send_input(if up { AppAction::KeyUp(key) } else { AppAction::KeyDown(key) }));
                }
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

// ---- Full screen ---------------------------------------------------------------------

/// The selected machine's screen over the whole monitor, on black, at 4:3,
/// with the reminder pill.
pub struct FullScreen {
    pub hwnd: HWND,
}

impl FullScreen {
    pub fn new(main: HWND) -> Self {
        unsafe {
            let mon = MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut mi);
            let r = mi.rcMonitor;
            let handlers = win::Handlers {
                msg: Some(Box::new(|hwnd, msg, wp, lp| {
                    if let Some(r) = input(hwnd, msg, wp, lp) {
                        return Some(r);
                    }
                    match msg {
                        WM_PAINT => {
                            let mut ps = PAINTSTRUCT::default();
                            let hdc = BeginPaint(hwnd, &mut ps);
                            let hint = app::with(|s| s.app.capture_hint()).flatten();
                            paint(hwnd, hdc, hint.as_ref());
                            let _ = EndPaint(hwnd, &ps);
                            Some(LRESULT(0))
                        }
                        WM_ERASEBKGND => Some(LRESULT(1)),
                        WM_CLOSE => {
                            app::post(|| app::send(AppAction::SetFullScreen(false)));
                            Some(LRESULT(0))
                        }
                        WM_ACTIVATEAPP if wp.0 == 0 => {
                            app::post(lost_app);
                            None
                        }
                        _ => None,
                    }
                })),
                ..Default::default()
            };
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST,
                windows::core::w!("ICONPanel"),
                windows::core::w!("ICON Emulator — Full Screen"),
                WS_POPUP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                Some(main),
                None,
                Some(win::hinst()),
                None,
            )
            .unwrap_or_default();
            let p = Box::into_raw(Box::new(handlers));
            win::set_long(hwnd, GWLP_USERDATA, p as isize);
            win::set_automation_id(hwnd, icon_gui_core::controller::ids::DISPLAY);
            win::register_window("fullscreen.window", hwnd);
            win::style_frame(hwnd);
            add_screen(hwnd);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
            // Exclusive mode moves to this window.
            if CAPTURE.with(|c| c.get()).is_some() {
                capture(true);
            }
            Self { hwnd }
        }
    }

    pub fn draw(&mut self, app: &AppController) {
        let hint = app.capture_hint();
        present(self.hwnd, hint.as_ref());
    }

    pub fn close(self) {
        remove_screen(self.hwnd);
        let captured = CAPTURE.with(|c| c.get()).is_some();
        win::destroy(self.hwnd);
        if captured {
            capture(true);
        }
    }
}

/// The app is no longer in front: let go of every key (and of the mouse).
pub fn lost_app() {
    MODS.with(|m| m.set([false; 6]));
    PENDING.with(|p| p.set([false; 6]));
    app::send_input(AppAction::FocusLost);
    if app::captured() {
        app::send(AppAction::Release);
    }
}
