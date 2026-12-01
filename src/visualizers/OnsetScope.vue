<script setup lang="ts">
/**
 * What the attack detector saw in the last seconds, one lane per range: how much the sound rose, the line it had
 * to pass and the hits that counted. "Congelar" holds the picture, to look at a beat that was just missed.
 */
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { googleSyncService } from '../services/google-sync';
import { shortHz } from '../services/log-scale';
import { onThemeChange, rgb, visualizerPalette } from './visualizer-palette';
import { currentLocale, t, tn } from '../i18n/current';
import { appendFrames, laneCeiling, SCOPE_FRAMES } from './onset-scope';
import type { OnsetFrame } from './mascot-onset-response';

/** `ranges`: the Hz of each lane, as set in the controls. `line`: shows the limit and the hits that passed it; without it, only the curves. */
const props = withDefaults(defineProps<{ active: boolean; ranges: [number, number][]; line?: boolean }>(), { line: true });
watch(() => [props.line, String(props.ranges), currentLocale.value], () => draw());

const LANES = [
  { name: 'arcs.bass' },
  { name: 'arcs.voice' },
  { name: 'arcs.energy' },
] as const;
const POLL_MS = 50;

const canvas = ref<HTMLCanvasElement>();
const frozen = ref(false);
let frames: OnsetFrame[] = [];
let pending = false;
let timer: number | undefined;
let stopThemeWatch: (() => void) | undefined;

function draw() {
  const element = canvas.value;
  const context = element?.getContext('2d');
  if (!element || !context) return;
  const ratio = Math.min(2, window.devicePixelRatio || 1);
  const width = element.clientWidth;
  const height = element.clientHeight;
  element.width = width * ratio;
  element.height = height * ratio;
  context.scale(ratio, ratio);
  const lane = height / LANES.length;
  const step = width / SCOPE_FRAMES;
  // The newest frame sits at the right edge.
  const x = (index: number) => width - (frames.length - 1 - index) * step;
  const palette = visualizerPalette();
  LANES.forEach(({ name: role }, row) => {
    const color = rgb(palette.arcs[row]!);
    const [low, high] = props.ranges[row] ?? [0, 0];
    const name = `${t(role)} ${shortHz(low)}–${shortHz(high)} Hz`;
    const bottom = lane * (row + 1) - 3;
    const ceiling = laneCeiling(frames, row);
    const y = (value: number) => bottom - Math.min(1, value / ceiling) * (lane - 18);
    context.fillStyle = color;
    context.globalAlpha = 0.28;
    frames.forEach((frame, index) => { if (props.line && frame.hit[row]) context.fillRect(x(index) - 1.5, bottom - lane + 18, 3, lane - 18); });
    context.globalAlpha = 1;
    const curve = (values: number[], stroke: string, dash: number[]) => {
      context.strokeStyle = stroke;
      context.lineWidth = 1.25;
      context.setLineDash(dash);
      context.beginPath();
      values.forEach((value, index) => (index ? context.lineTo(x(index), y(value)) : context.moveTo(x(index), y(value))));
      context.stroke();
    };
    if (props.line) curve(frames.map((frame) => frame.threshold[row] ?? 0), palette.line, [4, 3]);
    curve(frames.map((frame) => frame.rise[row] ?? 0), color, []);
    context.setLineDash([]);
    context.font = '600 10px "DM Sans", sans-serif';
    context.fillStyle = palette.text;
    context.fillText(props.line ? tn('scope.hits', frames.filter((frame) => frame.hit[row]).length, { name }) : name, 6, lane * row + 11);
  });
}

async function poll() {
  if (frozen.value || pending || !props.active) return;
  pending = true;
  try {
    const fresh = await googleSyncService.getAudioOnsetTrace(frames[frames.length - 1]?.frame ?? 0);
    if (!frozen.value && Array.isArray(fresh) && fresh.length) {
      frames = appendFrames(frames, fresh);
      draw();
    }
  } catch {
    // The graph is a tuning aid and must not disturb playback.
  } finally {
    pending = false;
  }
}

onMounted(() => {
  timer = window.setInterval(() => void poll(), POLL_MS);
  draw();
  stopThemeWatch = onThemeChange(() => draw());
});
onBeforeUnmount(() => {
  window.clearInterval(timer);
  stopThemeWatch?.();
});
</script>

<template>
  <figure class="onset-scope" :aria-label="t('scope.label')">
    <figcaption>
      <span><b class="line" />{{ t('scope.rise') }} <template v-if="line"><b class="line limit" />{{ t('scope.limit') }} <b class="mark" />{{ t('scope.hit') }} </template>{{ t('scope.window') }}</span>
      <button type="button" :aria-pressed="frozen" @click="frozen = !frozen">{{ t(frozen ? 'scope.resume' : 'scope.freeze') }}</button>
    </figcaption>
    <canvas ref="canvas" aria-hidden="true" />
  </figure>
</template>

<style scoped>
.onset-scope { position: absolute; bottom: 12px; left: 50%; z-index: 3; width: min(760px, calc(100% - 300px)); min-width: min(380px, calc(100% - 24px)); margin: 0; padding: 8px 10px; transform: translateX(-50%); border: 1px solid var(--ghost-line); border-radius: 12px; color: var(--panel-muted); background: color-mix(in srgb, var(--stage-panel) 92%, transparent); font-size: 11px; pointer-events: auto; }
.onset-scope figcaption { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-bottom: 4px; }
.onset-scope figcaption span { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
.line { display: inline-block; width: 16px; border-top: 2px solid var(--card-text); }
.line.limit { border-top: 2px dashed var(--panel-muted); }
.mark { display: inline-block; width: 4px; height: 11px; background: color-mix(in srgb, var(--card-text) 40%, transparent); }
.onset-scope button { padding: 4px 12px; border: 1px solid var(--control-line); border-radius: 999px; color: var(--card-text); background: transparent; font: 600 11px 'DM Sans', sans-serif; cursor: pointer; }
.onset-scope button[aria-pressed='true'] { border-color: var(--warn-ink); color: var(--warn-bg); background: var(--warn-text); }
.onset-scope canvas { display: block; width: 100%; height: 180px; }
</style>
