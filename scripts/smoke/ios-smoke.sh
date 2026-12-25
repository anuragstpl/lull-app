#!/usr/bin/env bash
# iOS walkthrough on the iPhone simulator: pick sounds, set a stop time, play (night screen),
# pause, saved mixes, then reopen. Run by .github/workflows/ios-sim.yml with SMOKE_HEAD=ios-head.sh.
PKG=com.anuragstpl.lull
source "$(dirname "$0")/ios-head.sh"
W='const w=ms=>new Promise(r=>setTimeout(r,ms));'
shot 01-home
connect
js "JSON.stringify({banner: getComputedStyle(document.documentElement).getPropertyValue('--banner'), top: getComputedStyle(document.documentElement).getPropertyValue('--top'), w: innerWidth, h: innerHeight})"
js "(async()=>{$W const t=[...document.querySelectorAll('#tiles .tile')]; t[0]&&t[0].click(); await w(500); t[3]&&t[3].click(); await w(500); return JSON.stringify({tiles: t.length, mix: document.getElementById('mix-names').innerText})})()"
shot 02-mix
js "(async()=>{$W const c=document.querySelector('#stops .chip'); c&&c.click(); await w(400); document.getElementById('start').click(); await w(4000); return JSON.stringify({now: document.getElementById('now-title').innerText, night: document.documentElement.classList.contains('is-night'), sub: document.getElementById('big-sub').innerText})})()"
shot 03-playing
js "(async()=>{$W document.getElementById('night-play').click(); await w(1500); return document.getElementById('night').className})()"
shot 04-paused
js "(async()=>{$W document.getElementById('night-back').click(); await w(1200); document.getElementById('open-saved').click(); await w(900); return document.getElementById('sheet-title').innerText})()"
shot 05-saved-mixes
js "(async()=>{$W document.getElementById('scrim').click(); await w(600); return 'closed'})()"
adb shell am force-stop "$PKG"; sleep 2
adb shell am start -W -n "$PKG/.MainActivity"; sleep 12
connect
js "document.getElementById('mix-names').innerText"
shot 06-reopened
finish
