/**
 * Who is signed in, for the account button. Kept in memory only, forgotten when the account goes, and an
 * answer that arrives after that is dropped. Without it the button keeps its icon.
 */
import { invoke } from '@tauri-apps/api/core';
import { shallowRef } from 'vue';

export interface AccountProfile { name: string; photoUrl: string | null }

export function isAccountProfile(value: unknown): value is AccountProfile {
  if (!value || typeof value !== 'object') return false;
  const profile = value as Record<string, unknown>;
  return typeof profile.name === 'string' && profile.name !== '' && (profile.photoUrl === null || (typeof profile.photoUrl === 'string' && profile.photoUrl.startsWith('https://')));
}

export function createProfileStore(load: () => Promise<unknown>) {
  const profile = shallowRef<AccountProfile | null>(null);
  /** Moves on every change of account: an older question's answer no longer counts. */
  let account = 0;
  return {
    profile,
    async load() {
      const asked = account;
      try {
        const answer = await load();
        if (asked === account && isAccountProfile(answer)) profile.value = answer;
      } catch {
        // The icon stays.
      }
    },
    forget() {
      account += 1;
      profile.value = null;
    },
  };
}

export const youtubeProfile = createProfileStore(() => invoke('youtube_account_profile'));
