//! The host key map (REQ-009, REQ-010, REQ-017).
//!
//! Design: `docs/design/architecture.md`, "Key mapping". [`map_key`] is a pure function
//! from one host key to one [`Action`]. [`InputState::from_keys`] maps the set of host keys
//! that are down to the input of the machine.
//!
//! Letters, digits and punctuation type the same character as on a US host keyboard. For
//! digits and punctuation, the character decides the Atari SHIFT state: host Shift + `,`
//! types `<`, which is the unshifted Atari `<` key. For letters and for the other keys,
//! the Atari SHIFT state follows the host Shift keys.

use crate::controller::ControllerState;
use crate::host_key::HostKey;
use atari_core::JoystickState;
use atari_core::gtia::ConsoleKeys;
use atari_core::keyboard::{CONTROL, RETURN, SHIFT};

/// Atari key codes (REQ-523) that the map uses and that `atari_core::keyboard` does not
/// export yet.
mod code {
    /// The HELP key.
    pub(super) const HELP: u8 = 0x11;
    /// The ESC key.
    pub(super) const ESC: u8 = 0x1C;
    /// The SPACE bar.
    pub(super) const SPACE: u8 = 0x21;
    /// The inverse video key (Atari logo key).
    pub(super) const INVERSE: u8 = 0x27;
    /// The TAB key.
    pub(super) const TAB: u8 = 0x2C;
    /// The DELETE/BACK SPACE key.
    pub(super) const BACK_SPACE: u8 = 0x34;
    /// The CAPS key.
    pub(super) const CAPS: u8 = 0x3C;
}

/// A console key of GTIA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleKey {
    /// START.
    Start,
    /// SELECT.
    Select,
    /// OPTION.
    Option,
}

/// A switch of joystick 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stick {
    /// Up.
    Up,
    /// Down.
    Down,
    /// Left.
    Left,
    /// Right.
    Right,
    /// The trigger (fire button).
    Fire,
}

/// What one host key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// An Atari key of the keyboard matrix: the 6-bit key code, with [`SHIFT`] set when
    /// the Atari SHIFT key must be down.
    Key(u8),
    /// The Atari SHIFT key.
    Shift,
    /// The Atari CONTROL key.
    Control,
    /// The Atari BREAK key.
    Break,
    /// A console key.
    Console(ConsoleKey),
    /// The RESET key (warm reset).
    Reset,
    /// A switch of joystick 1.
    Joystick(Stick),
    /// Pause or continue the emulation.
    Pause,
    /// Cold reset (power off and on).
    ColdReset,
    /// Quit the frontend.
    Quit,
}

/// The host modifier keys that change the meaning of another key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    /// A host Shift key is down.
    pub shift: bool,
    /// A host Command key is down.
    pub command: bool,
}

/// Adds [`SHIFT`] to `code` when `shift` is true.
const fn shifted(code: u8, shift: bool) -> u8 {
    if shift { code | SHIFT } else { code }
}

/// A key whose character decides the Atari SHIFT state: `plain` without host Shift,
/// `with_shift` with host Shift. `None` is a character with no Atari key legend.
const fn character(plain: Option<u8>, with_shift: Option<u8>, shift: bool) -> Option<Action> {
    let code = if shift { with_shift } else { plain };
    match code {
        Some(code) => Some(Action::Key(code)),
        None => None,
    }
}

/// Maps a letter key to its Atari key code (REQ-523).
const fn letter_code(key: HostKey) -> Option<u8> {
    Some(match key {
        HostKey::A => 0x3F,
        HostKey::B => 0x15,
        HostKey::C => 0x12,
        HostKey::D => 0x3A,
        HostKey::E => 0x2A,
        HostKey::F => 0x38,
        HostKey::G => 0x3D,
        HostKey::H => 0x39,
        HostKey::I => 0x0D,
        HostKey::J => 0x01,
        HostKey::K => 0x05,
        HostKey::L => 0x00,
        HostKey::M => 0x25,
        HostKey::N => 0x23,
        HostKey::O => 0x08,
        HostKey::P => 0x0A,
        HostKey::Q => 0x2F,
        HostKey::R => 0x28,
        HostKey::S => 0x3E,
        HostKey::T => 0x2D,
        HostKey::U => 0x0B,
        HostKey::V => 0x10,
        HostKey::W => 0x2E,
        HostKey::X => 0x16,
        HostKey::Y => 0x2B,
        HostKey::Z => 0x17,
        _ => return None,
    })
}

/// Maps a digit or punctuation key of a US keyboard to the Atari `KBCODE` values of its
/// two characters: (without host Shift, with host Shift). The values come from the key
/// legends of REQ-523 (the same values as `keyboard::ascii_to_kbcode`, REQ-524).
const fn character_codes(key: HostKey) -> Option<(Option<u8>, Option<u8>)> {
    Some(match key {
        HostKey::Key1 => (Some(0x1F), Some(0x5F)),       // 1 !
        HostKey::Key2 => (Some(0x1E), Some(0x75)),       // 2 @
        HostKey::Key3 => (Some(0x1A), Some(0x5A)),       // 3 #
        HostKey::Key4 => (Some(0x18), Some(0x58)),       // 4 $
        HostKey::Key5 => (Some(0x1D), Some(0x5D)),       // 5 %
        HostKey::Key6 => (Some(0x1B), Some(0x47)),       // 6 ^
        HostKey::Key7 => (Some(0x33), Some(0x5B)),       // 7 &
        HostKey::Key8 => (Some(0x35), Some(0x07)),       // 8 *
        HostKey::Key9 => (Some(0x30), Some(0x70)),       // 9 (
        HostKey::Key0 => (Some(0x32), Some(0x72)),       // 0 )
        HostKey::Minus => (Some(0x0E), Some(0x4E)),      // - _
        HostKey::Equal => (Some(0x0F), Some(0x06)),      // = +
        HostKey::LeftBracket => (Some(0x60), None),      // [ {
        HostKey::RightBracket => (Some(0x62), None),     // ] }
        HostKey::Backslash => (Some(0x46), Some(0x4F)),  // \ |
        HostKey::Semicolon => (Some(0x02), Some(0x42)),  // ; :
        HostKey::Apostrophe => (Some(0x73), Some(0x5E)), // ' "
        HostKey::Comma => (Some(0x20), Some(0x36)),      // , <
        HostKey::Period => (Some(0x22), Some(0x37)),     // . >
        HostKey::Slash => (Some(0x26), Some(0x66)),      // / ?
        _ => return None,
    })
}

/// Maps a key that is not a character key and whose Atari SHIFT state follows the host
/// Shift keys to its Atari key code.
const fn special_code(key: HostKey) -> Option<u8> {
    Some(match key {
        HostKey::Space => code::SPACE,
        HostKey::Enter => RETURN,
        HostKey::Backspace => code::BACK_SPACE,
        HostKey::Tab => code::TAB,
        HostKey::Escape => code::ESC,
        HostKey::CapsLock => code::CAPS,
        HostKey::F1 => code::INVERSE,
        HostKey::F6 => code::HELP,
        _ => return None,
    })
}

/// Maps one host key to its action (the table in `docs/design/architecture.md`, "Key
/// mapping"). `mods` gives the host modifier keys that are down. Returns `None` for a host
/// key without an action.
#[must_use]
pub const fn map_key(key: HostKey, mods: Modifiers) -> Option<Action> {
    if let Some(code) = letter_code(key) {
        return Some(Action::Key(shifted(code, mods.shift)));
    }
    if let Some((plain, with_shift)) = character_codes(key) {
        return character(plain, with_shift, mods.shift);
    }
    if matches!(key, HostKey::Escape) && mods.command {
        return Some(Action::Quit);
    }
    if let Some(code) = special_code(key) {
        return Some(Action::Key(shifted(code, mods.shift)));
    }
    Some(match key {
        HostKey::LeftShift | HostKey::RightShift => Action::Shift,
        HostKey::LeftCtrl | HostKey::RightCtrl => Action::Control,
        HostKey::F2 => Action::Console(ConsoleKey::Start),
        HostKey::F3 => Action::Console(ConsoleKey::Select),
        HostKey::F4 => Action::Console(ConsoleKey::Option),
        HostKey::F5 => Action::Reset,
        HostKey::F7 => Action::Break,
        HostKey::F9 => Action::Pause,
        HostKey::F10 => Action::ColdReset,
        HostKey::Up => Action::Joystick(Stick::Up),
        HostKey::Down => Action::Joystick(Stick::Down),
        HostKey::Left => Action::Joystick(Stick::Left),
        HostKey::Right => Action::Joystick(Stick::Right),
        HostKey::LeftAlt => Action::Joystick(Stick::Fire),
        _ => return None,
    })
}

/// The input of the machine for one frame, made from the host keys that are down.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per host key or key group"
)]
pub struct InputState {
    /// The Atari key that is pressed, as a `KBCODE` value with the SHIFT and CONTROL bits.
    pub key: Option<u8>,
    /// All Atari keys (with the SHIFT and CONTROL bits) whose host keys are down.
    pub held: Vec<u8>,
    /// A host Shift key is down.
    pub shift: bool,
    /// A host Control key is down.
    pub control: bool,
    /// The BREAK key is down.
    pub break_key: bool,
    /// The console keys.
    pub console: ConsoleKeys,
    /// Joystick 1.
    pub joystick: JoystickState,
    /// Joystick 2.
    pub joystick2: JoystickState,
    /// The RESET key is down.
    pub reset: bool,
    /// The cold reset key is down.
    pub cold_reset: bool,
    /// The pause key is down.
    pub pause: bool,
    /// The quit combination is down.
    pub quit: bool,
}

impl InputState {
    /// Maps the host keys that are down, with no game controller input.
    #[must_use]
    pub fn from_keys(keys: &[HostKey], previous: &Self) -> Self {
        Self::from_input(keys, &[ControllerState::default(); 2], previous)
    }

    /// Maps the host keys and the two game controllers that are down. `previous` is the
    /// state of the last frame: when two Atari keys are down, a key that went down in this
    /// frame wins, so that fast typing with overlapping keys gives each key.
    #[must_use]
    pub fn from_input(
        keys: &[HostKey],
        controllers: &[ControllerState; 2],
        previous: &Self,
    ) -> Self {
        let mods = Modifiers {
            shift: keys
                .iter()
                .any(|k| matches!(k, HostKey::LeftShift | HostKey::RightShift)),
            command: keys
                .iter()
                .any(|k| matches!(k, HostKey::LeftSuper | HostKey::RightSuper)),
        };
        let mut state = Self {
            shift: mods.shift,
            ..Self::default()
        };
        for &key in keys {
            match map_key(key, mods) {
                Some(Action::Key(code)) => state.held.push(code),
                Some(Action::Control) => state.control = true,
                Some(Action::Break) => state.break_key = true,
                Some(Action::Console(ConsoleKey::Start)) => state.console.start = true,
                Some(Action::Console(ConsoleKey::Select)) => state.console.select = true,
                Some(Action::Console(ConsoleKey::Option)) => state.console.option = true,
                Some(Action::Reset) => state.reset = true,
                Some(Action::Joystick(stick)) => state.set_stick(stick),
                Some(Action::Pause) => state.pause = true,
                Some(Action::ColdReset) => state.cold_reset = true,
                Some(Action::Quit) => state.quit = true,
                Some(Action::Shift) | None => {}
            }
        }
        if state.control {
            for code in &mut state.held {
                *code |= CONTROL;
            }
        }
        state.key = state
            .held
            .iter()
            .rev()
            .copied()
            .find(|code| !previous.held.contains(code))
            .or_else(|| previous.key.filter(|code| state.held.contains(code)))
            .or_else(|| state.held.first().copied());
        merge_controller(&mut state.joystick, controllers[0]);
        merge_controller(&mut state.joystick2, controllers[1]);
        state
    }

    /// Sets one switch of joystick 1.
    const fn set_stick(&mut self, stick: Stick) {
        match stick {
            Stick::Up => self.joystick.up = true,
            Stick::Down => self.joystick.down = true,
            Stick::Left => self.joystick.left = true,
            Stick::Right => self.joystick.right = true,
            Stick::Fire => self.joystick.fire = true,
        }
    }
}

/// Merges the switches of one controller into a joystick (REQ-010).
const fn merge_controller(stick: &mut JoystickState, controller: ControllerState) {
    stick.up |= controller.up;
    stick.down |= controller.down;
    stick.left |= controller.left;
    stick.right |= controller.right;
    stick.fire |= controller.fire;
}

#[cfg(test)]
mod tests {
    use super::{Action, ConsoleKey, HostKey, InputState, Modifiers, Stick, map_key};
    use crate::controller::ControllerState;
    use atari_core::JoystickState;
    use atari_core::keyboard::{CONTROL, RETURN, SHIFT};

    /// No host modifier.
    const NONE: Modifiers = Modifiers {
        shift: false,
        command: false,
    };
    /// Host Shift down.
    const SHIFTED: Modifiers = Modifiers {
        shift: true,
        command: false,
    };
    /// Host Command down.
    const COMMAND: Modifiers = Modifiers {
        shift: false,
        command: true,
    };

    /// The 54 keys of the 65XE keyboard (REQ-523, own copy of the table).
    ///
    /// When `atari_core::keyboard::KEYS` exists (WP-3), the test uses it instead.
    const ATARI_KEYS: [(u8, &str); 54] = [
        (0x00, "L"),
        (0x01, "J"),
        (0x02, ";"),
        (0x05, "K"),
        (0x06, "+"),
        (0x07, "*"),
        (0x08, "O"),
        (0x0A, "P"),
        (0x0B, "U"),
        (0x0C, "RETURN"),
        (0x0D, "I"),
        (0x0E, "-"),
        (0x0F, "="),
        (0x10, "V"),
        (0x11, "HELP"),
        (0x12, "C"),
        (0x15, "B"),
        (0x16, "X"),
        (0x17, "Z"),
        (0x18, "4"),
        (0x1A, "3"),
        (0x1B, "6"),
        (0x1C, "ESC"),
        (0x1D, "5"),
        (0x1E, "2"),
        (0x1F, "1"),
        (0x20, ","),
        (0x21, "SPACE"),
        (0x22, "."),
        (0x23, "N"),
        (0x25, "M"),
        (0x26, "/"),
        (0x27, "INVERSE"),
        (0x28, "R"),
        (0x2A, "E"),
        (0x2B, "Y"),
        (0x2C, "TAB"),
        (0x2D, "T"),
        (0x2E, "W"),
        (0x2F, "Q"),
        (0x30, "9"),
        (0x32, "0"),
        (0x33, "7"),
        (0x34, "BACK SPACE"),
        (0x35, "8"),
        (0x36, "<"),
        (0x37, ">"),
        (0x38, "F"),
        (0x39, "H"),
        (0x3A, "D"),
        (0x3C, "CAPS"),
        (0x3D, "G"),
        (0x3E, "S"),
        (0x3F, "A"),
    ];

    /// All host keys that the map can see.
    const HOST_KEYS: [HostKey; 106] = [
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

    /// Table row "Letters, digits, punctuation": the host key, the host modifiers, the
    /// character of a US host keyboard and the Atari `KBCODE` of the same character
    /// (REQ-524, with SHIFT where the Atari key needs it).
    const CHARACTERS: [(HostKey, Modifiers, char, u8); 66] = [
        (HostKey::A, NONE, 'a', 0x3F),
        (HostKey::B, NONE, 'b', 0x15),
        (HostKey::C, NONE, 'c', 0x12),
        (HostKey::D, NONE, 'd', 0x3A),
        (HostKey::E, NONE, 'e', 0x2A),
        (HostKey::F, NONE, 'f', 0x38),
        (HostKey::G, NONE, 'g', 0x3D),
        (HostKey::H, NONE, 'h', 0x39),
        (HostKey::I, NONE, 'i', 0x0D),
        (HostKey::J, NONE, 'j', 0x01),
        (HostKey::K, NONE, 'k', 0x05),
        (HostKey::L, NONE, 'l', 0x00),
        (HostKey::M, NONE, 'm', 0x25),
        (HostKey::N, NONE, 'n', 0x23),
        (HostKey::O, NONE, 'o', 0x08),
        (HostKey::P, NONE, 'p', 0x0A),
        (HostKey::Q, NONE, 'q', 0x2F),
        (HostKey::R, NONE, 'r', 0x28),
        (HostKey::S, NONE, 's', 0x3E),
        (HostKey::T, NONE, 't', 0x2D),
        (HostKey::U, NONE, 'u', 0x0B),
        (HostKey::V, NONE, 'v', 0x10),
        (HostKey::W, NONE, 'w', 0x2E),
        (HostKey::X, NONE, 'x', 0x16),
        (HostKey::Y, NONE, 'y', 0x2B),
        (HostKey::Z, NONE, 'z', 0x17),
        (HostKey::Key1, NONE, '1', 0x1F),
        (HostKey::Key2, NONE, '2', 0x1E),
        (HostKey::Key3, NONE, '3', 0x1A),
        (HostKey::Key4, NONE, '4', 0x18),
        (HostKey::Key5, NONE, '5', 0x1D),
        (HostKey::Key6, NONE, '6', 0x1B),
        (HostKey::Key7, NONE, '7', 0x33),
        (HostKey::Key8, NONE, '8', 0x35),
        (HostKey::Key9, NONE, '9', 0x30),
        (HostKey::Key0, NONE, '0', 0x32),
        (HostKey::Key1, SHIFTED, '!', 0x5F),
        (HostKey::Key2, SHIFTED, '@', 0x75),
        (HostKey::Key3, SHIFTED, '#', 0x5A),
        (HostKey::Key4, SHIFTED, '$', 0x58),
        (HostKey::Key5, SHIFTED, '%', 0x5D),
        (HostKey::Key6, SHIFTED, '^', 0x47),
        (HostKey::Key7, SHIFTED, '&', 0x5B),
        (HostKey::Key8, SHIFTED, '*', 0x07),
        (HostKey::Key9, SHIFTED, '(', 0x70),
        (HostKey::Key0, SHIFTED, ')', 0x72),
        (HostKey::Minus, NONE, '-', 0x0E),
        (HostKey::Minus, SHIFTED, '_', 0x4E),
        (HostKey::Equal, NONE, '=', 0x0F),
        (HostKey::Equal, SHIFTED, '+', 0x06),
        (HostKey::LeftBracket, NONE, '[', 0x60),
        (HostKey::RightBracket, NONE, ']', 0x62),
        (HostKey::Backslash, NONE, '\\', 0x46),
        (HostKey::Backslash, SHIFTED, '|', 0x4F),
        (HostKey::Semicolon, NONE, ';', 0x02),
        (HostKey::Semicolon, SHIFTED, ':', 0x42),
        (HostKey::Apostrophe, NONE, '\'', 0x73),
        (HostKey::Apostrophe, SHIFTED, '"', 0x5E),
        (HostKey::Comma, NONE, ',', 0x20),
        (HostKey::Comma, SHIFTED, '<', 0x36),
        (HostKey::Period, NONE, '.', 0x22),
        (HostKey::Period, SHIFTED, '>', 0x37),
        (HostKey::Slash, NONE, '/', 0x26),
        (HostKey::Slash, SHIFTED, '?', 0x66),
        (HostKey::Space, NONE, ' ', 0x21),
        (HostKey::A, SHIFTED, 'A', 0x7F),
    ];

    /// Each row of the key table in `docs/design/architecture.md` gives its Atari key.
    ///
    /// Verifies REQ-009
    #[test]
    fn every_table_entry_maps() {
        for (key, mods, ch, kbcode) in CHARACTERS {
            assert_eq!(
                map_key(key, mods),
                Some(Action::Key(kbcode)),
                "{key:?} (shift {}) types {ch:?}",
                mods.shift
            );
        }
        for (key, mods) in [
            (HostKey::LeftBracket, SHIFTED),
            (HostKey::RightBracket, SHIFTED),
            (HostKey::Backquote, NONE),
            (HostKey::Backquote, SHIFTED),
        ] {
            assert_eq!(map_key(key, mods), None, "{key:?} has no Atari legend");
        }

        let rows: [(HostKey, Action); 23] = [
            (HostKey::Enter, Action::Key(RETURN)),
            (HostKey::Backspace, Action::Key(0x34)),
            (HostKey::Tab, Action::Key(0x2C)),
            (HostKey::Escape, Action::Key(0x1C)),
            (HostKey::LeftShift, Action::Shift),
            (HostKey::RightShift, Action::Shift),
            (HostKey::LeftCtrl, Action::Control),
            (HostKey::RightCtrl, Action::Control),
            (HostKey::CapsLock, Action::Key(0x3C)),
            (HostKey::F1, Action::Key(0x27)),
            (HostKey::F2, Action::Console(ConsoleKey::Start)),
            (HostKey::F3, Action::Console(ConsoleKey::Select)),
            (HostKey::F4, Action::Console(ConsoleKey::Option)),
            (HostKey::F5, Action::Reset),
            (HostKey::F6, Action::Key(0x11)),
            (HostKey::F7, Action::Break),
            (HostKey::F9, Action::Pause),
            (HostKey::F10, Action::ColdReset),
            (HostKey::Up, Action::Joystick(Stick::Up)),
            (HostKey::Down, Action::Joystick(Stick::Down)),
            (HostKey::Left, Action::Joystick(Stick::Left)),
            (HostKey::Right, Action::Joystick(Stick::Right)),
            (HostKey::LeftAlt, Action::Joystick(Stick::Fire)),
        ];
        for (key, action) in rows {
            assert_eq!(map_key(key, NONE), Some(action), "{key:?}");
        }
        assert_eq!(
            map_key(HostKey::Escape, COMMAND),
            Some(Action::Quit),
            "Command + Escape"
        );
        // The non-character keys keep the host Shift state (for example Shift + DELETE).
        assert_eq!(
            map_key(HostKey::Backspace, SHIFTED),
            Some(Action::Key(0x34 | SHIFT)),
            "Shift + Backspace"
        );
    }

    /// Each key of the 65XE keyboard, and SHIFT, CONTROL, BREAK, START, SELECT, OPTION and
    /// RESET, has at least one host key.
    ///
    /// Verifies REQ-009
    #[test]
    fn every_atari_key_has_a_host_key() {
        let mut actions = Vec::new();
        for key in HOST_KEYS {
            for mods in [NONE, SHIFTED] {
                actions.extend(map_key(key, mods));
            }
        }
        for (code, name) in ATARI_KEYS {
            assert!(
                actions
                    .iter()
                    .any(|a| matches!(a, Action::Key(c) if c & 0x3F == code)),
                "no host key for the Atari key {name} (${code:02X})"
            );
        }
        for action in [
            Action::Shift,
            Action::Control,
            Action::Break,
            Action::Console(ConsoleKey::Start),
            Action::Console(ConsoleKey::Select),
            Action::Console(ConsoleKey::Option),
            Action::Reset,
        ] {
            assert!(actions.contains(&action), "no host key for {action:?}");
        }
        for action in &actions {
            if let Action::Key(code) = action {
                assert!(
                    ATARI_KEYS.iter().any(|&(c, _)| c == code & 0x3F),
                    "${code:02X} is not a 65XE key"
                );
                assert_eq!(code & CONTROL, 0, "map_key never sets CONTROL");
            }
        }
    }

    /// The arrow keys give the joystick 1 directions and Left Alt the trigger.
    ///
    /// Verifies REQ-010
    #[test]
    fn joystick_keys() {
        for (key, stick) in [
            (HostKey::Up, Stick::Up),
            (HostKey::Down, Stick::Down),
            (HostKey::Left, Stick::Left),
            (HostKey::Right, Stick::Right),
            (HostKey::LeftAlt, Stick::Fire),
        ] {
            assert_eq!(map_key(key, NONE), Some(Action::Joystick(stick)), "{key:?}");
        }
        let state = InputState::from_keys(&[HostKey::Up, HostKey::Left], &InputState::default());
        assert_eq!(
            state.joystick,
            JoystickState {
                up: true,
                left: true,
                ..JoystickState::default()
            },
            "Up and Left held"
        );
        let state = InputState::from_keys(
            &[HostKey::Down, HostKey::Right, HostKey::LeftAlt],
            &InputState::default(),
        );
        assert_eq!(
            state.joystick,
            JoystickState {
                down: true,
                right: true,
                fire: true,
                ..JoystickState::default()
            },
            "Down, Right and Left Alt held"
        );
        assert_eq!(state.key, None, "no Atari key");
    }

    /// F9 gives Pause, F10 Cold reset and Command + Escape Quit.
    ///
    /// Verifies REQ-017
    #[test]
    fn control_keys() {
        assert_eq!(map_key(HostKey::F9, NONE), Some(Action::Pause), "F9");
        assert_eq!(map_key(HostKey::F10, NONE), Some(Action::ColdReset), "F10");
        assert_eq!(
            map_key(HostKey::Escape, COMMAND),
            Some(Action::Quit),
            "Command + Escape"
        );
        assert_eq!(
            map_key(HostKey::Escape, NONE),
            Some(Action::Key(0x1C)),
            "Escape alone is ESC"
        );
        let none = InputState::default();
        for (keys, expected) in [
            (
                vec![HostKey::F9],
                InputState {
                    pause: true,
                    ..InputState::default()
                },
            ),
            (
                vec![HostKey::F10],
                InputState {
                    cold_reset: true,
                    ..InputState::default()
                },
            ),
            (
                vec![HostKey::RightSuper, HostKey::Escape],
                InputState {
                    quit: true,
                    ..InputState::default()
                },
            ),
            (
                vec![HostKey::F5, HostKey::F7],
                InputState {
                    reset: true,
                    break_key: true,
                    ..InputState::default()
                },
            ),
        ] {
            assert_eq!(InputState::from_keys(&keys, &none), expected, "{keys:?}");
        }
    }

    #[test]
    fn modifiers_reach_the_key_code() {
        let none = InputState::default();
        let state = InputState::from_keys(&[HostKey::LeftCtrl, HostKey::Comma], &none);
        assert_eq!(state.key, Some(0x20 | CONTROL), "Control + ,");
        assert!(state.control, "control");
        let state = InputState::from_keys(&[HostKey::RightShift, HostKey::A], &none);
        assert_eq!(state.key, Some(0x3F | SHIFT), "Shift + A");
        assert!(state.shift, "shift");
        let state = InputState::from_keys(&[HostKey::LeftShift, HostKey::Comma], &none);
        assert_eq!(state.key, Some(0x36), "Shift + , types the unshifted < key");
        let state = InputState::from_keys(&[HostKey::F2, HostKey::F3, HostKey::F4], &none);
        assert!(
            state.console.start && state.console.select && state.console.option,
            "console keys"
        );
    }

    #[test]
    fn newest_key_wins() {
        let a = InputState::from_keys(&[HostKey::A], &InputState::default());
        assert_eq!(a.key, Some(0x3F), "A");
        let ab = InputState::from_keys(&[HostKey::A, HostKey::B], &a);
        assert_eq!(ab.key, Some(0x15), "B went down after A");
        let ab2 = InputState::from_keys(&[HostKey::A, HostKey::B], &ab);
        assert_eq!(ab2.key, Some(0x15), "B stays while both are held");
        let a2 = InputState::from_keys(&[HostKey::A], &ab2);
        assert_eq!(a2.key, Some(0x3F), "A again after B goes up");
        let both = InputState::from_keys(&[HostKey::A, HostKey::B], &InputState::default());
        assert_eq!(both.key, Some(0x15), "two new keys: the last one");
        let held = InputState {
            held: vec![0x3F, 0x15],
            ..InputState::default()
        };
        let first = InputState::from_keys(&[HostKey::A, HostKey::B], &held);
        assert_eq!(
            first.key,
            Some(0x3F),
            "no new key, no previous key: the first"
        );
        let none = InputState::from_keys(&[], &a);
        assert_eq!(none.key, None, "all keys up");
    }

    /// The controller in slot 1 gives joystick 1 switches, the controller in slot 2 gives
    /// joystick 2 switches, and a host key and a controller switch can set the same joystick.
    ///
    /// Verifies REQ-010
    #[test]
    fn controller_and_keys_map_two_joysticks() {
        let previous = InputState::default();
        let mut first = ControllerState::default();
        first.up = true;
        first.fire = true;
        let mut second = ControllerState::default();
        second.down = true;
        second.right = true;
        let controllers = [first, second];
        let state = InputState::from_input(&[], &controllers, &previous);
        assert_eq!(
            state.joystick,
            JoystickState {
                up: true,
                fire: true,
                ..JoystickState::default()
            },
            "slot 1 gives joystick 1"
        );
        assert_eq!(
            state.joystick2,
            JoystickState {
                down: true,
                right: true,
                ..JoystickState::default()
            },
            "slot 2 gives joystick 2"
        );
        let state = InputState::from_input(&[HostKey::Left], &controllers, &previous);
        assert_eq!(
            state.joystick,
            JoystickState {
                up: true,
                left: true,
                fire: true,
                ..JoystickState::default()
            },
            "the host key merges with the controller on joystick 1"
        );
        assert_eq!(
            state.joystick2,
            JoystickState {
                down: true,
                right: true,
                ..JoystickState::default()
            },
            "the host key changes no switch of joystick 2"
        );
        let empty = [ControllerState::default(); 2];
        let state = InputState::from_input(&[HostKey::Right, HostKey::LeftAlt], &empty, &previous);
        assert_eq!(
            state.joystick,
            JoystickState {
                right: true,
                fire: true,
                ..JoystickState::default()
            },
            "host keys still give joystick 1"
        );
        assert_eq!(
            state.joystick2,
            JoystickState::default(),
            "no joystick 2 input"
        );
    }
}
