/** The player's volume and mute, kept on the device so a reload or the next episode starts where you left it. */
const VOLUME_KEY = "nanime-volume-v1";

export interface VolumePreference {
  readonly volume: number;
  readonly muted: boolean;
}

const DEFAULT_VOLUME: VolumePreference = { volume: 1, muted: false };

function parseVolume(value: unknown): VolumePreference {
  if (typeof value !== "object" || value === null || !("volume" in value) || !("muted" in value)) {
    return DEFAULT_VOLUME;
  }
  const { volume, muted } = value;
  return typeof volume === "number" && volume >= 0 && volume <= 1 && typeof muted === "boolean"
    ? { volume, muted }
    : DEFAULT_VOLUME;
}

export function loadVolume(): VolumePreference {
  try {
    const stored = globalThis.localStorage.getItem(VOLUME_KEY);
    return stored === null ? DEFAULT_VOLUME : parseVolume(JSON.parse(stored));
  } catch {
    return DEFAULT_VOLUME;
  }
}

export function saveVolume(preference: VolumePreference): void {
  try {
    globalThis.localStorage.setItem(VOLUME_KEY, JSON.stringify(preference));
  } catch {
    // Storage may be off; the current page keeps the volume anyway.
  }
}
