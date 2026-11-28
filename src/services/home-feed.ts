import { invoke } from '@tauri-apps/api/core';
import type { LibraryItem, Playlist } from '../models/library';

/**
 * The Home: a hero for what is playing (or what to resume) and rows of cards. The rows mix the user's own
 * playlists (local, always there) with the YouTube Music home feed (personal, cached by the backend).
 */

/** One item of the YouTube Music home feed, as `youtube_home.rs` returns it. */
export interface HomeFeedItem {
  kind: 'playlist' | 'album' | 'song' | 'artist';
  /** `VL<list id>` for playlists and albums, the video id for songs, the `UC…` channel id for artists. */
  id: string;
  title: string;
  subtitle: string;
  cover?: string | null;
  track?: LibraryItem;
}
export interface HomeFeedSection { title: string; items: HomeFeedItem[] }
export interface HomeFeed { sections: HomeFeedSection[]; fetchedAt: number; stale: boolean }

export type HomeCardKind = HomeFeedItem['kind'] | 'library';
export interface HomeCard {
  /** Unique within its row. */
  key: string;
  kind: HomeCardKind;
  /** A playlist id of the app (library cards), a `VL…` list id (playlists, albums) or a video id (songs). */
  id: string;
  title: string;
  subtitle: string;
  cover?: string;
  accent?: string;
  track?: LibraryItem;
}
export interface HomeRow { id: string; title: string; source: 'library' | 'youtube'; cards: HomeCard[] }

/** Lists opened from the Home that are not in the library get this prefix, so the library loader leaves them alone. */
export const HOME_LIST_PREFIX = 'home:';
export const isHomeListId = (id: string) => id.startsWith(HOME_LIST_PREFIX);

export function cachedHomeFeed() {
  return invoke<HomeFeed | null>('cached_youtube_home');
}
export function loadHomeFeed(force = false) {
  return invoke<HomeFeed>('load_youtube_home', { force });
}

export type GreetingKey = 'home.greeting.morning' | 'home.greeting.afternoon' | 'home.greeting.evening';
export function greetingKey(hour: number): GreetingKey {
  if (hour >= 5 && hour < 12) return 'home.greeting.morning';
  if (hour >= 12 && hour < 18) return 'home.greeting.afternoon';
  return 'home.greeting.evening';
}

/** Puts `id` first in a most-recent-first list, without repeats, keeping at most `limit`. */
export function rememberRecent(recent: string[], id: string, limit = 12): string[] {
  return [id, ...recent.filter((known) => known !== id)].slice(0, limit);
}

/** The user's playlists for the Home: the recently played first, then the rest in library order. */
export function orderByRecent(playlists: Playlist[], recent: string[], limit = 12): Playlist[] {
  const byId = new Map(playlists.map((playlist) => [playlist.id, playlist]));
  const first = recent.map((id) => byId.get(id)).filter((playlist): playlist is Playlist => Boolean(playlist));
  const rest = playlists.filter((playlist) => !recent.includes(playlist.id));
  return [...first, ...rest].slice(0, limit);
}

/** The feed's sections as Home rows. Songs keep their track, ready to play. */
export function feedRows(feed: HomeFeed | null): HomeRow[] {
  return (feed?.sections ?? []).map((section, index) => ({
    id: `youtube-${index}`,
    title: section.title,
    source: 'youtube' as const,
    cards: section.items.map((item) => ({
      key: `${item.kind}-${item.id}`,
      kind: item.kind,
      id: item.id,
      title: item.title,
      subtitle: item.subtitle,
      cover: item.cover ?? undefined,
      track: item.track,
    })),
  })).filter((row) => row.cards.length > 0);
}

/** The playable songs of a row, in order: what a song card queues when it is played. */
export function rowTracks(row: HomeRow): LibraryItem[] {
  return row.cards.flatMap((card) => (card.kind === 'song' && card.track ? [card.track] : []));
}
