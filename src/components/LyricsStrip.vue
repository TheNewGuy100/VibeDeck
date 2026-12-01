<script setup lang="ts">
/** Phone, visualizer-only mode: the line being sung and the next one, over the visualizer. A tap opens the screen. */
import { computed } from 'vue';
import { activeLineIndex, lyricsStore } from '../services/lyrics';

const props = defineProps<{ positionMs: number; label: string }>();
const emit = defineEmits<{ open: [] }>();

const { lyrics, offsetMs } = lyricsStore;
const shown = computed(() => {
  if (lyrics.value?.status !== 'synced') return null;
  const lines = lyrics.value.lines;
  const at = activeLineIndex(lines, props.positionMs, offsetMs.value);
  // Before the first line there is only what comes next.
  return { current: at >= 0 ? lines[at]!.text || '♪' : '♪', next: lines[at + 1]?.text ?? '' };
});
</script>

<template>
  <button v-if="shown" class="lyrics-strip" type="button" :aria-label="label" @click.stop="emit('open')">
    <strong>{{ shown.current }}</strong>
    <span v-if="shown.next">{{ shown.next }}</span>
  </button>
</template>

<style>
.lyrics-strip { position: fixed; right: 16px; bottom: calc(28px + env(safe-area-inset-bottom)); left: 16px; z-index: 46; display: grid; gap: 6px; padding: 14px 16px; border: 0; border-radius: 14px; background: color-mix(in srgb, var(--stage) 80%, transparent); color: var(--strong-text); font-family: 'DM Sans', sans-serif; text-align: center; cursor: pointer; }
.lyrics-strip strong { font-size: 18px; line-height: 1.35; overflow-wrap: anywhere; }
.lyrics-strip span { overflow: hidden; color: var(--text-soft); font-size: 14px; white-space: nowrap; text-overflow: ellipsis; }
.player-moving .lyrics-strip { display: none; }
.lyrics-strip-enter-active, .lyrics-strip-leave-active { transition: transform .24s ease, opacity .24s ease; }
.lyrics-strip-enter-from, .lyrics-strip-leave-to { opacity: 0; transform: translateY(16px); }
.lyrics-strip-leave-active { pointer-events: none; }
@media (prefers-reduced-motion: reduce) { .lyrics-strip-enter-active, .lyrics-strip-leave-active { transition: none; } }
</style>
