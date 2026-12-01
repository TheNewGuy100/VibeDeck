import { rangeLevel } from './audio-bands';

export interface MascotAudioBands {
  bassMinHz: number;
  bassMaxHz: number;
  voiceMinHz: number;
  voiceMaxHz: number;
  energyMinHz: number;
  energyMaxHz: number;
  sampleRate?: number;
}

export interface MascotAudioResponse {
  bass: number;
  beat: number;
  depth: number;
  voice: number;
  energy: number;
}

export interface MascotAudioResponseState extends MascotAudioResponse {
  previousBass: number;
  bassMean: number;
  hasBassSample: boolean;
  lastTimeMs: number | undefined;
}

export const MASCOT_ARC_ROLES = ['bass', 'voice', 'energy'] as const;
export type MascotArcRole = typeof MASCOT_ARC_ROLES[number];

// Arc identity is semantic, not amplitude-based. Keeping this mapping explicit
// prevents close responses from changing the arc's color or position.
export function getMascotArcResponses(response: MascotAudioResponse) {
  return MASCOT_ARC_ROLES.map((role) => response[role]);
}

// The native analyzer publishes after each 1024-sample hop (about 21-23 ms at
// common output rates). The UI polls at 33 ms; this deadband filters tiny
// positive bass deltas while the short attack and longer release keep genuine
// beats immediate without making shared depth shimmer between samples.
const BASS_TRANSIENT_DEADBAND = 0.04;
const BASS_ATTACK_MS = 36;
const BASS_RELEASE_MS = 300;
// The bass loudness the beat is measured against: it follows the track over ~0.5 s, so a kick stands
// out of the current level, and a sustained bass slowly becomes the normal level (it does not keep beating).
const BASS_MEAN_MS = 150;
const BASS_ONSET_GAIN = 2;
const BEAT_ATTACK_MS = 14;
const BEAT_RELEASE_MS = 150;
const VOICE_ATTACK_MS = 85;
const VOICE_RELEASE_MS = 380;
const ENERGY_ATTACK_MS = 105;
const ENERGY_RELEASE_MS = 440;

export function createMascotAudioResponseState(): MascotAudioResponseState {
  return { bass: 0, beat: 0, depth: 0, voice: 0, energy: 0, previousBass: 0, bassMean: 0, hasBassSample: false, lastTimeMs: undefined };
}

function smooth(current: number, target: number, deltaMs: number, attackMs: number, releaseMs: number) {
  const timeConstant = target > current ? attackMs : releaseMs;
  const factor = 1 - Math.exp(-deltaMs / timeConstant);
  return current + (target - current) * factor;
}

export function updateMascotAudioResponse(
  state: MascotAudioResponseState,
  levels: number[],
  timeMs: number,
  bands: MascotAudioBands,
): MascotAudioResponse {
  const deltaMs = state.lastTimeMs === undefined ? 16.67 : Math.max(0, timeMs - state.lastTimeMs);
  state.lastTimeMs = timeMs;
  if (!levels.length) {
    state.bass = 0;
    state.beat = 0;
    state.depth = 0;
    state.voice = 0;
    state.energy = 0;
    state.previousBass = 0;
    state.bassMean = 0;
    state.hasBassSample = false;
    return { bass: 0, beat: 0, depth: 0, voice: 0, energy: 0 };
  }

  const { sampleRate } = bands;
  const bassLevel = rangeLevel(levels, bands.bassMinHz, bands.bassMaxHz, sampleRate);
  const voiceLevel = rangeLevel(levels, bands.voiceMinHz, bands.voiceMaxHz, sampleRate);
  const energyLevel = rangeLevel(levels, bands.energyMinHz, bands.energyMaxHz, sampleRate);
  state.bassMean = state.hasBassSample ? smooth(state.bassMean, bassLevel, deltaMs, BASS_MEAN_MS, BASS_MEAN_MS) : bassLevel;
  const onset = state.hasBassSample
    ? Math.max(0, bassLevel - state.bassMean - BASS_TRANSIENT_DEADBAND)
    : 0;
  state.previousBass = bassLevel;
  state.hasBassSample = true;
  const beatTarget = Math.min(1, onset * BASS_ONSET_GAIN);

  state.bass = smooth(state.bass, bassLevel, deltaMs, BASS_ATTACK_MS, BASS_RELEASE_MS);
  state.beat = smooth(state.beat, beatTarget, deltaMs, BEAT_ATTACK_MS, BEAT_RELEASE_MS);
  state.depth = state.beat;
  state.voice = smooth(state.voice, voiceLevel, deltaMs, VOICE_ATTACK_MS, VOICE_RELEASE_MS);
  state.energy = smooth(state.energy, energyLevel, deltaMs, ENERGY_ATTACK_MS, ENERGY_RELEASE_MS);
  return { bass: state.bass, beat: state.beat, depth: state.depth, voice: state.voice, energy: state.energy };
}
