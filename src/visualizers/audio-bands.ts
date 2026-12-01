/**
 * Which frequencies each analyzer level holds. It mirrors the layout of `update_spectrum`
 * (src-tauri/src/audio/engine.rs): a 2048-sample FFT whose 1024 bins are split into bands that grow
 * logarithmically *by bin*. The lowest bands are narrower than a bin, so some of them repeat the same one.
 * A test on each side holds the same table; change them together.
 */
export const ANALYZER_FFT_SIZE = 2048;
const BINS = ANALYZER_FFT_SIZE / 2;

/** The analyzer does not report the output rate yet. At 44.1 kHz the real frequencies are 8% lower. */
export const ANALYZER_SAMPLE_RATE = 48000;

/** The FFT bins of one band: from `start` up to, not including, `end`. */
export function bandBins(band: number, bandCount: number) {
  const edge = (index: number) => Math.floor(BINS ** (index / bandCount) + 1e-9);
  const start = Math.min(edge(band), BINS - 1);
  return { start, end: Math.min(Math.max(edge(band + 1), start + 1), BINS) };
}

/** The frequencies a band covers. A bin reaches half a bin to each side of its center. */
export function bandRangeHz(band: number, bandCount: number, sampleRate = ANALYZER_SAMPLE_RATE) {
  const { start, end } = bandBins(band, bandCount);
  const binHz = sampleRate / ANALYZER_FFT_SIZE;
  return { lowHz: (start - 0.5) * binHz, highHz: (end - 0.5) * binHz };
}

/**
 * The level of a range of frequencies: the average of the bands holding the bins centered in it. Repeated
 * bands count once, and a band only partly in the range weighs that much. A range narrower than a bin takes
 * the nearest one.
 */
export function rangeLevel(levels: number[], lowHz: number, highHz: number, sampleRate = ANALYZER_SAMPLE_RATE) {
  if (!levels.length) return 0;
  const binHz = sampleRate / ANALYZER_FFT_SIZE;
  const clampBin = (bin: number) => Math.min(BINS - 1, Math.max(1, bin));
  let first = clampBin(Math.ceil(lowHz / binHz));
  let last = clampBin(Math.floor(highHz / binHz));
  if (last < first) first = last = clampBin(Math.round((lowHz + highHz) / 2 / binHz));
  let total = 0;
  let weight = 0;
  let previousStart = -1;
  for (let band = 0; band < levels.length; band += 1) {
    const { start, end } = bandBins(band, levels.length);
    if (start === previousStart) continue;
    previousStart = start;
    const inside = Math.min(end, last + 1) - Math.max(start, first);
    if (inside <= 0) continue;
    const share = inside / (end - start);
    total += Math.max(0, Math.min(1, levels[band] ?? 0)) * share;
    weight += share;
  }
  return weight ? total / weight : 0;
}
