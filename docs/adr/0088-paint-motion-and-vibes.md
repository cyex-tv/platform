# 0088. Paints that change shape, and generator vibes

The owner (2026/12/22) didn't want animated paints that are "a 2D picture moving around": Liquid metal, Clouds, Smoke, Marble and about twenty other noise layers animated by shifting the same noise texture round a circle (`flowXY`, `flow`, `churn`), so the picture itself never changed. The generator's From colours mode also made one layer per paint, cycling through a fixed list of styles. The owner asked for real transformation, layered overlays and textures, and themes to follow (winter, autumn, chill, …).

## Decision

- **Time is a noise axis.** `core.js` has periodic 3D value noise (`vnoise3`, `fbm3`, `ridged3`). A layer reads it at `z = evoZ(t, cycles, period)`: the time axis wraps with `period`, so frame 0 and the last frame meet without a seam, and in between the field changes shape (blobs grow, split and merge). `evoPeriod(amount)` turns a layer's Churn into a period (2 to 4 cells per loop).
- **Every noise layer that slid now evolves** (24 in all): `clouds`, `smoke`, `marble`, `aurora`, `holo`, `opal` (library); `silk`, `liquid`, `topo` (more); `oceanSwell`, `lavaCrust`, `frostCrystals`, `lightShafts`, `oilSlick`, `dappledLight`, `nebula`, `sunGranules`, `thunderstorm` (nature); `copperPatina`, `damascus`, `nacre`, `roseGold`, `zebraPrint`, `camoPattern` (surfaces). Their params stay the same, so saved projects still open. Scrolling on purpose (Drift, a gradient's Speed) is unchanged.
- **New pack `packs/motion.js`, "Living motion"**: Molten metal (a melting height field lit as metal: normals, reflection, highlights), Lava lamp (metaballs that merge and split), Flowing ink (noise warped by noise), Living cells (cells that grow and shrink), Pool light (caustics that reform) and Glowing gas.
- **Vibes** (`paint-studio/vibes.ts`): 16 themes, each with palettes, a weighted pool of base layers, a chance of a second field blended in, overlays (snow, snowflakes, leaves, petals, embers, bubbles, rain, sparkles, light), effects and textures (one per group: light, glow, dark, texture, colour, warp) and a tempo. From colours, the vibe gives the structure and every colour stays a tone of a chosen one: no colour emoji, no hue cycle. At random it also gives the colours, and a paint that would be too dark or too light under a name is re-rolled (Surprise's measure). Gradients get a flow warp so they bend while they move.

## Consequences

- Seeds give different paints than before. The generator's history keeps the whole paint (not the seed), so kept and saved paints don't change; the seed snapshot test was updated on purpose.
- A studio project that uses a converted layer looks different when it is opened again (its motion changes shape instead of sliding). Published paints are rendered files and don't change.
- 3D noise costs about twice 2D noise. A 256×64 loop of 50 frames renders the heaviest new layer (Molten metal) in about 0,6 s in Node.
- `motion.test.ts` checks that every converted and new layer loops without a seam, keeps moving, and changes shape (no shift of the first frame matches the middle one), and that vibes follow their theme.
