//! The key map file parser and the host and target names (REQ-098).
//!
//! Design: `docs/design/architecture.md`, "Key map file". A binding is one line
//! `<host-key> = <target>`. Names are compared as ASCII without case.

use core::error::Error;
use core::fmt;
use core::str;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use atari_core::keyboard::KEYS;
use minifb::Key;

use super::{Binding, KeyMap, Stick, Target};
use crate::error::FrontendError;

/// A line error in a key map file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapError {
    /// The line number from 1.
    pub line: usize,
    /// The error message.
    pub message: String,
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl Error for MapError {}

/// The non-modifier host keys and their names (REQ-098 criterion 3).
const HOST_NAMES: &[(Key, &str)] = &[
    (Key::Key0, "0"),
    (Key::Key1, "1"),
    (Key::Key2, "2"),
    (Key::Key3, "3"),
    (Key::Key4, "4"),
    (Key::Key5, "5"),
    (Key::Key6, "6"),
    (Key::Key7, "7"),
    (Key::Key8, "8"),
    (Key::Key9, "9"),
    (Key::A, "A"),
    (Key::B, "B"),
    (Key::C, "C"),
    (Key::D, "D"),
    (Key::E, "E"),
    (Key::F, "F"),
    (Key::G, "G"),
    (Key::H, "H"),
    (Key::I, "I"),
    (Key::J, "J"),
    (Key::K, "K"),
    (Key::L, "L"),
    (Key::M, "M"),
    (Key::N, "N"),
    (Key::O, "O"),
    (Key::P, "P"),
    (Key::Q, "Q"),
    (Key::R, "R"),
    (Key::S, "S"),
    (Key::T, "T"),
    (Key::U, "U"),
    (Key::V, "V"),
    (Key::W, "W"),
    (Key::X, "X"),
    (Key::Y, "Y"),
    (Key::Z, "Z"),
    (Key::F1, "F1"),
    (Key::F2, "F2"),
    (Key::F3, "F3"),
    (Key::F4, "F4"),
    (Key::F5, "F5"),
    (Key::F6, "F6"),
    (Key::F7, "F7"),
    (Key::F8, "F8"),
    (Key::F9, "F9"),
    (Key::F10, "F10"),
    (Key::F11, "F11"),
    (Key::F12, "F12"),
    (Key::F13, "F13"),
    (Key::F14, "F14"),
    (Key::F15, "F15"),
    (Key::Down, "Down"),
    (Key::Left, "Left"),
    (Key::Right, "Right"),
    (Key::Up, "Up"),
    (Key::Apostrophe, "Apostrophe"),
    (Key::Backquote, "Backquote"),
    (Key::Backslash, "Backslash"),
    (Key::Comma, "Comma"),
    (Key::Equal, "Equal"),
    (Key::LeftBracket, "LeftBracket"),
    (Key::Minus, "Minus"),
    (Key::Period, "Period"),
    (Key::RightBracket, "RightBracket"),
    (Key::Semicolon, "Semicolon"),
    (Key::Slash, "Slash"),
    (Key::Backspace, "Backspace"),
    (Key::Delete, "Delete"),
    (Key::End, "End"),
    (Key::Enter, "Enter"),
    (Key::Escape, "Escape"),
    (Key::Home, "Home"),
    (Key::Insert, "Insert"),
    (Key::Menu, "Menu"),
    (Key::PageDown, "PageDown"),
    (Key::PageUp, "PageUp"),
    (Key::Pause, "Pause"),
    (Key::Space, "Space"),
    (Key::Tab, "Tab"),
    (Key::NumLock, "NumLock"),
    (Key::CapsLock, "CapsLock"),
    (Key::ScrollLock, "ScrollLock"),
    (Key::NumPad0, "NumPad0"),
    (Key::NumPad1, "NumPad1"),
    (Key::NumPad2, "NumPad2"),
    (Key::NumPad3, "NumPad3"),
    (Key::NumPad4, "NumPad4"),
    (Key::NumPad5, "NumPad5"),
    (Key::NumPad6, "NumPad6"),
    (Key::NumPad7, "NumPad7"),
    (Key::NumPad8, "NumPad8"),
    (Key::NumPad9, "NumPad9"),
    (Key::NumPadDot, "NumPadDot"),
    (Key::NumPadSlash, "NumPadSlash"),
    (Key::NumPadAsterisk, "NumPadAsterisk"),
    (Key::NumPadMinus, "NumPadMinus"),
    (Key::NumPadPlus, "NumPadPlus"),
    (Key::NumPadEnter, "NumPadEnter"),
    (Key::LeftAlt, "LeftAlt"),
    (Key::RightAlt, "RightAlt"),
];

/// The host modifier keys that have no host key name (REQ-098 criterion 5).
const HOST_MODIFIERS: [&str; 6] = [
    "LeftShift",
    "RightShift",
    "LeftCtrl",
    "RightCtrl",
    "LeftSuper",
    "RightSuper",
];

/// The target names that the frontend does not let a map change (REQ-098 criterion 5).
const FIXED_TARGETS: [&str; 7] = [
    "START",
    "SELECT",
    "OPTION",
    "RESET",
    "PAUSE",
    "COLD RESET",
    "QUIT",
];

/// The joystick target names.
const JOYSTICK_TARGETS: [(&str, Stick); 5] = [
    ("JOYSTICK UP", Stick::Up),
    ("JOYSTICK DOWN", Stick::Down),
    ("JOYSTICK LEFT", Stick::Left),
    ("JOYSTICK RIGHT", Stick::Right),
    ("JOYSTICK FIRE", Stick::Fire),
];

/// Reads and parses the key map file at `path`.
///
/// # Errors
///
/// [`FrontendError::Read`] when the file cannot be read, and [`FrontendError::KeyMap`]
/// when the file is not UTF-8 or has a line error.
pub fn load(path: &Path) -> Result<KeyMap, FrontendError> {
    let bytes = fs::read(path).map_err(|source| FrontendError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let text = str::from_utf8(&bytes).map_err(|_error| FrontendError::KeyMap {
        path: path.to_path_buf(),
        line: None,
        message: "the file is not UTF-8".to_owned(),
    })?;
    KeyMap::parse(text).map_err(|error| FrontendError::KeyMap {
        path: path.to_path_buf(),
        line: Some(error.line),
        message: error.message,
    })
}

/// Reads the key map file of `path`, or gives the default map when there is no file.
///
/// # Errors
///
/// The errors of [`load`].
pub fn load_option(path: Option<&Path>) -> Result<KeyMap, FrontendError> {
    path.map_or_else(|| Ok(KeyMap::default()), load)
}

/// Parses the text of a key map file (REQ-098).
///
/// # Errors
///
/// A [`MapError`] with the line number from 1 and the message of the first bad line.
pub(super) fn parse(text: &str) -> Result<KeyMap, MapError> {
    let mut overrides = BTreeMap::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let content = raw.split_once('#').map_or(raw, |(before, _)| before).trim();
        if content.is_empty() {
            continue;
        }
        let error = |message: String| MapError { line, message };
        let (host_text, target_text) = content
            .split_once('=')
            .ok_or_else(|| error("expected <host-key> = <target>".to_owned()))?;
        let host_text = host_text.trim();
        let target_text = target_text.trim();
        if host_text.is_empty() || target_text.is_empty() {
            return Err(error("expected <host-key> = <target>".to_owned()));
        }
        let host = parse_host(host_text).map_err(error)?;
        let target = parse_target(target_text).map_err(error)?;
        if overrides.insert(host, target).is_some() {
            return Err(error(format!("duplicate host key {host_text}")));
        }
    }
    Ok(KeyMap { overrides })
}

/// Parses a host key name.
///
/// # Errors
///
/// The message of the error for a modifier key or an unknown name.
fn parse_host(name: &str) -> Result<Key, String> {
    if HOST_MODIFIERS
        .iter()
        .any(|modifier| modifier.eq_ignore_ascii_case(name))
    {
        return Err(format!("{name} is not a host key"));
    }
    HOST_NAMES
        .iter()
        .find(|(_, host)| host.eq_ignore_ascii_case(name))
        .map(|&(key, _)| key)
        .ok_or_else(|| format!("unknown host key {name}"))
}

/// Parses a target name.
///
/// # Errors
///
/// The message of the error for a fixed target or an unknown name.
fn parse_target(name: &str) -> Result<Binding, String> {
    if name.eq_ignore_ascii_case("NONE") {
        return Ok(Binding::None);
    }
    if name.eq_ignore_ascii_case("SHIFT") {
        return Ok(Binding::Action(Target::Shift));
    }
    if name.eq_ignore_ascii_case("CONTROL") {
        return Ok(Binding::Action(Target::Control));
    }
    if name.eq_ignore_ascii_case("BREAK") {
        return Ok(Binding::Action(Target::Break));
    }
    if let Some(&(_, stick)) = JOYSTICK_TARGETS
        .iter()
        .find(|(target, _)| target.eq_ignore_ascii_case(name))
    {
        return Ok(Binding::Action(Target::Joystick(stick)));
    }
    if let Some(&(code, _)) = KEYS
        .iter()
        .find(|(_, target)| target.eq_ignore_ascii_case(name))
    {
        return Ok(Binding::Action(Target::Key(code)));
    }
    if FIXED_TARGETS
        .iter()
        .any(|target| target.eq_ignore_ascii_case(name))
    {
        return Err(format!("{name} is not remappable"));
    }
    Err(format!("unknown target {name}"))
}

#[cfg(test)]
mod tests {
    use atari_core::keyboard::KEYS;
    use minifb::Key;

    use super::{FIXED_TARGETS, HOST_MODIFIERS, HOST_NAMES, MapError};
    use crate::keymap::{Binding, KeyMap, Stick, Target};

    /// All non-modifier host keys that the frontend can receive (REQ-098 criterion 3).
    const ALL_HOST_KEYS: [Key; 100] = [
        Key::Key0,
        Key::Key1,
        Key::Key2,
        Key::Key3,
        Key::Key4,
        Key::Key5,
        Key::Key6,
        Key::Key7,
        Key::Key8,
        Key::Key9,
        Key::A,
        Key::B,
        Key::C,
        Key::D,
        Key::E,
        Key::F,
        Key::G,
        Key::H,
        Key::I,
        Key::J,
        Key::K,
        Key::L,
        Key::M,
        Key::N,
        Key::O,
        Key::P,
        Key::Q,
        Key::R,
        Key::S,
        Key::T,
        Key::U,
        Key::V,
        Key::W,
        Key::X,
        Key::Y,
        Key::Z,
        Key::F1,
        Key::F2,
        Key::F3,
        Key::F4,
        Key::F5,
        Key::F6,
        Key::F7,
        Key::F8,
        Key::F9,
        Key::F10,
        Key::F11,
        Key::F12,
        Key::F13,
        Key::F14,
        Key::F15,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Apostrophe,
        Key::Backquote,
        Key::Backslash,
        Key::Comma,
        Key::Equal,
        Key::LeftBracket,
        Key::Minus,
        Key::Period,
        Key::RightBracket,
        Key::Semicolon,
        Key::Slash,
        Key::Backspace,
        Key::Delete,
        Key::End,
        Key::Enter,
        Key::Escape,
        Key::Home,
        Key::Insert,
        Key::Menu,
        Key::PageDown,
        Key::PageUp,
        Key::Pause,
        Key::Space,
        Key::Tab,
        Key::NumLock,
        Key::CapsLock,
        Key::ScrollLock,
        Key::NumPad0,
        Key::NumPad1,
        Key::NumPad2,
        Key::NumPad3,
        Key::NumPad4,
        Key::NumPad5,
        Key::NumPad6,
        Key::NumPad7,
        Key::NumPad8,
        Key::NumPad9,
        Key::NumPadDot,
        Key::NumPadSlash,
        Key::NumPadAsterisk,
        Key::NumPadMinus,
        Key::NumPadPlus,
        Key::NumPadEnter,
        Key::LeftAlt,
        Key::RightAlt,
    ];

    /// A parse error from `text`.
    fn parse_error(text: &str) -> MapError {
        KeyMap::parse(text).expect_err("the text must be rejected")
    }

    /// Verifies REQ-098: bindings, comments, blank lines and CR LF are accepted.
    #[test]
    fn keymap_parses_bindings_and_comments() {
        let map = KeyMap::parse(
            "# a comment\r\n\r\n  F2 = A  # START becomes A\r\nF3=JOYSTICK FIRE\r\nescape = none\r\n",
        )
        .expect("valid map");
        assert_eq!(
            map.binding(Key::F2),
            Some(Binding::Action(Target::Key(0x3F))),
            "F2 = A"
        );
        assert_eq!(
            map.binding(Key::F3),
            Some(Binding::Action(Target::Joystick(Stick::Fire))),
            "F3 = JOYSTICK FIRE"
        );
        assert_eq!(
            map.binding(Key::Escape),
            Some(Binding::None),
            "escape = none"
        );
        assert_eq!(map.binding(Key::A), None, "unlisted host key");
        assert_eq!(KeyMap::parse("# only a comment\n\n"), Ok(KeyMap::default()));
    }

    /// Verifies REQ-098: a second binding for a host key is an error at the second line.
    #[test]
    fn keymap_rejects_duplicate_host_key() {
        let error = parse_error("F2 = A\nf2 = B\n");
        assert_eq!(error.line, 2, "line of the second binding");
        assert_eq!(error.message, "duplicate host key f2");
    }

    /// Verifies REQ-098: host modifier keys and fixed targets are not accepted.
    #[test]
    fn keymap_rejects_fixed_names() {
        for modifier in HOST_MODIFIERS {
            let error = parse_error(&format!("{modifier} = A\n"));
            assert_eq!(error.line, 1);
            assert_eq!(error.message, format!("{modifier} is not a host key"));
        }
        for target in FIXED_TARGETS {
            let error = parse_error(&format!("F2 = {target}\n"));
            assert_eq!(error.line, 1);
            assert_eq!(error.message, format!("{target} is not remappable"));
        }
        let error = parse_error("F2 = start\n");
        assert_eq!(error.message, "start is not remappable");
    }

    /// Verifies REQ-098: syntax errors and unknown names give the line and message.
    #[test]
    fn keymap_rejects_unknown_and_bad_lines() {
        let cases = [
            ("F2 A\n", 1, "expected <host-key> = <target>"),
            ("F2 =\n", 1, "expected <host-key> = <target>"),
            (" = A\n", 1, "expected <host-key> = <target>"),
            ("NoKey = A\n", 1, "unknown host key NoKey"),
            ("Unknown = A\n", 1, "unknown host key Unknown"),
            ("F2 = NoTarget\n", 1, "unknown target NoTarget"),
            ("\nF2 = A\nF3 = Bad\n", 3, "unknown target Bad"),
        ];
        for (text, line, message) in cases {
            let error = parse_error(text);
            assert_eq!(
                (error.line, error.message.as_str()),
                (line, message),
                "{text:?}"
            );
        }
    }

    /// Verifies REQ-098: every host key and every target name has a binding.
    #[test]
    fn keymap_names_cover_keys_and_targets() {
        assert_eq!(HOST_NAMES.len(), ALL_HOST_KEYS.len());
        for key in ALL_HOST_KEYS {
            let name = HOST_NAMES
                .iter()
                .find(|&&(host, _)| host == key)
                .map(|&(_, name)| name)
                .expect("host key has a name");
            let map = KeyMap::parse(&format!("{name} = NONE\n")).expect("host name parses");
            assert_eq!(
                map.binding(key),
                Some(Binding::None),
                "{name} maps to {key:?}"
            );
        }
        for (code, name) in KEYS {
            let map = KeyMap::parse(&format!("F2 = {name}\n")).expect("target name parses");
            assert_eq!(
                map.binding(Key::F2),
                Some(Binding::Action(Target::Key(code))),
                "target {name}"
            );
        }
        for (name, binding) in [
            ("SHIFT", Target::Shift),
            ("CONTROL", Target::Control),
            ("BREAK", Target::Break),
            ("JOYSTICK UP", Target::Joystick(Stick::Up)),
            ("JOYSTICK DOWN", Target::Joystick(Stick::Down)),
            ("JOYSTICK LEFT", Target::Joystick(Stick::Left)),
            ("JOYSTICK RIGHT", Target::Joystick(Stick::Right)),
            ("JOYSTICK FIRE", Target::Joystick(Stick::Fire)),
        ] {
            let map = KeyMap::parse(&format!("F2 = {name}\n")).expect("target name parses");
            assert_eq!(
                map.binding(Key::F2),
                Some(Binding::Action(binding)),
                "target {name}"
            );
        }
    }
}
