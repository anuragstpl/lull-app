//! Native helpers shared by the apps' screens.
//!
//! Commands (call from JS with `invoke('plugin:mobilekit|<name>', args)`):
//! - `show_banner { adUnitId, background }` / `hide_banner`: AdMob anchored adaptive banner pinned to the bottom
//! - `get_layout` -> `{ top, bottom, banner }` in CSS px; the same object is also sent as the `layout` event
//! - `set_system_bars { dark }`: light or dark status/navigation bar icons
//! - `keep_awake { on }`: keep the screen on while a screen needs it
//! - `set_audio_mode { mode: "playback" | "record" }`: iOS audio session category (no-op on Android)
//! - `start_playback { title, text }` / `update_playback { title, text }` / `stop_playback`:
//!   Android foreground service with a "playing" notification, so the system keeps the app's
//!   sound going with the screen off (no-op on iOS, where background audio is a plist mode).
//!   The notification's Stop button sends the `notificationStop` event.
//! - `next_alarm` -> `{ at: epoch ms | null }`: the next alarm set in the phone's clock app (Android)
//! - `set_brightness { level }`: 0..1 dims this app's screen, -1 gives control back to the system
//! - `ask_notifications`: Android 13+ notification permission prompt (for the playing notification)
//! - `consume_stop` -> `{ stop }`: used from Rust via [`stop_requested`]
//!
//! On desktop the commands are not available; the frontend only calls them on mobile.

use tauri::{
    plugin::{Builder, TauriPlugin},
    Manager, Runtime,
};

mod error;
pub use error::{Error, Result};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_mobilekit);

#[cfg(target_os = "android")]
struct Handle<R: Runtime>(tauri::plugin::PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("mobilekit")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                let handle = _api.register_android_plugin("com.anuragstpl.mobilekit", "MobileKitPlugin")?;
                _app.manage(Handle(handle));
            }
            #[cfg(target_os = "ios")]
            _api.register_ios_plugin(init_plugin_mobilekit)?;
            Ok(())
        })
        .build()
}

/// True once after Stop was pressed in Android's playing notification. The sound engine
/// polls this, because the web screens may be paused while the app is in the background.
/// Always false elsewhere.
pub fn stop_requested<R: Runtime, M: Manager<R>>(_app: &M) -> bool {
    #[cfg(target_os = "android")]
    {
        #[derive(serde::Deserialize)]
        struct Pressed {
            stop: bool,
        }
        if let Some(h) = _app.try_state::<Handle<R>>() {
            return h.0.run_mobile_plugin::<Pressed>("consume_stop", ()).map(|p| p.stop).unwrap_or(false);
        }
    }
    false
}
