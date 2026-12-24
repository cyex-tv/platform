import type { ArtKind } from '$lib/subscription/pieces';
import { mountPiece, type Options } from '$lib/subscription/stage';
import { crystal } from './look';

export const mountArt = (canvas: HTMLCanvasElement, kind: ArtKind, options: Options = {}) => mountPiece(() => crystal(1), canvas, kind, options);
