import type { SmartTransformManifestEntry } from "../api";

export type SmartTransformOutcomeEntry = Pick<
  SmartTransformManifestEntry,
  "status" | "error"
>;

export interface SmartTransformOutcomeCounts {
  applied: number;
  rolledBack: number;
  failed: number;
  rollbackFailed: number;
  unconfirmed: number;
}

/**
 * Count only clean, confirmed outcomes as successes. Error-bearing legacy
 * `applied`/`rolled-back` rows and nonterminal errors remain visible as
 * unconfirmed instead of being presented as successful moves.
 */
export function countSmartTransformOutcomes(
  entries: readonly SmartTransformOutcomeEntry[],
): SmartTransformOutcomeCounts {
  const counts: SmartTransformOutcomeCounts = {
    applied: 0,
    rolledBack: 0,
    failed: 0,
    rollbackFailed: 0,
    unconfirmed: 0,
  };
  for (const entry of entries) {
    const hasError = entry.error !== null && entry.error !== undefined;
    switch (entry.status) {
      case "applied":
        if (hasError) counts.unconfirmed += 1;
        else counts.applied += 1;
        break;
      case "rolled-back":
        if (hasError) counts.unconfirmed += 1;
        else counts.rolledBack += 1;
        break;
      case "unconfirmed":
        counts.unconfirmed += 1;
        break;
      case "failed":
        counts.failed += 1;
        break;
      case "rollback-failed":
        counts.rollbackFailed += 1;
        break;
      default:
        if (hasError) counts.unconfirmed += 1;
        break;
    }
  }
  return counts;
}
