import { field } from '../scenes';
import { crystal } from './look';

export const mountField = (canvas: HTMLCanvasElement, host: HTMLElement, options: Parameters<typeof field>[3]) => field(crystal(2), canvas, host, options);
