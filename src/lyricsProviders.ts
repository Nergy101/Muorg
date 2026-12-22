import type { TrackLyrics } from "./api/types";

/** The source shown in the player so externally fetched lyrics are attributable. */
export type LyricsSource = "embedded" | "lrclib" | "lastwave" | "lyrics_ovh";

/** A track lyric value with its origin. Structurally compatible with TrackLyrics. */
export type ResolvedTrackLyrics = TrackLyrics & {
  source: LyricsSource;
  /** Duration of the matched provider version, when the provider supplied it. */
  matchedDurationSecs?: number;
};

/** The metadata needed for a provider lookup. Both wire and domain tracks fit this. */
export interface LyricsTrack {
  id: number;
  title?: string | null;
  artist?: string | null;
  album?: string | null;
  album_artist?: string | null;
  duration_secs?: number | null;
}

export interface ResolveLyricsOptions {
  /** The user's per-client online-lyrics setting. */
  enabled: boolean;
  /** Internet availability, including an app's explicit offline mode. */
  online: boolean;
  /** Injected by each app so this module does not depend on its API client. */
  getEmbedded?: (trackId: number) => Promise<TrackLyrics | null>;
  /** Optional abort signal for track changes. */
  signal?: AbortSignal;
  /** Test seam; production uses globalThis.fetch. */
  fetchImpl?: typeof fetch;
}

interface ProviderResponse {
  status: number;
  body: unknown;
  retryAfterMs?: number;
}

class ProviderError extends Error {
  constructor(
    message: string,
    readonly status = 0,
    readonly retryAfterMs?: number,
  ) {
    super(message);
    this.name = "ProviderError";
  }
}

interface CacheEntry {
  value: ResolvedTrackLyrics;
  savedAt: number;
}

interface LyricsCacheShape {
  entries: Record<string, CacheEntry>;
  negative: Record<string, number>;
}

const CACHE_KEY = "muorg-external-lyrics-v1";
const MAX_CACHE_ENTRIES = 100;
const NEGATIVE_TTL_MS = 6 * 60 * 60 * 1000;
const REQUEST_TIMEOUT_MS = 10_000;
const MEMORY_CACHE = new Map<string, CacheEntry>();
const MEMORY_NEGATIVE = new Map<string, number>();
const PROVIDER_BACKOFF = new Map<string, number>();

const CLIENT_ID = "Muorg/1.0";

function text(value: unknown): string | null {
  return typeof value === "string" && value.trim().length > 0 ? value.trim() : null;
}

function numberValue(value: unknown): number | null {
  const n = typeof value === "number" ? value : Number(value);
  return Number.isFinite(n) && n > 0 ? n : null;
}

function nonnegativeNumber(value: unknown): number | null {
  if (value == null || (typeof value === "string" && value.trim() === "")) return null;
  const n = typeof value === "number" ? value : Number(value);
  return Number.isFinite(n) && n >= 0 ? n : null;
}

function trackTitle(track: LyricsTrack): string | null {
  return text(track.title);
}

function trackArtist(track: LyricsTrack): string | null {
  return text(track.artist) ?? text(track.album_artist);
}

function trackAlbum(track: LyricsTrack): string | null {
  return text(track.album);
}

function trackDuration(track: LyricsTrack): number | null {
  return numberValue(track.duration_secs);
}

function normalize(value: string): string {
  return value
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/&/g, " and ")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim()
    .replace(/\s+/g, " ");
}

/** Remove common version/featuring suffixes for a second lookup attempt. */
function simplifiedTitle(title: string): string {
  const withoutParentheses = title.replace(/\s*\([^)]*\)/g, "").trim();
  return (withoutParentheses.split(/\s+-\s+/)[0] || withoutParentheses).trim();
}

function cacheKey(track: LyricsTrack): string {
  return [
    track.id,
    normalize(trackTitle(track) ?? ""),
    normalize(trackArtist(track) ?? ""),
    trackDuration(track)?.toFixed(3) ?? "unknown",
  ].join(":");
}

function emptyCache(): LyricsCacheShape {
  return { entries: {}, negative: {} };
}

function readCache(): LyricsCacheShape {
  try {
    const raw = globalThis.localStorage?.getItem(CACHE_KEY);
    if (!raw) return emptyCache();
    const parsed = JSON.parse(raw) as Partial<LyricsCacheShape>;
    return {
      entries: parsed.entries && typeof parsed.entries === "object" ? parsed.entries : {},
      negative: parsed.negative && typeof parsed.negative === "object" ? parsed.negative : {},
    };
  } catch {
    return emptyCache();
  }
}

function writeCache(cache: LyricsCacheShape): void {
  try {
    globalThis.localStorage?.setItem(CACHE_KEY, JSON.stringify(cache));
  } catch {
    // Storage can be unavailable in hardened webviews. The in-memory fallback
    // below still gives the current session useful caching.
  }
}

function cachedValue(key: string): ResolvedTrackLyrics | null {
  const entry = readCache().entries[key] ?? MEMORY_CACHE.get(key);
  if (!entry) return null;
  MEMORY_CACHE.set(key, entry);
  return entry.value;
}

function cachedNegative(key: string): boolean {
  const cache = readCache();
  const until = cache.negative[key] ?? MEMORY_NEGATIVE.get(key) ?? 0;
  if (until <= Date.now()) {
    if (cache.negative[key] != null) {
      delete cache.negative[key];
      writeCache(cache);
    }
    MEMORY_NEGATIVE.delete(key);
    return false;
  }
  return true;
}

function putPositive(key: string, value: ResolvedTrackLyrics): void {
  const entry = { value, savedAt: Date.now() };
  MEMORY_CACHE.set(key, entry);
  MEMORY_NEGATIVE.delete(key);
  const cache = readCache();
  cache.entries[key] = entry;
  delete cache.negative[key];
  const entries = Object.entries(cache.entries).sort((a, b) => b[1].savedAt - a[1].savedAt);
  cache.entries = Object.fromEntries(entries.slice(0, MAX_CACHE_ENTRIES));
  writeCache(cache);
}

function putNegative(key: string, until = Date.now() + NEGATIVE_TTL_MS): void {
  MEMORY_NEGATIVE.set(key, until);
  const cache = readCache();
  cache.negative[key] = until;
  writeCache(cache);
}

function browserOnline(): boolean {
  return typeof navigator === "undefined" || navigator.onLine !== false;
}

function abortError(signal?: AbortSignal): void {
  if (signal?.aborted) throw new ProviderError("Aborted");
}

async function fetchProviderJson(
  url: string,
  options: ResolveLyricsOptions,
  provider: LyricsSource,
): Promise<ProviderResponse | null> {
  abortError(options.signal);
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
  const abort = () => controller.abort();
  options.signal?.addEventListener("abort", abort, { once: true });
  try {
    const response = await (options.fetchImpl ?? globalThis.fetch)(url, {
      headers: {
        Accept: "application/json",
        ...providerHeaders(provider),
      },
      signal: controller.signal,
    });
    let body: unknown = null;
    try {
      body = await response.json();
    } catch {
      body = null;
    }
    if (response.status === 404) return null;
    if (response.status === 429) {
      const retryAfter = response.headers.get("Retry-After");
      const retryAfterMs = retryAfter ? Math.max(0, Number(retryAfter) * 1000) : 60_000;
      throw new ProviderError("Rate limited", response.status, Number.isFinite(retryAfterMs) ? retryAfterMs : 60_000);
    }
    if (!response.ok) throw new ProviderError(`HTTP ${response.status}`, response.status);
    return { status: response.status, body, retryAfterMs: undefined };
  } catch (error) {
    if (error instanceof ProviderError) throw error;
    if (options.signal?.aborted || controller.signal.aborted) throw new ProviderError("Aborted");
    throw new ProviderError(error instanceof Error ? error.message : "Network error");
  } finally {
    clearTimeout(timeout);
    options.signal?.removeEventListener("abort", abort);
  }
}

function providerHeaders(provider: LyricsSource): Record<string, string> {
  if (provider === "lrclib") return { "Lrclib-Client": CLIENT_ID };
  if (provider === "lastwave") return { "X-Client-ID": CLIENT_ID };
  return {};
}

function makeResult(
  track: LyricsTrack,
  source: Exclude<LyricsSource, "embedded">,
  lyrics: string | null,
  synced: boolean,
  matchedDurationSecs?: number | null,
): ResolvedTrackLyrics | null {
  const value = text(lyrics);
  if (!value) return null;
  const hasTimestamps = /(^|\n)\s*\[\d{1,2}:\d{2}(?:\.\d{1,3})?\]/.test(value);
  return {
    lyrics: value,
    sync_format: synced || hasTimestamps ? "lrc" : "plain",
    track_id: track.id,
    source,
    matchedDurationSecs: matchedDurationSecs ?? undefined,
  };
}

function lrcTimestamp(seconds: number): string {
  const mins = Math.floor(seconds / 60);
  const secs = Math.floor(seconds % 60);
  const hundredths = Math.floor((seconds % 1) * 100);
  return `[${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}.${String(hundredths).padStart(2, "0")}]`;
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return value != null && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : null;
}

function asArray(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

function mapLrcLib(track: LyricsTrack, body: unknown): ResolvedTrackLyrics | null {
  const record = asRecord(body);
  if (!record) return null;
  const synced = text(record.syncedLyrics);
  const plain = text(record.plainLyrics);
  const duration = numberValue(record.duration);
  return makeResult(track, "lrclib", synced ?? plain, synced != null, duration);
}

interface LastWaveLine {
  start?: unknown;
  text?: unknown;
}

function mapLastWave(track: LyricsTrack, body: unknown): ResolvedTrackLyrics | null {
  const record = asRecord(body);
  if (!record) return null;
  const synced = text(record.syncedLyrics);
  const plain = text(record.plainLyrics);
  const lines = asArray(record.lines) as LastWaveLine[];
  const lineLrc = lines.length > 0
    ? lines.map((line) => {
        const start = nonnegativeNumber(line?.start);
        const lineText = text(line?.text);
        return start != null && lineText ? `${lrcTimestamp(start / 1000)}${lineText}` : null;
      }).filter((line): line is string => line != null).join("\n") || null
    : null;
  const duration = numberValue(record.durationMs) != null
    ? numberValue(record.durationMs)! / 1000
    : numberValue(record.duration);
  return makeResult(track, "lastwave", lineLrc ?? synced ?? plain, synced != null || lineLrc != null, duration);
}

function mapOvh(track: LyricsTrack, body: unknown): ResolvedTrackLyrics | null {
  const record = asRecord(body);
  return makeResult(track, "lyrics_ovh", text(record?.lyrics), false);
}

function titleMatches(candidate: string, expected: string): boolean {
  const a = normalize(candidate);
  const b = normalize(expected);
  if (!a || !b) return candidate.trim() === expected.trim();
  return a === b || (b.length > 3 && a.startsWith(`${b} `));
}

function artistMatches(candidate: string, expected: string): boolean {
  const a = normalize(candidate);
  const b = normalize(expected);
  if (!a || !b) return candidate.trim() === expected.trim();
  return a === b || a.includes(b) || b.includes(a);
}

function durationMatches(candidate: number | null, expected: number | null, synced: boolean): boolean {
  if (candidate == null || expected == null) return true;
  const tolerance = synced ? 3 : 15;
  return Math.abs(candidate - expected) <= tolerance;
}

function resultMatchesTrack(
  track: LyricsTrack,
  result: ResolvedTrackLyrics | null,
): result is ResolvedTrackLyrics {
  return result != null && durationMatches(
    result.matchedDurationSecs ?? null,
    trackDuration(track),
    result.sync_format === "lrc",
  );
}

interface Candidate {
  title: string;
  artist: string;
  album?: string | null;
  durationSecs: number | null;
  body: unknown;
}

function candidateFromLrcLib(track: LyricsTrack, value: unknown): Candidate | null {
  const record = asRecord(value);
  if (!record) return null;
  const title = text(record.trackName) ?? text(record.name) ?? text(record.title);
  const artist = text(record.artistName) ?? text(record.artist);
  if (!title || !artist) return null;
  const synced = text(record.syncedLyrics) != null;
  const duration = numberValue(record.duration);
  if (!titleMatches(title, trackTitle(track) ?? "") ||
      !artistMatches(artist, trackArtist(track) ?? "") ||
      !durationMatches(duration, trackDuration(track), synced)) return null;
  return { title, artist, album: text(record.albumName), durationSecs: duration, body: record };
}

function candidateFromLastWave(track: LyricsTrack, value: unknown): Candidate | null {
  const record = asRecord(value);
  if (!record) return null;
  const title = text(record.title) ?? text(record.name) ?? text(record.trackName);
  const artist = text(record.artist) ?? text(record.artistName);
  if (!title || !artist) return null;
  const durationMs = numberValue(record.durationMs);
  const duration = durationMs != null ? durationMs / 1000 : numberValue(record.duration);
  const synced = text(record.syncedLyrics) != null || asArray(record.lines).length > 0;
  if (!titleMatches(title, trackTitle(track) ?? "") ||
      !artistMatches(artist, trackArtist(track) ?? "") ||
      !durationMatches(duration, trackDuration(track), synced)) return null;
  return { title, artist, album: text(record.album), durationSecs: duration, body: record };
}

function candidateFromOvh(track: LyricsTrack, value: unknown): Candidate | null {
  const record = asRecord(value);
  if (!record) return null;
  const title = text(record.title) ?? text(record.title_short);
  const artistRecord = asRecord(record.artist);
  const artist = text(artistRecord?.name);
  if (!title || !artist) return null;
  const duration = numberValue(record.duration);
  if (!titleMatches(title, trackTitle(track) ?? "") ||
      !artistMatches(artist, trackArtist(track) ?? "") ||
      !durationMatches(duration, trackDuration(track), false)) return null;
  const albumRecord = asRecord(record.album);
  return { title, artist, album: text(albumRecord?.title), durationSecs: duration, body: record };
}

function lrcLibUrl(track: LyricsTrack, title: string, includeAlbum: boolean): string {
  const url = new URL("https://lrclib.net/api/get");
  url.searchParams.set("artist_name", trackArtist(track) ?? "");
  url.searchParams.set("track_name", title);
  if (includeAlbum && trackAlbum(track)) url.searchParams.set("album_name", trackAlbum(track)!);
  const duration = trackDuration(track);
  if (duration != null) url.searchParams.set("duration", String(Math.round(duration)));
  return url.toString();
}

function lastWaveUrl(track: LyricsTrack, title: string, includeAlbum: boolean): string {
  const url = new URL("https://clashgram.org/api/get");
  url.searchParams.set("artist_name", trackArtist(track) ?? "");
  url.searchParams.set("track_name", title);
  if (includeAlbum && trackAlbum(track)) url.searchParams.set("album_name", trackAlbum(track)!);
  const duration = trackDuration(track);
  if (duration != null) url.searchParams.set("duration", String(Math.round(duration)));
  return url.toString();
}

function ovhUrl(artist: string, title: string): string {
  return `https://api.lyrics.ovh/v1/${encodeURIComponent(artist)}/${encodeURIComponent(title)}`;
}

async function tryProvider(
  track: LyricsTrack,
  options: ResolveLyricsOptions,
  provider: Exclude<LyricsSource, "embedded">,
): Promise<ResolvedTrackLyrics | null> {
  const title = trackTitle(track);
  const artist = trackArtist(track);
  if (!title || !artist) return null;
  const simplified = simplifiedTitle(title);
  const titles = [...new Set([title, simplified].filter((value) => value.length > 0))];

  if (provider === "lyrics_ovh") {
    for (const candidateTitle of titles) {
      for (let attempt = 0; attempt < 2; attempt++) {
        const response = await fetchProviderJson(ovhUrl(artist, candidateTitle), options, provider);
        if (response) {
          const result = mapOvh(track, response.body);
          if (result) return result;
        }
        if (attempt === 0) await new Promise((resolve) => setTimeout(resolve, 250));
      }
    }
    const searchUrl = `https://api.lyrics.ovh/suggest/${encodeURIComponent(title)}`;
    const response = await fetchProviderJson(searchUrl, options, provider);
    const candidates = asArray(asRecord(response?.body)?.data)
      .map((value) => candidateFromOvh(track, value))
      .filter((candidate): candidate is Candidate => candidate != null);
    for (const candidate of candidates) {
      const fetched = await fetchProviderJson(ovhUrl(candidate.artist, candidate.title), options, provider);
      const result = fetched ? mapOvh(track, fetched.body) : null;
      if (result) return result;
    }
    return null;
  }

  const makeUrl = provider === "lrclib" ? lrcLibUrl : lastWaveUrl;
  for (const candidateTitle of titles) {
    for (const includeAlbum of [true, false]) {
      const response = await fetchProviderJson(makeUrl(track, candidateTitle, includeAlbum), options, provider);
      if (!response) continue;
      const result = provider === "lrclib"
        ? mapLrcLib(track, response.body)
        : mapLastWave(track, response.body);
      const candidate = provider === "lrclib"
        ? candidateFromLrcLib(track, response.body)
        : candidateFromLastWave(track, response.body);
      if (candidate && resultMatchesTrack(track, result)) return result;
    }
  }

  // A search fallback recovers tracks whose album tag or title suffix differs.
  const searchUrl = provider === "lrclib"
    ? `https://lrclib.net/api/search?${new URLSearchParams({ artist_name: artist, track_name: title }).toString()}`
    : `https://clashgram.org/v1/search?${new URLSearchParams({ q: `${artist} ${title}` }).toString()}`;
  const response = await fetchProviderJson(searchUrl, options, provider);
  const values = provider === "lrclib"
    ? asArray(response?.body)
    : asArray(asRecord(response?.body)?.results);
  const candidates = values
    .map((value) => provider === "lrclib"
      ? candidateFromLrcLib(track, value)
      : candidateFromLastWave(track, value))
    .filter((candidate): candidate is Candidate => candidate != null);
  for (const candidate of candidates) {
    if (provider === "lrclib") {
      const result = mapLrcLib(track, candidate.body);
      if (resultMatchesTrack(track, result)) return result;
    } else {
      const fetched = await fetchProviderJson(
        `https://clashgram.org/v1/lyrics?${new URLSearchParams({
          title: candidate.title,
          artist: candidate.artist,
          ...(candidate.durationSecs != null ? { duration: String(candidate.durationSecs) } : {}),
        }).toString()}`,
        options,
        provider,
      );
      const fetchedCandidate = fetched ? candidateFromLastWave(track, fetched.body) : null;
      const result = fetched && fetchedCandidate ? mapLastWave(track, fetched.body) : null;
      if (resultMatchesTrack(track, result)) return result;
    }
  }
  return null;
}

/** Resolve external lyrics only. Embedded lyrics are handled by resolveTrackLyrics. */
export async function resolveExternalLyrics(
  track: LyricsTrack,
  options: ResolveLyricsOptions,
): Promise<ResolvedTrackLyrics | null> {
  if (!options.enabled) return null;
  const key = cacheKey(track);
  const cached = cachedValue(key);
  if (cached) return cached;
  if (!options.online || !browserOnline() || cachedNegative(key)) return null;

  for (const provider of ["lrclib", "lastwave", "lyrics_ovh"] as const) {
    const providerKey = `${provider}:${key}`;
    if ((PROVIDER_BACKOFF.get(providerKey) ?? 0) > Date.now()) continue;
    try {
      abortError(options.signal);
      const result = await tryProvider(track, options, provider);
      if (result) {
        PROVIDER_BACKOFF.delete(providerKey);
        putPositive(key, result);
        return result;
      }
    } catch (error) {
      if (options.signal?.aborted) return null;
      if (error instanceof ProviderError && error.status === 429) {
        // Back off only this provider. The next provider can still satisfy the
        // request instead of a single 429 suppressing the whole fallback chain.
        PROVIDER_BACKOFF.set(
          providerKey,
          Date.now() + Math.min(error.retryAfterMs ?? 60_000, NEGATIVE_TTL_MS),
        );
        continue;
      }
      // Network and server errors fall through to the next provider.
    }
  }
  putNegative(key);
  return null;
}

/**
 * Resolve lyrics for a track, preserving embedded lyrics as the first choice.
 * The embedded callback is injected because desktop and web use different API
 * client instances while sharing this module.
 */
export async function resolveTrackLyrics(
  track: LyricsTrack,
  options: ResolveLyricsOptions,
): Promise<ResolvedTrackLyrics | null> {
  if (options.getEmbedded && track.id > 0) {
    try {
      const embedded = await options.getEmbedded(track.id);
      if (embedded && text(embedded.lyrics)) {
        return { ...embedded, source: "embedded" };
      }
    } catch {
      // A local/unreachable server must not prevent an enabled online lookup.
    }
  }
  return resolveExternalLyrics(track, options);
}

/** Subscribe to browser connectivity changes; returns an unsubscribe function. */
export function subscribeOnlineStatus(callback: (online: boolean) => void): () => void {
  if (typeof window === "undefined") return () => {};
  const update = () => callback(browserOnline());
  window.addEventListener("online", update);
  window.addEventListener("offline", update);
  return () => {
    window.removeEventListener("online", update);
    window.removeEventListener("offline", update);
  };
}

export function currentOnlineStatus(): boolean {
  return browserOnline();
}

/** Exported for focused parser/matcher tests and for Android parity tests. */
export const lyricsProviderTestUtils = {
  normalize,
  simplifiedTitle,
  titleMatches,
  artistMatches,
  durationMatches,
  lrcTimestamp,
  cacheKey,
};
