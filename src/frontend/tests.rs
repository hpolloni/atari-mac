use std::env::temp_dir;
use std::fs::{self, create_dir_all, write};
use std::path::{Path, PathBuf};
use std::process::id;
use std::time::{Duration, Instant};

use crate::host_key::HostKey;
use atari_core::gtia::{FRAME_HEIGHT, FRAME_WIDTH};
use atari_core::media::{CartKind, DiskImage, MediaError, Tape, Xex};
use atari_core::{Machine, MachineConfig, VideoStandard, keyboard, palette};

use super::{
    AfterFrame, DisplayFilters, Flow, FrameAudio, Frontend, Pacer, Pacing, TURBO_PRESENT_INTERVAL,
    TurboCause, after_step, cartridge_from_file, convert_row, load_machine, render, window_size,
    window_title, xex_warnings,
};
use crate::audio::{MAX_CORRECTION, SampleRing};
use crate::bas::{CH, READY_TIMEOUT_FRAMES, Typist, program_codes};
use crate::cli::Options;
use crate::controller::ControllerState;
use crate::error::FrontendError;

fn machine() -> Machine {
    Machine::new(MachineConfig {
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
    .unwrap()
}

fn temp_file(name: &str, size: usize) -> PathBuf {
    let dir = temp_dir().join(format!("atari-mac-unit-{}", id()));
    create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    write(&path, vec![0; size]).unwrap();
    path
}

fn step(frontend: &mut Frontend, keys: &[HostKey]) {
    assert_eq!(frontend.step(keys).unwrap(), Flow::Continue, "{keys:?}");
}

/// Verifies REQ-605: a `--cart` file that starts with `CART` loads as a CAR file, and
/// other files as raw images (REQ-604). A bad CAR file gives its CAR error (REQ-606).
#[test]
fn cart_file_car_or_raw() {
    let data = vec![0x01_u8; 0x2000];
    let mut car = b"CART".to_vec();
    car.extend(1_u32.to_be_bytes());
    car.extend(0x2000_u32.to_be_bytes());
    car.extend([0; 4]);
    car.extend(&data);
    let kind = |bytes: Vec<u8>| cartridge_from_file(bytes).map(|cart| cart.kind());
    assert_eq!(kind(car.clone()), Ok(CartKind::Standard8k), "CAR type 1");
    assert_eq!(kind(data), Ok(CartKind::Standard8k), "raw 8 KB");
    car.truncate(100);
    assert_eq!(
        kind(car),
        Err(MediaError::CarSize {
            car_type: 1,
            expected: 0x2000,
            actual: 84
        }),
        "short CAR file"
    );
    assert_eq!(
        kind(vec![0; 100]),
        Err(MediaError::BadSize(100)),
        "raw 100 bytes"
    );
}

#[test]
fn window_size_is_scaled() {
    assert_eq!(window_size(2), (768, 480), "default scale 2");
    assert_eq!(window_size(3), (1152, 720), "scale 3");
}

#[test]
fn title_names_the_media() {
    assert_eq!(window_title(None), "atari-mac", "no media");
    assert_eq!(
        window_title(Some(Path::new("/games/star raiders.car"))),
        "atari-mac - star raiders.car",
        "cartridge"
    );
}

#[test]
fn render_scales_each_pixel_to_a_block() {
    let mut frame = vec![0_u8; FRAME_WIDTH * FRAME_HEIGHT];
    frame[0] = 0x0E;
    frame[FRAME_WIDTH + 1] = 0x94;
    frame[FRAME_WIDTH * FRAME_HEIGHT - 1] = 0x46;
    for scale in [1, 2, 3] {
        let mut out = vec![1, 2, 3];
        render(
            &frame,
            VideoStandard::Ntsc,
            DisplayFilters::default(),
            scale,
            &mut out,
        );
        let (width, height) = window_size(scale);
        assert_eq!(out.len(), width * height, "size at scale {scale}");
        for y in 0..height {
            for x in 0..width {
                let color = frame[(y / scale) * FRAME_WIDTH + x / scale];
                assert_eq!(
                    out[y * width + x],
                    palette::rgb(VideoStandard::Ntsc, color),
                    "pixel ({x}, {y}) at scale {scale}"
                );
            }
        }
    }
}

#[test]
fn xex_warnings_name_defect_and_loader_conflict() {
    let good = Xex::parse(&[0xFF, 0xFF, 0x00, 0x20, 0x00, 0x20, 0x60]).unwrap();
    assert!(xex_warnings(&good).is_empty(), "a complete file");
    let bad = Xex::parse(&[
        0xFF, 0xFF, 0x00, 0x08, 0x00, 0x08, 0x60, 0x00, 0x30, 0x10, 0x30,
    ])
    .unwrap();
    let warnings = xex_warnings(&bad);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].contains("at offset 7"), "{warnings:?}");
    assert!(warnings[1].contains("$0800"), "{warnings:?}");
}

#[test]
fn load_machine_reports_the_bad_file() {
    let os = temp_file("os.rom", 0x4000);
    let basic = temp_file("basic.rom", 0x2000);
    let small = temp_file("small.rom", 100);
    let cart = temp_file("cart.rom", 0x2000);
    let options = Options {
        os: os.clone(),
        basic,
        cart: Some(cart),
        ..Options::default()
    };
    assert!(load_machine(&options, 48_000).is_ok(), "valid files");
    for (bad, expect_path) in [
        (
            Options {
                os: small.clone(),
                ..options.clone()
            },
            &small,
        ),
        (
            Options {
                basic: small.clone(),
                ..options.clone()
            },
            &small,
        ),
    ] {
        match load_machine(&bad, 48_000) {
            Err(FrontendError::Rom { path, .. }) => assert_eq!(&path, expect_path, "ROM"),
            other => panic!("{bad:?} gave {other:?}"),
        }
    }
    let bad_cart = Options {
        cart: Some(small.clone()),
        ..options.clone()
    };
    assert!(
        matches!(load_machine(&bad_cart, 48_000), Err(FrontendError::Media { path, .. }) if path == small),
        "cartridge"
    );
    let missing = Options {
        os: os.with_file_name("missing.rom"),
        ..options
    };
    assert!(
        matches!(
            load_machine(&missing, 48_000),
            Err(FrontendError::Read { .. })
        ),
        "missing file"
    );
}

#[test]
fn step_runs_one_frame_and_quits() {
    let mut frontend = Frontend::new(machine());
    assert_eq!(frontend.step(&[]).unwrap(), Flow::Continue, "no keys");
    assert_eq!(frontend.machine().frame_count(), 1, "one frame");
    assert_eq!(frontend.frames_run(), 1, "one frame run");
    assert_eq!(
        frontend
            .step(&[HostKey::LeftSuper, HostKey::Escape])
            .unwrap(),
        Flow::Quit,
        "Command + Escape"
    );
    assert_eq!(frontend.machine().frame_count(), 1, "no frame after quit");
    frontend.run_frames(3).unwrap();
    assert_eq!(frontend.machine().frame_count(), 4, "headless frames");
    assert_eq!(frontend.frames_run(), 4, "all frames counted");
    assert_eq!(
        frontend.last_frame_cycles(),
        u64::from(VideoStandard::Ntsc.cycles_per_frame()),
        "cycles of the last frame"
    );
}

#[test]
fn keys_reach_the_machine() {
    let mut frontend = Frontend::new(machine());
    for keys in [
        &[HostKey::LeftShift][..],
        &[HostKey::LeftShift, HostKey::A],
        &[HostKey::A, HostKey::B],
        &[HostKey::F2, HostKey::F7, HostKey::Up, HostKey::LeftAlt],
        &[HostKey::F5],
        &[],
    ] {
        step(&mut frontend, keys);
    }
    // TRIG0 (joystick 1 trigger) reads 1 when the trigger is up.
    assert_eq!(frontend.machine().peek(0xD010), 1, "trigger released");
    step(&mut frontend, &[HostKey::LeftAlt]);
    assert_eq!(frontend.machine().peek(0xD010), 0, "trigger pressed");
    let mut controllers = [ControllerState::default(); 2];
    controllers[1].fire = true;
    let flow = frontend.step_with_input(&[], &controllers).unwrap();
    assert_eq!(flow, Flow::Continue, "controller 2");
    assert_eq!(frontend.machine().peek(0xD011), 0, "trigger 1 pressed");
    frontend.machine_mut().poke_ram(0x1234, 0x99);
    step(&mut frontend, &[HostKey::F10]);
    assert_eq!(
        frontend.machine().peek_ram(0x1234),
        0,
        "F10 (cold reset) clears RAM"
    );
    frontend.machine_mut().poke_ram(0x1234, 0x99);
    step(&mut frontend, &[HostKey::F10]);
    assert_eq!(
        frontend.machine().peek_ram(0x1234),
        0x99,
        "a held F10 resets only once"
    );
}

/// While a program is typed, the host keys except quit have no effect, and a machine
/// without the `Ready` prompt stops the frontend after the timeout (REQ-080).
#[test]
fn typing_ignores_host_keys_until_ready_timeout() {
    let mut frontend = Frontend::new(machine()).with_typist(Typist::new(vec![keyboard::A]));
    assert!(frontend.typist().is_some(), "typing");
    step(&mut frontend, &[HostKey::F9]);
    assert!(!frontend.paused(), "F9 does not pause while typing");
    assert_eq!(frontend.frames_run(), 1, "one frame");
    frontend
        .run_frames(u64::from(READY_TIMEOUT_FRAMES) - 1)
        .unwrap();
    assert!(
        matches!(
            frontend.step(&[]),
            Err(FrontendError::BasicNotStarted { frames: 600 })
        ),
        "timeout in step"
    );
    assert!(
        matches!(
            frontend.run_frames(1),
            Err(FrontendError::BasicNotStarted { .. })
        ),
        "timeout in run_frames"
    );
    assert_eq!(
        frontend
            .step(&[HostKey::LeftSuper, HostKey::Escape])
            .unwrap(),
        Flow::Quit,
        "quit while typing"
    );
}

/// Verifies REQ-080: in the window, the frames run without the real-time pacing from the
/// start of the machine until the typing is done, a frame is shown at least every 100 ms
/// of host time, and then the frames run at real-time speed again (criterion 7).
///
/// The test drives `Frontend::step` and `Pacing::after_frame` as the window loop does,
/// with a fake clock: each frame takes 3 ms of host time. The machine has no OS; the
/// `Ready` row and an empty `CH` are written to its RAM.
#[test]
fn bas_turbo_until_typed() {
    let mut machine = machine();
    machine.poke_ram(0x58, 0x00);
    machine.poke_ram(0x59, 0x10);
    for (i, code) in [0x32, 0x65, 0x61, 0x64, 0x79].into_iter().enumerate() {
        machine.poke_ram(0x1000 + u16::try_from(i).unwrap(), code);
    }
    machine.poke_ram(CH, 0xFF);
    let codes = program_codes(Path::new("p.bas"), "10 PRINT \"AA11\"\n", true).unwrap();
    let mut frontend = Frontend::new(machine).with_typist(Typist::new(codes));
    let frame_time = Duration::from_millis(3);
    let start = Instant::now();
    let mut pacing = Pacing::new(VideoStandard::Ntsc, start);
    let period = Pacer::new(VideoStandard::Ntsc, start).period();
    let mut clock = start;
    let mut last_present = start;
    let mut longest_gap = Duration::ZERO;
    let mut turbo_frames = 0_u32;
    let mut shown = false;
    while frontend.typist().is_some() {
        step(&mut frontend, &[]);
        clock += frame_time;
        let after = pacing.after_frame(frontend.typist().is_some(), clock);
        if frontend.typist().is_some() {
            turbo_frames += 1;
            assert_eq!(after.wait, Duration::ZERO, "no wait in turbo");
        }
        if after.present {
            longest_gap = longest_gap.max(clock - last_present);
            last_present = clock;
        }
        shown = after.present;
        clock += after.wait;
    }
    assert!(turbo_frames > 40, "the typing took {turbo_frames} frames");
    assert!(
        clock - start < period * turbo_frames / 4,
        "turbo is faster than real time: {:?}",
        clock - start
    );
    assert!(
        longest_gap >= TURBO_PRESENT_INTERVAL && longest_gap <= Duration::from_millis(100),
        "a frame at least every 100 ms: {longest_gap:?}"
    );
    assert!(shown, "the frame after the typing is shown");
    // Real-time speed again: each frame is shown, and a frame takes one period.
    for frame in 0..10 {
        let before = clock;
        step(&mut frontend, &[]);
        clock += frame_time;
        let after = pacing.after_frame(frontend.typist().is_some(), clock);
        assert!(after.present, "frame {frame} is shown");
        clock += after.wait;
        assert!(
            (clock - before).abs_diff(period) < Duration::from_micros(1),
            "frame {frame} takes one period: {:?}",
            clock - before
        );
    }
}

/// While paused, `Machine::frame_count` does not change for 60 host frames.
///
/// Verifies REQ-017
#[test]
fn pause_stops_frames() {
    let mut frontend = Frontend::new(machine());
    step(&mut frontend, &[]);
    step(&mut frontend, &[HostKey::F9]);
    assert!(frontend.paused(), "F9 pauses");
    let frames = frontend.machine().frame_count();
    let start = Instant::now();
    let mut pacer = Pacer::new(VideoStandard::Ntsc, start);
    let mut clock = start;
    for _ in 0..60 {
        step(&mut frontend, &[HostKey::F9]);
        clock += pacer.wait(clock);
    }
    assert_eq!(
        frontend.machine().frame_count(),
        frames,
        "no frame while paused"
    );
    assert!(clock > start, "the fake clock advanced");
    step(&mut frontend, &[]);
    step(&mut frontend, &[HostKey::F9]);
    assert!(!frontend.paused(), "F9 again continues");
    assert_eq!(
        frontend.machine().frame_count(),
        frames + 1,
        "frames run again"
    );
}

/// A fake audio device: it takes `chunk` samples from the ring each `chunk / rate`
/// seconds of the fake clock, as the `cpal` callback does.
struct FakeDevice {
    /// The sample rate of the device clock (it can differ from the nominal rate).
    rate: f64,
    /// The samples of one callback.
    chunk: u32,
    /// The time of the next callback, in seconds from the start.
    next: f64,
}

impl FakeDevice {
    /// Runs the callbacks up to `until` seconds from the start.
    fn run_until(&mut self, ring: &mut SampleRing, until: f64) {
        loop {
            if self.next > until {
                break;
            }
            ring.fill_with(usize::try_from(self.chunk).unwrap(), |_| {});
            self.next += f64::from(self.chunk) / self.rate;
        }
    }
}

/// The result of [`simulate`].
struct Simulated {
    /// The fake host time of all frames.
    elapsed: Duration,
    /// The ring after the frames.
    ring: SampleRing,
}

/// Runs `frames` frames of the window loop (architecture.md steps 2, 4 and 5) with a
/// fake clock: each frame takes 3 ms of host time and makes `sample_rate / frame rate`
/// samples (none when `sample_rate` is 0, as the core before POKEY audio). The ring
/// gets the samples, its level corrects the wait, and `device` takes the samples.
fn simulate(standard: VideoStandard, sample_rate: u32, device: FakeDevice) -> Simulated {
    simulate_frames(standard, sample_rate, device, 600, Duration::ZERO)
}

/// [`simulate`] with `frames` frames, and a window update that takes `present` of host
/// time for each shown frame (as the window waits for the display). The wait after a
/// shown frame is the wait minus the update time, as in `window::run`.
fn simulate_frames(
    standard: VideoStandard,
    sample_rate: u32,
    mut device: FakeDevice,
    frames: u32,
    present: Duration,
) -> Simulated {
    let rate = if sample_rate == 0 {
        48_000
    } else {
        sample_rate
    };
    let mut ring = SampleRing::new(rate);
    let start = Instant::now();
    let mut pacing = Pacing::new(standard, start);
    let mut clock = start;
    let per_frame = f64::from(sample_rate) / standard.frames_per_second();
    let mut made = 0.0_f64;
    let mut pushed = 0_u64;
    let mut samples = Vec::new();
    for _ in 0..frames {
        clock += Duration::from_millis(3);
        device.run_until(&mut ring, (clock - start).as_secs_f64());
        made += per_frame;
        samples.clear();
        loop {
            if f64::from(u32::try_from(pushed).unwrap()) + 1.0 > made {
                break;
            }
            samples.push(0.25);
            pushed += 1;
        }
        ring.push(&samples);
        pacing.correct(ring.correction(rate));
        let after = pacing.after_frame(false, clock);
        let mut wait = after.wait;
        if after.present {
            clock += present;
            device.run_until(&mut ring, (clock - start).as_secs_f64());
            wait = wait.saturating_sub(present);
        }
        clock += wait;
        device.run_until(&mut ring, (clock - start).as_secs_f64());
    }
    Simulated {
        elapsed: clock - start,
        ring,
    }
}

/// The device of a host: `rate` Hz, callbacks of 512 samples.
const fn device(rate: f64) -> FakeDevice {
    FakeDevice {
        rate,
        chunk: 512,
        next: 0.0,
    }
}

/// Verifies REQ-007: 600 frames take 600 frame periods of host time (10.013 s NTSC,
/// 12.034 s PAL) within 1 percent, with the audio level correction on (a device at
/// the nominal rate, at 0.2 percent off, and with callbacks of 2048 samples), and
/// exactly without audio samples (criterion 1, with a fake clock). A window update
/// that takes 15 ms (frame and update longer than one frame period) does not slow
/// the emulation: the late frames are not shown.
#[test]
fn paced_frames_keep_the_frame_rate() {
    for standard in [VideoStandard::Ntsc, VideoStandard::Pal] {
        let expected = 600.0 / standard.frames_per_second();
        for rate in [0, 48_000] {
            let slow = simulate_frames(
                standard,
                rate,
                device(48_000.0),
                600,
                Duration::from_millis(15),
            );
            let seconds = slow.elapsed.as_secs_f64();
            assert!(
                (seconds - expected).abs() <= expected * 0.01,
                "{standard:?} {rate} Hz, slow window: {seconds} s, not {expected} s"
            );
            assert_eq!(slow.ring.underruns(), 0, "slow window: no underrun");
        }
        let expected = 600.0 / standard.frames_per_second();
        let cases = [
            (48_000, device(48_000.0)),
            (44_100, device(44_100.0)),
            (48_000, device(48_096.0)),
            (48_000, device(47_904.0)),
            (
                48_000,
                FakeDevice {
                    rate: 48_000.0,
                    chunk: 2048,
                    next: 0.0,
                },
            ),
        ];
        for (rate, dev) in cases {
            let dev_rate = dev.rate;
            let run = simulate(standard, rate, dev);
            let seconds = run.elapsed.as_secs_f64();
            assert!(
                (seconds - expected).abs() <= expected * 0.01,
                "{standard:?} {rate} Hz on a {dev_rate} Hz device: {seconds} s, not {expected} s"
            );
            assert!(
                run.ring.playing(),
                "{standard:?} {rate} Hz: the sound plays"
            );
        }
        let silent = simulate(standard, 0, device(48_000.0));
        assert!(
            (silent.elapsed.as_secs_f64() - expected).abs() < 1e-3,
            "{standard:?} without samples: {:?}",
            silent.elapsed
        );
        assert!(!silent.ring.playing(), "no samples, no sound");
    }
}

/// Verifies REQ-011: with the samples of each frame in the ring and the level
/// correction of the frame wait, the device callbacks have no underrun at real-time
/// speed: for 10 s and for 10 minutes, at the nominal device rate and with a device
/// clock 0.2 percent fast or slow (criterion 1, with a fake clock and a fake device).
/// Without samples (the core before POKEY audio), nothing blocks and no underrun is
/// counted.
#[test]
fn audio_ring_has_no_underruns() {
    for (frames, dev_rate, chunk) in [
        (600, 48_000.0, 512),
        (600, 48_096.0, 512),
        (600, 47_904.0, 512),
        (600, 48_000.0, 2048),
        (36_000, 48_096.0, 512),
        (36_000, 47_904.0, 512),
    ] {
        let dev = FakeDevice {
            rate: dev_rate,
            chunk,
            next: 0.0,
        };
        let run = simulate_frames(VideoStandard::Ntsc, 48_000, dev, frames, Duration::ZERO);
        assert_eq!(
            run.ring.underruns(),
            0,
            "{frames} frames on a {dev_rate} Hz device, callbacks of {chunk}"
        );
        assert_eq!(run.ring.dropped(), 0, "{frames} frames: no sample dropped");
        assert!(
            run.ring.queued() <= run.ring.target() * 2,
            "{frames} frames: the level stays near the target: {}",
            run.ring.queued()
        );
    }
    let silent = simulate(VideoStandard::Ntsc, 0, device(48_000.0));
    assert_eq!(silent.ring.underruns(), 0, "no samples: no underrun");
    assert_eq!(silent.ring.received(), 0, "no samples");
}

/// Verifies REQ-011: each step gives the samples of its own frame from
/// `Machine::drain_audio` (at most one frame of samples, none while paused), so that
/// they do not collect. The core before POKEY audio gives none.
#[test]
fn step_hands_over_the_frame_audio() {
    let mut frontend = Frontend::new(machine());
    let most = 48_000.0 / VideoStandard::Ntsc.frames_per_second() + 2.0;
    for _ in 0..5 {
        step(&mut frontend, &[]);
        let count = f64::from(u32::try_from(frontend.audio().len()).unwrap());
        assert!(count <= most, "one frame of samples, not {count}");
    }
    frontend.run_frames(10).unwrap();
    let count = f64::from(u32::try_from(frontend.audio().len()).unwrap());
    assert!(count <= most, "headless: one frame of samples, not {count}");
    step(&mut frontend, &[HostKey::F9]);
    assert!(frontend.paused(), "paused");
    step(&mut frontend, &[]);
    assert!(frontend.audio().is_empty(), "no samples while paused");
}

/// Verifies REQ-007: the pacer waits one frame period, and an audio correction moves
/// the time of the next frame.
#[test]
fn pacer_keeps_the_frame_rate() {
    let start = Instant::now();
    let mut pacer = Pacer::new(VideoStandard::Ntsc, start);
    let period = pacer.period();
    assert!(
        (period.as_secs_f64() - 1.0 / 59.9227).abs() < 1e-6,
        "NTSC period {period:?}"
    );
    // A frame that took no time waits one period.
    assert_eq!(pacer.wait(start), period, "first wait");
    // A frame that took half a period waits the other half.
    let now = start + period + period / 2;
    let wait = pacer.wait(now);
    assert!(
        wait.abs_diff(period / 2) < Duration::from_micros(1),
        "second wait {wait:?}"
    );
    // A frontend that is far behind does not wait and starts again.
    let late = now + period * 10;
    assert_eq!(pacer.wait(late), Duration::ZERO, "late frame");
    assert_eq!(pacer.wait(late), period, "pacing restarted");
    // The audio level moves the next frame later or earlier.
    let now = late + period;
    pacer.correct(0.001);
    let wait = pacer.wait(now);
    assert!(
        wait.abs_diff(period + Duration::from_millis(1)) < Duration::from_micros(1),
        "later: {wait:?}"
    );
    let now = now + wait;
    pacer.correct(-0.001);
    let wait = pacer.wait(now);
    assert!(
        wait.abs_diff(period.checked_sub(Duration::from_millis(1)).unwrap())
            < Duration::from_micros(1),
        "earlier: {wait:?}"
    );
    // In turbo, the correction has no effect.
    let mut pacing = Pacing::new(VideoStandard::Ntsc, start);
    assert_eq!(
        pacing.after_frame(true, start).wait,
        Duration::ZERO,
        "turbo"
    );
    pacing.correct(0.001);
    assert_eq!(
        pacing.after_frame(true, start).wait,
        Duration::ZERO,
        "turbo: no wait"
    );
}

/// Verifies REQ-411, REQ-412: converts a frame with the default frontend settings and
/// compares each pixel with `palette::rgb` (REQ-411 and REQ-412 criterion 1: the display
/// filters are off by default).
#[test]
fn display_filters_off_by_default() {
    let filters = Options::default().filters;
    assert_eq!(filters, DisplayFilters::default(), "no filter by default");
    let frame: Vec<u8> = (0..FRAME_WIDTH * FRAME_HEIGHT)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    for standard in [VideoStandard::Ntsc, VideoStandard::Pal] {
        let mut out = Vec::new();
        render(&frame, standard, filters, 1, &mut out);
        for (i, (&pixel, &color)) in out.iter().zip(&frame).enumerate() {
            assert_eq!(
                pixel,
                palette::rgb(standard, color),
                "{standard:?} pixel {i}"
            );
        }
    }
}

/// Verifies REQ-019: each filter works only on its own video standard, and PAL blending
/// keeps row 0 (REQ-411, REQ-412).
#[test]
fn filters_apply_to_their_standard() {
    let frame: Vec<u8> = (0..FRAME_WIDTH * FRAME_HEIGHT)
        .map(|i| if i % 2 == 0 { 0x0E } else { 0x48 })
        .collect();
    let both = DisplayFilters {
        artifacting: true,
        pal_blending: true,
    };
    let row = |y: usize| &frame[y * FRAME_WIDTH..(y + 1) * FRAME_WIDTH];
    let mut out = [0; FRAME_WIDTH];
    let mut expected = [0; FRAME_WIDTH];
    convert_row(&frame, 5, VideoStandard::Ntsc, both, &mut out);
    palette::artifact_ntsc_row(row(5), &mut expected);
    assert_eq!(out, expected, "NTSC: artifacting");
    convert_row(&frame, 5, VideoStandard::Pal, both, &mut out);
    palette::pal_blend_row(row(4), row(5), &mut expected);
    assert_eq!(out, expected, "PAL: blending");
    convert_row(&frame, 0, VideoStandard::Pal, both, &mut out);
    let plain: Vec<u32> = row(0)
        .iter()
        .map(|&c| palette::rgb(VideoStandard::Pal, c))
        .collect();
    assert_eq!(out[..], plain[..], "PAL: row 0 is not blended");
}

/// The frame loop audio of the tests: a [`SampleRing`] that a [`FakeDevice`] plays.
struct FakeAudio {
    /// The ring.
    ring: SampleRing,
    /// The sample rate of the ring.
    rate: u32,
}

impl FrameAudio for FakeAudio {
    fn send_frame(&mut self, samples: &[f32]) {
        self.ring.push(samples);
    }

    fn stop_sound(&mut self) {
        self.ring.stop();
    }

    fn wait_correction(&self) -> f64 {
        self.ring.correction(self.rate)
    }

    fn underruns(&self) -> u64 {
        self.ring.underruns()
    }
}

/// The RAM byte that the motor test program copies to `PACTL`.
const MOTOR: u16 = 0x0080;
/// `PACTL` with the motor line low (motor on).
const MOTOR_ON: u8 = 0x34;
/// `PACTL` with the motor line high (motor off).
const MOTOR_OFF: u8 = 0x3C;

/// A machine whose OS ROM copies the RAM byte [`MOTOR`] to `PACTL` in a loop, so that
/// a test sets the motor line with `poke_ram`, and `tape` in the deck. The motor is off
/// after the first frame.
fn motor_machine(tape: Option<Tape>) -> Machine {
    let mut rom = vec![0xEA; 0x4000];
    let program = [
        0xA9, MOTOR_OFF, 0x85, 0x80, // LDA #$3C, STA $80
        0xA5, 0x80, 0x8D, 0x02, 0xD3, // loop: LDA $80, STA PACTL
        0x4C, 0x04, 0xC0, // JMP loop
    ];
    rom[..program.len()].copy_from_slice(&program);
    rom[0x3FF0] = 0x40; // RTI
    rom[0x3FFA..].copy_from_slice(&[0xF0, 0xFF, 0x00, 0xC0, 0xF0, 0xFF]);
    let mut machine = Machine::new(MachineConfig {
        os_rom: rom,
        basic_rom: None,
        cartridge: None,
        disk: None,
        fast_sio: false,
        fast_tape: false,
        tape,
        standard: VideoStandard::Ntsc,
        audio_sample_rate: 48_000,
    })
    .unwrap();
    machine.run_frame();
    machine
}

/// A tape with one `data` chunk (gap 100 ms, 600 baud) of 64 bytes.
fn test_tape() -> Tape {
    let mut file = b"FUJI".to_vec();
    file.extend([0; 4]);
    file.extend(b"data");
    file.extend(64_u16.to_le_bytes());
    file.extend(100_u16.to_le_bytes());
    file.extend((0..64).map(|i: u8| i.wrapping_mul(37)));
    Tape::from_cas(&file).unwrap()
}

/// The motor byte of frame `frame` of the turbo tests: off, then on in frames 20-139,
/// then off.
const fn motor_at(frame: u32) -> u8 {
    if frame >= 20 && frame < 140 {
        MOTOR_ON
    } else {
        MOTOR_OFF
    }
}

/// The window loop with a fake clock and a fake audio device.
struct Loop {
    /// The fake host time.
    clock: Instant,
    /// The start of the fake host time.
    start: Instant,
    /// The pacing.
    pacing: Pacing,
    /// The audio.
    audio: FakeAudio,
    /// The device that plays the audio.
    device: FakeDevice,
}

impl Loop {
    /// A loop at the current host time.
    fn new() -> Self {
        let start = Instant::now();
        Self {
            clock: start,
            start,
            pacing: Pacing::new(VideoStandard::Ntsc, start),
            audio: FakeAudio {
                ring: SampleRing::new(48_000),
                rate: 48_000,
            },
            device: device(48_000.0),
        }
    }

    /// Plays the device up to the fake time.
    fn play(&mut self) {
        let seconds = (self.clock - self.start).as_secs_f64();
        self.device.run_until(&mut self.audio.ring, seconds);
    }

    /// One frame of the window loop: sets the motor byte to `motor`, steps the frontend
    /// with `keys` (the frame takes 3 ms of host time), runs [`after_step`] and the
    /// wait, and plays the device up to the new time. Returns the tape motor state at
    /// the frame start and the result of [`after_step`].
    fn frame(
        &mut self,
        frontend: &mut Frontend,
        motor: u8,
        keys: &[HostKey],
    ) -> (bool, AfterFrame) {
        frontend.machine_mut().poke_ram(MOTOR, motor);
        let motor_on = frontend.machine().tape_motor_on();
        (motor_on, self.run(frontend, keys))
    }

    /// One frame of the window loop: steps the frontend with `keys` (the frame takes
    /// 3 ms of host time), runs [`after_step`] and the wait, and plays the device up to
    /// the new time. Returns the result of [`after_step`].
    fn run(&mut self, frontend: &mut Frontend, keys: &[HostKey]) -> AfterFrame {
        step(frontend, keys);
        self.clock += Duration::from_millis(3);
        self.play();
        let after = after_step(frontend, &mut self.pacing, &mut self.audio, self.clock);
        self.clock += after.wait;
        self.play();
        after
    }
}

/// The largest change of a paced frame by the audio level correction
/// ([`MAX_CORRECTION`]), and 1 µs for the rounding.
fn correction_limit() -> Duration {
    Duration::from_secs_f64(MAX_CORRECTION) + Duration::from_micros(1)
}

/// Verifies REQ-082: with a tape inserted, a frame that starts while the motor line is
/// low runs in turbo (no wait), and a frame that starts while it is high has the
/// real-time pacing of REQ-007 (criterion 1, fake clock).
#[test]
fn tape_turbo_follows_motor_line() {
    let mut frontend = Frontend::new(motor_machine(Some(test_tape())));
    let mut run = Loop::new();
    let period = Pacer::new(VideoStandard::Ntsc, run.start).period();
    let (mut turbo, mut paced) = (0, 0);
    let mut last_turbo = false;
    for frame in 0..200 {
        let before = run.clock;
        let (motor_on, after) = run.frame(&mut frontend, motor_at(frame), &[]);
        assert_eq!(frontend.turbo(), motor_on, "frame {frame}: turbo");
        if motor_on {
            turbo += 1;
            assert_eq!(
                after.wait,
                Duration::ZERO,
                "frame {frame}: no wait in turbo"
            );
        } else if frame > 0 && !last_turbo {
            // The first paced frame after turbo starts a new pacer from its end.
            paced += 1;
            assert!(
                (run.clock - before).abs_diff(period) <= correction_limit(),
                "frame {frame} takes one period: {:?}",
                run.clock - before
            );
        }
        last_turbo = motor_on;
    }
    assert_eq!(turbo, 120, "the frames that start with the motor on");
    assert!(paced > 70, "paced frames: {paced}");
}

/// Verifies REQ-082: without a tape, the motor line low has no effect on the pacing
/// (criterion 2, fake clock).
#[test]
fn motor_line_without_tape_keeps_pacing() {
    let mut frontend = Frontend::new(motor_machine(None));
    let mut run = Loop::new();
    let period = Pacer::new(VideoStandard::Ntsc, run.start).period();
    for frame in 0..60 {
        let before = run.clock;
        let (motor_on, after) = run.frame(&mut frontend, MOTOR_ON, &[]);
        assert!(!motor_on, "frame {frame}: no tape, so no tape motor");
        assert!(!frontend.turbo(), "frame {frame}: no turbo");
        assert!(after.present, "frame {frame} is shown");
        if frame > 0 {
            assert!(
                (run.clock - before).abs_diff(period) <= correction_limit(),
                "frame {frame} takes one period: {:?}",
                run.clock - before
            );
        }
    }
    assert_eq!(
        frontend.machine().peek(0xD302) & 0x3F,
        MOTOR_ON,
        "the motor line is low"
    );
}

/// Verifies REQ-082: in tape turbo, the window loop shows a frame at least every 100 ms
/// of host time (criterion 3, fake clock).
#[test]
fn tape_turbo_presents_frames() {
    let mut frontend = Frontend::new(motor_machine(Some(test_tape())));
    let mut run = Loop::new();
    let mut last_present = run.clock;
    let mut longest_gap = Duration::ZERO;
    let mut shown = 0;
    let mut turbo = 0;
    for _ in 0..400 {
        let (motor_on, after) = run.frame(&mut frontend, MOTOR_ON, &[]);
        if motor_on {
            turbo += 1;
        }
        if after.present {
            longest_gap = longest_gap.max(run.clock - last_present);
            last_present = run.clock;
            if motor_on {
                shown += 1;
            }
        }
    }
    assert_eq!(turbo, 399, "the frames after the first run in turbo");
    assert!(shown > 10, "frames shown in turbo: {shown}");
    assert!(
        longest_gap <= Duration::from_millis(100),
        "a frame at least every 100 ms: {longest_gap:?}"
    );
}

/// Verifies REQ-082: after the same frames and the same key input, the frame buffer and
/// the RAM are the same with tape turbo and without it (criterion 4).
#[test]
fn tape_turbo_keeps_machine_state() {
    let mut with_turbo = Frontend::new(motor_machine(Some(test_tape())));
    let mut paced = Frontend::new(motor_machine(Some(test_tape())));
    let mut turbo_run = Loop::new();
    let mut paced_run = Loop::new();
    let mut turbo_frames = 0;
    for frame in 0..160 {
        let keys: &[HostKey] = if (30..40).contains(&frame) {
            &[HostKey::A]
        } else {
            &[]
        };
        let motor = motor_at(frame);
        let (motor_on, _) = turbo_run.frame(&mut with_turbo, motor, keys);
        if motor_on {
            turbo_frames += 1;
        }
        // The same frame at real-time speed: this pacing never uses turbo.
        paced.machine_mut().poke_ram(MOTOR, motor);
        step(&mut paced, keys);
        paced_run.clock += Duration::from_millis(3);
        let after = paced_run.pacing.after_frame(false, paced_run.clock);
        paced_run.clock += after.wait;
    }
    assert_eq!(turbo_frames, 120, "frames in turbo");
    assert!(
        turbo_run.clock < paced_run.clock,
        "turbo is faster: {:?} and {:?}",
        turbo_run.clock - turbo_run.start,
        paced_run.clock - paced_run.start
    );
    assert_eq!(
        with_turbo.machine().frame(),
        paced.machine().frame(),
        "the frame buffer"
    );
    for addr in 0..=u16::MAX {
        assert_eq!(
            with_turbo.machine().peek_ram(addr),
            paced.machine().peek_ram(addr),
            "RAM at ${addr:04X}"
        );
    }
    assert_eq!(
        with_turbo.machine().tape_position(),
        paced.machine().tape_position(),
        "the tape position"
    );
    assert!(
        with_turbo.machine().tape_position() > Some(0),
        "the tape moved"
    );
}

/// Verifies REQ-082: in tape turbo, the frame loop plays no audio and counts no
/// underrun, and the audio plays again after turbo (criterion 5, fake device).
#[test]
fn tape_turbo_stops_audio() {
    let mut frontend = Frontend::new(motor_machine(Some(test_tape())));
    let mut run = Loop::new();
    for frame in 0..400 {
        let motor = if (100..250).contains(&frame) {
            MOTOR_ON
        } else {
            MOTOR_OFF
        };
        let (motor_on, _) = run.frame(&mut frontend, motor, &[]);
        let ring = &run.audio.ring;
        if motor_on {
            assert!(
                !frontend.audio().is_empty(),
                "frame {frame}: the core makes samples"
            );
            assert_eq!(ring.queued(), 0, "frame {frame}: no samples in turbo");
            assert!(!ring.playing(), "frame {frame}: no audio in turbo");
        }
        if frame == 99 || frame == 399 {
            assert!(
                ring.playing(),
                "frame {frame}: the audio plays at real-time speed"
            );
        }
        assert_eq!(ring.underruns(), 0, "frame {frame}: no underrun");
    }
}

/// The free OS ROM (fetched by `scripts/fetch-roms.sh`).
const OS_ROM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/roms/altirraos-xl.rom");
/// The free BASIC ROM.
const BASIC_ROM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/roms/altirra-basic.rom");

/// The boot test disk of REQ-636 criterion 1: 720 sectors of 128 bytes, sector 1 has the
/// boot header `00 01 00 07 00 07` and `LDA #$A5`, `STA $0600`, `JMP $070B`, the other
/// sectors hold `$00`.
fn boot_disk() -> DiskImage {
    let data_len: usize = 720 * 128;
    let mut atr = vec![0_u8; 16 + data_len];
    atr[..2].copy_from_slice(&[0x96, 0x02]);
    let paragraphs = u16::try_from(data_len / 16).unwrap();
    atr[2..4].copy_from_slice(&paragraphs.to_le_bytes());
    atr[4..6].copy_from_slice(&128_u16.to_le_bytes());
    let sector_1 = [
        0x00, 0x01, 0x00, 0x07, 0x00, 0x07, 0xA9, 0xA5, 0x8D, 0x00, 0x06, 0x4C, 0x0B, 0x07,
    ];
    atr[16..16 + sector_1.len()].copy_from_slice(&sector_1);
    DiskImage::from_atr(&atr).unwrap()
}

/// A machine with the free ROMs, `disk` in D1: and the SIOV shortcut off, so that the
/// OS loads the disk on the SIO bus (REQ-636).
fn disk_machine(disk: Option<DiskImage>) -> Machine {
    Machine::new(MachineConfig {
        os_rom: fs::read(OS_ROM).unwrap(),
        basic_rom: Some(fs::read(BASIC_ROM).unwrap()),
        cartridge: None,
        disk,
        fast_sio: false,
        fast_tape: false,
        tape: None,
        standard: VideoStandard::Ntsc,
        audio_sample_rate: 48_000,
    })
    .unwrap()
}

/// The disk turbo rule of REQ-095 criteria 1 and 2 for the frame that `machine` runs
/// next, from `Machine::disk_transfer`: D1: takes part in a transfer, or the frame
/// starts at most 30 frames after the end of the last transfer. Gives the rule and the
/// cycles from the end to the frame start (0 while D1: takes part).
fn disk_rule(machine: &Machine) -> (bool, u64) {
    let transfer = machine.disk_transfer();
    let since = if transfer.active {
        Some(0)
    } else {
        transfer.last_end.map(|end| machine.cycle_count() + 1 - end)
    };
    let window = 30 * u64::from(VideoStandard::Ntsc.cycles_per_frame());
    (
        since.is_some_and(|since| since <= window),
        since.unwrap_or(u64::MAX),
    )
}

/// Verifies REQ-095: with the boot test disk ([`boot_disk`]) and the SIOV shortcut off, a
/// frame that starts while D1: takes part in a transfer or within 30 frames after the
/// end of the last transfer runs in turbo (no wait) with the cause `DiskDrive`, and a
/// frame that starts later has the real-time pacing of REQ-007 (criteria 1 and 2, fake
/// clock).
#[test]
fn disk_turbo_follows_transfers() {
    let mut frontend = Frontend::new(disk_machine(Some(boot_disk())));
    let mut run = Loop::new();
    let period = Pacer::new(VideoStandard::Ntsc, run.start).period();
    let window = 30 * u64::from(VideoStandard::Ntsc.cycles_per_frame());
    let (mut active, mut after_end, mut paced) = (0, 0, 0);
    let mut last_turbo = false;
    for frame in 0..200 {
        let (rule, since) = disk_rule(frontend.machine());
        let before = run.clock;
        let after = run.run(&mut frontend, &[]);
        assert_eq!(frontend.turbo(), rule, "frame {frame}: turbo");
        if rule {
            if since == 0 {
                active += 1;
            } else {
                after_end += 1;
            }
            assert_eq!(
                frontend.turbo_cause(),
                Some(TurboCause::DiskDrive),
                "frame {frame}: the cause"
            );
            assert_eq!(after.wait, Duration::ZERO, "frame {frame}: no wait");
        } else {
            assert_eq!(frontend.turbo_cause(), None, "frame {frame}: no cause");
            assert!(
                since > window,
                "frame {frame}: more than 30 frames after the end"
            );
            if !last_turbo && frame > 0 {
                paced += 1;
                assert!(
                    (run.clock - before).abs_diff(period) <= correction_limit(),
                    "frame {frame} takes one period: {:?}",
                    run.clock - before
                );
            }
        }
        last_turbo = rule;
    }
    assert_eq!(frontend.machine().peek_ram(0x0600), 0xA5, "the disk boots");
    assert!(active > 0, "frames that start in a transfer: {active}");
    assert!(
        after_end >= 30,
        "frames after the end of a transfer: {after_end}"
    );
    assert!(paced > 100, "paced frames: {paced}");
}

/// Verifies REQ-095: with an empty drive D1: on the bus, the command frames of the OS
/// and the replies of the drive have no effect on the pacing (criterion 3, fake clock).
#[test]
fn empty_drive_keeps_pacing() {
    let mut machine = disk_machine(Some(boot_disk()));
    let _disk = machine.eject_disk();
    let mut frontend = Frontend::new(machine);
    let mut run = Loop::new();
    let period = Pacer::new(VideoStandard::Ntsc, run.start).period();
    let mut transfers = 0;
    for frame in 0..200 {
        if frontend.machine().disk_transfer().active {
            transfers += 1;
        }
        let before = run.clock;
        let after = run.run(&mut frontend, &[]);
        assert!(!frontend.turbo(), "frame {frame}: no turbo");
        assert_eq!(frontend.turbo_cause(), None, "frame {frame}: no cause");
        assert!(after.present, "frame {frame} is shown");
        if frame > 0 {
            assert!(
                (run.clock - before).abs_diff(period) <= correction_limit(),
                "frame {frame} takes one period: {:?}",
                run.clock - before
            );
        }
    }
    assert!(
        transfers > 0 || frontend.machine().disk_transfer().last_end.is_some(),
        "the empty drive takes part in transfers"
    );
}

/// Verifies REQ-095: in disk turbo, the window loop shows a frame at least every 100 ms
/// of host time, plays no audio and counts no underrun, and the audio plays again after
/// turbo (criterion 4, fake clock and device).
#[test]
fn disk_turbo_presents_frames() {
    let mut frontend = Frontend::new(disk_machine(Some(boot_disk())));
    let mut run = Loop::new();
    let mut last_present = run.clock;
    let mut longest_gap = Duration::ZERO;
    let (mut turbo, mut shown) = (0, 0);
    for frame in 0..200 {
        let after = run.run(&mut frontend, &[]);
        let ring = &run.audio.ring;
        if frontend.turbo() {
            turbo += 1;
            assert!(
                !frontend.audio().is_empty(),
                "frame {frame}: the core makes samples"
            );
            assert_eq!(ring.queued(), 0, "frame {frame}: no samples in turbo");
            assert!(!ring.playing(), "frame {frame}: no audio in turbo");
            if after.present {
                shown += 1;
            }
        }
        if after.present {
            longest_gap = longest_gap.max(run.clock - last_present);
            last_present = run.clock;
        }
        assert_eq!(ring.underruns(), 0, "frame {frame}: no underrun");
    }
    assert!(turbo > 30, "frames in turbo: {turbo}");
    assert!(shown > 1, "frames shown in turbo: {shown}");
    assert!(
        longest_gap <= Duration::from_millis(100),
        "a frame at least every 100 ms: {longest_gap:?}"
    );
    assert!(!frontend.turbo(), "real time after the load");
    assert!(run.audio.ring.playing(), "the audio plays after turbo");
}

/// Verifies REQ-095: after the same frames and the same key input, the frame buffer and
/// the RAM are the same with disk turbo and without it (criterion 5).
#[test]
fn disk_turbo_keeps_machine_state() {
    let mut with_turbo = Frontend::new(disk_machine(Some(boot_disk())));
    let mut paced = Frontend::new(disk_machine(Some(boot_disk())));
    let mut turbo_run = Loop::new();
    let mut paced_run = Loop::new();
    let mut turbo_frames = 0;
    for frame in 0..150 {
        let keys: &[HostKey] = if (20..30).contains(&frame) {
            &[HostKey::A]
        } else {
            &[]
        };
        let _after = turbo_run.run(&mut with_turbo, keys);
        if with_turbo.turbo() {
            turbo_frames += 1;
        }
        // The same frame at real-time speed: this pacing never uses turbo.
        step(&mut paced, keys);
        paced_run.clock += Duration::from_millis(3);
        let after = paced_run.pacing.after_frame(false, paced_run.clock);
        paced_run.clock += after.wait;
    }
    assert!(turbo_frames > 30, "frames in turbo: {turbo_frames}");
    assert!(
        turbo_run.clock < paced_run.clock,
        "turbo is faster: {:?} and {:?}",
        turbo_run.clock - turbo_run.start,
        paced_run.clock - paced_run.start
    );
    assert_eq!(
        with_turbo.machine().frame(),
        paced.machine().frame(),
        "the frame buffer"
    );
    for addr in 0..=u16::MAX {
        assert_eq!(
            with_turbo.machine().peek_ram(addr),
            paced.machine().peek_ram(addr),
            "RAM at ${addr:04X}"
        );
    }
    assert_eq!(
        with_turbo.machine().peek_ram(0x0600),
        0xA5,
        "the disk booted"
    );
}
