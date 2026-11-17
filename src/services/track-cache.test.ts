import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LISTING_FORMAT_SINCE_SECONDS, applyCacheEvent, downloadReport, reportText, formatBytes, listedAt, noSpaceMessage, markOf, refreshStalePlaylists, savedCount, shouldSkipRefresh, stalePlaylists, trackMark, youtubeVideoIds, type CacheEntry } from './track-cache';

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }));

function entry(videoId: string, state: CacheEntry['state'], extra: Partial<CacheEntry> = {}): CacheEntry {
  return { videoId, state, bytes: 0, holders: ['p1'], ...extra };
}

describe('youtubeVideoIds', () => {
  it('keeps unique YouTube ids in order and ignores local files', () => {
    const ids = youtubeVideoIds([
      { source: 'youtube', youtubeId: 'a' },
      { source: 'local' },
      { source: 'youtube', youtubeId: 'b' },
      { source: 'youtube', youtubeId: 'a' },
      { source: 'youtube' },
    ]);
    expect(ids).toEqual(['a', 'b']);
  });
});

describe('markOf', () => {
  it('shows saved only for a complete entry and progress for the ones on their way', () => {
    expect(markOf(entry('a', 'complete'))).toBe('saved');
    expect(markOf(entry('a', 'downloading'))).toBe('downloading');
    expect(markOf(entry('a', 'queued'))).toBe('downloading');
    expect(markOf(entry('a', 'failed'))).toBe('none');
    expect(markOf(undefined)).toBe('none');
  });

  it('marks a track by its YouTube id and never marks a local file', () => {
    const entries = new Map([['a', entry('a', 'complete')]]);
    expect(trackMark({ source: 'youtube', youtubeId: 'a' }, entries)).toBe('saved');
    expect(trackMark({ source: 'youtube', youtubeId: 'z' }, entries)).toBe('none');
    expect(trackMark({ source: 'local', youtubeId: 'a' }, entries)).toBe('none');
  });
});

describe('savedCount', () => {
  it('counts the complete ones out of the playlist', () => {
    const entries = new Map([['a', entry('a', 'complete')], ['b', entry('b', 'downloading')]]);
    expect(savedCount(['a', 'b', 'c'], entries)).toEqual({ saved: 1, total: 3 });
    expect(savedCount([], entries)).toEqual({ saved: 0, total: 0 });
  });
});

describe('applyCacheEvent', () => {
  it('follows a track from progress to done', () => {
    const entries = new Map<string, CacheEntry>();
    applyCacheEvent(entries, { kind: 'progress', videoId: 'a', bytes: 100, total: 400 });
    expect(entries.get('a')).toMatchObject({ state: 'downloading', bytes: 100, clen: 400 });
    applyCacheEvent(entries, { kind: 'done', videoId: 'a', bytes: 0, total: 0 });
    expect(entries.get('a')).toMatchObject({ state: 'complete', bytes: 400, clen: 400 });
  });

  it('keeps the holders it already knew and records a failure', () => {
    const entries = new Map([['a', entry('a', 'downloading', { holders: ['p1', 'p2'] })]]);
    applyCacheEvent(entries, { kind: 'failed', videoId: 'a', bytes: 0, total: 0 });
    expect(entries.get('a')).toMatchObject({ state: 'failed', holders: ['p1', 'p2'] });
  });
});

describe('stalePlaylists', () => {
  const hour = 3600;

  it('lists the playlists whose listing is old or never reconciled, oldest first', () => {
    const now = LISTING_FORMAT_SINCE_SECONDS + 100_000;
    const listed = new Map([['fresh', now - hour], ['old', now - 7 * hour], ['never', 0], ['older', now - 9 * hour]]);
    expect(stalePlaylists(listed, now)).toEqual(['never', 'older', 'old']);
  });

  it('is empty when everything was reconciled recently', () => {
    const now = LISTING_FORMAT_SINCE_SECONDS + 100_000;
    expect(stalePlaylists(new Map([['a', now - 10]]), now)).toEqual([]);
    expect(stalePlaylists(new Map(), now)).toEqual([]);
  });

  it('reads once more a listing taken before the stored data had the removed mark, however recent', () => {
    const now = LISTING_FORMAT_SINCE_SECONDS + 60;
    expect(stalePlaylists(new Map([['before', LISTING_FORMAT_SINCE_SECONDS - 60], ['after', LISTING_FORMAT_SINCE_SECONDS + 10]]), now)).toEqual(['before']);
  });
});

describe('shouldSkipRefresh', () => {
  it('holds back on a cellular or data-saving connection only', () => {
    expect(shouldSkipRefresh({ type: 'cellular' })).toBe(true);
    expect(shouldSkipRefresh({ saveData: true })).toBe(true);
    expect(shouldSkipRefresh({ type: 'wifi' })).toBe(false);
    expect(shouldSkipRefresh({})).toBe(false);
    expect(shouldSkipRefresh(undefined)).toBe(false);
  });
});

describe('refreshStalePlaylists', () => {
  beforeEach(() => {
    invokeMock.mockReset();
    listedAt.value = new Map();
  });

  it('reads the stale playlists one after the other, in order, and skips a failing one', async () => {
    invokeMock.mockResolvedValue({ entries: [], playlists: [{ id: 'b', listedAt: LISTING_FORMAT_SINCE_SECONDS + 200 - 20 * 3600 }, { id: 'a', listedAt: LISTING_FORMAT_SINCE_SECONDS + 100 - 20 * 3600 }, { id: 'fresh', listedAt: LISTING_FORMAT_SINCE_SECONDS + 99_900 }] });
    const order: string[] = [];
    let running = 0;
    let overlapped = false;
    const done = await refreshStalePlaylists(async (id) => {
      running += 1;
      overlapped = overlapped || running > 1;
      order.push(id);
      await Promise.resolve();
      running -= 1;
      if (id === 'a') throw new Error('offline');
    }, LISTING_FORMAT_SINCE_SECONDS + 100_000);
    expect(order).toEqual(['a', 'b']);
    expect(overlapped).toBe(false);
    expect(done).toBe(1);
  });

  it('does nothing when the cache is not running', async () => {
    invokeMock.mockRejectedValue(new Error('track_cache_unavailable'));
    const load = vi.fn();
    expect(await refreshStalePlaylists(load)).toBe(0);
    expect(load).not.toHaveBeenCalled();
  });
});

describe('applyCacheEvent changed', () => {
  it('leaves the entries alone: the caller reads the whole state again', () => {
    const entries = new Map([['a', entry('a', 'complete')]]);
    applyCacheEvent(entries, { kind: 'changed', videoId: '', bytes: 0, total: 0 });
    expect([...entries.keys()]).toEqual(['a']);
    expect(entries.get('a')?.state).toBe('complete');
  });
});

describe('space messages', () => {
  it('formats sizes the way people read them', () => {
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(3_300_000)).toBe('3,3 MB');
    expect(formatBytes(2_000_000_000)).toBe('2,0 GB');
    expect(formatBytes(-5)).toBe('0 B');
  });

  it('says what is missing, and tells turning on apart from running out mid-way', () => {
    const on = noSpaceMessage(2_000_000_000, 1_200_000_000, true);
    expect(on).toContain('2,0 GB');
    expect(on).toContain('1,2 GB');
    expect(on).toContain('Sem espaço para baixar esta playlist');
    const running = noSpaceMessage(5_000_000, 100, false);
    expect(running).toContain('retomam');
    expect(running).not.toBe(on);
  });

  it('a no-space event changes no entries', () => {
    const entries = new Map([['a', entry('a', 'complete')]]);
    applyCacheEvent(entries, { kind: 'no-space', videoId: '', bytes: 1, total: 2 });
    expect([...entries.keys()]).toEqual(['a']);
  });
});

describe('download report', () => {
  const yt = (id: string, extra: Record<string, unknown> = {}) => ({ source: 'youtube' as const, youtubeId: id, ...extra });

  it('leaves removed tracks out of what is wanted and counts them on their own', () => {
    const tracks = [yt('a'), yt('b'), yt('c'), yt('gone', { unavailableReason: 'removed' }), yt('a')];
    const entries = new Map([['a', entry('a', 'complete')], ['b', entry('b', 'downloading')], ['c', entry('c', 'failed')]]);
    expect(downloadReport(tracks, entries)).toEqual({ total: 3, saved: 1, pending: 1, failed: 1, removed: 1 });
  });

  it('says it is done when nothing is waiting, even with removed tracks listed', () => {
    const tracks = [yt('a'), yt('b'), yt('gone', { unavailableReason: 'removed' }), yt('gone2', { unavailableReason: 'removed' })];
    const entries = new Map([['a', entry('a', 'complete')], ['b', entry('b', 'complete')]]);
    const report = downloadReport(tracks, entries);
    expect(report).toEqual({ total: 2, saved: 2, pending: 0, failed: 0, removed: 2 });
    expect(reportText(report)).toBe('2 baixadas · 2 indisponíveis');
  });

  it('shows the progress while something is still on its way, and the failures', () => {
    expect(reportText({ total: 10, saved: 4, pending: 5, failed: 1, removed: 0 })).toBe('Baixando 4/10 · 1 com erro');
    expect(reportText({ total: 3, saved: 3, pending: 0, failed: 0, removed: 1 })).toBe('3 baixadas · 1 indisponível');
  });
});
