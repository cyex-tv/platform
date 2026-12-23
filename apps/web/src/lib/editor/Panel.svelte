<script lang="ts">
  // The editor's right panel: a preview of the output, the current tool's settings, turning and
  // size, the file format, and the upload rules as a live checklist with one-click fixes.
  // "Continue to upload" sits at the bottom and works only once every rule passes; the file
  // size is the real encoded file's, encoded after each change settles (or on request for very
  // large animations).
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import EditorIcon from './EditorIcon.svelte';
  import NumField from './NumField.svelte';
  import ToolOptions from './ToolOptions.svelte';
  import { AUTO_ENCODE_PIXELS, type EditorState } from './state.svelte';
  import { isStretched, outSize, resize, resizeKeep, fitTo } from './model';
  import { paintOutput } from './render';
  import { fixLabel, ratioText, shapeOk, visibleRules } from './rules';
  import { bytes, count } from '$lib/format';
  import { seconds } from './rules';

  let { ed, oncontinue }: { ed: EditorState; oncontinue: () => void } = $props();
  const uid = $props.id();

  const doc = $derived(ed.doc);
  const out = $derived(doc ? outSize(doc) : { w: 1, h: 1 });
  const rules = $derived(ed.rules);
  const failing = $derived(rules.filter((r) => r.state === 'fail').length);
  const output = $derived(ed.output);
  const fits = $derived(shapeOk(out.w, out.h, ed.limits));
  const shapeRange = $derived(`1:${ed.limits.maxTall} to ${ed.limits.maxAspect}:1`);

  // ---- Preview ----
  let preview = $state<HTMLCanvasElement>();
  let work: HTMLCanvasElement | null = null;
  $effect(() => {
    const d = ed.doc;
    const i = ed.current;
    if (!preview || !d) return;
    const f = d.frames[i];
    if (!f) return;
    const o = outSize(d);
    work ??= document.createElement('canvas');
    work.width = o.w;
    work.height = o.h;
    paintOutput(work.getContext('2d')!, d, i, ed.sources[f.src]);
    // At most 128 px tall, as chat shows the 4x size; smaller when the panel is narrow.
    const k = Math.min(1, 128 / o.h, 280 / o.w);
    const dpr = window.devicePixelRatio || 1;
    preview.width = Math.max(1, Math.round(o.w * k * dpr));
    preview.height = Math.max(1, Math.round(o.h * k * dpr));
    preview.style.width = `${Math.max(1, Math.round(o.w * k))}px`;
    preview.style.height = `${Math.max(1, Math.round(o.h * k))}px`;
    const g = preview.getContext('2d')!;
    g.imageSmoothingQuality = 'high';
    g.drawImage(work, 0, 0, preview.width, preview.height);
  });

  // ---- Size ----
  function setW(v: number) {
    if (!doc) return;
    ed.commit(ed.keepAspect ? resizeKeep(doc, v, 'w') : resize(doc, v, out.h), ed.keepAspect ? 'Resize' : 'Stretch');
  }
  function setH(v: number) {
    if (!doc) return;
    ed.commit(ed.keepAspect ? resizeKeep(doc, v, 'h') : resize(doc, out.w, v), ed.keepAspect ? 'Resize' : 'Stretch');
  }
  function toggleAspect() {
    ed.keepAspect = !ed.keepAspect;
    // Back to keeping the shape: undo the stretch along the width.
    if (ed.keepAspect && doc && isStretched(doc)) ed.commit({ ...doc, sy: doc.sx }, 'Keep proportions');
  }

  const formats = $derived([
    { value: 'webp' as const, label: 'WebP', disabled: !ed.webp },
    { value: 'gif' as const, label: 'GIF' },
  ]);

  /** Said after a turn button's name when it turns only some frames. */
  const only = $derived(ed.scopeIds ? (ed.targets.length === 1 ? ' on this frame' : ` on ${count(ed.targets.length)} frames`) : '');

  const bigAnimation = $derived(ed.pixels > AUTO_ENCODE_PIXELS);
</script>

{#if doc}
  <div class="panel">
    <div class="body">
      <section class="sec pv" aria-labelledby="pv-{uid}">
        <h3 class="ui-label" id="pv-{uid}">Preview</h3>
        <div class="pvbox"><canvas bind:this={preview} aria-hidden="true"></canvas><span class="sr-only">Picture preview, frame {ed.current + 1}.</span></div>
        <p class="facts ui-mono">{count(out.w)} × {count(out.h)} px · {ratioText(out.w, out.h)} · {!output || output.frames === 1 ? (ed.still >= 0 ? `still of frame ${count(ed.still + 1)}` : 'still') : `${count(output.frames)} frames · ${seconds(output.duration)}`}</p>
      </section>

      <ToolOptions {ed} />

      <section class="sec" aria-labelledby="size-{uid}">
        <h3 class="ui-label" id="size-{uid}">Size</h3>
        <div class="wh">
          <NumField label="Width" value={out.w} max={8192} onset={setW} />
          <button type="button" class="tb lock" aria-label="Lock proportions"
            title={ed.keepAspect ? 'Proportions locked. Click to stretch freely.' : 'Proportions unlocked. Click to lock.'} aria-pressed={ed.keepAspect} onclick={toggleAspect}>
            <EditorIcon name={ed.keepAspect ? 'link' : 'unlink'} size={16} />
          </button>
          <NumField label="Height" value={out.h} max={8192} onset={setH} />
        </div>
        <p class="hint line" class:bad={!fits} data-testid="shape-line"><span class="ui-mono">{ratioText(out.w, out.h)}</span>{fits ? ` · ${shapeRange} allowed` : ` · outside ${shapeRange}, can’t upload`}</p>
        <div class="quick">
          <button type="button" class="ui-btn ghost small" onclick={() => ed.commit(resize(doc, out.w / 2, out.h / 2), 'Half size')}>50%</button>
          <button type="button" class="ui-btn ghost small" onclick={() => ed.commit(resize(doc, doc.crop.w, doc.crop.h), 'Original size')}>100%</button>
          {#if !ed.limits.minHeight}<button type="button" class="ui-btn ghost small" onclick={() => ed.commit(fitTo(doc, 112), 'Fit to 112 px')} title="Standard emote size">112 px</button>{/if}
          <button type="button" class="ui-btn ghost small" onclick={() => ed.commit(fitTo(doc, ed.limits.maxSide), `Fit to ${ed.limits.maxSide} px`)}>Fit {count(ed.limits.maxSide)}</button>
        </div>
        <div class="turns" role="group" aria-label="Rotate and flip">
          <button type="button" class="tb" aria-label="Rotate left" title="Rotate left{only} ([)" onclick={() => ed.turn('ccw')}><EditorIcon name="rotate-ccw" size={16} /></button>
          <button type="button" class="tb" aria-label="Rotate right" title="Rotate right{only} (])" onclick={() => ed.turn('cw')}><EditorIcon name="rotate-cw" size={16} /></button>
          <button type="button" class="tb" aria-label="Flip horizontally" title="Flip horizontally{only}" onclick={() => ed.turn('h')}><EditorIcon name="flip-h" size={16} /></button>
          <button type="button" class="tb" aria-label="Flip vertically" title="Flip vertically{only}" onclick={() => ed.turn('v')}><EditorIcon name="flip-v" size={16} /></button>
          <span class="hint">{ed.scopeIds ? `Turns the picture${only}` : 'Turns everything'}</span>
        </div>
      </section>

      <section class="sec" aria-labelledby="fmt-{uid}">
        <h3 class="ui-label" id="fmt-{uid}">File</h3>
        <Segmented label="Format" size="s" height={30} options={formats} value={ed.format} onchange={(v) => (ed.format = v)} />
        {#if !ed.webp}<p class="hint">Your browser doesn’t support WebP export, so this animation will be saved as a GIF (256 colors per frame).</p>{/if}
        {#if ed.format === 'webp'}
          <label class="range"><span class="ui-label sub">Quality</span>
            <input type="range" min="50" max="100" step="5" value={Math.round(ed.quality * 100)} aria-valuetext="{Math.round(ed.quality * 100)}%" onchange={(e) => (ed.quality = +e.currentTarget.value / 100)} />
            <span class="ui-mono v">{Math.round(ed.quality * 100)}%</span></label>
          {#if ed.quality < 1}<button type="button" class="ui-btn ghost small" onclick={() => (ed.quality = 1)}>Reset to 100%</button>{/if}
          <p class="hint">100% preserves the most detail. Lower it if the file exceeds {count(Math.round(ed.limits.maxBytes / (1024 * 1024)))} MB.</p>
        {/if}
      </section>

      <section class="sec rules" aria-labelledby="rules-{uid}">
        <h3 class="ui-label" id="rules-{uid}">Upload checks</h3>
        <ul aria-live="polite" aria-relevant="text">
          {#each visibleRules(rules) as r (r.id)}
            <li class="rule {r.state}" data-rule={r.id}>
              <span class="ic" aria-hidden="true"><EditorIcon name={r.state === 'pass' ? 'pass' : r.state === 'fail' ? 'fail' : 'wait'} size={16} /></span>
              <span class="rl">
                <span class="name">{r.label}<span class="sr-only">: {r.state === 'pass' ? 'passes' : r.state === 'fail' ? 'too much' : 'checking'}.</span></span>
                <span class="val ui-mono">{#if r.id === 'bytes' && ed.encoding}Encoding {count(ed.encoding.done)} of {count(ed.encoding.total)}…{:else}{r.value}{/if}</span>
                <span class="lim">{r.limit}</span>
              </span>
              {#if r.fix}
                <button type="button" class="ui-btn secondary small fix" onclick={() => ed.fix(r.fix!)}>{fixLabel(r.fix, ed.limits)}</button>
              {:else if r.id === 'bytes' && r.state === 'pending' && !ed.encoding}
                <button type="button" class="ui-btn secondary small fix" onclick={() => void ed.encode()}>Check size</button>
              {/if}
            </li>
          {/each}
        </ul>
        {#if ed.encoding}
          <span class="bar" role="progressbar" aria-label="Encoding" aria-valuemin="0" aria-valuemax={ed.encoding.total} aria-valuenow={ed.encoding.done}>
            <span style:transform="scaleX({Math.max(0.03, ed.encoding.done / Math.max(1, ed.encoding.total))})"></span>
          </span>
        {/if}
        {#if ed.encodeError}<p class="ui-error" role="alert">{ed.encodeError}</p>{/if}
        {#if bigAnimation && !ed.result && !ed.encoding}<p class="hint">Large animation. File size is checked when you ask, to keep editing responsive.</p>{/if}
      </section>
    </div>
    <div class="end">
      <p class="state" role="status" id="gate-{uid}">
        {#if ed.ready}All checks pass{#if ed.result}{' · '}<span class="ui-mono">{bytes(ed.result.size)}</span>{/if}.
        {:else if failing}{failing === 1 ? 'Fix 1 issue to continue.' : `Fix ${failing} issues to continue.`}
        {:else if ed.encoding}Checking file size…
        {:else}Waiting for file size.{/if}
      </p>
      {#if failing}
        <div class="fixes">
          {#each rules.filter((r) => r.state === 'fail') as r (r.id)}
            <span class="fl"><span><b>{r.label}</b> <span class="ui-mono">{r.value}</span> · {r.limit}</span>
              {#if r.fix}<button type="button" class="ui-btn secondary small" onclick={() => ed.fix(r.fix!)}>{fixLabel(r.fix, ed.limits)}</button>{/if}</span>
          {/each}
        </div>
      {/if}
      <button type="button" class="ui-btn primary cont" disabled={!ed.ready || !!ed.encoding} onclick={oncontinue} aria-describedby="gate-{uid}" data-testid="editor-continue">
        {ed.limits.minHeight ? 'Apply to paint' : 'Continue to upload'} <Icon name="arrow-right" size={16} />
      </button>
    </div>
  </div>
{/if}

<style>
  .panel { display: grid; grid-template-rows: minmax(0, 1fr) auto; min-height: 0; min-width: 0; background: var(--surface); border-left: 1px solid var(--border); }
  .body { min-height: 0; overflow: hidden auto; overscroll-behavior: contain; scrollbar-gutter: stable; }
  .sec { display: grid; gap: 10px; padding: 14px 16px; border-bottom: 1px solid var(--border); }
  .sec h3 { margin: 0; }
  .sub { font-size: 11px; }
  .pvbox { display: grid; place-items: center; min-height: 136px; padding: 4px; background: repeating-conic-gradient(var(--checker-a) 0 25%, var(--checker-b) 0 50%) 0 0 / 16px 16px; border: 1px solid var(--border); }
  .pvbox canvas { display: block; max-width: 100%; }
  .facts { margin: 0; font-size: var(--t-fine); color: var(--muted); }
  .hint { margin: 0; font-size: var(--text-hint); color: var(--dim); line-height: 1.45; }
  .hint.bad { color: var(--red); }
  .wh { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: end; gap: 6px; }
  .quick, .turns { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
  .turns .hint { margin-left: 4px; }
  .line { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tb { display: inline-grid; place-items: center; width: 32px; height: 32px; padding: 0; border: 0; border-radius: var(--radius-btn); background: none; color: var(--muted); cursor: pointer;
    transition: color var(--fast), background-color var(--fast); }
  .lock { border: 1px solid var(--border-strong); }
  .tb[aria-pressed='true'] { background: var(--accent-dim); color: var(--accent-text); }
  .tb:active { transform: scale(var(--press)); }
  .tb:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .range { display: grid; grid-template-columns: 64px minmax(0, 1fr) 36px; align-items: center; gap: 8px; }
  .range input { width: 100%; accent-color: var(--primary); }
  .v { font-size: var(--t-fine); color: var(--muted); text-align: right; }
  .rules ul { list-style: none; margin: 0; padding: 0; display: grid; }
  .rule { display: grid; grid-template-columns: 20px minmax(0, 1fr) auto; align-items: center; gap: 4px 8px; padding: 7px 0; border-bottom: 1px solid var(--border); }
  .rule:last-child { border-bottom: 0; }
  .ic { display: grid; place-items: center; color: var(--dim); }
  .rule.pass .ic { color: var(--green); }
  .rule.fail .ic { color: var(--red); }
  .rl { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 0 8px; min-width: 0; }
  .name { font-size: var(--t-small); font-weight: 600; }
  .val { font-size: var(--t-fine); text-align: right; color: var(--text); white-space: nowrap; }
  .rule.fail .val { color: var(--red); }
  .lim { grid-column: 1 / -1; font-size: var(--text-hint); color: var(--dim); }
  .fix { grid-column: 2 / -1; justify-self: start; }
  .bar { display: block; height: 3px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--primary); transform-origin: 0 50%; transition: transform var(--fast) linear; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .bar span { transition: none; } }
  .end { display: grid; gap: 8px; padding: 12px 16px calc(14px + env(safe-area-inset-bottom, 0px)); border-top: 1px solid var(--border); background: var(--elevated); }
  .state { margin: 0; min-height: 1.45em; font-size: var(--t-fine); color: var(--muted); }
  .cont { width: 100%; min-height: 40px; }
  /* What fails, pinned with its fix, whatever the panel is scrolled to. */
  .fixes { display: grid; gap: 6px; }
  .fl { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-width: 0; font-size: var(--t-fine); color: var(--red); }
  .fl > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (hover: hover) {
    .tb:hover:not([aria-pressed='true']) { color: var(--text); background: var(--surface-hover); }
  }
  :global(html[data-input='touch']) .tb { width: 44px; height: 44px; }
  @media (max-width: 1099.98px) { .panel { border-left: 0; border-top: 1px solid var(--border); } .body { overflow: visible; } }
</style>
