/** What the canvas drawings paint with, per theme: a canvas cannot take colour roles from CSS, so they are here.
 *  Dark is what they always drew. In light the lines and dots are deeper: the lime disappears on a light page. */
type Rgb = [number, number, number];

export interface VisualizerPalette {
  /** Bass, voice and energy. */
  arcs: [Rgb, Rgb, Rgb];
  /** An arc that is not reacting. */
  rest: Rgb;
  text: string;
  line: string;
  mark: string;
  bars: { top: Rgb; middle: Rgb; hot: Rgb; low: string; foot: string };
  spectrogram: { background: string; sweep: string; lightness: (energy: number) => number };
}

const DARK: VisualizerPalette = {
  arcs: [[255, 95, 85], [193, 166, 255], [185, 243, 107]],
  rest: [103, 119, 151],
  text: '#dce2ec',
  line: '#8d95a5',
  mark: '#dce2ec66',
  bars: { top: [200, 255, 109], middle: [185, 243, 107], hot: [255, 95, 85], low: '#75df7d', foot: 'rgba(70, 141, 149, .18)' },
  spectrogram: { background: '#03070b', sweep: '90, 220, 190', lightness: (energy) => 35 + energy * 35 },
};

const LIGHT: VisualizerPalette = {
  arcs: [[214, 66, 54], [124, 82, 214], [78, 138, 20]],
  rest: [112, 122, 144],
  text: '#23272e',
  line: '#6a6f79',
  mark: '#23272e55',
  bars: { top: [74, 125, 22], middle: [92, 150, 30], hot: [214, 66, 54], low: '#4a9c5c', foot: 'rgba(70, 141, 149, .22)' },
  // On a light page more energy is a deeper colour, not a brighter one.
  spectrogram: { background: '#f6f5f1', sweep: '30, 140, 115', lightness: (energy) => 72 - energy * 38 },
};

const light = () => typeof document !== 'undefined' && document.documentElement.dataset.theme === 'light';

export const visualizerPalette = () => (light() ? LIGHT : DARK);
export const rgb = (color: Rgb) => `rgb(${color.join(', ')})`;

/** Calls back when the theme changes, so a drawing that is standing still is painted again. */
export function onThemeChange(redraw: () => void) {
  if (typeof MutationObserver === 'undefined') return () => {};
  const observer = new MutationObserver(redraw);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
  return () => observer.disconnect();
}
