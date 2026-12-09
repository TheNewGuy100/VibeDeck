<script setup lang="ts">
/**
 * Gain and equalizer in the settings. Horizontal sliders, one per line: the TV remote moves between them with
 * Up and Down and changes the focused one with Left and Right.
 */
import { computed } from 'vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import { EQ_FREQUENCIES, EQ_LIMIT_DB, EQ_PRESETS, EQ_STEP_DB, formatDb, formatFrequency, matchingPreset, type AudioSettings } from '../services/audio-settings';

const props = defineProps<{ modelValue: AudioSettings; locale: Locale }>();
const emit = defineEmits<{ (event: 'update:modelValue', value: AudioSettings): void }>();

const t = (key: MessageKey) => translate(props.locale, key);
const activePreset = computed(() => matchingPreset(props.modelValue.gainsDb));
const changed = computed(() => props.modelValue.enabled || props.modelValue.gainDb !== 0 || activePreset.value !== 'flat');

const update = (patch: Partial<AudioSettings>) => emit('update:modelValue', { ...props.modelValue, ...patch });
const numberOf = (event: Event) => Number((event.target as HTMLInputElement).value);
function setBand(band: number, value: number) {
  update({ gainsDb: props.modelValue.gainsDb.map((current, index) => (index === band ? value : current)) });
}
// Choosing a preset also turns the equalizer on: otherwise nothing would be heard.
const choose = (gainsDb: number[]) => update({ enabled: true, gainsDb: [...gainsDb] });
const reset = () => update({ enabled: false, gainDb: 0, gainsDb: EQ_FREQUENCIES.map(() => 0) });
</script>

<template>
  <div class="audio-settings">
    <label class="setting-row">
      <span><strong>{{ t('eq.normalize.label') }}</strong><small>{{ t('eq.normalize.hint') }}</small></span>
      <span class="switch-control"><input type="checkbox" :checked="modelValue.normalize" @change="update({ normalize: ($event.target as HTMLInputElement).checked })" /><i></i></span>
    </label>

    <label class="audio-slider audio-gain">
      <span><strong>{{ t('eq.gain.label') }}</strong><small>{{ t('eq.gain.hint') }}</small></span>
      <input type="range" :min="-EQ_LIMIT_DB" :max="EQ_LIMIT_DB" :step="EQ_STEP_DB" :value="modelValue.gainDb" :aria-valuetext="formatDb(modelValue.gainDb)" @input="update({ gainDb: numberOf($event) })" />
      <output>{{ formatDb(modelValue.gainDb) }}</output>
    </label>

    <label class="setting-row">
      <span><strong>{{ t('eq.enabled.label') }}</strong><small>{{ t('eq.enabled.hint') }}</small></span>
      <span class="switch-control"><input type="checkbox" :checked="modelValue.enabled" @change="update({ enabled: ($event.target as HTMLInputElement).checked })" /><i></i></span>
    </label>

    <div class="audio-presets" role="group" :aria-label="t('eq.preset.label')">
      <button v-for="preset in EQ_PRESETS" :key="preset.id" type="button" :class="{ selected: modelValue.enabled && activePreset === preset.id }" :aria-pressed="modelValue.enabled && activePreset === preset.id" @click="choose(preset.gainsDb)">{{ t(preset.label) }}</button>
    </div>

    <div :class="['audio-bands', { off: !modelValue.enabled }]">
      <label v-for="(frequency, band) in EQ_FREQUENCIES" :key="frequency" class="audio-slider">
        <span>{{ formatFrequency(frequency) }}</span>
        <input type="range" :min="-EQ_LIMIT_DB" :max="EQ_LIMIT_DB" :step="EQ_STEP_DB" :value="modelValue.gainsDb[band]" :disabled="!modelValue.enabled" :aria-valuetext="formatDb(modelValue.gainsDb[band] ?? 0)" @input="setBand(band, numberOf($event))" />
        <output>{{ formatDb(modelValue.gainsDb[band] ?? 0) }}</output>
      </label>
    </div>

    <button type="button" class="audio-reset" :disabled="!changed" @click="reset">{{ t('eq.reset') }}</button>
  </div>
</template>

<style>
.audio-settings { display: grid; gap: 4px; }
.audio-slider { display: grid; grid-template-columns: 64px minmax(0, 1fr) 56px; align-items: center; gap: 14px; padding: 5px 0; font-size: 12px; }
.audio-slider input { width: 100%; accent-color: var(--accent-line); }
.audio-slider output { text-align: right; color: var(--text-soft); font-variant-numeric: tabular-nums; }
.audio-gain { grid-template-columns: minmax(0, 1fr) minmax(140px, 1.2fr) 56px; padding: 18px 0; border-top: 1px solid var(--border-soft); }
.audio-gain strong, .audio-gain small { display: block; }
.audio-gain strong { font-size: 14px; }
.audio-gain small { margin-top: 6px; color: var(--text-muted); font-size: 12px; line-height: 1.45; }
.audio-presets { display: flex; flex-wrap: wrap; gap: 8px; margin: 4px 0 10px; }
.audio-presets button, .audio-reset { padding: 7px 14px; border: 1px solid var(--border); border-radius: 999px; background: transparent; color: var(--text-soft); font: inherit; font-size: 12px; cursor: pointer; }
.audio-presets button.selected { border-color: var(--accent-line); background: var(--selected-bg); color: var(--selected-text); }
.audio-bands.off { opacity: .45; }
/* The switch answers on a wider area to the left, so that Down from the gain slider above lands on it (the remote
   prefers what is lined up with where it comes from). */
.audio-settings .switch-control input { left: auto; right: 0; width: 360px; }
.audio-reset { justify-self: start; margin-top: 12px; }
.audio-reset:disabled { opacity: .4; cursor: default; }
.tv-layout .audio-slider { grid-template-columns: 90px minmax(0, 1fr) 80px; font-size: 16px; padding: 7px 0; }
.tv-layout .audio-gain { grid-template-columns: minmax(0, 1fr) minmax(200px, 1.2fr) 80px; }
.tv-layout .audio-presets button, .tv-layout .audio-reset { min-height: 44px; font-size: 15px; }
</style>
