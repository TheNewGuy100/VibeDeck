/** What the drawer does to the lists of snakes and lights beyond adding and removing. No screen here. */
import { SNAKE_LIMITS, addSnake, type SerpentSnake } from './serpents-layout';

/** A new snake with the same adjustments, one step aside so that it is seen. */
export function duplicateSnake(values: SerpentSnake[], id: string): SerpentSnake[] {
  const source = values.find((item) => item.id === id);
  const added = addSnake(values);
  if (!source || added === values) return values;
  const copy = added[added.length - 1]!;
  const aside = source.x + 1 <= SNAKE_LIMITS.x[1] ? source.x + 1 : source.x - 1;
  return [...values, { ...source, id: copy.id, x: aside }];
}

/** Puts a removed item back where it was, leaving what changed since alone. */
export function putBack<T extends { id: string }>(values: T[], item: T, index: number): T[] {
  if (values.some((known) => known.id === item.id)) return values;
  return [...values.slice(0, index), item, ...values.slice(index)];
}
