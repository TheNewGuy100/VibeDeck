import { describe, expect, it } from 'vitest';
import { blockBrowserMenu, isTextEntry } from './native-behaviour';

function mount(html: string): Element {
  document.body.innerHTML = html;
  return document.body.querySelector('[data-target]')!;
}
const rightClick = (element: Element) => {
  const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
  element.dispatchEvent(event);
  return event.defaultPrevented;
};

describe('native behaviour', () => {
  it('tells the fields where the user types from everything else', () => {
    expect(isTextEntry(mount('<input data-target>'))).toBe(true);
    expect(isTextEntry(mount('<textarea data-target></textarea>'))).toBe(true);
    expect(isTextEntry(mount('<div contenteditable="true"><b data-target>x</b></div>'))).toBe(true);
    expect(isTextEntry(mount('<input type="range" data-target>'))).toBe(false);
    expect(isTextEntry(mount('<button data-target>x</button>'))).toBe(false);
    expect(isTextEntry(null)).toBe(false);
  });

  it('blocks the browser menu except where the user types', () => {
    const undo = blockBrowserMenu();
    expect(rightClick(mount('<p data-target>text</p>'))).toBe(true);
    expect(rightClick(mount('<img data-target>'))).toBe(true);
    expect(rightClick(mount('<input data-target>'))).toBe(false);
    undo();
    expect(rightClick(mount('<p data-target>text</p>'))).toBe(false);
  });
});
