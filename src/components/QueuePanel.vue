<script setup lang="ts">
import { shownArtist } from '../services/artist';
import { sameTrackByTitleAndArtist } from '../services/player-state';
import { Music } from '@lucide/vue';
import { computed, nextTick, ref, watch } from 'vue';
import VirtualList from './VirtualList.vue';
import { t, tn } from '../i18n/current';

export interface QueueTrack {
  id: string;
  title: string;
  artist: string;
  cover: string;
  accent: string;
  source: string;
  /** Put there by "Tocar a seguir" and not played yet. */
  upNext?: boolean;
}

const props = defineProps<{
  open: boolean;
  tracks: QueueTrack[];
  currentTrackId: string | null;
  currentTrackIndex: number;
  isPlaying: boolean;
  /** Focus the close button on opening (off on TV, where the player screen decides the focus). */
  autoFocus?: boolean;
  /** Slide in and out (the phone's expanded player; the styles are in mobile-player.css). */
  slide?: boolean;
}>();

const emit = defineEmits<{
  (event: 'update:open', value: boolean): void;
  (event: 'select-track', payload: { queueIndex: number; trackId: string }): void;
  /** Right click, long press or the remote's menu on a row. */
  (event: 'track-menu', mouse: MouseEvent, payload: { queueIndex: number; trackId: string }): void;
}>();

const closeButton = ref<HTMLButtonElement | null>(null);
const triggerButton = ref<HTMLButtonElement | null>(null);
const list = ref<{ scrollToIndex: (index: number, block?: ScrollLogicalPosition) => Promise<void> } | null>(null);
// With its place: the same track can be in the queue twice.
const queueKey = (track: QueueTrack, index: number) => `${track.id}-${index}`;
const countLabel = computed(() => tn('tracks', props.tracks.length));
const currentIndex = computed(() => props.tracks.findIndex((track, index) => isCurrent(track, index)));
// The playing row stays rendered: the TV remote lands on it when it enters the queue.
const keptRows = computed(() => [currentIndex.value]);
const nowTrack = computed(() => props.tracks[currentIndex.value] ?? null);
/** One row only, even with the track twice in the queue: the player's own position when it names the track. */
function isCurrent(track: QueueTrack, index: number) {
  const at = props.currentTrackIndex;
  if (!props.currentTrackId) return index === at;
  if (at !== undefined && at !== null && props.tracks[at]?.id === props.currentTrackId) return index === at;
  return track.id === props.currentTrackId && index === props.tracks.findIndex((other) => other.id === props.currentTrackId);
}
/** Another row of the song that is playing: marked, quietly. */
function isEcho(track: QueueTrack, index: number) {
  const playing = nowTrack.value;
  return Boolean(playing) && index !== currentIndex.value && sameTrackByTitleAndArtist(track, playing!);
}

function closePanel() {
  emit('update:open', false);
  nextTick(() => triggerButton.value?.focus());
}

function handleKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.stopPropagation();
    closePanel();
  }
}

// Opening the queue shows the track that is playing, and a track change while it is open follows it.
function revealCurrent() {
  nextTick(() => void list.value?.scrollToIndex(currentIndex.value, 'center'));
}
watch(() => props.open, (isOpen) => {
  if (isOpen) {
    if (props.autoFocus !== false) nextTick(() => closeButton.value?.focus());
    revealCurrent();
  }
});
watch(() => [props.currentTrackId, props.currentTrackIndex], () => { if (props.open) revealCurrent(); });
</script>

<template>
  <button
    v-if="open"
    class="queue-backdrop"
    type="button"
    :aria-label="t('queue.closeFull')"
    @click="closePanel"
  />
  <div class="queue-widget" @keydown="handleKeydown">
    <button
      ref="triggerButton"
      class="queue-trigger"
      type="button"
      :aria-label="open ? t('queue.closeFull') : t('queue.openFull', { count: countLabel })"
      :aria-expanded="open"
      aria-controls="player-queue-panel"
      @click="emit('update:open', !open)"
    >
      <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
        <path d="M4 6h11M4 11h11M4 16h7M18 14v6m-3-3h6" />
      </svg>
      <span class="queue-trigger-count" aria-hidden="true">{{ tracks.length }}</span>
    </button>

    <Transition name="queue-slide" :css="Boolean(slide)">
    <section
      v-if="open"
      id="player-queue-panel"
      class="queue-panel"
      role="dialog"
      aria-modal="false"
      aria-labelledby="player-queue-title"
    >
      <!-- TV: the playing track in large, above the queue (the visualizer shows through the panel behind). -->
      <div v-if="nowTrack" class="queue-now" aria-live="polite">
        <span class="queue-now-cover" :style="{ backgroundColor: nowTrack.accent }">
          <img v-if="nowTrack.cover" :src="nowTrack.cover" alt="" />
        </span>
        <div>
          <small>{{ t('queue.nowPlaying') }}</small>
          <strong>{{ nowTrack.title }}</strong>
          <span>{{ shownArtist(nowTrack.artist) }}</span>
        </div>
      </div>

      <header class="queue-header">
        <div>
          <span class="queue-eyebrow">{{ t('queue.upNextTitle') }}</span>
          <h2 id="player-queue-title">{{ t('queue.title') }} <span>{{ countLabel }}</span></h2>
        </div>
        <button ref="closeButton" class="queue-close" type="button" :aria-label="t('queue.close')" @click="closePanel">×</button>
      </header>

      <div v-if="tracks.length" class="queue-list" role="list" :aria-label="t('queue.list')">
        <VirtualList ref="list" :items="tracks" :item-key="queueKey" :estimated-height="64" :keep="keptRows">
          <template #default="{ item: track, index }">
        <button
          class="queue-row track-row"
          :class="{
            'current-track-match': isCurrent(track, index),
            'current-track-playing': isCurrent(track, index) && isPlaying,
            'current-track-echo': isEcho(track, index),
          }"
          type="button"
          role="listitem"
          :aria-current="isCurrent(track, index) ? 'true' : undefined"
          :aria-setsize="tracks.length"
          :aria-posinset="index + 1"
          :aria-label="`${index + 1}. ${track.title} — ${shownArtist(track.artist)}${isCurrent(track, index) ? `, ${t(isPlaying ? 'queue.rowPlaying' : 'queue.rowPaused')}` : ''}`"
      @click="emit('select-track', { queueIndex: index, trackId: track.id })"
          @contextmenu.prevent="emit('track-menu', $event, { queueIndex: index, trackId: track.id })"
        >
          <span class="track-index">{{ index + 1 }}</span>
          <span class="queue-cover" :style="{ backgroundColor: track.accent }">
            <img v-if="track.cover" :src="track.cover" alt="" />
            <span v-else aria-hidden="true">{{ track.title.slice(0, 1).toUpperCase() }}</span>
          </span>
          <span class="queue-track-info">
            <strong>{{ track.title }}</strong>
            <small>{{ shownArtist(track.artist) }}</small>
            <em v-if="track.upNext" class="queue-upnext">{{ t('queue.upNext') }}</em>
          </span>
          <span class="queue-source">{{ track.source }}</span>
        </button>
          </template>
        </VirtualList>
      </div>
      <div v-else class="queue-empty" role="status">
        <span class="queue-empty-icon" aria-hidden="true"><Music :size="22" :stroke-width="1.8" /></span>
        <strong>{{ t('queue.emptyTitle') }}</strong>
        <span>{{ t('queue.emptyHint') }}</span>
      </div>
    </section>
    </Transition>
  </div>
</template>
