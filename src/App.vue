<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { type LibraryItem, type LibrarySource, type Playlist, type PlaylistMode } from './models/library';
import type { ImportLocalPathsRequest, LocalImportFileResult, LocalImportProgress, LocalLibraryCatalog, OrphanReport } from './interfaces/library';
import { isCurrentPlayerEndEvent, type NativeSeekIntent, type NativeSeekRequest, type PlayerConnection, type PlayerQueuePanelEvents, type PlayerQueueTrack, type PlayerSnapshot, type VolumeIntent } from './interfaces/player';
import { googleSyncService } from './services/google-sync';
import { exportAppLogs, getAppLogs, getAppWebviews, getYouTubePlaylistDebugState, listenAppLogs, setAppWebviewVisible, writeAppLog, type AppLogEntry, type AppWebviewInfo, type LogLevel } from './services/app-logs';
import { CircleCheck, Heart, LoaderCircle, Pause, Play, Repeat, SkipBack, SkipForward, Volume2, VolumeX } from '@lucide/vue';
import PlaylistDownloadButton from './components/PlaylistDownloadButton.vue';
import { cacheNotice, refreshStalePlaylists, setWifiOnly, signalPlayerBusy, trackMark, useTrackCache, wifiOnly } from './services/track-cache';
import { netState, recheckConnectivity } from './services/connectivity';
import VisualizerCanvas, { type VisualizerKind } from './visualizers/VisualizerCanvas.vue';
import VisualizerControls from './visualizers/VisualizerControls.vue';
import VisualizerPicker from './visualizers/VisualizerPicker.vue';
import PlaylistShuffleButton from './components/PlaylistShuffleButton.vue';
import QueuePanel from './components/QueuePanel.vue';
import PlaylistLoadingOverlay from './components/PlaylistLoadingOverlay.vue';
import AccountMenu from './components/AccountMenu.vue';
import { applyFavorite, favoriteKey, favoritePlaylists, favoritesService, isFavoritesPlaylistId, toFavoriteItem, type FavoriteItem } from './services/favorites';
import LogsDrawer from './components/LogsDrawer.vue';
import LibraryManager from './components/LibraryManager.vue';
import SyncIndicator from './components/SyncIndicator.vue';
import ConnectivityBadge from './components/ConnectivityBadge.vue';
import { playlistProgressPercent, playlistProgressText } from './services/library-sync/sync-status';
import { activationFailureReason } from './services/playback-diagnostics';
import { buildMediaUpdate, isAndroidDevice, onMediaCommand, seekPercent, sendMediaUpdate, type MediaCommandEvent } from './services/media-session';
import { PLAYER_SCRIPTS, PlayerTestRunner, scriptEligibility, type PlayerSample, type PlayerScriptId, type PlayerTestDriver, type PlayerTestReport } from './services/player-test';
import { isAbortError, libraryOrchestrator, setPrefetchPreference, useLibrarySnapshot, YOUTUBE_PROVIDER_ID } from './services/library-sync';
import { isOfflineBlocked, isTrackUnavailable, playableTracks, unavailableLabel, unavailableMessage, unavailableReasonOf } from './services/track-availability';
import { pickCovers, summarizeLibraries, uniqueLocalTracks } from './services/library-manager';
import MusicPickerMenu from './components/MusicPickerMenu.vue';
import TrackArtworkViewer from './components/TrackArtworkViewer.vue';
import PlayerSandboxFrame from './components/PlayerSandboxFrame.vue';
import VisualizerTrackArtwork from './visualizers/VisualizerTrackArtwork.vue';
import { DEFAULT_SERPENT_RESOLUTION } from './visualizers/visualizer-performance';
import { shouldRevealPlaylistTracks } from './services/playlist-loader';
import { firstAllowedIndex, createQueueContext, createQueueMoveIntent, createSelectedTrackQueue, freshShuffledContext, isCurrentPlayerRequest, preparationTargets, nextQueueIndex, nextRepeatMode, queueForRepeatTransition, queueIndexForTrack, sameTrackByTitleAndArtist, type PlayerRequest, type RepeatMode } from './services/player-state';
import { terminalBehaviorForRepeatMode } from './interfaces/player';
import { reconcilePlayerSnapshot, seekSnapshotMatchesIntent, volumeSnapshotMatchesIntent } from './services/player-sync';
import { extractNativePaths, isTauriRuntime, localLibraryService, localPlaybackErrorMessage, localPlaylistToPlaylist, requireNativePaths, selectedDialogPaths, summarizeLocalImport } from './services/local-library';
import { normalizeBridgeError } from './interfaces/bridge';
import { formatSandboxAudioDiagnostic, formatSandboxPlaybackFailure } from './services/player-diagnostic';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
const Serpents3D = defineAsyncComponent(() => import('./visualizers/Serpents3D.vue'));

type Screen = 'home' | 'libraries' | 'playlist';
type UserSettings = { darkMode: boolean; developerMode: boolean; visualizer: VisualizerKind; serpentDensity: number; serpentDetail: number; serpentGlow: number; serpentResolution: number; volume: number; isMuted: boolean; repeatMode: RepeatMode; lastPlaylistId: string | null; visualizerSensitivity: number; visualizerSmoothing: number; visualizerIntensity: number; visualizerMotion: number; mascotBassSensitivity: number; mascotBassDistance: number; bassMinHz: number; bassMaxHz: number; energyMinHz: number; energyMaxHz: number; voiceMinHz: number; voiceMaxHz: number; motionMinHz: number; motionMaxHz: number };

// Playlist downloads (D-019): loads the choice per playlist and follows the cache worker.
useTrackCache();
// Notices from the cache (not enough disk) reach the user as a toast.
watch(cacheNotice, (notice) => { if (notice) showToast(notice.text); });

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

const screen = ref<Screen>('libraries');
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
const playlistLoadById = computed(() => new Map((youtubeSync.value?.playlists ?? []).map((entry) => [entry.id, entry])));
const loadingPlaylistId = computed(() => youtubeSync.value?.playlists.find((entry) => entry.status === 'loading')?.id ?? null);
const fullyLoadedPlaylists = computed(() => new Set((youtubeSync.value?.playlists ?? []).filter((entry) => entry.status === 'complete').map((entry) => entry.id)));
const searchPlaylist = ref<Playlist | null>(null);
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
const isPlaying = ref(false);
const repeatMode = ref<RepeatMode>(savedSettings.repeatMode);
const rememberedPlaylistId = ref<string | null>(savedSettings.lastPlaylistId);
const nativeTrackEnded = ref(false);
const darkMode = ref(savedSettings.darkMode);
const developerMode = ref(savedSettings.developerMode);
const selectedVisualizer = ref<VisualizerKind>(savedSettings.visualizer);
const serpentDensity = ref(savedSettings.serpentDensity);
const serpentDetail = ref(savedSettings.serpentDetail);
const serpentGlow = ref(savedSettings.serpentGlow);
const serpentResolution = ref(savedSettings.serpentResolution);
const settingsOpen = ref(false);
const settingsSection = ref<'general' | 'visualizer' | 'developer'>('general');
const visualizerOpen = ref(false);
const spectrogramOpen = ref(false);
const normalVisualizer = ref<Exclude<VisualizerKind, 'spectrogram'>>(selectedVisualizer.value === 'spectrogram' ? 'mascot' : selectedVisualizer.value);
const audio = ref<HTMLAudioElement>();
const fileInput = ref<HTMLInputElement>();
const folderInput = ref<HTMLInputElement>();
const currentTime = ref(0);
const duration = ref(0);
const visualizerLevels = ref<number[]>([]);
const volume = ref(savedSettings.volume);
const isMuted = ref(savedSettings.isMuted);
const visualizerSensitivity = ref(savedSettings.visualizerSensitivity);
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
const toasts = ref<{ id: number; message: string; tone: 'success' | 'error' }[]>([]);
const appLogs = ref<AppLogEntry[]>([]);
const logsOpen = ref(false);
/** The side menu is a drawer on narrow screens; on the desktop it is always visible and this is unused. */
const navOpen = ref(false);
/** The same 760 px as mobile.css: below it the menu is a modal drawer, above it a fixed column. */
const narrowQuery = typeof window !== 'undefined' && typeof window.matchMedia === 'function' ? window.matchMedia('(max-width: 760px)') : null;
const narrow = ref(narrowQuery?.matches ?? false);
// The TV layout (the header inside the sidebar) is for Android TV only for now. Detected from the device
// (its WebView says so), or forced with the local key vibedeck:layout-mode = tv while testing.
const tvLayout = (() => {
  try {
    if (typeof navigator !== 'undefined' && /Android TV|GoogleTV|AFT[A-Z]/.test(navigator.userAgent)) return true;
    return typeof localStorage !== 'undefined' && localStorage.getItem('vibedeck:layout-mode') === 'tv';
  } catch {
    return false;
  }
})();
if (tvLayout && typeof document !== 'undefined') document.documentElement.classList.add('tv-layout');
function onNarrowChange(event: MediaQueryListEvent) {
  narrow.value = event.matches;
  if (!event.matches) navOpen.value = false;
}
narrowQuery?.addEventListener('change', onNarrowChange);
onBeforeUnmount(() => narrowQuery?.removeEventListener('change', onNarrowChange));
const playerTestReports = ref<Partial<Record<PlayerScriptId, PlayerTestReport>>>({});
const playerTestRunning = ref<PlayerScriptId | null>(null);
let playerTestAbort: AbortController | undefined;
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
const nativePlayerConnection = ref<PlayerConnection>('connecting');
const sandboxPlaybackBusy = ref(false);
const sandboxPlaybackStatus = ref('Player pronto para receber uma solicitação manual.');
const nativeSeekPending = ref<NativeSeekIntent | null>(null);
const transientObjectUrls = new Set<string>();

const localTrackById = computed(() => new Map(localTracks.value.map((track) => [track.id, track])));
const favoriteKeys = computed(() => new Set(favoriteItems.value.map(favoriteKey)));
const playlists = computed<Playlist[]>(() => [
  ...(searchPlaylist.value ? [searchPlaylist.value] : []),
  ...onlinePlaylists.value,
  ...localCatalog.value.playlists.map(localPlaylistToPlaylist),
  { id: 'local', name: 'Todas as locais', source: 'local', mode: playlistModes.value.local, tracks: localTracks.value, allowLocal: playlistModes.value.local !== 'online' },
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
})));
const filteredTracks = computed(() => {
  const normalizedQuery = query.value.trim().toLowerCase();
  return activePlaylist.value.tracks.filter((item) => !normalizedQuery || `${item.title} ${item.artist} ${item.album}`.toLowerCase().includes(normalizedQuery));
});
const activePlaylistLoad = computed(() => playlistLoadById.value.get(activePlaylist.value?.id ?? ''));
const isActivePlaylistLoading = computed(() => activePlaylistLoad.value?.status === 'loading' || activePlaylistLoad.value?.status === 'queued');
const activePlaylistLoadError = computed(() => (activePlaylistLoad.value?.status === 'error' ? activePlaylistLoad.value.error ?? 'Não foi possível carregar as faixas.' : null));
const canRevealActivePlaylistTracks = computed(() => shouldRevealPlaylistTracks(isActivePlaylistLoading.value ? 'loading' : 'complete'));
const progressPercent = computed(() => duration.value > 0 ? (currentTime.value / duration.value) * 100 : 0);
const localLibraryIds = computed(() => new Set(localCatalog.value.playlists.map((playlist) => playlist.id)));
const librarySummaries = computed(() => summarizeLibraries(localCatalog.value));
const favoriteSummaries = computed(() => playlists.value.filter((playlist) => isFavoritesPlaylistId(playlist.id)).map((playlist) => ({ id: playlist.id, name: playlist.name, count: playlist.tracks.length, playable: playableTracks(playlist.tracks).length, covers: pickCovers(playlist.tracks) })));
const youtubeSummary = computed(() => ({ connected: googleConnected.value, playlists: onlinePlaylists.value.length, tracks: onlinePlaylists.value.reduce((total, playlist) => total + playlist.tracks.length, 0), ready: fullyLoadedPlaylists.value.size }));
const sidebarSections = computed(() => [
  { label: 'FAVORITOS', icon: 'heart', gear: false, items: playlists.value.filter((playlist) => isFavoritesPlaylistId(playlist.id)) },
  { label: 'BIBLIOTECAS LOCAIS', icon: '♫︎', gear: false, items: playlists.value.filter((playlist) => playlist.id === 'local' || localLibraryIds.value.has(playlist.id)) },
  { label: 'YOUTUBE MUSIC', icon: '♫︎', gear: true, items: playlists.value.filter((playlist) => !isFavoritesPlaylistId(playlist.id) && playlist.id !== 'local' && !localLibraryIds.value.has(playlist.id)) },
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
  error: entry.status === 'error' ? entry.error ?? 'Não foi possível carregar as faixas.' : null,
})));
const playingPlaylistId = computed(() => (isPlaying.value ? queuePlaylistId.value : null));
const directPlayPlaylistId = ref<string | null>(null);
const playerTestView = computed(() => {
  const playable = activePlaylist.value ? playableTracks(activePlaylist.value.tracks) : [];
  const script = (id: PlayerScriptId) => ({ report: playerTestReports.value[id] ?? null, ...scriptEligibility(id, playable) });
  return { running: playerTestRunning.value, playlist: activePlaylist.value?.name ?? '', scripts: { player: script('player'), local: script('local') } };
});

function showToast(message: string, tone: 'success' | 'error' = 'error') {
  const id = Date.now() + Math.random();
  toasts.value.push({ id, message, tone });
  window.setTimeout(() => { toasts.value = toasts.value.filter((toast) => toast.id !== id); }, 4200);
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
  return { darkMode: true, developerMode: false, visualizer: 'mascot', serpentDensity: 1, serpentDetail: 1, serpentGlow: 1, serpentResolution: DEFAULT_SERPENT_RESOLUTION, volume: 0.8, isMuted: false, repeatMode: 'off', lastPlaylistId: null, visualizerSensitivity: 1, visualizerSmoothing: 0.5, visualizerIntensity: 1, visualizerMotion: 1, mascotBassSensitivity: 1, mascotBassDistance: 1, bassMinHz: 20, bassMaxHz: 250, energyMinHz: 20, energyMaxHz: 16000, voiceMinHz: 180, voiceMaxHz: 3500, motionMinHz: 20, motionMaxHz: 250 };
}

function saveUserSettings() {
  localStorage.setItem(userSettingsKey, JSON.stringify({ darkMode: darkMode.value, developerMode: developerMode.value, visualizer: selectedVisualizer.value, serpentDensity: serpentDensity.value, serpentDetail: serpentDetail.value, serpentGlow: serpentGlow.value, serpentResolution: serpentResolution.value, volume: volume.value, isMuted: isMuted.value, repeatMode: repeatMode.value, lastPlaylistId: rememberedPlaylistId.value, visualizerSensitivity: visualizerSensitivity.value, visualizerSmoothing: visualizerSmoothing.value, visualizerIntensity: visualizerIntensity.value, visualizerMotion: visualizerMotion.value, mascotBassSensitivity: mascotBassSensitivity.value, mascotBassDistance: mascotBassDistance.value, bassMinHz: bassMinHz.value, bassMaxHz: bassMaxHz.value, energyMinHz: energyMinHz.value, energyMaxHz: energyMaxHz.value, voiceMinHz: voiceMinHz.value, voiceMaxHz: voiceMaxHz.value, motionMinHz: motionMinHz.value, motionMaxHz: motionMaxHz.value }));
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
    localLibraryError.value = error instanceof Error ? error.message : 'Não foi possível carregar a biblioteca local.';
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
    showToast('Arquivos locais só podem ser importados em playlists locais ou mistas.');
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
    showToast(`${summary.imported} importada(s), ${summary.duplicates} duplicata(s), ${summary.unsupported} não suportada(s), ${summary.failed} falha(s).`, summary.failed || summary.unsupported ? 'error' : 'success');
  } catch (error) {
    if (generation === localLibraryGeneration) showToast(error instanceof Error ? error.message : 'Não foi possível importar os arquivos locais.');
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
  try { await localLibraryService.cancel(operation.operationId); } catch (error) { showToast(error instanceof Error ? error.message : 'Não foi possível cancelar a importação.'); }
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
    showToast(error instanceof Error ? error.message : 'Não foi possível alterar a visibilidade da WebView.');
  } finally {
    changingWebviewLabel.value = null;
  }
}

async function exportLogs() {
  try {
    const path = await exportAppLogs();
    showToast(`Logs exportados para ${path}`, 'success');
  } catch (error) {
    showToast(error instanceof Error ? error.message : 'Não foi possível exportar os logs.');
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
  const control = document.querySelector<HTMLInputElement>('input[aria-label="Posição da música"]');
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
    if (result.status === 'partial') showToast(`A playlist carregou ${result.loaded} faixas, mas a paginação não confirmou o fim. Tente novamente.`);
  } catch (error) {
    if (isAbortError(error)) return;
    if (activePlaylist.value?.id === playlistId) showToast(error instanceof Error ? error.message : 'Não foi possível carregar todas as faixas da playlist.');
  }
}

async function refreshProviderListing(providerId: string) {
  try {
    await libraryOrchestrator.refreshListing(providerId);
  } catch (error) {
    if (!isAbortError(error)) showToast(error instanceof Error ? error.message : 'Não foi possível atualizar a lista de playlists.');
  }
}

async function retryPlaylistLoad(playlistId: string) {
  const providerId = libraryOrchestrator.providerOf(playlistId);
  if (!providerId) return;
  try {
    await libraryOrchestrator.retry(providerId, playlistId);
  } catch (error) {
    if (!isAbortError(error)) showToast(error instanceof Error ? error.message : 'Não foi possível carregar as faixas da playlist.');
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
  if (isBlocked(item)) { showToast(blockedMessage(item)); if (effectiveReason(item) === 'offline') void recheckConnectivity(); return; }
  const playable = playableNow(playlist.tracks);
  const selectedIndex = playable.findIndex((track) => track.id === item.id);
  if (selectedIndex < 0) return;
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

function updateCurrentTrackHighlight() {
  const current = currentTrack.value;
  document.querySelectorAll<HTMLElement>('.track-row').forEach((row) => {
    const title = row.querySelector<HTMLElement>('.track-info strong')?.textContent ?? '';
    const artist = (row.querySelector<HTMLElement>('.track-info small')?.textContent ?? '').split(' · ')[0];
    const isCurrent = Boolean(current && sameTrackByTitleAndArtist({ title, artist }, current));
    row.classList.toggle('current-track-match', isCurrent);
    row.classList.toggle('current-track-playing', isCurrent && isPlaying.value);
    if (isCurrent) {
      row.setAttribute('aria-current', 'true');
      row.setAttribute('aria-label', `Faixa ${title}, ${isPlaying.value ? 'reproduzindo agora' : 'selecionada, pausada'}`);
    } else {
      row.removeAttribute('aria-current');
      row.removeAttribute('aria-label');
    }
  });
}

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
    showToast(error instanceof Error ? error.message : 'Não foi possível conectar ao YouTube Music.');
  }
}

/** Drops what the account left in the interface. The playlists themselves are cleared by the orchestrator. */
function clearYouTubeUiState() {
  searchPlaylist.value = null;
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
    showToast('Conta Google desconectada.', 'success');
  } catch (error) {
    clearYouTubeUiState();
    const normalized = reportBridgeFailure(error, 'disconnect_youtube_music');
    showToast(normalized.message || 'Não foi possível desconectar a conta Google.');
  }
}

async function restoreGoogleSession() {
  const result = await libraryOrchestrator.restore(YOUTUBE_PROVIDER_ID);
  if (result.error) showToast(result.error);
}

async function searchLibrary() {
  if (!googleConnected.value || !query.value.trim()) return;
  try {
    const tracks = await googleSyncService.searchYouTube(query.value.trim());
    searchPlaylist.value = { id: 'youtube-search', name: `Busca: ${query.value.trim()}`, source: 'online', mode: 'online', tracks, allowLocal: false };
    openPlaylist('youtube-search');
  } catch (error) {
    showToast(error instanceof Error ? error.message : String(error));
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
    showToast(blockedMessage(item));
    // The app may only think the network is down: have the monitor settle it, so the next try works.
    if (effectiveReason(item) === 'offline') void recheckConnectivity();
    return;
  }
  // Downloads step aside while a track loads.
  signalPlayerBusy();
  let visiblePlaylist = activePlaylist.value;
  if (!fromQueue && visiblePlaylist?.id.startsWith('VLPL') && visiblePlaylist.source === 'online' && !fullyLoadedPlaylists.value.has(visiblePlaylist.id)) {
    const playlistId = visiblePlaylist.id;
    const generation = playlistOpenGeneration;
    logUi(`player queue activation waiting for terminal: playlist=${playlistId}, visible=${visiblePlaylist.tracks.length}, terminal=${visiblePlaylist.terminal === true}, cursor=${Boolean(visiblePlaylist.continuation)}, generation=${generation}`);
    await loadAllPlaylistTracks(playlistId, undefined, generation);
    if (activePlaylist.value.id !== playlistId || !fullyLoadedPlaylists.value.has(playlistId)) {
      logUi(`player queue activation blocked: playlist=${playlistId}, visible=${visiblePlaylist.tracks.length}, terminal=${visiblePlaylist.terminal === true}, active=${activePlaylist.value.id}, generation=${generation}`);
      showToast('A playlist ainda não confirmou o fim do carregamento; a reprodução não foi iniciada com uma fila parcial.');
      return;
    }
    visiblePlaylist = activePlaylist.value;
    logUi(`player queue activation resumed: playlist=${playlistId}, visible=${visiblePlaylist.tracks.length}, terminal=${visiblePlaylist.terminal === true}, generation=${generation}`);
  }
  const playlist = fromQueue && queuePlaylistId.value
    ? { id: queuePlaylistId.value, name: 'Fila do player', source: queueSource.value, mode: queueSource.value === 'youtube' || queueSource.value === 'online' ? 'online' as const : 'local' as const, tracks: [...queue.value] }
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
      showToast(error instanceof Error ? error.message : 'Não foi possível resolver o áudio online.');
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
    audio.value.volume = volume.value;
    audio.value.muted = isMuted.value;
    void audio.value.play();
    queueActivationPending.value = false;
  });
}

async function playSandboxVideo(videoId: string) {
  if (sandboxPlaybackBusy.value) return;
  sandboxPlaybackBusy.value = true;
  sandboxPlaybackStatus.value = 'Preparando reprodução nativa...';
  try {
    if (!developerMode.value) throw new Error('developer_mode_required');
    if (!googleConnected.value) throw new Error('youtube_session_required');
    if (!isTauriRuntime()) throw new Error('tauri_runtime_required');
    if (nativePlayerConnection.value !== 'connected') await rehydrateNativePlayer();
    if (nativePlayerConnection.value !== 'connected') throw new Error('native_player_unavailable');
    audio.value?.pause();

    const track: LibraryItem = {
      id: 'player-sandbox-track',
      youtubeId: videoId,
      title: 'Faixa de teste',
      artist: 'YouTube Music',
      album: 'Player sandbox',
      duration: '--:--',
      source: 'youtube',
      accent: '#ff5f55',
    };
    queueGeneration.value += 1;
    queueActivationPending.value = true;
    queuePlaylistId.value = 'player-sandbox';
    queueSource.value = 'youtube';
    queueShuffled.value = false;
    queue.value = [track];
    queueIndex.value = 0;
    const expectedPlayerActivationSequence = playbackActivationSequence + 1;
    let activationFailure: string | null = null;
    await play(track, true, true, undefined, (error) => {
      activationFailure = formatSandboxPlaybackFailure(error);
    });
    if (currentTrack.value?.id === track.id && isPlaying.value) {
      sandboxPlaybackStatus.value = 'Engine nativo iniciado com a primeira resposta; continuação e seek não estão incluídos.';
    } else {
      try {
        const diagnostic = await googleSyncService.getAudioPlaybackDiagnostic();
        if (diagnostic.playerActivationSequence === expectedPlayerActivationSequence
          && (diagnostic.errorCode !== null || diagnostic.outcome === 'error')) {
          sandboxPlaybackStatus.value = formatSandboxAudioDiagnostic(diagnostic, expectedPlayerActivationSequence);
          logUi(`player sandbox native diagnostic: activation=${diagnostic.playerActivationSequence}, stage=${diagnostic.stage}, outcome=${diagnostic.outcome}, errorCode=${diagnostic.errorCode ?? 'none'}, responseBytes=${diagnostic.responseBytes}, mediaBytes=${diagnostic.mediaBytes}, decoderStarted=${diagnostic.decoderStarted}, outputStarted=${diagnostic.outputStarted}`);
        } else if (activationFailure) {
          sandboxPlaybackStatus.value = activationFailure;
          logUi(`player sandbox activation diagnostic: ${activationFailure}`);
        } else {
          sandboxPlaybackStatus.value = formatSandboxAudioDiagnostic(diagnostic, expectedPlayerActivationSequence);
        }
      } catch {
        sandboxPlaybackStatus.value = activationFailure ?? 'Falha nativa; não foi possível consultar o diagnóstico seguro desta ativação.';
      }
    }
  } catch (error) {
    sandboxPlaybackStatus.value = error instanceof Error && error.message === 'youtube_session_required'
      ? 'Conecte a conta do YouTube Music antes de testar.'
      : error instanceof Error && error.message === 'native_player_unavailable'
        ? 'O estado do player nativo ainda não está disponível.'
        : 'Não foi possível iniciar o teste. Consulte a mensagem de erro do aplicativo.';
  } finally {
    sandboxPlaybackBusy.value = false;
  }
}

async function togglePlayback() {
  if (!currentTrack.value) return;
  if (usingNativeAudio.value) {
    if (isPlaying.value) {
       try { await googleSyncService.setAudioPaused(true); isPlaying.value = false; visualizerLevels.value = []; }
      catch (error) { showToast(error instanceof Error ? error.message : 'Não foi possível pausar o áudio.'); }
    } else {
      try { await googleSyncService.setAudioPaused(false); isPlaying.value = true; }
      catch (error) { showToast(error instanceof Error ? error.message : 'Não foi possível retomar o áudio.'); }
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
      showToast(error instanceof Error ? error.message : 'Não foi possível mudar de música.');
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
  if (nextIndex === null && plainNext !== null) showToast('Sem conexão: não há outra música baixada na fila.');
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
    showToast(error instanceof Error ? error.message : 'Não foi possível carregar os favoritos.');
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
    showToast(error instanceof Error ? error.message : 'Não foi possível salvar o favorito.');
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
    else showToast('O seletor nativo não forneceu caminhos. Use arrastar e soltar arquivos ou pastas.');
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
      showToast(error instanceof Error ? error.message : 'Não foi possível buscar a posição da música.');
    }
  }
}
function seek(event: Event) {
  if (!duration.value) return;
  const seconds = (Number((event.target as HTMLInputElement).value) / 100) * duration.value;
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
    void syncNativeVolume().catch((error) => showToast(error instanceof Error ? error.message : 'Não foi possível alterar o volume.'));
  }, 16);
}
function updateVolume() {
  isMuted.value = volume.value === 0;
  nativeVolumePending.value = currentVolumeIntent();
  if (usingNativeAudio.value) {
    scheduleNativeVolumeSync();
  }
  if (audio.value) {
    audio.value.volume = volume.value;
    audio.value.muted = isMuted.value;
  }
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
  if (audio.value) audio.value.muted = isMuted.value;
}
function handleEnded() { moveAfterTrackEnded(); }
function handleAudioError() { isPlaying.value = false; showToast('Não foi possível reproduzir esta faixa online. Consulte o log do VibeDeck.'); }
function formatTime(value: number) { return !Number.isFinite(value) || value <= 0 ? '--:--' : `${Math.floor(value / 60)}:${String(Math.floor(value % 60)).padStart(2, '0')}`; }
function handlePlayerBackgroundClick(event: MouseEvent) {
  const target = event.target as HTMLElement;
  if (target.closest('.player-bar') && !target.closest('button, input')) visualizerOpen.value = !visualizerOpen.value;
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
    showToast(error instanceof Error ? error.message : 'Não foi possível abrir o seletor nativo.');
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
  await mutateLibraries(() => localLibraryService.createLibrary(name), 'Não foi possível criar a biblioteca.', `Biblioteca “${name}” criada.`);
}

async function renameLibrary(id: string, name: string) {
  await mutateLibraries(() => localLibraryService.renameLibrary(id, name), 'Não foi possível renomear a biblioteca.');
}

async function deleteLibrary(id: string) {
  const name = localCatalog.value.playlists.find((library) => library.id === id)?.name ?? 'Biblioteca';
  const wasActive = selectedPlaylistId.value === id;
  const done = await mutateLibraries(() => localLibraryService.deleteLibrary(id), 'Não foi possível excluir a biblioteca.', `“${name}” excluída. Arquivos sem uso podem ser limpos em Fontes.`);
  if (done && wasActive) { selectedPlaylistId.value = 'local'; screen.value = 'libraries'; }
}

async function purgeOrphans() {
  await mutateLibraries(async () => {
    const result = await localLibraryService.purgeOrphans();
    showToast(`${result.removedCount} arquivo(s) apagado(s).`, 'success');
    return result;
  }, 'Não foi possível limpar os arquivos sem uso.');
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
      showToast(loaded?.tracks.length ? 'Nenhuma faixa desta playlist está disponível agora.' : 'Esta playlist ainda não tem faixas para tocar.');
      return;
    }
    if (shuffle && playable.length > 1) shuffleActivePlaylist();
    else await play(playable[0]);
  } catch (error) {
    showToast(error instanceof Error ? error.message : 'Não foi possível tocar a playlist.');
  } finally {
    directPlayPlaylistId.value = null;
  }
}

/** The real player behind the scripted test: every call goes through the same functions the buttons use. */
function createPlayerTestDriver(playlist: Playlist): PlayerTestDriver {
  const tracksNow = () => playlists.value.find((item) => item.id === playlist.id)?.tracks ?? playlist.tracks;
  return {
    playlistName: () => playlist.name,
    playableCount: () => playableTracks(tracksNow()).length,
    async playFirst() {
      selectedPlaylistId.value = playlist.id;
      const first = playableTracks(tracksNow())[0];
      if (first) await play(first, false, true);
    },
    next: () => moveInQueue(1),
    previous: () => moveInQueue(-1),
    seekTo(seconds) {
      if (!duration.value) return;
      seek({ target: { value: String((seconds / duration.value) * 100) } } as unknown as Event);
    },
    togglePause: () => togglePlayback(),
    async setRepeat(mode) {
      for (let attempt = 0; attempt < 3 && repeatMode.value !== mode; attempt += 1) cycleRepeatMode();
      await nativeRepeatSync;
    },
    shuffle: () => shuffleActivePlaylist(),
    async playOtherLibrary() {
      // Same path as clicking a track of another library: the queue is replaced by that library's.
      // A different library means different tracks: "all local" views repeat the same ones, and
      // switching to a track that is already in the queue would not show a library switch at all.
      const here = new Set(tracksNow().map((track) => track.id));
      for (const item of playlists.value) {
        if (item.id === playlist.id || item.source !== 'local' || item.id.startsWith('favorites')) continue;
        const fresh = playableTracks(item.tracks).find((track) => !here.has(track.id));
        if (!fresh) continue;
        selectedPlaylistId.value = item.id;
        await play(fresh, false, true);
        return true;
      }
      return false;
    },
    async sample(): Promise<PlayerSample> {
      let position = currentTime.value;
      if (usingNativeAudio.value) {
        try { position = await googleSyncService.getAudioPosition(); } catch { /* keep the last known position */ }
      }
      return {
        trackId: currentTrack.value?.id ?? null,
        queueIndex: queueIndex.value,
        playing: isPlaying.value,
        pending: queueActivationPending.value,
        position,
        duration: duration.value,
        repeat: repeatMode.value,
      };
    },
    sleep: (ms) => new Promise<void>((resolve) => window.setTimeout(resolve, ms)),
    now: () => performance.now(),
    log: (message) => logUi(message),
  };
}

/** Runs the scripted player test on the playlist that is open, then leaves the player paused with repeat off. */
async function runPlayerTest(script: PlayerScriptId = 'player') {
  if (playerTestRunning.value) return;
  const playlist = activePlaylist.value;
  const eligibility = scriptEligibility(script, playlist ? playableTracks(playlist.tracks) : []);
  if (!playlist || !eligibility.eligible) {
    showToast(eligibility.hint ?? 'Abra uma playlist para rodar o roteiro.');
    return;
  }
  playerTestRunning.value = script;
  playerTestAbort = new AbortController();
  try {
    // Loading the whole playlist is not part of what is being measured.
    if (playlist.source === 'online' && playlist.id.startsWith('VLPL') && !fullyLoadedPlaylists.value.has(playlist.id)) await loadAllPlaylistTracks(playlist.id);
    const runner = new PlayerTestRunner(createPlayerTestDriver(playlists.value.find((item) => item.id === playlist.id) ?? playlist), {}, PLAYER_SCRIPTS[script]);
    runner.onUpdate((report) => { playerTestReports.value = { ...playerTestReports.value, [script]: report }; });
    await runner.run(playerTestAbort.signal);
  } catch (error) {
    showToast(error instanceof Error ? error.message : 'O roteiro de testes falhou.');
  } finally {
    playerTestRunning.value = null;
    playerTestAbort = undefined;
    try {
      if (isPlaying.value) await togglePlayback();
      for (let attempt = 0; attempt < 3 && repeatMode.value !== 'off'; attempt += 1) cycleRepeatMode();
    } catch {
      // The player stays as it is; the report is already published.
    }
  }
}

function hubImportFiles(libraryId: string | null) {
  void openNativePicker(false, { libraryId });
}

function hubImportFolder(libraryId: string | null, subfoldersAsLibraries: boolean) {
  void openNativePicker(true, { libraryId, subfoldersAsLibraries });
}

function handlePickerSelection(directory: boolean) { void openNativePicker(directory); }
function sourceLabel(source: LibrarySource | PlaylistMode) { return source === 'local' ? 'Local' : source === 'youtube' ? 'YouTube Music' : source === 'online' ? 'Online' : 'Misto'; }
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

onMounted(async () => {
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
        if (event.payload?.kind === 'all-blocked') showToast('Sem conexão: não há outra música baixada na fila.');
        else if (event.payload?.kind === 'skipped-unplayable') showToast('Uma música indisponível foi pulada.');
        else if (event.payload?.kind === 'advance-failed') {
          const reason = event.payload.reason ?? '';
          showToast(reason === 'youtube_offline' ? 'Sem conexão: a próxima música não está baixada.' : 'Não foi possível iniciar a próxima música.');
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
        showToast(error instanceof Error ? error.message : 'O drop nativo não forneceu um caminho utilizável.');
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
    const control = document.querySelector<HTMLInputElement>('input[aria-label="Posição da música"]');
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
    updateCurrentTrackHighlight();
  });
});
watch([currentTrack, isPlaying, filteredTracks], () => void nextTick(updateCurrentTrackHighlight));
watch([darkMode, developerMode, selectedVisualizer, serpentDensity, serpentDetail, serpentGlow, serpentResolution, volume, isMuted, repeatMode, rememberedPlaylistId, visualizerSensitivity, visualizerSmoothing, visualizerIntensity, visualizerMotion, mascotBassSensitivity, mascotBassDistance, bassMinHz, bassMaxHz, energyMinHz, energyMaxHz, voiceMinHz, voiceMaxHz, motionMinHz, motionMaxHz], saveUserSettings);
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
    <aside :class="['sidebar', { open: navOpen }]" :role="narrow ? 'dialog' : undefined" :aria-modal="narrow && navOpen ? 'true' : undefined" :aria-label="narrow ? 'Menu principal' : undefined" :inert="narrow && !navOpen ? true : undefined" @click="closeDrawerOnNavigate" @keydown.esc="navOpen = false">
       <div class="brand"><img class="brand-logo" src="/vibedeck-logo.png" alt="VibeDeck" /></div>
      <div class="sidebar-header-slot"></div>
      <nav class="main-nav" aria-label="Navegacao principal"><button :class="['nav-item', { active: screen === 'home' }]" @click="screen = 'home'"><span>⌂</span> Inicio</button><button :class="['nav-item', { active: screen === 'libraries' }]" @click="screen = 'libraries'"><span>▱</span> Fontes</button></nav>
      <div v-for="section in sidebarSections" v-show="section.items.length" :key="section.label" class="playlist-section"><div class="section-label">{{ section.label }}</div><button v-for="playlist in section.items" :key="playlist.id" :class="['playlist-item', { active: screen === 'playlist' && selectedPlaylistId === playlist.id, 'drop-target-item': dropTarget === playlist.id }]" @click="openPlaylist(playlist.id)" @dragenter.prevent="dropTarget = playlist.id" @dragover.prevent="dropTarget = playlist.id" @dragleave.prevent="dropTarget = null" @drop.prevent="handleDrop($event, playlist.id)"><span><Heart v-if="section.icon === 'heart'" :size="14" :stroke-width="2" fill="currentColor" style="color: #ff6b6b" aria-hidden="true" /><template v-else>{{ section.icon }}</template></span>{{ playlist.name }}<span v-if="section.gear" class="playlist-gear" aria-label="Configurar playlist" @click.stop="openPlaylistSettings(playlist)">⚙</span></button></div>
      <div class="sidebar-footer"><button class="nav-item drawer-only" type="button" @click="settingsOpen = true; navOpen = false"><span>⚙</span> Configurações</button><button v-if="developerMode" class="nav-item drawer-only" type="button" @click="navOpen = false; openLogs()"><span>≣</span> Logs</button></div>
    </aside>
    <div v-if="navOpen" class="nav-backdrop" aria-hidden="true" @click="navOpen = false"></div>

      <main class="content" :inert="narrow && navOpen ? true : undefined"><Teleport to=".sidebar-header-slot" :disabled="!tvLayout"><header class="topbar"><button class="nav-toggle" type="button" aria-label="Abrir menu" :aria-expanded="navOpen" @click="navOpen = !navOpen">☰</button><label class="search-box"><span>⌕</span><input v-model="query" :placeholder="screen === 'playlist' ? 'Buscar nesta playlist' : 'Buscar em suas bibliotecas'" @keydown.enter="searchLibrary" /></label><button v-if="developerMode" class="settings header-settings header-logs" @click="openLogs" aria-label="Logs">≣<span class="btn-label"> Logs</span></button><button class="settings header-settings" @click="settingsOpen = true" aria-label="Configurações">⚙<span class="btn-label"> Configurações</span></button><ConnectivityBadge /><SyncIndicator :snapshot="sync" @connect="void syncGoogle()" @refresh="void refreshProviderListing($event)" @retry="void retryPlaylistLoad($event)" @prefetch="setPrefetchPreference" /><AccountMenu :connected="googleConnected" @connect="void syncGoogle()" @disconnect="void disconnectGoogle()" /></header></Teleport>
      <template v-if="screen === 'libraries'">
        <section class="hero"><div><p class="eyebrow">SEU ACERVO</p><h1>Fontes</h1><p class="hero-copy">Gerencie bibliotecas locais, favoritos e a conta do YouTube Music.</p></div><div class="hero-orbit"><span></span><span></span><span></span></div></section>
        
      </template>
       <template v-else-if="screen === 'playlist'">
        <section class="hero hero-playlist"><div><p class="eyebrow">PLAYLIST {{ sourceLabel(activePlaylist.source).toUpperCase() }}</p><h1>{{ activePlaylist.name }}</h1><p class="hero-copy">{{ isActivePlaylistLoading ? 'Carregando faixas do YouTube Music...' : activePlaylist.tracks.length ? `${activePlaylist.tracks.length} faixas nesta fila.` : 'Esta playlist ainda está vazia.' }}</p><div v-if="activeLocalLibrary" class="hero-actions"><button type="button" @click="hubImportFiles(activeLocalLibrary.id)">Importar arquivos</button><button type="button" @click="libraryManager?.openFolderImport(activeLocalLibrary.id)">Importar pasta</button><button type="button" @click="libraryManager?.openRename(activeLocalLibrary.id)">Renomear</button><button type="button" class="danger" @click="libraryManager?.openDelete(activeLocalLibrary.id)">Excluir</button></div></div><div class="hero-orbit"><span></span><span></span><span></span></div></section>
          <div v-if="localLibraryLoading && activePlaylist.source === 'local'" class="empty-state playlist-loading" role="status" aria-live="polite"><span class="loading-spinner" aria-hidden="true"></span><strong>Carregando biblioteca local</strong><span>Consultando o catálogo nativo...</span></div>
          <div v-else-if="localLibraryError && activePlaylist.source === 'local'" class="empty-state local-library-error" role="alert"><strong>Biblioteca local indisponível</strong><span>{{ localLibraryError }}</span><button @click="loadLocalLibrary">Tentar novamente</button></div>
          <div v-if="activePlaylistLoadError" class="empty-state local-library-error" role="alert"><strong>Não foi possível carregar as faixas</strong><span>{{ activePlaylistLoadError }}</span><button @click="retryPlaylistLoad(activePlaylist.id)">Tentar novamente</button></div>
          <div v-if="isActivePlaylistLoading" class="empty-state playlist-loading" role="status" aria-live="polite"><span class="loading-spinner" aria-hidden="true"></span><strong>Carregando {{ activePlaylist.name }}</strong><span>Buscando as faixas no YouTube Music...</span></div>
          <div v-if="localImport" class="local-import-status" role="status" aria-live="polite"><strong>{{ localImport.cancelled ? 'Cancelando importação...' : 'Importando arquivos locais' }}</strong><span>{{ localImport.processed }} de {{ localImport.total }} processados{{ localImport.currentPath ? ` · ${localImport.currentPath}` : '' }}</span><progress :max="Math.max(localImport.total, 1)" :value="localImport.processed"></progress><button :disabled="localImport.cancelled" @click="cancelLocalImport">Cancelar</button><small v-if="localImport.files.length">{{ summarizeImport(localImport.files).imported }} importada(s) · {{ summarizeImport(localImport.files).duplicates }} duplicata(s) · {{ summarizeImport(localImport.files).unsupported }} não suportada(s) · {{ summarizeImport(localImport.files).failed }} falha(s)</small></div>
           <Serpents3D v-if="selectedVisualizer === 'serpents'" class="playlist-visualizer" :levels="visualizerLevels" :active="isPlaying" :has-track="Boolean(currentTrack)" :density="serpentDensity" :detail="serpentDetail" :glow="serpentGlow" :resolution="serpentResolution" :sensitivity="visualizerSensitivity" :smoothing="visualizerSmoothing" :intensity="visualizerIntensity" :motion="visualizerMotion" />
           <VisualizerCanvas v-else class="playlist-visualizer" :kind="selectedVisualizer" :levels="visualizerLevels" :active="isPlaying" :has-track="Boolean(currentTrack)" :serpent-density="serpentDensity" :serpent-detail="serpentDetail" :serpent-glow="serpentGlow" :sensitivity="visualizerSensitivity" :smoothing="visualizerSmoothing" :intensity="visualizerIntensity" :motion="visualizerMotion" :bass-sensitivity="mascotBassSensitivity" :bass-distance="mascotBassDistance" :bass-min-hz="bassMinHz" :bass-max-hz="bassMaxHz" :energy-min-hz="energyMinHz" :energy-max-hz="energyMaxHz" :voice-min-hz="voiceMinHz" :voice-max-hz="voiceMaxHz" :motion-min-hz="motionMinHz" :motion-max-hz="motionMaxHz" compact />
          <section class="library-section"><div class="section-heading"><div><p class="eyebrow">FAIXAS · {{ sourceLabel(activePlaylist.mode) }}</p><h2>{{ query ? 'Resultados da busca' : activePlaylist.name }}</h2></div><div class="heading-actions"><PlaylistDownloadButton v-if="activePlaylist.mode !== 'local' && activePlaylist.id !== 'favorites-local'" :playlist="activePlaylist" /><button v-if="!isFavoritesPlaylistId(activePlaylist.id)" class="heading-gear" aria-label="Configurar playlist" @click="openPlaylistSettings(activePlaylist)">⚙</button></div></div><div class="track-list" @dragenter.prevent="dropTarget = activePlaylist.id" @dragover.prevent="dropTarget = activePlaylist.id" @dragleave.prevent="dropTarget = null" @drop.prevent="handleDrop($event)"><div v-for="(item, index) in filteredTracks" :key="`${item.id}-${index}`" :class="['track-row', { 'track-unavailable': isBlocked(item) }]" :aria-disabled="isBlocked(item) || undefined" :title="isBlocked(item) ? blockedMessage(item) : undefined" role="button" tabindex="0" @click="play(item, false, false, activePlaylist.tracks.indexOf(item))" @keydown.enter="play(item, false, false, activePlaylist.tracks.indexOf(item))" @keydown.space.prevent="play(item, false, false, activePlaylist.tracks.indexOf(item))"><span class="track-index">{{ currentTrack?.id === item.id && isPlaying ? '▶' : String(index + 1).padStart(2, '0') }}</span><span v-if="effectiveReason(item) === 'removed'" class="cover cover-removed" role="img" aria-label="Indisponível" title="Saiu do YouTube Music">!</span><button v-else-if="item.coverUrl" class="cover cover-button" type="button" :aria-label="`Abrir capa de ${item.title}`" @click.stop="openArtwork(item, $event)" @keydown.stop><img :src="item.coverUrl" alt="" draggable="false" /></button><span v-else class="cover cover-fallback" :style="{ background: item.accent }" aria-hidden="true">{{ item.title.slice(0, 1) }}</span><span class="track-info"><strong :class="{ 'title-removed': effectiveReason(item) === 'removed' }">{{ item.title }}<span v-if="trackMark(item) !== 'none'" :class="['saved-badge', trackMark(item)]" role="img" :aria-label="trackMark(item) === 'saved' ? 'Baixada neste dispositivo' : 'Baixando'" :title="trackMark(item) === 'saved' ? 'Baixada neste dispositivo' : 'Baixando'"><CircleCheck v-if="trackMark(item) === 'saved'" :size="13" :stroke-width="2.2" aria-hidden="true" /><LoaderCircle v-else :size="13" :stroke-width="2.2" aria-hidden="true" /></span></strong><em v-if="isBlocked(item)" class="unavailable-badge">{{ unavailableLabel(effectiveReason(item)) }}</em><small>{{ item.artist }} · {{ item.album }}</small></span><span :class="['origin-badge', item.source]"><i></i>{{ sourceLabel(item.source) }}</span><button v-if="effectiveReason(item) !== 'removed'" class="favorite-button" :aria-label="isFavorite(item) ? 'Remover dos favoritos' : 'Adicionar aos favoritos'" @click.stop="toggleFavorite(item)">{{ isFavorite(item) ? '♥︎' : '♡︎' }}</button><span v-else class="favorite-button favorite-placeholder" aria-hidden="true"></span><span class="duration">{{ item.durationSeconds ? formatTime(item.durationSeconds) : item.duration }}</span></div><div v-if="!filteredTracks.length" class="empty-state"><strong>Playlist vazia</strong><span>{{ activePlaylist.allowLocal ? 'Use a área abaixo para adicionar músicas locais.' : 'Não há faixas para mostrar aqui.' }}</span></div><MusicPickerMenu v-if="activePlaylist.allowLocal" :class="{ 'drop-target': dropTarget === activePlaylist.id }" @select="handlePickerSelection" /></div></section>
      </template>
      <section v-else class="hero home-hero"><div><p class="eyebrow">VIBEDECK</p><h1>Seu som, do seu jeito.</h1><p class="hero-copy">Abra uma playlist na lateral para começar.</p></div></section>
       <LibraryManager ref="libraryManager" :hub="screen === 'libraries'" :libraries="librarySummaries" :favorites="favoriteSummaries" :youtube="youtubeSummary" :youtube-playlists="youtubePlaylistSummaries" :orphans="orphanReport" :busy="libraryBusy" :playing-playlist-id="playingPlaylistId" :busy-playlist-id="directPlayPlaylistId" @open="openPlaylist" @play="playPlaylistDirect($event)" @shuffle="playPlaylistDirect($event, true)" @retry="retryPlaylistLoad($event)" @create="createLibrary" @rename="renameLibrary" @delete="deleteLibrary" @import-files="hubImportFiles" @import-folder="hubImportFolder" @purge="purgeOrphans" @connect="void syncGoogle()" @disconnect="void disconnectGoogle()" />
       <button v-if="currentTrack" class="repeat-control" :class="repeatMode" :title="repeatMode === 'off' ? 'Sem repetição' : repeatMode === 'playlist' ? 'Repetir playlist' : 'Repetir faixa'" @click="cycleRepeatMode"><Repeat :size="16" :stroke-width="1.8" /><span v-if="repeatMode === 'track'" class="repeat-badge">1</span></button></main>

     <footer class="player-bar" :inert="narrow && navOpen ? true : undefined"><div class="now-playing"><span class="mini-cover" :style="{ background: currentTrack?.coverUrl ? '#b9f36b' : currentTrack?.accent || '#2a2f3a' }"><img v-if="currentTrack?.coverUrl" :src="currentTrack.coverUrl" alt="" /><template v-else>{{ currentTrack?.title.slice(0, 1) || '♪' }}</template></span><div><strong>{{ currentTrack?.title || 'Nenhuma música selecionada' }}</strong><small>{{ currentTrack?.artist || 'Abra uma playlist para começar' }}</small></div><button :disabled="!currentTrack" :aria-label="currentTrack && isFavorite(currentTrack) ? 'Remover dos favoritos' : 'Adicionar aos favoritos'" @click="currentTrack && toggleFavorite(currentTrack)"><Heart :size="17" :stroke-width="1.8" :fill="currentTrack && isFavorite(currentTrack) ? 'currentColor' : 'none'" /></button></div><div class="player-controls"><div class="control-buttons"><button :disabled="!currentTrack" aria-label="Faixa anterior" @click="moveInQueue(-1)"><SkipBack :size="19" :stroke-width="1.8" /></button><button class="play-button" :disabled="!currentTrack" :aria-label="isPlaying ? 'Pausar' : 'Reproduzir'" @click="togglePlayback"><Pause v-if="isPlaying" :size="18" :stroke-width="2.2" /><Play v-else :size="18" :stroke-width="0" fill="currentColor" /></button><button :disabled="!currentTrack" aria-label="Próxima faixa" @click="moveInQueue(1)"><SkipForward :size="19" :stroke-width="1.8" /></button></div><div class="progress"><input aria-label="Posição da música" :aria-valuetext="`${formatTime(currentTime)} de ${formatTime(duration)}`" type="range" min="0" max="100" :value="progressPercent" :disabled="!currentTrack || usingNativeAudio" :title="usingNativeAudio ? 'Seek nativo ainda não está disponível' : undefined" @input="seek" /></div><div class="time-label"><span>{{ formatTime(currentTime) }}</span><span>{{ formatTime(duration) }}</span></div></div><div class="player-tools"><span class="player-origin"><i :class="currentTrack?.source || 'local'"></i>{{ currentTrack ? sourceLabel(currentTrack.source) : 'Local' }}</span><button class="mute-button" :disabled="!currentTrack" :aria-label="isMuted ? 'Ativar som' : 'Silenciar'" @click="toggleMute"><VolumeX v-if="isMuted" :size="18" :stroke-width="1.8" /><Volume2 v-else :size="18" :stroke-width="1.8" /></button><input v-model.number="volume" aria-label="Volume" class="volume-control" type="range" min="0" max="1" step="0.01" @input="updateVolume" /></div></footer>
     <div class="toast-stack" aria-live="polite"><div v-for="toast in toasts" :key="toast.id" :class="['toast', toast.tone]">{{ toast.message }}</div></div>
       <input ref="fileInput" class="hidden-input" type="file" accept="audio/*" multiple @change="importFromInput" />
       <input ref="folderInput" class="hidden-input" type="file" accept="audio/*" webkitdirectory multiple @change="importFromInput" />
<audio ref="audio" @loadedmetadata="handleMetadata" @ended="handleEnded" @timeupdate="handleTimeUpdate" @error="handleAudioError" />
       <Transition name="visualizer-drawer"><div v-if="visualizerOpen" class="visualizer-drawer"><section class="visualizer-drawer-content"><div class="visualizer-drawer-heading"><div><p class="eyebrow">VISUALIZADOR</p><h2>{{ currentTrack?.title || 'VibeDeck' }}</h2><small>{{ currentTrack?.artist || 'Selecione uma faixa para começar' }}</small></div><button class="visualizer-close" type="button" aria-label="Fechar visualizador" @click="visualizerOpen = false">×</button></div><VisualizerControls v-model:sensitivity="visualizerSensitivity" v-model:smoothing="visualizerSmoothing" v-model:intensity="visualizerIntensity" v-model:motion="visualizerMotion" v-model:bass-sensitivity="mascotBassSensitivity" v-model:bass-distance="mascotBassDistance" v-model:bass-min-hz="bassMinHz" v-model:bass-max-hz="bassMaxHz" v-model:energy-min-hz="energyMinHz" v-model:energy-max-hz="energyMaxHz" v-model:voice-min-hz="voiceMinHz" v-model:voice-max-hz="voiceMaxHz" v-model:motion-min-hz="motionMinHz" v-model:motion-max-hz="motionMaxHz" :kind="selectedVisualizer" :visible="developerMode" /><Serpents3D v-if="selectedVisualizer === 'serpents'" :levels="visualizerLevels" :active="isPlaying" :density="serpentDensity" :detail="serpentDetail" :glow="serpentGlow" :resolution="serpentResolution" :sensitivity="visualizerSensitivity" :smoothing="visualizerSmoothing" :intensity="visualizerIntensity" :motion="visualizerMotion" /><VisualizerCanvas v-else :kind="selectedVisualizer" :levels="visualizerLevels" :active="isPlaying" :serpent-density="serpentDensity" :serpent-detail="serpentDetail" :serpent-glow="serpentGlow" :sensitivity="visualizerSensitivity" :smoothing="visualizerSmoothing" :intensity="visualizerIntensity" :motion="visualizerMotion" :bass-sensitivity="mascotBassSensitivity" :bass-distance="mascotBassDistance" :bass-min-hz="bassMinHz" :bass-max-hz="bassMaxHz" :energy-min-hz="energyMinHz" :energy-max-hz="energyMaxHz" :voice-min-hz="voiceMinHz" :voice-max-hz="voiceMaxHz" :motion-min-hz="motionMinHz" :motion-max-hz="motionMaxHz" /><div v-if="!isPlaying" class="visualizer-drawer-status">Dê play para ativar o movimento</div></section></div></Transition>
     <div v-if="settingsOpen" class="settings-overlay" @click.self="settingsOpen = false"><section class="settings-panel settings-shell" role="dialog" aria-modal="true" aria-label="Preferências" @keydown.esc="settingsOpen = false"><button class="close-settings" type="button" aria-label="Fechar preferências" @click="settingsOpen = false">×</button><aside class="settings-nav"><p class="eyebrow">PREFERÊNCIAS</p><h2>Configurações</h2><button :class="{ selected: settingsSection === 'general' }" @click="settingsSection = 'general'">Geral<small>Tema e comportamento</small></button><button :class="{ selected: settingsSection === 'visualizer' }" @click="settingsSection = 'visualizer'">Visualizador<small>Estilo e qualidade</small></button><button :class="{ selected: settingsSection === 'developer' }" @click="settingsSection = 'developer'">Desenvolvedor<small>Ferramentas internas</small></button></aside><div class="settings-content"><template v-if="settingsSection === 'general'"><p class="eyebrow">GERAL</p><h2>Aparência e comportamento</h2><label class="setting-row"><span><strong>Tema</strong><small>Escolha a aparência do VibeDeck.</small></span><span class="theme-switch"><button :class="{ selected: darkMode }" @click="darkMode = true">Escuro</button><button :class="{ selected: !darkMode }" @click="darkMode = false">Claro</button></span></label><label v-if="isAndroidDevice()" class="setting-row"><span><strong>Baixar só no Wi-Fi</strong><small>Os downloads esperam quando você estiver em dados móveis ou em uma rede com limite de uso.</small></span><span class="switch-control"><input type="checkbox" :checked="wifiOnly" @change="setWifiOnly(($event.target as HTMLInputElement).checked)" /><i></i></span></label></template><template v-else-if="settingsSection === 'developer'"><p class="eyebrow">DESENVOLVEDOR</p><h2>Ferramentas internas</h2><label class="setting-row"><span><strong>Modo desenvolvedor</strong><small>Exibe ferramentas internas, como o painel de logs em tempo real.</small></span><span class="switch-control"><input type="checkbox" :checked="developerMode" @change="setDeveloperMode(($event.target as HTMLInputElement).checked)" /><i></i></span></label><PlayerSandboxFrame v-if="developerMode" :connected="googleConnected && nativePlayerConnection === 'connected'" :busy="sandboxPlaybackBusy" :status="sandboxPlaybackStatus" @play="playSandboxVideo" /></template><template v-else><p class="eyebrow">VISUALIZADOR</p><h2>Escolha como o som aparece</h2><div class="visualizer-options"><button :class="{ selected: selectedVisualizer === 'mascot' }" @click="setVisualizer('mascot')"><span class="visualizer-preview mascot-preview"><VisualizerCanvas kind="mascot" compact /></span><span class="visualizer-card-title"><b>Mascote</b><em>2D</em></span><small>Órbitas e partículas</small></button><button :class="{ selected: selectedVisualizer === 'bars' }" @click="setVisualizer('bars')"><span class="visualizer-preview"><VisualizerCanvas kind="bars" compact /></span><span class="visualizer-card-title"><b>Barras</b><em>2D</em></span><small>Espectro minimalista</small></button><button :class="{ selected: selectedVisualizer === 'serpents' }" @click="setVisualizer('serpents')"><span class="visualizer-preview serpents-preview"><Serpents3D :density="serpentDensity" :detail="serpentDetail" :glow="serpentGlow" :resolution="serpentResolution" compact /></span><span class="visualizer-card-title"><b>Serpentes</b><em>3D</em></span><small>Escamas, volume e bloom</small></button></div><div v-if="selectedVisualizer === 'serpents'" class="serpent-controls"><label><span>Densidade <b>{{ serpentDensity.toFixed(1) }}</b></span><input v-model.number="serpentDensity" type="range" min="0.6" max="1.6" step="0.1" /></label><label><span>Detalhe das escamas <b>{{ serpentDetail.toFixed(1) }}</b></span><input v-model.number="serpentDetail" type="range" min="0.6" max="1.8" step="0.1" /></label><label><span>Glow vermelho <b>{{ serpentGlow.toFixed(1) }}</b></span><input v-model.number="serpentGlow" type="range" min="0" max="1.8" step="0.1" /></label><label><span>Resolução 3D <b>{{ serpentResolution.toFixed(1) }}x</b></span><input v-model.number="serpentResolution" type="range" min="0.5" max="2" step="0.1" /></label></div></template></div></section></div><div v-if="playlistSettingsOpen" class="settings-overlay" @click.self="playlistSettingsOpen = false"><section class="settings-panel"><button class="close-settings" @click="playlistSettingsOpen = false">×</button><p class="eyebrow">PLAYLIST</p><h2>Configurar playlist</h2><p class="settings-description">Defina quais tipos de música podem entrar nesta playlist.</p><div class="playlist-mode-options"><label v-for="mode in (['local', 'online', 'mixed'] as PlaylistMode[])" :key="mode" :class="['mode-option', { selected: playlistSettingsMode === mode }]" @click="playlistSettingsMode = mode"><input v-model="playlistSettingsMode" type="radio" :value="mode" /><span><strong>{{ mode === 'local' ? 'Somente local' : mode === 'online' ? 'Somente online' : 'Online e local' }}</strong><small>{{ mode === 'local' ? 'Aceita arquivos deste dispositivo.' : mode === 'online' ? 'Aceita apenas faixas sincronizadas.' : 'Mistura as duas bibliotecas.' }}</small></span></label></div><button class="save-settings" @click="savePlaylistSettings">Salvar configuração</button></section></div>
     <PlaylistShuffleButton v-if="screen === 'playlist' && activePlaylist?.tracks.length" />
      <QueuePanel v-model:open="queuePanelOpen" :tracks="queuePanelTracks" :current-track-id="queueMarkTrackId" :current-track-index="queueMarkIndex" :is-playing="isPlaying" @select-track="playQueueTrack" />
     <PlaylistLoadingOverlay v-if="isActivePlaylistLoading" />
    <VisualizerTrackArtwork v-if="visualizerOpen" :track="currentTrack" /><TrackArtworkViewer :track="artworkViewerTrack" :origin="artworkViewerOrigin" @close="artworkViewerTrack = null" />
    <VisualizerPicker v-if="settingsOpen && settingsSection === 'visualizer'" v-model="selectedVisualizer" />
    <LogsDrawer v-if="developerMode" v-model:open="logsOpen" :logs="appLogs" :webviews="appWebviews" :changing-webview-label="changingWebviewLabel" :player-test="playerTestView" @run-player-test="(script) => void runPlayerTest(script)" @cancel-player-test="playerTestAbort?.abort()" @export="exportLogs" @refresh-webviews="refreshAppWebviews" @toggle-webview="toggleWebviewVisibility" @copied="(count) => showToast(`${count} ${count === 1 ? 'evento copiado' : 'eventos copiados'}`, 'success')" />
   </div>
 </template>
