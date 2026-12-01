<script setup lang="ts">
/**
 * One adjustment: its name, its value and the slider. The value lights up when it is not the default; a click on
 * it lets it be typed, and a double click on the slider puts the default back.
 */
import { computed, nextTick, ref } from 'vue';
import { currentLocale, t } from '../i18n/current';

const props = defineProps<{
  label: string;
  /** The name read out, when the visible one is not enough ("Posição X da cobra 2"). */
  ariaLabel?: string;
  value: number;
  min: number;
  max: number;
  step: number;
  defaultValue?: number;
}>();
const emit = defineEmits<{ 'update:value': [value: number] }>();

const name = computed(() => props.ariaLabel || props.label);
const decimals = computed(() => (String(props.step).split('.')[1] ?? '').length);
const shown = computed(() => props.value.toLocaleString(currentLocale.value, { minimumFractionDigits: decimals.value, maximumFractionDigits: decimals.value }));
const changed = computed(() => props.defaultValue !== undefined && Math.abs(props.value - props.defaultValue) > 1e-6);
const fill = computed(() => `${Math.min(100, Math.max(0, ((props.value - props.min) / (props.max - props.min)) * 100))}%`);

function set(value: number) {
  if (Number.isFinite(value)) emit('update:value', Math.min(props.max, Math.max(props.min, value)));
}
function reset() {
  if (props.defaultValue !== undefined) emit('update:value', props.defaultValue);
}

const typing = ref(false);
const field = ref<HTMLInputElement | null>(null);
async function type() {
  typing.value = true;
  await nextTick();
  field.value?.focus();
  field.value?.select();
}
</script>

<template>
  <div class="control-slider">
    <div class="control-line">
      <span>{{ label }}</span>
      <input v-if="typing" ref="field" class="control-value-input" type="number" :min="min" :max="max" :step="step" :value="value" :aria-label="t('slider.typed', { name })" @input="($event.target as HTMLInputElement).value !== '' && set(Number(($event.target as HTMLInputElement).value))" @keydown.enter="typing = false" @keydown.esc.prevent.stop="typing = false" @blur="typing = false" />
      <button v-else type="button" :class="['control-value', { changed }]" :aria-label="t('slider.type', { name, value: shown })" @click="type">{{ shown }}</button>
    </div>
    <input class="control-range" type="range" :min="min" :max="max" :step="step" :value="value" :aria-label="name" :title="defaultValue === undefined ? undefined : t('slider.reset')" :style="{ '--fill': fill }" @input="set(Number(($event.target as HTMLInputElement).value))" @dblclick="reset" />
  </div>
</template>

<style>
.control-slider { display: grid; gap: 3px; min-width: 0; }
.control-line { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 22px; color: var(--text-soft); font-size: 12px; }
.control-value, .control-value-input { min-width: 44px; height: 22px; padding: 0 7px; border: 1px solid transparent; border-radius: 6px; color: var(--strong-text); background: var(--control-fill); font: 600 12px 'DM Sans', sans-serif; text-align: center; }
.control-value { cursor: text; }
.control-value.changed { color: var(--accent-ink); background: var(--selected-bg); }
.control-value-input { width: 68px; border-color: var(--accent-line); }
.control-range { width: 100%; height: 16px; margin: 0; appearance: none; background: transparent; cursor: pointer; }
.control-range::-webkit-slider-runnable-track { height: 5px; border-radius: 5px; background: linear-gradient(90deg, var(--accent) var(--fill), var(--track-empty) var(--fill)); }
.control-range::-webkit-slider-thumb { width: 13px; height: 13px; margin-top: -4px; border: 0; border-radius: 50%; background: var(--thumb); box-shadow: 0 1px 4px var(--drop-shadow); appearance: none; }
.control-value:focus-visible, .control-range:focus-visible { outline: 2px solid var(--accent-line); outline-offset: 2px; }
</style>
