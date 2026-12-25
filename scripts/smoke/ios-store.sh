#!/usr/bin/env bash
# App Store screenshots on the iPhone simulator (6.9-inch, no banner), made from ios-smoke.sh.
# Run by .github/workflows/ios-sim.yml with script=store.
PKG=com.anuragstpl.lull
source "$(dirname "$0")/ios-head.sh"
source "$(dirname "$0")/ios-store-head.sh"
W='const w=ms=>new Promise(r=>setTimeout(r,ms));'
store_setup
sshot 01-home 1
js "(async()=>{$W const t=[...document.querySelectorAll('#tiles .tile')]; t[0]&&t[0].click(); await w(500); t[3]&&t[3].click(); await w(500); return JSON.stringify({tiles: t.length, mix: document.getElementById('mix-names').innerText})})()"
sshot 02-mix 1
js "(async()=>{$W const c=document.querySelector('#stops .chip'); c&&c.click(); await w(400); document.getElementById('start').click(); await w(4000); return JSON.stringify({now: document.getElementById('now-title').innerText, night: document.documentElement.classList.contains('is-night'), sub: document.getElementById('big-sub').innerText})})()"
sshot 03-playing 1
js "(async()=>{$W document.getElementById('night-play').click(); await w(1500); return document.getElementById('night').className})()"
sshot 04-paused 1
js "(async()=>{$W document.getElementById('night-back').click(); await w(1200); document.getElementById('open-saved').click(); await w(900); return document.getElementById('sheet-title').innerText})()"
sshot 05-saved-mixes 1
js "(async()=>{$W document.getElementById('scrim').click(); await w(600); return 'closed'})()"
adb shell am force-stop "$PKG"; sleep 2
adb shell am start -W -n "$PKG/.MainActivity"; sleep 12
connect
nobanner
js "document.getElementById('mix-names').innerText"
sshot 06-reopened 1
finish
