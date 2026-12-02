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
