/**
 * Radios of an artist or of a song. The page starts one and plays it as a list; the backend keeps
 * it going (also with the screen off) as a window that moves along, and the page follows it like
 * any queue.
 */
import { invoke } from '@tauri-apps/api/core';
import type { LibraryItem } from '../models/library';
import { HOME_LIST_PREFIX } from './home-feed';

export type RadioSeed = { playlistId: string; videoId?: string; params?: string };

const RADIO_PREFIX = `${HOME_LIST_PREFIX}radio-`;
export const isRadioId = (id: string | null | undefined) => Boolean(id?.startsWith(RADIO_PREFIX));
export const radioListId = (seed: RadioSeed) => `${RADIO_PREFIX}${seed.playlistId}`;

/** The radio YouTube Music builds from one song. */
export const songRadioSeed = (videoId: string): RadioSeed => ({ videoId, playlistId: `RDAMVM${videoId}`, params: 'wAEB' });

export const startRadioTracks = (seed: RadioSeed) => invoke<LibraryItem[]>('start_youtube_radio', { seed, queueId: radioListId(seed) });

/**
 * Where a track picked in the list of the radio that is playing sits in its queue, or -1 when it is not
 * that case. Such a pick only moves along the queue: building a new one from the picked track, as
 * a playlist does, would throw away what came before it.
 */
export function radioQueueIndex(listId: string | null | undefined, playingListId: string | null, queue: readonly { id: string }[], trackId: string): number {
  return isRadioId(listId) && listId === playingListId ? queue.findIndex((track) => track.id === trackId) : -1;
}

/** The radio's list is its queue, a window that moves; `null` when the list already shows it. */
export function mirroredRadio<T extends { id: string }>(listed: readonly T[], queue: readonly T[]): T[] | null {
  const same = listed.length === queue.length && queue.every((track, index) => track.id === listed[index].id);
  return queue.length && !same ? [...queue] : null;
}

/** A radio has no end, so there is no whole of it to repeat: only "off" and "this track". */
export const radioRepeatMode = <T extends string>(mode: T): T | 'off' => (mode === 'playlist' ? 'off' : mode);
