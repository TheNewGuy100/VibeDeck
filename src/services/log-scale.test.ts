import { describe, expect, it } from 'vitest';
import { LOG_POSITIONS, movedValue, positionToValue, shortHz, valueToPosition } from './log-scale';

describe('log scale', () => {
  it('keeps the ends and gives each tenfold the same room', () => {
    expect([valueToPosition(20, 20, 20000), valueToPosition(20000, 20, 20000)]).toEqual([0, LOG_POSITIONS]);
    expect([valueToPosition(200, 20, 20000), valueToPosition(2000, 20, 20000)]).toEqual([333, 667]);
    expect([positionToValue(-5, 20, 20000), positionToValue(LOG_POSITIONS, 20, 20000)]).toEqual([20, 20000]);
  });

  it('moves by at least 1 Hz for each step of the keyboard', () => {
    expect(movedValue(valueToPosition(20, 20, 20000) + 1, 20, 20, 20000)).toBe(21);
    expect(movedValue(valueToPosition(25, 20, 20000) - 1, 25, 20, 20000)).toBe(24);
    expect(movedValue(valueToPosition(250, 20, 20000), 250, 20, 20000)).toBe(positionToValue(valueToPosition(250, 20, 20000), 20, 20000));
  });

  it('writes short frequencies', () => {
    expect([shortHz(180), shortHz(3500), shortHz(16000)]).toEqual(['180', '3,5k', '16k']);
  });
});
