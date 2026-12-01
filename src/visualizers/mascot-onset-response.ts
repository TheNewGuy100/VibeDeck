/**
 * The new mascot logic. The analyzer finds the attacks (src-tauri/src/audio/onsets.rs); here each arc turns
 * them into its own depth, a spring that leaps forward and comes back, and a slower presence for held sound.
 */
export interface OnsetBand {
  /** Running count of hits; a change is a new one. */
  hits: number;
  strength: number;
  presence: number;
  /** The rise itself, 0 to 1, with no line to pass: what the direct mode follows. */
  drive?: number;
}

/** One analysis frame as the detector saw it, for the graph. */
export interface OnsetFrame {
  frame: number;
  rise: number[];
  threshold: number[];
  hit: boolean[];
}

export interface ArcMotion {
  /** How far forward: 0 at rest, about 1 on a full hit, a little below 0 on the way back. */
  depth: number;
  presence: number;
  /** 1 on a hit, fading: what the indicator shows. */
  flash: number;
  hits: number;
}

interface ArcState extends ArcMotion {
  velocity: number;
  read: number | undefined;
  target: number;
  drive: number;
}

export interface MascotOnsetState {
  arcs: ArcState[];
  lastTimeMs: number | undefined;
}

// An under-damped spring: a full hit peaks near 1 after about 60 ms and settles in about a third of a second.
const STIFFNESS = 400;
const DAMPING = 22;
const KICK = 38;
/** What every accepted hit leaps with; its strength only adds the rest, so that the reaction reads as steady. */
const LEAST_LEAP = 0.75;
const STEP_MS = 4;
const FLASH_MS = 150;
/** The direct mode follows the curve: quick up, slower down, so that it does not shiver. */
const FOLLOW_ATTACK_MS = 25;
const FOLLOW_RELEASE_MS = 130;
const PRESENCE_ATTACK_MS = 80;
const PRESENCE_RELEASE_MS = 350;

const restingArc = (): ArcState => ({ depth: 0, presence: 0, flash: 0, hits: 0, velocity: 0, read: undefined, target: 0, drive: 0 });

export function createMascotOnsetState(): MascotOnsetState {
  return { arcs: [restingArc(), restingArc(), restingArc()], lastTimeMs: undefined };
}

/** Takes in what the analyzer answered. The first answer only sets where the counting starts. */
export function readOnsets(state: MascotOnsetState, bands: OnsetBand[]) {
  state.arcs.forEach((arc, index) => {
    const band = bands[index];
    if (!band) return;
    arc.target = Math.min(1, Math.max(0, band.presence));
    arc.drive = Math.min(1, Math.max(0, band.drive ?? 0));
    if (arc.read !== undefined && band.hits !== arc.read) {
      const strength = Math.min(1, Math.max(0, band.strength));
      arc.velocity = Math.max(arc.velocity, KICK * (LEAST_LEAP + (1 - LEAST_LEAP) * strength));
      arc.flash = 1;
      arc.hits += 1;
    }
    arc.read = band.hits;
  });
}

/** The music stopped: the arcs come to rest by themselves. */
export function quietOnsets(state: MascotOnsetState) {
  for (const arc of state.arcs) {
    arc.target = 0;
    arc.drive = 0;
  }
}

/** `direct`: each arc follows its own curve; otherwise it leaps on the hits that passed the line. */
export function stepMascotOnsets(state: MascotOnsetState, timeMs: number, direct = false): ArcMotion[] {
  const delta = state.lastTimeMs === undefined ? 0 : Math.min(64, Math.max(0, timeMs - state.lastTimeMs));
  state.lastTimeMs = timeMs;
  for (const arc of state.arcs) {
    if (direct) {
      const constant = arc.drive > arc.depth ? FOLLOW_ATTACK_MS : FOLLOW_RELEASE_MS;
      arc.depth += (arc.drive - arc.depth) * (1 - Math.exp(-delta / constant));
      arc.velocity = 0;
    } else {
      for (let left = delta; left > 0; left -= STEP_MS) {
        const seconds = Math.min(STEP_MS, left) / 1000;
        arc.velocity += (-STIFFNESS * arc.depth - DAMPING * arc.velocity) * seconds;
        arc.depth += arc.velocity * seconds;
      }
    }
    arc.depth = Math.min(1.2, Math.max(-0.3, arc.depth));
    const constant = arc.target > arc.presence ? PRESENCE_ATTACK_MS : PRESENCE_RELEASE_MS;
    arc.presence += (arc.target - arc.presence) * (1 - Math.exp(-delta / constant));
    arc.flash = direct ? Math.max(0, arc.depth) : arc.flash * Math.exp(-delta / FLASH_MS);
  }
  return state.arcs;
}

/** Back to front: the arc that is farthest forward is drawn last, on top. */
export function drawingOrder(arcs: ArcMotion[]) {
  return arcs.map((_, index) => index).sort((a, b) => arcs[a]!.depth - arcs[b]!.depth);
}
