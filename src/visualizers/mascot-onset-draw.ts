/** Draws the mascot of the new logic: the same three arcs and dots, each pair at its own depth. */
import { drawingOrder, type ArcMotion } from './mascot-onset-response';
import { rgb, visualizerPalette } from './visualizer-palette';
import { t } from '../i18n/current';

const RADII = [[0.25, 0.14], [0.31, 0.18], [0.37, 0.22]] as const;
const NAMES = ['arcs.bass', 'arcs.voice', 'arcs.energy'] as const;

export interface MascotOnsetLook {
  width: number;
  height: number;
  rotation: number;
  /** How much of a hit becomes size ("Força de aproximação" times "Distância do movimento"). */
  depthGain: number;
  intensity: number;
  /** The three lights that show when each range fires. */
  indicators: boolean;
  /** The direct mode counts no hits. */
  direct?: boolean;
}

export function drawOnsetMascot(context: CanvasRenderingContext2D, arcs: ArcMotion[], look: MascotOnsetLook) {
  const { width, height, rotation, intensity } = look;
  const size = Math.min(width, height);
  const { arcs: colors, rest } = visualizerPalette();
  context.save();
  context.translate(width / 2, height / 2);
  // The whole body only breathes with the kick.
  const breath = 1 + Math.max(0, arcs[0]!.depth) * 0.04 * look.depthGain;
  context.scale(breath, breath);
  for (const index of drawingOrder(arcs)) {
    const arc = arcs[index]!;
    const forward = Math.min(1, Math.max(0, arc.depth));
    const scale = Math.max(0.85, 1 + arc.depth * 0.26 * look.depthGain);
    const lit = Math.min(1, Math.max(forward, arc.presence * 0.8) * intensity);
    const peak = colors[index]!;
    const color = `rgb(${peak.map((value, channel) => Math.round(rest[channel]! + (value - rest[channel]!) * lit)).join(', ')})`;
    const [radiusX, radiusY] = [size * RADII[index]![0] * scale, size * RADII[index]![1] * scale];
    const orientation = rotation + index * (Math.PI / 3);

    context.save();
    context.rotate(orientation);
    context.globalAlpha = Math.min(1, 0.3 + arc.presence * 0.3 + forward * 0.4);
    context.strokeStyle = color;
    context.lineWidth = Math.max(1.5, size * (0.003 + arc.presence * 0.002 + forward * 0.007));
    if (forward > 0.15) {
      context.shadowColor = `rgb(${peak.join(', ')})`;
      context.shadowBlur = 22 * forward;
    }
    context.beginPath();
    context.ellipse(0, 0, radiusX, radiusY, 0, 0, Math.PI * 2);
    context.stroke();

    // The dot travels with its own arc.
    const angle = rotation * (index === 0 ? 2.1 : 1.45 + index * 0.12) + index * 2.1;
    context.beginPath();
    context.fillStyle = `rgb(${peak.join(', ')})`;
    context.globalAlpha = Math.min(1, (0.55 + forward * 0.45) * intensity);
    context.shadowColor = `rgb(${peak.join(', ')})`;
    context.shadowBlur = 8 + forward * 18;
    context.arc(Math.cos(angle) * radiusX, Math.sin(angle) * radiusY, Math.max(3, size * 0.011 * (1 + forward * 0.8)), 0, Math.PI * 2);
    context.fill();
    context.restore();
  }
  context.restore();
  if (look.indicators) drawIndicators(context, arcs, width, height, !look.direct);
}

function drawIndicators(context: CanvasRenderingContext2D, arcs: ArcMotion[], width: number, height: number, counted: boolean) {
  const size = Math.min(width, height);
  const text = Math.max(11, size * 0.018);
  const palette = visualizerPalette();
  context.save();
  context.font = `600 ${text}px "DM Sans", sans-serif`;
  context.textBaseline = 'middle';
  context.textAlign = 'left';
  // In the lower left corner, where an arc that leaps forward does not reach.
  arcs.forEach((arc, index) => {
    const x = text * 2;
    const y = height - text * (2 + (arcs.length - 1 - index) * 1.8);
    const color = rgb(palette.arcs[index]!);
    context.globalAlpha = 0.18 + arc.flash * 0.82;
    context.fillStyle = color;
    context.beginPath();
    context.arc(x, y, text * 0.55, 0, Math.PI * 2);
    context.fill();
    context.globalAlpha = 0.75;
    context.fillStyle = palette.text;
    const name = t(NAMES[index]!);
    context.fillText(counted ? `${name} ${arc.hits}` : name, x + text, y);
  });
  context.restore();
}
