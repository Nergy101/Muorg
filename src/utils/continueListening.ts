import type { PlaybackState } from "../api/types";

/** Matching the existing player position-save cadence. */
export const CONTINUE_LISTENING_PUBLISH_INTERVAL_MS = 5000;
export const CONTINUE_LISTENING_POLL_INTERVAL_MS = 15000;
/** A paused handoff remains useful for a day; the server prunes after 7 days. */
export const CONTINUE_LISTENING_STALE_AFTER_MS = 24 * 60 * 60 * 1000;
/** Opt-out/logout is best-effort and must not wait forever on a dead server. */
export const CONTINUE_LISTENING_CLEAR_TIMEOUT_MS = 3000;
/** Matches the server's Unicode-scalar device_name limit. */
export const CONTINUE_LISTENING_DEVICE_NAME_MAX_CHARS = 128;

export function clampDeviceName(value: string): string {
  return [...value.trim()].slice(0, CONTINUE_LISTENING_DEVICE_NAME_MAX_CHARS).join("");
}

/** Resolve true on success, false on error/timeout; the operation may finish late. */
export async function waitForBestEffort(
  operation: Promise<unknown>,
  timeoutMs = CONTINUE_LISTENING_CLEAR_TIMEOUT_MS,
): Promise<boolean> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<false>((resolve) => {
    timer = setTimeout(() => resolve(false), timeoutMs);
  });
  try {
    return await Promise.race([
      operation.then(() => true, () => false),
      timeout,
    ]);
  } finally {
    if (timer) clearTimeout(timer);
  }
}

export interface KeyValueStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

function randomUuid(): string {
  if (typeof globalThis.crypto?.randomUUID === "function") {
    return globalThis.crypto.randomUUID();
  }
  const bytes = new Uint8Array(16);
  if (typeof globalThis.crypto?.getRandomValues === "function") {
    globalThis.crypto.getRandomValues(bytes);
  } else {
    // Old WebViews without crypto still get an RFC-4122-shaped unique id. The
    // id is an installation label, not an authentication credential.
    for (let i = 0; i < bytes.length; i++) bytes[i] = Math.floor(Math.random() * 256);
  }
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = [...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("");
  return [
    hex.slice(0, 8),
    hex.slice(8, 12),
    hex.slice(12, 16),
    hex.slice(16, 20),
    hex.slice(20, 32),
  ].join("-");
}

/** Return the persisted installation UUID, creating it once when absent. */
export function ensureDeviceId(storage: KeyValueStorage, key: string): string {
  try {
    const existing = storage.getItem(key)?.trim() ?? "";
    if (UUID_PATTERN.test(existing)) return existing;
    const created = randomUuid();
    storage.setItem(key, created);
    return created;
  } catch {
    // Storage can be denied in private modes. Playback still works for this
    // session; a later launch will make a best-effort persistent id again.
    return randomUuid();
  }
}

export function playbackContextKey(serverUrl: string, profileId: number): string {
  return `${serverUrl.replace(/\/$/, "")}#${profileId}`;
}

/** Local record of a remote state the user adopted or dismissed. */
export interface PlaybackMarker {
  /** Remote server stamp through which prompts are considered handled. */
  updatedAt: number;
  /** Local wall-clock time at which the action was recorded. */
  recordedAt: number;
}

export function readPlaybackMarker(
  storage: KeyValueStorage,
  key: string,
): PlaybackMarker | null {
  try {
    const raw = storage.getItem(key);
    if (!raw) return null;
    const value = JSON.parse(raw) as Partial<PlaybackMarker>;
    if (
      typeof value.updatedAt !== "number" ||
      !Number.isFinite(value.updatedAt) ||
      typeof value.recordedAt !== "number" ||
      !Number.isFinite(value.recordedAt)
    ) {
      return null;
    }
    return { updatedAt: value.updatedAt, recordedAt: value.recordedAt };
  } catch {
    return null;
  }
}

/** Record a high-water mark; an older action can never make a newer one reappear. */
export function writePlaybackMarker(
  storage: KeyValueStorage,
  key: string,
  state: Pick<PlaybackState, "updated_at">,
  recordedAt = Date.now(),
): PlaybackMarker {
  const previous = readPlaybackMarker(storage, key);
  const marker = {
    updatedAt: Math.max(previous?.updatedAt ?? 0, state.updated_at),
    recordedAt,
  };
  storage.setItem(key, JSON.stringify(marker));
  return marker;
}

export function handledThrough(
  adopted: PlaybackMarker | null,
  dismissed: PlaybackMarker | null,
): number {
  return Math.max(adopted?.updatedAt ?? 0, dismissed?.updatedAt ?? 0);
}

export interface OfferOptions {
  localDeviceId: string;
  hasActiveQueue: boolean;
  handledThrough: number;
  now?: number;
  staleAfterMs?: number;
}

/** Prompts are always explicit and are suppressed for all non-actionable states. */
export function shouldOfferPlaybackState(
  state: PlaybackState,
  options: OfferOptions,
): boolean {
  if (state.device_id === options.localDeviceId || options.hasActiveQueue) return false;
  if (!Number.isFinite(state.updated_at) || state.updated_at <= 0) return false;
  if (state.updated_at <= options.handledThrough) return false;
  const now = options.now ?? Date.now();
  const staleAfter = options.staleAfterMs ?? CONTINUE_LISTENING_STALE_AFTER_MS;
  return now < state.updated_at || now - state.updated_at <= staleAfter;
}

/** Total ordering used to discard late/out-of-order poll responses. */
export function comparePlaybackStates(a: PlaybackState, b: PlaybackState): number {
  if (a.updated_at !== b.updated_at) return a.updated_at - b.updated_at;
  if (a.device_id !== b.device_id) return a.device_id < b.device_id ? -1 : 1;
  if (a.track_id !== b.track_id) return a.track_id - b.track_id;
  if (a.queue_index !== b.queue_index) return a.queue_index - b.queue_index;
  return a.position_secs - b.position_secs;
}

export interface ResumeTrack {
  id: number;
  duration_secs?: number | null;
}

export interface ResolvedPlaybackResume<T extends ResumeTrack> {
  track: T;
  queue: T[];
  queueIds: number[];
  queueIndex: number;
  positionSecs: number;
}

/**
 * Validate a remote state against the fully loaded local catalog. Unknown
 * queue ids are dropped without disturbing order or duplicates, and the
 * current index is remapped around the gaps. The current track itself must
 * exist; otherwise there is no safe resume and the result is null.
 */
export function resolvePlaybackResume<T extends ResumeTrack>(
  state: PlaybackState,
  catalog: readonly T[],
): ResolvedPlaybackResume<T> | null {
  if (!Number.isFinite(state.position_secs) || state.position_secs < 0) return null;
  if (!Number.isInteger(state.queue_index)) return null;
  const byId = new Map(catalog.map((track) => [track.id, track]));
  const track = byId.get(state.track_id);
  if (!track) return null;

  const sourceIds = state.queue_ids.length > 0 ? state.queue_ids : [state.track_id];
  const sourceIndex = Math.max(0, Math.min(state.queue_index, sourceIds.length - 1));
  const queue: T[] = [];
  let queueIndex: number | null = null;
  sourceIds.forEach((id, index) => {
    const resolved = byId.get(id);
    if (!resolved) return;
    if (index === sourceIndex && id === state.track_id && queueIndex == null) {
      queueIndex = queue.length;
    }
    queue.push(resolved);
  });
  if (queueIndex == null) {
    const found = queue.findIndex((candidate) => candidate.id === state.track_id);
    if (found < 0) return null;
    queueIndex = found;
  }

  const duration = track.duration_secs;
  const positionSecs = typeof duration === "number" && Number.isFinite(duration) && duration >= 0
    ? Math.min(state.position_secs, duration)
    : state.position_secs;
  return {
    track,
    queue,
    queueIds: queue.map((candidate) => candidate.id),
    queueIndex,
    positionSecs,
  };
}
