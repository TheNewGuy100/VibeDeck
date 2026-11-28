<script setup lang="ts">
/**
 * Text kept on one line. When it does not fit, it slides slowly to its end and back, resting at both ends.
 * Only `transform` moves (see "Animações contínuas" in docs/ui.md). With reduced motion it ends in an ellipsis.
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';

const props = withDefaults(defineProps<{
  text: string;
  /** Pixels per second while sliding. */
  speed?: number;
}>(), { speed: 32 });

/** Share of each pass spent moving: the rest is the pause at the two ends (see the keyframes). */
const MOVING_SHARE = 0.76;

const outer = ref<HTMLElement | null>(null);
const inner = ref<HTMLElement | null>(null);
const shift = ref(0);
const motion = computed(() => (shift.value > 0
  ? { '--marquee-shift': `${-shift.value}px`, '--marquee-time': `${Math.max(3, shift.value / props.speed / MOVING_SHARE).toFixed(1)}s` }
  : undefined));

function measure() {
  if (!outer.value || !inner.value) return;
  const over = Math.ceil(inner.value.scrollWidth - outer.value.clientWidth);
  shift.value = over > 1 ? over : 0;
}

let observer: ResizeObserver | undefined;
onMounted(() => {
  if (typeof ResizeObserver !== 'undefined' && outer.value && inner.value) {
    observer = new ResizeObserver(measure);
    observer.observe(outer.value);
    // The text's own width changes when the web font arrives.
    observer.observe(inner.value);
  }
  measure();
});
onBeforeUnmount(() => observer?.disconnect());
watch(() => props.text, () => { shift.value = 0; void nextTick(measure); });
</script>

<template>
  <span ref="outer" :class="['marquee', { 'marquee-moving': shift > 0 }]" :title="text">
    <!-- The key restarts the slide from the beginning for each new text. -->
    <span ref="inner" :key="text" class="marquee-text" :style="motion">{{ text }}</span>
  </span>
</template>

<style>
.marquee { display: block; max-width: 100%; overflow: hidden; white-space: nowrap; }
.marquee-text { display: inline-block; vertical-align: top; }
.marquee-moving .marquee-text { animation: marquee-slide var(--marquee-time) linear infinite alternate; }
@keyframes marquee-slide {
  0%, 12% { transform: translateX(0); }
  88%, 100% { transform: translateX(var(--marquee-shift)); }
}
@media (prefers-reduced-motion: reduce) {
  .marquee { text-overflow: ellipsis; }
  .marquee-text { display: inline; }
  .marquee-moving .marquee-text { animation: none; }
}
</style>
