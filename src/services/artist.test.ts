import { describe, expect, it } from 'vitest';
import { allSongsCard, artistRows, artistSongsRow, namesAnArtist, squarePhoto, type ArtistPage } from './artist';

const page: ArtistPage = {
  id: 'UCx', name: 'Eiffel 65', subtitle: '', description: '', songsList: 'VLOLAK5uy_all',
  songs: [{ kind: 'song', id: 'v1', title: 'Blue', subtitle: 'Eiffel 65' }],
  sections: [{ title: 'Fãs também curtem', items: [{ kind: 'artist', id: 'UCy', title: 'Gala', subtitle: '' }] }],
};

describe('artist page', () => {
  it('turns the songs and sections into rows and the full list into a playlist card', () => {
    expect(artistSongsRow(page, 'Músicas').cards[0].id).toBe('v1');
    expect(artistRows(page)[0].cards[0].kind).toBe('artist');
    expect(allSongsCard(page, 'Músicas')).toMatchObject({ kind: 'playlist', id: 'VLOLAK5uy_all', title: 'Eiffel 65 · Músicas' });
    expect(allSongsCard({ ...page, songsList: null }, 'Músicas')).toBeNull();
  });

  it('asks the picture server for a square photo', () => {
    expect(squarePhoto('https://lh3.googleusercontent.com/abc=w1440-h600-l90-rj')).toBe('https://lh3.googleusercontent.com/abc=w544-h544-p-l90-rj');
    expect(squarePhoto('https://yt3.ggpht.com/abc=w2874-h1197-l90-rj-dcAbC')).toBe('https://yt3.ggpht.com/abc=w544-h544-p-l90-rj');
    expect(squarePhoto('https://example.com/a=w1-h2')).toBe('https://example.com/a=w1-h2');
  });

  it('knows a placeholder from an artist name', () => {
    expect([namesAnArtist('Gala'), namesAnArtist('YouTube'), namesAnArtist('Arquivo local'), namesAnArtist(undefined)]).toEqual([true, false, false, false]);
  });
});
