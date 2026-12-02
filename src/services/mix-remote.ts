/**
 * The Mix Room seen from the device that controls another (the phone): the hosts it paired with, the link to the
 * one it is connected to, and what that host is playing. The work is in Rust (`mix_*` commands, event `mix-remote`).
 */
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { ref } from 'vue';
import { invoke } from './native';

export interface RemoteHost { key: string; name: string }
export interface RemoteItem { id: string; title: string; artist: string }
export interface RemoteState {
  revision: number;
  track: { id: string; title: string; artist: string; duration_seconds: number } | null;
  is_playing: boolean;
  position_seconds: number;
  volume_level: number;
  muted: boolean;
  queue_index: number;
  queue_len: number;
  queue: RemoteItem[];
  queue_start: number;
  room_devices: number;
}
export type RemoteLink = 'off' | 'connecting' | 'connected' | 'reconnecting';
export type RemoteRefusal = 'unknown_command' | 'invalid' | 'not_allowed' | 'stale_track' | 'is_current' | 'nothing_playing' | 'busy';

/** A command as the host reads it (src-tauri/src/device_link/protocol.rs). */
export type RemoteCommand =
  | { name: 'play' }
  | { name: 'pause' }
  | { name: 'next'; track_id: string }
  | { name: 'previous'; track_id: string }
  | { name: 'set_volume'; level: number; muted: boolean }
  | { name: 'play_item'; position: number; track_id: string }
  | { name: 'remove_item'; position: number; track_id: string }
  | { name: 'move_item'; position: number; track_id: string; to: number };

export const remoteHosts = ref<RemoteHost[]>([]);
export const remoteLink = ref<RemoteLink>('off');
export const remoteState = ref<RemoteState | null>(null);
/** The host's last refusal, for the screen to say once. */
export const remoteRefusal = ref<RemoteRefusal | null>(null);

type Payload =
  | { kind: 'link'; status: 'connecting' | 'connected' | 'reconnecting' | 'stopped' }
  | { kind: 'state'; state: RemoteState }
  | { kind: 'response'; id: number; accepted: boolean; refusal: RemoteRefusal | null };

/** What an event of the host does to what the screen shows. Pure, so it can be tested. */
export function applyRemoteEvent(payload: Payload) {
  if (payload.kind === 'link') {
    remoteLink.value = payload.status === 'stopped' ? 'off' : payload.status;
    // A link that is not up shows nothing from before: the state would be a picture of the past.
    if (payload.status !== 'connected') remoteState.value = null;
  } else if (payload.kind === 'state') {
    remoteState.value = payload.state;
  } else if (!payload.accepted) {
    remoteRefusal.value = payload.refusal;
  }
}

export function listenRemote(): Promise<UnlistenFn> {
  return listen<Payload>('mix-remote', (event) => applyRemoteEvent(event.payload));
}

export async function refreshHosts(): Promise<void> {
  remoteHosts.value = await invoke<RemoteHost[]>('mix_hosts');
}

/** Pairs with the code of a host; the host's owner has a minute to say yes. */
export async function pairWithCode(code: string, deviceName: string): Promise<RemoteHost> {
  const host = await invoke<RemoteHost>('mix_pair', { code, name: deviceName });
  await refreshHosts();
  return host;
}

export async function connectTo(key: string): Promise<void> {
  remoteRefusal.value = null;
  remoteLink.value = 'connecting';
  await invoke('mix_connect', { key });
}

export async function leave(): Promise<void> {
  await invoke('mix_disconnect');
  remoteLink.value = 'off';
  remoteState.value = null;
}

export async function forgetHost(key: string): Promise<void> {
  await invoke('mix_forget', { key });
  await refreshHosts();
}

export async function sendCommand(command: RemoteCommand): Promise<void> {
  remoteRefusal.value = null;
  await invoke<number>('mix_send', { command });
}

/** The commands the screen sends, built from what it was last shown. Each names the item it was meant for. */
export const commands = {
  playPause: (state: RemoteState): RemoteCommand => ({ name: state.is_playing ? 'pause' : 'play' }),
  next: (state: RemoteState): RemoteCommand | null => (state.track ? { name: 'next', track_id: state.track.id } : null),
  previous: (state: RemoteState): RemoteCommand | null => (state.track ? { name: 'previous', track_id: state.track.id } : null),
  volume: (level: number): RemoteCommand => ({ name: 'set_volume', level: Math.min(100, Math.max(0, Math.round(level))), muted: false }),
  playItem: (state: RemoteState, offset: number): RemoteCommand | null => {
    const item = state.queue[offset];
    return item ? { name: 'play_item', position: state.queue_start + offset, track_id: item.id } : null;
  },
  removeItem: (state: RemoteState, offset: number): RemoteCommand | null => {
    const item = state.queue[offset];
    return item ? { name: 'remove_item', position: state.queue_start + offset, track_id: item.id } : null;
  },
  /** One place up (`-1`) or down (`1`) in the queue. */
  moveItem: (state: RemoteState, offset: number, direction: -1 | 1): RemoteCommand | null => {
    const item = state.queue[offset];
    const to = state.queue_start + offset + direction;
    return item && to >= 0 && to < state.queue_len ? { name: 'move_item', position: state.queue_start + offset, track_id: item.id, to } : null;
  },
};

/** Whether the row at `offset` of the window is the item that is playing. */
export function isPlayingRow(state: RemoteState, offset: number): boolean {
  return state.queue_start + offset === state.queue_index;
}

/** A name for this device when its owner has not chosen one. The model is only in some WebViews' user agent. */
export function defaultDeviceName(userAgent: string): string {
  const model = /Android [\d.]+; ([^;)]+)/.exec(userAgent)?.[1]?.replace(/\s*Build\/.*/, '').trim();
  return model && model !== 'K' && model.length <= 40 ? model : /Android/.test(userAgent) ? 'Android' : 'VibeDeck';
}
