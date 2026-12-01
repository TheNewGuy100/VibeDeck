/**
 * The arithmetic of a virtual list: which rows to draw for the part on screen, and how much empty space stands
 * in for the others. No DOM here (see components/VirtualList.vue).
 */

export interface RowRange { start: number; end: number }

export type WindowEntry =
  | { kind: 'row'; index: number }
  /** Empty space with the height of the rows left out. `before` is the index of the row that follows it. */
  | { kind: 'gap'; before: number; height: number };

/** Top of each row, plus the total height in the last position. */
export function rowOffsets(count: number, heightOf: (index: number) => number): number[] {
  const offsets = new Array<number>(count + 1);
  offsets[0] = 0;
  for (let index = 0; index < count; index++) offsets[index + 1] = offsets[index]! + heightOf(index);
  return offsets;
}

/** The row that covers the position `y`, clamped to the list. */
export function rowAt(offsets: number[], y: number): number {
  let low = 0;
  let high = offsets.length - 2;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (offsets[middle]! <= y) low = middle;
    else high = middle - 1;
  }
  return Math.max(0, low);
}

/** Rows between `top` and `bottom` (list coordinates), with `overscan` more on each side. `end` is excluded. */
export function visibleRange(offsets: number[], top: number, bottom: number, overscan: number): RowRange {
  const count = offsets.length - 1;
  if (count <= 0) return { start: 0, end: 0 };
  const first = rowAt(offsets, top);
  const last = rowAt(offsets, Math.max(top, bottom));
  return { start: Math.max(0, first - overscan), end: Math.min(count, last + 1 + overscan) };
}

/**
 * What to render, in order: the rows in range, the kept rows outside it (the focused one, the playing one) and
 * the gaps that keep every row at its real position, so the scrollbar behaves as with the whole list.
 */
export function windowEntries(offsets: number[], range: RowRange, keep: number[] = []): WindowEntry[] {
  const count = offsets.length - 1;
  const rows = new Set<number>();
  // The range may be the one of a longer list, before it is measured again: it never goes past the end
  // (a row that does not exist breaks the whole render), and one that fell off shows the last rows.
  const length = Math.max(0, range.end - range.start);
  const start = range.start < count ? Math.max(0, range.start) : Math.max(0, count - length);
  const end = Math.min(count, range.end);
  for (let index = start; index < end; index++) rows.add(index);
  for (const index of keep) if (index >= 0 && index < count) rows.add(index);
  const entries: WindowEntry[] = [];
  let next = 0;
  for (const index of [...rows].sort((a, b) => a - b)) {
    if (index > next) entries.push({ kind: 'gap', before: index, height: offsets[index]! - offsets[next]! });
    entries.push({ kind: 'row', index });
    next = index + 1;
  }
  if (next < count) entries.push({ kind: 'gap', before: count, height: offsets[count]! - offsets[next]! });
  return entries;
}
