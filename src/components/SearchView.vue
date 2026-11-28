<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { LoaderCircle, Music, Play } from '@lucide/vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import type { LibraryItem } from '../models/library';
import type { HomeCard, HomeRow } from '../services/home-feed';
import type { SearchRow } from '../services/search';
import MarqueeText from './MarqueeText.vue';

export type SearchState = 'idle' | 'loading' | 'ready' | 'error' | 'signedOut' | 'offline';

const props = defineProps<{
  locale: Locale;
  query: string;
  top: HomeCard | null;
  rows: SearchRow[];
  libraryPlaylists: HomeRow | null;
  libraryTracks: LibraryItem[];
  state: SearchState;
  /** A "see more" request is running for this row. */
  moreLoadingId: string | null;
  currentTrackId: string | null;
  playingId: string | null;
}>();
const emit = defineEmits<{
  open: [card: HomeCard, row: HomeRow];
  menu: [event: MouseEvent, card: HomeCard, row: HomeRow];
  'play-library': [track: LibraryItem];
  'library-menu': [event: MouseEvent, track: LibraryItem];
  more: [row: SearchRow];
  retry: [];
}>();

const t = (key: MessageKey) => translate(props.locale, key);
const withQuery = (key: MessageKey) => t(key).replace('{query}', props.query.trim());
/** Lists show a few rows until "see more". */
const SONGS_SHOWN = 6;
const LIBRARY_SHOWN = 4;
const expanded = ref(new Set<string>());
watch(() => props.query, () => { expanded.value = new Set(); });
function toggle(id: string) {
  const next = new Set(expanded.value);
  if (next.has(id)) next.delete(id); else next.add(id);
  expanded.value = next;
}
function showMore(row: SearchRow) {
  if (!expanded.value.has(row.id) && row.moreParams && row.cards.length <= SONGS_SHOWN * 2) emit('more', row);
  toggle(row.id);
}
const topRow = computed<HomeRow | null>(() => (props.top ? { id: 'top', title: t('search.top'), source: 'youtube', cards: [props.top] } : null));
const songRows = computed(() => props.rows.filter((row) => row.kind === 'songs'));
const listRows = computed(() => props.rows.filter((row) => row.kind !== 'songs'));
const shownTracks = computed(() => (expanded.value.has('library') ? props.libraryTracks : props.libraryTracks.slice(0, LIBRARY_SHOWN)));
const nothing = computed(() => props.state === 'ready' && !props.top && !props.rows.length && !props.libraryTracks.length && !props.libraryPlaylists);
const kindLabel = (card: HomeCard) => card.subtitle || t(`home.kind.${card.kind === 'library' ? 'playlist' : card.kind}` as MessageKey);
const isCurrent = (track?: LibraryItem) => Boolean(track && props.currentTrackId && track.id === props.currentTrackId);
</script>

<template>
  <div class="search-view">
    <header class="search-heading">
      <p class="eyebrow">{{ t('search.eyebrow') }}</p>
      <h1><MarqueeText :text="withQuery('search.results')" /></h1>
    </header>

    <div v-if="state === 'loading' && !rows.length && !top" class="search-status" role="status"><LoaderCircle class="spin" :size="18" :stroke-width="2" aria-hidden="true" />{{ t('search.loading') }}</div>
    <div v-else-if="state === 'error'" class="home-feed-callout" role="alert"><span>{{ t('search.error') }}</span><button type="button" @click="emit('retry')">{{ t('home.feed.retry') }}</button></div>
    <div v-else-if="state === 'signedOut'" class="search-status">{{ t('search.signedOut') }}</div>
    <div v-else-if="state === 'offline'" class="search-status">{{ t('search.offline') }}</div>
    <div v-if="nothing" class="search-status">{{ withQuery('search.nothing') }}</div>

    <section v-if="top && topRow" class="search-top" :aria-label="t('search.top')">
      <p class="eyebrow">{{ t('search.top') }}</p>
      <button :class="['search-top-card', `kind-${top.kind}`]" type="button" @click="emit('open', top, topRow)" @contextmenu="emit('menu', $event, top, topRow)">
        <span class="search-top-cover"><img v-if="top.cover" :src="top.cover" alt="" draggable="false" /><Music v-else :size="36" :stroke-width="1.6" aria-hidden="true" /></span>
        <span class="search-top-text"><strong><MarqueeText :text="top.title" /></strong><small>{{ t(`home.kind.${top.kind === 'library' ? 'playlist' : top.kind}` as MessageKey) }}<template v-if="top.subtitle"> · {{ top.subtitle }}</template></small></span>
        <span v-if="top.kind !== 'artist'" class="search-top-play" aria-hidden="true"><Play :size="20" :stroke-width="0" fill="currentColor" /></span>
      </button>
    </section>

    <section v-for="row in songRows" :key="row.id" class="search-section" :aria-label="row.title">
      <div class="home-row-heading"><div><p class="eyebrow">{{ t('home.fromYoutube') }}</p><h2>{{ row.title }}</h2></div></div>
      <div class="search-songs">
        <button v-for="card in (expanded.has(row.id) ? row.cards : row.cards.slice(0, SONGS_SHOWN))" :key="card.key" :class="['search-song', { current: isCurrent(card.track) }]" type="button" @click="emit('open', card, row)" @contextmenu="emit('menu', $event, card, row)">
          <span class="search-song-cover" :style="{ background: card.track?.accent || '#2a2f3a' }"><img v-if="card.cover" :src="card.cover" alt="" loading="lazy" draggable="false" /><Play class="search-song-play" :size="14" :stroke-width="0" fill="currentColor" aria-hidden="true" /></span>
          <span class="search-song-text"><strong>{{ card.title }}</strong><small>{{ card.subtitle }}</small></span>
          <span class="search-song-duration">{{ card.track?.duration && card.track.duration !== '--:--' ? card.track.duration : '' }}</span>
        </button>
      </div>
      <button v-if="row.cards.length > SONGS_SHOWN || row.moreParams" class="search-more" type="button" :disabled="moreLoadingId === row.id" @click="showMore(row)">
        <LoaderCircle v-if="moreLoadingId === row.id" class="spin" :size="14" :stroke-width="2" aria-hidden="true" />{{ expanded.has(row.id) ? t('search.less') : t('search.more') }}
      </button>
    </section>

    <section v-if="libraryPlaylists || libraryTracks.length" class="search-section" :aria-label="t('search.inLibrary')">
      <div class="home-row-heading"><div><p class="eyebrow">{{ t('search.inLibraryEyebrow') }}</p><h2>{{ t('search.inLibrary') }}</h2></div></div>
      <div v-if="libraryPlaylists" class="home-row-cards">
        <button v-for="card in libraryPlaylists.cards" :key="card.key" :class="['home-card', 'kind-library', { playing: card.id === playingId }]" type="button" @click="emit('open', card, libraryPlaylists)" @contextmenu="emit('menu', $event, card, libraryPlaylists)">
          <span class="home-card-cover" :style="{ background: card.accent || '#2a2f3a' }"><img v-if="card.cover" :src="card.cover" alt="" loading="lazy" draggable="false" /><span v-else class="home-card-letter">{{ card.title.slice(0, 1).toUpperCase() }}</span></span>
          <strong>{{ card.title }}</strong><small>{{ card.subtitle }}</small>
        </button>
      </div>
      <div v-if="libraryTracks.length" class="search-songs">
        <button v-for="track in shownTracks" :key="track.id" :class="['search-song', { current: isCurrent(track) }]" type="button" @click="emit('play-library', track)" @contextmenu="emit('library-menu', $event, track)">
          <span class="search-song-cover" :style="{ background: track.accent || '#2a2f3a' }"><img v-if="track.coverUrl" :src="track.coverUrl" alt="" loading="lazy" draggable="false" /><Play class="search-song-play" :size="14" :stroke-width="0" fill="currentColor" aria-hidden="true" /></span>
          <span class="search-song-text"><strong>{{ track.title }}</strong><small>{{ track.artist }}<template v-if="track.album"> · {{ track.album }}</template></small></span>
          <span class="search-song-duration">{{ track.duration !== '--:--' ? track.duration : '' }}</span>
        </button>
      </div>
      <button v-if="libraryTracks.length > LIBRARY_SHOWN" class="search-more" type="button" @click="toggle('library')">{{ expanded.has('library') ? t('search.less') : t('search.more') }}</button>
    </section>

    <section v-for="row in listRows" :key="row.id" class="home-row" :aria-label="row.title">
      <div class="home-row-heading"><div><p class="eyebrow">{{ t('home.fromYoutube') }}</p><h2>{{ row.title }}</h2></div></div>
      <div class="home-row-cards">
        <button v-for="card in row.cards" :key="card.key" :class="['home-card', `kind-${card.kind}`]" type="button" @click="emit('open', card, row)" @contextmenu="emit('menu', $event, card, row)">
          <span class="home-card-cover" :style="{ background: card.accent || '#2a2f3a' }"><img v-if="card.cover" :src="card.cover" alt="" loading="lazy" draggable="false" /><span v-else class="home-card-letter">{{ card.title.slice(0, 1).toUpperCase() }}</span></span>
          <strong>{{ card.title }}</strong><small>{{ kindLabel(card) }}</small>
        </button>
      </div>
    </section>
  </div>
</template>

<style>
.search-view { position: relative; z-index: 1; display: grid; grid-template-columns: minmax(0, 1fr); gap: 28px; padding-bottom: 32px; min-width: 0; }
.search-heading { min-width: 0; }
.search-heading h1 { margin: 4px 0 0; overflow: hidden; font-size: clamp(1.6rem, 3vw, 2.4rem); text-overflow: ellipsis; white-space: nowrap; }
.search-heading .eyebrow { margin: 0; }
.search-status { display: flex; align-items: center; gap: 10px; color: #ffffffa6; }
.search-status .spin, .search-more .spin { animation: home-spin 1s linear infinite; }
.search-section { display: grid; gap: 12px; min-width: 0; }
.search-top { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; min-width: 0; }
.search-top .eyebrow { margin: 0; }
.search-top-card { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 18px; max-width: 560px; padding: 16px; border: 1px solid #ffffff14; border-radius: 18px; background: #ffffff0a; color: inherit; font: inherit; text-align: left; cursor: pointer; transition: background .18s ease, transform .18s ease; }
.search-top-card:hover, .search-top-card:focus-visible { background: #ffffff14; transform: translateY(-2px); outline: none; }
.search-top-card:focus-visible { box-shadow: 0 0 0 3px #fff; }
.search-top-cover { display: grid; place-items: center; width: 96px; height: 96px; overflow: hidden; border-radius: 12px; background: #2a2f3a; color: #ffffffb3; }
.search-top-cover img { width: 100%; height: 100%; object-fit: cover; }
.search-top-text { display: grid; gap: 4px; min-width: 0; }
.search-top-text strong { overflow: hidden; font-size: 1.4rem; text-overflow: ellipsis; white-space: nowrap; }
.search-top-text small { overflow: hidden; color: #ffffff99; text-overflow: ellipsis; white-space: nowrap; }
.search-top-play { display: grid; place-items: center; width: 48px; height: 48px; border-radius: 50%; background: #b9f36b; color: #0b0e14; }
.search-songs { display: grid; gap: 2px; }
.search-song { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 14px; min-height: 58px; padding: 6px 10px; border: 0; border-radius: 10px; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
.search-song:hover, .search-song:focus-visible { background: #ffffff0f; outline: none; }
.search-song:focus-visible { box-shadow: inset 0 0 0 2px #fff; }
.search-song.current strong { color: #b9f36b; }
.search-song-cover { position: relative; display: grid; place-items: center; width: 44px; height: 44px; overflow: hidden; border-radius: 8px; }
.search-song-cover img { width: 100%; height: 100%; object-fit: cover; }
.search-song-play { position: absolute; color: #fff; opacity: 0; filter: drop-shadow(0 1px 3px #000); transition: opacity .15s ease; }
.search-song:hover .search-song-play, .search-song:focus-visible .search-song-play { opacity: 1; }
.search-song-text { display: grid; gap: 2px; min-width: 0; }
.search-song-text strong, .search-song-text small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.search-song-text strong { font-size: .95rem; }
.search-song-text small { color: #ffffff80; font-size: .82rem; }
.search-song-duration { color: #ffffff80; font-size: .82rem; font-variant-numeric: tabular-nums; }
.search-more { display: inline-flex; align-items: center; gap: 8px; justify-self: start; min-height: 34px; padding: 0 16px; border: 1px solid #ffffff26; border-radius: 999px; background: none; color: inherit; font: inherit; font-size: .85rem; font-weight: 700; cursor: pointer; }
.search-more:hover, .search-more:focus-visible { background: #ffffff12; outline: none; }
.search-more:focus-visible { box-shadow: 0 0 0 3px #fff; }
.light-theme .search-status, .light-theme .search-song-text small, .light-theme .search-song-duration, .light-theme .search-top-text small { color: #6f7782; }
.light-theme .search-top-card { border-color: #dbe0d9; background: #ffffff99; }
.light-theme .search-song:hover, .light-theme .search-song:focus-visible { background: #eaf1e7; }
.light-theme .search-more { border-color: #c9d0c6; }
@media (prefers-reduced-motion: reduce) { .search-top-card, .search-song-play { transition: none; } .search-status .spin, .search-more .spin { animation: none; } }
</style>
