<script setup lang="ts">
/**
 * Connection tab: local sidecar vs remote server, and the credentials for it.
 *
 * Switching backend reloads the whole catalog, so every step reports its own
 * failure — a half-applied switch is worse than a refused one.
 */
import { computed, onMounted, ref } from "vue";
import { storeToRefs } from "pinia";
import {
  getBackendMode,
  getOnlineServerUrl, setOnlineServerUrl, getOnlineApiKey, setOnlineApiKey,
} from "../../../api/client";
import * as catalogApi from "../../../api/catalog";
import { useCatalogStore } from "../../../stores/catalog";
import { usePlaylistStore } from "../../../stores/playlists";
import { useSettingsStore } from "../../../stores/settings";
import { useProfilesStore } from "../../../stores/profiles";
import { useScansStore } from "../../../stores/scans";
import { useContinueListeningStore } from "../../../stores/continueListening";
import FeatherIcon from "@shared/components/FeatherIcon.vue";
import {
  SCAN_INTERVAL_OPTIONS,
  SCAN_INHERIT_VALUE,
  scanIntervalLabel,
  scanResultLabel,
} from "@shared/utils/scanPresentation";
import { open } from "@tauri-apps/plugin-dialog";

const store = useCatalogStore();
const playlistStore = usePlaylistStore();
const settingsStore = useSettingsStore();
const profilesStore = useProfilesStore();
const scans = useScansStore();
const continueListening = useContinueListeningStore();
const continueListeningSaving = ref(false);
const { roots, tracks, loading, loadingMore, totalTracks } = storeToRefs(store);
/** True while catalog pages are still streaming in (per-folder counts are still climbing). */
const catalogIncomplete = computed(() => loading.value || loadingMore.value);
const { backendMode } = storeToRefs(settingsStore);
const isLocal = computed(() => backendMode.value === "local");

const connMode = ref<"local" | "online">(getBackendMode());
const connOnlineUrl = ref(getOnlineServerUrl());
const connOnlineApiKey = ref(getOnlineApiKey());
const connOnlineApiKeyVisible = ref(false);
const connStatus = ref<"idle" | "saving" | "ok" | "error">("idle");
const connError = ref("");

async function toggleContinueListening() {
  continueListeningSaving.value = true;
  try {
    await continueListening.setEnabled(!settingsStore.continueListeningEnabled);
  } finally {
    continueListeningSaving.value = false;
  }
}

async function applyAndReload() {
  connStatus.value = "saving";
  connError.value = "";
  libStats.value = null; // never show the previous source's stats under the new mode
  const previousMode = getBackendMode();
  if (connMode.value === "online") {
    const url = connOnlineUrl.value.trim();
    const key = connOnlineApiKey.value.trim();
    // Never switch to Online without a real URL — getServerUrl() would fall
    // back to the local sidecar and show local folders as "server folders".
    if (!url || !key) {
      connStatus.value = "error";
      connError.value = "Enter the server URL and API key first.";
      connMode.value = previousMode;
      return;
    }
    setOnlineServerUrl(url);
    setOnlineApiKey(key);
  }
  settingsStore.setBackendMode(connMode.value);
  // Q32: the queue and selection hold track ids from the other catalog.
  if (connMode.value !== previousMode) store.clearQueueAndSelection();

  await store.loadRoots();
  if (store.error) { connStatus.value = "error"; connError.value = store.error; return; }
  await store.loadTracks();
  if (store.error) { connStatus.value = "error"; connError.value = store.error; return; }
  await playlistStore.loadPlaylists();
  if (playlistStore.error) { connStatus.value = "error"; connError.value = playlistStore.error; return; }
  await loadLibStats();
  await scans.load();

  // NER-326: profiles are server-specific. After connecting to a server with
  // more than one profile, ask which one to listen as (remembered per server).
  profilesStore.bindContext();
  await profilesStore.refresh();
  if (connMode.value === "online" && profilesStore.enabled && !profilesStore.hasStoredChoice()) {
    profilePickerVisible.value = true;
  }

  connStatus.value = "ok";
}

async function switchMode(mode: "local" | "online") {
  connMode.value = mode;
  connStatus.value = "idle";
  connError.value = "";
  // Local needs no credentials — apply immediately. Online applies right away
  // too when URL + key are already known (stored or just typed); otherwise it
  // stays pending until "Save & reload" so a half-entered server is never used.
  if (mode === "local" || (connOnlineUrl.value.trim() && connOnlineApiKey.value.trim())) {
    await applyAndReload();
  }
}

const refreshStatus = ref<"idle" | "loading" | "ok" | "error">("idle");
const refreshError = ref("");

// NER-326: connect-time profile choice for servers with multiple profiles.
const profilePickerVisible = ref(false);
function chooseProfile(id: number) {
  profilesStore.setActive(id);
  profilePickerVisible.value = false;
}

async function refreshFromServer() {
  refreshStatus.value = "loading";
  refreshError.value = "";
  store.clearCoverCache();
  await store.loadRoots();
  if (store.error) { refreshStatus.value = "error"; refreshError.value = store.error; return; }
  await store.loadTracks();
  if (store.error) { refreshStatus.value = "error"; refreshError.value = store.error; return; }
  await playlistStore.loadPlaylists();
  if (playlistStore.error) { refreshStatus.value = "error"; refreshError.value = playlistStore.error; return; }
  await loadLibStats();
  await scans.load();
  refreshStatus.value = "ok";
}

// ── Folders list (local add/remove; scheduling and history on both backends) ──
function pathNorm(p: string): string {
  return p.replace(/\\/g, "/").replace(/\/+$/, "") || "/";
}

const sortedRoots = computed(() =>
  [...roots.value].sort((a, b) => {
    const nameA = a.split(/[/\\]/).pop() || a;
    const nameB = b.split(/[/\\]/).pop() || b;
    return nameA.localeCompare(nameB, undefined, { sensitivity: "base" });
  }),
);

/** Track count per folder, derived from the loaded catalog (same as the sidebar). */
const trackCountByRoot = computed(() => {
  const out: Record<string, number> = {};
  for (const r of roots.value) out[r] = 0;
  const normRoots = roots.value.map((r) => pathNorm(r));
  for (const t of tracks.value) {
    const tNorm = pathNorm(t.path);
    for (let i = 0; i < normRoots.length; i++) {
      if (tNorm === normRoots[i] || tNorm.startsWith(normRoots[i] + "/")) {
        out[roots.value[i]] += 1;
        break;
      }
    }
  }
  return out;
});

async function handleAddFolder() {
  const selected = await open({ directory: true, multiple: true });
  if (!selected) return;
  const paths = Array.isArray(selected) ? selected : [selected];
  if (!paths.length) return;
  try {
    if (paths.length === 1) await store.addFolder(paths[0]);
    else await store.addFolders(paths);
    await playlistStore.loadPlaylists();
    await scans.load();
  } catch { /* error shown in store */ }
}

async function handleRescan(rootPath: string) {
  try {
    await store.rescan(rootPath);
    await playlistStore.loadPlaylists();
    await scans.load();
  } catch { /* error shown in store */ }
}

async function handleInterval(rootPath: string, event: Event) {
  const value = Number((event.target as HTMLSelectElement).value);
  if (!Number.isFinite(value) || (value < 0 && value !== SCAN_INHERIT_VALUE)) return;
  try {
    if (value === SCAN_INHERIT_VALUE) {
      await scans.clearInterval(rootPath);
    } else {
      await scans.setInterval(rootPath, value);
    }
  } catch { /* error shown in the scan store */ }
}

async function handleRetry(rootPath: string) {
  try {
    const result = await scans.retry(rootPath);
    if (result) {
      await store.loadTracks();
      await playlistStore.loadPlaylists();
    }
  } catch { /* error shown in the scan store */ }
}

async function handleRemoveFolder(rootPath: string) {
  if (!confirm(`Remove "${rootPath.split(/[/\\]/).pop() || rootPath}" from library? Files on disk are not deleted.`)) return;
  try {
    await store.removeFolder(rootPath);
    await playlistStore.loadPlaylists();
    await scans.load();
  } catch { /* error shown in store */ }
}

// ── Library stats ────────────────────────────────────────────────────────────
const libStats = ref<catalogApi.LibraryStats | null>(null);

async function loadLibStats() {
  try {
    libStats.value = await catalogApi.getStats();
  } catch {
    libStats.value = null;
  }
}

function fmtDuration(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  return h > 0 ? `${h}h ${m}m` : `${m}m`;
}

onMounted(async () => {
  await store.loadRoots();
  await loadLibStats();
  await scans.load();
});
</script>

<template>
          <div class="w-full space-y-4">
            <p class="flex items-center gap-2 text-xs font-semibold text-on-surface-variant">
              <FeatherIcon name="wifi" class="h-3.5 w-3.5 shrink-0 text-on-surface-variant" />
              Connection Type
            </p>

            <!-- Local / Online segmented control -->
            <div class="flex rounded-lg border border-outline bg-surface/60 p-0.5 text-xs font-medium">
              <button
                type="button"
                class="flex-1 rounded-md px-4 py-1.5 transition-colors"
                :class="connMode === 'local' ? 'bg-surface-variant text-on-surface shadow-sm' : 'text-on-surface-variant hover:text-on-surface'"
                @click="switchMode('local')"
              >
                Local
              </button>
              <button
                type="button"
                class="flex-1 rounded-md px-4 py-1.5 transition-colors"
                :class="connMode === 'online' ? 'bg-surface-variant text-on-surface shadow-sm' : 'text-on-surface-variant hover:text-on-surface'"
                @click="switchMode('online')"
              >
                Online
              </button>
            </div>

            <!-- Local: no config needed -->
            <p v-if="connMode === 'local'" class="text-[11px] text-on-surface-variant leading-relaxed">
              Connects to MuorgServer running on this machine. No configuration needed.
            </p>

            <!-- Online fields -->
            <div v-else class="settings-section space-y-3">
              <div>
                <label class="mb-1 block text-xs font-medium text-on-surface-variant">Server URL</label>
                <input
                  v-model="connOnlineUrl"
                  type="url"
                  placeholder="https://muorg.example.com"
                  class="w-full rounded border border-outline bg-surface px-3 py-1.5 text-xs text-on-surface placeholder-on-surface-variant focus:border-outline focus:outline-none"
                  @input="connStatus = 'idle'"
                />
              </div>
              <div>
                <label class="mb-1 block text-xs font-medium text-on-surface-variant">API Key</label>
                <div class="flex items-center gap-2">
                  <input
                    v-model="connOnlineApiKey"
                    :type="connOnlineApiKeyVisible ? 'text' : 'password'"
                    placeholder="Enter API key"
                    class="flex-1 rounded border border-outline bg-surface px-3 py-1.5 text-xs text-on-surface placeholder-on-surface-variant focus:border-outline focus:outline-none"
                    @input="connStatus = 'idle'"
                  />
                  <button
                    type="button"
                    class="rounded border border-outline bg-surface-container px-2 py-1.5 text-on-surface-variant hover:bg-surface-variant"
                    @click="connOnlineApiKeyVisible = !connOnlineApiKeyVisible"
                  >
                    <FeatherIcon :name="connOnlineApiKeyVisible ? 'eye-off' : 'eye'" class="h-3.5 w-3.5" />
                  </button>
                </div>
                <p class="mt-1 text-[11px] text-on-surface-variant">Folders are managed on the server; scan intervals and history are shown below</p>
              </div>
            </div>

            <!-- Continue Listening is a live-online-only opt-in. -->
            <div v-if="!isLocal" class="settings-section space-y-2">
              <div class="flex items-center justify-between gap-3">
                <div class="min-w-0 flex-1">
                  <p class="text-xs font-medium text-on-surface">Continue Listening on other devices</p>
                  <p class="mt-0.5 text-[11px] leading-relaxed text-on-surface-variant">
                    Share your current track and queue while online. Nothing plays without an explicit Resume.
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-label="Continue Listening on other devices"
                  :aria-checked="settingsStore.continueListeningEnabled"
                  :disabled="continueListeningSaving || !continueListening.online"
                  class="flex h-6 w-11 shrink-0 items-center rounded-full px-0.5 transition-colors disabled:opacity-50"
                  :class="settingsStore.continueListeningEnabled ? 'bg-primary' : 'bg-surface-variant'"
                  @click="toggleContinueListening"
                >
                  <span
                    class="block h-5 w-5 rounded-full bg-white transition-transform"
                    :class="settingsStore.continueListeningEnabled ? 'translate-x-5' : 'translate-x-0'"
                  />
                </button>
              </div>
              <p v-if="!continueListening.online" class="text-[11px] text-on-surface-variant">
                Save a server URL and API key before opting in. Local mode always keeps this feature inert.
              </p>
            </div>

            <!-- Folders: local add/remove; scheduling and history on both backends -->
            <div class="settings-section space-y-2">
              <div class="flex items-center justify-between gap-2">
                <p class="flex items-center gap-2 text-xs font-semibold text-on-surface-variant">
                  <FeatherIcon name="folder" class="h-3.5 w-3.5 shrink-0 text-on-surface-variant" />
                  {{ isLocal ? "Local folders" : "Online folders" }}
                  <span v-if="roots.length" class="font-normal">({{ roots.length }})</span>
                </p>
                <button
                  v-if="isLocal"
                  type="button"
                  class="flex items-center gap-1.5 rounded border border-outline bg-surface-variant px-2 py-1 text-[11px] text-on-surface hover:bg-surface-container"
                  @click="handleAddFolder"
                >
                  <FeatherIcon name="folder-plus" class="h-3.5 w-3.5 text-on-surface-variant" />
                  Add folder
                </button>
              </div>
              <p class="text-[11px] leading-relaxed text-on-surface-variant">
                Automatic rescan default: {{ scanIntervalLabel(scans.globalIntervalSecs) }}.
                Server default inherits it; a saved choice overrides it, and Off is an explicit opt-out.
              </p>
              <p v-if="scans.error" class="text-[11px] text-red-400">{{ scans.error }}</p>
              <ul v-if="roots.length" class="space-y-2">
                <li
                  v-for="root in sortedRoots"
                  :key="root"
                  class="space-y-2 rounded border border-outline bg-surface-container/50 px-2 py-2"
                >
                  <div class="flex items-center gap-1">
                    <span class="min-w-0 flex-1 truncate font-mono text-[11px] text-on-surface" :title="root">
                      {{ root }}
                    </span>
                    <span class="shrink-0 text-[11px] tabular-nums text-on-surface-variant">
                      <template v-if="catalogIncomplete">{{ (trackCountByRoot[root] ?? 0).toLocaleString() }} / {{ totalTracks.toLocaleString() }}</template>
                      <template v-else>{{ (trackCountByRoot[root] ?? 0).toLocaleString() }} tracks</template>
                    </span>
                    <button
                      type="button"
                      class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded text-on-surface-variant hover:bg-surface-variant hover:text-on-surface"
                      aria-label="Rescan folder"
                      title="Rescan folder"
                      @click="handleRescan(root)"
                    >
                      <FeatherIcon name="refresh-cw" class="h-3.5 w-3.5" />
                    </button>
                    <template v-if="isLocal">
                      <button
                        type="button"
                        class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded text-on-surface-variant hover:bg-surface-variant hover:text-on-surface"
                        :class="{ 'opacity-50': store.isRootHidden(root) }"
                        :aria-label="store.isRootHidden(root) ? 'Show folder in table' : 'Hide folder from table'"
                        :title="store.isRootHidden(root) ? 'Show in table' : 'Hide from table'"
                        @click="store.toggleRootVisibility(root)"
                      >
                        <FeatherIcon v-if="!store.isRootHidden(root)" name="eye" class="h-3.5 w-3.5" />
                        <FeatherIcon v-else name="eye-off" class="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded text-on-surface-variant hover:bg-red-600 hover:text-white"
                        aria-label="Remove from library"
                        title="Remove from library"
                        @click="handleRemoveFolder(root)"
                      >
                        <FeatherIcon name="x" class="h-3.5 w-3.5" />
                      </button>
                    </template>
                  </div>

                  <div class="flex flex-wrap items-center gap-2 text-[11px] text-on-surface-variant">
                    <label class="flex items-center gap-1.5">
                      <span>Auto rescan</span>
                      <select
                        :value="scans.hasExplicitPref(root) ? scans.intervalFor(root) : SCAN_INHERIT_VALUE"
                        :aria-label="`Automatic rescan interval for ${root}`"
                        :disabled="scans.savingPrefRoot === root"
                        class="rounded border border-outline bg-surface px-1.5 py-1 text-[11px] text-on-surface disabled:opacity-50"
                        @change="handleInterval(root, $event)"
                      >
                        <option v-for="option in SCAN_INTERVAL_OPTIONS" :key="option.value" :value="option.value">
                          {{ option.label }}
                        </option>
                      </select>
                    </label>
                    <span v-if="scans.savingPrefRoot === root">Saving…</span>
                    <button
                      v-if="scans.canRetry(root)"
                      type="button"
                      class="rounded border border-red-400 px-2 py-1 text-red-400 disabled:opacity-50"
                      :disabled="scans.retryingRun !== null"
                      @click="handleRetry(root)"
                    >
                      {{ scans.retryingRun === scans.latestRun(root)?.id ? "Retrying…" : "Retry" }}
                    </button>
                  </div>
                  <p class="text-[11px] text-on-surface-variant">
                    Last result: {{ scanResultLabel(scans.latestRun(root)) }}
                  </p>
                  <p v-if="scans.latestRun(root)?.error" class="break-words text-[11px] text-red-400">
                    {{ scans.latestRun(root)?.error }}
                  </p>
                  <div
                    v-if="scans.latestRun(root)?.failures.length"
                    class="max-h-28 space-y-1 overflow-y-auto rounded bg-red-400/10 p-2 text-[11px] text-red-400"
                  >
                    <p v-for="(failure, index) in scans.latestRun(root)?.failures" :key="index" class="break-all">
                      <span class="font-medium">{{ failure.path }}</span>: {{ failure.error }}
                    </p>
                  </div>
                </li>
              </ul>
              <p v-else class="text-[11px] text-on-surface-variant">
                {{ isLocal ? "No folders configured yet — add one to build your library." : "No folders loaded from the server." }}
              </p>
            </div>

            <!-- Library stats -->
            <div v-if="libStats" class="settings-section">
              <p class="mb-1 flex items-center gap-2 text-xs font-semibold text-on-surface-variant">
                <FeatherIcon name="bar-chart-2" class="h-3.5 w-3.5 shrink-0 text-on-surface-variant" />
                Library stats
              </p>
              <p class="text-[11px] tabular-nums text-on-surface-variant">
                <span class="font-semibold text-on-surface">{{ libStats.track_count.toLocaleString() }}</span> tracks ·
                <span class="font-semibold text-on-surface">{{ libStats.artist_count.toLocaleString() }}</span> artists ·
                <span class="font-semibold text-on-surface">{{ libStats.album_count.toLocaleString() }}</span> albums ·
                {{ fmtDuration(libStats.total_duration_secs) }}
              </p>
            </div>

            <!-- NER-326: this server has multiple listening profiles — pick one.
                 The choice is stored per server URL. -->
            <div v-if="profilePickerVisible" class="settings-section space-y-2 rounded-lg border border-primary/40 bg-primary/10 p-3">
              <p class="text-xs font-semibold text-on-surface">Which profile are you listening as?</p>
              <p class="text-[11px] text-on-surface-variant">The server has multiple profiles. You can change this later under Listening profiles.</p>
              <div class="flex flex-col gap-1">
                <button
                  v-for="p in profilesStore.profiles"
                  :key="p.id"
                  type="button"
                  class="flex items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs transition-colors hover:bg-surface-variant/60"
                  :class="p.id === profilesStore.activeProfileId ? 'text-primary' : 'text-on-surface'"
                  @click="chooseProfile(p.id)"
                >
                  <FeatherIcon name="user" class="h-3.5 w-3.5" />
                  <span class="truncate">{{ p.name }}</span>
                  <span v-if="p.is_default" class="text-[10px] text-on-surface-variant">(default)</span>
                </button>
              </div>
            </div>

            <!-- Q19: device name, reported with every play recorded to the server -->
            <div class="settings-section space-y-3">
              <div>
                <label class="mb-1 block text-xs font-medium text-on-surface-variant">Device name</label>
                <input
                  :value="settingsStore.deviceName"
                  type="text"
                  autocomplete="off"
                  spellcheck="false"
                  maxlength="128"
                  aria-label="Device name"
                  placeholder="Muorg on macOS"
                  class="w-full rounded border border-outline bg-surface px-3 py-1.5 text-xs text-on-surface placeholder-on-surface-variant focus:border-outline focus:outline-none"
                  @change="settingsStore.setDeviceName(($event.target as HTMLInputElement).value)"
                />
                <p class="mt-1 text-[11px] text-on-surface-variant">Shown in play history on the server</p>
              </div>
            </div>

            <!-- Actions -->
            <div class="flex items-center gap-3">
              <button
                type="button"
                class="settings-action-btn rounded px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                :disabled="connStatus === 'saving'"
                @click="applyAndReload"
              >
                {{ connStatus === 'saving' ? 'Connecting…' : 'Save & reload' }}
              </button>
              <span v-if="connStatus === 'ok'" class="flex items-center gap-1.5 text-xs text-green-400">
                <FeatherIcon name="check-circle" class="h-3.5 w-3.5" /> Connected
              </span>
              <span v-if="connStatus === 'error'" class="flex items-center gap-1.5 text-xs text-red-400">
                <FeatherIcon name="x-circle" class="h-3.5 w-3.5" /> {{ connError || 'Failed' }}
              </span>
            </div>

            <!-- Refresh (online only — local mode rescans folders individually instead) -->
            <div v-if="connMode === 'online'" class="flex items-center gap-3">
              <button
                type="button"
                class="settings-action-btn rounded px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                :disabled="refreshStatus === 'loading'"
                @click="refreshFromServer"
              >
                <span class="flex items-center gap-1.5">
                  <FeatherIcon :name="refreshStatus === 'loading' ? 'loader' : 'refresh-cw'" class="h-3 w-3" :class="refreshStatus === 'loading' ? 'animate-spin' : ''" />
                  {{ refreshStatus === 'loading' ? 'Refreshing…' : 'Refresh data from server' }}
                </span>
              </button>
              <span v-if="refreshStatus === 'ok'" class="flex items-center gap-1.5 text-xs text-green-400">
                <FeatherIcon name="check-circle" class="h-3.5 w-3.5" /> Done
              </span>
              <span v-if="refreshStatus === 'error'" class="flex items-center gap-1.5 text-xs text-red-400">
                <FeatherIcon name="x-circle" class="h-3.5 w-3.5" /> {{ refreshError || 'Failed' }}
              </span>
            </div>

            <!-- Q25: settings live in a per-device file and are not synced. -->
            <p class="text-[11px] text-on-surface-variant leading-relaxed">
              Settings are kept per device and do not sync through the server.
            </p>
          </div>
</template>
