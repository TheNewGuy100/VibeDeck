/** What the attack graph keeps and how it scales. No screen here. */
import type { OnsetFrame } from './mascot-onset-response';

/** About 6 s, the same the analyzer keeps. */
export const SCOPE_FRAMES = 300;
/** A quiet lane is not blown up into noise that looks like beats. */
const LEAST_CEILING = 0.25;

export function appendFrames(kept: OnsetFrame[], fresh: OnsetFrame[]) {
  return [...kept, ...fresh].slice(-SCOPE_FRAMES);
}

/** The top of one lane: the highest rise or threshold in sight. */
export function laneCeiling(frames: OnsetFrame[], row: number) {
  return frames.reduce((top, frame) => Math.max(top, frame.rise[row] ?? 0, frame.threshold[row] ?? 0), LEAST_CEILING);
}
