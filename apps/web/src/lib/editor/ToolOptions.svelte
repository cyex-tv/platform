<script lang="ts">
  // The settings of the tool in hand, or of the picked drawing, in an area of one size: picking
  // another tool or drawing never moves what is under it. A drawing's settings show on the stage
  // while a slider or colour moves, and land as one step.
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import EditorIcon from './EditorIcon.svelte';
  import NumField from './NumField.svelte';
  import Slider from './Slider.svelte';
  import { DRAW_TOOLS, type Brush, type EditorState, type Scope } from './state.svelte';
  import { RATIOS, resizeTurned } from './geometry';
  import { cropRatio, isLine, outSize, resetCrop, setCrop, shapeAngle, shapeBounds, shapesOn, turnShape, type Shape } from './model';
  import { measureText } from './render';
  import { ratioText, shapeOk } from './rules';
  import { PRESETS, readRecent, saveRecent, withRecent } from './colors';
  import { count } from '$lib/format';
  import { onMount, untrack } from 'svelte';

  let { ed }: { ed: EditorState } = $props();
  const uid = $props.id();
  let area = $state<HTMLElement>();
  // Another tool or drawing: its settings come into view if the panel was scrolled past them.
  // Where the whole editor scrolls (narrow windows) nothing moves: the picture is there too.
  $effect(() => {
    void [ed.tool, ed.shape];
    untrack(() => {
      const panel = area?.parentElement;
      if (!area || !panel || !/auto|scroll/.test(getComputedStyle(panel).overflowY)) return;
      const [a, b] = [area.getBoundingClientRect(), panel.getBoundingClientRect()];
      if (a.top < b.top) panel.scrollTop += a.top - b.top;
      else if (a.bottom > b.bottom) panel.scrollTop += Math.min(a.top - b.top, a.bottom - b.bottom);
    });
  });

  const doc = $derived(ed.doc);
  const shape = $derived(doc && ed.shape !== null ? (doc.shapes.find((s: Shape) => s.id === ed.shape) ?? null) : null);
  /** Whose settings these are: the picked drawing's, else the brush's. */
  const kind = $derived<Shape['kind'] | null>(shape?.kind ?? (DRAW_TOOLS.includes(ed.tool) ? (ed.tool as Shape['kind']) : null));
  const boxed = $derived(kind === 'rect' || kind === 'ellipse');
  const now = $derived.by(() => {
    const s = shape;
    const b = ed.brush;
    if (!s) return { ...b, width: kind === 'text' ? b.edge : b.width, rot: 0 };
    return {
      color: s.color,
      fill: s.fill,
      width: s.kind === 'text' && !s.outlined ? 0 : s.width,
      filled: s.filled,
      outlined: s.outlined,
      size: s.size ?? b.size,
      opacity: s.opacity ?? 1,
      soft: s.soft ?? 0,
      radius: s.radius ?? 0,
      rot: shapeAngle(s),
    };
  });
  const side = $derived(Math.max(ed.canvas.w, ed.canvas.h));
  const maxWidth = $derived(Math.max(16, Math.round(side / 6)));

  let measure: CanvasRenderingContext2D | null = null;
  const ctx = () => (measure ??= document.createElement('canvas').getContext('2d')!);

  /** What `patch` changes on drawing `s`: new words or a new size give text a new box. */
  function applied(s: Shape, patch: Partial<Shape>): Partial<Shape> {
    if (s.kind !== 'text') return patch;
    const p = patch.width === undefined ? patch : { ...patch, outlined: patch.width > 0 };
    if (p.text === undefined && p.size === undefined) return p;
    const m = measureText(ctx(), p.text ?? s.text ?? '', p.size ?? s.size ?? 32);
    const b = resizeTurned(shapeBounds(s), s.rot ?? 0, 'se', m.w, m.h);
    return { ...p, pts: [b.x, b.y, b.w, b.h] };
  }

  const BRUSH = ['color', 'fill', 'width', 'filled', 'outlined', 'size', 'opacity', 'soft', 'radius'] as const;
  function style(patch: Partial<Shape>, label: string, live = false) {
    if (live) {
      if (shape) return ed.previewShape((s) => applied(s, patch));
    }
    // The brush keeps it for the next drawing; a picked drawing changes now.
    const b = { ...ed.brush } as Record<string, unknown>;
    for (const k of BRUSH) if (patch[k] !== undefined) b[k === 'width' && kind === 'text' ? 'edge' : k] = patch[k];
    ed.brush = b as Brush;
    if (shape) ed.commitShape((s) => applied(s, patch), label);
  }

  // ---- Colours ----
  let recent = $state<string[]>([]);
  onMount(() => (recent = readRecent()));
  /** The coat the colour row sets, where there are two. */
  let coat = $state<'color' | 'fill'>('color');
  const two = $derived(kind === 'text' || (boxed && now.filled && now.outlined));
  const target = $derived<'color' | 'fill'>(two ? coat : boxed && now.filled ? 'fill' : 'color');
  const coats = $derived([
    { value: 'color' as const, label: kind === 'text' ? 'Text' : 'Line' },
    { value: 'fill' as const, label: kind === 'text' ? 'Outline' : 'Fill' },
  ]);
  const chips = $derived([...recent, ...PRESETS.filter((p) => !recent.includes(p))].slice(0, 12));

  function color(c: string, live = false, keep = true) {
    style({ [target]: c }, target === 'fill' ? (kind === 'text' ? 'Outline color' : 'Fill color') : 'Color', live);
    if (live || !keep) return;
    recent = withRecent(recent, c);
    saveRecent(recent);
  }
  let hex = $state('');
  $effect(() => {
    hex = now[target];
  });
  function setHex() {
    const m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(hex.trim());
    if (!m) hex = now[target];
    else {
      const c = `#${(m[1].length === 3 ? [...m[1]].map((x) => x + x).join('') : m[1]).toLowerCase()}`;
      hex = c;
      if (c !== now[target]) color(c);
    }
  }

  const FILLS = [
    { value: 'line', label: 'Outline' },
    { value: 'fill', label: 'Fill' },
    { value: 'both', label: 'Both' },
  ] as const;
  const fills = $derived(now.filled ? (now.outlined ? 'both' : 'fill') : 'line');

  // ---- Text ----
  let textInput = $state<HTMLTextAreaElement>();
  $effect(() => {
    if (ed.focusText) queueMicrotask(() => {
      textInput?.focus();
      textInput?.select();
    });
  });

  // ---- Frames ----
  const n = $derived(doc?.frames.length ?? 0);
  const few = (k: number) => (k === 1 ? 'This frame' : `${count(k)} frames`);
  const showing = $derived<Scope>(shape ? (shape.frames ? 'frame' : 'all') : ed.scope);
  const showOn = $derived([
    { value: 'all' as const, label: 'All frames' },
    { value: 'frame' as const, label: few(shape?.frames?.length ?? ed.targets.length) },
  ]);

  const NAMES = { pen: 'Pen', line: 'Line', arrow: 'Arrow', rect: 'Rectangle', ellipse: 'Ellipse', text: 'Text' } as const;
  const onFrame = $derived(doc ? [...shapesOn(doc, doc.frames[ed.current]?.id ?? -1)].reverse() : []);

  // ---- Crop ----
  function pickRatio(id: string) {
    ed.ratio = id;
    const r = RATIOS.find((x) => x.id === id)?.ratio;
    if (r && doc) ed.commit(cropRatio(doc, r), `Crop ${id}`);
  }
  const setCropField = (k: 'x' | 'y' | 'w' | 'h', v: number) => {
    if (!doc) return;
    const ratio = RATIOS.find((x) => x.id === ed.ratio)?.ratio;
    const r = { ...doc.crop, [k]: v };
    if (ratio && k === 'w') r.h = Math.round(v / ratio);
    if (ratio && k === 'h') r.w = Math.round(v * ratio);
    ed.commit(setCrop(doc, r), 'Crop');
  };

  const out = $derived(doc ? outSize(doc) : { w: 1, h: 1 });
  const fits = $derived(shapeOk(out.w, out.h, ed.limits));
  const range = $derived(`1:${ed.limits.maxTall} to ${ed.limits.maxAspect}:1`);
</script>

{#if doc}
  <section class="opts" bind:this={area} aria-labelledby="opt-{uid}">
    <div class="head">
      <h3 class="ui-label" id="opt-{uid}">{kind ? NAMES[kind] : ed.tool === 'crop' ? 'Crop' : ed.tool === 'size' ? 'Resize or stretch' : 'Drawings on this frame'}</h3>
      {#if kind}
        <div class="acts" role="group" aria-label="Drawing">
          <button type="button" class="tb" aria-label="Bring forward" title="Bring forward (Ctrl+])" disabled={!ed.canReorder(1)} onclick={() => ed.reorderPicked(1)}><EditorIcon name="forward" size={16} /></button>
          <button type="button" class="tb" aria-label="Send back" title="Send back (Ctrl+[)" disabled={!ed.canReorder(-1)} onclick={() => ed.reorderPicked(-1)}><EditorIcon name="backward" size={16} /></button>
          <button type="button" class="tb" aria-label="Duplicate drawing" title="Duplicate (Ctrl+D)" disabled={!shape} onclick={() => ed.duplicatePicked()}><EditorIcon name="duplicate" size={16} /></button>
          <button type="button" class="tb" aria-label="Delete drawing" title="Delete (Del)" disabled={!shape} onclick={() => ed.deletePicked()}><Icon name="trash" size={16} /></button>
          <button type="button" class="tb" aria-label="Deselect" title="Deselect (Esc)" disabled={!shape} onclick={() => (ed.shape = null)}><Icon name="x" size={16} /></button>
        </div>
      {/if}
    </div>

    {#if kind}
      {#if kind === 'text'}
        <textarea bind:this={textInput} class="ta" rows="2" aria-label="Text" value={shape?.text ?? ''} placeholder={shape ? 'Your text' : 'Click the picture to place text'} disabled={!shape}
          oninput={(e) => style({ text: e.currentTarget.value }, 'Edit text', true)}
          onchange={(e) => style({ text: e.currentTarget.value }, 'Edit text')}></textarea>
      {:else if boxed}
        <Segmented label="Fill or outline" size="s" height={30} options={[...FILLS]} value={fills} onchange={(v) => style({ filled: v !== 'line', outlined: v !== 'fill' }, v === 'both' ? 'Fill and outline' : v === 'fill' ? 'Fill' : 'Outline')} />
      {/if}
      <div class="ink">
        <input class="pick" type="color" value={now[target]} aria-label="Color" title="Pick a color" oninput={(e) => color(e.currentTarget.value, true)} onchange={(e) => color(e.currentTarget.value)} />
        <input class="hex" bind:value={hex} maxlength="7" spellcheck="false" autocomplete="off" aria-label="Color code" onblur={setHex} onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); setHex(); } }} />
        {#if two}<Segmented label="Color of" size="s" height={30} options={coats} value={coat} onchange={(v) => (coat = v)} />{/if}
      </div>
      <div class="chips" role="group" aria-label="Recent colors">
        {#each chips as c (c)}
          <button type="button" class="chip" style:background={c} aria-label="Use {c}" title={c} aria-pressed={now[target] === c} onclick={() => color(c, false, false)}></button>
        {/each}
      </div>
      <div class="sliders">
        {#if kind === 'text'}
          <Slider label="Size" value={now.size} min={4} max={Math.max(64, side)} most={2000} onlive={(v) => style({ size: v }, 'Text size', true)} onset={(v) => style({ size: v }, 'Text size')} />
          <Slider label="Outline" value={now.width} max={Math.max(8, Math.round(maxWidth / 3))} most={400} onlive={(v) => style({ width: v }, 'Outline', true)} onset={(v) => style({ width: v }, 'Outline')} />
        {:else}
          <Slider label="Thickness" value={now.width} min={1} max={maxWidth} most={1000} disabled={boxed && !now.outlined} onlive={(v) => style({ width: v }, 'Thickness', true)} onset={(v) => style({ width: v }, 'Thickness')} />
        {/if}
        <Slider label="Softness" value={now.soft} max={Math.max(8, Math.round(maxWidth / 2))} most={400} onlive={(v) => style({ soft: v }, 'Softness', true)} onset={(v) => style({ soft: v }, 'Softness')} />
        <Slider label="Opacity" unit="%" value={now.opacity * 100} min={1} max={100} onlive={(v) => style({ opacity: v / 100 }, 'Opacity', true)} onset={(v) => style({ opacity: v / 100 }, 'Opacity')} />
        {#if kind === 'rect'}
          <Slider label="Corners" value={now.radius} max={Math.max(8, Math.round(Math.min(ed.canvas.w, ed.canvas.h) / 2))} most={4000} onlive={(v) => style({ radius: v }, 'Round corners', true)} onset={(v) => style({ radius: v }, 'Round corners')} />
        {/if}
        <Slider label="Angle" unit="°" value={now.rot} min={-180} max={180} disabled={!shape} onlive={(v) => ed.previewShape((s) => turnShape(s, v))} onset={(v) => ed.commitShape((s) => turnShape(s, v), 'Rotate drawing')} />
      </div>
      {#if n > 1}
        <div class="show">
          <span class="ui-label" aria-hidden="true">Show on</span>
          <Segmented label="Show on" size="s" height={30} options={showOn} value={showing} onchange={(v) => (shape ? ed.showPickedOn(v) : ed.setScope(v))} />
        </div>
      {/if}
    {:else if ed.tool === 'crop'}
      <div class="ratios" role="group" aria-label="Crop ratio">
        {#each RATIOS as r (r.id)}<button type="button" class="opt" aria-pressed={ed.ratio === r.id} onclick={() => pickRatio(r.id)}>{r.label}</button>{/each}
      </div>
      <div class="grid2">
        <NumField label="Width" name="Crop width" value={doc.crop.w} onset={(v) => setCropField('w', v)} />
        <NumField label="Height" name="Crop height" value={doc.crop.h} onset={(v) => setCropField('h', v)} />
        <NumField label="Left" name="Crop left" value={doc.crop.x} min={0} onset={(v) => setCropField('x', v)} />
        <NumField label="Top" name="Crop top" value={doc.crop.y} min={0} onset={(v) => setCropField('y', v)} />
      </div>
      <p class="hint">Drag the box or its handles, or draw a new one. Shift keeps its shape; arrow keys move it.</p>
      <button type="button" class="ui-btn secondary small" onclick={() => { ed.ratio = 'free'; ed.commit(resetCrop(doc), 'Reset crop'); }}>Reset crop</button>
    {:else if ed.tool === 'size'}
      <p class="fit" class:bad={!fits}>
        <EditorIcon name={fits ? 'pass' : 'fail'} size={16} />
        <span>{#if fits}{ratioText(out.w, out.h)} is within {range}.{:else}{ratioText(out.w, out.h)} is outside {range}. Stretch it back or crop it to upload.{/if}</span>
      </p>
      <p class="hint">Drag a corner to resize, a side to stretch. {ed.keepAspect ? 'Shift unlocks the proportions' : 'Shift keeps the proportions'} while you drag. Arrow keys change the size by 1 px, or 10 px with Shift.</p>
    {:else if onFrame.length}
      <ul class="list">
        {#each onFrame as s (s.id)}
          <li><button type="button" class="row" onclick={() => { ed.tool = 'select'; ed.shape = s.id; }}>
            <span class="dot" style:background={(s.kind === 'rect' || s.kind === 'ellipse') && s.filled ? s.fill : s.color}></span>
            <span class="nm">{NAMES[s.kind]}{s.kind === 'text' && s.text ? `: ${s.text}` : ''}</span>
            {#if n > 1}<span class="where">{s.frames ? (s.frames.length === 1 ? 'this frame' : `${count(s.frames.length)} frames`) : 'all frames'}</span>{/if}
          </button></li>
        {/each}
      </ul>
    {:else}
      <p class="hint">None yet. Pick the pen, a shape, or text, then draw on the picture.</p>
    {/if}
  </section>
{/if}

<style>
  /* One height for every tool, so nothing under it moves; the tallest is a text drawing. */
  .opts { display: flex; flex-direction: column; align-items: stretch; gap: 8px; height: var(--opts-h, 408px); padding: 8px 16px 12px; border-bottom: 1px solid var(--border); overflow: hidden auto; scrollbar-width: thin; }
  .opts > :global(*) { flex: none; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 32px; }
  h3 { margin: 0; }
  .acts { display: flex; margin-right: -8px; }
  .tb { display: inline-grid; place-items: center; width: 32px; height: 32px; padding: 0; border: 0; border-radius: var(--radius-btn); background: none; color: var(--muted); cursor: pointer; transition: color var(--fast), background-color var(--fast); }
  .tb:disabled { opacity: .4; cursor: not-allowed; }
  .tb:active:not(:disabled), .opt:active { transform: scale(var(--press)); }
  .tb:focus-visible, .row:focus-visible, .opt:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .ta { width: 100%; height: 50px; padding: 6px 8px; resize: none; border: 1px solid var(--field-border, var(--border-strong)); border-radius: var(--radius-btn); background: var(--bg); color: var(--text); font: inherit; font-size: var(--t-small); line-height: 1.3; }
  .ink { display: flex; align-items: center; gap: 6px; min-height: 30px; }
  .pick { flex: none; width: 40px; height: 30px; padding: 2px; border: 1px solid var(--border-strong); border-radius: var(--radius-btn); background: var(--bg); cursor: pointer; }
  .hex { width: 76px; height: 30px; padding: 0 8px; border: 1px solid var(--field-border, var(--border-strong)); border-radius: var(--radius-btn); background: var(--bg); color: var(--text); font-family: var(--font-mono); font-size: 12px; }
  .ta:focus-visible, .pick:focus-visible, .hex:focus-visible, .chip:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
  .chips { display: grid; grid-template-columns: repeat(12, minmax(0, 1fr)); gap: 4px; }
  .chip { aspect-ratio: 1; min-width: 0; padding: 0; border: 1px solid var(--border-strong); border-radius: var(--radius-btn); cursor: pointer; }
  .chip[aria-pressed='true'] { box-shadow: 0 0 0 1px var(--surface), 0 0 0 3px var(--text); }
  .sliders { display: grid; gap: 4px; }
  .show { display: grid; gap: 2px; margin-top: 4px; }
  .ratios { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 4px; }
  .opt { height: 30px; padding: 0; border: 0; border-radius: var(--radius-btn); background: none; color: var(--muted); font: inherit; font-size: var(--t-small); font-weight: 500; cursor: pointer; transition: color var(--fast), background-color var(--fast); }
  .opt[aria-pressed='true'] { background: var(--accent-dim); color: var(--accent-text); }
  .grid2 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
  .opts > .ui-btn { align-self: flex-start; }
  .hint { margin: 0; font-size: var(--text-hint); color: var(--dim); line-height: 1.45; }
  .fit { display: flex; align-items: flex-start; gap: 8px; margin: 0; font-size: var(--t-small); color: var(--text); }
  .fit :global(svg) { flex: none; margin-top: 1px; color: var(--green); }
  .fit.bad, .fit.bad :global(svg) { color: var(--red); }
  .list { list-style: none; margin: 0 -8px; padding: 0; }
  .row { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 32px; padding: 0 8px; border: 0; border-radius: var(--radius-btn); background: none; color: var(--text); font: inherit; font-size: var(--t-small); text-align: left; cursor: pointer; }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dot { flex: none; width: 10px; height: 10px; border-radius: 50%; box-shadow: 0 0 0 1px var(--border-strong); }
  .where { flex: none; font-size: var(--t-fine); color: var(--dim); }
  @media (hover: hover) {
    .tb:hover:not(:disabled) { color: var(--text); background: var(--surface-hover); }
    .opt:hover { color: var(--text); background: var(--surface-hover); }
    .opt[aria-pressed='true']:hover { background: var(--accent-dim); color: var(--accent-text); }
    .row:hover { background: var(--surface-hover); }
  }
  :global(html[data-input='touch']) .opts { --opts-h: 572px; }
  :global(html[data-input='touch']) .tb { width: 40px; height: 40px; }
  :global(html[data-input='touch']) :is(.pick, .hex, .opt) { height: 40px; }
  :global(html[data-input='touch']) .hex { width: 92px; font-size: 16px; }
  :global(html[data-input='touch']) .chips { grid-template-columns: repeat(6, minmax(0, 1fr)); }
  :global(html[data-input='touch']) .chip { aspect-ratio: auto; height: 32px; }
  :global(html[data-input='touch']) .row { min-height: 40px; }
</style>
