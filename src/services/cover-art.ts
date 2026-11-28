/**
 * Larger covers than the ones a track came with. YouTube serves its thumbnails in several sizes;
 * the sizes it does not have are not always an error: for some videos the largest one answers
 * HTTP 200 with a grey 120x90 placeholder. So the candidates are tried in order, and a picture
 * narrower than [PLACEHOLDER_WIDTH] is treated as a miss by the caller.
 */

/** The second group is the signed size some lists send ("?sqp=…"): a 16:9 crop of the video's picture. */
const YTIMG_THUMBNAIL = /^https:\/\/i\.ytimg\.com\/vi\/([A-Za-z0-9_-]{6,20})\/[a-z0-9]+\.jpg(\?[^#]*)?$/;
const GOOGLE_IMAGE_HOSTS = /^https:\/\/([a-z0-9-]+\.)?(googleusercontent\.com|ggpht\.com)\//;
const COVER_SIZE = 800;
/** Anything narrower than this is YouTube's grey placeholder, not the cover. */
export const PLACEHOLDER_WIDTH = 200;

/** The cover addresses to try, the largest first and the one the track came with last. */
export function coverCandidates(url: string | null | undefined): string[] {
  const value = (url ?? '').trim();
  if (!value.startsWith('https://') || value.length > 2000) return [];
  const ytimg = value.match(YTIMG_THUMBNAIL);
  if (ytimg) {
    const id = ytimg[1];
    // A signed one has no black bars: only sizes that have none either are tried (sd and hq are 4:3, with bars).
    const sizes = ytimg[2] ? ['maxresdefault', 'hq720'] : ['maxresdefault', 'sddefault', 'hqdefault'];
    return [
      ...sizes.map((size) => `https://i.ytimg.com/vi/${id}/${size}.jpg`),
      value,
    ].filter((candidate, index, all) => all.indexOf(candidate) === index);
  }
  if (GOOGLE_IMAGE_HOSTS.test(value)) {
    const sized = value
      .replace(/=w\d+-h\d+/, `=w${COVER_SIZE}-h${COVER_SIZE}`)
      .replace(/=s\d+(-|$)/, `=s${COVER_SIZE}$1`);
    return sized === value ? [value] : [sized, value];
  }
  return [value];
}
