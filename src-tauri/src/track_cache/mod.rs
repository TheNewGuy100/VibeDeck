//! The encrypted track cache (D-019). Only the cache worker writes here; the player reads.

// The worker and the player consume this in later steps; until then only the tests use it.
#[allow(dead_code)]
pub mod cipher;
pub mod log;
#[allow(dead_code)]
pub mod index;
#[allow(dead_code)]
pub mod worker;
pub mod service;
pub mod status;
pub mod space;
pub mod offline;
#[cfg(feature = "native-range-playback")]
#[allow(dead_code)]
pub mod youtube_source;