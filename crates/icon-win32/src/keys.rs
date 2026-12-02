//! Windows keyboard scan codes (set 1, with the extended bit for the
//! right-hand keys, the arrows and the navigation block) to the core's
//! [`Key`]s. Physical, never layout-translated: the ICON has its own layout.

use icon_gui_core::controller::keys::Key as K;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_NUMLOCK, VK_PAUSE};

/// The key a WM_KEYDOWN / WM_KEYUP stands for: its scan code, whether it
/// is extended (lParam bit 24) and its virtual key.
pub fn key(scan: u32, extended: bool, vk: u16) -> Option<K> {
    // Pause and Num Lock share scan code 0x45; the virtual key tells them apart.
    if vk == VK_PAUSE.0 {
        return Some(K::Pause);
    }
    if vk == VK_NUMLOCK.0 {
        return Some(K::NumLock);
    }
    Some(if extended {
        match scan {
            0x1C => K::NumpadEnter,
            0x1D => K::ControlRight,
            0x35 => K::NumpadDivide,
            0x38 => K::AltRight,
            0x47 => K::Home,
            0x48 => K::ArrowUp,
            0x49 => K::PageUp,
            0x4B => K::ArrowLeft,
            0x4D => K::ArrowRight,
            0x4F => K::End,
            0x50 => K::ArrowDown,
            0x51 => K::PageDown,
            0x52 => K::Insert,
            0x53 => K::Delete,
            _ => return None,
        }
    } else {
        match scan {
            0x01 => K::Escape,
            0x02 => K::Digit1,
            0x03 => K::Digit2,
            0x04 => K::Digit3,
            0x05 => K::Digit4,
            0x06 => K::Digit5,
            0x07 => K::Digit6,
            0x08 => K::Digit7,
            0x09 => K::Digit8,
            0x0A => K::Digit9,
            0x0B => K::Digit0,
            0x0C => K::Minus,
            0x0D => K::Equal,
            0x0E => K::Backspace,
            0x0F => K::Tab,
            0x10 => K::KeyQ,
            0x11 => K::KeyW,
            0x12 => K::KeyE,
            0x13 => K::KeyR,
            0x14 => K::KeyT,
            0x15 => K::KeyY,
            0x16 => K::KeyU,
            0x17 => K::KeyI,
            0x18 => K::KeyO,
            0x19 => K::KeyP,
            0x1A => K::BracketLeft,
            0x1B => K::BracketRight,
            0x1C => K::Enter,
            0x1D => K::ControlLeft,
            0x1E => K::KeyA,
            0x1F => K::KeyS,
            0x20 => K::KeyD,
            0x21 => K::KeyF,
            0x22 => K::KeyG,
            0x23 => K::KeyH,
            0x24 => K::KeyJ,
            0x25 => K::KeyK,
            0x26 => K::KeyL,
            0x27 => K::Semicolon,
            0x28 => K::Quote,
            0x29 => K::Backquote,
            0x2A => K::ShiftLeft,
            0x2B => K::Backslash,
            0x2C => K::KeyZ,
            0x2D => K::KeyX,
            0x2E => K::KeyC,
            0x2F => K::KeyV,
            0x30 => K::KeyB,
            0x31 => K::KeyN,
            0x32 => K::KeyM,
            0x33 => K::Comma,
            0x34 => K::Period,
            0x35 => K::Slash,
            0x36 => K::ShiftRight,
            0x37 => K::NumpadMultiply,
            0x38 => K::AltLeft,
            0x39 => K::Space,
            0x3A => K::CapsLock,
            0x3B => K::F1,
            0x3C => K::F2,
            0x3D => K::F3,
            0x3E => K::F4,
            0x3F => K::F5,
            0x40 => K::F6,
            0x41 => K::F7,
            0x42 => K::F8,
            0x43 => K::F9,
            0x44 => K::F10,
            0x46 => K::ScrollLock,
            0x47 => K::Numpad7,
            0x48 => K::Numpad8,
            0x49 => K::Numpad9,
            0x4A => K::NumpadSubtract,
            0x4B => K::Numpad4,
            0x4C => K::Numpad5,
            0x4D => K::Numpad6,
            0x4E => K::NumpadAdd,
            0x4F => K::Numpad1,
            0x50 => K::Numpad2,
            0x51 => K::Numpad3,
            0x52 => K::Numpad0,
            0x53 => K::NumpadDecimal,
            0x56 => K::IntlBackslash,
            0x57 => K::F11,
            0x58 => K::F12,
            // The keypad comma of Brazilian ABNT2 keyboards.
            0x7E => K::NumpadComma,
            _ => return None,
        }
    })
}

/// The six modifier keys, read from the real key state (`GetKeyState`)
/// rather than counted from messages: Windows sends no key-up for the first
/// Shift released while the other is held, and messages go missing when
/// capture ends or another window takes the keyboard.
pub const MODIFIERS: [(K, u16); 6] = [
    (K::ShiftLeft, 0xA0),   // VK_LSHIFT
    (K::ShiftRight, 0xA1),  // VK_RSHIFT
    (K::ControlLeft, 0xA2), // VK_LCONTROL
    (K::ControlRight, 0xA3),
    (K::AltLeft, 0xA4), // VK_LMENU
    (K::AltRight, 0xA5),
];

pub fn is_modifier(k: K) -> bool {
    MODIFIERS.iter().any(|(m, _)| *m == k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_hand_keys_need_the_extended_bit() {
        assert_eq!(key(0x1D, false, 0), Some(K::ControlLeft));
        assert_eq!(key(0x1D, true, 0), Some(K::ControlRight));
        assert_eq!(key(0x48, false, 0), Some(K::Numpad8));
        assert_eq!(key(0x48, true, 0), Some(K::ArrowUp));
        assert_eq!(key(0x52, true, 0), Some(K::Insert));
        assert_eq!(key(0x53, true, 0), Some(K::Delete));
        assert_eq!(key(0x57, false, 0), Some(K::F11));
        assert_eq!(key(0x45, false, VK_PAUSE.0), Some(K::Pause));
        assert_eq!(key(0x45, true, VK_NUMLOCK.0), Some(K::NumLock));
    }
}
