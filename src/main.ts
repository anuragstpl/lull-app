import "@fontsource/dm-sans/400.css";
import "@fontsource/dm-sans/500.css";
import "@fontsource/dm-sans/600.css";
import "@fontsource/fraunces/300.css";
import "@fontsource/fraunces/400.css";

import {
  askNotifications,
  audioMode,
  brightness,
  call,
  hideBanner,
  inApp,
  nextAlarm,
  on,
  onNotificationStop,
  playbackService,
  setupChrome,
  showBannerAgain,
} from "./native";
import { closeSheet, openSheet } from "./sheet";
import { byId, PRESETS, SOUNDS, type SoundId } from "./sounds";
import { load, save, type StopMode } from "./store";
import { askIfDue, noteGoodMoment } from "./review";

const state = load();
const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

// ------------------------------------------------------------------ engine

interface Status {
  playing: boolean;
  paused: boolean;
  elapsedSecs: number;
  remainingSecs: number | null;
}

let status: Status = { playing: false, paused: false, elapsedSecs: 0, remainingSecs: null };

/** A night in progress: started with "Start sleeping", ends at the timer, Stop, or when the mix empties. */
let session: { stopAt: number | null; total: number | null; startedAt: number } | null = null;

let onNight = false;

/** Next alarm from the phone's clock app (Android), epoch ms. */
let alarmAt: number | null = null;

// In a plain browser (design preview) there is no engine: pretend, so the screens behave.
const fake = !inApp;

function setStatus(next: Partial<Status>): void {
  status = { ...status, ...next };
  onStatus();
}

const engine = {
  async volume(id: SoundId, v: number): Promise<void> {
    if (fake) {
      setStatus({ playing: mixIds().length > 0 });
      return;
    }
    await call("sound_volume", { id, volume: v / 100 }).catch((e) => console.warn("volume", e));
  },
  master(v: number): void {
    if (!fake) call("master_volume", { volume: v / 100 }).catch(() => {});
  },
  pause(): void {
    if (fake) setStatus({ paused: true });
    else call("pause").catch(() => {});
  },
  async resume(): Promise<void> {
    if (fake) setStatus({ paused: false });
    else await call("resume").catch(() => {});
  },
  timer(secs: number | null): void {
    if (!fake) call("sleep_timer", { secs }).catch(() => {});
  },
  stop(): void {
    if (fake) setStatus({ playing: false, paused: false });
    else call("stop").catch(() => {});
  },
  async refresh(): Promise<void> {
    if (fake) return;
    try {
      status = await call<Status>("status");
      onStatus();
    } catch {
      /* ignore */
    }
  },
};

function mixIds(): SoundId[] {
  return SOUNDS.map((s) => s.id).filter((id) => (state.mix[id] ?? 0) > 0);
}

function mixNames(): string {
  const names = mixIds().map((id) => byId[id].name);
  return names.length ? names.join(" + ") : "Nothing playing";
}

/** Send the whole mix to the engine (starting it if needed). */
async function sendMix(): Promise<void> {
  engine.master(state.master);
  for (const id of mixIds()) await engine.volume(id, state.mix[id]!);
}

// ------------------------------------------------------------------ helpers

const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

function nextOccurrence(hhmm: string): number {
  const [h, m] = hhmm.split(":").map(Number);
  const d = new Date();
  d.setHours(h || 0, m || 0, 0, 0);
  if (d.getTime() <= Date.now() + 60_000) d.setDate(d.getDate() + 1);
  return d.getTime();
}

/** When the sound should stop for the chosen option, or null for never. */
function stopTime(): number | null {
  switch (state.stop) {
    case "alarm":
      return alarmAt ?? nextOccurrence(state.wake);
    case "30":
      return Date.now() + 30 * 60_000;
    case "60":
      return Date.now() + 60 * 60_000;
    default:
      return null;
  }
}

function hm(ms: number): string {
  const mins = Math.max(0, Math.ceil(ms / 60_000));
  return `${Math.floor(mins / 60)}:${String(mins % 60).padStart(2, "0")}`;
}

async function refreshAlarm(): Promise<void> {
  alarmAt = await nextAlarm();
  renderHeader();
  renderStops();
}

// ------------------------------------------------------------------ mixer UI

function renderHeader(): void {
  const now = new Date();
  const day = new Date(now.getTime() - (now.getHours() < 5 ? 86_400_000 : 0));
  const weekday = day.toLocaleDateString([], { weekday: "long" });
  let text = `${weekday} night`;
  if (alarmAt) text += ` · alarm ${clock(alarmAt)}`;
  else if (state.stop === "alarm") text += ` · wake ${clock(nextOccurrence(state.wake))}`;
  $("when").textContent = text;
}

const tiles = new Map<SoundId, HTMLButtonElement>();

function buildTiles(): void {
  const grid = $("tiles");
  for (const s of SOUNDS) {
    const b = document.createElement("button");
    b.className = "tile";
    b.innerHTML = `<svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${s.icon}"/></svg>`;
    b.append(s.name);
    b.addEventListener("click", () => toggleSound(s.id));
    tiles.set(s.id, b);
    grid.append(b);
  }
}

function renderTiles(): void {
  for (const [id, b] of tiles) b.setAttribute("aria-pressed", String((state.mix[id] ?? 0) > 0));
}

let rowsKey = "";

function renderRows(): void {
  const ids = mixIds();
  const n = ids.length;
  const sounds = `${n} SOUND${n === 1 ? "" : "S"}`;
  $("now-title").textContent = !n
    ? "YOUR MIX"
    : status.playing && !status.paused
      ? `PLAYING NOW · ${sounds}`
      : status.playing
        ? `PAUSED · ${sounds}`
        : `YOUR MIX · ${sounds}`;
  $("mix-empty").hidden = n > 0;
  const toggle = $("play-toggle");
  toggle.hidden = n === 0;
  toggle.textContent = status.playing && !status.paused ? "Pause" : "Play";
  $("save-mix").hidden = n === 0;

  // Rebuild rows only when the set of sounds changes, so a slider being dragged is never replaced.
  const key = ids.join(",");
  if (key === rowsKey) return;
  rowsKey = key;
  const box = $("mix-rows");
  box.replaceChildren();
  for (const id of ids) {
    const row = document.createElement("label");
    row.className = "mix-row";
    const name = document.createElement("span");
    name.textContent = byId[id].name;
    const range = document.createElement("input");
    range.type = "range";
    range.min = "0";
    range.max = "100";
    range.value = String(state.mix[id]);
    range.setAttribute("aria-label", `${byId[id].name} volume`);
    let queued = false;
    range.addEventListener("input", () => {
      const v = Math.max(1, Number(range.value));
      state.mix[id] = v;
      state.lastVolume[id] = v;
      if (!queued) {
        queued = true;
        requestAnimationFrame(() => {
          queued = false;
          if (status.playing) engine.volume(id, state.mix[id]!);
        });
      }
    });
    range.addEventListener("change", () => save(state));
    row.append(name, range);
    box.append(row);
  }
}

const STOPS: { mode: StopMode; label: string }[] = [
  { mode: "alarm", label: "At my alarm" },
  { mode: "30", label: "30 min" },
  { mode: "60", label: "1 h" },
  { mode: "never", label: "Never" },
];

function renderStops(): void {
  const box = $("stops");
  if (!box.childElementCount) {
    for (const s of STOPS) {
      const b = document.createElement("button");
      b.className = "chip";
      b.setAttribute("role", "radio");
      b.dataset.mode = s.mode;
      b.textContent = s.label;
      b.addEventListener("click", () => {
        state.stop = s.mode;
        save(state);
        renderStops();
        renderHeader();
        if (session) restartTimer();
      });
      box.append(b);
    }
  }
  for (const b of box.querySelectorAll<HTMLButtonElement>(".chip")) {
    b.setAttribute("aria-checked", String(b.dataset.mode === state.stop));
  }
  const alarmMode = state.stop === "alarm";
  $("wake-row").hidden = !alarmMode || alarmAt !== null;
  const note = $("alarm-note");
  note.hidden = !alarmMode || alarmAt === null;
  if (alarmAt) {
    const tomorrow = new Date(alarmAt).getDate() !== new Date().getDate();
    note.textContent = `Your alarm: ${clock(alarmAt)}${tomorrow ? " tomorrow" : ""}. The sound fades out just before it.`;
  }
}

function renderStart(): void {
  $("start-label").textContent = session ? "Back to night screen" : "Start sleeping";
}

function renderMixer(): void {
  renderTiles();
  renderRows();
  renderStart();
}

async function toggleSound(id: SoundId): Promise<void> {
  if ((state.mix[id] ?? 0) > 0) {
    delete state.mix[id];
    save(state);
    renderMixer();
    await engine.volume(id, 0);
    if (!mixIds().length) endSession();
  } else {
    const v = state.lastVolume[id] ?? 60;
    state.mix[id] = v;
    state.lastVolume[id] = v;
    save(state);
    renderMixer();
    if (status.paused) await engine.resume();
    if (status.playing) await engine.volume(id, v);
    else await sendMix();
  }
  updateService();
}

async function loadMix(mix: Partial<Record<SoundId, number>>): Promise<void> {
  const before = mixIds();
  state.mix = { ...mix };
  for (const [id, v] of Object.entries(mix)) state.lastVolume[id as SoundId] = v;
  save(state);
  rowsKey = "";
  renderMixer();
  for (const id of before) if (!(id in mix)) await engine.volume(id, 0);
  if (status.paused) await engine.resume();
  await sendMix();
  updateService();
}

// ------------------------------------------------------------ saved mixes

function mixSummary(mix: Partial<Record<SoundId, number>>): string {
  return Object.keys(mix)
    .map((id) => byId[id as SoundId]?.name ?? id)
    .join(" + ");
}

function openSaved(): void {
  const box = document.createElement("div");
  const list = (items: { name: string; mix: Partial<Record<SoundId, number>> }[], removable: boolean) => {
    const ul = document.createElement("ul");
    ul.className = "mix-list";
    items.forEach((m, i) => {
      const li = document.createElement("li");
      li.className = "mix-item";
      const pick = document.createElement("button");
      pick.className = "pick";
      pick.innerHTML = `<strong></strong><small></small>`;
      pick.querySelector("strong")!.textContent = m.name;
      pick.querySelector("small")!.textContent = mixSummary(m.mix);
      pick.addEventListener("click", () => {
        closeSheet();
        loadMix(m.mix);
      });
      li.append(pick);
      if (removable) {
        const x = document.createElement("button");
        x.className = "remove";
        x.setAttribute("aria-label", `Delete ${m.name}`);
        x.textContent = "×";
        x.addEventListener("click", () => {
          state.saved.splice(i, 1);
          save(state);
          openSaved();
        });
        li.append(x);
      }
      ul.append(li);
    });
    return ul;
  };
  if (state.saved.length) {
    const h = document.createElement("div");
    h.className = "label sheet-section";
    h.textContent = "YOUR MIXES";
    box.append(h, list(state.saved, true));
  }
  const h2 = document.createElement("div");
  h2.className = "label sheet-section";
  h2.textContent = "TRY ONE";
  box.append(h2, list(PRESETS, false));
  openSheet("Mixes", box);
}

function openSaveMix(): void {
  const form = document.createElement("form");
  form.className = "name-form";
  const input = document.createElement("input");
  input.type = "text";
  input.maxLength = 40;
  input.value = `My mix ${state.saved.length + 1}`;
  input.setAttribute("aria-label", "Mix name");
  const btn = document.createElement("button");
  btn.className = "start";
  btn.type = "submit";
  btn.textContent = "Save";
  form.append(input, btn);
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    const name = input.value.trim() || `My mix ${state.saved.length + 1}`;
    state.saved.unshift({ name, mix: { ...state.mix } });
    state.saved = state.saved.slice(0, 20);
    save(state);
    closeSheet();
  });
  openSheet("Save this mix", form);
  input.select();
}

// ---------------------------------------------------------------- session

function restartTimer(): void {
  const stopAt = stopTime();
  const now = Date.now();
  session = { stopAt, total: stopAt ? stopAt - now : null, startedAt: now };
  engine.timer(stopAt ? (stopAt - now) / 1000 : null);
  updateService(true);
  renderNight();
}

async function startSleeping(): Promise<void> {
  if (session) {
    showNight(true);
    return;
  }
  if (!mixIds().length) {
    const grid = $("tiles");
    grid.classList.remove("nudge");
    void grid.offsetWidth;
    grid.classList.add("nudge");
    return;
  }
  if (!state.askedNotifications) {
    state.askedNotifications = true;
    save(state);
    askNotifications();
  }
  await refreshAlarm();
  if (!status.playing) await sendMix();
  else if (status.paused) await engine.resume();
  restartTimer();
  showNight(true);
}

/** Ask for a rating only in the daytime with nothing playing, never at bedtime. */
function maybeAskForRating(): void {
  const h = new Date().getHours();
  if (!status.playing && !session && h >= 8 && h < 20) askIfDue(3);
}

/** A night of sleep sounds: 20 minutes or more counts toward asking for a rating. */
function countNight(): void {
  if (session && Date.now() - session.startedAt >= 20 * 60_000) noteGoodMoment();
}

function endSession(): void {
  countNight();
  session = null;
  if (onNight) showNight(false);
  renderStart();
}

let lastServiceText = "";

/** Keep Android's playing notification in step with what is happening. */
function updateService(force = false): void {
  if (!status.playing) {
    if (lastServiceText) playbackService(false);
    lastServiceText = "";
    return;
  }
  let text = mixNames();
  if (status.paused) text = `Paused · ${text}`;
  else if (session?.stopAt) text += ` · stops at ${clock(session.stopAt)}`;
  if (text !== lastServiceText || force) {
    lastServiceText = text;
    playbackService(true, "Lull", text);
  }
}

function onStatus(): void {
  if (!status.playing && session) {
    countNight();
    session = null;
  }
  renderRows();
  renderStart();
  renderNight();
  updateService();
}

// ------------------------------------------------------------ night screen

let dimTimer = 0;
let nightTick = 0;
let readoutTimer = 0;

function showNight(show: boolean): void {
  onNight = show;
  $("night").hidden = !show;
  $("mixer").hidden = show;
  document.documentElement.classList.toggle("is-night", show);
  window.scrollTo(0, 0);
  if (show) {
    hideBanner();
    renderNight();
    clearInterval(nightTick);
    nightTick = window.setInterval(renderNight, 1000);
    wake();
  } else {
    clearInterval(nightTick);
    clearTimeout(dimTimer);
    $("night").classList.remove("dim");
    brightness(-1);
    showBannerAgain();
    renderMixer();
  }
}

/** Undim, then dim again after 10 quiet seconds. */
function wake(): void {
  const night = $("night");
  if (night.classList.contains("dim")) brightness(-1);
  night.classList.remove("dim");
  $("dim-hint").style.visibility = "visible";
  clearTimeout(dimTimer);
  dimTimer = window.setTimeout(() => {
    if (!onNight) return;
    night.classList.add("dim");
    $("dim-hint").style.visibility = "hidden";
    brightness(0.02);
  }, 10_000);
}

const ARC = 2 * Math.PI * 120;

function renderNight(): void {
  if (!onNight) return;
  const night = $("night");
  night.classList.toggle("paused", status.paused);
  $("icon-pause").hidden = status.paused;
  $("icon-play").hidden = !status.paused;
  $("night-play").setAttribute("aria-label", status.paused ? "Play" : "Pause");
  $("mix-names").textContent = mixNames();

  const now = Date.now();
  let progress = 1;
  const big = $("big-time");
  const sub = $("big-sub");
  const check = $("check-alarm-text");
  if (session?.stopAt && session.total) {
    const left = session.stopAt - now;
    big.textContent = hm(left);
    progress = Math.min(1, Math.max(0, 1 - left / session.total));
    if (state.stop === "alarm") {
      sub.textContent = `alarm at ${clock(session.stopAt)}`;
      check.textContent = alarmAt ? `Your ${clock(alarmAt)} alarm will still ring` : "Fades out slowly before your wake-up time";
    } else {
      sub.textContent = `stops at ${clock(session.stopAt)}`;
      check.textContent = "Fades out slowly at the end";
    }
  } else {
    big.textContent = new Date(now).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }).replace(/\s?[AP]M$/i, "");
    sub.textContent = "plays until you stop it";
    check.textContent = "Plays all night, until you stop it";
    progress = session ? 1 : 0;
  }
  const arc = $("ring-arc");
  arc.setAttribute("stroke-dasharray", `${(ARC * progress).toFixed(1)} ${ARC.toFixed(1)}`);
  const a = progress * 2 * Math.PI - Math.PI / 2;
  const dot = $("ring-dot");
  dot.setAttribute("cx", (130 + 120 * Math.cos(a)).toFixed(1));
  dot.setAttribute("cy", (130 + 120 * Math.sin(a)).toFixed(1));
  $("ring-svg").setAttribute("aria-label", `${big.textContent}, ${sub.textContent}`);
}

function nudgeVolume(delta: number): void {
  state.master = Math.max(5, Math.min(100, state.master + delta));
  save(state);
  engine.master(state.master);
  const r = $("volume-readout");
  r.textContent = `Volume ${state.master}%`;
  clearTimeout(readoutTimer);
  readoutTimer = window.setTimeout(() => (r.textContent = ""), 1800);
}

// ------------------------------------------------------------------ wiring

function wire(): void {
  $("open-saved").addEventListener("click", openSaved);
  $("save-mix").addEventListener("click", openSaveMix);
  $("play-toggle").addEventListener("click", async () => {
    if (status.playing && !status.paused) engine.pause();
    else if (status.playing) await engine.resume();
    else await sendMix();
  });
  $("start").addEventListener("click", startSleeping);
  const wakeInput = $<HTMLInputElement>("wake-time");
  wakeInput.value = state.wake;
  wakeInput.addEventListener("change", () => {
    if (!wakeInput.value) return;
    state.wake = wakeInput.value;
    save(state);
    renderHeader();
    if (session && state.stop === "alarm") restartTimer();
  });

  $("night-back").addEventListener("click", () => showNight(false));
  $("night").addEventListener("pointerdown", wake);
  $("night-play").addEventListener("click", async () => {
    if (status.paused) await engine.resume();
    else engine.pause();
  });
  $("quieter").addEventListener("click", () => nudgeVolume(-10));
  $("louder").addEventListener("click", () => nudgeVolume(10));

  on<Status>("lull-status", (s) => {
    status = s;
    onStatus();
  });
  on("lull-finished", () => {
    status = { playing: false, paused: false, elapsedSecs: 0, remainingSecs: null };
    endSession();
    onStatus();
    playbackService(false);
  });
  on<string>("lull-error", (e) => console.warn("audio", e));
  onNotificationStop(() => {
    engine.stop();
    endSession();
  });

  document.addEventListener("visibilitychange", () => {
    if (document.hidden) return;
    maybeAskForRating();
    engine.refresh();
    refreshAlarm();
    if (onNight) wake();
  });

  // Android back button / gesture: night screen → mixer.
  window.addEventListener("popstate", () => {
    if (onNight) showNight(false);
  });
}

// ------------------------------------------------------------------- start

buildTiles();
wire();
renderHeader();
renderStops();
renderMixer();
audioMode("playback");
setupChrome("#07080E", true);
refreshAlarm();
engine.refresh();
window.setTimeout(maybeAskForRating, 4000);
