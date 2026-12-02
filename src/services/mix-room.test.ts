import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
vi.mock('./native', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import {
  answerRequest, closeRoom, failureKind, formatCountdown, newCode, openRoom, pairingRequest, revokeDevice,
  roomCode, roomDevices, roomStatus, secondsLeft,
} from './mix-room';

beforeEach(async () => {
  invoke.mockReset();
  roomStatus.value = null;
  roomCode.value = null;
  roomDevices.value = [];
  pairingRequest.value = null;
});

describe('the countdown of a code', () => {
  it('counts whole seconds up and never goes below zero', () => {
    expect(secondsLeft(10_000, 0)).toBe(10);
    expect(secondsLeft(10_000, 9_001)).toBe(1);
    expect(secondsLeft(10_000, 10_000)).toBe(0);
    expect(secondsLeft(10_000, 99_000)).toBe(0);
  });

  it('is written as minutes and seconds', () => {
    expect(formatCountdown(120)).toBe('2:00');
    expect(formatCountdown(65)).toBe('1:05');
    expect(formatCountdown(-3)).toBe('0:00');
  });
});

describe('what went wrong', () => {
  it('tells a missing network from anything else', () => {
    expect(failureKind('no local network')).toBe('network');
    expect(failureKind(new Error('No local network'))).toBe('network');
    expect(failureKind('the link is off')).toBe('other');
    expect(failureKind(undefined)).toBe('other');
  });
});

describe('the room', () => {
  it('opens by starting the host, asking for a code and reading the devices', async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === 'device_link_start') return { address: '192.168.0.5', port: 4000, key: 'k' };
      if (command === 'device_link_open_pairing') return 'vibedeck-link:1;192.168.0.5;4000;abc';
      if (command === 'device_link_devices') return [{ key: 'a', name: 'Moto VibeDeck' }];
      return undefined;
    });
    await openRoom();
    expect(roomStatus.value?.port).toBe(4000);
    expect(roomCode.value?.text).toContain('vibedeck-link:1');
    expect(roomCode.value && roomCode.value.expiresAt > Date.now()).toBe(true);
    expect(roomDevices.value).toEqual([{ key: 'a', name: 'Moto VibeDeck' }]);
  });

  it('closing forgets everything it showed, even a question that was waiting', async () => {
    roomStatus.value = { address: 'x', port: 1, key: 'k' };
    roomCode.value = { text: 't', expiresAt: 1 };
    roomDevices.value = [{ key: 'a', name: 'n' }];
    pairingRequest.value = { name: 'n', key: 'k' };
    await closeRoom();
    expect(invoke).toHaveBeenCalledWith('device_link_stop');
    expect([roomStatus.value, roomCode.value, pairingRequest.value]).toEqual([null, null, null]);
    expect(roomDevices.value).toEqual([]);
  });

  it('answers a question once, and a yes spends the code', async () => {
    roomStatus.value = { address: 'x', port: 1, key: 'k' };
    roomCode.value = { text: 't', expiresAt: 1 };
    pairingRequest.value = { name: 'n', key: 'k' };
    invoke.mockResolvedValue([]);
    await answerRequest(true);
    expect(invoke).toHaveBeenCalledWith('device_link_answer', { approve: true });
    expect(pairingRequest.value).toBeNull();
    expect(roomCode.value).toBeNull();
  });

  it('a no keeps the code, and revoking asks the host for the list again', async () => {
    roomStatus.value = { address: 'x', port: 1, key: 'k' };
    roomCode.value = { text: 't', expiresAt: 1 };
    invoke.mockResolvedValue([]);
    await answerRequest(false);
    expect(roomCode.value).not.toBeNull();
    await revokeDevice('abc');
    expect(invoke).toHaveBeenCalledWith('device_link_revoke', { key: 'abc' });
    expect(invoke).toHaveBeenLastCalledWith('device_link_devices');
  });

  it('a new code starts a new two minutes', async () => {
    invoke.mockResolvedValue('code');
    const before = Date.now();
    await newCode();
    expect(roomCode.value?.text).toBe('code');
    expect((roomCode.value?.expiresAt ?? 0) - before).toBeGreaterThanOrEqual(119_000);
  });
});
