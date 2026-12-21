/** Fisher-Yates shuffle without mutating the input. */
export function shuffleTrackIds(ids: readonly number[], random: () => number = Math.random): number[] {
  const shuffled = [...ids];
  for (let i = shuffled.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]];
  }
  return shuffled;
}

/**
 * Return context entries not yet played, preserving duplicates as separate
 * entries. Played IDs are removed one occurrence at a time.
 */
export function remainingContextTrackIds(
  contextIds: readonly number[],
  playedIds: readonly number[],
  skippedIds: readonly number[] = [],
): number[] {
  const remaining = [...contextIds];
  for (const id of [...playedIds, ...skippedIds]) {
    const index = remaining.indexOf(id);
    if (index >= 0) remaining.splice(index, 1);
  }
  return remaining;
}

/** First track for the next repeat-all cycle, avoiding an immediate repeat when possible. */
export function nextContextCycleStart(
  contextIds: readonly number[],
  currentTrackId: number | null,
): number | undefined {
  if (contextIds.length === 0) return undefined;
  if (contextIds.length === 1) return contextIds[0];
  return contextIds.find((id) => id !== currentTrackId) ?? contextIds[0];
}
