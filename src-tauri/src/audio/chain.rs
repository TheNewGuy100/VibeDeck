//! What the sound goes through on its way to the speakers: the track's loudness gain, the equalizer and the
//! limiter. One place owns it. The interface and the players change it through the functions here (the settings
//! are process-wide), and each output stream runs its own [`OutputChain`], because the filters keep a memory of
//! what went through them. A pause feeds silence, which lets that memory die down.

use super::equalizer::{self, Equalizer, EqualizerRequest};
use super::normalizer::{self, Normalizer};

/// One output stream's share of the chain.
pub struct OutputChain {
    equalizer: Equalizer,
    normalizer: Normalizer,
}

impl OutputChain {
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        Self { equalizer: Equalizer::new(sample_rate, channels), normalizer: Normalizer::new(sample_rate, channels) }
    }

    /// Takes in what the interface changed since the last call. Call once per audio callback.
    pub fn sync(&mut self) {
        self.equalizer.sync(&equalizer::SETTINGS);
    }

    /// One sample through the chain: loudness gain, equalizer, limiter. Channels come in order within a frame.
    pub fn process(&mut self, sample: f32, channel: usize) -> f32 {
        let gained = self.normalizer.apply(sample, channel);
        let equalized = self.equalizer.process(gained, channel);
        self.normalizer.limit(equalized, channel)
    }
}

pub fn set_equalizer(request: &EqualizerRequest) {
    equalizer::SETTINGS.set(request);
}

/// Turns the loudness normalization on or off. It applies from the next track.
pub fn set_normalization(enabled: bool) {
    normalizer::set_enabled(enabled);
}

pub fn normalization_enabled() -> bool {
    normalizer::enabled()
}

/// The loudness the player reported for the track about to start (none: unknown, or the track never started).
pub fn set_pending_loudness(loudness_db: Option<f32>) {
    normalizer::set_pending(loudness_db);
}

/// A track starts: it takes the pending loudness. Returns the gain it gets, in dB.
pub fn start_track() -> f32 {
    normalizer::start_track()
}

/// The gain, in dB, a track of this loudness gets under the current setting (for the log).
pub fn normalization_gain_db(loudness_db: Option<f32>) -> f32 {
    normalizer::gain_db_for(loudness_db, normalizer::enabled())
}
