import { describe, expect, it } from 'vitest';
import { bandBins, bandRangeHz, rangeLevel } from './audio-bands';

/** The first bin of each of the 32 bands. The Rust test `band_layout_matches_the_screen` holds the same table. */
const STARTS = [1, 1, 1, 1, 2, 2, 3, 4, 5, 7, 8, 10, 13, 16, 20, 25, 32, 39, 49, 61, 76, 94, 117, 145, 181, 224, 279, 346, 430, 534, 663, 824];

/** What the analyzer would publish for a pure tone: the bands holding its bin. */
function tone(hz: number) {
  const bin = Math.round(hz / (48000 / 2048));
  return STARTS.map((_, band) => {
    const { start, end } = bandBins(band, 32);
    return bin >= start && bin < end ? 1 : 0;
  });
}

describe('analyzer bands', () => {
  it('splits the bins as the analyzer does', () => {
    expect(STARTS.map((_, band) => bandBins(band, 32).start)).toEqual(STARTS);
    expect(bandBins(31, 32).end).toBe(1024);
  });

  it('hears a kick drum in the bass range and not in the voice one', () => {
    for (const hz of [47, 60, 94, 200]) {
      expect(rangeLevel(tone(hz), 20, 250)).toBeGreaterThan(0.05);
      expect(rangeLevel(tone(hz), 300, 3500)).toBe(0);
    }
  });

  it('keeps higher tones out of the bass range', () => {
    for (const hz of [500, 1000, 3000]) {
      expect(rangeLevel(tone(hz), 20, 250)).toBe(0);
      expect(rangeLevel(tone(hz), 300, 3500)).toBeGreaterThan(0);
    }
    expect(rangeLevel(tone(8000), 300, 3500)).toBe(0);
    expect(rangeLevel(tone(8000), 4000, 16000)).toBeGreaterThan(0);
  });

  it('counts a repeated low band once', () => {
    // Bands 0 to 3 all hold the first bin; counted four times, it would outweigh the rest of the range.
    const onlyFirstBin = tone(23);
    expect(rangeLevel(onlyFirstBin, 20, 100)).toBeCloseTo(0.25);
  });

  it('takes the nearest bin for a range narrower than one', () => {
    expect(rangeLevel(tone(70), 60, 65)).toBe(1);
  });

  it('names the real frequencies of a band', () => {
    expect(bandRangeHz(0, 32).lowHz).toBeCloseTo(11.7, 1);
    expect(bandRangeHz(31, 32).highHz).toBeCloseTo(23988, 0);
  });
});
