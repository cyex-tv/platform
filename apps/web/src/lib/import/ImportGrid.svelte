<script lang="ts">
  // One platform's emotes in the import's Customize step, as a grid or a list, with the browse
  // grid's way of picking (its pure model, lib/components/browse/selection, capped at the import's
  // maximum): click or Ctrl/⌘+click toggles one and makes it the anchor, Shift+click gives the range
  // from the anchor the state the clicked one ends up with, Space and Shift+Space do the same for the
  // focused one, Ctrl/⌘+A picks everything. With a mouse or pen, press and drag draws a rectangle:
  // started on a picked emote it unpicks what it touches, otherwise it picks; Ctrl/⌘ flips each;
  // Esc mid-drag puts the picks back. Emotes imported before are greyed out and can't be picked.
  // The list shows what the platform said about each one and what it gets here.
  import Icon from '$lib/components/Icon.svelte';
  import * as S from '$lib/components/browse/selection';
  import { clean } from '$lib/format';
  import { dims, STATE_WORD, type PreviewEmote } from './flow';
  import ProviderPicture from './ProviderPicture.svelte';

  type Props = {
    emotes: readonly PreviewEmote[];
    sel: S.Selection;
    onstep: (s: S.Step) => void;
    view: 'grid' | 'list';
    /** The most one import takes. */
    max: number;
    /** The platform's name, for labels. */
    from: string;
  };
  let { emotes, sel, onstep, view, max, from }: Props = $props();

  const order = $derived(emotes.filter((e) => !e.alreadyImported).map((e) => e.externalId));
  const picked = $derived(new Set(sel.ids));
  let root = $state<HTMLDivElement>();

  const liOf = (t: EventTarget | null) => (t instanceof Element ? t.closest<HTMLElement>('li[data-id]') : null);

  // ---- The drag rectangle (mouse and pen; a finger scrolls, and a tap toggles).
  let band = $state<S.Box | null>(null);
  let press: { start: S.Point; client: S.Point; dragging: boolean; base: S.Selection; mode: S.DragMode | null; boxes: (S.Box & { id: string })[] } | null = null;
  let swallow = false;
  let frame = 0;
  // Inside the dialog the scroller is the list's own box, not the window.
  const scroller = () => root?.closest<HTMLElement>('[data-scroll]') ?? null;
  const offset = () => {
    const s = scroller();
    return { x: s?.scrollLeft ?? 0, y: s?.scrollTop ?? 0 };
  };
  const at = (c: S.Point): S.Point => {
    const o = offset();
    return { x: c.x + o.x, y: c.y + o.y };
  };
  function measure() {
    const o = offset();
    return [...(root?.querySelectorAll<HTMLElement>('li[data-id]') ?? [])].map((li) => {
      const r = li.getBoundingClientRect();
      return { id: li.dataset.id!, left: r.left + o.x, top: r.top + o.y, right: r.right + o.x, bottom: r.bottom + o.y };
    });
  }
  function update() {
    if (!press?.dragging) return;
    const r = S.rect(press.start, at(press.client));
    band = r;
    const hits = S.hitTest(r, press.boxes);
    press.mode ??= hits.length ? S.dragMode(press.base, hits[0]) : null;
    onstep(S.drag(press.base, hits, press.mode ?? 'add', max));
  }
  function loop() {
    if (!press?.dragging) return;
    const s = scroller();
    if (s) {
      const r = s.getBoundingClientRect();
      const v = S.edgeSpeed(press.client.y - r.top, r.height, 40, 20);
      if (v) s.scrollTop += v;
    }
    update();
    frame = requestAnimationFrame(loop);
  }
  function listen(on: boolean) {
    const f = on ? addEventListener : removeEventListener;
    f('pointermove', onmove);
    f('pointerup', onup);
    f('pointercancel', onup);
    f('keydown', onescape, true);
  }
  function ondown(ev: PointerEvent) {
    swallow = false;
    if (ev.button !== 0 || ev.pointerType === 'touch' || ev.shiftKey) return;
    if ((ev.target as Element).closest?.('a')) return;
    const li = liOf(ev.target);
    const ctrl = ev.ctrlKey || ev.metaKey;
    const client = { x: ev.clientX, y: ev.clientY };
    press = { start: at(client), client, dragging: false, base: sel, mode: li || ctrl ? S.dragMode(sel, li?.dataset.id ?? null, ctrl) : null, boxes: [] };
    listen(true);
  }
  function onmove(ev: PointerEvent) {
    if (!press) return;
    press.client = { x: ev.clientX, y: ev.clientY };
    if (!press.dragging) {
      if (!S.moved(press.start, at(press.client))) return;
      press.dragging = true;
      press.boxes = measure();
      getSelection()?.removeAllRanges();
      frame = requestAnimationFrame(loop);
    }
    update();
  }
  function onup() {
    listen(false);
    cancelAnimationFrame(frame);
    if (press?.dragging) {
      swallow = true;
      setTimeout(() => (swallow = false), 0);
    }
    press = null;
    band = null;
  }
  // Esc mid-drag puts the picks back; caught first, so the dialog doesn't close as well.
  function onescape(ev: KeyboardEvent) {
    if (ev.key !== 'Escape' || !press?.dragging) return;
    ev.preventDefault();
    ev.stopPropagation();
    const base = press.base;
    onup();
    onstep(S.cancelDrag(base));
  }
  $effect(() => () => onup());

  // ---- Clicks and keys.
  function onclick(ev: MouseEvent) {
    if (swallow) {
      swallow = false;
      return;
    }
    if ((ev.target as Element).closest?.('a')) return;
    const li = liOf(ev.target);
    if (!li) return;
    const id = li.dataset.id!;
    onstep(ev.shiftKey ? S.range(sel, order, id, max) : S.toggle(sel, id, max));
  }
  function onkeydown(ev: KeyboardEvent) {
    if ((ev.key === 'a' || ev.key === 'A') && (ev.ctrlKey || ev.metaKey) && !ev.altKey) {
      ev.preventDefault();
      onstep(S.all(sel, order, max));
      return;
    }
    if (ev.key !== ' ') return;
    const li = liOf(ev.target);
    if (!li) return;
    ev.preventDefault();
    const id = li.dataset.id!;
    onstep(ev.shiftKey ? S.range(sel, order, id, max) : S.toggle(sel, id, max));
  }

  const label = (e: PreviewEmote) => clean(e.name);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="area" class:list={view === 'list'} bind:this={root} onpointerdown={ondown} {onclick} {onkeydown}>
  <ul class={view} aria-label="Your emotes on {from}">
    {#each emotes as e (e.externalId)}
      {@const on = picked.has(e.externalId)}
      {#if e.alreadyImported}
        <li class="done">
          <div class="pick" aria-disabled="true">
            <ProviderPicture src={e.previewUrl} name={e.name} animated={e.animated} size={view === 'grid' ? 72 : 40} />
            <span class="name"><bdi>{label(e)}</bdi></span>
          </div>
          <span class="meta">
            Already imported{e.emoteId ? '. ' : ''}{#if e.emoteId}<a class="link" href="/emotes/{encodeURIComponent(e.emoteId)}">Open it here</a>{/if}
          </span>
        </li>
      {:else}
        <li data-id={e.externalId} class:on>
          <button type="button" class="pick" role="checkbox" aria-checked={on} aria-describedby={view === 'list' ? `d-${e.externalId}` : undefined}>
            <span class="box" aria-hidden="true">{#if on}<Icon name="check" size={12} stroke={2.4} />{/if}</span>
            <ProviderPicture src={e.previewUrl} name={e.name} animated={e.animated} size={view === 'grid' ? 72 : 40} />
            <span class="name"><bdi>{label(e)}</bdi></span>
            {#if view === 'grid'}
              <span class="flags">
                {#if e.private}<span title="Comes in private"><Icon name="lock" size={13} /><span class="sr-only">, private</span></span>{/if}
                {#if e.zeroWidth}<span title="Zero-width"><Icon name="layers" size={13} /><span class="sr-only">, zero-width</span></span>{/if}
                {#if e.personalUse === 'DENIED'}<span title={e.personalReason ?? 'Not for personal use'}><Icon name="user-x" size={13} /><span class="sr-only">, not for personal use</span></span>{/if}
                {#if e.notes.length}<span title={e.notes.join(' ')}><Icon name="flag" size={13} /><span class="sr-only">, {e.notes.join(' ')}</span></span>{/if}
              </span>
            {/if}
          </button>
          {#if view === 'list'}
            <div class="meta" id="d-{e.externalId}">
              <dl>
                <div><dt>On {from}</dt><dd>{e.originListing}. {e.originPersonal}.</dd></div>
                <div>
                  <dt>Here</dt>
                  <dd>Public listing: {STATE_WORD[e.publicListing].toLowerCase()}. Personal use: {STATE_WORD[e.personalUse].toLowerCase()}{e.personalReason ? ` (${e.personalReason.replace(/\.$/, '')})` : ''}.</dd>
                </div>
                <div>
                  <dt>Picture</dt>
                  <dd><span class="mono">{dims(e)}</span>{[e.animated && 'animated', e.private && 'private', e.zeroWidth && 'zero-width'].filter(Boolean).map((w) => ` · ${w}`).join('')}</dd>
                </div>
              </dl>
              {#each e.notes as n (n)}<p class="note">{n}</p>{/each}
            </div>
          {/if}
        </li>
      {/if}
    {/each}
  </ul>
  {#if band && root}
    {@const o = root.getBoundingClientRect()}
    {@const s = offset()}
    <div class="band" aria-hidden="true" style:left="{band.left - (o.left + s.x)}px" style:top="{band.top - (o.top + s.y)}px" style:width="{band.right - band.left}px" style:height="{band.bottom - band.top}px"></div>
  {/if}
</div>

<style>
  .area { position: relative; user-select: none; -webkit-user-select: none; }
  ul { list-style: none; margin: 0; padding: 0; }
  /* Roomy tiles with a gap (the browse grid's rhythm): a square art box of 72px, the name under it
     on up to two lines, the tick and the marks in the corners clear of the art. The gaps are
     still inside the drag area, so a rectangle can start between tiles. */
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(156px, 1fr)); gap: 12px; }
  .grid li { position: relative; min-width: 0; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); }
  .grid .pick { display: grid; justify-items: center; align-content: start; gap: 10px; width: 100%; height: 100%; min-height: 156px; padding: 30px 10px 12px;
    border: 0; border-radius: inherit; background: none; color: var(--text); font: inherit; text-align: center; cursor: pointer; touch-action: manipulation; }
  .grid .name { max-width: 100%; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden;
    overflow-wrap: anywhere; font-size: var(--t-ui); font-weight: 500; line-height: 1.3; }
  .grid .box { position: absolute; top: 8px; left: 8px; width: 18px; height: 18px; }
  .grid .flags { position: absolute; top: 9px; right: 9px; display: flex; gap: 6px; color: var(--dim); }
  .grid .done { display: grid; align-content: start; }
  .grid .done .pick { min-height: 0; padding-bottom: 4px; height: auto; }
  .grid .done .meta { padding: 0 8px 10px; text-align: center; font-size: var(--text-hint); color: var(--dim); }

  /* The picked state: an inset accent hairline (the contact sheet's look) and a filled tick box. */
  .grid li.on { border-color: var(--accent-border); }
  .box { display: inline-grid; place-items: center; width: 16px; height: 16px; flex: none; border: 1px solid var(--border-strong); border-radius: var(--radius-sm);
    background: var(--bg); color: var(--primary-ink); }
  li.on .box { background: var(--primary); border-color: var(--primary); }
  .pick:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (hover: hover) and (pointer: fine) { li[data-id]:not(.on):hover { background: var(--surface-hover); } }

  .done { color: var(--dim); }
  .done .pick { cursor: default; opacity: .55; }

  .list li { display: grid; grid-template-columns: minmax(180px, 260px) minmax(0, 1fr); gap: 4px 16px; align-items: start; padding: 8px 0; border-bottom: 1px solid var(--border); }
  .list li.on { box-shadow: inset 2px 0 0 var(--primary); }
  .list .pick { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 0 8px; border: 0; background: none; color: var(--text); font: inherit;
    text-align: left; cursor: pointer; min-width: 0; touch-action: manipulation; }
  .list .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  .list .meta { min-width: 0; padding: 2px 8px 2px 0; font-size: var(--t-small); color: var(--muted); }
  .list .done .meta { padding-top: 12px; }
  dl { display: grid; gap: 2px; margin: 0; }
  dl div { display: grid; grid-template-columns: 72px minmax(0, 1fr); gap: 8px; }
  dt { color: var(--dim); font-size: var(--text-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; padding-top: 2px; }
  dd { margin: 0; overflow-wrap: anywhere; }
  .mono { font-family: var(--font-mono); font-variant-numeric: tabular-nums; }
  .note { margin: 4px 0 0; color: var(--text); }
  .link { color: var(--accent-text); }

  .band { position: absolute; z-index: 2; pointer-events: none; border: 1px solid var(--accent-border); border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--primary) 8%, transparent); }

  @media (max-width: 639.98px) {
    .grid { grid-template-columns: repeat(auto-fill, minmax(132px, 1fr)); gap: 8px; }
    .grid .pick { min-height: 140px; padding-top: 28px; }
    .list li { grid-template-columns: minmax(0, 1fr); }
    .list .meta { padding-left: 34px; }
    .list .done .meta { padding-top: 0; padding-left: 58px; }
  }
  @media (forced-colors: active) { .band, .grid li.on { border-color: Highlight; } li.on .box { background: Highlight; } }
</style>
