/**
 * Directional focus for the TV remote's arrow keys. The WebView has no spatial navigation of its own, so the
 * app picks the next focusable element from the geometry on screen: the nearest one in the pressed direction,
 * preferring elements that overlap the current one on the cross axis (a button in the same row when moving
 * sideways, the same column when moving up or down).
 */

export type FocusDirection = 'up' | 'down' | 'left' | 'right';

export type FocusBox = { left: number; top: number; right: number; bottom: number };

export function centerOf(box: FocusBox): { x: number; y: number } {
  return { x: (box.left + box.right) / 2, y: (box.top + box.bottom) / 2 };
}

/** How far the two boxes overlap on the axis perpendicular to the move (0 when they do not overlap). */
function crossOverlap(from: FocusBox, to: FocusBox, direction: FocusDirection): number {
  const horizontal = direction === 'left' || direction === 'right';
  const start = horizontal ? Math.max(from.top, to.top) : Math.max(from.left, to.left);
  const end = horizontal ? Math.min(from.bottom, to.bottom) : Math.min(from.right, to.right);
  return Math.max(0, end - start);
}

/** Candidates strictly ahead of the current box in the direction, or null when none is. */
function isAhead(from: FocusBox, to: FocusBox, direction: FocusDirection): boolean {
  switch (direction) {
    case 'left': return to.right <= from.left + 1 && centerOf(to).x < centerOf(from).x;
    case 'right': return to.left >= from.right - 1 && centerOf(to).x > centerOf(from).x;
    case 'up': return to.bottom <= from.top + 1 && centerOf(to).y < centerOf(from).y;
    case 'down': return to.top >= from.bottom - 1 && centerOf(to).y > centerOf(from).y;
  }
}

/**
 * Index of the element to focus next, or -1 when there is nothing ahead. Elements in the same row (or column)
 * win over closer ones in another row, so moving right stays on the row the user is reading.
 */
export function nextFocusIndex(current: FocusBox, candidates: FocusBox[], direction: FocusDirection): number {
  const from = centerOf(current);
  let best = -1;
  let bestScore = Infinity;
  candidates.forEach((box, index) => {
    if (!isAhead(current, box, direction)) return;
    const center = centerOf(box);
    const along = direction === 'left' || direction === 'right' ? Math.abs(center.x - from.x) : Math.abs(center.y - from.y);
    const across = direction === 'left' || direction === 'right' ? Math.abs(center.y - from.y) : Math.abs(center.x - from.x);
    const overlap = crossOverlap(current, box, direction);
    // Overlapping on the cross axis is worth a lot; otherwise the cross distance counts double.
    const score = along + (overlap > 0 ? 0 : across * 2) - Math.min(overlap, 200) * 0.01;
    if (score < bestScore) {
      bestScore = score;
      best = index;
    }
  });
  return best;
}
