<script setup lang="ts">
import { AudioLines, LoaderCircle, Play, Shuffle } from '@lucide/vue';
import '../library-manager.css';
import { t } from '../i18n/current';

withDefaults(defineProps<{
  name: string;
  meta: string;
  /** Up to four cover URLs for the mosaic; empty shows the initial. */
  covers?: string[];
  note?: string | null;
  /** This playlist is the one playing right now. */
  playing?: boolean;
  /** Something is being prepared for this playlist (e.g. loading its tracks to play). */
  busy?: boolean;
  /** Show the play and shuffle buttons. */
  canPlay?: boolean;
  disabledReason?: string | null;
  /** Tracks are being downloaded: show the progress line and bar. */
  loading?: boolean;
  progressText?: string | null;
  /** 0..100, or null for an indeterminate bar. */
  progressPercent?: number | null;
  /** The last load failed: show the message and a retry link. */
  error?: string | null;
}>(), { covers: () => [], note: null, playing: false, busy: false, canPlay: true, disabledReason: null, loading: false, progressText: null, progressPercent: null, error: null });

defineEmits<{ open: []; play: []; shuffle: []; retry: [] }>();
</script>

<template>
  <article :class="['pcard', { playing, busy }]">
    <button type="button" class="pcard-open" :aria-label="t('card.open', { name })" @click="$emit('open')">
      <span class="pcard-art" :data-covers="Math.min(covers.length, 4)">
        <template v-if="covers.length">
          <img v-for="source in covers.slice(0, 4)" :key="source" :src="source" alt="" loading="lazy" draggable="false" referrerpolicy="no-referrer" @error="($event.target as HTMLImageElement).style.visibility = 'hidden'" />
        </template>
        <span v-else class="pcard-initial" aria-hidden="true">{{ name.trim().slice(0, 1).toUpperCase() || '♪' }}</span>
      </span>
      <span class="pcard-body">
        <strong>{{ name }}</strong>
        <span class="pcard-meta">{{ meta }}</span>
        <small v-if="note" class="pcard-note">{{ note }}</small>
        <small v-if="progressText" :class="['pcard-progress', { error: Boolean(error) }]" :role="error ? 'alert' : undefined">{{ progressText }}</small>
        <span v-if="loading" :class="['pcard-bar', { indeterminate: progressPercent === null }]" role="progressbar" :aria-valuenow="progressPercent ?? undefined" aria-valuemin="0" aria-valuemax="100" :aria-label="t('card.loading', { name })"><i :style="progressPercent === null ? undefined : { width: `${progressPercent}%` }"></i></span>
      </span>
    </button>
    <span v-if="playing" class="pcard-playing" role="status"><AudioLines :size="12" :stroke-width="2.2" aria-hidden="true" />{{ t('card.playing') }}</span>
    <div v-if="canPlay" class="pcard-play">
      <button type="button" class="pcard-btn" :disabled="busy" :aria-label="t('card.shuffleName', { name })" :title="t('card.shuffle')" @click="$emit('shuffle')"><Shuffle :size="15" :stroke-width="2" aria-hidden="true" /></button>
      <button type="button" class="pcard-btn primary" :disabled="busy" :aria-label="t(busy ? 'card.preparingName' : 'card.playName', { name })" :title="t(busy ? 'card.preparing' : 'common.play')" @click="$emit('play')">
        <LoaderCircle v-if="busy" class="pcard-spin" :size="17" :stroke-width="2.2" aria-hidden="true" />
        <Play v-else :size="17" :stroke-width="2.2" fill="currentColor" aria-hidden="true" />
      </button>
    </div>
    <p v-else-if="disabledReason" class="pcard-disabled">{{ disabledReason }}</p>
    <div v-if="error" class="pcard-actions"><button type="button" class="lib-link" @click="$emit('retry')">{{ t('common.retry') }}</button></div>
    <div v-if="$slots.default" class="pcard-actions"><slot /></div>
  </article>
</template>
