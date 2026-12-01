<script setup lang="ts">
import { Shuffle } from '@lucide/vue';
import { t } from '../i18n/current';

function shufflePlaylist() {
  window.dispatchEvent(new CustomEvent('vibedeck:shuffle-playlist'));
}
</script>

<template>
  <Teleport to=".section-heading .heading-actions" defer>
    <button class="playlist-shuffle-button" :aria-label="t('playlist.shuffle')" :title="t('playlist.shuffle')" @click="shufflePlaylist">
      <Shuffle :size="15" :stroke-width="1.8" />
    </button>
  </Teleport>
</template>

<style scoped>
.playlist-shuffle-button { width: 28px; height: 28px; margin-left: 6px; border: 1px solid var(--panel-border); border-radius: 7px; display: grid; place-items: center; color: var(--accent-ink); background: var(--accent-wash); }
.playlist-shuffle-button:hover { border-color: var(--accent-line); background: var(--row-current); }
</style>
