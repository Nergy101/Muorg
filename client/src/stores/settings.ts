import { defineStore } from "pinia";
import { readTextFile, writeTextFile, BaseDirectory } from "@tauri-apps/plugin-fs";
import { parse as parseYaml, stringify as stringifyYaml } from "yaml";
import { getBackendMode, setBackendMode as writeBackendMode } from "../api/client";
import type { SearchHistoryEntry } from "../types";
import { isLinux } from "../utils/platform";
import { getXmasMode, setXmasMode as applyXmasMode, type XmasMode } from "../xmas";
import { clampDeviceName, ensureDeviceId, type KeyValueStorage } from "@shared/utils/continueListening";

export type ThemeId = "dark" | "light" | "doom" | "orkish" | "auto";

/** Accent presets plus "dynamic" (recolor to the playing album's art). */
export type AccentColor = "dynamic" | "green" | "blue" | "purple" | "orange" | "red" | "teal";

export type DefaultGroupBy = "none" | "artist" | "album";

/** Which Library main view the sidebar "Library" item opens: album grid,
 *  track table, or artist grid. */
export type LibraryView = "albums" | "list" | "artists";

export type TableDensity = "comfortable" | "compact" | "spacious";


export type ReplayGainMode = "off" | "track" | "album";
export type LibraryLayoutMode = "table" | "album_grid";
export type AlbumGridSortBy = "album" | "artist" | "year";

/** Card caption style: glass overlay text ON the cover, or text below in an enclosing card. */
export type CardStyle = "overlay" | "below";

/** Album art corner style: rounded (default) or square. */
export type ArtCorners = "rounded" | "square";

export type SortableColumn = "title" | "artist" | "album" | "year" | "duration" | "rating";

export type MissingMetadataField =
  | "title"
  | "artist"
  | "album"
  | "album_artist"
  | "year"
  | "genre"
  | "track_number"
  | "disc_number"
  | "rating"
  | "has_cover";

const SETTINGS_FILENAME = "settings.yml";
const CONTINUE_LISTENING_DEVICE_ID_KEY = "muorg-desktop-continue-listening-device-id";

// YAML is authoritative when it contains an id. This cache also keeps a first-
// run id stable if the settings file is absent or temporarily unwritable.
let volatileDeviceId: string | null = null;
const volatileDeviceIdStorage: KeyValueStorage = {
  getItem: () => volatileDeviceId,
  setItem: (_key, value) => { volatileDeviceId = value; },
};

function deviceIdStorage(): KeyValueStorage {
  try {
    if (typeof window !== "undefined" && window.localStorage) return window.localStorage;
  } catch {
    // Storage can be denied in hardened WebViews.
  }
  return volatileDeviceIdStorage;
}

function ensureDesktopDeviceId(candidate?: string): string {
  const storage = deviceIdStorage();
  if (candidate !== undefined) {
    try {
      storage.setItem(CONTINUE_LISTENING_DEVICE_ID_KEY, candidate);
    } catch {
      // ensureDeviceId below still returns a usable id for this session.
    }
  }
  return ensureDeviceId(storage, CONTINUE_LISTENING_DEVICE_ID_KEY);
}

/** Default example path for Smart Suggestions path-format preview (reset button). */
export const DEFAULT_PATH_FORMAT_EXAMPLE_PATH =
  "/library/music/Linkin Park/Meteora/04 - Faint.flac";

const ALLOWED_THEMES: ThemeId[] = ["dark", "light", "doom", "orkish", "auto"];
const ALLOWED_ACCENTS: AccentColor[] = ["dynamic", "green", "blue", "purple", "orange", "red", "teal"];
const ALLOWED_GROUP_BY: DefaultGroupBy[] = ["none", "artist", "album"];
const ALLOWED_LIBRARY_VIEWS: LibraryView[] = ["albums", "list", "artists"];
const ALLOWED_DENSITY: TableDensity[] = ["comfortable", "compact", "spacious"];
const ALLOWED_REPLAYGAIN_MODE: ReplayGainMode[] = ["off", "track", "album"];
const ALLOWED_LIBRARY_LAYOUT_MODES: LibraryLayoutMode[] = ["table", "album_grid"];
const ALLOWED_ALBUM_GRID_SORT_BY: AlbumGridSortBy[] = ["album", "artist", "year"];
const ALLOWED_CARD_STYLES: CardStyle[] = ["overlay", "below"];
const ALLOWED_ART_CORNERS: ArtCorners[] = ["rounded", "square"];
const ALLOWED_SORT_COLUMNS: SortableColumn[] = ["title", "artist", "album", "year", "duration", "rating"];
const ALLOWED_MISSING_FIELDS: MissingMetadataField[] = [
  "title",
  "artist",
  "album",
  "album_artist",
  "year",
  "genre",
  "track_number",
  "disc_number",
  "rating",
  "has_cover",
];

/** Resolve theme to the actual value applied to the document (dark/light/doom/orkish). */
function getEffectiveTheme(theme: ThemeId): "dark" | "light" | "doom" | "orkish" {
  if (theme !== "auto") return theme;
  if (typeof window === "undefined") return "dark";
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function applyThemeToDocument(theme: ThemeId) {
  if (typeof document === "undefined") return;
  document.documentElement.dataset.theme = getEffectiveTheme(theme);
}

/** Weakly-typed record from settings file (unknown keys ignored). */
type SettingsRecord = Record<string, unknown>;

// ── Search history (mirrors the web/Android clients) ────────────────────────
const MAX_SEARCH_HISTORY = 10;
const MAX_RECENT_SEARCH_RESULTS = 20;
const SEARCH_HISTORY_KEY = "muorg-desktop-search-history";
const RECENT_SEARCH_RESULTS_KEY = "muorg-desktop-recent-search-results";

function loadSearchHistory(): SearchHistoryEntry[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(SEARCH_HISTORY_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    const entries: SearchHistoryEntry[] = [];
    for (const item of parsed) {
      if (typeof item === "string") {
        entries.push({ type: "query", value: item });
      } else if (item != null && typeof item === "object" && typeof (item as { value?: unknown }).value === "string") {
        const rawType = (item as { type?: unknown }).type;
        const type = rawType === "artist" || rawType === "album" ? rawType : "query";
        entries.push({ type, value: (item as { value: string }).value });
      }
    }
    return entries.slice(0, MAX_SEARCH_HISTORY);
  } catch {
    return [];
  }
}

function loadRecentSearchResultIds(): number[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(RECENT_SEARCH_RESULTS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((x): x is number => typeof x === "number" && Number.isFinite(x)).slice(-MAX_RECENT_SEARCH_RESULTS);
  } catch {
    return [];
  }
}

function coerceTheme(v: unknown): ThemeId {
  if (typeof v === "string" && ALLOWED_THEMES.includes(v as ThemeId)) return v as ThemeId;
  return "auto";
}
function coerceAccent(v: unknown): AccentColor {
  if (typeof v === "string" && ALLOWED_ACCENTS.includes(v as AccentColor)) return v as AccentColor;
  return "dynamic";
}
function coerceGroupBy(v: unknown): DefaultGroupBy {
  if (typeof v === "string" && ALLOWED_GROUP_BY.includes(v as DefaultGroupBy)) return v as DefaultGroupBy;
  return "album";
}
function coerceLibraryView(v: unknown): LibraryView {
  if (typeof v === "string" && ALLOWED_LIBRARY_VIEWS.includes(v as LibraryView)) return v as LibraryView;
  return "albums";
}
function coerceBool(v: unknown, def: boolean): boolean {
  if (v === true || v === false) return v;
  if (v === "true") return true;
  if (v === "false") return false;
  return def;
}

function coerceVolume(v: unknown): number {
  const n = typeof v === "number" ? v : Number(v);
  if (!Number.isFinite(n)) return 0.25;
  return Math.min(1, Math.max(0, n));
}
function coerceString(v: unknown, def: string): string {
  if (typeof v === "string") return v;
  return def;
}
function coerceDensity(v: unknown): TableDensity {
  if (typeof v === "string" && ALLOWED_DENSITY.includes(v as TableDensity)) return v as TableDensity;
  return "comfortable";
}
function coerceMissingFields(v: unknown): MissingMetadataField[] {
  if (!Array.isArray(v)) return ["title", "artist", "album"];
  return v.filter((x): x is MissingMetadataField =>
    typeof x === "string" && ALLOWED_MISSING_FIELDS.includes(x as MissingMetadataField)
  );
}
function coerceSortColumn(v: unknown): SortableColumn | null {
  if (typeof v === "string" && ALLOWED_SORT_COLUMNS.includes(v as SortableColumn)) return v as SortableColumn;
  return null;
}
function coerceSortDirection(v: unknown): "asc" | "desc" {
  return v === "desc" ? "desc" : "asc";
}
function coerceNumberArray(v: unknown): number[] {
  if (!Array.isArray(v)) return [];
  return v.filter((x): x is number => typeof x === "number" && Number.isFinite(x));
}
function coercePositionSecs(v: unknown): number {
  const n = typeof v === "number" ? v : Number(v);
  if (!Number.isFinite(n) || n < 0) return 0;
  return n;
}
function coerceReplayGainMode(v: unknown): ReplayGainMode {
  if (typeof v === "string" && ALLOWED_REPLAYGAIN_MODE.includes(v as ReplayGainMode)) {
    return v as ReplayGainMode;
  }
  return "off";
}
function coerceLibraryLayoutMode(v: unknown): LibraryLayoutMode {
  if (typeof v === "string" && ALLOWED_LIBRARY_LAYOUT_MODES.includes(v as LibraryLayoutMode)) {
    return v as LibraryLayoutMode;
  }
  return "table";
}
function coerceAlbumGridSortBy(v: unknown): AlbumGridSortBy {
  if (typeof v === "string" && ALLOWED_ALBUM_GRID_SORT_BY.includes(v as AlbumGridSortBy)) {
    return v as AlbumGridSortBy;
  }
  return "year";
}
function coerceCardStyle(v: unknown): CardStyle {
  if (typeof v === "string" && ALLOWED_CARD_STYLES.includes(v as CardStyle)) return v as CardStyle;
  return "overlay";
}
function coerceArtCorners(v: unknown): ArtCorners {
  if (typeof v === "string" && ALLOWED_ART_CORNERS.includes(v as ArtCorners)) return v as ArtCorners;
  return "rounded";
}
function applyArtCorners(v: ArtCorners) {
  if (typeof document !== "undefined") document.documentElement.dataset.artCorners = v;
}
function coercePreampDb(v: unknown): number {
  const n = typeof v === "number" ? v : Number(v);
  if (!Number.isFinite(n)) return 0;
  return Math.max(-12, Math.min(12, n));
}
/** Queue panel width as fraction of bottom bar (0.15–0.6). */
function coerceQueuePanelWidthFraction(v: unknown): number {
  const n = typeof v === "number" ? v : Number(v);
  if (!Number.isFinite(n)) return 0.25;
  return Math.min(0.6, Math.max(0.15, n));
}

const SIDEBAR_WIDTH_MIN = 200;
const SIDEBAR_WIDTH_MAX = 600;

/** Sidebar width in pixels (200–600). */
function coerceSidebarWidthPx(v: unknown): number {
  const n = typeof v === "number" ? v : Number(v);
  if (!Number.isFinite(n)) return 360;
  return Math.round(Math.min(SIDEBAR_WIDTH_MAX, Math.max(SIDEBAR_WIDTH_MIN, n)));
}

const BOTTOM_PANEL_HEIGHT_MIN = 300;
const BOTTOM_PANEL_HEIGHT_MAX = 600;

/** Bottom panel height in px when Player or Queue tab (300–600). */
function coerceBottomPanelHeightPx(v: unknown): number {
  const n = typeof v === "number" ? v : Number(v);
  if (!Number.isFinite(n)) return 300;
  return Math.round(Math.min(BOTTOM_PANEL_HEIGHT_MAX, Math.max(BOTTOM_PANEL_HEIGHT_MIN, n)));
}

const DEFAULT_TABLE_COL_WIDTHS: Record<string, number> = {
  albumArt: 64,
  title: 270,
  artist: 200,
  album: 250,
  year: 80,
  duration: 64,
  format: 64,
  path: 200,
  rating: 200,
};

function coerceTableColWidths(v: unknown): Record<string, number> {
  if (!v || typeof v !== "object") return { ...DEFAULT_TABLE_COL_WIDTHS };
  const out = { ...DEFAULT_TABLE_COL_WIDTHS };
  const obj = v as Record<string, unknown>;
  for (const key of Object.keys(DEFAULT_TABLE_COL_WIDTHS)) {
    const val = obj[key];
    const n = typeof val === "number" ? val : Number(val);
    if (Number.isFinite(n) && n >= 40 && n <= 800) out[key] = Math.round(n);
  }
  // Migration: old albumArt default was 40 (too narrow); bump to new default if unchanged
  if (out.albumArt === 40) out.albumArt = DEFAULT_TABLE_COL_WIDTHS.albumArt;
  return out;
}

/**
 * Best-effort "Muorg on OS" label for the device-name default (Q19): the
 * server attributes plays to a per-device name, and this is what the device
 * calls itself until the user picks something else.
 */
function defaultDeviceName(): string {
  const ua = typeof navigator === "undefined" ? "" : navigator.userAgent;
  const os = /Windows/.test(ua)
    ? "Windows"
    : /Macintosh|Mac OS X/.test(ua)
      ? "macOS"
      : /Linux/.test(ua)
        ? "Linux"
        : "Unknown OS";
  return `Muorg on ${os}`;
}

function coerceDeviceName(value: unknown): string {
  return clampDeviceName(coerceString(value, "")) || defaultDeviceName();
}

export const useSettingsStore = defineStore("settings", {
  state: () => ({
    theme: "auto" as ThemeId,
    accentColor: "dynamic" as AccentColor,
    defaultGroupBy: "album" as DefaultGroupBy,
    libraryView: "albums" as LibraryView,
    defaultGroupsExpanded: false,
    autoplayOnSelect: false,
    continuousPlayback: false,
    playbarShowAlbumInMarquee: false,
    playbarShowRatingInMaximized: true,
    shuffle: false,
    repeat: "none" as "none" | "one" | "all",
    navWrap: false,
    navFocusFollowsMouse: false,
    volume: 0.25,
    tableDensity: "comfortable" as TableDensity,
    tableColAlbumArt: true,
    tableColYear: true,
    tableColDuration: true,
    tableColFormat: true,
    tableColPath: true,
    tableColRating: false,
    /** Resizable column widths (px). Keys: albumArt, title, artist, album, year, duration, format, path. */
    tableColWidths: { ...DEFAULT_TABLE_COL_WIDTHS },
    missingMetadataFields: ["title", "artist", "album"] as MissingMetadataField[],
    groupHeaderAlbumArt: true,
    groupHeaderAlbumArtForArtist: true,
    splitAlbumHeadersByArtist: true,
    hideAlbumArtColInAlbumGroups: false,
    hideGroupTrackCount: false,
    hideWikipediaCoverSearch: false,
    pathFormatTemplates: ["<Artist>/<Album>/<TrackNumber> - <TrackTitle>.<Format>"] as string[],
    pathFormatExamplePath: DEFAULT_PATH_FORMAT_EXAMPLE_PATH,
    openSettingsAtTab: null as string | null,
    /** Settings-page section to open + scroll to next time the view mounts. */
    pendingSettingsSection: null as string | null,
    settingsModalOpen: false,
    backendMode: getBackendMode() as "local" | "online",
    localServerReady: false,
    /** Maximized player: glow shadows from album art. "off" = disabled; subdued/default/vibrant = intensity. */
    /** Maximized player: which glow effect to use. "dynamic" = auto-detect from album art. */
    /** Queue panel width as fraction of bottom bar when queue tab is active (0.15–0.6). */
    queuePanelWidthFraction: 0.25,
    /** Bottom panel height in px when Player or Queue tab is active (300–600). */
    bottomPanelHeightPx: 300,
    /** Sidebar width in pixels (200–600). */
    sidebarWidthPx: 360,
    /** Folder name (e.g. "Music") used as root for exported playlist relative paths. */
    musicRootFolder: "",
    /** Column to sort the library table by (null = default/no sort). */
    tableSortColumn: null as SortableColumn | null,
    /** Sort direction for the active sort column. */
    tableSortDirection: "asc" as "asc" | "desc",
    /** Session persistence: queue track IDs saved on close, restored on startup. */
    sessionQueueTrackIds: [] as number[],
    /** Session persistence: how many leading queue entries are "Your queue" (rest = "System queue"). */
    sessionQueueSplitIndex: 0,
    /** Session persistence: currently playing track ID. */
    sessionCurrentTrackId: null as number | null,
    /** Session persistence: playback position in seconds. */
    sessionCurrentPositionSecs: 0,
    backupBeforeWrite: false,
    /** Labs: master switch for experimental on-device AI features. */
    labsAiEnabled: false,
    /** Labs → Needle: on-device assistant behind the search-bar robot button. */
    labsNeedleEnabled: false,
    /** Labs → Whistle: on-device speech-to-text dictation mic on text inputs. */
    labsWhistleEnabled: false,
    /** Q1: the one-time "writing tags changes files on disk" warning has been shown. */
    tagWriteWarned: false,
    /**
     * Q24: device-side playlist pins, keyed by connection type. The "local"
     * bucket is the source of truth in local mode; the "online" bucket mirrors
     * the last server pin set so each connection type's pins are remembered
     * independently (and the online set survives the server being unreachable).
     */
    pinnedPlaylistIdsByType: { local: [] as number[], online: [] as number[] },
    /** Q19: the name this device reports with every play it records. */
    deviceName: defaultDeviceName(),
    /** Opt-in cross-device Continue Listening; local mode always remains inert. */
    continueListeningEnabled: false,
    /** Fetch missing lyrics from LRCLIB, LastWave, then lyrics.ovh when online. */
    onlineLyricsEnabled: false,
    /** Stable per-installation UUID, mirrored in YAML and the local id cache. */
    continueListeningDeviceId: ensureDesktopDeviceId(),
    replayGainMode: "off" as ReplayGainMode,
    replayGainPreampDb: 0,
    replayGainPreventClipping: true,
    libraryLayoutMode: "table" as LibraryLayoutMode,
    albumGridSortBy: "year" as AlbumGridSortBy,
    cardStyle: "overlay" as CardStyle,
    mixCardsFollowLayout: true,
    searchResultsFollowLayout: false,
    artCorners: "rounded" as ArtCorners,
    /** X-mas styling (snowfall, tree, nav lights): "auto" = festive window
     *  (Dec 10 - Jan 10), "on"/"off" = forced. Persisted by xmas.ts in localStorage. */
    xmasMode: getXmasMode() as XmasMode,
    /** Search history: completed queries + clicked artist/album results. */
    searchHistory: loadSearchHistory(),
    /** Track ids of clicked search results, most recent last. */
    recentSearchResultIds: loadRecentSearchResultIds(),
  }),
  actions: {
    /** Load settings from AppConfig/settings.yml; unknown or invalid keys ignored. */
    async loadFromFile() {
      if (typeof window === "undefined") return;
      try {
        const raw = await readTextFile(SETTINGS_FILENAME, { baseDir: BaseDirectory.AppConfig });
        const data = parseYaml(raw) as SettingsRecord | null;
        if (!data || typeof data !== "object") return;
        if ("theme" in data) this.theme = coerceTheme(data.theme);
        if ("accentColor" in data) this.accentColor = coerceAccent(data.accentColor);
        if ("defaultGroupBy" in data) this.defaultGroupBy = coerceGroupBy(data.defaultGroupBy);
        if ("libraryView" in data) this.libraryView = coerceLibraryView(data.libraryView);
        if ("defaultGroupsExpanded" in data) this.defaultGroupsExpanded = coerceBool(data.defaultGroupsExpanded, false);
        if ("autoplayOnSelect" in data) this.autoplayOnSelect = coerceBool(data.autoplayOnSelect, false);
        if ("continuousPlayback" in data) this.continuousPlayback = coerceBool(data.continuousPlayback, false);
        if ("playbarShowAlbumInMarquee" in data) {
          this.playbarShowAlbumInMarquee = coerceBool(data.playbarShowAlbumInMarquee, false);
        }
        if ("playbarShowRatingInMaximized" in data) {
          this.playbarShowRatingInMaximized = coerceBool(data.playbarShowRatingInMaximized, true);
        }
        if ("shuffle" in data) this.shuffle = coerceBool(data.shuffle, false);
        if ("repeat" in data && (data.repeat === "none" || data.repeat === "one" || data.repeat === "all")) {
          this.repeat = data.repeat;
        }
        if ("navWrap" in data) this.navWrap = coerceBool(data.navWrap, false);
        if ("navFocusFollowsMouse" in data) this.navFocusFollowsMouse = coerceBool(data.navFocusFollowsMouse, false);
        if ("volume" in data) this.volume = coerceVolume(data.volume);
        if ("tableDensity" in data) this.tableDensity = coerceDensity(data.tableDensity);
        if ("tableColAlbumArt" in data) this.tableColAlbumArt = coerceBool(data.tableColAlbumArt, true);
        if ("tableColYear" in data) this.tableColYear = coerceBool(data.tableColYear, true);
        if ("tableColDuration" in data) this.tableColDuration = coerceBool(data.tableColDuration, true);
        if ("tableColFormat" in data) this.tableColFormat = coerceBool(data.tableColFormat, true);
        if ("tableColPath" in data) this.tableColPath = coerceBool(data.tableColPath, true);
        if ("tableColRating" in data) this.tableColRating = coerceBool(data.tableColRating, false);
        if ("tableColWidths" in data) this.tableColWidths = coerceTableColWidths(data.tableColWidths);
        if ("missingMetadataFields" in data) this.missingMetadataFields = coerceMissingFields(data.missingMetadataFields);
        if ("groupHeaderAlbumArt" in data) this.groupHeaderAlbumArt = coerceBool(data.groupHeaderAlbumArt, true);
        if ("groupHeaderAlbumArtForArtist" in data) this.groupHeaderAlbumArtForArtist = coerceBool(data.groupHeaderAlbumArtForArtist, true);
        if ("splitAlbumHeadersByArtist" in data) this.splitAlbumHeadersByArtist = coerceBool(data.splitAlbumHeadersByArtist, true);
        if ("hideAlbumArtColInAlbumGroups" in data) this.hideAlbumArtColInAlbumGroups = coerceBool(data.hideAlbumArtColInAlbumGroups, false);
        if ("hideGroupTrackCount" in data) this.hideGroupTrackCount = coerceBool(data.hideGroupTrackCount, false);
        if ("hideWikipediaCoverSearch" in data) this.hideWikipediaCoverSearch = coerceBool(data.hideWikipediaCoverSearch, false);
        if ("pathFormatTemplates" in data && Array.isArray(data.pathFormatTemplates)) {
          this.pathFormatTemplates = (data.pathFormatTemplates as unknown[]).filter((v): v is string => typeof v === "string");
        } else if ("pathFormatTemplate" in data) {
          // backwards compat: migrate old single-string key to array
          const v = coerceString(data.pathFormatTemplate, "");
          if (v) this.pathFormatTemplates = [v];
        }
        if ("pathFormatExamplePath" in data) this.pathFormatExamplePath = coerceString(data.pathFormatExamplePath, DEFAULT_PATH_FORMAT_EXAMPLE_PATH);
        if ("queuePanelWidthFraction" in data) this.queuePanelWidthFraction = coerceQueuePanelWidthFraction(data.queuePanelWidthFraction);
        if ("bottomPanelHeightPx" in data) this.bottomPanelHeightPx = coerceBottomPanelHeightPx(data.bottomPanelHeightPx);
        if ("sidebarWidthPx" in data) this.sidebarWidthPx = coerceSidebarWidthPx(data.sidebarWidthPx);
        if ("musicRootFolder" in data) this.musicRootFolder = coerceString(data.musicRootFolder, "");
        if ("tableSortColumn" in data) this.tableSortColumn = coerceSortColumn(data.tableSortColumn);
        if ("tableSortDirection" in data) this.tableSortDirection = coerceSortDirection(data.tableSortDirection);
        if ("sessionQueueTrackIds" in data) this.sessionQueueTrackIds = coerceNumberArray(data.sessionQueueTrackIds);
        if ("sessionQueueSplitIndex" in data) {
          const v = data.sessionQueueSplitIndex;
          this.sessionQueueSplitIndex = typeof v === "number" && Number.isFinite(v) && v >= 0 ? Math.floor(v) : 0;
        }
        if ("sessionCurrentTrackId" in data) {
          const v = data.sessionCurrentTrackId;
          this.sessionCurrentTrackId = typeof v === "number" && Number.isFinite(v) ? v : null;
        }
        if ("sessionCurrentPositionSecs" in data) this.sessionCurrentPositionSecs = coercePositionSecs(data.sessionCurrentPositionSecs);
        if ("backupBeforeWrite" in data) this.backupBeforeWrite = coerceBool(data.backupBeforeWrite, false);
        if ("labsAiEnabled" in data) this.labsAiEnabled = coerceBool(data.labsAiEnabled, false);
        if ("labsNeedleEnabled" in data) this.labsNeedleEnabled = coerceBool(data.labsNeedleEnabled, false);
        // Whistle dictation needs the mic, which Linux builds deny — never
        // restore it as enabled there, even from a hand-edited settings file.
        if ("labsWhistleEnabled" in data)
          this.labsWhistleEnabled = coerceBool(data.labsWhistleEnabled, false) && !isLinux();
        if ("tagWriteWarned" in data) this.tagWriteWarned = coerceBool(data.tagWriteWarned, false);
        if ("pinnedPlaylistIdsByType" in data) {
          const v = data.pinnedPlaylistIdsByType;
          if (v && typeof v === "object" && !Array.isArray(v)) {
            const rec = v as Record<string, unknown>;
            this.pinnedPlaylistIdsByType = {
              local: coerceNumberArray(rec.local),
              online: coerceNumberArray(rec.online),
            };
          }
        } else if ("pinnedPlaylistIds" in data) {
          // Legacy flat key: it only ever held the local-mode pin set.
          this.pinnedPlaylistIdsByType.local = coerceNumberArray(data.pinnedPlaylistIds);
        }
        if ("deviceName" in data) this.deviceName = coerceDeviceName(data.deviceName);
        if ("continueListeningEnabled" in data) {
          this.continueListeningEnabled = coerceBool(data.continueListeningEnabled, false);
        }
        if ("onlineLyricsEnabled" in data) {
          this.onlineLyricsEnabled = coerceBool(data.onlineLyricsEnabled, false);
        }
        if ("continueListeningDeviceId" in data) {
          this.continueListeningDeviceId = ensureDesktopDeviceId(
            coerceString(data.continueListeningDeviceId, "").trim(),
          );
        }
        if ("replayGainMode" in data) this.replayGainMode = coerceReplayGainMode(data.replayGainMode);
        if ("replayGainPreampDb" in data) this.replayGainPreampDb = coercePreampDb(data.replayGainPreampDb);
        if ("replayGainPreventClipping" in data) this.replayGainPreventClipping = coerceBool(data.replayGainPreventClipping, true);
        if ("libraryLayoutMode" in data) this.libraryLayoutMode = coerceLibraryLayoutMode(data.libraryLayoutMode);
        if ("albumGridSortBy" in data) this.albumGridSortBy = coerceAlbumGridSortBy(data.albumGridSortBy);
        if ("cardStyle" in data) this.cardStyle = coerceCardStyle(data.cardStyle);
        if ("mixCardsFollowLayout" in data) this.mixCardsFollowLayout = coerceBool(data.mixCardsFollowLayout, true);
        if ("searchResultsFollowLayout" in data) this.searchResultsFollowLayout = coerceBool(data.searchResultsFollowLayout, false);
        if ("artCorners" in data) this.artCorners = coerceArtCorners(data.artCorners);
      } catch {
        // file missing or invalid: keep defaults
      }
    },

    /** Persist whole settings to AppConfig/settings.yml (call after any change). */
    async saveToFile() {
      if (typeof window === "undefined") return;
      try {
        const data: SettingsRecord = {
          theme: this.theme,
          accentColor: this.accentColor,
          defaultGroupBy: this.defaultGroupBy,
          libraryView: this.libraryView,
          defaultGroupsExpanded: this.defaultGroupsExpanded,
          autoplayOnSelect: this.autoplayOnSelect,
          continuousPlayback: this.continuousPlayback,
          playbarShowAlbumInMarquee: this.playbarShowAlbumInMarquee,
          playbarShowRatingInMaximized: this.playbarShowRatingInMaximized,
          shuffle: this.shuffle,
          repeat: this.repeat,
          navWrap: this.navWrap,
          navFocusFollowsMouse: this.navFocusFollowsMouse,
          volume: this.volume,
          tableDensity: this.tableDensity,
          tableColAlbumArt: this.tableColAlbumArt,
          tableColYear: this.tableColYear,
          tableColDuration: this.tableColDuration,
          tableColFormat: this.tableColFormat,
          tableColPath: this.tableColPath,
          tableColRating: this.tableColRating,
          tableColWidths: this.tableColWidths,
          missingMetadataFields: this.missingMetadataFields,
          groupHeaderAlbumArt: this.groupHeaderAlbumArt,
          groupHeaderAlbumArtForArtist: this.groupHeaderAlbumArtForArtist,
          splitAlbumHeadersByArtist: this.splitAlbumHeadersByArtist,
          hideAlbumArtColInAlbumGroups: this.hideAlbumArtColInAlbumGroups,
          hideGroupTrackCount: this.hideGroupTrackCount,
          hideWikipediaCoverSearch: this.hideWikipediaCoverSearch,
          pathFormatTemplates: this.pathFormatTemplates,
          pathFormatExamplePath: this.pathFormatExamplePath,
          queuePanelWidthFraction: this.queuePanelWidthFraction,
          bottomPanelHeightPx: this.bottomPanelHeightPx,
          sidebarWidthPx: this.sidebarWidthPx,
          musicRootFolder: this.musicRootFolder,
          tableSortColumn: this.tableSortColumn,
          tableSortDirection: this.tableSortDirection,
          sessionQueueTrackIds: this.sessionQueueTrackIds,
          sessionQueueSplitIndex: this.sessionQueueSplitIndex,
          sessionCurrentTrackId: this.sessionCurrentTrackId,
          sessionCurrentPositionSecs: this.sessionCurrentPositionSecs,
          backupBeforeWrite: this.backupBeforeWrite,
          labsAiEnabled: this.labsAiEnabled,
          labsNeedleEnabled: this.labsNeedleEnabled,
          labsWhistleEnabled: this.labsWhistleEnabled,
          tagWriteWarned: this.tagWriteWarned,
          pinnedPlaylistIdsByType: this.pinnedPlaylistIdsByType,
          // Legacy key kept so older app versions still see the local-mode pins.
          pinnedPlaylistIds: this.pinnedPlaylistIdsByType.local,
          deviceName: this.deviceName,
          continueListeningEnabled: this.continueListeningEnabled,
          onlineLyricsEnabled: this.onlineLyricsEnabled,
          continueListeningDeviceId: this.continueListeningDeviceId,
          replayGainMode: this.replayGainMode,
          replayGainPreampDb: this.replayGainPreampDb,
          replayGainPreventClipping: this.replayGainPreventClipping,
          libraryLayoutMode: this.libraryLayoutMode,
          albumGridSortBy: this.albumGridSortBy,
          cardStyle: this.cardStyle,
          mixCardsFollowLayout: this.mixCardsFollowLayout,
          searchResultsFollowLayout: this.searchResultsFollowLayout,
          artCorners: this.artCorners,
        };
        const yaml = stringifyYaml(data, { lineWidth: 0 });
        await writeTextFile(SETTINGS_FILENAME, yaml, { baseDir: BaseDirectory.AppConfig });
      } catch {
        // e.g. permission or disk error
      }
    },

    setTheme(theme: ThemeId) {
      this.theme = theme;
      applyThemeToDocument(theme);
      this.saveToFile();
    },
    setAccentColor(accent: AccentColor) {
      this.accentColor = accent;
      if (typeof document !== "undefined") {
        if (accent === "dynamic") delete document.documentElement.dataset.accent;
        else document.documentElement.dataset.accent = accent;
      }
      this.saveToFile();
    },
    /** Record a completed search query (most recent first, capped). */
    addSearch(q: string) {
      const value = q.trim();
      if (!value) return;
      const next: SearchHistoryEntry[] = [
        { type: "query", value },
        ...this.searchHistory.filter((h) => !(h.type === "query" && h.value === value)),
      ];
      this.searchHistory = next.slice(0, MAX_SEARCH_HISTORY);
      this.persistSearchHistory();
    },
    /** Record an artist picked from the search results. */
    addArtistSearch(name: string) {
      const value = name.trim();
      if (!value) return;
      const next: SearchHistoryEntry[] = [
        { type: "artist", value },
        ...this.searchHistory.filter((h) => !(h.type === "artist" && h.value === value)),
      ];
      this.searchHistory = next.slice(0, MAX_SEARCH_HISTORY);
      this.persistSearchHistory();
    },
    /** Record an album picked from the search results. */
    addAlbumSearch(albumKey: string) {
      const value = albumKey.trim();
      if (!value) return;
      const next: SearchHistoryEntry[] = [
        { type: "album", value },
        ...this.searchHistory.filter((h) => !(h.type === "album" && h.value === value)),
      ];
      this.searchHistory = next.slice(0, MAX_SEARCH_HISTORY);
      this.persistSearchHistory();
    },
    /** Record a track clicked in the search results (playing keeps order). */
    addSearchResult(trackId: number) {
      if (this.recentSearchResultIds.includes(trackId)) return;
      this.recentSearchResultIds = [...this.recentSearchResultIds, trackId].slice(-MAX_RECENT_SEARCH_RESULTS);
      if (typeof window !== "undefined") {
        try {
          window.localStorage.setItem(RECENT_SEARCH_RESULTS_KEY, JSON.stringify(this.recentSearchResultIds));
        } catch { /* ignore */ }
      }
    },
    clearSearchHistory() {
      this.searchHistory = [];
      this.persistSearchHistory();
    },
    /** Remove one history entry (query/artist/album) from recent searches. */
    removeSearchHistoryEntry(type: string, value: string) {
      this.searchHistory = this.searchHistory.filter((h) => !(h.type === type && h.value === value));
      this.persistSearchHistory();
    },
    /** Remove one track id from the recent search results. */
    removeSearchResult(trackId: number) {
      this.recentSearchResultIds = this.recentSearchResultIds.filter((id) => id !== trackId);
      if (typeof window !== "undefined") {
        try {
          window.localStorage.setItem(RECENT_SEARCH_RESULTS_KEY, JSON.stringify(this.recentSearchResultIds));
        } catch { /* ignore */ }
      }
    },
    clearSearchResults() {
      this.recentSearchResultIds = [];
      if (typeof window !== "undefined") {
        try {
          window.localStorage.setItem(RECENT_SEARCH_RESULTS_KEY, "[]");
        } catch { /* ignore */ }
      }
    },
    persistSearchHistory() {
      if (typeof window === "undefined") return;
      try {
        window.localStorage.setItem(SEARCH_HISTORY_KEY, JSON.stringify(this.searchHistory));
      } catch { /* ignore */ }
    },
    initTheme() {
      applyThemeToDocument(this.theme);
      applyArtCorners(this.artCorners);
      if (typeof document !== "undefined" && this.accentColor !== "dynamic") {
        document.documentElement.dataset.accent = this.accentColor;
      }
      if (typeof window !== "undefined") {
        const mq = window.matchMedia("(prefers-color-scheme: dark)");
        mq.addEventListener("change", () => {
          if (this.theme === "auto") applyThemeToDocument("auto");
        });
      }
    },
    setDefaultGroupBy(value: DefaultGroupBy) {
      this.defaultGroupBy = value;
      this.saveToFile();
    },
    setLibraryView(value: LibraryView) {
      this.libraryView = coerceLibraryView(value);
      this.saveToFile();
    },
    setDefaultGroupsExpanded(value: boolean) {
      this.defaultGroupsExpanded = value;
      this.saveToFile();
    },
    setAutoplayOnSelect(value: boolean) {
      this.autoplayOnSelect = value;
      this.saveToFile();
    },
    setContinuousPlayback(value: boolean) {
      this.continuousPlayback = value;
      this.saveToFile();
    },
    setPlaybarShowAlbumInMarquee(value: boolean) {
      this.playbarShowAlbumInMarquee = value;
      this.saveToFile();
    },
    setPlaybarShowRatingInMaximized(value: boolean) {
      this.playbarShowRatingInMaximized = value;
      this.saveToFile();
    },
    setShuffle(value: boolean) {
      this.shuffle = value;
      this.saveToFile();
    },
    setRepeat(value: "none" | "one" | "all") {
      this.repeat = value;
      this.saveToFile();
    },
    setNavWrap(value: boolean) {
      this.navWrap = value;
      this.saveToFile();
    },
    setNavFocusFollowsMouse(value: boolean) {
      this.navFocusFollowsMouse = value;
      this.saveToFile();
    },
    setVolume(value: number) {
      const v = Math.min(1, Math.max(0, value));
      this.volume = v;
      this.saveToFile();
    },
    setTableDensity(value: TableDensity) {
      this.tableDensity = value;
      this.saveToFile();
    },
    setTableColAlbumArt(value: boolean) {
      this.tableColAlbumArt = value;
      this.saveToFile();
    },
    setTableColYear(value: boolean) {
      this.tableColYear = value;
      this.saveToFile();
    },
    setTableColDuration(value: boolean) {
      this.tableColDuration = value;
      this.saveToFile();
    },
    setTableColFormat(value: boolean) {
      this.tableColFormat = value;
      this.saveToFile();
    },
    setTableColPath(value: boolean) {
      this.tableColPath = value;
      this.saveToFile();
    },
    setTableColRating(value: boolean) {
      this.tableColRating = value;
      this.saveToFile();
    },
    setTableColWidth(columnId: string, width: number, persist = true) {
      const clamped = Math.round(Math.min(800, Math.max(40, width)));
      if (Object.prototype.hasOwnProperty.call(this.tableColWidths, columnId)) {
        this.tableColWidths[columnId] = clamped;
        if (persist) this.saveToFile();
      }
    },
    setMissingMetadataFields(fields: MissingMetadataField[]) {
      this.missingMetadataFields = fields;
      this.saveToFile();
    },
    setGroupHeaderAlbumArt(value: boolean) {
      this.groupHeaderAlbumArt = value;
      this.saveToFile();
    },
    setGroupHeaderAlbumArtForArtist(value: boolean) {
      this.groupHeaderAlbumArtForArtist = value;
      this.saveToFile();
    },
    setSplitAlbumHeadersByArtist(value: boolean) {
      this.splitAlbumHeadersByArtist = value;
      this.saveToFile();
    },
    setHideAlbumArtColInAlbumGroups(value: boolean) {
      this.hideAlbumArtColInAlbumGroups = value;
      this.saveToFile();
    },
    setHideGroupTrackCount(value: boolean) {
      this.hideGroupTrackCount = value;
      this.saveToFile();
    },
    setHideWikipediaCoverSearch(value: boolean) {
      this.hideWikipediaCoverSearch = value;
      this.saveToFile();
    },
    setPathFormatTemplates(templates: string[]) {
      this.pathFormatTemplates = templates;
      this.saveToFile();
    },
    setPathFormatExamplePath(value: string) {
      this.pathFormatExamplePath = value;
      this.saveToFile();
    },
    setOpenSettingsAtTab(tab: string | null) {
      this.openSettingsAtTab = tab;
    },
    setPendingSettingsSection(section: string | null) {
      this.pendingSettingsSection = section;
    },
    openSettings(tab?: string) {
      if (tab) this.openSettingsAtTab = tab;
      this.settingsModalOpen = true;
    },
    setBackendMode(mode: "local" | "online") {
      this.backendMode = mode;
      writeBackendMode(mode);
    },
    setQueuePanelWidthFraction(value: number) {
      this.queuePanelWidthFraction = coerceQueuePanelWidthFraction(value);
      this.saveToFile();
    },
    setBottomPanelHeightPx(value: number) {
      this.bottomPanelHeightPx = coerceBottomPanelHeightPx(value);
      this.saveToFile();
    },
    setSidebarWidthPx(value: number) {
      this.sidebarWidthPx = coerceSidebarWidthPx(value);
      this.saveToFile();
    },
    setMusicRootFolder(value: string) {
      this.musicRootFolder = typeof value === "string" ? value : "";
      this.saveToFile();
    },
    setTableSort(column: SortableColumn | null, direction: "asc" | "desc") {
      this.tableSortColumn = column;
      this.tableSortDirection = direction;
      this.saveToFile();
    },
    setSessionState(queueTrackIds: number[], currentTrackId: number | null, positionSecs: number, queueSplitIndex = 0) {
      this.sessionQueueTrackIds = queueTrackIds;
      this.sessionQueueSplitIndex = queueSplitIndex;
      this.sessionCurrentTrackId = currentTrackId;
      this.sessionCurrentPositionSecs = positionSecs;
      this.saveToFile();
    },
    setBackupBeforeWrite(value: boolean) {
      this.backupBeforeWrite = value;
      this.saveToFile();
    },
    /** Master Labs switch — turning it off also clears both model toggles. */
    setLabsAiEnabled(value: boolean) {
      this.labsAiEnabled = value;
      if (!value) {
        this.labsNeedleEnabled = false;
        this.labsWhistleEnabled = false;
      }
      this.saveToFile();
    },
    setLabsNeedleEnabled(value: boolean) {
      this.labsNeedleEnabled = value;
      this.saveToFile();
    },
    setLabsWhistleEnabled(value: boolean) {
      // Whistle is unavailable on Linux (mic access denied at the webview level).
      this.labsWhistleEnabled = value && !isLinux();
      this.saveToFile();
    },
    setTagWriteWarned(value: boolean) {
      this.tagWriteWarned = value;
      this.saveToFile();
    },
    /** Q24: device-side playlist pins, stored per connection type. */
    setPinnedPlaylistIds(ids: number[], type: "local" | "online" = "local") {
      this.pinnedPlaylistIdsByType[type] = [...ids];
      this.saveToFile();
    },
    /** Q24: the device-side pin set for a connection type. */
    getPinnedPlaylistIds(type: "local" | "online" = "local"): number[] {
      return [...this.pinnedPlaylistIdsByType[type]];
    },
    /** Q19: device name reported with recorded plays; never falls back to empty. */
    setDeviceName(value: string) {
      this.deviceName = coerceDeviceName(value);
      this.saveToFile();
    },
    setContinueListeningEnabled(value: boolean) {
      this.continueListeningEnabled = value;
      this.saveToFile();
    },
    setOnlineLyricsEnabled(value: boolean) {
      this.onlineLyricsEnabled = value;
      this.saveToFile();
    },
    setReplayGainMode(value: ReplayGainMode) {
      this.replayGainMode = value;
      this.saveToFile();
    },
    setReplayGainPreampDb(value: number) {
      this.replayGainPreampDb = coercePreampDb(value);
      this.saveToFile();
    },
    setReplayGainPreventClipping(value: boolean) {
      this.replayGainPreventClipping = value;
      this.saveToFile();
    },
    setLibraryLayoutMode(value: LibraryLayoutMode) {
      this.libraryLayoutMode = coerceLibraryLayoutMode(value);
      this.saveToFile();
    },
    setCardStyle(value: CardStyle) {
      this.cardStyle = value;
      this.saveToFile();
    },
    setMixCardsFollowLayout(value: boolean) {
      this.mixCardsFollowLayout = value;
      this.saveToFile();
    },
    setSearchResultsFollowLayout(value: boolean) {
      this.searchResultsFollowLayout = value;
      this.saveToFile();
    },
    setArtCorners(value: ArtCorners) {
      this.artCorners = value;
      applyArtCorners(value);
      this.saveToFile();
    },
    setXmasMode(value: XmasMode) {
      this.xmasMode = value;
      applyXmasMode(value);
    },
    setAlbumGridSortBy(value: AlbumGridSortBy) {
      this.albumGridSortBy = coerceAlbumGridSortBy(value);
      this.saveToFile();
    },
  },
});
