import { afterEach, describe, expect, it, vi } from 'vitest';
import { mount } from '@vue/test-utils';
import { nextTick, ref } from 'vue';

const state = { notice: ref<string | null>(null), status: ref<Record<string, unknown> | null>(null) };
vi.mock('../services/updates', () => ({
  get updateNotice() { return state.notice; },
  get updateStatus() { return state.status; },
  dismissUpdateNotice: vi.fn(), downloadUpdate: vi.fn(), installUpdate: vi.fn(), errorKey: () => 'updates.later',
}));

/** jsdom lays nothing out: the notes' heights are what the test says they are. */
async function open(tv: boolean, overflowing: boolean) {
  document.documentElement.classList.toggle('tv-layout', tv);
  vi.spyOn(HTMLElement.prototype, 'scrollHeight', 'get').mockReturnValue(overflowing ? 600 : 100);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(200);
  state.notice.value = null;
  state.status.value = { phase: 'ready', version: '1.0.0', notes: 'novidades', error: null };
  const { default: UpdateNotice } = await import('./UpdateNotice.vue');
  const wrapper = mount(UpdateNotice, { props: { locale: 'pt-BR' }, attachTo: document.body });
  state.notice.value = '1.0.0';
  for (let tick = 0; tick < 3; tick += 1) await nextTick();
  return wrapper;
}

afterEach(() => { vi.restoreAllMocks(); document.documentElement.classList.remove('tv-layout'); document.body.innerHTML = ''; });

describe('UpdateNotice', () => {
  it('starts on the notes on a TV when they do not fit, and says how to read them', async () => {
    const wrapper = await open(true, true);
    expect(document.activeElement).toBe(wrapper.get('.update-notes').element);
    expect(wrapper.get('.update-notes').attributes('data-tv-scroll')).toBeDefined();
    expect(wrapper.find('.update-scroll-hint').exists()).toBe(true);
    // Past the notes the remote lands on "later", never straight on the button that installs.
    expect(wrapper.get('[data-tv-after-scroll]').text()).toBe('Depois');
    wrapper.unmount();
  });

  it.each([[true, false], [false, true]])('keeps the focus on "later" otherwise (tv %s, overflowing %s)', async (tv, overflowing) => {
    const wrapper = await open(tv, overflowing);
    expect(document.activeElement).toBe(wrapper.get('[data-tv-after-scroll]').element);
    expect(wrapper.find('.update-scroll-hint').exists()).toBe(false);
    wrapper.unmount();
  });
});
