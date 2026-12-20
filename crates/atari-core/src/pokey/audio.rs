//! The host audio output: the mix, the resampler and the two high-pass stages (REQ-538 to
//! REQ-541).
//!
//! Design: `docs/design/pokey.md`, "Audio output". The HRM does not cover host audio. The
//! machine clock rates come from HRM 3.3, the output stages from HRM E.2 to E.5.

use crate::state::impl_state;

/// The DAC weights of the volume bits 0-3 (HRM E.2, REQ-541).
const DAC_WEIGHTS: [f64; 4] = [0.12, 0.26, 0.56, 1.12];
/// The normalizing divisor of the DAC sum: the sum of the weights of four channels.
const DAC_DIVISOR: f64 = 8.24;
/// The mix level that gives the output 1.0 (REQ-539).
const FULL_MIX: f64 = 60.0;
/// The output level of the console speaker when its line is high (REQ-539).
const SPEAKER_LEVEL: f64 = 0.25;
/// The time constant of the first high-pass stage in seconds (HRM E.3, REQ-540).
const TAU_STAGE1: f64 = 0.0026;
/// The time constant of the second high-pass stage in seconds (HRM E.5, REQ-540).
const TAU_STAGE2: f64 = 0.0247;

/// The normalized nonlinear DAC sum of the four channels (REQ-541). `volumes[n]` is the
/// `AUDCx` volume of channel n if its digital output is 1, else 0.
pub(super) fn dac_sum(volumes: [u8; 4]) -> f64 {
    let mut sum = 0.0;
    for volume in volumes {
        for (bit, weight) in DAC_WEIGHTS.iter().enumerate() {
            if volume & (1 << bit) != 0 {
                sum += weight;
            }
        }
    }
    sum / DAC_DIVISOR
}

/// The largest argument that the series of `one_minus_exp_neg` evaluates directly
/// (`2^-5`). The omitted series term below it is near `2.5e-22`, far under an ulp of the
/// result, and each halving is exact.
const SERIES_LIMIT: f64 = 0.031_25;

/// The argument clamped into the range of the series: above it, `exp(-x)` is below half
/// an ulp of 1 (`exp(-40)` is near `4e-18`) and every result is 1 within the rounding of
/// the evaluation. An infinite argument (a zero sample rate makes a filter coefficient
/// divide by zero) clamps to the same value, so the reduction never sees infinity.
const SATURATED: f64 = 40.0;

/// The halvings that bring every argument up to `SATURATED` below `SERIES_LIMIT`:
/// `SATURATED / 2^12` is near 0.0098. The reduction therefore runs a bounded number of
/// steps and cannot loop.
const MAX_HALVINGS: u32 = 12;

/// `1 - exp(-x)` for `x >= 0`, with one fixed sequence of operations on every host
/// (REQ-014). The host math library can round `exp` differently, so the core clamps the
/// argument, reduces it by halving until the series is exact enough, evaluates the series
/// with Horner, and doubles back with `f(2r) = f(r) * (2 - f(r))`, which follows from
/// `exp(-2r) = exp(-r) ^ 2`.
fn one_minus_exp_neg(x: f64) -> f64 {
    debug_assert!(x >= 0.0, "the arguments of the core are never negative");
    // The clamp maps infinity and every argument above the saturation point to
    // `SATURATED`, whose result is 1 within an ulp: `exp(-x)` is then below half an ulp
    // of 1. The reduction below cannot shrink infinity, so it never sees it.
    let mut r = x.min(SATURATED);
    let mut halvings = 0;
    for _ in 0..MAX_HALVINGS {
        if r <= SERIES_LIMIT {
            break;
        }
        r /= 2.0;
        halvings += 1;
    }
    debug_assert!(
        r <= SERIES_LIMIT,
        "{MAX_HALVINGS} halvings of at most {SATURATED} reach the series limit"
    );
    // The series `1 - exp(-r) = r * (1 - r/2 + r^2/6 - ... + r^8/9!)`, by Horner with
    // `mul_add`, one rounding per step as in the rest of this module: each step adds the
    // next term `-r/n` of the alternating sum, with n descending from 9 to 2.
    let mut g = 1.0;
    for n in (2..=9).rev() {
        g = (-r / f64::from(n)).mul_add(g, 1.0);
    }
    let mut f = r * g;
    for _ in 0..halvings {
        f *= 2.0 - f;
    }
    f
}

/// The saturation curve of HRM E.2 for the normalized DAC sum `x` (REQ-541).
pub(super) fn curve(x: f64) -> f64 {
    /// The gain of the linear part.
    const GAIN: f64 = 2.171;
    /// The end of the linear part.
    const KNEE: f64 = 0.14;
    /// The compression rate above the knee.
    const RATE: f64 = 2.85;
    if x <= KNEE {
        GAIN * x
    } else {
        GAIN * (KNEE + one_minus_exp_neg(RATE * (x - KNEE)) / RATE)
    }
}

/// The audio output state.
#[derive(Debug, Clone)]
pub(super) struct Audio {
    /// The machine clock rate in Hz.
    clock_hz: u64,
    /// The host sample rate in Hz.
    sample_rate: u64,
    /// The REQ-541 option.
    nonlinear: bool,
    /// The resampler phase, in units of 1 / (`clock_hz` x `sample_rate`) s.
    phase: u64,
    /// The sum of the POKEY levels of the current sample.
    acc_pokey: f64,
    /// The sum of the speaker levels of the current sample.
    acc_spk: f64,
    /// The capacitor state of the first high-pass stage.
    hp1: f64,
    /// The capacitor state of the second high-pass stage.
    hp2: f64,
    /// The filter coefficient of the first stage.
    a1: f64,
    /// The filter coefficient of the second stage.
    a2: f64,
    /// The samples that are not drained yet.
    samples: Vec<f32>,
    /// A cache: the `volumes` of the last cycle as little-endian bytes, or `NO_LEVEL`.
    level_key: u32,
    /// A cache: the mix level `x` of `level_key`.
    level: f64,
}

impl_state!(Audio {
    clock_hz,
    sample_rate,
    nonlinear,
    phase,
    acc_pokey,
    acc_spk,
    hp1,
    hp2,
    a1,
    a2,
    samples,
    level_key,
    level,
});

/// The `level_key` that no `volumes` can give (each volume is 0-15).
const NO_LEVEL: u32 = u32::MAX;

impl Audio {
    /// The power-on state for the machine clock `clock_hz` and the host rate `sample_rate`.
    pub(super) fn new(clock_hz: u32, sample_rate: u32) -> Self {
        let rate = f64::from(sample_rate);
        Self {
            clock_hz: u64::from(clock_hz),
            sample_rate: u64::from(sample_rate),
            nonlinear: false,
            phase: 0,
            acc_pokey: 0.0,
            acc_spk: 0.0,
            hp1: 0.0,
            hp2: 0.0,
            a1: one_minus_exp_neg(1.0 / (TAU_STAGE1 * rate)),
            a2: one_minus_exp_neg(1.0 / (TAU_STAGE2 * rate)),
            samples: Vec::new(),
            level_key: NO_LEVEL,
            level: 0.0,
        }
    }

    /// Selects the nonlinear DAC model (REQ-541).
    pub(super) const fn set_nonlinear(&mut self, on: bool) {
        self.nonlinear = on;
        self.level_key = NO_LEVEL;
    }

    /// The mix level of `volumes` (REQ-539, REQ-541).
    fn mix(&self, volumes: [u8; 4]) -> f64 {
        if self.nonlinear {
            curve(dac_sum(volumes))
        } else {
            let level: u8 = volumes.iter().sum();
            f64::from(level) / FULL_MIX
        }
    }

    /// Adds one machine cycle. `volumes[n]` is the `AUDCx` volume of channel n if its
    /// digital output is 1, else 0. `speaker` is the console speaker line level.
    pub(super) fn cycle(&mut self, volumes: [u8; 4], speaker: bool) {
        // The volumes change seldom, so the level of the last cycle is kept. The value is the
        // same as a new computation.
        let key = u32::from_le_bytes(volumes);
        if key != self.level_key {
            self.level_key = key;
            self.level = self.mix(volumes);
        }
        let x = self.level;
        let s = if speaker { SPEAKER_LEVEL } else { 0.0 };
        self.phase += self.sample_rate;
        if self.phase < self.clock_hz {
            self.acc_pokey += x;
            self.acc_spk += s;
            return;
        }
        // The sample ends in this cycle: the fraction `next` of the cycle goes into the
        // next sample.
        self.phase -= self.clock_hz;
        let next = to_f64(self.phase) / to_f64(self.sample_rate);
        let this = 1.0 - next;
        let scale = to_f64(self.sample_rate) / to_f64(self.clock_hz);
        let xp = x.mul_add(this, self.acc_pokey) * scale;
        let xs = s.mul_add(this, self.acc_spk) * scale;
        self.acc_pokey = x * next;
        self.acc_spk = s * next;
        // Stage 1 (HRM E.3), then the speaker (HRM E.4), then stage 2 (HRM E.5).
        let h1 = xp - self.hp1;
        self.hp1 = (xp - self.hp1).mul_add(self.a1, self.hp1);
        let u = h1 + xs;
        let out = u - self.hp2;
        self.hp2 = (u - self.hp2).mul_add(self.a2, self.hp2);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the host format is f32; the value is clamped to -1.0..=1.0"
        )]
        self.samples.push(out.clamp(-1.0, 1.0) as f32);
    }

    /// Moves all samples to the end of `out`.
    pub(super) fn drain(&mut self, out: &mut Vec<f32>) {
        out.append(&mut self.samples);
    }

    /// `true` if a loaded state agrees with `config`, the state before the load (REQ-061):
    /// the rates and the filter coefficients come from the configuration, the phase is
    /// below the clock rate, and the level cache has volumes of 0-15.
    pub(super) fn loaded_is_valid(&self, config: &Self) -> bool {
        self.clock_hz == config.clock_hz
            && self.sample_rate == config.sample_rate
            && self.a1.to_bits() == config.a1.to_bits()
            && self.a2.to_bits() == config.a2.to_bits()
            && self.phase < self.clock_hz
            && (self.level_key == NO_LEVEL
                || self
                    .level_key
                    .to_le_bytes()
                    .iter()
                    .all(|&volume| volume <= 0x0F))
    }
}

/// A cycle count or rate as `f64`. The values are below 2^53, so the conversion is exact.
#[expect(
    clippy::cast_precision_loss,
    reason = "the phase and the rates are below 2^32, far below 2^53"
)]
const fn to_f64(value: u64) -> f64 {
    value as f64
}

impl PartialEq for Audio {
    /// The floating-point state compares bit for bit, so that two instances with the same
    /// history are equal (REQ-501). The level cache is not state, so it does not compare.
    fn eq(&self, other: &Self) -> bool {
        self.clock_hz == other.clock_hz
            && self.sample_rate == other.sample_rate
            && self.nonlinear == other.nonlinear
            && self.phase == other.phase
            && self.acc_pokey.to_bits() == other.acc_pokey.to_bits()
            && self.acc_spk.to_bits() == other.acc_spk.to_bits()
            && self.hp1.to_bits() == other.hp1.to_bits()
            && self.hp2.to_bits() == other.hp2.to_bits()
            && self.a1.to_bits() == other.a1.to_bits()
            && self.a2.to_bits() == other.a2.to_bits()
            && self.samples.len() == other.samples.len()
            && self
                .samples
                .iter()
                .zip(&other.samples)
                .all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

impl Eq for Audio {}

#[cfg(test)]
mod tests {
    use super::{Audio, NO_LEVEL, one_minus_exp_neg};

    /// `loaded_is_valid` of a new output after `change`, against a new output as the state
    /// before the load.
    fn valid_after(change: impl FnOnce(&mut Audio)) -> bool {
        let config = Audio::new(1_789_773, 48_000);
        let mut audio = config.clone();
        change(&mut audio);
        audio.loaded_is_valid(&config)
    }

    /// Verifies REQ-061: the rates and the filter coefficients of a loaded output must be
    /// those of the configuration.
    #[test]
    fn audio_load_check_configuration() {
        assert!(valid_after(|_| {}), "new output");
        assert!(!valid_after(|a| a.clock_hz += 1), "clock rate");
        assert!(!valid_after(|a| a.sample_rate += 1), "sample rate");
        assert!(!valid_after(|a| a.a1 *= 2.0), "a1");
        assert!(!valid_after(|a| a.a2 *= 2.0), "a2");
    }

    /// Verifies REQ-061: the phase must be below the clock rate.
    #[test]
    fn audio_load_check_phase() {
        assert!(
            valid_after(|a| a.phase = a.clock_hz - 1),
            "below the clock rate"
        );
        assert!(!valid_after(|a| a.phase = a.clock_hz), "at the clock rate");
    }

    /// The reference values of `one_minus_exp_neg_accuracy_and_saturation`: pairs of an
    /// argument and the correctly rounded `f64` of `1 - exp(-x)` for it. Python
    /// `decimal` computed each reference with 60 to 380 decimal digits, enough to
    /// survive the cancellation of `1 - exp(-x)` for tiny arguments.
    const ACCURACY_REFERENCE: [(f64, f64); 26] = [
        (0.0, 0.0),                                                 // zero
        (5e-324, 5e-324),                                           // the smallest subnormal
        (1e-300, 1e-300),                                           // a tiny argument
        (1e-08, 9.999_999_950_000_001e-09),                         // a tiny argument
        (0.031_25, 0.030_766_765_523_655_92),                       // the series limit: no halving
        (0.031_249_999_999_999_997, 0.030_766_765_523_655_915),     // one bit below the limit
        (0.031_250_000_000_000_01, 0.030_766_765_523_655_926),      // one bit above: one halving
        (0.062_5, 0.060_586_937_186_524_21),                        // twice the limit
        (0.008_721_437_292_865_864, 0.008_683_515_881_785_316), // the first coefficient at 44100 Hz
        (0.008_012_820_512_820_514, 0.007_980_803_439_294_31),  // the first coefficient at 48000 Hz
        (0.000_918_046_030_827_985_7, 0.000_917_624_755_497_203_3), // the second coefficient at 44100 Hz
        (0.000_843_454_790_823_211_9, 0.000_843_099_182_817_916_1), // the second coefficient at 48000 Hz
        (2.451, 0.913_792_663_954_714_3),                           // the largest curve argument
        (0.5, 0.393_469_340_287_366_6),                             // mid range
        (10.0, 0.999_954_600_070_237_5),                            // a reduced argument
        (20.0, 0.999_999_997_938_846_4),                            // a reduced argument
        (30.0, 0.999_999_999_999_906_4),                            // a reduced argument
        (39.0, 1.0),                                                // close to the clamp
        (39.999, 1.0),                                              // close to the clamp
        (40.0, 1.0),                                                // the clamp point
        (40.000_1, 1.0),                                            // clamped to the clamp point
        (41.0, 1.0),                                                // clamped: saturation range
        (100.0, 1.0),                                               // clamped
        (1_000_000.0, 1.0),                                         // clamped
        (1e300, 1.0),                                               // clamped
        (f64::INFINITY, 1.0), // clamped: rate 0 divides by zero
    ];
    /// The relative error budget against [`ACCURACY_REFERENCE`]. The worst measured
    /// error of `one_minus_exp_neg` is 3.7e-16 over 4555 arguments: the table, a dense
    /// grid in [1e-100, 1e7], neighbours of the series limit and of the clamp, and
    /// reproducible random draws in [0, 40]. The algorithm rounds in a fixed sequence,
    /// so this bound holds on every host.
    const ACCURACY_BUDGET: f64 = 1e-15;

    /// Verifies REQ-014: `one_minus_exp_neg` stays within [`ACCURACY_BUDGET`] of the
    /// correctly rounded value over [`ACCURACY_REFERENCE`], which covers the maximum of
    /// the series, reduced arguments, tiny arguments and the saturation range. Every
    /// argument from the clamp point up, infinity included, gives exactly 1.0, and a
    /// zero sample rate makes the filter coefficients this value.
    #[test]
    fn one_minus_exp_neg_accuracy_and_saturation() {
        for (x, want) in ACCURACY_REFERENCE {
            let got = one_minus_exp_neg(x);
            if want == 0.0 {
                assert_eq!(got, 0.0, "x = {x:e}");
            } else {
                let rel = (got - want).abs() / want;
                assert!(
                    rel <= ACCURACY_BUDGET,
                    "x = {x:e}: got {got:e}, want {want:e}, relative error {rel:e}"
                );
            }
        }
        // The clamp maps every argument from the clamp point up, infinity included, to
        // the same result.
        for &x in &[40.0, 41.0, 100.0, 1.0e6, 1.0e300, f64::INFINITY] {
            assert_eq!(one_minus_exp_neg(x), 1.0, "x = {x:e}");
        }
        // A zero sample rate divides by zero in the coefficients: they saturate.
        let audio = Audio::new(1_789_773, 0);
        assert_eq!(audio.a1.to_bits(), 1.0_f64.to_bits(), "a1 at rate 0");
        assert_eq!(audio.a2.to_bits(), 1.0_f64.to_bits(), "a2 at rate 0");
    }

    /// Verifies REQ-061: the level cache is empty or has four volumes of 0-15.
    #[test]
    fn audio_load_check_level_key() {
        assert!(valid_after(|a| a.level_key = NO_LEVEL), "empty");
        assert!(valid_after(|a| a.level_key = 0x0F0F_0F0F), "volumes 15");
        assert!(
            !valid_after(|a| a.level_key = 0x0F0F_0F10),
            "first volume 16"
        );
        assert!(
            !valid_after(|a| a.level_key = 0x100F_0F0F),
            "last volume 16"
        );
    }
}
