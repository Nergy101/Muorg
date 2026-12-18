/**
 * Shared pure filtering/scoring for the Ctrl/⌘+K command palette. Both the
 * desktop and web palettes render from this: each app builds its entries
 * (actions, navigation, local music results) and this module decides what
 * matches the query, in what order, and how the list groups.
 *
 * Kept free of Vue and DOM so the root vitest suite covers it directly.
 */

/** One selectable row in the palette. Apps extend this with their payload. */
export interface PaletteEntry {
  /** Stable id — also used for the option's DOM id (aria-activedescendant). */
  id: string;
  /** Group title the row is rendered under ("Actions", "Navigate", "Music"…). */
  group: string;
  /** Primary text: matched and ranked first. */
  label: string;
  /** Secondary text (e.g. "Artist — Album"): matched after the label. */
  hint?: string;
  /** Extra search terms that are not displayed (genre, path, …). */
  keywords?: string;
}

export interface PaletteGroup<T extends PaletteEntry> {
  group: string;
  items: T[];
}

function escapeRegExp(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * Score one term against an entry's fields. Higher is a better match;
 * null means the term does not match anywhere.
 *
 *   exact label        120
 *   label prefix       100
 *   label word start    80   ("foo" matches "Foo Fighters")
 *   label substring     60
 *   hint substring      30
 *   keywords substring  20
 */
function scoreTerm(term: string, label: string, hint: string, keywords: string): number | null {
  if (label === term) return 120;
  if (label.startsWith(term)) return 100;
  if (new RegExp(`\\b${escapeRegExp(term)}`).test(label)) return 80;
  if (label.includes(term)) return 60;
  if (hint.includes(term)) return 30;
  if (keywords.includes(term)) return 20;
  return null;
}

/**
 * Score an entry against the whole query. Every whitespace-separated term
 * must match somewhere (AND semantics); the scores sum, so an entry matching
 * more terms in better fields ranks higher. An empty query scores 0 — every
 * entry matches, which is how the palette shows all actions before typing.
 */
export function scorePaletteEntry(
  query: string,
  entry: { label: string; hint?: string; keywords?: string },
): number | null {
  const q = query.trim().toLowerCase();
  if (!q) return 0;
  const label = entry.label.toLowerCase();
  const hint = (entry.hint ?? "").toLowerCase();
  const keywords = (entry.keywords ?? "").toLowerCase();
  let total = 0;
  for (const term of q.split(/\s+/)) {
    const s = scoreTerm(term, label, hint, keywords);
    if (s === null) return null;
    total += s;
  }
  return total;
}

/**
 * Filter and rank entries against the query: best score first, ties keep the
 * caller's original order (stable). An empty query returns every entry in
 * its original order — the palette's "show all actions" state.
 */
export function filterPaletteEntries<T extends PaletteEntry>(
  query: string,
  entries: readonly T[],
): T[] {
  if (!query.trim()) return [...entries];
  const scored: { entry: T; score: number; index: number }[] = [];
  entries.forEach((entry, index) => {
    const score = scorePaletteEntry(query, entry);
    if (score !== null) scored.push({ entry, score, index });
  });
  scored.sort((a, b) => b.score - a.score || a.index - b.index);
  return scored.map((s) => s.entry);
}

/**
 * Bucket a (already ranked) entry list into display groups. Group order
 * follows `groupOrder` — pass the unfiltered list's groups so "Actions"
 * stays on top even when a music result out-scores it; groups with no
 * matching entries are dropped. Groups missing from `groupOrder` append in
 * first-appearance order.
 */
export function groupPaletteEntries<T extends PaletteEntry>(
  entries: readonly T[],
  groupOrder?: readonly string[],
): PaletteGroup<T>[] {
  const order: string[] = [];
  const seen = new Set<string>();
  for (const g of groupOrder ?? entries.map((e) => e.group)) {
    if (!seen.has(g)) {
      seen.add(g);
      order.push(g);
    }
  }
  const buckets = new Map<string, T[]>();
  for (const entry of entries) {
    const bucket = buckets.get(entry.group);
    if (bucket) bucket.push(entry);
    else buckets.set(entry.group, [entry]);
    if (!seen.has(entry.group)) {
      seen.add(entry.group);
      order.push(entry.group);
    }
  }
  const groups: PaletteGroup<T>[] = [];
  for (const group of order) {
    const items = buckets.get(group);
    if (items && items.length > 0) groups.push({ group, items });
  }
  return groups;
}

/**
 * Move the active (highlighted) row by `delta`, wrapping around both ends —
 * ArrowDown on the last row returns to the first, ArrowUp on the first goes
 * to the last. Returns 0 for an empty list.
 */
export function moveActiveIndex(current: number, delta: number, length: number): number {
  if (length <= 0) return 0;
  return ((current + delta) % length + length) % length;
}
