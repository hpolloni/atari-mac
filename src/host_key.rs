//! Host keys and their SDL2 scancodes (REQ-009, REQ-098).
//!
//! Design: `docs/design/architecture.md`, "Default key mapping" and "Key map file".
//! [`HostKey`] is one host keyboard key. [`HostKey::name`] gives its name in the key map
//! file, and [`HostKey::from_scancode`] maps an SDL2 scancode to the host key. The SDL2
//! types are only in this module.

use sdl2::keyboard::Scancode;

/// A host keyboard key (REQ-009, REQ-098).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostKey {
    /// The digit key `0`.
    Key0,
    /// The digit key `1`.
    Key1,
    /// The digit key `2`.
    Key2,
    /// The digit key `3`.
    Key3,
    /// The digit key `4`.
    Key4,
    /// The digit key `5`.
    Key5,
    /// The digit key `6`.
    Key6,
    /// The digit key `7`.
    Key7,
    /// The digit key `8`.
    Key8,
    /// The digit key `9`.
    Key9,
    /// The letter key `A`.
    A,
    /// The letter key `B`.
    B,
    /// The letter key `C`.
    C,
    /// The letter key `D`.
    D,
    /// The letter key `E`.
    E,
    /// The letter key `F`.
    F,
    /// The letter key `G`.
    G,
    /// The letter key `H`.
    H,
    /// The letter key `I`.
    I,
    /// The letter key `J`.
    J,
    /// The letter key `K`.
    K,
    /// The letter key `L`.
    L,
    /// The letter key `M`.
    M,
    /// The letter key `N`.
    N,
    /// The letter key `O`.
    O,
    /// The letter key `P`.
    P,
    /// The letter key `Q`.
    Q,
    /// The letter key `R`.
    R,
    /// The letter key `S`.
    S,
    /// The letter key `T`.
    T,
    /// The letter key `U`.
    U,
    /// The letter key `V`.
    V,
    /// The letter key `W`.
    W,
    /// The letter key `X`.
    X,
    /// The letter key `Y`.
    Y,
    /// The letter key `Z`.
    Z,
    /// The `F1` function key.
    F1,
    /// The `F2` function key.
    F2,
    /// The `F3` function key.
    F3,
    /// The `F4` function key.
    F4,
    /// The `F5` function key.
    F5,
    /// The `F6` function key.
    F6,
    /// The `F7` function key.
    F7,
    /// The `F8` function key.
    F8,
    /// The `F9` function key.
    F9,
    /// The `F10` function key.
    F10,
    /// The `F11` function key.
    F11,
    /// The `F12` function key.
    F12,
    /// The `F13` function key.
    F13,
    /// The `F14` function key.
    F14,
    /// The `F15` function key.
    F15,
    /// The Down arrow key.
    Down,
    /// The Left arrow key.
    Left,
    /// The Right arrow key.
    Right,
    /// The Up arrow key.
    Up,
    /// The apostrophe and double quote key.
    Apostrophe,
    /// The backquote and tilde key.
    Backquote,
    /// The backslash and pipe key.
    Backslash,
    /// The comma and less-than key.
    Comma,
    /// The equal and plus key.
    Equal,
    /// The left bracket and brace key.
    LeftBracket,
    /// The minus and underscore key.
    Minus,
    /// The period and greater-than key.
    Period,
    /// The right bracket and brace key.
    RightBracket,
    /// The semicolon and colon key.
    Semicolon,
    /// The slash and question mark key.
    Slash,
    /// The Backspace key.
    Backspace,
    /// The Delete key.
    Delete,
    /// The End key.
    End,
    /// The Return key.
    Enter,
    /// The Escape key.
    Escape,
    /// The Home key.
    Home,
    /// The Insert key.
    Insert,
    /// The menu key.
    Menu,
    /// The Page Down key.
    PageDown,
    /// The Page Up key.
    PageUp,
    /// The Pause key.
    Pause,
    /// The space bar key.
    Space,
    /// The Tab key.
    Tab,
    /// The Num Lock key.
    NumLock,
    /// The Caps Lock key.
    CapsLock,
    /// The Scroll Lock key.
    ScrollLock,
    /// The left Shift key.
    LeftShift,
    /// The right Shift key.
    RightShift,
    /// The left Control key.
    LeftCtrl,
    /// The right Control key.
    RightCtrl,
    /// The keypad digit key `0`.
    NumPad0,
    /// The keypad digit key `1`.
    NumPad1,
    /// The keypad digit key `2`.
    NumPad2,
    /// The keypad digit key `3`.
    NumPad3,
    /// The keypad digit key `4`.
    NumPad4,
    /// The keypad digit key `5`.
    NumPad5,
    /// The keypad digit key `6`.
    NumPad6,
    /// The keypad digit key `7`.
    NumPad7,
    /// The keypad digit key `8`.
    NumPad8,
    /// The keypad digit key `9`.
    NumPad9,
    /// The keypad decimal point key.
    NumPadDot,
    /// The keypad divide key.
    NumPadSlash,
    /// The keypad multiply key.
    NumPadAsterisk,
    /// The keypad minus key.
    NumPadMinus,
    /// The keypad plus key.
    NumPadPlus,
    /// The keypad Enter key.
    NumPadEnter,
    /// The left Alt key.
    LeftAlt,
    /// The right Alt key.
    RightAlt,
    /// The left Command key.
    LeftSuper,
    /// The right Command key.
    RightSuper,
}

/// All host keys, in the order of the host key table.
pub const ALL: [HostKey; 106] = [
    HostKey::Key0,
    HostKey::Key1,
    HostKey::Key2,
    HostKey::Key3,
    HostKey::Key4,
    HostKey::Key5,
    HostKey::Key6,
    HostKey::Key7,
    HostKey::Key8,
    HostKey::Key9,
    HostKey::A,
    HostKey::B,
    HostKey::C,
    HostKey::D,
    HostKey::E,
    HostKey::F,
    HostKey::G,
    HostKey::H,
    HostKey::I,
    HostKey::J,
    HostKey::K,
    HostKey::L,
    HostKey::M,
    HostKey::N,
    HostKey::O,
    HostKey::P,
    HostKey::Q,
    HostKey::R,
    HostKey::S,
    HostKey::T,
    HostKey::U,
    HostKey::V,
    HostKey::W,
    HostKey::X,
    HostKey::Y,
    HostKey::Z,
    HostKey::F1,
    HostKey::F2,
    HostKey::F3,
    HostKey::F4,
    HostKey::F5,
    HostKey::F6,
    HostKey::F7,
    HostKey::F8,
    HostKey::F9,
    HostKey::F10,
    HostKey::F11,
    HostKey::F12,
    HostKey::F13,
    HostKey::F14,
    HostKey::F15,
    HostKey::Down,
    HostKey::Left,
    HostKey::Right,
    HostKey::Up,
    HostKey::Apostrophe,
    HostKey::Backquote,
    HostKey::Backslash,
    HostKey::Comma,
    HostKey::Equal,
    HostKey::LeftBracket,
    HostKey::Minus,
    HostKey::Period,
    HostKey::RightBracket,
    HostKey::Semicolon,
    HostKey::Slash,
    HostKey::Backspace,
    HostKey::Delete,
    HostKey::End,
    HostKey::Enter,
    HostKey::Escape,
    HostKey::Home,
    HostKey::Insert,
    HostKey::Menu,
    HostKey::PageDown,
    HostKey::PageUp,
    HostKey::Pause,
    HostKey::Space,
    HostKey::Tab,
    HostKey::NumLock,
    HostKey::CapsLock,
    HostKey::ScrollLock,
    HostKey::LeftShift,
    HostKey::RightShift,
    HostKey::LeftCtrl,
    HostKey::RightCtrl,
    HostKey::NumPad0,
    HostKey::NumPad1,
    HostKey::NumPad2,
    HostKey::NumPad3,
    HostKey::NumPad4,
    HostKey::NumPad5,
    HostKey::NumPad6,
    HostKey::NumPad7,
    HostKey::NumPad8,
    HostKey::NumPad9,
    HostKey::NumPadDot,
    HostKey::NumPadSlash,
    HostKey::NumPadAsterisk,
    HostKey::NumPadMinus,
    HostKey::NumPadPlus,
    HostKey::NumPadEnter,
    HostKey::LeftAlt,
    HostKey::RightAlt,
    HostKey::LeftSuper,
    HostKey::RightSuper,
];

/// One row of the host key table: the host key, its name, and its SDL2 scancode.
type Row = (HostKey, &'static str, Scancode);

/// The host key table: one row for each of the 106 host keys (REQ-009, REQ-098).
static TABLE: [Row; 106] = [
    (HostKey::Key0, "0", Scancode::Num0),
    (HostKey::Key1, "1", Scancode::Num1),
    (HostKey::Key2, "2", Scancode::Num2),
    (HostKey::Key3, "3", Scancode::Num3),
    (HostKey::Key4, "4", Scancode::Num4),
    (HostKey::Key5, "5", Scancode::Num5),
    (HostKey::Key6, "6", Scancode::Num6),
    (HostKey::Key7, "7", Scancode::Num7),
    (HostKey::Key8, "8", Scancode::Num8),
    (HostKey::Key9, "9", Scancode::Num9),
    (HostKey::A, "A", Scancode::A),
    (HostKey::B, "B", Scancode::B),
    (HostKey::C, "C", Scancode::C),
    (HostKey::D, "D", Scancode::D),
    (HostKey::E, "E", Scancode::E),
    (HostKey::F, "F", Scancode::F),
    (HostKey::G, "G", Scancode::G),
    (HostKey::H, "H", Scancode::H),
    (HostKey::I, "I", Scancode::I),
    (HostKey::J, "J", Scancode::J),
    (HostKey::K, "K", Scancode::K),
    (HostKey::L, "L", Scancode::L),
    (HostKey::M, "M", Scancode::M),
    (HostKey::N, "N", Scancode::N),
    (HostKey::O, "O", Scancode::O),
    (HostKey::P, "P", Scancode::P),
    (HostKey::Q, "Q", Scancode::Q),
    (HostKey::R, "R", Scancode::R),
    (HostKey::S, "S", Scancode::S),
    (HostKey::T, "T", Scancode::T),
    (HostKey::U, "U", Scancode::U),
    (HostKey::V, "V", Scancode::V),
    (HostKey::W, "W", Scancode::W),
    (HostKey::X, "X", Scancode::X),
    (HostKey::Y, "Y", Scancode::Y),
    (HostKey::Z, "Z", Scancode::Z),
    (HostKey::F1, "F1", Scancode::F1),
    (HostKey::F2, "F2", Scancode::F2),
    (HostKey::F3, "F3", Scancode::F3),
    (HostKey::F4, "F4", Scancode::F4),
    (HostKey::F5, "F5", Scancode::F5),
    (HostKey::F6, "F6", Scancode::F6),
    (HostKey::F7, "F7", Scancode::F7),
    (HostKey::F8, "F8", Scancode::F8),
    (HostKey::F9, "F9", Scancode::F9),
    (HostKey::F10, "F10", Scancode::F10),
    (HostKey::F11, "F11", Scancode::F11),
    (HostKey::F12, "F12", Scancode::F12),
    (HostKey::F13, "F13", Scancode::F13),
    (HostKey::F14, "F14", Scancode::F14),
    (HostKey::F15, "F15", Scancode::F15),
    (HostKey::Down, "Down", Scancode::Down),
    (HostKey::Left, "Left", Scancode::Left),
    (HostKey::Right, "Right", Scancode::Right),
    (HostKey::Up, "Up", Scancode::Up),
    (HostKey::Apostrophe, "Apostrophe", Scancode::Apostrophe),
    (HostKey::Backquote, "Backquote", Scancode::Grave),
    (HostKey::Backslash, "Backslash", Scancode::Backslash),
    (HostKey::Comma, "Comma", Scancode::Comma),
    (HostKey::Equal, "Equal", Scancode::Equals),
    (HostKey::LeftBracket, "LeftBracket", Scancode::LeftBracket),
    (HostKey::Minus, "Minus", Scancode::Minus),
    (HostKey::Period, "Period", Scancode::Period),
    (
        HostKey::RightBracket,
        "RightBracket",
        Scancode::RightBracket,
    ),
    (HostKey::Semicolon, "Semicolon", Scancode::Semicolon),
    (HostKey::Slash, "Slash", Scancode::Slash),
    (HostKey::Backspace, "Backspace", Scancode::Backspace),
    (HostKey::Delete, "Delete", Scancode::Delete),
    (HostKey::End, "End", Scancode::End),
    (HostKey::Enter, "Enter", Scancode::Return),
    (HostKey::Escape, "Escape", Scancode::Escape),
    (HostKey::Home, "Home", Scancode::Home),
    (HostKey::Insert, "Insert", Scancode::Insert),
    (HostKey::Menu, "Menu", Scancode::Application),
    (HostKey::PageDown, "PageDown", Scancode::PageDown),
    (HostKey::PageUp, "PageUp", Scancode::PageUp),
    (HostKey::Pause, "Pause", Scancode::Pause),
    (HostKey::Space, "Space", Scancode::Space),
    (HostKey::Tab, "Tab", Scancode::Tab),
    (HostKey::NumLock, "NumLock", Scancode::NumLockClear),
    (HostKey::CapsLock, "CapsLock", Scancode::CapsLock),
    (HostKey::ScrollLock, "ScrollLock", Scancode::ScrollLock),
    (HostKey::LeftShift, "LeftShift", Scancode::LShift),
    (HostKey::RightShift, "RightShift", Scancode::RShift),
    (HostKey::LeftCtrl, "LeftCtrl", Scancode::LCtrl),
    (HostKey::RightCtrl, "RightCtrl", Scancode::RCtrl),
    (HostKey::NumPad0, "NumPad0", Scancode::Kp0),
    (HostKey::NumPad1, "NumPad1", Scancode::Kp1),
    (HostKey::NumPad2, "NumPad2", Scancode::Kp2),
    (HostKey::NumPad3, "NumPad3", Scancode::Kp3),
    (HostKey::NumPad4, "NumPad4", Scancode::Kp4),
    (HostKey::NumPad5, "NumPad5", Scancode::Kp5),
    (HostKey::NumPad6, "NumPad6", Scancode::Kp6),
    (HostKey::NumPad7, "NumPad7", Scancode::Kp7),
    (HostKey::NumPad8, "NumPad8", Scancode::Kp8),
    (HostKey::NumPad9, "NumPad9", Scancode::Kp9),
    (HostKey::NumPadDot, "NumPadDot", Scancode::KpPeriod),
    (HostKey::NumPadSlash, "NumPadSlash", Scancode::KpDivide),
    (
        HostKey::NumPadAsterisk,
        "NumPadAsterisk",
        Scancode::KpMultiply,
    ),
    (HostKey::NumPadMinus, "NumPadMinus", Scancode::KpMinus),
    (HostKey::NumPadPlus, "NumPadPlus", Scancode::KpPlus),
    (HostKey::NumPadEnter, "NumPadEnter", Scancode::KpEnter),
    (HostKey::LeftAlt, "LeftAlt", Scancode::LAlt),
    (HostKey::RightAlt, "RightAlt", Scancode::RAlt),
    (HostKey::LeftSuper, "LeftSuper", Scancode::LGui),
    (HostKey::RightSuper, "RightSuper", Scancode::RGui),
];

impl HostKey {
    /// The name of the key in the key map file (REQ-098).
    #[must_use]
    pub fn name(self) -> &'static str {
        TABLE
            .iter()
            .find_map(|&(key, name, _)| (key == self).then_some(name))
            .unwrap_or_default()
    }

    /// The host key of the SDL2 `scancode`, or `None` when the key has no host key.
    #[must_use]
    pub fn from_scancode(scancode: Scancode) -> Option<Self> {
        TABLE
            .iter()
            .find_map(|&(key, _, code)| (code == scancode).then_some(key))
    }
}

#[cfg(test)]
mod tests {
    use super::{ALL, HostKey, TABLE};
    use sdl2::keyboard::Scancode;
    use std::collections::HashSet;

    /// The key map file names of the digit keys: `0` to `9` (REQ-098).
    const DIGIT_NAMES: [(HostKey, &str); 10] = [
        (HostKey::Key0, "0"),
        (HostKey::Key1, "1"),
        (HostKey::Key2, "2"),
        (HostKey::Key3, "3"),
        (HostKey::Key4, "4"),
        (HostKey::Key5, "5"),
        (HostKey::Key6, "6"),
        (HostKey::Key7, "7"),
        (HostKey::Key8, "8"),
        (HostKey::Key9, "9"),
    ];

    /// The SDL2 scancode names that differ from the host key variant names, in the table
    /// of `docs/design/sdl2-migration.md`, "Host keys".
    const SPECIAL_SCANCODES: [(HostKey, &str); 39] = [
        (HostKey::Key0, "Num0"),
        (HostKey::Key1, "Num1"),
        (HostKey::Key2, "Num2"),
        (HostKey::Key3, "Num3"),
        (HostKey::Key4, "Num4"),
        (HostKey::Key5, "Num5"),
        (HostKey::Key6, "Num6"),
        (HostKey::Key7, "Num7"),
        (HostKey::Key8, "Num8"),
        (HostKey::Key9, "Num9"),
        (HostKey::Enter, "Return"),
        (HostKey::Backquote, "Grave"),
        (HostKey::Equal, "Equals"),
        (HostKey::NumPad0, "Kp0"),
        (HostKey::NumPad1, "Kp1"),
        (HostKey::NumPad2, "Kp2"),
        (HostKey::NumPad3, "Kp3"),
        (HostKey::NumPad4, "Kp4"),
        (HostKey::NumPad5, "Kp5"),
        (HostKey::NumPad6, "Kp6"),
        (HostKey::NumPad7, "Kp7"),
        (HostKey::NumPad8, "Kp8"),
        (HostKey::NumPad9, "Kp9"),
        (HostKey::NumPadDot, "KpPeriod"),
        (HostKey::NumPadSlash, "KpDivide"),
        (HostKey::NumPadAsterisk, "KpMultiply"),
        (HostKey::NumPadMinus, "KpMinus"),
        (HostKey::NumPadPlus, "KpPlus"),
        (HostKey::NumPadEnter, "KpEnter"),
        (HostKey::LeftShift, "LShift"),
        (HostKey::RightShift, "RShift"),
        (HostKey::LeftCtrl, "LCtrl"),
        (HostKey::RightCtrl, "RCtrl"),
        (HostKey::LeftAlt, "LAlt"),
        (HostKey::RightAlt, "RAlt"),
        (HostKey::LeftSuper, "LGui"),
        (HostKey::RightSuper, "RGui"),
        (HostKey::Menu, "Application"),
        (HostKey::NumLock, "NumLockClear"),
    ];

    /// A sample of the scancodes that map to the host key with the name in the first
    /// column.
    const MAPPED_SCANCODES: [(HostKey, Scancode); 27] = [
        (HostKey::Key0, Scancode::Num0),
        (HostKey::Key9, Scancode::Num9),
        (HostKey::A, Scancode::A),
        (HostKey::F15, Scancode::F15),
        (HostKey::Up, Scancode::Up),
        (HostKey::Enter, Scancode::Return),
        (HostKey::Backquote, Scancode::Grave),
        (HostKey::Equal, Scancode::Equals),
        (HostKey::NumPad0, Scancode::Kp0),
        (HostKey::NumPad9, Scancode::Kp9),
        (HostKey::NumPadDot, Scancode::KpPeriod),
        (HostKey::NumPadSlash, Scancode::KpDivide),
        (HostKey::NumPadAsterisk, Scancode::KpMultiply),
        (HostKey::NumPadMinus, Scancode::KpMinus),
        (HostKey::NumPadPlus, Scancode::KpPlus),
        (HostKey::NumPadEnter, Scancode::KpEnter),
        (HostKey::LeftShift, Scancode::LShift),
        (HostKey::RightShift, Scancode::RShift),
        (HostKey::LeftCtrl, Scancode::LCtrl),
        (HostKey::RightCtrl, Scancode::RCtrl),
        (HostKey::LeftAlt, Scancode::LAlt),
        (HostKey::RightAlt, Scancode::RAlt),
        (HostKey::LeftSuper, Scancode::LGui),
        (HostKey::RightSuper, Scancode::RGui),
        (HostKey::Menu, Scancode::Application),
        (HostKey::NumLock, Scancode::NumLockClear),
        (HostKey::Pause, Scancode::Pause),
    ];

    /// Scancodes that have no host key.
    const UNMAPPED_SCANCODES: [Scancode; 4] = [
        Scancode::PrintScreen,
        Scancode::F24,
        Scancode::KpEquals,
        Scancode::Num,
    ];

    /// Every host key has a unique, non-empty name. The digit keys use `0` to `9` and
    /// every other key uses its variant name (REQ-098).
    ///
    /// Verifies REQ-009, REQ-098
    #[test]
    fn host_keys_have_unique_names() {
        let mut names = HashSet::new();
        for key in ALL {
            let name = key.name();
            assert!(!name.is_empty(), "{key:?} has an empty name");
            assert!(
                names.insert(name),
                "the name {name:?} is used more than once"
            );
        }
        assert_eq!(names.len(), ALL.len(), "one name for each host key");
        assert_eq!(TABLE.len(), ALL.len(), "one table row for each host key");
        for (key, name) in DIGIT_NAMES {
            assert_eq!(key.name(), name, "{key:?}");
        }
        for key in ALL {
            if !DIGIT_NAMES.iter().any(|&(digit, _)| digit == key) {
                assert_eq!(key.name(), format!("{key:?}"), "{key:?}");
            }
        }
    }

    /// Each host key maps to its SDL2 scancode and back. The scancodes in the table of
    /// `docs/design/sdl2-migration.md` map to the host keys, and a scancode with no host
    /// key gives `None`.
    ///
    /// Verifies REQ-009
    #[test]
    fn sdl_scancodes_map_to_host_keys() {
        for key in ALL {
            let scancode = TABLE
                .iter()
                .find_map(|&(table_key, _, code)| (table_key == key).then_some(code))
                .expect("the host key is in the table");
            assert_eq!(
                HostKey::from_scancode(scancode),
                Some(key),
                "{key:?} has the scancode {scancode:?}"
            );
        }
        for &(key, _, scancode) in &TABLE {
            let expected = SPECIAL_SCANCODES
                .iter()
                .find_map(|&(special_key, name)| (special_key == key).then_some(name));
            assert_eq!(
                format!("{scancode:?}"),
                expected.map_or_else(|| format!("{key:?}"), str::to_owned),
                "{key:?} has the scancode {scancode:?}"
            );
        }
        for (key, scancode) in MAPPED_SCANCODES {
            assert_eq!(
                HostKey::from_scancode(scancode),
                Some(key),
                "{scancode:?} maps to {key:?}"
            );
        }
        for scancode in UNMAPPED_SCANCODES {
            assert_eq!(HostKey::from_scancode(scancode), None, "{scancode:?}");
        }
        let scancodes: HashSet<_> = TABLE.iter().map(|&(_, _, code)| code).collect();
        assert_eq!(scancodes.len(), ALL.len(), "one scancode for each host key");
    }
}
