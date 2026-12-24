import { banner } from '../scenes';
import { dots } from './look';

export const bannerScene = (canvas: HTMLCanvasElement) => banner(dots({ coarse: 7 }), canvas, dots({ coarse: 16, bright: 0.42 }));
