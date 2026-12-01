import { t } from '../i18n/current';
import type { RadioSeed } from './radio';
import { invoke } from './native';
import type { HomeCard, HomeFeedItem, HomeFeedSection, HomeRow } from './home-feed';
import { cardOf } from './search';

/** An artist's YouTube Music page and the artists of a track (`youtube_artist.rs`). */
export interface ArtistRef { id: string; name: string }
export interface ArtistPage {
  id: string;
  name: string;
  cover?: string | null;
  /** Listeners or subscribers, as the service words it. */
  subtitle: string;
  description: string;
  songs: HomeFeedItem[];
  /** The list with all the artist's songs, when the page links to it. */
  songsList?: string | null;
  /** What the page's radio button starts. */
  radio?: RadioSeed | null;
  sections: HomeFeedSection[];
}

export function loadArtist(artistId: string) {
  return invoke<ArtistPage>('load_youtube_artist', { artistId });
}
export function trackArtists(videoId: string) {
  return invoke<ArtistRef[]>('youtube_track_artists', { videoId });
}

/** The page's picture is a wide banner: a circle would cut it off center. The picture server crops a square one
 *  when asked for equal sides; other addresses are left as they are. */
export function squarePhoto(url: string): string {
  return /^https:\/\/[\w.-]*(?:googleusercontent|ggpht)\.com\//.test(url) ? url.replace(/=w\d+-h\d+[\w-]*$/, '=w544-h544-p-l90-rj') : url;
}

/** The top songs as a row: a song played from it queues the others after it. */
export function artistSongsRow(page: ArtistPage, title: string): HomeRow {
  return { id: `artist-${page.id}-songs`, title, source: 'youtube', cards: page.songs.map(cardOf) };
}
export function artistRows(page: ArtistPage): HomeRow[] {
  return page.sections.map((section, index) => ({ id: `artist-${page.id}-${index}`, title: section.title, source: 'youtube' as const, cards: section.items.map(cardOf) }));
}
/** The list with all the songs, as a card: it opens and plays like any playlist of the Home. */
export function allSongsCard(page: ArtistPage, label: string): HomeCard | null {
  if (!page.songsList) return null;
  return { key: `playlist-${page.songsList}`, kind: 'playlist', id: page.songsList, title: `${page.name} · ${label}`, subtitle: page.name, cover: page.cover ?? undefined };
}

/** What an imported file carries when it names no artist or album. The data keeps these words, whatever the
 *  language; only what is read on screen changes. */
export const shownArtist = (name: string | undefined) => (name === 'Arquivo local' ? t('track.localFile') : name ?? '');
export const shownAlbum = (name: string | undefined) => (name === 'Biblioteca local' ? t('track.localAlbum') : name ?? '');

/** Artist names a track may carry that name nobody: nothing to look up. */
const PLACEHOLDER_ARTISTS = new Set(['', 'youtube', 'arquivo local']);
export function namesAnArtist(name: string | undefined): boolean {
  return !PLACEHOLDER_ARTISTS.has((name ?? '').trim().toLowerCase());
}
