import { logo } from '../scenes';
import { dots } from './look';

export const mountLogo = (canvas: HTMLCanvasElement, host: HTMLElement, options: Parameters<typeof logo>[3]) => logo(dots({ coarse: 0.72 }), canvas, host, options);
