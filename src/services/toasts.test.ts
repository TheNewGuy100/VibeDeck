import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createToasts, MAX_TOASTS, toastDuration } from './toasts';

describe('toasts', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const titles = (store: ReturnType<typeof createToasts>) => store.items.value.map((toast) => toast.title);

  it('keeps errors longer than good news, and long texts longer still', () => {
    expect(toastDuration({ tone: 'error', title: 'x' })).toBeGreaterThan(toastDuration({ tone: 'success', title: 'x' }));
    expect(toastDuration({ tone: 'info', title: 'x'.repeat(90) })).toBeGreaterThan(toastDuration({ tone: 'info', title: 'x' }));
    expect(toastDuration({ tone: 'info', title: 'x' }, 1.5)).toBe(5250);
  });

  it('leaves by itself', () => {
    const store = createToasts();
    store.show({ tone: 'success', title: 'ok' });
    vi.advanceTimersByTime(3499);
    expect(titles(store)).toEqual(['ok']);
    vi.advanceTimersByTime(1);
    expect(titles(store)).toEqual([]);
  });

  it('changes a keyed notice in place and restarts its time', () => {
    const store = createToasts();
    store.show({ tone: 'loading', title: 'opening', key: 'radio' });
    store.show({ tone: 'info', title: 'other' });
    vi.advanceTimersByTime(3000);
    store.show({ tone: 'success', title: 'started', key: 'radio' });
    expect(titles(store)).toEqual(['started', 'other']);
    vi.advanceTimersByTime(3000);
    expect(titles(store)).toEqual(['started']);
  });

  it('does not stack the same words twice', () => {
    const store = createToasts();
    store.show({ tone: 'error', title: 'offline' });
    store.show({ tone: 'error', title: 'offline' });
    store.show({ tone: 'error', title: 'offline', detail: 'again' });
    expect(titles(store)).toEqual(['offline', 'offline']);
  });

  it(`shows at most ${MAX_TOASTS}, dropping the oldest finished one`, () => {
    const store = createToasts();
    store.show({ tone: 'loading', title: 'working', key: 'work' });
    for (const title of ['a', 'b', 'c']) store.show({ tone: 'info', title });
    expect(titles(store)).toEqual(['working', 'b', 'c']);
  });

  it('waits while paused and goes on from where it was', () => {
    const store = createToasts();
    store.show({ tone: 'success', title: 'ok' });
    vi.advanceTimersByTime(2000);
    store.pause();
    vi.advanceTimersByTime(60_000);
    expect(titles(store)).toEqual(['ok']);
    store.resume();
    vi.advanceTimersByTime(1500);
    expect(titles(store)).toEqual([]);
  });

  it('does not stay paused once the paused notices are gone', () => {
    const store = createToasts();
    const id = store.show({ tone: 'info', title: 'a' });
    store.pause();
    store.dismiss(id);
    store.show({ tone: 'info', title: 'b' });
    vi.advanceTimersByTime(3500);
    expect(titles(store)).toEqual([]);
  });
});
