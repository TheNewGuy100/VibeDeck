import { describe, expect, it } from 'vitest';
import { shouldSimulateTouch } from './touch-simulation';

const all = { available: true, android: false, layoutMode: 'mobile', wanted: true };

describe('touch simulation', () => {
  it('turns on only when the four conditions hold', () => {
    expect(shouldSimulateTouch(all)).toBe(true);
    expect(shouldSimulateTouch({ ...all, available: false })).toBe(false);
    expect(shouldSimulateTouch({ ...all, android: true })).toBe(false);
    expect(shouldSimulateTouch({ ...all, wanted: false })).toBe(false);
  });

  it('needs the mobile layout picked by hand', () => {
    for (const layoutMode of ['auto', 'desktop', 'tv']) expect(shouldSimulateTouch({ ...all, layoutMode })).toBe(false);
  });
});
