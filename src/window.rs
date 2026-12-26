//! The SDL2 window loop (REQ-008).
//!
//! The loop only moves data between the window and [`Frontend`]. All logic is in
//! [`crate::frontend`] and [`crate::keymap`], where unit tests reach it.
//!
//! The frames run on an emulation thread, and the window runs on the main thread (macOS
//! needs the window on the main thread). The canvas presents without vsync, so the
//! emulation thread keeps the frame rate (REQ-007) and gives the audio samples in time
//! (REQ-011).

use std::io::{self, Write as _};
use std::panic;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use sdl2::GameControllerSubsystem;
use sdl2::Sdl;
use sdl2::controller::{Axis, Button, GameController};
use sdl2::event::{Event, WindowEvent};
use sdl2::hint;
use sdl2::pixels::{Color, PixelFormatEnum};
use sdl2::render::{CanvasBuilder, Texture, WindowCanvas};
use sdl2::video::WindowBuilder;

use crate::audio::{AudioOutput, AudioSink};
use crate::cli::Options;
use crate::controller::ControllerState;
use crate::error::FrontendError;
use crate::frontend::{Flow, FrameAudio as _, Frontend, Pacing, after_step, render, window_size};
use crate::host_key::HostKey;
use crate::stats::{Counters, FrameStats, Motor, Stats};

/// The time that the window loop waits when it has no new frame to show.
const IDLE: Duration = Duration::from_millis(2);

/// The data between the window thread and the emulation thread.
#[derive(Debug, Default)]
struct Shared {
    /// The host keys that are down, from the window.
    keys: Mutex<Vec<HostKey>>,
    /// The switches of joystick 1 and joystick 2 from the two controller slots (REQ-010).
    controllers: Mutex<[ControllerState; 2]>,
    /// The last frame to show (frame buffer color bytes), when it is new.
    frame: Mutex<Option<Vec<u8>>>,
    /// The window is closed or failed: the emulation thread stops.
    stop: AtomicBool,
    /// The number of new frames that the window showed (REQ-083).
    shown: AtomicU64,
}

/// Locks `mutex`. The data stays valid when the other thread panics.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One open game controller and the switches of its joystick (REQ-010).
#[derive(Debug, Clone, Copy)]
struct Slot {
    /// The joystick instance id of the controller.
    id: u32,
    /// The switches of the joystick.
    state: ControllerState,
}

/// The game controllers of the window thread (REQ-010).
trait Controllers {
    /// Opens the controller at `joystick_index`; gives its joystick instance id.
    fn open(&mut self, joystick_index: u32) -> Option<u32>;
    /// Closes the controller with joystick instance id `instance_id`.
    fn close(&mut self, instance_id: u32);
}

/// The SDL2 game controllers that are open (REQ-010).
struct OpenControllers<'a> {
    /// The SDL2 game controller subsystem.
    subsystem: &'a GameControllerSubsystem,
    /// The open controllers; they close when they leave this list or the run ends.
    open: Vec<GameController>,
}

impl Controllers for OpenControllers<'_> {
    fn open(&mut self, joystick_index: u32) -> Option<u32> {
        let controller = self.subsystem.open(joystick_index).ok()?;
        let instance_id = controller.instance_id();
        self.open.push(controller);
        Some(instance_id)
    }

    fn close(&mut self, instance_id: u32) {
        self.open
            .retain(|controller| controller.instance_id() != instance_id);
    }
}

/// The host input that the window received (REQ-009, REQ-010).
#[derive(Debug, Default)]
struct Input {
    /// The host keys that are down.
    keys: Vec<HostKey>,
    /// The two controller slots; slot 1 drives joystick 1 and slot 2 drives joystick 2.
    slots: [Option<Slot>; 2],
}

impl Input {
    /// Applies one SDL2 `event`. Returns `true` when the window must close.
    fn handle(&mut self, event: &Event, devices: &mut impl Controllers) -> bool {
        match event {
            Event::Quit { .. }
            | Event::Window {
                win_event: WindowEvent::Close,
                ..
            } => true,
            Event::Window {
                win_event: WindowEvent::FocusLost,
                ..
            } => {
                self.keys.clear();
                false
            }
            Event::KeyDown {
                scancode,
                repeat: false,
                ..
            } => {
                if let Some(key) = (*scancode).and_then(HostKey::from_scancode)
                    && !self.keys.contains(&key)
                {
                    self.keys.push(key);
                }
                false
            }
            Event::KeyUp { scancode, .. } => {
                if let Some(key) = (*scancode).and_then(HostKey::from_scancode) {
                    self.keys.retain(|held| held != &key);
                }
                false
            }
            Event::ControllerDeviceAdded { which, .. } => {
                self.add(*which, devices);
                false
            }
            Event::ControllerDeviceRemoved { which, .. } => {
                self.remove(*which, devices);
                false
            }
            Event::ControllerButtonDown { which, button, .. } => {
                self.set_button(*which, *button, true);
                false
            }
            Event::ControllerButtonUp { which, button, .. } => {
                self.set_button(*which, *button, false);
                false
            }
            Event::ControllerAxisMotion {
                which, axis, value, ..
            } => {
                self.apply_axis(*which, *axis, *value);
                false
            }
            _ => false,
        }
    }

    /// Opens the controller of an add event in the lowest free slot, if one is free.
    fn add(&mut self, joystick_index: u32, devices: &mut impl Controllers) {
        let Some(slot) = self.slots.iter_mut().find(|slot| slot.is_none()) else {
            return;
        };
        if let Some(id) = devices.open(joystick_index) {
            *slot = Some(Slot {
                id,
                state: ControllerState::default(),
            });
        }
    }

    /// Removes and closes the controller with instance id `id`, and clears its slot.
    fn remove(&mut self, id: u32, devices: &mut impl Controllers) {
        if let Some(slot) = self
            .slots
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(|slot| slot.id == id))
        {
            *slot = None;
            devices.close(id);
        }
    }

    /// Gives the switches of the slot with controller instance id `id`.
    fn slot_state(&mut self, id: u32) -> Option<&mut ControllerState> {
        self.slots.iter_mut().find_map(|slot| {
            let slot = slot.as_mut()?;
            (slot.id == id).then_some(&mut slot.state)
        })
    }

    /// Sets or clears a button switch of the slot with controller instance id `id`.
    fn set_button(&mut self, id: u32, button: Button, down: bool) {
        if let Some(state) = self.slot_state(id) {
            state.set_button(button, down);
        }
    }

    /// Applies an axis value to the slot with controller instance id `id`.
    fn apply_axis(&mut self, id: u32, axis: Axis, value: i16) {
        if let Some(state) = self.slot_state(id) {
            state.apply(axis, value);
        }
    }

    /// The switches of joystick 1 and joystick 2 from the two controller slots (REQ-010).
    fn controllers(&self) -> [ControllerState; 2] {
        self.slots
            .map(|slot| slot.map_or_else(ControllerState::default, |slot| slot.state))
    }
}

/// Opens the SDL2 window and its canvas. The canvas has no vsync: the pacer sets the frame
/// rate (REQ-007).
fn open_canvas(
    sdl: &Sdl,
    title: &str,
    width: u32,
    height: u32,
) -> Result<WindowCanvas, FrontendError> {
    let video = sdl.video().map_err(FrontendError::Window)?;
    let _hint = hint::set("SDL_RENDER_SCALE_QUALITY", "nearest");
    let window = WindowBuilder::new(&video, title, width, height)
        .allow_highdpi()
        .build()
        .map_err(|error| FrontendError::Window(error.to_string()))?;
    CanvasBuilder::new(window)
        .build()
        .map_err(|error| FrontendError::Window(error.to_string()))
}

/// Applies the SDL2 `events`. Returns `true` when the window must close.
fn process_events(
    events: impl IntoIterator<Item = Event>,
    input: &mut Input,
    devices: &mut impl Controllers,
) -> bool {
    for event in events {
        if input.handle(&event, devices) {
            return true;
        }
    }
    false
}

/// Updates `texture` with `rgb`, copies it to `canvas`, and presents the canvas. Gives the
/// SDL2 message on an error.
fn show_frame(
    canvas: &mut WindowCanvas,
    texture: &mut Texture<'_>,
    rgb: &[u8],
    stride: usize,
) -> Result<(), FrontendError> {
    texture
        .update(None, rgb, stride)
        .map_err(|error| FrontendError::Window(error.to_string()))?;
    canvas
        .copy(texture, None, None)
        .map_err(FrontendError::Window)?;
    canvas.present();
    Ok(())
}

/// Converts `0x00RRGGBB` pixels to RGB24 bytes in `out` (REQ-008).
fn rgb24(pixels: &[u32], out: &mut Vec<u8>) {
    out.clear();
    for &pixel in pixels {
        let [_, r, g, b] = pixel.to_be_bytes();
        out.extend_from_slice(&[r, g, b]);
    }
}

/// Shows the machine in a window until the user quits or `options.frames` frames have run.
/// Returns the time from the first frame to the end. The time to open the window is not
/// part of it (REQ-007).
///
/// `options.scale` is the window scale, and `options.filters` are the display filters of the
/// window (REQ-019). While a BASIC program is typed, while the tape motor runs, and while
/// the disk drive transfers data, the frames run in turbo ([`Pacing`], [`Frontend::turbo`],
/// REQ-080, REQ-082, REQ-095).
///
/// After each frame, the audio samples of the frame go to `audio`, and the level of its
/// ring corrects the wait (REQ-011). While the emulation is paused or in turbo, the sound
/// stops. With `options.stats`, the emulation thread writes a statistics line to standard
/// error after each second of host time (REQ-083).
///
/// # Errors
///
/// [`FrontendError::Window`] when the window cannot be opened or updated, and the errors of
/// [`Frontend::step`].
pub fn run(
    frontend: &mut Frontend,
    title: &str,
    options: &Options,
    audio: &AudioOutput,
) -> Result<Duration, FrontendError> {
    let Options {
        scale,
        filters,
        frames,
        stats,
        ..
    } = *options;
    let (width, height) = window_size(scale);
    let width_u32 = u32::try_from(width).unwrap_or(u32::MAX);
    let height_u32 = u32::try_from(height).unwrap_or(u32::MAX);
    let sdl = sdl2::init().map_err(FrontendError::Window)?;
    let mut event_pump = sdl.event_pump().map_err(FrontendError::Window)?;
    let game_controller = sdl.game_controller().map_err(FrontendError::Window)?;
    let mut devices = OpenControllers {
        subsystem: &game_controller,
        open: Vec::new(),
    };
    let mut canvas = open_canvas(&sdl, title, width_u32, height_u32)?;
    let texture_creator = canvas.texture_creator();
    let mut texture = texture_creator
        .create_texture_streaming(PixelFormatEnum::RGB24, width_u32, height_u32)
        .map_err(|error| FrontendError::Window(error.to_string()))?;
    let stride = width * 3;
    let mut rgb = vec![0_u8; height * stride];
    canvas.set_draw_color(Color::BLACK);
    canvas.clear();
    canvas.present();
    let standard = frontend.machine().standard();
    let mut buffer = Vec::with_capacity(width * height);
    let shared = Shared::default();
    let sink = audio.sink();
    thread::scope(|scope| {
        let emulation = scope.spawn(|| emulate(frontend, &shared, &sink, frames, stats));
        let mut input = Input::default();
        let mut shown = Ok(());
        while !emulation.is_finished() {
            if process_events(event_pump.poll_iter(), &mut input, &mut devices) {
                break;
            }
            lock(&shared.keys).clone_from(&input.keys);
            *lock(&shared.controllers) = input.controllers();
            let frame = lock(&shared.frame).take();
            if let Some(frame) = frame {
                render(&frame, standard, filters, scale, &mut buffer);
                rgb24(&buffer, &mut rgb);
                if let Err(error) = show_frame(&mut canvas, &mut texture, &rgb, stride) {
                    shown = Err(error);
                    break;
                }
                let _shown = shared.shown.fetch_add(1, Ordering::Relaxed);
            } else {
                thread::sleep(IDLE);
            }
        }
        shared.stop.store(true, Ordering::Relaxed);
        let elapsed = emulation
            .join()
            .unwrap_or_else(|panic| panic::resume_unwind(panic))?;
        shown?;
        Ok(elapsed)
    })
}

/// The emulation thread: runs the frames at real-time speed (or in turbo while a BASIC
/// program is typed, the tape motor runs or the disk drive transfers data) until the user
/// quits, `frames` frames have run or the window stops. Returns the time from the first frame to the end. With `stats`,
/// it writes a statistics line to standard error after each second (REQ-083).
#[expect(
    clippy::disallowed_methods,
    reason = "the frontend owns the host clock; the core reads no clock (REQ-014)"
)]
fn emulate(
    frontend: &mut Frontend,
    shared: &Shared,
    audio: &AudioSink,
    frames: Option<u64>,
    stats: bool,
) -> Result<Duration, FrontendError> {
    let mut audio = audio.clone();
    let start = Instant::now();
    let mut pacing = Pacing::new(frontend.machine().standard(), start);
    let counters = |audio: &AudioSink| Counters {
        shown: shared.shown.load(Ordering::Relaxed),
        underruns: audio.underruns(),
    };
    let mut stats = stats.then(|| {
        let machine = frontend.machine();
        Stats::new(
            machine.standard(),
            start,
            counters(&audio),
            Motor::of(machine),
        )
    });
    let mut keys = Vec::new();
    while !shared.stop.load(Ordering::Relaxed) && frames.is_none_or(|n| frontend.frames_run() < n) {
        keys.clone_from(&lock(&shared.keys));
        let controllers = *lock(&shared.controllers);
        let frames_before = frontend.frames_run();
        let t0 = Instant::now();
        if frontend.step_with_input(&keys, &controllers)? == Flow::Quit {
            break;
        }
        let t1 = Instant::now();
        let after = after_step(frontend, &mut pacing, &mut audio, t1);
        if let Some(stats) = &mut stats {
            if frontend.frames_run() > frames_before {
                stats.frame(FrameStats {
                    emulation: t1 - t0,
                    turbo: frontend.turbo(),
                    motor: Motor::of(frontend.machine()),
                });
            }
            if let Some(line) = stats.tick(t1, counters(&audio)) {
                writeln!(io::stderr(), "{line}").map_err(FrontendError::Output)?;
            }
        }
        if after.present {
            let mut frame = Vec::with_capacity(frontend.machine().frame().len());
            frame.extend_from_slice(frontend.machine().frame());
            *lock(&shared.frame) = Some(frame);
        }
        thread::sleep(after.wait);
    }
    Ok(start.elapsed())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sdl2::controller::{Axis, Button};
    use sdl2::event::{Event, WindowEvent};
    use sdl2::keyboard::{Mod, Scancode};

    use super::{Controllers, Input, Shared, emulate, lock, process_events, rgb24};
    use crate::audio::AudioOutput;
    use crate::controller::ControllerState;
    use crate::frontend::Frontend;
    use crate::host_key::HostKey;
    use atari_core::{Machine, MachineConfig, VideoStandard};

    /// A fake set of controller devices for the event tests (REQ-010).
    #[derive(Debug, Default)]
    struct FakeControllers {
        /// The joystick indexes that `open` received.
        opened: Vec<u32>,
        /// The joystick instance ids that `close` received.
        closed: Vec<u32>,
        /// The joystick indexes whose `open` fails.
        fail: Vec<u32>,
    }

    impl Controllers for FakeControllers {
        fn open(&mut self, joystick_index: u32) -> Option<u32> {
            self.opened.push(joystick_index);
            if self.fail.contains(&joystick_index) {
                return None;
            }
            Some(joystick_index + 100)
        }

        fn close(&mut self, instance_id: u32) {
            self.closed.push(instance_id);
        }
    }

    /// One SDL2 `ControllerDeviceAdded` event for `which`.
    fn controller_added(which: u32) -> Event {
        Event::ControllerDeviceAdded {
            timestamp: 0,
            which,
        }
    }

    /// One SDL2 `ControllerDeviceRemoved` event for `which`.
    fn controller_removed(which: u32) -> Event {
        Event::ControllerDeviceRemoved {
            timestamp: 0,
            which,
        }
    }

    /// One SDL2 controller button event for `which` and `button`.
    fn controller_button(which: u32, button: Button, down: bool) -> Event {
        if down {
            Event::ControllerButtonDown {
                timestamp: 0,
                which,
                button,
            }
        } else {
            Event::ControllerButtonUp {
                timestamp: 0,
                which,
                button,
            }
        }
    }

    /// One SDL2 `ControllerAxisMotion` event for `which`, `axis` and `value`.
    fn controller_axis(which: u32, axis: Axis, value: i16) -> Event {
        Event::ControllerAxisMotion {
            timestamp: 0,
            which,
            axis,
            value,
        }
    }

    /// Applies `events` to `input` with the fake controller devices.
    fn send(
        input: &mut Input,
        devices: &mut FakeControllers,
        events: impl IntoIterator<Item = Event>,
    ) -> bool {
        process_events(events, input, devices)
    }

    /// Applies `events` to `input` with no controller devices.
    fn send_keys(input: &mut Input, events: impl IntoIterator<Item = Event>) -> bool {
        send(input, &mut FakeControllers::default(), events)
    }

    /// One SDL2 `KeyDown` event for `scancode` with the auto-repeat flag `repeat`.
    fn key_down(scancode: Option<Scancode>, repeat: bool) -> Event {
        Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: None,
            scancode,
            keymod: Mod::NOMOD,
            repeat,
        }
    }

    /// One SDL2 `KeyUp` event for `scancode`.
    fn key_up(scancode: Option<Scancode>) -> Event {
        Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: None,
            scancode,
            keymod: Mod::NOMOD,
            repeat: false,
        }
    }

    /// One SDL2 `Window` event with `win_event`.
    fn window(win_event: WindowEvent) -> Event {
        Event::Window {
            timestamp: 0,
            window_id: 0,
            win_event,
        }
    }

    /// Verifies REQ-008
    #[test]
    fn rgb24_encodes_red_green_blue() {
        let mut out = vec![9_u8; 5];
        rgb24(&[0x00FF_0000, 0x0000_FF00, 0x0000_00FF], &mut out);
        assert_eq!(out, [255, 0, 0, 0, 255, 0, 0, 0, 255], "RGB24 bytes");
        rgb24(&[0x0012_3456], &mut out);
        assert_eq!(out, [0x12, 0x34, 0x56], "one pixel replaces the old bytes");
    }

    /// The SDL2 event batch updates the host key set (REQ-009): a key down adds a key, an
    /// auto-repeat or an unknown scancode adds no key, a key up removes only its key, focus
    /// loss clears all keys, and Quit, Close and text input are handled.
    ///
    /// Verifies REQ-009
    #[test]
    fn sdl_events_update_host_keys() {
        let mut input = Input::default();
        assert!(
            send_keys(&mut input, [Event::Quit { timestamp: 0 }]),
            "Quit closes the window"
        );
        assert!(
            send_keys(&mut input, [window(WindowEvent::Close)]),
            "Close closes the window"
        );
        let text = Event::TextInput {
            timestamp: 0,
            window_id: 0,
            text: "x".to_owned(),
        };
        assert!(!send_keys(&mut input, [text]), "text input is ignored");
        assert!(
            !send_keys(&mut input, [key_down(Some(Scancode::A), false)]),
            "a key down does not close the window"
        );
        assert_eq!(input.keys, [HostKey::A], "A is down");
        assert!(
            !send_keys(&mut input, [key_down(Some(Scancode::A), true)]),
            "an auto-repeat does not close the window"
        );
        assert_eq!(input.keys, [HostKey::A], "an auto-repeat adds no key");
        assert!(
            !send_keys(&mut input, [key_down(Some(Scancode::A), false)]),
            "a second key down does not close the window"
        );
        assert_eq!(input.keys, [HostKey::A], "a held key is added only once");
        assert!(
            !send_keys(&mut input, [key_down(Some(Scancode::PrintScreen), false)]),
            "an unknown scancode does not close the window"
        );
        assert_eq!(input.keys, [HostKey::A], "an unknown scancode adds no key");
        assert!(
            !send_keys(&mut input, [key_down(Some(Scancode::LShift), false)]),
            "a second key down does not close the window"
        );
        assert_eq!(
            input.keys,
            [HostKey::A, HostKey::LeftShift],
            "two keys are down"
        );
        assert!(
            !send_keys(&mut input, [key_up(Some(Scancode::A))]),
            "a key up does not close the window"
        );
        assert_eq!(
            input.keys,
            [HostKey::LeftShift],
            "a key up removes only its key"
        );
        assert!(
            !send_keys(&mut input, [key_up(Some(Scancode::PrintScreen))]),
            "an unknown key up does not close the window"
        );
        assert_eq!(
            input.keys,
            [HostKey::LeftShift],
            "an unknown key up changes no key"
        );
        assert!(
            !send_keys(&mut input, [window(WindowEvent::FocusLost)]),
            "a focus loss does not close the window"
        );
        assert!(input.keys.is_empty(), "a focus loss clears all keys");
        assert!(
            send_keys(
                &mut input,
                [
                    key_down(Some(Scancode::B), false),
                    window(WindowEvent::Close),
                ]
            ),
            "Close stops the event batch"
        );
    }

    /// Two added controllers take slot 1 and slot 2, a third controller changes no joystick,
    /// and a remap keeps the slots.
    fn hotplug_two_slots() {
        let mut input = Input::default();
        let mut devices = FakeControllers::default();
        assert!(
            !send(&mut input, &mut devices, [controller_added(0)]),
            "the first add does not close the window"
        );
        assert_eq!(devices.opened, [0], "the first controller opens");
        assert!(
            !send(&mut input, &mut devices, [controller_added(1)]),
            "the second add does not close the window"
        );
        assert_eq!(devices.opened, [0, 1], "the second controller opens");
        let events = [
            controller_axis(100, Axis::LeftX, 20_000),
            controller_button(100, Button::A, true),
            controller_axis(101, Axis::LeftY, -20_000),
        ];
        assert!(
            !send(&mut input, &mut devices, events),
            "the controller events do not close the window"
        );
        let mut first = ControllerState::default();
        first.right = true;
        first.fire = true;
        let mut second = ControllerState::default();
        second.up = true;
        assert_eq!(
            input.controllers(),
            [first, second],
            "the controllers map to joystick 1 and joystick 2"
        );
        assert!(
            !send(&mut input, &mut devices, [controller_added(2)]),
            "the third add does not close the window"
        );
        assert_eq!(
            devices.opened,
            [0, 1],
            "full slots do not open a third controller"
        );
        assert!(
            !send(
                &mut input,
                &mut devices,
                [controller_button(102, Button::A, true)]
            ),
            "the third controller event does not close the window"
        );
        assert_eq!(
            input.controllers(),
            [first, second],
            "the third controller changes no joystick"
        );
        assert!(
            !send(
                &mut input,
                &mut devices,
                [Event::ControllerDeviceRemapped {
                    timestamp: 0,
                    which: 100,
                }]
            ),
            "a remap does not close the window"
        );
        assert_eq!(
            input.controllers(),
            [first, second],
            "a remap keeps the controller in its slot"
        );
    }

    /// A removal clears only its slot, a new controller takes the lowest free slot, and
    /// button and axis events change the switches of their slot.
    fn hotplug_remove_and_reuse() {
        let mut input = Input::default();
        let mut devices = FakeControllers::default();
        assert!(!send(
            &mut input,
            &mut devices,
            [controller_added(0), controller_added(1)]
        ));
        let events = [
            controller_axis(100, Axis::LeftX, 20_000),
            controller_button(100, Button::A, true),
            controller_axis(101, Axis::LeftY, -20_000),
        ];
        assert!(!send(&mut input, &mut devices, events));
        let mut second = ControllerState::default();
        second.up = true;
        assert!(
            !send(&mut input, &mut devices, [controller_removed(100)]),
            "a removal does not close the window"
        );
        assert_eq!(devices.closed, [100], "the removed controller closes");
        assert_eq!(
            input.controllers(),
            [ControllerState::default(), second],
            "a removal clears only its joystick port"
        );
        assert!(
            !send(&mut input, &mut devices, [controller_added(2)]),
            "a new add does not close the window"
        );
        assert_eq!(
            devices.opened,
            [0, 1, 2],
            "a controller takes the lowest free slot"
        );
        assert_eq!(
            input.controllers()[0],
            ControllerState::default(),
            "the new slot starts with no switch"
        );
        let events = [
            controller_button(102, Button::A, true),
            controller_axis(102, Axis::LeftY, 20_000),
        ];
        assert!(!send(&mut input, &mut devices, events));
        assert!(input.controllers()[0].fire, "button A gives fire");
        assert!(input.controllers()[0].down, "the left stick gives down");
        let events = [
            controller_button(102, Button::A, false),
            controller_axis(102, Axis::LeftY, 0),
        ];
        assert!(!send(&mut input, &mut devices, events));
        assert_eq!(
            input.controllers()[0],
            ControllerState::default(),
            "the release events clear the switches"
        );
        assert!(
            !send(
                &mut input,
                &mut devices,
                [controller_button(999, Button::A, true)]
            ),
            "an unknown controller does not close the window"
        );
        assert_eq!(
            input.controllers()[0],
            ControllerState::default(),
            "an unknown controller changes no switch"
        );
    }

    /// A controller that does not open takes no slot.
    fn hotplug_failed_open() {
        let mut failed = FakeControllers::default();
        failed.fail.push(5);
        let mut input = Input::default();
        assert!(
            !send(
                &mut input,
                &mut failed,
                [controller_added(5), controller_button(105, Button::A, true)]
            ),
            "a failed open does not close the window"
        );
        assert_eq!(failed.opened, [5], "the failing controller is tried");
        assert_eq!(
            input.controllers(),
            [ControllerState::default(); 2],
            "a failed open takes no slot"
        );
    }

    /// Runs `emulate` for two frames and checks that controller 2 reaches the machine.
    fn emulate_applies_controller_input() {
        let machine = Machine::new(MachineConfig {
            os_rom: vec![0xEA; 0x4000],
            basic_rom: None,
            cartridge: None,
            disk: None,
            fast_sio: false,
            fast_tape: false,
            tape: None,
            standard: VideoStandard::Ntsc,
            audio_sample_rate: 48_000,
        })
        .unwrap();
        let mut frontend = Frontend::new(machine);
        let shared = Shared::default();
        let mut controllers = [ControllerState::default(); 2];
        controllers[1].fire = true;
        *lock(&shared.controllers) = controllers;
        let audio = AudioOutput::off("test").sink();
        let elapsed = emulate(&mut frontend, &shared, &audio, Some(2), false).unwrap();
        assert!(elapsed > Duration::ZERO, "the elapsed time is not zero");
        assert_eq!(
            frontend.frames_run(),
            2,
            "the emulation loop runs the frames"
        );
        assert_eq!(
            frontend.machine().peek(0xD011),
            0,
            "controller 2 fire reaches trigger 1"
        );
    }

    /// The SDL2 controller events handle hotplug and the switches of two controllers.
    ///
    /// Verifies REQ-010
    #[test]
    fn sdl_events_hotplug_controllers() {
        hotplug_two_slots();
        hotplug_remove_and_reuse();
        hotplug_failed_open();
        emulate_applies_controller_input();
    }
}
