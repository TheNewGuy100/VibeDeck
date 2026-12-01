<script setup lang="ts">
/**
 * A band of frequencies: two handles on one logarithmic track, in the color of what it drives. The values are
 * kept and sent in Hz; only the way the handle travels is logarithmic. A click on the values lets them be typed.
 */
import { computed, nextTick, ref } from 'vue';
import { t } from '../i18n/current';
import { LOG_POSITIONS, movedValue, shortHz, valueToPosition } from '../services/log-scale';

const props = withDefaults(defineProps<{
  label: string;
  minValue: number;
  maxValue: number;
  minLimit?: number;
  maxLimit?: number;
  color?: string;
  defaultMin?: number;
  defaultMax?: number;
}>(), { minLimit: 20, maxLimit: 20000, color: '#b9f36b' });

const emit = defineEmits<{
  'update:minValue': [value: number];
  'update:maxValue': [value: number];
}>();
const activeHandle = ref<'min' | 'max'>('max');

function setMin(value: number) {
  if (Number.isFinite(value)) emit('update:minValue', Math.max(props.minLimit, Math.min(value, props.maxValue - 1)));
}

function setMax(value: number) {
  if (Number.isFinite(value)) emit('update:maxValue', Math.min(props.maxLimit, Math.max(value, props.minValue + 1)));
}

const position = (value: number) => valueToPosition(value, props.minLimit, props.maxLimit);
const dragged = (event: Event, current: number) => movedValue(Number((event.target as HTMLInputElement).value), current, props.minLimit, props.maxLimit);
const band = computed(() => ({ '--from': `${position(props.minValue) / (LOG_POSITIONS / 100)}%`, '--to': `${position(props.maxValue) / (LOG_POSITIONS / 100)}%`, '--band': props.color }));
const changed = computed(() => props.defaultMin !== undefined && props.defaultMax !== undefined && (props.minValue !== props.defaultMin || props.maxValue !== props.defaultMax));
function reset() {
  if (props.defaultMin === undefined || props.defaultMax === undefined) return;
  emit('update:minValue', props.defaultMin);
  emit('update:maxValue', props.defaultMax);
}

const typing = ref(false);
const fields = ref<HTMLElement | null>(null);
async function type() {
  typing.value = true;
  await nextTick();
  fields.value?.querySelector('input')?.select();
}
function leaveFields(event: FocusEvent) {
  if (!fields.value?.contains(event.relatedTarget as Node | null)) typing.value = false;
}
</script>

<template>
  <div class="frequency-range-control">
    <div class="control-line">
      <span>{{ label }}</span>
      <button v-if="!typing" type="button" :class="['control-value', { changed }]" :aria-label="t('range.type', { label, min: minValue, max: maxValue })" @click="type">{{ shortHz(minValue) }}–{{ shortHz(maxValue) }} Hz</button>
      <span v-else ref="fields" class="frequency-values" @focusout="leaveFields" @keydown.enter="typing = false" @keydown.esc.prevent.stop="typing = false">
        <input :value="minValue" class="control-value-input" type="number" :min="minLimit" :max="maxValue - 1" step="1" :aria-label="t('range.min')" @change="setMin(Number(($event.target as HTMLInputElement).value))" />
        <input :value="maxValue" class="control-value-input" type="number" :min="minValue + 1" :max="maxLimit" step="1" :aria-label="t('range.max')" @change="setMax(Number(($event.target as HTMLInputElement).value))" />
      </span>
    </div>
    <div class="frequency-dual-slider" :style="band" :title="defaultMin === undefined ? undefined : t('slider.reset')" @dblclick="reset">
      <input :class="['min-slider', { active: activeHandle === 'min' }]" :value="position(minValue)" type="range" min="0" :max="LOG_POSITIONS" step="1" :aria-label="t('range.minOf', { label })" :aria-valuetext="`${minValue} Hz`" @pointerdown="activeHandle = 'min'" @focus="activeHandle = 'min'" @input="setMin(dragged($event, minValue))" />
      <input :class="['max-slider', { active: activeHandle === 'max' }]" :value="position(maxValue)" type="range" min="0" :max="LOG_POSITIONS" step="1" :aria-label="t('range.maxOf', { label })" :aria-valuetext="`${maxValue} Hz`" @pointerdown="activeHandle = 'max'" @focus="activeHandle = 'max'" @input="setMax(dragged($event, maxValue))" />
    </div>
  </div>
</template>

<style>
.frequency-range-control { display: grid; gap: 3px; min-width: 0; }
.frequency-values { display: flex; gap: 4px; }
.frequency-dual-slider { position: relative; height: 16px; }
.frequency-dual-slider::before { content: ''; position: absolute; top: 5.5px; right: 0; left: 0; height: 5px; border-radius: 5px; background: linear-gradient(90deg, var(--track-empty) var(--from), var(--band) var(--from) var(--to), var(--track-empty) var(--to)); }
.frequency-dual-slider input { position: absolute; inset: 0; z-index: 1; width: 100%; margin: 0; pointer-events: none; appearance: none; background: transparent; }
.frequency-dual-slider input.active { z-index: 2; }
.frequency-dual-slider input::-webkit-slider-runnable-track { height: 16px; background: transparent; }
.frequency-dual-slider input::-webkit-slider-thumb { width: 13px; height: 13px; margin-top: 1.5px; border: 0; border-radius: 50%; background: var(--thumb); box-shadow: 0 1px 4px var(--drop-shadow); pointer-events: auto; appearance: none; cursor: pointer; }
.frequency-dual-slider input:focus-visible::-webkit-slider-thumb { outline: 2px solid var(--accent-line); outline-offset: 2px; }
</style>
