import type { BufferGeometry, ExtrudeGeometry } from 'three';
import { toCreasedNormals } from 'three/examples/jsm/utils/BufferGeometryUtils.js';

/**
 * An extruded shape (still facing z) shaded as polished metal: smooth over curves and sharp at
 * corners, so a rounded side mirrors the lights as one sheet and not in ridges, while the front and
 * back stay truly flat. Takes `raw` over.
 */
export function polished(raw: ExtrudeGeometry): BufferGeometry {
  // Drawn large for this: toCreasedNormals takes points within 0.01 of each other for one.
  const big = 100;
  const g = toCreasedNormals(raw.scale(big, big, big), 0.5).scale(1 / big, 1 / big, 1 / big);
  raw.dispose();
  g.computeBoundingBox();
  const { min, max } = g.boundingBox!;
  const at = g.getAttribute('position');
  const normal = g.getAttribute('normal');
  for (let i = 0; i < at.count; i += 3) {
    for (const [z, way] of [[max.z, 1], [min.z, -1]]) {
      if ([0, 1, 2].every((k) => Math.abs(at.getZ(i + k) - z) < 1e-4)) for (let k = 0; k < 3; k++) normal.setXYZ(i + k, 0, 0, way);
    }
  }
  return g;
}
