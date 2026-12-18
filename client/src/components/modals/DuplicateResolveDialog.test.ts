import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import DuplicateResolveDialog from "./DuplicateResolveDialog.vue";
import type { CatalogTrack } from "../../types";
import type { DuplicateResolveResponse } from "../../api/catalog";

const mocks = vi.hoisted(() => ({ resolveDuplicate: vi.fn() }));
vi.mock("../../api/catalog", () => ({ resolveDuplicate: mocks.resolveDuplicate }));

const cleanups: (() => void)[] = [];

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
    genre: "Old genre",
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

function pair(): CatalogTrack[] {
  return [
    track(1),
    track(2, {
      title: " song ",
      artist: " artist ",
      album: "ALBUM",
      genre: "New genre",
      year: 2001,
      rating: 5,
      play_count: 3,
      last_played_at: 200,
    }),
  ];
}

function responseFor(group: CatalogTrack[]): DuplicateResolveResponse {
  return {
    keeper: { ...group[0], play_count: 5, rating: 5 },
    archived_loser: { ...group[1], archived_at: 123, deleted_at: 123 },
  } as DuplicateResolveResponse;
}

function mountDialog(group: CatalogTrack[]) {
  const resolved: DuplicateResolveResponse[] = [];
  const cancel = vi.fn();
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(DuplicateResolveDialog, {
    open: true,
    group,
    backupBeforeWrite: true,
    onResolved: (response: DuplicateResolveResponse) => resolved.push(response),
    onCancel: cancel,
  });
  app.mount(root);
  cleanups.push(() => {
    app.unmount();
    root.remove();
  });
  return { resolved, cancel };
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

async function setChecked(selector: string): Promise<void> {
  const input = get<HTMLInputElement>(selector);
  input.checked = true;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
  await nextTick();
}

async function click(selector: string): Promise<void> {
  get(selector).click();
  await nextTick();
}

function normalizedText(): string {
  return (document.body.textContent ?? "").replace(/\s+/g, " ");
}

beforeEach(() => {
  mocks.resolveDuplicate.mockReset();
});

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  document.body.innerHTML = "";
});

describe("DuplicateResolveDialog", () => {
  it("requires explicit archive confirmation and sends the chosen pair, fields and rating", async () => {
    const group = pair();
    const response = responseFor(group);
    mocks.resolveDuplicate.mockResolvedValue(response);
    const view = mountDialog(group);
    await flush();

    expect(normalizedText()).toContain("keeps the file on disk (or in remote storage)");
    expect(normalizedText()).toContain("hidden from the library");
    expect(normalizedText()).toContain(group[1].path);
    const submit = get<HTMLButtonElement>('[data-testid="resolve-duplicate"]');
    expect(submit.disabled).toBe(true);

    await setSelect('[data-testid="keeper-select"]', "1");
    await setSelect('[data-testid="duplicate-select"]', "2");
    await setChecked('input[name="duplicate-field-genre"][value="duplicate"]');
    await setChecked('input[name="duplicate-rating"][value="duplicate"]');
    expect(submit.disabled).toBe(true);
    await setChecked('[data-testid="archive-confirm"]');
    expect(submit.disabled).toBe(false);
    await click('[data-testid="resolve-duplicate"]');
    await flush();

    expect(mocks.resolveDuplicate).toHaveBeenCalledTimes(1);
    expect(mocks.resolveDuplicate).toHaveBeenCalledWith({
      keeperId: 1,
      duplicateId: 2,
      fieldChoices: expect.objectContaining({ genre: "duplicate", title: "keeper" }),
      ratingChoice: "duplicate",
      backupBeforeWrite: true,
    });
    expect(view.resolved).toEqual([response]);
  });

  it("resolves one selected loser at a time in a larger group", async () => {
    const group = [...pair(), track(3, { title: "SONG", play_count: 8 })];
    mocks.resolveDuplicate.mockResolvedValue(responseFor(group));
    const view = mountDialog(group);
    await flush();

    expect(normalizedText()).toContain("Resolve one selected duplicate against the keeper at a time");
    expect(get<HTMLSelectElement>('[data-testid="keeper-select"]').options).toHaveLength(3);
    await setSelect('[data-testid="keeper-select"]', "1");
    expect(get<HTMLSelectElement>('[data-testid="duplicate-select"]').options).toHaveLength(2);
    await setSelect('[data-testid="duplicate-select"]', "2");
    await setChecked('[data-testid="archive-confirm"]');
    await click('[data-testid="resolve-duplicate"]');
    await flush();

    expect(mocks.resolveDuplicate).toHaveBeenCalledTimes(1);
    expect(mocks.resolveDuplicate.mock.calls[0][0]).toMatchObject({ keeperId: 1, duplicateId: 2 });
    expect(view.resolved).toHaveLength(1);
  });

  it("is a labelled modal and Escape cancels without calling the API", async () => {
    const view = mountDialog(pair());
    await flush();
    const dialog = get('[role="dialog"]');
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(dialog.getAttribute("aria-labelledby")).toBe("duplicate-resolve-title");
    expect(dialog.getAttribute("aria-describedby")).toBe("duplicate-resolve-description");

    dialog.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await nextTick();
    expect(view.cancel).toHaveBeenCalledTimes(1);
    expect(mocks.resolveDuplicate).not.toHaveBeenCalled();
  });

  it("shows an actionable error and does not emit resolved when the call fails", async () => {
    mocks.resolveDuplicate.mockRejectedValue(new Error("not a duplicate pair"));
    const view = mountDialog(pair());
    await flush();
    await setChecked('[data-testid="archive-confirm"]');
    await click('[data-testid="resolve-duplicate"]');
    await flush();

    expect(get('[role="alert"]').textContent).toContain("not a duplicate pair");
    expect(view.resolved).toHaveLength(0);
    expect(get<HTMLButtonElement>('[data-testid="resolve-duplicate"]').disabled).toBe(false);
  });
});
