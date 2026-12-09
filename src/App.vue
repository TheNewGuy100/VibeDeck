<script setup lang="ts">
import { shownAlbum, shownArtist } from './services/artist';
import { nextFocusIndex, type FocusDirection } from './services/tv-focus';
import { useSharpCover } from './services/sharp-cover';
import { isLocale, translate, type Locale, type MessageKey } from './i18n';
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, reactive, ref, shallowRef, watch, watchEffect } from 'vue';
import { type LibraryItem, type LibrarySource, type Playlist, type PlaylistMode } from './models/library';
import type { ImportLocalPathsRequest, LocalImportFileResult, LocalImportProgress, LocalLibraryCatalog, OrphanReport } from './interfaces/library';
import { isCurrentPlayerEndEvent, type NativeSeekIntent, type NativeSeekRequest, type PlayerConnection, type PlayerQueuePanelEvents, type PlayerQueueTrack, type PlayerSnapshot, type VolumeIntent } from './interfaces/player';
import { googleSyncService } from './services/google-sync';
import { exportAppLogs, getAppLogs, getAppWebviews, getYouTubePlaylistDebugState, listenAppLogs, setAppWebviewVisible, writeAppLog, type AppLogEntry, type AppWebviewInfo, type LogLevel } from './services/app-logs';
import { CircleCheck, ExternalLink, Link2, FolderOpen, Heart, House, Library, ListEnd, ListStart, LoaderCircle, Menu, Music, Pause, Pencil, Play, Repeat, ScrollText, Search, Settings, Shuffle, SkipBack, SkipForward, Trash2, UserRound, Volume2, VolumeX, ListPlus, ListX, Plus, MicVocal, RefreshCw, Radio , Lock } from '@lucide/vue';
import PlaylistDownloadButton from './components/PlaylistDownloadButton.vue';
import { cacheNotice, refreshStalePlaylists, setWifiOnly, signalPlayerBusy, trackMark, useTrackCache, wifiOnly } from './services/track-cache';
import { netState, recheckConnectivity } from './services/connectivity';
import VisualizerCanvas, { type VisualizerKind } from './visualizers/VisualizerCanvas.vue';
import VisualizerControls from './visualizers/VisualizerControls.vue';
import VisualizerPicker from './visualizers/VisualizerPicker.vue';
import { currentLocale, t, tn } from './i18n/current';
import PlaylistShuffleButton from './components/PlaylistShuffleButton.vue';
import LyricsPanel from './components/LyricsPanel.vue';
import LyricsStrip from './components/LyricsStrip.vue';
import { lyricsStore, lyricsSubject } from './services/lyrics';
import SubscriptionNotice from './components/SubscriptionNotice.vue';
import { isPlanRefusal, youtubePlan } from './services/youtube-plan';
import QueuePanel from './components/QueuePanel.vue';
import MixRoom from './components/MixRoom.vue';
import MixRemote from './components/MixRemote.vue';
import VirtualList from './components/VirtualList.vue';
import MarqueeText from './components/MarqueeText.vue';
import FlowIndicator from './components/FlowIndicator.vue';
import { createDoubleTap, flowTarget, ownsSidewaysTouch, swipeDirection, type FlowAvailability, type FlowPlace, playerSwipe } from './services/gestures';
import { COMMIT_SHARE, coverStep, fadeInCover, moveCovers, releaseCovers, type Cover, contentPanes, dragOffset, drawerOffset, follow, playerCommits, playerOffset, release, slideTo } from './services/carousel';
import AudioSettingsPanel from './components/AudioSettings.vue';
import { applyAudioSettings, loadAudioSettings } from './services/audio-settings';
import { loadSimulateTouch, saveSimulateTouch, setPhoneWindow, setTouchSimulation, shouldSimulateTouch, touchSimulationAvailable } from './services/touch-simulation';
import PlayerProgress from './components/PlayerProgress.vue';
import { createLevelsFeed, createPositionFeed } from './visualizers/levels-feed';
import { asMascotLogic, DEFAULT_MASCOT_LOGIC, DEFAULT_MASCOT_QUICK_LINE, type MascotLogic } from './visualizers/mascot-logic';
import HomeView, { type HomeFeedState, type HomeHero } from './components/HomeView.vue';
import ContextMenu, { type ContextMenuItem } from './components/ContextMenu.vue';
import ArtistView from './components/ArtistView.vue';
import { loadArtist, namesAnArtist, trackArtists, type ArtistPage, type ArtistRef } from './services/artist';
import SearchView, { type SearchState } from './components/SearchView.vue';
import { cardOf, searchLibrary, searchRows, searchYoutube, searchYoutubeMore, type SearchRow, type YoutubeSearchResults } from './services/search';
import { editQueue, type QueueEditPlace } from './services/queue-edit';
import { commands as mixCommands, remoteLink, remoteRefusal, remoteState, sendCommand as sendMixCommand, type RemoteCommand } from './services/mix-remote';
import { cachedHomeFeed, feedRows, greetingKey, HOME_LIST_PREFIX, isHomeListId, loadHomeFeed, orderByRecent, rememberRecent, rowTracks, type HomeCard, type HomeFeed, type HomeRow } from './services/home-feed';
import PlaylistLoadingOverlay from './components/PlaylistLoadingOverlay.vue';
import AccountHub from './components/AccountHub.vue';
import { youtubeProfile } from './services/youtube-profile';
import { applyFavorite, favoriteKey, favoritePlaylists, favoritesService, isFavoritesPlaylistId, toFavoriteItem, type FavoriteItem } from './services/favorites';
import LogsDrawer from './components/LogsDrawer.vue';
import LibraryManager from './components/LibraryManager.vue';
import ToastStack from './components/ToastStack.vue';
import { toasts, type ToastInput, type ToastTone } from './services/toasts';
import { blockBrowserMenu } from './services/native-behaviour';
import { isRadioId, mirroredRadio, radioListId, radioQueueIndex, radioRepeatMode, songRadioSeed, startRadioTracks, type RadioSeed } from './services/radio';
import UpdateNotice from './components/UpdateNotice.vue';
import UpdateSettings from './components/UpdateSettings.vue';
import { dismissUpdateNotice, startUpdates, updateNotice } from './services/updates';
import ConnectivityBadge from './components/ConnectivityBadge.vue';
import { playlistProgressPercent, playlistProgressText } from './services/library-sync/sync-status';
import { activationFailureReason } from './services/playback-diagnostics';
import { buildMediaUpdate, isAndroidDevice, onMediaCommand, seekPercent, sendMediaUpdate, type MediaCommandEvent } from './services/media-session';
import { isAbortError, libraryOrchestrator, setPrefetchPreference, useLibrarySnapshot, YOUTUBE_PROVIDER_ID } from './services/library-sync';
import { isOfflineBlocked, isTrackUnavailable, playableTracks, unavailableLabel, unavailableMessage, unavailableReasonOf } from './services/track-availability';
import { pickCovers, summarizeLibraries, uniqueLocalTracks } from './services/library-manager';
import MusicPickerMenu from './components/MusicPickerMenu.vue';
import TrackArtworkViewer from './components/TrackArtworkViewer.vue';
import { VISUALIZER_DEFAULTS } from './visualizers/visualizer-defaults';
import SegmentedControl from './components/SegmentedControl.vue';
import VisualizerTrackArtwork from './visualizers/VisualizerTrackArtwork.vue';
import { DEFAULT_SERPENT_RESOLUTION } from './visualizers/visualizer-performance';
import { shouldRevealPlaylistTracks } from './services/playlist-loader';
import { firstAllowedIndex, createQueueContext, createQueueMoveIntent, createSelectedTrackQueue, freshShuffledContext, isCurrentPlayerRequest, preparationTargets, nextQueueIndex, nextRepeatMode, playingRowIndex, queueForRepeatTransition, queueIndexForTrack, sameTrackByTitleAndArtist, type PlayerRequest, type RepeatMode } from './services/player-state';
import { terminalBehaviorForRepeatMode } from './interfaces/player';
import { reconcilePlayerSnapshot, seekSnapshotMatchesIntent, volumeSnapshotMatchesIntent } from './services/player-sync';
import { extractNativePaths, isTauriRuntime, localLibraryService, localPlaybackErrorMessage, localPlaylistToPlaylist, requireNativePaths, selectedDialogPaths, summarizeLocalImport } from './services/local-library';
import { normalizeBridgeError } from './interfaces/bridge';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { invoke } from './services/native';
const Serpents3D = defineAsyncComponent(() => import('./visualizers/Serpents3D.vue'));

type Screen = 'home' | 'libraries' | 'playlist' | 'search' | 'artist';
/** auto: the detected device; desktop and tv force a layout (to test designs). */
type LayoutMode = 'auto' | 'desktop' | 'mobile' | 'tv';
type UserSettings = { language: Locale; layoutMode: LayoutMode; darkMode: boolean; developerMode: boolean; visualizer: VisualizerKind; mascotLogic: MascotLogic; mascotQuickLine: boolean; serpentDensity: number; serpentDetail: number; serpentGlow: number; serpentResolution: number; volume: number; isMuted: boolean; repeatMode: RepeatMode; lastPlaylistId: string | null; visualizerSensitivity: number; visualizerSmoothing: number; visualizerIntensity: number; visualizerMotion: number; mascotBassSensitivity: number; mascotBassDistance: number; bassMinHz: number; bassMaxHz: number; energyMinHz: number; energyMaxHz: number; voiceMinHz: number; voiceMaxHz: number; motionMinHz: number; motionMaxHz: number };

// Playlist downloads (D-019): loads the choice per playlist and follows the cache worker.
useTrackCache();
// Notices from the cache (not enough disk) reach the user as a toast.
watch(cacheNotice, (notice) => { if (notice) showToast(notice.text, 'warning'); });
// What the room refused to add is said where the menu was used, even with the Mix Room sheet closed.
watch(remoteRefusal, (refusal) => { if (refusal) showToast(t(`mixRemote.refusal.${refusal}` as Parameters<typeof t>[0]), 'warning'); });

// Without a connection only the downloaded YouTube tracks play (D-020): the rest stay listed but blocked,
// and the queue steps over them. This comes and goes with the network, so it is never stored on a track.
const offlineNow = computed(() => netState.value !== 'online');
function effectiveReason(item: LibraryItem) {
  return unavailableReasonOf(item) ?? (isOfflineBlocked(item, offlineNow.value, trackMark(item) === 'saved') ? 'offline' as const : undefined);
}
function isBlocked(item: LibraryItem | undefined): boolean {
  return Boolean(item) && effectiveReason(item as LibraryItem) !== undefined;
}
function blockedMessage(item: LibraryItem): string {
  return unavailableMessage(item, effectiveReason(item));
}
/** The tracks a queue built now may contain: playable, and (offline) already saved. */
function playableNow(tracks: LibraryItem[]): LibraryItem[] {
  return tracks.filter((track) => !isBlocked(track));
}
const userSettingsKey = 'vibedeck:user-settings';
const savedSettings = loadUserSettings();

const screen = ref<Screen>('home');
const query = ref('');
const selectedPlaylistId = ref('local');
const localTracks = ref<LibraryItem[]>([]);
const localCatalog = ref<LocalLibraryCatalog>({ version: 1, playlists: [] });
const localLibraryLoading = ref(false);
const localLibraryError = ref<string | null>(null);
const localStaleTrackCount = ref(0);
const localImport = ref<{ operationId: string; processed: number; total: number; currentPath: string; files: LocalImportFileResult[]; cancelled: boolean } | null>(null);
const libraryManager = ref<InstanceType<typeof LibraryManager> | null>(null);
const orphanReport = ref<OrphanReport | null>(null);
const libraryBusy = ref(false);
const favoriteItems = ref<FavoriteItem[]>([]);
let favoriteSequence = 0;
const sync = useLibrarySnapshot();
const youtubeSync = computed(() => sync.value.providers.find((provider) => provider.id === YOUTUBE_PROVIDER_ID));
// Playlists with downloads on are read again once per connection when their listing is old, one at a
// time and in the background; the cache worker then reconciles with the cloud on its own (D-019).
let staleListingsStarted = false;
watch(() => [youtubeSync.value?.auth, youtubeSync.value?.listing] as const, ([auth, listing]) => {
  if (auth !== 'connected') { staleListingsStarted = false; return; }
  if (staleListingsStarted || listing !== 'ready') return;
  staleListingsStarted = true;
  void refreshStalePlaylists((id) => libraryOrchestrator.ensureLoaded(YOUTUBE_PROVIDER_ID, id, { priority: 'background', force: true }));
}, { immediate: true });
/** Online playlists and their load state come from the orchestrator; nothing here writes to them. */
const onlinePlaylists = computed<Playlist[]>(() => youtubeSync.value?.playlists.map((entry) => entry.playlist) ?? []);
const googleConnected = computed(() => youtubeSync.value?.auth === 'connected');
// Who is signed in; forgotten the moment the account goes.
watch(googleConnected, (connected) => { if (!connected) youtubeProfile.forget(); else if (isTauriRuntime()) void youtubeProfile.load(); }, { immediate: true });
// Subscribed in the meantime: the library that was refused is asked for again.
watch(() => youtubePlan.plan.value, (plan, before) => { if (before === 'free' && plan === 'subscriber') void refreshProviderListing('youtube'); });
// A fresh look whenever an account is connected, at startup too: it may have subscribed or stopped since.
watch(googleConnected, (connected) => { if (connected && isTauriRuntime()) void youtubePlan.start().then(() => youtubePlan.check()); }, { immediate: true });
const playlistLoadById = computed(() => new Map((youtubeSync.value?.playlists ?? []).map((entry) => [entry.id, entry])));
const loadingPlaylistId = computed(() => youtubeSync.value?.playlists.find((entry) => entry.status === 'loading')?.id ?? null);
const fullyLoadedPlaylists = computed(() => new Set((youtubeSync.value?.playlists ?? []).filter((entry) => entry.status === 'complete').map((entry) => entry.id)));
/**
 * Lists opened from the Home that are not in the library (a mix, an album, a row of songs), loaded on demand.
 * Only the one being browsed and the one the queue plays from are kept.
 */
const homeLists = ref<Playlist[]>([]);
const homePlaylistLoading = ref(false);
const currentTrack = ref<LibraryItem | null>(null);
const artworkViewerTrack = ref<LibraryItem | null>(null);
const artworkViewerOrigin = ref<HTMLElement | null>(null);
const queue = ref<LibraryItem[]>([]);
const queuePlaylistId = ref<string | null>(null);
const queueSource = ref<Playlist['source']>('local');
const queueGeneration = ref(0);
const queueIndex = ref(-1);
const queueShuffled = ref(false);
const queueActivationPending = ref(false);
const queuePanelOpen = ref(false);
// A debug APK bundles the production frontend, so the Mix Room alpha can also be switched on with VITE_MIX_ROOM=1 at build time.
const isDevelopmentBuild = import.meta.env.DEV || import.meta.env.VITE_MIX_ROOM === '1';
/** TV only: the player screen (player, visualizer and queue) slides in from the right, over the whole window. */
const tvPlayerOpen = ref(false);
/** TV: how far the track is, for the ring around the cover on the edge tab (0 to 1). */
const tvTabProgress = computed(() => (duration.value > 0 ? Math.min(1, Math.max(0, currentTime.value / duration.value)) : 0));
/** TV: the focus is on the last column of the content, so one more Right opens the player (the edge lights up). */
const tvEdgeHint = ref(false);
const tvEdgeElement = ref<HTMLElement | null>(null);
const tvTabElement = ref<HTMLElement | null>(null);
watchEffect(() => {
  for (const element of [tvEdgeElement.value, tvTabElement.value]) element?.toggleAttribute('data-hint', tvEdgeHint.value);
});
/**
 * TV player screen, visualizer-only mode: after a while without input the controls fade out and the queue slides
 * all the way out, leaving the visualizer with the cover and title. The first input after that only brings them
 * back (it is not acted on); from then on input works as usual.
 */
const TV_IDLE_MS = 15000;
const tvPlayerIdle = ref(false);
let tvIdleTimer: number | undefined;
let tvSwallowClick = false;
function scheduleTvIdle() {
  if (tvIdleTimer !== undefined) window.clearTimeout(tvIdleTimer);
  tvIdleTimer = undefined;
  if (!tvLayout.value || !tvPlayerOpen.value) return;
  tvIdleTimer = window.setTimeout(() => {
    tvIdleTimer = undefined;
    if (tvLayout.value && tvPlayerOpen.value) tvPlayerIdle.value = true;
  }, TV_IDLE_MS);
}
/** Any input on the player screen: leaves the visualizer-only mode (swallowing that key or press) and restarts the wait. */
function wakeTvPlayer(event: Event) {
  if (!tvLayout.value || !tvPlayerOpen.value) return;
  if (tvPlayerIdle.value) {
    tvPlayerIdle.value = false;
    if (event.type === 'keydown' || event.type === 'pointerdown') {
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.type === 'pointerdown') tvSwallowClick = true;
    }
  }
  scheduleTvIdle();
}
/** The click that follows a waking press is not acted on either. */
function swallowWakingClick(event: Event) {
  if (!tvSwallowClick) return;
  tvSwallowClick = false;
  event.preventDefault();
  event.stopImmediatePropagation();
}
const TV_WAKE_EVENTS = ['keydown', 'pointerdown', 'pointermove', 'wheel', 'touchstart'] as const;
/** TV menu: long sections show their first playlists and a "see all" link to Sources. */
const TV_SIDEBAR_LIMIT = 6;
function sidebarItems<T>(items: T[]): T[] {
  return tvLayout.value ? items.slice(0, TV_SIDEBAR_LIMIT) : items;
}
/** A playlist has no cover of its own: the first track that has one stands in for it. */
function playlistCover(playlist: Playlist): string | undefined {
  return playlist.tracks.find((track) => track.coverUrl)?.coverUrl;
}
/** A steady color per playlist for the letter tile when there is no cover. */
function playlistAccent(playlist: Playlist): string {
  let hash = 0;
  for (const char of playlist.id) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return `hsl(${hash % 360} 32% 26%)`;
}
function trackCountLabel(count: number): string {
  return `${count} ${t(count === 1 ? 'sidebar.track' : 'sidebar.tracks')}`;
}
function openTvPlayer() {
  // With nothing to play every control of the player is disabled: the remote's focus would have nowhere to go.
  if (!currentTrack.value) { showToast(t('player.openPlaylist'), 'info'); return; }
  tvPlayerOpen.value = true;
  queuePanelOpen.value = true;
  void nextTick(() => document.querySelector<HTMLElement>('.tv-player-screen.open .play-button')?.focus());
}
function closeTvPlayer() {
  tvPlayerOpen.value = false;
  queuePanelOpen.value = false;
  // Back in the content, focus returns to where it was before the player opened.
  void nextTick(() => focusTvZone('content'));
}
if (typeof document !== 'undefined') watchEffect(() => document.documentElement.classList.toggle('tv-player-open', tvPlayerOpen.value));
const isPlaying = ref(false);
const repeatMode = ref<RepeatMode>(savedSettings.repeatMode);
const rememberedPlaylistId = ref<string | null>(savedSettings.lastPlaylistId);
const nativeTrackEnded = ref(false);
const darkMode = ref(savedSettings.darkMode);
// The colour roles (styles/shared/tokens.css) read the theme from <html>. `.light-theme` stays for what is not migrated.
if (typeof document !== 'undefined') watchEffect(() => { document.documentElement.dataset.theme = darkMode.value ? 'dark' : 'light'; });
const developerMode = ref(savedSettings.developerMode);
const selectedVisualizer = ref<VisualizerKind>(savedSettings.visualizer);
const serpentDensity = ref(savedSettings.serpentDensity);
const serpentDetail = ref(savedSettings.serpentDetail);
const serpentGlow = ref(savedSettings.serpentGlow);
const serpentResolution = ref(savedSettings.serpentResolution);
const settingsOpen = ref(false);
onBeforeUnmount(blockBrowserMenu());
if (isTauriRuntime()) void startUpdates();
if (isTauriRuntime()) void youtubePlan.start();
const settingsSection = ref<'general' | 'audio' | 'visualizer' | 'developer'>('general');
const audioSettings = ref(loadAudioSettings());
// Also on start: the engine begins flat.
watch(audioSettings, (settings) => void applyAudioSettings(settings, isTauriRuntime()).catch(() => showToast(t('eq.error'))), { immediate: true });
const visualizerOpen = ref(false);
const spectrogramOpen = ref(false);
const normalVisualizer = ref<Exclude<VisualizerKind, 'spectrogram'>>(selectedVisualizer.value === 'spectrogram' ? 'mascot' : selectedVisualizer.value);
const audio = ref<HTMLAudioElement>();
const fileInput = ref<HTMLInputElement>();
const folderInput = ref<HTMLInputElement>();
const currentTime = ref(0);
const duration = ref(0);
const positionFeed = createPositionFeed(currentTime, duration);
// The TV tab's progress ring reads a CSS variable set on the ring itself: App does not re-render with the position,
// and the page's style is not recalculated (set on <html>, it made the browser restyle every element, ~340 ms on a TV).
const tvTabCover = ref<HTMLElement | null>(null);
watchEffect(() => tvTabCover.value?.style.setProperty('--progress', String(tvTabProgress.value)));
const visualizerLevels = shallowRef<number[]>([]);
/** The levels and the position reach the components that draw them without App re-rendering (see levels-feed). */
const visualizerFeed = createLevelsFeed(visualizerLevels);
// What the listener chose on the desktop layout. It is not what comes out where there is no volume control
// (see `fixedVolume`), and those places never overwrite it.
const volume = ref(savedSettings.volume);
const isMuted = ref(savedSettings.isMuted);
const visualizerSensitivity = ref(savedSettings.visualizerSensitivity);
// The choice holds in and out of developer mode; only the controls, the graph and the indicators are developer tools.
const mascotLogic = ref<MascotLogic>(asMascotLogic(savedSettings.mascotLogic));
const mascotQuickLine = ref(savedSettings.mascotQuickLine !== false);
/** The graph is for a tuning session: it is not remembered. */
const mascotScope = ref(false);
const visualizerSmoothing = ref(savedSettings.visualizerSmoothing);
const visualizerIntensity = ref(savedSettings.visualizerIntensity);
const visualizerMotion = ref(savedSettings.visualizerMotion);
const mascotBassSensitivity = ref(savedSettings.mascotBassSensitivity);
const mascotBassDistance = ref(savedSettings.mascotBassDistance);
const bassMinHz = ref(savedSettings.bassMinHz);
const bassMaxHz = ref(savedSettings.bassMaxHz);
const energyMinHz = ref(savedSettings.energyMinHz);
const energyMaxHz = ref(savedSettings.energyMaxHz);
const voiceMinHz = ref(savedSettings.voiceMinHz);
const voiceMaxHz = ref(savedSettings.voiceMaxHz);
const motionMinHz = ref(savedSettings.motionMinHz);
const motionMaxHz = ref(savedSettings.motionMaxHz);
const usingNativeAudio = ref(false);
const dropTarget = ref<string | null>(null);
const playlistModes = ref<Record<string, PlaylistMode>>({ local: 'local' });
const playlistSettingsOpen = ref(false);
const playlistSettingsId = ref<string | null>(null);
const playlistSettingsMode = ref<PlaylistMode>('local');
const appLogs = ref<AppLogEntry[]>([]);
const logsOpen = ref(false);
/** The side menu is a drawer on narrow screens; on the desktop it is always visible and this is unused. */
const navOpen = ref(false);
/** The same 760 px as mobile.css: below it the menu is a modal drawer, above it a fixed column. */
const narrowQuery = typeof window !== 'undefined' && typeof window.matchMedia === 'function' ? window.matchMedia('(max-width: 760px)') : null;
const narrowViewport = ref(narrowQuery?.matches ?? false);
// One language for the whole app: what has no `locale` prop reads the same ref.
const locale = currentLocale;
locale.value = isLocale(savedSettings.language) ? savedSettings.language : 'pt-BR';
// Android writes notifications with the interface gone, so it keeps the language too.
if (isAndroidDevice()) watch(locale, (language) => void invoke('set_app_language', { language }).catch(() => {}), { immediate: true });
const layoutMode = ref<LayoutMode>(savedSettings.layoutMode);
// The phone layout: the window is narrow, or the Layout setting forces the phone design (to test it on desktop).
const narrow = computed(() => layoutMode.value === 'mobile' || (layoutMode.value === 'auto' && narrowViewport.value));
// The TV layout (the header inside the sidebar). Detected from the device (the native bridge VibeDeckDevice
// asks the system; the user agent is a fallback). The Layout setting can force it on or off, to test designs.
const detectedTvDevice = (() => {
  try {
    const bridge = (window as unknown as { VibeDeckDevice?: { isTelevision?: () => boolean } }).VibeDeckDevice;
    if (bridge?.isTelevision?.() === true) return true;
    if (typeof navigator !== 'undefined' && /Android TV|GoogleTV|AFT[A-Z]/.test(navigator.userAgent)) return true;
    return typeof localStorage !== 'undefined' && localStorage.getItem('vibedeck:layout-mode') === 'tv';
  } catch {
    return false;
  }
})();
const tvLayout = computed(() => layoutMode.value === 'tv' || (layoutMode.value === 'auto' && detectedTvDevice));
/** No volume control on screen (the TV and phone layouts, and Android, where the device owns the volume): the
 *  sound is full. The native player is told the policy and applies it itself. */
const fixedVolume = computed(() => isAndroidDevice() || tvLayout.value || narrow.value);
// Development tool: the mouse acts as a finger in the mobile layout (see services/touch-simulation).
const canSimulateTouch = ref(false);
const simulateTouch = ref(loadSimulateTouch());
if (isTauriRuntime()) void touchSimulationAvailable().then((available) => { canSimulateTouch.value = available; }).catch(() => undefined);
watch(simulateTouch, saveSimulateTouch);
const touchSimulated = computed(() => shouldSimulateTouch({ available: canSimulateTouch.value, android: isAndroidDevice(), layoutMode: layoutMode.value, wanted: simulateTouch.value }));
// Development tool: picking the Mobile layout on the desktop gives the window a phone's shape (the same builds).
const phoneWindow = computed(() => canSimulateTouch.value && !isAndroidDevice() && layoutMode.value === 'mobile');
watch(phoneWindow, (enabled) => void setPhoneWindow(enabled).catch(() => showToast(t('dev.window.error'))));
// Nothing is sent until the tool first turns on: elsewhere the engine is never touched.
watch(touchSimulated, (enabled) => void setTouchSimulation(enabled).catch(() => showToast(t('dev.touch.error'))));
if (typeof document !== 'undefined') watchEffect(() => document.documentElement.classList.toggle('tv-layout', tvLayout.value));
// Leaving the TV layout (the Layout setting) closes its player screen, so no TV state lingers on desktop or phone.
watch(tvLayout, (isTv) => { if (!isTv && tvPlayerOpen.value) { tvPlayerOpen.value = false; queuePanelOpen.value = false; } });
// TV and the phone's expanded player show the cover large, so a sharper one is loaded; elsewhere nothing extra loads.
const largeCoverOnPhone = ref(false);
const tvSharpCover = useSharpCover(() => (tvLayout.value || largeCoverOnPhone.value ? currentTrack.value?.coverUrl : undefined));
// TV: the settings dialog takes the focus when it opens (the current section), and gives it back on closing.
let tvFocusBeforeSettings: HTMLElement | null = null;
watch(settingsOpen, (open) => {
  if (!tvLayout.value) return;
  if (open) {
    tvFocusBeforeSettings = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    void nextTick(() => {
      const current = document.querySelector<HTMLElement>('.settings-overlay .settings-nav > button.selected');
      if (current) focusTv(current); else focusTvZone('overlay');
    });
  } else {
    const back = tvFocusBeforeSettings;
    tvFocusBeforeSettings = null;
    void nextTick(() => { if (back?.isConnected && tvVisible(back)) focusTv(back); else focusTvZone('content'); });
  }
});
watch(tvPlayerOpen, (open) => {
  tvPlayerIdle.value = false;
  if (open) scheduleTvIdle();
  else if (tvIdleTimer !== undefined) { window.clearTimeout(tvIdleTimer); tvIdleTimer = undefined; }
});
if (typeof document !== 'undefined') watchEffect(() => document.documentElement.classList.toggle('tv-player-idle', tvPlayerIdle.value));
if (typeof document !== 'undefined') watchEffect(() => document.documentElement.classList.toggle('layout-mobile', narrow.value));
function onNarrowChange(event: MediaQueryListEvent) {
  narrowViewport.value = event.matches;
  if (!event.matches) navOpen.value = false;
}
narrowQuery?.addEventListener('change', onNarrowChange);
onBeforeUnmount(() => narrowQuery?.removeEventListener('change', onNarrowChange));
const appWebviews = ref<AppWebviewInfo[]>([]);
const changingWebviewLabel = ref<string | null>(null);
const VISUALIZER_POLL_INTERVAL_MS = 16;
/** After a track starts, wait this long before preparing the next one, so its own buffering goes first. */
const NEXT_TRACK_PREPARE_DELAY_MS = 400;
/** How many of the next online tracks are kept prepared, so quick skipping still finds one ready. */
const NEXT_TRACKS_TO_PREPARE = 3;
let unlistenLogs: (() => void) | undefined;
let logsRefreshTimer: number | undefined;
let audioPositionTimer: number | undefined;
let audioLevelTimer: number | undefined;
let visualizerRequestPending = false;
let visualizerRequestGeneration = 0;
let nativeSeekTimer: number | undefined;
let nativeSeekSequence = 0;
let nativeSeekHoldUntil = 0;
let nativeVolumeSequence = 0;
const nativeVolumePending = ref<VolumeIntent | null>(null);
let nativeVolumeTimer: number | undefined;
let nextTrackPrepareTimer: number | undefined;
let seekControlObserver: MutationObserver | undefined;
let trackListElement: HTMLElement | undefined;
let playlistOpenGeneration = 0;
let playbackGeneration = 0;
let playbackActivationSequence = 0;
let activePlaybackQueueIndex = -1;
let activePlaybackAbort: AbortController | undefined;
let activePlayerRequest: PlayerRequest | null = null;
let localLibraryGeneration = 0;
let localImportGeneration = 0;
let unlistenLocalImport: (() => void) | undefined;
let unlistenNativeDrop: UnlistenFn | undefined;
let unlistenPlayerState: UnlistenFn | undefined;
let playerReconnectTimer: number | undefined;
let playerHydrationPromise: Promise<void> | undefined;
let nativeRepeatSync: Promise<void> = Promise.resolve();
const nativePlayerRevision = ref(-1);
const nativePlayerSnapshot = ref<PlayerSnapshot | null>(null);
// The backend says when it is busy starting a track or moving the queue; the transport buttons only show it.
const playerLoading = computed(() => Boolean(nativePlayerSnapshot.value?.loading));
// A press of next/previous plays one pass of the wave on that button only (the counter re-mounts its icon, which
// restarts it); while the backend says it is loading, the pass repeats (CSS). `pressed` is the button that waves
// (1 next, -1 previous, 0 none) and it clears when the wave ends. Only looks: where the queue goes is the backend's.
const stepPulse = reactive({ prev: 0, next: 0, pressed: 0 as 1 | -1 | 0 });
function waveEnded() {
  if (!playerLoading.value) stepPulse.pressed = 0;
}
// If the wave was repeating and the loading ends, the animation may not report its end: clear after one pass.
let waveClearTimer: number | undefined;
watch(playerLoading, (loading) => {
  window.clearTimeout(waveClearTimer);
  if (!loading && stepPulse.pressed !== 0) waveClearTimer = window.setTimeout(() => { stepPulse.pressed = 0; }, 450);
});
function stepFromButton(direction: 1 | -1) {
  if (direction === 1) stepPulse.next += 1; else stepPulse.prev += 1;
  stepPulse.pressed = direction;
  moveInQueue(direction);
}
const nativePlayerConnection = ref<PlayerConnection>('connecting');
const nativeSeekPending = ref<NativeSeekIntent | null>(null);
const transientObjectUrls = new Set<string>();

const localTrackById = computed(() => new Map(localTracks.value.map((track) => [track.id, track])));
const favoriteKeys = computed(() => new Set(favoriteItems.value.map(favoriteKey)));
const playlists = computed<Playlist[]>(() => [
  ...homeLists.value,
  ...onlinePlaylists.value,
  ...localCatalog.value.playlists.map(localPlaylistToPlaylist),
  { id: 'local', name: t('library.allLocal'), source: 'local', mode: playlistModes.value.local, tracks: localTracks.value, allowLocal: playlistModes.value.local !== 'online' },
  ...favoritePlaylists(favoriteItems.value, localTrackById.value, { youtubeSignedIn: googleConnected.value }),
]);
const activePlaylist = computed(() => playlists.value.find((playlist) => playlist.id === selectedPlaylistId.value) ?? playlists.value[0]);
// The queue marks what the backend is playing: during a change the page's own track can lag behind it.
const queueMarkTrackId = computed(() => (usingNativeAudio.value && nativePlayerSnapshot.value?.track?.id) || currentTrack.value?.id || null);
const queueMarkIndex = computed(() => (usingNativeAudio.value && nativePlayerSnapshot.value ? nativePlayerSnapshot.value.queueIndex : queueIndex.value));
const queuePanelTracks = computed<PlayerQueueTrack[]>(() => queue.value.map((item) => ({
  id: item.id,
  title: item.title,
  artist: item.artist,
  cover: item.coverUrl ?? '',
  accent: item.accent,
  source: sourceLabel(item.source),
  upNext: upNextIds.value.has(item.id),
})));
const filteredTracks = computed(() => {
  const normalizedQuery = query.value.trim().toLowerCase();
  return activePlaylist.value.tracks.filter((item) => !normalizedQuery || `${item.title} ${item.artist} ${item.album}`.toLowerCase().includes(normalizedQuery));
});
const activePlaylistLoad = computed(() => playlistLoadById.value.get(activePlaylist.value?.id ?? ''));
const isActivePlaylistLoading = computed(() => activePlaylistLoad.value?.status === 'loading' || activePlaylistLoad.value?.status === 'queued');
const activePlaylistLoadError = computed(() => (activePlaylistLoad.value?.status === 'error' ? activePlaylistLoad.value.error ?? t('error.loadTracks') : null));
const canRevealActivePlaylistTracks = computed(() => shouldRevealPlaylistTracks(isActivePlaylistLoading.value ? 'loading' : 'complete'));
const localLibraryIds = computed(() => new Set(localCatalog.value.playlists.map((playlist) => playlist.id)));
const librarySummaries = computed(() => summarizeLibraries(localCatalog.value));
const favoriteSummaries = computed(() => playlists.value.filter((playlist) => isFavoritesPlaylistId(playlist.id)).map((playlist) => ({ id: playlist.id, name: playlist.name, count: playlist.tracks.length, playable: playableTracks(playlist.tracks).length, covers: pickCovers(playlist.tracks) })));
const youtubeSummary = computed(() => ({ connected: googleConnected.value, playlists: onlinePlaylists.value.length, tracks: onlinePlaylists.value.reduce((total, playlist) => total + playlist.tracks.length, 0), ready: fullyLoadedPlaylists.value.size }));
const sidebarSections = computed(() => [
  { label: t('section.favorites'), icon: 'heart', gear: false, items: playlists.value.filter((playlist) => isFavoritesPlaylistId(playlist.id)) },
  { label: t('section.localLibraries'), icon: 'music', gear: false, items: playlists.value.filter((playlist) => playlist.id === 'local' || localLibraryIds.value.has(playlist.id)) },
  { label: 'YOUTUBE MUSIC', icon: 'music', gear: true, items: playlists.value.filter((playlist) => !isFavoritesPlaylistId(playlist.id) && !isHomeListId(playlist.id) && playlist.id !== 'local' && !localLibraryIds.value.has(playlist.id)) },
]);
const activeLocalLibrary = computed(() => (localLibraryIds.value.has(activePlaylist.value?.id ?? '') ? activePlaylist.value : null));
const youtubePlaylistSummaries = computed(() => (youtubeSync.value?.playlists ?? []).map((entry) => ({
  id: entry.id,
  name: entry.playlist.name,
  count: entry.playlist.tracks.length,
  covers: pickCovers(entry.playlist.tracks),
  ready: entry.status === 'complete',
  loading: entry.status === 'loading' || entry.status === 'queued',
  progressText: playlistProgressText(entry),
  progressPercent: playlistProgressPercent(entry),
  error: entry.status === 'error' ? entry.error ?? t('error.loadTracks') : null,
  owned: entry.playlist.owned === true,
})));
const playingPlaylistId = computed(() => (isPlaying.value ? queuePlaylistId.value : null));
const directPlayPlaylistId = ref<string | null>(null);

function showToast(message: string, tone: ToastTone = 'error', more: Pick<ToastInput, 'detail' | 'cover' | 'key'> = {}) {
  if (isPlanRefusal(message)) {
    toasts.show({ key: 'plan-refused', tone: 'warning', face: 'sad', title: t('plan.refusedTitle'), detail: t('plan.refusedDetail') });
    // The caller's own notice (a "loading…" with a key) would be left spinning.
    if (more.key) toasts.dismissKey(more.key);
    return;
  }
  toasts.show({ ...more, title: message, tone });
}

function reportBridgeFailure(error: unknown, operation: string) {
  const normalized = normalizeBridgeError(error, operation);
  void writeAppLog({
    message: normalized.message,
    operation: normalized.operation,
    correlationId: normalized.correlationId,
    level: 'error',
    code: normalized.code,
    details: normalized.details,
  }).catch(() => undefined);
  return normalized;
}

function loadUserSettings(): UserSettings {
  try {
    const value = localStorage.getItem(userSettingsKey);
    if (!value) return defaultUserSettings();
    const settings = { ...defaultUserSettings(), ...JSON.parse(value) } as UserSettings;
    settings.serpentDensity = Math.min(1.5, Math.max(0.5, Number(settings.serpentDensity) || 1));
    settings.serpentDetail = Math.min(1.5, Math.max(0.5, Number(settings.serpentDetail) || 1));
    settings.serpentGlow = Math.min(2, Math.max(0, Number(settings.serpentGlow) || 1));
    settings.serpentResolution = Math.min(1.5, Math.max(0.75, Number(settings.serpentResolution) || DEFAULT_SERPENT_RESOLUTION));
    return settings;
  } catch {
    return defaultUserSettings();
  }
}

function defaultUserSettings(): UserSettings {
  return { language: 'pt-BR', layoutMode: 'auto', darkMode: true, developerMode: false, visualizer: 'mascot', mascotLogic: DEFAULT_MASCOT_LOGIC, mascotQuickLine: DEFAULT_MASCOT_QUICK_LINE, serpentDensity: 1, serpentDetail: 1, serpentGlow: 1, serpentResolution: DEFAULT_SERPENT_RESOLUTION, volume: 0.8, isMuted: false, repeatMode: 'off', lastPlaylistId: null, ...VISUALIZER_DEFAULTS };
}

function saveUserSettings() {
  localStorage.setItem(userSettingsKey, JSON.stringify({ language: locale.value, layoutMode: layoutMode.value, darkMode: darkMode.value, developerMode: developerMode.value, visualizer: selectedVisualizer.value, mascotLogic: mascotLogic.value, mascotQuickLine: mascotQuickLine.value, serpentDensity: serpentDensity.value, serpentDetail: serpentDetail.value, serpentGlow: serpentGlow.value, serpentResolution: serpentResolution.value, volume: volume.value, isMuted: isMuted.value, repeatMode: repeatMode.value, lastPlaylistId: rememberedPlaylistId.value, visualizerSensitivity: visualizerSensitivity.value, visualizerSmoothing: visualizerSmoothing.value, visualizerIntensity: visualizerIntensity.value, visualizerMotion: visualizerMotion.value, mascotBassSensitivity: mascotBassSensitivity.value, mascotBassDistance: mascotBassDistance.value, bassMinHz: bassMinHz.value, bassMaxHz: bassMaxHz.value, energyMinHz: energyMinHz.value, energyMaxHz: energyMaxHz.value, voiceMinHz: voiceMinHz.value, voiceMaxHz: voiceMaxHz.value, motionMinHz: motionMinHz.value, motionMaxHz: motionMaxHz.value }));
}

function applyLocalCatalog(catalog: LocalLibraryCatalog) {
  localCatalog.value = catalog;
  localTracks.value = uniqueLocalTracks(catalog.playlists.map((playlist) => localPlaylistToPlaylist(playlist).tracks));
  if (selectedPlaylistId.value !== 'local'
    && !playlists.value.some((playlist) => playlist.id === selectedPlaylistId.value)
    && !(usingNativeAudio.value && queuePlaylistId.value)) selectedPlaylistId.value = 'local';
}

async function loadLocalLibrary() {
  if (!isTauriRuntime()) return;
  const generation = ++localLibraryGeneration;
  localLibraryLoading.value = true;
  localLibraryError.value = null;
  try {
    const result = await localLibraryService.load();
    if (generation !== localLibraryGeneration) return;
    localStaleTrackCount.value = result.staleTrackCount;
    applyLocalCatalog(result.catalog);
     } catch (error) {
    if (generation !== localLibraryGeneration) return;
    localLibraryError.value = error instanceof Error ? error.message : t('error.loadLibrary');
  } finally {
    if (generation === localLibraryGeneration) localLibraryLoading.value = false;
  }
}

function localPlaylistTarget(playlistId: string) {
  const playlist = playlists.value.find((item) => item.id === playlistId);
  if (!playlist || !playlist.allowLocal || playlist.source === 'online' || playlist.mode === 'online') return null;
  return playlist;
}

function summarizeImport(files: LocalImportFileResult[]) {
  return summarizeLocalImport(files);
}

async function importNativePaths(paths: string[], playlistId = selectedPlaylistId.value) {
  const target = localPlaylistTarget(playlistId);
  if (!target) {
    showToast(t('import.onlyLocal'));
    return;
  }
  const isLibrary = localLibraryIds.value.has(target.id);
  await runLocalImport(paths, isLibrary ? { libraryId: target.id } : { playlistName: 'Biblioteca local' });
}

/** Folders chosen in a picker become libraries named after the folder (D-011). */
async function runLocalImport(paths: string[], request: Partial<ImportLocalPathsRequest> = {}) {
  if (!paths.length) return;
  const operationId = `local-import-${Date.now()}-${Math.random().toString(36).slice(2)}`;
  const generation = ++localLibraryGeneration;
  localImportGeneration = generation;
  localImport.value = { operationId, processed: 0, total: paths.length, currentPath: '', files: [], cancelled: false };
  libraryBusy.value = true;
  try {
    const result = await localLibraryService.importPaths({ playlistName: 'Biblioteca local', ...request, paths, operationId });
    if (generation !== localLibraryGeneration || result.operationId !== operationId) return;
    applyLocalCatalog(result.catalog);
    localImport.value = { ...(localImport.value as NonNullable<typeof localImport.value>), files: result.files, cancelled: result.cancelled, processed: result.files.length, total: result.files.length, currentPath: '' };
    const summary = summarizeImport(result.files);
    showToast(t('import.summary', { imported: summary.imported, duplicates: summary.duplicates, unsupported: summary.unsupported, failed: summary.failed }), summary.failed || summary.unsupported ? 'error' : 'success');
  } catch (error) {
    if (generation === localLibraryGeneration) showToast(error instanceof Error ? error.message : t('error.import'));
  } finally {
    libraryBusy.value = false;
    if (generation === localLibraryGeneration) window.setTimeout(() => { if (localImport.value?.operationId === operationId) localImport.value = null; }, 5000);
  }
}

async function cancelLocalImport() {
  const operation = localImport.value;
  if (!operation) return;
  ++localLibraryGeneration;
  localImport.value = { ...operation, cancelled: true };
  try { await localLibraryService.cancel(operation.operationId); } catch (error) { showToast(error instanceof Error ? error.message : t('error.cancelImport')); }
}

function applyNativePlayerSnapshot(snapshot: PlayerSnapshot) {
  const next = reconcilePlayerSnapshot({ snapshot: nativePlayerSnapshot.value, revision: nativePlayerRevision.value, connection: nativePlayerConnection.value }, snapshot, queueGeneration.value, queueActivationPending.value, playbackActivationSequence);
  if (next.snapshot === nativePlayerSnapshot.value && next.revision === nativePlayerRevision.value && next.connection === nativePlayerConnection.value) {
    return false;
  }
  const pendingSeek = nativeSeekPending.value;
  const sameSeekTrack = pendingSeek
    && snapshot.track?.id === pendingSeek.trackId
    && snapshot.queueGeneration === pendingSeek.queueGeneration;
  if (pendingSeek && !sameSeekTrack && snapshot.revision > pendingSeek.baseRevision) nativeSeekPending.value = null;
  const previousConnection = nativePlayerConnection.value;
  if (next.revision === nativePlayerRevision.value && next.connection === previousConnection) return false;
  nativePlayerRevision.value = next.revision;
  nativePlayerSnapshot.value = next.snapshot;
  nativePlayerConnection.value = next.connection;
  logUi(`player queue snapshot: playlist=${snapshot.playlistId ?? 'none'}, source=${snapshot.queueSource ?? snapshot.source ?? 'none'}, queue=${snapshot.queue.length}, index=${snapshot.queueIndex}, repeat=${snapshot.repeatMode}, terminal=${snapshot.terminalBehavior}, generation=${snapshot.queueGeneration}, revision=${snapshot.revision}, track=${snapshot.track?.id ?? 'none'}`);
  if (!snapshot.track) {
    nativeSeekPending.value = null;
    currentTrack.value = null;
    isPlaying.value = false;
    usingNativeAudio.value = false;
    currentTime.value = 0;
    duration.value = 0;
    if (!snapshot.queue.length) {
      queuePlaylistId.value = null;
      queue.value = [];
      queueIndex.value = -1;
    }
    usingNativeAudio.value = false;
    isPlaying.value = false;
    return true;
  }
  currentTrack.value = snapshot.track;
  queuePlaylistId.value = snapshot.playlistId;
  queueSource.value = snapshot.queueSource || snapshot.source || 'local';
  queueGeneration.value = snapshot.queueGeneration;
  queueIndex.value = snapshot.queueIndex;
  activePlaybackQueueIndex = snapshot.queueIndex;
  playbackActivationSequence = Math.max(playbackActivationSequence, snapshot.activationSequence ?? 0);
  queueShuffled.value = snapshot.shuffled;
  repeatMode.value = snapshot.repeatMode ?? repeatMode.value;
  queue.value = [...snapshot.queue];
  if (snapshot.queueGeneration === queueGeneration.value) queueActivationPending.value = false;
  usingNativeAudio.value = snapshot.nativeMode;
  currentTime.value = snapshot.position;
  if (pendingSeek && sameSeekTrack && seekSnapshotMatchesIntent(snapshot, pendingSeek)) {
    if (Math.abs(snapshot.position - pendingSeek.seconds) <= 0.35) {
      nativeSeekPending.value = null;
      nativeSeekHoldUntil = 0;
    } else {
      // Keep the newest slider intent visible while an older native response is caught up.
      currentTime.value = pendingSeek.seconds;
      nativeSeekHoldUntil = Date.now() + 1200;
      scheduleNativeSeekFlush();
    }
  }
  duration.value = snapshot.duration || snapshot.track.durationSeconds || 0;
  const pendingVolume = nativeVolumePending.value;
  if ((!pendingVolume || volumeSnapshotMatchesIntent(snapshot, pendingVolume)) && snapshot.volumeSequence >= nativeVolumeSequence) {
    nativeVolumeSequence = snapshot.volumeSequence;
    if (!snapshot.muted) volume.value = snapshot.volume;
    isMuted.value = snapshot.muted;
    if (pendingVolume && snapshot.volumeSequence >= pendingVolume.sequence) nativeVolumePending.value = null;
  }
  isPlaying.value = snapshot.isPlaying;
  return true;
}

function schedulePlayerRehydrate() {
  if (playerReconnectTimer !== undefined) return;
  playerReconnectTimer = window.setTimeout(() => {
    playerReconnectTimer = undefined;
    void rehydrateNativePlayer();
  }, 2000);
}

async function rehydrateNativePlayer() {
  if (!isTauriRuntime()) return;
  if (playerHydrationPromise) return playerHydrationPromise;
  playerHydrationPromise = (async () => {
    nativePlayerConnection.value = 'connecting';
    try {
      const snapshot = await googleSyncService.getPlayerSnapshot();
      applyNativePlayerSnapshot(snapshot);
    } catch (error) {
      nativePlayerConnection.value = 'disconnected';
      schedulePlayerRehydrate();
      logUi(`player rehydrate failed: ${error instanceof Error ? error.message : 'bridge unavailable'}`);
    } finally {
      playerHydrationPromise = undefined;
    }
  })();
  return playerHydrationPromise;
}

async function restoreNativePlayerReference() {
  await rehydrateNativePlayer();
}
// On the phone the page is frozen in the background while the backend goes on playing and moving
// the queue: back on screen, it asks the player where things are instead of trusting what it last saw.
function handlePageShown() {
  if (!document.hidden) void rehydrateNativePlayer();
}

function setQueueContext(playlist: Playlist | undefined) {
  queueGeneration.value += 1;
  queueActivationPending.value = true;
  queuePlaylistId.value = playlist?.id ?? null;
  queueSource.value = playlist?.source ?? 'local';
  queueShuffled.value = false;
  const currentId = currentTrack.value?.id;
  const context = playlist
    ? createQueueContext(playlist.id, playableNow(playlist.tracks), queueGeneration.value, currentId ? playableNow(playlist.tracks).findIndex((track) => track.id === currentId) : -1, playlist.source)
    : undefined;
  queue.value = context?.tracks ?? [];
  queueIndex.value = context?.index ?? -1;
  if (queueIndex.value < 0 && currentTrack.value && playlist) {
    // A queue replacement is only finalized by the explicit play activation.
  }
}

function queueOwnsTrack(item: LibraryItem, playlist: Playlist | undefined) {
  return Boolean(playlist
    && queuePlaylistId.value === playlist.id
    && queue.value.some((track) => track.id === item.id)
    && playlist.tracks.some((track) => track.id === item.id));
}

function logUi(message: string, level?: LogLevel) {
  void writeAppLog({ message, operation: 'ui', correlationId: `ui-${Date.now()}`, level });
}

async function logPlaylistBridgeState(context: string) {
  try {
    const state = await getYouTubePlaylistDebugState();
    logUi(`playlist bridge state: context=${context}, playlist=${state.playlistId ?? 'none'}, request=${state.requestId ?? 'none'}, stage=${state.stage}, initial=${state.initialTracks}, page=${state.lastPageTracks}, total=${state.totalTracks}`);
  } catch {
    // Diagnostics must not affect playlist loading.
  }
}

function pushAppLog(entry: AppLogEntry) {
  if (appLogs.value.some((item) => item.id === entry.id)) return;
  appLogs.value = [...appLogs.value, entry].slice(-2000);
}

async function refreshAppLogs() {
  try {
    const logs = await getAppLogs();
    appLogs.value = logs;
  } catch {
    // The real-time listener is the primary path; polling is only a fallback.
  }
}

async function refreshAppWebviews() {
  try {
    appWebviews.value = await getAppWebviews();
  } catch {
    // The panel can remain usable while a transient native query fails.
  }
}

async function toggleWebviewVisibility(webview: AppWebviewInfo) {
  changingWebviewLabel.value = webview.label;
  try {
    await setAppWebviewVisible(webview.label, !webview.visible);
    await refreshAppWebviews();
  } catch (error) {
    showToast(error instanceof Error ? error.message : t('error.webview'));
  } finally {
    changingWebviewLabel.value = null;
  }
}

async function exportLogs() {
  try {
    const path = await exportAppLogs();
    showToast(t('logs.exported', { path: String(path) }), 'success');
  } catch (error) {
    showToast(error instanceof Error ? error.message : t('error.exportLogs'));
  }
}

function setDeveloperMode(enabled: boolean) {
  developerMode.value = enabled;
  if (!enabled) logsOpen.value = false;
}

function openLogs() {
  logsOpen.value = true;
}

function setVisualizer(kind: VisualizerKind) {
  if (kind !== 'spectrogram') normalVisualizer.value = kind;
  selectedVisualizer.value = kind;
  spectrogramOpen.value = false;
}

function updateLogsPolling() {
  if (logsRefreshTimer) {
    window.clearInterval(logsRefreshTimer);
    logsRefreshTimer = undefined;
  }
  if (developerMode.value && logsOpen.value) {
    void refreshAppLogs();
    void refreshAppWebviews();
    logsRefreshTimer = window.setInterval(() => { void refreshAppLogs(); void refreshAppWebviews(); }, 1000);
  }
}

function enableSeekControl() {
  const control = document.querySelector<HTMLInputElement>('input.position-slider');
  if (control && currentTrack.value) control.disabled = false;
}

async function openPlaylist(id: string) {
  const generation = ++playlistOpenGeneration;
  const playlist = playlists.value.find((item) => item.id === id);
  logUi(`playlist open requested: id=${id}, found=${Boolean(playlist)}, source=${playlist?.source ?? 'unknown'}, tracks=${playlist?.tracks.length ?? 0}`);
  selectedPlaylistId.value = id;
  rememberedPlaylistId.value = id;
  screen.value = 'playlist';
  query.value = '';
  if (playlist?.source === 'online' && playlist.id.startsWith('VLPL') && !fullyLoadedPlaylists.value.has(playlist.id)) {
    await loadAllPlaylistTracks(playlist.id, undefined, generation);
  }
}

/** Loads every page of an online playlist through the orchestrator (shared, prioritised, cached). */
async function loadAllPlaylistTracks(playlistId: string, _initialPage?: unknown, _generation?: number) {
  const providerId = libraryOrchestrator.providerOf(playlistId);
  if (!providerId) return;
  try {
    const result = await libraryOrchestrator.ensureLoaded(providerId, playlistId, { priority: 'high' });
    if (result.status === 'partial') showToast(t('playlist.unconfirmedEnd', { count: result.loaded }));
  } catch (error) {
    if (isAbortError(error)) return;
    if (activePlaylist.value?.id === playlistId) showToast(error instanceof Error ? error.message : t('error.loadAllTracks'));
  }
}

async function refreshProviderListing(providerId: string) {
  try {
    await libraryOrchestrator.refreshListing(providerId);
  } catch (error) {
    if (!isAbortError(error)) showToast(error instanceof Error ? error.message : t('error.refreshPlaylists'));
  }
}

async function retryPlaylistLoad(playlistId: string) {
  const providerId = libraryOrchestrator.providerOf(playlistId);
  if (!providerId) return;
  try {
    await libraryOrchestrator.retry(providerId, playlistId);
  } catch (error) {
    if (!isAbortError(error)) showToast(error instanceof Error ? error.message : t('error.loadPlaylist'));
  }
}

async function loadMoreTracks() {
  const playlist = activePlaylist.value;
  if (!playlist || playlist.source !== 'online' || !playlist.id.startsWith('VLPL')) return;
  if (fullyLoadedPlaylists.value.has(playlist.id)) return;
  await loadAllPlaylistTracks(playlist.id);
}

async function loadMoreTracksIfViewportHasSpace() {
  const playlist = activePlaylist.value;
  const list = document.querySelector<HTMLElement>('.track-list');
  if (!list || !playlist || playlist.source !== 'online' || !playlist.id.startsWith('VLPL')) return;
  if (list.scrollHeight <= list.clientHeight + 40) await loadMoreTracks();
}

function bindTrackListScroll() {
  const next = document.querySelector<HTMLElement>('.track-list');
  if (trackListElement === next) return;
  trackListElement?.removeEventListener('scroll', handleTrackScroll);
  trackListElement = next ?? undefined;
  trackListElement?.addEventListener('scroll', handleTrackScroll, { passive: true });
  if (trackListElement) void loadMoreTracksIfViewportHasSpace();
}

function handleTrackScroll(event: Event) {
  const target = event.currentTarget as HTMLElement;
  if (target.scrollTop + target.clientHeight >= target.scrollHeight - 180) void loadMoreTracks();
}

function handleCapturedScroll(event: Event) {
  const target = event.target as HTMLElement;
  if (target.classList?.contains('track-list')) handleTrackScroll(event);
}

function openPlaylistSettings(playlist: Playlist) {
  playlistSettingsId.value = playlist.id;
  playlistSettingsMode.value = playlist.mode;
  playlistSettingsOpen.value = true;
}

function shuffleActivePlaylist() {
  const playlist = activePlaylist.value;
  if (!playlist || playableNow(playlist.tracks).length < 2) return;
  setQueueContext(playlist);
  // A fresh random order: the track playing now is not kept first, even if it is in this playlist.
  const context = freshShuffledContext({ playlistId: playlist.id, source: playlist.source, generation: queueGeneration.value, index: -1, tracks: [...queue.value], shuffled: false });
  queue.value = context.tracks;
  queueIndex.value = context.index;
  queueShuffled.value = true;
  if (queue.value[0]) void play(queue.value[0], true);
}

function playSourceTrack(item: LibraryItem) {
  const playlist = activePlaylist.value;
  if (!playlist) return;
  if (isBlocked(item)) { showToast(blockedMessage(item), 'warning'); if (effectiveReason(item) === 'offline') void recheckConnectivity(); return; }
  const playable = playableNow(playlist.tracks);
  const clicked = playable.indexOf(item);
  const selectedIndex = clicked >= 0 ? clicked : playable.findIndex((track) => track.id === item.id);
  if (selectedIndex < 0) return;
  const inRadio = radioQueueIndex(playlist.id, queuePlaylistId.value, queue.value, item.id);
  if (inRadio >= 0) { playQueueTrack({ queueIndex: inRadio, trackId: item.id }); return; }
  const sequence = createSelectedTrackQueue(playable, selectedIndex, repeatMode.value);
  queueGeneration.value += 1;
  queueActivationPending.value = true;
  queuePlaylistId.value = playlist.id;
  queueSource.value = playlist.source;
  queue.value = sequence.tracks;
  queueIndex.value = sequence.index;
  queueShuffled.value = false;
  logUi(`player queue selected: playlist=${playlist.id}, visible=${playlist.tracks.length}, queue=${sequence.tracks.length}, index=${sequence.index}, repeat=${repeatMode.value}, generation=${queueGeneration.value}, track=${item.id}`);
  void play(item, true);
}

// The playing row is marked by bindings: rows are created as the list scrolls (see VirtualList).
// Only one row shows as playing; other rows of the same song just have their title marked.
const playingRow = computed(() => filteredTracks.value[playingRowIndex(filteredTracks.value, currentTrack.value)]);
function isCurrentRow(item: LibraryItem) {
  return item === playingRow.value;
}
function currentRowClasses(item: LibraryItem) {
  const current = isCurrentRow(item);
  return {
    'current-track-match': current,
    'current-track-playing': current && isPlaying.value,
    'current-track-echo': !current && Boolean(currentTrack.value && sameTrackByTitleAndArtist(item, currentTrack.value)),
  };
}
function currentRowLabel(item: LibraryItem) {
  return isCurrentRow(item) ? t(isPlaying.value ? 'track.rowPlaying' : 'track.rowPaused', { title: item.title }) : undefined;
}
const trackRowKey = (item: LibraryItem, index: number) => `${item.id}-${index}`;

function savePlaylistSettings() {
  if (playlistSettingsId.value) playlistModes.value[playlistSettingsId.value] = playlistSettingsMode.value;
  playlistSettingsOpen.value = false;
}

async function syncGoogle() {
  try {
    await libraryOrchestrator.connect(YOUTUBE_PROVIDER_ID);
    showToast(`${onlinePlaylists.value.length} playlists carregadas.`, 'success');
  } catch (error) {
    if (isAbortError(error)) return;
    showToast(error instanceof Error ? error.message : t('error.connect'));
  }
}

/** Drops what the account left in the interface. The playlists themselves are cleared by the orchestrator. */
function clearYouTubeUiState() {
  youtubeSearch.value = null;
  homeLists.value = [];
  homeFeed.value = null;
  if (currentTrack.value?.source === 'youtube') {
    void googleSyncService.stopAudio().catch(() => undefined);
    isPlaying.value = false;
    usingNativeAudio.value = false;
    currentTrack.value = null;
    queue.value = [];
    queueIndex.value = -1;
    queuePlaylistId.value = null;
  }
  if (!playlists.value.some((playlist) => playlist.id === selectedPlaylistId.value)) {
    selectedPlaylistId.value = 'local';
    if (screen.value === 'playlist') screen.value = 'libraries';
  }
}

async function disconnectGoogle() {
  try {
    await libraryOrchestrator.disconnect(YOUTUBE_PROVIDER_ID);
    clearYouTubeUiState();
    showToast(t('account.disconnected'), 'success');
  } catch (error) {
    clearYouTubeUiState();
    const normalized = reportBridgeFailure(error, 'disconnect_youtube_music');
    showToast(normalized.message || t('error.disconnect'));
  }
}

/** Signs out (which forgets what the old account left) and asks for the other one. */
async function switchGoogleAccount() {
  await disconnectGoogle();
  await syncGoogle();
}

async function restoreGoogleSession() {
  const result = await libraryOrchestrator.restore(YOUTUBE_PROVIDER_ID);
  if (result.error) showToast(result.error);
}

// Recent searches are a per-viewer convenience (the TV remote makes typing slow), kept in this browser only.
const RECENT_SEARCHES_KEY = 'vibedeck:recent-searches';
const RECENT_SEARCHES_LIMIT = 6;
function loadRecentSearches(): string[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(RECENT_SEARCHES_KEY) ?? '[]');
    return Array.isArray(parsed) ? parsed.filter((term): term is string => typeof term === 'string').slice(0, RECENT_SEARCHES_LIMIT) : [];
  } catch {
    return [];
  }
}
const recentSearches = ref<string[]>(loadRecentSearches());
function rememberSearch(term: string) {
  recentSearches.value = [term, ...recentSearches.value.filter((known) => known.toLowerCase() !== term.toLowerCase())].slice(0, RECENT_SEARCHES_LIMIT);
  try {
    localStorage.setItem(RECENT_SEARCHES_KEY, JSON.stringify(recentSearches.value));
  } catch {
    // Storage can be blocked; the list then lasts until the app closes.
  }
}
function clearRecentSearches() {
  recentSearches.value = [];
  try {
    localStorage.removeItem(RECENT_SEARCHES_KEY);
  } catch {
    // Nothing stored to remove.
  }
}
function runRecentSearch(term: string) {
  query.value = term;
  submitSearch();
}

// ---- Search: the library at once, YouTube Music on Enter or after a pause in typing ----
/** The query the results screen shows (the box can be cleared or edited without losing it). */
const searchQuery = ref('');
const youtubeSearch = ref<YoutubeSearchResults | null>(null);
const youtubeSearchState = ref<'idle' | 'loading' | 'ready' | 'error'>('idle');
const searchMoreLoadingId = ref<string | null>(null);
let youtubeSearchTerm = '';
let searchGeneration = 0;
let searchTimer: number | undefined;
/** Where clearing the search goes back to. */
let screenBeforeSearch: Screen = 'home';
/** A playlist opened from the results: Back (TV) returns to them. */
let playlistFromSearch = false;
const SEARCH_TYPING_PAUSE_MS = 600;

const libraryMatches = computed(() => searchLibrary(searchQuery.value, playlists.value.filter((playlist) => !isHomeListId(playlist.id))));
const searchLibraryPlaylists = computed<HomeRow | null>(() => {
  const cards = libraryMatches.value.playlists.map((playlist) => ({
    key: `library-${playlist.id}`, kind: 'library' as const, id: playlist.id, title: playlist.name,
    subtitle: (playlist.owned ? `${t('playlist.owned')} · ` : '') + (playlist.tracks.length ? trackCountLabel(playlist.tracks.length) : sourceLabel(playlist.source)),
    cover: playlistCover(playlist), accent: playlistAccent(playlist),
  }));
  return cards.length ? { id: 'search-library', title: t('search.inLibrary'), source: 'library', cards } : null;
});
const searchTopCard = computed(() => (youtubeSearch.value?.top ? cardOf(youtubeSearch.value.top) : null));
const searchResultRows = computed(() => searchRows(youtubeSearch.value));
const searchViewState = computed<SearchState>(() => (!googleConnected.value ? 'signedOut' : offlineNow.value ? 'offline' : youtubeSearchState.value));

async function runYoutubeSearch(term: string) {
  window.clearTimeout(searchTimer);
  if (!term || !googleConnected.value || offlineNow.value) return;
  if (term === youtubeSearchTerm && youtubeSearch.value && youtubeSearchState.value === 'ready') return;
  const generation = ++searchGeneration;
  if (term !== youtubeSearchTerm) youtubeSearch.value = null;
  youtubeSearchState.value = 'loading';
  try {
    const results = await searchYoutube(term);
    if (generation !== searchGeneration) return;
    youtubeSearch.value = results;
    youtubeSearchTerm = term;
    youtubeSearchState.value = 'ready';
    rememberSearch(term);
  } catch (error) {
    if (generation !== searchGeneration) return;
    youtubeSearchState.value = 'error';
    logUi(`search failed: ${error instanceof Error ? error.message : String(error)}`, 'warn');
  }
}
function enterSearch(term: string) {
  if (screen.value !== 'search') {
    screenBeforeSearch = screen.value;
    screen.value = 'search';
  }
  searchQuery.value = term;
}
/** Enter in the box: search everything now (on a playlist too, where typing only filters it). */
function submitSearch() {
  const term = query.value.trim();
  if (!term) return;
  enterSearch(term);
  void runYoutubeSearch(term);
}
// Typing opens the results (except on a playlist, where it filters the playlist); clearing goes back.
watch(query, (value) => {
  if (screen.value === 'playlist') return;
  const term = value.trim();
  if (!term) {
    window.clearTimeout(searchTimer);
    if (screen.value === 'search') screen.value = screenBeforeSearch;
    return;
  }
  enterSearch(term);
  window.clearTimeout(searchTimer);
  searchTimer = window.setTimeout(() => { void runYoutubeSearch(term); }, SEARCH_TYPING_PAUSE_MS);
});
watch(screen, (now, before) => {
  playlistFromSearch = before === 'search' && now === 'playlist';
  // Leaving the results some other way (the menu) leaves the box empty.
  if (before === 'search' && now !== 'search' && now !== 'playlist' && now !== 'artist') query.value = '';
});
/** TV Back from a playlist opened from the results goes back to them. */
function backToSearch(): boolean {
  if (!playlistFromSearch || !searchQuery.value) return false;
  query.value = searchQuery.value;
  screenBeforeSearch = 'home';
  screen.value = 'search';
  return true;
}
/** A track found in the library plays with the other found tracks queued after it. */
function playSearchLibraryTrack(track: LibraryItem) {
  const list: Playlist = { id: `${HOME_LIST_PREFIX}search-library`, name: `${t('search.inLibrary')}: ${searchQuery.value}`, source: 'mixed', mode: 'mixed', tracks: libraryMatches.value.tracks, allowLocal: true };
  putHomeList(list);
  selectedPlaylistId.value = list.id;
  void play(track);
}
/** "See more" of a section: its own filtered search, merged into the section. */
async function loadSearchMore(row: SearchRow) {
  const index = Number(row.id.replace('search-', ''));
  const results = youtubeSearch.value;
  if (!row.moreParams || !results?.sections[index] || searchMoreLoadingId.value) return;
  searchMoreLoadingId.value = row.id;
  const term = youtubeSearchTerm;
  try {
    const more = await searchYoutubeMore(term, row.moreParams);
    if (term !== youtubeSearchTerm || youtubeSearch.value !== results) return;
    const section = results.sections[index];
    const known = new Set(section.items.map((item) => item.id));
    const sections = [...results.sections];
    sections[index] = { ...section, items: [...section.items, ...more.filter((item) => !known.has(item.id))], moreParams: null };
    youtubeSearch.value = { ...results, sections };
  } catch (error) {
    showToast(error instanceof Error ? error.message : String(error));
  } finally {
    searchMoreLoadingId.value = null;
  }
}

// ---- Artists: their YouTube Music page, from the search, from a song's menu and from one another ----
/** The artists walked through, the current one last: "back" goes one at a time, then to where it started. */
const artistTrail = ref<ArtistRef[]>([]);
const artistPages = shallowRef(new Map<string, ArtistPage>());
const artistFailed = ref(false);
const currentArtist = computed(() => artistTrail.value[artistTrail.value.length - 1] ?? null);
const currentArtistPage = computed(() => (currentArtist.value ? artistPages.value.get(currentArtist.value.id) ?? null : null));
let screenBeforeArtist: Screen = 'home';
/** A list opened from an artist's page: Back returns to the artist. */
let playlistFromArtist = false;
watch(screen, (now, before) => { playlistFromArtist = before === 'artist' && now === 'playlist'; });
function scrollPageToTop() {
  void nextTick(() => { const content = document.querySelector('.content'); if (content) content.scrollTop = 0; });
}
async function loadCurrentArtist() {
  const artist = currentArtist.value;
  artistFailed.value = false;
  if (!artist || artistPages.value.has(artist.id)) return;
  try {
    const page = await loadArtist(artist.id);
    artistPages.value = new Map(artistPages.value).set(artist.id, page);
  } catch (error) {
    if (currentArtist.value?.id === artist.id) artistFailed.value = true;
    logUi(`artist page failed: ${error instanceof Error ? error.message : String(error)}`, 'warn');
  }
}
function openArtist(artist: ArtistRef) {
  // The page opens underneath: whatever covers it steps aside.
  queuePanelOpen.value = false;
  navOpen.value = false;
  if (playerExpanded.value) void collapsePlayer();
  if (tvPlayerOpen.value) closeTvPlayer();
  if (screen.value !== 'artist') { screenBeforeArtist = screen.value; artistTrail.value = []; }
  if (currentArtist.value?.id !== artist.id) artistTrail.value = [...artistTrail.value, artist];
  screen.value = 'artist';
  scrollPageToTop();
  void loadCurrentArtist();
}
function artistBack() {
  if (artistTrail.value.length > 1) {
    artistTrail.value = artistTrail.value.slice(0, -1);
    scrollPageToTop();
    void loadCurrentArtist();
    return;
  }
  artistTrail.value = [];
  if (screenBeforeArtist === 'search' && searchQuery.value) { query.value = searchQuery.value; screenBeforeSearch = 'home'; }
  screen.value = screenBeforeArtist;
  // Going back to a playlist is not opening it from the artist.
  void nextTick(() => { playlistFromArtist = false; });
}
function backToArtist(): boolean {
  if (!playlistFromArtist || !currentArtist.value) return false;
  screen.value = 'artist';
  return true;
}
async function playArtist(card: HomeCard, row: HomeRow, shuffle: boolean) {
  try {
    await playTarget({ kind: 'card', card, row }, shuffle);
  } catch (error) {
    if (!isAbortError(error)) showToast(error instanceof Error ? error.message : String(error));
  }
}
/** The track a menu is about, when it is about one song. */
function songOfTarget(target: MenuTarget): LibraryItem | undefined {
  return target.kind === 'track' ? target.track : target.kind === 'card' && target.card.kind === 'song' ? target.card.track : undefined;
}
/** The artists offered by the menu's second step. */
let menuArtists: ArtistRef[] = [];
/** "Ir para o artista": the artists YouTube Music links to this very video. Without a link (a plain upload, a
 *  local file), the search for the name. */
async function goToArtist(menu: OpenContextMenu) {
  const track = songOfTarget(menu.target);
  if (!track) return;
  const artists = track.youtubeId ? await trackArtists(track.youtubeId) : [];
  if (artists.length === 1) { openArtist(artists[0]); return; }
  if (artists.length > 1) {
    menuArtists = artists;
    contextMenu.value = { ...menu, title: t('menu.chooseArtist'), subtitle: menuHeading(menu.target).title, items: artists.map((artist) => ({ id: `artist:${artist.id}`, label: artist.name, icon: MicVocal })) };
    return;
  }
  if (!namesAnArtist(track.artist)) { showToast(t('menu.noArtist'), 'info'); return; }
  if (playerExpanded.value) void collapsePlayer();
  if (screen.value === 'playlist') screen.value = 'home';
  await nextTick();
  query.value = track.artist;
  submitSearch();
}

// ---- Home: a hero for what plays (or what to resume) and rows of cards ----
const RECENT_PLAYLISTS_KEY = 'vibedeck:recent-playlists';
function loadRecentPlaylists(): string[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(RECENT_PLAYLISTS_KEY) ?? '[]');
    return Array.isArray(parsed) ? parsed.filter((id): id is string => typeof id === 'string') : [];
  } catch {
    return [];
  }
}
/** Playlists in the order they were last played, for the Home's "your playlists" row (this device only). */
const recentPlaylistIds = ref<string[]>(loadRecentPlaylists());
watch(queuePlaylistId, (id) => {
  if (!id || isHomeListId(id)) return;
  recentPlaylistIds.value = rememberRecent(recentPlaylistIds.value, id);
  try {
    localStorage.setItem(RECENT_PLAYLISTS_KEY, JSON.stringify(recentPlaylistIds.value));
  } catch {
    // Storage can be blocked; the order then lasts until the app closes.
  }
});
const homeHeroCover = useSharpCover(() => (screen.value === 'home' ? currentTrack.value?.coverUrl : undefined));
const resumePlaylist = computed(() => playlists.value.find((playlist) => playlist.id === rememberedPlaylistId.value && !isHomeListId(playlist.id)));
const homeHero = computed<HomeHero>(() => {
  const track = currentTrack.value;
  if (track) {
    const context = playlists.value.find((playlist) => playlist.id === queuePlaylistId.value)?.name;
    return { mode: isPlaying.value ? 'playing' : 'paused', title: track.title, subtitle: shownArtist(track.artist), context, cover: track.coverUrl ? homeHeroCover.value : undefined, accent: track.accent };
  }
  const resume = resumePlaylist.value;
  if (resume) return { mode: 'resume', title: resume.name, subtitle: resume.tracks.length ? trackCountLabel(resume.tracks.length) : sourceLabel(resume.source), cover: playlistCover(resume), accent: playlistAccent(resume) };
  return { mode: 'welcome', title: '', subtitle: '' };
});
const homeGreeting = computed(() => t(greetingKey(new Date().getHours())));
const homeLibraryRow = computed<HomeRow | null>(() => {
  const own = playlists.value.filter((playlist) => !isHomeListId(playlist.id) && (playlist.tracks.length > 0 || playlist.source === 'online'));
  const cards = orderByRecent(own, recentPlaylistIds.value).map((playlist) => ({
    key: `library-${playlist.id}`, kind: 'library' as const, id: playlist.id, title: playlist.name,
    subtitle: (playlist.owned ? `${t('playlist.owned')} · ` : '') + (playlist.tracks.length ? trackCountLabel(playlist.tracks.length) : sourceLabel(playlist.source)),
    cover: playlistCover(playlist), accent: playlistAccent(playlist),
  }));
  return cards.length ? { id: 'library', title: t('home.yourPlaylists'), source: 'library', cards } : null;
});
const homeFeed = ref<HomeFeed | null>(null);
const homeFeedLoading = ref(false);
const homeFeedFailed = ref(false);
const homeRows = computed(() => [...(homeLibraryRow.value ? [homeLibraryRow.value] : []), ...(googleConnected.value ? feedRows(homeFeed.value) : [])]);
const homeFeedState = computed<HomeFeedState>(() => (!googleConnected.value ? 'signedOut' : homeFeedLoading.value ? 'loading' : homeFeedFailed.value ? 'error' : 'ready'));
let homeFeedRequest: Promise<void> | undefined;
/** The cached feed at once, then a fresh one when the cache is old (the backend decides), or always with `force`. */
function refreshHomeFeed(force = false) {
  if (!googleConnected.value) return Promise.resolve();
  if (homeFeedRequest) return homeFeedRequest;
  homeFeedLoading.value = true;
  homeFeedRequest = (async () => {
    try {
      if (!homeFeed.value) homeFeed.value = await cachedHomeFeed().catch(() => null);
      if (offlineNow.value && homeFeed.value) return;
      homeFeed.value = await loadHomeFeed(force);
      homeFeedFailed.value = false;
    } catch (error) {
      homeFeedFailed.value = true;
      logUi(`home feed failed: ${error instanceof Error ? error.message : String(error)}`, 'warn');
    } finally {
      homeFeedLoading.value = false;
      homeFeedRequest = undefined;
    }
  })();
  return homeFeedRequest;
}
watch([googleConnected, screen], ([connected, current]) => { if (connected && current === 'home') void refreshHomeFeed(); }, { immediate: true });

function homeHeroPrimary() {
  const { mode } = homeHero.value;
  if (mode === 'playing' || mode === 'paused') void togglePlayback();
  else if (mode === 'resume' && resumePlaylist.value) void playPlaylistDirect(resumePlaylist.value.id);
  else screen.value = 'libraries';
}
function homeHeroSecondary() {
  const { mode } = homeHero.value;
  if (mode === 'welcome') { void syncGoogle(); return; }
  if (mode === 'resume' && resumePlaylist.value) { void openPlaylist(resumePlaylist.value.id); return; }
  if (tvLayout.value) { openTvPlayer(); return; }
  if (queuePlaylistId.value && playlists.value.some((playlist) => playlist.id === queuePlaylistId.value)) void openPlaylist(queuePlaylistId.value);
}

/** Keeps `list` (browsed now) and the list the queue plays from; any other Home list is dropped. */
function putHomeList(list: Playlist) {
  homeLists.value = [list, ...homeLists.value.filter((known) => known.id !== list.id && known.id === queuePlaylistId.value)];
}
/** A radio's list follows its queue, which the backend keeps moving along. */
watch(queue, (tracks) => {
  const id = queuePlaylistId.value;
  const list = isRadioId(id) ? homeLists.value.find((known) => known.id === id) : undefined;
  const mirrored = list && mirroredRadio(list.tracks, tracks);
  if (list && mirrored) homeLists.value = homeLists.value.map((known) => (known === list ? { ...list, tracks: mirrored } : known));
});
let radioRequest = 0;
/** Starts the radio of an artist or of a song: its first tracks play now, the rest arrive as it goes. */
async function startRadio(seed: RadioSeed, subject: string) {
  const request = ++radioRequest;
  showToast(t('radio.opening').replace('{name}', subject), 'loading', { key: 'radio' });
  try {
    const tracks = playableNow(await startRadioTracks(seed));
    // A newer radio was asked for while this one loaded.
    if (request !== radioRequest) return;
    if (!tracks.length) { showToast(t('menu.nothingToPlay'), 'warning', { key: 'radio' }); return; }
    const id = radioListId(seed);
    putHomeList({ id, name: t('radio.name').replace('{name}', subject), source: 'online', mode: 'online', tracks, allowLocal: false });
    selectedPlaylistId.value = id;
    repeatMode.value = radioRepeatMode(repeatMode.value);
    showToast(t('radio.ready'), 'success', { key: 'radio', detail: subject, cover: tracks[0].coverUrl ?? undefined });
    await play(tracks[0]);
  } catch (error) {
    if (request !== radioRequest) return;
    if (isAbortError(error)) toasts.dismissKey('radio');
    else showToast(String(error instanceof Error ? error.message : error), 'error', { key: 'radio' });
  }
}
/** Pages of a Home list loaded after the first one (mixes are long; a few hundred tracks is plenty). */
const HOME_LIST_PAGES = 8;
let homeListGeneration = 0;
const activeHomeListLoading = computed(() => homePlaylistLoading.value && isHomeListId(activePlaylist.value?.id ?? ''));
/** The tracks of a Home list that is not in the library, loaded once (up to HOME_LIST_PAGES more pages). */
async function loadHomeListTracks(card: HomeCard): Promise<LibraryItem[]> {
  const id = `${HOME_LIST_PREFIX}${card.id}`;
  const known = homeLists.value.find((list) => list.id === id);
  putHomeList(known ?? { id, name: card.title, source: 'online', mode: 'online', tracks: [], allowLocal: false });
  if (known?.tracks.length) return known.tracks;
  let page = await googleSyncService.loadYouTubePlaylistTracks(card.id);
  const tracks = [...page.items];
  for (let loaded = 0; page.hasMore && loaded < HOME_LIST_PAGES; loaded += 1) {
    page = await googleSyncService.loadYouTubePlaylistMoreTracks(card.id);
    tracks.push(...page.items);
  }
  // Album rows come without a cover or an artist: the card has both ("Álbum • Artist • 2023").
  const albumArtist = card.kind === 'album' ? card.subtitle.split(' • ')[1]?.trim() : undefined;
  const unique = tracks
    .filter((track, index) => tracks.findIndex((other) => (other.entryId ?? other.id) === (track.entryId ?? track.id)) === index)
    .map((track) => (card.kind === 'album'
      ? { ...track, coverUrl: track.coverUrl ?? card.cover, artist: track.artist === 'YouTube' && albumArtist ? albumArtist : track.artist, album: card.title }
      : track));
  homeLists.value = homeLists.value.map((list) => (list.id === id ? { ...list, tracks: unique } : list));
  return unique;
}
async function openHomeList(card: HomeCard) {
  const id = `${HOME_LIST_PREFIX}${card.id}`;
  const generation = ++homeListGeneration;
  const known = homeLists.value.find((list) => list.id === id);
  putHomeList(known ?? { id, name: card.title, source: 'online', mode: 'online', tracks: [], allowLocal: false });
  void openPlaylist(id);
  if (known?.tracks.length) { homePlaylistLoading.value = false; return; }
  homePlaylistLoading.value = true;
  try {
    await loadHomeListTracks(card);
  } catch (error) {
    if (generation === homeListGeneration) showToast(error instanceof Error ? error.message : t('error.openList'));
  } finally {
    if (generation === homeListGeneration) homePlaylistLoading.value = false;
  }
}
/** A song card plays at once, with the row's other songs queued after it. */
function playHomeSong(card: HomeCard, row: HomeRow) {
  const tracks = rowTracks(row);
  const track = tracks.find((item) => item.youtubeId === card.id) ?? card.track;
  if (!track) return;
  const list: Playlist = { id: `${HOME_LIST_PREFIX}row-${row.id}`, name: row.title, source: 'online', mode: 'online', tracks, allowLocal: false };
  putHomeList(list);
  selectedPlaylistId.value = list.id;
  void play(track);
}
function openHomeCard(card: HomeCard, row: HomeRow) {
  if (card.kind === 'artist') return openArtist({ id: card.id, name: card.title });
  if (card.kind === 'song') return playHomeSong(card, row);
  // Library cards, and feed lists the library already has, open as the library playlist.
  if (card.kind === 'library' || playlists.value.some((playlist) => playlist.id === card.id)) return void openPlaylist(card.id);
  void openHomeList(card);
}

// ---- Context menu: right click (desktop), long press (phone) and long press of OK (TV remote) ----
type MenuTarget =
  | { kind: 'track'; track: LibraryItem; index?: number; /** The playlist the row is in. */ playlistId?: string; /** A row of the player's queue. */ queueIndex?: number }
  | { kind: 'playlist'; playlist: Playlist }
  | { kind: 'card'; card: HomeCard; row: HomeRow };
interface OpenContextMenu { x: number; y: number; title: string; subtitle?: string; items: ContextMenuItem[]; target: MenuTarget; origin: HTMLElement | null }
const contextMenu = ref<OpenContextMenu | null>(null);
/** Tracks a "play next" put right after the current one; a new "play next" goes after them, in order. */
const upNextIds = ref(new Set<string>());
watch(() => currentTrack.value?.id, (id) => {
  if (id && upNextIds.value.has(id)) upNextIds.value = new Set([...upNextIds.value].filter((known) => known !== id));
});
watch(queuePlaylistId, () => { upNextIds.value = new Set(); });
const canOpenExternal = !isAndroidDevice();

function youtubeUrlOf(target: MenuTarget): string | null {
  const listUrl = (id: string) => `https://music.youtube.com/playlist?list=${encodeURIComponent(id.replace(/^VL/, ''))}`;
  if (target.kind === 'track') return target.track.youtubeId ? `https://music.youtube.com/watch?v=${encodeURIComponent(target.track.youtubeId)}` : null;
  if (target.kind === 'playlist') return target.playlist.source === 'online' && target.playlist.id.startsWith('VL') ? listUrl(target.playlist.id) : null;
  if (target.card.kind === 'artist') return `https://music.youtube.com/channel/${encodeURIComponent(target.card.id)}`;
  if (target.card.kind === 'song') return `https://music.youtube.com/watch?v=${encodeURIComponent(target.card.id)}`;
  return target.card.id.startsWith('VL') ? listUrl(target.card.id) : null;
}
function menuHeading(target: MenuTarget): { title: string; subtitle?: string } {
  if (target.kind === 'track') return { title: target.track.title, subtitle: shownArtist(target.track.artist) };
  if (target.kind === 'playlist') return { title: target.playlist.name, subtitle: target.playlist.tracks.length ? trackCountLabel(target.playlist.tracks.length) : sourceLabel(target.playlist.source) };
  return { title: target.card.title, subtitle: target.card.subtitle };
}
function menuItemsFor(target: MenuTarget): ContextMenuItem[] {
  const queued = target.kind === 'track' ? target.queueIndex : undefined;
  // An artist is a place to go to, not something to queue.
  if (target.kind === 'card' && target.card.kind === 'artist') {
    return [{ id: 'open', label: t('menu.open'), icon: FolderOpen }, { id: 'share', label: t('menu.copyLink'), icon: Link2, separated: true }, ...(canOpenExternal ? [{ id: 'youtube', label: t('menu.openYoutube'), icon: ExternalLink }] : [])];
  }
  const isSong = target.kind === 'track' || (target.kind === 'card' && target.card.kind === 'song');
  const items: ContextMenuItem[] = [{ id: 'play', label: t('menu.play'), icon: Play }];
  if (!isSong) items.push({ id: 'shuffle', label: t('menu.shuffle'), icon: Shuffle });
  // A row of the queue is already in it: "next" moves it there, unless it is the one playing or about to.
  if (queued === undefined) items.push({ id: 'next', label: t('menu.playNext'), icon: ListStart }, { id: 'end', label: t('menu.addToQueue'), icon: ListEnd });
  else if (queued !== queueMarkIndex.value && queued !== (queueMarkIndex.value ?? -1) + 1) items.push({ id: 'next', label: t('menu.playNext'), icon: ListStart });
  if (googleConnected.value && mayHoldYoutubeTracks(target)) items.push({ id: 'addTo', label: t('menu.addToPlaylist'), icon: ListPlus });
  if (googleConnected.value && removablePlaylistOf(target)) items.push({ id: 'remove', label: t('menu.removeFromPlaylist'), icon: ListX, danger: true });
  const track = target.kind === 'track' ? target.track : target.kind === 'card' ? target.card.track : undefined;
  if (track && effectiveReason(track) !== 'removed') items.push({ id: 'favorite', label: isFavorite(track) ? t('menu.unfavorite') : t('menu.favorite'), icon: Heart, separated: true });
  const song = songOfTarget(target);
  if (googleConnected.value && song?.youtubeId) items.push({ id: 'radio', label: t('menu.startRadio'), icon: Radio });
  if (googleConnected.value && song && (song.youtubeId || namesAnArtist(song.artist))) items.push({ id: 'goArtist', label: t('menu.goToArtist'), icon: MicVocal });
  if (!isSong) items.push({ id: 'open', label: t('menu.open'), icon: FolderOpen, separated: true });
  if (target.kind === 'playlist') {
    const playlist = target.playlist;
    if (!isFavoritesPlaylistId(playlist.id) && !isHomeListId(playlist.id)) items.push({ id: 'settings', label: t('menu.settings'), icon: Settings });
    if (googleConnected.value && onlinePlaylists.value.some((item) => item.id === playlist.id && item.owned)) items.push({ id: 'deletePlaylist', label: t('menu.deletePlaylist'), icon: Trash2, danger: true });
    // A playlist loaded in full is not read again on its own: this picks up what changed elsewhere.
    if (googleConnected.value && onlinePlaylists.value.some((item) => item.id === playlist.id)) items.push({ id: 'reload', label: t('menu.reload'), icon: RefreshCw });
    if (localLibraryIds.value.has(playlist.id)) items.push({ id: 'rename', label: t('menu.rename'), icon: Pencil }, { id: 'delete', label: t('menu.delete'), icon: Trash2, danger: true });
  }
  // Sharing is a link anyone can open, so it needs no browser here: it only copies.
  if (youtubeUrlOf(target)) items.push({ id: 'share', label: t('menu.copyLink'), icon: Link2, separated: true });
  if (canOpenExternal && youtubeUrlOf(target)) items.push({ id: 'youtube', label: t('menu.openYoutube'), icon: ExternalLink });
  // Connected to a Mix Room, its queue has its own actions, together and at the end, apart from this device's.
  if (isDevelopmentBuild && remoteLink.value === 'connected' && mayHoldYoutubeTracks(target)) {
    if (remoteState.value?.track) items.push({ id: 'roomNext', label: t('mixRemote.menu.next'), icon: ListStart, separated: true }, { id: 'roomEnd', label: t('mixRemote.menu.end'), icon: ListEnd });
    else items.push({ id: 'roomStart', label: t('mixRemote.menu.start'), icon: Play, separated: true });
  }
  return items;
}
/** The user's own playlist a track row can be removed from (a YouTube track in a playlist they own). */
function removablePlaylistOf(target: MenuTarget): Playlist | undefined {
  if (target.kind !== 'track' || !target.playlistId || target.track.source !== 'youtube' || !target.track.youtubeId) return undefined;
  return onlinePlaylists.value.find((playlist) => playlist.id === target.playlistId && playlist.owned);
}
/** Takes a track out of the user's playlist on the service, then reloads the playlist so the row goes. */
async function removeTargetFromPlaylist(target: MenuTarget) {
  const playlist = removablePlaylistOf(target);
  if (!playlist || target.kind !== 'track') return;
  await invoke('remove_from_youtube_playlist', { playlistId: playlist.id, videoId: target.track.youtubeId, entryId: target.track.entryId });
  showToast(t('menu.removed').replace('{name}', playlist.name), 'success');
  void retryPlaylistLoad(playlist.id);
}
function mayHoldYoutubeTracks(target: MenuTarget): boolean {
  if (target.kind === 'track') return target.track.source === 'youtube' && Boolean(target.track.youtubeId);
  if (target.kind === 'card') return target.card.kind !== 'song' || Boolean(target.card.track?.youtubeId);
  return target.playlist.tracks.length === 0 || target.playlist.tracks.some((track) => track.source === 'youtube');
}
/** The playlists the user owns, where tracks can be added (not the one the tracks come from). */
function ownedPlaylistsFor(target: MenuTarget): Playlist[] {
  const from = target.kind === 'playlist' ? target.playlist.id : target.kind === 'card' ? target.card.id : null;
  return onlinePlaylists.value.filter((playlist) => playlist.owned && playlist.id !== from);
}
/** Second step of "Adicionar à playlist": a menu with the user's own playlists, by the first one. */
function openAddToPlaylistMenu(menu: OpenContextMenu) {
  const owned = ownedPlaylistsFor(menu.target);
  // After the first menu has closed (and given the focus back), so this one opens fresh.
  window.setTimeout(() => {
    contextMenu.value = { ...menu, title: t('menu.addToTitle'), subtitle: menuHeading(menu.target).title, items: [{ id: 'newPlaylist', label: t('menu.newPlaylist'), icon: Plus }, ...owned.map((playlist) => ({ id: `playlist:${playlist.id}`, label: playlist.name, icon: UserRound }))] };
  }, 0);
}
/** Sends the YouTube tracks of a target to one of the user's playlists, then reloads that playlist. */
async function addTargetToPlaylist(menu: OpenContextMenu, playlistId: string) {
  const { target } = menu;
  const playlist = onlinePlaylists.value.find((item) => item.id === playlistId);
  if (!playlist) return;
  const videoIds = await youtubeIdsOf(target);
  if (!videoIds.length) { showToast(t('menu.onlyYoutube'), 'warning'); return; }
  // What the playlist already has: the whole of it, or a repeat could hide in a page not loaded yet.
  if (!fullyLoadedPlaylists.value.has(playlistId)) await loadAllPlaylistTracks(playlistId);
  const present = new Set(onlinePlaylists.value.find((item) => item.id === playlistId)?.tracks.map((track) => track.youtubeId));
  const fresh = videoIds.filter((id) => !present.has(id));
  if (fresh.length < videoIds.length) { askAboutRepeats(menu, playlist, videoIds, fresh); return; }
  await sendToPlaylist(playlist, videoIds, addedSubject(target));
}
/** The song a notice shows. */
function addedSubject(target: MenuTarget): { title: string; cover?: string } {
  return { title: menuHeading(target).title, cover: songOfTarget(target)?.coverUrl ?? undefined };
}
/** What the "already in the playlist" menu would send, by the item chosen. */
let pendingRepeats: { playlist: Playlist; all: string[]; fresh: string[]; subject: { title: string; cover?: string } } | null = null;
function askAboutRepeats(menu: OpenContextMenu, playlist: Playlist, all: string[], fresh: string[]) {
  pendingRepeats = { playlist, all, fresh, subject: addedSubject(menu.target) };
  const repeated = all.length - fresh.length;
  const items: ContextMenuItem[] = [];
  // The safe choice comes first: it takes the focus.
  if (fresh.length) items.push({ id: 'repeat:fresh', label: t('menu.repeat.onlyNew').replace('{count}', String(fresh.length)), icon: ListPlus });
  items.push({ id: 'repeat:cancel', label: t('menu.repeat.cancel'), icon: ListX }, { id: 'repeat:all', label: t(all.length === 1 ? 'menu.repeat.again' : 'menu.repeat.all'), icon: Plus });
  const subtitle = (all.length === 1 ? t('menu.repeat.one') : t('menu.repeat.many').replace('{count}', String(repeated))).replace('{name}', playlist.name);
  // After the menu that led here has closed.
  window.setTimeout(() => { contextMenu.value = { ...menu, title: t('menu.repeat.title'), subtitle, items }; }, 0);
}
async function answerRepeats(choice: string) {
  const pending = pendingRepeats;
  pendingRepeats = null;
  if (!pending || choice === 'cancel') return;
  await sendToPlaylist(pending.playlist, choice === 'all' ? pending.all : pending.fresh, pending.subject);
}
async function sendToPlaylist(playlist: Playlist, videoIds: string[], subject: { title: string; cover?: string }) {
  const playlistId = playlist.id;
  const sent = await invoke<number>('add_to_youtube_playlist', { playlistId, videoIds });
  if (sent === 1) showToast(t('toast.added'), 'success', { detail: `${subject.title} · ${playlist.name}`, cover: subject.cover });
  else showToast(t('menu.added.many').replace('{count}', String(sent)).replace('{name}', playlist.name), 'success');
  // The playlist changed on the service: load it again so the new tracks show (and play) here too.
  void retryPlaylistLoad(playlistId);
}
async function youtubeIdsOf(target: MenuTarget): Promise<string[]> {
  return (await tracksOfTarget(target))
    .filter((track) => track.source === 'youtube' && track.youtubeId && effectiveReason(track) !== 'removed')
    .map((track) => track.youtubeId as string);
}
/** What goes into the playlist being named ("Adicionar à playlist" → "Nova playlist"); null from the sources screen. */
let newPlaylistTracks: MenuTarget | null = null;
let creatingPlaylist = false;
function askNewPlaylist(target: MenuTarget | null) {
  newPlaylistTracks = target;
  // After the menu has closed and given the focus back, so the dialog returns it to the right place.
  window.setTimeout(() => libraryManager.value?.openNewPlaylist(), 0);
}
/** Waits between two reads of the list, for a change the service has accepted but does not show yet. */
const LISTING_RETRY_MS = 2000;
async function refreshListingUntil(done: () => boolean) {
  await refreshProviderListing(YOUTUBE_PROVIDER_ID);
  if (done()) return;
  await new Promise((resolve) => window.setTimeout(resolve, LISTING_RETRY_MS));
  await refreshProviderListing(YOUTUBE_PROVIDER_ID);
}
async function createYoutubePlaylist(name: string) {
  const target = newPlaylistTracks;
  newPlaylistTracks = null;
  if (creatingPlaylist) return;
  creatingPlaylist = true;
  try {
    // Read before creating: if the tracks cannot be read, no empty playlist is left behind.
    const videoIds = target ? await youtubeIdsOf(target) : [];
    const playlistId = await invoke<string>('create_youtube_playlist', { title: name });
    try {
      if (videoIds.length) await invoke<number>('add_to_youtube_playlist', { playlistId, videoIds });
      showToast(t('playlist.created').replace('{name}', name), 'success');
    } finally {
      // The playlist exists even if adding failed.
      await refreshListingUntil(() => onlinePlaylists.value.some((playlist) => playlist.id === playlistId));
      if (videoIds.length) void retryPlaylistLoad(playlistId);
    }
  } catch (error) {
    if (!isAbortError(error)) showToast(error instanceof Error ? error.message : String(error));
  } finally {
    creatingPlaylist = false;
  }
}
async function deleteYoutubePlaylist(playlistId: string) {
  const name = onlinePlaylists.value.find((playlist) => playlist.id === playlistId)?.name ?? '';
  try {
    await invoke('delete_youtube_playlist', { playlistId });
    if (selectedPlaylistId.value === playlistId) {
      selectedPlaylistId.value = 'local';
      if (screen.value === 'playlist') screen.value = 'libraries';
    }
    showToast(t('playlist.deleted').replace('{name}', name), 'success');
    await refreshListingUntil(() => !onlinePlaylists.value.some((playlist) => playlist.id === playlistId));
  } catch (error) {
    if (!isAbortError(error)) showToast(error instanceof Error ? error.message : String(error));
  }
}
function openContextMenu(event: MouseEvent, target: MenuTarget) {
  event.preventDefault();
  event.stopPropagation();
  // A library card of the Home is a playlist of the library.
  if (target.kind === 'card' && target.card.kind === 'library') {
    const cardId = target.card.id;
    const playlist = playlists.value.find((item) => item.id === cardId);
    if (playlist) target = { kind: 'playlist', playlist };
  }
  const origin = event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
  // A menu opened from the keyboard or the remote has no pointer position: it opens by the element.
  const box = origin?.getBoundingClientRect();
  const fromPointer = event.clientX !== 0 || event.clientY !== 0;
  contextMenu.value = {
    x: fromPointer || !box ? event.clientX : box.left + Math.min(box.width / 2, 48),
    y: fromPointer || !box ? event.clientY : box.top + Math.min(box.height / 2, 48),
    ...menuHeading(target), items: menuItemsFor(target), target, origin,
  };
}
function closeContextMenu() {
  contextMenu.value = null;
}

/** The tracks a target stands for, loading an online playlist in full first (a queue needs every page). */
async function tracksOfTarget(target: MenuTarget): Promise<LibraryItem[]> {
  if (target.kind === 'track') return [target.track];
  if (target.kind === 'card' && target.card.kind === 'song') return target.card.track ? [target.card.track] : [];
  const id = target.kind === 'playlist' ? target.playlist.id : target.card.id;
  const library = playlists.value.find((item) => item.id === id);
  if (target.kind === 'card' && !library) return loadHomeListTracks(target.card);
  if (library?.source === 'online' && library.id.startsWith('VLPL') && !fullyLoadedPlaylists.value.has(library.id)) await loadAllPlaylistTracks(library.id);
  return playlists.value.find((item) => item.id === id)?.tracks ?? [];
}
/** Sends the edited queue to the native player in a new generation, as a repeat change does: the track keeps playing. */
function syncNativeQueue() {
  if (!usingNativeAudio.value || !currentTrack.value) return;
  const request = {
    repeatMode: repeatMode.value,
    terminalBehavior: terminalBehaviorForRepeatMode(repeatMode.value),
    playlistId: queuePlaylistId.value ?? '',
    trackId: currentTrack.value.id,
    baseRevision: nativePlayerRevision.value,
    queueSource: queueSource.value,
    queueGeneration: queueGeneration.value,
    queueIndex: queueIndex.value,
    queue: [...queue.value],
    shuffled: queueShuffled.value,
  };
  nativeRepeatSync = nativeRepeatSync
    .then(async () => { applyNativePlayerSnapshot(await googleSyncService.setRepeatMode(request)); })
    .catch((error) => { reportBridgeFailure(error, 'edit_queue'); });
}
/** "Tocar a seguir" / "Adicionar ao fim da fila". With nothing playing, the tracks simply start playing. */
function addToQueue(tracks: LibraryItem[], place: QueueEditPlace, name: string) {
  const playable = playableNow(tracks);
  if (!playable.length) { showToast(t('menu.nothingToPlay'), 'warning'); return; }
  const index = currentTrack.value ? (queueIndex.value >= 0 ? queueIndex.value : queue.value.findIndex((item) => item.id === currentTrack.value?.id)) : -1;
  if (!currentTrack.value || index < 0 || !queue.value.length) {
    const list: Playlist = { id: `${HOME_LIST_PREFIX}queue`, name, source: playable.every((track) => track.source === 'local') ? 'local' : 'online', mode: 'mixed', tracks: playable, allowLocal: false };
    putHomeList(list);
    selectedPlaylistId.value = list.id;
    void play(playable[0]);
    return;
  }
  const result = editQueue(queue.value, index, playable, place, upNextIds.value);
  if (!result.added) { showToast(t('menu.alreadyQueued'), 'info'); return; }
  queue.value = result.tracks;
  queueIndex.value = result.index;
  if (place === 'next') upNextIds.value = new Set([...upNextIds.value, ...playable.map((track) => track.id)]);
  queueGeneration.value += 1;
  queueActivationPending.value = usingNativeAudio.value;
  syncNativeQueue();
  logUi(`player queue edited: place=${place}, added=${result.added}, queue=${queue.value.length}, index=${queueIndex.value}, generation=${queueGeneration.value}`);
  showToast(t(place === 'next' ? 'menu.done.next' : 'menu.done.end').replace('{name}', name), 'success');
}
/** Connected to a Mix Room, "play next" and "add to queue" are for the queue of the room, not for this device's. */
async function addToMixRoom(tracks: LibraryItem[], place: QueueEditPlace | 'start', name: string) {
  const sendAll = async (commands: RemoteCommand[]) => { for (const command of commands) await sendMixCommand(command); };
  try {
    if (place === 'start') {
      const started = mixCommands.startQueue(playableNow(tracks));
      if (!started) { showToast(t('mixRemote.localOnly'), 'warning'); return; }
      await sendMixCommand(started.start);
      showToast(t('mixRemote.sent').replace('{name}', name), 'success');
      // The rest of the list goes in once the room is playing the first of it.
      if (started.rest.length) {
        for (let waited = 0; waited < 40 && !remoteState.value?.track; waited += 1) await new Promise((resolve) => window.setTimeout(resolve, 250));
        if (remoteState.value?.track) await sendAll(mixCommands.addRest(started.rest));
      }
      return;
    }
    // One chunk after another, in the order that leaves the list as it was listed.
    const commands = mixCommands.addTracks(tracks, place);
    if (!commands.length) { showToast(t('mixRemote.localOnly'), 'warning'); return; }
    await sendAll(commands);
    showToast(t('mixRemote.sent').replace('{name}', name), 'success');
  } catch {
    showToast(t('mixRemote.notConnected'), 'warning');
  }
}
async function playTarget(target: MenuTarget, shuffle: boolean) {
  if (target.kind === 'track') {
    if (target.queueIndex !== undefined) {
      // By id: the queue may have moved while the menu was open.
      const at = queue.value[target.queueIndex]?.id === target.track.id ? target.queueIndex : queue.value.findIndex((item) => item.id === target.track.id);
      return void playQueueTrack({ queueIndex: at, trackId: target.track.id });
    }
    const inView = target.index !== undefined && activePlaylist.value.tracks[target.index]?.id === target.track.id;
    return void play(target.track, false, false, inView ? target.index : undefined);
  }
  if (target.kind === 'playlist') return void playPlaylistDirect(target.playlist.id, shuffle);
  if (target.card.kind === 'song') return playHomeSong(target.card, target.row);
  if (playlists.value.some((item) => item.id === target.card.id)) return void playPlaylistDirect(target.card.id, shuffle);
  const tracks = playableNow(await loadHomeListTracks(target.card));
  if (!tracks.length) { showToast(t('menu.nothingToPlay'), 'warning'); return; }
  selectedPlaylistId.value = `${HOME_LIST_PREFIX}${target.card.id}`;
  if (shuffle && tracks.length > 1) shuffleActivePlaylist();
  else void play(tracks[0]);
}
async function runMenuAction(id: string) {
  const menu = contextMenu.value;
  if (!menu) return;
  const { target } = menu;
  const name = menuHeading(target).title;
  try {
    if (id === 'play' || id === 'shuffle') await playTarget(target, id === 'shuffle');
    else if (id === 'next' || id === 'end') addToQueue(await tracksOfTarget(target), id, name);
    else if (id === 'roomNext' || id === 'roomEnd' || id === 'roomStart') await addToMixRoom(await tracksOfTarget(target), id === 'roomNext' ? 'next' : id === 'roomEnd' ? 'end' : 'start', name);
    else if (id === 'addTo') openAddToPlaylistMenu(menu);
    else if (id === 'goArtist') await goToArtist(menu);
    else if (id === 'radio') { const song = songOfTarget(target); if (song?.youtubeId) await startRadio(songRadioSeed(song.youtubeId), song.title); }
    else if (id === 'reload' && target.kind === 'playlist') { showToast(t('menu.reloading').replace('{name}', target.playlist.name), 'info'); await retryPlaylistLoad(target.playlist.id); }
    else if (id.startsWith('artist:')) { const artist = menuArtists.find((item) => item.id === id.slice('artist:'.length)); if (artist) openArtist(artist); }
    else if (id === 'newPlaylist') askNewPlaylist(target);
    else if (id === 'deletePlaylist' && target.kind === 'playlist') { const { id: playlistId } = target.playlist; window.setTimeout(() => libraryManager.value?.openDeletePlaylist(playlistId), 0); }
    else if (id === 'remove') await removeTargetFromPlaylist(target);
    else if (id.startsWith('playlist:')) await addTargetToPlaylist(menu, id.slice('playlist:'.length));
    else if (id.startsWith('repeat:')) await answerRepeats(id.slice('repeat:'.length));
    else if (id === 'open') {
      if (target.kind === 'playlist') void openPlaylist(target.playlist.id);
      else if (target.kind === 'card') openHomeCard(target.card, target.row);
    } else if (id === 'favorite') {
      const track = target.kind === 'track' ? target.track : target.kind === 'card' ? target.card.track : undefined;
      if (track) void toggleFavorite(track);
    } else if (id === 'settings' && target.kind === 'playlist') openPlaylistSettings(target.playlist);
    else if (id === 'rename' && target.kind === 'playlist') libraryManager.value?.openRename(target.playlist.id);
    else if (id === 'delete' && target.kind === 'playlist') libraryManager.value?.openDelete(target.playlist.id);
    else if (id === 'share') {
      const url = youtubeUrlOf(target);
      if (url) { await navigator.clipboard.writeText(url); showToast(t('menu.linkCopied'), 'success'); }
    } else if (id === 'youtube') {
      const url = youtubeUrlOf(target);
      if (url) void invoke('open_external_url', { url }).catch((error) => showToast(error instanceof Error ? error.message : String(error)));
    }
  } catch (error) {
    if (!isAbortError(error)) showToast(error instanceof Error ? error.message : String(error));
  }
}

/** Resolves the next online track of the queue in the background, so changing track does not wait for the network. */
function scheduleNextTrackPreparation() {
  if (nextTrackPrepareTimer !== undefined) window.clearTimeout(nextTrackPrepareTimer);
  const generation = playbackGeneration;
  nextTrackPrepareTimer = window.setTimeout(() => {
    nextTrackPrepareTimer = undefined;
    if (generation !== playbackGeneration) return;
    // Preparing the next track needs the network; offline there is nothing to prepare.
    if (offlineNow.value) return;
    const upcoming = preparationTargets(queue.value, queueIndex.value, repeatMode.value).slice(0, NEXT_TRACKS_TO_PREPARE);
    // One after the other, so the preparations do not compete with the track that is playing.
    void (async () => {
      for (const track of upcoming) {
        if (generation !== playbackGeneration || !track.youtubeId) return;
        await googleSyncService.prepareNextAudio(track.youtubeId);
      }
    })();
  }, NEXT_TRACK_PREPARE_DELAY_MS);
}

async function play(item: LibraryItem, fromQueue = false, forceRestart = false, selectedTrackIndex?: number, onPlaybackFailure?: (error: unknown) => void) {
  // Unavailable tracks (signed out, file missing, not saved while offline) are listed but never started directly.
  if (isBlocked(item)) {
    showToast(blockedMessage(item), 'warning');
    // The app may only think the network is down: have the monitor settle it, so the next try works.
    if (effectiveReason(item) === 'offline') void recheckConnectivity();
    return;
  }
  // Downloads step aside while a track loads.
  signalPlayerBusy();
  let visiblePlaylist = activePlaylist.value;
  const inRadio = fromQueue ? -1 : radioQueueIndex(visiblePlaylist?.id, queuePlaylistId.value, queue.value, item.id);
  if (inRadio >= 0) {
    queueIndex.value = inRadio;
    queueActivationPending.value = true;
    fromQueue = true;
  }
  if (!fromQueue && visiblePlaylist?.id.startsWith('VLPL') && visiblePlaylist.source === 'online' && !fullyLoadedPlaylists.value.has(visiblePlaylist.id)) {
    const playlistId = visiblePlaylist.id;
    const generation = playlistOpenGeneration;
    logUi(`player queue activation waiting for terminal: playlist=${playlistId}, visible=${visiblePlaylist.tracks.length}, terminal=${visiblePlaylist.terminal === true}, cursor=${Boolean(visiblePlaylist.continuation)}, generation=${generation}`);
    await loadAllPlaylistTracks(playlistId, undefined, generation);
    if (activePlaylist.value.id !== playlistId || !fullyLoadedPlaylists.value.has(playlistId)) {
      logUi(`player queue activation blocked: playlist=${playlistId}, visible=${visiblePlaylist.tracks.length}, terminal=${visiblePlaylist.terminal === true}, active=${activePlaylist.value.id}, generation=${generation}`);
      showToast(t('playlist.notConfirmed'), 'warning');
      return;
    }
    visiblePlaylist = activePlaylist.value;
    logUi(`player queue activation resumed: playlist=${playlistId}, visible=${visiblePlaylist.tracks.length}, terminal=${visiblePlaylist.terminal === true}, generation=${generation}`);
  }
  const playlist = fromQueue && queuePlaylistId.value
    ? { id: queuePlaylistId.value, name: t('queue.playerQueue'), source: queueSource.value, mode: queueSource.value === 'youtube' || queueSource.value === 'online' ? 'online' as const : 'local' as const, tracks: [...queue.value] }
    : visiblePlaylist;
  if (!fromQueue && visiblePlaylist?.tracks.some((track) => track.id === item.id)) {
    const playable = playableNow(visiblePlaylist.tracks);
    const chosen = selectedTrackIndex !== undefined
      && selectedTrackIndex >= 0
      && selectedTrackIndex < visiblePlaylist.tracks.length
      && visiblePlaylist.tracks[selectedTrackIndex].id === item.id
      ? visiblePlaylist.tracks[selectedTrackIndex]
      : item;
    const selected = playable.indexOf(chosen) >= 0 ? playable.indexOf(chosen) : playable.findIndex((track) => track.id === item.id);
    const sequence = createSelectedTrackQueue(playable, selected, repeatMode.value);
    queueGeneration.value += 1;
    queueActivationPending.value = true;
    queuePlaylistId.value = visiblePlaylist.id;
    queueSource.value = visiblePlaylist.source;
    queue.value = sequence.tracks;
    queueIndex.value = sequence.index;
    queueShuffled.value = false;
    logUi(`player queue built: playlist=${visiblePlaylist.id}, visible=${visiblePlaylist.tracks.length}, queue=${sequence.tracks.length}, index=${sequence.index}, repeat=${repeatMode.value}, generation=${queueGeneration.value}, selected=${item.id}, ids=${sequence.tracks.map((track) => track.id).join(',')}`);
  } else if (!queueOwnsTrack(item, playlist)) setQueueContext(playlist);
  if (!playlist || queuePlaylistId.value !== playlist.id || !playlist.tracks.some((track) => track.id === item.id)) return;
  queueIndex.value = queueIndexForTrack(queue.value, queueIndex.value, item.id);
  if (queueIndex.value < 0) return;
  if (currentTrack.value?.id === item.id
    && activePlaybackQueueIndex === queueIndex.value
    && !queueActivationPending.value
    && !forceRestart) {
    if (usingNativeAudio.value) {
      if (!isPlaying.value) {
        await googleSyncService.setAudioPaused(false);
        isPlaying.value = true;
      }
    } else if (audio.value && audio.value.paused) {
      await audio.value.play();
      isPlaying.value = true;
    }
    return;
  }
  const requestGeneration = ++playbackGeneration;
  const activationSequence = ++playbackActivationSequence;
  activePlaybackQueueIndex = queueIndex.value;
  nativeSeekPending.value = null;
  if (nativeSeekTimer) {
    window.clearTimeout(nativeSeekTimer);
    nativeSeekTimer = undefined;
  }
  activePlaybackAbort?.abort();
  const abortController = new AbortController();
  activePlaybackAbort = abortController;
  const request: PlayerRequest = { generation: requestGeneration, playlistId: playlist.id, trackId: item.id };
  activePlayerRequest = request;
  logUi(`player queue activation start: intent=${activationSequence}, playlist=${playlist.id}, source=${queueSource.value}, queue=${queue.value.length}, index=${queueIndex.value}, repeat=${repeatMode.value}, generation=${queueGeneration.value}, request=${requestGeneration}, track=${item.id}, activationPending=${queueActivationPending.value}`);
  visualizerRequestGeneration += 1;
  nativeTrackEnded.value = false;
  currentTrack.value = item;
  isPlaying.value = false;
  usingNativeAudio.value = false;
  visualizerLevels.value = [];
  currentTime.value = 0;
  duration.value = item.durationSeconds ?? 0;
  if (!item.audioUrl && item.youtubeId) {
    try {
        const stream = await googleSyncService.playAudio(item.youtubeId, { track: item, queue: [...queue.value], playlistId: playlist.id, queueSource: queueSource.value, shuffled: queueShuffled.value, repeatMode: repeatMode.value, terminalBehavior: terminalBehaviorForRepeatMode(repeatMode.value), queueGeneration: queueGeneration.value, queueIndex: queueIndex.value, activationSequence }, abortController.signal);
        if (!isCurrentPlayerRequest(request, activePlayerRequest)) {
          logUi(`player queue activation stale completion: intent=${activationSequence}, request=${requestGeneration}, track=${item.id}`);
          return;
        }
        logUi(`player queue activation complete: intent=${activationSequence}, request=${requestGeneration}, queueGeneration=${queueGeneration.value}, index=${queueIndex.value}, track=${item.id}, native=true`);
        if (stream.durationSeconds) { duration.value = Number(stream.durationSeconds); item.durationSeconds = duration.value; item.duration = formatTime(duration.value); }
        nativeVolumePending.value = currentVolumeIntent();
        try { await syncNativeVolume(); } catch {
         // Playback should continue even if the native volume preference is temporarily unavailable.
       }
       usingNativeAudio.value = true;
      isPlaying.value = true;
      scheduleNextTrackPreparation();
    } catch (error) {
      if (!isCurrentPlayerRequest(request, activePlayerRequest)) return;
      queueActivationPending.value = false;
      activePlaybackQueueIndex = -1;
      isPlaying.value = false;
      onPlaybackFailure?.(error);
      logUi(`player queue activation failed: intent=${activationSequence}, request=${requestGeneration}, track=${item.id}, native=true, reason=${activationFailureReason(error)}`, 'error');
      showToast(error instanceof Error ? error.message : t('error.resolveAudio'));
    }
    return;
  }
  if (item.source === 'local' && !item.audioUrl) {
     try {
           const snapshot = await localLibraryService.playTrack(item.id, item.managedPath, { track: item, queue: [...queue.value], playlistId: playlist.id, queueSource: queueSource.value, shuffled: queueShuffled.value, repeatMode: repeatMode.value, terminalBehavior: terminalBehaviorForRepeatMode(repeatMode.value), queueGeneration: queueGeneration.value, queueIndex: queueIndex.value, activationSequence });
       if (!isCurrentPlayerRequest(request, activePlayerRequest)) {
         logUi(`player queue activation stale completion: intent=${activationSequence}, request=${requestGeneration}, track=${item.id}`);
         return;
       }
       applyNativePlayerSnapshot(snapshot);
       logUi(`player queue activation complete: intent=${activationSequence}, request=${requestGeneration}, queueGeneration=${snapshot.queueGeneration}, index=${snapshot.queueIndex}, revision=${snapshot.revision}, track=${item.id}, native=true`);
       nativeVolumePending.value = currentVolumeIntent();
       try { await syncNativeVolume(); } catch {
        // Playback should continue even if the native volume preference is temporarily unavailable.
      }
      usingNativeAudio.value = true;
      isPlaying.value = true;
     } catch (error) {
      if (!isCurrentPlayerRequest(request, activePlayerRequest)) return;
      queueActivationPending.value = false;
      activePlaybackQueueIndex = -1;
      isPlaying.value = false;
      logUi(`player queue activation failed: intent=${activationSequence}, request=${requestGeneration}, track=${item.id}, native=true, reason=${activationFailureReason(error)}`, 'error');
       const normalized = reportBridgeFailure(error, 'play_local_audio');
       showToast(localPlaybackErrorMessage(normalized));
    }
    return;
  }
  if (!audio.value || !item.audioUrl) {
    queueActivationPending.value = false;
    activePlaybackQueueIndex = -1;
    return;
  }
  nextTick(() => {
    if (!isCurrentPlayerRequest(request, activePlayerRequest)) return;
    if (!audio.value) return;
    audio.value.src = item.audioUrl as string;
    applyElementVolume();
    void audio.value.play();
    queueActivationPending.value = false;
  });
}


async function togglePlayback() {
  if (!currentTrack.value) return;
  if (usingNativeAudio.value) {
    if (isPlaying.value) {
       try { await googleSyncService.setAudioPaused(true); isPlaying.value = false; visualizerLevels.value = []; }
      catch (error) { showToast(error instanceof Error ? error.message : t('error.pause')); }
    } else {
      try { await googleSyncService.setAudioPaused(false); isPlaying.value = true; }
      catch (error) { showToast(error instanceof Error ? error.message : t('error.resume')); }
    }
    return;
  }
  if (!audio.value) return;
   if (isPlaying.value) {
     audio.value.pause();
     visualizerLevels.value = [];
   }
  else void audio.value.play();
  isPlaying.value = !isPlaying.value;
}

function moveInQueue(direction: 1 | -1) {
  if (!queue.value.length || !currentTrack.value) return;
  // With the native player the backend owns the queue (D-021): the page says where to go, the backend
  // picks the track (skipping what cannot play) and the page follows through the player-state event.
  if (usingNativeAudio.value && isTauriRuntime()) {
    logUi(`player queue step requested: direction=${direction}, from=${queueIndex.value}, queue=${queue.value.length}, repeat=${repeatMode.value}, generation=${queueGeneration.value}`);
    void invoke('player_step', { direction }).catch((error) => {
      showToast(error instanceof Error ? error.message : t('error.changeTrack'));
    });
    return;
  }
  const index = queueIndex.value >= 0 ? queueIndex.value : queue.value.findIndex((item) => item.id === currentTrack.value?.id);
  if (index < 0) return;
  const intent = createQueueMoveIntent(index, queue.value.length, direction, repeatMode.value, playbackActivationSequence, (candidate) => !isBlocked(queue.value[candidate]));
  logUi(`player queue manual intent=${intent?.activationSequence ?? playbackActivationSequence}: direction=${direction}, from=${index}:${queue.value[index]?.id ?? 'none'}, to=${intent ? `${intent.toIndex}:${queue.value[intent.toIndex]?.id ?? 'none'}` : 'terminal'}, queue=${queue.value.length}, repeat=${repeatMode.value}, generation=${queueGeneration.value}, activationPending=${queueActivationPending.value}`);
  if (!intent) return;
  queueIndex.value = intent.toIndex;
  queueActivationPending.value = true;
  void play(queue.value[intent.toIndex], true);
}

function openQueueMenu(event: MouseEvent, selection: PlayerQueuePanelEvents['select-track']) {
  const track = queue.value[selection.queueIndex];
  if (track?.id === selection.trackId) openContextMenu(event, { kind: 'track', track, queueIndex: selection.queueIndex });
}
function playQueueTrack(selection: PlayerQueuePanelEvents['select-track']) {
  const item = queue.value[selection.queueIndex];
  if (!item || item.id !== selection.trackId) return;
  queueIndex.value = selection.queueIndex;
  queueActivationPending.value = true;
  void play(item, true);
}

function cycleRepeatMode() {
  const previousMode = repeatMode.value;
  repeatMode.value = nextRepeatMode(previousMode);
  if (isRadioId(queuePlaylistId.value) && repeatMode.value === 'playlist') repeatMode.value = nextRepeatMode('playlist');
  if (currentTrack.value && queue.value.length) {
    const currentIndex = queueIndex.value >= 0 ? queueIndex.value : queue.value.findIndex((item) => item.id === currentTrack.value?.id);
    if (currentIndex >= 0 && repeatMode.value !== previousMode) {
      const sourcePlaylist = playlists.value.find((item) => item.id === queuePlaylistId.value);
      const sequence = queueForRepeatTransition(
        queue.value,
        currentIndex,
        previousMode,
        repeatMode.value,
        playableTracks(sourcePlaylist?.tracks ?? queue.value),
        currentTrack.value.id,
      );
      queue.value = sequence.tracks;
      queueIndex.value = sequence.index;
      queueGeneration.value += 1;
      queueActivationPending.value = usingNativeAudio.value;
    }
    if (usingNativeAudio.value) {
      const request = {
        repeatMode: repeatMode.value,
        terminalBehavior: terminalBehaviorForRepeatMode(repeatMode.value),
        playlistId: queuePlaylistId.value ?? '',
        trackId: currentTrack.value?.id ?? '',
        baseRevision: nativePlayerRevision.value,
        queueSource: queueSource.value,
        queueGeneration: queueGeneration.value,
        queueIndex: queueIndex.value,
        queue: [...queue.value],
        shuffled: queueShuffled.value,
      };
      nativeRepeatSync = nativeRepeatSync
        .then(async () => { applyNativePlayerSnapshot(await googleSyncService.setRepeatMode(request)); })
        .catch((error) => { reportBridgeFailure(error, 'set_repeat_mode'); });
    }
  }
}

function moveAfterTrackEnded(expected?: { trackId?: string; queueGeneration: number; queueIndex: number }) {
  if (queueActivationPending.value) return;
  if (!currentTrack.value || !queue.value.length) return;
  const index = queueIndex.value >= 0 ? queueIndex.value : queue.value.findIndex((item) => item.id === currentTrack.value?.id);
  if (expected && (expected.trackId !== currentTrack.value.id || expected.queueGeneration !== queueGeneration.value || expected.queueIndex !== index)) return;
  if (index < 0) return;
  logUi(`player queue track ended: track=${currentTrack.value.id}, index=${index}, queue=${queue.value.length}, repeat=${repeatMode.value}, generation=${queueGeneration.value}, expected=${expected?.trackId ?? 'browser'}`);
  const plainNext = nextQueueIndex(index, queue.value.length, repeatMode.value);
  // Skips what cannot play now (not saved while offline); null when nothing playable is left.
  const nextIndex = firstAllowedIndex(index, queue.value.length, (cursor) => nextQueueIndex(cursor, queue.value.length, repeatMode.value), (candidate) => !isBlocked(queue.value[candidate]));
  if (nextIndex === null && plainNext !== null) showToast(t('offline.noOtherDownloaded'), 'warning');
  if (nextIndex === null) {
    logUi(`player queue terminal reached: track=${currentTrack.value.id}, index=${index}, queue=${queue.value.length}, repeat=${repeatMode.value}, generation=${queueGeneration.value}`);
    isPlaying.value = false;
    void googleSyncService.setAudioPaused(true);
    return;
  }
  queueIndex.value = nextIndex;
  if (nextIndex === index) isPlaying.value = false;
  void play(queue.value[queueIndex.value], true, nextIndex === index);
}

async function loadFavorites() {
  if (!isTauriRuntime()) return;
  try {
    favoriteItems.value = (await favoritesService.load()).items;
  } catch (error) {
    logUi(`favorites load failed: ${error instanceof Error ? error.message : String(error)}`, 'error');
    showToast(error instanceof Error ? error.message : t('error.loadFavorites'));
  }
}

/** Updates the list at once, then confirms with the native store; the latest toggle wins. */
async function toggleFavorite(item: LibraryItem) {
  const favorite = !isFavorite(item);
  const entry = toFavoriteItem(item);
  const previous = favoriteItems.value;
  const sequence = ++favoriteSequence;
  favoriteItems.value = applyFavorite(previous, entry, favorite);
  if (!isTauriRuntime()) return;
  try {
    const store = await favoritesService.set(entry, favorite);
    if (sequence === favoriteSequence) favoriteItems.value = store.items;
  } catch (error) {
    if (sequence === favoriteSequence) favoriteItems.value = previous;
    showToast(error instanceof Error ? error.message : t('error.saveFavorite'));
  }
}

function openArtwork(item: LibraryItem, event: MouseEvent) {
  if (!item.coverUrl) return;
  artworkViewerOrigin.value = event.currentTarget as HTMLElement;
  artworkViewerTrack.value = item;
}

function isFavorite(item: LibraryItem) {
  return favoriteKeys.value.has(favoriteKey(item));
}

function addFilesToPlaylist(files: File[], playlistId = selectedPlaylistId.value) {
  const supported = files.filter((file) => file.type.startsWith('audio/'));
  const target = localPlaylistTarget(playlistId);
  if (!target || !supported.length) return;
  const existing = new Set(localTracks.value.map((track) => track.fileName));
  const imported = supported.filter((file) => !existing.has(file.name)).map((file, index): LibraryItem => ({
    id: `local-${file.name}-${file.lastModified}`,
    title: file.name.replace(/\.[^/.]+$/, ''),
    artist: 'Arquivo local',
    album: 'Biblioteca local',
    duration: '--:--',
    source: 'local',
    accent: ['#4ecba6', '#e6a85c', '#c1a6ff'][index % 3],
    audioUrl: URL.createObjectURL(file),
    fileName: file.name,
  }));
  imported.forEach((item) => { if (item.audioUrl) transientObjectUrls.add(item.audioUrl); });
  if (!imported.length) return;
  localTracks.value.push(...imported);
  if (playlistId === selectedPlaylistId.value) setQueueContext(playlists.value.find((playlist) => playlist.id === playlistId));
}

function importFromInput(event: Event) {
  const input = event.target as HTMLInputElement;
  const files = Array.from(input.files ?? []);
  const paths = extractNativePaths(files.map((file) => (file as File & { path?: string }).path).filter((path): path is string => Boolean(path)));
  if (isTauriRuntime()) {
    if (paths.length) void importNativePaths(paths);
    else showToast(t('import.noPaths'));
  } else addFilesToPlaylist(files);
  input.value = '';
}

function handleDrop(event: DragEvent, playlistId = selectedPlaylistId.value) {
  dropTarget.value = null;
  const paths = extractNativePaths(Array.from(event.dataTransfer?.files ?? []).map((file) => (file as File & { path?: string }).path).filter((path): path is string => Boolean(path)));
  if (isTauriRuntime() && paths.length) void importNativePaths(paths, playlistId);
  else addFilesToPlaylist(Array.from(event.dataTransfer?.files ?? []), playlistId);
}

function handleMetadata() {
  if (!audio.value || !currentTrack.value) return;
  duration.value = audio.value.duration;
  currentTrack.value.durationSeconds = audio.value.duration;
}

function handleTimeUpdate() { if (audio.value) currentTime.value = audio.value.currentTime; }
function scheduleNativeSeekFlush() {
  if (nativeSeekTimer) window.clearTimeout(nativeSeekTimer);
  nativeSeekTimer = window.setTimeout(() => {
    nativeSeekTimer = undefined;
    void flushNativeSeek();
  }, 180);
}
async function flushNativeSeek() {
  const intent = nativeSeekPending.value;
  if (!intent) return;
  if (!usingNativeAudio.value || currentTrack.value?.id !== intent.trackId || queueGeneration.value !== intent.queueGeneration) {
    const reason = !usingNativeAudio.value ? 'not_native' : currentTrack.value?.id !== intent.trackId ? 'track_changed' : 'queue_changed';
    logUi(`seek dropped: reason=${reason}, target=${intent.seconds.toFixed(1)}s`);
    return;
  }
  const request: NativeSeekRequest = { ...intent, revision: nativePlayerRevision.value };
  signalPlayerBusy();
  try {
    const snapshot = await googleSyncService.seekAudio(request);
    applyNativePlayerSnapshot(snapshot);
    pushMediaSession();
    if (nativeSeekPending.value?.sequence === intent.sequence && nativeSeekPending.value && Math.abs(snapshot.position - intent.seconds) > 0.35) scheduleNativeSeekFlush();
  } catch (error) {
    logUi(`seek failed: reason=${error instanceof Error ? error.message : String(error)}, target=${intent.seconds.toFixed(1)}s`);
    if (nativeSeekPending.value?.sequence !== intent.sequence) return;
    try {
      const snapshot = await googleSyncService.getPlayerSnapshot();
      applyNativePlayerSnapshot(snapshot);
      if (nativeSeekPending.value?.sequence === intent.sequence) scheduleNativeSeekFlush();
    } catch {
      nativeSeekPending.value = null;
      nativeSeekHoldUntil = 0;
      showToast(error instanceof Error ? error.message : t('error.seek'));
    }
  }
}
function seek(event: Event) {
  if (!duration.value) return;
  seekTo((Number((event.target as HTMLInputElement).value) / 100) * duration.value);
}
/** From the progress bar, or from a line of the lyrics. */
function seekTo(target: number) {
  if (!duration.value) return;
  const seconds = Math.min(duration.value, Math.max(0, target));
  if (usingNativeAudio.value) {
    currentTime.value = seconds;
    visualizerRequestGeneration += 1;
    visualizerLevels.value = [];
    nativeSeekHoldUntil = Date.now() + 1200;
    nativeSeekPending.value = {
      trackId: currentTrack.value?.id ?? '',
      queueGeneration: queueGeneration.value,
      seconds,
      baseRevision: nativePlayerRevision.value,
      sequence: ++nativeSeekSequence,
    };
    scheduleNativeSeekFlush();
    return;
  }
  if (!audio.value) return;
  audio.value.currentTime = seconds;
  currentTime.value = audio.value.currentTime;
}
/** The page's own <audio> (used without the native player) follows the same policy. */
function applyElementVolume() {
  if (!audio.value) return;
  audio.value.volume = fixedVolume.value ? 1 : volume.value;
  audio.value.muted = !fixedVolume.value && isMuted.value;
}
watch(fixedVolume, (fixed) => {
  applyElementVolume();
  if (isTauriRuntime()) void invoke('set_volume_policy', { fixed }).catch((error) => logUi(`volume policy failed: ${String(error)}`, 'warn'));
}, { immediate: true });
function currentVolumeIntent(): VolumeIntent {
  return { volume: volume.value, muted: isMuted.value, sequence: ++nativeVolumeSequence };
}
async function sendSavedVolume() {
  if (!isTauriRuntime()) return;
  try {
    await googleSyncService.setAudioVolume(currentVolumeIntent());
  } catch {
    // The player's own state is read next; a failure here must not block that.
  }
}
async function syncNativeVolume() {
  const intent = nativeVolumePending.value;
  if (!intent || !usingNativeAudio.value) return;
  try {
    const snapshot = await googleSyncService.setAudioVolume(intent);
    if (nativeVolumePending.value?.sequence === intent.sequence) applyNativePlayerSnapshot(snapshot);
  } catch (error) {
    if (nativeVolumePending.value?.sequence === intent.sequence) nativeVolumePending.value = null;
    throw error;
  }
}
function scheduleNativeVolumeSync() {
  if (nativeVolumeTimer !== undefined) window.clearTimeout(nativeVolumeTimer);
  nativeVolumeTimer = window.setTimeout(() => {
    nativeVolumeTimer = undefined;
    void syncNativeVolume().catch((error) => showToast(error instanceof Error ? error.message : t('error.volume')));
  }, 16);
}
function updateVolume() {
  isMuted.value = volume.value === 0;
  nativeVolumePending.value = currentVolumeIntent();
  if (usingNativeAudio.value) {
    scheduleNativeVolumeSync();
  }
  applyElementVolume();
}

async function refreshNativeAudioPosition() {
  if (!usingNativeAudio.value || queueActivationPending.value) return;
  const endedContext = { trackId: currentTrack.value?.id, queueGeneration: queueGeneration.value, queueIndex: queueIndex.value };
  if (nativeSeekPending.value) return;
  if (Date.now() < nativeSeekHoldUntil) return;
  try {
    currentTime.value = await googleSyncService.getAudioPosition();
    const nativeDuration = await googleSyncService.getAudioDuration();
    if (endedContext.trackId !== currentTrack.value?.id
      || endedContext.queueGeneration !== queueGeneration.value
      || endedContext.queueIndex !== queueIndex.value) return;
    if (nativeDuration > 0) duration.value = nativeDuration;
    // The end of a native track is handled by the backend queue controller (D-021), which keeps
    // working with the page frozen; the page follows through the player-state event.
    if (duration.value > 0 && currentTime.value >= duration.value - 0.05) nativeTrackEnded.value = true;
    else if (currentTime.value < duration.value - 1) nativeTrackEnded.value = false;
  } catch {
    // Native position is best-effort while the stream is being replaced.
  }
}
async function refreshVisualizerLevels() {
  if (!usingNativeAudio.value || visualizerRequestPending) return;
  visualizerRequestPending = true;
  const requestGeneration = visualizerRequestGeneration;
  try {
     const levels = await googleSyncService.getAudioLevels();
     if (!usingNativeAudio.value || requestGeneration !== visualizerRequestGeneration) return;
     // The levels come from the output, already at the volume the user set: a quieter track draws smaller bars.
     visualizerLevels.value = levels.map((level) => Math.min(1, level));
  } catch {
    // Visualizer data is best-effort and must not interrupt playback.
  } finally {
    visualizerRequestPending = false;
  }
}
function toggleMute() {
  isMuted.value = !isMuted.value;
  nativeVolumePending.value = currentVolumeIntent();
  if (usingNativeAudio.value) {
    scheduleNativeVolumeSync();
  }
  applyElementVolume();
}
function handleEnded() { moveAfterTrackEnded(); }
function handleAudioError() { isPlaying.value = false; showToast(t('error.playOnline')); }
function formatTime(value: number) { return !Number.isFinite(value) || value <= 0 ? '--:--' : `${Math.floor(value / 60)}:${String(Math.floor(value % 60)).padStart(2, '0')}`; }
function handlePlayerBackgroundClick(event: MouseEvent) {
  const target = event.target as HTMLElement;
  // On TV the player is its own screen already: the desktop visualizer drawer does not open from it.
  if (tvLayout.value) return;
  if (!target.closest('.player-bar') || target.closest('button, input')) return;
  if (phoneGestures.value) {
    if (!playerExpanded.value) { void expandPlayer(); return; }
    // Two quick taps away from the buttons enter or leave the visualizer-only mode; one tap there brings its note back.
    if (target.closest('.queue-widget')) return;
    if (isDoubleTap(event.clientX, event.clientY, event.timeStamp)) setVisualizerOnly(!visualizerOnly.value);
    else if (visualizerOnly.value) showVisualizerNote();
    return;
  }
  visualizerOpen.value = !visualizerOpen.value;
}
async function openNativePicker(directory: boolean, destination?: { libraryId: string | null; subfoldersAsLibraries?: boolean }) {
  if (!isTauriRuntime()) {
    (directory ? folderInput : fileInput).value?.click();
    return;
  }
  try {
    const paths = selectedDialogPaths(await localLibraryService.pickPaths(directory));
    if (!paths.length) return;
    if (destination) {
      await runLocalImport(paths, {
        ...(destination.libraryId ? { libraryId: destination.libraryId } : {}),
        folderLibraries: directory,
        subfoldersAsLibraries: directory && Boolean(destination.subfoldersAsLibraries),
      });
    } else if (directory) {
      await runLocalImport(paths, { folderLibraries: true });
    } else {
      await importNativePaths(paths);
    }
  } catch (error) {
    showToast(error instanceof Error ? error.message : t('error.openPicker'));
  }
}
async function refreshOrphans() {
  if (!isTauriRuntime()) return;
  try {
    orphanReport.value = await localLibraryService.previewOrphans();
  } catch {
    orphanReport.value = null;
  }
}

async function mutateLibraries(action: () => Promise<{ catalog: LocalLibraryCatalog }>, failure: string, success?: string) {
  libraryBusy.value = true;
  try {
    const result = await action();
    applyLocalCatalog(result.catalog);
    if (success) showToast(success, 'success');
    void refreshOrphans();
    return true;
  } catch (error) {
    showToast(typeof error === 'string' ? error : error instanceof Error ? error.message : failure);
    return false;
  } finally {
    libraryBusy.value = false;
  }
}

async function createLibrary(name: string) {
  await mutateLibraries(() => localLibraryService.createLibrary(name), t('error.createLibrary'), t('library.created', { name }));
}

async function renameLibrary(id: string, name: string) {
  await mutateLibraries(() => localLibraryService.renameLibrary(id, name), t('error.renameLibrary'));
}

async function deleteLibrary(id: string) {
  const name = localCatalog.value.playlists.find((library) => library.id === id)?.name ?? t('library.fallbackName');
  const wasActive = selectedPlaylistId.value === id;
  const done = await mutateLibraries(() => localLibraryService.deleteLibrary(id), t('error.deleteLibrary'), t('library.deleted', { name }));
  if (done && wasActive) { selectedPlaylistId.value = 'local'; screen.value = 'libraries'; }
}

async function purgeOrphans() {
  await mutateLibraries(async () => {
    const result = await localLibraryService.purgeOrphans();
    showToast(`${result.removedCount} arquivo(s) apagado(s).`, 'success');
    return result;
  }, t('error.cleanFiles'));
}

/**
 * Plays a playlist from its card without leaving the sources screen. It reuses the normal path:
 * the playlist becomes the visible one, an online playlist is loaded in full first (the queue
 * needs every page), and unavailable tracks are skipped by `play` and by the queue builders.
 */
async function playPlaylistDirect(id: string, shuffle = false) {
  if (directPlayPlaylistId.value) return;
  const playlist = playlists.value.find((item) => item.id === id);
  if (!playlist) return;
  directPlayPlaylistId.value = id;
  const generation = ++playlistOpenGeneration;
  selectedPlaylistId.value = id;
  query.value = '';
  try {
    if (playlist.source === 'online' && playlist.id.startsWith('VLPL') && !fullyLoadedPlaylists.value.has(id)) {
      await loadAllPlaylistTracks(id, undefined, generation);
      if (generation !== playlistOpenGeneration || selectedPlaylistId.value !== id) return;
    }
    const loaded = playlists.value.find((item) => item.id === id);
    const playable = loaded ? playableTracks(loaded.tracks) : [];
    if (!playable.length) {
      showToast(loaded?.tracks.length ? t('playlist.noneAvailable') : t('playlist.nothingYet'), 'warning');
      return;
    }
    if (shuffle && playable.length > 1) shuffleActivePlaylist();
    else await play(playable[0]);
  } catch (error) {
    showToast(error instanceof Error ? error.message : t('error.playPlaylist'));
  } finally {
    directPlayPlaylistId.value = null;
  }
}

/** The real player behind the scripted test: every call goes through the same functions the buttons use. */

/** Runs the scripted player test on the playlist that is open, then leaves the player paused with repeat off. */

function hubImportFiles(libraryId: string | null) {
  void openNativePicker(false, { libraryId });
}

function hubImportFolder(libraryId: string | null, subfoldersAsLibraries: boolean) {
  void openNativePicker(true, { libraryId, subfoldersAsLibraries });
}

function handlePickerSelection(directory: boolean) { void openNativePicker(directory); }
function sourceLabel(source: LibrarySource | PlaylistMode) { return source === 'local' ? t('source.local') : source === 'youtube' ? 'YouTube Music' : source === 'online' ? 'Online' : t('source.mixed'); }
function handleVisualizerSelection(event: Event) {
  const detail = (event as CustomEvent<string>).detail;
  if (detail === 'spectrogram-toggle') {
    if (spectrogramOpen.value) {
      selectedVisualizer.value = normalVisualizer.value;
      spectrogramOpen.value = false;
    } else {
      if (selectedVisualizer.value !== 'spectrogram') normalVisualizer.value = selectedVisualizer.value;
      selectedVisualizer.value = 'spectrogram';
      spectrogramOpen.value = true;
    }
    return;
  }
  if (detail) setVisualizer(detail as VisualizerKind);
}

const TV_ARROWS: Record<string, FocusDirection> = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right' };
const TV_FOCUSABLE = 'button:not([disabled]), a[href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex="0"]';
/** TV only: arrow keys move the focus to the nearest element in that direction, by its position on screen. */
type TvZone = 'menu' | 'content' | 'player' | 'overlay';
/**
 * TV focus zones, left to right: the side menu, the content, the player screen. Arrows move inside the current
 * zone; at its edge they cross to the next zone and land on what was focused there last. Dialogs (settings,
 * the library manager, the cover viewer) are a zone of their own that arrows never leave.
 */
function tvZoneOf(element: Element): TvZone {
  if (element.closest('.settings-overlay, .lib-overlay, .artwork-viewer-backdrop, .logs-drawer, .context-menu-layer')) return 'overlay';
  if (element.closest('.tv-player-screen')) return 'player';
  if (element.closest('.sidebar')) return 'menu';
  return 'content';
}
const tvLastFocus: Partial<Record<TvZone, HTMLElement>> = {};
function rememberTvFocus(event: FocusEvent) {
  if (tvLayout.value && event.target instanceof HTMLElement) {
    // Only real targets are remembered: a dialog that focuses itself (the logs drawer) would trap the next arrow.
    if (event.target.matches(TV_FOCUSABLE)) tvLastFocus[tvZoneOf(event.target)] = event.target;
    scheduleTvEdgeHint(event.target);
    resetTvRailScroll(event.target);
  }
}
/** Leaving the menu collapses it to the rail: the scroll from the open menu would leave the rail scrolled and cut. */
function resetTvRailScroll(focused: HTMLElement) {
  if (tvZoneOf(focused) === 'menu') return;
  const menu = document.querySelector<HTMLElement>('.sidebar');
  if (menu && menu.scrollTop !== 0) menu.scrollTop = 0;
}
function tvVisible(element: HTMLElement) {
  return element.getClientRects().length > 0 && !element.closest('[inert]');
}
/** The cheap checks come first: tvVisible reads the layout. */
/** The update notice opens over anything, other dialogs included: the arrows stay inside it. */
function behindUpdateNotice(element: Element) {
  const notice = document.querySelector('.update-overlay');
  return Boolean(notice && !notice.contains(element));
}
function isTvTarget(element: HTMLElement, zone: TvZone, exclude?: HTMLElement) {
  return !behindUpdateNotice(element) && tvZoneOf(element) === zone && !exclude?.contains(element) && !element.matches('.tv-player-tab') && !element.parentElement?.closest(TV_FOCUSABLE) && tvVisible(element);
}
function tvTargets(zone: TvZone, exclude?: HTMLElement): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>(TV_FOCUSABLE)).filter((element) => isTvTarget(element, zone, exclude));
}
function focusTv(element: HTMLElement) {
  tvLastFocus[tvZoneOf(element)] = element;
  element.focus();
  element.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  // The first item of the menu takes it back to the very top (the sticky brand would cover part of it otherwise).
  const menu = element.closest<HTMLElement>('.sidebar');
  if (menu && Array.from(menu.querySelectorAll<HTMLElement>(TV_FOCUSABLE)).find((target) => isTvTarget(target, 'menu')) === element) menu.scrollTo({ top: 0 });
  scheduleTvEdgeHint(element);
  resetTvRailScroll(element);
}
let tvHintTimer: number | undefined;
/**
 * The hint measures every target, so it waits for the focus to rest: the move is painted first, a held arrow
 * computes it once, and the two callers of one move (the focus event and focusTv) share the work.
 */
function scheduleTvEdgeHint(active: HTMLElement) {
  window.clearTimeout(tvHintTimer);
  tvHintTimer = window.setTimeout(() => { if (active.isConnected) updateTvEdgeHint(active); }, 150);
}
/** Lights the right edge when nothing in the content lies to the right of the focus (Right would open the player). */
function updateTvEdgeHint(active: HTMLElement) {
  if (!tvLayout.value || tvPlayerOpen.value || tvZoneOf(active) !== 'content') { tvEdgeHint.value = false; return; }
  const group = (active.closest('[data-tv-row]') as HTMLElement | null) ?? active;
  if (group.matches('[data-tv-row]')) {
    const members = [group, ...Array.from(group.querySelectorAll<HTMLElement>(TV_FOCUSABLE))].filter(tvVisible);
    tvEdgeHint.value = members.indexOf(active) === members.length - 1;
    return;
  }
  const targets = tvTargets('content', group);
  tvEdgeHint.value = nextFocusIndex(group.getBoundingClientRect(), targets.map((element) => element.getBoundingClientRect()), 'right') < 0;
}
/** Enters a zone: what was focused there last, else the element nearest to where focus comes from. */
function focusTvZone(zone: TvZone, from?: DOMRect, direction?: FocusDirection) {
  const last = tvLastFocus[zone];
  if (last?.isConnected && !behindUpdateNotice(last) && tvVisible(last) && last.matches(TV_FOCUSABLE)) return focusTv(last);
  if (zone === 'menu') {
    const current = document.querySelector<HTMLElement>('.sidebar .nav-item.active, .sidebar .playlist-item.active');
    if (current && tvVisible(current)) return focusTv(current);
  }
  const targets = tvTargets(zone);
  if (!targets.length) return;
  const index = from && direction ? nextFocusIndex(from, targets.map((element) => element.getBoundingClientRect()), direction) : -1;
  focusTv(targets[index >= 0 ? index : 0]);
}

function handleTvArrows(event: KeyboardEvent) {
  // Backspace stands in for the remote's Back on a keyboard (Escape is left to the open overlays, which close on it).
  if ((event.key === 'Backspace' || event.key === 'GoBack') && tvLayout.value) {
    const field = document.activeElement;
    const typing = field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement;
    if (!typing && (window as unknown as { __vibedeckBack?: () => boolean }).__vibedeckBack?.()) event.preventDefault();
    return;
  }
  const direction = TV_ARROWS[event.key];
  if (!direction || !tvLayout.value) return;
  if ((document.activeElement as HTMLElement | null)?.closest('.context-menu')) return;
  const active = document.activeElement as HTMLElement | null;
  if (!active || active === document.body) {
    event.preventDefault();
    // Left always leaves the player, also when it has nothing left to focus (the track went away while it was open).
    if (tvPlayerOpen.value && direction === 'left' && !tvTargets('player').length) closeTvPlayer();
    else focusTvZone(tvPlayerOpen.value ? 'player' : 'content');
    return;
  }
  // Sliders keep Left and Right for their value. Text fields keep them for the caret until it reaches an end;
  // Up and Down always move on, so a field never traps the focus.
  if (active instanceof HTMLInputElement && (direction === 'left' || direction === 'right')) {
    if (active.type === 'range') return;
    const textual = ['text', 'search', ''].includes(active.type);
    if (textual) {
      const caret = active.selectionStart ?? 0;
      const atStart = caret === 0 && (active.selectionEnd ?? 0) === 0;
      const atEnd = caret === active.value.length;
      if ((direction === 'left' && !atStart) || (direction === 'right' && !atEnd)) return;
    }
  }
  // A dialog that focuses itself (the logs drawer) is not a target: the first arrow lands inside it.
  if (!active.matches(TV_FOCUSABLE)) {
    event.preventDefault();
    focusTvZone(tvZoneOf(active));
    return;
  }
  // A text to be read (the logs stream, an update's notes) scrolls with Up and Down until it reaches an end, then
  // the focus moves on. Less than a screenful at a time, so no line is jumped over.
  if (active.matches('[role="log"], [data-tv-scroll]') && (direction === 'up' || direction === 'down')) {
    const canScroll = direction === 'up' ? active.scrollTop > 0 : active.scrollTop + active.clientHeight < active.scrollHeight - 1;
    if (canScroll) {
      event.preventDefault();
      const step = Math.min(160, Math.round(active.clientHeight * 0.6)) || 160;
      active.scrollBy({ top: direction === 'up' ? -step : step });
      return;
    }
    // Past its end, a dialog may say where the focus goes: the nearest button could be the one that acts.
    const after = direction === 'down' ? active.closest('[role="dialog"]')?.querySelector<HTMLElement>('[data-tv-after-scroll]:not([disabled])') : null;
    if (after) {
      event.preventDefault();
      focusTv(after);
      return;
    }
  }
  const zone = tvZoneOf(active);
  // Remembered here too: focus events do not fire while the window is in the background (a debugger driving it).
  tvLastFocus[zone] = active;
  // A focus group is a row (data-tv-row) with the controls inside it: Left and Right walk the group in order,
  // and Up and Down leave it from the row's position. Controls inside a group are not targets of their own.
  const group = (active.closest('[data-tv-row]') as HTMLElement | null) ?? active;
  const horizontal = direction === 'left' || direction === 'right';
  if (horizontal && group.matches('[data-tv-row]')) {
    const members = [group, ...Array.from(group.querySelectorAll<HTMLElement>(TV_FOCUSABLE))].filter(tvVisible);
    const at = members.indexOf(active);
    const next = members[at + (direction === 'right' ? 1 : -1)];
    if (at >= 0 && next) {
      event.preventDefault();
      focusTv(next);
      return;
    }
  }
  const origin = group.getBoundingClientRect();
  const candidates = tvTargets(zone, group);
  const index = nextFocusIndex(origin, candidates.map((element) => element.getBoundingClientRect()), direction);
  if (index >= 0) {
    event.preventDefault();
    let target = candidates[index];
    // Entering the queue lands on the track that is playing, not on whichever row is nearest.
    if (target.closest('.queue-widget') && !active.closest('.queue-widget')) {
      const playing = document.querySelector<HTMLElement>('.tv-player-screen .queue-row.current-track-match');
      if (playing && tvVisible(playing)) target = playing;
    }
    focusTv(target);
    return;
  }
  // At the edge of a zone: cross to the next one (menu <-> content <-> player).
  if (zone === 'content' && direction === 'right') { event.preventDefault(); openTvPlayer(); }
  else if (zone === 'content' && direction === 'left') { event.preventDefault(); focusTvZone('menu', origin, direction); }
  else if (zone === 'menu' && direction === 'right') { event.preventDefault(); focusTvZone('content', origin, direction); }
  else if (zone === 'player' && direction === 'left') { event.preventDefault(); closeTvPlayer(); }
}

/**
 * Android's Back (the remote's on TV, the gesture or button on a phone) closes the topmost overlay, then returns to the home screen. MainActivity asks
 * this first and only leaves the app when it answers false (that is, already on the home screen with nothing open).
 */
/** Things with a context menu: a long press of OK on them opens it (TV). */
const TV_CONTEXT_TARGETS = '.playlist-item, .track-row:not(.queue-row), .home-card';
const TV_HOLD_MS = 500;
let tvHold: { element: HTMLElement; timer: number; opened: boolean } | null = null;
function handleTvHoldDown(event: KeyboardEvent) {
  if (!tvLayout.value || event.key !== 'Enter') return;
  const element = document.activeElement as HTMLElement | null;
  if (!element?.matches(TV_CONTEXT_TARGETS)) return;
  // OK is acted on when it is let go: held, it opens the menu instead.
  event.preventDefault();
  event.stopImmediatePropagation();
  if (event.repeat || tvHold) return;
  const hold = { element, opened: false, timer: 0 };
  hold.timer = window.setTimeout(() => {
    hold.opened = true;
    element.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
  }, TV_HOLD_MS);
  tvHold = hold;
}
function handleTvHoldUp(event: KeyboardEvent) {
  if (event.key !== 'Enter' || !tvHold) return;
  const hold = tvHold;
  tvHold = null;
  window.clearTimeout(hold.timer);
  event.preventDefault();
  if (!hold.opened && hold.element.isConnected) hold.element.click();
}

/**
 * Phone layout gestures (see services/gestures). They need the narrow window, where the menu is a drawer: there are
 * three places side by side (menu, section, playlist), and the player expands upwards.
 */
const phoneGestures = computed(() => narrow.value && narrowViewport.value && !tvLayout.value);
const playerExpanded = ref(false);
/** The expanded player with only the visualizer, the cover and the title (the phone's take on the TV's idle mode). */
const visualizerOnly = ref(false);
/** How long the note on how to leave stays bright before it fades to a quiet mark. */
const VISUALIZER_NOTE_MS = 3500;
const visualizerNoteBright = ref(false);
let visualizerNoteTimer: number | undefined;
const isDoubleTap = createDoubleTap();
function showVisualizerNote() {
  window.clearTimeout(visualizerNoteTimer);
  visualizerNoteBright.value = true;
  visualizerNoteTimer = window.setTimeout(() => { visualizerNoteBright.value = false; }, VISUALIZER_NOTE_MS);
}
function setVisualizerOnly(on: boolean) {
  visualizerOnly.value = on;
  if (on) { queuePanelOpen.value = false; showVisualizerNote(); } else window.clearTimeout(visualizerNoteTimer);
}
// It never outlives the expanded player.
watch(playerExpanded, (expanded) => { if (!expanded) setVisualizerOnly(false); });
if (typeof document !== 'undefined') watchEffect(() => document.documentElement.classList.toggle('player-visualizer-only', visualizerOnly.value));
watch(playerExpanded, (expanded) => { largeCoverOnPhone.value = expanded; });
/** The track the previous and next buttons would go to: what the covers beside the current one show. */
function neighborTrack(direction: 1 | -1): LibraryItem | null {
  if (!playerExpanded.value || !currentTrack.value) return null;
  const index = queueIndex.value >= 0 ? queueIndex.value : queue.value.findIndex((item) => item.id === currentTrack.value?.id);
  if (index < 0) return null;
  const intent = createQueueMoveIntent(index, queue.value.length, direction, repeatMode.value, 0, (candidate) => !isBlocked(queue.value[candidate]));
  return intent && intent.toIndex !== index ? queue.value[intent.toIndex] ?? null : null;
}
const previousTrack = computed(() => neighborTrack(-1));
const followingTrack = computed(() => neighborTrack(1));
// Their sharp covers load while the current track plays, so the next one arrives ready.
const previousCover = useSharpCover(() => previousTrack.value?.coverUrl);
const followingCover = useSharpCover(() => followingTrack.value?.coverUrl);
const coverSides = computed(() => (playerExpanded.value
  ? ([
    { slot: -1 as const, name: 'previous', track: previousTrack.value, cover: previousCover.value, label: t('player.previous') },
    { slot: 1 as const, name: 'next', track: followingTrack.value, cover: followingCover.value, label: t('player.next') },
  ].filter((side) => side.track))
  : []));
/** The covers on screen and the distance between them. */
function coverElements(): { covers: Cover[]; step: number } {
  const stage = document.querySelector<HTMLElement>('.cover-stage');
  const current = stage?.querySelector<HTMLElement>('.mini-cover');
  if (!stage || !current) return { covers: [], step: 0 };
  const covers: Cover[] = [{ element: current, slot: 0 }];
  for (const [selector, slot] of [['.cover-side.previous', -1], ['.cover-side.next', 1]] as const) {
    const element = stage.querySelector<HTMLElement>(selector);
    if (element) covers.push({ element, slot });
  }
  return { covers, step: coverStep(current.offsetWidth) };
}
/** How long the carousel waits, already moved, for the player to say the track changed. */
const COVER_WAIT_MS = 1500;
function trackChanged(from: string | undefined) {
  return new Promise<void>((resolve) => {
    if (currentTrack.value?.id !== from) { resolve(); return; }
    const done = () => { window.clearTimeout(timer); stop(); resolve(); };
    const timer = window.setTimeout(done, COVER_WAIT_MS);
    const stop = watch(() => currentTrack.value?.id, done);
  });
}
/** Slides the carousel one cover over, from wherever the finger left it, and changes the track. */
async function stepCover(direction: 1 | -1) {
  if (sliding) return;
  sliding = true;
  const { covers, step } = coverElements();
  try {
    await moveCovers(covers, -direction * step, step, true);
    const from = currentTrack.value?.id;
    moveInQueue(direction);
    // Held there until the new track is in the middle, or the old cover would flash back.
    await trackChanged(from);
    await nextTick();
  } finally {
    releaseCovers(covers);
    // The far side now shows a cover that was not on screen.
    const after = coverElements().covers;
    if (after.length) fadeInCover(after, direction);
    sliding = false;
  }
}
/** A change that did not come from the carousel (the buttons, the end of a track, the notification): the covers
 *  start where they were and slide into the new places. */
async function slideToNewTrack(direction: 1 | -1) {
  sliding = true;
  await nextTick();
  const { covers, step } = coverElements();
  try {
    // One step back is exactly what was on screen before the change.
    await moveCovers(covers, direction * step, step);
    fadeInCover(covers.filter((cover) => cover.slot === direction), direction);
    await moveCovers(covers, 0, step, true);
  } finally {
    releaseCovers(covers);
    sliding = false;
  }
}
watch(() => currentTrack.value?.id, (id, from) => {
  if (!playerExpanded.value || visualizerOnly.value || sliding || !id || !from) return;
  // Only a step to a neighbor slides: a track picked far away in the queue just appears.
  if (previousTrack.value?.id === from) void slideToNewTrack(1);
  else if (followingTrack.value?.id === from) void slideToNewTrack(-1);
});
/** The finger let go of the covers. */
async function settleCovers(drag: NonNullable<Swipe['covers']>, dx: number, commit: boolean) {
  const direction = dx < 0 ? 1 : -1;
  if (commit && (direction === 1 ? followingTrack.value : previousTrack.value)) { await stepCover(direction); return; }
  sliding = true;
  try {
    await moveCovers(drag.covers, 0, drag.step, true);
  } finally {
    releaseCovers(drag.covers);
    sliding = false;
  }
}
/** What moves when the player is dragged up or down. */
const playerSheet = () => Array.from(document.querySelectorAll<HTMLElement>('.tv-player-screen .player-bar'));
/** While it moves, the page behind it must be seen (see mobile-player.css). */
const playerMoving = (moving: boolean) => document.documentElement.classList.toggle('player-moving', moving);
function showExpandedPlayer(): boolean {
  if (!currentTrack.value) { showToast(t('player.openPlaylist'), 'info'); return false; }
  queuePanelOpen.value = false;
  visualizerOpen.value = false;
  navOpen.value = false;
  playerExpanded.value = true;
  return true;
}
/** Expands with the slide up (a tap, no finger to follow). */
async function expandPlayer() {
  playerMoving(true);
  if (!showExpandedPlayer()) { playerMoving(false); return; }
  await nextTick();
  follow(playerSheet(), '100vh', 'Y');
  await slideTo(playerSheet(), '0px', 'Y');
  release(playerSheet());
  playerMoving(false);
}
/** Puts the player away, sliding down (the grabber, Back, or the end of a drag). */
async function collapsePlayer() {
  queuePanelOpen.value = false;
  if (!playerExpanded.value) return;
  playerMoving(true);
  await slideTo(playerSheet(), '100vh', 'Y');
  playerExpanded.value = false;
  await nextTick();
  release(playerSheet());
  playerMoving(false);
}
/** True when a vertical movement starting here pulls the player. */
function dragsPlayer(target: Element, dy: number) {
  if (!target.closest('.player-bar') || target.closest('input, .queue-widget') || overlayOpen()) return false;
  return playerExpanded.value ? dy > 0 : dy < 0 && Boolean(currentTrack.value);
}
let openingPlayer: Promise<void> = Promise.resolve();
/** The expanded player starts below the screen, and the finger pulls it up. */
function startOpeningPlayer() {
  playerMoving(true);
  openingPlayer = showExpandedPlayer()
    ? nextTick().then(() => follow(playerSheet(), `${window.innerHeight}px`, 'Y'))
    : Promise.resolve();
  return openingPlayer;
}
/** The finger let go: the player finishes the movement, or goes back to where it was. */
async function settlePlayer(kind: 'open' | 'close', commit: boolean) {
  sliding = true;
  try {
    await openingPlayer;
    playerMoving(true);
    const shown = kind === 'open' ? commit : !commit;
    if (kind === 'close' && commit) { await collapsePlayer(); return; }
    await slideTo(playerSheet(), shown ? '0px' : '100vh', 'Y');
    if (!shown) {
      playerExpanded.value = false;
      await nextTick();
    }
    release(playerSheet());
  } finally {
    playerMoving(false);
    sliding = false;
  }
}
watch(phoneGestures, (enabled) => { if (!enabled) playerExpanded.value = false; });
/**
 * Lyrics: a drawer on the desktop, a screen over the expanded player on the phone (with a two-line strip in the
 * visualizer-only mode) and a side panel of the TV player screen, which remembers whether it was on.
 */
const TV_LYRICS_KEY = 'vibedeck.lyrics.tv';
const lyricsOpen = ref(false);
const tvLyricsOn = ref(globalThis.localStorage?.getItem?.(TV_LYRICS_KEY) === 'on');
function toggleTvLyrics() {
  tvLyricsOn.value = !tvLyricsOn.value;
  try { localStorage.setItem(TV_LYRICS_KEY, tvLyricsOn.value ? 'on' : 'off'); } catch { /* Only the preference is lost. */ }
}
const lyricsDrawer = computed(() => lyricsOpen.value && !tvLayout.value && !phoneGestures.value);
const lyricsSheet = computed(() => lyricsOpen.value && phoneGestures.value && playerExpanded.value);
const lyricsTv = computed(() => tvLyricsOn.value && tvLayout.value && tvPlayerOpen.value);
const lyricsStrip = computed(() => phoneGestures.value && playerExpanded.value && visualizerOnly.value && !lyricsOpen.value && !queuePanelOpen.value);
function openLyrics() {
  queuePanelOpen.value = false;
  lyricsOpen.value = true;
}
function toggleLyrics() {
  if (lyricsOpen.value) lyricsOpen.value = false;
  else openLyrics();
}
// The queue and the lyrics take the same place: opening one puts the other away (the TV keeps its preference).
watch(queuePanelOpen, (open) => { if (open && !tvLayout.value) lyricsOpen.value = false; });
watch(playerExpanded, (expanded) => { if (!expanded && phoneGestures.value) lyricsOpen.value = false; });
watch([phoneGestures, tvLayout], () => { lyricsOpen.value = false; });
// The desktop's visualizer drawer has no place on the phone or the TV: a layout change must not carry it over.
watch([phoneGestures, tvLayout], ([phone, tv]) => { if (phone || tv) visualizerOpen.value = false; });
watch(() => lyricsSubject(currentTrack.value, duration.value), (subject) => lyricsStore.setSubject(subject), { immediate: true });
// Searched for only while something shows them.
watch(() => lyricsDrawer.value || lyricsSheet.value || lyricsTv.value || lyricsStrip.value, (wanted) => lyricsStore.setWanted('player', wanted), { immediate: true });
if (typeof document !== 'undefined') watchEffect(() => {
  document.documentElement.classList.toggle('lyrics-docked', lyricsDrawer.value);
  document.documentElement.classList.toggle('lyrics-sheet-open', lyricsSheet.value);
  document.documentElement.classList.toggle('tv-lyrics', tvLayout.value && tvLyricsOn.value);
});
if (typeof document !== 'undefined') watchEffect(() => document.documentElement.classList.toggle('player-expanded', playerExpanded.value));
if (typeof document !== 'undefined') watchEffect(() => document.documentElement.classList.toggle('phone-gestures', phoneGestures.value));
/** The section to come back to from the playlist. */
const lastSection = ref<'home' | 'libraries' | 'search'>('home');
watch(screen, (value) => { if (value !== 'playlist' && value !== 'artist') lastSection.value = value; });
/** The playlist a swipe leads to: the one last opened, else the one playing. */
const flowPlaylistId = computed(() => [selectedPlaylistId.value, rememberedPlaylistId.value, queuePlaylistId.value].find((id) => id && playlists.value.some((playlist) => playlist.id === id && playlist.tracks.length)) ?? null);
const flowPlace = computed<FlowPlace>(() => (navOpen.value ? 'menu' : queuePanelOpen.value ? 'queue' : screen.value === 'playlist' ? 'playlist' : 'section'));
const flowAvailable = computed<FlowAvailability>(() => ({ menu: true, section: true, playlist: Boolean(flowPlaylistId.value), queue: queuePanelTracks.value.length > 0 }));
const flowLabels = computed<Record<FlowPlace, string>>(() => ({
  menu: t('flow.menu'),
  section: t(lastSection.value === 'libraries' ? 'nav.sources' : lastSection.value === 'search' ? 'flow.search' : 'flow.home'),
  playlist: playlists.value.find((playlist) => playlist.id === flowPlaylistId.value)?.name ?? t('flow.playlist'),
  queue: t('flow.queue'),
}));
function goToFlowPlace(place: FlowPlace) {
  navOpen.value = place === 'menu';
  queuePanelOpen.value = place === 'queue';
  if (place === 'section') { if (screen.value === 'playlist') screen.value = lastSection.value === 'search' && !query.value ? 'home' : lastSection.value; return; }
  if (place === 'playlist' && screen.value !== 'playlist' && flowPlaylistId.value) void openPlaylist(flowPlaylistId.value);
}
/** Something is over the page: sideways swipes are not for the places underneath. */
function overlayOpen() {
  return Boolean(contextMenu.value || settingsOpen.value || updateNotice.value || youtubePlan.notice.value || logsOpen.value || playlistSettingsOpen.value || visualizerOpen.value || spectrogramOpen.value || artworkViewerTrack.value || document.querySelector('.lib-overlay, .sync-panel'));
}
/** What a place shows, to move it with the finger. The side menu moves on its own (see drawerOffset). */
function placeElements(place: FlowPlace): HTMLElement[] {
  if (place === 'queue') return Array.from(document.querySelectorAll<HTMLElement>('.queue-panel'));
  return contentPanes(document.querySelector('.content'));
}
type Swipe = {
  x: number; y: number; at: number; target: Element;
  /** Decided by the first movement: a sideways drag moves the places, an up or down one is scrolling or the player. */
  axis: 'x' | 'y' | null;
  drag: { from: FlowPlace; elements: HTMLElement[]; under: HTMLElement[]; drawer: HTMLElement | null } | null;
  /** A vertical drag of the player: expanding it (open) or putting it away (close). */
  player: 'open' | 'close' | null;
  /** A sideways drag that began on the cover of the expanded player: it changes the track. */
  covers: { covers: Cover[]; step: number } | null;
};
let swipe: Swipe | null = null;
let sliding = false;
function handleSwipeStart(event: TouchEvent) {
  const touch = event.touches[0];
  if (!phoneGestures.value || sliding || event.touches.length !== 1 || !touch || !(event.target instanceof Element)) { cancelSwipe(); return; }
  swipe = { x: touch.clientX, y: touch.clientY, at: event.timeStamp, target: event.target, axis: null, drag: null, player: null, covers: null };
}
/** True when a sideways movement starting here belongs to the places. */
function movesPlaces(target: Element) {
  return !playerExpanded.value && !overlayOpen() && !target.closest('.player-bar') && !ownsSidewaysTouch(target);
}
function handleSwipeMove(event: TouchEvent) {
  const touch = event.touches[0];
  if (!swipe || !touch) return;
  const dx = touch.clientX - swipe.x;
  const dy = touch.clientY - swipe.y;
  if (!swipe.axis) {
    if (Math.max(Math.abs(dx), Math.abs(dy)) < 10) return;
    swipe.axis = Math.abs(dx) > Math.abs(dy) * 1.4 ? 'x' : 'y';
    if (swipe.axis === 'x' && movesPlaces(swipe.target)) {
      const from = flowPlace.value;
      swipe.drag = { from, elements: from === 'menu' ? [] : placeElements(from), under: from === 'queue' ? contentPanes(document.querySelector('.content')) : [], drawer: document.querySelector<HTMLElement>('.sidebar') };
    } else if (swipe.axis === 'x' && playerExpanded.value && !visualizerOnly.value && !overlayOpen() && swipe.target.closest('.cover-stage')) {
      swipe.covers = coverElements();
    } else if (swipe.axis === 'y' && dragsPlayer(swipe.target, dy)) {
      swipe.player = playerExpanded.value ? 'close' : 'open';
      if (swipe.player === 'open') void startOpeningPlayer();
      else playerMoving(true);
    }
  }
  if (swipe.player) {
    if (event.cancelable) event.preventDefault();
    // While it is being expanded the element may not be laid out yet: the next movement places it.
    follow(playerSheet(), `${playerOffset(swipe.player, dy, window.innerHeight)}px`, 'Y');
    return;
  }
  if (swipe.covers) {
    if (event.cancelable) event.preventDefault();
    void moveCovers(swipe.covers.covers, dragOffset(dx, Boolean(dx < 0 ? followingTrack.value : previousTrack.value)), swipe.covers.step);
    return;
  }
  const drag = swipe.drag;
  if (!drag) return;
  // The page must not scroll while a place is being dragged.
  if (event.cancelable) event.preventDefault();
  const to = flowTarget(drag.from, dx < 0 ? 'left' : 'right', flowAvailable.value);
  if (drag.drawer && (drag.from === 'menu' || to === 'menu')) {
    release(drag.elements);
    follow([drag.drawer], `${drawerOffset(dx, drag.drawer.offsetWidth, drag.from === 'menu')}px`);
  } else {
    const offset = dragOffset(dx, Boolean(to));
    follow(drag.elements, `${offset}px`);
    // Leaving the queue: the page it covers comes along from the left, side by side with it. When the swipe leads
    // to another page, this one stays out of sight until that one is there.
    if (drag.from === 'queue') follow(drag.under, to && pageBelowIs(to) ? `calc(-100vw + ${offset}px)` : '-100vw');
  }
}
/** The page under the queue is already the one that place shows. */
function pageBelowIs(place: FlowPlace) {
  return place === 'playlist' ? screen.value === 'playlist' : place === 'section' && screen.value !== 'playlist';
}
/** Finishes a drag: on to the next place, sliding, or back to where it was. */
async function settleDrag(drag: NonNullable<Swipe['drag']>, dx: number, to: FlowPlace | null) {
  sliding = true;
  const sign = dx < 0 ? -1 : 1;
  try {
    if (drag.drawer && (drag.from === 'menu' || to === 'menu')) {
      // The drawer's own transition takes it the rest of the way, from where the finger left it.
      release(drag.elements);
      if (to) goToFlowPlace(to);
      await nextTick();
      release([drag.drawer]);
      return;
    }
    if (!to) {
      await Promise.all([slideTo(drag.elements, '0px'), slideTo(drag.under, '-100vw')]);
      release(drag.elements, drag.from === 'queue');
      release(drag.under);
      return;
    }
    // The queue is a layer over the page, which stays mounted under it: the two move side by side. Putting the
    // page back at rest at any point in between would flash it where it should not be.
    if (to === 'queue') {
      goToFlowPlace(to);
      await nextTick();
      const queue = placeElements(to);
      follow(queue, `calc(100vw + ${dx}px)`);
      await Promise.all([slideTo(drag.elements, '-100vw'), slideTo(queue, '0px')]);
      // Only now, with the queue covering it.
      release(drag.elements);
      release(queue, true);
      return;
    }
    if (drag.from === 'queue' && pageBelowIs(to)) {
      await Promise.all([slideTo(drag.elements, '100vw'), slideTo(drag.under, '0px')]);
      goToFlowPlace(to);
      await nextTick();
      release(drag.under);
      return;
    }
    await slideTo(drag.elements, `${sign * 100}vw`);
    goToFlowPlace(to);
    await nextTick();
    release(drag.elements);
    const incoming = placeElements(to);
    follow(incoming, `${-sign * 100}vw`);
    await slideTo(incoming, '0px');
    release(incoming);
  } finally {
    sliding = false;
  }
}
function cancelSwipe() {
  const drag = swipe?.drag;
  const player = swipe?.player;
  const covers = swipe?.covers;
  swipe = null;
  if (player) void settlePlayer(player, false);
  if (covers) releaseCovers(covers.covers);
  if (!drag) return;
  release(drag.elements, drag.from === 'queue');
  release(drag.under);
  if (drag.drawer) release([drag.drawer]);
}
function handleSwipeEnd(event: TouchEvent) {
  const start = swipe;
  swipe = null;
  const touch = event.changedTouches[0];
  if (!start || !touch) return;
  const dx = touch.clientX - start.x;
  const direction = swipeDirection(dx, touch.clientY - start.y, event.timeStamp - start.at);
  if (start.player) {
    const dy = touch.clientY - start.y;
    const wanted = start.player === 'open' ? 'up' : 'down';
    void settlePlayer(start.player, direction === wanted || playerCommits(start.player, dy, window.innerHeight));
    return;
  }
  if (start.covers) {
    const width = start.covers.step;
    void settleCovers(start.covers, dx, direction === 'left' || direction === 'right' || Math.abs(dx) > width * COMMIT_SHARE);
    return;
  }
  if (start.drag) {
    // A quick flick, or a drag far enough.
    const sideways = direction === 'left' || direction === 'right' || Math.abs(dx) > window.innerWidth * COMMIT_SHARE;
    void settleDrag(start.drag, dx, sideways ? flowTarget(start.drag.from, dx < 0 ? 'left' : 'right', flowAvailable.value) : null);
    return;
  }
  if (!direction) return;
  if (direction === 'up' || direction === 'down') return;
  // On the expanded player, away from the cover: the lyrics are to the right, the queue to the left.
  if (!playerExpanded.value || overlayOpen() || start.target.closest('input')) return;
  const move = playerSwipe(direction, { lyrics: lyricsOpen.value, queue: queuePanelOpen.value, visualizerOnly: visualizerOnly.value, hasQueue: flowAvailable.value.queue });
  if (move === 'open-lyrics') openLyrics();
  else if (move === 'close-lyrics') lyricsOpen.value = false;
  else if (move === 'toggle-queue') queuePanelOpen.value = !queuePanelOpen.value;
}

function registerTvBack() {
  // On phones and TVs alike (and whatever layout is picked later): MainActivity asks the page before leaving the app.
  (window as unknown as { __vibedeckBack?: () => boolean }).__vibedeckBack = () => {
    if (contextMenu.value) { closeContextMenu(); return true; }
    if (dismissUpdateNotice()) return true;
    if (youtubePlan.dismiss()) return true;
    if (libraryManager.value?.closeDialog()) return true;
    if (lyricsOpen.value && !settingsOpen.value && !artworkViewerTrack.value) { lyricsOpen.value = false; return true; }
    // On a phone the queue opens over the visualizer; on TV it is part of the player screen, closed with it below.
    if (!tvLayout.value && queuePanelOpen.value) { queuePanelOpen.value = false; return true; }
    if (visualizerOnly.value && !settingsOpen.value && !artworkViewerTrack.value) { setVisualizerOnly(false); return true; }
    if (playerExpanded.value && !settingsOpen.value && !artworkViewerTrack.value) { void collapsePlayer(); return true; }
    if (settingsOpen.value) { settingsOpen.value = false; return true; }
    if (logsOpen.value) { logsOpen.value = false; return true; }
    if (playlistSettingsOpen.value) { playlistSettingsOpen.value = false; return true; }
    if (spectrogramOpen.value) { spectrogramOpen.value = false; return true; }
    if (visualizerOpen.value) { visualizerOpen.value = false; return true; }
    if (tvPlayerIdle.value) { tvPlayerIdle.value = false; scheduleTvIdle(); return true; }
    if (artworkViewerTrack.value) { artworkViewerTrack.value = null; return true; }
    if (tvPlayerOpen.value) { closeTvPlayer(); return true; }
    if (queuePanelOpen.value) { queuePanelOpen.value = false; return true; }
    if (navOpen.value) { navOpen.value = false; return true; }
    if (screen.value === 'playlist' && (backToArtist() || backToSearch())) return true;
    if (screen.value === 'artist') { artistBack(); return true; }
    if (screen.value === 'search') { query.value = ''; if (screen.value === 'search') screen.value = 'home'; return true; }
    if (screen.value !== 'home') { screen.value = 'home'; return true; }
    return false;
  };
}

onMounted(async () => {
  registerTvBack();
  // The visualizer-only mode listens first: a waking key must not also move the focus or press a button.
  for (const type of TV_WAKE_EVENTS) window.addEventListener(type, wakeTvPlayer, { capture: true, passive: type !== 'keydown' && type !== 'pointerdown' });
  window.addEventListener('click', swallowWakingClick, true);
  // Capture phase: the remote's arrows must arrive even when a control stops its own keydown (the cover button does).
  window.addEventListener('keydown', handleTvArrows, true);
  window.addEventListener('keydown', handleTvHoldDown, true);
  window.addEventListener('keyup', handleTvHoldUp, true);
  window.addEventListener('touchstart', handleSwipeStart, { passive: true });
  window.addEventListener('touchend', handleSwipeEnd, { passive: true });
  // Not passive: while a place is dragged, the page must not scroll.
  window.addEventListener('touchmove', handleSwipeMove, { passive: false });
  window.addEventListener('touchcancel', cancelSwipe, { passive: true });
  document.addEventListener('focusin', rememberTvFocus);
  if (isTauriRuntime()) void googleSyncService.isNativeRangeAvailable().then((available) => {
    googleSyncService.useNativeRange(available);
    // Without it every YouTube track goes through the old relay, which this build then reports once.
    if (!available) logUi('youtube native playback is not built into this app: tracks will use the relay', 'warn');
  });
  if (import.meta.env.DEV && import.meta.env.VITE_YOUTUBE_PLAYLIST_PROBE === '1' && isTauriRuntime()) {
    try {
      const result = await invoke<{ readSucceeded: boolean; playlistCount: number; result: string }>(
        'debug_youtube_playlist_probe_status',
      );
      console.info('[VibeDeck] YouTube playlist read probe:', result);
    } catch {
      console.info('[VibeDeck] YouTube playlist read probe: command_unavailable');
    }
  }
  document.addEventListener('click', handlePlayerBackgroundClick);
  window.addEventListener('vibedeck:select-visualizer', handleVisualizerSelection);
  window.addEventListener('vibedeck:shuffle-playlist', shuffleActivePlaylist);
  document.addEventListener('scroll', handleCapturedScroll, true);
  document.addEventListener('visibilitychange', handlePageShown);
  void refreshAppLogs();
  void refreshAppWebviews();
  void loadFavorites();
  audioPositionTimer = window.setInterval(refreshNativeAudioPosition, 250);
  // Poll below the native FFT hop rate without stacking bridge requests.
  audioLevelTimer = window.setInterval(refreshVisualizerLevels, VISUALIZER_POLL_INTERVAL_MS);
  unlistenLogs = await listenAppLogs(pushAppLog);
  unlistenLocalImport = await localLibraryService.listenProgress((progress) => {
    if (localImport.value?.operationId !== progress.operationId || localImportGeneration !== localLibraryGeneration) return;
    localImport.value = { ...localImport.value, ...progress };
  });
  if (isTauriRuntime()) {
    try {
      unlistenPlayerState = await googleSyncService.listenPlayerState((event) => {
        applyNativePlayerSnapshot(event.snapshot);
        if (event.end && nativePlayerSnapshot.value && isCurrentPlayerEndEvent(event.end, nativePlayerSnapshot.value)) {
          logUi(`player queue native ended event: track=${event.end.trackId}, index=${event.end.queueIndex}, generation=${event.end.queueGeneration}, revision=${event.end.revision}, terminal=${event.end.terminalBehavior}`);
          moveAfterTrackEnded(event.end);
        }
        if (event.kind === 'error' || event.snapshot.error) {
          nativePlayerConnection.value = 'error';
          schedulePlayerRehydrate();
        }
      });
    } catch (error) {
      nativePlayerConnection.value = 'disconnected';
      schedulePlayerRehydrate();
      logUi(`player event subscription failed: ${error instanceof Error ? error.message : 'bridge unavailable'}`);
    }
    // Notices from the backend queue controller (D-021): nothing left to play offline, or a start that failed.
    try {
      unlistenQueueNotice = await listen<{ kind?: string; reason?: string }>('queue-notice', (event) => {
        if (event.payload?.kind === 'all-blocked') showToast(t('offline.noOtherDownloaded'), 'warning');
        else if (event.payload?.kind === 'skipped-unplayable') showToast(t('offline.skipped'), 'warning');
        else if (event.payload?.kind === 'advance-failed') {
          const reason = event.payload.reason ?? '';
          showToast(reason === 'youtube_offline' ? t('offline.nextNotDownloaded') : t('error.startNext'));
          logUi(`player queue advance failed: reason=${/^[a-z0-9_]{1,80}$/.test(reason) ? reason : 'unknown'}`, 'error');
        }
      });
    } catch {
      // No event bridge outside the app.
    }
    unlistenNativeDrop = await listen<unknown>('tauri://drag-drop', (event) => {
      try {
        void importNativePaths(requireNativePaths(event.payload));
      } catch (error) {
        showToast(error instanceof Error ? error.message : t('error.drop'));
      }
    });
  }
  void loadLocalLibrary();
  // The saved volume reaches the backend before its state is read back: the backend starts at full
  // volume, and reading that first would overwrite the saved setting with it.
  void sendSavedVolume().then(restoreNativePlayerReference);
    void restoreGoogleSession().then(restoreNativePlayerReference);
  if (mediaSessionEnabled) {
    void onMediaCommand(handleMediaCommand).then((unlisten) => { unlistenMediaCommands = unlisten; });
    mediaPositionTimer = window.setInterval(() => { if (isPlaying.value) pushMediaSession(); }, 15000);
  }
  bindTrackListScroll();
  seekControlObserver = new MutationObserver(enableSeekControl);
  seekControlObserver.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['disabled'] });
  enableSeekControl();
});
watch([usingNativeAudio, currentTrack], () => {
  void nextTick(() => {
    const control = document.querySelector<HTMLInputElement>('input.position-slider');
    if (control && currentTrack.value) control.disabled = false;
  });
});
// Choosing something in the drawer closes it (also the item that is already open, which changes
// nothing to watch), and it always opens from the top.
watch([screen, selectedPlaylistId], () => { navOpen.value = false; });
watch(navOpen, (open) => { if (open) void nextTick(() => document.querySelector('.sidebar')?.scrollTo({ top: 0 })); });
function closeDrawerOnNavigate(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (!target || target.closest('.playlist-gear')) return;
  if (target.closest('button')) navOpen.value = false;
}
watch([screen, selectedPlaylistId, () => activePlaylist.value?.tracks.length], () => {
  void nextTick(() => {
    bindTrackListScroll();
  });
});
watch([locale, layoutMode, darkMode, developerMode, selectedVisualizer, mascotLogic, mascotQuickLine, serpentDensity, serpentDetail, serpentGlow, serpentResolution, volume, isMuted, repeatMode, rememberedPlaylistId, visualizerSensitivity, visualizerSmoothing, visualizerIntensity, visualizerMotion, mascotBassSensitivity, mascotBassDistance, bassMinHz, bassMaxHz, energyMinHz, energyMaxHz, voiceMinHz, voiceMaxHz, motionMinHz, motionMaxHz], saveUserSettings);
watch(canRevealActivePlaylistTracks, (revealed) => document.body.classList.toggle('playlist-is-loading', !revealed), { immediate: true });
watch(developerMode, (enabled) => document.body.classList.toggle('developer-mode', enabled), { immediate: true });
watch([logsOpen, developerMode], updateLogsPolling);
watch(screen, (value) => { if (value === 'libraries') void refreshOrphans(); });
// Back on the playlist that was open last time, once the playlists are known (only from the start screen).
let startupPlaylistChecked = false;
watch(() => playlists.value.map((item) => item.id).join('|'), () => {
  if (startupPlaylistChecked || !rememberedPlaylistId.value || screen.value !== 'libraries') return;
  if (!playlists.value.some((item) => item.id === rememberedPlaylistId.value)) return;
  startupPlaylistChecked = true;
  void openPlaylist(rememberedPlaylistId.value);
});
// Once the account is connected, warm the playback path so the first track of the session does not pay for it.
watch(googleConnected, (connected) => { if (connected) void googleSyncService.warmPlayback(); });

// ---- Media session (Android): notification, lock screen and headset buttons ----------------------
const mediaSessionEnabled = isAndroidDevice() && isTauriRuntime();
let unlistenMediaCommands: UnlistenFn | undefined;
let unlistenQueueNotice: UnlistenFn | undefined;
let mediaPositionTimer: number | undefined;
function pushMediaSession() {
  if (!mediaSessionEnabled) return;
  void sendMediaUpdate(buildMediaUpdate({ track: currentTrack.value, playing: isPlaying.value, durationSeconds: duration.value, positionSeconds: currentTime.value }));
}
/** A button of the notification, the lock screen or a Bluetooth headset, run as the same action the screen buttons do. */
function handleMediaCommand(event: MediaCommandEvent) {
  logUi(`media command: ${event.command}`);
  switch (event.command) {
    case 'play': if (currentTrack.value && !isPlaying.value) void togglePlayback(); break;
    case 'pause': if (isPlaying.value) void togglePlayback(); break;
    case 'next': moveInQueue(1); break;
    case 'previous': moveInQueue(-1); break;
    case 'seek': {
      const percent = seekPercent(event.positionMs, duration.value);
      if (percent !== null) seek({ target: { value: String(percent) } } as unknown as Event);
      break;
    }
  }
}
// The session follows the track, the play state and the duration; the position is sent with them and
// corrected now and then, since the platform extrapolates it between updates.
watch([() => currentTrack.value?.id ?? null, isPlaying, () => Math.round(duration.value)], pushMediaSession);
onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleTvArrows, true);
  window.removeEventListener('keydown', handleTvHoldDown, true);
  window.removeEventListener('touchstart', handleSwipeStart);
  window.removeEventListener('touchend', handleSwipeEnd);
  window.removeEventListener('touchmove', handleSwipeMove);
  window.removeEventListener('touchcancel', cancelSwipe);
  window.removeEventListener('keyup', handleTvHoldUp, true);
  for (const type of TV_WAKE_EVENTS) window.removeEventListener(type, wakeTvPlayer, true);
  window.removeEventListener('click', swallowWakingClick, true);
  if (tvIdleTimer !== undefined) window.clearTimeout(tvIdleTimer);
  window.clearTimeout(tvHintTimer);
  document.removeEventListener('focusin', rememberTvFocus);
  document.removeEventListener('click', handlePlayerBackgroundClick);
  window.removeEventListener('vibedeck:select-visualizer', handleVisualizerSelection);
  window.removeEventListener('vibedeck:shuffle-playlist', shuffleActivePlaylist);
  document.removeEventListener('scroll', handleCapturedScroll, true);
  document.removeEventListener('visibilitychange', handlePageShown);
  unlistenLogs?.();
  unlistenLocalImport?.();
  unlistenNativeDrop?.();
  unlistenPlayerState?.();
  unlistenMediaCommands?.();
  unlistenQueueNotice?.();
  if (mediaPositionTimer) window.clearInterval(mediaPositionTimer);
  transientObjectUrls.forEach((url) => URL.revokeObjectURL(url));
  transientObjectUrls.clear();
  if (logsRefreshTimer) window.clearInterval(logsRefreshTimer);
  if (audioPositionTimer) window.clearInterval(audioPositionTimer);
  if (audioLevelTimer) window.clearInterval(audioLevelTimer);
  if (nativeVolumeTimer !== undefined) window.clearTimeout(nativeVolumeTimer);
  if (nextTrackPrepareTimer !== undefined) window.clearTimeout(nextTrackPrepareTimer);
  if (playerReconnectTimer !== undefined) window.clearTimeout(playerReconnectTimer);
  seekControlObserver?.disconnect();
});
</script>

<template>
  <div :class="['app-shell', { 'light-theme': !darkMode }]">
    <aside :class="['sidebar', { open: navOpen }]" :role="narrow ? 'dialog' : undefined" :aria-modal="narrow && navOpen ? 'true' : undefined" :aria-label="narrow ? t('nav.mainMenu') : undefined" :inert="narrow && !navOpen ? true : undefined" @click="closeDrawerOnNavigate" @keydown.esc="navOpen = false">
       <div class="brand"><img class="brand-logo" src="/vibedeck-logo.png" alt="VibeDeck" /></div>
      <div class="sidebar-header-slot"></div>
      <nav class="main-nav" :aria-label="t('nav.mainNavigation')"><button :class="['nav-item', { active: screen === 'home' }]" @click="screen = 'home'"><span><House :size="17" :stroke-width="1.9" aria-hidden="true" /></span> {{ t('nav.home') }}</button><button :class="['nav-item', { active: screen === 'libraries' }]" @click="screen = 'libraries'"><span><Library :size="17" :stroke-width="1.9" aria-hidden="true" /></span> {{ t('nav.sources') }}</button></nav>
      <div v-for="section in sidebarSections" v-show="section.items.length" :key="section.label" class="playlist-section"><div class="section-label">{{ section.label }}</div><button v-for="playlist in sidebarItems(section.items)" :key="playlist.id" :class="['playlist-item', { active: screen === 'playlist' && selectedPlaylistId === playlist.id, 'drop-target-item': dropTarget === playlist.id }]" @click="openPlaylist(playlist.id)" @contextmenu="openContextMenu($event, { kind: 'playlist', playlist })" :title="playlist.owned ? t('playlist.ownedTitle') : undefined" @dragenter.prevent="dropTarget = playlist.id" @dragover.prevent="dropTarget = playlist.id" @dragleave.prevent="dropTarget = null" @drop.prevent="handleDrop($event, playlist.id)"><span v-if="tvLayout" :class="['playlist-thumb', { playing: queuePlaylistId === playlist.id && isPlaying, queued: queuePlaylistId === playlist.id }]" :style="{ background: playlistAccent(playlist) }"><img v-if="playlistCover(playlist)" :src="playlistCover(playlist)" alt="" /><template v-else>{{ section.icon === 'heart' ? '♥' : playlist.name.slice(0, 1).toUpperCase() }}</template><span class="tv-tab-eq" aria-hidden="true"><i></i><i></i><i></i></span></span><span><Heart v-if="section.icon === 'heart'" :size="14" :stroke-width="2" fill="currentColor" style="color: #ff6b6b" aria-hidden="true" /><UserRound v-else-if="playlist.owned" class="owned-icon" :size="14" :stroke-width="2" :aria-label="t('playlist.ownedTitle')" /><Music v-else :size="14" :stroke-width="2" aria-hidden="true" /></span><span v-if="tvLayout" class="playlist-name"><strong>{{ playlist.name }}</strong><small v-if="playlist.tracks.length || playlist.owned">{{ playlist.owned ? `${t('playlist.owned')}${playlist.tracks.length ? ' · ' : ''}` : '' }}{{ playlist.tracks.length ? trackCountLabel(playlist.tracks.length) : '' }}</small></span><template v-else>{{ playlist.name }}</template><span v-if="section.gear" class="playlist-gear" :aria-label="t('playlist.configure')" @click.stop="openPlaylistSettings(playlist)"><Settings :size="14" :stroke-width="1.9" aria-hidden="true" /></span></button><button v-if="tvLayout && section.items.length > TV_SIDEBAR_LIMIT" class="playlist-item playlist-more" type="button" @click="screen = 'libraries'">{{ t('sidebar.seeAll') }} ({{ section.items.length }})</button></div>
      <div class="sidebar-footer"><button class="nav-item drawer-only" type="button" @click="settingsOpen = true; navOpen = false"><span><Settings :size="16" :stroke-width="1.9" aria-hidden="true" /></span> {{ t('settings.title') }}</button><button v-if="developerMode" class="nav-item drawer-only" type="button" @click="navOpen = false; openLogs()"><span><ScrollText :size="16" :stroke-width="1.9" aria-hidden="true" /></span> Logs</button></div>
    </aside>
    <div v-if="navOpen" class="nav-backdrop" aria-hidden="true" @click="navOpen = false"></div>

      <main class="content" :inert="narrow && navOpen ? true : undefined"><Teleport defer to=".sidebar-header-slot" :disabled="!tvLayout"><header class="topbar"><button class="nav-toggle" type="button" :aria-label="t('nav.openMenu')" :aria-expanded="navOpen" @click="navOpen = !navOpen"><Menu :size="20" :stroke-width="2" aria-hidden="true" /></button><label class="search-box"><span class="search-icon"><Search :size="16" :stroke-width="2" aria-hidden="true" /></span><input v-model="query" :placeholder="screen === 'playlist' ? t('search.playlist') : tvLayout ? t('search.tv') : t('search.library')" @keydown.enter="submitSearch" /></label><div v-if="tvLayout && recentSearches.length && !query.trim()" class="tv-recent-searches" role="group" :aria-label="t('search.recent')"><button v-for="term in recentSearches" :key="term" class="tv-recent-chip" type="button" @click="runRecentSearch(term)">{{ term }}</button><button class="tv-recent-clear" type="button" @click="clearRecentSearches">{{ t('search.clear') }}</button></div><button class="settings header-settings" type="button" @click="settingsOpen = true" :aria-label="t('settings.title')" :title="t('settings.title')"><Settings :size="18" :stroke-width="1.9" aria-hidden="true" /><span class="btn-label"> {{ t('settings.title') }}</span></button><ConnectivityBadge /><AccountHub :snapshot="sync" :profile="youtubeProfile.profile.value" @connect="void syncGoogle()" @disconnect="void disconnectGoogle()" @switch="void switchGoogleAccount()" @refresh="void refreshProviderListing($event)" @retry="void retryPlaylistLoad($event)" @prefetch="setPrefetchPreference" /></header></Teleport><p v-if="youtubePlan.plan.value === 'free'" class="access-banner" role="status"><Lock :size="14" :stroke-width="2.2" aria-hidden="true" />{{ t('plan.banner') }}</p>
      <template v-if="screen === 'playlist' || tvLayout || playerExpanded">
        <Serpents3D v-if="selectedVisualizer === 'serpents'" class="playlist-visualizer" :feed="visualizerFeed" :active="isPlaying" :has-track="Boolean(currentTrack)" :density="serpentDensity" :detail="serpentDetail" :glow="serpentGlow" :resolution="serpentResolution" :sensitivity="visualizerSensitivity" :smoothing="visualizerSmoothing" :intensity="visualizerIntensity" :motion="visualizerMotion" />
        <VisualizerCanvas v-else class="playlist-visualizer" :fill="tvLayout && tvPlayerOpen" :kind="selectedVisualizer" :feed="visualizerFeed" :active="isPlaying" :has-track="Boolean(currentTrack)" :serpent-density="serpentDensity" :serpent-detail="serpentDetail" :serpent-glow="serpentGlow" :sensitivity="visualizerSensitivity" :smoothing="visualizerSmoothing" :intensity="visualizerIntensity" :motion="visualizerMotion" :bass-sensitivity="mascotBassSensitivity" :bass-distance="mascotBassDistance" :bass-min-hz="bassMinHz" :bass-max-hz="bassMaxHz" :energy-min-hz="energyMinHz" :energy-max-hz="energyMaxHz" :voice-min-hz="voiceMinHz" :voice-max-hz="voiceMaxHz" :motion-min-hz="motionMinHz" :motion-max-hz="motionMaxHz" :mascot-logic="mascotLogic" :mascot-quick-line="mascotQuickLine" compact />
      </template>
      <template v-if="screen === 'libraries'">
        <section class="hero"><div><p class="eyebrow">{{ t('nav.yourLibrary') }}</p><h1>{{ t('nav.sources') }}</h1><p class="hero-copy">{{ t('sources.subtitle') }}</p></div><div class="hero-orbit"><span></span><span></span><span></span></div></section>
        
      </template>
       <template v-else-if="screen === 'playlist'">
        <section class="hero hero-playlist hero-tracks"><div><p class="eyebrow">PLAYLIST {{ sourceLabel(activePlaylist.source).toUpperCase() }}</p><h1>{{ activePlaylist.name }}</h1><p class="hero-copy">{{ isActivePlaylistLoading || activeHomeListLoading ? t('playlist.loadingYoutube') : activePlaylist.tracks.length ? tn('playlist.inQueue', activePlaylist.tracks.length) : t('playlist.empty') }}</p><div v-if="activeLocalLibrary" class="hero-actions"><button type="button" @click="hubImportFiles(activeLocalLibrary.id)">{{ t('import.files') }}</button><button type="button" @click="libraryManager?.openFolderImport(activeLocalLibrary.id)">{{ t('import.folder') }}</button><button type="button" @click="libraryManager?.openRename(activeLocalLibrary.id)">{{ t('common.rename') }}</button><button type="button" class="danger" @click="libraryManager?.openDelete(activeLocalLibrary.id)">{{ t('common.delete') }}</button></div></div><div class="hero-orbit"><span></span><span></span><span></span></div></section>
          <div v-if="localLibraryLoading && activePlaylist.source === 'local'" class="empty-state playlist-loading" role="status" aria-live="polite"><span class="loading-spinner" aria-hidden="true"></span><strong>{{ t('library.loading') }}</strong><span>{{ t('library.reading') }}</span></div>
          <div v-else-if="localLibraryError && activePlaylist.source === 'local'" class="empty-state local-library-error" role="alert"><strong>{{ t('library.unavailable') }}</strong><span>{{ localLibraryError }}</span><button @click="loadLocalLibrary">{{ t('common.tryAgain') }}</button></div>
          <div v-if="activePlaylistLoadError" class="empty-state local-library-error" role="alert"><strong>{{ t('playlist.loadFailedTitle') }}</strong><span>{{ activePlaylistLoadError }}</span><button @click="retryPlaylistLoad(activePlaylist.id)">{{ t('common.tryAgain') }}</button></div>
          <div v-if="isActivePlaylistLoading || activeHomeListLoading" class="empty-state playlist-loading" role="status" aria-live="polite"><span class="loading-spinner" aria-hidden="true"></span><strong>{{ t('card.loading', { name: activePlaylist.name }) }}</strong><span>{{ t('playlist.fetching') }}</span></div>
          <div v-if="localImport" class="local-import-status" role="status" aria-live="polite"><strong>{{ localImport.cancelled ? t('import.cancelling') : t('import.running') }}</strong><span>{{ t('import.processed', { processed: localImport.processed, total: localImport.total }) }}{{ localImport.currentPath ? ` · ${localImport.currentPath}` : '' }}</span><progress :max="Math.max(localImport.total, 1)" :value="localImport.processed"></progress><button :disabled="localImport.cancelled" @click="cancelLocalImport">{{ t('common.cancel') }}</button><small v-if="localImport.files.length">{{ t('import.counts', { ...summarizeImport(localImport.files) }) }}</small></div>
          <section class="library-section"><button v-if="query.trim()" class="search-everywhere" type="button" @click="submitSearch"><Search :size="14" :stroke-width="2" aria-hidden="true" />{{ t('search.everywhere').replace('{query}', query.trim()) }}</button><div class="section-heading"><div><p class="eyebrow">{{ t('playlist.tracksEyebrow', { source: sourceLabel(activePlaylist.mode) }) }}</p><h2>{{ query ? t('search.resultsHeading') : activePlaylist.name }}</h2></div><div class="heading-actions"><PlaylistDownloadButton v-if="activePlaylist.mode !== 'local' && activePlaylist.id !== 'favorites-local' && !isHomeListId(activePlaylist.id)" :playlist="activePlaylist" /><button v-if="!isFavoritesPlaylistId(activePlaylist.id) && !isHomeListId(activePlaylist.id)" class="heading-gear" :aria-label="t('playlist.configure')" @click="openPlaylistSettings(activePlaylist)"><Settings :size="16" :stroke-width="1.9" aria-hidden="true" /></button></div></div><div class="track-list" @dragenter.prevent="dropTarget = activePlaylist.id" @dragover.prevent="dropTarget = activePlaylist.id" @dragleave.prevent="dropTarget = null" @drop.prevent="handleDrop($event)"><VirtualList :items="filteredTracks" :item-key="trackRowKey" :estimated-height="63"><template #default="{ item, index }"><div data-tv-row :class="['track-row', { 'track-unavailable': isBlocked(item) }, currentRowClasses(item)]" :aria-current="isCurrentRow(item) ? 'true' : undefined" :aria-label="currentRowLabel(item)" :aria-disabled="isBlocked(item) || undefined" :title="isBlocked(item) ? blockedMessage(item) : undefined" role="button" tabindex="0" @click="play(item, false, false, activePlaylist.tracks.indexOf(item))" @contextmenu="openContextMenu($event, { kind: 'track', track: item, index: activePlaylist.tracks.indexOf(item), playlistId: activePlaylist.id })" @keydown.enter="play(item, false, false, activePlaylist.tracks.indexOf(item))" @keydown.space.prevent="play(item, false, false, activePlaylist.tracks.indexOf(item))"><span class="track-index">{{ currentTrack?.id === item.id && isPlaying ? '▶' : String(index + 1).padStart(2, '0') }}</span><span v-if="effectiveReason(item) === 'removed'" class="cover cover-removed" role="img" :aria-label="t('track.unavailable')" :title="t('track.leftYoutube')">!</span><button v-else-if="item.coverUrl" class="cover cover-button" type="button" :aria-label="t('track.openCover', { title: item.title })" @click.stop="openArtwork(item, $event)" @keydown.stop><img :src="item.coverUrl" alt="" draggable="false" /></button><span v-else class="cover cover-fallback" :style="{ background: item.accent }" aria-hidden="true">{{ item.title.slice(0, 1) }}</span><span class="track-info"><strong :class="{ 'title-removed': effectiveReason(item) === 'removed' }">{{ item.title }}<span v-if="trackMark(item) !== 'none'" :class="['saved-badge', trackMark(item)]" role="img" :aria-label="trackMark(item) === 'saved' ? t('track.downloaded') : t('track.downloading')" :title="trackMark(item) === 'saved' ? t('track.downloaded') : t('track.downloading')"><CircleCheck v-if="trackMark(item) === 'saved'" :size="13" :stroke-width="2.2" aria-hidden="true" /><LoaderCircle v-else :size="13" :stroke-width="2.2" aria-hidden="true" /></span></strong><em v-if="isBlocked(item)" class="unavailable-badge">{{ unavailableLabel(effectiveReason(item)) }}</em><small>{{ shownArtist(item.artist) }} · {{ shownAlbum(item.album) }}</small></span><span :class="['origin-badge', item.source]"><i></i>{{ sourceLabel(item.source) }}</span><button v-if="effectiveReason(item) !== 'removed'" class="favorite-button" :aria-label="isFavorite(item) ? t('favorite.remove') : t('favorite.add')" @click.stop="toggleFavorite(item)">{{ isFavorite(item) ? '♥︎' : '♡︎' }}</button><span v-else class="favorite-button favorite-placeholder" aria-hidden="true"></span><span class="duration">{{ item.durationSeconds ? formatTime(item.durationSeconds) : item.duration }}</span></div></template></VirtualList><div v-if="!filteredTracks.length && !activeHomeListLoading" class="empty-state"><strong>{{ t('playlist.emptyTitle') }}</strong><span>{{ activePlaylist.allowLocal ? t('playlist.addBelow') : t('playlist.nothingHere') }}</span></div><MusicPickerMenu v-if="activePlaylist.allowLocal" :class="{ 'drop-target': dropTarget === activePlaylist.id }" @select="handlePickerSelection" /></div></section>
      </template>
      <SearchView v-else-if="screen === 'search'" :locale="locale" :query="searchQuery" :top="searchTopCard" :rows="searchResultRows" :library-playlists="searchLibraryPlaylists" :library-tracks="libraryMatches.tracks" :state="searchViewState" :more-loading-id="searchMoreLoadingId" :current-track-id="currentTrack?.id ?? null" :playing-id="queuePlaylistId" @open="openHomeCard" @menu="(event, card, row) => openContextMenu(event, { kind: 'card', card, row })" @play-library="playSearchLibraryTrack" @library-menu="(event, track) => openContextMenu(event, { kind: 'track', track })" @more="loadSearchMore" @retry="void runYoutubeSearch(searchQuery)" />
      <ArtistView v-else-if="screen === 'artist'" :locale="locale" :name="currentArtist?.name ?? ''" :page="currentArtistPage" :failed="artistFailed" :current-track-id="currentTrack?.id ?? null" :playing-id="queuePlaylistId" @open="openHomeCard" @menu="(event, card, row) => openContextMenu(event, { kind: 'card', card, row })" @play="playArtist" @radio="(seed: RadioSeed, name: string) => void startRadio(seed, name)" @back="artistBack" @retry="void loadCurrentArtist()" />
      <HomeView v-else :no-access="youtubePlan.plan.value === 'free'" :locale="locale" :greeting="homeGreeting" :hero="homeHero" :rows="homeRows" :feed-state="homeFeedState" :feed-stale="Boolean(homeFeed?.stale)" :playing-id="queuePlaylistId" :player-screen="tvLayout" @hero-primary="homeHeroPrimary" @hero-secondary="homeHeroSecondary" @open="openHomeCard" @menu="(event, card, row) => openContextMenu(event, { kind: 'card', card, row })" @connect="void syncGoogle()" @refresh="void refreshHomeFeed(true)" />
       <LibraryManager ref="libraryManager" :hub="screen === 'libraries'" :libraries="librarySummaries" :favorites="favoriteSummaries" :youtube="youtubeSummary" :youtube-playlists="youtubePlaylistSummaries" :orphans="orphanReport" :busy="libraryBusy" :playing-playlist-id="playingPlaylistId" :busy-playlist-id="directPlayPlaylistId" @open="openPlaylist" @play="playPlaylistDirect($event)" @shuffle="playPlaylistDirect($event, true)" @retry="retryPlaylistLoad($event)" @create="createLibrary" @rename="renameLibrary" @delete="deleteLibrary" @import-files="hubImportFiles" @import-folder="hubImportFolder" @purge="purgeOrphans" @create-playlist="createYoutubePlaylist" @delete-playlist="deleteYoutubePlaylist" @connect="void syncGoogle()" @disconnect="void disconnectGoogle()" />
       <Teleport defer to=".tv-player-screen .repeat-slot" :disabled="!tvLayout && !phoneGestures"><button v-if="currentTrack" class="repeat-control" :class="repeatMode" :title="repeatMode === 'off' ? t('repeat.off') : repeatMode === 'playlist' ? t('repeat.playlist') : t('repeat.track')" @click="cycleRepeatMode"><Repeat :size="16" :stroke-width="1.8" /><span v-if="repeatMode === 'track'" class="repeat-badge">1</span></button></Teleport></main>

     <div :class="['tv-player-screen', { open: tvPlayerOpen }]" :inert="tvLayout && !tvPlayerOpen ? true : undefined">
    <footer class="player-bar" :inert="narrow && navOpen ? true : undefined"><p v-if="visualizerOnly" :class="['visualizer-note', { bright: visualizerNoteBright }]" role="status">{{ t('player.visualizerOnlyExit') }}</p><button v-if="playerExpanded" class="player-grabber" type="button" :aria-label="t('player.collapse')" @click="collapsePlayer"><i></i></button><div class="now-playing"><button v-if="phoneGestures && playerExpanded && !queuePanelOpen && !lyricsOpen && currentTrack" class="lyrics-hint" type="button" :aria-label="t('lyrics.open')" @click.stop="openLyrics"><b aria-hidden="true">›</b><span aria-hidden="true">{{ t('lyrics.hint') }}</span></button><button v-if="playerExpanded && !queuePanelOpen && queuePanelTracks.length" class="queue-hint" type="button" :aria-label="t('flow.openQueue')" @click.stop="queuePanelOpen = true"><b aria-hidden="true">‹</b><span aria-hidden="true">{{ t('flow.queue') }}</span></button><span class="cover-stage"><button v-for="side in coverSides" :key="side.name" type="button" :class="['cover-side', side.name]" :style="{ background: side.cover ? undefined : side.track?.accent }" :aria-label="side.label" @click.stop="stepCover(side.slot)"><img v-if="side.cover" :src="side.cover" alt="" referrerpolicy="no-referrer" draggable="false" /><template v-else>{{ side.track?.title.slice(0, 1) }}</template></button><span class="mini-cover" :style="{ background: currentTrack?.coverUrl ? '#b9f36b' : currentTrack?.accent || '#2a2f3a' }"><img v-if="currentTrack?.coverUrl" :src="tvLayout || playerExpanded ? tvSharpCover : currentTrack.coverUrl" alt="" referrerpolicy="no-referrer" /><template v-else-if="currentTrack">{{ currentTrack.title.slice(0, 1) }}</template><Music v-else :size="20" :stroke-width="1.8" aria-hidden="true" /></span></span><div><strong><MarqueeText v-if="tvLayout || playerExpanded" :text="currentTrack?.title || t('player.noTrack')" /><template v-else>{{ currentTrack?.title || t('player.noTrack') }}</template></strong><small>{{ shownArtist(currentTrack?.artist) || t('player.openPlaylist') }}</small></div><button :disabled="!currentTrack" :aria-label="currentTrack && isFavorite(currentTrack) ? t('favorite.remove') : t('favorite.add')" @click="currentTrack && toggleFavorite(currentTrack)"><Heart :size="17" :stroke-width="1.8" :fill="currentTrack && isFavorite(currentTrack) ? 'currentColor' : 'none'" /></button></div><div class="player-controls"><div class="control-buttons"><span class="repeat-slot"></span><button :class="{ loading: playerLoading }" :disabled="!currentTrack" :aria-busy="playerLoading || undefined" :aria-label="t('player.previous')" @click="stepFromButton(-1)"><span :key="`prev-${stepPulse.prev}`" :class="['dir-icon', { 'go-prev': stepPulse.pressed === -1 }]"><SkipBack :size="19" :stroke-width="1.8" /><SkipBack class="wave" :size="19" :stroke-width="1.8" aria-hidden="true" @animationend="waveEnded" /></span></button><button :class="['play-button', { loading: playerLoading }]" :disabled="!currentTrack" :aria-busy="playerLoading || undefined" :aria-label="isPlaying ? t('player.pauseAction') : t('player.playAction')" @click="togglePlayback"><LoaderCircle v-if="playerLoading" class="control-spinner" :size="18" :stroke-width="2.2" aria-hidden="true" /><Pause v-else-if="isPlaying" :size="18" :stroke-width="2.2" /><Play v-else :size="18" :stroke-width="0" fill="currentColor" /></button><button :class="{ loading: playerLoading }" :disabled="!currentTrack" :aria-busy="playerLoading || undefined" :aria-label="t('player.next')" @click="stepFromButton(1)"><span :key="`next-${stepPulse.next}`" :class="['dir-icon', { 'go-next': stepPulse.pressed === 1 }]"><SkipForward :size="19" :stroke-width="1.8" /><SkipForward class="wave" :size="19" :stroke-width="1.8" aria-hidden="true" @animationend="waveEnded" /></span></button><span v-if="tvLayout" class="lyrics-slot"><button :class="['lyrics-toggle', { active: tvLyricsOn }]" type="button" :aria-pressed="tvLyricsOn" :disabled="!currentTrack" @click="toggleTvLyrics"><MicVocal :size="22" :stroke-width="2" aria-hidden="true" />{{ t('lyrics.title') }}</button></span><span class="mix-slot"></span></div><PlayerProgress :position="positionFeed" :disabled="!currentTrack || usingNativeAudio" :title="usingNativeAudio ? t('player.seekUnavailable') : undefined" @input="seek" /></div><div class="player-tools"><button v-if="!tvLayout && !phoneGestures" :class="['lyrics-toggle', { active: lyricsOpen }]" type="button" :aria-pressed="lyricsOpen" :aria-label="t('lyrics.title')" :title="t('lyrics.title')" :disabled="!currentTrack" @click="toggleLyrics"><MicVocal :size="18" :stroke-width="1.8" aria-hidden="true" /></button><span class="player-origin"><i :class="currentTrack?.source || 'local'"></i>{{ currentTrack ? sourceLabel(currentTrack.source) : t('source.local') }}</span><template v-if="!fixedVolume"><button class="mute-button" :disabled="!currentTrack" :aria-label="isMuted ? t('player.unmute') : t('player.mute')" @click="toggleMute"><VolumeX v-if="isMuted" :size="18" :stroke-width="1.8" /><Volume2 v-else :size="18" :stroke-width="1.8" /></button><input v-model.number="volume" :aria-label="t('player.volume')" class="volume-control" type="range" min="0" max="1" step="0.01" @input="updateVolume" /></template></div></footer>
      <QueuePanel v-model:open="queuePanelOpen" :slide="playerExpanded" :auto-focus="!tvLayout && !phoneGestures" :tracks="queuePanelTracks" :current-track-id="queueMarkTrackId" :current-track-index="queueMarkIndex" :is-playing="isPlaying" @select-track="playQueueTrack" @track-menu="openQueueMenu" />
      <!-- Development builds only for now: the host's commands are registered there only (docs/device-link.md). -->
      <MixRoom v-if="isDevelopmentBuild && isTauriRuntime()" :queue-open="queuePanelOpen" @opened="queuePanelOpen = false" />
      <MixRemote v-if="isDevelopmentBuild && isTauriRuntime() && phoneGestures" />
      <Transition name="lyrics"><LyricsPanel v-if="lyricsTv" :locale="locale" variant="tv" :position-ms="currentTime * 1000" :title="currentTrack?.title || t('player.noTrack')" :artist="shownArtist(currentTrack?.artist)" :cover="currentTrack?.coverUrl" :accent="currentTrack?.accent" :is-playing="isPlaying" @seek="seekTo" @close="lyricsOpen = false" @toggle="togglePlayback" @step="moveInQueue" /></Transition>
    </div>
    <Transition name="lyrics"><LyricsPanel v-if="lyricsDrawer" :locale="locale" variant="drawer" :position-ms="currentTime * 1000" :title="currentTrack?.title || t('player.noTrack')" :artist="shownArtist(currentTrack?.artist)" :cover="currentTrack?.coverUrl" :accent="currentTrack?.accent" :is-playing="isPlaying" @seek="seekTo" @close="lyricsOpen = false" @toggle="togglePlayback" @step="moveInQueue" /></Transition>
    <Transition name="lyrics"><LyricsPanel v-if="lyricsSheet" :locale="locale" variant="sheet" :position-ms="currentTime * 1000" :title="currentTrack?.title || t('player.noTrack')" :artist="shownArtist(currentTrack?.artist)" :cover="currentTrack?.coverUrl" :accent="currentTrack?.accent" :is-playing="isPlaying" @seek="seekTo" @close="lyricsOpen = false" @toggle="togglePlayback" @step="moveInQueue" /></Transition>
    <Transition name="lyrics-strip"><LyricsStrip v-if="lyricsStrip" :position-ms="currentTime * 1000" :label="t('lyrics.open')" @open="openLyrics" /></Transition>
    <SubscriptionNotice :locale="locale" />
    <UpdateNotice :locale="locale" />
    <FlowIndicator v-if="phoneGestures && !playerExpanded && !settingsOpen && !logsOpen && !visualizerOpen && !contextMenu" :current="flowPlace" :labels="flowLabels" :available="flowAvailable" @go="goToFlowPlace" />
    <div v-if="tvLayout && !tvPlayerOpen" ref="tvEdgeElement" :class="['tv-edge', { playing: isPlaying }]" aria-hidden="true"></div><button ref="tvTabElement" v-if="tvLayout && !tvPlayerOpen" :class="['tv-player-tab', { playing: isPlaying }]" type="button" :aria-label="t('tv.openPlayer')" @click="openTvPlayer()"><span ref="tvTabCover" class="tv-tab-cover"><img v-if="currentTrack?.coverUrl" :src="tvLayout ? tvSharpCover : currentTrack.coverUrl" alt="" referrerpolicy="no-referrer" /><span v-else class="tv-tab-fallback"><Music :size="24" :stroke-width="1.8" aria-hidden="true" /></span><span class="tv-tab-eq" aria-hidden="true"><i></i><i></i><i></i></span></span><span class="tv-tab-text"><strong>{{ currentTrack?.title || t('player.noTrack') }}</strong><small>{{ shownArtist(currentTrack?.artist) || t('player.openPlaylist') }}</small></span><span class="tv-tab-arrow" aria-hidden="true">›</span></button>
     <ToastStack :locale="locale" :tv="tvLayout" />
       <input ref="fileInput" class="hidden-input" type="file" accept="audio/*" multiple @change="importFromInput" />
       <input ref="folderInput" class="hidden-input" type="file" accept="audio/*" webkitdirectory multiple @change="importFromInput" />
<audio ref="audio" @loadedmetadata="handleMetadata" @ended="handleEnded" @timeupdate="handleTimeUpdate" @error="handleAudioError" />
       <Transition name="visualizer-drawer"><div v-if="visualizerOpen" class="visualizer-drawer"><section class="visualizer-drawer-content"><div class="visualizer-drawer-heading"><div><p class="eyebrow">{{ t('visualizer.eyebrow') }}</p><h2>{{ currentTrack?.title || 'VibeDeck' }}</h2><small>{{ shownArtist(currentTrack?.artist) || t('visualizer.pickTrack') }}</small></div><button class="visualizer-close" type="button" :aria-label="t('visualizer.close')" @click="visualizerOpen = false">×</button></div><VisualizerControls v-model:mascot-logic="mascotLogic" v-model:mascot-scope="mascotScope" v-model:mascot-quick-line="mascotQuickLine" v-model:sensitivity="visualizerSensitivity" v-model:smoothing="visualizerSmoothing" v-model:intensity="visualizerIntensity" v-model:motion="visualizerMotion" v-model:bass-sensitivity="mascotBassSensitivity" v-model:bass-distance="mascotBassDistance" v-model:bass-min-hz="bassMinHz" v-model:bass-max-hz="bassMaxHz" v-model:energy-min-hz="energyMinHz" v-model:energy-max-hz="energyMaxHz" v-model:voice-min-hz="voiceMinHz" v-model:voice-max-hz="voiceMaxHz" v-model:motion-min-hz="motionMinHz" v-model:motion-max-hz="motionMaxHz" :kind="selectedVisualizer" :visible="developerMode" @select-visualizer="setVisualizer" /><Serpents3D v-if="selectedVisualizer === 'serpents'" :feed="visualizerFeed" :active="isPlaying" :density="serpentDensity" :detail="serpentDetail" :glow="serpentGlow" :resolution="serpentResolution" :sensitivity="visualizerSensitivity" :smoothing="visualizerSmoothing" :intensity="visualizerIntensity" :motion="visualizerMotion" /><VisualizerCanvas v-else :kind="selectedVisualizer" :feed="visualizerFeed" :active="isPlaying" :serpent-density="serpentDensity" :serpent-detail="serpentDetail" :serpent-glow="serpentGlow" :sensitivity="visualizerSensitivity" :smoothing="visualizerSmoothing" :intensity="visualizerIntensity" :motion="visualizerMotion" :bass-sensitivity="mascotBassSensitivity" :bass-distance="mascotBassDistance" :bass-min-hz="bassMinHz" :bass-max-hz="bassMaxHz" :energy-min-hz="energyMinHz" :energy-max-hz="energyMaxHz" :voice-min-hz="voiceMinHz" :voice-max-hz="voiceMaxHz" :motion-min-hz="motionMinHz" :motion-max-hz="motionMaxHz" :mascot-logic="mascotLogic" :mascot-scope="developerMode && mascotScope" :mascot-quick-line="mascotQuickLine" :mascot-indicators="developerMode" /><div v-if="!isPlaying" class="visualizer-drawer-status">{{ t('visualizer.pressPlay') }}</div></section></div></Transition>
     <div v-if="settingsOpen" class="settings-overlay" @click.self="settingsOpen = false"><section class="settings-panel settings-shell" role="dialog" aria-modal="true" :aria-label="t('settings.title')" @keydown.esc="settingsOpen = false"><button class="close-settings" type="button" :aria-label="t('settings.close')" @click="settingsOpen = false">×</button><aside class="settings-nav"><h2>{{ t('settings.title') }}</h2><button :class="{ selected: settingsSection === 'general' }" @click="settingsSection = 'general'">{{ t('settings.nav.general') }}<small>{{ t('settings.nav.generalHint') }}</small></button><button :class="{ selected: settingsSection === 'audio' }" @click="settingsSection = 'audio'">{{ t('settings.nav.audio') }}<small>{{ t('settings.nav.audioHint') }}</small></button><button :class="{ selected: settingsSection === 'visualizer' }" @click="settingsSection = 'visualizer'">{{ t('settings.nav.visualizer') }}<small>{{ t('settings.nav.visualizerHint') }}</small></button><button :class="{ selected: settingsSection === 'developer' }" @click="settingsSection = 'developer'">{{ t('settings.nav.developer') }}<small>{{ t('settings.nav.developerHint') }}</small></button></aside><div class="settings-content"><template v-if="settingsSection === 'general'"><p class="eyebrow">{{ t('settings.general.eyebrow') }}</p><h2>{{ t('settings.general.heading') }}</h2><div class="setting-row"><span><strong>{{ t('settings.language.label') }}</strong><small>{{ t('settings.language.hint') }}</small></span><SegmentedControl v-model="locale" :label="t('settings.language.label')" :options="[{ value: 'pt-BR', label: t('settings.language.pt') }, { value: 'en', label: t('settings.language.en') }]" /></div><div class="setting-row"><span><strong>{{ t('settings.theme.label') }}</strong><small>{{ t('settings.theme.hint') }}</small></span><SegmentedControl v-model="darkMode" :label="t('settings.theme.label')" :options="[{ value: true, label: t('settings.theme.dark') }, { value: false, label: t('settings.theme.light') }]" /></div><div class="setting-row"><span><strong>{{ t('settings.layout.label') }}</strong><small>{{ t('settings.layout.hint') }}</small></span><SegmentedControl v-model="layoutMode" :label="t('settings.layout.label')" :options="(['auto', 'desktop', 'mobile', 'tv'] as const).map((value) => ({ value, label: t(`settings.layout.${value}`) }))" /></div><label v-if="isAndroidDevice()" class="setting-row"><span><strong>{{ t('settings.wifi.label') }}</strong><small>{{ t('settings.wifi.hint') }}</small></span><span class="switch-control"><input type="checkbox" :checked="wifiOnly" @change="setWifiOnly(($event.target as HTMLInputElement).checked)" /><i></i></span></label><UpdateSettings :locale="locale" /></template><template v-else-if="settingsSection === 'audio'"><p class="eyebrow">{{ t('eq.eyebrow') }}</p><h2>{{ t('eq.heading') }}</h2><AudioSettingsPanel v-model="audioSettings" :locale="locale" /></template><template v-else-if="settingsSection === 'developer'"><p class="eyebrow">{{ t('settings.developer.eyebrow') }}</p><h2>{{ t('settings.developer.heading') }}</h2><label v-if="canSimulateTouch && !isAndroidDevice()" class="setting-row"><span><strong>{{ t('dev.touch.label') }}</strong><small>{{ t(layoutMode === 'mobile' ? 'dev.touch.hint' : 'dev.touch.needsMobile') }}</small></span><span class="switch-control"><input v-model="simulateTouch" type="checkbox" /><i></i></span></label><label class="setting-row"><span><strong>{{ t('settings.developerMode.label') }}</strong><small>{{ t('settings.developerMode.hint') }}</small></span><span class="switch-control"><input type="checkbox" :checked="developerMode" @change="setDeveloperMode(($event.target as HTMLInputElement).checked)" /><i></i></span></label><div v-if="developerMode" class="setting-row"><span><strong>{{ t('settings.logs.label') }}</strong><small>{{ t('settings.logs.hint') }}</small></span><button type="button" class="settings-action" @click="settingsOpen = false; openLogs()"><ScrollText :size="15" :stroke-width="1.9" aria-hidden="true" />{{ t('settings.logs.open') }}</button></div></template><template v-else><p class="eyebrow">{{ t('visualizer.eyebrow') }}</p><h2>{{ t('visualizer.choose') }}</h2><div class="visualizer-options"><button :class="{ selected: selectedVisualizer === 'mascot' }" @click="setVisualizer('mascot')"><span class="visualizer-preview mascot-preview"><VisualizerCanvas kind="mascot" compact /></span><span class="visualizer-card-title"><b>{{ t('visualizer.mascot') }}</b><em>2D</em></span><small>{{ t('visualizer.mascotAbout') }}</small></button><button :class="{ selected: selectedVisualizer === 'bars' }" @click="setVisualizer('bars')"><span class="visualizer-preview"><VisualizerCanvas kind="bars" compact /></span><span class="visualizer-card-title"><b>{{ t('visualizer.bars') }}</b><em>2D</em></span><small>{{ t('visualizer.barsAbout') }}</small></button><button :class="{ selected: selectedVisualizer === 'serpents' }" @click="setVisualizer('serpents')"><span class="visualizer-preview serpents-preview"><Serpents3D :density="serpentDensity" :detail="serpentDetail" :glow="serpentGlow" :resolution="serpentResolution" compact /></span><span class="visualizer-card-title"><b>{{ t('visualizer.serpents') }}</b><em>3D</em></span><small>{{ t('visualizer.serpentsAbout') }}</small></button></div><div v-if="selectedVisualizer === 'serpents'" class="serpent-controls"><label><span>{{ t('serpents.density') }} <b>{{ serpentDensity.toFixed(1) }}</b></span><input v-model.number="serpentDensity" type="range" min="0.6" max="1.6" step="0.1" /></label><label><span>{{ t('serpents.detail') }} <b>{{ serpentDetail.toFixed(1) }}</b></span><input v-model.number="serpentDetail" type="range" min="0.6" max="1.8" step="0.1" /></label><label><span>{{ t('serpents.glow') }} <b>{{ serpentGlow.toFixed(1) }}</b></span><input v-model.number="serpentGlow" type="range" min="0" max="1.8" step="0.1" /></label><label><span>{{ t('serpents.resolution') }} <b>{{ serpentResolution.toFixed(1) }}x</b></span><input v-model.number="serpentResolution" type="range" min="0.5" max="2" step="0.1" /></label></div></template></div></section></div><div v-if="playlistSettingsOpen" class="settings-overlay" @click.self="playlistSettingsOpen = false"><section class="settings-panel"><button class="close-settings" @click="playlistSettingsOpen = false">×</button><p class="eyebrow">PLAYLIST</p><h2>{{ t('playlist.configure') }}</h2><p class="settings-description">{{ t('playlist.configureHint') }}</p><div class="playlist-mode-options"><label v-for="mode in (['local', 'online', 'mixed'] as PlaylistMode[])" :key="mode" :class="['mode-option', { selected: playlistSettingsMode === mode }]" @click="playlistSettingsMode = mode"><input v-model="playlistSettingsMode" type="radio" :value="mode" /><span><strong>{{ mode === 'local' ? t('playlist.mode.local') : mode === 'online' ? t('playlist.mode.online') : t('playlist.mode.mixed') }}</strong><small>{{ mode === 'local' ? t('playlist.mode.localHint') : mode === 'online' ? t('playlist.mode.onlineHint') : t('playlist.mode.mixedHint') }}</small></span></label></div><button class="save-settings" @click="savePlaylistSettings">{{ t('playlist.save') }}</button></section></div>
     <PlaylistShuffleButton v-if="screen === 'playlist' && activePlaylist?.tracks.length" />
     <PlaylistLoadingOverlay v-if="isActivePlaylistLoading" />
    <VisualizerTrackArtwork v-if="visualizerOpen" :track="currentTrack" /><ContextMenu :open="Boolean(contextMenu)" :x="contextMenu?.x ?? 0" :y="contextMenu?.y ?? 0" :title="contextMenu?.title ?? ''" :subtitle="contextMenu?.subtitle" :items="contextMenu?.items ?? []" :origin="contextMenu?.origin" @select="runMenuAction" @close="closeContextMenu" /><TrackArtworkViewer :track="artworkViewerTrack" :origin="artworkViewerOrigin" @close="artworkViewerTrack = null" />
    <VisualizerPicker v-if="settingsOpen && settingsSection === 'visualizer'" v-model="selectedVisualizer" />
    <LogsDrawer v-if="developerMode" v-model:open="logsOpen" :logs="appLogs" :webviews="appWebviews" :changing-webview-label="changingWebviewLabel" @export="exportLogs" @refresh-webviews="refreshAppWebviews" @toggle-webview="toggleWebviewVisibility" @copied="(count) => showToast(`${count} ${count === 1 ? 'evento copiado' : 'eventos copiados'}`, 'success')" />
   </div>
 </template>
