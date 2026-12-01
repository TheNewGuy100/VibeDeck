/// <reference types="node" />
import { readdirSync, readFileSync } from 'node:fs';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { currentLocale } from '../i18n/current';
import ptBR from '../i18n/pt-BR';
import { invoke, nativeText } from './native';
import { isPlanRefusal } from './youtube-plan';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

afterEach(() => { currentLocale.value = 'pt-BR'; });

function rustFiles(directory: string): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? rustFiles(`${directory}/${entry.name}`) : entry.name.endsWith('.rs') ? [`${directory}/${entry.name}`] : []));
}

describe('native messages', () => {
  it('turns an identifier into a text in the language of the app, keeping what surrounds it', () => {
    currentLocale.value = 'en';
    expect(nativeText('native.library.nameTooLong|max=80')).toBe('The library name can have at most 80 characters.');
    expect(nativeText('youtube_session_rejected: native.youtube.sessionExpired')).toBe('youtube_session_rejected: The YouTube Music session expired. Connect the account again.');
    expect(nativeText('youtube_offline')).toBe('youtube_offline');
    expect(nativeText('native.nothing.known')).toBe('native.nothing.known');
  });

  it('translates a failed command without changing its shape or the arguments sent', async () => {
    currentLocale.value = 'en';
    vi.mocked(tauriInvoke).mockRejectedValueOnce('native.library.missing');
    await expect(invoke('rename_library')).rejects.toBe('Library not found.');
    expect(tauriInvoke).toHaveBeenLastCalledWith('rename_library');
    vi.mocked(tauriInvoke).mockRejectedValueOnce({ code: 'missingFile', message: 'native.local.missingFile' });
    await expect(invoke('play_local_audio', { id: 1 })).rejects.toEqual({ code: 'missingFile', message: 'The local audio file is not available.' });
    expect(tauriInvoke).toHaveBeenLastCalledWith('play_local_audio', { id: 1 });
  });

  it('has a text for every identifier the Rust side writes', () => {
    const written = rustFiles(`${process.cwd()}/src-tauri/src`).flatMap((path) => readFileSync(path, 'utf8').match(/"(?:youtube_session_rejected: )?native\.[a-zA-Z]+\.[a-zA-Z]+/g) ?? []);
    const keys = [...new Set(written.map((text) => text.slice(text.indexOf('native.'))))];
    expect(keys.length).toBeGreaterThan(50);
    expect(keys.filter((key) => !Object.hasOwn(ptBR, key))).toEqual([]);
  });

  it('still knows a refusal for a missing subscription, in either language', () => {
    for (const locale of ['pt-BR', 'en'] as const) {
      currentLocale.value = locale;
      expect(isPlanRefusal(nativeText('native.plan.refused'))).toBe(true);
    }
    expect(isPlanRefusal('youtube_subscription_required')).toBe(true);
    expect(isPlanRefusal(nativeText('native.search.failed'))).toBe(false);
  });
});
