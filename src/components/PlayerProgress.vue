<script setup lang="ts">
import { computed } from 'vue';
import { t } from '../i18n/current';
import type { PositionFeed } from '../visualizers/levels-feed';

/**
 * The position slider and the times of the player bar. It follows the position on its own (a few times a
 * second), so the rest of the app does not re-render with it. Same markup as before: `.progress` and
 * `.time-label` stay siblings inside `.player-controls`.
 */
const props = defineProps<{ position: PositionFeed; disabled: boolean; title?: string }>();
const emit = defineEmits<{ input: [event: Event] }>();

function formatTime(value: number) {
  return !Number.isFinite(value) || value <= 0 ? '--:--' : `${Math.floor(value / 60)}:${String(Math.floor(value % 60)).padStart(2, '0')}`;
}
const current = computed(() => props.position.current);
const duration = computed(() => props.position.duration);
const percent = computed(() => (duration.value > 0 ? (current.value / duration.value) * 100 : 0));
</script>

<template>
  <div class="progress"><input class="position-slider" :aria-label="t('progress.label')" :aria-valuetext="t('progress.value', { current: formatTime(current), duration: formatTime(duration) })" type="range" min="0" max="100" :value="percent" :disabled="disabled" :title="title" @input="emit('input', $event)" /></div>
  <div class="time-label"><span>{{ formatTime(current) }}</span><span>{{ formatTime(duration) }}</span></div>
</template>
