import { gift } from '../scenes';
import { dots } from './look';

export const mountGift = (canvas: HTMLCanvasElement, options: Parameters<typeof gift>[2] = {}) => gift(dots({ coarse: 1.7 }), canvas, options);
