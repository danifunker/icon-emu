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
/// A value-carrying control's value, to the controller under its widget id.
fn send_value(sender: &AnyObject) {
    let Some(id) = id_of(sender) else { return };
    let v = if let Some(p) = sender.downcast_ref::<objc2_app_kit::NSPopUpButton>() {
        icon_gui_core::controller::ControlValue::Index(p.indexOfSelectedItem().max(0) as usize)
    } else if let Some(b) = sender.downcast_ref::<objc2_app_kit::NSButton>() {
        icon_gui_core::controller::ControlValue::Bool(b.state() == objc2_app_kit::NSControlStateValueOn)
    } else if let Some(t) = sender.downcast_ref::<objc2_app_kit::NSTextField>() {
        icon_gui_core::controller::ControlValue::Text(t.stringValue().to_string())
    } else {
        return;
    };
    crate::app::value(&id, v);
}

/// The text field being edited in `sender`'s window, if any (the window's
/// field editor has the keyboard on its behalf).
fn editing_field(sender: &AnyObject) -> Option<Retained<NSTextField>> {
    let view = sender.downcast_ref::<NSView>()?;
    let responder = view.window()?.firstResponder()?;
    let editor = responder.downcast::<objc2_app_kit::NSText>().ok()?;
    let owner: Option<Retained<AnyObject>> = unsafe { msg_send![&*editor, delegate] };
    owner?.downcast::<NSTextField>().ok()
}

pub fn id_of(sender: &AnyObject) -> Option<String> {
    let view: &NSObject = unsafe { &*(sender as *const AnyObject as *const NSObject) };
    if view.respondsToSelector(sel!(identifier)) {
        let id: Option<Retained<NSString>> = unsafe { msg_send![sender, identifier] };
        return id.map(|s| s.to_string());
    }
    // A toolbar item.
    if view.respondsToSelector(sel!(itemIdentifier)) {
        let id: Retained<NSString> = unsafe { msg_send![sender, itemIdentifier] };
        return Some(id.to_string());
    }
    None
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
            // A click doesn't end a text field's editing: send what is being
            // typed first, or Create would join with the password unsaid.
            if let Some(field) = sender.and_then(editing_field) {
                send_value(field.as_ref());
            }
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

        /// The Printer window's tray pop-up.
        #[unsafe(method(printoutChosen:))]
        fn printout_chosen(&self, sender: Option<&AnyObject>) {
            if let Some(list) = sender.and_then(|s| s.downcast_ref::<objc2_app_kit::NSPopUpButton>()) {
                crate::printer_window::chosen(list);
            }
        }

        /// A value-carrying control changed: a pop-up's choice, a checkbox's
        /// state or a text field's text, by its widget id.
        #[unsafe(method(value:))]
        fn value(&self, sender: Option<&AnyObject>) {
            let Some(sender) = sender else { return };
            // Nor does choosing from a pop-up: the form is built again with
            // the new choice, and a password still being typed was lost.
            if let Some(field) = editing_field(sender) {
                if !std::ptr::eq(Retained::as_ptr(&field).cast::<AnyObject>(), sender) {
                    send_value(field.as_ref());
                }
            }
            send_value(sender);
        }

        /// The Type Text window's Type button.
        #[unsafe(method(typeGo:))]
        fn type_go(&self, _sender: Option<&AnyObject>) {
            crate::app::type_go();
        }

        /// The editor's Underline button.
        #[unsafe(method(underline:))]
        fn underline(&self, _sender: Option<&AnyObject>) {
            crate::app::editor_underline();
        }

        /// ICON Emulator > About: the standard panel, with the shared About
        /// text (credits included) as its Credits.
        #[unsafe(method(about:))]
        fn about(&self, _sender: Option<&AnyObject>) {
            crate::app::about();
        }

        /// The frame timer.
        #[unsafe(method(frame:))]
        fn frame(&self, _sender: Option<&AnyObject>) {
            crate::app::tick();
        }

        #[unsafe(method(validateToolbarItem:))]
        fn validate_toolbar_item(&self, item: &objc2_app_kit::NSToolbarItem) -> bool {
            crate::app::state_of(&item.itemIdentifier().to_string()).0
        }

        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            match item.identifier().map(|s| s.to_string()) {
                Some(id) => {
                    let (enabled, checked) = crate::app::state_of(&id);
                    // "Power On" or "Power Off": the title says it, no check mark.
                    let label = crate::app::menu_label(&id);
                    if let Some(l) = label {
                        item.setTitle(&ns(l));
                    }
                    item.setState(if checked && label.is_none() { objc2_app_kit::NSControlStateValueOn } else { objc2_app_kit::NSControlStateValueOff });
                    enabled
                }
                None => true,
            }
        }
    }
);

define_class!(
    /// A container whose y axis grows down, so a scroll view's short page
    /// sits at the top (as IRIS's FlippedView).
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONFlippedView"]
    pub struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl FlippedView {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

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

/// Let a label wrap anywhere at `width`, so a long path shows in full, and
/// let its text be selected and copied.
pub fn show_whole(l: &NSTextField, width: f64) {
    l.setUsesSingleLineMode(false);
    l.setMaximumNumberOfLines(0);
    l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByCharWrapping);
    l.setPreferredMaxLayoutWidth(width);
    l.setSelectable(true);
}

/// A push button reporting to `target` with `action`, identified by `id`.
/// A pop-up button reporting `value:` to `target`, identified by `id`.
pub fn popup(mtm: MainThreadMarker, id: &str, items: &[(String, bool)], target: &Target) -> Retained<objc2_app_kit::NSPopUpButton> {
    let p = objc2_app_kit::NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), objc2_foundation::NSRect::ZERO, false);
    p.setIdentifier(Some(&ns(id)));
    for (title, _) in items {
        p.addItemWithTitle(&ns(title));
    }
    if let Some(i) = items.iter().position(|(_, on)| *on) {
        p.selectItemAtIndex(i as isize);
    }
    unsafe {
        p.setTarget(Some(target));
        p.setAction(Some(sel!(value:)));
    }
    p
}

/// A checkbox reporting `action` to `target`, identified by `id`.
pub fn checkbox(mtm: MainThreadMarker, title: &str, id: &str, on: bool, target: &Target, action: objc2::runtime::Sel) -> Retained<NSButton> {
    let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(title), Some(target), Some(action), mtm) };
    b.setIdentifier(Some(&ns(id)));
    b.setState(if on { objc2_app_kit::NSControlStateValueOn } else { objc2_app_kit::NSControlStateValueOff });
    b
}

/// An editable text field reporting `value:` (on Return or leaving it).
pub fn field(mtm: MainThreadMarker, id: &str, text: &str, width: f64, target: &Target) -> Retained<NSTextField> {
    let f = NSTextField::textFieldWithString(&ns(text), mtm);
    f.setIdentifier(Some(&ns(id)));
    unsafe {
        f.setTarget(Some(target));
        f.setAction(Some(sel!(value:)));
    }
    manual(&f);
    f.widthAnchor().constraintEqualToConstant(width).setActive(true);
    f
}

pub fn button(mtm: MainThreadMarker, title: &str, id: &str, target: &Target, action: objc2::runtime::Sel) -> Retained<NSButton> {
    let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(target), Some(action), mtm) };
    b.setIdentifier(Some(&ns(id)));
    b
}

/// Turn off autoresizing-mask constraints, for Auto Layout.
pub fn manual(v: &NSView) {
    v.setTranslatesAutoresizingMaskIntoConstraints(false);
}
