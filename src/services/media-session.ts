/**
 * The phone's media session: what the lock screen, the notification and Bluetooth buttons (a
 * helmet's play, next, previous) show and ask for. The platform side lives in Kotlin and Rust; this
 * is the interface's end: it reports what is playing and turns the buttons back into player actions.
 * Only text and numbers go to the platform: no URL, no id.
 */
import { shownArtist } from './artist';
import { invoke } from './native';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type MediaCommandName = 'play' | 'pause' | 'next' | 'previous' | 'seek';

export interface MediaCommandEvent {
  command: MediaCommandName;
  /** Only meaningful for `seek`. */
  positionMs: number;
}

export interface MediaUpdate {
  hasTrack: boolean;
  title: string;
  artist: string;
  album: string;
  durationMs: number;
  positionMs: number;
  playing: boolean;
  /** An https address of the cover; empty when there is none (the platform downloads it). */
  artworkUrl: string;
}

const COMMANDS: readonly MediaCommandName[] = ['play', 'pause', 'next', 'previous', 'seek'];
const TEXT_LIMIT = 200;

/** The media session exists on Android only; other platforms have their own (or none yet). */
export function isAndroidDevice(): boolean {
  return typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent);
}

function clip(value: string | undefined | null): string {
  return (value ?? '').trim().slice(0, TEXT_LIMIT);
}

/**
 * The cover as the platform should fetch it: https only (anything else, such as a local file, is
 * not fetched), and the small thumbnails Google serves are asked at a size a notification can use.
 */
export function artworkForNotification(url: string | null | undefined): string {
  const value = (url ?? '').trim();
  if (!value.startsWith('https://') || value.length > 2000) return '';
  return value.replace(/=w\d+-h\d+/, '=w544-h544').replace(/=s\d+(-|$)/, '=s544$1');
}

export function buildMediaUpdate(input: {
  track: { title: string; artist?: string | null; album?: string | null; coverUrl?: string | null } | null;
  playing: boolean;
  durationSeconds: number;
  positionSeconds: number;
}): MediaUpdate {
  const duration = Number.isFinite(input.durationSeconds) ? Math.max(0, input.durationSeconds) : 0;
  const rawPosition = Number.isFinite(input.positionSeconds) ? Math.max(0, input.positionSeconds) : 0;
  const position = duration > 0 ? Math.min(rawPosition, duration) : rawPosition;
  return {
    hasTrack: input.track !== null,
    title: clip(input.track?.title),
    artist: clip(input.track?.artist && shownArtist(input.track.artist)),
    album: clip(input.track?.album),
    durationMs: Math.round(duration * 1000),
    positionMs: Math.round(position * 1000),
    playing: input.track !== null && input.playing,
    artworkUrl: artworkForNotification(input.track?.coverUrl),
  };
}

/** The event payload as a command, or null when it is not one this app understands. */
export function parseMediaCommand(payload: unknown): MediaCommandEvent | null {
  if (!payload || typeof payload !== 'object') return null;
  const { command, positionMs } = payload as { command?: unknown; positionMs?: unknown };
  if (typeof command !== 'string' || !COMMANDS.includes(command as MediaCommandName)) return null;
  const position = typeof positionMs === 'number' && Number.isFinite(positionMs) && positionMs >= 0 ? positionMs : 0;
  return { command: command as MediaCommandName, positionMs: position };
}

/** The slider value (0 to 100) that a seek to `positionMs` corresponds to, or null without a duration. */
export function seekPercent(positionMs: number, durationSeconds: number): number | null {
  if (!Number.isFinite(durationSeconds) || durationSeconds <= 0) return null;
  return Math.min(100, Math.max(0, (positionMs / 1000 / durationSeconds) * 100));
}

export function onMediaCommand(handler: (event: MediaCommandEvent) => void): Promise<UnlistenFn> {
  return listen<unknown>('media-command', (event) => {
    const parsed = parseMediaCommand(event.payload);
    if (parsed) handler(parsed);
  });
}

/** Best effort: a missing notification must never get in the way of playing. */
export function sendMediaUpdate(update: MediaUpdate): Promise<void> {
  return invoke('update_media_session', { update }).then(() => undefined, () => undefined);
}
