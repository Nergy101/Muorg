import { buildTransformPath } from "@shared/utils/pathFormat";
import type {
  SmartTransformDiffItem,
  SmartTransformManifestStatus,
  SmartTransformPlanItem,
} from "@shared/api";
import type { CatalogTrack } from "./types";

/** One track whose path matches the origin pattern, with its rewritten path. */
export interface TransformMatch {
  track: CatalogTrack;
  newPath: string;
}

/**
 * Tracks whose path matches `originTemplate`, each paired with the path
 * `destTemplate` rewrites it to. A track whose rewritten path is identical to
 * its current one is not a match — there is nothing to apply.
 *
 * Mirrors the desktop app's Smart Transform match list (SmartTransformPanel),
 * built on the same shared `buildTransformPath`.
 */
export function computeTransformMatches(
  tracks: readonly CatalogTrack[],
  originTemplate: string,
  destTemplate: string,
): TransformMatch[] {
  const origin = originTemplate.trim();
  const dest = destTemplate.trim();
  if (!origin || !dest) return [];
  const matches: TransformMatch[] = [];
  for (const track of tracks) {
    const newPath = buildTransformPath(origin, dest, track.path);
    if (newPath && newPath !== track.path) matches.push({ track, newPath });
  }
  return matches;
}

/** The subset of `matches` whose track id is in `selectedIds`, as the plain
 *  `{ id, newPath }` shape the rename and collision-check endpoints take. */
export function planSelectedRenames(
  matches: readonly TransformMatch[],
  selectedIds: ReadonlySet<number>,
): SmartTransformPlanItem[] {
  return matches
    .filter((m) => selectedIds.has(m.track.id))
    .map((m) => ({ id: m.track.id, newPath: m.newPath }));
}

/** Apply is authorized only for the exact, non-empty, all-ready server diff. */
export function isSmartTransformPreviewReady(
  items: readonly SmartTransformDiffItem[],
  expectedCount: number,
): boolean {
  return (
    items.length > 0 &&
    items.length === expectedCount &&
    items.every((item) => item.status === "ready")
  );
}

export function canRollbackSmartTransform(status: SmartTransformManifestStatus): boolean {
  return ["applied", "partial", "unconfirmed", "rollback-failed"].includes(status);
}

export function smartTransformStatusLabel(status: string): string {
  const labels: Record<string, string> = {
    ready: "Ready",
    noop: "No change",
    "source-missing": "Source missing",
    exists: "Destination exists",
    duplicate: "Duplicate target",
    "catalog-owned": "Catalog owned",
    "outside-root": "Outside root",
    error: "Storage error",
    applied: "Applied",
    unconfirmed: "Unconfirmed",
    partial: "Partially applied",
    failed: "Failed",
    applying: "Applying",
    "rolling-back": "Rolling back",
    "rolled-back": "Rolled back",
    "rollback-failed": "Rollback failed",
  };
  return labels[status] ?? status.replace(/-/g, " ");
}
