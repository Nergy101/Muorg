import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  lyricsProviderTestUtils,
  resolveExternalLyrics,
  resolveTrackLyrics,
  type LyricsTrack,
} from "./lyricsProviders";

let nextId = 1000;

function track(overrides: Partial<LyricsTrack> = {}): LyricsTrack {
  return {
    id: nextId++,
    title: "One",
    artist: "Metallica",
    album: "One",
    duration_secs: 447,
    ...overrides,
  };
}

function json(body: unknown, status = 200, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", ...headers },
  });
}

function notFound(): Response {
  return new Response(null, { status: 404 });
}

beforeEach(() => {
  localStorage.clear();
});

describe("online lyrics resolver", () => {
  it("preserves non-Latin titles while normalizing accents and punctuation", () => {
    expect(lyricsProviderTestUtils.normalize("  Beyoncé & 夜に駆ける ")).toBe(
      "beyonce and 夜に駆ける",
    );
  });

  it("keeps embedded lyrics first and makes no external request when disabled", async () => {
    const current = track();
    const fetchImpl = vi.fn();
    const result = await resolveTrackLyrics(current, {
      enabled: false,
      online: true,
      getEmbedded: async () => ({
        lyrics: "embedded words",
        sync_format: "plain",
        track_id: current.id,
      }),
      fetchImpl: fetchImpl as typeof fetch,
    });

    expect(result?.source).toBe("embedded");
    expect(result?.lyrics).toBe("embedded words");
    expect(fetchImpl).not.toHaveBeenCalled();
  });

  it("retries LRCLIB without the album and returns synced lyrics", async () => {
    const current = track();
    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      const url = new URL(String(input));
      if (url.hostname === "lrclib.net" && url.pathname === "/api/get") {
        if (url.searchParams.has("album_name")) return notFound();
        return json({
          trackName: "One",
          artistName: "Metallica",
          duration: 447,
          plainLyrics: "plain words",
          syncedLyrics: "[00:01.00]synced words",
        });
      }
      throw new Error(`unexpected request: ${url}`);
    });

    const result = await resolveExternalLyrics(current, {
      enabled: true,
      online: true,
      fetchImpl: fetchImpl as typeof fetch,
    });

    expect(result?.source).toBe("lrclib");
    expect(result?.sync_format).toBe("lrc");
    expect(result?.lyrics).toBe("[00:01.00]synced words");
    expect(fetchImpl).toHaveBeenCalledTimes(2);
  });

  it("detects timestamped lyrics even in a plain provider field", async () => {
    const current = track();
    const fetchImpl = vi.fn(async () => json({
      trackName: "One",
      artistName: "Metallica",
      duration: 447,
      plainLyrics: "[00:01.00]timestamped words",
    }));

    const result = await resolveExternalLyrics(current, {
      enabled: true,
      online: true,
      fetchImpl: fetchImpl as typeof fetch,
    });

    expect(result?.sync_format).toBe("lrc");
    expect(result?.lyrics).toBe("[00:01.00]timestamped words");
  });

  it("falls back to LastWave and converts line timings to LRC", async () => {
    const current = track();
    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      const url = new URL(String(input));
      if (url.hostname === "lrclib.net") return notFound();
      if (url.hostname === "clashgram.org" && url.pathname === "/api/get") {
        return json({
          title: "One",
          artist: "Metallica",
          durationMs: 447000,
          plainLyrics: "plain words",
          lines: [{ start: 0, text: "first words" }, null, { start: 1000, text: "synced words" }],
        });
      }
      throw new Error(`unexpected request: ${url}`);
    });

    const result = await resolveExternalLyrics(current, {
      enabled: true,
      online: true,
      fetchImpl: fetchImpl as typeof fetch,
    });

    expect(result?.source).toBe("lastwave");
    expect(result?.sync_format).toBe("lrc");
    expect(result?.lyrics).toBe("[00:00.00]first words\n[00:01.00]synced words");
  });

  it("continues to later providers after a rate-limit response", async () => {
    const current = track();
    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      const url = new URL(String(input));
      if (url.hostname === "lrclib.net") {
        return json({ error: "slow down" }, 429, { "Retry-After": "0" });
      }
      if (url.hostname === "clashgram.org" && url.pathname === "/api/get") {
        return json({ title: "One", artist: "Metallica", plainLyrics: "last wave words", durationMs: 447000 });
      }
      throw new Error(`unexpected request: ${url}`);
    });

    const result = await resolveExternalLyrics(current, {
      enabled: true,
      online: true,
      fetchImpl: fetchImpl as typeof fetch,
    });

    expect(result?.source).toBe("lastwave");
    expect(result?.lyrics).toBe("last wave words");
  });

  it("uses lyrics.ovh as the final provider", async () => {
    const current = track();
    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      const url = new URL(String(input));
      if (url.hostname === "api.lyrics.ovh" && url.pathname.startsWith("/v1/")) {
        return json({ lyrics: "ovh words" });
      }
      return notFound();
    });

    const result = await resolveExternalLyrics(current, {
      enabled: true,
      online: true,
      fetchImpl: fetchImpl as typeof fetch,
    });

    expect(result?.source).toBe("lyrics_ovh");
    expect(result?.sync_format).toBe("plain");
    expect(result?.lyrics).toBe("ovh words");
  });

  it("passes duration to LastWave search and rejects a different version", async () => {
    const current = track();
    let requestedDuration: string | null = null;
    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      const url = new URL(String(input));
      if (url.hostname === "lrclib.net") return notFound();
      if (url.hostname === "clashgram.org" && url.pathname === "/api/get") return notFound();
      if (url.hostname === "clashgram.org" && url.pathname === "/v1/search") {
        return json({ results: [{ title: "One", artist: "Metallica", durationMs: 447000 }] });
      }
      if (url.hostname === "clashgram.org" && url.pathname === "/v1/lyrics") {
        requestedDuration = url.searchParams.get("duration");
        return json({
          title: "One (Radio Edit)",
          artist: "Metallica",
          durationMs: 302000,
          lines: [{ start: 1000, text: "wrong version" }],
        });
      }
      if (url.hostname === "api.lyrics.ovh") return json({ lyrics: "fallback words" });
      return notFound();
    });

    const result = await resolveExternalLyrics(current, {
      enabled: true,
      online: true,
      fetchImpl: fetchImpl as typeof fetch,
    });

    expect(requestedDuration).toBe("447");
    expect(result?.source).toBe("lyrics_ovh");
    expect(result?.lyrics).toBe("fallback words");
  });

  it("reuses cached lyrics without another request, including while offline", async () => {
    const current = track();
    const fetchImpl = vi.fn(async () => json({
      trackName: "One",
      artistName: "Metallica",
      duration: 447,
      plainLyrics: "cached words",
    }));
    const options = { enabled: true, online: true, fetchImpl: fetchImpl as typeof fetch };

    const first = await resolveExternalLyrics(current, options);
    const second = await resolveExternalLyrics(current, { ...options, online: false });

    expect(first?.lyrics).toBe("cached words");
    expect(second?.lyrics).toBe("cached words");
    expect(fetchImpl).toHaveBeenCalledTimes(1);
  });

  it("does not make a request while offline without a cached result", async () => {
    const fetchImpl = vi.fn();
    const result = await resolveExternalLyrics(track(), {
      enabled: true,
      online: false,
      fetchImpl: fetchImpl as typeof fetch,
    });

    expect(result).toBeNull();
    expect(fetchImpl).not.toHaveBeenCalled();
  });
});
