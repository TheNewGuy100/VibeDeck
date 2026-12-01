<script setup lang="ts">
/**
 * What the attack detector saw in the last seconds, one lane per range: how much the sound rose, the line it had
 * to pass and the hits that counted. "Congelar" holds the picture, to look at a beat that was just missed.
 */
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { googleSyncService } from '../services/google-sync';
import { shortHz } from '../services/log-scale';
import { appendFrames, laneCeiling, SCOPE_FRAMES } from './onset-scope';
import type { OnsetFrame } from './mascot-onset-response';

/** `ranges`: the Hz of each lane, as set in the controls. `line`: shows the limit and the hits that passed it; without it, only the curves. */
const props = withDefaults(defineProps<{ active: boolean; ranges: [number, number][]; line?: boolean }>(), { line: true });
watch(() => [props.line, String(props.ranges)], () => draw());

const LANES = [
  { name: 'Bass', color: '#ff5f55' },
  { name: 'Voz', color: '#c1a6ff' },
  { name: 'Energia', color: '#b9f36b' },
];
const POLL_MS = 50;

const canvas = ref<HTMLCanvasElement>();
const frozen = ref(false);
let frames: OnsetFrame[] = [];
let pending = false;
let timer: number | undefined;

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
  LANES.forEach(({ name: role, color }, row) => {
    const [low, high] = props.ranges[row] ?? [0, 0];
    const name = `${role} ${shortHz(low)}–${shortHz(high)} Hz`;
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
    if (props.line) curve(frames.map((frame) => frame.threshold[row] ?? 0), '#8d95a5', [4, 3]);
    curve(frames.map((frame) => frame.rise[row] ?? 0), color, []);
    context.setLineDash([]);
    context.font = '600 10px "DM Sans", sans-serif';
    context.fillStyle = '#dce2ec';
    context.fillText(props.line ? `${name} · ${frames.filter((frame) => frame.hit[row]).length} disparos` : name, 6, lane * row + 11);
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
});
onBeforeUnmount(() => window.clearInterval(timer));
</script>

<template>
  <figure class="onset-scope" aria-label="Gráfico das frequências">
    <figcaption>
      <span><b class="line" />quanto subiu <template v-if="line"><b class="line limit" />limite <b class="mark" />disparo </template>· últimos 6 s</span>
      <button type="button" :aria-pressed="frozen" @click="frozen = !frozen">{{ frozen ? 'Continuar' : 'Congelar' }}</button>
    </figcaption>
    <canvas ref="canvas" aria-hidden="true" />
  </figure>
</template>

<style scoped>
.onset-scope { position: absolute; bottom: 12px; left: 50%; z-index: 3; width: min(760px, calc(100% - 300px)); min-width: min(380px, calc(100% - 24px)); margin: 0; padding: 8px 10px; transform: translateX(-50%); border: 1px solid rgba(255, 255, 255, .14); border-radius: 12px; color: #9aa3b2; background: rgba(10, 13, 19, .92); font-size: 11px; pointer-events: auto; }
.onset-scope figcaption { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-bottom: 4px; }
.onset-scope figcaption span { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
.line { display: inline-block; width: 16px; border-top: 2px solid #dce2ec; }
.line.limit { border-top: 2px dashed #8d95a5; }
.mark { display: inline-block; width: 4px; height: 11px; background: #dce2ec66; }
.onset-scope button { padding: 4px 12px; border: 1px solid #3a4151; border-radius: 999px; color: #dce2ec; background: transparent; font: 600 11px 'DM Sans', sans-serif; cursor: pointer; }
.onset-scope button[aria-pressed='true'] { border-color: #ffd978; color: #10130e; background: #ffd978; }
.onset-scope canvas { display: block; width: 100%; height: 180px; }
</style>
