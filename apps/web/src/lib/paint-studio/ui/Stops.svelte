<script lang="ts">
  // Colour stops as a gradient editor: the ramp with a marker per stop. Drag a marker to move its
  // stop, click the ramp to add one there (in the colour the ramp has at that point), and pick a
  // marker to edit its colour and position below. Markers are sliders for the keyboard: arrows
  // move (Shift for 10%), Delete removes. Positions never go backwards: moving a stop past a
  // neighbour re-sorts the list, and the moved stop stays picked.
  import { hexToRgba, LIMITS, rgbaToHex, round4, type Issue, type Stop } from '../format';
  import Colour from './Colour.svelte';
  import Glyph from './Glyph.svelte';
  import Slider from './Slider.svelte';

  type Props = { stops: Stop[]; onchange: (s: Stop[]) => void; issues?: Issue[]; min?: number; max?: number; label?: string };
  let { stops, onchange, issues = [], min = LIMITS.stopsMin, max = LIMITS.stopsMax, label = 'Color stops' }: Props = $props();
  const uid = $props.id();

  const ramp = $derived(`linear-gradient(90deg, ${stops.map((s) => `${s.color} ${s.at * 100}%`).join(', ')})`);
  const general = $derived(issues.find((i) => i.index == null)?.message ?? null);
  const rowIssue = (i: number) => issues.find((x) => x.index === i)?.message ?? null;
  const flagged = $derived(issues.filter((x) => x.index != null).map((x) => x.index!));

  let picked = $state(0);
  // A list that changed from outside (a preset, an import) keeps a stop picked.
  const sel = $derived(Math.min(picked, Math.max(0, stops.length - 1)));
  const current = $derived(stops[sel] ?? null);

  /** Sorts by position, telling where the stop that was at `i` ended up. */
  function placed(next: Stop[], i: number): { list: Stop[]; at: number } {
    const order = next.map((s, k) => ({ s: { at: Math.min(1, Math.max(0, s.at)), color: s.color }, k })).sort((a, b) => a.s.at - b.s.at || a.k - b.k);
    return { list: order.map((o) => o.s), at: order.findIndex((o) => o.k === i) };
  }
  function set(i: number, patch: Partial<Stop>) {
    const next = stops.map((s, j) => (j === i ? { ...s, ...patch } : s));
    if (patch.at == null) return onchange(next);
    const r = placed(next, i);
    picked = r.at;
    onchange(r.list);
  }
  function remove(i: number) {
    if (stops.length <= min) return;
    onchange(stops.filter((_, j) => j !== i));
    picked = Math.max(0, i - 1);
  }

  /** The colour the ramp has at `at` (0..1). */
  function colourAt(at: number): string {
    if (!stops.length) return '#FFFFFF';
    if (at <= stops[0].at) return stops[0].color;
    for (let i = 1; i < stops.length; i++) {
      const a = stops[i - 1], b = stops[i];
      if (at <= b.at) {
        const t = b.at > a.at ? (at - a.at) / (b.at - a.at) : 0;
        const A = hexToRgba(a.color), B = hexToRgba(b.color);
        return rgbaToHex(...(A.map((v, k) => v + (B[k] - v) * t) as [number, number, number, number]));
      }
    }
    return stops[stops.length - 1].color;
  }
  function addAt(at: number) {
    if (stops.length >= max) return;
    const r = placed([...stops, { at: round4(at), color: colourAt(at) }], stops.length);
    picked = r.at;
    onchange(r.list);
  }
  // The button: a new stop in the middle of the widest gap.
  function addInGap() {
    if (stops.length < 2) return addAt(stops.length ? 1 : 0);
    let gi = 0;
    for (let i = 1; i < stops.length - 1; i++) if (stops[i + 1].at - stops[i].at > stops[gi + 1].at - stops[gi].at) gi = i;
    addAt((stops[gi].at + stops[gi + 1].at) / 2);
  }
  function reverse() {
    onchange(placed(stops.map((s) => ({ ...s, at: round4(1 - s.at) })).reverse(), 0).list);
    picked = stops.length - 1 - sel;
  }
  const spread = () => onchange(stops.map((s, i) => ({ ...s, at: round4(stops.length > 1 ? i / (stops.length - 1) : 0) })));

  // ---- dragging a marker ----
  let track: HTMLDivElement;
  let dragging = $state<number | null>(null);
  const posOf = (x: number) => {
    const r = (track.querySelector('.ps-stopramp') ?? track).getBoundingClientRect();
    return round4(Math.min(1, Math.max(0, (x - r.left) / Math.max(1, r.width))));
  };
  function down(e: PointerEvent, i: number) {
    if (e.button !== 0) return;
    e.preventDefault();
    picked = i;
    dragging = i;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    (e.currentTarget as HTMLElement).focus();
  }
  function move(e: PointerEvent) {
    if (dragging == null) return;
    const at = round4(Math.round(posOf(e.clientX) * 1000) / 1000);
    if (at === stops[dragging]?.at) return;
    const r = placed(stops.map((s, j) => (j === dragging ? { ...s, at } : s)), dragging);
    dragging = r.at;
    picked = r.at;
    onchange(r.list);
  }
  const up = () => (dragging = null);
  function key(e: KeyboardEvent, i: number) {
    const step = e.shiftKey ? 0.1 : 0.01;
    const s = stops[i];
    let at: number | null = null;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') at = s.at - step;
    else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') at = s.at + step;
    else if (e.key === 'Home') at = 0;
    else if (e.key === 'End') at = 1;
    else if ((e.key === 'Delete' || e.key === 'Backspace') && stops.length > min) {
      e.preventDefault();
      remove(i);
      focusPicked();
      return;
    } else return;
    e.preventDefault();
    set(i, { at: round4(Math.min(1, Math.max(0, at))) });
    focusPicked();
  }
  // Focus follows the picked stop to its place in the list, once it's drawn there.
  const focusPicked = () => requestAnimationFrame(() => track?.querySelectorAll<HTMLElement>('.ps-stop')[picked]?.focus());
</script>

<div class="ps-group" role="group" aria-label={label}>
  <div class="ps-rowhead">
    <strong>{label}</strong>
    <span class="ps-count" class:ps-count-bad={stops.length > max || stops.length < min}>{stops.length} of {max}</span>
  </div>
  <div class="ps-stopbar" bind:this={track}>
    <!-- Clicking the ramp itself adds a stop there; the markers are the keyboard way in. -->
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="ps-bar ps-stopramp" title={stops.length < max ? 'Click to add a stop here' : undefined} onclick={(e) => {
      if (stops.length >= max) return;
      addAt(posOf(e.clientX));
      focusPicked();
    }}><span style:background-image={ramp}></span></div>
    {#each stops as s, i (i)}
      <button
        type="button"
        class="ps-stop"
        class:on={i === sel}
        class:bad={flagged.includes(i)}
        role="slider"
        aria-label="Stop {i + 1}"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(s.at * 1000) / 10}
        aria-valuetext="{Math.round(s.at * 1000) / 10}%, {s.color}"
        aria-controls="{uid}-edit"
        style:left="calc(8px + (100% - 16px) * {s.at})"
        style:--c={s.color}
        onpointerdown={(e) => down(e, i)}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={up}
        onclick={() => (picked = i)}
        onkeydown={(e) => key(e, i)}
      ><span></span></button>
    {/each}
  </div>
  <p class="ps-hint">Drag a marker to move its stop, click the bar to add one. Arrow keys move the picked stop, Delete removes it.</p>
  {#if general}<p class="ps-msg" role="alert">{general}</p>{/if}

  {#if current}
    <div class="ps-rowcard" id="{uid}-edit">
      <div class="ps-rowhead">
        <strong>Stop {sel + 1}</strong>
        <button type="button" class="ui-icon" aria-label="Remove stop {sel + 1}" title="Remove stop {sel + 1}" disabled={stops.length <= min} onclick={() => remove(sel)}><Glyph name="trash" /></button>
      </div>
      <Colour label="Stop {sel + 1} color" hideLabel value={current.color} onchange={(c) => set(sel, { color: c })} error={rowIssue(sel)} />
      <Slider label="Position" unit="%" min={0} max={100} step={0.1} value={round4(current.at * 100)} onchange={(v) => set(sel, { at: round4(v / 100) })} />
    </div>
  {/if}
  <div class="ui-actions">
    <button type="button" class="ui-btn secondary small" onclick={addInGap} disabled={stops.length >= max}><Glyph name="plus" /> Add stop</button>
    <button type="button" class="ui-btn ghost small" onclick={reverse} disabled={stops.length < 2}>Reverse</button>
    <button type="button" class="ui-btn ghost small" onclick={spread} disabled={stops.length < 2}>Space evenly</button>
  </div>
  {#if stops.length >= max}<p class="ps-hint">Maximum number of stops reached.</p>{/if}
</div>
