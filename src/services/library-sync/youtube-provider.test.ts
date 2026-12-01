import { LibraryOrchestrator } from './orchestrator';
import { summarizeSync } from './sync-status';
import { describe, expect, it, vi } from 'vitest';
import type { Playlist } from '../../models/library';
import { YouTubeLoginError } from '../youtube-login';
import { LoginFailedError } from './types';
import { createYouTubeProvider, isYouTubeAuthError, isYouTubeRetryable, youTubeRefusalMessage, type YouTubeMusicApi } from './youtube-provider';

function api(overrides: Partial<YouTubeMusicApi> = {}): YouTubeMusicApi {
  return {
    restoreYouTubeSession: vi.fn(async () => true),
    connectYouTubeMusic: vi.fn(async () => undefined),
    disconnectYouTubeMusic: vi.fn(async () => undefined),
    loadYouTubePlaylists: vi.fn(async () => []),
    loadYouTubePlaylistTracks: vi.fn(async () => ({ items: [], hasMore: false })),
    loadYouTubePlaylistMoreTracks: vi.fn(async () => ({ items: [], hasMore: false })),
    loadPlaylistCatalog: vi.fn(async () => ({ version: 1, playlists: [] })),
    saveYouTubePlaylistPage: vi.fn(async () => ({ version: 1, playlists: [] })),
    ...overrides,
  };
}
const playlist: Playlist = { id: 'VLPL1', name: 'Mix', source: 'online', mode: 'online', tracks: [], allowLocal: false };

describe('YouTube provider', () => {
  it('maps the playlist calls to the native service by playlist id', async () => {
    const service = api();
    const provider = createYouTubeProvider(service);
    const signal = new AbortController().signal;
    await provider.loadFirstPage(playlist, signal);
    await provider.loadNextPage(playlist, 'ignored-cursor', signal);
    await provider.listPlaylists(signal);
    expect(service.loadYouTubePlaylistTracks).toHaveBeenCalledWith('VLPL1');
    expect(service.loadYouTubePlaylistMoreTracks).toHaveBeenCalledWith('VLPL1');
    expect(service.loadYouTubePlaylists).toHaveBeenCalledTimes(1);
  });

  it('turns a finished login failure into a LoginFailedError that keeps the code and the message', async () => {
    const provider = createYouTubeProvider(api({ connectYouTubeMusic: vi.fn(async () => { throw new YouTubeLoginError('youtube_login_window_closed'); }) }));
    const error = await provider.connect({ force: false, signal: new AbortController().signal }).catch((value: unknown) => value);
    expect(error).toBeInstanceOf(LoginFailedError);
    expect(error).toMatchObject({ code: 'youtube_login_window_closed' });
    expect((error as Error).message).toContain('fechada');
  });

  it('passes the force flag and the signal to the login, and other errors through untouched', async () => {
    const service = api();
    const provider = createYouTubeProvider(service);
    const signal = new AbortController().signal;
    await provider.connect({ force: true, signal });
    expect(service.connectYouTubeMusic).toHaveBeenCalledWith(true, signal);
    const boom = new Error('network down');
    const failing = createYouTubeProvider(api({ connectYouTubeMusic: vi.fn(async () => { throw boom; }) }));
    await expect(failing.connect({ force: false, signal })).rejects.toBe(boom);
  });

  it('reads the durable catalog and writes pages with a generation of at least 1', async () => {
    const service = api({ loadPlaylistCatalog: vi.fn(async () => ({ version: 1, playlists: [{ ...playlist, generation: 7, continuation: 'c', terminal: false }] })) });
    const cache = createYouTubeProvider(service).cache!;
    const loaded = await cache.load();
    expect(loaded[0]).toMatchObject({ id: 'VLPL1', generation: 7, continuation: 'c', terminal: false });
    await cache.savePage({ playlist, tracks: [], continuation: 'next', hasMore: true, generation: 0 });
    expect(service.saveYouTubePlaylistPage).toHaveBeenCalledWith(expect.objectContaining({ playlistId: 'VLPL1', generation: 1, continuation: 'next', hasMore: true }));
    await cache.markTerminal!(playlist, 9);
    expect(service.saveYouTubePlaylistPage).toHaveBeenLastCalledWith(expect.objectContaining({ generation: 9, hasMore: false, tracks: [] }));
  });

  it('asks for the background preparation of its playlists by default', () => {
    expect(createYouTubeProvider(api()).prefetchByDefault).toBe(true);
  });

  it('classifies auth and retryable errors', () => {
    expect(isYouTubeAuthError('youtube_session_read_failed')).toBe(true);
    expect(isYouTubeAuthError(new Error('HTTP 401'))).toBe(true);
    expect(isYouTubeAuthError(new Error('boom'))).toBe(false);
    expect(isYouTubeRetryable(new Error('request timed out'))).toBe(true);
    expect(isYouTubeRetryable({ retryable: true, message: 'x' })).toBe(true);
    expect(isYouTubeRetryable(new Error('HTTP 401'))).toBe(false);
    expect(isYouTubeRetryable(new Error('boom'))).toBe(false);
  });
});

describe('an account without subscription', () => {
  it('is neither a broken session nor something to try again', () => {
    const refusal = 'youtube_subscription_required';
    expect(youTubeRefusalMessage(refusal)).toContain('sem assinatura');
    expect([isYouTubeAuthError(refusal), isYouTubeRetryable(refusal)]).toEqual([false, false]);
    expect(youTubeRefusalMessage('youtube_session_rejected')).toBeNull();
  });

  it('stays connected without asking for a new sign-in', async () => {
    const connect = vi.fn(async () => undefined);
    const list = vi.fn(async () => { throw 'youtube_subscription_required'; });
    const orchestrator = new LibraryOrchestrator();
    orchestrator.register(createYouTubeProvider(api({ connectYouTubeMusic: connect, loadYouTubePlaylists: list })));
    await orchestrator.connect('youtube');
    const provider = orchestrator.getSnapshot().providers.find((item) => item.id === 'youtube')!;
    expect([provider.auth, connect.mock.calls.length, list.mock.calls.length]).toEqual(['connected', 1, 1]);
    expect(provider.error).toContain('sem assinatura');
    expect(summarizeSync(orchestrator.getSnapshot())).toMatchObject({ tone: 'warn', label: 'YouTube Music sem acesso' });
  });
});
