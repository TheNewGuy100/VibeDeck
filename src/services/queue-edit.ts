/**
 * "Tocar a seguir" and "Adicionar ao fim da fila": edits of the queue that keep the track playing now.
 * The tracks go in once each: one already elsewhere in the queue moves to its new place (the queue
 * finds tracks by id, so a repeat would confuse it), and the track playing now is never moved.
 */

export type QueueEditPlace = 'next' | 'end';

export interface QueueEditResult<T> {
  tracks: T[];
  /** Where the track playing now ended up. */
  index: number;
  /** How many tracks went in. */
  added: number;
}

/**
 * Puts `incoming` after the track at `index` (`next`) or at the end (`end`). Repeated "next" calls queue
 * up in order: a new one goes after the tracks a previous "next" put right after the current one
 * (`upNext` holds their ids), not in front of them.
 */
export function editQueue<T extends { id: string }>(
  queue: T[],
  index: number,
  incoming: T[],
  place: QueueEditPlace,
  upNext: ReadonlySet<string> = new Set(),
): QueueEditResult<T> {
  const current = queue[index];
  const seen = new Set<string>();
  const adding = incoming.filter((track) => {
    if (track.id === current?.id || seen.has(track.id)) return false;
    seen.add(track.id);
    return true;
  });
  const base = queue.filter((track, at) => at === index || !seen.has(track.id));
  const currentIndex = current ? base.indexOf(current) : -1;
  let at = base.length;
  if (place === 'next') {
    at = currentIndex + 1;
    while (at < base.length && upNext.has(base[at].id)) at += 1;
  }
  return { tracks: [...base.slice(0, at), ...adding, ...base.slice(at)], index: currentIndex, added: adding.length };
}
