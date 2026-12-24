import { gift } from '../scenes';
import { acrylic } from './look';

export const mountGift = (canvas: HTMLCanvasElement, options: Parameters<typeof gift>[2] = {}) => gift(acrylic(), canvas, options);
