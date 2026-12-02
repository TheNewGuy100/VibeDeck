import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const read = (path) => JSON.parse(readFileSync(new URL(path, import.meta.url), 'utf8'));
const published = read('../src-tauri/tauri.conf.json');
const development = read('./tauri.dev.conf.json');

describe('the development build of the desktop app', () => {
  it('is another app to the system: its own identifier, so its own data, sign-in and WebView folders', () => {
    expect(development.identifier).toBe(`${published.identifier}.dev`);
  });

  it('says so in the window title', () => {
    expect(development.app.windows).toHaveLength(1);
    expect(development.app.windows[0].title).toBe('VibeDeck Dev');
  });

  // Arrays are replaced, not merged: the window is written again, and must not drift from the real one.
  it('keeps the main window as the published one, but for the title', () => {
    expect({ ...development.app.windows[0], title: published.app.windows[0].title }).toEqual(published.app.windows[0]);
  });

  it('changes nothing else (no version, no bundle, no build commands)', () => {
    expect(Object.keys(development).sort()).toEqual(['app', 'identifier', 'productName']);
    expect(Object.keys(development.app)).toEqual(['windows']);
  });
});
