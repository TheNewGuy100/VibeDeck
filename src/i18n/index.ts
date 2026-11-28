import en from './en';
import ptBR, { type MessageKey } from './pt-BR';

export type Locale = 'pt-BR' | 'en';
export const LOCALES: Locale[] = ['pt-BR', 'en'];
export type { MessageKey };

const MESSAGES: Record<Locale, Record<MessageKey, string>> = { 'pt-BR': ptBR, en };

/** Text for a key in a locale. Falls back to Portuguese, the source language, so a missing key never shows blank. */
export function translate(locale: Locale, key: MessageKey): string {
  return MESSAGES[locale][key] ?? ptBR[key];
}

export function isLocale(value: unknown): value is Locale {
  return typeof value === 'string' && (LOCALES as string[]).includes(value);
}
