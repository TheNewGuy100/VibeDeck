import type { LibraryItem } from '../models/library';
import type { RepeatMode } from '../interfaces/player';
export type { RepeatMode } from '../interfaces/player';

export interface PersistedPlayerState {
  track: LibraryItem;
  playlistId: string;
  isPlaying: boolean;
  usingNativeAudio: boolean;
}

export interface QueueContext<T = LibraryItem> {
  playlistId: string;
  source: string;
  generation: number;
  index: number;
  tracks: T[];
  shuffled: boolean;
}

export interface PlayerRequest {
  generation: number;
  playlistId: string;
  trackId: string;
}

export interface QueueMoveIntent {
  fromIndex: number;
  toIndex: number;
  activationSequence: number;
}

/**
 * Walks the queue with `step` from `start` and returns the first index `allowed` accepts, or null when
 * the queue ends first or nothing is allowed (it never loops more than once around).
 */
export function firstAllowedIndex(start: number, length: number, step: (cursor: number) => number | null, allowed: (index: number) => boolean): number | null {
  let cursor = start;
  for (let walked = 0; walked < length; walked += 1) {
    const next = step(cursor);
    if (next === null) return null;
    if (allowed(next)) return next;
    cursor = next;
  }
  return null;
}

export function createQueueMoveIntent(index: number, length: number, direction: 1 | -1, repeatMode: RepeatMode, currentActivationSequence: number, allowed?: (index: number) => boolean): QueueMoveIntent | null {
  const toIndex = allowed
    ? firstAllowedIndex(index, length, (cursor) => manualQueueIndex(cursor, length, direction, repeatMode), allowed)
    : manualQueueIndex(index, length, direction, repeatMode);
  return toIndex === null ? null : { fromIndex: index, toIndex, activationSequence: currentActivationSequence + 1 };
}

export function createSelectedTrackQueue<T>(tracks: T[], selectedIndex: number, repeatMode: RepeatMode): { tracks: T[]; index: number } {
  if (selectedIndex < 0 || selectedIndex >= tracks.length) return { tracks: [...tracks], index: -1 };
  // Without playlist repeat, retain only the selected track and its source-order tail.
  // Repeat-one is handled at each track boundary, not by wrapping this queue.
  if (repeatMode !== 'playlist') return { tracks: tracks.slice(selectedIndex), index: 0 };
  return {
    tracks: [...tracks.slice(selectedIndex), ...tracks.slice(0, selectedIndex)],
    index: 0,
  };
}

export function queueForRepeatTransition<T extends { id: string }>(queue: T[], currentIndex: number, previousMode: RepeatMode, nextMode: RepeatMode, sourceTracks: T[], currentTrackId: string): { tracks: T[]; index: number } {
  if (previousMode === nextMode) return { tracks: [...queue], index: currentIndex };
  if (nextMode === 'playlist' || previousMode === 'playlist') {
    const sourceIndex = sourceTracks.findIndex((track) => track.id === currentTrackId);
    if (sourceIndex >= 0) return createSelectedTrackQueue(sourceTracks, sourceIndex, nextMode);
  }
  return { tracks: [...queue], index: currentIndex };
}

export function nextQueueIndex(index: number, length: number, repeatMode: RepeatMode): number | null {
  if (length <= 0 || index < 0 || index >= length) return null;
  if (repeatMode === 'track') return index;
  if (index + 1 < length) return index + 1;
  return repeatMode === 'playlist' ? 0 : null;
}

type Preparable = { id: string; source: string; youtubeId?: string; available?: boolean; unavailableReason?: unknown };

/**
 * The online tracks worth preparing while the current one plays: the next ones the queue will reach
 * (never the same track, never an unavailable one), up to `limit`. Local files start fast and need
 * no preparation; one that is skipped is not a reason to stop looking further ahead.
 */
export function upcomingPreparableTracks<T extends Preparable>(queue: readonly T[], index: number, repeatMode: RepeatMode, limit = 2): T[] {
  if (repeatMode === 'track' || limit < 1) return [];
  const result: T[] = [];
  let cursor = index;
  for (let step = 0; step < queue.length && result.length < limit; step += 1) {
    const next = nextQueueIndex(cursor, queue.length, repeatMode);
    if (next === null || next === index) break;
    cursor = next;
    const track = queue[next];
    if (track.source !== 'youtube' || !track.youtubeId) continue;
    if (track.available === false || track.unavailableReason !== undefined) continue;
    result.push(track);
  }
  return result;
}

/**
 * What to keep prepared while a track plays, most useful first: the next track, the previous one
 * (a likely press), then the one after next. With repeat-one the track itself is the target, so the
 * repeat does not wait for the network.
 */
export function preparationTargets<T extends Preparable>(queue: readonly T[], index: number, repeatMode: RepeatMode): T[] {
  if (index < 0 || index >= queue.length) return [];
  const usable = (track: T | undefined): track is T => Boolean(track) && track!.source === 'youtube' && Boolean(track!.youtubeId) && track!.available !== false && track!.unavailableReason === undefined;
  if (repeatMode === 'track') return usable(queue[index]) ? [queue[index]] : [];
  const targets: T[] = [];
  const add = (track: T | undefined) => { if (usable(track) && !targets.some((item) => item.id === track.id) && track.id !== queue[index].id) targets.push(track); };
  const [next, afterNext] = upcomingPreparableTracks(queue, index, repeatMode, 2);
  add(next);
  const previousIndex = manualQueueIndex(index, queue.length, -1, repeatMode);
  if (previousIndex !== null && previousIndex !== index) add(queue[previousIndex]);
  add(afterNext);
  return targets;
}

/** The next online track worth preparing, or null. */
export function nextPreparableTrack<T extends Preparable>(queue: readonly T[], index: number, repeatMode: RepeatMode): T | null {
  return upcomingPreparableTracks(queue, index, repeatMode, 1)[0] ?? null;
}

export function queueIndexForTrack<T extends { id: string }>(queue: T[], preferredIndex: number, trackId: string): number {
  if (preferredIndex >= 0 && preferredIndex < queue.length && queue[preferredIndex].id === trackId) return preferredIndex;
  return queue.findIndex((track) => track.id === trackId);
}

export function manualQueueIndex(index: number, length: number, direction: 1 | -1, repeatMode: RepeatMode): number | null {
  if (length <= 0 || index < 0 || index >= length) return null;
  const candidate = index + direction;
  if (candidate >= 0 && candidate < length) return candidate;
  if (repeatMode !== 'playlist') return null;
  return direction > 0 ? 0 : length - 1;
}

export function nextRepeatMode(repeatMode: RepeatMode): RepeatMode {
  return repeatMode === 'off' ? 'playlist' : repeatMode === 'playlist' ? 'track' : 'off';
}

export function createQueueContext<T>(playlistId: string, tracks: T[], generation: number, index = -1, source = 'local', shuffled = false): QueueContext<T> {
  return { playlistId, source, generation, index, tracks: [...tracks], shuffled };
}

export function shuffleQueueContext<T>(context: QueueContext<T>, random = Math.random): QueueContext<T> {
  const current = context.index >= 0 ? context.tracks[context.index] : undefined;
  const remaining = context.tracks.filter((_, index) => index !== context.index);
  const tracks = current ? [current, ...shuffleTracks(remaining, random)] : shuffleTracks(remaining, random);
  return { ...context, tracks, index: current ? 0 : -1, shuffled: true };
}

/**
 * What "play shuffled" starts: a new random order of every track, with nothing pinned first.
 * `shuffleQueueContext` keeps the track at `index` first (for shuffling a queue that is already
 * playing); a playlist's shuffle button must not, or the track playing now (which is often in the
 * chosen playlist too) would stay the first one.
 */
export function freshShuffledContext<T>(context: QueueContext<T>, random = Math.random): QueueContext<T> {
  return shuffleQueueContext({ ...context, index: -1 }, random);
}

export function advanceQueueContext<T>(context: QueueContext<T>, direction: 1 | -1): QueueContext<T> {
  if (!context.tracks.length || context.index < 0) return context;
  return { ...context, index: (context.index + direction + context.tracks.length) % context.tracks.length };
}

export function isCurrentPlayerRequest(request: PlayerRequest, current: PlayerRequest | null) {
  return Boolean(current)
    && request.generation === current?.generation
    && request.playlistId === current.playlistId
    && request.trackId === current.trackId;
}

export function sameTrackByTitleAndArtist(left: Pick<LibraryItem, 'title' | 'artist'>, right: Pick<LibraryItem, 'title' | 'artist'>) {
  return left.title.trim().toLocaleLowerCase() === right.title.trim().toLocaleLowerCase()
    && left.artist.trim().toLocaleLowerCase() === right.artist.trim().toLocaleLowerCase();
}

/**
 * The one row of a list that shows as playing, when the song may be in it more than once: the very entry that is
 * playing when the list has it (the queue's own playlist), otherwise the first row with that track, otherwise
 * the first row with the same title and artist. -1 when the song is not in the list. The other rows of the
 * same song get a quieter mark.
 */
export function playingRowIndex<T extends Pick<LibraryItem, 'id' | 'title' | 'artist' | 'entryId'>>(rows: readonly T[], current: T | null | undefined): number {
  if (!current) return -1;
  const first = (matches: (row: T) => boolean) => rows.findIndex(matches);
  const entry = current.entryId ? first((row) => row.entryId === current.entryId) : -1;
  if (entry >= 0) return entry;
  const same = first((row) => row.id === current.id);
  return same >= 0 ? same : first((row) => sameTrackByTitleAndArtist(row, current));
}

export function shuffleTracks<T>(tracks: T[], random = Math.random) {
  const shuffled = [...tracks];
  for (let index = shuffled.length - 1; index > 0; index -= 1) {
    const randomIndex = Math.floor(random() * (index + 1));
    [shuffled[index], shuffled[randomIndex]] = [shuffled[randomIndex], shuffled[index]];
  }
  return shuffled;
}

export function parsePersistedPlayerState(value: string | null): PersistedPlayerState | null {
  if (!value) return null;
  try {
    const parsed = JSON.parse(value) as PersistedPlayerState;
    if (!parsed.track?.title || !parsed.track?.artist || !parsed.playlistId) return null;
    return parsed;
  } catch {
    return null;
  }
}
