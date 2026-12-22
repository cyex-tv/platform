<script lang="ts">
  // The paint generator: static or animated paints, fully random or from up to five colours with
  // weights. Results go to a history strip (locked ones stay), and "Open in editor" hands one to
  // the static or animated editor to fine-tune and save. G or Space generates when not typing.
  // With a `store` (the admin studio), the history is kept on cyex.tv for the signed-in account,
  // so it is still there after a reload, in another browser and after a redeploy.
  import { onDestroy, onMount, untrack } from 'svelte';
  import type { AnimDoc, Engine } from '../engine/index.js';
  import { backgroundImage, paintStyleText } from '../css';
  import { blankPaint, fmtInt, normHex, type StudioPaint } from '../format';
  import { ANIM_STYLES, defaultSettings, GEN, generate, generatedShadows, parseSeed, percentages, randomSeed, STATIC_STYLES, type GenSettings, type Generated } from '../generator';
  import { decodeHistory, encodeHistory } from '../history';
  import { BASE_LABEL, VIBE_LABEL, VIBES } from '../vibes';
  import { createRenderer, Cancelled } from '../render';
  import Colour from './Colour.svelte';
  import Glyph from './Glyph.svelte';
  import Preview from './Preview.svelte';
  import Seg from './Seg.svelte';
  import Slider from './Slider.svelte';

  type Props = {
    /** The paint engine (loaded by the studio); random paints and animated previews wait for it. */
    PL: Engine | null;
    /** Whether the generator is the tab on show (its keyboard shortcuts only work then). */
    active: boolean;
    reduced: boolean;
    name: string;
    onname: (n: string) => void;
    /** Whether the editor's paint was changed by hand (opening a result would replace that work). */
    edited: boolean;
    onopen: (g: Generated) => void;
    /** The generated paint on show changed (null while there is none): the studio's Save saves it. */
    onshown?: (g: Generated | null) => void;
    /** Where the history is kept between visits; none keeps it for this visit only. */
    store?: { load: () => Promise<string>; save: (json: string) => Promise<void> } | null;
  };
  let { PL, active, reduced, name, onname, edited, onopen, onshown, store = null }: Props = $props();

  const QUICK = ['#E5484D', '#F76B15', '#FFC53D', '#2FBF71', '#12A594', '#2F6BFF', '#8E4EC6', '#D6409F', '#FFFFFF', '#1C1C1F'];
  const STYLE_LABEL: Record<string, string> = { any: 'Any', ...BASE_LABEL };
  // The history keeps the 50 most recent results and shows 10 of them until it is opened up.
  const HISTORY_MAX = 50;
  const HISTORY_SHOWN = 10;

  let settings = $state<GenSettings>(defaultSettings());
  type Entry = { key: number; g: Generated; thumb: string; locked: boolean };
  let history = $state<Entry[]>([]);
  let current = $state<Entry | null>(null);
  let seedText = $state('');
  let seedBad = $state(false);
  let playing = $state(true);
  let confirmOpen = $state(false);
  let status = $state<string | null>(null);
  let allHistory = $state(false);
  let confirmClear = $state(false);
  let key = 0;
  // The kept history: loaded once (until then nothing is saved over it), then saved a moment after each change.
  let loaded = $state(false);
  let keepError = $state<string | null>(null);
  // Folded, the strip holds the newest ones, the locked ones and the one on show.
  const shownHistory = $derived(allHistory ? history : history.filter((e, i) => i < HISTORY_SHOWN || e.locked || e.key === current?.key));

  const pct = $derived(percentages(settings.colours.map((c) => c.weight)));
  const styles = $derived(settings.type === 'static' ? STATIC_STYLES : ANIM_STYLES);

  // ---- animated previews: the loop as APNG and its first frame ----
  const renderer = createRenderer();
  const urls = new Set<string>();
  let stillUrl = $state<string | null>(null);
  let animUrl = $state<string | null>(null);
  let progress = $state<number | null>(null);
  const keep = (b: Blob) => {
    const u = URL.createObjectURL(b);
    urls.add(u);
    return u;
  };
  const drop = (u: string | null) => {
    if (u && urls.has(u)) {
      URL.revokeObjectURL(u);
      urls.delete(u);
    }
  };
  onDestroy(() => {
    renderer.dispose();
    for (const u of urls) URL.revokeObjectURL(u);
  });

  async function renderAnim(doc: AnimDoc) {
    drop(stillUrl);
    drop(animUrl);
    stillUrl = animUrl = null;
    progress = 0;
    try {
      const r = await renderer.render(doc, {
        format: 'apng',
        onStill: (b) => {
          drop(stillUrl);
          stillUrl = keep(b);
        },
        onProgress: (d, t) => (progress = d / t),
      });
      animUrl = keep(r.blob);
      progress = null;
    } catch (e) {
      if (e instanceof Cancelled) return;
      progress = null;
      status = (e as Error).message || 'Couldn’t render the preview.';
    }
  }

  // A history thumbnail: the gradient itself, or one frame of the animation drawn small.
  let canvas: HTMLCanvasElement | null = null;
  function thumbOf(g: Generated): string {
    if (g.type === 'static') return `background-image: ${backgroundImage({ ...blankPaint(), ...g.look, name: '' })}`;
    if (!PL) return '';
    try {
      const cp = PL.Engine.compile({ ...g.doc, width: 96, height: 24 });
      const img = PL.Engine.renderFrame(cp, Math.min(3, cp.frames - 1), 96, 24);
      canvas ??= document.createElement('canvas');
      canvas.width = img.width;
      canvas.height = img.height;
      canvas.getContext('2d')!.putImageData(img, 0, 0);
      return `background-image: url(${canvas.toDataURL('image/png')}); background-size: 100% 100%`;
    } catch {
      return '';
    }
  }

  // ---- the kept history ----

  onMount(() => {
    if (!store) return void (loaded = true);
    let gone = false;
    store
      .load()
      .then((text) => {
        if (gone) return;
        const read = decodeHistory(text);
        const kept = read.map((e) => ({ key: ++key, g: e.g, thumb: thumbOf(e.g), locked: e.locked }));
        // What is on cyex.tv already isn't saved again.
        lastKept = encodeHistory(read);
        // Anything made while it loaded comes first.
        history = trim([...history, ...kept]);
      })
      .catch(() => {
        if (!gone) keepError = 'Couldn’t load your earlier paints. New ones are still kept.';
      })
      .finally(() => {
        if (!gone) loaded = true;
      });
    return () => (gone = true);
  });

  // Animated thumbnails need the engine; entries loaded before it get theirs once it is there.
  $effect(() => {
    if (!PL) return;
    untrack(() => {
      if (history.some((e) => !e.thumb)) history = history.map((e) => (e.thumb ? e : { ...e, thumb: thumbOf(e.g) }));
    });
  });

  const keptText = $derived(loaded && store ? encodeHistory(history.map((e) => ({ g: e.g, locked: e.locked }))) : null);
  let lastKept: string | null = null;
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  function keepNow(text: string) {
    if (!store || text === lastKept) return;
    lastKept = text;
    store.save(text).then(
      () => (keepError = null),
      () => {
        lastKept = null;
        keepError = 'Couldn’t keep the history on cyex.tv. It is tried again with your next paint.';
      },
    );
  }
  $effect(() => {
    const text = keptText;
    if (text == null || text === lastKept) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => keepNow(text), 800);
  });
  onDestroy(() => {
    clearTimeout(saveTimer);
    if (keptText != null) keepNow(keptText);
  });

  /** Removes every unlocked paint from the history (a second press confirms). */
  function clearUnlocked() {
    if (!confirmClear) {
      confirmClear = true;
      return;
    }
    confirmClear = false;
    history = history.filter((e) => e.locked || e.key === current?.key);
    allHistory = false;
  }

  // ---- generating ----

  const ready = $derived(settings.mode === 'colours' && settings.type === 'static' ? true : !!PL);

  function run(seed: number) {
    if (!ready) return;
    status = null;
    confirmOpen = false;
    let g: Generated;
    try {
      g = generate({ ...$state.snapshot(settings), seed } as GenSettings, PL);
    } catch (e) {
      status = (e as Error).message || 'Couldn’t generate a paint.';
      return;
    }
    settings.seed = g.seed;
    seedText = String(g.seed);
    seedBad = false;
    const entry: Entry = { key: ++key, g, thumb: thumbOf(g), locked: false };
    history = trim([entry, ...history]);
    show(entry);
  }
  // At most 50 unlocked results; locked ones always stay.
  function trim(list: Entry[]): Entry[] {
    let unlocked = 0;
    return list.filter((e) => e.locked || ++unlocked <= HISTORY_MAX);
  }
  function show(e: Entry) {
    current = e;
    onshown?.(e.g);
    confirmOpen = false;
    if (e.g.type === 'animated') void renderAnim(e.g.doc);
  }
  const generateNew = () => run(randomSeed());
  function useSeed() {
    const s = parseSeed(seedText);
    seedBad = s == null;
    if (s != null) run(s);
  }
  function restore(e: Entry) {
    // paints kept from before vibes have none: they get the defaults for what's missing
    settings = { ...defaultSettings(), ...(structuredClone($state.snapshot(e.g.settings)) as GenSettings) };
    seedText = String(e.g.seed);
    seedBad = false;
    show(e);
  }
  function toggleLock() {
    if (!current) return;
    const k = current.key;
    history = trim(history.map((e) => (e.key === k ? { ...e, locked: !e.locked } : e)));
    current = history.find((e) => e.key === k) ?? null;
  }
  function open() {
    if (!current) return;
    if (edited && !confirmOpen) {
      confirmOpen = true;
      return;
    }
    confirmOpen = false;
    onopen(current.g);
  }

  // The first visit shows the newest kept paint, or a new result straight away (random ones once
  // the engine is there).
  $effect(() => {
    if (!active || current || !loaded) return;
    const canMake = ready;
    untrack(() => {
      if (history.length) restore(history[0]);
      else if (canMake) generateNew();
    });
  });

  // ---- colours ----

  function setColour(i: number, patch: Partial<{ hex: string; weight: number }>) {
    settings.colours[i] = { ...settings.colours[i], ...patch };
  }
  function addColour(hex?: string) {
    if (settings.colours.length >= GEN.coloursMax) return;
    settings.colours.push({ hex: hex ?? QUICK[(settings.colours.length * 3) % QUICK.length], weight: 50 });
  }
  const removeColour = (i: number) => settings.colours.splice(i, 1);
  const shareBar = $derived.by(() => {
    let at = 0;
    const parts = settings.colours.map((c, i) => {
      const from = at;
      at += pct[i];
      return `${c.hex} ${from}% ${at}%`;
    });
    return `linear-gradient(90deg, ${parts.join(', ')})`;
  });

  function setType(t: GenSettings['type']) {
    settings.type = t;
    if (!(styles as readonly string[]).includes(settings.style)) settings.style = 'any';
    if (t === 'static' && !(STATIC_STYLES as readonly string[]).includes(settings.style)) settings.style = 'any';
  }

  // ---- the paint shown ----

  const shownPaint = $derived.by<StudioPaint>(() => {
    const g = current?.g;
    if (!g) return { ...blankPaint(), name: '' };
    if (g.type === 'static') return { ...blankPaint(), ...g.look, name: '' };
    return { ...blankPaint(), name: '', kind: 'IMAGE', stops: [], color: g.colour, shadows: generatedShadows(g), image: null };
  });
  const shownImage = $derived(current?.g.type === 'animated' ? (playing && !reduced ? (animUrl ?? stillUrl) : stillUrl) : null);

  // ---- keys: G or Space generates when focus isn't on something that takes them ----
  function onkey(e: KeyboardEvent) {
    if (!active || e.ctrlKey || e.metaKey || e.altKey || e.repeat) return;
    if (document.querySelector('dialog[open]')) return;
    const t = e.target as HTMLElement | null;
    const typing = !!t?.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]');
    if (e.key === 'g' || e.key === 'G') {
      if (typing) return;
    } else if (e.key === ' ') {
      if (typing || t?.closest('button, a, [role="radio"], [role="slider"], [role="switch"], [role="tab"], summary')) return;
    } else return;
    e.preventDefault();
    generateNew();
  }
</script>

<svelte:window onkeydown={onkey} />

<div class="ps-gen">
  <div class="ps-gen-stage">
    <div class="ps-gen-bar">
      <button type="button" class="ui-btn primary ps-gen-go" disabled={!ready} onclick={generateNew} aria-keyshortcuts="G Space">
        <Glyph name="shuffle" /> Generate <kbd aria-hidden="true">G</kbd>
      </button>
      <div class="ps-gen-seed">
        <label for="ps-gen-seed">Seed</label>
        <input
          id="ps-gen-seed"
          class="ps-num"
          type="text"
          inputmode="numeric"
          autocomplete="off"
          value={seedText}
          aria-invalid={seedBad ? 'true' : undefined}
          aria-describedby="ps-gen-seed-h"
          oninput={(e) => (seedText = e.currentTarget.value)}
          onkeydown={(e) => e.key === 'Enter' && (e.preventDefault(), useSeed())}
        />
        <button type="button" class="ui-btn secondary small" onclick={useSeed}>Use seed</button>
      </div>
      <p id="ps-gen-seed-h" class={seedBad ? 'ps-msg' : 'ps-hint'}>
        {seedBad ? `Use a whole number from 1 to ${fmtInt(GEN.seedMax)}.` : 'The same seed and settings make the same paint.'}
      </p>
    </div>

    <div class="ps-gen-actions">
      <button type="button" class="ui-btn secondary small" disabled={!current} aria-pressed={current?.locked ?? false} onclick={toggleLock}>
        <Glyph name={current?.locked ? 'lock' : 'unlock'} /> {current?.locked ? 'Locked' : 'Lock'}
      </button>
      {#if current?.g.type === 'animated'}
        <button type="button" class="ui-btn secondary small" aria-pressed={playing && !reduced} disabled={reduced} onclick={() => (playing = !playing)}>
          <Glyph name={playing && !reduced ? 'pause' : 'play'} /> {playing && !reduced ? 'Pause' : 'Play'}
        </button>
      {/if}
      <button type="button" class="ui-btn {confirmOpen ? 'danger armed' : 'secondary'} small" disabled={!current} onclick={open}>
        <Glyph name="pencil" /> {confirmOpen ? 'Replace unsaved paint' : `Open in ${current?.g.type === 'animated' ? 'animated' : 'static'} editor`}
      </button>
      {#if confirmOpen}<button type="button" class="ui-btn ghost small" onclick={() => (confirmOpen = false)}>Cancel</button>{/if}
    </div>
    <p class="ps-status" role="status" aria-live="polite">
      {#if confirmOpen}The editor has changes you made. Opening this paint replaces them.
      {:else if status}<span class="ps-msg">{status}</span>
      {:else if !ready}Loading the paint engine…
      {:else if progress != null}Rendering preview {Math.round(progress * 100)}%
      {:else if reduced && current?.g.type === 'animated'}Showing a still frame for reduced motion
      {:else if current}{current.g.type === 'animated' ? 'Animated' : 'Static'}, seed {current.g.seed}{current.locked ? ', locked' : ''}{/if}
    </p>

    <Preview paint={shownPaint} imageUrl={shownImage} {name} {onname} />

    <section class="ps-panel" aria-labelledby="ps-gen-hist-h">
      <header><h2 id="ps-gen-hist-h">History</h2><span class="ps-count">{history.length}</span></header>
      <div class="ps-body">
        {#if !history.length}
          <p class="ps-hint">Generated paints appear here. Lock one to keep it while you try more.</p>
        {:else}
          <ul class="ps-gen-hist" aria-label="Generated paints">
            {#each shownHistory as e (e.key)}
              <li>
                <button type="button" class="ps-gen-thumb" aria-current={current?.key === e.key ? 'true' : undefined} aria-label="{e.g.type === 'animated' ? 'Animated' : 'Static'} paint, seed {e.g.seed}{e.locked ? ', locked' : ''}" title="Seed {e.g.seed}" onclick={() => restore(e)}>
                  <span class="ps-gen-sw" style={e.thumb}></span>
                  {#if e.locked}<span class="ps-gen-lock"><Glyph name="lock" size={12} /></span>{/if}
                  {#if e.g.type === 'animated'}<span class="ps-gen-kind">Anim</span>{/if}
                </button>
              </li>
            {/each}
          </ul>
          <div class="ps-gen-histbar">
            {#if history.length > shownHistory.length || allHistory}
              <button type="button" class="ui-btn ghost small" aria-expanded={allHistory} onclick={() => (allHistory = !allHistory)}>
                {allHistory ? `Show the last ${HISTORY_SHOWN}` : `Show all ${history.length}`}
              </button>
            {:else}<span></span>{/if}
            {#if history.some((e) => !e.locked && e.key !== current?.key)}
              <span class="ui-actions">
                {#if confirmClear}<button type="button" class="ui-btn ghost small" onclick={() => (confirmClear = false)}>Cancel</button>{/if}
                <button type="button" class="ui-btn {confirmClear ? 'danger armed' : 'ghost'} small" onclick={clearUnlocked}>
                  <Glyph name="trash" /> {confirmClear ? 'Clear unlocked paints' : 'Clear'}
                </button>
              </span>
            {/if}
          </div>
        {/if}
        <p class={keepError ? 'ps-msg' : 'ps-hint'} role={keepError ? 'alert' : undefined}>
          {keepError ?? (store ? 'Kept on cyex.tv for your account: they’re still here after a reload or an update.' : 'Kept until you leave this page.')}
        </p>
      </div>
    </section>
  </div>

  <!-- a slim strip that keeps the result in view while you change settings on a narrow studio -->
  <div class="ps-mini ps-gen-mini" aria-hidden="true">
    <span><span class="ps-painted ps-mid" style={paintStyleText(shownPaint, shownImage)}>{name.trim() || 'lumen_fox'}</span></span>
    <span><span class="ps-painted ps-mid" style={paintStyleText(shownPaint, shownImage)}>{name.trim() || 'lumen_fox'}</span></span>
  </div>

  <div class="ps-gen-controls">
    <section class="ps-panel" aria-labelledby="ps-gen-h">
      <header><h2 id="ps-gen-h">Generate</h2></header>
      <div class="ps-body">
        <div class="ps-field">
          <span class="ps-flabel">Type</span>
          <Seg label="Paint type to generate" value={settings.type} onchange={setType} options={[{ value: 'static', label: 'Static', icon: 'palette' }, { value: 'animated', label: 'Animated', icon: 'image' }]} />
        </div>
        <div class="ps-field">
          <span class="ps-flabel">Colours</span>
          <Seg label="Generate from" value={settings.mode} onchange={(v) => (settings.mode = v)} options={[{ value: 'colours', label: 'From colours' }, { value: 'random', label: 'Fully random' }]} />
        </div>
        {#if settings.type === 'animated' || settings.mode === 'random'}
          <div class="ps-field">
            <label for="ps-gen-vibe">Vibe</label>
            <select id="ps-gen-vibe" class="ui-input" value={settings.vibe} aria-describedby="ps-gen-vibe-h" onchange={(e) => (settings.vibe = e.currentTarget.value as GenSettings['vibe'])}>
              {#each VIBES as v (v)}<option value={v}>{VIBE_LABEL[v]}</option>{/each}
            </select>
            <p id="ps-gen-vibe-h" class="ps-hint">
              {#if settings.type === 'animated'}The theme the paint follows: its layers, overlays like snow or falling leaves, effects and pace{settings.mode === 'random' ? ', and its colours' : '. Your colours stay yours'}.
              {:else}The theme the random colours come from.{/if}
            </p>
          </div>
        {/if}
        {#if settings.mode === 'random'}
          <p class="ps-hint">Random paints pick their own colours{settings.type === 'animated' ? ', layers and effects' : ' and style'}.</p>
        {/if}
      </div>
    </section>

    {#if settings.mode === 'colours'}
      <section class="ps-panel" aria-labelledby="ps-gen-col-h">
        <header><h2 id="ps-gen-col-h">Colours</h2><span class="ps-count">{settings.colours.length} of {GEN.coloursMax}</span></header>
        <div class="ps-body">
          <div class="ps-bar ps-gen-share" role="img" aria-label="Shares: {settings.colours.map((c, i) => `${c.hex} ${pct[i]}%`).join(', ')}"><span style:background-image={shareBar}></span></div>
          <p class="ps-hint">Weights are relative: a colour’s share is its weight out of the total, shown as a percentage.</p>
          <div>
            {#each settings.colours as c, i (i)}
              <div class="ps-rowcard">
                <div class="ps-rowhead">
                  <strong>Colour {i + 1}</strong>
                  <span class="ps-count ps-gen-pct">{pct[i]}%</span>
                  <button type="button" class="ui-icon" aria-label="Remove colour {i + 1}" title="Remove colour {i + 1}" disabled={settings.colours.length <= 1} onclick={() => removeColour(i)}><Glyph name="trash" /></button>
                </div>
                <Colour label="Colour {i + 1}" hideLabel alpha={false} value={c.hex} onchange={(v) => setColour(i, { hex: normHex(v)?.slice(0, 7) ?? c.hex })} />
                <Slider label="Weight" min={0} max={100} step={1} value={c.weight} onchange={(v) => setColour(i, { weight: v })} />
              </div>
            {/each}
          </div>
          <div class="ps-field">
            <span class="ps-flabel" id="ps-gen-quick">Add a colour</span>
            <div class="ps-gen-quick" role="group" aria-labelledby="ps-gen-quick">
              {#each QUICK as q (q)}
                <button type="button" class="ps-gen-q" style:background={q} aria-label="Add {q}" title="Add {q}" disabled={settings.colours.length >= GEN.coloursMax} onclick={() => addColour(q)}></button>
              {/each}
              <button type="button" class="ui-btn secondary small" disabled={settings.colours.length >= GEN.coloursMax} onclick={() => addColour()}><Glyph name="plus" /> Add colour</button>
            </div>
          </div>
        </div>
      </section>

      <section class="ps-panel" aria-labelledby="ps-gen-look-h">
        <header><h2 id="ps-gen-look-h">Look</h2></header>
        <div class="ps-body">
          <div class="ps-field">
            <label for="ps-gen-style">Style</label>
            <select id="ps-gen-style" class="ui-input" value={settings.style} onchange={(e) => (settings.style = e.currentTarget.value as GenSettings['style'])}>
              {#each styles as s (s)}<option value={s}>{STYLE_LABEL[s]}</option>{/each}
            </select>
          </div>
          <Slider label="Softness" unit="%" min={0} max={100} step={1} value={settings.softness} hint="0% gives hard bands, 100% smooth blends." onchange={(v) => (settings.softness = v)} />
          <Slider label="Tonal variation" unit="%" min={0} max={100} step={1} value={settings.variation} hint="Lighter and darker tones of your colours. 0% uses them exactly." onchange={(v) => (settings.variation = v)} />
        </div>
      </section>
    {/if}

    {#if settings.type === 'animated'}
      <section class="ps-panel" aria-labelledby="ps-gen-motion-h">
        <header><h2 id="ps-gen-motion-h">Motion</h2></header>
        <div class="ps-body">
          <Slider label="Slowest" min={GEN.speedMin} max={GEN.speedMax} step={1} value={settings.speed[0]} onchange={(v) => (settings.speed = [v, Math.max(v, settings.speed[1])])} />
          <Slider label="Fastest" min={GEN.speedMin} max={GEN.speedMax} step={1} value={settings.speed[1]} hint="Speed in cycles per loop. Every layer moves within this range." onchange={(v) => (settings.speed = [Math.min(v, settings.speed[0]), v])} />
        </div>
      </section>
    {/if}
  </div>
</div>
