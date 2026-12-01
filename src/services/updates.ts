/**
 * What the interface knows about app updates. The backend's updater does all the work (checks,
 * downloads, installs, cleans up); this mirrors its status and passes on what the user asked for.
 */
import { computed, readonly, ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { MessageKey } from '../i18n';

export type UpdatePhase = 'idle' | 'checking' | 'available' | 'downloading' | 'ready' | 'installing';

export type UpdateStatus = {
  enabled: boolean;
  phase: UpdatePhase;
  current: string;
  version: string | null;
  notes: string;
  received: number;
  total: number;
  error: string | null;
  upToDate: boolean;
  autoDownload: boolean;
};

const ERRORS: Record<string, MessageKey> = {
  offline: 'updates.error.offline',
  'channel-unavailable': 'updates.error.channel',
  'no-space': 'updates.error.space',
  'bad-signature': 'updates.error.invalid',
  'wrong-size': 'updates.error.invalid',
  'bad-manifest': 'updates.error.invalid',
  interrupted: 'updates.error.interrupted',
  'install-permission': 'updates.error.permission',
  'install-cancelled': 'updates.error.cancelled',
};

export const errorKey = (code: string): MessageKey => ERRORS[code] ?? 'updates.error.install';

export function downloadPercent(status: Pick<UpdateStatus, 'received' | 'total'>): number {
  return status.total > 0 ? Math.min(100, Math.floor((status.received / status.total) * 100)) : 0;
}

/**
 * Which version the notice should interrupt for: one that is ready to install, or one waiting for
 * the user to allow its download. "Later" silences that version until the app is opened again.
 */
export function noticeVersion(status: UpdateStatus | null, dismissed: string | null): string | null {
  if (!status?.enabled || !status.version) return null;
  const asks = status.phase === 'ready' || status.phase === 'available' || status.phase === 'installing';
  const key = `${status.phase === 'available' ? 'available' : 'ready'}:${status.version}`;
  return asks && dismissed !== key ? key : null;
}

const status = ref<UpdateStatus | null>(null);
const dismissed = ref<string | null>(null);
let started = false;

export const updateStatus = readonly(status);
export const updateNotice = computed(() => noticeVersion(status.value as UpdateStatus | null, dismissed.value));

export async function startUpdates(): Promise<void> {
  if (started) return;
  started = true;
  try {
    // Listen first: an event that arrives while the status is being read is the newer one.
    await listen<UpdateStatus>('update-status', (event) => { status.value = event.payload; });
    const now = await invoke<UpdateStatus>('get_update_status');
    status.value ??= now;
    // Coming back to the app asks again; the backend decides whether it is time.
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') void ask('check_for_updates_if_due');
    });
  } catch {
    // No updater (the browser preview, or a backend without it): the interface stays out of the way.
  }
}

/** `true` when there was a notice to close (the Android back button asks). */
export function dismissUpdateNotice(): boolean {
  const key = updateNotice.value;
  if (!key || status.value?.phase === 'installing') return false;
  dismissed.value = key;
  return true;
}

const ask = (command: string, args?: Record<string, unknown>) => invoke(command, args).catch(() => undefined);
export const checkForUpdates = () => ask('check_for_updates');
export const downloadUpdate = () => ask('download_update');
export const installUpdate = () => ask('install_update');
export const setUpdateAutoDownload = (enabled: boolean) => ask('set_update_auto_download', { enabled });
