/**
 * The movement of the phone layout's places: what is on screen follows the finger, then slides out while the
 * next one slides in. Only `transform`, set straight on the elements: nothing here goes through Vue, which
 * would redraw on every movement of the finger.
 */

const SLIDE_MS = 180;
/** A drag past this share of the width goes to the next place even if it was slow. */
export const COMMIT_SHARE = 0.3;
/** How much of the finger's movement is followed when there is nowhere to go. */
const RESISTANCE = 0.22;

/** The page's own content: the header stays still, and so does the visualizer behind. */
export function contentPanes(content: Element | null): HTMLElement[] {
  if (!content) return [];
  return Array.from(content.children).filter((child): child is HTMLElement => child instanceof HTMLElement
    && !child.matches('.topbar, .playlist-visualizer, .visualizer-canvas-shell, .serpents-3d-shell, .repeat-control, input, audio'));
}

export function dragOffset(dx: number, hasTarget: boolean): number {
  return hasTarget ? dx : dx * RESISTANCE;
}

/** Where the closed-to-open side menu stands while dragged: from -width (hidden) to 0 (open). */
export function drawerOffset(dx: number, width: number, open: boolean): number {
  return Math.min(0, Math.max(-width, (open ? 0 : -width) + dx));
}

export type Axis = 'X' | 'Y';

export function follow(elements: HTMLElement[], offset: string, axis: Axis = 'X'): void {
  for (const element of elements) {
    element.style.animation = 'none';
    element.style.transition = 'none';
    element.style.transform = `translate${axis}(${offset})`;
  }
}

/** Share of the screen's height past which a slow drag of the player is finished anyway. */
const PLAYER_SHARE = 0.22;

/** Where the expanded player stands while dragged, in px from its place: pulled up from below, or pushed down. */
export function playerOffset(kind: 'open' | 'close', dy: number, height: number): number {
  return Math.min(height, Math.max(0, kind === 'open' ? height + dy : dy));
}

export function playerCommits(kind: 'open' | 'close', dy: number, height: number): boolean {
  return (kind === 'open' ? -dy : dy) > height * PLAYER_SHARE;
}

/** How much smaller the covers at the sides are. The stylesheet draws them the same way at rest. */
export const SIDE_SCALE = 0.84;
/** Distance between the centers of two covers, from the cover's size (see --cover-step in mobile-player.css). */
export const coverStep = (size: number) => size * (1 + SIDE_SCALE) / 2 + 14;

/** The covers move slower than the pages, and settle gently: they are what the eye is on. */
export const COVER_MS = 340;
const COVER_EASING = 'cubic-bezier(.22, .72, .16, 1)';
/** How visible a cover at the side is. The stylesheet draws them the same way at rest. */
export const SIDE_OPACITY = 0.5;

/** Where the cover in `slot` (-1 previous, 0 current, 1 next) is with the carousel moved by `offset` px: it
 *  grows and brightens as it comes to the middle. */
export function coverPose(slot: -1 | 0 | 1, offset: number, step: number): { transform: string; opacity: string } {
  const position = slot * step + offset;
  const away = step > 0 ? Math.min(1, Math.abs(position) / step) : 0;
  const toward = (side: number) => Math.round((1 - (1 - side) * away) * 1000) / 1000;
  return { transform: `translateX(${Math.round(position * 10) / 10}px) scale(${toward(SIDE_SCALE)})`, opacity: String(toward(SIDE_OPACITY)) };
}

export type Cover = { element: HTMLElement; slot: -1 | 0 | 1 };

/** Puts every cover where `offset` says, at once (under the finger) or sliding there. */
export async function moveCovers(covers: Cover[], offset: number, step: number, slide = false): Promise<void> {
  if (!covers.length) return;
  const ms = slide && !reducedMotion() ? COVER_MS : 0;
  if (ms) void covers[0]!.element.offsetWidth;
  for (const { element, slot } of covers) {
    element.style.transition = ms ? `transform ${ms}ms ${COVER_EASING}, opacity ${ms}ms ${COVER_EASING}` : 'none';
    Object.assign(element.style, coverPose(slot, offset, step));
  }
  if (ms) await wait(ms);
}

/** Gives the covers back to the stylesheet without animating the way there: they already look the same. */
export function releaseCovers(covers: Cover[]): void {
  for (const { element } of covers) {
    element.style.transition = 'none';
    element.style.transform = '';
    element.style.opacity = '';
  }
  if (covers.length) void covers[0]!.element.offsetWidth;
  for (const { element } of covers) element.style.transition = '';
}

/** The cover that just appeared at a side after a change fades in instead of popping up. */
export function fadeInCover(covers: Cover[], slot: -1 | 1): void {
  const element = covers.find((cover) => cover.slot === slot)?.element;
  if (element && !reducedMotion() && typeof element.animate === 'function') element.animate([{ opacity: 0 }, { opacity: SIDE_OPACITY }], { duration: COVER_MS, easing: 'ease-out' });
}

const reducedMotion = () => typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
const wait = (ms: number) => new Promise<void>((resolve) => window.setTimeout(resolve, ms));

/** Slides the elements from where they are to `offset`. */
export async function slideTo(elements: HTMLElement[], offset: string, axis: Axis = 'X'): Promise<void> {
  if (!elements.length) return;
  const ms = reducedMotion() ? 0 : SLIDE_MS;
  // The starting position must be painted before the transition is declared, or there is nothing to animate.
  void elements[0]!.offsetWidth;
  for (const element of elements) {
    element.style.transition = `transform ${ms}ms ease-out`;
    element.style.transform = `translate${axis}(${offset})`;
  }
  await wait(ms);
}

/** Gives the elements back to the stylesheet. `animation` stays off for one that has already slid in. */
export function release(elements: HTMLElement[], keepStill = false): void {
  for (const element of elements) {
    element.style.transition = '';
    element.style.transform = '';
    if (!keepStill) element.style.animation = '';
  }
}
