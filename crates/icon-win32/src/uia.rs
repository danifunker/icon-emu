//! Widget ids as UI Automation ids. Each window or control that has a
//! widget id answers WM_GETOBJECT with a small server-side provider whose
//! AutomationId is that id; UI Automation merges it with what the system
//! knows of the window (its name, type, state), so scripts and accessibility
//! tools find every control by the same id on every platform (AppKit's
//! accessibility identifier).

use std::cell::RefCell;
use std::collections::HashMap;

use windows::core::{implement, Error, Result, BSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{WM_GETOBJECT, WM_NCDESTROY};

thread_local! {
    static IDS: RefCell<HashMap<isize, String>> = RefCell::default();
    static PROVIDERS: RefCell<HashMap<isize, IRawElementProviderSimple>> = RefCell::default();
}

/// COM objects must be `Send + Sync` and `HWND` is neither: the window is
/// kept as its handle's value (UI Automation calls in on the window's
/// thread: `ProviderOptions_UseComThreading`).
#[implement(IRawElementProviderSimple)]
struct IdProvider {
    hwnd: isize,
    id: String,
}

impl IRawElementProviderSimple_Impl for IdProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<windows::core::IUnknown> {
        // None: the system's own providers supply the patterns.
        Err(Error::empty())
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        if property == UIA_AutomationIdPropertyId {
            return Ok(VARIANT::from(BSTR::from(self.id.as_str())));
        }
        Ok(VARIANT::default())
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(HWND(self.hwnd as *mut _)) }
    }
}

/// Give `hwnd` this widget id as its UI Automation id.
pub fn set(hwnd: HWND, id: &str) {
    let new = IDS.with(|ids| ids.borrow_mut().insert(hwnd.0 as isize, id.to_string()).is_none());
    PROVIDERS.with(|p| p.borrow_mut().remove(&(hwnd.0 as isize)));
    if new {
        unsafe {
            let _ = SetWindowSubclass(hwnd, Some(proc_), 77, 0);
        }
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    match msg {
        WM_GETOBJECT if lp.0 as i32 == UiaRootObjectId => {
            let key = hwnd.0 as isize;
            let provider = PROVIDERS.with(|p| p.borrow().get(&key).cloned()).or_else(|| {
                let id = IDS.with(|ids| ids.borrow().get(&key).cloned())?;
                let p: IRawElementProviderSimple = IdProvider { hwnd: hwnd.0 as isize, id }.into();
                PROVIDERS.with(|m| m.borrow_mut().insert(key, p.clone()));
                Some(p)
            });
            if let Some(p) = provider {
                return UiaReturnRawElementProvider(hwnd, wp, lp, &p);
            }
        }
        WM_NCDESTROY => {
            let key = hwnd.0 as isize;
            if PROVIDERS.with(|p| p.borrow_mut().remove(&key)).is_some() {
                UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None);
            }
            IDS.with(|ids| ids.borrow_mut().remove(&key));
            let _ = RemoveWindowSubclass(hwnd, Some(proc_), 77);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
