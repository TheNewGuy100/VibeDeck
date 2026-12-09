//! Loudness normalization of what goes to the speakers.
//!
//! YouTube tells how loud each track is (`loudnessDb`, relative to its reference: 0 is the reference, a track that is
//! 16 dB quieter says -16). The gain that brings a track to the reference is `TARGET_DB - loudnessDb`. It is one number
//! per track, known before the track starts, and it never changes while the track plays; only the step from the
//! previous track's gain to this one's is smoothed, so a change of track does not click.
//!
//! A boosted track can pass full scale, so a limiter closes the chain: instant attack, slow release, only active
//! while a gain is applied. The limiter links nothing between channels (each keeps its own reduction).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// The level every track is brought to. 0 is YouTube's own reference (about -14 LUFS).
pub const TARGET_DB: f32 = 0.0;
/// The most a quiet track is raised. The experiment lets the quietest tracks reach the target; lower this to be careful.
pub const MAX_BOOST_DB: f32 = 20.0;
/// The most a loud track is lowered.
pub const MAX_CUT_DB: f32 = 12.0;
/// What the limiter keeps the output under (about -0.2 dBFS).
const CEILING: f32 = 0.977;
/// Time the gain takes to settle on a new track's value.
const GAIN_SECONDS: f32 = 0.15;
/// Time the limiter takes to let go after a peak.
const RELEASE_SECONDS: f32 = 0.12;

/// On by default. The page can turn it off (to compare), and a track played with it off gets no gain.
static ENABLED: AtomicBool = AtomicBool::new(true);
/// The linear gain of the track that plays now; the output follows it smoothly.
static TARGET_GAIN: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());
/// A loudness reported for the track about to start (`NONE` when there is none). Taken by the next activation.
static PENDING_DB: AtomicU32 = AtomicU32::new(NONE);
/// A NaN pattern: no loudness known.
const NONE: u32 = 0x7fc0_0000;

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

/// Remembers the loudness of the track about to start, for the activation that follows.
pub fn set_pending(loudness_db: Option<f32>) {
    let bits = match loudness_db {
        Some(db) if db.is_finite() => db.to_bits(),
        _ => NONE,
    };
    PENDING_DB.store(bits, Ordering::Release);
}

/// The gain in dB for a track of `loudness_db`; none known, or normalization off, is 0.
pub fn gain_db_for(loudness_db: Option<f32>, enabled: bool) -> f32 {
    match loudness_db {
        Some(db) if enabled && db.is_finite() => (TARGET_DB - db).clamp(-MAX_CUT_DB, MAX_BOOST_DB),
        _ => 0.0,
    }
}

/// A new track starts: takes the pending loudness (whatever it was, it is spent) and sets the gain the output heads for.
/// Returns the gain applied, in dB.
pub fn start_track() -> f32 {
    let bits = PENDING_DB.swap(NONE, Ordering::AcqRel);
    let loudness = if bits == NONE { None } else { Some(f32::from_bits(bits)) };
    let gain_db = gain_db_for(loudness, enabled());
    TARGET_GAIN.store(10.0_f32.powf(gain_db / 20.0).to_bits(), Ordering::Release);
    gain_db
}

/// One output stream's share: the smoothed gain and the limiter's memory.
pub struct Normalizer {
    gain: f32,
    gain_step: f32,
    reduction: Vec<f32>,
    release_step: f32,
    channels: usize,
}

impl Normalizer {
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let rate = sample_rate.max(1.0);
        Self {
            gain: 1.0,
            gain_step: 1.0 - (-1.0 / (GAIN_SECONDS * rate)).exp(),
            reduction: vec![1.0; channels.max(1)],
            release_step: 1.0 - (-1.0 / (RELEASE_SECONDS * rate)).exp(),
            channels: channels.max(1),
        }
    }

    /// The gain, before the equalizer. Call it for every sample, channels in order (the gain moves once per frame).
    pub fn apply(&mut self, sample: f32, channel: usize) -> f32 {
        if channel % self.channels == 0 {
            let target = f32::from_bits(TARGET_GAIN.load(Ordering::Acquire));
            self.gain += (target - self.gain) * self.gain_step;
        }
        sample * self.gain
    }

    /// The limiter, after the equalizer. Nothing happens while no gain is applied.
    pub fn limit(&mut self, sample: f32, channel: usize) -> f32 {
        let reduction = &mut self.reduction[channel % self.channels];
        if (self.gain - 1.0).abs() < 1e-4 {
            *reduction = 1.0;
            return sample;
        }
        let magnitude = sample.abs();
        let needed = if magnitude > CEILING { CEILING / magnitude } else { 1.0 };
        *reduction = if needed < *reduction { needed } else { *reduction + (1.0 - *reduction) * self.release_step };
        sample * *reduction
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const RATE: f32 = 48_000.0;
    /// The settings are process-wide: the tests that change them take turns.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    fn turn() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn the_gain_brings_a_track_to_the_target_within_the_limits() {
        assert_eq!(gain_db_for(Some(-16.22), true), 16.22);
        assert!((gain_db_for(Some(2.3), true) + 2.3).abs() < 1e-6);
        assert_eq!(gain_db_for(Some(0.0), true), 0.0);
        assert_eq!(gain_db_for(Some(-60.0), true), MAX_BOOST_DB);
        assert_eq!(gain_db_for(Some(40.0), true), -MAX_CUT_DB);
        assert_eq!(gain_db_for(None, true), 0.0, "an unknown loudness is left alone");
        assert_eq!(gain_db_for(Some(-16.22), false), 0.0, "off means no gain");
        assert_eq!(gain_db_for(Some(f32::NAN), true), 0.0);
    }

    #[test]
    fn a_new_track_spends_the_pending_loudness_once() {
        let _turn = turn();
        set_enabled(true);
        set_pending(Some(-10.0));
        assert_eq!(start_track(), 10.0);
        assert_eq!(start_track(), 0.0, "the next track without a loudness gets no gain");
        set_pending(Some(-10.0));
        set_enabled(false);
        assert_eq!(start_track(), 0.0);
        set_enabled(true);
    }

    #[test]
    fn the_gain_settles_without_a_jump_and_the_limiter_keeps_the_peaks_under() {
        let _turn = turn();
        set_enabled(true);
        set_pending(Some(-16.0));
        start_track();
        let mut normalizer = Normalizer::new(RATE, 2);
        let mut previous = 0.0_f32;
        let mut peak = 0.0_f32;
        for frame in 0..48_000 {
            let tone = 0.2 * (std::f32::consts::TAU * 220.0 * frame as f32 / RATE).sin();
            let boosted = normalizer.apply(tone, 0);
            normalizer.apply(tone, 1);
            let out = normalizer.limit(boosted, 0);
            normalizer.limit(boosted, 1);
            peak = peak.max(out.abs());
            // No step between neighbouring samples that a 220 Hz tone at this level could not make.
            assert!((out - previous).abs() < 0.15, "a jump of {} at frame {frame}", (out - previous).abs());
            previous = out;
        }
        assert!(peak <= CEILING + 1e-4, "the peak {peak} passed the ceiling");
        assert!(peak > 0.9, "after 16 dB the tone is loud, not squashed ({peak})");
        set_pending(None);
        start_track();
    }

    #[test]
    fn without_a_gain_the_samples_pass_untouched() {
        let _turn = turn();
        set_enabled(true);
        set_pending(None);
        start_track();
        let mut normalizer = Normalizer::new(RATE, 2);
        for sample in [0.0, 0.5, -0.99, 1.2] {
            assert_eq!(normalizer.apply(sample, 0), sample);
            assert_eq!(normalizer.limit(sample, 0), sample, "the limiter stays out of it with no gain");
            normalizer.apply(0.0, 1);
        }
    }
}
