// Every command is implemented natively (Kotlin on Android, Swift on iOS). Tauri routes a
// plugin command that Rust does not handle straight to the native plugin, so listing the
// names here is enough: it generates the `allow-*` permissions for them.
const COMMANDS: &[&str] = &[
    "show_banner",
    "hide_banner",
    "get_layout",
    "set_system_bars",
    "keep_awake",
    "request_review",
    "set_audio_mode",
    "start_playback",
    "update_playback",
    "stop_playback",
    "next_alarm",
    "set_brightness",
    "ask_notifications",
    "consume_stop",
    "register_listener",
    "remove_listener",
];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .ios_path("ios")
        .build();
}
