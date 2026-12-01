/**
 * The notices that come and go. A toast never asks for a decision (that is a dialog): it says what
 * happened. One with a `key` is the same notice changing state ("opening…" then "started").
 */
import { readonly, ref } from 'vue';

export type ToastTone = 'success' | 'info' | 'warning' | 'error' | 'loading';

export type ToastInput = {
  tone: ToastTone;
  title: string;
  detail?: string;
  cover?: string;
  key?: string;
  /** A face in place of the tone's icon, with the detail written out in full. */
  face?: 'sad';
};

export type Toast = ToastInput & { id: number };

export const MAX_TOASTS = 3;
const DURATION: Record<ToastTone, number> = { success: 3500, info: 3500, warning: 5500, error: 7000, loading: 60_000 };

/** How long a notice stays: by what it says, with more time for longer texts. */
export function toastDuration(toast: Pick<ToastInput, 'tone' | 'title' | 'detail'>, scale = 1): number {
  const extra = toast.tone === 'loading' ? 0 : Math.min(3000, Math.max(0, `${toast.title}${toast.detail ?? ''}`.length - 40) * 40);
  return Math.round((DURATION[toast.tone] + extra) * scale);
}

type Timer = { handle: number | undefined; remaining: number; since: number };

export function createToasts() {
  const items = ref<Toast[]>([]);
  const timers = new Map<number, Timer>();
  let nextId = 0;
  let paused = false;
  /** Longer on the TV, which is read from far away. */
  let scale = 1;

  function run(id: number) {
    const timer = timers.get(id);
    if (!timer || paused) return;
    timer.since = Date.now();
    timer.handle = window.setTimeout(() => dismiss(id), timer.remaining);
  }
  function arm(id: number, remaining: number) {
    window.clearTimeout(timers.get(id)?.handle);
    timers.set(id, { handle: undefined, remaining, since: Date.now() });
    run(id);
  }
  function dismiss(id: number) {
    window.clearTimeout(timers.get(id)?.handle);
    timers.delete(id);
    items.value = items.value.filter((toast) => toast.id !== id);
    // Nothing left under the pointer to say when it leaves.
    if (!items.value.length) paused = false;
  }

  function show(input: ToastInput): number {
    // The same notice again (by key, or word for word) is renewed where it is, not stacked.
    const same = items.value.find((toast) => (input.key
      ? toast.key === input.key
      : !toast.key && toast.tone === input.tone && toast.title === input.title && toast.detail === input.detail));
    const id = same?.id ?? ++nextId;
    const toast: Toast = { ...input, id };
    items.value = same ? items.value.map((known) => (known.id === id ? toast : known)) : [...items.value, toast];
    while (items.value.length > MAX_TOASTS) {
      // The oldest goes, but not a work still under way while there is another to drop.
      const out = items.value.find((known) => known.tone !== 'loading' && known.id !== id) ?? items.value[0];
      dismiss(out.id);
    }
    arm(id, toastDuration(input, scale));
    return id;
  }

  return {
    items: readonly(items),
    show,
    dismiss,
    dismissKey(key: string) {
      const found = items.value.find((toast) => toast.key === key);
      if (found) dismiss(found.id);
    },
    /** While the pointer rests on them. */
    pause() {
      if (paused) return;
      paused = true;
      for (const timer of timers.values()) {
        window.clearTimeout(timer.handle);
        timer.remaining = Math.max(1000, timer.remaining - (Date.now() - timer.since));
      }
    },
    resume() {
      if (!paused) return;
      paused = false;
      for (const id of timers.keys()) run(id);
    },
    setTimeScale(value: number) { scale = value; },
  };
}

export const toasts = createToasts();
