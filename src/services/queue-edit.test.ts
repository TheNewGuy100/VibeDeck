import { describe, expect, it } from 'vitest';
import { editQueue } from './queue-edit';

const t = (id: string) => ({ id });
const ids = (tracks: { id: string }[]) => tracks.map((track) => track.id);
const queue = ['a', 'b', 'c', 'd'].map(t);

describe('editQueue', () => {
  it('puts tracks right after the one playing, keeping it where it is', () => {
    const result = editQueue(queue, 1, [t('x'), t('y')], 'next');
    expect(ids(result.tracks)).toEqual(['a', 'b', 'x', 'y', 'c', 'd']);
    expect(result.index).toBe(1);
    expect(result.added).toBe(2);
  });

  it('queues repeated "next" in order, after the earlier ones', () => {
    const first = editQueue(queue, 1, [t('x')], 'next');
    const second = editQueue(first.tracks, first.index, [t('y')], 'next', new Set(['x']));
    expect(ids(second.tracks)).toEqual(['a', 'b', 'x', 'y', 'c', 'd']);
  });

  it('adds at the end', () => {
    expect(ids(editQueue(queue, 0, [t('x')], 'end').tracks)).toEqual(['a', 'b', 'c', 'd', 'x']);
  });

  it('moves a track already in the queue instead of repeating it, and the index follows the current track', () => {
    const result = editQueue(queue, 2, [t('a')], 'next');
    expect(ids(result.tracks)).toEqual(['b', 'c', 'a', 'd']);
    expect(result.index).toBe(1);
    expect(ids(editQueue(queue, 0, [t('b')], 'end').tracks)).toEqual(['a', 'c', 'd', 'b']);
  });

  it('never adds the track playing now or the same track twice', () => {
    const result = editQueue(queue, 1, [t('b'), t('x'), t('x')], 'next');
    expect(ids(result.tracks)).toEqual(['a', 'b', 'x', 'c', 'd']);
    expect(result.added).toBe(1);
  });
});
