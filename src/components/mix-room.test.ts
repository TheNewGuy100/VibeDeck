import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { nextTick } from 'vue';

const invoke = vi.fn();
vi.mock('../services/native', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import MixRoom from './MixRoom.vue';
import { pairingRequest, roomCode, roomDevices, roomStatus } from '../services/mix-room';

function room() {
  return mount(MixRoom, { props: { queueOpen: false }, attachTo: document.body });
}

beforeEach(() => {
  invoke.mockReset();
  roomStatus.value = null;
  roomCode.value = null;
  roomDevices.value = [];
  pairingRequest.value = null;
  document.body.innerHTML = '';
});

describe('the Mix Room panel', () => {
  it('is closed until asked, and a closed room offers to open', async () => {
    const wrapper = room();
    expect(wrapper.find('.mix-room-panel').exists()).toBe(false);
    await wrapper.find('.mix-room-trigger').trigger('click');
    expect(wrapper.find('.mix-room-panel').exists()).toBe(true);
    expect(wrapper.find('.mix-room-primary.wide').exists()).toBe(true);
    expect(wrapper.find('.mix-room-qr').exists()).toBe(false);
    wrapper.unmount();
  });

  it('an open room shows the QR code, its time and the devices', async () => {
    roomStatus.value = { address: '192.168.0.5', port: 4000, key: 'k' };
    roomCode.value = { text: 'vibedeck-link:1;192.168.0.5;4000;abc', expiresAt: Date.now() + 90_000 };
    roomDevices.value = [{ key: 'a', name: 'Moto VibeDeck' }];
    invoke.mockResolvedValue(roomDevices.value);
    const wrapper = room();
    await wrapper.find('.mix-room-trigger').trigger('click');
    await nextTick();
    expect(wrapper.find('.mix-room-qr svg').exists()).toBe(true);
    expect(wrapper.text()).toContain('Moto VibeDeck');
    expect(wrapper.find('.mix-room-count').text()).toBe('1');
    wrapper.unmount();
  });

  it('an expired code is not drawn, and a new one can be asked', async () => {
    roomStatus.value = { address: 'x', port: 1, key: 'k' };
    roomCode.value = { text: 'old', expiresAt: Date.now() - 1000 };
    invoke.mockResolvedValue([]);
    const wrapper = room();
    await wrapper.find('.mix-room-trigger').trigger('click');
    expect(wrapper.find('.mix-room-qr').exists()).toBe(false);
    expect(wrapper.find('.mix-room-code.expired').exists()).toBe(true);
    wrapper.unmount();
  });

  it('a device that knew the code is asked about, and the answer goes to the host', async () => {
    roomStatus.value = { address: 'x', port: 1, key: 'k' };
    roomCode.value = { text: 't', expiresAt: Date.now() + 60_000 };
    pairingRequest.value = { name: 'Moto VibeDeck', key: 'ab' };
    invoke.mockResolvedValue([]);
    const wrapper = room();
    await wrapper.find('.mix-room-trigger').trigger('click');
    const request = wrapper.find('.mix-room-request');
    expect(request.text()).toContain('Moto VibeDeck');
    await request.find('.mix-room-primary').trigger('click');
    await nextTick();
    expect(invoke).toHaveBeenCalledWith('device_link_answer', { approve: true });
    wrapper.unmount();
  });

  it('Escape closes it, and opening the queue does too', async () => {
    const wrapper = room();
    await wrapper.find('.mix-room-trigger').trigger('click');
    await wrapper.find('.mix-room-panel').trigger('keydown', { key: 'Escape' });
    expect(wrapper.find('.mix-room-panel').exists()).toBe(false);
    await wrapper.find('.mix-room-trigger').trigger('click');
    await wrapper.setProps({ queueOpen: true });
    expect(wrapper.find('.mix-room-panel').exists()).toBe(false);
    wrapper.unmount();
  });
});
