//! The SDL2 window loop (REQ-008).
//!
//! The loop only moves data between the window and [`Frontend`]. All logic is in
//! [`crate::frontend`] and [`crate::keymap`], where unit tests reach it.
//!
//! The frames run on an emulation thread, and the window runs on the main thread (macOS
//! needs the window on the main thread). A window present waits for the display. On its own
//! thread, the emulation keeps the frame rate (REQ-007) and gives the audio samples in time
//! (REQ-011) while the window waits.

use std::io::{self, Write as _};
use std::panic;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use sdl2::event::{Event, WindowEvent};
use sdl2::hint;
use sdl2::pixels::{Color, PixelFormatEnum};
use sdl2::render::{CanvasBuilder, Texture, WindowCanvas};
use sdl2::video::WindowBuilder;
use sdl2::{EventPump, Sdl};

use crate::audio::{AudioOutput, AudioSink};
use crate::cli::Options;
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

/// The host input that the window received (REQ-009).
#[derive(Debug, Default)]
struct Input {
    /// The host keys that are down.
    keys: Vec<HostKey>,
}

impl Input {
    /// Applies one SDL2 `event`. Returns `true` when the window must close.
    ///
    /// Controller events stay ignored until the game controller decision of OI-059
    /// (REQ-010, `docs/design/sdl2-migration.md`).
    fn handle(&mut self, event: &Event) -> bool {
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
            _ => false,
        }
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

/// Applies the SDL2 events that are ready. Returns `true` when the window must close.
fn process_events(event_pump: &mut EventPump, input: &mut Input) -> bool {
    for event in event_pump.poll_iter() {
        if input.handle(&event) {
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
    out.reserve(pixels.len() * 3);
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
            if process_events(&mut event_pump, &mut input) {
                break;
            }
            lock(&shared.keys).clone_from(&input.keys);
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
        let frames_before = frontend.frames_run();
        let t0 = Instant::now();
        if frontend.step(&keys)? == Flow::Quit {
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
    use super::rgb24;

    /// Verifies REQ-008
    #[test]
    fn rgb24_encodes_red_green_blue() {
        let mut out = vec![9_u8; 5];
        rgb24(&[0x00FF_0000, 0x0000_FF00, 0x0000_00FF], &mut out);
        assert_eq!(out, [255, 0, 0, 0, 255, 0, 0, 0, 255], "RGB24 bytes");
        rgb24(&[0x0012_3456], &mut out);
        assert_eq!(out, [0x12, 0x34, 0x56], "one pixel replaces the old bytes");
    }
}
