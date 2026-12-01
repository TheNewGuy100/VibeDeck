/** The values of the visualizer's controls before anyone touches them. */
export const VISUALIZER_DEFAULTS = {
  visualizerSensitivity: 1,
  visualizerSmoothing: 0,
  visualizerIntensity: 1,
  visualizerMotion: 2,
  mascotBassSensitivity: 1,
  mascotBassDistance: 1,
  bassMinHz: 20,
  // The three arcs listen apart: low (red, "bass"), middle (green, "energy") and high (purple, "voice").
  bassMaxHz: 359,
  energyMinHz: 359,
  energyMaxHz: 5000,
  voiceMinHz: 5000,
  voiceMaxHz: 20000,
  motionMinHz: 20,
  motionMaxHz: 250,
};
