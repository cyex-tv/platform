import { logo } from '../scenes';
import { crystal } from './look';

export const mountLogo = (canvas: HTMLCanvasElement, host: HTMLElement, options: Parameters<typeof logo>[3]) => logo(crystal(), canvas, host, options);
