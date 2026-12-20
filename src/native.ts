// Thin wrappers around the Rust commands and the mobilekit plugin, so the
// screens also run in a plain browser (npm run dev) for quick design work.
import { addPluginListener, invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { BANNER_AD_UNIT } from "./ads";

export const inApp = isTauri();
const ua = navigator.userAgent;
export const platform: "android" | "ios" | "desktop" = /Android/i.test(ua)
  ? "android"
  : /iPhone|iPad|iPod/i.test(ua)
    ? "ios"
    : "desktop";
export const onMobile = inApp && platform !== "desktop";

export interface Layout {
  top: number;
  bottom: number;
  banner: number;
}

export function call<T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inApp) return Promise.reject(new Error("not running inside the app"));
  return invoke<T>(cmd, args);
}

export function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  if (!inApp) return Promise.resolve(() => {});
  return listen<T>(event, (e) => cb(e.payload));
}

function kit<T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!onMobile) return Promise.reject(new Error("mobile only"));
  return invoke<T>(`plugin:mobilekit|${cmd}`, args);
}

/** Show the bottom banner and keep CSS variables in step with bars and banner. */
export async function setupChrome(bannerColor: string, darkBars: boolean): Promise<void> {
  const apply = (l: Layout) => {
    const s = document.documentElement.style;
    s.setProperty("--top", `${l.top}px`);
    s.setProperty("--bottom", `${l.bottom}px`);
    s.setProperty("--banner", `${l.banner}px`);
  };
  if (!onMobile) {
    document.documentElement.classList.add("browser");
    return;
  }
  document.documentElement.style.setProperty("--banner", "0px");
  await addPluginListener<Layout>("mobilekit", "layout", apply).catch((e) => console.warn("layout listener", e));
  apply(await kit<Layout>("get_layout"));
  await kit("set_system_bars", { dark: darkBars }).catch(() => {});
  const adUnitId = platform === "ios" ? BANNER_AD_UNIT.ios : BANNER_AD_UNIT.android;
  bannerArgs = { adUnitId, background: bannerColor };
  try {
    apply(await kit<Layout>("show_banner", { adUnitId, background: bannerColor }));
  } catch (e) {
    console.warn("banner", e);
  }
}

export function keepAwake(on: boolean): void {
  kit("keep_awake", { on }).catch(() => {});
}

export function audioMode(mode: "playback" | "record"): Promise<void> {
  return platform === "ios" ? kit("set_audio_mode", { mode }).catch(() => {}) : Promise.resolve();
}

// ------------------------------------------------------------- Lull helpers

/** Android: run the playing notification/service so sound continues with the screen off. */
export function playbackService(on: boolean, title = "Lull", text = ""): void {
  if (!onMobile) return;
  if (on) kit("start_playback", { title, text }).catch((e) => console.warn("playback service", e));
  else kit("stop_playback").catch(() => {});
}

/** Epoch ms of the next alarm in the phone's clock app (Android only), or null. */
export async function nextAlarm(): Promise<number | null> {
  if (!onMobile) return null;
  try {
    const r = await kit<{ at?: number | null }>("next_alarm");
    return typeof r.at === "number" && r.at > Date.now() ? r.at : null;
  } catch {
    return null;
  }
}

/** 0..1 dims the screen for this app; -1 hands brightness back to the system. */
export function brightness(level: number): void {
  kit("set_brightness", { level }).catch(() => {});
}

export function askNotifications(): void {
  kit("ask_notifications").catch(() => {});
}

export function onNotificationStop(cb: () => void): void {
  if (!onMobile) return;
  addPluginListener("mobilekit", "notificationStop", cb).catch(() => {});
}

export function hideBanner(): void {
  kit<Layout>("hide_banner")
    .then((l) => document.documentElement.style.setProperty("--banner", `${l.banner}px`))
    .catch(() => {});
}

let bannerArgs: { adUnitId: string; background: string } | null = null;

export function showBannerAgain(): void {
  if (!bannerArgs) return;
  kit<Layout>("show_banner", bannerArgs)
    .then((l) => document.documentElement.style.setProperty("--banner", `${l.banner}px`))
    .catch(() => {});
}

export function setSystemBarsDark(dark: boolean): void {
  kit("set_system_bars", { dark }).catch(() => {});
}

/** Ask Google Play / the App Store for its rating card. The store decides whether it shows. */
export function requestReview(): void {
  kit("request_review").catch(() => {});
}
