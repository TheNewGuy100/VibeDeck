import { markRaw, type Ref } from 'vue';

/**
 * The live audio levels (about 60 updates a second), handed to the visualizers through an object they read
 * themselves. Passing the array as a prop made the parent read it while rendering, so App re-rendered its
 * whole template (every track row) on each update: on a TV that alone took most of the main thread.
 * The object is raw: the parent's render never touches `levels`, only the visualizer's own loop does.
 */
export interface LevelsFeed {
  readonly levels: number[];
}

export function createLevelsFeed(source: Ref<number[]>): LevelsFeed {
  return markRaw({ get levels() { return source.value; } });
}

/** The playback position, by the same idea: only the progress bar and the TV tab follow it. */
export interface PositionFeed {
  readonly current: number;
  readonly duration: number;
}

export function createPositionFeed(current: Ref<number>, duration: Ref<number>): PositionFeed {
  return markRaw({ get current() { return current.value; }, get duration() { return duration.value; } });
}
