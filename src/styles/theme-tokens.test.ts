/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const read = (path: string) => readFileSync(`${process.cwd()}/src/${path}`, 'utf8');

/** Styles already moved to colour roles. A file joins the list when it is migrated, and does not leave it. */
const MIGRATED = ['styles/shared/settings.css', 'components/SegmentedControl.vue', 'components/AudioSettings.vue', 'components/UpdateSettings.vue', 'styles/shared/navigation.css', 'sync-indicator.css', 'connectivity.css',
  'components/HomeView.vue', 'components/SearchView.vue', 'components/ArtistView.vue', 'track-cache.css', 'library-manager.css', 'components/PlaylistShuffleButton.vue',
  'components/ToastStack.vue', 'components/ContextMenu.vue', 'components/UpdateNotice.vue', 'components/FlowIndicator.vue', 'components/PlaylistLoadingOverlay.vue',
  'styles/mobile-player.css', 'visualizers/VisualizerCanvas.vue', 'visualizers/VisualizerControls.vue', 'visualizers/VisualizerPicker.vue', 'visualizers/VisualizerGallery.vue', 'visualizers/OnsetScope.vue',
  'components/LyricsBody.vue', 'components/LyricsPanel.vue', 'components/LyricsStrip.vue', 'components/ControlSlider.vue', 'components/FrequencyRangeControl.vue'];
/** Set by the component or the layout where they are used, not by a theme. */
const NOT_THEMED = ['--hero-accent', '--band', '--fill', '--from', '--to', '--player-h', '--tv-queue-peek', '--tv-lyrics-width'];
/** In the shared sheet, only the track lists and their neighbours have moved so far: those rules are held to it. */
const LIST_RULES = /^\.(playlist-gear|heading-gear|library-actions|track-list|empty-state|library-card|favorite-button|playlist-drop-hint|hero-copy|hero-orbit|filter-pills|track-row|track-index|track-info|origin-badge|playlist-loading|loading-spinner|loading-more-tracks|player-|now-playing|control-buttons|repeat-control|queue-|picker-popover|visualizer-options|serpent-controls|local-import-status|unavailable-badge|search-everywhere|time-label|duration)/;

function styleOf(path: string) {
  const text = read(path);
  if (path.endsWith('.css')) return text;
  return [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((match) => match[1]).join('\n');
}

const tokens = read('styles/shared/tokens.css').replace(/\r/g, '');
function block(selector: string) {
  const start = tokens.indexOf(`${selector} {\n  color-scheme`);
  expect(start, selector).toBeGreaterThanOrEqual(0);
  const body = tokens.slice(start, tokens.indexOf('\n}', start));
  return new Map([...body.matchAll(/(--[a-z-]+):\s*([^;]+);/g)].map((match) => [match[1]!, match[2]!.trim()]));
}
const dark = () => block(':root');
const light = () => block(":root[data-theme='light']");

function luminance(hex: string) {
  const [r, g, b] = [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16) / 255).map((value) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}
function contrast(a: string, b: string) {
  const [high, low] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (high! + 0.05) / (low! + 0.05);
}

describe('colour roles', () => {
  it.each(MIGRATED)('%s writes no colour of its own and no light override', (path) => {
    // A mask's black only says what stays visible: it paints nothing.
    const style = styleOf(path).replace(/\/\*[\s\S]*?\*\//g, '').replace(/mask-image:[^;]*;/g, '');
    expect(style.match(/#[0-9a-fA-F]{3,8}\b|\b(rgb|hsl)a?\(|:\s*(white|black)\b/g) ?? []).toEqual([]);
    expect(style).not.toContain('light-theme');
  });

  it('keeps the track list rules of the shared sheet on roles too', () => {
    const rules = read('styles/shared/components.css').split(/\r?\n/).filter((line) => LIST_RULES.test(line));
    expect(rules.length).toBeGreaterThan(40);
    expect(rules.filter((line) => /#[0-9a-fA-F]{3,8}\b|\b(rgb|hsl)a?\(/.test(line))).toEqual([]);
  });

  /* Layout sheets still hold the stages' own colours; these parts of them sit on the page, which turns light. */
  it.each([
    ['styles/tv.css', /playlist-name|playlist-thumb\.queued|tv-player-tab \{|tv-player-tab\[|tv-tab-(cover|text small|arrow)|tv-edge|tv-recent|sidebar.*focus-visible|search-song:focus|context-menu-item:focus/],
    ['styles/mobile-player.css', /background: var\(--page\)|:not\(\.player-expanded\).*repeat-control/],
  ])('%s writes no colour of its own where it draws on the page', (path, parts) => {
    const rules = read(path).split(/\r?\n/).filter((line) => parts.test(line));
    expect(rules.length).toBeGreaterThanOrEqual(3);
    expect(rules.filter((line) => /#[0-9a-fA-F]{3,8}\b|\b(rgb|hsl)a?\(/.test(line))).toEqual([]);
  });

  it('gives the players and visualizers the theme of the rest of the app', () => {
    const selectors = tokens.match(/^[^\n{]*\{\r?\n  color-scheme: dark;/gm) ?? [];
    expect(selectors).toHaveLength(1);
    expect(tokens).not.toMatch(/tv-player-screen|visualizer-drawer|player-expanded/);
  });

  it('defines every role in both themes, and every role a migrated style asks for', () => {
    expect([...light().keys()].sort()).toEqual([...dark().keys()].sort());
    for (const path of MIGRATED) {
      for (const [, name] of styleOf(path).matchAll(/var\((--[a-z-]+)\)/g)) {
        const local = styleOf(path).includes(`${name}:`);
        if (!local && !name!.startsWith('--z-') && !NOT_THEMED.includes(name!)) expect(dark().has(name!), `${path} asks for ${name}`).toBe(true);
      }
    }
  });

  /** WCAG AA: 4.5 for text, 3 for the outline or fill that tells a control's state. The dark theme keeps the
   *  colours the app already had, some under this bar, so only the new light theme is held to it. */
  it.each([
    ['--text', '--surface', 4.5], ['--text', '--surface-sunken', 4.5], ['--text-soft', '--surface', 4.5], ['--text-muted', '--surface', 4.5],
    ['--text-nav', '--surface-sunken', 4.5], ['--text-faint', '--surface-sunken', 4.5], ['--selected-text', '--selected-bg', 4.5],
    ['--selected-muted', '--selected-bg', 4.5], ['--segment-text', '--segment-track', 4.5], ['--segment-on-text', '--segment-on-bg', 4.5],
    ['--on-accent', '--accent', 4.5], ['--text', '--surface-control', 4.5],
    ['--item-text', '--chrome', 4.5], ['--label', '--chrome', 4.5], ['--item-active-text', '--item-active-bg', 4.5], ['--item-hover-text', '--item-hover-bg', 4.5],
    ['--accent-ink', '--item-active-bg', 4.5], ['--accent-ink', '--chrome', 4.5], ['--field-text', '--field-bg', 4.5], ['--strong-text', '--page', 4.5],
    ['--warn-text', '--warn-bg', 4.5], ['--danger-text', '--danger-bg', 4.5], ['--net-text', '--net-bg', 4.5], ['--net-warn-text', '--net-warn-bg', 4.5],
    ['--panel-text', '--panel-bg', 4.5], ['--panel-muted', '--panel-bg', 4.5], ['--panel-muted', '--panel-sunken', 4.5], ['--panel-soft', '--chrome', 4.5],
    ['--info-ink', '--panel-bg', 4.5], ['--warn-ink', '--panel-bg', 4.5], ['--danger-ink', '--panel-sunken', 4.5], ['--avatar-text', '--avatar-bg', 4.5],
    ['--field-border', '--page', 3], ['--ok-dot', '--panel-bg', 3], ['--idle-dot', '--panel-bg', 3],
    ['--card-text', '--panel-bg', 4.5], ['--panel-muted', '--page', 4.5], ['--panel-soft', '--page', 4.5], ['--dim', '--page', 4.5], ['--dim-strong', '--page', 4.5],
    ['--accent-ink', '--page', 4.5], ['--accent-ink', '--panel-bg', 4.5], ['--index-text', '--index-bg', 4.5], ['--text', '--row-current', 4.5], ['--panel-muted', '--row-current', 4.5],
    ['--panel-muted', '--row-hover', 4.5], ['--link', '--panel-bg', 4.5], ['--danger-ink', '--panel-bg', 4.5], ['--heart', '--page', 4.5], ['--art-letter', '--art-to', 4.5],
    ['--on-danger-solid', '--danger-solid', 4.5], ['--panel-text', '--note-bg', 4.5], ['--warn-ink', '--panel-bg', 4.5], ['--info-ink', '--page', 4.5],
    ['--focus-ring', '--page', 3], ['--local-mark', '--chip-bg', 2.5],
    ['--card-text', '--player-bg', 4.5], ['--panel-muted', '--player-bg', 4.5], ['--card-text', '--float-bg', 4.5], ['--panel-muted', '--float-bg', 4.5], ['--badge-text', '--badge-bg', 4.5],
    ['--toast-info', '--float-bg', 3], ['--warn-ink', '--float-bg', 3], ['--danger-ink', '--float-bg', 3],
    ['--accent-line', '--surface', 3], ['--switch-off-border', '--surface', 3], ['--switch-off-knob', '--switch-off-bg', 3],
    ['--switch-on-bg', '--surface', 3], ['--switch-on-knob', '--switch-on-bg', 3],
  ])('light: %s on %s reads', (front, back, least) => {
    const theme = light();
    expect(contrast(theme.get(front as string)!, theme.get(back as string)!)).toBeGreaterThanOrEqual(least as number);
  });
});
