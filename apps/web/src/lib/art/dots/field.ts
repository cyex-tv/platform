import { field } from '../scenes';
import { dots } from './look';

export const mountField = (canvas: HTMLCanvasElement, host: HTMLElement, options: Parameters<typeof field>[3]) => field(dots({ coarse: 2.6, lens: 0.5 }), canvas, host, options);
