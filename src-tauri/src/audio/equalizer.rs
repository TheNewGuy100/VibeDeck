//! The equalizer and the gain applied to what goes to the speakers. The interface sets them at any time; each
//! output stream keeps its own [`Equalizer`] (the filters have memory) and picks the changes up on its next
//! callback. With the equalizer off (or flat) and the gain at 0 dB the samples pass through untouched.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// Center of each band, in Hz (one octave apart).
pub const BAND_FREQUENCIES: [f32; 10] =
    [31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const BANDS: usize = BAND_FREQUENCIES.len();
/// Limit of each band and of the gain, in dB, up or down.
pub const LIMIT_DB: f32 = 12.0;
/// Width of each band: about one octave.
const Q: f32 = 1.41;
/// Above this level a boosted signal is bent towards 1.0 instead of being cut flat.
const KNEE: f32 = 0.9;

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqualizerRequest {
    pub enabled: bool,
    /// One value per band, in dB. Missing bands are flat.
    pub gains_db: Vec<f32>,
    /// Gain applied before the bands, in dB. It works with the equalizer off too.
    pub gain_db: f32,
}

/// What the interface asked for. Read by the audio callbacks without locks.
pub struct EqualizerSettings {
    enabled: AtomicBool,
    bands: [AtomicU32; BANDS],
    gain: AtomicU32,
    version: AtomicU64,
}

fn clamp_db(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-LIMIT_DB, LIMIT_DB)
    } else {
        0.0
    }
}

impl EqualizerSettings {
    pub const fn new() -> Self {
        const FLAT: AtomicU32 = AtomicU32::new(0);
        Self { enabled: AtomicBool::new(false), bands: [FLAT; BANDS], gain: AtomicU32::new(0), version: AtomicU64::new(1) }
    }

    pub fn set(&self, request: &EqualizerRequest) {
        for (index, band) in self.bands.iter().enumerate() {
            let value = clamp_db(request.gains_db.get(index).copied().unwrap_or(0.0));
            band.store(value.to_bits(), Ordering::Release);
        }
        self.gain.store(clamp_db(request.gain_db).to_bits(), Ordering::Release);
        self.enabled.store(request.enabled, Ordering::Release);
        self.version.fetch_add(1, Ordering::AcqRel);
    }
}

pub static SETTINGS: EqualizerSettings = EqualizerSettings::new();

/// A peaking filter (RBJ cookbook), normalized by a0.
#[derive(Clone, Copy)]
struct Coefficients {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Coefficients {
    fn peaking(sample_rate: f32, frequency: f32, gain_db: f32) -> Self {
        let amplitude = 10.0_f32.powf(gain_db / 40.0);
        let omega = std::f32::consts::TAU * frequency / sample_rate;
        let alpha = omega.sin() / (2.0 * Q);
        let a0 = 1.0 + alpha / amplitude;
        Self {
            b0: (1.0 + alpha * amplitude) / a0,
            b1: -2.0 * omega.cos() / a0,
            b2: (1.0 - alpha * amplitude) / a0,
            a1: -2.0 * omega.cos() / a0,
            a2: (1.0 - alpha / amplitude) / a0,
        }
    }
}

/// One band at work. `memory` holds two values per channel (transposed direct form II).
struct Band {
    index: usize,
    coefficients: Coefficients,
    memory: Vec<[f32; 2]>,
}

pub struct Equalizer {
    sample_rate: f32,
    channels: usize,
    version: u64,
    gain: f32,
    /// Only the bands that change something: a flat band costs nothing.
    bands: Vec<Band>,
}

impl Equalizer {
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        Self { sample_rate, channels: channels.max(1), version: 0, gain: 1.0, bands: Vec::new() }
    }

    /// Takes in what changed since the last call. Call once per audio callback.
    pub fn sync(&mut self, settings: &EqualizerSettings) {
        let version = settings.version.load(Ordering::Acquire);
        if version == self.version {
            return;
        }
        self.version = version;
        self.gain = 10.0_f32.powf(f32::from_bits(settings.gain.load(Ordering::Acquire)) / 20.0);
        let enabled = settings.enabled.load(Ordering::Acquire);
        let mut previous = std::mem::take(&mut self.bands);
        for (index, &frequency) in BAND_FREQUENCIES.iter().enumerate() {
            let gain_db = f32::from_bits(settings.bands[index].load(Ordering::Acquire));
            // A band at or above half the sample rate does not exist in this output.
            if !enabled || gain_db.abs() < 0.05 || frequency >= self.sample_rate * 0.49 {
                continue;
            }
            // A band that was already on keeps its memory, so moving it does not click.
            let memory = previous
                .iter()
                .position(|band| band.index == index)
                .map(|at| previous.swap_remove(at).memory)
                .unwrap_or_else(|| vec![[0.0; 2]; self.channels]);
            self.bands.push(Band { index, coefficients: Coefficients::peaking(self.sample_rate, frequency, gain_db), memory });
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.bands.is_empty() && (self.gain - 1.0).abs() < 1e-6
    }

    pub fn process(&mut self, sample: f32, channel: usize) -> f32 {
        if self.is_neutral() {
            return sample;
        }
        let mut value = sample * self.gain;
        for band in &mut self.bands {
            let c = band.coefficients;
            let memory = &mut band.memory[channel % self.channels];
            let output = c.b0 * value + memory[0];
            memory[0] = c.b1 * value - c.a1 * output + memory[1];
            memory[1] = c.b2 * value - c.a2 * output;
            value = output;
        }
        soften(value)
    }
}

fn soften(value: f32) -> f32 {
    let magnitude = value.abs();
    if magnitude <= KNEE {
        return value;
    }
    let room = 1.0 - KNEE;
    (KNEE + room * ((magnitude - KNEE) / room).tanh()).copysign(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn settings(enabled: bool, band: Option<(usize, f32)>, gain_db: f32) -> EqualizerSettings {
        let settings = EqualizerSettings::new();
        let mut gains_db = vec![0.0; BANDS];
        if let Some((index, value)) = band {
            gains_db[index] = value;
        }
        settings.set(&EqualizerRequest { enabled, gains_db, gain_db });
        settings
    }

    /// How much a quiet tone grows through the equalizer, in dB (after the filters settle).
    fn response_db(settings: &EqualizerSettings, frequency: f32) -> f32 {
        let mut equalizer = Equalizer::new(RATE, 2);
        equalizer.sync(settings);
        let (mut input, mut output) = (0.0_f64, 0.0_f64);
        for frame in 0..48_000 {
            let tone = 0.1 * (std::f32::consts::TAU * frequency * frame as f32 / RATE).sin();
            let left = equalizer.process(tone, 0);
            equalizer.process(0.0, 1);
            if frame > 24_000 {
                input += f64::from(tone * tone);
                output += f64::from(left * left);
            }
        }
        (10.0 * (output / input).log10()) as f32
    }

    #[test]
    fn off_and_flat_leave_the_samples_untouched() {
        for settings in [settings(false, Some((5, 12.0)), 0.0), settings(true, None, 0.0)] {
            let mut equalizer = Equalizer::new(RATE, 2);
            equalizer.sync(&settings);
            assert!(equalizer.is_neutral());
            assert_eq!(equalizer.process(0.987_654, 0), 0.987_654);
        }
    }

    #[test]
    fn a_band_changes_its_own_frequency_and_leaves_far_ones() {
        let boosted = settings(true, Some((5, 9.0)), 0.0);
        assert!((response_db(&boosted, 1000.0) - 9.0).abs() < 0.3);
        assert!(response_db(&boosted, 60.0).abs() < 0.5);
        assert!(response_db(&boosted, 12_000.0).abs() < 0.5);
        let cut = settings(true, Some((1, -9.0)), 0.0);
        assert!((response_db(&cut, 62.5) + 9.0).abs() < 0.3);
    }

    #[test]
    fn the_gain_works_with_the_equalizer_off() {
        assert!((response_db(&settings(false, None, -6.0), 440.0) + 6.0).abs() < 0.1);
        assert!((response_db(&settings(false, None, 6.0), 440.0) - 6.0).abs() < 0.1);
    }

    #[test]
    fn a_boost_never_passes_full_scale() {
        let mut equalizer = Equalizer::new(RATE, 1);
        equalizer.sync(&settings(true, Some((5, 12.0)), 12.0));
        for frame in 0..4_800 {
            let tone = (std::f32::consts::TAU * 1000.0 * frame as f32 / RATE).sin();
            assert!(equalizer.process(tone, 0).abs() <= 1.0);
        }
    }

    #[test]
    fn values_are_limited_and_changes_are_picked_up() {
        let settings = settings(true, Some((5, 99.0)), f32::NAN);
        assert!((response_db(&settings, 1000.0) - LIMIT_DB).abs() < 0.5);
        let mut equalizer = Equalizer::new(RATE, 2);
        equalizer.sync(&settings);
        settings.set(&EqualizerRequest { enabled: false, gains_db: vec![], gain_db: 0.0 });
        equalizer.sync(&settings);
        assert!(equalizer.is_neutral());
    }
}
