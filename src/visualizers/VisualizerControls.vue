<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, onUpdated, ref, watch } from 'vue';
import { ChevronDown, ChevronUp, LayoutGrid, Plus, RotateCcw, SlidersHorizontal, Undo2 } from '@lucide/vue';
import VisualizerGallery from './VisualizerGallery.vue';
import type { VisualizerKind } from './VisualizerCanvas.vue';
import ControlSlider from '../components/ControlSlider.vue';
import FrequencyRangeControl from '../components/FrequencyRangeControl.vue';
import { addLight, addSnake, defaultSerpentLights, defaultSnakeLayout, LIGHT_LIMITS, MAX_LIGHTS, MAX_SNAKES, MIN_LIGHTS, MIN_SNAKES, removeLight, removeSnake, SNAKE_LIMITS, type SerpentLane } from './serpents-layout';
import { duplicateSnake, putBack } from './serpents-editing';
import { loadSharedSerpentsPreferences, serpentsLights, serpentsSnakes } from '../services/serpents-preferences';
import { createVisualizerPreferenceController, DEFAULT_VISUALIZER_CONTROLS_OPEN } from '../services/visualizer-preferences';
import { VISUALIZER_DEFAULTS as DEFAULTS } from './visualizer-defaults';
import type { MascotLogic } from './mascot-logic';
import { t } from '../i18n/current';
import type { MessageKey } from '../i18n';

const props = withDefaults(defineProps<{
  visible?: boolean;
  sensitivity: number;
  smoothing: number;
  intensity: number;
  motion: number;
  kind: 'mascot' | 'bars' | 'serpents' | 'spectrogram';
  bassSensitivity: number;
  bassDistance: number;
  bassMinHz: number;
  bassMaxHz: number;
  energyMinHz: number;
  energyMaxHz: number;
  voiceMinHz: number;
  voiceMaxHz: number;
  motionMinHz: number;
  motionMaxHz: number;
  mascotLogic?: MascotLogic;
  mascotScope?: boolean;
  mascotQuickLine?: boolean;
}>(), { visible: false, mascotLogic: 'classic', mascotScope: false, mascotQuickLine: false });

const emit = defineEmits<{
  'select-visualizer': [kind: VisualizerKind];
  'update:sensitivity': [value: number];
  'update:smoothing': [value: number];
  'update:intensity': [value: number];
  'update:motion': [value: number];
  'update:bassSensitivity': [value: number];
  'update:bassDistance': [value: number];
  'update:bassMinHz': [value: number];
  'update:bassMaxHz': [value: number];
  'update:energyMinHz': [value: number];
  'update:energyMaxHz': [value: number];
  'update:voiceMinHz': [value: number];
  'update:voiceMaxHz': [value: number];
  'update:motionMinHz': [value: number];
  'update:motionMaxHz': [value: number];
  'update:mascotLogic': [value: MascotLogic];
  'update:mascotScope': [value: boolean];
  'update:mascotQuickLine': [value: boolean];
}>();
type Adjustment = 'sensitivity' | 'smoothing' | 'intensity' | 'motion' | 'bassSensitivity' | 'bassDistance' | 'bassMinHz' | 'bassMaxHz' | 'energyMinHz' | 'energyMaxHz' | 'voiceMinHz' | 'voiceMaxHz' | 'motionMinHz' | 'motionMaxHz';
/** Every adjustment goes out through here, by its name. */
const send = (key: Adjustment, value: number) => (emit as (event: string, value: number) => void)(`update:${key}`, value);

const DEFAULT_OF: Record<Adjustment, number> = {
  sensitivity: DEFAULTS.visualizerSensitivity, smoothing: DEFAULTS.visualizerSmoothing, intensity: DEFAULTS.visualizerIntensity, motion: DEFAULTS.visualizerMotion,
  bassSensitivity: DEFAULTS.mascotBassSensitivity, bassDistance: DEFAULTS.mascotBassDistance,
  bassMinHz: DEFAULTS.bassMinHz, bassMaxHz: DEFAULTS.bassMaxHz, energyMinHz: DEFAULTS.energyMinHz, energyMaxHz: DEFAULTS.energyMaxHz,
  voiceMinHz: DEFAULTS.voiceMinHz, voiceMaxHz: DEFAULTS.voiceMaxHz, motionMinHz: DEFAULTS.motionMinHz, motionMaxHz: DEFAULTS.motionMaxHz,
};
const GENERAL: { key: Adjustment; label: MessageKey; max: number }[] = [
  { key: 'sensitivity', label: 'controls.sensitivity', max: 3 }, { key: 'smoothing', label: 'controls.smoothing', max: 1 },
  { key: 'intensity', label: 'controls.intensity', max: 2 }, { key: 'motion', label: 'controls.motion', max: 2 },
];
const MASCOT: { key: Adjustment; label: MessageKey; max: number }[] = [
  { key: 'bassSensitivity', label: 'controls.approach', max: 3 }, { key: 'bassDistance', label: 'controls.distance', max: 3 },
];
const BANDS: { label: MessageKey; from: Adjustment; to: Adjustment; color: string }[] = [
  { label: 'controls.bandBass', from: 'bassMinHz', to: 'bassMaxHz', color: '#ff6159' },
  { label: 'controls.bandEnergy', from: 'energyMinHz', to: 'energyMaxHz', color: '#b9f36b' },
  { label: 'controls.bandVoice', from: 'voiceMinHz', to: 'voiceMaxHz', color: '#b99bff' },
  { label: 'controls.bandMotion', from: 'motionMinHz', to: 'motionMaxHz', color: '#8fb7ff' },
];

// ---- undo ----------------------------------------------------------------------------------------
/** What wipes an arrangement can be taken back for a while: one step, which asks nothing while testing. */
const UNDO_MS = 8000;
const undo = ref<{ text: string; run: () => void } | null>(null);
let undoTimer: number | undefined;
function forgetUndo() {
  window.clearTimeout(undoTimer);
  undo.value = null;
}
function offerUndo(text: string, run: () => void) {
  forgetUndo();
  undo.value = { text, run };
  undoTimer = window.setTimeout(forgetUndo, UNDO_MS);
}
function takeBack() {
  const step = undo.value;
  forgetUndo();
  step?.run();
}

// ---- restoring -----------------------------------------------------------------------------------
/** Each of these sets the defaults and answers how to put things back as they were. */
function resetValues(keys: Adjustment[]): () => void {
  const before = keys.map((key) => [key, props[key]] as const);
  for (const key of keys) send(key, DEFAULT_OF[key]);
  return () => { for (const [key, value] of before) send(key, value); };
}
function resetSnakes() {
  const before = serpentsSnakes.value.map((item) => ({ ...item }));
  serpentsSnakes.value = defaultSnakeLayout();
  return () => { serpentsSnakes.value = before; };
}
function resetLights() {
  const before = serpentsLights.value.map((item) => ({ ...item }));
  serpentsLights.value = defaultSerpentLights();
  return () => { serpentsLights.value = before; };
}
type Section = 'general' | 'mascot' | 'frequencies' | 'snakes' | 'lights';
const SECTION_NAMES: Record<Section, MessageKey> = { general: 'controls.general', mascot: 'controls.mascot', frequencies: 'controls.frequencies', snakes: 'controls.snakes', lights: 'controls.lights' };
function resetSection(section: Section): () => void {
  if (section === 'general') return resetValues(GENERAL.map((item) => item.key));
  if (section === 'mascot') return resetValues(MASCOT.map((item) => item.key));
  if (section === 'frequencies') return resetValues(BANDS.flatMap((band) => [band.from, band.to]));
  return section === 'snakes' ? resetSnakes() : resetLights();
}
function restoreSection(section: Section) {
  offerUndo(t('controls.sectionRestored', { name: t(SECTION_NAMES[section]) }), resetSection(section));
}
/** Everything the drawer shows. The general ones are shared by every visualizer. */
function restoreDefaults() {
  const shown: Section[] = props.kind === 'mascot' ? ['general', 'mascot', 'frequencies'] : props.kind === 'serpents' ? ['general', 'snakes', 'lights'] : ['general'];
  const back = shown.map(resetSection);
  offerUndo(t('controls.restored'), () => back.forEach((run) => run()));
}

// ---- snakes and lights ---------------------------------------------------------------------------
const snakeAt = ref(0);
const lightAt = ref(0);
const snakeIndex = computed(() => Math.min(snakeAt.value, serpentsSnakes.value.length - 1));
const lightIndex = computed(() => Math.min(lightAt.value, serpentsLights.value.length - 1));
const snake = computed(() => serpentsSnakes.value[snakeIndex.value]);
const light = computed(() => serpentsLights.value[lightIndex.value]);
const snakeDefault = computed(() => defaultSnakeLayout().find((item) => item.id === snake.value?.id));
const lightDefault = computed(() => defaultSerpentLights().find((item) => item.id === light.value?.id));
const SNAKE_SLIDERS = [
  { key: 'x', label: 'controls.positionX', range: SNAKE_LIMITS.x, step: 0.25 }, { key: 'z', label: 'controls.depth', range: SNAKE_LIMITS.z, step: 0.25 },
  { key: 'scale', label: 'controls.scale', range: SNAKE_LIMITS.scale, step: 0.05 }, { key: 'phase', label: 'controls.phase', range: [0, 6.28] as const, step: 0.1 },
] as const;
const LIGHT_SLIDERS = [
  { key: 'x', label: 'controls.positionX', range: LIGHT_LIMITS.x, step: 0.5 }, { key: 'y', label: 'controls.positionY', range: LIGHT_LIMITS.y, step: 0.5 },
  { key: 'z', label: 'controls.depthZ', range: LIGHT_LIMITS.z, step: 0.5 },
] as const;
const LANES: { lane: SerpentLane; label: MessageKey; direction: MessageKey }[] = [
  { lane: 'left', label: 'controls.left', direction: 'controls.up' }, { lane: 'center', label: 'controls.center', direction: 'controls.down' }, { lane: 'right', label: 'controls.right', direction: 'controls.up' },
];

function newSnake() {
  serpentsSnakes.value = addSnake(serpentsSnakes.value);
  snakeAt.value = serpentsSnakes.value.length - 1;
}
function copySnake() {
  if (!snake.value) return;
  serpentsSnakes.value = duplicateSnake(serpentsSnakes.value, snake.value.id);
  snakeAt.value = serpentsSnakes.value.length - 1;
}
function dropSnake() {
  const gone = snake.value;
  const at = snakeIndex.value;
  if (!gone || serpentsSnakes.value.length <= MIN_SNAKES) return;
  const kept = { ...gone };
  serpentsSnakes.value = removeSnake(serpentsSnakes.value, kept.id);
  offerUndo(t('controls.snakeRemoved', { number: at + 1 }), () => { serpentsSnakes.value = putBack(serpentsSnakes.value, kept, at); snakeAt.value = at; });
}
function newLight() {
  serpentsLights.value = addLight(serpentsLights.value);
  lightAt.value = serpentsLights.value.length - 1;
}
function dropLight() {
  const gone = light.value;
  const at = lightIndex.value;
  if (!gone || serpentsLights.value.length <= MIN_LIGHTS) return;
  const kept = { ...gone };
  serpentsLights.value = removeLight(serpentsLights.value, kept.id);
  offerUndo(t('controls.lightRemoved', { number: at + 1 }), () => { serpentsLights.value = putBack(serpentsLights.value, kept, at); lightAt.value = at; });
}

// ---- the drawer ----------------------------------------------------------------------------------
const spectrogramOpen = ref(false);
const controlsOpen = ref(DEFAULT_VISUALIZER_CONTROLS_OPEN);
const preferenceController = createVisualizerPreferenceController();
const preserveSpectrogramState = ref(false);

function openSpectrogram() {
  spectrogramOpen.value = !spectrogramOpen.value;
  preserveSpectrogramState.value = true;
  window.dispatchEvent(new CustomEvent('vibedeck:select-visualizer', { detail: 'spectrogram-toggle' }));
}
watch(() => props.kind, () => {
  // Another visualizer shows other things: undoing what left the screen would surprise.
  forgetUndo();
  if (preserveSpectrogramState.value) {
    preserveSpectrogramState.value = false;
    return;
  }
  spectrogramOpen.value = false;
});

onMounted(() => preferenceController.load((open) => { controlsOpen.value = open; }));
watch(() => props.kind, kind => { if (kind === 'serpents') void loadSharedSerpentsPreferences(); }, { immediate: true });

// ---- the visualizers' drawer ----------------------------------------------------------------------
// It shares the place of the controls, so only one of the two is open. It is for everyone; the controls are not.
const galleryOpen = ref(false);
/** The previews stay while the drawer slides shut, and are dropped once it is closed. */
const galleryPreviews = ref(false);
function setGallery(open: boolean) {
  if (open) { setOpen(false); galleryPreviews.value = true; }
  galleryOpen.value = open;
}
function dropPreviews() {
  if (!galleryOpen.value) galleryPreviews.value = false;
}
function chooseVisualizer(kind: VisualizerKind) {
  if (kind === props.kind) return;
  // The spectrogram goes through its own switch, which remembers which visualizer to go back to.
  if (kind === 'spectrogram') openSpectrogram();
  else emit('select-visualizer', kind);
}
function toggleControls() {
  galleryOpen.value = false;
  setOpen(!controlsOpen.value);
}

function setOpen(open: boolean) {
  if (controlsOpen.value === open) return;
  controlsOpen.value = open;
  void preferenceController.set(open);
}

const root = ref<HTMLElement | null>(null);
function onKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape' || event.defaultPrevented) return;
  if (galleryOpen.value) {
    event.preventDefault();
    galleryOpen.value = false;
    root.value?.querySelector<HTMLElement>('.gallery-tab')?.focus();
    return;
  }
  if (!controlsOpen.value || !props.visible) return;
  event.preventDefault();
  setOpen(false);
  root.value?.querySelector<HTMLElement>('.controls-tab')?.focus();
}

/** Each column scrolls by itself; one with more below fades out at its foot. */
function markOverflow() {
  root.value?.querySelectorAll<HTMLElement>('.controls-card').forEach((card) => {
    card.classList.toggle('has-more', card.scrollHeight - card.clientHeight - card.scrollTop > 2);
  });
}
onUpdated(markOverflow);
let resizing: ResizeObserver | undefined;
watch(root, (element) => {
  resizing?.disconnect();
  if (element && typeof ResizeObserver !== 'undefined') {
    resizing = new ResizeObserver(markOverflow);
    resizing.observe(element);
  }
  void nextTick(markOverflow);
});
onMounted(() => document.addEventListener('keydown', onKeydown));
onBeforeUnmount(() => {
  document.removeEventListener('keydown', onKeydown);
  forgetUndo();
  resizing?.disconnect();
});
</script>

<template>
  <div ref="root" :class="['visualizer-general-controls', { open: visible && controlsOpen && !galleryOpen }]">
    <div :class="['gallery-wrap', { open: galleryOpen }]" :inert="!galleryOpen || undefined" @transitionend.self="dropPreviews">
      <section id="visualizer-gallery-body" class="controls-body gallery-body" :aria-label="t('gallery.title')">
        <div class="gallery-panel">
          <header class="controls-header"><strong>{{ t('gallery.title') }}</strong></header>
          <VisualizerGallery :model-value="kind" :previews="galleryPreviews" @select="chooseVisualizer" />
        </div>
      </section>
    </div>
    <div v-if="visible" class="controls-wrap" :inert="!controlsOpen || galleryOpen || undefined" @transitionend="markOverflow">
      <section id="visualizer-controls-body" class="controls-body" :aria-label="t('controls.title')">
        <div class="controls-panel">
          <header class="controls-header">
            <strong>{{ t('controls.title') }}</strong>
            <span v-if="undo" class="controls-undo" role="status">{{ undo.text }}<button type="button" class="undo-button" @click="takeBack"><Undo2 :size="13" :stroke-width="2.2" aria-hidden="true" />{{ t('controls.undo') }}</button></span>
            <span class="controls-actions">
              <button v-if="kind === 'mascot'" type="button" class="scope-button" :aria-pressed="mascotScope" @click="emit('update:mascotScope', !mascotScope)">{{ mascotScope ? t('controls.hideScope') : t('controls.showScope') }}</button>
              <button type="button" class="spectrogram-button" :aria-pressed="spectrogramOpen" @click="openSpectrogram">{{ spectrogramOpen ? t('controls.leaveSpectrogram') : t('controls.openSpectrogram') }}</button>
              <button type="button" class="restore-button" :title="t('controls.restoreHint')" @click="restoreDefaults">{{ t('controls.restore') }}</button>
            </span>
          </header>

          <div class="controls-columns">
            <section class="controls-card general" @scroll.passive="markOverflow">
              <h3>{{ t('controls.general') }}<button type="button" class="section-reset" :aria-label="t('controls.restoreSection', { name: t('controls.general') })" :title="t('controls.restoreGeneralHint')" @click="restoreSection('general')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
              <ControlSlider v-for="item in GENERAL" :key="item.key" :label="t(item.label)" :value="props[item.key]" :min="0" :max="item.max" :step="0.05" :default-value="DEFAULT_OF[item.key]" @update:value="send(item.key, $event)" />
            </section>

            <template v-if="kind === 'mascot'">
              <section class="controls-card" @scroll.passive="markOverflow">
                <h3>{{ t('controls.mascot') }}<button type="button" class="section-reset" :aria-label="t('controls.restoreSection', { name: t('controls.mascot') })" :title="t('controls.restoreSection', { name: t('controls.mascot') })" @click="restoreSection('mascot')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
                <div class="lane-choice logic-choice" role="group" :aria-label="t('controls.logic')">
                  <button type="button" :aria-pressed="mascotLogic === 'classic'" @click="emit('update:mascotLogic', 'classic')">{{ t('controls.classic') }}</button>
                  <button type="button" :aria-pressed="mascotLogic === 'onset'" @click="emit('update:mascotLogic', 'onset')">{{ t('controls.new') }}<small>{{ t('controls.default') }}</small></button>
                  <button type="button" :aria-pressed="mascotLogic === 'flow'" @click="emit('update:mascotLogic', 'flow')">{{ t('controls.direct') }}<small>{{ t('controls.noLimit') }}</small></button>
                </div>
                <p v-if="mascotLogic !== 'classic'" class="control-hint">{{ t('controls.arcsHint') }}</p>
                <div v-if="mascotLogic !== 'classic'" class="lane-choice line-choice" role="group" :aria-label="t('controls.limitGroup')">
                  <button type="button" :aria-pressed="!mascotQuickLine" @click="emit('update:mascotQuickLine', false)">{{ t('controls.limitNow') }}<small>{{ t('controls.lastSecond') }}</small></button>
                  <button type="button" :aria-pressed="mascotQuickLine" @click="emit('update:mascotQuickLine', true)">{{ t('controls.quickDrop') }}<small>{{ t('controls.afterLoud') }}</small></button>
                </div>
                <ControlSlider v-for="item in MASCOT" :key="item.key" :label="t(item.label)" :value="props[item.key]" :min="0" :max="item.max" :step="0.05" :default-value="DEFAULT_OF[item.key]" @update:value="send(item.key, $event)" />
              </section>
              <section class="controls-card" @scroll.passive="markOverflow">
                <h3>{{ t('controls.frequencies') }}<button type="button" class="section-reset" :aria-label="t('controls.restoreSection', { name: t('controls.frequencies') })" :title="t('controls.restoreSection', { name: t('controls.frequencies') })" @click="restoreSection('frequencies')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
                <FrequencyRangeControl v-for="band in BANDS" :key="band.from" :label="t(band.label)" :color="band.color" :min-value="props[band.from]" :max-value="props[band.to]" :default-min="DEFAULT_OF[band.from]" :default-max="DEFAULT_OF[band.to]" @update:min-value="send(band.from, $event)" @update:max-value="send(band.to, $event)" />
                <div class="frequency-axis" aria-hidden="true"><span>20</span><span>200</span><span>2k</span><span>20k Hz</span></div>
              </section>
            </template>

            <template v-if="kind === 'serpents'">
              <section class="controls-card card-snakes" @scroll.passive="markOverflow">
                <h3>{{ t('controls.snakes') }}<small>{{ t('controls.countOf', { count: serpentsSnakes.length, max: MAX_SNAKES }) }}</small><button type="button" class="section-reset" :aria-label="t('controls.restoreSection', { name: t('controls.snakes') })" :title="t('controls.restoreSection', { name: t('controls.snakes') })" @click="restoreSection('snakes')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
                <div class="item-chips" role="group" :aria-label="t('controls.chooseSnake')">
                  <button v-for="(item, index) in serpentsSnakes" :key="item.id" type="button" class="item-chip" :aria-pressed="index === snakeIndex" :aria-label="t('controls.snakeNumber', { number: index + 1 })" @click="snakeAt = index">{{ index + 1 }}</button>
                  <button type="button" class="item-chip add" :aria-label="t('controls.addSnake')" :title="t('controls.addSnake')" :disabled="serpentsSnakes.length >= MAX_SNAKES" @click="newSnake"><Plus :size="14" :stroke-width="2.4" aria-hidden="true" /></button>
                </div>
                <template v-if="snake">
                  <div class="item-actions">
                    <button type="button" class="control-action duplicate" :disabled="serpentsSnakes.length >= MAX_SNAKES" @click="copySnake">{{ t('controls.duplicate') }}</button>
                    <button type="button" class="control-action danger" :aria-label="t('controls.removeSnake', { number: snakeIndex + 1 })" :disabled="serpentsSnakes.length <= MIN_SNAKES" @click="dropSnake">{{ t('controls.removeAction') }}</button>
                  </div>
                  <div class="lane-choice" role="group" :aria-label="t('controls.laneOfSnake', { number: snakeIndex + 1 })">
                    <button v-for="option in LANES" :key="option.lane" type="button" :aria-pressed="snake.lane === option.lane" @click="snake.lane = option.lane">{{ t(option.label) }}<small>{{ t(option.direction) }}</small></button>
                  </div>
                  <ControlSlider v-for="item in SNAKE_SLIDERS" :key="`${snake.id}-${item.key}`" :label="t(item.label)" :aria-label="t('controls.ofSnake', { label: t(item.label), number: snakeIndex + 1 })" :value="snake[item.key]" :min="item.range[0]" :max="item.range[1]" :step="item.step" :default-value="snakeDefault?.[item.key]" @update:value="snake[item.key] = $event" />
                </template>
              </section>
              <section class="controls-card card-lights" @scroll.passive="markOverflow">
                <h3>{{ t('controls.lights') }}<small>{{ t('controls.countOf', { count: serpentsLights.length, max: MAX_LIGHTS }) }}</small><button type="button" class="section-reset" :aria-label="t('controls.restoreSection', { name: t('controls.lights') })" :title="t('controls.restoreSection', { name: t('controls.lights') })" @click="restoreSection('lights')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
                <div class="item-chips" role="group" :aria-label="t('controls.chooseLight')">
                  <button v-for="(item, index) in serpentsLights" :key="item.id" type="button" class="item-chip" :aria-pressed="index === lightIndex" :aria-label="t('controls.lightNumber', { number: index + 1 })" @click="lightAt = index">{{ index + 1 }}</button>
                  <button type="button" class="item-chip add" :aria-label="t('controls.addLight')" :title="t('controls.addLight')" :disabled="serpentsLights.length >= MAX_LIGHTS" @click="newLight"><Plus :size="14" :stroke-width="2.4" aria-hidden="true" /></button>
                </div>
                <template v-if="light">
                  <div class="item-actions">
                    <button type="button" class="control-action danger" :aria-label="t('controls.removeLight', { number: lightIndex + 1 })" :disabled="serpentsLights.length <= MIN_LIGHTS" @click="dropLight">{{ t('controls.removeAction') }}</button>
                  </div>
                  <ControlSlider v-for="item in LIGHT_SLIDERS" :key="`${light.id}-${item.key}`" :label="t(item.label)" :aria-label="t('controls.ofLight', { label: t(item.label), number: lightIndex + 1 })" :value="light[item.key]" :min="item.range[0]" :max="item.range[1]" :step="item.step" :default-value="lightDefault?.[item.key]" @update:value="light[item.key] = $event" />
                </template>
              </section>
            </template>
          </div>
        </div>
      </section>
    </div>
    <div class="drawer-tabs">
    <button type="button" class="gallery-tab" aria-controls="visualizer-gallery-body" :aria-expanded="galleryOpen" @click="setGallery(!galleryOpen)">
      <LayoutGrid v-if="!galleryOpen" :size="14" :stroke-width="2" aria-hidden="true" />
      <ChevronUp v-else :size="14" :stroke-width="2" aria-hidden="true" />
      {{ galleryOpen ? t('controls.collapse') : t('gallery.title') }}
      <ChevronDown v-if="!galleryOpen" :size="14" :stroke-width="2" aria-hidden="true" />
    </button>
    <button v-if="visible" type="button" class="controls-tab" aria-controls="visualizer-controls-body" :aria-expanded="controlsOpen && !galleryOpen" @click="toggleControls">
      <SlidersHorizontal v-if="!controlsOpen || galleryOpen" :size="14" :stroke-width="2" aria-hidden="true" />
      <ChevronUp v-else :size="14" :stroke-width="2" aria-hidden="true" />
      {{ controlsOpen && !galleryOpen ? t('controls.collapse') : t('controls.tab') }}
      <ChevronDown v-if="!controlsOpen || galleryOpen" :size="14" :stroke-width="2" aria-hidden="true" />
    </button>
    </div>
  </div>
</template>

<style scoped>
/* A drawer that comes down from the top, with its tab hanging under it. Both stay to the right, clear of the
   song's cover, title and artist. */
.visualizer-general-controls { position: absolute; top: 0; right: 24px; z-index: 4; display: flex; flex-direction: column; align-items: flex-end; width: min(860px, calc(100% - 460px)); min-width: min(440px, calc(100% - 48px)); color: var(--card-text); font-size: 12px; pointer-events: none; }
.controls-wrap { display: grid; grid-template-rows: 0fr; width: 100%; visibility: hidden; transition: grid-template-rows .28s cubic-bezier(.22, .8, .3, 1), visibility 0s .28s; }
.visualizer-general-controls.open .controls-wrap { grid-template-rows: 1fr; visibility: visible; transition: grid-template-rows .28s cubic-bezier(.22, .8, .3, 1); }
.controls-body { min-height: 0; overflow: hidden; border: solid var(--ghost-line); border-width: 0 1px; border-radius: 0 0 14px 14px; background: color-mix(in srgb, var(--stage-panel) 94%, transparent); backdrop-filter: blur(10px); pointer-events: auto; }
.visualizer-general-controls.open .controls-body { border-bottom-width: 1px; }
/* A little over half of the visualizer at most: what is being tuned stays in sight. */
.controls-panel { display: flex; flex-direction: column; max-height: calc((100dvh - 164px) * .64); }
/* The header never scrolls away. */
.controls-header { display: flex; flex: 0 0 auto; flex-wrap: wrap; align-items: center; gap: 8px 12px; padding: 10px 14px; border-bottom: 1px solid var(--ghost-line); }
.controls-header strong { font-size: 13px; }
.controls-actions { display: flex; flex-wrap: wrap; gap: 8px; margin-left: auto; }
.controls-undo { display: flex; align-items: center; gap: 8px; padding: 3px 4px 3px 10px; border-radius: 999px; color: var(--warn-text); background: var(--warn-bg); }
.undo-button { display: flex; align-items: center; gap: 5px; padding: 3px 10px; border: 0; border-radius: 999px; color: var(--warn-bg); background: var(--warn-text); font: 700 11px 'DM Sans', sans-serif; cursor: pointer; }
.spectrogram-button, .restore-button, .scope-button { padding: 5px 12px; border: 1px solid color-mix(in srgb, var(--accent-line) 50%, transparent); border-radius: 999px; color: var(--accent-ink); background: color-mix(in srgb, var(--accent-line) 8%, transparent); cursor: pointer; font: inherit; font-weight: 700; white-space: nowrap; }
.restore-button { border-color: var(--ghost-line); color: var(--card-text); background: transparent; }

/* The columns share the height; each one scrolls by itself. When they wrap on a narrow screen, the area does. */
.controls-columns { display: grid; flex: 0 1 auto; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); grid-auto-rows: minmax(150px, 100%); gap: 10px; min-height: 0; padding: 10px; overflow-y: auto; }
.controls-card { display: flex; flex-direction: column; gap: 9px; min-width: 0; min-height: 0; max-height: calc((100dvh - 164px) * .64 - 72px); padding: 0 12px 12px; overflow-y: auto; border-radius: 10px; background: var(--panel-sunken); scrollbar-width: thin; scrollbar-color: var(--control-line) transparent; }
.controls-card > * { flex: 0 0 auto; }
.controls-card.has-more { mask-image: linear-gradient(#000 calc(100% - 34px), transparent); }
/* The section's name stays while its column scrolls. */
.controls-card h3 { position: sticky; top: 0; z-index: 3; display: flex; align-items: center; gap: 8px; margin: 0; padding: 10px 0 2px; color: var(--accent-ink); background: var(--panel-sunken); font: 700 12px 'DM Sans', sans-serif; }
.controls-card h3 small { color: var(--panel-muted); font-size: 11px; font-weight: 400; }
.section-reset { display: grid; place-items: center; width: 24px; height: 24px; margin-left: auto; padding: 0; border: 0; border-radius: 6px; color: var(--panel-muted); background: transparent; cursor: pointer; }
.section-reset:hover { color: var(--strong-text); background: var(--hover-wash); }
/* With only the general ones, they sit two by two and the drawer stays short. */
.controls-card.general:only-child { display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); align-content: start; column-gap: 22px; }
.controls-card.general:only-child h3 { grid-column: 1 / -1; }
.frequency-axis { display: flex; justify-content: space-between; color: var(--panel-muted); font-size: 10px; }

.item-chips { display: flex; flex-wrap: wrap; gap: 6px; }
.item-chip { display: grid; place-items: center; width: 28px; height: 28px; padding: 0; border: 0; border-radius: 8px; color: var(--text-soft); background: var(--control-fill); font: 600 12px 'DM Sans', sans-serif; cursor: pointer; }
.item-chip[aria-pressed='true'] { color: var(--on-accent); background: var(--accent); }
.item-chip.add { color: var(--accent-ink); }
.lane-choice { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 2px; padding: 2px; border-radius: 9px; background: var(--control-fill); }
.lane-choice button { display: grid; gap: 1px; padding: 4px 2px; border: 0; border-radius: 7px; color: var(--text-soft); background: transparent; font: 600 11px 'DM Sans', sans-serif; cursor: pointer; }
.lane-choice small { color: var(--panel-muted); font-size: 10px; font-weight: 400; }
.lane-choice button[aria-pressed='true'] { color: var(--strong-text); background: var(--control-on); }
.line-choice { grid-template-columns: repeat(2, minmax(0, 1fr)); }
.control-hint { margin: 0; color: var(--panel-muted); font-size: 11px; line-height: 1.4; }
.item-actions { display: flex; gap: 8px; }
.control-action { padding: 5px 12px; border: 1px solid var(--control-line); border-radius: 999px; color: var(--card-text); background: transparent; font: 600 11px 'DM Sans', sans-serif; cursor: pointer; }
.control-action.danger { color: var(--danger-ink); }
.control-action:disabled, .item-chip:disabled { opacity: .4; cursor: not-allowed; }

.gallery-wrap { display: grid; grid-template-rows: 0fr; width: 100%; visibility: hidden; transition: grid-template-rows .28s cubic-bezier(.22, .8, .3, 1), visibility 0s .28s; }
.gallery-wrap.open { grid-template-rows: 1fr; visibility: visible; transition: grid-template-rows .28s cubic-bezier(.22, .8, .3, 1); }
.gallery-wrap.open .gallery-body { border-bottom-width: 1px; }
.gallery-panel { max-height: calc(100dvh - 220px); overflow-y: auto; }
.drawer-tabs { display: flex; gap: 8px; margin-right: 14px; }
@media (prefers-reduced-motion: reduce) { .gallery-wrap, .gallery-wrap.open { transition: none; } }
.controls-tab, .gallery-tab { display: flex; align-items: center; gap: 7px; padding: 6px 16px 8px; border: 1px solid var(--ghost-line); border-top: 0; border-radius: 0 0 14px 14px; color: var(--accent-ink); background: color-mix(in srgb, var(--stage-panel) 92%, transparent); font: 700 11px 'DM Sans', sans-serif; letter-spacing: .04em; cursor: pointer; pointer-events: auto; }
.controls-tab:focus-visible, .gallery-tab:focus-visible, .controls-body button:focus-visible { outline: 2px solid var(--accent-line); outline-offset: 2px; }
@media (prefers-reduced-motion: reduce) { .controls-wrap, .visualizer-general-controls.open .controls-wrap { transition: none; } }
</style>
