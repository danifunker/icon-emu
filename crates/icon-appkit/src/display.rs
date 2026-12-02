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
use objc2_quartz_core::{kCAFilterNearest, kCAGravityResize};

use icon_gui_core::controller::app::{AppAction, SCREEN_H, SCREEN_W};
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
            let down = MODIFIERS.with(|m| {
                let mut m = m.borrow_mut();
                if m.contains(&code) {
                    m.remove(&code);
                    false
                } else {
                    m.insert(code);
                    true
                }
            });
            crate::app::send(if down { AppAction::KeyDown(k) } else { AppAction::KeyUp(k) });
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

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, _e: &NSEvent) {
            crate::app::send(AppAction::MouseButton { right: true, down: true });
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

    /// Show one 640x240 RGBA frame.
    pub fn show(&self, rgba: &[u8]) {
        if rgba.len() != SCREEN_W * SCREEN_H * 4 {
            return;
        }
        let Some(layer) = self.layer() else { return };
        // SAFETY: the bytes are copied into the CFData; the image owns them.
        let image = unsafe {
            let Some(data) = CFData::new(None, rgba.as_ptr(), rgba.len() as _) else { return };
            let Some(provider) = CGDataProvider::with_cf_data(Some(&data)) else { return };
            let Some(space) = CGColorSpace::new_device_rgb() else { return };
            CGImage::new(
                SCREEN_W,
                SCREEN_H,
                8,
                32,
                SCREEN_W * 4,
                Some(&space),
                CGBitmapInfo(CGImageAlphaInfo::NoneSkipLast.0),
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        };
        let Some(image) = image else { return };
        // A CGImage is a valid layer contents object (CF types are objects).
        let obj: &AnyObject = unsafe { &*(objc2_core_foundation::CFRetained::as_ptr(&image).as_ptr() as *const AnyObject) };
        unsafe { layer.setContents(Some(obj)) };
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
