/**
 * The Mix Room: other devices on the local network controlling this one (docs/device-link.md). The host lives in
 * Rust; this keeps what the panel shows. Nothing listens until the owner opens the room, and the code that pairs
 * a device is good for two minutes.
 */
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { ref } from 'vue';
import { invoke } from './native';

export interface RoomStatus { address: string; port: number; key: string }
export interface RoomDevice { key: string; name: string }
export interface PairingRequest { name: string; key: string }

/** What the host allows (src-tauri/src/device_link/pairing.rs). */
export const CODE_SECONDS = 120;

export const roomStatus = ref<RoomStatus | null>(null);
export const roomDevices = ref<RoomDevice[]>([]);
export const roomCode = ref<{ text: string; expiresAt: number } | null>(null);
export const pairingRequest = ref<PairingRequest | null>(null);

/** Whole seconds left of a code, never below zero. */
export function secondsLeft(expiresAt: number, now: number): number {
  return Math.max(0, Math.ceil((expiresAt - now) / 1000));
}

export function formatCountdown(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}

/** Why a call failed, for the panel to say in words: the host sends English text for what a person cannot fix. */
export function failureKind(failure: unknown): 'network' | 'other' {
  const text = failure instanceof Error ? failure.message : typeof failure === 'string' ? failure : '';
  return /local network/i.test(text) ? 'network' : 'other';
}

export async function refreshDevices(): Promise<void> {
  if (!roomStatus.value) {
    roomDevices.value = [];
    return;
  }
  roomDevices.value = await invoke<RoomDevice[]>('device_link_devices');
}

export async function newCode(): Promise<void> {
  const text = await invoke<string>('device_link_open_pairing');
  roomCode.value = { text, expiresAt: Date.now() + CODE_SECONDS * 1000 };
}

export async function openRoom(): Promise<void> {
  roomStatus.value = await invoke<RoomStatus>('device_link_start');
  await newCode();
  await refreshDevices();
}

export async function closeRoom(): Promise<void> {
  await invoke('device_link_stop');
  roomStatus.value = null;
  roomCode.value = null;
  roomDevices.value = [];
  pairingRequest.value = null;
}

export async function answerRequest(approve: boolean): Promise<void> {
  pairingRequest.value = null;
  await invoke('device_link_answer', { approve });
  if (approve) roomCode.value = null;
  await refreshDevices();
}

export async function revokeDevice(key: string): Promise<void> {
  await invoke('device_link_revoke', { key });
  await refreshDevices();
}

/** The host asks, by an event, whether to pair with a device that knew the code. */
export function listenForRequests(onRequest: (request: PairingRequest) => void): Promise<UnlistenFn> {
  return listen<PairingRequest>('device-link-pairing-request', (event) => {
    pairingRequest.value = event.payload;
    onRequest(event.payload);
  });
}
