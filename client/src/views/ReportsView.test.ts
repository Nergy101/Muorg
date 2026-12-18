import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import { createPinia, type Pinia } from "pinia";
import ReportsView from "./ReportsView.vue";
import { useCatalogStore } from "../stores/catalog";
import { usePlaylistStore } from "../stores/playlists";
import { currentView, navigate } from "../state/navigation";
import type { CatalogTrack } from "../types";
import type { DuplicateResolveResponse } from "../api/catalog";

const mocks = vi.hoisted(() => ({ resolveDuplicate: vi.fn() }));
vi.mock("../api/catalog", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../api/catalog")>();
  return { ...actual, resolveDuplicate: mocks.resolveDuplicate };
});
vi.mock("@shared/components/FeatherIcon.vue", () => ({
  default: { props: ["name"], template: '<span aria-hidden="true"></span>' },
}));

function track(id: number, overrides: Partial<CatalogTrack> = {}): CatalogTrack {
  return {
    id,
    path: `/music/copy-${id}.mp3`,
    root_id: 1,
    title: "Song",
    artist: "Artist",
    album: "Album",
    album_artist: "Artist",
    featuring: null,
    year: 2000,
    genre: "Genre",
    track_number: 1,
    disc_number: 1,
    duration_secs: 180,
    format: "mp3",
    mtime_secs: 1_700_000_000,
    has_cover: true,
    rating: 2,
    play_count: 2,
    last_played_at: 100,
    archived_at: null,
    deleted_at: null,
    ...overrides,
  } as CatalogTrack;
}

function get<T extends HTMLElement = HTMLElement>(selector: string): T {
  const element = document.body.querySelector<T>(selector);
  if (!element) throw new Error(`Missing element: ${selector}`);
  return element;
}

async function flush(): Promise<void> {
  await new Promise<void>((resolve) => setTimeout(resolve, 0));
  await nextTick();
}

async function setSelect(selector: string, value: string): Promise<void> {
  const select = get<HTMLSelectElement>(selector);
  select.value = value;
  select.dispatchEvent(new Event("change", { bubbles: true }));
  await nextTick();
}

async function confirmArchive(): Promise<void> {
  const input = get<HTMLInputElement>('[data-testid="archive-confirm"]');
  input.checked = true;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
  await nextTick();
}

let app: ReturnType<typeof createApp> | null = null;
let root: HTMLElement | null = null;
let pinia: Pinia;

beforeEach(() => {
  mocks.resolveDuplicate.mockReset();
  navigate({ name: "home" });
  pinia = createPinia();
  localStorage.clear();
  sessionStorage.clear();
});

afterEach(() => {
  app?.unmount();
  app = null;
  root?.remove();
  root = null;
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

describe("desktop duplicate report resolution", () => {
  it("opens a live duplicate group, confirms archive, and applies the returned keeper/loser state", async () => {
    const group = [
      track(1),
      track(2, { title: " song ", artist: " artist ", album: "ALBUM", rating: 5, play_count: 3 }),
    ];
    const response = {
      keeper: { ...group[0], rating: 5, play_count: 5 },
      archived_loser: { ...group[1], archived_at: 123, deleted_at: 123 },
    } as DuplicateResolveResponse;
    mocks.resolveDuplicate.mockResolvedValue(response);

    const store = useCatalogStore(pinia);
    store.tracks = [...group];
    store.selectedTrackIds = [2];
    store.queueTrackIds = [2, 1];
    store.queueSplitIndex = 2;
    store.activePlaylistTrackIds = [2, 1];
    store.activePlaylistEntryIds = [20, 10];
    store.currentPlayingTrackId = 2;
    const playlistStore = usePlaylistStore(pinia);
    const loadPlaylists = vi.spyOn(playlistStore, "loadPlaylists").mockResolvedValue(undefined);

    root = document.createElement("div");
    document.body.append(root);
    app = createApp(ReportsView);
    app.use(pinia);
    app.mount(root);
    await flush();

    get('[data-testid="report-card-duplicates"]').click();
    await flush();
    expect(store.reportFilter).toBe("duplicates");
    expect(currentView.value.name).toBe("reports");
    expect(document.body.querySelectorAll('[data-testid="duplicate-group"]')).toHaveLength(1);
    expect(document.body.textContent).toContain("Archiving keeps the losing file on disk or remote storage");

    get('[data-testid="resolve-group-0"]').click();
    await flush();
    expect(get('[role="dialog"]').getAttribute("aria-modal")).toBe("true");
    await setSelect('[data-testid="keeper-select"]', "1");
    await setSelect('[data-testid="duplicate-select"]', "2");
    expect(get<HTMLButtonElement>('[data-testid="resolve-duplicate"]').disabled).toBe(true);
    await confirmArchive();
    get('[data-testid="resolve-duplicate"]').click();
    await flush();

    expect(mocks.resolveDuplicate).toHaveBeenCalledWith(
      expect.objectContaining({ keeperId: 1, duplicateId: 2, ratingChoice: "max" }),
    );
    expect(store.tracks.map((item) => item.id)).toEqual([1]);
    expect(store.tracks[0]).toMatchObject({ rating: 5, play_count: 5 });
    expect(store.selectedTrackIds).toEqual([1]);
    expect(store.queueTrackIds).toEqual([1]);
    expect(store.queueSplitIndex).toBe(1);
    expect(store.activePlaylistTrackIds).toEqual([1]);
    expect(store.activePlaylistEntryIds).toEqual([20]);
    expect(store.currentPlayingTrackId).toBe(1);
    expect(loadPlaylists).toHaveBeenCalledTimes(1);
    expect(document.body.textContent).toContain("No duplicate tracks remain");
    expect(document.body.textContent).toContain("its file remains on disk or remote storage at its current path");
    expect(document.body.textContent).toContain("hidden from the library");
  });
});
