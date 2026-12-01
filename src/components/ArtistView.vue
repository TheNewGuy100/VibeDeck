<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ArrowLeft, LoaderCircle, Music, Play, Radio, Shuffle, UserRound } from '@lucide/vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import type { HomeCard, HomeRow } from '../services/home-feed';
import type { RadioSeed } from '../services/radio';
import { allSongsCard, artistRows, artistSongsRow, squarePhoto, type ArtistPage } from '../services/artist';

const props = defineProps<{
  locale: Locale;
  /** Known before the page loads. */
  name: string;
  page: ArtistPage | null;
  failed: boolean;
  currentTrackId: string | null;
  playingId: string | null;
}>();
const emit = defineEmits<{
  open: [card: HomeCard, row: HomeRow];
  menu: [event: MouseEvent, card: HomeCard, row: HomeRow];
  /** Play the artist: all the songs when there is such a list, otherwise the ones on the page. */
  play: [card: HomeCard, row: HomeRow, shuffle: boolean];
  radio: [seed: RadioSeed, name: string];
  back: [];
  retry: [];
}>();

const t = (key: MessageKey) => translate(props.locale, key);
const SONGS_SHOWN = 5;
const aboutOpen = ref(false);
watch(() => props.page?.id, () => { aboutOpen.value = false; });
const songs = computed(() => (props.page ? artistSongsRow(props.page, t('artist.songs')) : null));
const rows = computed(() => (props.page ? artistRows(props.page) : []));
const allSongs = computed(() => (props.page ? allSongsCard(props.page, t('artist.songs')) : null));
function playArtist(shuffle: boolean) {
  const row = songs.value;
  const card = allSongs.value ?? row?.cards[0];
  if (row && card) emit('play', card, row, shuffle);
}
const kindLabel = (card: HomeCard) => card.subtitle || t(`home.kind.${card.kind === 'library' ? 'playlist' : card.kind}` as MessageKey);
</script>

<template>
  <div class="artist-view">
    <button class="artist-back" type="button" @click="emit('back')"><ArrowLeft :size="16" :stroke-width="2" aria-hidden="true" />{{ t('artist.back') }}</button>

    <header class="artist-hero">
      <span class="artist-photo"><img v-if="page?.cover" :src="squarePhoto(page.cover)" alt="" referrerpolicy="no-referrer" draggable="false" /><UserRound v-else :size="56" :stroke-width="1.4" aria-hidden="true" /></span>
      <div class="artist-heading">
        <p class="eyebrow">{{ t('home.kind.artist') }}</p>
        <h1>{{ page?.name || name }}</h1>
        <p v-if="page?.subtitle" class="artist-audience">{{ page.subtitle }}</p>
        <div v-if="songs?.cards.length || page?.radio" class="artist-actions">
          <button v-if="songs?.cards.length" class="artist-play" type="button" @click="playArtist(false)"><Play :size="16" :stroke-width="0" fill="currentColor" aria-hidden="true" />{{ t('menu.play') }}</button>
          <button v-if="songs?.cards.length" type="button" @click="playArtist(true)"><Shuffle :size="16" :stroke-width="2" aria-hidden="true" />{{ t('menu.shuffle') }}</button>
          <button v-if="page?.radio" class="artist-radio" type="button" @click="emit('radio', page.radio, page.name)"><Radio :size="16" :stroke-width="2" aria-hidden="true" />{{ t('artist.radio') }}</button>
        </div>
      </div>
    </header>

    <div v-if="failed" class="home-feed-callout" role="alert"><span>{{ t('artist.error') }}</span><button type="button" @click="emit('retry')">{{ t('home.feed.retry') }}</button></div>
    <div v-else-if="!page" class="search-status" role="status"><LoaderCircle class="spin" :size="18" :stroke-width="2" aria-hidden="true" />{{ t('artist.loading') }}</div>

    <section v-if="songs?.cards.length" class="search-section" :aria-label="songs.title">
      <div class="home-row-heading"><div><h2>{{ songs.title }}</h2></div></div>
      <div class="search-songs">
        <button v-for="card in songs.cards.slice(0, SONGS_SHOWN)" :key="card.key" :class="['search-song', { current: card.track?.id === currentTrackId }]" type="button" @click="emit('open', card, songs)" @contextmenu="emit('menu', $event, card, songs)">
          <span class="search-song-cover" :style="{ background: card.track?.accent || '#2a2f3a' }"><img v-if="card.cover" :src="card.cover" alt="" loading="lazy" draggable="false" /><Play class="search-song-play" :size="14" :stroke-width="0" fill="currentColor" aria-hidden="true" /></span>
          <span class="search-song-text"><strong>{{ card.title }}</strong><small>{{ card.subtitle }}</small></span>
          <span class="search-song-duration">{{ card.track?.duration && card.track.duration !== '--:--' ? card.track.duration : '' }}</span>
        </button>
      </div>
      <button v-if="allSongs" class="search-more" type="button" @click="emit('open', allSongs, songs)">{{ t('artist.allSongs') }}</button>
    </section>

    <section v-for="row in rows" :key="row.id" class="home-row" :aria-label="row.title">
      <div class="home-row-heading"><div><h2>{{ row.title }}</h2></div></div>
      <div class="home-row-cards">
        <button v-for="card in row.cards" :key="card.key" :class="['home-card', `kind-${card.kind}`, { playing: card.id === playingId }]" type="button" @click="emit('open', card, row)" @contextmenu="emit('menu', $event, card, row)">
          <span class="home-card-cover" :style="{ background: card.accent || '#2a2f3a' }"><img v-if="card.cover" :src="card.cover" alt="" loading="lazy" draggable="false" /><Music v-else :size="30" :stroke-width="1.5" aria-hidden="true" /></span>
          <strong>{{ card.title }}</strong><small>{{ kindLabel(card) }}</small>
        </button>
      </div>
    </section>

    <section v-if="page?.description" class="search-section" :aria-label="t('artist.about')">
      <div class="home-row-heading"><div><h2>{{ t('artist.about') }}</h2></div></div>
      <p :class="['artist-about', { open: aboutOpen }]">{{ page.description }}</p>
      <button class="search-more" type="button" @click="aboutOpen = !aboutOpen">{{ aboutOpen ? t('search.less') : t('search.more') }}</button>
    </section>
  </div>
</template>

<style>
.artist-view { position: relative; z-index: 1; display: grid; grid-template-columns: minmax(0, 1fr); gap: 28px; padding-bottom: 32px; min-width: 0; }
.artist-back { display: inline-flex; align-items: center; gap: 8px; justify-self: start; min-height: 34px; padding: 0 14px 0 10px; border: 1px solid #ffffff1f; border-radius: 999px; background: none; color: inherit; font: inherit; font-size: .85rem; font-weight: 700; cursor: pointer; }
.artist-hero { display: flex; align-items: center; gap: 28px; min-width: 0; }
.artist-photo { display: grid; place-items: center; flex: 0 0 auto; width: 176px; height: 176px; overflow: hidden; border-radius: 50%; background: #1a1e27; color: #ffffff80; box-shadow: 0 18px 44px #0009; }
.artist-photo img { width: 100%; height: 100%; object-fit: cover; }
.artist-heading { display: grid; gap: 8px; min-width: 0; }
.artist-heading .eyebrow, .artist-audience { margin: 0; }
.artist-heading h1 { margin: 0; font-size: clamp(1.8rem, 4vw, 3rem); line-height: 1.1; overflow-wrap: anywhere; }
.artist-audience { color: #ffffff99; }
.artist-actions { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 8px; }
.artist-actions button { display: inline-flex; align-items: center; gap: 8px; min-height: 42px; padding: 0 20px; border: 1px solid #ffffff26; border-radius: 999px; background: #ffffff0a; color: inherit; font: inherit; font-weight: 700; cursor: pointer; }
.artist-actions .artist-play { border-color: transparent; background: #b9f36b; color: #0b0e14; }
.artist-about { display: -webkit-box; max-width: 760px; margin: 0; overflow: hidden; color: #ffffffa6; line-height: 1.6; white-space: pre-line; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; }
.artist-about.open { display: block; }
/* An artist is a person, here and in the search: a round picture with the name under its middle. */
.home-card.kind-artist { text-align: center; }
.home-card.kind-artist .home-card-cover { border-radius: 50%; }
.search-top-card.kind-artist .search-top-cover { border-radius: 50%; }
html.layout-mobile .artist-hero { flex-direction: column; gap: 14px; text-align: center; }
html.layout-mobile .artist-photo { width: 148px; height: 148px; }
html.layout-mobile .artist-actions { justify-content: center; }
.light-theme .artist-audience, .light-theme .artist-about { color: #6f7782; }
.light-theme .artist-back, .light-theme .artist-actions button:not(.artist-play) { border-color: #c9d0c6; }
</style>
