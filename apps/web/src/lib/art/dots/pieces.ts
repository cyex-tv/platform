import type { ArtKind } from '$lib/subscription/pieces';
import { mountPiece, type Options } from '$lib/subscription/stage';
import { dots } from './look';

/** Shown small, a piece gets fewer, bigger points: at full density its lines would run together. */
export const coarseFor = (height: number) => Math.min(1.9, Math.max(1, 1 + (300 - (height || 300)) / 170));

export const mountArt = (canvas: HTMLCanvasElement, kind: ArtKind, options: Options = {}) =>
  mountPiece(() => dots({ coarse: coarseFor(canvas.clientHeight) }), canvas, kind, options);
