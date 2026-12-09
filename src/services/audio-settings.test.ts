import { beforeEach, describe, expect, it, vi } from 'vitest';
import { applyAudioSettings, EQ_FREQUENCIES, EQ_PRESETS, formatDb, formatFrequency, loadAudioSettings, matchingPreset, sanitizeAudioSettings } from './audio-settings';

// Node has a localStorage of its own that is empty without a file: a plain one in memory stands in.
beforeEach(() => {
  const stored = new Map<string, string>();
  vi.stubGlobal('localStorage', { getItem: (key: string) => stored.get(key) ?? null, setItem: (key: string, value: string) => void stored.set(key, value) });
});

describe('audio settings', () => {
  it('starts off and flat, also when the stored value is broken', () => {
    const flat = { enabled: false, gainsDb: Array(10).fill(0), gainDb: 0, normalize: true };
    expect(loadAudioSettings()).toEqual(flat);
    localStorage.setItem('vibedeck:audio-settings', '{oops');
    expect(loadAudioSettings()).toEqual(flat);
  });

  it('limits the values and completes missing bands', () => {
    const settings = sanitizeAudioSettings({ enabled: 'yes', gainsDb: [40, -40, 'x', 3], gainDb: Infinity });
    expect(settings.enabled).toBe(false);
    expect(settings.gainsDb).toEqual([12, -12, 0, 3, 0, 0, 0, 0, 0, 0]);
    expect(settings.gainDb).toBe(0);
  });

  it('keeps the choice on the device', async () => {
    const chosen = { enabled: true, gainsDb: EQ_PRESETS[1]!.gainsDb, gainDb: -3, normalize: false };
    await applyAudioSettings(chosen, false);
    expect(loadAudioSettings()).toEqual(chosen);
  });

  it('normalizes unless it was turned off', () => {
    expect(sanitizeAudioSettings({}).normalize).toBe(true);
    expect(sanitizeAudioSettings({ normalize: 'no' }).normalize).toBe(true);
    expect(sanitizeAudioSettings({ normalize: false }).normalize).toBe(false);
  });

  it('has presets of the right size and names the one in use', () => {
    expect(EQ_PRESETS.every((preset) => preset.gainsDb.length === EQ_FREQUENCIES.length)).toBe(true);
    expect(matchingPreset(Array(10).fill(0))).toBe('flat');
    expect(matchingPreset([1, ...Array(9).fill(0)])).toBeNull();
  });

  it('formats values for the screen', () => {
    expect([formatDb(3), formatDb(0), formatDb(-6), formatFrequency(62), formatFrequency(16000)]).toEqual(['+3 dB', '0 dB', '-6 dB', '62 Hz', '16 kHz']);
  });
});
