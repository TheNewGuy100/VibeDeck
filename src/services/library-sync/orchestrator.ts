import type { LibraryItem, Playlist } from '../../models/library';
import { loadAllPages, type PaginationPage, type PaginationStopReason } from '../playlist-loader';
import {
  LoginFailedError,
  type AuthState,
  type ListingState,
  type LibraryProvider,
  type LibrarySyncSnapshot,
  type LoadPriority,
  type LoadStatus,
  type OrchestratorOptions,
  type PlaylistSnapshot,
  type PrefetchSnapshot,
  type ProviderSnapshot,
  type SyncLogLevel,
} from './types';

interface PlaylistRuntime {
  playlist: Playlist;
  status: LoadStatus;
  pages: number;
  expected: number | null;
  error: string | null;
  stopReason: PaginationStopReason | null;
  continuation: string | null;
  terminal: boolean;
}

interface Job {
  key: string;
  priority: number;
  sequence: number;
  run: (signal: AbortSignal) => Promise<PlaylistSnapshot>;
  resolve: (value: PlaylistSnapshot) => void;
  reject: (error: unknown) => void;
}

interface ProviderRuntime {
  provider: LibraryProvider;
  /** Bumped on disconnect: work that started before it must not touch the state. */
  epoch: number;
  abort: AbortController;
  auth: AuthState;
  error: string | null;
  listing: ListingState;
  noAccess?: boolean;
  playlists: Map<string, PlaylistRuntime>;
  generation: number;
  queue: Job[];
  running: number;
  inflight: Map<string, { promise: Promise<PlaylistSnapshot>; job: Job }>;
  listingPromise?: Promise<void>;
  connecting?: Promise<void>;
  restoring?: Promise<RestoreResult>;
  prefetchEnabled: boolean;
  prefetch: Omit<PrefetchSnapshot, 'enabled'>;
  prefetchRun?: Promise<void>;
}

export interface RestoreResult {
  connected: boolean;
  error?: string;
}

export interface EnsureLoadedOptions {
  priority?: LoadPriority;
  /** Load again even when the playlist is already complete. */
  force?: boolean;
}

const EMPTY_LISTING_RETRY_MS = 1500;
const DEFAULTS = { maxConcurrent: 2, retries: 2, retryDelayMs: 600, prefetchDelayMs: 400, prefetchPageDelayMs: 250, prefetchMaxFailures: 3 };
const IDLE_PREFETCH: Omit<PrefetchSnapshot, 'enabled'> = { state: 'idle', done: 0, total: 0, reason: null };

export function abortError(): Error {
  const error = new Error('Operação cancelada.');
  error.name = 'AbortError';
  return error;
}

export function isAbortError(error: unknown): boolean {
  return error instanceof Error && error.name === 'AbortError';
}

function messageOf(error: unknown, fallback: string): string {
  if (error instanceof Error && error.message) return error.message;
  if (typeof error === 'string' && error) return error;
  return fallback;
}

/**
 * Loads and keeps the playlists of any number of music services: session state, the playlist
 * list, tracks on demand (paged, deduplicated, prioritised, cancellable, retried) and a durable
 * cache. It knows nothing about a particular service or about Vue: services plug in through
 * `LibraryProvider`, consumers read `getSnapshot()` and `subscribe`.
 */
export class LibraryOrchestrator {
  private readonly runtimes = new Map<string, ProviderRuntime>();
  private readonly listeners = new Set<() => void>();
  private readonly options: Required<Omit<OrchestratorOptions, 'log'>> & Pick<OrchestratorOptions, 'log'>;
  private snapshot: LibrarySyncSnapshot = { version: 0, providers: [] };
  private sequence = 0;

  constructor(options: OrchestratorOptions = {}) {
    this.options = {
      maxConcurrent: Math.max(1, options.maxConcurrent ?? DEFAULTS.maxConcurrent),
      retries: Math.max(0, options.retries ?? DEFAULTS.retries),
      retryDelayMs: options.retryDelayMs ?? DEFAULTS.retryDelayMs,
      prefetchDelayMs: options.prefetchDelayMs ?? DEFAULTS.prefetchDelayMs,
      prefetchPageDelayMs: options.prefetchPageDelayMs ?? DEFAULTS.prefetchPageDelayMs,
      prefetchMaxFailures: Math.max(1, options.prefetchMaxFailures ?? DEFAULTS.prefetchMaxFailures),
      sleep: options.sleep ?? ((ms) => new Promise((resolve) => setTimeout(resolve, ms))),
      log: options.log,
    };
  }

  register(provider: LibraryProvider): void {
    if (this.runtimes.has(provider.id)) throw new Error(`Provedor já registrado: ${provider.id}`);
    this.runtimes.set(provider.id, {
      provider,
      epoch: 0,
      abort: new AbortController(),
      auth: 'signed-out',
      error: null,
      listing: 'idle',
      playlists: new Map(),
      generation: 0,
      queue: [],
      running: 0,
      inflight: new Map(),
      prefetchEnabled: provider.prefetchByDefault === true,
      prefetch: { ...IDLE_PREFETCH },
    });
    this.emit();
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  getSnapshot(): LibrarySyncSnapshot {
    return this.snapshot;
  }

  providerOf(playlistId: string): string | undefined {
    for (const [id, runtime] of this.runtimes) if (runtime.playlists.has(playlistId)) return id;
    return undefined;
  }

  // ---- session ---------------------------------------------------------------------------

  /** Checks a stored session; when there is one, shows the cached playlists, then refreshes the list. */
  restore(providerId: string): Promise<RestoreResult> {
    const runtime = this.runtime(providerId);
    if (runtime.restoring) return runtime.restoring;
    const promise = this.doRestore(runtime).finally(() => { runtime.restoring = undefined; });
    runtime.restoring = promise;
    return promise;
  }

  /** Interactive login, then the playlist list. Rejects with the reason the user should read. */
  connect(providerId: string, options: { force?: boolean } = {}): Promise<void> {
    const runtime = this.runtime(providerId);
    if (runtime.connecting) return runtime.connecting;
    const promise = this.doConnect(runtime, options.force ?? false).finally(() => { runtime.connecting = undefined; });
    runtime.connecting = promise;
    return promise;
  }

  /** Signs out: stops every pending load, drops the data and asks the provider to forget the account. */
  async disconnect(providerId: string): Promise<void> {
    const runtime = this.runtime(providerId);
    this.cancelAll(runtime);
    runtime.playlists.clear();
    runtime.auth = 'signed-out';
    runtime.error = null;
    runtime.listing = 'idle';
    runtime.generation = 0;
    runtime.prefetch = { ...IDLE_PREFETCH };
    this.emit();
    await runtime.provider.disconnect();
    this.log('info', `${runtime.provider.id} sync: disconnected, state cleared`);
  }

  /** Refreshes the playlist list (shared by every caller while one is in flight). */
  async refreshListing(providerId: string): Promise<void> {
    const runtime = this.runtime(providerId);
    await this.listPlaylists(runtime, true);
    this.startPrefetch(runtime);
  }

  // ---- background preparation ------------------------------------------------------------

  /**
   * Turns the background preparation on or off. Off: queued background loads are dropped (a load
   * already running finishes) and nothing new starts. On: a pass starts if the account is connected.
   */
  setPrefetch(providerId: string, enabled: boolean): void {
    const runtime = this.runtime(providerId);
    if (runtime.prefetchEnabled === enabled) return;
    runtime.prefetchEnabled = enabled;
    if (!enabled) {
      this.dropBackgroundJobs(runtime);
      runtime.prefetch = { ...IDLE_PREFETCH };
    }
    this.log('info', `${runtime.provider.id} sync: background preparation ${enabled ? 'enabled' : 'disabled'}`);
    this.emit();
    if (enabled) this.startPrefetch(runtime);
  }

  /** Resolves when the background pass (if any) has ended. */
  whenPrefetchIdle(providerId: string): Promise<void> {
    return this.runtime(providerId).prefetchRun ?? Promise.resolve();
  }

  // ---- tracks ----------------------------------------------------------------------------

  /**
   * Resolves once every track of the playlist is loaded (or the load stopped), reusing a load that
   * is already queued or running. `high` priority jumps the queue (the user is waiting for it).
   */
  ensureLoaded(providerId: string, playlistId: string, options: EnsureLoadedOptions = {}): Promise<PlaylistSnapshot> {
    const runtime = this.runtime(providerId);
    const state = runtime.playlists.get(playlistId);
    if (!state) return Promise.reject(new Error(`Playlist desconhecida: ${playlistId}`));
    if (state.status === 'complete' && !options.force) return Promise.resolve(this.playlistSnapshot(runtime, playlistId, state));

    const existing = runtime.inflight.get(playlistId);
    const priority = options.priority === 'high' ? 1 : options.priority === 'background' ? -1 : 0;
    if (existing) {
      if (priority > existing.job.priority) existing.job.priority = priority;
      return existing.promise;
    }

    const epoch = runtime.epoch;
    let job!: Job;
    const promise = new Promise<PlaylistSnapshot>((resolve, reject) => {
      job = {
        key: playlistId,
        priority,
        sequence: this.sequence += 1,
        run: (signal) => this.loadPlaylist(runtime, playlistId, epoch, signal, options.force === true),
        resolve,
        reject,
      };
    });
    const tracked = promise.finally(() => {
      if (runtime.inflight.get(playlistId)?.promise === tracked) runtime.inflight.delete(playlistId);
    });
    runtime.inflight.set(playlistId, { promise: tracked, job });
    state.status = 'queued';
    state.error = null;
    runtime.queue.push(job);
    this.emit();
    this.pump(runtime);
    return tracked;
  }

  /** Same as `ensureLoaded` with high priority, for the "try again" button. */
  retry(providerId: string, playlistId: string): Promise<PlaylistSnapshot> {
    return this.ensureLoaded(providerId, playlistId, { priority: 'high', force: true });
  }

  // ---- internals: session ----------------------------------------------------------------

  private async doRestore(runtime: ProviderRuntime): Promise<RestoreResult> {
    const epoch = runtime.epoch;
    try {
      const restored = await runtime.provider.restoreSession();
      if (epoch !== runtime.epoch) return { connected: false };
      if (!restored) {
        runtime.auth = 'signed-out';
        this.emit();
        return { connected: false };
      }
      runtime.auth = 'connected';
      runtime.error = null;
      await this.hydrate(runtime, epoch);
      await this.listPlaylists(runtime, false).catch(() => undefined);
      this.startPrefetch(runtime);
      return { connected: true };
    } catch (error) {
      if (epoch === runtime.epoch) {
        runtime.auth = 'signed-out';
        runtime.error = messageOf(error, 'A sessão não pôde ser restaurada.');
        this.emit();
      }
      this.log('error', `${runtime.provider.id} sync: restore failed: ${messageOf(error, 'unknown')}`);
      return { connected: false, error: runtime.error ?? undefined };
    }
  }

  private async doConnect(runtime: ProviderRuntime, force: boolean): Promise<void> {
    const epoch = runtime.epoch;
    const signal = runtime.abort.signal;
    runtime.auth = 'connecting';
    runtime.error = null;
    this.emit();

    const attempt = async (forced: boolean) => {
      await runtime.provider.connect({ force: forced, signal });
      if (epoch !== runtime.epoch) throw abortError();
      runtime.auth = 'connected';
      this.emit();
      await this.hydrate(runtime, epoch);
      await this.listPlaylists(runtime, true);
      this.startPrefetch(runtime);
    };

    try {
      try {
        await attempt(force);
      } catch (error) {
        // Signed in, without access: it stays connected (so it can be disconnected), with the reason shown.
        if (epoch === runtime.epoch && runtime.provider.refusalMessage?.(error)) {
          this.log('info', `${runtime.provider.id} sync: connected without access`);
          return;
        }
        // A stored session that the service no longer accepts: sign in again, once.
        if (force || isAbortError(error) || error instanceof LoginFailedError) throw error;
        this.log('warn', `${runtime.provider.id} sync: stored session not usable, retry with a fresh login`);
        await attempt(true);
      }
    } catch (error) {
      if (epoch === runtime.epoch) {
        if (isAbortError(error)) {
          runtime.auth = 'signed-out';
        } else {
          runtime.auth = 'error';
          runtime.error = messageOf(error, 'Não foi possível conectar.');
        }
        this.emit();
      }
      this.log(isAbortError(error) ? 'info' : 'error', `${runtime.provider.id} sync: connect ${isAbortError(error) ? 'cancelled' : 'failed'}`);
      throw error;
    }
    this.log('info', `${runtime.provider.id} sync: connected, playlists=${runtime.playlists.size}`);
  }

  private async hydrate(runtime: ProviderRuntime, epoch: number): Promise<void> {
    const cache = runtime.provider.cache;
    if (!cache) return;
    try {
      const cached = await cache.load();
      if (epoch !== runtime.epoch) return;
      for (const entry of cached) {
        runtime.generation = Math.max(runtime.generation, entry.generation);
        if (!runtime.playlists.has(entry.id)) runtime.playlists.set(entry.id, this.runtimeFrom(entry, entry));
      }
      this.log('debug', `${runtime.provider.id} sync: cache hydrated, playlists=${cached.length}`);
      this.emit();
    } catch (error) {
      this.log('warn', `${runtime.provider.id} sync: cache load failed: ${messageOf(error, 'unknown')}`);
    }
  }

  private listPlaylists(runtime: ProviderRuntime, throwOnError: boolean): Promise<void> {
    if (runtime.listingPromise) return throwOnError ? runtime.listingPromise : runtime.listingPromise.catch(() => undefined);
    const epoch = runtime.epoch;
    runtime.listing = 'loading';
    runtime.noAccess = false;
    this.emit();
    const promise = (async () => {
      try {
        let listed = await this.withRetry(runtime, () => runtime.provider.listPlaylists(runtime.abort.signal));
        if (epoch !== runtime.epoch) throw abortError();
        if (!listed.length) {
          // Right after a reload an empty answer is more often a hiccup than an empty account: ask once more.
          this.log('warn', `${runtime.provider.id} sync: playlists listing came back empty, asking again`);
          await this.options.sleep(EMPTY_LISTING_RETRY_MS);
          if (epoch !== runtime.epoch) throw abortError();
          listed = await this.withRetry(runtime, () => runtime.provider.listPlaylists(runtime.abort.signal));
          if (epoch !== runtime.epoch) throw abortError();
        }
        if (!listed.length && runtime.playlists.size > 0) {
          // Never replace what the cache (or an earlier listing) holds with an answer that is still empty.
          runtime.listing = 'ready';
          this.log('warn', `${runtime.provider.id} sync: listing still empty, keeping ${runtime.playlists.size} known playlists`);
          return;
        }
        const next = new Map<string, PlaylistRuntime>();
        for (const playlist of listed) {
          const known = runtime.playlists.get(playlist.id);
          // Keep what was already downloaded (cache or earlier loads); the listing refreshes the header.
          next.set(playlist.id, known ? { ...known, playlist: { ...playlist, tracks: known.playlist.tracks } } : this.runtimeFrom(playlist, undefined));
        }
        runtime.playlists = next;
        runtime.listing = 'ready';
        this.log('info', `${runtime.provider.id} sync: playlists listed, count=${next.size}`);
      } catch (error) {
        if (epoch === runtime.epoch) {
          runtime.listing = 'error';
          runtime.noAccess = Boolean(runtime.provider.refusalMessage?.(error));
          if (!isAbortError(error)) runtime.error = runtime.provider.refusalMessage?.(error) ?? messageOf(error, 'Não foi possível listar as playlists.');
          this.handleAuthError(runtime, error);
        }
        throw error;
      } finally {
        if (epoch === runtime.epoch) this.emit();
      }
    })();
    const tracked = promise.finally(() => { if (runtime.listingPromise === tracked) runtime.listingPromise = undefined; });
    runtime.listingPromise = tracked;
    return throwOnError ? tracked : tracked.catch(() => undefined);
  }

  // ---- internals: tracks -----------------------------------------------------------------

  private runtimeFrom(playlist: Playlist, cached: Playlist | undefined): PlaylistRuntime {
    const source = cached ?? playlist;
    const tracks = source.tracks ?? [];
    const terminal = source.terminal === true;
    return {
      playlist: { ...playlist, tracks },
      status: terminal ? 'complete' : tracks.length ? 'partial' : 'idle',
      pages: 0,
      expected: null,
      error: null,
      stopReason: null,
      continuation: source.continuation ?? null,
      terminal,
    };
  }

  private pump(runtime: ProviderRuntime): void {
    while (runtime.running < this.options.maxConcurrent && runtime.queue.length) {
      runtime.queue.sort((a, b) => b.priority - a.priority || a.sequence - b.sequence);
      const job = runtime.queue.shift()!;
      runtime.running += 1;
      job.run(runtime.abort.signal).then(job.resolve, job.reject).finally(() => {
        runtime.running -= 1;
        this.pump(runtime);
      });
    }
  }

  /** Removes the background jobs that have not started, putting their playlists back to rest. */
  private dropBackgroundJobs(runtime: ProviderRuntime): void {
    const dropped = runtime.queue.filter((job) => job.priority < 0);
    runtime.queue = runtime.queue.filter((job) => job.priority >= 0);
    for (const job of dropped) {
      const state = runtime.playlists.get(job.key);
      if (state && state.status === 'queued') state.status = state.terminal ? 'complete' : state.playlist.tracks.length ? 'partial' : 'idle';
      job.reject(abortError());
    }
  }

  private prefetchActive(runtime: ProviderRuntime, epoch: number): boolean {
    return epoch === runtime.epoch && runtime.prefetchEnabled && runtime.auth === 'connected';
  }

  /**
   * One sequential pass over the playlists that are not complete yet, at background priority: one
   * at a time, with pauses, so it neither floods the service nor delays what the user asks for.
   * It stops when disabled, on sign-out, when the session is rejected, or after repeated failures.
   */
  private startPrefetch(runtime: ProviderRuntime): void {
    if (!runtime.prefetchEnabled || runtime.prefetchRun || runtime.auth !== 'connected') return;
    const epoch = runtime.epoch;
    const provider = runtime.provider;
    const ids = [...runtime.playlists].filter(([, state]) => state.status !== 'complete').map(([id]) => id);
    runtime.prefetch = { state: ids.length ? 'running' : 'done', done: 0, total: ids.length, reason: null };
    this.emit();
    if (!ids.length) return;
    this.log('info', `${provider.id} sync: background preparation started, playlists=${ids.length}`);

    const run = (async () => {
      let failures = 0;
      for (let index = 0; index < ids.length; index += 1) {
        if (!this.prefetchActive(runtime, epoch)) return;
        const id = ids[index];
        if (runtime.playlists.get(id)?.status !== 'complete') {
          try {
            await this.ensureLoaded(provider.id, id, { priority: 'background' });
            failures = 0;
          } catch (error) {
            if (!this.prefetchActive(runtime, epoch)) return;
            failures += 1;
            const stop = !isAbortError(error) && failures >= this.options.prefetchMaxFailures
              ? 'Falhas seguidas ao carregar as playlists.'
              : null;
            if (stop) {
              runtime.prefetch = { ...runtime.prefetch, state: 'stopped', reason: stop };
              this.log('warn', `${provider.id} sync: background preparation stopped after ${failures} failures`);
              this.emit();
              return;
            }
          }
        }
        runtime.prefetch = { ...runtime.prefetch, done: index + 1 };
        this.emit();
        if (index < ids.length - 1) await this.options.sleep(this.options.prefetchDelayMs);
      }
      if (this.prefetchActive(runtime, epoch)) {
        runtime.prefetch = { ...runtime.prefetch, state: 'done' };
        this.log('info', `${provider.id} sync: background preparation finished`);
        this.emit();
      }
    })().finally(() => {
      if (runtime.prefetchRun === tracked) runtime.prefetchRun = undefined;
      if (epoch === runtime.epoch && runtime.prefetch.state === 'running') {
        // The pass ended without finishing (session lost, switched off): leave an honest state.
        runtime.prefetch = !runtime.prefetchEnabled
          ? { ...IDLE_PREFETCH }
          : { ...runtime.prefetch, state: 'stopped', reason: runtime.auth === 'error' ? 'A sessão expirou.' : runtime.prefetch.reason };
        this.emit();
      }
    });
    const tracked: Promise<void> = run;
    runtime.prefetchRun = tracked;
  }

  private cancelAll(runtime: ProviderRuntime): void {
    runtime.epoch += 1;
    runtime.abort.abort();
    runtime.abort = new AbortController();
    const queued = runtime.queue.splice(0);
    for (const job of queued) job.reject(abortError());
    runtime.inflight.clear();
    runtime.listingPromise = undefined;
    runtime.connecting = undefined;
    runtime.restoring = undefined;
  }

  private async loadPlaylist(runtime: ProviderRuntime, playlistId: string, epoch: number, signal: AbortSignal, force: boolean): Promise<PlaylistSnapshot> {
    const alive = () => epoch === runtime.epoch;
    const provider = runtime.provider;
    const state = runtime.playlists.get(playlistId);
    if (!state || !alive()) throw abortError();
    const generation = (runtime.generation += 1);
    state.status = 'loading';
    state.error = null;
    state.pages = 0;
    state.stopReason = null;
    if (force) {
      state.terminal = false;
      state.continuation = null;
    }
    this.log('debug', `${provider.id} sync: load started, playlist=${playlistId}, generation=${generation}`);
    this.emit();

    const save = async (tracks: LibraryItem[], continuation: string | null, hasMore: boolean, replace = false) => {
      try {
        await provider.cache?.savePage({ playlist: state.playlist, tracks, continuation, hasMore, generation, replace });
      } catch (error) {
        this.log('warn', `${provider.id} sync: cache save failed: ${messageOf(error, 'unknown')}`);
      }
    };

    try {
      let first: PaginationPage<LibraryItem>;
      if (state.playlist.tracks.length === 0 || force) {
        first = await this.withRetry(runtime, () => provider.loadFirstPage(state.playlist, signal));
        if (!alive()) throw abortError();
        const expected = Number.isFinite(first.expectedCount) ? Number(first.expectedCount) : null;
        state.expected = expected;
        state.continuation = first.continuation ?? null;
        state.terminal = first.hasMore === false && expected !== null ? first.items.length >= expected : first.hasMore === false;
        state.playlist = { ...state.playlist, tracks: [...first.items] };
        state.pages = 1;
        // A fresh listing starts here: what was stored for the playlist is replaced, so removals show.
        await save(first.items, state.continuation, first.hasMore, true);
        this.emit();
      } else {
        first = { items: state.playlist.tracks, hasMore: !state.terminal, continuation: state.continuation };
      }

      let stopReason: PaginationStopReason = 'provider-terminal';
      await loadAllPages(first, async () => {
        // A background load asks for pages gently; one the user is waiting for does not.
        if (runtime.inflight.get(playlistId)?.job.priority === -1) await this.options.sleep(this.options.prefetchPageDelayMs);
        if (!alive()) throw abortError();
        return this.withRetry(runtime, () => provider.loadNextPage(state.playlist, state.continuation, signal));
      // By playlist entry: the same video twice in a playlist is two rows.
      }, (track) => track.entryId ?? track.id, {
        onPage: async (fresh, page) => {
          if (!alive()) throw abortError();
          state.playlist = { ...state.playlist, tracks: [...state.playlist.tracks, ...fresh] };
          state.continuation = page.continuation ?? null;
          state.terminal = page.hasMore === false;
          state.pages += 1;
          if (Number.isFinite(page.expectedCount)) state.expected = Number(page.expectedCount);
          await save(fresh, state.continuation, page.hasMore);
          this.emit();
        },
        onStop: (stop) => { stopReason = stop.reason; },
      });
      if (!alive()) throw abortError();

      state.stopReason = stopReason;
      if (stopReason === 'provider-terminal') {
        state.terminal = true;
        state.continuation = null;
        state.status = 'complete';
        if (state.pages === 0) await provider.cache?.markTerminal?.(state.playlist, generation).catch(() => undefined);
      } else {
        state.terminal = false;
        state.status = 'partial';
        this.log('warn', `${provider.id} sync: load incomplete, playlist=${playlistId}, loaded=${state.playlist.tracks.length}, reason=${stopReason}`);
      }
      this.log('info', `${provider.id} sync: load finished, playlist=${playlistId}, status=${state.status}, tracks=${state.playlist.tracks.length}, pages=${state.pages}`);
      this.emit();
      return this.playlistSnapshot(runtime, playlistId, state);
    } catch (error) {
      if (!alive() || isAbortError(error)) throw isAbortError(error) ? error : abortError();
      state.status = 'error';
      state.error = messageOf(error, 'Não foi possível carregar as faixas.');
      this.log('error', `${provider.id} sync: load failed, playlist=${playlistId}, loaded=${state.playlist.tracks.length}`);
      this.handleAuthError(runtime, error);
      this.emit();
      throw error;
    }
  }

  private handleAuthError(runtime: ProviderRuntime, error: unknown): void {
    if (!runtime.provider.isAuthError?.(error) || runtime.auth === 'error') return;
    runtime.auth = 'error';
    runtime.error = 'A sessão expirou. Conecte a conta de novo.';
    this.log('warn', `${runtime.provider.id} sync: session rejected by the service`);
  }

  private async withRetry<T>(runtime: ProviderRuntime, operation: () => Promise<T>): Promise<T> {
    const epoch = runtime.epoch;
    for (let attempt = 0; ; attempt += 1) {
      try {
        return await operation();
      } catch (error) {
        const retryable = runtime.provider.isRetryable?.(error) ?? (error as { retryable?: boolean } | null)?.retryable === true;
        if (isAbortError(error) || epoch !== runtime.epoch || !retryable || attempt >= this.options.retries) throw error;
        const delay = this.options.retryDelayMs * 2 ** attempt;
        this.log('warn', `${runtime.provider.id} sync: retry ${attempt + 1} in ${delay}ms`);
        await this.options.sleep(delay);
        if (epoch !== runtime.epoch) throw abortError();
      }
    }
  }

  // ---- internals: state ------------------------------------------------------------------

  private runtime(providerId: string): ProviderRuntime {
    const runtime = this.runtimes.get(providerId);
    if (!runtime) throw new Error(`Provedor desconhecido: ${providerId}`);
    return runtime;
  }

  private playlistSnapshot(runtime: ProviderRuntime, id: string, state: PlaylistRuntime): PlaylistSnapshot {
    return {
      id,
      providerId: runtime.provider.id,
      playlist: { ...state.playlist, continuation: state.continuation, terminal: state.terminal },
      status: state.status,
      loaded: state.playlist.tracks.length,
      pages: state.pages,
      expected: state.expected,
      error: state.error,
      stopReason: state.stopReason,
    };
  }

  private emit(): void {
    const providers: ProviderSnapshot[] = [];
    for (const runtime of this.runtimes.values()) {
      providers.push({
        id: runtime.provider.id,
        label: runtime.provider.label,
        auth: runtime.auth,
        error: runtime.error,
        listing: runtime.listing,
        noAccess: runtime.noAccess === true,
        prefetch: { enabled: runtime.prefetchEnabled, ...runtime.prefetch },
        playlists: [...runtime.playlists].map(([id, state]) => this.playlistSnapshot(runtime, id, state)),
      });
    }
    this.snapshot = { version: this.snapshot.version + 1, providers };
    for (const listener of [...this.listeners]) listener();
  }

  private log(level: SyncLogLevel, message: string): void {
    this.options.log?.(level, message);
  }
}
