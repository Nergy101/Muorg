<script setup lang="ts">
import { computed, onMounted, onUnmounted } from "vue";
import { storeToRefs } from "pinia";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { useCatalogStore } from "../../stores/catalog";
import { useSettingsStore } from "../../stores/settings";
import { back, forward, canBack, canForward, navigate, currentView, type ViewName } from "../../state/navigation";
import { openCommandPalette, toggleCommandPalette } from "../../state/commandPalette";
import { isLinux, modKeyCombo } from "../../utils/platform";
import { useDictation } from "@shared/composables/useDictation";
import { useAssistantStore } from "../../stores/assistant";
import { showToast } from "../../state/toast";
import ProfileBadge from "./ProfileBadge.vue";

const store = useCatalogStore();
const settings = useSettingsStore();
const assistant = useAssistantStore();
const { searchQuery } = storeToRefs(store);
const { theme } = storeToRefs(settings);

/** Labs → "Enable AI features" + Needle: robot assistant button in the search bar. */
const needleEnabled = computed(() => settings.labsAiEnabled && settings.labsNeedleEnabled);
/** Labs → "Enable AI features" + Whistle: dictation mic button in the search bar.
 *  Hidden on Linux, where mic access is disabled. */
const whistleEnabled = computed(
  () => settings.labsAiEnabled && settings.labsWhistleEnabled && !isLinux(),
);

/** Dictation appends the transcript to the search query. */
const dictation = useDictation(
  (text) => {
    store.setSearchQuery(searchQuery.value ? `${searchQuery.value} ${text}` : text);
  },
  { toast: showToast, warn: (m) => showToast(m, 6000) },
);

function onSearchInput(e: Event) {
  const q = (e.target as HTMLInputElement).value;
  store.setSearchQuery(q);
  if (q.trim()) navigate({ name: "search" });
}

function onKeydown(e: KeyboardEvent) {
  // mod+K opens the command palette (it used to focus this search field; the
  // palette's music search covers that and more). The palette button below is
  // the clickable fallback for environments where the combo is reserved.
  // Respect events a deeper handler already consumed, and ignore key repeat
  // (holding the combo must not flicker the palette open/closed).
  if (e.defaultPrevented || e.repeat) return;
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
    e.preventDefault();
    toggleCommandPalette();
  }
}

onMounted(() => document.addEventListener("keydown", onKeydown));
onUnmounted(() => document.removeEventListener("keydown", onKeydown));

// 3-switch display control (handover: Albums / List / Artists)
const DISPLAY_SWITCHES: { id: ViewName; icon: string; label: string }[] = [
  { id: "albums", icon: "disc", label: "Albums" },
  { id: "list", icon: "list", label: "List" },
  { id: "artists", icon: "user", label: "Artists" },
];
const DISPLAY_IDS = ["albums", "list", "artists"] as const;
const displayActive = computed(() => {
  // Only on the Library main pages — hidden on album/artist detail pages etc.
  const n = currentView.value.name;
  return (DISPLAY_IDS as readonly string[]).includes(n) ? n : null;
});

const isDark = () => {
  const t = theme.value;
  if (t === "dark" || t === "doom") return true;
  if (t === "light" || t === "orkish") return false;
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
};

function toggleTheme() {
  settings.setTheme(isDark() ? "light" : "dark");
}
</script>

<template>
  <header class="topbar">
    <button type="button" class="topbar-pill-btn" :disabled="!canBack" aria-label="Back" @click="back()">
      <FeatherIcon name="chevron-left" class="h-4 w-4" />
    </button>
    <button type="button" class="topbar-pill-btn" :disabled="!canForward" aria-label="Forward" @click="forward()">
      <FeatherIcon name="chevron-right" class="h-4 w-4" />
    </button>

    <div class="topbar-search-wrap">
      <FeatherIcon name="search" class="topbar-search-icon h-4 w-4" />
      <input
        class="topbar-search"
        type="text"
        placeholder="Search tracks, albums, artists…"
        :value="searchQuery"
        @input="onSearchInput"
        @keydown.enter="settings.addSearch(searchQuery)"
      />
      <button
        v-if="searchQuery"
        type="button"
        class="topbar-search-clear"
        aria-label="Clear search"
        @click="store.setSearchQuery('')"
      >
        <FeatherIcon name="x" class="h-3.5 w-3.5" />
      </button>
      <!-- Dictation (Labs → Whistle): mic button on the search input. -->
      <button
        v-if="whistleEnabled"
        type="button"
        class="topbar-search-clear"
        :class="{ '!text-primary': dictation.recording.value }"
        aria-label="Dictation"
        :title="dictation.recording.value ? 'Listening — tap to stop' : 'Dictation'"
        @click="void dictation.toggle()"
      >
        <FeatherIcon name="microphone" class="h-3.5 w-3.5" />
      </button>
      <!-- AI assistant (Labs → Needle): robot button opens the chat overlay. -->
      <button
        v-if="needleEnabled"
        type="button"
        class="topbar-search-clear"
        aria-label="Muork AI assistant"
        title="Muork"
        @click="assistant.toggle()"
      >
        <FeatherIcon name="robot-happy" class="h-4 w-4" />
      </button>
    </div>

    <!-- Command palette: clickable fallback for the mod+K combo (reserved by
         some environments); the title shows the shortcut. -->
    <button
      type="button"
      class="topbar-pill-btn"
      :title="`Command palette (${modKeyCombo('K')})`"
      aria-label="Command palette"
      @click="openCommandPalette"
    >
      <FeatherIcon name="command" class="h-4 w-4" />
    </button>

    <!-- Display 3-switch: Albums / List / Artists (left of the theme switcher).
         Only on the Library pages. -->
    <div v-if="displayActive" class="seg-switch" role="group" aria-label="Display mode">
      <button
        v-for="s in DISPLAY_SWITCHES"
        :key="s.id"
        type="button"
        :class="{ active: displayActive === s.id }"
        :title="s.label"
        :aria-label="s.label"
        :aria-pressed="displayActive === s.id"
        @click="navigate({ name: s.id })"
      >
        <FeatherIcon :name="s.icon" class="h-4 w-4" />
      </button>
    </div>

    <!-- NER-326: active listening profile in the navigation bar. -->
    <ProfileBadge />

    <button type="button" class="topbar-pill-btn" :title="isDark() ? 'Switch to light theme' : 'Switch to dark theme'" @click="toggleTheme">
      <FeatherIcon :name="isDark() ? 'sun' : 'moon'" class="h-4 w-4" />
    </button>
  </header>
</template>
