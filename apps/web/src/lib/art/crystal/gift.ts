import { gift } from '../scenes';
import { crystal } from './look';

export const mountGift = (canvas: HTMLCanvasElement, options: Parameters<typeof gift>[2] = {}) => gift(crystal(), canvas, options);
