import { describe, expect, it } from 'vitest';
import type { Playlist } from '../models/library';
import { feedRows, greetingKey, isHomeListId, orderByRecent, rememberRecent, rowTracks, type HomeFeed } from './home-feed';

const playlist = (id: string): Playlist => ({ id, name: id, source: 'online', mode: 'online', tracks: [] });
const track = (id: string) => ({ id: `youtube-${id}`, youtubeId: id, title: id, artist: 'A', album: 'YouTube Music', duration: '--:--', source: 'youtube' as const, accent: '#ff5f55' });

describe('home feed helpers', () => {
  it('greets by the time of day', () => {
    expect([4, 5, 11, 12, 17, 18, 23].map(greetingKey)).toEqual([
      'home.greeting.evening', 'home.greeting.morning', 'home.greeting.morning', 'home.greeting.afternoon',
      'home.greeting.afternoon', 'home.greeting.evening', 'home.greeting.evening',
    ]);
  });

  it('keeps recent playlists most recent first, without repeats, up to the limit', () => {
    expect(rememberRecent(['b', 'a', 'c'], 'a')).toEqual(['a', 'b', 'c']);
    expect(rememberRecent(['a', 'b'], 'c', 2)).toEqual(['c', 'a']);
  });

  it('lists recently played playlists first and skips ids that are gone', () => {
    const library = ['a', 'b', 'c', 'd'].map(playlist);
    expect(orderByRecent(library, ['c', 'gone', 'a']).map((p) => p.id)).toEqual(['c', 'a', 'b', 'd']);
    expect(orderByRecent(library, [], 2).map((p) => p.id)).toEqual(['a', 'b']);
  });

  it('turns feed sections into rows and drops empty ones', () => {
    const feed: HomeFeed = { fetchedAt: 1, stale: false, sections: [
      { title: 'Seleção rápida', items: [
        { kind: 'song', id: 's1', title: 'Um', subtitle: 'A', cover: 'https://c', track: track('s1') },
        { kind: 'playlist', id: 'VLRD1', title: 'Mix', subtitle: 'Playlist', cover: null },
        { kind: 'song', id: 's2', title: 'Dois', subtitle: 'B', track: track('s2') },
      ] },
      { title: 'Vazia', items: [] },
    ] };
    const rows = feedRows(feed);
    expect(rows).toHaveLength(1);
    expect(rows[0].cards.map((card) => card.key)).toEqual(['song-s1', 'playlist-VLRD1', 'song-s2']);
    expect(rows[0].cards[1].cover).toBeUndefined();
    expect(rowTracks(rows[0]).map((t) => t.youtubeId)).toEqual(['s1', 's2']);
    expect(feedRows(null)).toEqual([]);
  });

  it('tells Home lists apart from library playlists', () => {
    expect(isHomeListId('home:VLRD1')).toBe(true);
    expect(isHomeListId('VLPL1')).toBe(false);
  });
});
