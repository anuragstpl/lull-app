#!/usr/bin/env bash
# Records Lull's background playback on an emulator (Pixel 6 profile, 1080x2400),
# for Play's foreground-service (media playback) declaration.
set -u
APK="$1"; OUT="${2:-demo-out}"
PKG=com.anuragstpl.lull
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$OUT"
shot() { adb exec-out screencap -p > "$OUT/$1.png"; }
dump() { adb shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1; adb pull /sdcard/ui.xml "$OUT/ui-last.xml" >/dev/null 2>&1; }
# Native views only (system dialogs, notification shade): find by text and tap.
tap_text() {
  for _ in $(seq 1 "${2:-5}"); do
    dump
    if xy=$(python3 "$HERE/ui_find.py" "$OUT/ui-last.xml" "$1"); then
      echo "tap '$1' at $xy"; adb shell input tap $xy; return 0
    fi
    sleep 2
  done
  echo "could not find '$1'"; return 1
}
# The launcher on a cold emulator often shows "isn't responding": answer Wait.
calm() {
  for _ in 1 2 3; do
    dump
    if grep -q "isn't responding" "$OUT/ui-last.xml" 2>/dev/null; then tap_text "Wait" 1; sleep 2; else return 0; fi
  done
}
# Lull's screen is a WebView, so its buttons are tapped by position (CSS px x 2.625).
tap_at() { calm; front; echo "tap $3 at $1,$2"; adb shell input tap "$1" "$2"; }
# Wait until Lull is the app on screen (launching on a cold emulator can take a while).
front() {
  for _ in $(seq 1 30); do
    if adb shell dumpsys activity activities | grep -E "mResumedActivity|topResumedActivity" | grep -q "$PKG"; then return 0; fi
    calm
    adb shell am start -W -n "$PKG/.MainActivity" >/dev/null 2>&1
    sleep 3
  done
  echo "Lull did not come to the front"; return 1
}

adb shell settings put system screen_off_timeout 600000
adb shell svc power stayon true
adb shell input keyevent KEYCODE_WAKEUP
adb shell wm dismiss-keyguard || true
adb install -r -g "$APK"
sleep 60          # let the cold emulator settle
calm
adb shell input keyevent KEYCODE_HOME
sleep 3
calm

adb shell screenrecord --bit-rate 8000000 --time-limit 120 /sdcard/fgs-demo.mp4 &
sleep 2
adb shell am start -W -n "$PKG/.MainActivity"
front
sleep 15; calm; front; shot 01-launched
tap_at 200 720 "Rain"; sleep 2
tap_at 540 720 "Fan"; sleep 2
tap_at 632 1500 "1 h"; sleep 2; shot 02-mix
tap_at 540 1820 "Start sleeping"; sleep 3
tap_text "Allow" 1 || true
sleep 5; shot 03-night
adb shell dumpsys activity services "$PKG" > "$OUT/services-in-app.txt"
sleep 4; calm; shot 03b-night
adb shell input keyevent KEYCODE_HOME; sleep 6; calm; shot 04-home
adb shell dumpsys activity services "$PKG" > "$OUT/services-while-playing.txt"
adb shell cmd statusbar expand-notifications; sleep 4; shot 05-shade
# Expand Lull's notification so its Stop button shows, then press it.
if xy=$( (dump; python3 "$HERE/ui_find.py" "$OUT/ui-last.xml" "Lull") ); then
  set -- $xy; adb shell input swipe "$1" "$2" "$1" $(( $2 + 400 )) 300; sleep 3
fi
shot 06-notification
sleep 3
tap_text "Stop" 4 || true
sleep 4; shot 07-stopped
adb shell dumpsys activity services "$PKG" > "$OUT/services-after-stop.txt"
adb shell cmd statusbar collapse; sleep 2
adb shell am start -W -n "$PKG/.MainActivity" >/dev/null; sleep 5; shot 08-back-in-app
sleep 2
adb shell pkill -INT screenrecord || true
sleep 4
adb pull /sdcard/fgs-demo.mp4 "$OUT/fgs-demo.mp4"
adb logcat -d -s MobileKit:* PlaybackService:* AndroidRuntime:E RustStdoutStderr:* > "$OUT/logcat.txt" 2>/dev/null || true
ls -la "$OUT"
