//! The Android end of the discovery of a Mix Room (`MixDiscoveryPlugin`): finds the host on the local network by its key.

use std::net::IpAddr;
use std::sync::OnceLock;
use std::time::Duration;

use serde::Deserialize;
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::Wry;

static PLUGIN: OnceLock<PluginHandle<Wry>> = OnceLock::new();

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::<Wry, ()>::new("mix-discovery")
        .setup(|_, api| {
            let _ = PLUGIN.set(api.register_android_plugin("com.vibedeck.desktop", "MixDiscoveryPlugin")?);
            Ok(())
        })
        .build()
}

#[derive(Deserialize)]
struct Found {
    found: bool,
    #[serde(default)]
    addresses: Vec<String>,
    #[serde(default)]
    port: u16,
}

/// Blocks for up to `wait`. The addresses and the port of the host announcing `key`, if it was heard.
pub fn find(key: &str, wait: Duration) -> Option<(Vec<IpAddr>, u16)> {
    let found = PLUGIN
        .get()?
        .run_mobile_plugin::<Found>("find", serde_json::json!({ "key": key, "timeoutMs": wait.as_millis() as u64 }))
        .ok()?;
    let addresses: Vec<IpAddr> = found.addresses.iter().filter_map(|text| text.parse().ok()).collect();
    (found.found && found.port != 0 && !addresses.is_empty()).then_some((addresses, found.port))
}
