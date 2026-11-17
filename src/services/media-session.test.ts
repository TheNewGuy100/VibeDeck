import { describe, expect, it } from 'vitest';
import { artworkForNotification, buildMediaUpdate, parseMediaCommand, seekPercent } from './media-session';

describe('buildMediaUpdate', () => {
  it('describes a playing track in milliseconds and keeps only text and numbers', () => {
    const update = buildMediaUpdate({ track: { title: ' Arbiter ', artist: 'Draeden', album: 'Arbiter' }, playing: true, durationSeconds: 174.4, positionSeconds: 12.34 });
    expect(update).toEqual({ hasTrack: true, title: 'Arbiter', artist: 'Draeden', album: 'Arbiter', durationMs: 174400, positionMs: 12340, playing: true, artworkUrl: '' });
  });

  it('says there is nothing to show without a track, and never reports it as playing', () => {
    const update = buildMediaUpdate({ track: null, playing: true, durationSeconds: 100, positionSeconds: 5 });
    expect(update.hasTrack).toBe(false);
    expect(update.playing).toBe(false);
    expect(update.title).toBe('');
  });

  it('clamps the position to the duration and survives odd numbers', () => {
    expect(buildMediaUpdate({ track: { title: 'a' }, playing: false, durationSeconds: 60, positionSeconds: 90 }).positionMs).toBe(60000);
    const odd = buildMediaUpdate({ track: { title: 'a' }, playing: false, durationSeconds: Number.NaN, positionSeconds: -4 });
    expect(odd.durationMs).toBe(0);
    expect(odd.positionMs).toBe(0);
  });

  it('cuts very long texts', () => {
    expect(buildMediaUpdate({ track: { title: 'x'.repeat(500) }, playing: false, durationSeconds: 1, positionSeconds: 0 }).title).toHaveLength(200);
  });
});

describe('artworkForNotification', () => {
  it('keeps https covers and asks Google thumbnails at a notification size', () => {
    expect(artworkForNotification('https://i.ytimg.com/vi/x/hqdefault.jpg')).toBe('https://i.ytimg.com/vi/x/hqdefault.jpg');
    expect(artworkForNotification('https://lh3.googleusercontent.com/abc=w226-h226-l90-rj')).toBe('https://lh3.googleusercontent.com/abc=w544-h544-l90-rj');
    expect(artworkForNotification('https://yt3.ggpht.com/abc=s88-c-k')).toBe('https://yt3.ggpht.com/abc=s544-c-k');
  });

  it('drops anything the platform should not fetch', () => {
    expect(artworkForNotification('http://example.com/a.jpg')).toBe('');
    expect(artworkForNotification('blob:https://x/1')).toBe('');
    expect(artworkForNotification('data:image/png;base64,AAAA')).toBe('');
    expect(artworkForNotification(null)).toBe('');
    expect(artworkForNotification(`https://x/${'a'.repeat(2100)}`)).toBe('');
  });

  it('goes into the update', () => {
    const update = buildMediaUpdate({ track: { title: 'a', coverUrl: 'https://i.ytimg.com/vi/x/hq.jpg' }, playing: true, durationSeconds: 10, positionSeconds: 1 });
    expect(update.artworkUrl).toBe('https://i.ytimg.com/vi/x/hq.jpg');
  });
});

describe('parseMediaCommand', () => {
  it('accepts the five commands and the seek position', () => {
    for (const command of ['play', 'pause', 'next', 'previous', 'seek']) {
      expect(parseMediaCommand({ command, positionMs: 1500 })).toEqual({ command, positionMs: 1500 });
    }
  });

  it('refuses anything else and fixes a bad position', () => {
    expect(parseMediaCommand(null)).toBeNull();
    expect(parseMediaCommand('play')).toBeNull();
    expect(parseMediaCommand({ command: 'stop' })).toBeNull();
    expect(parseMediaCommand({ command: 'seek', positionMs: -5 })).toEqual({ command: 'seek', positionMs: 0 });
    expect(parseMediaCommand({ command: 'seek', positionMs: Number.NaN })).toEqual({ command: 'seek', positionMs: 0 });
  });
});

describe('seekPercent', () => {
  it('turns a position into the slider value', () => {
    expect(seekPercent(30000, 120)).toBe(25);
    expect(seekPercent(999999, 120)).toBe(100);
  });

  it('has no answer without a known duration', () => {
    expect(seekPercent(1000, 0)).toBeNull();
    expect(seekPercent(1000, Number.NaN)).toBeNull();
  });
});
