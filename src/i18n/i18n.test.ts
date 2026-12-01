/// <reference types="node" />
import { readdirSync, readFileSync } from 'node:fs';
import { afterEach, describe, expect, it } from 'vitest';
import { parse } from '@vue/compiler-sfc';
import ts from 'typescript';
import { translate } from './index';
import { currentLocale, t, tn } from './current';
import en from './en';
import ptBR from './pt-BR';

/** Components whose texts are all in the dictionaries. A file joins the list when it is migrated, and does not leave it. */
const MIGRATED = ['AccountHub', 'MusicPickerMenu', 'PlayerProgress', 'PlaylistCard', 'PlaylistDownloadButton', 'PlaylistLoadingOverlay',
  'PlaylistShuffleButton', 'QueuePanel', 'TrackArtworkViewer', 'LibraryManager', 'LogsDrawer', 'ControlSlider', 'FrequencyRangeControl'].map((name) => `components/${name}.vue`).concat('App.vue',
  ...['VisualizerControls', 'VisualizerGallery', 'VisualizerPicker', 'VisualizerTrackArtwork', 'VisualizerCanvas', 'OnsetScope'].map((name) => `visualizers/${name}.vue`));
/** Names that read the same in every language. */
const SAME = ['VibeDeck', 'Logs', 'PLAYLIST', 'YouTube Music', 'YOUTUBE MUSIC', 'Volume', 'Esc', 'Id'];
/** Saved with the imported files and compared by the app: not labels. Their display is a later step. */
const DATA = ['Biblioteca local', 'Arquivo local'];

const places = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();

/** Every string the component's code writes, wherever it is. */
function literals(source: string) {
  const { descriptor } = parse(source);
  const found: string[] = [];
  const read = (code: string) => {
    const visit = (node: ts.Node) => {
      if (ts.isStringLiteralLike(node) || ts.isTemplateHead(node) || ts.isTemplateMiddle(node) || ts.isTemplateTail(node)) found.push(node.text);
      ts.forEachChild(node, visit);
    };
    visit(ts.createSourceFile('code.ts', code, ts.ScriptTarget.Latest, true));
  };
  for (const block of [descriptor.script, descriptor.scriptSetup]) if (block) read(block.content);
  // The compiler's tree of the template: elements, their directives and the `{{ }}` between them.
  type TemplateNode = { type: number; content?: { content: string }; props?: { type: number; name: string; exp?: { content: string } }[]; children?: TemplateNode[] };
  const walk = (node: TemplateNode) => {
    if (node.type === 5 && node.content) read(`(${node.content.content})`);
    for (const prop of node.props ?? []) if (prop.type === 7 && prop.exp && prop.name !== 'for') read(`(${prop.exp.content})`);
    if (Array.isArray(node.children)) node.children.forEach(walk);
  };
  walk(descriptor.template!.ast as unknown as TemplateNode);
  return found;
}

afterEach(() => { currentLocale.value = 'pt-BR'; });

describe('translations', () => {
  it('fills the places of a text and follows the language of the app', () => {
    expect(t('card.open', { name: 'Mix' })).toBe('Abrir Mix');
    currentLocale.value = 'en';
    expect(t('card.open', { name: 'Mix' })).toBe('Open Mix');
    expect([tn('tracks', 1), tn('tracks', 0), tn('tracks', 12)]).toEqual(['1 track', '0 tracks', '12 tracks']);
    expect(translate('en', 'card.open')).toBe('Open {name}');
  });

  it('asks for the same places in both languages', () => {
    for (const key of Object.keys(ptBR) as (keyof typeof ptBR)[]) {
      // A singular may write the number out ("1 faixa"), so only the plural has to agree on {count}.
      if (key.endsWith('.one')) continue;
      expect(places(en[key]), key).toEqual(places(ptBR[key]));
    }
  });

  it.each(MIGRATED)('%s writes no text of its own', (name) => {
    const source = readFileSync(`${process.cwd()}/src/${name}`, 'utf8');
    const template = source.slice(source.indexOf('<template>'), source.lastIndexOf('</template>')).replace(/<!--[\s\S]*?-->/g, '');
    // Words between tags, once the `{{ }}` expressions are gone.
    const bare = template.replace(/\{\{[\s\S]*?\}\}/g, '').replace(/<(?:"[^"]*"|'[^']*'|[^>"'])*>/g, '\n');
    expect(bare.split('\n').map((line) => line.trim()).filter((line) => /\p{L}{2,}/u.test(line) && !/^[–\d\sk]*(Hz|ms)$/.test(line) && !SAME.includes(line.replace(/[\s·.:]+$/, '')))).toEqual([]);
    // Names a person reads, written straight into an attribute.
    const written = template.match(/\s(aria-label|title|placeholder|alt|label)="[^"]*\p{L}{2,}[^"]*"/gu) ?? [];
    expect(written.filter((attribute) => !SAME.some((same) => attribute.endsWith(`"${same}"`)))).toEqual([]);
    // Portuguese left in a string of the script or of an expression of the template.
    expect(literals(source).filter((text) => /[À-ÿ]/.test(text) && !DATA.includes(text))).toEqual([]);
  });
});

/** Services and bridge checks whose messages are in the dictionaries. */
const MIGRATED_CODE = ['services/artist', 'services/connectivity', 'services/favorites', 'services/google-sync', 'services/library-manager', 'services/local-library',
  'services/player-diagnostic', 'services/track-availability', 'services/track-cache', 'services/youtube-login', 'services/library-sync/orchestrator',
  'services/library-sync/sync-status', 'services/library-sync/youtube-provider', 'interfaces/bridge', 'interfaces/player', 'interfaces/visualizer'];

describe('translated services', () => {
  it.each(MIGRATED_CODE)('%s writes no message of its own', (name) => {
    const code = readFileSync(`${process.cwd()}/src/${name}.ts`, 'utf8');
    const written = literals(`<script setup lang="ts">${code}</script><template><i /></template>`);
    // By the accents: Portuguese without any is only caught by reading it.
    expect(written.filter((text) => /[À-ÿ]/.test(text) && !DATA.includes(text))).toEqual([]);
  });
});

/** Left out of the sweep, each for a reason. */
const NOT_SWEPT = [
  // A scripted test of the player that no screen of the app runs today.
  'services/player-test.ts',
];

function sources(directory: string): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = `${directory}/${entry.name}`;
    if (entry.isDirectory()) return entry.name === 'i18n' ? [] : sources(path);
    return /\.(vue|ts)$/.test(entry.name) && !/\.(test|d)\.ts$/.test(entry.name) ? [path] : [];
  });
}

describe('the whole front', () => {
  // What the lists above do not name yet is covered too: a new screen cannot start with text of its own.
  it('writes no Portuguese outside the dictionaries', () => {
    const root = `${process.cwd()}/src/`;
    const found = sources(root.slice(0, -1)).filter((path) => !NOT_SWEPT.includes(path.slice(root.length))).flatMap((path) => {
      const code = readFileSync(path, 'utf8');
      const written = literals(path.endsWith('.vue') ? code : `<script setup lang="ts">${code}</script><template><i /></template>`);
      return written.filter((text) => /[À-ÿ]/.test(text) && !DATA.includes(text)).map((text) => `${path.slice(root.length)}: ${text.slice(0, 60)}`);
    });
    expect(found).toEqual([]);
  });
});
