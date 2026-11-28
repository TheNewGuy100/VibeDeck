import { mount } from '@vue/test-utils';
import { afterEach, describe, expect, it } from 'vitest';
import ContextMenu from './ContextMenu.vue';

const items = [{ id: 'play', label: 'Tocar' }, { id: 'next', label: 'Tocar a seguir' }, { id: 'end', label: 'Adicionar ao fim da fila' }];
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
afterEach(() => { document.body.innerHTML = ''; });

describe('ContextMenu', () => {
  it('focuses the first action, walks the actions with the arrows and wraps around', async () => {
    const wrapper = mount(ContextMenu, { attachTo: document.body, props: { open: true, x: 10, y: 10, title: 'Mix', items } });
    await flush();
    const buttons = () => Array.from(document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'));
    expect(document.activeElement).toBe(buttons()[0]);
    const menu = document.querySelector('[role="menu"]')!;
    menu.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
    expect(document.activeElement).toBe(buttons()[2]);
    menu.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    expect(document.activeElement).toBe(buttons()[0]);
    wrapper.unmount();
  });

  it('emits the picked action and then closes', async () => {
    const wrapper = mount(ContextMenu, { attachTo: document.body, props: { open: true, x: 0, y: 0, title: 'Mix', items } });
    await flush();
    document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')[1].click();
    expect(wrapper.emitted('select')).toEqual([['next']]);
    expect(wrapper.emitted('close')).toHaveLength(1);
    wrapper.unmount();
  });

  it('closes on Escape or a click outside and gives the focus back to what opened it', async () => {
    const origin = document.createElement('button');
    document.body.append(origin);
    const wrapper = mount(ContextMenu, { attachTo: document.body, props: { open: true, x: 0, y: 0, title: 'Mix', items, origin } });
    await flush();
    document.querySelector('[role="menu"]')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(wrapper.emitted('close')).toHaveLength(1);
    document.querySelector<HTMLElement>('.context-menu-layer')!.click();
    expect(wrapper.emitted('close')).toHaveLength(2);
    // The parent clears the origin together with `open`: the menu still knows where focus goes back.
    await wrapper.setProps({ open: false, origin: undefined });
    await flush();
    expect(document.activeElement).toBe(origin);
    expect(document.querySelector('[role="menu"]')).toBeNull();
    wrapper.unmount();
  });
});
