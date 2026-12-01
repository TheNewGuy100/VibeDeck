import { mount } from '@vue/test-utils';
import { h, nextTick } from 'vue';
import { describe, expect, it } from 'vitest';
import VirtualList from './VirtualList.vue';

const names = Array.from({ length: 500 }, (_, index) => `item-${index}`);

function mountList(props: Record<string, unknown> = {}) {
  return mount(VirtualList, {
    attachTo: document.body,
    props: { items: names, itemKey: (item: unknown) => String(item), estimatedHeight: 50, ...props },
    slots: { default: ({ item }: { item: unknown }) => h('button', { class: 'row' }, String(item)) },
  });
}
const shown = (wrapper: ReturnType<typeof mountList>) => wrapper.findAll('.row').map((row) => row.text());

describe('VirtualList', () => {
  it('renders a short list whole, without gaps', () => {
    const wrapper = mountList({ items: names.slice(0, 20) });
    expect(shown(wrapper)).toHaveLength(20);
    expect(wrapper.find('.virtual-gap').exists()).toBe(false);
    wrapper.unmount();
  });

  it('renders only part of a long list and fills the rest with empty space', async () => {
    const wrapper = mountList();
    await nextTick();
    expect(shown(wrapper).length).toBeLessThan(80);
    expect(shown(wrapper)[0]).toBe('item-0');
    expect(wrapper.find('.virtual-gap').exists()).toBe(true);
    wrapper.unmount();
  });

  it('keeps the requested rows and the focused one rendered, and reveals a far row', async () => {
    const wrapper = mountList({ keep: [300] });
    await nextTick();
    expect(shown(wrapper)).toContain('item-300');
    await (wrapper.vm as unknown as { scrollToIndex: (index: number) => Promise<void> }).scrollToIndex(450);
    expect(shown(wrapper)).toContain('item-450');
    const focused = wrapper.findAll('.row').find((row) => row.text() === 'item-300')!;
    await focused.trigger('focusin');
    await wrapper.setProps({ keep: [] });
    await nextTick();
    expect(shown(wrapper)).toContain('item-300');
    expect(wrapper.findAll('.row').find((row) => row.text() === 'item-300')!.element).toBe(focused.element);
    wrapper.unmount();
  });

  // A radio's window drops its oldest block: the list gets shorter while the range on screen is the old one.
  it('never asks for a row past the end when the list gets shorter', async () => {
    const errors: unknown[] = [];
    const wrapper = mount(VirtualList, {
      attachTo: document.body,
      props: { items: names, itemKey: (item: unknown) => String(item), estimatedHeight: 50, threshold: 10 },
      slots: { default: ({ item }: { item: unknown }) => h('button', { class: 'row' }, (item as string).toUpperCase()) },
      global: { config: { errorHandler: (error: unknown) => { errors.push(error); } } },
    });
    await nextTick();
    expect(shown(wrapper).length).toBeGreaterThan(12);
    await wrapper.setProps({ items: names.slice(0, 12) });
    await nextTick();
    expect(errors).toEqual([]);
    expect(shown(wrapper)).toHaveLength(12);
    wrapper.unmount();
  });
});
