import { describe, expect, it, vi } from 'vitest';
import { createYouTubePlanStore, isPlanRefusal } from './youtube-plan';

function setup(answers: Record<string, () => Promise<unknown>> = {}) {
  const handlers = new Map<string, (payload: unknown) => void>();
  const invoke = vi.fn((command: string) => (answers[command] ?? (async () => 'unconfirmed'))());
  const store = createYouTubePlanStore({ invoke, listen: async (event, handler) => { handlers.set(event, handler); } });
  return { store, invoke, emit: (event: string, payload?: unknown) => handlers.get(event)!(payload) };
}

describe('youtube plan', () => {
  it('shows the notice only to a confirmed free account', async () => {
    const { store, emit } = setup();
    await store.start();
    expect(store.notice.value).toBe(false);
    emit('youtube-plan', 'subscriber');
    expect(store.notice.value).toBe(false);
    emit('youtube-plan', 'free');
    expect(store.notice.value).toBe(true);
    emit('youtube-plan', 'unconfirmed');
    expect(store.notice.value).toBe(false);
  });

  it('ignores what is not an answer', async () => {
    const { store, emit } = setup({ get_youtube_plan: async () => 'free' });
    await store.start();
    emit('youtube-plan', { plan: 'subscriber' });
    emit('youtube-plan', 'premium');
    expect(store.plan.value).toBe('free');
  });

  it('closes the notice and brings it back when something is refused', async () => {
    const { store, emit } = setup({ get_youtube_plan: async () => 'free' });
    await store.start();
    expect(store.dismiss()).toBe(true);
    expect([store.notice.value, store.dismiss()]).toEqual([false, false]);
    emit('youtube-plan-refused');
    expect(store.notice.value).toBe(true);
  });

  it('keeps the answer and says so when checking again fails', async () => {
    const check = vi.fn<() => Promise<unknown>>().mockRejectedValueOnce(new Error('offline')).mockResolvedValue('subscriber');
    const { store } = setup({ get_youtube_plan: async () => 'free', check_youtube_plan: check });
    await store.start();
    await store.check();
    expect([store.plan.value, store.failed.value, store.checking.value]).toEqual(['free', true, false]);
    await store.check();
    expect([store.plan.value, store.failed.value, store.notice.value]).toEqual(['subscriber', false, false]);
  });
});

describe('the refusal', () => {
  it('is recognised as the code or as the sentence, and nothing else is', () => {
    expect(isPlanRefusal('youtube_subscription_required')).toBe(true);
    expect(isPlanRefusal('Contas sem assinatura não usam o YouTube Music no VibeDeck.')).toBe(true);
    expect([isPlanRefusal('youtube_offline'), isPlanRefusal('Não foi possível tocar a playlist.')]).toEqual([false, false]);
  });
});
