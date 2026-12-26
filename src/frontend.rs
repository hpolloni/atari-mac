//! The frontend logic that does not need a window: machine setup, input, pause, frame
//! conversion, frame pacing and the PNG screenshot.
//!
//! Design: `docs/design/architecture.md`, "Frontend". The window loop in
//! [`crate::window`] only moves data between SDL2 and the functions here.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::controller::ControllerState;
use crate::host_key::HostKey;
use atari_core::debug::RunEnd;
use atari_core::gtia::{ConsoleKeys, FRAME_HEIGHT, FRAME_WIDTH};
use atari_core::keyboard::RETURN;
use atari_core::media::{Cartridge, DiskImage, MediaError, Tape, Xex};
use atari_core::{ConfigError, Machine, MachineConfig, VideoStandard, palette};

use crate::audio::AudioSink;
use crate::bas::{NotReady, READY_TIMEOUT_FRAMES, Typist};
use crate::cli::Options;
use crate::error::FrontendError;
use crate::keymap::{InputState, KeyMap};
use crate::logging::FRONTEND_TARGET;
use crate::trace::{TraceOutput, TraceWriter};

/// Sends one record of the category `frontend` (REQ-085 criterion 3) with the frame count and the
/// cycle count of `machine` at the call: the counts at the start of the frame that comes next.
fn record(machine: &Machine, message: &str) {
    log::info!(
        target: FRONTEND_TARGET,
        frame = machine.frame_count(),
        cycle = machine.cycle_count();
        "{message}"
    );
}

/// Why the frames run in turbo ([`Frontend::turbo_cause`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurboCause {
    /// The typist types the BASIC program (REQ-080 criterion 7).
    Typing,
    /// A tape is inserted and the motor line is low (REQ-082).
    TapeMotor,
    /// D1: has a disk and takes part in a transfer on the SIO bus, or did within
    /// [`DISK_TURBO_FRAMES`] frames (REQ-095).
    DiskDrive,
}

/// The frames after the end of the last disk transfer that still start in turbo (REQ-095
/// criterion 1).
pub const DISK_TURBO_FRAMES: u64 = 30;

/// The next frame of `machine` runs in disk turbo (REQ-095 criteria 1-3).
///
/// D1: has a disk, and the frame starts while D1: takes part in a transfer or within
/// [`DISK_TURBO_FRAMES`] frames after its end (`docs/design/architecture.md`, "Turbo while
/// the disk drive transfers data").
#[must_use]
pub fn disk_turbo(machine: &Machine) -> bool {
    if machine.disk().is_none() {
        return false;
    }
    let transfer = machine.disk_transfer();
    let start = machine.cycle_count() + 1;
    let window = DISK_TURBO_FRAMES * u64::from(machine.standard().cycles_per_frame());
    transfer.active
        || transfer
            .last_end
            .is_some_and(|end| start.saturating_sub(end) <= window)
}

/// Reads a whole file.
fn read(path: &Path) -> Result<Vec<u8>, FrontendError> {
    fs::read(path).map_err(|source| FrontendError::Read {
        path: path.to_owned(),
        source,
    })
}

/// A cartridge from the bytes of a `--cart` file: a CAR file if it starts with `CART`
/// (REQ-605, REQ-606), else a raw image (REQ-604).
/// # Errors
/// The [`MediaError`] of the CAR or raw image.
pub fn cartridge_from_file(bytes: Vec<u8>) -> Result<Cartridge, MediaError> {
    if bytes.starts_with(b"CART") {
        Cartridge::from_car(&bytes)
    } else {
        Cartridge::from_raw(bytes)
    }
}

/// Reads and parses the executable file of `--xex` (REQ-012, REQ-610, REQ-611).
/// # Errors
/// [`FrontendError::Read`] when the file cannot be read, and [`FrontendError::Media`] when
/// it is not a valid XEX file.
pub fn load_xex(path: &Path) -> Result<Xex, FrontendError> {
    Xex::parse(&read(path)?).map_err(|error| FrontendError::Media {
        path: path.to_owned(),
        error,
    })
}

/// The warnings for an executable that loads, but not completely.
///
/// They name the first defect of the file (REQ-611) and a segment that overlaps the loader
/// memory (REQ-612 Notes), as `docs/design/media.md`, "Executable files", gives.
#[must_use]
pub fn xex_warnings(xex: &Xex) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Some(defect) = xex.defect() {
        warnings.push(format!(
            "{} at offset {}: the segments after it do not load",
            defect.kind.describe(),
            defect.offset
        ));
    }
    if let Some(start) = xex.loader_conflict() {
        warnings.push(format!(
            "the segment at ${start:04X} overlaps the loader memory $0700-$08FF"
        ));
    }
    warnings
}

/// Creates the machine from the ROM and media files of `options` (REQ-004, REQ-012), with the audio
/// sample rate `sample_rate` (the rate of the audio stream, REQ-011).
/// # Errors
/// [`FrontendError::Read`] when a file cannot be read, [`FrontendError::Rom`] for a ROM with the
/// wrong size and [`FrontendError::Media`] for a cartridge, an executable or a disk image that is
/// not valid. With `--xex`, the machine starts the executable ([`Machine::start_xex`], REQ-612).
/// With `--cas`, the machine boots the tape ([`Machine::start_tape`], REQ-081): START is held from
/// the cold reset until frame 60. With `--no-basic` and no `--xex`, the machine also holds OPTION
/// from the cold reset until frame 60 ([`Machine::hold_start_keys`], REQ-093), so the OS boots with
/// BASIC off. `start_xex` holds OPTION itself.
pub fn load_machine(options: &Options, sample_rate: u32) -> Result<Machine, FrontendError> {
    let os_rom = read(&options.os)?;
    let basic_rom = read(&options.basic)?;
    let cartridge = match &options.cart {
        Some(path) => {
            Some(
                cartridge_from_file(read(path)?).map_err(|error| FrontendError::Media {
                    path: path.clone(),
                    error,
                })?,
            )
        }
        None => None,
    };
    let disk = match &options.disk {
        Some(path) => {
            Some(
                DiskImage::from_atr(&read(path)?).map_err(|error| FrontendError::Media {
                    path: path.clone(),
                    error,
                })?,
            )
        }
        None => None,
    };
    let xex = options.xex.as_deref().map(load_xex).transpose()?;
    let tape = match &options.cas {
        Some(path) => Some(
            Tape::from_cas(&read(path)?).map_err(|error| FrontendError::Media {
                path: path.clone(),
                error,
            })?,
        ),
        None => None,
    };
    let mut machine = Machine::new(MachineConfig {
        os_rom,
        basic_rom: Some(basic_rom),
        cartridge,
        disk,
        fast_sio: options.fast_disk,
        fast_tape: options.fast_tape,
        tape: None,
        standard: options.standard,
        audio_sample_rate: sample_rate,
    })
    .map_err(|error| FrontendError::Rom {
        path: match error {
            ConfigError::OsRomSize(_) => options.os.clone(),
            ConfigError::BasicRomSize(_) => options.basic.clone(),
        },
        error,
    })?;
    if let Some(xex) = &xex {
        machine.start_xex(xex);
    }
    if let Some(tape) = tape {
        machine.start_tape(tape);
    }
    if options.no_basic && xex.is_none() {
        machine.hold_start_keys(ConsoleKeys {
            option: true,
            ..ConsoleKeys::default()
        });
    }
    Ok(machine)
}

/// The window title (REQ-008): the file name of the loaded media, or `atari-mac`.
#[must_use]
pub fn window_title(media: Option<&Path>) -> String {
    media.and_then(Path::file_name).map_or_else(
        || "atari-mac".to_owned(),
        |name| format!("atari-mac - {}", name.display()),
    )
}

/// The window content size in pixels for `scale` (REQ-008).
#[must_use]
pub const fn window_size(scale: usize) -> (usize, usize) {
    (FRAME_WIDTH * scale, FRAME_HEIGHT * scale)
}

/// The optional display filters (REQ-019, REQ-411, REQ-412). `Default` turns both off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DisplayFilters {
    /// The NTSC artifacting filter (`--artifacting`, REQ-411).
    pub artifacting: bool,
    /// The PAL chroma blending filter (`--pal-blending`, REQ-412).
    pub pal_blending: bool,
}

/// Converts frame buffer row `y` to `0x00RRGGBB` pixels in `out`.
///
/// Without a filter, each pixel is `palette::rgb` of its byte. Artifacting works on NTSC rows only, and PAL
/// blending on PAL rows 1-239 only (row 0 has no row above it, OI-021).
pub fn convert_row(
    frame: &[u8],
    y: usize,
    standard: VideoStandard,
    filters: DisplayFilters,
    out: &mut [u32; FRAME_WIDTH],
) {
    let row = &frame[y * FRAME_WIDTH..(y + 1) * FRAME_WIDTH];
    match standard {
        VideoStandard::Ntsc if filters.artifacting => palette::artifact_ntsc_row(row, out),
        VideoStandard::Pal if filters.pal_blending && y > 0 => {
            let above = &frame[(y - 1) * FRAME_WIDTH..y * FRAME_WIDTH];
            palette::pal_blend_row(above, row, out);
        }
        _ => {
            for (slot, &color) in out.iter_mut().zip(row) {
                *slot = palette::rgb(standard, color);
            }
        }
    }
}

/// Converts the frame buffer to `0x00RRGGBB` pixels with `filters` and scales it by `scale`: each
/// frame buffer pixel becomes a block of `scale` x `scale` pixels in `out` (REQ-008).
pub fn render(
    frame: &[u8],
    standard: VideoStandard,
    filters: DisplayFilters,
    scale: usize,
    out: &mut Vec<u32>,
) {
    out.clear();
    let mut pixels = [0; FRAME_WIDTH];
    for y in 0..frame.len() / FRAME_WIDTH {
        convert_row(frame, y, standard, filters, &mut pixels);
        let start = out.len();
        for &rgb in &pixels {
            out.extend((0..scale).map(|_| rgb));
        }
        let end = out.len();
        for _ in 1..scale {
            out.extend_from_within(start..end);
        }
    }
}

/// Writes the frame buffer as a 384 x 240 RGB PNG file (REQ-013). Each pixel is the
/// output of [`convert_row`]: `palette::rgb` of the frame buffer byte without a filter.
///
/// # Errors
/// [`FrontendError::Screenshot`] when the file cannot be written.
pub fn write_png(
    path: &Path,
    frame: &[u8],
    standard: VideoStandard,
    filters: DisplayFilters,
) -> Result<(), FrontendError> {
    let error = |source| FrontendError::Screenshot {
        path: path.to_owned(),
        source,
    };
    let file = File::create(path).map_err(|e| error(e.into()))?;
    let width = u32::try_from(FRAME_WIDTH).unwrap_or(u32::MAX);
    let height = u32::try_from(FRAME_HEIGHT).unwrap_or(u32::MAX);
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut data = Vec::with_capacity(frame.len() * 3);
    let mut pixels = [0; FRAME_WIDTH];
    for y in 0..frame.len() / FRAME_WIDTH {
        convert_row(frame, y, standard, filters, &mut pixels);
        data.extend(pixels.iter().flat_map(|&rgb| {
            let [_, r, g, b] = rgb.to_be_bytes();
            [r, g, b]
        }));
    }
    let mut writer = encoder.write_header().map_err(error)?;
    writer.write_image_data(&data).map_err(error)?;
    writer.finish().map_err(error)
}

/// Whether the frontend continues after a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// Continue with the next host frame.
    Continue,
    /// The user asked to quit.
    Quit,
}

/// The machine with the frontend state: the input of the last frame, the pause flag and the
/// typing of a BASIC program (`--bas`, REQ-080).
#[derive(Debug)]
pub struct Frontend {
    /// The emulated machine.
    machine: Machine,
    /// The input of the last host frame.
    input: InputState,
    /// The key map of `--keymap` (REQ-098).
    keymap: KeyMap,
    /// The emulation is paused (F9).
    paused: bool,
    /// The number of frames that [`Frontend::step`] ran.
    frames_run: u64,
    /// The number of machine cycles of the last frame that ran.
    last_frame_cycles: u64,
    /// The typing of the BASIC program, until all keys are typed.
    typist: Option<Typist>,
    /// The audio samples of the last frame that ran (REQ-011).
    audio: Vec<f32>,
    /// The last frame that ran started with a tape inserted and the motor line low
    /// (REQ-082), or with the disk turbo (REQ-095). `false` when the last step ran no frame.
    media_turbo: bool,
    /// The turbo cause of the last frame that ran (REQ-085 criterion 3).
    turbo_cause: Option<TurboCause>,
    /// The trace writer of `--trace` (REQ-086).
    trace: Option<TraceWriter<TraceOutput>>,
    /// `--auto-return` (REQ-092): the frontend presses RETURN for the tape boot, until it
    /// releases the key.
    auto_return: bool,
}

/// The first frame of the RETURN press of `--auto-return` (REQ-092 criterion 1, the frames
/// of REQ-081 criterion 4): 180 (NTSC) or 150 (PAL).
#[must_use]
pub const fn auto_return_frame(standard: VideoStandard) -> u64 {
    match standard {
        VideoStandard::Ntsc => 180,
        VideoStandard::Pal => 150,
    }
}

/// The frames that `--auto-return` holds RETURN (REQ-092 criterion 1).
pub const AUTO_RETURN_FRAMES: u64 = 6;

impl Frontend {
    /// Wraps a machine.
    #[must_use]
    pub fn new(machine: Machine) -> Self {
        Self {
            machine,
            input: InputState::default(),
            keymap: KeyMap::default(),
            paused: false,
            frames_run: 0,
            last_frame_cycles: 0,
            typist: None,
            audio: Vec::new(),
            media_turbo: false,
            turbo_cause: None,
            trace: None,
            auto_return: false,
        }
    }

    /// Gives the frontend the key map of `--keymap` (REQ-098).
    #[must_use]
    pub fn with_keymap(mut self, keymap: KeyMap) -> Self {
        self.keymap = keymap;
        self
    }

    /// Presses RETURN from frame [`auto_return_frame`] for [`AUTO_RETURN_FRAMES`] frames
    /// (`--auto-return`, REQ-092), counted from the cold reset of the tape boot.
    #[must_use]
    pub const fn with_auto_return(mut self) -> Self {
        self.auto_return = true;
        self
    }

    /// Presses or releases RETURN before the frame for `--auto-return` (REQ-092).
    const fn auto_return_key(&mut self) {
        let press = auto_return_frame(self.machine.standard());
        let frame = self.machine.frame_count();
        if frame == press {
            self.machine.key_down(RETURN);
        } else if frame >= press + AUTO_RETURN_FRAMES {
            self.machine.key_up();
            self.auto_return = false;
        }
    }

    /// Writes the trace of REQ-086 with `writer` in the frames that it wants. The other
    /// frames run with the plain `Machine::run_frame`.
    #[must_use]
    pub fn with_trace(mut self, writer: TraceWriter<TraceOutput>) -> Self {
        self.trace = Some(writer);
        self
    }

    /// Takes the trace writer, to finish it at the end of the run.
    pub const fn take_trace(&mut self) -> Option<TraceWriter<TraceOutput>> {
        self.trace.take()
    }

    /// Types `typist`'s keys before the frames that come next (REQ-080). While it types,
    /// the host keys other than quit have no effect.
    #[must_use]
    pub fn with_typist(mut self, typist: Typist) -> Self {
        self.typist = Some(typist);
        self
    }

    /// The typing of the BASIC program, while it is not done.
    #[must_use]
    pub const fn typist(&self) -> Option<&Typist> {
        self.typist.as_ref()
    }

    /// The machine.
    #[must_use]
    pub const fn machine(&self) -> &Machine {
        &self.machine
    }

    /// The machine, for changes outside the key input (for example a test that writes RAM).
    pub const fn machine_mut(&mut self) -> &mut Machine {
        &mut self.machine
    }

    /// The window runs the frames in turbo (no real-time pacing): while the BASIC program
    /// is typed (REQ-080 criterion 7), when the last frame started with a tape inserted
    /// and the motor line low (`Machine::tape_motor_on`, REQ-082 criteria 1 and 2), and when
    /// it started with the disk turbo ([`disk_turbo`], REQ-095).
    #[must_use]
    pub const fn turbo(&self) -> bool {
        self.typist.is_some() || self.media_turbo
    }

    /// The turbo cause of the last frame that ran, or `None` for real-time speed. A step
    /// that runs no frame (pause) does not change it.
    #[must_use]
    pub const fn turbo_cause(&self) -> Option<TurboCause> {
        self.turbo_cause
    }

    /// The emulation is paused.
    #[must_use]
    pub const fn paused(&self) -> bool {
        self.paused
    }

    /// The number of frames that [`Frontend::step`] and [`Frontend::run_frames`] ran.
    #[must_use]
    pub const fn frames_run(&self) -> u64 {
        self.frames_run
    }

    /// The number of machine cycles of the last frame that [`Frontend::step`] or
    /// [`Frontend::run_frames`] ran (REQ-002 criterion 4), or 0 before the first frame.
    #[must_use]
    pub const fn last_frame_cycles(&self) -> u64 {
        self.last_frame_cycles
    }

    /// The audio samples of the frame that the last [`Frontend::step`] ran, from
    /// `Machine::drain_audio`. Empty when the step ran no frame (pause), and while the core
    /// makes no samples (REQ-011).
    #[must_use]
    pub fn audio(&self) -> &[f32] {
        &self.audio
    }

    /// Runs one frame and counts it. Before the frame, the typist presses or releases a key.
    /// After the frame, the audio samples of the frame replace the samples of the last frame,
    /// so that they do not collect in headless mode. When the turbo cause changes, a record
    /// of the category `frontend` goes out before the frame (REQ-085 criterion 3).
    fn run_frame(&mut self) -> Result<(), FrontendError> {
        if self.auto_return {
            self.auto_return_key();
        }
        if let Some(typist) = &mut self.typist {
            typist.before_frame(&mut self.machine).map_err(|NotReady| {
                FrontendError::BasicNotStarted {
                    frames: READY_TIMEOUT_FRAMES,
                }
            })?;
            if typist.done() {
                self.typist = None;
            }
        }
        let cause = if self.typist.is_some() {
            Some(TurboCause::Typing)
        } else if self.machine.tape_motor_on() {
            Some(TurboCause::TapeMotor)
        } else if disk_turbo(&self.machine) {
            Some(TurboCause::DiskDrive)
        } else {
            None
        };
        self.media_turbo = matches!(cause, Some(TurboCause::TapeMotor | TurboCause::DiskDrive));
        if cause != self.turbo_cause {
            self.turbo_cause = cause;
            record(
                &self.machine,
                match cause {
                    Some(TurboCause::Typing) => "turbo on (BASIC typing)",
                    Some(TurboCause::TapeMotor) => "turbo on (tape motor)",
                    Some(TurboCause::DiskDrive) => "turbo on (disk drive)",
                    None => "turbo off",
                },
            );
        }
        let start = self.machine.cycle_count();
        match &mut self.trace {
            Some(trace) if trace.wants(self.machine.frame_count()) => {
                let _end: RunEnd = self.machine.run_frame_with(trace);
            }
            _ => self.machine.run_frame(),
        }
        self.last_frame_cycles = self.machine.cycle_count() - start;
        self.frames_run += 1;
        self.audio.clear();
        self.machine.drain_audio(&mut self.audio);
        Ok(())
    }

    /// One host frame with no game controller input.
    ///
    /// # Errors
    /// [`FrontendError::BasicNotStarted`] when the typist does not see the `Ready` prompt.
    pub fn step(&mut self, keys: &[HostKey]) -> Result<Flow, FrontendError> {
        self.step_with_input(keys, &[ControllerState::default(); 2])
    }

    /// One host frame: sends the host keys and game controllers to the machine, then runs
    /// one frame unless paused. While a BASIC program is typed, only quit has an effect.
    ///
    /// # Errors
    /// [`FrontendError::BasicNotStarted`] when the typist does not see the `Ready` prompt.
    pub fn step_with_input(
        &mut self,
        keys: &[HostKey],
        controllers: &[ControllerState; 2],
    ) -> Result<Flow, FrontendError> {
        self.audio.clear();
        self.media_turbo = false;
        let input = InputState::from_input_with(&self.keymap, keys, controllers, &self.input);
        if input.quit {
            return Ok(Flow::Quit);
        }
        if self.typist.is_some() {
            return self.run_frame().map(|()| Flow::Continue);
        }
        self.apply(&input);
        self.input = input;
        if !self.paused {
            self.run_frame()?;
        }
        Ok(Flow::Continue)
    }

    /// Runs `frames` frames without input (headless mode, REQ-013).
    /// # Errors
    /// [`FrontendError::BasicNotStarted`] when the typist does not see the `Ready` prompt.
    pub fn run_frames(&mut self, frames: u64) -> Result<(), FrontendError> {
        for _ in 0..frames {
            self.run_frame()?;
        }
        Ok(())
    }

    /// Sends the changes from the last input to `input` to the machine.
    fn apply(&mut self, input: &InputState) {
        let previous = &self.input;
        let machine = &mut self.machine;
        // While an Atari key is down, the key code gives SHIFT; else the host Shift keys.
        let shift = input.key.is_none() && input.shift;
        if shift != (previous.key.is_none() && previous.shift) {
            machine.set_shift(shift);
        }
        if input.key != previous.key {
            match input.key {
                Some(code) => machine.key_down(code),
                None => machine.key_up(),
            }
        }
        machine.set_break(input.break_key);
        machine.set_console_keys(input.console);
        machine.set_joystick(0, input.joystick);
        machine.set_joystick(1, input.joystick2);
        if input.reset && !previous.reset {
            machine.press_reset();
        }
        if input.cold_reset && !previous.cold_reset {
            record(machine, "cold reset (F10)");
            machine.power_on();
        }
        if input.pause && !previous.pause {
            self.paused = !self.paused;
            record(
                &self.machine,
                if self.paused { "paused" } else { "continued" },
            );
        }
    }
}

/// Frame pacing: the time to wait after each frame, so that the frames come at the frame
/// rate of the machine (REQ-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacer {
    /// The time of one frame.
    period: Duration,
    /// The time at which the next frame starts.
    next: Instant,
    /// The last frame ended after the start time of the next frame.
    late: bool,
}

/// The largest delay that the pacing catches up.
///
/// When the frontend is more late than this (for example after a stop of the host), the
/// pacing starts again from the current time. A smaller delay is caught up: the frames run
/// without a wait until they are on time again.
pub const MAX_LATE: Duration = Duration::from_millis(100);

impl Pacer {
    /// Starts the pacing at `now` for the frame rate of `standard`.
    #[must_use]
    pub fn new(standard: VideoStandard, now: Instant) -> Self {
        let period = Duration::from_secs_f64(1.0 / standard.frames_per_second());
        Self {
            period,
            next: now + period,
            late: false,
        }
    }

    /// The time of one frame.
    #[must_use]
    pub const fn period(&self) -> Duration {
        self.period
    }

    /// Moves the time of the next frame by `seconds` (positive: later). The audio output
    /// gives this correction from the level of its ring (REQ-011,
    /// `SampleRing::correction`), so that the frames follow the clock of the audio device.
    pub fn correct(&mut self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        let shift = Duration::from_secs_f64(seconds.abs().min(1.0));
        if seconds > 0.0 {
            self.next += shift;
        } else {
            self.next = self.next.checked_sub(shift).unwrap_or(self.next);
        }
    }

    /// Called at `now`, after a frame: returns the time to wait until the next frame. When
    /// the frontend is more than [`MAX_LATE`] late, the pacing starts again from `now`.
    pub fn wait(&mut self, now: Instant) -> Duration {
        let wait = self.next.saturating_duration_since(now);
        if now > self.next + MAX_LATE {
            self.next = now + self.period;
            self.late = false;
        } else {
            self.late = now > self.next;
            self.next += self.period;
        }
        wait
    }

    /// The last [`Pacer::wait`] was called after the start time of the next frame, by at
    /// most [`MAX_LATE`]: the next frame must run at once to catch up.
    #[must_use]
    pub const fn late(&self) -> bool {
        self.late
    }
}

/// The host time after which the window shows the next frame in turbo (REQ-080), or while
/// the real-time pacing catches up (REQ-007).
///
/// While the window types a BASIC program (criterion 7), one frame and one window update
/// take much less than 50 ms, so the window shows a frame at least every 100 ms.
pub const TURBO_PRESENT_INTERVAL: Duration = Duration::from_millis(50);

/// What the window does after a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AfterFrame {
    /// Show the frame in the window.
    pub present: bool,
    /// The time to wait before the next frame.
    pub wait: Duration,
}

/// The frame pacing of the window: real time or turbo.
///
/// Real time is [`Pacer`] (REQ-007). When a frame ends late (for example because the window update
/// waited for the display), the window does not show the next frame, so that the frames catch up;
/// it still shows a frame each [`TURBO_PRESENT_INTERVAL`]. Turbo is used while a BASIC program is
/// typed (REQ-080 criterion 7). In turbo, the frames run without a wait, and the window shows a
/// frame each [`TURBO_PRESENT_INTERVAL`] of host time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacing {
    /// The video standard, for a new [`Pacer`] after turbo.
    standard: VideoStandard,
    /// The real-time pacing.
    pacer: Pacer,
    /// The time at which the window showed a frame last.
    last_present: Instant,
    /// The last frame ran in turbo.
    turbo: bool,
}

impl Pacing {
    /// Starts the pacing at `now`, when the window shows its first frame.
    #[must_use]
    pub fn new(standard: VideoStandard, now: Instant) -> Self {
        Self {
            standard,
            pacer: Pacer::new(standard, now),
            last_present: now,
            turbo: false,
        }
    }

    /// Moves the time of the next real-time frame by `seconds` ([`Pacer::correct`]). In
    /// turbo, it has no effect.
    pub fn correct(&mut self, seconds: f64) {
        if !self.turbo {
            self.pacer.correct(seconds);
        }
    }

    /// Called at `now`, after a frame. `turbo` is `true` while the BASIC program is typed
    /// ([`Frontend::typist`]). After turbo, the real-time pacing starts again from `now`.
    pub fn after_frame(&mut self, turbo: bool, now: Instant) -> AfterFrame {
        if turbo {
            self.turbo = true;
            let present =
                now.saturating_duration_since(self.last_present) >= TURBO_PRESENT_INTERVAL;
            if present {
                self.last_present = now;
            }
            return AfterFrame {
                present,
                wait: Duration::ZERO,
            };
        }
        if self.turbo {
            self.turbo = false;
            self.pacer = Pacer::new(self.standard, now);
        }
        let wait = self.pacer.wait(now);
        let present = !self.pacer.late()
            || now.saturating_duration_since(self.last_present) >= TURBO_PRESENT_INTERVAL;
        if present {
            self.last_present = now;
        }
        AfterFrame { present, wait }
    }
}

/// The audio output as the frame loop sees it ([`AudioSink`], or a fake device in the tests).
pub trait FrameAudio {
    /// Sends the samples of one frame ([`AudioSink::push`]).
    fn send_frame(&mut self, samples: &[f32]);
    /// Stops the sound ([`AudioSink::stop`]): pause and turbo. This is not an underrun.
    fn stop_sound(&mut self);
    /// The correction of the next frame wait in seconds ([`AudioSink::correction`]).
    fn wait_correction(&self) -> f64;
    /// The number of underruns since the start ([`AudioSink::underrun_count`], REQ-083).
    fn underruns(&self) -> u64;
}

impl FrameAudio for AudioSink {
    fn send_frame(&mut self, samples: &[f32]) {
        Self::push(self, samples);
    }

    fn stop_sound(&mut self) {
        Self::stop(self);
    }

    fn wait_correction(&self) -> f64 {
        Self::correction(self)
    }

    fn underruns(&self) -> u64 {
        Self::underrun_count(self)
    }
}

/// The frame loop after [`Frontend::step`] at `now`: the audio, then the pacing.
///
/// `docs/design/architecture.md`, "Turbo while the tape motor runs": in turbo
/// ([`Frontend::turbo`]) or while paused, the sound stops (REQ-082 criterion 5); else the
/// samples of the frame go to `audio`, and its level corrects the wait (REQ-011). Then
/// [`Pacing::after_frame`] gives the wait and whether to show the frame.
pub fn after_step(
    frontend: &Frontend,
    pacing: &mut Pacing,
    audio: &mut impl FrameAudio,
    now: Instant,
) -> AfterFrame {
    let turbo = frontend.turbo();
    if turbo || frontend.paused() {
        audio.stop_sound();
    } else {
        audio.send_frame(frontend.audio());
        pacing.correct(audio.wait_correction());
    }
    pacing.after_frame(turbo, now)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "the pacing tests measure the host time; the core reads no clock (REQ-014)"
)]
mod tests;
