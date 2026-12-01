import { t, tn } from '../../i18n/current';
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
    case 'queued': return t('sync.queued');
    case 'loading':
      if (entry.expected && entry.expected >= entry.loaded) return t('sync.loadingOf', { loaded: entry.loaded, expected: entry.expected });
      return entry.loaded ? t('sync.loadingSome', { loaded: entry.loaded }) : t('sync.loading');
    case 'partial': return t('sync.unconfirmed', { loaded: entry.loaded });
    case 'error': return entry.error ?? t('sync.trackLoadError');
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
    case 'signed-out': return t('sync.signedOut');
    case 'connecting': return t('sync.connectingHint');
    case 'error': return provider.error ?? t('sync.connectionError');
    default:
      if (provider.listing === 'loading') return t('sync.listing');
      if (provider.listing === 'error') return provider.error ?? t('sync.listError');
      return tn('sync.connected', provider.playlists.length);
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
  let label = t('sync.synced');
  if (hasError) { tone = 'error'; label = t('sync.error'); }
  else if (noAccess) { tone = 'warn'; label = t('sync.noAccess'); }
  else if (connecting) { tone = 'busy'; label = t('sync.connecting'); }
  else if (preparing.length) { tone = 'busy'; label = t('sync.preparing', { current: Math.min(preparedDone + 1, preparedTotal), total: preparedTotal }); }
  else if (busy > 0) { tone = 'busy'; label = tn('sync.busy', busy); }
  else if (stopped) { tone = 'warn'; label = t('sync.prefetchStopped'); }
  else if (hasPartial) { tone = 'warn'; label = t('sync.partial'); }
  else if (allSignedOut || snapshot.providers.length === 0) { tone = 'off'; label = t('sync.noAccount'); }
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
