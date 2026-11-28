import { computed, ref, watch, type ComputedRef } from 'vue';
import { coverCandidates, PLACEHOLDER_WIDTH } from './cover-art';

/**
 * A sharper cover than the one a track came with, for places that show it large (the cover viewer, the TV
 * player screen). The cover the track came with shows at once; the largest candidate is loaded in the
 * background and swapped in only once it is a real picture (YouTube can answer with a grey placeholder).
 * Results are shared between every caller, so a cover loaded in one place is ready in the others.
 */

/** The largest candidate of a cover, mapped to the address that loaded as a real picture. */
const sharpCache = new Map<string, string>();
/** Searches in flight, so two callers asking for the same cover share one set of downloads. */
const searches = new Map<string, Promise<string | null>>();

/** Loads an image; true when it is a real picture, false for an error or the grey placeholder. */
export type PictureLoader = (url: string) => Promise<boolean>;

const loadInBrowser: PictureLoader = (url) => new Promise((resolve) => {
  const image = new Image();
  // The cover host refused some large sizes when told which page asks for them.
  image.referrerPolicy = 'no-referrer';
  image.onload = () => resolve(image.naturalWidth >= PLACEHOLDER_WIDTH);
  image.onerror = () => resolve(false);
  image.src = url;
});

/** The sharp address already known for a cover, without loading anything. */
export function cachedSharpCover(url: string | null | undefined): string | null {
  const candidates = coverCandidates(url);
  return candidates.length >= 2 ? sharpCache.get(candidates[0]) ?? null : null;
}

/** Tries the larger candidates in order (the one the track came with is the last one, not tried). */
export function findSharpCover(url: string | null | undefined, load: PictureLoader = loadInBrowser): Promise<string | null> {
  const candidates = coverCandidates(url);
  if (candidates.length < 2) return Promise.resolve(null);
  const key = candidates[0];
  const known = sharpCache.get(key);
  if (known) return Promise.resolve(known);
  const running = searches.get(key);
  if (running) return running;
  const search = (async () => {
    for (const candidate of candidates.slice(0, -1)) {
      if (await load(candidate)) {
        sharpCache.set(key, candidate);
        return candidate;
      }
    }
    return null;
  })().finally(() => searches.delete(key));
  searches.set(key, search);
  return search;
}

/**
 * The cover to show for a source address: the sharp one once it has loaded, the original until then.
 * An empty source (for example, not on TV) loads nothing.
 */
export function useSharpCover(source: () => string | null | undefined, load?: PictureLoader): ComputedRef<string> {
  const sharp = ref('');
  watch(source, (url) => {
    sharp.value = cachedSharpCover(url) ?? '';
    if (!url || sharp.value) return;
    void findSharpCover(url, load).then((found) => {
      if (found && source() === url) sharp.value = found;
    });
  }, { immediate: true });
  return computed(() => sharp.value || source() || '');
}

/** For tests: forget every cover found so far. */
export function clearSharpCoverCache() {
  sharpCache.clear();
  searches.clear();
}
