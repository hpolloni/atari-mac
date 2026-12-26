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

use crate::host_key::HostKey;
use atari_core::keyboard::KEYS;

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
const HOST_NAMES: &[(HostKey, &str)] = &[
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
    (HostKey::A, "A"),
    (HostKey::B, "B"),
    (HostKey::C, "C"),
    (HostKey::D, "D"),
    (HostKey::E, "E"),
    (HostKey::F, "F"),
    (HostKey::G, "G"),
    (HostKey::H, "H"),
    (HostKey::I, "I"),
    (HostKey::J, "J"),
    (HostKey::K, "K"),
    (HostKey::L, "L"),
    (HostKey::M, "M"),
    (HostKey::N, "N"),
    (HostKey::O, "O"),
    (HostKey::P, "P"),
    (HostKey::Q, "Q"),
    (HostKey::R, "R"),
    (HostKey::S, "S"),
    (HostKey::T, "T"),
    (HostKey::U, "U"),
    (HostKey::V, "V"),
    (HostKey::W, "W"),
    (HostKey::X, "X"),
    (HostKey::Y, "Y"),
    (HostKey::Z, "Z"),
    (HostKey::F1, "F1"),
    (HostKey::F2, "F2"),
    (HostKey::F3, "F3"),
    (HostKey::F4, "F4"),
    (HostKey::F5, "F5"),
    (HostKey::F6, "F6"),
    (HostKey::F7, "F7"),
    (HostKey::F8, "F8"),
    (HostKey::F9, "F9"),
    (HostKey::F10, "F10"),
    (HostKey::F11, "F11"),
    (HostKey::F12, "F12"),
    (HostKey::F13, "F13"),
    (HostKey::F14, "F14"),
    (HostKey::F15, "F15"),
    (HostKey::Down, "Down"),
    (HostKey::Left, "Left"),
    (HostKey::Right, "Right"),
    (HostKey::Up, "Up"),
    (HostKey::Apostrophe, "Apostrophe"),
    (HostKey::Backquote, "Backquote"),
    (HostKey::Backslash, "Backslash"),
    (HostKey::Comma, "Comma"),
    (HostKey::Equal, "Equal"),
    (HostKey::LeftBracket, "LeftBracket"),
    (HostKey::Minus, "Minus"),
    (HostKey::Period, "Period"),
    (HostKey::RightBracket, "RightBracket"),
    (HostKey::Semicolon, "Semicolon"),
    (HostKey::Slash, "Slash"),
    (HostKey::Backspace, "Backspace"),
    (HostKey::Delete, "Delete"),
    (HostKey::End, "End"),
    (HostKey::Enter, "Enter"),
    (HostKey::Escape, "Escape"),
    (HostKey::Home, "Home"),
    (HostKey::Insert, "Insert"),
    (HostKey::Menu, "Menu"),
    (HostKey::PageDown, "PageDown"),
    (HostKey::PageUp, "PageUp"),
    (HostKey::Pause, "Pause"),
    (HostKey::Space, "Space"),
    (HostKey::Tab, "Tab"),
    (HostKey::NumLock, "NumLock"),
    (HostKey::CapsLock, "CapsLock"),
    (HostKey::ScrollLock, "ScrollLock"),
    (HostKey::NumPad0, "NumPad0"),
    (HostKey::NumPad1, "NumPad1"),
    (HostKey::NumPad2, "NumPad2"),
    (HostKey::NumPad3, "NumPad3"),
    (HostKey::NumPad4, "NumPad4"),
    (HostKey::NumPad5, "NumPad5"),
    (HostKey::NumPad6, "NumPad6"),
    (HostKey::NumPad7, "NumPad7"),
    (HostKey::NumPad8, "NumPad8"),
    (HostKey::NumPad9, "NumPad9"),
    (HostKey::NumPadDot, "NumPadDot"),
    (HostKey::NumPadSlash, "NumPadSlash"),
    (HostKey::NumPadAsterisk, "NumPadAsterisk"),
    (HostKey::NumPadMinus, "NumPadMinus"),
    (HostKey::NumPadPlus, "NumPadPlus"),
    (HostKey::NumPadEnter, "NumPadEnter"),
    (HostKey::LeftAlt, "LeftAlt"),
    (HostKey::RightAlt, "RightAlt"),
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
fn parse_host(name: &str) -> Result<HostKey, String> {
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
    use crate::host_key::HostKey;
    use atari_core::keyboard::KEYS;

    use super::{FIXED_TARGETS, HOST_MODIFIERS, HOST_NAMES, MapError};
    use crate::keymap::{Binding, KeyMap, Stick, Target};

    /// All non-modifier host keys that the frontend can receive (REQ-098 criterion 3).
    const ALL_HOST_KEYS: [HostKey; 100] = [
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
            map.binding(HostKey::F2),
            Some(Binding::Action(Target::Key(0x3F))),
            "F2 = A"
        );
        assert_eq!(
            map.binding(HostKey::F3),
            Some(Binding::Action(Target::Joystick(Stick::Fire))),
            "F3 = JOYSTICK FIRE"
        );
        assert_eq!(
            map.binding(HostKey::Escape),
            Some(Binding::None),
            "escape = none"
        );
        assert_eq!(map.binding(HostKey::A), None, "unlisted host key");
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
                map.binding(HostKey::F2),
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
                map.binding(HostKey::F2),
                Some(Binding::Action(binding)),
                "target {name}"
            );
        }
    }
}
