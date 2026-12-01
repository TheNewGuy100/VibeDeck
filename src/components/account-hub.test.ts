import { mount } from '@vue/test-utils';
import { nextTick } from 'vue';
import { afterEach, describe, expect, it } from 'vitest';
import AccountHub from './AccountHub.vue';
import type { LibrarySyncSnapshot, ProviderSnapshot } from '../services/library-sync/types';

afterEach(() => { document.body.innerHTML = ''; });

const snapshot = (patch: Partial<ProviderSnapshot> = {}): LibrarySyncSnapshot => ({
  providers: [{ id: 'youtube', label: 'YouTube Music', auth: 'connected', error: null, listing: 'ready', prefetch: { enabled: true, state: 'idle', done: 0, total: 0, reason: null }, playlists: [], ...patch }],
}) as LibrarySyncSnapshot;
const hub = (patch: Partial<ProviderSnapshot> = {}) => mount(AccountHub, { props: { snapshot: snapshot(patch) }, attachTo: document.body });

describe('AccountHub', () => {
  it('connects straight away with no account', async () => {
    const wrapper = hub({ auth: 'signed-out' });
    await wrapper.get('.hub-button').trigger('click');
    expect(wrapper.emitted('connect')).toHaveLength(1);
    expect(wrapper.find('.sync-panel').exists()).toBe(false);
    wrapper.unmount();
  });

  it('is quiet when all is well, and offers to switch or disconnect in its panel', async () => {
    const wrapper = hub();
    expect([wrapper.get('.hub-button').classes().includes('ok'), wrapper.find('.hub-chip').exists()]).toEqual([true, false]);
    await wrapper.get('.hub-button').trigger('click');
    expect(wrapper.findAll('.hub-actions button').map((item) => item.text())).toEqual(['Trocar conta', 'Desconectar']);
    await wrapper.findAll('.hub-actions button')[1]!.trigger('click');
    expect(wrapper.emitted('disconnect')).toHaveLength(1);
    expect(wrapper.emitted('connect')).toBeUndefined();
    wrapper.unmount();
  });

  it('says there is no access, keeps the way out and offers no preparing', async () => {
    const wrapper = hub({ noAccess: true, listing: 'error', error: 'Conta sem assinatura.' });
    expect(wrapper.get('.hub-chip').text()).toBe('YouTube Music sem acesso');
    await wrapper.get('.hub-button').trigger('click');
    expect(wrapper.find('.sync-switch').exists()).toBe(false);
    expect(wrapper.findAll('.hub-actions button')).toHaveLength(2);
    wrapper.unmount();
  });

  it('closes on an outside click and on Escape, giving the focus back', async () => {
    const wrapper = hub();
    const trigger = wrapper.get<HTMLButtonElement>('.hub-button');
    await trigger.trigger('click');
    document.body.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await nextTick();
    expect(wrapper.find('.sync-panel').exists()).toBe(false);
    await trigger.trigger('click');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await nextTick();
    expect(wrapper.find('.sync-panel').exists()).toBe(false);
    await new Promise((resolve) => requestAnimationFrame(resolve));
    expect(document.activeElement).toBe(trigger.element);
    wrapper.unmount();
  });
});
