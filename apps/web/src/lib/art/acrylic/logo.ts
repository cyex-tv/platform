import { logo } from '../scenes';
import { acrylic } from './look';

export const mountLogo = (canvas: HTMLCanvasElement, host: HTMLElement, options: Parameters<typeof logo>[3]) => logo(acrylic(), canvas, host, options);
