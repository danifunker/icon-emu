//! The ICON's screen: a layer-backed view whose contents are the machine's
//! 640x240 frame, scaled to 4:3 with square nearest-neighbour pixels. It is
//! also where the keyboard and the captured mouse go.

use std::cell::RefCell;
use std::collections::HashSet;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSCursor, NSEvent, NSEventModifierFlags, NSResponder, NSView};
use objc2_core_foundation::CFData;
use objc2_core_graphics::{CGAssociateMouseAndMouseCursorPosition, CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo};
use objc2_foundation::NSRect;
use objc2_quartz_core::{kCAFilterLinear, kCAFilterNearest, kCAGravityResize};

use icon_gui_core::controller::app::AppAction;
use icon_gui_core::controller::keys::Key;

thread_local! {
    /// Modifier keys down (macOS reports them through flagsChanged only).
    static MODIFIERS: RefCell<HashSet<u16>> = RefCell::default();
}

define_class!(
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "ICONDisplayView"]
    pub struct DisplayView;

    impl DisplayView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            crate::app::send(AppAction::FocusLost);
            MODIFIERS.with(|m| m.borrow_mut().clear());
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            // Command shortcuts belong to the menus, which saw them first.
            if e.modifierFlags().contains(NSEventModifierFlags::Command) || e.isARepeat() {
                return;
            }
            if let Some(k) = crate::keys::key(e.keyCode()) {
                crate::app::send(AppAction::KeyDown(k));
            }
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, e: &NSEvent) {
            if let Some(k) = crate::keys::key(e.keyCode()) {
                crate::app::send(AppAction::KeyUp(k));
            }
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, e: &NSEvent) {
            let code = e.keyCode();
            let Some(k) = crate::keys::key(code) else { return };
            if k == Key::CapsLock {
                // Each press toggles; macOS reports no separate release.
                crate::app::send(AppAction::KeyDown(k));
                crate::app::send(AppAction::KeyUp(k));
                return;
            }
            // Whether this key is down now, from macOS's own per-side flag
            // bits (NX_DEVICE*KEYMASK), never from counting events: counting
            // goes wrong once one is missed (capture released with
            // Control+Option, Command+Tab away) and leaves a key held.
            let raw = e.modifierFlags().0;
            let bit = match code {
                0x38 => 0x02,   // left shift
                0x3C => 0x04,   // right shift
                0x3B => 0x01,   // left control
                0x3E => 0x2000, // right control
                0x3A => 0x20,   // left option
                0x3D => 0x40,   // right option
                _ => return,
            };
            let down = raw & bit != 0;
            let was = MODIFIERS.with(|m| m.borrow().contains(&code));
            if down == was {
                return;
            }
            MODIFIERS.with(|m| {
                let mut m = m.borrow_mut();
                if down {
                    m.insert(code);
                } else {
                    m.remove(&code);
                }
            });
            crate::app::send(if down { AppAction::KeyDown(k) } else { AppAction::KeyUp(k) });
        }

        /// Edit > Paste with the screen focused: type the clipboard.
        #[unsafe(method(paste:))]
        fn paste(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            crate::app::paste_clipboard();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {
            if crate::app::captured() {
                crate::app::send(AppAction::MouseButton { right: false, down: true });
            } else {
                crate::app::send(AppAction::Capture);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _e: &NSEvent) {
            crate::app::send(AppAction::MouseButton { right: false, down: false });
        }

        /// Captured, the right button is the right ACTION key; otherwise it
        /// opens the screen's menu (`AppController::screen_menu`).
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, e: &NSEvent) {
            if crate::app::captured() {
                crate::app::send(AppAction::MouseButton { right: true, down: true });
            } else if let Some(model) = crate::app::context_menu(crate::app::ContextMenu::Screen) {
                let menu = crate::menu::build(self.mtm(), &crate::app::target(), &model);
                objc2_app_kit::NSMenu::popUpContextMenu_withEvent_forView(&menu, e, self);
            }
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, _e: &NSEvent) {
            crate::app::send(AppAction::MouseButton { right: true, down: false });
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, e: &NSEvent) {
            moved(e);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, e: &NSEvent) {
            moved(e);
        }

        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, e: &NSEvent) {
            moved(e);
        }
    }
);

fn moved(e: &NSEvent) {
    if crate::app::captured() {
        crate::app::send(AppAction::MouseMoved { dx: e.deltaX(), dy: e.deltaY() });
    }
}

impl DisplayView {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let v: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), initWithFrame: NSRect::ZERO] };
        v.setWantsLayer(true);
        if let Some(layer) = v.layer() {
            // The view is kept at 4:3; the 640x240 frame fills it (tall pixels, as on the CRT).
            layer.setContentsGravity(unsafe { kCAGravityResize });
            layer.setMagnificationFilter(unsafe { kCAFilterNearest });
            layer.setBackgroundColor(Some(&objc2_core_graphics::CGColor::new_generic_gray(0.0, 1.0)));
        }
        v
    }

    /// Show one frame.
    pub fn show(&self, p: &icon_gui_core::controller::app::Picture) {
        let Some(layer) = self.layer() else { return };
        let Some(image) = rgba_image(p.width, p.height, &p.rgba) else { return };
        layer.setMagnificationFilter(unsafe { if p.smooth { kCAFilterLinear } else { kCAFilterNearest } });
        // A CGImage is a valid layer contents object (CF types are objects).
        let obj: &AnyObject = unsafe { &*(objc2_core_foundation::CFRetained::as_ptr(&image).as_ptr() as *const AnyObject) };
        unsafe { layer.setContents(Some(obj)) };
    }
}

/// An RGBA buffer as a CGImage (the bytes are copied).
pub fn rgba_image(w: usize, h: usize, rgba: &[u8]) -> Option<objc2_core_foundation::CFRetained<CGImage>> {
    if rgba.len() != w * h * 4 {
        return None;
    }
    // SAFETY: the bytes are copied into the CFData; the image owns them.
    unsafe {
        let data = CFData::new(None, rgba.as_ptr(), rgba.len() as _)?;
        let provider = CGDataProvider::with_cf_data(Some(&data))?;
        let space = CGColorSpace::new_device_rgb()?;
        CGImage::new(
            w,
            h,
            8,
            32,
            w * 4,
            Some(&space),
            CGBitmapInfo(CGImageAlphaInfo::NoneSkipLast.0),
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

/// The reminder pill over the screen (`AppController::capture_hint`): a
/// dark rounded box pinned top centre of `over`, a bold headline over the
/// way out.
pub struct HintPill {
    pill: Retained<NSView>,
    title: Retained<objc2_app_kit::NSTextField>,
    detail: Retained<objc2_app_kit::NSTextField>,
}

impl HintPill {
    pub fn new(mtm: MainThreadMarker, over: &NSView) -> Self {
        let label = |size: f64, bold: bool| {
            let t = objc2_app_kit::NSTextField::labelWithString(&objc2_foundation::NSString::from_str(""), mtm);
            t.setTextColor(Some(&objc2_app_kit::NSColor::whiteColor()));
            t.setFont(Some(&*(if bold { objc2_app_kit::NSFont::boldSystemFontOfSize(size) } else { objc2_app_kit::NSFont::systemFontOfSize(size) })));
            t.setAlignment(objc2_app_kit::NSTextAlignment::Center);
            t
        };
        let title = label(13.0, true);
        let detail = label(12.0, false);
        let lines = objc2_app_kit::NSStackView::stackViewWithViews(&objc2_foundation::NSArray::new(), mtm);
        lines.setOrientation(objc2_app_kit::NSUserInterfaceLayoutOrientation::Vertical);
        lines.setSpacing(2.0);
        lines.addArrangedSubview(&title);
        lines.addArrangedSubview(&detail);
        lines.setEdgeInsets(objc2_foundation::NSEdgeInsets { top: 8.0, left: 16.0, bottom: 8.0, right: 16.0 });
        lines.setWantsLayer(true);
        if let Some(l) = lines.layer() {
            l.setBackgroundColor(Some(&objc2_core_graphics::CGColor::new_generic_gray(0.0, 0.72)));
            l.setCornerRadius(10.0);
        }
        over.addSubview(&lines);
        lines.setTranslatesAutoresizingMaskIntoConstraints(false);
        lines.centerXAnchor().constraintEqualToAnchor(&over.centerXAnchor()).setActive(true);
        lines.topAnchor().constraintEqualToAnchor_constant(&over.topAnchor(), 14.0).setActive(true);
        lines.setHidden(true);
        Self { pill: Retained::into_super(lines), title, detail }
    }

    /// The pill's view (the test hook's `shot:` draws it).
    pub fn view(&self) -> &NSView {
        &self.pill
    }

    /// Show `hint`, or hide the pill.
    pub fn show(&self, hint: Option<(String, String)>) {
        match hint {
            Some((title, detail)) => {
                if self.title.stringValue().to_string() != title {
                    self.title.setStringValue(&objc2_foundation::NSString::from_str(&title));
                }
                if self.detail.stringValue().to_string() != detail {
                    self.detail.setStringValue(&objc2_foundation::NSString::from_str(&detail));
                }
                self.pill.setHidden(false);
            }
            None => self.pill.setHidden(true),
        }
    }
}

/// Take the mouse as the trackball (hide the pointer and stop it moving), or
/// give it back.
pub fn capture_mouse(on: bool) {
    let _ = CGAssociateMouseAndMouseCursorPosition(!on);
    if on {
        NSCursor::hide();
    } else {
        NSCursor::unhide();
    }
}
