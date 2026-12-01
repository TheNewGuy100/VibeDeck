import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import VisualizerControls from '../visualizers/VisualizerControls.vue';
import { defaultSerpentLights, defaultSnakeLayout } from '../visualizers/serpents-layout';
import { serpentsLights, serpentsSnakes } from '../services/serpents-preferences';

const baseProps = {
  sensitivity: 1,
  smoothing: 0.5,
  intensity: 1,
  motion: 1,
  kind: 'mascot' as const,
  bassSensitivity: 1,
  bassDistance: 1,
  bassMinHz: 20,
  bassMaxHz: 250,
  energyMinHz: 20,
  energyMaxHz: 16000,
  voiceMinHz: 180,
  voiceMaxHz: 3500,
  motionMinHz: 20,
  motionMaxHz: 250,
  visible: true,
};

describe('VisualizerControls', () => {
  it('opens and closes by its tab and by Escape, leaving a closed drawer out of reach', async () => {
    const wrapper = mount(VisualizerControls, { props: baseProps, attachTo: document.body });
    const tab = wrapper.get('.controls-tab');
    expect([tab.attributes('aria-expanded'), wrapper.get('.controls-wrap').attributes('inert')]).toEqual(['true', undefined]);
    expect(wrapper.find('.spectrogram-button').text()).toContain('Abrir espectrograma');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await wrapper.vm.$nextTick();
    expect(tab.attributes('aria-expanded')).toBe('false');
    expect(wrapper.get('.controls-wrap').attributes('inert')).toBeDefined();
    await tab.trigger('click');
    expect(tab.attributes('aria-expanded')).toBe('true');
    wrapper.unmount();
  });

  it('keeps one drawer open at a time and offers the visualizers without developer mode', async () => {
    const stubs = { VisualizerGallery: { props: ['modelValue'], emits: ['select'], template: '<button class="pick" @click="$emit(`select`, `bars`)" />' } };
    const wrapper = mount(VisualizerControls, { props: baseProps, global: { stubs } });
    const expanded = () => [wrapper.get('.gallery-tab').attributes('aria-expanded'), wrapper.get('.controls-tab').attributes('aria-expanded')];
    await wrapper.get('.gallery-tab').trigger('click');
    expect(expanded()).toEqual(['true', 'false']);
    await wrapper.get('.pick').trigger('click');
    expect(wrapper.emitted('select-visualizer')).toEqual([['bars']]);
    await wrapper.get('.controls-tab').trigger('click');
    expect(expanded()).toEqual(['false', 'true']);
    await wrapper.setProps({ visible: false });
    expect([wrapper.find('.gallery-tab').exists(), wrapper.find('.controls-tab').exists(), wrapper.find('.controls-wrap').exists()]).toEqual([true, false, false]);
  });

  it('restores only what the drawer shows, and can take it back', async () => {
    const wrapper = mount(VisualizerControls, { props: { ...baseProps, sensitivity: 2, kind: 'bars' } });
    await wrapper.get('.restore-button').trigger('click');
    expect(wrapper.emitted('update:sensitivity')).toEqual([[1]]);
    expect(wrapper.emitted('update:bassMinHz')).toBeUndefined();
    await wrapper.get('.undo-button').trigger('click');
    expect(wrapper.emitted('update:sensitivity')).toEqual([[1], [2]]);
    expect(wrapper.find('.undo-button').exists()).toBe(false);
  });

  it('restores one section at a time', async () => {
    const wrapper = mount(VisualizerControls, { props: { ...baseProps, voiceMaxHz: 9000 } });
    await wrapper.get('[aria-label="Restaurar Frequências"]').trigger('click');
    expect(wrapper.emitted('update:voiceMaxHz')).toEqual([[20000]]);
    expect(wrapper.emitted('update:sensitivity')).toBeUndefined();
  });

  it('lights up a value that is not the default and puts it back on a double click', async () => {
    const wrapper = mount(VisualizerControls, { props: { ...baseProps, sensitivity: 1.35, kind: 'bars' } });
    const value = wrapper.get('.control-value');
    expect([value.text(), value.classes().includes('changed')]).toEqual(['1,35', true]);
    await wrapper.get('input[aria-label="Sensibilidade"]').trigger('dblclick');
    expect(wrapper.emitted('update:sensitivity')).toEqual([[1]]);
  });

  it('shows Serpents groups only for that visualizer and keeps other controls intact', async () => {
    const wrapper = mount(VisualizerControls, { props: { ...baseProps, kind: 'serpents' } });
    expect(wrapper.find('.controls-card.card-snakes').exists() && wrapper.find('.controls-card.card-lights').exists()).toBe(true);
    await wrapper.setProps({ kind: 'bars' });
    expect(wrapper.find('.controls-card.card-snakes').exists()).toBe(false);
    expect(wrapper.text()).toContain('Sensibilidade');
  });

  it('adds, edits one at a time and removes within the bounds, with undo', async () => {
    serpentsSnakes.value = defaultSnakeLayout();
    serpentsLights.value = defaultSerpentLights();
    const wrapper = mount(VisualizerControls, { props: { ...baseProps, kind: 'serpents' } });
    const add = wrapper.get('[aria-label="Adicionar cobra"]');
    for (let count = serpentsSnakes.value.length; count < 8; count++) await add.trigger('click');
    expect(serpentsSnakes.value).toHaveLength(8);
    expect(add.attributes('disabled')).toBeDefined();
    expect(wrapper.findAll('[aria-label^="Remover cobra"]')).toHaveLength(1);

    await wrapper.get('[aria-label="Cobra 2"]').trigger('click');
    const second = serpentsSnakes.value[1]!.id;
    await wrapper.get('[aria-label="Remover cobra 2"]').trigger('click');
    expect(serpentsSnakes.value.map((item) => item.id)).not.toContain(second);
    await wrapper.get('.undo-button').trigger('click');
    expect(serpentsSnakes.value[1]!.id).toBe(second);

    while (serpentsSnakes.value.length > 2) await wrapper.get('[aria-label^="Remover cobra"]').trigger('click');
    expect(wrapper.get('[aria-label^="Remover cobra"]').attributes('disabled')).toBeDefined();

    const addLightChip = wrapper.get('[aria-label="Adicionar luz-chave"]');
    for (let count = serpentsLights.value.length; count < 8; count++) await addLightChip.trigger('click');
    expect(serpentsLights.value).toHaveLength(8);
    while (serpentsLights.value.length > 1) await wrapper.get('[aria-label^="Remover luz"]').trigger('click');
    expect(wrapper.get('[aria-label^="Remover luz"]').attributes('disabled')).toBeDefined();
  });

  it('duplicates a snake one step aside', async () => {
    serpentsSnakes.value = defaultSnakeLayout().slice(0, 2);
    const wrapper = mount(VisualizerControls, { props: { ...baseProps, kind: 'serpents' } });
    await wrapper.findAll('.control-action').find((button) => button.text() === 'Duplicar')!.trigger('click');
    const [first, , copy] = serpentsSnakes.value;
    expect(copy).toMatchObject({ lane: first!.lane, scale: first!.scale, x: first!.x + 1 });
    expect(copy!.id).not.toBe(first!.id);
  });

  it('puts the snakes and the lights back when restoring the serpents, and can take it back', async () => {
    serpentsSnakes.value = defaultSnakeLayout().slice(0, 2);
    serpentsLights.value = defaultSerpentLights().slice(0, 1);
    const wrapper = mount(VisualizerControls, { props: { ...baseProps, kind: 'serpents' } });
    await wrapper.get('.restore-button').trigger('click');
    expect([serpentsSnakes.value, serpentsLights.value]).toEqual([defaultSnakeLayout(), defaultSerpentLights()]);
    await wrapper.get('.undo-button').trigger('click');
    expect([serpentsSnakes.value.length, serpentsLights.value.length]).toEqual([2, 1]);
  });
});
