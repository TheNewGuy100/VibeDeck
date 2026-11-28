import { afterEach, describe, expect, it, vi } from 'vitest';
import { nextTick, ref } from 'vue';
import { cachedSharpCover, clearSharpCoverCache, findSharpCover, useSharpCover } from './sharp-cover';

const ytimg = 'https://i.ytimg.com/vi/abc123DEF45/hqdefault.jpg';
const googleCover = 'https://lh3.googleusercontent.com/cover=w120-h120-l90-rj';
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => clearSharpCoverCache());

describe('findSharpCover', () => {
  it('returns the largest candidate that loads as a real picture, skipping placeholders', async () => {
    const load = vi.fn(async (url: string) => !url.includes('maxresdefault'));
    expect(await findSharpCover(ytimg, load)).toBe('https://i.ytimg.com/vi/abc123DEF45/sddefault.jpg');
    expect(load).toHaveBeenCalledTimes(2);
  });

  it('asks for a bigger size on Google image hosts', async () => {
    expect(await findSharpCover(googleCover, async () => true)).toBe('https://lh3.googleusercontent.com/cover=w800-h800-l90-rj');
  });

  it('remembers what it found and shares a search already in flight', async () => {
    const load = vi.fn(async () => true);
    const [first, second] = await Promise.all([findSharpCover(googleCover, load), findSharpCover(googleCover, load)]);
    expect(first).toBe(second);
    expect(load).toHaveBeenCalledTimes(1);
    expect(cachedSharpCover(googleCover)).toBe(first);
  });

  it('finds nothing when no larger size exists or none loads', async () => {
    expect(await findSharpCover('https://example.com/cover.png', async () => true)).toBeNull();
    expect(await findSharpCover(googleCover, async () => false)).toBeNull();
  });
});

describe('useSharpCover', () => {
  it('shows the original at once, then the sharp cover, and follows a new track', async () => {
    const url = ref<string | undefined>(googleCover);
    const cover = useSharpCover(() => url.value, async () => true);
    expect(cover.value).toBe(googleCover);
    await flush();
    expect(cover.value).toBe('https://lh3.googleusercontent.com/cover=w800-h800-l90-rj');
    url.value = undefined;
    await nextTick();
    expect(cover.value).toBe('');
  });
});
