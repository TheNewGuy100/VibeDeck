<script setup lang="ts" generic="T">
/**
 * Draws only the rows near the screen; empty gaps stand in for the others. Use it for any list that can grow
 * to hundreds of items.
 *
 * Rules for the caller:
 * - the default slot renders exactly one element per item (it is measured, so rows may differ in height);
 * - rows space themselves with padding or borders, not with vertical margins;
 * - state of a row comes from props and bindings, never from DOM edits: rows are created while scrolling;
 * - to show a row that may be off screen, call `scrollToIndex` instead of looking for it in the DOM.
 *
 * The scrolling element may be any ancestor (the list's box on desktop and TV, the page on mobile).
 */
import { computed, nextTick, onBeforeUnmount, onMounted, onUpdated, ref, shallowRef, watch } from 'vue';
import { rowOffsets, visibleRange, windowEntries, type RowRange } from '../services/virtual-window';

const props = withDefaults(defineProps<{
  items: readonly T[];
  itemKey: (item: T, index: number) => string;
  /** Height used for rows not measured yet. */
  estimatedHeight?: number;
  /** Rows kept ready beyond each edge. The TV remote moves among rendered rows, so keep several. */
  overscan?: number;
  /** Shorter lists are rendered whole. */
  threshold?: number;
  /** Rows that stay rendered even off screen (the playing one, for instance). */
  keep?: number[];
}>(), { estimatedHeight: 64, overscan: 8, threshold: 60, keep: () => [] });

defineSlots<{ default(slot: { item: T; index: number }): unknown }>();

const host = ref<HTMLElement | null>(null);
const virtual = computed(() => props.items.length > props.threshold);
const range = shallowRef<RowRange>({ start: 0, end: props.threshold });
const focusedKey = ref<string | null>(null);
const revealIndex = ref(-1);
const measured = new Map<string, number>();
const measureVersion = ref(0);
let measuredTotal = 0;

const keys = computed(() => props.items.map((item, index) => props.itemKey(item, index)));
const offsets = computed(() => {
  void measureVersion.value;
  const estimate = measured.size ? measuredTotal / measured.size : props.estimatedHeight;
  return rowOffsets(props.items.length, (index) => measured.get(keys.value[index]!) ?? estimate);
});
const entries = computed(() => {
  if (!virtual.value) return props.items.map((_, index) => ({ kind: 'row' as const, index }));
  const focused = focusedKey.value === null ? -1 : keys.value.indexOf(focusedKey.value);
  return windowEntries(offsets.value, range.value, [...props.keep, focused, revealIndex.value]);
});

/** The vertical slice of the screen where the list can be seen: the window cut by every clipping ancestor. */
function clipBox(element: HTMLElement) {
  let top = 0;
  let bottom = window.innerHeight;
  for (let parent = element.parentElement; parent && parent !== document.documentElement; parent = parent.parentElement) {
    if (!/auto|scroll|hidden|clip/.test(getComputedStyle(parent).overflowY)) continue;
    const box = parent.getBoundingClientRect();
    if (box.height <= 0) continue;
    top = Math.max(top, box.top);
    bottom = Math.min(bottom, box.bottom);
  }
  return { top, bottom };
}

function updateRange() {
  const element = host.value;
  if (!element || !virtual.value) return;
  const origin = element.getBoundingClientRect().top;
  const clip = clipBox(element);
  const next = visibleRange(offsets.value, clip.top - origin, clip.bottom - origin, props.overscan);
  if (next.start !== range.value.start || next.end !== range.value.end) range.value = next;
}

let frame = 0;
function schedule() {
  if (frame || !virtual.value) return;
  frame = requestAnimationFrame(() => { frame = 0; updateRange(); });
}

/** The rendered rows, paired with their indices (both are in list order). */
function renderedRows(): Array<{ element: HTMLElement; index: number }> {
  const elements = Array.from(host.value?.children ?? []).filter((child): child is HTMLElement => !child.classList.contains('virtual-gap'));
  const indices = entries.value.flatMap((entry) => (entry.kind === 'row' ? [entry.index] : []));
  return elements.length === indices.length ? elements.map((element, at) => ({ element, index: indices[at]! })) : [];
}

function measure() {
  if (!virtual.value) return;
  let changed = false;
  for (const { element, index } of renderedRows()) {
    const height = element.getBoundingClientRect().height;
    const key = keys.value[index]!;
    const known = measured.get(key);
    // 0 means hidden: keep what was known.
    if (height <= 0 || (known !== undefined && Math.abs(known - height) < 0.5)) continue;
    measuredTotal += height - (known ?? 0);
    measured.set(key, height);
    changed = true;
  }
  if (changed) measureVersion.value++;
}

// The focused row stays rendered, also after focus leaves (a context menu returns to it).
function handleFocus(event: FocusEvent) {
  const row = renderedRows().find(({ element }) => element.contains(event.target as Node));
  if (row) focusedKey.value = keys.value[row.index]!;
}

/** Renders the row, if it is not yet, and scrolls it into view. */
async function scrollToIndex(index: number, block: ScrollLogicalPosition = 'nearest') {
  if (index < 0 || index >= props.items.length) return;
  revealIndex.value = index;
  await nextTick();
  renderedRows().find((row) => row.index === index)?.element.scrollIntoView?.({ block });
  schedule();
}
defineExpose({ scrollToIndex });

let resizeObserver: ResizeObserver | undefined;
onMounted(() => {
  // Capture: scroll events do not bubble, and the scrolling element depends on the layout.
  document.addEventListener('scroll', schedule, { capture: true, passive: true });
  window.addEventListener('resize', schedule);
  if (typeof ResizeObserver !== 'undefined' && host.value) {
    // Also fires when a hidden list is shown.
    resizeObserver = new ResizeObserver(() => { measure(); schedule(); });
    resizeObserver.observe(host.value);
  }
  measure();
  updateRange();
});
onUpdated(() => { measure(); schedule(); });
watch(() => props.items, () => { revealIndex.value = -1; schedule(); });
onBeforeUnmount(() => {
  document.removeEventListener('scroll', schedule, { capture: true });
  window.removeEventListener('resize', schedule);
  resizeObserver?.disconnect();
  if (frame) cancelAnimationFrame(frame);
});
</script>

<template>
  <div ref="host" class="virtual-list" role="presentation" @focusin="handleFocus">
    <template v-for="entry in entries" :key="entry.kind === 'row' ? keys[entry.index] : `gap:${entry.before === items.length ? 'end' : keys[entry.before]}`">
      <slot v-if="entry.kind === 'row'" :item="items[entry.index]!" :index="entry.index" />
      <div v-else class="virtual-gap" aria-hidden="true" :style="{ height: `${entry.height}px` }"></div>
    </template>
  </div>
</template>

<style>
/* The list keeps the scroll position itself: the browser's anchoring would fight the changing gaps. */
.virtual-list { overflow-anchor: none; }
</style>
