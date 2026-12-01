<script setup lang="ts">
/**
 * The words themselves, the same in the desktop drawer, the phone's screen and the TV panel. Lyrics come from
 * outside: they are only ever shown with `{{ }}`, never as markup.
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { LoaderCircle } from '@lucide/vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import { activeLineIndex, lineSeconds, lyricsStore } from '../services/lyrics';

const props = defineProps<{
  locale: Locale;
  positionMs: number;
  /** TV: a few lines around the one being sung, with nothing to focus or scroll. */
  passive?: boolean;
}>();
const emit = defineEmits<{ seek: [seconds: number] }>();
const t = (key: MessageKey) => translate(props.locale, key);

const { phase, lyrics, offsetMs } = lyricsStore;
const synced = computed(() => (lyrics.value?.status === 'synced' ? lyrics.value.lines : []));
const active = computed(() => activeLineIndex(synced.value, props.positionMs, offsetMs.value));
/** TV: one line back, the current one and three ahead. */
const around = computed(() => {
  const first = Math.max(0, active.value - 1);
  return synced.value.slice(first, first + 5).map((line, at) => ({ line, index: first + at }));
});

const scroller = ref<HTMLElement | null>(null);
/** The list follows the song until the person scrolls it. */
const following = ref(true);
function centerActive(smooth: boolean) {
  const list = scroller.value;
  const row = list?.querySelector<HTMLElement>(`[data-line="${Math.max(0, active.value)}"]`);
  if (!list || !row) return;
  const top = row.offsetTop - (list.clientHeight - row.offsetHeight) / 2;
  const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
  list.scrollTo?.({ top: Math.max(0, top), behavior: smooth && !reduced ? 'smooth' : 'auto' });
}
function followAgain() {
  following.value = true;
  centerActive(true);
}
/** Only what a person does stops the following: the scrolling done here fires no such event. */
const stopFollowing = () => { if (synced.value.length) following.value = false; };
function pick(index: number) {
  const line = synced.value[index];
  if (!line) return;
  following.value = true;
  emit('seek', lineSeconds(line, offsetMs.value));
}
watch(active, () => { if (following.value) void nextTick(() => centerActive(true)); });
watch(lyrics, () => {
  following.value = true;
  void nextTick(() => { if (scroller.value) scroller.value.scrollTop = 0; centerActive(false); });
});
// A resized window moves the middle.
let resizing: ResizeObserver | undefined;
onMounted(() => {
  if (typeof ResizeObserver !== 'undefined' && scroller.value) {
    resizing = new ResizeObserver(() => { if (following.value) centerActive(false); });
    resizing.observe(scroller.value);
  }
  void nextTick(() => centerActive(false));
});
onBeforeUnmount(() => resizing?.disconnect());

const message = computed<MessageKey | null>(() => {
  if (phase.value === 'idle') return 'lyrics.noSong';
  if (phase.value === 'loading') return 'lyrics.loading';
  if (phase.value === 'error') return 'lyrics.error';
  if (lyrics.value?.status === 'none') return 'lyrics.none';
  if (lyrics.value?.status === 'instrumental') return 'lyrics.instrumental';
  // Text with no timing cannot be followed with a remote.
  return props.passive && lyrics.value?.status === 'plain' ? 'lyrics.notSynced' : null;
});
</script>

<template>
  <div :class="['lyrics-body', { passive }]">
    <div ref="scroller" class="lyrics-scroll" @wheel.passive="stopFollowing" @touchmove.passive="stopFollowing" @pointerdown.self="stopFollowing">
      <div v-if="message" class="lyrics-message" role="status">
        <LoaderCircle v-if="phase === 'loading'" class="spin" :size="20" :stroke-width="2" aria-hidden="true" />
        <p>{{ t(message) }}</p>
        <button v-if="phase === 'error' && !passive" type="button" @click="lyricsStore.retry()">{{ t('home.feed.retry') }}</button>
      </div>
      <p v-else-if="lyrics?.status === 'plain'" class="lyrics-plain">{{ lyrics.plain }}</p>
      <div v-else-if="passive" class="lyrics-lines">
        <p v-for="item in around" :key="item.index" :class="['lyrics-line', { current: item.index === active, past: item.index < active }]">{{ item.line.text || '♪' }}</p>
      </div>
      <div v-else class="lyrics-lines">
        <button v-for="(line, index) in synced" :key="index" type="button" :data-line="index" :class="['lyrics-line', { current: index === active, past: index < active }]" :aria-current="index === active ? 'true' : undefined" @click="pick(index)">{{ line.text || '♪' }}</button>
      </div>
    </div>
    <button v-if="!passive && !following && synced.length" class="lyrics-follow" type="button" @click="followAgain">{{ t('lyrics.follow') }}</button>
    <p v-if="!message && lyrics?.attribution" class="lyrics-credit">{{ lyrics.attribution }}</p>
  </div>
</template>

<style>
.lyrics-body { position: relative; display: flex; flex: 1; flex-direction: column; min-height: 0; }
.lyrics-scroll { position: relative; flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; }
.lyrics-lines { display: flex; flex-direction: column; gap: 4px; padding: 24px 0 40%; }
.lyrics-line { display: block; width: 100%; margin: 0; padding: 8px 12px; border: 0; border-radius: 10px; background: none; color: #8d95a5; font: 500 17px/1.4 'DM Sans', sans-serif; text-align: left; overflow-wrap: anywhere; transition: color .2s ease; }
button.lyrics-line { cursor: pointer; }
button.lyrics-line:hover { background: #ffffff0f; color: #e3e7ee; }
button.lyrics-line:focus-visible, .lyrics-follow:focus-visible { outline: 2px solid #b9f36b; outline-offset: -2px; }
.lyrics-line.past { color: #6b7385; }
.lyrics-line.current { color: #fff; font-size: 21px; font-weight: 700; }
.lyrics-plain { margin: 0; padding: 20px 12px; color: #c9cfda; font-size: 16px; line-height: 1.8; white-space: pre-line; overflow-wrap: anywhere; }
.lyrics-message { display: grid; justify-items: center; align-content: center; gap: 12px; height: 100%; padding: 0 20px; color: #9aa3b2; text-align: center; }
.lyrics-message p { margin: 0; }
.lyrics-message button, .lyrics-follow { min-height: 36px; padding: 0 16px; border: 1px solid #ffffff2e; border-radius: 999px; background: #1a1e27; color: #eef1f6; font: 600 13px 'DM Sans', sans-serif; cursor: pointer; }
.lyrics-follow { position: absolute; bottom: 40px; left: 50%; transform: translateX(-50%); white-space: nowrap; box-shadow: 0 8px 24px #0009; }
.lyrics-credit { flex: 0 0 auto; margin: 0; padding: 8px 12px 0; color: #8d95a5; font-size: 12px; }
.lyrics-body.passive .lyrics-scroll { display: flex; flex-direction: column; justify-content: center; overflow: hidden; }
.lyrics-body.passive .lyrics-lines { gap: 14px; padding: 0; }
.lyrics-body.passive .lyrics-line { font-size: 24px; }
.lyrics-body.passive .lyrics-line.current { font-size: 32px; line-height: 1.3; }
</style>
