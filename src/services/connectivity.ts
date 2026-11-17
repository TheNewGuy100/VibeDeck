/**
 * The interface's view of the network (D-020). The native side decides; this mirrors its verdict and
 * hands it the page's own hints (the browser saw the network go or come back), which only ask for a
 * probe: the page's idea of "online" is not trusted on its own.
 */
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { onBeforeUnmount, onMounted, ref } from 'vue';

export type NetState = 'online' | 'service-down' | 'offline';

export const netState = ref<NetState>('online');

const STATES: readonly NetState[] = ['online', 'service-down', 'offline'];

export function parseNetState(value: unknown): NetState | null {
  return typeof value === 'string' && (STATES as readonly string[]).includes(value) ? (value as NetState) : null;
}

/** What to tell the user, or `null` when everything works. */
export function connectivityLabel(state: NetState): { short: string; long: string } | null {
  if (state === 'offline') return { short: 'Sem rede', long: 'Sem conexão com a internet. O app continua com o que está baixado e retoma quando a rede voltar.' };
  if (state === 'service-down') return { short: 'YouTube indisponível', long: 'A internet funciona, mas o YouTube Music não está respondendo. O app tenta de novo sozinho.' };
  return null;
}

/** Asks the native monitor to settle the doubt now (a probe) and mirrors its answer. */
export async function recheckConnectivity(): Promise<void> {
  try {
    const next = parseNetState(await invoke('check_connectivity'));
    if (next) netState.value = next;
  } catch {
    // Not running inside the app: nothing to settle.
  }
}

/** Follows the native verdict while the component that calls it is mounted. */
export function useConnectivity(): void {
  let unlisten: UnlistenFn | undefined;
  let stopped = false;
  const hint = () => { void recheckConnectivity(); };
  onMounted(async () => {
    try {
      const current = parseNetState(await invoke('get_connectivity'));
      if (current) netState.value = current;
    } catch {
      // No native side (plain browser): stay "online" and show nothing.
    }
    try {
      const off = await listen<{ state?: unknown }>('connectivity', (event) => {
        const next = parseNetState(event.payload?.state);
        if (next) netState.value = next;
      });
      if (stopped) off(); else unlisten = off;
    } catch {
      // No event bridge outside the app.
    }
    window.addEventListener('online', hint);
    window.addEventListener('offline', hint);
  });
  onBeforeUnmount(() => {
    stopped = true;
    unlisten?.();
    window.removeEventListener('online', hint);
    window.removeEventListener('offline', hint);
  });
}
