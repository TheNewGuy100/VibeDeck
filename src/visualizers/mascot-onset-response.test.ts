import { describe, expect, it } from 'vitest';
import { createMascotOnsetState, drawingOrder, quietOnsets, readOnsets, stepMascotOnsets, type OnsetBand } from './mascot-onset-response';

const bands = (hits: number[], strength = 1, presence = 0): OnsetBand[] => hits.map((count) => ({ hits: count, strength, presence }));

/** Steps at 60 frames a second and answers the first arc's depth at each one. */
function run(state: ReturnType<typeof createMascotOnsetState>, ms: number, frame = 1000 / 60, from = state.lastTimeMs ?? 0) {
  const depths: number[] = [];
  for (let time = from + frame; time <= from + ms; time += frame) depths.push(stepMascotOnsets(state, time)[0]!.depth);
  return depths;
}

function ready() {
  const state = createMascotOnsetState();
  readOnsets(state, bands([5, 5, 5]));
  stepMascotOnsets(state, 0);
  return state;
}

describe('mascot onset response', () => {
  it('takes the first answer as the starting count, not as a hit', () => {
    const state = createMascotOnsetState();
    readOnsets(state, bands([40, 12, 7]));
    stepMascotOnsets(state, 0);
    expect(run(state, 100).every((depth) => depth === 0)).toBe(true);
    expect(state.arcs.map((arc) => arc.hits)).toEqual([0, 0, 0]);
  });

  it('moves only the arc that was hit, and brings it to the front', () => {
    const state = ready();
    readOnsets(state, bands([5, 6, 5]));
    stepMascotOnsets(state, 16);
    stepMascotOnsets(state, 60);
    expect(state.arcs[1]!.depth).toBeGreaterThan(0.7);
    expect(state.arcs[0]!.depth).toBe(0);
    expect(state.arcs[2]!.depth).toBe(0);
    expect(drawingOrder(state.arcs).at(-1)).toBe(1);
  });

  it('leaps fast, comes back past rest a little and settles', () => {
    const state = ready();
    readOnsets(state, bands([6, 5, 5]));
    const depths = run(state, 800, 4);
    const peak = Math.max(...depths);
    expect(peak).toBeGreaterThan(0.8);
    expect(peak).toBeLessThanOrEqual(1.2);
    expect((depths.indexOf(peak) + 1) * 4).toBeLessThan(90);
    expect(Math.min(...depths)).toBeLessThan(0);
    expect(Math.abs(depths.at(-1)!)).toBeLessThan(0.02);
  });

  it('leaps nearly the same on a weaker hit, only a little less', () => {
    const strong = ready();
    const weak = ready();
    readOnsets(strong, bands([6, 5, 5], 1));
    readOnsets(weak, bands([6, 5, 5], 0.3));
    const ratio = Math.max(...run(weak, 200)) / Math.max(...run(strong, 200));
    expect(ratio).toBeGreaterThan(0.75);
    expect(ratio).toBeLessThan(0.95);
  });

  it('does not repeat a hit while the count stays', () => {
    const state = ready();
    readOnsets(state, bands([6, 5, 5]));
    run(state, 600);
    readOnsets(state, bands([6, 5, 5]));
    expect(state.arcs[0]!.hits).toBe(1);
    expect(Math.max(...run(state, 100).map(Math.abs))).toBeLessThan(0.03);
  });

  it('moves about the same at 30 and at 60 frames a second', () => {
    const fast = ready();
    const slow = ready();
    readOnsets(fast, bands([6, 5, 5]));
    readOnsets(slow, bands([6, 5, 5]));
    // The same 120 ms in frames that land on the same instant.
    run(fast, 120, 15);
    run(slow, 120, 30);
    expect(fast.lastTimeMs).toBe(slow.lastTimeMs);
    expect(Math.abs(fast.arcs[0]!.depth - slow.arcs[0]!.depth)).toBeLessThan(0.12);
  });

  it('follows each curve in the direct mode, with no hit needed', () => {
    const state = ready();
    const curve = (drive: number[]) => bands([5, 5, 5]).map((band, index) => ({ ...band, drive: drive[index]! }));
    readOnsets(state, curve([0.3, 0.9, 0]));
    for (let time = 15; time <= 150; time += 15) stepMascotOnsets(state, time, true);
    expect(state.arcs[0]!.depth).toBeCloseTo(0.3, 1);
    expect(state.arcs[1]!.depth).toBeCloseTo(0.9, 1);
    expect(state.arcs[2]!.depth).toBe(0);
    expect(drawingOrder(state.arcs).at(-1)).toBe(1);
    readOnsets(state, curve([0, 0, 0]));
    for (let time = 165; time <= 900; time += 15) stepMascotOnsets(state, time, true);
    expect(state.arcs[1]!.depth).toBeLessThan(0.02);
  });

  it('raises presence for held sound without depth, and lets it go when the music stops', () => {
    const state = ready();
    readOnsets(state, bands([5, 5, 5], 1, 0.9));
    run(state, 500);
    expect(state.arcs[0]!.presence).toBeGreaterThan(0.85);
    expect(state.arcs[0]!.depth).toBe(0);
    quietOnsets(state);
    run(state, 2000);
    expect(state.arcs[0]!.presence).toBeLessThan(0.01);
  });
});
