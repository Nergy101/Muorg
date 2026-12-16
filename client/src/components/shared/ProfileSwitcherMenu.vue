<script setup lang="ts">
import { ref } from "vue";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import { useProfilesStore } from "../../stores/profiles";
import { useClampedMenuPosition } from "../../composables/useClampedMenuPosition";

/**
 * The "Listening as …" badge's menu: every profile with a check on the active
 * one, plus a "Profile settings" entry that routes to the profiles section of
 * the settings view. Closing uses the overlay pattern from PlaylistContextMenu
 * (a fixed backdrop that eats click + contextmenu) rather than document-level
 * listeners, which is what makes it reliable inside the WKWebView shell.
 */
const props = defineProps<{ x: number; y: number }>();
const emit = defineEmits<{ (e: "close"): void; (e: "open-settings"): void }>();

const menuRef = ref<HTMLElement | null>(null);
const { style: menuStyle } = useClampedMenuPosition(() => ({ x: props.x, y: props.y }), menuRef, () => true);

const profilesStore = useProfilesStore();

function select(id: number) {
  profilesStore.setActive(id);
  emit("close");
}

function openSettings() {
  emit("open-settings");
  emit("close");
}
</script>

<template>
  <Teleport to="body">
    <div
      ref="menuRef"
      class="fixed z-[300] min-w-[180px] rounded-lg border border-outline bg-surface-container py-1 shadow-xl"
      :style="menuStyle"
      role="menu"
      aria-label="Listen as"
      @click.stop
      @contextmenu.stop
    >
      <p class="px-3 pb-1 pt-2 text-[11px] font-semibold uppercase tracking-wider text-on-surface-variant">Listen as…</p>
      <button
        v-for="p in profilesStore.profiles"
        :key="p.id"
        type="button"
        role="menuitemradio"
        :aria-checked="p.id === profilesStore.activeProfileId"
        class="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-on-surface hover:bg-surface-variant hover:text-on-primary"
        @click="select(p.id)"
      >
        <FeatherIcon name="user" class="h-4 w-4 shrink-0 text-on-surface-variant" />
        <span class="min-w-0 flex-1 truncate">{{ p.name }}</span>
        <FeatherIcon v-if="p.id === profilesStore.activeProfileId" name="check" class="h-4 w-4 shrink-0 text-primary" />
      </button>
      <div class="my-1 border-t border-outline" />
      <button
        type="button"
        role="menuitem"
        class="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-on-surface hover:bg-surface-variant hover:text-on-primary"
        @click="openSettings"
      >
        <FeatherIcon name="settings" class="h-4 w-4 shrink-0 text-on-surface-variant" /> Profile settings
      </button>
    </div>

    <!-- Backdrop: any click or right-click outside closes the menu -->
    <div class="fixed inset-0 z-[299]" @click="emit('close')" @contextmenu.prevent="emit('close')" />
  </Teleport>
</template>
