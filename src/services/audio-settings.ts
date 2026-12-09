/**
 * Equalizer and gain: what the user chose, kept on this device and sent to the native audio engine, which
 * applies it to everything it plays (see src-tauri/src/audio/equalizer.rs).
 */
import { invoke } from './native';
import type { MessageKey } from '../i18n';

/** Center of each band, in Hz. Same order as in the engine. */
export const EQ_FREQUENCIES = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;
export const EQ_LIMIT_DB = 12;
export const EQ_STEP_DB = 1;

export interface AudioSettings {
  enabled: boolean;
  /** One value per band of EQ_FREQUENCIES, in dB. */
  gainsDb: number[];
  /** Applied with the equalizer off too, in dB. */
  gainDb: number;
  /** Brings every track to the same loudness (on unless turned off). */
  normalize: boolean;
}

export interface EqPreset { id: string; label: MessageKey; gainsDb: number[] }

export const EQ_PRESETS: EqPreset[] = [
  { id: 'flat', label: 'eq.preset.flat', gainsDb: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  { id: 'bass', label: 'eq.preset.bass', gainsDb: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0] },
  { id: 'treble', label: 'eq.preset.treble', gainsDb: [0, 0, 0, 0, 0, 1, 2, 4, 5, 6] },
  { id: 'vocal', label: 'eq.preset.vocal', gainsDb: [-3, -2, -1, 1, 3, 4, 3, 2, 0, -1] },
  { id: 'loudness', label: 'eq.preset.loudness', gainsDb: [5, 4, 1, 0, -1, -1, 0, 2, 4, 4] },
];

const STORAGE_KEY = 'vibedeck:audio-settings';

const toDb = (value: unknown) => (typeof value === 'number' && Number.isFinite(value) ? Math.min(EQ_LIMIT_DB, Math.max(-EQ_LIMIT_DB, value)) : 0);

/** Anything stored or typed becomes valid settings. */
export function sanitizeAudioSettings(value: unknown): AudioSettings {
  const input = (value && typeof value === 'object' ? value : {}) as Partial<AudioSettings>;
  const gains = Array.isArray(input.gainsDb) ? input.gainsDb : [];
  return { enabled: input.enabled === true, gainsDb: EQ_FREQUENCIES.map((_, band) => toDb(gains[band])), gainDb: toDb(input.gainDb), normalize: input.normalize !== false };
}

export function loadAudioSettings(): AudioSettings {
  try {
    return sanitizeAudioSettings(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null'));
  } catch {
    return sanitizeAudioSettings(null);
  }
}

/** The preset whose values are the current ones, if any. */
export function matchingPreset(gainsDb: number[]): string | null {
  return EQ_PRESETS.find((preset) => preset.gainsDb.every((value, band) => value === gainsDb[band]))?.id ?? null;
}

export function formatDb(value: number): string {
  return `${value > 0 ? '+' : ''}${value} dB`;
}

export function formatFrequency(hz: number): string {
  return hz >= 1000 ? `${hz / 1000} kHz` : `${hz} Hz`;
}

/** Saves the settings and hands them to the engine. Outside the app (tests, a plain browser) only saves. */
export async function applyAudioSettings(settings: AudioSettings, native: boolean): Promise<void> {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Without storage the choice lasts until the app closes.
  }
  if (native) {
    await invoke('set_audio_equalizer', { request: settings });
    await invoke('set_audio_normalization', { enabled: settings.normalize });
  }
}
