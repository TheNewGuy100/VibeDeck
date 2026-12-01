/**
 * The app's language, in one place. A template or a `computed` that calls `t` follows a change of language by
 * itself; a text kept in state keeps the language it was made in, so keep the key and translate where it is shown.
 */
import { ref } from 'vue';
import { translate, type Locale, type MessageKey, type MessageParams } from './index';

export const currentLocale = ref<Locale>('pt-BR');

export const t = (key: MessageKey, params?: MessageParams) => translate(currentLocale.value, key, params);

/** The names that come in a `.one` and an `.other` form, picked by the count, which both can write as `{count}`. */
export type PluralKey = { [K in MessageKey]: K extends `${infer Base}.one` ? Base : never }[MessageKey];
export const tn = (base: PluralKey, count: number, params?: MessageParams) =>
  t(`${base}.${count === 1 ? 'one' : 'other'}` as MessageKey, { count, ...params });
