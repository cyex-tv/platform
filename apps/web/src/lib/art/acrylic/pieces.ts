import type { ArtKind } from '$lib/subscription/pieces';
import { mountPiece, type Options } from '$lib/subscription/stage';
import { acrylic } from './look';

export const mountArt = (canvas: HTMLCanvasElement, kind: ArtKind, options: Options = {}) => mountPiece(acrylic, canvas, kind, options);
