import { ref } from "vue";

/**
 * Registry for the playback <audio> element, so non-component code (e.g. the
 * Muork assistant's pause/resume/stop/next/previous actions) can control
 * playback. PlayerBar registers its element here on mount.
 */
export const playerAudioEl = ref<HTMLAudioElement | null>(null);

export function registerPlayerAudioElement(el: HTMLAudioElement | null): void {
  playerAudioEl.value = el;
}

/** A single explicit paused-resume request consumed by PlayerBar's track loader. */
export interface PendingPausedResume {
  trackId: number;
  positionSecs: number;
  nonce: number;
}

export interface PendingPausedResumeHandle {
  request: PendingPausedResume;
  /** Resolves true only after the matching track lands paused at the offset. */
  done: Promise<boolean>;
}

export const pendingPausedResume = ref<PendingPausedResume | null>(null);
/** Nonce whose explicit local paused resume owns the audio element, including after success. */
export const pausedResumeCastGuard = ref<number | null>(null);
export const PAUSED_RESUME_TIMEOUT_MS = 10_000;

let nextResumeNonce = 0;
const resumeCompletions = new Map<number, (applied: boolean) => void>();
const resumeTimeouts = new Map<number, ReturnType<typeof setTimeout>>();

function settleResume(nonce: number, applied: boolean): void {
  const timeout = resumeTimeouts.get(nonce);
  if (timeout) clearTimeout(timeout);
  resumeTimeouts.delete(nonce);
  if (!applied && pausedResumeCastGuard.value === nonce) pausedResumeCastGuard.value = null;
  const resolve = resumeCompletions.get(nonce);
  resumeCompletions.delete(nonce);
  resolve?.(applied);
}

/** Arm a nonce-guarded request, cancelling any older request exactly once. */
export function requestPausedResume(trackId: number, positionSecs: number): PendingPausedResumeHandle {
  const previous = pendingPausedResume.value;
  if (previous) {
    pendingPausedResume.value = null;
    settleResume(previous.nonce, false);
  }

  const nonce = ++nextResumeNonce;
  const request = { trackId, positionSecs, nonce };
  let resolve!: (applied: boolean) => void;
  const done = new Promise<boolean>((r) => { resolve = r; });
  resumeCompletions.set(nonce, resolve);
  resumeTimeouts.set(nonce, setTimeout(() => cancelPendingPausedResume(nonce), PAUSED_RESUME_TIMEOUT_MS));
  pausedResumeCastGuard.value = nonce;
  pendingPausedResume.value = request;
  return { request, done };
}

export function matchesPendingPausedResume(trackId: number, nonce: number): boolean {
  const request = pendingPausedResume.value;
  return request?.trackId === trackId && request.nonce === nonce;
}

/** Clear only the matching request; an old async load cannot clear a newer one. */
export function settlePendingPausedResume(trackId: number, nonce: number, applied: boolean): boolean {
  if (!matchesPendingPausedResume(trackId, nonce)) return false;
  pendingPausedResume.value = null;
  settleResume(nonce, applied);
  return true;
}

export function cancelPendingPausedResume(nonce?: number): void {
  const request = pendingPausedResume.value;
  if (request && (nonce == null || request.nonce === nonce)) {
    pendingPausedResume.value = null;
    settleResume(request.nonce, false);
    return;
  }
  // A successful request retains its guard after pendingPausedResume clears.
  // Explicit transport/cast actions and teardown release that retained guard.
  if (nonce == null || pausedResumeCastGuard.value === nonce) pausedResumeCastGuard.value = null;
}
