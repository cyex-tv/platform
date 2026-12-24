// The 3D pieces in chrome: open frames in black chrome (chrome.ts) that mirror a studio's soft
// boxes and the neon beside them, round a neon line in the accent (no haze behind it: a flat glow
// card cut through the metal as the piece turned). Loaded on its own (dynamic import from SubArt,
// capable devices only), so three.js stays out of the page's first bundle.
import { Color, Mesh, MeshBasicMaterial, type BufferGeometry, type Material } from 'three';
import type { Look } from '$lib/art/look';
import { ChromeMaterial } from './chrome';
import { NeonMaterial, neonColors } from './neon';
import type { ArtKind } from './pieces';
import { mountPiece, type Art, type Options } from './stage';

export type { Art, ArtKind };

function chrome(): Look {
  const geos: BufferGeometry[] = [];
  const mats: Material[] = [];
  const own = <T extends Material>(m: T) => (mats.push(m), m);
  const keep = <T extends BufferGeometry>(g: T) => (geos.includes(g) || geos.push(g), g);

  const ink = own(new ChromeMaterial());
  // The coin's face: the same metal in satin, a ground its polished marks stand out on.
  const matte = own(new ChromeMaterial({ satin: true }));
  const relief = own(new ChromeMaterial({ marks: true }));
  const silver = own(new ChromeMaterial({ bright: 0.85 }));
  const metals = [ink, matte, relief, silver];
  const glow = own(new NeonMaterial());
  const face = own(new MeshBasicMaterial({ toneMapped: false }));
  const glowOwn = own(new MeshBasicMaterial({ toneMapped: false, vertexColors: true }));
  const faceBase = new Color();
  const white = new Color(0xffffff);
  const tubes: Mesh[] = []; // what the metal mirrors
  const shine = (m: Mesh) => (tubes.push(m), m);

  return {
    build: {
      ink: (g, finish) => new Mesh(keep(g), finish === 'marks' ? relief : finish === 'silver' ? silver : ink),
      matte: (g) => new Mesh(keep(g), matte),
      neon: (g, mine = false) => shine(new Mesh(keep(g), mine ? glowOwn : glow)),
      glass: (g) => shine(new Mesh(keep(g), face)),
    },
    built() {
      for (const m of metals) m.mirror(tubes);
    },
    paint(light, accent) {
      const neon = neonColors(accent, light);
      glow.edge = neon.edge;
      glow.core = neon.core;
      faceBase.copy(neon.face);
      face.color.copy(faceBase);
      for (const m of metals) m.paint(light, neon);
    },
    frame({ level, flash, camera }) {
      glow.flash = flash;
      face.color.copy(faceBase).lerp(white, flash);
      for (const m of metals) {
        m.level = level;
        m.track(camera);
      }
    },
    dispose() {
      for (const g of geos) g.dispose();
      for (const m of mats) m.dispose();
    },
  };
}

export const mountArt = (canvas: HTMLCanvasElement, kind: ArtKind, options: Options = {}): Art => mountPiece(chrome, canvas, kind, options);
