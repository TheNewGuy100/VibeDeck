<script setup lang="ts">
/** The visualizers to choose from, each with a small live preview. The desktop visualizer's second drawer. */
import VisualizerCanvas, { type VisualizerKind } from './VisualizerCanvas.vue';
import Serpents3D from './Serpents3D.vue';
import { t } from '../i18n/current';
import type { MessageKey } from '../i18n';

defineProps<{ modelValue: VisualizerKind; /** The previews draw only while the drawer is in sight. */ previews: boolean }>();
const emit = defineEmits<{ select: [kind: VisualizerKind] }>();

const CHOICES: { kind: VisualizerKind; name: MessageKey; depth: string; about: MessageKey }[] = [
  { kind: 'mascot', name: 'visualizer.mascot', depth: '2D', about: 'visualizer.mascotAbout' },
  { kind: 'bars', name: 'visualizer.bars', depth: '2D', about: 'visualizer.barsAbout' },
  { kind: 'serpents', name: 'visualizer.serpents', depth: '3D', about: 'visualizer.serpentsAbout' },
  { kind: 'spectrogram', name: 'visualizer.spectrogram', depth: '2D', about: 'visualizer.spectrogramAbout' },
];
</script>

<template>
  <div class="gallery-grid" role="group" :aria-label="t('gallery.choose')">
    <button v-for="choice in CHOICES" :key="choice.kind" type="button" class="gallery-card" :data-kind="choice.kind" :aria-pressed="modelValue === choice.kind" @click="emit('select', choice.kind)">
      <span :class="['gallery-preview', choice.kind]" aria-hidden="true">
        <template v-if="previews">
          <Serpents3D v-if="choice.kind === 'serpents'" compact />
          <VisualizerCanvas v-else :kind="choice.kind" compact />
        </template>
      </span>
      <span class="gallery-title"><b>{{ t(choice.name) }}</b><em>{{ choice.depth }}</em></span>
      <small>{{ t(choice.about) }}</small>
    </button>
  </div>
</template>

<style scoped>
.gallery-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 10px; padding: 10px; }
.gallery-card { display: grid; gap: 4px; min-width: 0; padding: 8px; border: 1px solid var(--panel-border); border-radius: 10px; color: var(--panel-soft); background: var(--panel-sunken); font: inherit; text-align: left; cursor: pointer; }
.gallery-card:hover { border-color: var(--card-line-hover); }
.gallery-card[aria-pressed='true'] { border-color: var(--accent-line); background: var(--accent-wash); }
.gallery-card:focus-visible { outline: 2px solid var(--accent-line); outline-offset: 2px; }
.gallery-preview { display: block; height: 84px; overflow: hidden; border-radius: 7px; background: var(--drawer-edge); pointer-events: none; }
.gallery-preview.mascot { background: radial-gradient(circle, var(--drawer-glow), var(--drawer-edge)); }
.gallery-preview.serpents { background: var(--deep-far); }
.gallery-title { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.gallery-title b { overflow: hidden; color: var(--card-text); font-size: 12px; white-space: nowrap; text-overflow: ellipsis; }
.gallery-title em { padding: 2px 5px; border-radius: 4px; color: var(--panel-muted); background: var(--chip-bg); font-size: 9px; font-style: normal; font-weight: 700; letter-spacing: .5px; }
.gallery-card[aria-pressed='true'] em { color: var(--on-accent); background: var(--accent); }
.gallery-card small { color: var(--panel-muted); font-size: 10px; }
</style>
