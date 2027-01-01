// What a look (chrome, points of light, lit acrylic, crystal) gives the stage a piece stands on.
import type { Camera, Color, Object3D } from 'three';
import type { Build } from '$lib/subscription/kit';
import type { Solid, Sweep } from './shape';

/** One picture: seconds since the start, how lit (1 at rest), a success's flash, the lens and the height in pixels. */
export type Frame = { t: number; level: number; flash: number; camera: Camera; height: number };

export type Look = {
  /** Turns a shape into a part of the piece. */
  build: Omit<Build, 'root'>;
  /** Parts are seen through: nothing hides behind another. */
  clear?: boolean;
  /** Every part is there. */
  built?(): void;
  /** `accent`: the theme's own. */
  paint(light: boolean, accent: Color): void;
  frame(f: Frame): void;
  dispose(): void;
};

/** A look that draws shapes its own way (not a skin over the chrome's meshes), so the bigger scenes can use it too. */
export type SharpLook = Look & {
  solid(s: Solid, lit: boolean): Object3D;
  sweep(s: Sweep, lit: boolean): Object3D;
  /** Far parts fade out between these distances from the eye. */
  fog(near: number, far: number): void;
};
