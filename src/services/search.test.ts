import { describe, expect, it } from 'vitest';
import type { LibraryItem, Playlist } from '../models/library';
import { matchesSearch, normalizeSearch, searchLibrary, searchRows } from './search';

const track = (id: string, title: string, artist = 'A', extra: Partial<LibraryItem> = {}): LibraryItem => ({ id, title, artist, album: 'Album', duration: '3:00', source: 'youtube', accent: '#fff', youtubeId: id, ...extra });
const playlist = (id: string, name: string, tracks: LibraryItem[] = []): Playlist => ({ id, name, source: 'online', mode: 'online', tracks });

describe('search helpers', () => {
  it('ignores case, accents and extra spaces, and needs every word', () => {
    expect(normalizeSearch('  Canção   AÇÃO ')).toBe('cancao acao');
    expect(matchesSearch('Ação e Reação', 'acao reacao')).toBe(true);
    expect(matchesSearch('Ação e Reação', 'acao amor')).toBe(false);
    expect(matchesSearch('Qualquer', '   ')).toBe(false);
  });

  it('finds playlists by name and tracks by title first, then by artist or album, each once', () => {
    const lists = [
      playlist('p1', 'Blue Mood', [track('v1', 'Blue', 'Eiffel 65'), track('v2', 'Red', 'Blue Band')]),
      playlist('p2', 'Outra', [track('v1', 'Blue', 'Eiffel 65'), track('v3', 'Gone', 'X', { unavailableReason: 'removed', title: 'Blue gone' })]),
    ];
    const found = searchLibrary('blue', lists);
    expect(found.playlists.map((p) => p.id)).toEqual(['p1']);
    expect(found.tracks.map((t) => t.id)).toEqual(['v1', 'v2']);
    expect(searchLibrary('', lists)).toEqual({ playlists: [], tracks: [] });
  });

  it('turns YouTube sections into rows with their kind and see-more filter', () => {
    const rows = searchRows({ sections: [
      { title: 'Músicas', kind: 'songs', moreParams: 'S', items: [{ kind: 'song', id: 'v1', title: 'Blue', subtitle: 'Eiffel 65', track: track('v1', 'Blue') }] },
      { title: 'Vazia', kind: 'albums', items: [] },
    ] });
    expect(rows).toHaveLength(1);
    expect([rows[0].kind, rows[0].moreParams, rows[0].cards[0].key]).toEqual(['songs', 'S', 'song-v1']);
  });
});
