// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { createDoubleTap, flowTarget, ownsSidewaysTouch, swipeDirection } from './gestures';

describe('swipeDirection', () => {
  it('reads the four directions', () => {
    expect([swipeDirection(-90, 10, 200), swipeDirection(90, -10, 200), swipeDirection(5, -90, 200), swipeDirection(-5, 90, 200)]).toEqual(['left', 'right', 'up', 'down']);
  });
  it('ignores short, slow and slanted movements', () => {
    expect(swipeDirection(40, 0, 200)).toBeNull();
    expect(swipeDirection(200, 0, 900)).toBeNull();
    expect(swipeDirection(90, 80, 200)).toBeNull();
  });
});

describe('flowTarget', () => {
  const all = { menu: true, section: true, playlist: true, queue: true };
  it('walks menu, section, playlist and queue, stopping at the ends', () => {
    expect(flowTarget('menu', 'left', all)).toBe('section');
    expect(flowTarget('section', 'left', all)).toBe('playlist');
    expect(flowTarget('playlist', 'left', all)).toBe('queue');
    expect(flowTarget('queue', 'right', all)).toBe('playlist');
    expect(flowTarget('menu', 'right', all)).toBeNull();
    expect(flowTarget('queue', 'left', all)).toBeNull();
  });
  it('steps over what does not exist, and ignores vertical swipes', () => {
    expect(flowTarget('section', 'left', { ...all, playlist: false })).toBe('queue');
    expect(flowTarget('queue', 'right', { ...all, playlist: false })).toBe('section');
    expect(flowTarget('section', 'left', { ...all, playlist: false, queue: false })).toBeNull();
    expect(flowTarget('section', 'up', all)).toBeNull();
  });
});

describe('createDoubleTap', () => {
  it('takes a quick pair in the same spot, once', () => {
    const tap = createDoubleTap();
    expect([tap(100, 100, 0), tap(110, 104, 200), tap(110, 104, 300), tap(112, 100, 450)]).toEqual([false, true, false, true]);
  });
  it('ignores slow or far apart taps', () => {
    const tap = createDoubleTap();
    expect([tap(100, 100, 0), tap(100, 100, 600), tap(300, 100, 700)]).toEqual([false, false, false]);
  });
});

describe('ownsSidewaysTouch', () => {
  it('leaves sliders to themselves and takes plain content', () => {
    document.body.innerHTML = '<div><p id="text">a</p><input id="slider" type="range" /></div>';
    expect(ownsSidewaysTouch(document.getElementById('slider'))).toBe(true);
    expect(ownsSidewaysTouch(document.getElementById('text'))).toBe(false);
  });
});
