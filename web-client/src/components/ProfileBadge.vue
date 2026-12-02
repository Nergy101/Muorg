<template>
  <!-- NER-326: the active listening profile. Renders nothing at all while
       only the default profile exists — the feature is invisible until a
       second profile is created. Once it is on, this badge makes the active
       profile obvious everywhere it is shown (desktop rail, mobile shell),
       and tapping it opens the profile switcher sheet. -->
  <button
    v-if="profilesStore.enabled && profilesStore.activeProfile"
    type="button"
    class="flex max-w-full items-center gap-1.5 rounded-full bg-primary/[0.15] px-2.5 py-1 text-label-sm text-primary transition-colors hover:bg-primary/25"
    :title="`Listening as ${profilesStore.activeProfile.name} — tap to switch profile`"
    :aria-label="`Listening as ${profilesStore.activeProfile.name}. Switch profile.`"
    aria-haspopup="dialog"
    @click="menuOpen = true"
  >
    <MageIcon name="user" class="h-3.5 w-3.5 shrink-0" />
    <span class="truncate">{{ profilesStore.activeProfile.name }}</span>
    <MageIcon name="chevron-down" class="h-3.5 w-3.5 shrink-0 opacity-70" />
  </button>

  <!-- Profile switcher: same bottom-sheet pattern as the genre filter menu. -->
  <BottomSheet :open="menuOpen" @close="menuOpen = false">
    <div :class="SHEET_LABEL">Listen as…</div>
    <button
      v-for="p in profilesStore.profiles"
      :key="p.id"
      type="button"
      :class="SHEET_ROW"
      role="menuitemradio"
      :aria-checked="p.id === profilesStore.activeProfileId"
      @click="select(p.id)"
    >
      <MageIcon name="user" class="h-5 w-5 shrink-0 text-on-surface-variant" />
      <span class="flex-1 truncate">{{ p.name }}</span>
      <MageIcon v-if="p.id === profilesStore.activeProfileId" name="check" class="h-5 w-5 shrink-0 text-primary" />
    </button>
    <div class="border-t border-outline/15" />
    <button type="button" :class="SHEET_ROW" @click="openProfileSettings">
      <MageIcon name="settings" class="h-5 w-5 shrink-0 text-on-surface-variant" />
      <span class="flex-1">Profile settings</span>
    </button>
    <div class="h-4" />
  </BottomSheet>
</template>

<script setup lang="ts">
import { ref } from "vue";
import MageIcon from "./MageIcon.vue";
import BottomSheet from "./BottomSheet.vue";
import { useRouter } from "vue-router";
import { useProfilesStore } from "../stores/profiles";

const SHEET_ROW = "flex h-14 w-full items-center gap-4 px-6 text-left text-body-lg text-on-surface";
const SHEET_LABEL = "px-6 pt-3 pb-1 text-label-sm uppercase tracking-[0.8px] text-primary";

const router = useRouter();
const profilesStore = useProfilesStore();

const menuOpen = ref(false);

function select(id: number): void {
  profilesStore.setActive(id);
  menuOpen.value = false;
}

function openProfileSettings(): void {
  menuOpen.value = false;
  void router.push({ name: "settings", hash: "#profiles" });
}
</script>
