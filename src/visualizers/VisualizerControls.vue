<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, onUpdated, ref, watch } from 'vue';
import { ChevronDown, ChevronUp, Plus, RotateCcw, SlidersHorizontal, Undo2 } from '@lucide/vue';
import ControlSlider from '../components/ControlSlider.vue';
import FrequencyRangeControl from '../components/FrequencyRangeControl.vue';
import { addLight, addSnake, defaultSerpentLights, defaultSnakeLayout, LIGHT_LIMITS, MAX_LIGHTS, MAX_SNAKES, MIN_LIGHTS, MIN_SNAKES, removeLight, removeSnake, SNAKE_LIMITS, type SerpentLane } from './serpents-layout';
import { duplicateSnake, putBack } from './serpents-editing';
import { loadSharedSerpentsPreferences, serpentsLights, serpentsSnakes } from '../services/serpents-preferences';
import { createVisualizerPreferenceController, DEFAULT_VISUALIZER_CONTROLS_OPEN } from '../services/visualizer-preferences';
import { VISUALIZER_DEFAULTS as DEFAULTS } from './visualizer-defaults';
import type { MascotLogic } from './mascot-logic';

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
const GENERAL: { key: Adjustment; label: string; max: number }[] = [
  { key: 'sensitivity', label: 'Sensibilidade', max: 3 }, { key: 'smoothing', label: 'Suavização', max: 1 },
  { key: 'intensity', label: 'Intensidade', max: 2 }, { key: 'motion', label: 'Movimento', max: 2 },
];
const MASCOT: { key: Adjustment; label: string; max: number }[] = [
  { key: 'bassSensitivity', label: 'Força de aproximação', max: 3 }, { key: 'bassDistance', label: 'Distância do movimento', max: 3 },
];
const BANDS: { label: string; from: Adjustment; to: Adjustment; color: string }[] = [
  { label: 'Bass vermelho', from: 'bassMinHz', to: 'bassMaxHz', color: '#ff6159' },
  { label: 'Energia verde', from: 'energyMinHz', to: 'energyMaxHz', color: '#b9f36b' },
  { label: 'Voz roxa', from: 'voiceMinHz', to: 'voiceMaxHz', color: '#b99bff' },
  { label: 'Movimento do Mascote', from: 'motionMinHz', to: 'motionMaxHz', color: '#8fb7ff' },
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
const SECTION_NAMES: Record<Section, string> = { general: 'Geral', mascot: 'Mascote', frequencies: 'Frequências', snakes: 'Cobras', lights: 'Luzes' };
function resetSection(section: Section): () => void {
  if (section === 'general') return resetValues(GENERAL.map((item) => item.key));
  if (section === 'mascot') return resetValues(MASCOT.map((item) => item.key));
  if (section === 'frequencies') return resetValues(BANDS.flatMap((band) => [band.from, band.to]));
  return section === 'snakes' ? resetSnakes() : resetLights();
}
function restoreSection(section: Section) {
  offerUndo(`${SECTION_NAMES[section]}: padrão restaurado`, resetSection(section));
}
/** Everything the drawer shows. The general ones are shared by every visualizer. */
function restoreDefaults() {
  const shown: Section[] = props.kind === 'mascot' ? ['general', 'mascot', 'frequencies'] : props.kind === 'serpents' ? ['general', 'snakes', 'lights'] : ['general'];
  const back = shown.map(resetSection);
  offerUndo('Padrão restaurado', () => back.forEach((run) => run()));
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
  { key: 'x', label: 'Posição X', range: SNAKE_LIMITS.x, step: 0.25 }, { key: 'z', label: 'Profundidade', range: SNAKE_LIMITS.z, step: 0.25 },
  { key: 'scale', label: 'Escala', range: SNAKE_LIMITS.scale, step: 0.05 }, { key: 'phase', label: 'Fase', range: [0, 6.28] as const, step: 0.1 },
] as const;
const LIGHT_SLIDERS = [
  { key: 'x', label: 'Posição X', range: LIGHT_LIMITS.x, step: 0.5 }, { key: 'y', label: 'Posição Y', range: LIGHT_LIMITS.y, step: 0.5 },
  { key: 'z', label: 'Profundidade Z', range: LIGHT_LIMITS.z, step: 0.5 },
] as const;
const LANES: { lane: SerpentLane; label: string; direction: string }[] = [
  { lane: 'left', label: 'Esquerda', direction: 'sobe' }, { lane: 'center', label: 'Centro', direction: 'desce' }, { lane: 'right', label: 'Direita', direction: 'sobe' },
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
  offerUndo(`Cobra ${at + 1} removida`, () => { serpentsSnakes.value = putBack(serpentsSnakes.value, kept, at); snakeAt.value = at; });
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
  offerUndo(`Luz ${at + 1} removida`, () => { serpentsLights.value = putBack(serpentsLights.value, kept, at); lightAt.value = at; });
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

function setOpen(open: boolean) {
  if (controlsOpen.value === open) return;
  controlsOpen.value = open;
  void preferenceController.set(open);
}

const root = ref<HTMLElement | null>(null);
function onKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape' || event.defaultPrevented || !controlsOpen.value || !props.visible) return;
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
  <div v-if="visible" ref="root" :class="['visualizer-general-controls', { open: controlsOpen }]">
    <div class="controls-wrap" :inert="!controlsOpen || undefined" @transitionend="markOverflow">
      <section id="visualizer-controls-body" class="controls-body" aria-label="Controles do visualizador">
        <div class="controls-panel">
          <header class="controls-header">
            <strong>Controles do visualizador</strong>
            <span v-if="undo" class="controls-undo" role="status">{{ undo.text }}<button type="button" class="undo-button" @click="takeBack"><Undo2 :size="13" :stroke-width="2.2" aria-hidden="true" />Desfazer</button></span>
            <span class="controls-actions">
              <button v-if="kind === 'mascot'" type="button" class="scope-button" :aria-pressed="mascotScope" @click="emit('update:mascotScope', !mascotScope)">{{ mascotScope ? 'Esconder gráfico' : 'Gráfico das frequências' }}</button>
              <button type="button" class="spectrogram-button" :aria-pressed="spectrogramOpen" @click="openSpectrogram">{{ spectrogramOpen ? 'Voltar para visualizer' : 'Abrir espectrograma' }}</button>
              <button type="button" class="restore-button" title="Volta os ajustes desta gaveta ao padrão. Os de Geral valem para todos os visualizadores." @click="restoreDefaults">Restaurar padrão</button>
            </span>
          </header>

          <div class="controls-columns">
            <section class="controls-card general" @scroll.passive="markOverflow">
              <h3>Geral<button type="button" class="section-reset" aria-label="Restaurar Geral" title="Restaurar Geral (vale para todos os visualizadores)" @click="restoreSection('general')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
              <ControlSlider v-for="item in GENERAL" :key="item.key" :label="item.label" :value="props[item.key]" :min="0" :max="item.max" :step="0.05" :default-value="DEFAULT_OF[item.key]" @update:value="send(item.key, $event)" />
            </section>

            <template v-if="kind === 'mascot'">
              <section class="controls-card" @scroll.passive="markOverflow">
                <h3>Mascote<button type="button" class="section-reset" aria-label="Restaurar Mascote" title="Restaurar Mascote" @click="restoreSection('mascot')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
                <div class="lane-choice logic-choice" role="group" aria-label="Lógica do mascote">
                  <button type="button" :aria-pressed="mascotLogic === 'classic'" @click="emit('update:mascotLogic', 'classic')">Clássico</button>
                  <button type="button" :aria-pressed="mascotLogic === 'onset'" @click="emit('update:mascotLogic', 'onset')">Novo<small>padrão</small></button>
                  <button type="button" :aria-pressed="mascotLogic === 'flow'" @click="emit('update:mascotLogic', 'flow')">Direto<small>sem limite</small></button>
                </div>
                <p v-if="mascotLogic !== 'classic'" class="control-hint">Os arcos e o gráfico ouvem as faixas de Frequências: Bass (vermelho), Voz (roxo) e Energia (verde).</p>
                <div v-if="mascotLogic !== 'classic'" class="lane-choice line-choice" role="group" aria-label="Limite dos disparos">
                  <button type="button" :aria-pressed="!mascotQuickLine" @click="emit('update:mascotQuickLine', false)">Limite atual<small>último 1 s</small></button>
                  <button type="button" :aria-pressed="mascotQuickLine" @click="emit('update:mascotQuickLine', true)">Descida rápida<small>após trecho forte</small></button>
                </div>
                <ControlSlider v-for="item in MASCOT" :key="item.key" :label="item.label" :value="props[item.key]" :min="0" :max="item.max" :step="0.05" :default-value="DEFAULT_OF[item.key]" @update:value="send(item.key, $event)" />
              </section>
              <section class="controls-card" @scroll.passive="markOverflow">
                <h3>Frequências<button type="button" class="section-reset" aria-label="Restaurar Frequências" title="Restaurar Frequências" @click="restoreSection('frequencies')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
                <FrequencyRangeControl v-for="band in BANDS" :key="band.from" :label="band.label" :color="band.color" :min-value="props[band.from]" :max-value="props[band.to]" :default-min="DEFAULT_OF[band.from]" :default-max="DEFAULT_OF[band.to]" @update:min-value="send(band.from, $event)" @update:max-value="send(band.to, $event)" />
                <div class="frequency-axis" aria-hidden="true"><span>20</span><span>200</span><span>2k</span><span>20k Hz</span></div>
              </section>
            </template>

            <template v-if="kind === 'serpents'">
              <section class="controls-card card-snakes" @scroll.passive="markOverflow">
                <h3>Cobras<small>{{ serpentsSnakes.length }} de {{ MAX_SNAKES }}</small><button type="button" class="section-reset" aria-label="Restaurar Cobras" title="Restaurar Cobras" @click="restoreSection('snakes')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
                <div class="item-chips" role="group" aria-label="Escolher a cobra">
                  <button v-for="(item, index) in serpentsSnakes" :key="item.id" type="button" class="item-chip" :aria-pressed="index === snakeIndex" :aria-label="`Cobra ${index + 1}`" @click="snakeAt = index">{{ index + 1 }}</button>
                  <button type="button" class="item-chip add" aria-label="Adicionar cobra" title="Adicionar cobra" :disabled="serpentsSnakes.length >= MAX_SNAKES" @click="newSnake"><Plus :size="14" :stroke-width="2.4" aria-hidden="true" /></button>
                </div>
                <template v-if="snake">
                  <div class="item-actions">
                    <button type="button" class="control-action duplicate" :disabled="serpentsSnakes.length >= MAX_SNAKES" @click="copySnake">Duplicar</button>
                    <button type="button" class="control-action danger" :aria-label="`Remover cobra ${snakeIndex + 1}`" :disabled="serpentsSnakes.length <= MIN_SNAKES" @click="dropSnake">Remover</button>
                  </div>
                  <div class="lane-choice" role="group" :aria-label="`Faixa e direção da cobra ${snakeIndex + 1}`">
                    <button v-for="option in LANES" :key="option.lane" type="button" :aria-pressed="snake.lane === option.lane" @click="snake.lane = option.lane">{{ option.label }}<small>{{ option.direction }}</small></button>
                  </div>
                  <ControlSlider v-for="item in SNAKE_SLIDERS" :key="`${snake.id}-${item.key}`" :label="item.label" :aria-label="`${item.label} da cobra ${snakeIndex + 1}`" :value="snake[item.key]" :min="item.range[0]" :max="item.range[1]" :step="item.step" :default-value="snakeDefault?.[item.key]" @update:value="snake[item.key] = $event" />
                </template>
              </section>
              <section class="controls-card card-lights" @scroll.passive="markOverflow">
                <h3>Luzes<small>{{ serpentsLights.length }} de {{ MAX_LIGHTS }}</small><button type="button" class="section-reset" aria-label="Restaurar Luzes" title="Restaurar Luzes" @click="restoreSection('lights')"><RotateCcw :size="13" :stroke-width="2.2" aria-hidden="true" /></button></h3>
                <div class="item-chips" role="group" aria-label="Escolher a luz">
                  <button v-for="(item, index) in serpentsLights" :key="item.id" type="button" class="item-chip" :aria-pressed="index === lightIndex" :aria-label="`Luz ${index + 1}`" @click="lightAt = index">{{ index + 1 }}</button>
                  <button type="button" class="item-chip add" aria-label="Adicionar luz-chave" title="Adicionar luz-chave" :disabled="serpentsLights.length >= MAX_LIGHTS" @click="newLight"><Plus :size="14" :stroke-width="2.4" aria-hidden="true" /></button>
                </div>
                <template v-if="light">
                  <div class="item-actions">
                    <button type="button" class="control-action danger" :aria-label="`Remover luz ${lightIndex + 1}`" :disabled="serpentsLights.length <= MIN_LIGHTS" @click="dropLight">Remover</button>
                  </div>
                  <ControlSlider v-for="item in LIGHT_SLIDERS" :key="`${light.id}-${item.key}`" :label="item.label" :aria-label="`${item.label} da luz ${lightIndex + 1}`" :value="light[item.key]" :min="item.range[0]" :max="item.range[1]" :step="item.step" :default-value="lightDefault?.[item.key]" @update:value="light[item.key] = $event" />
                </template>
              </section>
            </template>
          </div>
        </div>
      </section>
    </div>
    <button type="button" class="controls-tab" aria-controls="visualizer-controls-body" :aria-expanded="controlsOpen" @click="setOpen(!controlsOpen)">
      <SlidersHorizontal v-if="!controlsOpen" :size="14" :stroke-width="2" aria-hidden="true" />
      <ChevronUp v-else :size="14" :stroke-width="2" aria-hidden="true" />
      {{ controlsOpen ? 'Recolher' : 'Controles' }}
      <ChevronDown v-if="!controlsOpen" :size="14" :stroke-width="2" aria-hidden="true" />
    </button>
  </div>
</template>

<style scoped>
/* A drawer that comes down from the top, with its tab hanging under it. Both stay to the right, clear of the
   song's cover, title and artist. */
.visualizer-general-controls { position: absolute; top: 0; right: 24px; z-index: 4; display: flex; flex-direction: column; align-items: flex-end; width: min(860px, calc(100% - 460px)); min-width: min(440px, calc(100% - 48px)); color: rgba(255, 255, 255, .82); font-size: 12px; pointer-events: none; }
.controls-wrap { display: grid; grid-template-rows: 0fr; width: 100%; visibility: hidden; transition: grid-template-rows .28s cubic-bezier(.22, .8, .3, 1), visibility 0s .28s; }
.visualizer-general-controls.open .controls-wrap { grid-template-rows: 1fr; visibility: visible; transition: grid-template-rows .28s cubic-bezier(.22, .8, .3, 1); }
.controls-body { min-height: 0; overflow: hidden; border: solid rgba(255, 255, 255, .14); border-width: 0 1px; border-radius: 0 0 14px 14px; background: rgba(18, 22, 30, .94); backdrop-filter: blur(10px); pointer-events: auto; }
.visualizer-general-controls.open .controls-body { border-bottom-width: 1px; }
/* A little over half of the visualizer at most: what is being tuned stays in sight. */
.controls-panel { display: flex; flex-direction: column; max-height: calc((100dvh - 164px) * .64); }
/* The header never scrolls away. */
.controls-header { display: flex; flex: 0 0 auto; flex-wrap: wrap; align-items: center; gap: 8px 12px; padding: 10px 14px; border-bottom: 1px solid rgba(255, 255, 255, .1); }
.controls-header strong { font-size: 13px; }
.controls-actions { display: flex; flex-wrap: wrap; gap: 8px; margin-left: auto; }
.controls-undo { display: flex; align-items: center; gap: 8px; padding: 3px 4px 3px 10px; border-radius: 999px; color: #ffe3a1; background: #3a2f12; }
.undo-button { display: flex; align-items: center; gap: 5px; padding: 3px 10px; border: 0; border-radius: 999px; color: #10130e; background: #ffd978; font: 700 11px 'DM Sans', sans-serif; cursor: pointer; }
.spectrogram-button, .restore-button, .scope-button { padding: 5px 12px; border: 1px solid rgba(185, 243, 107, .5); border-radius: 999px; color: #b9f36b; background: rgba(185, 243, 107, .08); cursor: pointer; font: inherit; font-weight: 700; white-space: nowrap; }
.restore-button { border-color: rgba(255, 255, 255, .22); color: rgba(255, 255, 255, .82); background: transparent; }

/* The columns share the height; each one scrolls by itself. When they wrap on a narrow screen, the area does. */
.controls-columns { display: grid; flex: 0 1 auto; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); grid-auto-rows: minmax(150px, 100%); gap: 10px; min-height: 0; padding: 10px; overflow-y: auto; }
.controls-card { display: flex; flex-direction: column; gap: 9px; min-width: 0; min-height: 0; max-height: calc((100dvh - 164px) * .64 - 72px); padding: 0 12px 12px; overflow-y: auto; border-radius: 10px; background: #0c0f16; scrollbar-width: thin; scrollbar-color: #3a4353 transparent; }
.controls-card > * { flex: 0 0 auto; }
.controls-card.has-more { mask-image: linear-gradient(#000 calc(100% - 34px), transparent); }
/* The section's name stays while its column scrolls. */
.controls-card h3 { position: sticky; top: 0; z-index: 3; display: flex; align-items: center; gap: 8px; margin: 0; padding: 10px 0 2px; color: #b9f36b; background: #0c0f16; font: 700 12px 'DM Sans', sans-serif; }
.controls-card h3 small { color: #9aa3b2; font-size: 11px; font-weight: 400; }
.section-reset { display: grid; place-items: center; width: 24px; height: 24px; margin-left: auto; padding: 0; border: 0; border-radius: 6px; color: #9aa3b2; background: transparent; cursor: pointer; }
.section-reset:hover { color: #eef2f7; background: #ffffff14; }
/* With only the general ones, they sit two by two and the drawer stays short. */
.controls-card.general:only-child { display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); align-content: start; column-gap: 22px; }
.controls-card.general:only-child h3 { grid-column: 1 / -1; }
.frequency-axis { display: flex; justify-content: space-between; color: #6f788a; font-size: 10px; }

.item-chips { display: flex; flex-wrap: wrap; gap: 6px; }
.item-chip { display: grid; place-items: center; width: 28px; height: 28px; padding: 0; border: 0; border-radius: 8px; color: #c4cad6; background: #1c212b; font: 600 12px 'DM Sans', sans-serif; cursor: pointer; }
.item-chip[aria-pressed='true'] { color: #10130e; background: #b9f36b; }
.item-chip.add { color: #b9f36b; }
.lane-choice { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 2px; padding: 2px; border-radius: 9px; background: #1c212b; }
.lane-choice button { display: grid; gap: 1px; padding: 4px 2px; border: 0; border-radius: 7px; color: #c4cad6; background: transparent; font: 600 11px 'DM Sans', sans-serif; cursor: pointer; }
.lane-choice small { color: #8d95a5; font-size: 10px; font-weight: 400; }
.lane-choice button[aria-pressed='true'] { color: #fff; background: #3a4353; }
.line-choice { grid-template-columns: repeat(2, minmax(0, 1fr)); }
.control-hint { margin: 0; color: #8d95a5; font-size: 11px; line-height: 1.4; }
.item-actions { display: flex; gap: 8px; }
.control-action { padding: 5px 12px; border: 1px solid #3a4151; border-radius: 999px; color: #dce2ec; background: transparent; font: 600 11px 'DM Sans', sans-serif; cursor: pointer; }
.control-action.danger { color: #ffb4a8; }
.control-action:disabled, .item-chip:disabled { opacity: .4; cursor: not-allowed; }

.controls-tab { display: flex; align-items: center; gap: 7px; margin-right: 14px; padding: 6px 16px 8px; border: 1px solid rgba(255, 255, 255, .14); border-top: 0; border-radius: 0 0 14px 14px; color: #b9f36b; background: rgba(28, 33, 43, .92); font: 700 11px 'DM Sans', sans-serif; letter-spacing: .04em; cursor: pointer; pointer-events: auto; }
.controls-tab:focus-visible, .controls-body button:focus-visible { outline: 2px solid #b9f36b; outline-offset: 2px; }
@media (prefers-reduced-motion: reduce) { .controls-wrap, .visualizer-general-controls.open .controls-wrap { transition: none; } }
</style>
