import type { AuthState, LibrarySyncSnapshot, PlaylistSnapshot, PrefetchSnapshot, ProviderSnapshot } from './types';

export type SyncTone = 'off' | 'ok' | 'busy' | 'warn' | 'error';

export interface SyncIssue {
  providerId: string;
  playlistId: string;
  name: string;
  status: PlaylistSnapshot['status'];
  text: string;
  percent: number | null;
}

export interface ProviderLine {
  id: string;
  label: string;
  auth: AuthState;
  text: string;
  connected: boolean;
  prefetch: PrefetchSnapshot;
  /** Playlists whose tracks are all loaded, of all the account has: ready to play. */
  ready: number;
  total: number;
}

export interface SyncSummary {
  tone: SyncTone;
  label: string;
  /** The account is signed in and the service is not available to it. */
  noAccess: boolean;
  /** Playlists loading or waiting, plus a listing in progress. */
  busy: number;
  issues: SyncIssue[];
  providers: ProviderLine[];
}

const ISSUE_ORDER: Record<string, number> = { error: 0, loading: 1, queued: 2, partial: 3 };

/** "120 de 629 faixas", "120 faixas", "Na fila", the error, or null when there is nothing to say. */
export function playlistProgressText(entry: Pick<PlaylistSnapshot, 'status' | 'loaded' | 'expected' | 'error' | 'stopReason'>): string | null {
  switch (entry.status) {
    case 'queued': return 'Na fila para carregar';
    case 'loading':
      if (entry.expected && entry.expected >= entry.loaded) return `Carregando ${entry.loaded} de ${entry.expected} faixas`;
      return entry.loaded ? `Carregando… ${entry.loaded} faixas` : 'Carregando…';
    case 'partial': return `${entry.loaded} faixas; o fim não foi confirmado`;
    case 'error': return entry.error ?? 'Não foi possível carregar as faixas';
    default: return null;
  }
}

/** 0..100 while the total is known, otherwise null (an indeterminate bar). */
export function playlistProgressPercent(entry: Pick<PlaylistSnapshot, 'status' | 'loaded' | 'expected'>): number | null {
  if (entry.status !== 'loading' || !entry.expected || entry.expected <= 0) return null;
  return Math.max(0, Math.min(100, Math.round((entry.loaded / entry.expected) * 100)));
}

function providerText(provider: ProviderSnapshot): string {
  switch (provider.auth) {
    case 'signed-out': return 'Desconectado';
    case 'connecting': return 'Conectando… conclua o login na janela aberta';
    case 'error': return provider.error ?? 'Erro de conexão';
    default:
      if (provider.listing === 'loading') return 'Atualizando a lista de playlists…';
      if (provider.listing === 'error') return provider.error ?? 'Não foi possível atualizar a lista';
      return `Conectado · ${provider.playlists.length} ${provider.playlists.length === 1 ? 'playlist' : 'playlists'}`;
  }
}

export function summarizeSync(snapshot: LibrarySyncSnapshot): SyncSummary {
  const issues: SyncIssue[] = [];
  let busy = 0;
  let hasError = false;
  let hasPartial = false;
  let noAccess = false;
  let connecting = false;
  for (const provider of snapshot.providers) {
    if (provider.auth === 'connecting') connecting = true;
    const refused = provider.noAccess === true && provider.auth === 'connected';
    if (refused) noAccess = true;
    if (provider.auth === 'error' || (provider.listing === 'error' && !refused)) hasError = true;
    if (provider.listing === 'loading') busy += 1;
    for (const entry of provider.playlists) {
      if (entry.status === 'loading' || entry.status === 'queued') busy += 1;
      if (entry.status === 'error') hasError = true;
      if (entry.status === 'partial' && entry.loaded > 0) hasPartial = true;
      if (entry.status in ISSUE_ORDER && !(entry.status === 'partial' && entry.loaded === 0)) {
        issues.push({ providerId: provider.id, playlistId: entry.id, name: entry.playlist.name, status: entry.status, text: playlistProgressText(entry) ?? '', percent: playlistProgressPercent(entry) });
      }
    }
  }
  issues.sort((a, b) => ISSUE_ORDER[a.status] - ISSUE_ORDER[b.status] || a.name.localeCompare(b.name));
  const providers: ProviderLine[] = snapshot.providers.map((provider) => ({
    id: provider.id,
    label: provider.label,
    auth: provider.auth,
    text: providerText(provider),
    connected: provider.auth === 'connected',
    prefetch: provider.prefetch,
    ready: provider.playlists.filter((entry) => entry.status === 'complete').length,
    total: provider.playlists.length,
  }));
  const preparing = snapshot.providers.filter((provider) => provider.prefetch.state === 'running');
  const preparedDone = preparing.reduce((total, provider) => total + provider.prefetch.done, 0);
  const preparedTotal = preparing.reduce((total, provider) => total + provider.prefetch.total, 0);
  const stopped = snapshot.providers.some((provider) => provider.prefetch.state === 'stopped');
  const allSignedOut = snapshot.providers.length > 0 && snapshot.providers.every((provider) => provider.auth === 'signed-out');

  let tone: SyncTone = 'ok';
  let label = 'Sincronizado';
  if (hasError) { tone = 'error'; label = 'Erro de sincronização'; }
  else if (noAccess) { tone = 'warn'; label = 'YouTube Music sem acesso'; }
  else if (connecting) { tone = 'busy'; label = 'Conectando…'; }
  else if (preparing.length) { tone = 'busy'; label = `Preparando playlists ${Math.min(preparedDone + 1, preparedTotal)} de ${preparedTotal}`; }
  else if (busy > 0) { tone = 'busy'; label = busy === 1 ? 'Sincronizando…' : `Sincronizando ${busy}…`; }
  else if (stopped) { tone = 'warn'; label = 'Preparo interrompido'; }
  else if (hasPartial) { tone = 'warn'; label = 'Playlist incompleta'; }
  else if (allSignedOut || snapshot.providers.length === 0) { tone = 'off'; label = 'Sem conta conectada'; }
  return { tone, label, noAccess, busy, issues, providers };
}

export type AccountState = 'signedOut' | 'ok' | 'busy' | 'noAccess' | 'problem';

/** What the account button shows. */
export function accountState(summary: Pick<SyncSummary, 'tone' | 'noAccess'>): AccountState {
  if (summary.tone === 'off') return 'signedOut';
  if (summary.tone === 'busy') return 'busy';
  if (summary.noAccess && summary.tone === 'warn') return 'noAccess';
  return summary.tone === 'ok' ? 'ok' : 'problem';
}
