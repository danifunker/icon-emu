//! Carrying out the controller's effects: file dialogs, task dialogs, the
//! one-line prompt, capture and quitting. Runs with no borrow of the shell
//! held, so a dialog's message loop ticks the machines underneath.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_FILEMUSTEXIST, SIGDN_FILESYSPATH};
use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

use icon_gui_core::controller::app::AppAction;
use icon_gui_core::model::media::Screenshot;
use icon_gui_core::controller::{Answer, ConfirmSpec, Effect, PickSpec, Severity, TextSpec};

use crate::app;
use crate::win::{self, wide, Kind, Tone, Val, F};

/// Carry out one effect; the action that answers it, if any.
pub fn run(effect: Effect) -> Option<AppAction> {
    // A test script answers a question itself (`answer:`).
    if let Some(a) = app::scripted_answer(&effect) {
        return Some(AppAction::Answer(a));
    }
    match effect {
        Effect::PickFile(spec) => {
            let paths = modal(|owner| pick(owner, &spec));
            Some(AppAction::Answer(Answer::Picked { purpose: spec.purpose, paths }))
        }
        Effect::Confirm(spec) => {
            let yes = modal(|owner| confirm(owner, &spec));
            Some(AppAction::Answer(Answer::Confirmed { purpose: spec.purpose, yes }))
        }
        Effect::AskText(spec) => {
            let text = modal(|owner| ask(owner, &spec));
            Some(AppAction::Answer(Answer::Text { purpose: spec.purpose, text }))
        }
        Effect::Toast(text) => {
            app::toast(&text);
            None
        }
        Effect::Alert { severity, title, message } => {
            modal(|owner| alert(owner, severity, &title, &message));
            None
        }
        Effect::CaptureMouse(on) => {
            crate::display::capture(on);
            app::with(|s| s.main.refresh(&s.app));
            None
        }
        Effect::Reveal(path) => {
            if let Err(e) = icon_gui_core::model::paths::reveal(&path) {
                app::toast(&format!("Can't show {}: {e}", path.display()));
            }
            None
        }
        Effect::CopyImage(shot) => {
            app::toast(if copy_image(&shot) { "Screenshot copied" } else { "The screenshot could not be copied" });
            None
        }
        Effect::Quit => {
            app::allow_quit();
            app::quit_now();
            None
        }
    }
}

/// Run a modal dialog over the window in front (one of ours), with the
/// shell's queue waiting meanwhile.
fn modal<R>(f: impl FnOnce(HWND) -> R) -> R {
    let active = unsafe { GetActiveWindow() };
    let owner = if !active.0.is_null() && win::frames().contains(&active) && !crate::display::owns_keyboard(active) {
        active
    } else {
        app::main_hwnd().unwrap_or_default()
    };
    // A dialog cannot be used while the ICON has the mouse.
    if app::captured() {
        app::post(|| app::send(AppAction::Release));
        crate::display::capture(false);
    }
    app::modal(true);
    let r = f(owner);
    app::modal(false);
    r
}

fn pick(owner: HWND, spec: &PickSpec) -> Vec<PathBuf> {
    let result = unsafe { pick_inner(owner, spec) };
    result.unwrap_or_default()
}

unsafe fn pick_inner(owner: HWND, spec: &PickSpec) -> windows::core::Result<Vec<PathBuf>> {
    // Filters: each named kind, then any file (disk images have no fixed
    // extension, so any file may be one).
    let mut names: Vec<Vec<u16>> = Vec::new();
    let mut specs: Vec<Vec<u16>> = Vec::new();
    for (name, exts) in &spec.filters {
        let pattern = exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
        names.push(wide(&format!("{name} ({pattern})")));
        specs.push(wide(&pattern));
    }
    names.push(wide("All files (*.*)"));
    specs.push(wide("*.*"));
    let filters: Vec<COMDLG_FILTERSPEC> = names.iter().zip(&specs).map(|(n, s)| COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }).collect();
    let title = wide(&spec.title);
    let to_path = |item: windows::Win32::UI::Shell::IShellItem| -> Option<PathBuf> {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    };
    if spec.save {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        let fd: IFileDialog = d.cast()?;
        fd.SetTitle(PCWSTR(title.as_ptr()))?;
        fd.SetOptions(fd.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST)?;
        fd.SetFileTypes(&filters)?;
        if !spec.file_name.is_empty() {
            let n = wide(&spec.file_name);
            fd.SetFileName(PCWSTR(n.as_ptr()))?;
        }
        if fd.Show(Some(owner)).is_err() {
            return Ok(Vec::new());
        }
        Ok(fd.GetResult().ok().and_then(to_path).into_iter().collect())
    } else {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetTitle(PCWSTR(title.as_ptr()))?;
        let mut opts = d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST;
        if spec.multiple {
            opts |= FOS_ALLOWMULTISELECT;
        }
        d.SetOptions(opts)?;
        d.SetFileTypes(&filters)?;
        if d.Show(Some(owner)).is_err() {
            return Ok(Vec::new());
        }
        let items = d.GetResults()?;
        let mut out = Vec::new();
        for i in 0..items.GetCount()? {
            if let Some(p) = items.GetItemAt(i).ok().and_then(to_path) {
                out.push(p);
            }
        }
        Ok(out)
    }
}

const YES: i32 = 100;

fn confirm(owner: HWND, spec: &ConfirmSpec) -> bool {
    let yes = wide(&spec.yes);
    let title = wide(&spec.title);
    let message = wide(&spec.message);
    let buttons = [TASKDIALOG_BUTTON { nButtonID: YES, pszButtonText: PCWSTR(yes.as_ptr()) }];
    let cfg = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: owner,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
        dwCommonButtons: TDCBF_CANCEL_BUTTON,
        pszWindowTitle: w!("ICON Emulator"),
        Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: if spec.destructive { TD_WARNING_ICON } else { TD_INFORMATION_ICON } },
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(message.as_ptr()),
        cButtons: 1,
        pButtons: buttons.as_ptr(),
        // A destructive yes is never the default: Enter cancels.
        nDefaultButton: if spec.destructive { 2 /* IDCANCEL */ } else { YES },
        ..Default::default()
    };
    let mut pressed = 0i32;
    unsafe {
        let _ = TaskDialogIndirect(&cfg, Some(&mut pressed), None, None);
    }
    pressed == YES
}

fn alert(owner: HWND, severity: Severity, title: &str, message: &str) {
    let title = wide(title);
    let message = wide(message);
    let cfg = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: owner,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
        dwCommonButtons: TDCBF_OK_BUTTON,
        pszWindowTitle: w!("ICON Emulator"),
        Anonymous1: TASKDIALOGCONFIG_0 {
            pszMainIcon: match severity {
                Severity::Info => TD_INFORMATION_ICON,
                Severity::Warning => TD_WARNING_ICON,
                Severity::Error => TD_ERROR_ICON,
            },
        },
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(message.as_ptr()),
        ..Default::default()
    };
    unsafe {
        let _ = TaskDialogIndirect(&cfg, None, None, None);
    }
}

/// Help > About: the shared text, with the project's address as a link that
/// opens in the browser.
pub fn about() {
    use icon_gui_core::controller::chrome::{about_text, PROJECT_URL};
    let text = about_text(env!("APP_VERSION")).replace(PROJECT_URL, &format!("<a href=\"{PROJECT_URL}\">{PROJECT_URL}</a>"));
    modal(|owner| {
        let message = wide(&text);
        let cfg = TASKDIALOGCONFIG {
            cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
            hwndParent: owner,
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW | TDF_ENABLE_HYPERLINKS,
            dwCommonButtons: TDCBF_OK_BUTTON,
            pszWindowTitle: w!("ICON Emulator"),
            Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: TD_INFORMATION_ICON },
            pszMainInstruction: w!("ICON Emulator"),
            pszContent: PCWSTR(message.as_ptr()),
            pfCallback: Some(about_link),
            ..Default::default()
        };
        unsafe {
            let _ = TaskDialogIndirect(&cfg, None, None, None);
        }
    });
}

/// The About box's link was clicked: open it in the default browser.
unsafe extern "system" fn about_link(_hwnd: HWND, msg: u32, _wparam: WPARAM, lparam: LPARAM, _data: isize) -> windows::core::HRESULT {
    if msg == TDN_HYPERLINK_CLICKED.0 as u32 {
        let href = PCWSTR(lparam.0 as *const u16);
        unsafe {
            windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), href, None, None, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
        }
    }
    windows::core::HRESULT(0)
}

/// A one-line prompt: the message, a field, and OK / Cancel.
fn ask(owner: HWND, spec: &TextSpec) -> Option<String> {
    let result: Rc<RefCell<Option<Option<String>>>> = Rc::default();
    let field: Rc<RefCell<HWND>> = Rc::default();
    let (r1, r2, f1) = (result.clone(), result.clone(), field.clone());
    let handlers = win::Handlers {
        val: Some(Box::new(move |id, v| {
            if *v != Val::Click {
                return false;
            }
            match id {
                "ask.ok" => *r1.borrow_mut() = Some(Some(win::get_text(*f1.borrow()))),
                "ask.cancel" => *r1.borrow_mut() = Some(None),
                _ => return false,
            }
            true
        })),
        close: Some(Box::new(move || *r2.borrow_mut() = Some(None))),
        ..Default::default()
    };
    let dlg = win::top_panel(Some(owner), &spec.title, "ask.window", 420, 150, handlers);
    win::enter_submits(dlg);
    let d = win::dpi(dlg);
    let s = |v| win::sc(d, v);
    let (cw, _) = win::client_size(dlg);
    let (_, mh) = win::measure(d, F::Body, &spec.message, Some(cw - s(32)));
    let label = win::control(dlg, Kind::Label(Tone::Text), &spec.message, "");
    win::place(label, s(16), s(14), cw - s(32), mh);
    let edit = win::control(dlg, Kind::Field, &spec.initial, "ask.text");
    let y = s(14) + mh + s(10);
    win::place(edit, s(16), y, cw - s(32), win::control_height(d));
    *field.borrow_mut() = edit;
    let ok = win::control(dlg, Kind::DefaultButton, &spec.ok, "ask.ok");
    let cancel = win::control(dlg, Kind::Button, "Cancel", "ask.cancel");
    let by = y + win::control_height(d) + s(16);
    let bw = s(88);
    win::place(cancel, cw - s(16) - bw, by, bw, s(28));
    win::place(ok, cw - s(16) - bw * 2 - s(8), by, bw, s(28));
    // Fit the window to what it holds.
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let mut wr = windows::Win32::Foundation::RECT::default();
        let _ = GetWindowRect(dlg, &mut wr);
        let (_, ch) = win::client_size(dlg);
        let want = by + s(28) + s(16);
        let _ = SetWindowPos(dlg, None, 0, 0, wr.right - wr.left, wr.bottom - wr.top + (want - ch), SWP_NOMOVE | SWP_NOZORDER);
        // A prompt is not resizable.
        let st = win::get_long(dlg, GWL_STYLE);
        win::set_long(dlg, GWL_STYLE, st & !((WS_THICKFRAME | WS_MAXIMIZEBOX | WS_MINIMIZEBOX).0 as isize));
    }
    win::focus(edit);
    win::send(edit, 0x00B1 /* EM_SETSEL */, 0, -1);
    win::modal_loop(dlg, || result.borrow().is_some());
    if win::is_window(dlg) {
        win::destroy(dlg);
    }
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(owner);
    }
    let r = result.borrow_mut().take().flatten();
    r
}

/// Put a screenshot on the clipboard: a bitmap, which every program takes,
/// and the PNG, which those that know it prefer.
fn copy_image(shot: &Screenshot) -> bool {
    // A device-independent bitmap: a BITMAPINFOHEADER, then BGR rows from the
    // bottom up, each padded to four bytes.
    let stride = (shot.width * 3).next_multiple_of(4);
    let mut dib = Vec::with_capacity(40 + stride * shot.height);
    for v in [40u32, shot.width as u32, shot.height as u32, 1 | 24 << 16, 0, (stride * shot.height) as u32, 0, 0, 0, 0] {
        dib.extend_from_slice(&v.to_le_bytes());
    }
    for row in shot.rgb.chunks_exact(shot.width * 3).rev() {
        dib.extend(row.chunks_exact(3).flat_map(|p| [p[2], p[1], p[0]]));
        dib.resize(dib.len().next_multiple_of(4), 0);
    }
    // SAFETY: each block is filled while locked; the clipboard owns it after
    // SetClipboardData takes it.
    unsafe {
        let put = |format: u32, data: &[u8]| -> bool {
            let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, data.len()) else { return false };
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(h);
            SetClipboardData(format, Some(windows::Win32::Foundation::HANDLE(h.0))).is_ok()
        };
        if OpenClipboard(app::main_hwnd()).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = put(8 /* CF_DIB */, &dib);
        put(RegisterClipboardFormatW(w!("PNG")), &shot.png);
        let _ = CloseClipboard();
        ok
    }
}

/// The clipboard's text, if it holds some.
pub fn clipboard_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let text = (|| {
            let h = GetClipboardData(13 /* CF_UNICODETEXT */).ok()?;
            let g = windows::Win32::Foundation::HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s.replace("\r\n", "\n"))
        })();
        let _ = CloseClipboard();
        text
    }
}

#[allow(dead_code)]
fn close(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}
