//! Keys: the host's physical keys, by position, and the ICON key numbers they
//! press (Developer's Toolkit Vol. 2, Table D-1), as the web page maps them.
//!
//! A shell translates its native key code into a [`Key`] (named like the
//! browser's `KeyboardEvent.code`, so every platform shares one table) and
//! sends it; it never decides what a key does on the ICON.

/// A physical key on the host keyboard, by position (US ANSI names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Escape,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Digit0,
    Minus,
    Equal,
    Backquote,
    Backspace,
    Tab,
    KeyQ,
    KeyW,
    KeyE,
    KeyR,
    KeyT,
    KeyY,
    KeyU,
    KeyI,
    KeyO,
    KeyP,
    BracketLeft,
    BracketRight,
    ControlLeft,
    ControlRight,
    KeyA,
    KeyS,
    KeyD,
    KeyF,
    KeyG,
    KeyH,
    KeyJ,
    KeyK,
    KeyL,
    Semicolon,
    Quote,
    Enter,
    ShiftLeft,
    KeyZ,
    KeyX,
    KeyC,
    KeyV,
    KeyB,
    KeyN,
    KeyM,
    Comma,
    Period,
    Slash,
    ShiftRight,
    Insert,
    Pause,
    Space,
    AltLeft,
    AltRight,
    Delete,
    Backslash,
    /// The ISO key left of Z; the ICON has none, so it types backslash.
    IntlBackslash,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Home,
    End,
    PageUp,
    PageDown,
    NumpadDivide,
    NumpadMultiply,
    NumpadAdd,
    NumpadSubtract,
    NumpadEnter,
    NumpadDecimal,
    NumpadComma,
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    CapsLock,
    ScrollLock,
    NumLock,
}

/// `Key::ALL`, `Key::name` and `Key::from_name` from one list, so a key added
/// to the enum and not here fails to compile (the match is exhaustive).
macro_rules! names {
    ($($k:ident),* $(,)?) => {
        impl Key {
            /// Every key.
            pub const ALL: &'static [Key] = &[$(Key::$k),*];

            /// The key's name, as `KeyboardEvent.code` spells it.
            pub fn name(self) -> &'static str {
                match self {
                    $(Key::$k => stringify!($k)),*
                }
            }
        }
    };
}

// Every key, and its name (the browser's `KeyboardEvent.code`).
names! {
    Escape,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Digit0,
    Minus,
    Equal,
    Backquote,
    Backspace,
    Tab,
    KeyQ,
    KeyW,
    KeyE,
    KeyR,
    KeyT,
    KeyY,
    KeyU,
    KeyI,
    KeyO,
    KeyP,
    BracketLeft,
    BracketRight,
    ControlLeft,
    ControlRight,
    KeyA,
    KeyS,
    KeyD,
    KeyF,
    KeyG,
    KeyH,
    KeyJ,
    KeyK,
    KeyL,
    Semicolon,
    Quote,
    Enter,
    ShiftLeft,
    KeyZ,
    KeyX,
    KeyC,
    KeyV,
    KeyB,
    KeyN,
    KeyM,
    Comma,
    Period,
    Slash,
    ShiftRight,
    Insert,
    Pause,
    Space,
    AltLeft,
    AltRight,
    Delete,
    Backslash,
    IntlBackslash,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Home,
    End,
    PageUp,
    PageDown,
    NumpadDivide,
    NumpadMultiply,
    NumpadAdd,
    NumpadSubtract,
    NumpadEnter,
    NumpadDecimal,
    NumpadComma,
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    CapsLock,
    ScrollLock,
    NumLock,
}

impl Key {
    /// The key called `name` (see [`Key::name`]).
    pub fn from_name(name: &str) -> Option<Key> {
        Key::ALL.iter().copied().find(|k| k.name() == name)
    }

    /// Shift, Control or Alt, either side: the keys [`ModifierGate`] holds back.
    pub fn is_modifier(self) -> bool {
        matches!(self, Key::ShiftLeft | Key::ShiftRight | Key::ControlLeft | Key::ControlRight | Key::AltLeft | Key::AltRight)
    }
}

/// What pressing a host key does on the ICON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mapping {
    /// An ICON key, pressed and released with the host key.
    Plain(u8),
    /// An arrow: the ICON's arrows are the keypad keys with SHIFT held, so
    /// SHIFT goes down first and up last.
    Arrow(u8),
    /// A locking key (CAPS LOCK, CURSOR LOCK): each press toggles it.
    Lock(u8),
}

/// The ICON's CTRL key.
pub const ICON_CTRL: u8 = 0x21;
/// The ICON's ALT key.
pub const ICON_ALT: u8 = 0x41;
/// The ICON's left SHIFT key.
pub const ICON_SHIFT: u8 = 0x30;
/// The two ACTION keys; also the mouse buttons while captured.
pub const ACTION_LEFT: u8 = 0x45;
pub const ACTION_RIGHT: u8 = 0x52;
/// CAPS LOCK and CURSOR LOCK.
pub const CAPS_LOCK: u8 = 0x3f;
pub const CURSOR_LOCK: u8 = 0x2f;
/// Sent for every held key every 50 ms: the keyboard's repeat tick.
pub const REPEAT_TICK: u8 = 0x7f;
/// Bit 7 set on a key number means released.
pub const RELEASE: u8 = 0x80;

/// SHIFT, CTRL and ALT: held, they never auto-repeat.
pub fn is_modifier(code: u8) -> bool {
    matches!(code, ICON_SHIFT | 0x3b | ICON_CTRL | ICON_ALT)
}

/// The ICON key (or behaviour) a host key stands for; `None` for keys the
/// ICON has no use for (PageUp, NumLock).
pub fn mapping(key: Key) -> Option<Mapping> {
    use Key::*;
    use Mapping::{Arrow, Lock, Plain};
    Some(match key {
        Escape => Plain(0x01),
        Digit1 => Plain(0x02),
        Digit2 => Plain(0x03),
        Digit3 => Plain(0x04),
        Digit4 => Plain(0x05),
        Digit5 => Plain(0x06),
        Digit6 => Plain(0x07),
        Digit7 => Plain(0x08),
        Digit8 => Plain(0x09),
        Digit9 => Plain(0x0a),
        Digit0 => Plain(0x0b),
        Minus => Plain(0x0c),
        Equal => Plain(0x0d),
        Backquote => Plain(0x0e),
        Backspace => Plain(0x0f),
        Tab => Plain(0x11),
        KeyQ => Plain(0x12),
        KeyW => Plain(0x13),
        KeyE => Plain(0x14),
        KeyR => Plain(0x15),
        KeyT => Plain(0x16),
        KeyY => Plain(0x17),
        KeyU => Plain(0x18),
        KeyI => Plain(0x19),
        KeyO => Plain(0x1a),
        KeyP => Plain(0x1b),
        BracketLeft => Plain(0x1f),
        BracketRight => Plain(0x20),
        ControlLeft | ControlRight => Plain(ICON_CTRL),
        KeyA => Plain(0x22),
        KeyS => Plain(0x23),
        KeyD => Plain(0x24),
        KeyF => Plain(0x25),
        KeyG => Plain(0x26),
        KeyH => Plain(0x27),
        KeyJ => Plain(0x28),
        KeyK => Plain(0x29),
        KeyL => Plain(0x2a),
        Semicolon => Plain(0x2b),
        Quote => Plain(0x2c),
        Enter => Plain(0x2d),
        ShiftLeft => Plain(ICON_SHIFT),
        KeyZ => Plain(0x31),
        KeyX => Plain(0x32),
        KeyC => Plain(0x33),
        KeyV => Plain(0x34),
        KeyB => Plain(0x35),
        KeyN => Plain(0x36),
        KeyM => Plain(0x37),
        Comma => Plain(0x38),
        Period => Plain(0x39),
        Slash => Plain(0x3a),
        ShiftRight => Plain(0x3b),
        Insert => Plain(0x3d), // HELP
        Pause => Plain(0x3e),
        Space => Plain(0x40),
        AltLeft | AltRight => Plain(ICON_ALT),
        Delete => Plain(0x42), // RUBOUT
        Backslash | IntlBackslash => Plain(0x43),
        F11 | End => Plain(ACTION_LEFT),
        F12 | PageDown => Plain(ACTION_RIGHT),
        F1 => Plain(0x47),
        F2 => Plain(0x48),
        F3 => Plain(0x49),
        F4 => Plain(0x4a),
        F5 => Plain(0x4b),
        F6 => Plain(0x4c),
        F7 => Plain(0x4d),
        F8 => Plain(0x4e),
        F9 => Plain(0x4f),
        F10 => Plain(0x50),
        Home => Plain(0x53), // CLR
        NumpadDivide => Plain(0x54),
        NumpadMultiply => Plain(0x55),
        NumpadAdd => Plain(0x56),
        Numpad7 => Plain(0x57),
        Numpad8 => Plain(0x58),
        Numpad9 => Plain(0x59),
        NumpadSubtract => Plain(0x5a),
        Numpad4 => Plain(0x5b),
        Numpad5 => Plain(0x5c),
        Numpad6 => Plain(0x5d),
        NumpadComma => Plain(0x5e),
        Numpad1 => Plain(0x5f),
        Numpad2 => Plain(0x60),
        Numpad3 => Plain(0x61),
        NumpadEnter => Plain(0x62),
        Numpad0 => Plain(0x63),
        NumpadDecimal => Plain(0x65),
        ArrowUp => Arrow(0x5c),
        ArrowLeft => Arrow(0x5f),
        ArrowDown => Arrow(0x60),
        ArrowRight => Arrow(0x61),
        CapsLock => Lock(CAPS_LOCK),
        ScrollLock => Lock(CURSOR_LOCK),
        PageUp | NumLock => return None,
    })
}

/// The ICON keys a PC keyboard lacks or has elsewhere, for the shell's key
/// strip: (id, label, ICON key, the host key that also presses it, tooltip,
/// locking). Clicking a button presses the key; a locking one toggles.
pub struct StripKey {
    pub id: &'static str,
    pub label: &'static str,
    pub code: u8,
    pub host: &'static str,
    pub help: &'static str,
    pub lock: bool,
}

pub const STRIP: &[StripKey] = &[
    StripKey { id: "key.action-left", label: "ACTION ◀", code: ACTION_LEFT, host: "End · F11", help: "Left ACTION key: End or F11; also the left mouse button while captured", lock: false },
    StripKey { id: "key.action-right", label: "ACTION ▶", code: ACTION_RIGHT, host: "PgDn · F12", help: "Right ACTION key: Page Down or F12; also the right mouse button while captured", lock: false },
    StripKey { id: "key.help", label: "HELP", code: 0x3d, host: "Ins", help: "HELP key: Insert (Help on a Mac keyboard)", lock: false },
    StripKey { id: "key.rubout", label: "RUBOUT", code: 0x42, host: "Del", help: "RUBOUT: deletes the character under the cursor", lock: false },
    StripKey { id: "key.clr", label: "CLR", code: 0x53, host: "Home", help: "CLR key", lock: false },
    StripKey { id: "key.pause", label: "PAUSE", code: 0x3e, host: "Pause", help: "PAUSE: holds scrolling (the <hold> sign); press again to carry on", lock: false },
    StripKey { id: "key.esc", label: "ESC", code: 0x01, host: "Esc", help: "Esc", lock: false },
    StripKey { id: "key.cursor-lock", label: "CUR LOCK", code: CURSOR_LOCK, host: "ScrLk", help: "CURSOR LOCK: makes the keypad and arrow keys move the cursor", lock: true },
];

/// Host modifier keys on their way to the ICON, the same in every shell.
///
/// Outside exclusive mode a modifier is held back until the key or button it
/// goes with (it is sent first), or sent as a tap when it is let go alone. So
/// the Ctrl of a menu shortcut never reaches the ICON (the ICON takes a lone
/// ALT as the start of a sequence), and nothing is left held when a shortcut
/// takes the key. In exclusive mode every key is the ICON's at once. In full
/// screen Ctrl and Alt together go through at once, so the controller sees
/// the way out.
///
/// The shell reports host key presses and releases (auto-repeats dropped)
/// and sends the actions it gets back, in order.
#[derive(Debug, Default, Clone)]
pub struct ModifierGate {
    /// Modifiers physically down, as reported.
    down: Vec<Key>,
    /// Down and told to the controller.
    told: Vec<Key>,
    /// Down and not told yet.
    pending: Vec<Key>,
    /// A shortcut took the keys: modifiers stay away from the ICON until
    /// every one is released.
    swallow: bool,
}

impl ModifierGate {
    /// A host key went down. `captured`: exclusive mode (every key is the
    /// ICON's). `full_screen`: Ctrl+Alt must reach the controller.
    pub fn down(&mut self, key: Key, captured: bool, full_screen: bool) -> Vec<super::app::AppAction> {
        use super::app::AppAction::KeyDown;
        if !key.is_modifier() {
            let mut out = self.flush();
            out.push(KeyDown(key));
            return out;
        }
        if self.down.contains(&key) {
            return Vec::new();
        }
        self.down.push(key);
        if self.swallow {
            return Vec::new();
        }
        if captured {
            self.told.push(key);
            return vec![KeyDown(key)];
        }
        self.pending.push(key);
        let ctrl = self.pending.iter().any(|k| matches!(k, Key::ControlLeft | Key::ControlRight));
        let alt = self.pending.iter().any(|k| matches!(k, Key::AltLeft | Key::AltRight));
        if full_screen && ctrl && alt {
            return self.flush();
        }
        Vec::new()
    }

    /// A host key went up.
    pub fn up(&mut self, key: Key) -> Vec<super::app::AppAction> {
        use super::app::AppAction::{KeyDown, KeyUp};
        if !key.is_modifier() {
            return vec![KeyUp(key)];
        }
        self.down.retain(|k| *k != key);
        if self.swallow {
            if self.down.is_empty() {
                self.swallow = false;
            }
            return Vec::new();
        }
        if let Some(i) = self.pending.iter().position(|k| *k == key) {
            // Pressed and let go alone: a tap.
            self.pending.remove(i);
            return vec![KeyDown(key), KeyUp(key)];
        }
        if let Some(i) = self.told.iter().position(|k| *k == key) {
            self.told.remove(i);
            return vec![KeyUp(key)];
        }
        Vec::new()
    }

    /// A mouse button is going to the ICON: the modifiers held for it first.
    pub fn button(&mut self) -> Vec<super::app::AppAction> {
        self.flush()
    }

    /// Exclusive mode began: what is held back goes now.
    pub fn captured(&mut self) -> Vec<super::app::AppAction> {
        self.flush()
    }

    /// A menu shortcut (or anything else outside the ICON) took a key: let go
    /// of every key on the ICON, and keep the modifiers still down from it
    /// until they are all released (the Ctrl of Ctrl+V must not reach it
    /// while the paste types).
    pub fn shortcut_taken(&mut self) -> Vec<super::app::AppAction> {
        self.told.clear();
        self.pending.clear();
        self.swallow = !self.down.is_empty();
        vec![super::app::AppAction::FocusLost]
    }

    /// The screen lost the keyboard: forget everything; the controller lets
    /// go of every key.
    pub fn focus_lost(&mut self) -> Vec<super::app::AppAction> {
        *self = Self::default();
        vec![super::app::AppAction::FocusLost]
    }

    fn flush(&mut self) -> Vec<super::app::AppAction> {
        let out = self.pending.iter().map(|k| super::app::AppAction::KeyDown(*k)).collect();
        self.told.append(&mut self.pending);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::app::AppAction::{FocusLost, KeyDown, KeyUp};
    use super::*;

    #[test]
    fn every_key_has_a_name_that_reads_back() {
        for k in Key::ALL {
            assert_eq!(Key::from_name(k.name()), Some(*k));
        }
        assert_eq!(Key::from_name("KeyA"), Some(Key::KeyA));
        assert_eq!(Key::from_name("Nope"), None);
    }

    #[test]
    fn a_modifier_waits_for_its_key() {
        let mut g = ModifierGate::default();
        assert!(g.down(Key::ShiftLeft, false, false).is_empty());
        assert_eq!(g.down(Key::KeyA, false, false), vec![KeyDown(Key::ShiftLeft), KeyDown(Key::KeyA)]);
        assert_eq!(g.up(Key::KeyA), vec![KeyUp(Key::KeyA)]);
        assert_eq!(g.up(Key::ShiftLeft), vec![KeyUp(Key::ShiftLeft)]);
    }

    #[test]
    fn a_modifier_let_go_alone_is_a_tap() {
        let mut g = ModifierGate::default();
        assert!(g.down(Key::AltLeft, false, false).is_empty());
        assert_eq!(g.up(Key::AltLeft), vec![KeyDown(Key::AltLeft), KeyUp(Key::AltLeft)]);
    }

    #[test]
    fn captured_every_key_goes_at_once() {
        let mut g = ModifierGate::default();
        assert_eq!(g.down(Key::ControlLeft, true, false), vec![KeyDown(Key::ControlLeft)]);
        assert_eq!(g.up(Key::ControlLeft), vec![KeyUp(Key::ControlLeft)]);
    }

    #[test]
    fn a_shortcut_keeps_its_modifiers_from_the_icon() {
        let mut g = ModifierGate::default();
        g.down(Key::ControlLeft, false, false);
        // Ctrl+V was a menu shortcut: the V never arrives here.
        assert_eq!(g.shortcut_taken(), vec![FocusLost]);
        // Still held, Ctrl stays away; a key typed meanwhile goes alone.
        assert_eq!(g.down(Key::KeyB, false, false), vec![KeyDown(Key::KeyB)]);
        assert!(g.up(Key::ControlLeft).is_empty());
        // Released: the next Ctrl is the ICON's again.
        g.down(Key::ControlLeft, false, false);
        assert_eq!(g.up(Key::ControlLeft), vec![KeyDown(Key::ControlLeft), KeyUp(Key::ControlLeft)]);
    }

    #[test]
    fn in_full_screen_ctrl_and_alt_reach_the_controller_together() {
        let mut g = ModifierGate::default();
        assert!(g.down(Key::ControlLeft, false, true).is_empty());
        assert_eq!(g.down(Key::AltLeft, false, true), vec![KeyDown(Key::ControlLeft), KeyDown(Key::AltLeft)]);
    }

    #[test]
    fn a_repeated_modifier_press_is_one_press() {
        let mut g = ModifierGate::default();
        assert_eq!(g.down(Key::ShiftLeft, true, false), vec![KeyDown(Key::ShiftLeft)]);
        assert!(g.down(Key::ShiftLeft, true, false).is_empty());
        assert_eq!(g.up(Key::ShiftLeft), vec![KeyUp(Key::ShiftLeft)]);
        assert!(g.up(Key::ShiftLeft).is_empty());
    }

    #[test]
    fn losing_focus_forgets_everything() {
        let mut g = ModifierGate::default();
        g.down(Key::ShiftLeft, false, false);
        assert_eq!(g.focus_lost(), vec![FocusLost]);
        assert!(g.up(Key::ShiftLeft).is_empty());
    }
}
