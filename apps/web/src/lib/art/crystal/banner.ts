import { banner } from '../scenes';
import { crystal } from './look';

export const bannerScene = (canvas: HTMLCanvasElement) => banner(crystal(1), canvas);
