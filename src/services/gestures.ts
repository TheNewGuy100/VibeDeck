/**
 * The phone layout's swipes. Four places side by side — the side menu, the current section (Home, Sources or the
 * search), the playlist and the play queue — and the player, which a swipe up expands and a swipe down closes.
 */

export type SwipeDirection = 'left' | 'right' | 'up' | 'down';
export type FlowPlace = 'menu' | 'section' | 'playlist' | 'queue';
export const FLOW_PLACES: FlowPlace[] = ['menu', 'section', 'playlist', 'queue'];
/** The places that exist right now: there may be no playlist yet, or nothing queued. */
export type FlowAvailability = Record<FlowPlace, boolean>;

/** Shortest movement that counts, in px. */
const MIN_DISTANCE = 60;
/** A swipe is quick: a slow drag is someone scrolling or looking. */
const MAX_TIME_MS = 700;
/** How much longer than the other axis the movement must be, so a slanted scroll is not a swipe. */
const AXIS_RATIO = 1.6;

export function swipeDirection(dx: number, dy: number, elapsedMs: number): SwipeDirection | null {
  if (elapsedMs > MAX_TIME_MS) return null;
  const [x, y] = [Math.abs(dx), Math.abs(dy)];
  if (x >= MIN_DISTANCE && x > y * AXIS_RATIO) return dx < 0 ? 'left' : 'right';
  if (y >= MIN_DISTANCE && y > x * AXIS_RATIO) return dy < 0 ? 'up' : 'down';
  return null;
}

/** Where a sideways swipe leads, or null at the ends. The content follows the finger: swiping left goes forward. */
export function flowTarget(current: FlowPlace, direction: SwipeDirection, available: FlowAvailability): FlowPlace | null {
  if (direction !== 'left' && direction !== 'right') return null;
  const step = direction === 'left' ? 1 : -1;
  for (let index = FLOW_PLACES.indexOf(current) + step; index >= 0 && index < FLOW_PLACES.length; index += step) {
    const place = FLOW_PLACES[index]!;
    if (available[place]) return place;
  }
  return null;
}

/**
 * A sideways swipe on the expanded player, away from the cover. The lyrics live to the left of the player (a swipe
 * to the right brings them) and the queue to the right; the opposite swipe goes back.
 */
export function playerSwipe(
  direction: SwipeDirection,
  state: { lyrics: boolean; queue: boolean; visualizerOnly: boolean; hasQueue: boolean },
): 'open-lyrics' | 'close-lyrics' | 'toggle-queue' | null {
  if (direction !== 'left' && direction !== 'right') return null;
  if (state.lyrics) return direction === 'left' ? 'close-lyrics' : null;
  if (state.queue) return 'toggle-queue';
  if (direction === 'right') return 'open-lyrics';
  return !state.visualizerOnly && state.hasQueue ? 'toggle-queue' : null;
}

/** Longest wait between the two taps of a double tap, and how far apart they may land. */
const DOUBLE_TAP_MS = 320;
const DOUBLE_TAP_DISTANCE = 48;

/** Feed it every tap: it answers true on the second of a quick pair in about the same spot. */
export function createDoubleTap(): (x: number, y: number, at: number) => boolean {
  let last: { x: number; y: number; at: number } | null = null;
  return (x, y, at) => {
    const pair = last !== null && at - last.at <= DOUBLE_TAP_MS && Math.hypot(x - last.x, y - last.y) <= DOUBLE_TAP_DISTANCE;
    // A third quick tap starts over: it is not a second pair.
    last = pair ? null : { x, y, at };
    return pair;
  };
}

/** True when the touch began on something that uses sideways movement itself: a slider or a sideways scroller. */
export function ownsSidewaysTouch(target: Element | null): boolean {
  for (let element = target; element && element !== document.body; element = element.parentElement) {
    if (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) return true;
    if (element.scrollWidth > element.clientWidth + 2 && /auto|scroll/.test(getComputedStyle(element).overflowX)) return true;
  }
  return false;
}
