import {
  AgXToneMapping, AmbientLight, DirectionalLight, Group, Mesh, MeshPhysicalMaterial,
  OrthographicCamera, PMREMGenerator, Scene, WebGLRenderer, Sprite, SpriteMaterial, CanvasTexture,
} from 'three';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { BARS, CENTER } from '../home/logo';
import { frame } from '../home/logo-frame';
import { advance, bounds, seed, tilt, TURN_SECONDS } from './orbit';

export function bannerScene(canvas: HTMLCanvasElement) {
  const renderer = new WebGLRenderer({ canvas, alpha: true, antialias: true, powerPreference: 'low-power' });
  renderer.toneMapping = AgXToneMapping;
  renderer.toneMappingExposure = 1.18;
  const scene = new Scene();
  const camera = new OrthographicCamera(-16, 16, 16, -16, 0.1, 250);
  camera.position.z = 100;
  const room = new RoomEnvironment();
  const generator = new PMREMGenerator(renderer);
  const env = generator.fromScene(room, 0.04);
  scene.environment = env.texture;
  generator.dispose();
  room.dispose();

  const ink = new MeshPhysicalMaterial({ roughness: 0.37, clearcoat: 0.7, clearcoatRoughness: 0.16, metalness: 0.23 });
  const lit = new MeshPhysicalMaterial({ toneMapped: false, roughness: 0.25, clearcoat: 0.65, emissiveIntensity: 0.5 });
  const geometries = [frame(BARS[0]), frame(BARS[1])];
  scene.add(new AmbientLight(0xffffff, 0.35));
  for (const [x, y, z, intensity] of [[-40, 50, 60, 1.7], [35, -12, -40, 1.35]]) {
    const light = new DirectionalLight(0xffffff, intensity);
    light.position.set(x, y, z);
    scene.add(light);
  }

  const halo = document.createElement('canvas');
  halo.width = 128;
  halo.height = 64;
  const ctx = halo.getContext('2d')!;
  ctx.scale(2, 1);
  const gradient = ctx.createRadialGradient(32, 32, 0, 32, 32, 32);
  gradient.addColorStop(0, '#fff');
  gradient.addColorStop(0.43, '#ffffff66');
  gradient.addColorStop(1, '#ffffff00');
  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, 64, 64);
  const map = new CanvasTexture(halo);
  const glow = new SpriteMaterial({ map, transparent: true, depthWrite: false, opacity: 0.33 });
  function bar(parent: Group | Scene, on: boolean) {
    const mesh = new Mesh(geometries[Number(on)], on ? lit : ink);
    parent.add(mesh);
    if (on) {
      const sprite = new Sprite(glow);
      sprite.scale.set(31, 17, 1);
      mesh.add(sprite);
    }
    return mesh;
  }
  const model = new Group(), axle = new Group();
  scene.add(model);
  model.add(axle);
  model.rotation.z = tilt;
  for (const b of BARS) {
    bar(axle, b.lit).position.set(b.x + b.w / 2 - CENTER.x, CENTER.y - b.y - b.h / 2, 0);
  }

  let pieces = seed(0);
  let meshes: Mesh[] = [];
  let half = 0, elapsed = 0, prev = 0, id = 0;
  function draw(dt: number) {
    elapsed += dt;
    axle.rotation.y = 0.36 + elapsed * 2 * Math.PI / TURN_SECONDS;
    advance(pieces, half, axle.rotation.y, dt);
    pieces.forEach((o, i) => {
      const m = meshes[i];
      m.position.set(o.x, o.y, 0);
      m.rotation.set(0.3 + i * 0.13 + elapsed * 0.055, i * 0.7 + elapsed * 0.06, o.angle);
    });
    renderer.render(scene, camera);
  }
  function loop(now: number) {
    id = requestAnimationFrame(loop);
    if (now - prev < 32) return;
    draw(prev ? Math.min(0.065, (now - prev) / 1000) : 0);
    prev = now;
  }
  function theme() {
    const root = getComputedStyle(document.documentElement);
    ink.color.set(root.getPropertyValue('--mark-ink').trim());
    lit.color.set(root.getPropertyValue('--accent').trim());
    lit.emissive.copy(lit.color);
    glow.color.copy(lit.color);
    draw(0);
  }
  const observer = new MutationObserver(theme);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
  theme();

  return {
    resize(w: number, h: number) {
      const area = bounds(w, h);
      if (!area.scale) return;
      const dpi = Math.min(2, devicePixelRatio * 1.6);
      renderer.setSize(Math.ceil(w * dpi), Math.ceil(h * dpi), false);
      camera.right = w / (2 * area.scale);
      camera.left = -camera.right;
      camera.top = h / (2 * area.scale);
      camera.bottom = -camera.top;
      camera.updateProjectionMatrix();
      half = area.halfWidth;
      for (const m of meshes) scene.remove(m);
      pieces = seed(half);
      meshes = pieces.map((o) => {
        const m = bar(scene, o.lit);
        m.scale.setScalar(o.size);
        return m;
      });
      draw(0);
    },
    run(playing: boolean) {
      cancelAnimationFrame(id);
      prev = 0;
      if (playing) id = requestAnimationFrame(loop);
    },
    dispose() {
      cancelAnimationFrame(id);
      observer.disconnect();
      for (const resource of [...geometries, ink, lit, map, glow, env, renderer]) resource.dispose();
    },
  };
}
