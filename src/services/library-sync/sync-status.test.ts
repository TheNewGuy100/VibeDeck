import { describe, expect, it } from 'vitest';
import type { Playlist } from '../../models/library';
import { playlistProgressPercent, playlistProgressText, summarizeSync } from './sync-status';
import type { LibrarySyncSnapshot, LoadStatus, PlaylistSnapshot, ProviderSnapshot } from './types';

const entry = (id: string, status: LoadStatus, extra: Partial<PlaylistSnapshot> = {}): PlaylistSnapshot => ({
  id, providerId: 'yt', status, loaded: 0, pages: 0, expected: null, error: null, stopReason: null,
  playlist: { id, name: id, source: 'online', mode: 'online', tracks: [] } as Playlist, ...extra,
});
const provider = (patch: Partial<ProviderSnapshot> = {}): ProviderSnapshot => ({ id: 'yt', label: 'YouTube Music', auth: 'connected', error: null, listing: 'ready', prefetch: { enabled: false, state: 'idle', done: 0, total: 0, reason: null }, playlists: [], ...patch });
const snapshot = (...providers: ProviderSnapshot[]): LibrarySyncSnapshot => ({ version: 1, providers });

describe('playlist progress', () => {
  it('describes each state and the percentage only while the total is known', () => {
    expect(playlistProgressText(entry('a', 'idle'))).toBeNull();
    expect(playlistProgressText(entry('a', 'complete'))).toBeNull();
    expect(playlistProgressText(entry('a', 'queued'))).toContain('fila');
    expect(playlistProgressText(entry('a', 'loading', { loaded: 120, expected: 629 }))).toBe('Carregando 120 de 629 faixas');
    expect(playlistProgressText(entry('a', 'loading', { loaded: 120 }))).toBe('Carregando… 120 faixas');
    expect(playlistProgressText(entry('a', 'loading'))).toBe('Carregando…');
    expect(playlistProgressText(entry('a', 'partial', { loaded: 80 }))).toContain('80 faixas');
    expect(playlistProgressText(entry('a', 'error', { error: 'boom' }))).toBe('boom');
    expect(playlistProgressPercent(entry('a', 'loading', { loaded: 120, expected: 480 }))).toBe(25);
    expect(playlistProgressPercent(entry('a', 'loading', { loaded: 700, expected: 629 }))).toBe(100);
    expect(playlistProgressPercent(entry('a', 'loading', { loaded: 5 }))).toBeNull();
    expect(playlistProgressPercent(entry('a', 'complete', { loaded: 5, expected: 5 }))).toBeNull();
  });
});

describe('summarizeSync', () => {
  it('is off when nothing is connected and quiet when everything is loaded', () => {
    expect(summarizeSync(snapshot(provider({ auth: 'signed-out' })))).toMatchObject({ tone: 'off', label: 'Sem conta conectada', busy: 0 });
    expect(summarizeSync(snapshot())).toMatchObject({ tone: 'off' });
    const ok = summarizeSync(snapshot(provider({ playlists: [entry('a', 'complete'), entry('b', 'idle')] })));
    expect(ok).toMatchObject({ tone: 'ok', label: 'Sincronizado', issues: [] });
    expect(ok.providers[0]).toMatchObject({ text: 'Conectado · 2 playlists', connected: true });
  });

  it('is busy while connecting, listing or loading, and counts what is pending', () => {
    expect(summarizeSync(snapshot(provider({ auth: 'connecting' })))).toMatchObject({ tone: 'busy', label: 'Conectando…' });
    expect(summarizeSync(snapshot(provider({ listing: 'loading' })))).toMatchObject({ tone: 'busy', busy: 1 });
    const loading = summarizeSync(snapshot(provider({ playlists: [entry('a', 'loading'), entry('b', 'queued'), entry('c', 'complete')] })));
    expect(loading).toMatchObject({ tone: 'busy', busy: 2, label: 'Sincronizando 2…' });
    expect(loading.issues.map((issue) => issue.playlistId)).toEqual(['a', 'b']);
  });

  it('shows errors first and wins over activity, then incomplete playlists', () => {
    const mixed = summarizeSync(snapshot(provider({ playlists: [entry('a', 'loading'), entry('b', 'error', { error: 'x' }), entry('c', 'partial', { loaded: 3 })] })));
    expect(mixed.tone).toBe('error');
    expect(mixed.issues.map((issue) => [issue.playlistId, issue.status])).toEqual([['b', 'error'], ['a', 'loading'], ['c', 'partial']]);
    expect(summarizeSync(snapshot(provider({ auth: 'error', error: 'Sessão expirada' }))).tone).toBe('error');
    expect(summarizeSync(snapshot(provider({ playlists: [entry('c', 'partial', { loaded: 3 })] })))).toMatchObject({ tone: 'warn', label: 'Playlist incompleta' });
    expect(summarizeSync(snapshot(provider({ playlists: [entry('c', 'partial', { loaded: 0 })] }))).tone).toBe('ok');
  });

  it('reports the background preparation: progress, ready playlists and an interrupted pass', () => {
    const running = summarizeSync(snapshot(provider({
      prefetch: { enabled: true, state: 'running', done: 2, total: 5, reason: null },
      playlists: [entry('a', 'complete'), entry('b', 'complete'), entry('c', 'loading'), entry('d', 'idle'), entry('e', 'idle')],
    })));
    expect(running).toMatchObject({ tone: 'busy', label: 'Preparando playlists 3 de 5' });
    expect(running.providers[0]).toMatchObject({ ready: 2, total: 5 });
    const stopped = summarizeSync(snapshot(provider({ prefetch: { enabled: true, state: 'stopped', done: 1, total: 4, reason: 'Falhas seguidas ao carregar as playlists.' }, playlists: [entry('a', 'complete')] })));
    expect(stopped).toMatchObject({ tone: 'warn', label: 'Preparo interrompido' });
    const failing = summarizeSync(snapshot(provider({ prefetch: { enabled: true, state: 'stopped', done: 1, total: 4, reason: 'x' }, playlists: [entry('a', 'error', { error: 'boom' })] })));
    expect(failing.tone).toBe('error');
    expect(summarizeSync(snapshot(provider({ prefetch: { enabled: true, state: 'done', done: 3, total: 3, reason: null }, playlists: [entry('a', 'complete')] }))).label).toBe('Sincronizado');
  });

  it('explains each provider line', () => {
    const lines = summarizeSync(snapshot(provider({ auth: 'signed-out' }), provider({ id: 'b', auth: 'error', error: 'Falhou' }))).providers;
    expect(lines.map((line) => line.text)).toEqual(['Desconectado', 'Falhou']);
  });
});
