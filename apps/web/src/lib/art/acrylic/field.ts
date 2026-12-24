import { field } from '../scenes';
import { acrylic } from './look';

export const mountField = (canvas: HTMLCanvasElement, host: HTMLElement, options: Parameters<typeof field>[3]) => field(acrylic(), canvas, host, options);
