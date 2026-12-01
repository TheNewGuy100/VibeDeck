import en from './en';
import ptBR, { type MessageKey } from './pt-BR';

export type Locale = 'pt-BR' | 'en';
export const LOCALES: Locale[] = ['pt-BR', 'en'];
export type { MessageKey };

const MESSAGES: Record<Locale, Record<MessageKey, string>> = { 'pt-BR': ptBR, en };

/** What fills the `{name}` places of a text. */
export type MessageParams = Record<string, string | number>;

/** Text for a key in a locale. Falls back to Portuguese, the source language, so a missing key never shows blank. */
export function translate(locale: Locale, key: MessageKey, params?: MessageParams): string {
  const text = MESSAGES[locale][key] ?? ptBR[key];
  // A place nobody filled stays as it is: it shows up in a test or on screen instead of vanishing.
  return params ? text.replace(/\{(\w+)\}/g, (place, name: string) => String(params[name] ?? place)) : text;
}

export function isLocale(value: unknown): value is Locale {
  return typeof value === 'string' && (LOCALES as string[]).includes(value);
}
