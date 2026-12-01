import { describe, expect, it } from 'vitest';
import { createProfileStore } from './youtube-profile';

// A made-up account.
const someone = { name: 'Pessoa Exemplo', photoUrl: 'https://yt3.ggpht.com/a' };

describe('account profile', () => {
  it('keeps a readable answer and nothing else', async () => {
    let answer: unknown = someone;
    const store = createProfileStore(async () => answer);
    await store.load();
    expect(store.profile.value).toEqual(someone);
    answer = { name: '', photoUrl: 'javascript:alert(1)' };
    await store.load();
    expect(store.profile.value).toEqual(someone);
  });

  it('drops an answer about the account that left', async () => {
    let give!: (value: unknown) => void;
    const store = createProfileStore(() => new Promise((resolve) => { give = resolve; }));
    const pending = store.load();
    store.forget();
    give(someone);
    await pending;
    expect(store.profile.value).toBeNull();
  });

  it('stays empty when it cannot be loaded', async () => {
    const store = createProfileStore(async () => { throw new Error('offline'); });
    await store.load();
    expect(store.profile.value).toBeNull();
  });
});
