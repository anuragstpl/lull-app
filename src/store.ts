// Everything Lull remembers lives in localStorage on the device.
import type { SoundId } from "./sounds";

export type StopMode = "alarm" | "30" | "60" | "never";

export interface SavedMix {
  name: string;
  mix: Partial<Record<SoundId, number>>;
}

export interface State {
  /** Sounds in the mix and their volume, 0..100. */
  mix: Partial<Record<SoundId, number>>;
  /** Last volume used for each sound, so turning one back on restores it. */
  lastVolume: Partial<Record<SoundId, number>>;
  /** Overall volume, 0..100 (night screen − / + buttons). */
  master: number;
  stop: StopMode;
  /** Wake-up time used when the phone's alarm can't be read, "HH:MM". */
  wake: string;
  saved: SavedMix[];
  askedNotifications: boolean;
}

const KEY = "lull.v1";

export function defaults(): State {
  return {
    mix: {},
    lastVolume: {},
    master: 80,
    stop: "alarm",
    wake: "06:30",
    saved: [],
    askedNotifications: false,
  };
}

export function load(): State {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return defaults();
    return { ...defaults(), ...JSON.parse(raw) };
  } catch {
    return defaults();
  }
}

export function save(s: State): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(s));
  } catch {
    /* storage full or unavailable: nothing to do */
  }
}
