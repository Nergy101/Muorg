<template>
  <!-- NER-326: the active listening profile in the top navigation bar. Renders
       nothing while the current library context has only the default profile.
       Clicking opens the profile switcher menu (switch profile / settings). -->
  <button
    v-if="profilesStore.enabled && profilesStore.activeProfile"
    type="button"
    class="flex max-w-40 items-center gap-1.5 rounded-full bg-primary/15 px-2.5 py-1 text-xs font-medium text-primary transition-colors hover:bg-primary/25"
    :title="`Listening as ${profilesStore.activeProfile.name} — click to switch profile`"
    :aria-label="`Listening as ${profilesStore.activeProfile.name}. Switch profile.`"
    aria-haspopup="menu"
    @click="onClick"
  >
    <FeatherIcon name="user" class="h-3.5 w-3.5 shrink-0" />
    <span class="truncate">{{ profilesStore.activeProfile.name }}</span>
  </button>

  <ProfileSwitcherMenu
    v-if="menuOpen"
    :x="menuX"
    :y="menuY"
    @close="menuOpen = false"
    @open-settings="goToProfileSettings"
  />
</template>

<script setup lang="ts">
import { ref } from "vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import ProfileSwitcherMenu from "../shared/ProfileSwitcherMenu.vue";
import { useProfilesStore } from "../../stores/profiles";
import { useSettingsStore } from "../../stores/settings";
import { navigate } from "../../state/navigation";

const profilesStore = useProfilesStore();
const settingsStore = useSettingsStore();

const menuOpen = ref(false);
const menuX = ref(0);
const menuY = ref(0);

function onClick(e: MouseEvent) {
  // Keep the menu inside the viewport horizontally.
  menuX.value = Math.min(e.clientX, window.innerWidth - 200);
  menuY.value = e.clientY + 6;
  menuOpen.value = true;
}

function goToProfileSettings() {
  settingsStore.setPendingSettingsSection("profiles");
  navigate({ name: "settings" });
}
</script>
