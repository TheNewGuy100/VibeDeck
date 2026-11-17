import { shallowRef, onScopeDispose, type ShallowRef } from 'vue';
import { writeAppLog } from '../app-logs';
import { googleSyncService } from '../google-sync';
import { LibraryOrchestrator } from './orchestrator';
import type { LibrarySyncSnapshot, SyncLogLevel } from './types';
import { createYouTubeProvider } from './youtube-provider';

export * from './types';
export { LibraryOrchestrator, abortError, isAbortError } from './orchestrator';
export type { EnsureLoadedOptions, RestoreResult } from './orchestrator';
export { createYouTubeProvider } from './youtube-provider';

export const YOUTUBE_PROVIDER_ID = 'youtube';

const LEVELS: Record<SyncLogLevel, 'debug' | 'info' | 'warn' | 'error'> = { debug: 'debug', info: 'info', warn: 'warn', error: 'error' };

/** The app-wide orchestrator. Add a service by registering another provider here. */
export const libraryOrchestrator = new LibraryOrchestrator({
  log: (level, message) => {
    void writeAppLog({ message, operation: 'sync', correlationId: `sync-${Date.now()}`, level: LEVELS[level] });
  },
});
libraryOrchestrator.register(createYouTubeProvider(googleSyncService));

const PREFETCH_STORAGE_KEY = 'vibedeck.sync.prefetch';

function readPrefetchPreferences(): Record<string, boolean> {
  try {
    const parsed = JSON.parse(localStorage.getItem(PREFETCH_STORAGE_KEY) ?? '{}') as Record<string, unknown>;
    return Object.fromEntries(Object.entries(parsed).filter((entry): entry is [string, boolean] => typeof entry[1] === 'boolean'));
  } catch {
    return {};
  }
}

/** Turns the background preparation on or off for a service and remembers the choice. */
export function setPrefetchPreference(providerId: string, enabled: boolean, orchestrator: LibraryOrchestrator = libraryOrchestrator): void {
  orchestrator.setPrefetch(providerId, enabled);
  try {
    localStorage.setItem(PREFETCH_STORAGE_KEY, JSON.stringify({ ...readPrefetchPreferences(), [providerId]: enabled }));
  } catch {
    // The choice just is not remembered.
  }
}

for (const [providerId, enabled] of Object.entries(readPrefetchPreferences())) {
  try { libraryOrchestrator.setPrefetch(providerId, enabled); } catch { /* a provider that is no longer registered */ }
}

/** A reactive view of the orchestrator for Vue components; stops listening with the scope. */
export function useLibrarySnapshot(orchestrator: LibraryOrchestrator = libraryOrchestrator): ShallowRef<LibrarySyncSnapshot> {
  const snapshot = shallowRef(orchestrator.getSnapshot());
  const stop = orchestrator.subscribe(() => { snapshot.value = orchestrator.getSnapshot(); });
  onScopeDispose(stop);
  return snapshot;
}
