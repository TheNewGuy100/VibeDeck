/**
 * The interface's end of the track cache (D-019). The worker in Rust owns the truth: which playlists
 * download, their track lists (read from the playlist catalog) and the files. This only asks
 * (turn a playlist on or off), mirrors the state it is told, and, at start, has the library
 * orchestrator re-read the playlists whose listing is old so the worker can reconcile with the cloud.
 *
 * Only ids, states and numbers cross to the native side.
 */
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { onBeforeUnmount, onMounted, reactive, ref } from 'vue';
import type { LibraryItem } from '../models/library';

export type CacheState = 'queued' | 'downloading' | 'complete' | 'failed';
export type TrackMark = 'saved' | 'downloading' | 'none';

export interface CacheEntry {
  videoId: string;
  itag?: number | null;
  clen?: number | null;
  bytes: number;
  state: CacheState;
  holders: string[];
}

export interface CacheEvent {
  kind: 'progress' | 'done' | 'failed' | 'changed' | 'no-space';
  videoId: string;
  bytes: number;
  total: number;
}

/** A notice for the user from the cache (not enough disk, ...). The app shows it as a toast. */
export const cacheNotice = ref<{ id: number; text: string } | null>(null);
let noticeCounter = 0;

function announce(text: string): void {
  noticeCounter += 1;
  cacheNotice.value = { id: noticeCounter, text };
}

/** A byte count the way people read it ("2,0 GB"). */
export function formatBytes(bytes: number): string {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = Math.max(0, bytes);
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return unit === 0 ? `${Math.round(value)} B` : `${value.toFixed(1).replace('.', ',')} ${units[unit]}`;
}

export function noSpaceMessage(neededBytes: number, freeBytes: number, turningOn: boolean): string {
  const figures = `precisa de cerca de ${formatBytes(neededBytes)} e há ${formatBytes(freeBytes)} livres`;
  return turningOn
    ? `Sem espaço para baixar esta playlist: ${figures}. O app deixa 1 GB livre para o sistema.`
    : `O disco está cheio demais para continuar baixando (${figures}). Os downloads retomam quando houver espaço.`;
}

/** A listing older than this is read again when the app starts. */
export const LISTING_MAX_AGE_SECONDS = 6 * 60 * 60;
/**
 * A listing read before this moment did not know the "removed from YouTube Music" mark (the grey-out
 * policy of a row), so it is read again once, whatever its age. Raise it when the stored track
 * data gains something that only a fresh read can fill in.
 */
export const LISTING_FORMAT_SINCE_SECONDS = 1794083400;

/** The playlists whose tracks are kept on this device (mirror of what the worker reports). */
export const enabledPlaylists = ref<Set<string>>(new Set());
/** When each of them was last reconciled with its listing (unix seconds, 0 = never). */
export const listedAt = ref<Map<string, number>>(new Map());
/** What the worker reported for each track, by YouTube id. */
export const cacheEntries = reactive(new Map<string, CacheEntry>());

/** The YouTube ids of a track list: unique, in order. Local files are never cached. */
export function youtubeVideoIds(tracks: readonly Pick<LibraryItem, 'source' | 'youtubeId' | 'unavailableReason'>[]): string[] {
  const seen = new Set<string>();
  for (const track of tracks) {
    // A track YouTube Music removed cannot be saved: it is not part of what is wanted.
    if (track.source === 'youtube' && track.youtubeId && track.unavailableReason !== 'removed') seen.add(track.youtubeId);
  }
  return [...seen];
}

export interface DownloadReport {
  /** Tracks the playlist wants saved (YouTube tracks that still exist). */
  total: number;
  saved: number;
  /** Waiting or being downloaded. */
  pending: number;
  /** The last attempt failed (the worker retries when the playlist is read again). */
  failed: number;
  /** Tracks YouTube Music removed: listed, never downloaded. */
  removed: number;
}

/** The state of a playlist's downloads, counted once per track. */
export function downloadReport(tracks: readonly Pick<LibraryItem, 'source' | 'youtubeId' | 'unavailableReason'>[], entries: ReadonlyMap<string, CacheEntry> = cacheEntries): DownloadReport {
  const wanted = youtubeVideoIds(tracks);
  const report: DownloadReport = { total: wanted.length, saved: 0, pending: 0, failed: 0, removed: 0 };
  for (const id of wanted) {
    const state = entries.get(id)?.state;
    if (state === 'complete') report.saved += 1;
    else if (state === 'failed') report.failed += 1;
    else report.pending += 1;
  }
  const gone = new Set<string>();
  for (const track of tracks) {
    if (track.source === 'youtube' && track.youtubeId && track.unavailableReason === 'removed') gone.add(track.youtubeId);
  }
  report.removed = gone.size;
  return report;
}

/** The short line shown next to the playlist tools while downloads are on. */
export function reportText(report: DownloadReport): string {
  const parts: string[] = [];
  if (report.pending === 0 && report.failed === 0) parts.push(`${report.saved} baixadas`);
  else parts.push(`Baixando ${report.saved}/${report.total}`);
  if (report.failed > 0) parts.push(report.failed === 1 ? '1 com erro' : `${report.failed} com erro`);
  if (report.removed > 0) parts.push(report.removed === 1 ? '1 indisponível' : `${report.removed} indisponíveis`);
  return parts.join(' · ');
}

/** How a track shows in a list: saved, on its way, or nothing. */
export function markOf(entry: Pick<CacheEntry, 'state'> | undefined): TrackMark {
  if (!entry) return 'none';
  if (entry.state === 'complete') return 'saved';
  if (entry.state === 'queued' || entry.state === 'downloading') return 'downloading';
  return 'none';
}

export function trackMark(track: Pick<LibraryItem, 'source' | 'youtubeId'>, entries: ReadonlyMap<string, CacheEntry> = cacheEntries): TrackMark {
  if (track.source !== 'youtube' || !track.youtubeId) return 'none';
  return markOf(entries.get(track.youtubeId));
}

/** How many of `ids` are saved, out of how many. */
export function savedCount(ids: readonly string[], entries: ReadonlyMap<string, CacheEntry> = cacheEntries): { saved: number; total: number } {
  let saved = 0;
  for (const id of ids) if (entries.get(id)?.state === 'complete') saved += 1;
  return { saved, total: ids.length };
}

/** Folds a worker event into the known entries. */
export function applyCacheEvent(entries: Map<string, CacheEntry>, event: CacheEvent): void {
  // `changed` and `no-space` carry no track: the first asks for a fresh read, the second is a notice.
  if (event.kind === 'changed' || event.kind === 'no-space') return;
  const known = entries.get(event.videoId);
  const base: CacheEntry = known ?? { videoId: event.videoId, bytes: 0, state: 'queued', holders: [] };
  if (event.kind === 'progress') {
    entries.set(event.videoId, { ...base, state: 'downloading', bytes: event.bytes, clen: event.total || base.clen });
  } else if (event.kind === 'done') {
    entries.set(event.videoId, { ...base, state: 'complete', bytes: base.clen ?? base.bytes });
  } else {
    entries.set(event.videoId, { ...base, state: 'failed' });
  }
}

export function isDownloadEnabled(playlistId: string): boolean {
  return enabledPlaylists.value.has(playlistId);
}

/** Best effort: a missing worker must never get in the way of the interface. */
async function call(command: string, args: Record<string, unknown>): Promise<boolean> {
  try {
    await invoke(command, args);
    return true;
  } catch {
    return false;
  }
}

/**
 * Turns downloads on or off. The worker reads the playlist's track list itself, from the catalog
 * the library sync keeps; the interface only says which playlists are wanted.
 */
export async function setPlaylistDownload(playlistId: string, enabled: boolean): Promise<boolean> {
  const next = new Set(enabledPlaylists.value);
  if (enabled) next.add(playlistId); else next.delete(playlistId);
  enabledPlaylists.value = next;
  try {
    const outcome = await invoke<{ accepted: boolean; neededBytes: number; freeBytes: number }>('set_playlist_downloads', { playlistId, enabled });
    if (!outcome.accepted) {
      // Not enough room: nothing was turned on. Say how much is missing.
      const back = new Set(enabledPlaylists.value);
      back.delete(playlistId);
      enabledPlaylists.value = back;
      announce(noSpaceMessage(outcome.neededBytes, outcome.freeBytes, true));
      return false;
    }
  } catch {
    // The worker did not take it: show what it really has.
    await refreshSnapshot();
    return false;
  }
  if (!enabled) await refreshSnapshot();
  return true;
}

interface CacheSnapshot {
  entries: CacheEntry[];
  playlists: { id: string; listedAt: number }[];
}

export async function refreshSnapshot(): Promise<void> {
  try {
    const snapshot = await invoke<CacheSnapshot>('get_track_cache_snapshot');
    cacheEntries.clear();
    for (const entry of snapshot.entries) cacheEntries.set(entry.videoId, entry);
    enabledPlaylists.value = new Set(snapshot.playlists.map((playlist) => playlist.id));
    listedAt.value = new Map(snapshot.playlists.map((playlist) => [playlist.id, playlist.listedAt]));
  } catch {
    // The cache is not running here (older build, or no native playback).
  }
}

/**
 * The playlists to read again: downloads on, and a listing that is old or was never reconciled.
 * Oldest first, so the one that has waited longest goes first.
 */
export function stalePlaylists(listed: ReadonlyMap<string, number>, nowSeconds: number, maxAgeSeconds = LISTING_MAX_AGE_SECONDS): string[] {
  return [...listed.entries()]
    .filter(([, at]) => at === 0 || at < LISTING_FORMAT_SINCE_SECONDS || nowSeconds - at >= maxAgeSeconds)
    .sort((a, b) => a[1] - b[1])
    .map(([id]) => id);
}

/** Whether to hold the re-reading back: a metered or data-saving connection. */
export function shouldSkipRefresh(connection: { type?: string; saveData?: boolean } | undefined | null): boolean {
  return Boolean(connection && (connection.saveData === true || connection.type === 'cellular'));
}

let refreshRunning = false;

/**
 * Has `load` re-read each stale playlist, one at a time and in order (first in, first out). Reading
 * a playlist only fetches its list; the worker then reconciles on its own when the listing closes.
 * A failing playlist is skipped, never retried in a loop.
 */
export async function refreshStalePlaylists(load: (playlistId: string) => Promise<unknown>, nowSeconds = Math.floor(Date.now() / 1000)): Promise<number> {
  if (refreshRunning) return 0;
  const connection = (navigator as unknown as { connection?: { type?: string; saveData?: boolean } }).connection;
  if (shouldSkipRefresh(connection)) return 0;
  refreshRunning = true;
  let done = 0;
  try {
    await refreshSnapshot();
    for (const playlistId of stalePlaylists(listedAt.value, nowSeconds)) {
      try {
        await load(playlistId);
        done += 1;
      } catch {
        // Offline, signed out or a service hiccup: the next start tries again.
      }
    }
    await refreshSnapshot();
  } finally {
    refreshRunning = false;
  }
  return done;
}

let busyTimer: ReturnType<typeof setTimeout> | undefined;
const BUSY_MS = 6000;

/**
 * The player is loading or seeking: downloads wait a few seconds so they never compete with it.
 * Calling again extends the wait.
 */
export function signalPlayerBusy(): void {
  void call('set_track_cache_busy', { busy: true });
  if (busyTimer) clearTimeout(busyTimer);
  busyTimer = setTimeout(() => {
    busyTimer = undefined;
    void call('set_track_cache_busy', { busy: false });
  }, BUSY_MS);
}

/** Loads the saved choice and follows the worker while the component that calls it is mounted. */
/** "Only on Wi-Fi": downloads wait while the network is metered. The backend keeps the choice. */
export const wifiOnly = ref(false);

export async function loadDownloadOptions(): Promise<void> {
  try {
    const options = await invoke<{ wifiOnly: boolean }>('get_downloads_options');
    wifiOnly.value = options.wifiOnly === true;
  } catch {
    // The cache is not running (plain browser, or it failed to start): the default stands.
  }
}

export async function setWifiOnly(enabled: boolean): Promise<void> {
  const previous = wifiOnly.value;
  wifiOnly.value = enabled;
  try {
    await invoke('set_downloads_wifi_only', { enabled });
  } catch {
    wifiOnly.value = previous;
  }
}

export function useTrackCache(): void {
  let unlisten: UnlistenFn | undefined;
  let stopped = false;
  onMounted(async () => {
    await refreshSnapshot();
    await loadDownloadOptions();
    try {
      const off = await listen<CacheEvent>('track-cache', (event) => {
        if (event.payload.kind === 'changed') void refreshSnapshot();
        else if (event.payload.kind === 'no-space') announce(noSpaceMessage(event.payload.total, event.payload.bytes, false));
        else applyCacheEvent(cacheEntries, event.payload);
      });
      if (stopped) off(); else unlisten = off;
    } catch {
      // No event bridge outside the app.
    }
  });
  onBeforeUnmount(() => {
    stopped = true;
    unlisten?.();
    if (busyTimer) clearTimeout(busyTimer);
  });
}
