import { describe, expect, it, vi } from 'vitest';
import type { LibraryItem, Playlist } from '../../models/library';
import type { PaginationPage } from '../playlist-loader';
import { abortError, isAbortError, LibraryOrchestrator } from './orchestrator';
import { LoginFailedError, type CachedPlaylist, type LibraryProvider, type PageSaveRequest, type SyncLogLevel } from './types';

const track = (id: string): LibraryItem => ({ id, title: id, artist: 'A', album: 'B', duration: '1:00', source: 'youtube', accent: '#fff' });
const playlist = (id: string, extra: Partial<Playlist> = {}): Playlist => ({ id, name: id, source: 'online', mode: 'online', tracks: [], ...extra });
const page = (ids: string[], hasMore: boolean, continuation: string | null = null, expectedCount?: number): PaginationPage<LibraryItem> => ({ items: ids.map(track), hasMore, continuation, expectedCount });

interface Deferred<T> { promise: Promise<T>; resolve: (value: T) => void; reject: (error: unknown) => void }
function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

/** A scriptable provider: each page call can be answered from a queue or held open. */
class FakeProvider implements LibraryProvider {
  readonly label = 'Fake';
  session = true;
  playlists: Playlist[] = [playlist('p1'), playlist('p2')];
  pages = new Map<string, PaginationPage<LibraryItem>[]>();
  firstCalls: string[] = [];
  nextCalls: string[] = [];
  connectCalls: boolean[] = [];
  disconnected = false;
  connectImpl: (force: boolean, signal: AbortSignal) => Promise<void> = async () => undefined;
  listImpl: () => Promise<Playlist[]> = async () => this.playlists;
  firstGate: Promise<void> | null = null;
  cached: CachedPlaylist[] = [];
  saved: PageSaveRequest[] = [];
  retryable = (error: unknown) => (error as { retryable?: boolean } | null)?.retryable === true;
  authError = (error: unknown) => (error as { auth?: boolean } | null)?.auth === true;
  failFirst: Record<string, unknown[]> = {};
  cache = {
    load: async () => this.cached,
    savePage: async (request: PageSaveRequest) => { this.saved.push(request); },
  };

  constructor(readonly id = 'fake') {}
  restoreSession = async () => this.session;
  async connect({ force, signal }: { force: boolean; signal: AbortSignal }) { this.connectCalls.push(force); await this.connectImpl(force, signal); }
  async disconnect() { this.disconnected = true; }
  listPlaylists = () => this.listImpl();
  isRetryable = this.retryable;
  isAuthError = this.authError;
  async loadFirstPage(item: Playlist) {
    this.firstCalls.push(item.id);
    const failure = this.failFirst[item.id]?.shift();
    if (failure) throw failure;
    if (this.firstGate) await this.firstGate;
    return this.next(item.id);
  }
  async loadNextPage(item: Playlist) {
    this.nextCalls.push(item.id);
    return this.next(item.id);
  }
  private next(id: string) {
    const queue = this.pages.get(id);
    if (!queue?.length) throw new Error(`no page scripted for ${id}`);
    return queue.shift()!;
  }
}

function setup(options: { provider?: FakeProvider; maxConcurrent?: number; retries?: number } = {}) {
  const provider = options.provider ?? new FakeProvider();
  const logs: [SyncLogLevel, string][] = [];
  const orchestrator = new LibraryOrchestrator({ maxConcurrent: options.maxConcurrent, retries: options.retries, retryDelayMs: 1, sleep: () => Promise.resolve(), log: (level, message) => logs.push([level, message]) });
  orchestrator.register(provider);
  const state = () => orchestrator.getSnapshot().providers[0];
  const list = (id: string) => state().playlists.find((item) => item.id === id)!;
  return { provider, orchestrator, logs, state, list };
}

describe('session', () => {
  it('restores a stored session: cached playlists first, then the fresh listing', async () => {
    const { provider, orchestrator, state } = setup();
    provider.cached = [{ ...playlist('p1', { tracks: [track('a')], terminal: true }), generation: 4 }];
    const gate = deferred<Playlist[]>();
    provider.listImpl = () => gate.promise;
    const restoring = orchestrator.restore('fake');
    await tick();
    expect(state().auth).toBe('connected');
    expect(state().playlists.map((item) => item.id)).toEqual(['p1']);
    expect(state().playlists[0]).toMatchObject({ status: 'complete', loaded: 1 });
    expect(state().listing).toBe('loading');
    gate.resolve(provider.playlists);
    await expect(restoring).resolves.toEqual({ connected: true });
    expect(state().playlists.map((item) => item.id)).toEqual(['p1', 'p2']);
    expect(state().playlists[0].loaded).toBe(1);
    expect(state().listing).toBe('ready');
  });

  it('asks again when the listing comes back empty and keeps the cache if it stays empty', async () => {
    const { provider, orchestrator, state, logs } = setup();
    provider.cached = [{ ...playlist('p1', { tracks: [track('a')], terminal: true }), generation: 4 }];
    let calls = 0;
    provider.listImpl = async () => { calls += 1; return []; };
    await orchestrator.restore('fake');
    expect(calls).toBe(2);
    expect(state().playlists.map((item) => item.id)).toEqual(['p1']);
    expect(state().listing).toBe('ready');
    expect(logs.some(([level, message]) => level === 'warn' && message.includes('keeping 1 known'))).toBe(true);
  });

  it('takes the second answer when the first listing was only a hiccup', async () => {
    const { provider, orchestrator, state } = setup();
    let calls = 0;
    provider.listImpl = async () => { calls += 1; return calls === 1 ? [] : provider.playlists; };
    await orchestrator.restore('fake');
    expect(state().playlists.map((item) => item.id)).toEqual(['p1', 'p2']);
  });

  it('stays signed out, with no data, when there is no stored session', async () => {
    const { provider, orchestrator, state } = setup();
    provider.session = false;
    provider.cached = [{ ...playlist('old'), generation: 1 }];
    await expect(orchestrator.restore('fake')).resolves.toEqual({ connected: false });
    expect(state()).toMatchObject({ auth: 'signed-out', playlists: [] });
  });

  it('keeps the cached playlists when the refresh fails but the session is fine', async () => {
    const { provider, orchestrator, state } = setup();
    provider.cached = [{ ...playlist('p1'), generation: 1 }];
    provider.listImpl = async () => { throw new Error('offline'); };
    await expect(orchestrator.restore('fake')).resolves.toEqual({ connected: true });
    expect(state()).toMatchObject({ auth: 'connected', listing: 'error' });
    expect(state().playlists.map((item) => item.id)).toEqual(['p1']);
  });

  it('connects, lists the playlists and does not load any tracks', async () => {
    const { provider, orchestrator, state } = setup();
    await orchestrator.connect('fake');
    expect(provider.connectCalls).toEqual([false]);
    expect(state()).toMatchObject({ auth: 'connected', listing: 'ready' });
    expect(state().playlists.map((item) => [item.id, item.status])).toEqual([['p1', 'idle'], ['p2', 'idle']]);
    expect(provider.firstCalls).toEqual([]);
  });

  it('signs in again once when the stored session is not accepted', async () => {
    const { provider, orchestrator, state } = setup();
    let listings = 0;
    provider.listImpl = async () => { listings += 1; if (listings === 1) throw new Error('401'); return provider.playlists; };
    await orchestrator.connect('fake');
    expect(provider.connectCalls).toEqual([false, true]);
    expect(state().auth).toBe('connected');
  });

  it('does not open a second login after the user cancelled or timed out', async () => {
    const { provider, orchestrator, state } = setup();
    provider.connectImpl = async () => { throw new LoginFailedError('A janela de login foi fechada.'); };
    await expect(orchestrator.connect('fake')).rejects.toThrow('fechada');
    expect(provider.connectCalls).toEqual([false]);
    expect(state()).toMatchObject({ auth: 'error', error: 'A janela de login foi fechada.' });
  });

  it('shares one connect between concurrent callers', async () => {
    const { provider, orchestrator } = setup();
    const gate = deferred<void>();
    provider.connectImpl = () => gate.promise;
    const first = orchestrator.connect('fake');
    const second = orchestrator.connect('fake');
    gate.resolve();
    await Promise.all([first, second]);
    expect(provider.connectCalls).toHaveLength(1);
  });

  it('disconnect clears the data and cancels a login that is still waiting', async () => {
    const { provider, orchestrator, state } = setup();
    const gate = deferred<void>();
    provider.connectImpl = (_force, signal) => new Promise((_resolve, reject) => { signal.addEventListener('abort', () => reject(abortError())); void gate; });
    const connecting = orchestrator.connect('fake');
    await tick();
    expect(state().auth).toBe('connecting');
    await orchestrator.disconnect('fake');
    await expect(connecting).rejects.toSatisfy(isAbortError);
    expect(state()).toMatchObject({ auth: 'signed-out', playlists: [] });
    expect(provider.disconnected).toBe(true);
  });
});

describe('loading tracks', () => {
  async function connected(setupOptions: Parameters<typeof setup>[0] = {}) {
    const context = setup(setupOptions);
    await context.orchestrator.connect('fake');
    return context;
  }

  it('loads every page, reports progress and saves each page to the cache', async () => {
    const { provider, orchestrator, list } = await connected();
    provider.pages.set('p1', [page(['a', 'b'], true, 'c1', 5), page(['c', 'd'], true, 'c2'), page(['e'], false)]);
    const seen: number[] = [];
    orchestrator.subscribe(() => { seen.push(list('p1').loaded); });
    const result = await orchestrator.ensureLoaded('fake', 'p1');
    expect(result).toMatchObject({ status: 'complete', loaded: 5, pages: 3, expected: 5 });
    expect(result.playlist).toMatchObject({ terminal: true, continuation: null });
    expect(result.playlist.tracks.map((item) => item.id)).toEqual(['a', 'b', 'c', 'd', 'e']);
    expect(provider.nextCalls).toEqual(['p1', 'p1']);
    expect(seen).toContain(2);
    expect(seen.at(-1)).toBe(5);
    expect(provider.saved.map((request) => [request.tracks.length, request.hasMore])).toEqual([[2, true], [2, true], [1, false]]);
    expect(new Set(provider.saved.map((request) => request.generation)).size).toBe(1);
  });

  it('marks a playlist partial when the provider never confirms the end', async () => {
    const { provider, orchestrator, logs } = await connected();
    provider.pages.set('p1', [page(['a', 'b'], true, 'c1'), page([], true, 'c2')]);
    const result = await orchestrator.ensureLoaded('fake', 'p1');
    expect(result).toMatchObject({ status: 'partial', stopReason: 'empty-page', loaded: 2 });
    expect(result.playlist.terminal).toBe(false);
    expect(logs.some(([level, message]) => level === 'warn' && message.includes('incomplete'))).toBe(true);
  });

  it('shares one load between concurrent callers and answers complete playlists at once', async () => {
    const { provider, orchestrator } = await connected();
    provider.pages.set('p1', [page(['a'], false)]);
    const [first, second] = await Promise.all([orchestrator.ensureLoaded('fake', 'p1'), orchestrator.ensureLoaded('fake', 'p1')]);
    expect(first).toEqual(second);
    expect(provider.firstCalls).toEqual(['p1']);
    await orchestrator.ensureLoaded('fake', 'p1');
    expect(provider.firstCalls).toEqual(['p1']);
  });

  it('continues a cached partial playlist from its cursor instead of starting over', async () => {
    const provider = new FakeProvider();
    provider.cached = [{ ...playlist('p1', { tracks: [track('a'), track('b')], continuation: 'c1', terminal: false }), generation: 2 }];
    const { orchestrator } = setup({ provider });
    await orchestrator.connect('fake');
    provider.pages.set('p1', [page(['c'], false)]);
    const result = await orchestrator.ensureLoaded('fake', 'p1');
    expect(provider.firstCalls).toEqual([]);
    expect(result.playlist.tracks.map((item) => item.id)).toEqual(['a', 'b', 'c']);
    expect(provider.saved[0].generation).toBeGreaterThan(2);
  });

  it('runs at most maxConcurrent loads and serves high priority first', async () => {
    const provider = new FakeProvider();
    provider.playlists = ['p1', 'p2', 'p3', 'p4'].map((id) => playlist(id));
    const { orchestrator } = setup({ provider, maxConcurrent: 1 });
    await orchestrator.connect('fake');
    const gate = deferred<void>();
    provider.firstGate = gate.promise;
    for (const id of ['p1', 'p2', 'p3', 'p4']) provider.pages.set(id, [page([`${id}-a`], false)]);
    const order: string[] = [];
    const run = (id: string, priority?: 'high') => orchestrator.ensureLoaded('fake', id, { priority }).then(() => order.push(id));
    const all = [run('p1'), run('p2'), run('p3'), run('p4', 'high')];
    await tick();
    expect(provider.firstCalls).toEqual(['p1']);
    gate.resolve();
    await Promise.all(all);
    expect(order).toEqual(['p1', 'p4', 'p2', 'p3']);
  });

  it('lifts a queued load to high priority when someone asks for it with priority', async () => {
    const provider = new FakeProvider();
    provider.playlists = ['p1', 'p2', 'p3'].map((id) => playlist(id));
    const { orchestrator } = setup({ provider, maxConcurrent: 1 });
    await orchestrator.connect('fake');
    const gate = deferred<void>();
    provider.firstGate = gate.promise;
    for (const id of ['p1', 'p2', 'p3']) provider.pages.set(id, [page([`${id}-a`], false)]);
    const order: string[] = [];
    const run = (id: string, priority?: 'high') => orchestrator.ensureLoaded('fake', id, { priority }).then(() => order.push(id));
    const all = [run('p1'), run('p2'), run('p3')];
    all.push(run('p3', 'high'));
    gate.resolve();
    await Promise.all(all);
    expect(provider.firstCalls).toEqual(['p1', 'p3', 'p2']);
    expect([...new Set(order)]).toEqual(['p1', 'p3', 'p2']);
  });

  it('retries a retryable failure with backoff and gives up on others at once', async () => {
    const { provider, orchestrator, list } = await connected();
    provider.failFirst.p1 = [{ retryable: true }, { retryable: true }];
    provider.pages.set('p1', [page(['a'], false)]);
    await expect(orchestrator.ensureLoaded('fake', 'p1')).resolves.toMatchObject({ status: 'complete' });
    expect(provider.firstCalls).toHaveLength(3);

    provider.failFirst.p2 = [new Error('boom')];
    await expect(orchestrator.ensureLoaded('fake', 'p2')).rejects.toThrow('boom');
    expect(provider.firstCalls.filter((id) => id === 'p2')).toHaveLength(1);
    expect(list('p2')).toMatchObject({ status: 'error', error: 'boom' });
  });

  it('stops retrying after the configured attempts', async () => {
    const { provider, orchestrator, list } = await connected({ retries: 1 });
    provider.failFirst.p1 = [{ retryable: true, message: 'x' }, { retryable: true }, { retryable: true }];
    await expect(orchestrator.ensureLoaded('fake', 'p1')).rejects.toBeDefined();
    expect(provider.firstCalls).toHaveLength(2);
    expect(list('p1').status).toBe('error');
  });

  it('recovers with retry() after an error and keeps what was loaded', async () => {
    const { provider, orchestrator, list } = await connected();
    provider.pages.set('p1', [page(['a'], true, 'c1')]);
    await expect(orchestrator.ensureLoaded('fake', 'p1')).rejects.toThrow('no page scripted');
    expect(list('p1')).toMatchObject({ status: 'error', loaded: 1 });
    provider.pages.set('p1', [page(['a', 'b'], false)]);
    await expect(orchestrator.retry('fake', 'p1')).resolves.toMatchObject({ status: 'complete', loaded: 2 });
  });

  it('flags the session as expired when the service rejects the credentials', async () => {
    const { provider, orchestrator, state } = await connected();
    provider.failFirst.p1 = [{ auth: true }];
    await expect(orchestrator.ensureLoaded('fake', 'p1')).rejects.toBeDefined();
    expect(state()).toMatchObject({ auth: 'error', error: 'A sessão expirou. Conecte a conta de novo.' });
  });

  it('drops late results after a disconnect and rejects queued loads', async () => {
    const provider = new FakeProvider();
    provider.playlists = ['p1', 'p2'].map((id) => playlist(id));
    const { orchestrator, state } = setup({ provider, maxConcurrent: 1 });
    await orchestrator.connect('fake');
    const gate = deferred<void>();
    provider.firstGate = gate.promise;
    provider.pages.set('p1', [page(['a'], false)]);
    const running = orchestrator.ensureLoaded('fake', 'p1');
    const queued = orchestrator.ensureLoaded('fake', 'p2');
    await tick();
    await orchestrator.disconnect('fake');
    gate.resolve();
    await expect(running).rejects.toSatisfy(isAbortError);
    await expect(queued).rejects.toSatisfy(isAbortError);
    expect(state()).toMatchObject({ auth: 'signed-out', playlists: [] });
    expect(provider.saved).toEqual([]);
  });

  it('rejects an unknown playlist and an unknown provider', async () => {
    const { orchestrator } = await connected();
    await expect(orchestrator.ensureLoaded('fake', 'nope')).rejects.toThrow('desconhecida');
    await expect(orchestrator.refreshListing('nope')).rejects.toThrow('desconhecido');
  });
});

describe('listing', () => {
  it('keeps downloaded tracks when the list is refreshed and drops playlists that disappeared', async () => {
    const { provider, orchestrator, state } = setup();
    await orchestrator.connect('fake');
    provider.pages.set('p1', [page(['a'], false)]);
    await orchestrator.ensureLoaded('fake', 'p1');
    provider.playlists = [playlist('p1', { name: 'Renamed' })];
    await orchestrator.refreshListing('fake');
    expect(state().playlists).toHaveLength(1);
    expect(state().playlists[0]).toMatchObject({ status: 'complete', loaded: 1 });
    expect(state().playlists[0].playlist.name).toBe('Renamed');
  });

  it('shares one listing between concurrent callers', async () => {
    const { provider, orchestrator } = setup();
    await orchestrator.connect('fake');
    const listImpl = vi.fn(async () => provider.playlists);
    provider.listImpl = listImpl;
    await Promise.all([orchestrator.refreshListing('fake'), orchestrator.refreshListing('fake')]);
    expect(listImpl).toHaveBeenCalledTimes(1);
  });
});

describe('multiple providers and snapshots', () => {
  it('keeps providers apart and finds the owner of a playlist', async () => {
    const first = new FakeProvider('one');
    const second = new FakeProvider('two');
    second.playlists = [playlist('x1')];
    const orchestrator = new LibraryOrchestrator({ sleep: () => Promise.resolve() });
    orchestrator.register(first);
    orchestrator.register(second);
    expect(() => orchestrator.register(first)).toThrow('já registrado');
    await orchestrator.connect('one');
    expect(orchestrator.getSnapshot().providers.map((provider) => [provider.id, provider.auth])).toEqual([['one', 'connected'], ['two', 'signed-out']]);
    expect(orchestrator.providerOf('p1')).toBe('one');
    expect(orchestrator.providerOf('x1')).toBeUndefined();
    await orchestrator.disconnect('one');
    expect(first.disconnected).toBe(true);
    expect(second.disconnected).toBe(false);
  });

  it('publishes a new immutable snapshot per change and supports unsubscribe', async () => {
    const { orchestrator } = setup();
    const before = orchestrator.getSnapshot();
    const listener = vi.fn();
    const stop = orchestrator.subscribe(listener);
    await orchestrator.connect('fake');
    const after = orchestrator.getSnapshot();
    expect(after).not.toBe(before);
    expect(after.version).toBeGreaterThan(before.version);
    expect(before.providers[0].auth).toBe('signed-out');
    const calls = listener.mock.calls.length;
    stop();
    await orchestrator.disconnect('fake');
    expect(listener.mock.calls.length).toBe(calls);
  });
});

describe('background preparation', () => {
  function prefetchSetup(options: { enabled?: boolean; maxConcurrent?: number; count?: number } = {}) {
    const provider = new FakeProvider() as FakeProvider & { prefetchByDefault?: boolean };
    provider.prefetchByDefault = options.enabled ?? true;
    provider.playlists = Array.from({ length: options.count ?? 3 }, (_, index) => playlist(`p${index + 1}`));
    for (const item of provider.playlists) provider.pages.set(item.id, [page([`${item.id}-a`, `${item.id}-b`], false)]);
    const sleeps: number[] = [];
    const orchestrator = new LibraryOrchestrator({
      maxConcurrent: options.maxConcurrent,
      retries: 0,
      prefetchDelayMs: 7,
      prefetchPageDelayMs: 3,
      prefetchMaxFailures: 2,
      sleep: (ms) => { sleeps.push(ms); return Promise.resolve(); },
    });
    orchestrator.register(provider);
    const state = () => orchestrator.getSnapshot().providers[0];
    return { provider, orchestrator, sleeps, state };
  }

  it('prepares every playlist after the sync, one at a time and in order, and reports the pass', async () => {
    const { provider, orchestrator, state, sleeps } = prefetchSetup();
    await orchestrator.connect('fake');
    expect(state().prefetch).toMatchObject({ enabled: true, state: 'running', total: 3 });
    await orchestrator.whenPrefetchIdle('fake');
    expect(provider.firstCalls).toEqual(['p1', 'p2', 'p3']);
    expect(state().prefetch).toMatchObject({ state: 'done', done: 3, total: 3 });
    expect(state().playlists.map((item) => item.status)).toEqual(['complete', 'complete', 'complete']);
    expect(sleeps.filter((ms) => ms === 7)).toHaveLength(2);
  });

  it('does nothing when the provider does not ask for it, until it is switched on', async () => {
    const { provider, orchestrator, state } = prefetchSetup({ enabled: false });
    await orchestrator.connect('fake');
    expect(state().prefetch).toMatchObject({ enabled: false, state: 'idle', total: 0 });
    expect(provider.firstCalls).toEqual([]);
    orchestrator.setPrefetch('fake', true);
    await orchestrator.whenPrefetchIdle('fake');
    expect(provider.firstCalls).toEqual(['p1', 'p2', 'p3']);
  });

  it('skips playlists that are already complete (cache) and starts after a restore', async () => {
    const { provider, orchestrator, state } = prefetchSetup();
    provider.cached = [{ ...playlist('p1', { tracks: [track('x')], terminal: true }), generation: 1 }];
    await orchestrator.restore('fake');
    await orchestrator.whenPrefetchIdle('fake');
    expect(provider.firstCalls).toEqual(['p2', 'p3']);
    expect(state().prefetch).toMatchObject({ state: 'done', total: 2 });
  });

  it('is done at once when everything is already prepared', async () => {
    const { provider, orchestrator, state } = prefetchSetup({ count: 1 });
    provider.cached = [{ ...playlist('p1', { tracks: [track('x')], terminal: true }), generation: 1 }];
    await orchestrator.restore('fake');
    expect(state().prefetch).toMatchObject({ state: 'done', total: 0 });
    expect(provider.firstCalls).toEqual([]);
  });

  it('lets what the user asks for jump ahead of the background queue and shares the load', async () => {
    const { provider, orchestrator } = prefetchSetup({ count: 4 });
    const gate = deferred<void>();
    provider.firstGate = gate.promise;
    await orchestrator.connect('fake');
    await tick();
    expect(provider.firstCalls).toEqual(['p1']);
    const wanted = orchestrator.ensureLoaded('fake', 'p3', { priority: 'high' });
    await tick();
    expect(provider.firstCalls).toEqual(['p1', 'p3']);
    gate.resolve();
    await wanted;
    await orchestrator.whenPrefetchIdle('fake');
    expect(provider.firstCalls).toEqual(['p1', 'p3', 'p2', 'p4']);
  });

  it('pages a background load gently but never a load the user is waiting for', async () => {
    const provider = new FakeProvider() as FakeProvider & { prefetchByDefault?: boolean };
    provider.prefetchByDefault = true;
    provider.playlists = [playlist('p1'), playlist('p2')];
    provider.pages.set('p1', [page(['a'], true, 'c1'), page(['b'], true, 'c2'), page(['c'], false)]);
    provider.pages.set('p2', [page(['d'], true, 'c1'), page(['e'], false)]);
    const sleeps: number[] = [];
    const orchestrator = new LibraryOrchestrator({ retries: 0, prefetchDelayMs: 7, prefetchPageDelayMs: 3, sleep: (ms) => { sleeps.push(ms); return Promise.resolve(); } });
    orchestrator.register(provider);
    await orchestrator.connect('fake');
    await orchestrator.whenPrefetchIdle('fake');
    expect(sleeps.filter((ms) => ms === 3)).toHaveLength(3);
    sleeps.length = 0;
    provider.pages.set('p2', [page(['d'], true, 'c1'), page(['e'], false)]);
    await orchestrator.ensureLoaded('fake', 'p2', { force: true, priority: 'high' });
    expect(sleeps.filter((ms) => ms === 3)).toHaveLength(0);
  });

  it('keeps going after one failure but stops after repeated ones, leaving the failures visible', async () => {
    const { provider, orchestrator, state } = prefetchSetup({ count: 5 });
    provider.pages.delete('p1');
    provider.pages.delete('p2');
    await orchestrator.connect('fake');
    await orchestrator.whenPrefetchIdle('fake');
    expect(provider.firstCalls).toEqual(['p1', 'p2']);
    expect(state().prefetch).toMatchObject({ state: 'stopped', reason: expect.stringContaining('Falhas seguidas') });
    expect(state().playlists.slice(0, 2).map((item) => item.status)).toEqual(['error', 'error']);

    const second = prefetchSetup({ count: 4 });
    second.provider.pages.delete('p1');
    await second.orchestrator.connect('fake');
    await second.orchestrator.whenPrefetchIdle('fake');
    expect(second.provider.firstCalls).toEqual(['p1', 'p2', 'p3', 'p4']);
    expect(second.state().prefetch).toMatchObject({ state: 'done' });
    expect(second.state().playlists.map((item) => item.status)).toEqual(['error', 'complete', 'complete', 'complete']);
  });

  it('stops when the service rejects the credentials', async () => {
    const { provider, orchestrator, state } = prefetchSetup({ count: 3 });
    provider.failFirst.p1 = [{ auth: true }];
    await orchestrator.connect('fake');
    await orchestrator.whenPrefetchIdle('fake');
    expect(provider.firstCalls).toEqual(['p1']);
    expect(state()).toMatchObject({ auth: 'error' });
    expect(state().prefetch.state).toBe('stopped');
  });

  it('switching it off drops the queued background loads and stops the pass', async () => {
    const { provider, orchestrator, state } = prefetchSetup({ count: 4, maxConcurrent: 1 });
    const gate = deferred<void>();
    provider.firstGate = gate.promise;
    await orchestrator.connect('fake');
    await tick();
    expect(provider.firstCalls).toEqual(['p1']);
    orchestrator.setPrefetch('fake', false);
    gate.resolve();
    await orchestrator.whenPrefetchIdle('fake');
    expect(provider.firstCalls).toEqual(['p1']);
    expect(state().prefetch).toMatchObject({ enabled: false, state: 'idle' });
    expect(state().playlists.map((item) => item.status)).toEqual(['complete', 'idle', 'idle', 'idle']);
  });

  it('stops with the sign-out and does not touch the data afterwards', async () => {
    const { provider, orchestrator, state } = prefetchSetup({ count: 3 });
    const gate = deferred<void>();
    provider.firstGate = gate.promise;
    await orchestrator.connect('fake');
    await tick();
    await orchestrator.disconnect('fake');
    gate.resolve();
    await orchestrator.whenPrefetchIdle('fake');
    expect(provider.firstCalls).toEqual(['p1']);
    expect(state()).toMatchObject({ auth: 'signed-out', playlists: [], prefetch: { state: 'idle', done: 0 } });
    expect(provider.saved).toEqual([]);
  });

  it('a refresh of the list starts a pass for playlists that are still missing', async () => {
    const { provider, orchestrator, state } = prefetchSetup({ count: 1 });
    await orchestrator.connect('fake');
    await orchestrator.whenPrefetchIdle('fake');
    provider.playlists = [playlist('p1'), playlist('p9')];
    provider.pages.set('p9', [page(['z'], false)]);
    await orchestrator.refreshListing('fake');
    await orchestrator.whenPrefetchIdle('fake');
    expect(provider.firstCalls).toEqual(['p1', 'p9']);
    expect(state().prefetch).toMatchObject({ state: 'done', total: 1 });
  });
});
