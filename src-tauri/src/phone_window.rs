//! Development tool: with the Mobile layout picked on the desktop, the window takes the shape of a phone, and
//! gets its own size back on leaving. The normal window cannot go narrower than 960 px (tauri.conf.json), and the
//! phone layout's drawer and gestures need 760 px or less. Only desktop debug builds contain it.

/// Where the mobile styles end (mobile.css): the phone window cannot grow past it.
#[cfg(all(desktop, debug_assertions))]
mod desktop {
    use std::sync::Mutex;
    use tauri::{LogicalSize, PhysicalSize};

    const PHONE: (f64, f64) = (390.0, 844.0);
    const MIN: (f64, f64) = (360.0, 600.0);
    const MAX_WIDTH: f64 = 760.0;
    /// The window's own limits, as in tauri.conf.json.
    const NORMAL_MIN: (f64, f64) = (960.0, 620.0);
    /// Room for the title bar and the taskbar.
    const SCREEN_MARGIN: f64 = 90.0;

    /// The window as it was, while it is a phone.
    static BEFORE: Mutex<Option<(PhysicalSize<u32>, bool)>> = Mutex::new(None);

    pub fn apply(window: &tauri::WebviewWindow, enabled: bool) -> tauri::Result<()> {
        let mut before = BEFORE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if enabled {
            if before.is_none() {
                let maximized = window.is_maximized()?;
                if maximized {
                    window.unmaximize()?;
                }
                *before = Some((window.inner_size()?, maximized));
            }
            // As tall as a phone, or as tall as this screen allows.
            let screen = window.current_monitor()?.map(|monitor| f64::from(monitor.size().height) / monitor.scale_factor());
            let height = screen.map_or(PHONE.1, |screen| PHONE.1.min(screen - SCREEN_MARGIN).max(MIN.1));
            window.set_maximizable(false)?;
            window.set_min_size(Some(LogicalSize::new(MIN.0, MIN.1)))?;
            window.set_size(LogicalSize::new(PHONE.0, height))?;
            window.set_max_size(Some(LogicalSize::new(MAX_WIDTH, 10_000.0)))?;
        } else if let Some((size, maximized)) = before.take() {
            window.set_max_size(None::<LogicalSize<f64>>)?;
            window.set_size(size)?;
            window.set_min_size(Some(LogicalSize::new(NORMAL_MIN.0, NORMAL_MIN.1)))?;
            window.set_maximizable(true)?;
            if maximized {
                window.maximize()?;
            }
        }
        Ok(())
    }
}

#[tauri::command]
pub async fn set_phone_window(window: tauri::WebviewWindow, enabled: bool) -> Result<(), String> {
    #[cfg(all(desktop, debug_assertions))]
    {
        desktop::apply(&window, enabled).map_err(|error| error.to_string())
    }
    #[cfg(not(all(desktop, debug_assertions)))]
    {
        let _ = (window, enabled);
        Err("phone_window_unavailable".into())
    }
}
