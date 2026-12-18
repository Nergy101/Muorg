import { describe, expect, it } from "vitest";
import { countSmartTransformOutcomes } from "./smartTransformOutcome";
import type { SmartTransformOutcomeEntry } from "./smartTransformOutcome";

const entry = (
  status: SmartTransformOutcomeEntry["status"],
  error: string | null = null,
): SmartTransformOutcomeEntry => ({ status, error });

describe("countSmartTransformOutcomes", () => {
  it("counts only clean applied and rolled-back entries as successes", () => {
    expect(
      countSmartTransformOutcomes([
        entry("applied"),
        entry("applied", "catalog outcome unconfirmed"),
        entry("unconfirmed", "move outcome unconfirmed"),
        entry("rolled-back"),
        entry("rolled-back", "divergent storage evidence"),
        entry("pending", "interrupted before a terminal outcome"),
      ]),
    ).toEqual({
      applied: 1,
      rolledBack: 1,
      failed: 0,
      rollbackFailed: 0,
      unconfirmed: 4,
    });
  });

  it("keeps original apply failures and confirmed rollback failures out of unconfirmed", () => {
    expect(
      countSmartTransformOutcomes([
        entry("failed", "original move failed"),
        entry("rollback-failed", "destination exists"),
        entry("unconfirmed"),
      ]),
    ).toEqual({
      applied: 0,
      rolledBack: 0,
      failed: 1,
      rollbackFailed: 1,
      unconfirmed: 1,
    });
  });
});
