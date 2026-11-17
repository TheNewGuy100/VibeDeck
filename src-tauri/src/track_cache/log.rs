//! The downloads' own log source (`downloads` in the logs drawer).
//!
//! Every line carries codes, counts, sizes and times only: never a video id, an address, a cookie or
//! a token. The worker itself knows nothing about the app; it reports through a [`Sink`] that the
//! service connects to the app's log.

use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }
}

/// Where the worker sends what happens: the level, a short operation name and the message.
pub type Sink = Arc<dyn Fn(Level, &str, String) + Send + Sync>;

/// Writes one line to the app's log, under the `downloads` source.
pub fn write(app: &tauri::AppHandle, level: Level, operation: &str, message: &str) {
    crate::write_source_log(app, "downloads", level.as_str(), operation, message);
}

/// A sink that writes to the app's log.
pub fn app_sink(app: tauri::AppHandle) -> Sink {
    Arc::new(move |level, operation, message| write(&app, level, operation, &message))
}
