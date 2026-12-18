# Lull

Sleep sounds for Android and iOS: mix rain, fan, brown noise, ocean, thunder, fireplace,
night train, forest and pink noise, pick when to stop, and sleep. Free, with one small banner
ad at the bottom of the mixer (none on the night screen).

Every sound is generated live in Rust, so nothing loops and the app carries no audio files.

## Layout

| Path | What |
|---|---|
| `crates/lull-core` | Sound engine: the nine generated sounds, mixer, sleep timer with a 90-second fade. `cargo test` checks loudness, clipping, timer and cost. |
| `src-tauri` | Tauri app: audio output through cpal (AAudio / Core Audio), commands, Android project in `gen/android`. |
| `plugins/mobilekit` | Native bits: AdMob bottom banner, insets, Android foreground playback service and notification, next alarm, screen dimming. |
| `src-tauri/ios-native` | The iOS banner view; it lives in the app target because Google's SDK is a binary framework. |
| `src` | Screens: mixer and night screen. |

## How it keeps playing overnight

- **Android:** while sound plays, a `mediaPlayback` foreground service shows a quiet
  notification (with a Stop button) and holds a partial wake lock, so Android does not freeze
  or kill the app with the screen off. The sleep timer runs inside the audio engine, so it
  does not depend on the screen being on.
- **iOS:** the `audio` background mode and a `playback` audio session.

"At my alarm" reads the next alarm from the phone's clock app on Android. iOS does not allow
that, so there the app asks for a wake-up time instead.

## Build

Every push to `main` builds a debug APK on GitHub Actions and checks the iOS build for the
simulator.

```bash
npm ci
npm run tauri android dev     # phone or emulator, needs Android Studio + NDK
npm run ios:init              # once, on a Mac: Xcode project + Google ads SDK (needs xcodegen)
npm run tauri ios dev         # needs a Mac with Xcode
```

## Ads

Live AdMob IDs (account `pub-8720815874378650`) are in `src/ads.ts`,
`src-tauri/gen/android/app/src/main/AndroidManifest.xml` and `src-tauri/Info.ios.plist`.
Debug builds always request Google's test units.

## Releasing on Google Play

1. Bump `version` in `package.json` and `src-tauri/tauri.conf.json`.
2. Run the **Release build** workflow (Actions tab), or push `main` to the `release` branch.
   It puts the unsigned bundle on the `release-artifacts` branch.
3. Sign it with the upload key (kept outside the repo):
   `jarsigner -keystore lull-upload.jks lull-X-unsigned.aab upload`
4. Upload the signed `.aab` in Play Console.

Privacy policy: [PRIVACY.md](PRIVACY.md).
