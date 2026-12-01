/**
 * The one door to the native side for what a person may read: Rust answers with an identifier
 * (`native.area.name`, with `|key=value` for what the text needs) and it becomes a text here, in the app's
 * language. Anything else passes through as it came, including codes the app reads (`youtube_offline`).
 */
import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { t } from '../i18n/current';
import type { MessageKey } from '../i18n';
import ptBR from '../i18n/pt-BR';

const IDENTIFIER = /native\.[a-zA-Z]+\.[a-zA-Z]+(?:\|\w+=[^|"\n]*)*/g;

export function nativeText(message: string): string {
  return message.replace(IDENTIFIER, (found) => {
    const [key, ...pairs] = found.split('|');
    if (!Object.hasOwn(ptBR, key!)) return found;
    const params = Object.fromEntries(pairs.map((pair) => [pair.slice(0, pair.indexOf('=')), pair.slice(pair.indexOf('=') + 1)]));
    return t(key as MessageKey, params);
  });
}

/** A failure keeps its shape (a text, or an object with a `message`): only the words change. */
export function translatedFailure(failure: unknown): unknown {
  if (typeof failure === 'string') return nativeText(failure);
  if (failure && typeof failure === 'object' && !(failure instanceof Error) && typeof (failure as { message?: unknown }).message === 'string') {
    return { ...failure, message: nativeText((failure as { message: string }).message) };
  }
  return failure;
}

export const invoke = ((...args: Parameters<typeof tauriInvoke>) => {
  const answer = tauriInvoke(...args);
  // Tests may answer with a plain value.
  return answer instanceof Promise ? answer.catch((failure) => { throw translatedFailure(failure); }) : answer;
}) as typeof tauriInvoke;
