mod audio;

use audio::{Audio, Snapshot};
use lull_core::SoundId;
use tauri::{Manager, State};

/// Add, adjust or (with 0) remove a sound. Starts the sound output when needed.
#[tauri::command]
fn sound_volume(audio: State<Audio>, id: SoundId, volume: f32) -> Result<(), String> {
    audio.set_volume(id, volume)
}

/// Overall volume, 0 to 1.
#[tauri::command]
fn master_volume(audio: State<Audio>, volume: f32) {
    audio.set_master(volume);
}

#[tauri::command]
fn pause(audio: State<Audio>) {
    audio.pause();
}

#[tauri::command]
fn resume(audio: State<Audio>) -> Result<(), String> {
    audio.resume()
}

/// Stop after `secs` seconds (with a slow fade at the end); `null` plays until stopped.
#[tauri::command]
fn sleep_timer(audio: State<Audio>, secs: Option<f64>) {
    audio.set_timer(secs);
}

#[tauri::command]
fn stop(audio: State<Audio>) {
    audio.stop();
}

#[tauri::command]
fn status(audio: State<Audio>) -> Snapshot {
    audio.status()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_mobilekit::init())
        .setup(|app| {
            app.manage(Audio::spawn(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            sound_volume,
            master_volume,
            pause,
            resume,
            sleep_timer,
            stop,
            status
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lull");
}
