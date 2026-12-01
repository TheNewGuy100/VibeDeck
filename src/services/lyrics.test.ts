import { afterEach, describe, expect, it, vi } from 'vitest';
import { RETRY_DELAYS_MS, activeLineIndex, clockSeconds, createLyricsStore, isLyrics, lineSeconds, lyricsSubject, type Lyrics, type LyricsQuery } from './lyrics';

// Every lyric here is made up.
const lines = [{ startMs: 1000, text: 'um' }, { startMs: 4000, text: '' }, { startMs: 9000, text: 'dois' }];
const answer = (videoId: string | null, extra: Partial<Lyrics> = {}): Lyrics => ({ videoId, status: 'synced', source: 'youtube', attribution: null, lines, plain: null, ...extra });
const song = (id: string) => ({ key: id, videoId: id, title: `Faixa ${id}`, artist: 'Alguém', durationSeconds: 200 });
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

function deferredLoader() {
  const calls: { query: LyricsQuery; give: (value: unknown) => void; fail: () => void }[] = [];
  const load = (query: LyricsQuery) => new Promise<unknown>((give, reject) => { calls.push({ query, give, fail: () => reject(new Error('offline')) }); });
  return { calls, load };
}

afterEach(() => vi.useRealTimers());

describe('lyrics helpers', () => {
  it('finds the line being sung, with the offset', () => {
    expect([0, 1000, 5000, 60_000].map((at) => activeLineIndex(lines, at))).toEqual([-1, 0, 1, 2]);
    expect(activeLineIndex(lines, 9200, 500)).toBe(1);
    expect(activeLineIndex([], 10)).toBe(-1);
    expect(lineSeconds(lines[2]!, 500)).toBe(9.5);
    expect(lineSeconds(lines[0]!, -5000)).toBe(0);
  });

  it('searches with the length of the entry and waits when there is nothing to search with', () => {
    expect(clockSeconds('1:02:03')).toBe(3723);
    expect(clockSeconds('--:--')).toBe(0);
    expect(lyricsSubject({ id: 'a', youtubeId: 'v', title: 'T', artist: 'A', duration: '3:05' }, 999)?.durationSeconds).toBe(185);
    expect(lyricsSubject({ id: 'local', title: 'T', artist: 'A', duration: '--:--' })).toBeNull();
    expect(lyricsSubject({ id: 'local', title: 'T', artist: 'A' }, 90.4)).toMatchObject({ key: 'local', videoId: null, durationSeconds: 90 });
  });

  it('refuses an answer it cannot read', () => {
    expect(isLyrics(answer('v'))).toBe(true);
    expect(isLyrics(answer('v', { lines: [] }))).toBe(false);
    expect(isLyrics(answer('v', { lines: [lines[2]!, lines[0]!] }))).toBe(false);
    expect(isLyrics(answer('v', { status: 'plain' }))).toBe(false);
    expect(isLyrics({ status: 'none' })).toBe(false);
  });
});

describe('lyrics store', () => {
  it('asks only while a view wants it, once for the same song, and remembers the answer', async () => {
    const { calls, load } = deferredLoader();
    const store = createLyricsStore(load);
    store.setSubject(song('a'));
    expect(calls).toHaveLength(0);
    store.setWanted('drawer', true);
    store.setSubject(song('a'));
    store.setWanted('tv', true);
    expect(calls).toHaveLength(1);
    calls[0]!.give(answer('a'));
    await flush();
    expect(store.phase.value).toBe('ready');
    store.setSubject(song('b'));
    store.setSubject(song('a'));
    expect(calls).toHaveLength(2);
    expect(store.lyrics.value?.videoId).toBe('a');
  });

  it('drops an answer that arrives after the song changed', async () => {
    const { calls, load } = deferredLoader();
    const store = createLyricsStore(load);
    store.setWanted('drawer', true);
    store.setSubject(song('a'));
    store.setSubject(song('b'));
    calls[0]!.give(answer('a'));
    await flush();
    expect([store.phase.value, store.lyrics.value]).toEqual(['loading', null]);
    calls[1]!.give(answer('b'));
    await flush();
    expect(store.lyrics.value?.videoId).toBe('b');
  });

  it('does not repeat a request that is still on its way', () => {
    const { calls, load } = deferredLoader();
    const store = createLyricsStore(load);
    store.setWanted('drawer', true);
    store.setSubject(song('a'));
    store.setSubject(song('b'));
    store.setSubject(song('a'));
    expect(calls.map((call) => call.query.videoId)).toEqual(['a', 'b']);
  });

  it('applies nothing invalid and waits longer before each new try, then stops', async () => {
    vi.useFakeTimers();
    const load = vi.fn(async () => ({ status: 'synced' }));
    const store = createLyricsStore(load);
    store.setWanted('drawer', true);
    store.setSubject(song('a'));
    await vi.advanceTimersByTimeAsync(0);
    expect([store.phase.value, store.lyrics.value, load.mock.calls.length]).toEqual(['error', null, 1]);
    for (const [index, delay] of RETRY_DELAYS_MS.entries()) {
      await vi.advanceTimersByTimeAsync(delay - 1);
      expect(load).toHaveBeenCalledTimes(index + 1);
      await vi.advanceTimersByTimeAsync(1);
      expect(load).toHaveBeenCalledTimes(index + 2);
    }
    await vi.advanceTimersByTimeAsync(120_000);
    expect(load).toHaveBeenCalledTimes(RETRY_DELAYS_MS.length + 1);
    store.retry();
    await vi.advanceTimersByTimeAsync(0);
    expect(load).toHaveBeenCalledTimes(RETRY_DELAYS_MS.length + 2);
  });

  it('stops trying when nobody is looking and asks again when someone is', async () => {
    vi.useFakeTimers();
    const load = vi.fn(async () => { throw new Error('offline'); });
    const store = createLyricsStore(load);
    store.setWanted('drawer', true);
    store.setSubject(song('a'));
    await vi.advanceTimersByTimeAsync(0);
    store.setWanted('drawer', false);
    await vi.advanceTimersByTimeAsync(120_000);
    expect(load).toHaveBeenCalledTimes(1);
    store.setWanted('drawer', true);
    expect(load).toHaveBeenCalledTimes(2);
  });

  it('keeps the third party choice and asks again with it', async () => {
    const saved = new Map<string, string>();
    const storage = { getItem: (key: string) => saved.get(key) ?? null, setItem: (key: string, value: string) => { saved.set(key, value); } };
    const load = vi.fn(async (query: LyricsQuery) => answer(query.videoId));
    const store = createLyricsStore(load, storage);
    store.setWanted('drawer', true);
    store.setSubject(song('a'));
    await flush();
    store.setThirdParty(false);
    await flush();
    expect(load.mock.calls.map(([query]) => query.thirdParty)).toEqual([true, false]);
    expect(createLyricsStore(load, storage).thirdParty.value).toBe(false);
  });

  it('keeps each song its own offset', () => {
    const store = createLyricsStore(deferredLoader().load);
    store.setSubject(song('a'));
    store.setOffset(500);
    store.setSubject(song('b'));
    expect(store.offsetMs.value).toBe(0);
    store.setSubject(song('a'));
    expect(store.offsetMs.value).toBe(500);
  });
});
