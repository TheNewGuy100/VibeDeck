/**
 * The one place of the interface that knows the lyrics of the song that is playing. The backend only searches
 * (`load_lyrics`); this keeps what is on screen: which song, its lyrics, which line is being sung.
 *
 * It asks only while some view wants the lyrics, keeps answers in memory (never on disk), asks once for the
 * same song, drops an answer that arrives after the song changed, and applies nothing it cannot read.
 */
import { invoke } from '@tauri-apps/api/core';
import { ref, shallowRef } from 'vue';

export interface LyricLine { startMs: number; text: string }
export type LyricsStatus = 'synced' | 'plain' | 'instrumental' | 'none';
export interface Lyrics {
  videoId: string | null;
  status: LyricsStatus;
  source: 'youtube' | 'lrclib' | null;
  attribution: string | null;
  lines: LyricLine[];
  plain: string | null;
}
/** The song to search for. `key` is what tells one song from another. */
export interface LyricsSubject { key: string; videoId: string | null; title: string; artist: string; durationSeconds: number }
export interface LyricsQuery { videoId: string | null; title: string; artist: string; durationSeconds: number; thirdParty: boolean }
export type LyricsPhase = 'idle' | 'loading' | 'ready' | 'error';

export const REMEMBERED_SONGS = 30;
/** Waits before asking again after a failure; after the last one, only `retry` asks. */
export const RETRY_DELAYS_MS = [3_000, 10_000, 30_000];
const THIRD_PARTY_KEY = 'vibedeck.lyrics.third-party';

const STATUSES: readonly string[] = ['synced', 'plain', 'instrumental', 'none'];
const textOrNull = (value: unknown) => value === null || typeof value === 'string';

export function isLyrics(value: unknown): value is Lyrics {
  if (!value || typeof value !== 'object') return false;
  const lyrics = value as Record<string, unknown>;
  if (!STATUSES.includes(lyrics.status as string) || !textOrNull(lyrics.videoId) || !textOrNull(lyrics.attribution)) return false;
  if (lyrics.source !== null && lyrics.source !== 'youtube' && lyrics.source !== 'lrclib') return false;
  if (!textOrNull(lyrics.plain) || !Array.isArray(lyrics.lines)) return false;
  const lines = lyrics.lines as Partial<LyricLine>[];
  if (!lines.every((line, index) => line && typeof line.text === 'string' && Number.isFinite(line.startMs) && (index === 0 || line.startMs! >= lines[index - 1]!.startMs!))) return false;
  if (lyrics.status === 'synced') return lines.length > 0;
  return lyrics.status !== 'plain' || Boolean(lyrics.plain);
}

/** "3:05" or "1:02:03" in seconds; 0 when the text says nothing. */
export function clockSeconds(clock: string | undefined): number {
  const parts = (clock ?? '').split(':');
  if (parts.length < 2 || !parts.every((part) => /^\d+$/.test(part))) return 0;
  return parts.reduce((total, part) => total * 60 + Number(part), 0);
}

/**
 * `null` while there is not enough to search with. The length of the track's own entry comes first: the
 * player's may still be the previous song's right after a change.
 */
export function lyricsSubject(
  track: { id: string; youtubeId?: string | null; title: string; artist: string; duration?: string } | null | undefined,
  playerSeconds = 0,
): LyricsSubject | null {
  if (!track?.title) return null;
  const durationSeconds = Math.round(clockSeconds(track.duration) || playerSeconds || 0);
  const videoId = track.youtubeId || null;
  if (!videoId && !durationSeconds) return null;
  return { key: videoId ?? track.id, videoId, title: track.title, artist: track.artist, durationSeconds };
}

/** The line being sung at `positionMs`, or -1 before the first one. A positive offset shows the lines later. */
export function activeLineIndex(lines: readonly LyricLine[], positionMs: number, offsetMs = 0): number {
  const at = positionMs - offsetMs;
  let low = 0;
  let high = lines.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (lines[middle]!.startMs <= at) low = middle + 1;
    else high = middle;
  }
  return low - 1;
}

/** Where to seek when a line is picked, in seconds, with the same offset. */
export const lineSeconds = (line: LyricLine, offsetMs = 0) => Math.max(0, (line.startMs + offsetMs) / 1000);

interface Storage { getItem(key: string): string | null; setItem(key: string, value: string): void }

export function createLyricsStore(load: (query: LyricsQuery) => Promise<unknown>, storage?: Storage) {
  const read = () => { try { return storage?.getItem(THIRD_PARTY_KEY) !== 'off'; } catch { return true; } };
  const phase = ref<LyricsPhase>('idle');
  const lyrics = shallowRef<Lyrics | null>(null);
  const offsetMs = ref(0);
  const thirdParty = ref(read());
  const remembered = new Map<string, Lyrics>();
  const asking = new Map<string, Promise<Lyrics>>();
  const offsets = new Map<string, number>();
  const views = new Set<string>();
  let subject: LyricsSubject | null = null;
  /** What `phase` and `lyrics` are about. */
  let shown: string | null = null;
  let failures = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  // The same song with another set of providers (or a length learned later) is another question.
  const questionOf = (song: LyricsSubject) => `${song.key}|${thirdParty.value ? 'all' : 'own'}|${song.durationSeconds ? 'timed' : 'untimed'}`;

  function stopWaiting() {
    clearTimeout(timer);
    timer = undefined;
  }

  function remember(question: string, answer: Lyrics) {
    remembered.delete(question);
    remembered.set(question, answer);
    if (remembered.size > REMEMBERED_SONGS) remembered.delete(remembered.keys().next().value!);
  }

  function ask(question: string, song: LyricsSubject): Promise<Lyrics> {
    let pending = asking.get(question);
    if (!pending) {
      const query = { videoId: song.videoId, title: song.title, artist: song.artist, durationSeconds: song.durationSeconds, thirdParty: thirdParty.value };
      pending = load(query)
        .then((answer) => {
          if (!isLyrics(answer) || answer.videoId !== query.videoId) throw new Error('lyrics_invalid_answer');
          remember(question, answer);
          return answer;
        })
        .finally(() => asking.delete(question));
      asking.set(question, pending);
    }
    return pending;
  }

  /** Brings what is shown up to date with the song, the providers and whether anyone is looking. */
  function refresh() {
    const question = subject && questionOf(subject);
    if (question !== shown) {
      stopWaiting();
      failures = 0;
      shown = null;
      lyrics.value = null;
      phase.value = 'idle';
      offsetMs.value = (subject && offsets.get(subject.key)) || 0;
    }
    if (!subject || !question || !views.size || shown === question) return;
    shown = question;
    const known = remembered.get(question);
    if (known) {
      lyrics.value = known;
      phase.value = 'ready';
      return;
    }
    void run(question, subject);
  }

  async function run(question: string, song: LyricsSubject) {
    phase.value = 'loading';
    try {
      const answer = await ask(question, song);
      if (shown !== question) return;
      lyrics.value = answer;
      phase.value = 'ready';
    } catch {
      if (shown !== question) return;
      phase.value = 'error';
      const delay = RETRY_DELAYS_MS[failures++];
      if (delay === undefined) return;
      stopWaiting();
      timer = setTimeout(() => { if (shown === question && views.size) void run(question, song); }, delay);
    }
  }

  return {
    phase,
    lyrics,
    offsetMs,
    thirdParty,
    setSubject(next: LyricsSubject | null) {
      subject = next;
      refresh();
    },
    /** A view that shows lyrics says so while it is open; nothing is searched for with none. */
    setWanted(view: string, wanted: boolean) {
      if (wanted) views.add(view);
      else views.delete(view);
      if (!views.size && phase.value !== 'ready') {
        // Looked at again, it asks again.
        stopWaiting();
        shown = null;
        phase.value = 'idle';
      }
      refresh();
    },
    retry() {
      if (phase.value !== 'error') return;
      shown = null;
      failures = 0;
      stopWaiting();
      refresh();
    },
    setThirdParty(enabled: boolean) {
      thirdParty.value = enabled;
      try { storage?.setItem(THIRD_PARTY_KEY, enabled ? 'on' : 'off'); } catch { /* Only the preference is lost. */ }
      refresh();
    },
    setOffset(next: number) {
      if (!subject) return;
      offsetMs.value = next;
      offsets.set(subject.key, next);
    },
  };
}

function browserStorage(): Storage | undefined {
  try { return globalThis.localStorage; } catch { return undefined; }
}

export const lyricsStore = createLyricsStore((query) => invoke('load_lyrics', { query }), browserStorage());
