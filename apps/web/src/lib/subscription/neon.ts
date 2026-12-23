import { Color, ShaderMaterial } from 'three';

// The hero logo's neon for the smaller pieces: the accent at a rod's edges, running to a bright core
// along the middle, where the eye looks straight into it. Not tone mapped, which would pull the
// accent toward cyan.
export class NeonMaterial extends ShaderMaterial {
  constructor() {
    super({
      toneMapped: false,
      uniforms: { uEdge: { value: new Color() }, uCore: { value: new Color() }, uFlash: { value: 0 } },
      vertexShader: `
        varying vec3 vNormal;
        varying vec3 vEye;
        void main() {
          vec4 at = modelViewMatrix * vec4(position, 1.0);
          vNormal = normalMatrix * normal;
          vEye = -at.xyz;
          gl_Position = projectionMatrix * at;
        }`,
      fragmentShader: `
        uniform vec3 uEdge;
        uniform vec3 uCore;
        uniform float uFlash;
        varying vec3 vNormal;
        varying vec3 vEye;
        void main() {
          float facing = abs(dot(normalize(vNormal), normalize(vEye)));
          vec3 light = mix(uEdge, uCore, smoothstep(0.62, 1.0, facing));
          gl_FragColor = vec4(mix(light, vec3(1.0), uFlash), 1.0);
          #include <colorspace_fragment>
        }`,
    });
  }
  set edge(c: Color) {
    this.uniforms.uEdge.value.copy(c);
  }
  set core(c: Color) {
    this.uniforms.uCore.value.copy(c);
  }
  /** How far it is washed out to white: a success's flash. */
  set flash(n: number) {
    this.uniforms.uFlash.value = n;
  }
}

/** The neon's colours for an accent: a rod's edge and core, and a flat lit face. */
export function neonColors(accent: Color, light: boolean): { edge: Color; core: Color; face: Color } {
  // Toward a pale light of the accent's own hue rather than white, which turned the blue lavender.
  const hue = { h: 0, s: 0, l: 0 };
  accent.getHSL(hue);
  const pale = new Color().setHSL(hue.h - (light ? 0 : 0.085), 1, light ? 0.8 : 0.84);
  return {
    // On white the light has to be drawn in colour: a deeper edge and a core that stays the accent's.
    edge: light ? accent.clone().multiplyScalar(0.72) : accent.clone(),
    core: accent.clone().lerp(pale, light ? 0.25 : 0.85),
    face: accent.clone().lerp(pale, light ? 0.05 : 0.14),
  };
}
