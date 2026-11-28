// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { contentPanes, coverStep, coverPose, dragOffset, drawerOffset, follow, moveCovers, releaseCovers, playerCommits, playerOffset, release, slideTo } from './carousel';

describe('carousel', () => {
  it('moves the page content and leaves the header and the visualizer still', () => {
    document.body.innerHTML = '<main><header class="topbar"></header><div class="playlist-visualizer"></div><section class="hero"></section><section class="library-section"></section><input /></main>';
    expect(contentPanes(document.querySelector('main')).map((pane) => pane.className)).toEqual(['hero', 'library-section']);
    expect(contentPanes(null)).toEqual([]);
  });

  it('follows the finger, resisting when there is nowhere to go', () => {
    expect(dragOffset(-100, true)).toBe(-100);
    expect(dragOffset(-100, false)).toBe(-22);
  });

  it('keeps the side menu between hidden and open', () => {
    expect([drawerOffset(100, 300, false), drawerOffset(500, 300, false), drawerOffset(-100, 300, true), drawerOffset(80, 300, true)]).toEqual([-200, 0, -100, 0]);
  });

  it('pulls the player up from below and pushes it back down', () => {
    expect([playerOffset('open', 0, 800), playerOffset('open', -300, 800), playerOffset('open', -900, 800), playerOffset('close', 120, 800), playerOffset('close', -50, 800)]).toEqual([800, 500, 0, 120, 0]);
    expect([playerCommits('open', -200, 800), playerCommits('open', -100, 800), playerCommits('close', 200, 800), playerCommits('close', -200, 800)]).toEqual([true, false, true, false]);
    const sheet = document.createElement('div');
    follow([sheet], '40px', 'Y');
    expect(sheet.style.transform).toBe('translateY(40px)');
  });

  it('shrinks and dims a cover as it leaves the middle', () => {
    const step = coverStep(280);
    expect(coverPose(0, 0, step)).toEqual({ transform: 'translateX(0px) scale(1)', opacity: '1' });
    expect(coverPose(1, 0, step)).toEqual({ transform: `translateX(${Math.round(step * 10) / 10}px) scale(0.84)`, opacity: '0.5' });
    expect(coverPose(1, -step, step)).toEqual({ transform: 'translateX(0px) scale(1)', opacity: '1' });
    expect(coverPose(0, -step / 2, step).opacity).toBe('0.75');
  });

  it('gives the covers back without leaving styles behind', async () => {
    const element = document.createElement('span');
    await moveCovers([{ element, slot: 1 }], 0, 200);
    expect(element.style.opacity).toBe('0.5');
    releaseCovers([{ element, slot: 1 }]);
    expect(element.getAttribute('style')).toBe('');
  });

  it('slides and then gives the element back to the stylesheet', async () => {
    const pane = document.createElement('div');
    follow([pane], '-40px');
    expect(pane.style.transform).toBe('translateX(-40px)');
    await slideTo([pane], '0px');
    expect(pane.style.transform).toBe('translateX(0px)');
    release([pane]);
    expect(pane.getAttribute('style')).toBe('');
  });
});
