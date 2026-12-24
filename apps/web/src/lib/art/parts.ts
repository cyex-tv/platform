// Turns the pieces' finished geometries into parts of a look that draws its own shapes; one drawn
// before is reused.
import { Group, type BufferGeometry, type Object3D } from 'three';
import type { SharpLook } from './look';
import { shapeOf, type Solid, type Sweep } from './shape';

export function partsOf(solid: (s: Solid, lit: boolean) => Object3D, sweep: (s: Sweep, lit: boolean) => Object3D): SharpLook['build'] {
  const known = new Map<BufferGeometry, Object3D[]>();
  const part = (g: BufferGeometry, lit: boolean): Object3D => {
    const had = known.get(g)?.[Number(lit)];
    if (had) return had.clone();
    const shape = shapeOf(g);
    const o = !shape ? new Group() : 'solid' in shape ? solid(shape.solid, lit) : sweep(shape.sweep, lit);
    const pair = known.get(g) ?? [];
    pair[Number(lit)] = o;
    known.set(g, pair);
    g.dispose();
    return o;
  };
  return { ink: (g) => part(g, false), matte: (g) => part(g, false), neon: (g) => part(g, true), glass: (g) => part(g, true) };
}
