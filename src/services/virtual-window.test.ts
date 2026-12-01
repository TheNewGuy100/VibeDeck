import { describe, expect, it } from 'vitest';
import { rowAt, rowOffsets, visibleRange, windowEntries, type WindowEntry } from './virtual-window';

const offsets = rowOffsets(100, () => 50);
const total = (entries: WindowEntry[]) => entries.reduce((sum, entry) => sum + (entry.kind === 'gap' ? entry.height : 50), 0);
const rows = (entries: WindowEntry[]) => entries.flatMap((entry) => (entry.kind === 'row' ? [entry.index] : []));

describe('virtual window', () => {
  it('accumulates rows of different heights', () => {
    expect(rowOffsets(3, (index) => (index + 1) * 10)).toEqual([0, 10, 30, 60]);
  });

  it('finds the row at a position and clamps outside the list', () => {
    expect([rowAt(offsets, -200), rowAt(offsets, 0), rowAt(offsets, 49), rowAt(offsets, 50), rowAt(offsets, 99999)]).toEqual([0, 0, 0, 1, 99]);
  });

  it('draws what is on screen plus the overscan', () => {
    expect(visibleRange(offsets, 1000, 1400, 4)).toEqual({ start: 16, end: 33 });
    expect(visibleRange(offsets, -500, 100, 4)).toEqual({ start: 0, end: 7 });
    expect(visibleRange(offsets, 4900, 5300, 4)).toEqual({ start: 94, end: 100 });
    expect(visibleRange([0], 0, 400, 4)).toEqual({ start: 0, end: 0 });
  });

  it('keeps the total height, whatever is rendered', () => {
    const entries = windowEntries(offsets, { start: 20, end: 30 }, [2, 80, -1, 500]);
    expect(rows(entries)).toEqual([2, ...Array.from({ length: 10 }, (_, at) => 20 + at), 80]);
    expect(total(entries)).toBe(5000);
    expect(entries[0]).toEqual({ kind: 'gap', before: 2, height: 100 });
    expect(entries.at(-1)).toEqual({ kind: 'gap', before: 100, height: 950 });
  });

  it('adds no gap when everything is in range', () => {
    expect(windowEntries(offsets, { start: 0, end: 100 }).every((entry) => entry.kind === 'row')).toBe(true);
  });
});

describe('a range left from a longer list', () => {
  const offsets = rowOffsets(20, () => 10);
  const rows = (start: number, end: number) => windowEntries(offsets, { start, end }).flatMap((entry) => (entry.kind === 'row' ? [entry.index] : []));

  it('stops at the end', () => {
    expect(rows(15, 40)).toEqual([15, 16, 17, 18, 19]);
  });

  it('shows the last rows when all of it fell off', () => {
    expect(rows(100, 105)).toEqual([15, 16, 17, 18, 19]);
  });
});
