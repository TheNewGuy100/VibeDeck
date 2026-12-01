import type { LibraryItem, Playlist } from '../../models/library';
import type { PaginationPage, PaginationStopReason } from '../playlist-loader';

/** Where a provider's session stands. `error` keeps the last failure in `ProviderSnapshot.error`. */
export type AuthState = 'signed-out' | 'connecting' | 'connected' | 'error';

/** The state of one playlist's tracks. `partial`: stopped before the provider confirmed the end. */
export type LoadStatus = 'idle' | 'queued' | 'loading' | 'complete' | 'partial' | 'error';

export type ListingState = 'idle' | 'loading' | 'ready' | 'error';

/** `background` is the sync's own preparation: it never delays something the user asked for. */
export type LoadPriority = 'background' | 'normal' | 'high';

export type PrefetchState = 'idle' | 'running' | 'done' | 'stopped';

export interface PrefetchSnapshot {
  /** The user (or the provider's default) allows preparing playlists in the background. */
  enabled: boolean;
  state: PrefetchState;
  /** Playlists handled in this pass, and how many it set out to handle. */
  done: number;
  total: number;
  /** Why a pass stopped early (repeated failures, expired session), for the interface. */
  reason: string | null;
}

/** A playlist as the cache stores it; `generation` lets the store reject older writes. */
export type CachedPlaylist = Playlist & { generation: number };

export interface PageSaveRequest {
  playlist: Playlist;
  tracks: LibraryItem[];
  continuation: string | null;
  hasMore: boolean;
  generation: number;
  /** This is the first page of a fresh listing, so what was stored before is replaced, not merged. */
  replace?: boolean;
}

/** Optional durable copy of what was already downloaded, so a restart does not start over. */
export interface ProviderCache {
  load(): Promise<CachedPlaylist[]>;
  savePage(request: PageSaveRequest): Promise<void>;
  /** The provider confirmed the end of the playlist without adding tracks. */
  markTerminal?(playlist: Playlist, generation: number): Promise<void>;
}

export interface ConnectOptions {
  /** Ask for a fresh interactive login even if a stored session exists. */
  force: boolean;
  signal: AbortSignal;
}

/**
 * Everything the orchestrator needs from a music service. Implement it once per service; the
 * orchestrator owns queueing, retries, cancellation, progress and the cache.
 *
 * Playlist ids must be unique across the registered providers.
 */
export interface LibraryProvider {
  readonly id: string;
  readonly label: string;
  /**
   * What to say when the account is signed in but the service is not available to it, or `null` for any other
   * error. Such a refusal is not a broken session: no new sign-in is asked for and nothing is tried again.
   */
  refusalMessage?(error: unknown): string | null;
  /** Local check of a stored session. No interactive login, no network. */
  restoreSession(): Promise<boolean>;
  /** Interactive login (or reuse of a stored session when `force` is false). */
  connect(options: ConnectOptions): Promise<void>;
  /** Forget the session and every cached trace of the account. */
  disconnect(): Promise<void>;
  /** Playlist headers; tracks may be empty and are loaded on demand. */
  listPlaylists(signal: AbortSignal): Promise<Playlist[]>;
  loadFirstPage(playlist: Playlist, signal: AbortSignal): Promise<PaginationPage<LibraryItem>>;
  loadNextPage(playlist: Playlist, continuation: string | null, signal: AbortSignal): Promise<PaginationPage<LibraryItem>>;
  /** The service rejected our credentials: the session is gone, not just a bad request. */
  isAuthError?(error: unknown): boolean;
  /** A failure worth retrying (network, timeout). Defaults to `error.retryable === true`. */
  isRetryable?(error: unknown): boolean;
  readonly cache?: ProviderCache;
  /** Prepare every playlist's tracks in the background after the sync (the user can switch it off). */
  readonly prefetchByDefault?: boolean;
}

/** A login that ended for a reason the user should read (closed window, time out...). */
export class LoginFailedError extends Error {
  readonly code: string;
  constructor(message: string, code = 'login_failed') {
    super(message);
    this.name = 'LoginFailedError';
    this.code = code;
  }
}

export interface PlaylistSnapshot {
  id: string;
  providerId: string;
  /** Tracks loaded so far; grows page by page. */
  playlist: Playlist;
  status: LoadStatus;
  loaded: number;
  pages: number;
  expected: number | null;
  error: string | null;
  stopReason: PaginationStopReason | null;
}

export interface ProviderSnapshot {
  id: string;
  label: string;
  auth: AuthState;
  error: string | null;
  listing: ListingState;
  /** Signed in, but the service is not available to this account (see `refusalMessage`). */
  noAccess?: boolean;
  prefetch: PrefetchSnapshot;
  playlists: PlaylistSnapshot[];
}

export interface LibrarySyncSnapshot {
  /** Increases on every change, so a consumer can tell snapshots apart cheaply. */
  version: number;
  providers: ProviderSnapshot[];
}

export type SyncLogLevel = 'debug' | 'info' | 'warn' | 'error';

export interface OrchestratorOptions {
  /** Simultaneous track loads per provider. */
  maxConcurrent?: number;
  /** Extra attempts after a retryable failure. */
  retries?: number;
  retryDelayMs?: number;
  sleep?: (ms: number) => Promise<void>;
  /** Pause between two playlists of the background pass. */
  prefetchDelayMs?: number;
  /** Pause between two pages while a playlist is prepared in the background. */
  prefetchPageDelayMs?: number;
  /** Consecutive failures that stop the background pass. */
  prefetchMaxFailures?: number;
  log?: (level: SyncLogLevel, message: string) => void;
}
