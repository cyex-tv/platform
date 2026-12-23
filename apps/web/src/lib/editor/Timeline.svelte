<script lang="ts">
  // The frames under the stage: playback, the frame strip (a listbox: click picks a frame, Shift
  // picks a range, Ctrl or ⌘ adds one; drag to reorder) and what to do with the picked frames.
  // Keys on the strip: ← → move (Shift extends), Home / End, Ctrl + A picks all, Delete removes,
  // Ctrl + D duplicates, Alt + ← → moves the picked frames. Only the frames in view are drawn,
  // so a thousand frames scroll as easily as ten.
  import Icon from '$lib/components/Icon.svelte';
  import EditorIcon from './EditorIcon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import type { EditorState } from './state.svelte';
  import { boomerangFrames, deleteFrames, delayFrames, duplicateFrames, frozen, moveFramesTo, reverseFrames, setSpeed, trim, type Doc } from './model';
  import { paintFrame } from './render';
  import { MAX_SPEED_PCT, SPEED_STEPS, speedFromSlider, speedToSlider } from './timing';
  import { seconds } from './rules';
  import { count } from '$lib/format';

  let { ed }: { ed: EditorState } = $props();
  const uid = $props.id();

  const ITEM = 64;
  /** Room before the first frame, for its ring. */
  const LEAD = 6;
  let strip = $state<HTMLDivElement>();
  let scroll = $state(0);
  let width = $state(0);
  let anchor = 0;

  const doc = $derived(ed.doc);
  const n = $derived(doc?.frames.length ?? 0);
  const first = $derived(Math.max(0, Math.floor(scroll / ITEM) - 2));
  const last = $derived(Math.min(n - 1, Math.ceil((scroll + width) / ITEM) + 2));
  const visible = $derived(n ? Array.from({ length: Math.max(0, last - first + 1) }, (_, k) => first + k) : []);
  const picked = $derived(ed.picked);
  const targets = $derived(ed.targets);
  const many = $derived(targets.length > 1);
  let delayInput = $state('');
  $effect(() => {
    delayInput = doc?.frames[ed.current] ? String(doc.frames[ed.current].delay) : '';
  });

  // Keep the current frame in view.
  $effect(() => {
    const i = ed.current;
    if (!strip) return;
    const left = i * ITEM;
    if (left < strip.scrollLeft) strip.scrollLeft = left - ITEM;
    else if (left + ITEM > strip.scrollLeft + strip.clientWidth) strip.scrollLeft = left + ITEM * 2 - strip.clientWidth;
  });

  function pick(i: number, e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }) {
    ed.show(i);
    if (e.shiftKey || ed.ranging) {
      const [a, b] = [Math.min(anchor, i), Math.max(anchor, i)];
      ed.pick(new Set(Array.from({ length: b - a + 1 }, (_, k) => a + k)));
    } else if (e.ctrlKey || e.metaKey) {
      const next = new Set(picked.size ? picked : [ed.current]);
      if (next.has(i) && next.size > 1) next.delete(i);
      else next.add(i);
      ed.pick(next);
      anchor = i;
    } else {
      ed.pick(new Set());
      anchor = i;
    }
  }

  const plural = (k: number, one: string) => (k === 1 ? `1 ${one}` : `${count(k)} ${one}s`);

  function act(next: Doc, label: string, current = ed.current) {
    ed.commit(next, label);
    ed.pick(new Set());
    ed.ranging = false;
    ed.show(current);
    anchor = ed.current;
  }

  const remove = () => doc && n > 1 && act(deleteFrames(doc, targets), `Delete ${plural(Math.min(targets.length, n - 1), 'frame')}`, Math.min(targets[0], n - 1 - Math.min(targets.length, n - 1)));
  const duplicate = () => doc && act(duplicateFrames(doc, targets), `Duplicate ${plural(targets.length, 'frame')}`, targets.at(-1)! + targets.length);
  const keep = () => doc && many && act(trim(doc, targets[0], targets.at(-1)!), `Trim to frames ${targets[0] + 1} to ${targets.at(-1)! + 1}`, 0);
  const reverse = () => doc && act(reverseFrames(doc), 'Reverse');
  const boomerang = () => doc && act(boomerangFrames(doc), 'Boomerang');

  /** Range picking on or off: with it on, tapping a frame picks up to it from the one on show. */
  function toggleRange() {
    ed.ranging = !ed.ranging;
    if (ed.ranging) anchor = ed.current;
    else ed.pick(new Set());
  }
  const pickAll = () => doc && ed.pick(new Set(doc.frames.map((_, i) => i)));

  const scopes = $derived([
    { value: 'all' as const, label: 'All frames' },
    { value: 'frame' as const, label: many ? `${count(targets.length)} frames` : 'This frame' },
  ]);

  /** The typed delay, on the frames edits cover. */
  function setDelay(entered = false) {
    // Leaving the field as it was changes nothing, even where other frames have other delays.
    if (!entered && delayInput === String(doc?.frames[ed.current]?.delay)) return;
    const all = !ed.scopeIds;
    const v = Math.round(Number(delayInput.replace(',', '.')));
    if (!doc || !Number.isFinite(v) || v < 1) {
      delayInput = doc?.frames[ed.current] ? String(doc.frames[ed.current].delay) : '';
      return;
    }
    if ((all ? doc.frames : targets.map((i) => doc.frames[i])).every((f) => f.delay === v)) return;
    ed.commit(delayFrames(doc, v, all ? undefined : targets), all ? `Set delay to ${v} ms for all frames` : `Set delay to ${v} ms`);
  }

  // ---- Speed: 0% (frozen, a still upload) to 2000%, 100% as the frames are timed ----
  const pct = $derived(Math.round(ed.speed * 100));
  const isFrozen = $derived(!!doc && frozen(doc));
  /** What uploads: its frames after the speed (merged at high speeds), its loop length. */
  const out = $derived(ed.output);
  const merged = $derived(!!out && !isFrozen && pct > 100 && out.frames < n);
  let pctInput = $state('100');
  $effect(() => {
    pctInput = String(pct);
  });
  const speedLabel = (p: number) => (p === 0 ? 'Freeze (0% speed)' : `Speed ${p}%`);
  /** Shows speed `p` (percent) while the slider moves; `commit` makes it a step. */
  function toSpeed(p: number, commit: boolean) {
    const base = ed.history.now ?? doc;
    if (!base) return;
    const next = setSpeed(base, p / 100);
    if (commit) ed.commit(next, speedLabel(p));
    else ed.preview(next);
  }
  function setPct() {
    const v = Math.round(Number(pctInput.replace(',', '.').replace('%', '')));
    if (!Number.isFinite(v) || !pctInput.trim()) {
      pctInput = String(pct);
      return;
    }
    const p = Math.max(0, Math.min(MAX_SPEED_PCT, v));
    pctInput = String(p);
    toSpeed(p, true);
  }
  function pctKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      setPct();
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      const step = (e.shiftKey ? 10 : 1) * (e.key === 'ArrowUp' ? 1 : -1);
      pctInput = String(Math.max(0, Math.min(MAX_SPEED_PCT, pct + step)));
      setPct();
    } else if (e.key === 'Escape' && pctInput !== String(pct)) {
      e.preventDefault();
      e.stopPropagation();
      pctInput = String(pct);
    }
  }

  function move(by: number) {
    if (!doc) return;
    const t = targets;
    const to = by < 0 ? Math.max(0, t[0] - 1) : Math.min(n, t.at(-1)! + 2);
    if ((by < 0 && t[0] === 0) || (by > 0 && t.at(-1) === n - 1)) return;
    const moved = moveFramesTo(doc, t, to);
    const start = by < 0 ? t[0] - 1 : t[0] + 1;
    ed.commit(moved, t.length > 1 ? 'Move frames' : 'Move frame');
    ed.show(ed.current + by);
    ed.pick(t.length > 1 ? new Set(t.map((_, k) => start + k)) : new Set());
    anchor = ed.current;
  }

  function keydown(e: KeyboardEvent) {
    if (!doc) return;
    const mod = e.ctrlKey || e.metaKey;
    let to: number | null = null;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      const by = e.key === 'ArrowLeft' ? -1 : 1;
      if (e.altKey) {
        e.preventDefault();
        return move(by);
      }
      to = Math.max(0, Math.min(n - 1, ed.current + by));
    } else if (e.key === 'Home') to = 0;
    else if (e.key === 'End') to = n - 1;
    else if (mod && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      return pickAll();
    } else if (mod && e.key.toLowerCase() === 'd') {
      e.preventDefault();
      return duplicate();
    } else if (e.key === 'Delete' || e.key === 'Backspace') {
      e.preventDefault();
      return remove();
    }
    if (to === null) return;
    e.preventDefault();
    if (e.shiftKey) {
      ed.show(to);
      const [a, b] = [Math.min(anchor, to), Math.max(anchor, to)];
      ed.pick(new Set(Array.from({ length: b - a + 1 }, (_, k) => a + k)));
    } else pick(to, { shiftKey: false, ctrlKey: false, metaKey: false });
  }

  // ---- Drag to reorder ----
  let press: { i: number; x: number; id: number } | null = null;
  let dropAt = $state<number | null>(null);
  /** A drag just ended: the click that follows it doesn't pick a frame. */
  let dragged = false;

  function itemDown(e: PointerEvent, i: number) {
    if (e.button !== 0) return;
    press = { i, x: e.clientX, id: e.pointerId };
  }
  function stripMove(e: PointerEvent) {
    if (!press || !strip) return;
    if (dropAt === null && Math.abs(e.clientX - press.x) < 6) return;
    if (dropAt === null) strip.setPointerCapture(press.id);
    const r = strip.getBoundingClientRect();
    dropAt = Math.max(0, Math.min(n, Math.round((e.clientX - r.left + strip.scrollLeft - LEAD) / ITEM)));
  }
  function stripUp() {
    const p = press;
    const at = dropAt;
    press = null;
    dropAt = null;
    if (!p || at === null || !doc) return;
    dragged = true;
    setTimeout(() => (dragged = false), 0);
    const moving = picked.has(p.i) ? [...picked].sort((a, b) => a - b) : [p.i];
    if (at >= moving[0] && at <= moving.at(-1)! + 1 && moving.length === moving.at(-1)! - moving[0] + 1) return;
    const before = moving.filter((i) => i < at).length;
    ed.commit(moveFramesTo(doc, moving, at), moving.length > 1 ? 'Move frames' : 'Move frame');
    ed.pick(new Set());
    ed.show(at - before);
    anchor = ed.current;
  }

  // A thumbnail: the frame as it will upload (cropped), fitted in the box.
  function thumb(node: HTMLCanvasElement, args: { d: Doc; i: number }) {
    const paint = ({ d, i }: { d: Doc; i: number }) => {
      const f = d.frames[i];
      const src = f && ed.sources[f.src];
      const g = node.getContext('2d');
      if (!g || !src) return;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      const W = 56 * dpr;
      const H = 40 * dpr;
      node.width = W;
      node.height = H;
      const c = d.crop;
      const k = Math.min(W / c.w, H / c.h);
      g.clearRect(0, 0, W, H);
      g.imageSmoothingQuality = 'medium';
      paintFrame(g, d, i, src, [k, 0, 0, k, (W - c.w * k) / 2 - c.x * k, (H - c.h * k) / 2 - c.y * k]);
      // Only the crop shows.
      g.globalCompositeOperation = 'destination-in';
      g.setTransform(1, 0, 0, 1, 0, 0);
      g.fillRect((W - c.w * k) / 2, (H - c.h * k) / 2, c.w * k, c.h * k);
      g.globalCompositeOperation = 'source-over';
    };
    paint(args);
    return { update: paint };
  }
</script>

{#if doc}
  <div class="tl">
    <div class="bar">
      <div class="group">
        <button type="button" class="tb" aria-label="Previous frame" title="Previous frame (,)" onclick={() => ed.show((ed.current - 1 + n) % n)} disabled={n < 2}><EditorIcon name="skip-back" size={16} /></button>
        <button type="button" class="tb" aria-label={ed.playing ? 'Pause' : 'Play'} title={isFrozen ? 'Frozen at 0% speed' : `${ed.playing ? 'Pause' : 'Play'} (K)`} onclick={() => ed.toggle()} disabled={!ed.canPlay}>
          <Icon name={ed.playing ? 'pause' : 'play'} size={16} />
        </button>
        <button type="button" class="tb" aria-label="Next frame" title="Next frame (.)" onclick={() => ed.show((ed.current + 1) % n)} disabled={n < 2}><EditorIcon name="skip-forward" size={16} /></button>
        <span class="pos ui-mono" aria-live="off">{count(ed.current + 1)} / {count(n)}</span>
        <span class="len ui-mono" title="Loop duration at current speed">{isFrozen ? 'still' : seconds(out?.duration ?? 0)}</span>
        <button type="button" class="tb" aria-label="Onion skin" title="Onion skin: faintly show the previous frame" aria-pressed={ed.onion} onclick={() => (ed.onion = !ed.onion)} disabled={n < 2}><EditorIcon name="onion" size={16} /></button>
      </div>
      <div class="group acts" role="group" aria-label="Frames">
        <button type="button" class="tb" aria-label="Select a range" title={ed.ranging ? 'Selecting a range: click its last frame' : 'Select a range (or Shift-click)'} aria-pressed={ed.ranging} onclick={toggleRange} disabled={n < 2}><EditorIcon name="range" size={16} /></button>
        <button type="button" class="tb" aria-label="Keep only selected frames" title="Trim to the selected frames" onclick={keep} disabled={!many || targets.length >= n}><EditorIcon name="scissors" size={16} /></button>
        <button type="button" class="tb" aria-label="Delete {many ? 'frames' : 'frame'}" title="Delete (Del)" onclick={remove} disabled={n < 2 || targets.length >= n}><Icon name="trash" size={16} /></button>
        <button type="button" class="tb" aria-label="Duplicate {many ? 'frames' : 'frame'}" title="Duplicate (Ctrl+D)" onclick={duplicate}><EditorIcon name="duplicate" size={16} /></button>
        <span class="gap" aria-hidden="true"></span>
        <button type="button" class="tb" aria-label="Move earlier" title="Move earlier (Alt+←, or drag)" onclick={() => move(-1)} disabled={targets[0] === 0}><EditorIcon name="earlier" size={16} /></button>
        <button type="button" class="tb" aria-label="Move later" title="Move later (Alt+→, or drag)" onclick={() => move(1)} disabled={targets.at(-1) === n - 1}><EditorIcon name="later" size={16} /></button>
        <button type="button" class="tb" aria-label="Reverse" title="Reverse" onclick={reverse} disabled={n < 2}><EditorIcon name="reverse" size={16} /></button>
        <button type="button" class="tb" aria-label="Boomerang" title="Boomerang: forward, then back" onclick={boomerang} disabled={n < 3}><EditorIcon name="boomerang" size={16} /></button>
      </div>
    </div>
    {#if n > 1}
      <div class="speedbar">
        <div class="spd" role="group" aria-labelledby="spd-{uid}">
          <span class="ui-label" id="spd-{uid}"><EditorIcon name="gauge" size={14} /> Speed</span>
          <input class="slider" type="range" min="0" max={SPEED_STEPS} step="1" value={speedToSlider(pct)} aria-label="Speed" aria-valuetext="{pct}%"
            oninput={(e) => toSpeed(speedFromSlider(+e.currentTarget.value), false)} onchange={(e) => toSpeed(speedFromSlider(+e.currentTarget.value), true)} />
          <span class="pctbox"><input class="num" inputmode="numeric" bind:value={pctInput} aria-label="Speed in percent" onkeydown={pctKey} onblur={setPct} /><span class="unit" aria-hidden="true">%</span></span>
          <button type="button" class="ui-btn ghost small" onclick={() => toSpeed(100, true)} disabled={pct === 100} aria-label="Reset speed to 100%" title="Reset to original speed">100%</button>
        </div>
        <div class="scope" title="What edits change: drawings, turns and the delay. Crop and size always change every frame.">
          <span class="ui-label" aria-hidden="true">Edit</span>
          <Segmented label="Edit" size="s" height={30} options={scopes} value={ed.scope} onchange={(v) => ed.setScope(v)} />
          <label class="delay">
            <span class="ui-label">Delay</span>
            <span class="pctbox"><input class="num" inputmode="numeric" bind:value={delayInput} aria-label="Delay in ms"
              onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); setDelay(true); } }} onblur={() => setDelay()} /><span class="unit" aria-hidden="true">ms</span></span>
          </label>
        </div>
        <p class="spdnote" class:warn={isFrozen} role="status">
          {#if isFrozen}Uploads as a still picture of frame {count(ed.current + 1)}.
          {:else if merged && out}{count(out.frames)} of {count(n)} frames will upload, to stay within the frame rate limit.
          {:else if many}{ed.scope === 'all' ? `${count(targets.length)} frames selected, edits change every frame.` : `Edits change ${count(targets.length)} frames. Crop and size change all.`}
          {:else}{ed.scope === 'all' ? 'Edits change every frame.' : 'Edits change this frame only. Crop and size change all.'}{/if}
        </p>
      </div>
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class="strip"
      bind:this={strip}
      bind:clientWidth={width}
      onscroll={() => (scroll = strip?.scrollLeft ?? 0)}
      role="listbox"
      aria-label="Frames"
      aria-multiselectable="true"
      aria-orientation="horizontal"
      aria-activedescendant="f-{uid}-{ed.current}"
      tabindex="0"
      onkeydown={keydown}
      onpointermove={stripMove}
      onpointerup={stripUp}
      onpointercancel={() => {
        press = null;
        dropAt = null;
      }}
    >
      <div class="track" style:width="{LEAD + n * ITEM}px">
        {#each visible as i (doc.frames[i]?.id ?? i)}
          {@const f = doc.frames[i]}
          {#if f}
            <div
              class="item"
              id="f-{uid}-{i}"
              role="option"
              tabindex="-1"
              aria-selected={i === ed.current || picked.has(i)}
              aria-label="Frame {i + 1}, {f.delay} ms"
              class:cur={i === ed.current}
              class:pick={picked.has(i)}
              style:left="{LEAD + i * ITEM}px"
              onpointerdown={(e) => itemDown(e, i)}
              onclick={(e) => !dragged && pick(i, e)}
              onkeydown={() => {}}
            >
              <canvas class="th" use:thumb={{ d: doc, i }} aria-hidden="true"></canvas>
              <span class="meta ui-mono">{i + 1}<span class="d">{f.delay}</span></span>
            </div>
          {/if}
        {/each}
        {#if dropAt !== null}<span class="drop" style:left="{LEAD + dropAt * ITEM - 3}px" aria-hidden="true"></span>{/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .tl { display: grid; grid-auto-rows: auto; min-width: 0; border-top: 1px solid var(--border); background: var(--surface); }
  .bar { display: flex; align-items: center; justify-content: space-between; gap: 4px 12px; flex-wrap: wrap; min-width: 0; padding: 4px 8px; border-bottom: 1px solid var(--border); }
  .group { display: flex; align-items: center; gap: 2px; min-width: 0; }
  .acts { flex-wrap: wrap; justify-content: flex-end; }
  .scope { display: flex; align-items: center; gap: 8px; min-width: 0; }
  /* The second option's words change ("This frame", "12 frames"); the delay beside it stays put. */
  .scope :global(.seg) { width: 226px; }
  .tb { display: inline-grid; place-items: center; width: 32px; height: 32px; padding: 0; border: 0; border-radius: var(--radius-btn); background: none; color: var(--muted);
    cursor: pointer; transition: color var(--fast), background-color var(--fast); }
  .tb[aria-pressed='true'] { background: var(--accent-dim); color: var(--accent-text); }
  .gap { width: 1px; height: 18px; margin: 0 4px; background: var(--border); }
  .tb:disabled { opacity: .4; cursor: not-allowed; }
  .tb:active:not(:disabled) { transform: scale(var(--press)); }
  .tb:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .pos, .len { padding: 0 8px; font-size: var(--t-fine); color: var(--muted); white-space: nowrap; }
  .pos { min-width: 92px; text-align: center; color: var(--text); }
  .len { border-left: 1px solid var(--border); }
  .delay { display: inline-flex; align-items: center; gap: 8px; margin-left: 4px; }
  .num { width: 62px; height: 30px; padding: 0 8px; border: 1px solid var(--field-border, var(--border-strong)); border-radius: var(--radius-btn); background: var(--bg); color: var(--text);
    font: inherit; font-size: var(--t-fine); font-weight: 500; font-variant-numeric: tabular-nums; text-align: right; }
  .num:focus-visible, .slider:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .speedbar { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; min-width: 0; padding: 4px 8px; border-bottom: 1px solid var(--border); }
  .spd { display: flex; align-items: center; gap: 8px; min-width: 0; flex: 1 1 280px; max-width: 420px; }
  .spd .ui-label { display: inline-flex; align-items: center; gap: 4px; white-space: nowrap; }
  .slider { flex: 1; min-width: 80px; accent-color: var(--primary); }
  .pctbox { position: relative; display: inline-flex; align-items: center; }
  .pctbox .num { width: 70px; padding-right: 22px; }
  .delay .pctbox .num { padding-right: 28px; }
  .pctbox .unit { position: absolute; right: 8px; pointer-events: none; }
  /* Its own line of one height: its words change, the frames under it stay put. */
  .spdnote { flex: 1 0 100%; min-width: 0; margin: 0; overflow: hidden; font-size: var(--text-hint); line-height: 16px; color: var(--dim); text-overflow: ellipsis; white-space: nowrap; }
  .spdnote.warn { color: var(--text); }
  @media (max-width: 479.98px) { .scope { gap: 4px; } .scope :global(.seg) { width: 190px; } .delay { gap: 4px; margin: 0; } .delay .pctbox .num { width: 62px; } }
  .unit { font-size: var(--t-fine); color: var(--dim); white-space: nowrap; }
  .strip { position: relative; height: 72px; overflow: auto hidden; overscroll-behavior: contain; outline: none; touch-action: pan-x; }
  .strip:focus-visible { box-shadow: inset 0 0 0 2px var(--focus-ring); }
  .track { position: relative; height: 100%; }
  .item { position: absolute; top: 6px; width: 60px; height: 60px; display: grid; grid-template-rows: 42px auto; justify-items: center; gap: 2px; padding: 0 2px;
    border-radius: var(--radius-btn); cursor: pointer; user-select: none; -webkit-user-select: none; }
  .th { width: 56px; height: 40px; border-radius: 2px; background: repeating-conic-gradient(var(--checker-a) 0 25%, var(--checker-b) 0 50%) 0 0 / 10px 10px; box-shadow: 0 0 0 1px var(--border); }
  .item.pick { background: var(--accent-dim); }
  .item.cur .th { box-shadow: 0 0 0 2px var(--primary); }
  .meta { display: flex; gap: 6px; font-size: 11px; line-height: 14px; color: var(--dim); }
  .item.cur .meta { color: var(--text); font-weight: 600; }
  .d { color: var(--dim); font-weight: 400; }
  .drop { position: absolute; top: 4px; bottom: 4px; width: 3px; background: var(--primary); border-radius: 2px; }
  @media (hover: hover) {
    .tb:hover:not(:disabled):not([aria-pressed='true']) { color: var(--text); background: var(--surface-hover); }
    .item:hover .th { box-shadow: 0 0 0 1px var(--border-strong); }
    .item.cur:hover .th { box-shadow: 0 0 0 2px var(--primary); }
  }
  :global(html[data-input='touch']) .tb { width: 40px; height: 40px; }
  :global(html[data-input='touch']) .num { height: 40px; font-size: 16px; }
</style>
