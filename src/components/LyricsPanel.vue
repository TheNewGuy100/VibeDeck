<script setup lang="ts">
/**
 * Where the lyrics sit in each layout: a drawer on the right (desktop), a screen of its own over the blurred
 * cover (phone) or a side panel of the player screen (TV).
 */
import { ref } from 'vue';
import { ChevronDown, Pause, Play, Settings2, SkipBack, SkipForward, X } from '@lucide/vue';
import LyricsBody from './LyricsBody.vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import { lyricsStore } from '../services/lyrics';

const props = defineProps<{
  locale: Locale;
  variant: 'drawer' | 'sheet' | 'tv';
  positionMs: number;
  title: string;
  artist: string;
  cover?: string | null;
  accent?: string;
  isPlaying: boolean;
}>();
const emit = defineEmits<{ seek: [seconds: number]; close: []; toggle: []; step: [direction: 1 | -1] }>();
const t = (key: MessageKey) => translate(props.locale, key);

const OFFSET_STEP_MS = 250;
const { offsetMs, thirdParty } = lyricsStore;
const options = ref(false);
const offsetLabel = (value: number) => `${value > 0 ? '+' : ''}${(value / 1000).toFixed(2)} s`;
</script>

<template>
  <aside :class="['lyrics-panel', `lyrics-${variant}`]" :aria-label="t('lyrics.title')">
    <div v-if="variant === 'sheet'" class="lyrics-backdrop" :style="{ background: accent || '#1a1e27' }" aria-hidden="true">
      <img v-if="cover" :src="cover" alt="" referrerpolicy="no-referrer" draggable="false" />
    </div>
    <header v-if="variant !== 'tv'" class="lyrics-head">
      <button v-if="variant === 'sheet'" type="button" :aria-label="t('lyrics.close')" @click="emit('close')"><ChevronDown :size="22" :stroke-width="2" aria-hidden="true" /></button>
      <div class="lyrics-heading">
        <strong>{{ variant === 'sheet' ? title : t('lyrics.title') }}</strong>
        <small>{{ variant === 'sheet' ? artist : title }}</small>
      </div>
      <button type="button" :aria-label="t('lyrics.options')" :aria-expanded="options" @click="options = !options"><Settings2 :size="18" :stroke-width="2" aria-hidden="true" /></button>
      <button v-if="variant === 'drawer'" type="button" :aria-label="t('lyrics.close')" @click="emit('close')"><X :size="18" :stroke-width="2" aria-hidden="true" /></button>
    </header>
    <div v-if="options && variant !== 'tv'" class="lyrics-options">
      <div class="lyrics-option">
        <span>{{ t('lyrics.offset') }}</span>
        <span class="lyrics-offset">
          <button type="button" :aria-label="t('lyrics.earlier')" @click="lyricsStore.setOffset(offsetMs - OFFSET_STEP_MS)">−</button>
          <button type="button" :aria-label="t('lyrics.offsetReset')" @click="lyricsStore.setOffset(0)">{{ offsetLabel(offsetMs) }}</button>
          <button type="button" :aria-label="t('lyrics.later')" @click="lyricsStore.setOffset(offsetMs + OFFSET_STEP_MS)">+</button>
        </span>
      </div>
      <label class="lyrics-option">
        <span>{{ t('lyrics.thirdParty') }}<small>{{ t('lyrics.thirdPartyHint') }}</small></span>
        <input type="checkbox" :checked="thirdParty" @change="lyricsStore.setThirdParty(($event.target as HTMLInputElement).checked)" />
      </label>
    </div>
    <LyricsBody :locale="locale" :position-ms="positionMs" :passive="variant === 'tv'" @seek="(seconds: number) => emit('seek', seconds)" />
    <div v-if="variant === 'sheet'" class="lyrics-transport">
      <button type="button" :aria-label="t('lyrics.previous')" @click="emit('step', -1)"><SkipBack :size="26" :stroke-width="2" aria-hidden="true" /></button>
      <button type="button" class="lyrics-play" :aria-label="isPlaying ? 'Pausar' : 'Reproduzir'" @click="emit('toggle')"><Pause v-if="isPlaying" :size="26" :stroke-width="0" fill="currentColor" aria-hidden="true" /><Play v-else :size="26" :stroke-width="0" fill="currentColor" aria-hidden="true" /></button>
      <button type="button" :aria-label="t('lyrics.next')" @click="emit('step', 1)"><SkipForward :size="26" :stroke-width="2" aria-hidden="true" /></button>
    </div>
  </aside>
</template>

<style>
.lyrics-panel { display: flex; flex-direction: column; min-height: 0; color: var(--card-text); }
.lyrics-head { display: flex; flex: 0 0 auto; align-items: center; gap: 8px; }
.lyrics-heading { display: grid; flex: 1; gap: 2px; min-width: 0; }
.lyrics-heading strong, .lyrics-heading small { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.lyrics-heading small { color: var(--panel-muted); font-size: 12px; }
.lyrics-head button { display: grid; flex: 0 0 auto; place-items: center; width: 36px; height: 36px; padding: 0; border: 0; border-radius: 50%; background: none; color: var(--text-soft); cursor: pointer; }
.lyrics-head button:hover { background: var(--hover-wash); }
.lyrics-panel :is(.lyrics-head, .lyrics-options, .lyrics-transport) :is(button, input):focus-visible { outline: 2px solid var(--accent-line); outline-offset: 2px; }
.lyrics-options { display: grid; gap: 12px; margin-top: 10px; padding: 12px; border: 1px solid var(--ghost-line); border-radius: 12px; background: color-mix(in srgb, var(--stage) 85%, transparent); font-size: 13px; }
.lyrics-option { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.lyrics-option small { display: block; margin-top: 3px; color: var(--panel-muted); font-size: 11px; }
.lyrics-offset { display: flex; gap: 4px; }
.lyrics-offset button { min-width: 32px; height: 30px; border: 1px solid var(--ghost-line); border-radius: 8px; background: none; color: inherit; font: inherit; cursor: pointer; }

/* In and out, each from its own side: the drawer and the TV panel from the right, the phone's screen from the
   left, where the swipe that brings it comes from. What is leaving takes no more touches. */
.lyrics-panel.lyrics-enter-active, .lyrics-panel.lyrics-leave-active { transition: transform .28s cubic-bezier(.22, .8, .3, 1), opacity .28s ease; }
.lyrics-panel.lyrics-leave-active { pointer-events: none; }
.lyrics-drawer.lyrics-enter-from, .lyrics-drawer.lyrics-leave-to { transform: translateX(100%); }
.lyrics-sheet.lyrics-enter-from, .lyrics-sheet.lyrics-leave-to { transform: translateX(-100%); }
.lyrics-tv.lyrics-enter-from, .lyrics-tv.lyrics-leave-to { opacity: 0; transform: translateX(48px); }
@media (prefers-reduced-motion: reduce) { .lyrics-panel.lyrics-enter-active, .lyrics-panel.lyrics-leave-active { transition: none; } }

/* Desktop: on the right, between the top bar and the player. */
.lyrics-drawer { position: fixed; top: 72px; right: 0; bottom: 92px; z-index: var(--z-panel); width: min(400px, 100vw); padding: 14px 14px 12px; border-left: 1px solid var(--panel-border); background: var(--stage-panel); }

/* TV: the right third of the player screen. The queue, when it slides in, covers it. */
.lyrics-tv { position: absolute; top: 0; right: var(--tv-queue-peek); bottom: 0; width: var(--tv-lyrics-width); padding: 64px 24px; border-left: 1px solid var(--ghost-line); background: color-mix(in srgb, var(--stage) 70%, transparent); }
.tv-player-idle .lyrics-tv { right: 0; }

/* Phone: a screen over the player, the blurred cover behind it. The picture is blurred once: it does not move. */
.lyrics-sheet { position: fixed; inset: 0; z-index: 47; overflow: hidden; padding: calc(10px + env(safe-area-inset-top)) 16px calc(20px + env(safe-area-inset-bottom)); background: var(--stage); touch-action: pan-y; user-select: none; }
.lyrics-sheet > :not(.lyrics-backdrop) { position: relative; z-index: 1; }
.lyrics-backdrop { position: absolute; inset: 0; overflow: hidden; }
.lyrics-backdrop img { position: absolute; inset: -12%; width: 124%; height: 124%; object-fit: cover; filter: blur(44px) saturate(1.2); }
.lyrics-backdrop::after { content: ''; position: absolute; inset: 0; background: color-mix(in srgb, var(--stage) 68%, transparent); }
.lyrics-sheet .lyrics-line { color: var(--text-soft); font-size: 25px; scale: .76; }
.lyrics-sheet .lyrics-line.past { color: var(--panel-muted); }
.lyrics-sheet .lyrics-line.current { color: var(--strong-text); scale: 1; }
.lyrics-sheet .lyrics-credit { color: var(--text-soft); }
.lyrics-transport { display: flex; flex: 0 0 auto; justify-content: center; align-items: center; gap: 36px; padding-top: 14px; }
.lyrics-transport button { display: grid; place-items: center; width: 52px; height: 52px; padding: 0; border: 0; border-radius: 50%; background: none; color: var(--card-text); cursor: pointer; }
.lyrics-transport .lyrics-play { width: 64px; height: 64px; background: var(--accent); color: var(--on-accent); }
</style>
