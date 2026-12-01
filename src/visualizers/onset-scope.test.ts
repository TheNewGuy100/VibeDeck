import { describe, expect, it } from 'vitest';
import { appendFrames, laneCeiling, SCOPE_FRAMES } from './onset-scope';

const frame = (number: number, rise = 0, threshold = 0) => ({ frame: number, rise: [rise, 0, 0], threshold: [threshold, 0, 0], hit: [false, false, false] });

describe('attack graph', () => {
  it('keeps only the last seconds', () => {
    const kept = appendFrames(Array.from({ length: SCOPE_FRAMES }, (_, n) => frame(n + 1)), [frame(SCOPE_FRAMES + 1)]);
    expect(kept).toHaveLength(SCOPE_FRAMES);
    expect(kept[0]!.frame).toBe(2);
  });

  it('scales a lane to what is in sight, without blowing up a quiet one', () => {
    expect(laneCeiling([frame(1, 0.02, 0.05)], 0)).toBe(0.25);
    expect(laneCeiling([frame(1, 0.9, 0.4), frame(2, 0.1, 1.2)], 0)).toBe(1.2);
  });
});
