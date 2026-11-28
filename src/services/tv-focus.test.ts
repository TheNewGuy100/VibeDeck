import { describe, expect, it } from 'vitest';
import { nextFocusIndex, type FocusBox } from './tv-focus';

const box = (left: number, top: number, width: number, height: number): FocusBox => ({ left, top, right: left + width, bottom: top + height });

describe('nextFocusIndex', () => {
  it('moves to the item in the same row when going sideways', () => {
    const current = box(100, 100, 100, 50);
    const row = [box(0, 100, 80, 50), box(220, 100, 80, 50), box(220, 300, 80, 50)];
    expect(nextFocusIndex(current, row, 'right')).toBe(1);
    expect(nextFocusIndex(current, row, 'left')).toBe(0);
  });

  it('moves up and down within the same column', () => {
    const current = box(100, 200, 100, 50);
    const column = [box(100, 60, 100, 50), box(100, 130, 100, 50), box(100, 400, 100, 50)];
    expect(nextFocusIndex(current, column, 'up')).toBe(1);
    expect(nextFocusIndex(current, column, 'down')).toBe(2);
  });

  it('prefers an item that overlaps on the cross axis over a closer one in another row', () => {
    const current = box(100, 100, 100, 50);
    const candidates = [box(260, 300, 100, 50), box(260, 110, 100, 50)];
    expect(nextFocusIndex(current, candidates, 'right')).toBe(1);
  });

  it('returns -1 when nothing lies in that direction', () => {
    const current = box(0, 0, 100, 50);
    expect(nextFocusIndex(current, [box(200, 0, 100, 50)], 'left')).toBe(-1);
    expect(nextFocusIndex(current, [], 'down')).toBe(-1);
  });
});
