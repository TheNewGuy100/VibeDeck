mod engine;
mod equalizer;
pub(crate) mod normalizer;
pub mod onsets;

pub use equalizer::EqualizerRequest;

pub use engine::AudioEngine;
pub(crate) use engine::{
    audio_request_context, audio_request_header_summary, parse_captured_ump_for_diagnostics,
};
pub use engine::{
    AudioRequestBodySummary, AudioRequestHeaderSummary, AudioStreamRequestContext,
    FileValidationError, NativeTrackSnapshot, PlayerActivation, PlayerSnapshot, RepeatModeRequest,
    SeekRequest, VolumeRequest,
};

/// The gain, in dB, a track of this loudness gets under the current setting (for the log).
pub(crate) fn normalization_gain_db(loudness_db: Option<f32>) -> f32 {
    normalizer::gain_db_for(loudness_db, normalizer::enabled())
}

pub(crate) fn normalization_enabled() -> bool {
    normalizer::enabled()
}
