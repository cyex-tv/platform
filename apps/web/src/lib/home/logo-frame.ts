// The logo's open bars as 3D geometry, shared by the 3D logo (logo-scene.ts) and the hero's
// backdrop (hero-field.ts), so the backdrop's frames are the logo's own: one body each, a
// rectangle with a rectangular hole, extruded with a rounded bevel. Small on its own, so the
// backdrop doesn't load the logo's whole scene.
import { ExtrudeGeometry, Path, Shape } from 'three';
import { STROKE, type Bar } from './logo';

export const DEPTH = 4.2; // how deep each frame is, in grid units (a bar is 6 tall)
const BEVEL = 0.46; // the rounded edge: big and finely divided, so it catches a line of light
const BEVEL_STEPS = 8;

/** One open bar: a rectangle with a rectangular hole, extruded with a rounded bevel, centred on its own middle; `inset` shrinks it all round. */
export function frame(b: Bar, inset = 0): ExtrudeGeometry {
  // The bevel grows the outline, so the shape is drawn that much smaller to keep the footprint.
  const bevel = BEVEL - inset * 0.5;
  const w = b.w / 2 - inset - bevel;
  const h = b.h / 2 - inset - bevel;
  const iw = b.w / 2 - STROKE + inset + bevel;
  const ih = b.h / 2 - STROKE + inset + bevel;
  const outer = new Shape().moveTo(-w, -h).lineTo(w, -h).lineTo(w, h).lineTo(-w, h).lineTo(-w, -h);
  outer.holes.push(new Path().moveTo(-iw, -ih).lineTo(-iw, ih).lineTo(iw, ih).lineTo(iw, -ih).lineTo(-iw, -ih));
  const body = DEPTH - inset * 2 - bevel * 2;
  const geo = new ExtrudeGeometry(outer, { depth: body, bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel * 0.92, bevelSegments: BEVEL_STEPS, curveSegments: 1 });
  geo.translate(0, 0, -body / 2);
  return geo;
}

