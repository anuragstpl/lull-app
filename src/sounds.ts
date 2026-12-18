// The nine sounds, in the order of the grid. Ids match the Rust engine's SoundId.
export type SoundId = "rain" | "fan" | "brown" | "ocean" | "thunder" | "fire" | "train" | "forest" | "pink";

export interface SoundInfo {
  id: SoundId;
  name: string;
  /** SVG path for the tile icon (24×24, stroked). */
  icon: string;
}

export const SOUNDS: SoundInfo[] = [
  { id: "rain", name: "Rain", icon: "M7 15a4 4 0 1 1 1-7.9A5 5 0 0 1 18 9a3 3 0 0 1 0 6zM8 19l-1 2M12 19l-1 2M16 19l-1 2" },
  { id: "fan", name: "Fan", icon: "M12 10c0-4 1-7 4-7s2 5-2 7M14 13c4 0 7 1 7 4s-5 2-7-2M10 13c-2 4-6 5-7 3s2-6 7-3M12 12h0" },
  { id: "brown", name: "Brown noise", icon: "M2 12c2-6 4-6 6 0s4 6 6 0 4-6 6 0" },
  { id: "ocean", name: "Ocean", icon: "M2 10c3-3 5 3 8 0s5 3 8 0 3 0 4 0M2 16c3-3 5 3 8 0s5 3 8 0 3 0 4 0" },
  { id: "thunder", name: "Thunder", icon: "M7 14a4 4 0 1 1 1-7.9A5 5 0 0 1 18 8a3 3 0 0 1 0 6M13 12l-3 5h4l-3 5" },
  { id: "fire", name: "Fireplace", icon: "M12 3c1 4 6 6 6 11a6 6 0 0 1-12 0c0-3 2-5 3-6 0 3 2 4 3 4 0-4-1-6 0-9z" },
  { id: "train", name: "Night train", icon: "M8 3h8a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H8a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3zM5 10h14M8 21l2-4M16 21l-2-4" },
  { id: "forest", name: "Forest", icon: "M12 3l5 8h-3l4 6H6l4-6H7zM12 17v4" },
  { id: "pink", name: "Pink noise", icon: "M2 12c1.5-4 3-4 4.5 0s3 4 4.5 0 3-4 4.5 0 3 4 4.5 0" },
];

export const byId = Object.fromEntries(SOUNDS.map((s) => [s.id, s])) as Record<SoundId, SoundInfo>;

/** Ready-made mixes shown above the user's own. */
export const PRESETS: { name: string; mix: Partial<Record<SoundId, number>> }[] = [
  { name: "Rainy night", mix: { rain: 70, fan: 40 } },
  { name: "Ocean drift", mix: { ocean: 75, brown: 30 } },
  { name: "Cabin in the woods", mix: { fire: 65, forest: 45 } },
  { name: "Storm passing", mix: { rain: 60, thunder: 55 } },
  { name: "Sleeper car", mix: { train: 70, rain: 25 } },
  { name: "Deep focus", mix: { brown: 70 } },
];
