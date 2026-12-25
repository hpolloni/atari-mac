//! One game controller mapped to one Atari joystick (REQ-010).
//!
//! Design: `docs/design/architecture.md`, "Game controller". [`ControllerState`] is a pure
//! state with the five switches of a joystick. The left stick uses half of the axis range as
//! a dead zone, the D-pad gives the four directions, and the bottom face button (A) gives
//! the trigger.

use sdl2::controller::{Axis, Button};

/// The half-range dead zone of a left stick axis (REQ-010).
const DEAD_ZONE: i16 = 0x4000;
/// The switch bit of Up in the private source masks.
const UP: u8 = 0b0001;
/// The switch bit of Down in the private source masks.
const DOWN: u8 = 0b0010;
/// The switch bit of Left in the private source masks.
const LEFT: u8 = 0b0100;
/// The switch bit of Right in the private source masks.
const RIGHT: u8 = 0b1000;

/// The switches of one joystick that one game controller sets (REQ-010).
#[derive(Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per joystick switch"
)]
#[expect(
    clippy::partial_pub_fields,
    reason = "the private masks merge the left stick and the D-pad into the public switches"
)]
pub struct ControllerState {
    /// Up.
    pub up: bool,
    /// Down.
    pub down: bool,
    /// Left.
    pub left: bool,
    /// Right.
    pub right: bool,
    /// The trigger (fire button).
    pub fire: bool,
    /// The directions that the left stick sets.
    stick: u8,
    /// The directions that the D-pad buttons set.
    dpad: u8,
}

impl PartialEq for ControllerState {
    fn eq(&self, other: &Self) -> bool {
        self.up == other.up
            && self.down == other.down
            && self.left == other.left
            && self.right == other.right
            && self.fire == other.fire
    }
}

impl Eq for ControllerState {}

impl ControllerState {
    /// Applies one left stick axis value (REQ-010). Values with a magnitude below `0x4000`
    /// (half the axis range) give no direction, and other axes are ignored. X gives Left and
    /// Right; Y gives Up and Down. A direction stays set while the other source sets it.
    pub const fn apply(&mut self, axis: Axis, value: i16) {
        match axis {
            Axis::LeftX => {
                self.stick &= !LEFT;
                self.stick &= !RIGHT;
                if value >= DEAD_ZONE {
                    self.stick |= RIGHT;
                } else if value <= -DEAD_ZONE {
                    self.stick |= LEFT;
                }
            }
            Axis::LeftY => {
                self.stick &= !UP;
                self.stick &= !DOWN;
                if value >= DEAD_ZONE {
                    self.stick |= DOWN;
                } else if value <= -DEAD_ZONE {
                    self.stick |= UP;
                }
            }
            _ => {}
        }
        self.merge();
    }

    /// Sets or clears the switch of a D-pad direction or the trigger (REQ-010). Button A
    /// gives `fire`; the D-pad buttons give the four directions; other buttons do nothing.
    pub const fn set_button(&mut self, button: Button, down: bool) {
        let bit = match button {
            Button::A => {
                self.fire = down;
                return;
            }
            Button::DPadUp => UP,
            Button::DPadDown => DOWN,
            Button::DPadLeft => LEFT,
            Button::DPadRight => RIGHT,
            _ => return,
        };
        if down {
            self.dpad |= bit;
        } else {
            self.dpad &= !bit;
        }
        self.merge();
    }

    /// Merges the directions of the left stick and the D-pad into the public switches.
    const fn merge(&mut self) {
        let directions = self.stick | self.dpad;
        self.up = directions & UP != 0;
        self.down = directions & DOWN != 0;
        self.left = directions & LEFT != 0;
        self.right = directions & RIGHT != 0;
    }
}

#[cfg(test)]
mod tests {
    use sdl2::controller::{Axis, Button};

    use super::ControllerState;

    /// The five switches of `state` as a tuple.
    fn switches(state: ControllerState) -> (bool, bool, bool, bool, bool) {
        (state.up, state.down, state.left, state.right, state.fire)
    }

    /// Checks the left stick directions, the dead zone and the ignored axes.
    fn stick_maps_directions() {
        for (axis, value, expected) in [
            (Axis::LeftX, 0x3FFF, (false, false, false, false, false)),
            (Axis::LeftX, -0x3FFF, (false, false, false, false, false)),
            (Axis::LeftX, 0x4000, (false, false, false, true, false)),
            (Axis::LeftX, -0x4000, (false, false, true, false, false)),
            (Axis::LeftX, i16::MAX, (false, false, false, true, false)),
            (Axis::LeftY, 0x4000, (false, true, false, false, false)),
            (Axis::LeftY, -0x4000, (true, false, false, false, false)),
            (Axis::LeftY, i16::MIN, (true, false, false, false, false)),
        ] {
            let mut state = ControllerState::default();
            state.apply(axis, value);
            assert_eq!(switches(state), expected, "{axis:?} {value}");
            assert_eq!(
                state == ControllerState::default(),
                expected == (false, false, false, false, false),
                "{axis:?} {value}: equality"
            );
        }
        let mut state = ControllerState::default();
        state.apply(Axis::LeftX, i16::MAX);
        state.apply(Axis::LeftY, i16::MIN);
        state.apply(Axis::LeftX, 0);
        state.apply(Axis::LeftY, 0);
        assert_eq!(
            switches(state),
            (false, false, false, false, false),
            "center"
        );
        for axis in [
            Axis::RightX,
            Axis::RightY,
            Axis::TriggerLeft,
            Axis::TriggerRight,
        ] {
            state.apply(axis, i16::MAX);
            assert!(
                switches(state) == (false, false, false, false, false),
                "{axis:?}"
            );
        }
        state.apply(Axis::LeftX, i16::MIN);
        state.apply(Axis::LeftX, i16::MAX);
        assert_eq!(
            switches(state),
            (false, false, false, true, false),
            "left to right"
        );
        state.apply(Axis::LeftX, i16::MIN);
        assert_eq!(
            switches(state),
            (false, false, true, false, false),
            "right to left"
        );
        state.apply(Axis::LeftY, i16::MIN);
        state.apply(Axis::LeftY, i16::MAX);
        assert_eq!(
            switches(state),
            (false, true, true, false, false),
            "up to down keeps left"
        );
        state.apply(Axis::LeftY, i16::MIN);
        assert_eq!(
            switches(state),
            (true, false, true, false, false),
            "down to up keeps left"
        );
    }

    /// Checks the D-pad, button A, the ignored buttons and the stick merge.
    fn buttons_map_switches() {
        for (button, expected) in [
            (Button::DPadUp, (true, false, false, false, false)),
            (Button::DPadDown, (false, true, false, false, false)),
            (Button::DPadLeft, (false, false, true, false, false)),
            (Button::DPadRight, (false, false, false, true, false)),
            (Button::A, (false, false, false, false, true)),
        ] {
            let mut state = ControllerState::default();
            state.set_button(button, true);
            assert_eq!(switches(state), expected, "{button:?} down");
            assert_eq!(
                state == ControllerState::default(),
                expected == (false, false, false, false, false),
                "{button:?} down: equality"
            );
            state.set_button(button, false);
            assert_eq!(
                switches(state),
                (false, false, false, false, false),
                "{button:?} up"
            );
        }
        let mut state = ControllerState::default();
        for button in [
            Button::B,
            Button::X,
            Button::Y,
            Button::Start,
            Button::LeftStick,
        ] {
            state.set_button(button, true);
            assert!(
                switches(state) == (false, false, false, false, false),
                "{button:?} is ignored"
            );
        }
        state.apply(Axis::LeftX, i16::MAX);
        state.set_button(Button::DPadRight, true);
        assert!(state.right, "both sources set right");
        state.apply(Axis::LeftX, 0);
        assert!(state.right, "the D-pad keeps right after the stick centers");
        state.set_button(Button::DPadRight, false);
        assert!(!state.right, "right clears when both sources release");
        state.set_button(Button::DPadLeft, true);
        state.apply(Axis::LeftX, i16::MIN);
        state.set_button(Button::DPadLeft, false);
        assert!(state.left, "the stick keeps left after the D-pad releases");
    }

    /// The left stick, the D-pad and button A map to the five switches of the joystick.
    ///
    /// Verifies REQ-010
    #[test]
    fn controller_stick_and_buttons_map_switches() {
        stick_maps_directions();
        buttons_map_switches();
    }
}
