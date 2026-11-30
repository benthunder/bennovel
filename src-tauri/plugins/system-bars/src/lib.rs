//! Full-screen reading on Android: hides the status bar and the navigation bar (a swipe
//! from the edge shows them for a moment) and shows them again. The app's `set_fullscreen`
//! command calls it; on other systems the window itself goes full screen instead.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("system-bars")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                let handle =
                    _api.register_android_plugin("app.bennovel.systembars", "SystemBarsPlugin")?;
                _app.manage(SystemBars(handle));
            }
            Ok(())
        })
        .build()
}

/// The system bars (managed state, Android only).
#[cfg(target_os = "android")]
pub struct SystemBars<R: Runtime>(tauri::plugin::PluginHandle<R>);

#[cfg(target_os = "android")]
impl<R: Runtime> SystemBars<R> {
    /// Hides (`on`) or shows the system bars. Waits for the UI thread, so call it off
    /// the main thread (from an async command).
    pub fn set_immersive(&self, on: bool) -> Result<(), String> {
        #[derive(serde::Serialize)]
        struct Args {
            on: bool,
        }
        #[derive(serde::Deserialize)]
        struct Done {}
        let _: Done = self
            .0
            .run_mobile_plugin("setImmersive", Args { on })
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
