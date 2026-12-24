import { banner } from '../scenes';
import { dots } from './look';

export const bannerScene = (canvas: HTMLCanvasElement) => banner(dots({ coarse: 1.9 }), canvas);
