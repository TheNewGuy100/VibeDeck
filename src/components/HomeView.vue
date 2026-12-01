<script setup lang="ts">
import { computed } from 'vue';
import { Music, Pause, Play, RefreshCw } from '@lucide/vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import type { HomeCard, HomeRow } from '../services/home-feed';

export type HomeHeroMode = 'playing' | 'paused' | 'resume' | 'welcome';
export interface HomeHero {
  mode: HomeHeroMode;
  title: string;
  subtitle: string;
  /** Where it plays from (the playlist name), shown after the subtitle. */
  context?: string;
  cover?: string;
  accent?: string;
}
export type HomeFeedState = 'signedOut' | 'loading' | 'ready' | 'error';

const props = defineProps<{
  locale: Locale;
  greeting: string;
  hero: HomeHero;
  rows: HomeRow[];
  feedState: HomeFeedState;
  /** The account has no subscription: there are no recommendations to try again for. */
  noAccess?: boolean;
  feedStale: boolean;
  /** The library playlist the queue plays from: its card gets the playing mark. */
  playingId: string | null;
  /** The player is a screen of its own (TV): the hero offers to open it. */
  playerScreen: boolean;
}>();
const emit = defineEmits<{
  'hero-primary': [];
  'hero-secondary': [];
  open: [card: HomeCard, row: HomeRow];
  /** Right click, long press or a held OK on a card: its context menu. */
  menu: [event: MouseEvent, card: HomeCard, row: HomeRow];
  connect: [];
  refresh: [];
}>();

const t = (key: MessageKey) => translate(props.locale, key);
const eyebrow = computed(() => ({
  playing: t('home.nowPlaying'), paused: t('home.paused'), resume: t('home.resume'), welcome: t('home.welcome'),
})[props.hero.mode]);
const primaryLabel = computed(() => ({
  playing: t('home.pause'), paused: t('home.play'), resume: t('home.play'), welcome: t('home.goSources'),
})[props.hero.mode]);
const secondaryLabel = computed(() => {
  if (props.hero.mode === 'welcome') return props.feedState === 'signedOut' ? t('home.feed.connectAction') : '';
  if (props.hero.mode === 'resume') return t('home.openPlaylist');
  return props.playerScreen ? t('home.openPlayer') : t('home.openPlaylist');
});
const libraryRows = computed(() => props.rows.filter((row) => row.source === 'library'));
const youtubeRows = computed(() => props.rows.filter((row) => row.source === 'youtube'));
const kindLabel = (card: HomeCard) => (card.kind === 'library' ? card.subtitle : card.subtitle || t(`home.kind.${card.kind}` as MessageKey));
</script>

<template>
  <div class="home-view">
    <section :class="['home-hero-card', `mode-${hero.mode}`]" :style="{ '--hero-accent': hero.accent || '#2a3a2a' }">
      <img v-if="hero.cover" class="home-hero-backdrop" :src="hero.cover" alt="" aria-hidden="true" />
      <span class="home-hero-cover" :style="{ background: hero.accent || '#2a2f3a' }">
        <img v-if="hero.cover" :src="hero.cover" alt="" />
        <Music v-else :size="48" :stroke-width="1.6" aria-hidden="true" />
        <span v-if="hero.mode === 'playing'" class="home-hero-eq" aria-hidden="true"><i></i><i></i><i></i></span>
      </span>
      <div class="home-hero-text">
        <p class="eyebrow">{{ hero.mode === 'welcome' ? greeting.toUpperCase() : eyebrow }}</p>
        <h1>{{ hero.mode === 'welcome' ? eyebrow : hero.title }}</h1>
        <p class="home-hero-subtitle">{{ hero.mode === 'welcome' ? t('home.welcomeHint') : hero.subtitle }}<template v-if="hero.context"> · <span>{{ hero.context }}</span></template></p>
        <div class="home-hero-actions">
          <button class="home-hero-primary" type="button" @click="emit('hero-primary')">
            <Pause v-if="hero.mode === 'playing'" :size="18" :stroke-width="2.2" aria-hidden="true" />
            <Play v-else-if="hero.mode !== 'welcome'" :size="18" :stroke-width="0" fill="currentColor" aria-hidden="true" />
            {{ primaryLabel }}
          </button>
          <button v-if="secondaryLabel" class="home-hero-secondary" type="button" @click="emit('hero-secondary')">{{ secondaryLabel }}</button>
        </div>
      </div>
    </section>

    <section v-for="row in libraryRows" :key="row.id" class="home-row" :aria-label="row.title">
      <div class="home-row-heading"><h2>{{ row.title }}</h2></div>
      <div class="home-row-cards">
        <button v-for="card in row.cards" :key="card.key" :class="['home-card', `kind-${card.kind}`, { playing: card.id === playingId }]" type="button" @click="emit('open', card, row)" @contextmenu="emit('menu', $event, card, row)">
          <span class="home-card-cover" :style="{ background: card.accent || '#2a2f3a' }">
            <img v-if="card.cover" :src="card.cover" alt="" loading="lazy" draggable="false" />
            <span v-else class="home-card-letter">{{ card.title.slice(0, 1).toUpperCase() }}</span>
            <span v-if="card.id === playingId" class="home-card-eq" aria-hidden="true"><i></i><i></i><i></i></span>
          </span>
          <strong>{{ card.title }}</strong>
          <small>{{ kindLabel(card) }}</small>
        </button>
      </div>
    </section>

    <div v-if="noAccess" class="home-feed-callout" role="status"><span>{{ t('home.feed.noAccess') }}</span></div>
    <div v-else-if="feedState === 'signedOut'" class="home-feed-callout">
      <span>{{ t('home.feed.connect') }}</span>
      <button type="button" @click="emit('connect')">{{ t('home.feed.connectAction') }}</button>
    </div>
    <div v-else-if="feedState === 'loading' && !youtubeRows.length" class="home-row home-row-loading" role="status" :aria-label="t('home.feed.loading')">
      <div class="home-row-heading"><h2>{{ t('home.feed.loading') }}</h2></div>
      <div class="home-row-cards"><span v-for="index in 6" :key="index" class="home-card home-card-skeleton"><span class="home-card-cover"></span><strong></strong><small></small></span></div>
    </div>
    <div v-else-if="feedState === 'error' && !youtubeRows.length" class="home-feed-callout" role="alert">
      <span>{{ t('home.feed.error') }}</span>
      <button type="button" @click="emit('refresh')">{{ t('home.feed.retry') }}</button>
    </div>

    <section v-for="(row, index) in youtubeRows" :key="row.id" class="home-row" :aria-label="row.title">
      <div class="home-row-heading">
        <div><p class="eyebrow">{{ t('home.fromYoutube') }}<template v-if="index === 0 && feedStale"> · {{ t('home.feed.stale') }}</template></p><h2>{{ row.title }}</h2></div>
        <button v-if="index === 0" :class="['home-refresh', { spinning: feedState === 'loading' }]" type="button" :aria-label="t('home.feed.refresh')" :title="t('home.feed.refresh')" @click="emit('refresh')"><RefreshCw :size="15" :stroke-width="2" aria-hidden="true" /></button>
      </div>
      <div class="home-row-cards">
        <button v-for="card in row.cards" :key="card.key" :class="['home-card', `kind-${card.kind}`]" type="button" @click="emit('open', card, row)" @contextmenu="emit('menu', $event, card, row)">
          <span class="home-card-cover" :style="{ background: card.accent || '#2a2f3a' }">
            <img v-if="card.cover" :src="card.cover" alt="" loading="lazy" draggable="false" />
            <span v-else class="home-card-letter">{{ card.title.slice(0, 1).toUpperCase() }}</span>
            <span v-if="card.kind === 'song'" class="home-card-play" aria-hidden="true"><Play :size="16" :stroke-width="0" fill="currentColor" /></span>
          </span>
          <strong>{{ card.title }}</strong>
          <small>{{ kindLabel(card) }}</small>
        </button>
      </div>
    </section>
  </div>
</template>

<style>
.home-view { position: relative; z-index: 1; display: grid; gap: 30px; padding-bottom: 32px; min-width: 0; }

.home-hero-card { position: relative; display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 28px; padding: 28px; overflow: hidden; border: 1px solid #ffffff14; border-radius: 22px; background: linear-gradient(120deg, color-mix(in srgb, var(--hero-accent) 55%, #0b0e14) 0%, #0d1117 70%); isolation: isolate; color: #fff; }
.home-hero-backdrop { position: absolute; inset: -40px; z-index: -1; width: calc(100% + 80px); height: calc(100% + 80px); object-fit: cover; filter: blur(48px) saturate(1.3); opacity: .38; }
.home-hero-card::after { content: ''; position: absolute; inset: 0; z-index: -1; background: linear-gradient(90deg, #0b0e14cc 0%, #0b0e1466 55%, #0b0e14aa 100%); }
.home-hero-cover { position: relative; display: grid; place-items: center; width: 168px; height: 168px; overflow: hidden; border-radius: 16px; color: #ffffffb3; box-shadow: 0 18px 40px #00000066; }
.home-hero-cover img { width: 100%; height: 100%; object-fit: cover; }
.home-hero-text { display: grid; gap: 8px; min-width: 0; }
.home-hero-text .eyebrow { margin: 0; }
.home-hero-text h1 { margin: 0; overflow: hidden; font-size: clamp(1.8rem, 3.4vw, 3rem); line-height: 1.08; text-overflow: ellipsis; white-space: nowrap; }
.home-hero-subtitle { margin: 0; overflow: hidden; color: #ffffffb8; font-size: 1.02rem; text-overflow: ellipsis; white-space: nowrap; }
.home-hero-subtitle span { color: #ffffff80; }
.home-hero-actions { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 10px; }
.home-hero-actions button { display: inline-flex; align-items: center; gap: 8px; min-height: 42px; padding: 0 20px; border: 1px solid #ffffff26; border-radius: 999px; background: #ffffff12; color: inherit; font: inherit; font-weight: 700; cursor: pointer; }
.home-hero-actions .home-hero-primary { border-color: transparent; background: #b9f36b; color: #0b0e14; }
.home-hero-actions button:hover { filter: brightness(1.1); }
.home-hero-eq, .home-card-eq { position: absolute; right: 8px; bottom: 8px; display: flex; align-items: flex-end; gap: 3px; height: 18px; padding: 4px 5px; border-radius: 6px; background: #0b0e14cc; }
.home-hero-eq i, .home-card-eq i { width: 3px; height: 100%; border-radius: 2px; background: #b9f36b; transform-origin: bottom; animation: home-eq .9s ease-in-out infinite; }
.home-hero-eq i:nth-child(2), .home-card-eq i:nth-child(2) { animation-delay: -.35s; }
.home-hero-eq i:nth-child(3), .home-card-eq i:nth-child(3) { animation-delay: -.7s; }

.home-row { display: grid; gap: 12px; min-width: 0; }
.home-row-heading { display: flex; align-items: flex-end; justify-content: space-between; gap: 12px; }
.home-row-heading .eyebrow { margin: 0 0 4px; }
.home-row-heading h2 { margin: 0; font-size: 1.25rem; }
/* The room around the cards is where their highlight goes (the focus ring reaches 6 px, plus a 3 px lift): the
   row clips what leaves it. Without scroll-padding, the snap scrolls that room away and the first card's ring is cut. */
.home-row-cards { display: flex; gap: 16px; padding: 10px 8px; margin: -10px -8px 0; scroll-padding-inline: 8px; overflow-x: auto; scroll-snap-type: x proximity; }
.home-card { display: grid; flex: 0 0 156px; gap: 4px; align-content: start; padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; scroll-snap-align: start; }
.home-card-cover { position: relative; display: grid; place-items: center; width: 100%; aspect-ratio: 1; margin-bottom: 6px; overflow: hidden; border-radius: 12px; transition: transform .18s ease, box-shadow .18s ease; }
.home-card-cover img { width: 100%; height: 100%; object-fit: cover; }
.home-card-letter { color: #ffffffcc; font-size: 2.4rem; font-weight: 800; }
.home-card strong { display: -webkit-box; overflow: hidden; font-size: .92rem; line-height: 1.25; -webkit-box-orient: vertical; -webkit-line-clamp: 2; }
.home-card small { overflow: hidden; color: #ffffff80; font-size: .8rem; text-overflow: ellipsis; white-space: nowrap; }
.home-card:hover .home-card-cover, .home-card:focus-visible .home-card-cover { transform: translateY(-3px); box-shadow: 0 12px 26px #00000066; }
.home-card:focus-visible { outline: none; }
.home-card:focus-visible .home-card-cover { outline: 3px solid #fff; outline-offset: 3px; }
.home-card.playing .home-card-cover { box-shadow: 0 0 0 2px #b9f36b; }
.home-card-play { position: absolute; right: 8px; bottom: 8px; display: grid; place-items: center; width: 32px; height: 32px; border-radius: 50%; background: #b9f36b; color: #0b0e14; opacity: 0; transform: translateY(4px); transition: opacity .18s ease, transform .18s ease; }
.home-card:hover .home-card-play, .home-card:focus-visible .home-card-play { opacity: 1; transform: none; }
.home-card-skeleton { cursor: default; }
.home-card-skeleton .home-card-cover, .home-card-skeleton strong, .home-card-skeleton small { background: #ffffff0f; animation: home-skeleton 1.4s ease-in-out infinite; }
.home-card-skeleton strong { height: 14px; border-radius: 4px; }
.home-card-skeleton small { width: 60%; height: 11px; border-radius: 4px; }
.home-refresh { display: grid; place-items: center; width: 34px; height: 34px; border: 1px solid #ffffff1f; border-radius: 50%; background: #ffffff0d; color: inherit; cursor: pointer; }
.home-refresh.spinning svg { animation: home-spin 1s linear infinite; }
.home-feed-callout { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px; padding: 16px 20px; border: 1px dashed #ffffff26; border-radius: 16px; color: #ffffffb3; }
.home-feed-callout button { min-height: 38px; padding: 0 18px; border: 0; border-radius: 999px; background: #b9f36b; color: #0b0e14; font: inherit; font-weight: 700; cursor: pointer; }

.light-theme .home-card small { color: #6f7782; }
.light-theme .home-feed-callout { border-color: #c9d0c6; color: #4b535e; }
.light-theme .home-refresh { border-color: #dbe0d9; background: #ffffff99; }
.light-theme .home-card-skeleton .home-card-cover, .light-theme .home-card-skeleton strong, .light-theme .home-card-skeleton small { background: #0000000f; }
.light-theme .home-card:focus-visible .home-card-cover { outline-color: #283126; }

@keyframes home-eq { 0%, 100% { transform: scaleY(.4); } 50% { transform: scaleY(1); } }
@keyframes home-skeleton { 50% { opacity: .45; } }
@keyframes home-spin { to { transform: rotate(360deg); } }
@media (prefers-reduced-motion: reduce) {
  .home-card-cover, .home-card-play { transition: none; }
  .home-card-skeleton .home-card-cover, .home-refresh.spinning svg, .home-hero-eq i, .home-card-eq i { animation: none; }
}
@media (max-width: 600px) {
  .home-hero-card { grid-template-columns: 1fr; gap: 16px; padding: 18px; }
  .home-hero-cover { width: 112px; height: 112px; }
  .home-card { flex-basis: 128px; }
}
</style>
