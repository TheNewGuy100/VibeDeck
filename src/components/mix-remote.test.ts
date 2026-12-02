import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { nextTick } from 'vue';

const invoke = vi.fn();
vi.mock('../services/native', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import MixRemote from './MixRemote.vue';
import { remoteHosts, remoteLink, remoteRefusal, remoteState } from '../services/mix-remote';

const sheet = () => document.body.querySelector('.mix-remote-sheet');

async function opened() {
  document.body.innerHTML = '<div class="tv-player-screen"><span class="mix-slot"></span></div>';
  const wrapper = mount(MixRemote, { attachTo: document.body });
  await nextTick();
  (document.body.querySelector('.mix-remote-trigger') as HTMLButtonElement).click();
  await nextTick();
  return wrapper;
}

beforeEach(() => {
  invoke.mockReset();
  invoke.mockResolvedValue([]);
  remoteLink.value = 'off';
  remoteState.value = null;
  remoteRefusal.value = null;
  remoteHosts.value = [];
});

describe('the Mix Room sheet on the phone', () => {
  it('puts its button in the slot of the player and opens a sheet that offers to join', async () => {
    const wrapper = await opened();
    expect(document.body.querySelector('.mix-slot .mix-remote-trigger')).not.toBeNull();
    expect(sheet()).not.toBeNull();
    expect(sheet()!.querySelector('.mix-remote-join')).not.toBeNull();
    expect(sheet()!.querySelector('.mix-remote-queue')).toBeNull();
    wrapper.unmount();
  });

  it('lists the rooms that were paired, with connect', async () => {
    remoteHosts.value = [{ key: 'k', name: 'Mix Room ab' }];
    invoke.mockResolvedValue(remoteHosts.value);
    const wrapper = await opened();
    expect(sheet()!.textContent).toContain('Mix Room ab');
    (sheet()!.querySelector('.mix-remote-hosts .mix-remote-primary') as HTMLButtonElement).click();
    await nextTick();
    expect(invoke).toHaveBeenCalledWith('mix_connect', { key: 'k' });
    wrapper.unmount();
  });

  it('joining needs a code, sends it with the name of the device, and says it waits for the owner', async () => {
    const wrapper = await opened();
    const join = sheet()!.querySelector('.mix-remote-actions .mix-remote-primary') as HTMLButtonElement;
    expect(join.disabled).toBe(true);
    const field = sheet()!.querySelectorAll('.mix-remote-field input')[1] as HTMLInputElement;
    field.value = 'vibedeck-link:1;192.168.0.5;4000;abc';
    field.dispatchEvent(new Event('input'));
    await nextTick();
    expect(join.disabled).toBe(false);
    let release: (value: unknown) => void = () => undefined;
    invoke.mockImplementation((command: string) => (command === 'mix_pair' ? new Promise((resolve) => { release = resolve; }) : Promise.resolve([])));
    join.click();
    await nextTick();
    expect(sheet()!.textContent).toContain('Aguardando');
    expect(invoke).toHaveBeenCalledWith('mix_pair', expect.objectContaining({ code: 'vibedeck-link:1;192.168.0.5;4000;abc' }));
    release({ key: 'k', name: 'Mix Room ab' });
    wrapper.unmount();
  });

  it('connected, it shows what plays and sends commands for the item that was seen', async () => {
    remoteLink.value = 'connected';
    remoteState.value = {
      revision: 1, track: { id: 't2', title: 'Two', artist: 'Band', duration_seconds: 100 }, is_playing: true, position_seconds: 0,
      volume_level: 40, muted: false, queue_index: 1, queue_len: 3,
      queue: [{ id: 't1', title: 'One', artist: 'Band' }, { id: 't2', title: 'Two', artist: 'Band' }, { id: 't3', title: 'Three', artist: 'Band' }],
      queue_start: 0, room_devices: 1,
    };
    invoke.mockResolvedValue(1);
    const wrapper = await opened();
    expect(sheet()!.querySelector('.mix-remote-now')!.textContent).toContain('Two');
    expect(sheet()!.querySelectorAll('.mix-remote-queue li')).toHaveLength(3);
    expect(sheet()!.querySelector('.mix-remote-queue li.playing')!.textContent).toContain('Two');
    // The playing row has no remove or move.
    expect(sheet()!.querySelectorAll('.mix-remote-queue li')[1]!.querySelector('.mix-remote-row-actions')).toBeNull();
    (sheet()!.querySelector('.mix-remote-play') as HTMLButtonElement).click();
    (sheet()!.querySelectorAll('.mix-remote-queue li')[2]!.querySelector('.mix-remote-row') as HTMLButtonElement).click();
    (sheet()!.querySelectorAll('.mix-remote-queue li')[0]!.querySelectorAll('.mix-remote-row-actions button')[2] as HTMLButtonElement).click();
    await nextTick();
    expect(invoke).toHaveBeenCalledWith('mix_send', { command: { name: 'pause' } });
    expect(invoke).toHaveBeenCalledWith('mix_send', { command: { name: 'play_item', position: 2, track_id: 't3' } });
    expect(invoke).toHaveBeenCalledWith('mix_send', { command: { name: 'remove_item', position: 0, track_id: 't1' } });
    wrapper.unmount();
  });

  it('says what the host refused', async () => {
    remoteLink.value = 'connected';
    remoteRefusal.value = 'stale_track';
    remoteState.value = {
      revision: 1, track: null, is_playing: false, position_seconds: 0, volume_level: 40, muted: false, queue_index: -1, queue_len: 0, queue: [], queue_start: 0, room_devices: 1,
    };
    const wrapper = await opened();
    expect(sheet()!.querySelector('.mix-remote-problem')!.textContent).toContain('A fila mudou');
    wrapper.unmount();
  });
});
