import { banner } from '../scenes';
import { acrylic } from './look';

export const bannerScene = (canvas: HTMLCanvasElement) => banner(acrylic(), canvas);
