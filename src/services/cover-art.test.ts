import { describe, expect, it } from 'vitest';
import { coverCandidates } from './cover-art';

describe('coverCandidates', () => {
  it('tries the largest YouTube thumbnail first and the original last', () => {
    expect(coverCandidates('https://i.ytimg.com/vi/abc_DEF-123/hqdefault.jpg')).toEqual([
      'https://i.ytimg.com/vi/abc_DEF-123/maxresdefault.jpg',
      'https://i.ytimg.com/vi/abc_DEF-123/sddefault.jpg',
      'https://i.ytimg.com/vi/abc_DEF-123/hqdefault.jpg',
    ]);
  });

  it('asks Google image hosts for a bigger picture, keeping the original as fallback', () => {
    expect(coverCandidates('https://lh3.googleusercontent.com/abc=w226-h226-l90-rj')).toEqual([
      'https://lh3.googleusercontent.com/abc=w800-h800-l90-rj',
      'https://lh3.googleusercontent.com/abc=w226-h226-l90-rj',
    ]);
    expect(coverCandidates('https://yt3.ggpht.com/xyz=s88-c-k')).toEqual([
      'https://yt3.ggpht.com/xyz=s800-c-k',
      'https://yt3.ggpht.com/xyz=s88-c-k',
    ]);
  });

  it('leaves other addresses alone and rejects anything that is not https', () => {
    expect(coverCandidates('https://example.test/cover.png')).toEqual(['https://example.test/cover.png']);
    expect(coverCandidates('http://i.ytimg.com/vi/abc123/hqdefault.jpg')).toEqual([]);
    expect(coverCandidates('')).toEqual([]);
    expect(coverCandidates(null)).toEqual([]);
  });
});
