//! The Android end of the app updates (`UpdateControlPlugin`): whether the network is metered, and
//! handing the verified APK to the system's package installer, which asks the user to confirm.

use std::path::Path;
use std::sync::OnceLock;

use serde::Deserialize;
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::Wry;

static PLUGIN: OnceLock<PluginHandle<Wry>> = OnceLock::new();

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::<Wry, ()>::new("update-control")
        .setup(|_, api| {
            let _ = PLUGIN.set(api.register_android_plugin("com.vibedeck.desktop", "UpdateControlPlugin")?);
            Ok(())
        })
        .build()
}

#[derive(Deserialize)]
struct Network {
    metered: bool,
}

#[derive(Deserialize)]
struct Empty {}

/// Taken as metered when the system cannot be asked: the user can still start the download.
pub fn metered() -> bool {
    PLUGIN
        .get()
        .and_then(|plugin| plugin.run_mobile_plugin::<Network>("network", ()).ok())
        .is_none_or(|network| network.metered)
}

/// Blocks until the installer gives up (on success the system replaces and closes the app). The
/// error is a short code the interface translates.
pub fn install(apk: &Path) -> Result<(), String> {
    let plugin = PLUGIN.get().ok_or("unsupported")?;
    plugin
        .run_mobile_plugin::<Empty>("install", serde_json::json!({ "path": apk.to_string_lossy() }))
        .map(|_| ())
        .map_err(|error| {
            let text = error.to_string();
            ["install-permission", "install-cancelled"]
                .into_iter()
                .find(|code| text.contains(code))
                .unwrap_or("install-failed")
                .to_string()
        })
}
