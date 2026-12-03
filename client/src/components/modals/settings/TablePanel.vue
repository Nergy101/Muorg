<script setup lang="ts">
/** Layout tab: table columns, density, and how grouped rows render. */
import { storeToRefs } from "pinia";
import { useCatalogStore } from "../../../stores/catalog";
import { useSettingsStore } from "../../../stores/settings";
import type { DefaultGroupBy, LibraryView, TableDensity } from "../../../stores/settings";
import FeatherIcon from "@shared/components/FeatherIcon.vue";

const store = useCatalogStore();
const settingsStore = useSettingsStore();
const {
  defaultGroupsExpanded,
  defaultGroupBy,
  libraryView,
  tableDensity,
  tableColAlbumArt,
  tableColYear,
  tableColDuration,
  tableColFormat,
  tableColPath,
  tableColRating,
  groupHeaderAlbumArt,
  groupHeaderAlbumArtForArtist,
  splitAlbumHeadersByArtist,
  hideAlbumArtColInAlbumGroups,
  hideGroupTrackCount,
} = storeToRefs(settingsStore);

const defaultGroupByOptions: {
  value: DefaultGroupBy;
  label: string;
  description: string;
}[] = [
  { value: "album", label: "By album", description: "Group tracks by album." },
  {
    value: "artist",
    label: "By artist",
    description: "Group tracks by artist.",
  },
  { value: "none", label: "No grouping", description: "Flat list, no groups." },
];

const tableDensityOptions: {
  value: TableDensity;
  label: string;
  description: string;
}[] = [
  {
    value: "comfortable",
    label: "Comfortable",
    description: "More spacing between rows; easier to scan.",
  },
  {
    value: "compact",
    label: "Compact",
    description: "Tighter rows; more tracks visible at once.",
  },
  {
    value: "spacious",
    label: "Spacious",
    description: "Album headers show a large cover; relaxed layout.",
  },
];


const libraryViewOptions: {
  value: LibraryView;
  label: string;
  description: string;
}[] = [
  { value: "albums", label: "By Album", description: "Library opens as a grid of album covers." },
  { value: "list", label: "Tracks (table view)", description: "Library opens as the flat track table." },
  { value: "artists", label: "By Artists", description: "Library opens as a grid of artists." },
];

function setDefaultGroupBy(value: DefaultGroupBy) {
  settingsStore.setDefaultGroupBy(value);
  // Mirror into the live table so the change is visible behind the modal.
  store.groupBy = value;
}

function setLibraryView(value: LibraryView) {
  settingsStore.setLibraryView(value);
}

function setDefaultGroupsExpanded(value: boolean) {
  settingsStore.setDefaultGroupsExpanded(value);
}
</script>

<template>
            <div class="space-y-3">
              <p
                class="flex items-center gap-2 text-xs font-semibold text-on-surface-variant"
              >
                <FeatherIcon
                  name="layout"
                  class="h-3.5 w-3.5 shrink-0 text-on-surface-variant"
                />
                Layout
              </p>

              <!-- 1: Main panel -->
              <div class="flex items-center gap-3 pt-1">
                <span class="shrink-0 text-[11px] font-semibold uppercase tracking-wide text-on-surface-variant">Main panel</span>
                <div class="flex-1 border-t border-outline/70"></div>
              </div>
              <div class="space-y-3">
                <div class="settings-section">
                  <p
                    class="mb-2 flex items-center gap-2 text-xs font-semibold text-on-surface-variant"
                  >
                    <FeatherIcon
                      name="layout"
                      class="h-3.5 w-3.5 shrink-0 text-on-surface-variant"
                    />
                    Library layout
                  </p>
                  <p class="mb-1.5 text-xs font-medium text-on-surface-variant">
                    Default Library view
                  </p>
                  <div class="flex flex-wrap gap-2">
                    <button
                      v-for="opt in libraryViewOptions"
                      :key="opt.value"
                      type="button"
                      class="flex min-w-0 flex-1 basis-[min(100%,12rem)] flex-col rounded-lg border px-3 py-2.5 text-left text-xs transition"
                      :class="
                        libraryView === opt.value
                          ? 'settings-option-card--active shadow-inner'
                          : 'border-outline bg-surface/60 hover:border-outline hover:bg-surface-container'
                      "
                      @click="setLibraryView(opt.value)"
                    >
                      <div class="min-w-0 flex-1">
                        <p class="font-medium text-on-surface">
                          {{ opt.label }}
                          <span
                            v-if="libraryView === opt.value"
                            class="ml-1 settings-option-badge rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide"
                          >
                            Active
                          </span>
                        </p>
                        <p class="mt-0.5 text-on-surface-variant">
                          {{ opt.description }}
                        </p>
                      </div>
                    </button>
                  </div>
                  <p class="mt-0.5 text-xs text-on-surface-variant">
                    Which view the Library nav item opens: album grid, track
                    table, or artist grid. You can still switch between them
                    with the Albums / List / Artists control in the top bar.
                  </p>
                </div>

                <div class="settings-section">
                  <p
                    class="mb-2 flex items-center gap-2 text-xs font-semibold text-on-surface-variant"
                  >
                    <FeatherIcon
                      name="layers"
                      class="h-3.5 w-3.5 shrink-0 text-on-surface-variant"
                    />
                    Track table grouping
                  </p>
                  <p class="mb-1.5 text-xs font-medium text-on-surface-variant">
                    Default grouping (track table view only)
                  </p>
                  <div class="flex flex-wrap gap-2">
                    <button
                      v-for="opt in defaultGroupByOptions"
                      :key="opt.value"
                      type="button"
                      class="flex min-w-0 flex-1 basis-[min(100%,12rem)] flex-col rounded-lg border px-3 py-2.5 text-left text-xs transition"
                      :class="
                        defaultGroupBy === opt.value
                          ? 'settings-option-card--active shadow-inner'
                          : 'border-outline bg-surface/60 hover:border-outline hover:bg-surface-container'
                      "
                      @click="setDefaultGroupBy(opt.value)"
                    >
                      <div class="min-w-0 flex-1">
                        <p class="font-medium text-on-surface">
                          {{ opt.label }}
                          <span
                            v-if="defaultGroupBy === opt.value"
                            class="ml-1 settings-option-badge rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide"
                          >
                            Active
                          </span>
                        </p>
                        <p class="mt-0.5 text-on-surface-variant">
                          {{ opt.description }}
                        </p>
                      </div>
                    </button>
                  </div>
                  <label
                    class="mt-2 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="defaultGroupsExpanded"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          setDefaultGroupsExpanded(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Expand groups by default
                  </label>
                  <p class="mt-0.5 text-xs text-on-surface-variant">
                    Only applies to the Library's track table view ("Tracks").
                    The album and artist views are always grouped and are not
                    affected by this setting.
                  </p>
                </div>

                <div class="settings-section">
                  <p
                    class="mb-2 flex items-center gap-2 text-xs font-semibold text-on-surface-variant"
                  >
                    <FeatherIcon
                      name="grid"
                      class="h-3.5 w-3.5 shrink-0 text-on-surface-variant"
                    />
                    Table density
                  </p>
                  <div class="flex flex-wrap gap-2">
                    <button
                      v-for="opt in tableDensityOptions"
                      :key="opt.value"
                      type="button"
                      class="flex min-w-0 flex-1 basis-[min(100%,12rem)] flex-col rounded-lg border px-3 py-2.5 text-left text-xs transition"
                      :class="
                        tableDensity === opt.value
                          ? 'settings-option-card--active shadow-inner'
                          : 'border-outline bg-surface/60 hover:border-outline hover:bg-surface-container'
                      "
                      @click="settingsStore.setTableDensity(opt.value)"
                    >
                      <div class="min-w-0 flex-1">
                        <p class="font-semibold text-on-surface">
                          {{ opt.label }}
                          <span
                            v-if="tableDensity === opt.value"
                            class="ml-1 settings-option-badge rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide"
                          >
                            Active
                          </span>
                        </p>
                        <p class="mt-0.5 text-[11px] text-on-surface-variant">
                          {{ opt.description }}
                        </p>
                      </div>
                    </button>
                  </div>
                </div>

                <div class="settings-section">
                  <p
                    class="mb-1 flex items-center gap-2 text-xs font-semibold text-on-surface-variant"
                  >
                    <FeatherIcon
                      name="image"
                      class="h-3.5 w-3.5 shrink-0 text-on-surface-variant"
                    />
                    Group header album art
                  </p>
                  <label
                    class="flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="groupHeaderAlbumArt"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setGroupHeaderAlbumArt(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Show album art in Album group headers
                  </label>
                  <label
                    class="mt-2 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="groupHeaderAlbumArtForArtist"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setGroupHeaderAlbumArtForArtist(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Show album art in Artist group headers
                  </label>
                  <label
                    class="mt-2 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="splitAlbumHeadersByArtist"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setSplitAlbumHeadersByArtist(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Split album headers by artist
                  </label>
                  <p class="mt-0.5 text-xs text-on-surface-variant">
                    When off, albums with the same name are merged into one group regardless of artist.
                  </p>
                  <label
                    class="mt-2 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="hideGroupTrackCount"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setHideGroupTrackCount(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Hide track count in headers
                  </label>
                  <label
                    class="mt-2 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="hideAlbumArtColInAlbumGroups"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setHideAlbumArtColInAlbumGroups(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Hide album art column when grouped by Album
                  </label>
                </div>
                <div class="settings-section">
                  <p
                    class="mb-1 flex items-center gap-2 text-xs font-semibold text-on-surface-variant"
                  >
                    <FeatherIcon
                      name="columns"
                      class="h-3.5 w-3.5 shrink-0 text-on-surface-variant"
                    />
                    Table columns
                  </p>
                  <label
                    class="flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="tableColAlbumArt"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setTableColAlbumArt(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Show album art
                  </label>
                  <label
                    class="mt-1 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="tableColRating"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setTableColRating(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Show rating
                  </label>
                  <label
                    class="mt-1 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="tableColYear"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setTableColYear(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Show year
                  </label>
                  <label
                    class="mt-1 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="tableColDuration"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setTableColDuration(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Show duration
                  </label>
                  <label
                    class="mt-1 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="tableColFormat"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setTableColFormat(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Show file format
                  </label>
                  <label
                    class="mt-1 flex cursor-pointer items-center gap-2 text-xs font-medium text-on-surface-variant"
                  >
                    <input
                      type="checkbox"
                      :checked="tableColPath"
                      class="rounded border-outline"
                      @change="
                        (e) =>
                          settingsStore.setTableColPath(
                            (e.target as HTMLInputElement).checked,
                          )
                      "
                    />
                    Show file path
                  </label>
                </div>
              </div>
            </div>

</template>
