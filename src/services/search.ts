import { invoke } from './native';
import { t } from '../i18n/current';
import type { MessageKey } from '../i18n';
import type { LibraryItem, Playlist } from '../models/library';
import type { HomeCard, HomeFeedItem, HomeRow } from './home-feed';

/**
 * Search: what the user already has (instant, offline) and YouTube Music (top result, songs, albums,
 * playlists). The YouTube part comes from `youtube_search.rs`; each of its sections can ask for more.
 */

export type SearchSectionKind = 'songs' | 'artists' | 'albums' | 'playlists';
export interface YoutubeSearchSection { title: string; kind: SearchSectionKind; items: HomeFeedItem[]; moreParams?: string | null }
export interface YoutubeSearchResults { top?: HomeFeedItem | null; sections: YoutubeSearchSection[] }
/** A YouTube section as the interface shows it: a Home row plus how to show it and how to ask for more. */
export interface SearchRow extends HomeRow { kind: SearchSectionKind; moreParams?: string }

export function searchYoutube(query: string) {
  return invoke<YoutubeSearchResults>('search_youtube_sections', { query });
}
export function searchYoutubeMore(query: string, params: string) {
  return invoke<HomeFeedItem[]>('search_youtube_more', { query, params });
}

export function cardOf(item: HomeFeedItem): HomeCard {
  return { key: `${item.kind}-${item.id}`, kind: item.kind, id: item.id, title: item.title, subtitle: item.subtitle, cover: item.cover ?? undefined, track: item.track };
}
/** By the section's kind, in the app's language: the answer's own titles are in the language YouTube is asked in. */
const SECTION_TITLES: Record<SearchSectionKind, MessageKey> = { songs: 'search.section.songs', artists: 'search.section.artists', albums: 'search.section.albums', playlists: 'search.section.playlists' };

export function searchRows(results: YoutubeSearchResults | null): SearchRow[] {
  return (results?.sections ?? []).map((section, index) => ({
    id: `search-${index}`,
    title: SECTION_TITLES[section.kind] ? t(SECTION_TITLES[section.kind]) : section.title,
    source: 'youtube' as const,
    kind: section.kind,
    moreParams: section.moreParams ?? undefined,
    cards: section.items.map(cardOf),
  })).filter((row) => row.cards.length > 0);
}

/** Lower case, without accents, single spaces: "Canção  Ação" and "cancao acao" match. */
export function normalizeSearch(text: string): string {
  return text.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase().replace(/\s+/g, ' ').trim();
}
/** Every word of the query appears somewhere in the text. */
export function matchesSearch(text: string, query: string): boolean {
  const words = normalizeSearch(query).split(' ').filter(Boolean);
  if (!words.length) return false;
  const haystack = normalizeSearch(text);
  return words.every((word) => haystack.includes(word));
}

export interface LibraryMatches { playlists: Playlist[]; tracks: LibraryItem[] }
/**
 * The user's playlists whose name matches, and the tracks of every loaded playlist whose title, artist
 * or album matches (each once: a YouTube track by its video, a local one by its id). Title matches first.
 */
export function searchLibrary(query: string, playlists: Playlist[], limits = { playlists: 12, tracks: 40 }): LibraryMatches {
  if (!normalizeSearch(query)) return { playlists: [], tracks: [] };
  const matchedPlaylists = playlists.filter((playlist) => matchesSearch(playlist.name, query)).slice(0, limits.playlists);
  const seen = new Set<string>();
  const byTitle: LibraryItem[] = [];
  const byOther: LibraryItem[] = [];
  for (const playlist of playlists) {
    for (const track of playlist.tracks) {
      const key = track.youtubeId ? `yt:${track.youtubeId}` : track.id;
      if (seen.has(key) || track.unavailableReason === 'removed') continue;
      if (matchesSearch(track.title, query)) { seen.add(key); byTitle.push(track); }
      else if (matchesSearch(`${track.title} ${track.artist} ${track.album}`, query)) { seen.add(key); byOther.push(track); }
    }
  }
  return { playlists: matchedPlaylists, tracks: [...byTitle, ...byOther].slice(0, limits.tracks) };
}
