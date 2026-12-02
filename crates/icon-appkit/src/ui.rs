//! Small AppKit helpers and the one target every control reports to.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSFont, NSMenuItem, NSTextField, NSUserInterfaceItemIdentification, NSView};
use objc2_foundation::NSString;

pub fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(&s.replace('\0', ""))
}

/// A control's widget id (its identifier).
pub fn id_of(sender: &AnyObject) -> Option<String> {
    let view: &NSObject = unsafe { &*(sender as *const AnyObject as *const NSObject) };
    if !view.respondsToSelector(sel!(identifier)) {
        return None;
    }
    let id: Option<Retained<NSString>> = unsafe { msg_send![sender, identifier] };
    id.map(|s| s.to_string())
}

define_class!(
    /// The target of every button's and menu item's action. The sender's
    /// identifier is the controller's widget id.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONTarget"]
    pub struct Target;

    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(act:))]
        fn act(&self, sender: Option<&AnyObject>) {
            if let Some(id) = sender.and_then(id_of) {
                crate::app::command(&id);
            }
        }

        /// A key-strip button: press and release one ICON key.
        #[unsafe(method(strip:))]
        fn strip(&self, sender: Option<&AnyObject>) {
            if let Some(id) = sender.and_then(id_of) {
                crate::app::strip(&id);
            }
        }

        /// The frame timer.
        #[unsafe(method(frame:))]
        fn frame(&self, _sender: Option<&AnyObject>) {
            crate::app::tick();
        }

        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            match item.identifier().map(|s| s.to_string()) {
                Some(id) => {
                    let (enabled, checked) = crate::app::state_of(&id);
                    item.setState(if checked { objc2_app_kit::NSControlStateValueOn } else { objc2_app_kit::NSControlStateValueOff });
                    enabled
                }
                None => true,
            }
        }
    }
);

impl Target {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

pub fn label(mtm: MainThreadMarker, text: &str, size: f64) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&ns(text), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize(size)));
    l
}

/// A push button reporting to `target` with `action`, identified by `id`.
pub fn button(mtm: MainThreadMarker, title: &str, id: &str, target: &Target, action: objc2::runtime::Sel) -> Retained<NSButton> {
    let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(target), Some(action), mtm) };
    b.setIdentifier(Some(&ns(id)));
    b
}

/// Turn off autoresizing-mask constraints, for Auto Layout.
pub fn manual(v: &NSView) {
    v.setTranslatesAutoresizingMaskIntoConstraints(false);
}
