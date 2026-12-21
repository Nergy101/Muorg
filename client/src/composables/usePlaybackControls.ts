import { computed } from "vue";
import { storeToRefs } from "pinia";
import { useCatalogStore } from "../stores/catalog";
import { useSettingsStore } from "../stores/settings";

/** Shared transport decisions for the mini-player and the expanded player. */
export function usePlaybackControls() {
  const store = useCatalogStore();
  const settingsStore = useSettingsStore();
  const { shuffle } = storeToRefs(settingsStore);

  const currentTrack = computed(() => {
    const selected = store.selectedTracks;
    if (selected.length === 1) return selected[0];
    if (store.currentPlayingTrackId == null) return null;
    return store.tracks.find((track) => track.id === store.currentPlayingTrackId) ?? null;
  });

  function getNextTrack(forAutoAdvance = false) {
    return store.getNextPlaybackTrack(forAutoAdvance);
  }

  function getPreviousTrack() {
    return store.getPreviousPlaybackTrack();
  }

  function playNext(forAutoAdvance = false) {
    return store.playNextPlaybackTrack(forAutoAdvance);
  }

  function playPrevious() {
    return store.playPreviousPlaybackTrack();
  }

  function toggleShuffle() {
    store.setShuffleEnabled(!settingsStore.shuffle);
  }

  return {
    currentTrack,
    shuffle,
    getNextTrack,
    getPreviousTrack,
    playNext,
    playPrevious,
    toggleShuffle,
  };
}
