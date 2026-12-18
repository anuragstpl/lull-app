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
# Lull's screen is a WebView: ask the page where an element is (over Chrome DevTools,
# debug build only) and tap its centre for real, so the recording shows the touch.
devtools() {
  PID=$(adb shell pidof "$PKG" | tr -d '\r')
  SOCK=$(adb shell cat /proc/net/unix | grep -o "webview_devtools_remote_$PID" | head -1)
  adb forward --remove-all >/dev/null 2>&1; adb forward tcp:9222 "localabstract:$SOCK" >/dev/null
  echo "devtools pid=$PID sock=$SOCK"
}
js() { python3 "$HERE/cdp.py" "$1"; }
# $1: a CSS selector, or text:<label> for the first button whose text starts with <label>.
tap_el() {
  calm; front
  local q="$1" expr
  if [[ "$q" == text:* ]]; then
    expr="[...document.querySelectorAll('button')].find(b=>b.offsetParent&&b.innerText.trim().startsWith('${q#text:}'))"
  else
    expr="document.querySelector('$q')"
  fi
  local xy
  xy=$(js "(()=>{const e=$expr; if(!e) return ''; e.scrollIntoView({block:'center'}); const r=e.getBoundingClientRect(); const d=devicePixelRatio; return Math.round((r.left+r.width/2)*d)+' '+Math.round((r.top+r.height/2)*d)})()" | tr -d '"')
  if [ -z "$xy" ] || [ "$xy" = "null" ]; then echo "no element for $q"; return 1; fi
  sleep 1
  xy=$(js "(()=>{const e=$expr; const r=e.getBoundingClientRect(); const d=devicePixelRatio; return Math.round((r.left+r.width/2)*d)+' '+Math.round((r.top+r.height/2)*d)})()" | tr -d '"')
  echo "tap $q at $xy"; adb shell input tap $xy
}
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

adb shell settings put global hide_error_dialogs 1   # no "isn't responding" dialogs over the test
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
sleep 15; calm; front; devtools; shot 01-launched
js "JSON.stringify({banner: getComputedStyle(document.documentElement).getPropertyValue('--banner'), top: getComputedStyle(document.documentElement).getPropertyValue('--top'), w: innerWidth, h: innerHeight, dpr: devicePixelRatio})" | tee "$OUT/layout.json"
tap_el "text:Rain"; sleep 2
tap_el "text:Fan"; sleep 2
tap_el "text:1 h"; sleep 2; shot 02-mix
tap_el "#start"; sleep 3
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
devtools; js "JSON.stringify({night: !document.getElementById('night').hidden, mixer: !document.getElementById('mixer').hidden, now: document.getElementById('now-title').innerText})" | tee "$OUT/after-stop.json"
sleep 2
adb shell pkill -INT screenrecord || true
sleep 4
adb pull /sdcard/fgs-demo.mp4 "$OUT/fgs-demo.mp4"
adb logcat -d -s MobileKit:* PlaybackService:* AndroidRuntime:E RustStdoutStderr:* Tauri/Console:* > "$OUT/logcat.txt" 2>/dev/null || true
ls -la "$OUT"
