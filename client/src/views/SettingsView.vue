<script setup lang="ts">
/**
 * Settings page, rebuilt after the web-client's settings screen: top links
 * (Reports / Library statistics) plus collapsible sections — Muorg Info,
 * Appearance (theme, accent, card style), Playback, Library, Export & Rockbox,
 * Smart Transform & Metadata Editing, Offline, Server, Development.
 */
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import { storeToRefs } from "pinia";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import GeneralPanel from "../components/modals/settings/GeneralPanel.vue";
import PlaybackPanel from "../components/modals/settings/PlaybackPanel.vue";
import TablePanel from "../components/modals/settings/TablePanel.vue";
import ExportsPanel from "../components/modals/settings/ExportsPanel.vue";
import SmartTransformPanel from "../components/modals/settings/SmartTransformPanel.vue";
import SmartSuggestionsPanel from "../components/modals/settings/SmartSuggestionsPanel.vue";
import ConnectionPanel from "../components/modals/settings/ConnectionPanel.vue";
import ProfilesPanel from "../components/modals/settings/ProfilesPanel.vue";
import KeyboardPanel from "../components/modals/settings/KeyboardPanel.vue";
import LabsPanel from "../components/modals/settings/LabsPanel.vue";
import { useSettingsStore, type AccentColor, type CardStyle, type ArtCorners } from "../stores/settings";
import { useCatalogStore } from "../stores/catalog";
import { navigate } from "../state/navigation";
import * as catalogApi from "../api/catalog";
import { api, getBackendMode, getServerUrl } from "../api/client";
import packageJson from "../../package.json";

const settings = useSettingsStore();
const store = useCatalogStore();
const { accentColor, cardStyle, artCorners, mixCardsFollowLayout, searchResultsFollowLayout, xmasMode } = storeToRefs(settings);

const ACCENTS: { id: AccentColor; color: string; label: string }[] = [
  { id: "dynamic", color: "conic-gradient(#5b7c32, #7d63b8, #b97a2a, #b84a4a, #3d8f85, #4a7fc1, #5b7c32)", label: "Dynamic (album art)" },
  { id: "green", color: "#5b7c32", label: "Green" },
  { id: "blue", color: "#4a7fc1", label: "Blue" },
  { id: "purple", color: "#7d63b8", label: "Purple" },
  { id: "orange", color: "#b97a2a", label: "Orange" },
  { id: "red", color: "#b84a4a", label: "Red" },
  { id: "teal", color: "#3d8f85", label: "Teal" },
];

const CARD_STYLES: { value: CardStyle; label: string }[] = [
  { value: "overlay", label: "Overlay on cover" },
  { value: "below", label: "Below in card" },
];

const ART_CORNERS: { value: ArtCorners; label: string }[] = [
  { value: "rounded", label: "Rounded corners" },
  { value: "square", label: "Square corners" },
];

const SECTIONS = [
  { id: "info", label: "Muorg Info", sub: "Version, install and app details", icon: "info" },
  { id: "server", label: "Connection", sub: "Server, local folders, device and library stats", icon: "server" },
  { id: "appearance", label: "Appearance", sub: "Theme, accent color and card layout", icon: "color-swatch" },
  { id: "playback", label: "Playback", sub: "Queue behavior, mini player and audio", icon: "play" },
  { id: "library", label: "Library", sub: "Sorting and result display", icon: "disc" },
  { id: "export", label: "Export & Rockbox", sub: "M3U playlist export and Rockbox-friendly covers", icon: "upload" },
  { id: "smart", label: "Smart Transform & Metadata Editing", sub: "Bulk rename, tag writing and path formats", icon: "edit-2" },
  { id: "offline", label: "Offline", sub: "Downloads and cache", icon: "download" },
  { id: "profiles", label: "Listening profiles", sub: "Separate play history and stats per profile", icon: "user" },
  { id: "labs", label: "Labs", sub: "Experimental on-device AI", icon: "zap" },
  { id: "keyboard", label: "Keyboard map", sub: "Shortcuts and key bindings", icon: "command" },
  { id: "dev", label: "Development", sub: "Links and diagnostics", icon: "wrench" },
] as const;

// All panels collapsed by default; remember which the user opened/closed.
const SECTIONS_KEY = "muorg-settings-sections";
function loadOpenSections(): Record<string, boolean> {
  try {
    const raw = window.localStorage.getItem(SECTIONS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    if (parsed && typeof parsed === "object") return parsed as Record<string, boolean>;
  } catch { /* ignore */ }
  return {};
}
const openSections = ref<Record<string, boolean>>(loadOpenSections());
function toggle(id: string) {
  openSections.value[id] = !openSections.value[id];
  try {
    window.localStorage.setItem(SECTIONS_KEY, JSON.stringify(openSections.value));
  } catch { /* ignore */ }
}

// Deep link: something (the "Listening as" badge menu) can ask for a section
// to be expanded and scrolled into view — e.g. the profiles section.
const { pendingSettingsSection } = storeToRefs(settings);
watch(pendingSettingsSection, async (section) => {
  if (!section) return;
  settings.setPendingSettingsSection(null);
  openSections.value[section] = true;
  try {
    window.localStorage.setItem(SECTIONS_KEY, JSON.stringify(openSections.value));
  } catch { /* ignore */ }
  await nextTick();
  document
    .getElementById(`settings-section-${section}`)
    ?.scrollIntoView({ behavior: "smooth", block: "start" });
});

const clearingCache = ref(false);
const cacheMsg = ref("");
async function clearCache() {
  clearingCache.value = true;
  cacheMsg.value = "";
  try {
    store.clearCoverCache();
    await catalogApi.clearCoverCacheDir();
    cacheMsg.value = "Cover cache cleared.";
    loadDevStats();
  } catch (e) {
    cacheMsg.value = e instanceof Error ? e.message : String(e);
  } finally {
    clearingCache.value = false;
  }
}

// Local server logs live in a `logs/` directory next to the server's database
// file (muorg-server writes muorg-server.YYYY-MM-DD.log there). The db path
// comes from the admin config endpoint; parent dir + "logs" is the log dir.
const logPath = ref<string | null>(null);
const logCopied = ref(false);
async function loadLogPath() {
  if (logPath.value) return;
  try {
    const sections = await api.getServerConfig();
    const storage = sections.find((s) => s.name === "storage");
    const dbPath = storage?.entries.find((e) => e.key === "db_path")?.value;
    if (dbPath) {
      const idx = Math.max(dbPath.lastIndexOf("/"), dbPath.lastIndexOf("\\"));
      const parent = idx > 0 ? dbPath.slice(0, idx) : dbPath;
      logPath.value = `${parent}${parent.endsWith("/") || parent.endsWith("\\") ? "" : "/"}logs`;
    }
  } catch { /* server offline or online mode — leave the placeholder */ }
}
async function copyLogPath() {
  if (!logPath.value) return;
  try {
    await navigator.clipboard.writeText(logPath.value);
    logCopied.value = true;
    setTimeout(() => (logCopied.value = false), 1500);
  } catch { /* clipboard denied */ }
}
loadLogPath();

// Server / sidecar diagnostics for the Development section.
const appVersion = packageJson.version;
const backendMode = getBackendMode();
const serverUrl = getServerUrl();
const serverHealth = ref<{ status: string; version: string } | null>(null);
const pingState = ref<"idle" | "pinging" | "ok" | "fail">("idle");
const pingMs = ref<number | null>(null);
async function loadServerHealth() {
  try {
    const h = await api.getAdminHealth();
    serverHealth.value = { status: h.status, version: h.version };
  } catch { /* offline or online mode without admin API */ }
}
async function pingServer() {
  pingState.value = "pinging";
  pingMs.value = null;
  const start = performance.now();
  try {
    await api.health();
    pingMs.value = Math.round(performance.now() - start);
    pingState.value = "ok";
  } catch {
    pingState.value = "fail";
  }
}
loadServerHealth();

// While the Development section is open, ping the server every 3s so the
// reachability readout stays live.
let pingInterval: ReturnType<typeof setInterval> | null = null;
watch(
  () => !!openSections.value.dev,
  (open) => {
    if (open) {
      void pingServer();
      pingInterval = setInterval(() => void pingServer(), 3000);
    } else if (pingInterval) {
      clearInterval(pingInterval);
      pingInterval = null;
    }
  },
);
onBeforeUnmount(() => {
  if (pingInterval) clearInterval(pingInterval);
});

/** Hard-refresh the desktop app window (re-runs the frontend, keeps the sidecar). */
function reloadApp() {
  window.location.reload();
}

// Cover cache + soft-deleted track stats for the Development section (local
// sidecar commands; unavailable in online mode — the UI degrades gracefully).
const cacheInfo = ref<{ dir: string; size_bytes: number; file_count: number } | null>(null);
const deletedInfo = ref<{ count: number; db_path: string } | null>(null);
async function loadDevStats() {
  try {
    cacheInfo.value = await catalogApi.getCoverCacheInfo();
  } catch { /* online mode */ }
  try {
    deletedInfo.value = await catalogApi.getDeletedTracksInfo();
  } catch { /* online mode */ }
}
loadDevStats();

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = bytes / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${v.toFixed(1)} ${units[i]}`;
}

const purging = ref(false);
const purgeMsg = ref("");
async function purgeDeleted() {
  purging.value = true;
  purgeMsg.value = "";
  try {
    await catalogApi.purgeDeletedTracks();
    purgeMsg.value = "Deleted tracks purged.";
    loadDevStats();
  } catch (e) {
    purgeMsg.value = e instanceof Error ? e.message : String(e);
  } finally {
    purging.value = false;
  }
}
</script>

<template>
  <div class="app-main-scroll">
    <div class="view-pad">
      <h1 class="view-title mb-5">Settings</h1>

      <!-- Top links -->
      <div class="mb-5 flex flex-col">
        <button type="button" class="flex items-center gap-3 py-2.5 text-left" @click="navigate({ name: 'reports' })">
          <span class="min-w-0 flex-1">
            <span class="block text-[15px] font-semibold text-on-surface">Reports</span>
            <span class="block text-xs text-on-surface-variant">Missing tags, duplicates and artwork</span>
          </span>
          <FeatherIcon name="chevron-right" class="h-4 w-4 text-on-surface-variant" />
        </button>
        <button type="button" class="flex items-center gap-3 py-2.5 text-left" @click="navigate({ name: 'stats' })">
          <span class="min-w-0 flex-1">
            <span class="block text-[15px] font-semibold text-on-surface">Library statistics</span>
            <span class="block text-xs text-on-surface-variant">Top artists, ratings and metadata health</span>
          </span>
          <FeatherIcon name="chevron-right" class="h-4 w-4 text-on-surface-variant" />
        </button>
        <button type="button" class="flex items-center gap-3 py-2.5 text-left" @click="navigate({ name: 'wrapped' })">
          <span class="min-w-0 flex-1">
            <span class="block text-[15px] font-semibold text-on-surface">See my Wrapped so far</span>
            <span class="block text-xs text-on-surface-variant">Your {{ new Date().getFullYear() }} in music — top tracks, streaks and listening habits</span>
          </span>
          <FeatherIcon name="chevron-right" class="h-4 w-4 text-on-surface-variant" />
        </button>
      </div>

      <!-- Collapsible sections -->
      <div class="flex flex-col gap-2.5">
        <div
          v-for="s in SECTIONS"
          :key="s.id"
          :id="`settings-section-${s.id}`"
          class="overflow-hidden rounded-2xl bg-surface"
        >
          <button
            type="button"
            class="flex w-full items-center gap-3 px-4 py-3 text-left"
            :aria-expanded="!!openSections[s.id]"
            @click="toggle(s.id)"
          >
            <FeatherIcon :name="s.icon" class="h-5 w-5 shrink-0 text-on-primary-container" />
            <span class="min-w-0 flex-1">
              <span class="block text-[14.5px] font-semibold text-on-surface">{{ s.label }}</span>
              <span class="block truncate text-xs text-on-surface-variant">{{ s.sub }}</span>
            </span>
            <FeatherIcon
              name="chevron-down"
              class="h-4 w-4 shrink-0 text-on-surface-variant transition-transform"
              :class="openSections[s.id] ? 'rotate-180' : ''"
            />
          </button>
          <div v-if="openSections[s.id]" class="border-t border-outline/15 px-4 py-4">
            <GeneralPanel v-if="s.id === 'info'" />
            <template v-else-if="s.id === 'appearance'">
              <h3 class="mb-2 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">X-mas styling</h3>
              <div class="mb-1 flex flex-wrap gap-2">
                <button
                  v-for="m in [{ id: 'auto', label: 'Auto (Dec 10 – Jan 10)' }, { id: 'on', label: 'Always on' }, { id: 'off', label: 'Off' }]"
                  :key="m.id"
                  type="button"
                  class="btn-outline !py-2"
                  :class="{ '!border-primary !text-on-primary-container': xmasMode === m.id }"
                  :aria-pressed="xmasMode === m.id"
                  @click="settings.setXmasMode(m.id as 'auto' | 'on' | 'off')"
                >
                  {{ m.label }}
                </button>
              </div>
              <p class="mb-4 text-xs text-on-surface-variant">Snowfall, corner tree and nav lights. Auto shows them during the festive window; Always on / Off are remembered.</p>
              <h3 class="mb-2 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">Theme</h3>
              <div class="mb-1 flex flex-wrap gap-2">
                <button
                  v-for="t in [{ id: 'auto', label: 'Auto', icon: 'monitor' }, { id: 'dark', label: 'Dark', icon: 'moon' }, { id: 'light', label: 'Light', icon: 'sun' }]"
                  :key="t.id"
                  type="button"
                  class="btn-outline !py-2"
                  :class="{ '!border-primary !text-on-primary-container': settings.theme === t.id }"
                  @click="settings.setTheme(t.id as 'auto' | 'dark' | 'light')"
                >
                  <FeatherIcon :name="t.icon" class="h-4 w-4" /> {{ t.label }}
                </button>
              </div>
              <h3 class="mb-2 mt-5 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">Accent</h3>
              <div class="flex flex-wrap items-center gap-3">
                <button
                  v-for="a in ACCENTS"
                  :key="a.id"
                  type="button"
                  class="flex items-center gap-2 rounded-full bg-surface-container px-3 py-1.5 text-xs text-on-surface hover:bg-surface-variant"
                  :class="{ '!ring-2 !ring-primary': accentColor === a.id }"
                  :title="a.label"
                  @click="settings.setAccentColor(a.id)"
                >
                  <span class="accent-swatch !h-4 !w-4" :class="{ active: accentColor === a.id }" :style="{ background: a.color }" />
                  {{ a.label }}
                </button>
              </div>
              <h3 class="mb-2 mt-5 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">Card layout</h3>
              <div class="flex flex-wrap gap-3">
                <button
                  v-for="opt in CARD_STYLES"
                  :key="opt.value"
                  type="button"
                  class="w-44 rounded-xl border-2 p-2 text-left transition-colors"
                  :class="cardStyle === opt.value ? 'border-primary bg-primary/10' : 'border-outline bg-surface hover:bg-surface-variant'"
                  @click="settings.setCardStyle(opt.value)"
                >
                  <!-- Preview: mini card mockup -->
                  <div class="relative mb-1.5 aspect-square w-full overflow-hidden rounded-lg bg-surface-variant">
                    <div class="absolute inset-0 bg-gradient-to-br from-stone-500/60 to-stone-700/60" />
                    <div
                      v-if="opt.value === 'overlay'"
                      class="absolute inset-x-0 bottom-0 h-8 bg-black/40 backdrop-blur-sm"
                    >
                      <div class="px-1.5 pt-1.5">
                        <div class="h-1.5 w-3/4 rounded bg-white/80" />
                        <div class="mt-0.5 h-1 w-1/2 rounded bg-white/50" />
                      </div>
                    </div>
                  </div>
                  <div v-if="opt.value === 'below'" class="mb-1.5 px-0.5">
                    <div class="h-1.5 w-3/4 rounded bg-on-surface/70" />
                    <div class="mt-0.5 h-1 w-1/2 rounded bg-on-surface-variant/60" />
                  </div>
                  <div class="flex items-center gap-1.5 text-xs font-medium text-on-surface">
                    <FeatherIcon v-if="cardStyle === opt.value" name="check-circle" class="h-3.5 w-3.5 text-primary" />
                    {{ opt.label }}
                  </div>
                </button>
              </div>

              <label class="mt-4 flex cursor-pointer items-center gap-2 text-sm text-on-surface">
                <input
                  type="checkbox"
                  class="rounded border-outline"
                  :checked="mixCardsFollowLayout"
                  @change="settings.setMixCardsFollowLayout(($event.target as HTMLInputElement).checked)"
                />
                Mix cards follow the card layout (off = always “Below in card”)
              </label>
              <label class="mt-2 flex cursor-pointer items-center gap-2 text-sm text-on-surface">
                <input
                  type="checkbox"
                  class="rounded border-outline"
                  :checked="searchResultsFollowLayout"
                  @change="settings.setSearchResultsFollowLayout(($event.target as HTMLInputElement).checked)"
                />
                Search results follow the card layout (off = always “Below in card”)
              </label>

              <h3 class="mb-2 mt-5 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">Album Art</h3>
              <div class="flex flex-wrap gap-3">
                <button
                  v-for="opt in ART_CORNERS"
                  :key="opt.value"
                  type="button"
                  class="w-36 rounded-xl border-2 p-2 text-left transition-colors"
                  :class="artCorners === opt.value ? 'border-primary bg-primary/10' : 'border-outline bg-surface hover:bg-surface-variant'"
                  @click="settings.setArtCorners(opt.value)"
                >
                  <div
                    class="mb-1.5 aspect-square w-full bg-gradient-to-br from-stone-500/60 to-stone-700/60"
                    :class="opt.value === 'square' ? '!rounded-none' : 'rounded-lg'"
                  />
                  <div class="flex items-center gap-1.5 text-xs font-medium text-on-surface">
                    <FeatherIcon v-if="artCorners === opt.value" name="check-circle" class="h-3.5 w-3.5 text-primary" />
                    {{ opt.label }}
                  </div>
                </button>
              </div>
            </template>
            <PlaybackPanel v-else-if="s.id === 'playback'" />
            <TablePanel v-else-if="s.id === 'library'" />
            <ExportsPanel v-else-if="s.id === 'export'" />
            <template v-else-if="s.id === 'smart'">
              <SmartTransformPanel />
              <SmartSuggestionsPanel />
            </template>
            <div v-else-if="s.id === 'offline'">
              <p class="mb-3 text-sm text-on-surface-variant">Covers are cached on disk and in memory.</p>
              <button type="button" class="btn-outline !py-2 !text-xs" :disabled="clearingCache" @click="clearCache">
                {{ clearingCache ? "Clearing…" : "Clear cover cache" }}
              </button>
              <p v-if="cacheMsg" class="mt-2 text-xs text-on-surface-variant">{{ cacheMsg }}</p>
            </div>
            <ConnectionPanel v-else-if="s.id === 'server'" />
            <ProfilesPanel v-else-if="s.id === 'profiles'" />
            <LabsPanel v-else-if="s.id === 'labs'" />
            <KeyboardPanel v-else-if="s.id === 'keyboard'" />
            <template v-else-if="s.id === 'dev'">
              <h3 class="mb-2 flex items-center gap-1.5 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">
                <FeatherIcon name="server" class="h-4 w-4" /> Server
              </h3>
              <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-xs text-on-surface-variant">
                <dt>App version</dt>
                <dd class="text-on-surface">v{{ appVersion }}</dd>
                <dt>Sidecar</dt>
                <dd class="text-on-surface">
                  {{ serverHealth ? `muorg-server v${serverHealth.version} (${serverHealth.status})` : "unknown" }}
                </dd>
                <dt>Backend</dt>
                <dd class="break-all text-on-surface">{{ backendMode }} · {{ serverUrl }}</dd>
                <dt>Reachability</dt>
                <dd class="flex items-center gap-2 text-on-surface">
                  <button type="button" class="btn-outline !py-1 !text-xs" :disabled="pingState === 'pinging'" @click="pingServer">
                    {{ pingState === "pinging" ? "Pinging…" : "Ping" }}
                  </button>
                  <span v-if="pingState === 'ok' && pingMs !== null" class="text-green-500">reachable in {{ pingMs }} ms</span>
                  <span v-else-if="pingState === 'fail'" class="text-red-400">unreachable</span>
                </dd>
                <dt>App</dt>
                <dd class="text-on-surface">
                  <button type="button" class="btn-outline !py-1 !text-xs" @click="reloadApp">
                    <FeatherIcon name="refresh-cw" class="h-3 w-3 shrink-0" />
                    Reload app window
                  </button>
                </dd>
              </dl>
              <h3 class="mb-2 mt-5 flex items-center gap-1.5 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">
                <FeatherIcon name="fingerprint" class="h-4 w-4" /> Logs
              </h3>
              <p class="break-all text-xs text-on-surface-variant">{{ logPath ?? "…" }}</p>
              <div v-if="logPath" class="mt-2 flex gap-2">
                <button
                  type="button"
                  class="btn-outline !py-1.5 !text-xs"
                  @click="copyLogPath"
                >
                  {{ logCopied ? "Copied!" : "Copy path" }}
                </button>
                <button
                  type="button"
                  class="btn-outline !py-1.5 !text-xs"
                  @click="catalogApi.openInFileManager(logPath!)"
                >
                  <FeatherIcon name="folder" class="h-3 w-3 shrink-0" />
                  Open in file manager
                </button>
              </div>
              <h3 class="mb-2 mt-5 flex items-center gap-1.5 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">
                <FeatherIcon name="database" class="h-4 w-4" /> Database cache
              </h3>
              <p v-if="cacheInfo" class="mb-2 text-xs text-on-surface-variant">
                {{ formatBytes(cacheInfo.size_bytes) }} in {{ cacheInfo.file_count }} files ·
                <span class="break-all">{{ cacheInfo.dir }}</span>
              </p>
              <div class="flex gap-2">
                <button type="button" class="btn-outline !py-2 !text-xs" :disabled="clearingCache" @click="clearCache">
                  {{ clearingCache ? "Clearing…" : "Clear cover cache" }}
                </button>
                <button
                  v-if="cacheInfo"
                  type="button"
                  class="btn-outline !py-2 !text-xs"
                  @click="catalogApi.openInFileManager(cacheInfo!.dir)"
                >
                  <FeatherIcon name="folder" class="h-3 w-3 shrink-0" />
                  Open in file manager
                </button>
              </div>
              <p v-if="cacheMsg" class="mt-2 text-xs text-on-surface-variant">{{ cacheMsg }}</p>
              <h3 class="mb-2 mt-5 flex items-center gap-1.5 text-[13px] font-bold uppercase tracking-wider text-on-surface-variant">
                <FeatherIcon name="trash-2" class="h-4 w-4" /> Removed tracks
              </h3>
              <p v-if="deletedInfo" class="mb-2 text-xs text-on-surface-variant">
                {{ deletedInfo.count }} soft-deleted track{{ deletedInfo.count === 1 ? "" : "s" }} ·
                <span class="break-all">{{ deletedInfo.db_path }}</span>
              </p>
              <p class="mb-2 text-sm text-on-surface-variant">
                Permanently delete tracks that were removed from disk (soft-deleted rows older than 30 days).
              </p>
              <div class="flex gap-2">
                <button type="button" class="btn-outline !py-2 !text-xs" :disabled="purging" @click="purgeDeleted">
                  {{ purging ? "Purging…" : "Purge deleted tracks" }}
                </button>
                <button
                  v-if="deletedInfo"
                  type="button"
                  class="btn-outline !py-2 !text-xs"
                  @click="catalogApi.openInFileManager(deletedInfo!.db_path)"
                >
                  <FeatherIcon name="folder" class="h-3 w-3 shrink-0" />
                  Open in file manager
                </button>
              </div>
              <p v-if="purgeMsg" class="mt-2 text-xs text-on-surface-variant">{{ purgeMsg }}</p>
            </template>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
