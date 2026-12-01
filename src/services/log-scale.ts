/** A logarithmic slider: equal distances are equal ratios, so the low frequencies get the room they need. */
export const LOG_POSITIONS = 1000;

export function valueToPosition(value: number, min: number, max: number): number {
  const kept = Math.min(max, Math.max(min, value));
  return Math.round((Math.log(kept / min) / Math.log(max / min)) * LOG_POSITIONS);
}

export function positionToValue(position: number, min: number, max: number): number {
  const share = Math.min(LOG_POSITIONS, Math.max(0, position)) / LOG_POSITIONS;
  return Math.round(min * (max / min) ** share);
}

/**
 * The value a moved slider asks for. Down low one position is less than 1 Hz, which rounding would swallow:
 * an arrow key must still move.
 */
export function movedValue(position: number, current: number, min: number, max: number): number {
  const next = positionToValue(position, min, max);
  const direction = Math.sign(position - valueToPosition(current, min, max));
  return next === current && direction ? current + direction : next;
}

/** "180", "3,5k", "16k". */
export function shortHz(value: number): string {
  if (value < 1000) return String(value);
  return `${(Math.round(value / 100) / 10).toLocaleString('pt-BR')}k`;
}
