import type { LibraryItem, Playlist } from '../../models/library';
import type { PlaylistCatalogSnapshot, SavePlaylistPageRequest } from '../../interfaces/library';
import { normalizeBridgeError } from '../../interfaces/bridge';
import type { PaginationPage } from '../playlist-loader';
import { YouTubeLoginError } from '../youtube-login';
import { LoginFailedError, type LibraryProvider, type PageSaveRequest, type ProviderCache } from './types';

/** The slice of GoogleSyncService the adapter uses, so the adapter can be tested without Tauri. */
export interface YouTubeMusicApi {
  restoreYouTubeSession(): Promise<boolean>;
  connectYouTubeMusic(forceLogin?: boolean, signal?: AbortSignal): Promise<void>;
  disconnectYouTubeMusic(): Promise<void>;
  loadYouTubePlaylists(): Promise<Playlist[]>;
  loadYouTubePlaylistTracks(playlistId: string): Promise<PaginationPage<LibraryItem>>;
  loadYouTubePlaylistMoreTracks(playlistId: string): Promise<PaginationPage<LibraryItem>>;
  loadPlaylistCatalog(): Promise<PlaylistCatalogSnapshot>;
  saveYouTubePlaylistPage(request: SavePlaylistPageRequest): Promise<PlaylistCatalogSnapshot>;
}

const AUTH_PATTERN = /youtube_session|unauthori[sz]ed|\b40[13]\b|sess[aã]o (expirou|inv[aá]lida)|login required|not signed in/i;
const RETRY_PATTERN = /timeout|timed out|tempo limite|network|rede|temporar|unavailable|\b50[234]\b|\b429\b/i;

export function isYouTubeAuthError(error: unknown): boolean {
  const normalized = normalizeBridgeError(error, 'youtube_sync');
  return AUTH_PATTERN.test(`${normalized.code} ${normalized.message}`);
}

export function isYouTubeRetryable(error: unknown): boolean {
  if (isYouTubeAuthError(error)) return false;
  const normalized = normalizeBridgeError(error, 'youtube_sync');
  return normalized.retryable || RETRY_PATTERN.test(`${normalized.code} ${normalized.message}`);
}

/** The backend's code for an account without a subscription (`youtube_plan.rs`). */
export function youTubeRefusalMessage(error: unknown): string | null {
  const normalized = normalizeBridgeError(error, 'youtube_sync');
  return `${normalized.code} ${normalized.message}`.includes('youtube_subscription_required')
    ? 'Conta sem assinatura: o YouTube Music fica desligado no VibeDeck.'
    : null;
}

/** YouTube Music as a `LibraryProvider`: the Rust side keeps the continuation cursor per playlist. */
export function createYouTubeProvider(api: YouTubeMusicApi): LibraryProvider {
  const cache: ProviderCache = {
    async load() {
      const snapshot = await api.loadPlaylistCatalog();
      return snapshot.playlists.map(({ id, name, source, mode, tracks, allowLocal, continuation, terminal, generation }) => ({
        id, name, source: source as Playlist['source'], mode: mode as Playlist['mode'], tracks, allowLocal, continuation, terminal, generation,
      }));
    },
    async savePage(request: PageSaveRequest) {
      const { playlist } = request;
      await api.saveYouTubePlaylistPage({
        playlistId: playlist.id,
        name: playlist.name,
        source: playlist.source,
        mode: playlist.mode,
        allowLocal: Boolean(playlist.allowLocal),
        generation: Math.max(1, request.generation),
        tracks: request.tracks,
        continuation: request.continuation,
        hasMore: request.hasMore,
        replace: request.replace === true,
      });
    },
    async markTerminal(playlist, generation) {
      await api.saveYouTubePlaylistPage({
        playlistId: playlist.id,
        name: playlist.name,
        source: playlist.source,
        mode: playlist.mode,
        allowLocal: Boolean(playlist.allowLocal),
        generation: Math.max(1, generation),
        tracks: [],
        hasMore: false,
      });
    },
  };

  return {
    id: 'youtube',
    label: 'YouTube Music',
    restoreSession: () => api.restoreYouTubeSession(),
    async connect({ force, signal }) {
      try {
        await api.connectYouTubeMusic(force, signal);
      } catch (error) {
        if (error instanceof YouTubeLoginError) throw new LoginFailedError(error.message, error.code);
        throw error;
      }
    },
    disconnect: () => api.disconnectYouTubeMusic(),
    listPlaylists: () => api.loadYouTubePlaylists(),
    loadFirstPage: (playlist) => api.loadYouTubePlaylistTracks(playlist.id),
    loadNextPage: (playlist) => api.loadYouTubePlaylistMoreTracks(playlist.id),
    prefetchByDefault: true,
    refusalMessage: youTubeRefusalMessage,
    isAuthError: isYouTubeAuthError,
    isRetryable: isYouTubeRetryable,
    cache,
  };
}
