mod engine;
mod chain;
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

pub(crate) use chain::{normalization_enabled, normalization_gain_db};
