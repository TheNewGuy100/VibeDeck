//! Development tool: makes the desktop WebView behave as a touch screen, so the mobile layout can be tried with
//! the mouse. It asks WebView2 for the same emulation as the developer tools: the pointer becomes a finger for
//! CSS and for events (a click is a tap, holding opens the context menu, dragging scrolls) and nothing hovers.
//! It does not pretend to be Android. Only Windows debug builds contain it.

/// Whether this build has the tool. The interface hides the option otherwise.
#[tauri::command]
pub fn touch_emulation_available() -> bool {
    cfg!(all(windows, debug_assertions))
}

#[tauri::command]
pub async fn set_touch_emulation(window: tauri::WebviewWindow, enabled: bool) -> Result<(), String> {
    apply(window, enabled).await
}

#[cfg(all(windows, debug_assertions))]
async fn apply(window: tauri::WebviewWindow, enabled: bool) -> Result<(), String> {
    // The order matters when leaving: first the mouse stops sending touches, then touch support goes.
    let touch = format!(r#"{{"enabled":{enabled},"maxTouchPoints":5}}"#);
    let mouse = format!(r#"{{"enabled":{enabled},"configuration":"mobile"}}"#);
    let calls = if enabled {
        [("Emulation.setTouchEmulationEnabled", touch), ("Emulation.setEmitTouchEventsForMouse", mouse)]
    } else {
        [("Emulation.setEmitTouchEventsForMouse", mouse), ("Emulation.setTouchEmulationEnabled", touch)]
    };
    window
        .with_webview(move |webview| {
            use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, CoTaskMemPWSTR};
            let result = (|| unsafe {
                let core = webview.controller().CoreWebView2()?;
                for (method, parameters) in &calls {
                    let method = CoTaskMemPWSTR::from(*method);
                    let parameters = CoTaskMemPWSTR::from(parameters.as_str());
                    core.CallDevToolsProtocolMethod(
                        *method.as_ref().as_pcwstr(),
                        *parameters.as_ref().as_pcwstr(),
                        &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|status, _| {
                            if let Err(error) = status {
                                eprintln!("VibeDeck touch emulation failed: {error}");
                            }
                            Ok(())
                        })),
                    )?;
                }
                Ok::<_, windows_core::Error>(())
            })();
            if let Err(error) = result {
                eprintln!("VibeDeck touch emulation failed: {error}");
            }
        })
        .map_err(|error| error.to_string())
}

#[cfg(not(all(windows, debug_assertions)))]
async fn apply(_window: tauri::WebviewWindow, _enabled: bool) -> Result<(), String> {
    Err("touch_emulation_unavailable".into())
}
