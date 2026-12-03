<script lang="ts">
  // The review queue's ready reject reasons (review.settings): what the reject dialog offers in one
  // click. A short list, edited in place: change the words, drag a reason by its handle (or move
  // it with the arrow keys on the handle, or from its "..." menu: up, down, to the top, to the
  // bottom), remove it, add one (at most 12, each up to 200 characters on one line). Save sends the whole list
  // (setReviewReasons, audited). Reviewers without review.settings see the list read-only.
  import { gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { indexAt, moved, movedNote, target } from '$lib/admin/reorder';
  import State from '$lib/components/State.svelte';
  import { count } from '$lib/format';
  import { REVIEW_REASONS, SET_REVIEW_REASONS } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { onDestroy, tick } from 'svelte';

  const MAX = 12;
  const LEN = 200;
  const editable = can('review.settings');

  type Row = { key: number; text: string };
  let seq = 0;
  let rows = $state<Row[]>([]);
  let saved = $state<string[]>([]);
  let busy = $state(false);
  let list = $state<HTMLOListElement>();

  const L = loader(async ({ fetch }) => {
    const r = (await gql(REVIEW_REASONS, {}, fetch)).reviewReasons;
    saved = r;
    rows = r.map((text) => ({ key: ++seq, text }));
    return r;
  });

  const cleaned = $derived(rows.map((r) => r.text.trim()));
  const dirty = $derived(cleaned.join('\n') !== saved.join('\n'));
  const blank = $derived(cleaned.some((t) => !t));
  const repeats = $derived(cleaned.filter((t, i) => t && cleaned.findIndex((o) => o.toLowerCase() === t.toLowerCase()) !== i).length);

  async function focusRow(i: number) {
    await tick();
    list?.querySelectorAll<HTMLInputElement>('input')[i]?.focus();
  }
  function add() {
    if (rows.length >= MAX) return;
    rows = [...rows, { key: ++seq, text: '' }];
    void focusRow(rows.length - 1);
  }
  function remove(i: number) {
    rows = rows.filter((_, k) => k !== i);
    void focusRow(Math.min(i, rows.length - 1));
  }
  // Moving: the menu and the handle's arrow keys go through `moveTo`; a drag moves the row as the
  // pointer crosses its neighbours. `said` is what a screen reader hears.
  let said = $state('');
  let menu = $state<number | null>(null);
  function moveTo(i: number, to: number | null, focus: 'grip' | 'more' | null = null, announce = true) {
    if (to === null) return;
    const row = rows[i];
    rows = moved(rows, i, to);
    if (announce) said = movedNote(row.text.trim() || `Reason ${i + 1}`, to, rows.length);
    if (focus) void tick().then(() => list?.querySelectorAll<HTMLElement>(`.${focus}`)[to]?.focus());
  }
  function fromMenu(i: number, how: 'up' | 'down' | 'top' | 'bottom') {
    menu = null;
    moveTo(i, target(i, rows.length, how), 'more');
  }
  function removeFromMenu(i: number) {
    menu = null;
    remove(i);
  }
  function gripKey(ev: KeyboardEvent, i: number) {
    const how = ev.key === 'ArrowUp' ? 'up' : ev.key === 'ArrowDown' ? 'down' : ev.key === 'Home' ? 'top' : ev.key === 'End' ? 'bottom' : null;
    if (!how || ev.ctrlKey || ev.metaKey || ev.altKey) return;
    ev.preventDefault();
    moveTo(i, target(i, rows.length, how), 'grip');
  }

  // The drag, by hand: the pointer is followed on the window (a row that moves in the list would
  // drop a capture), and the row takes the place of the one the pointer is over.
  let dragging = $state<number | null>(null);
  // Takes off the window listeners of a drag in progress: a new drag, or the page closing mid-drag.
  let endDrag: (() => void) | null = null;
  onDestroy(() => endDrag?.());
  function startDrag(ev: PointerEvent, key: number) {
    if (ev.button !== 0 || !list) return;
    ev.preventDefault();
    endDrag?.();
    dragging = key;
    const startAt = rows.findIndex((r) => r.key === key);
    const move = (e: PointerEvent) => {
      const from = rows.findIndex((r) => r.key === key);
      const boxes = [...list!.children].map((li) => {
        const b = li.getBoundingClientRect();
        return { top: b.top, height: b.height };
      });
      const to = indexAt(e.clientY, boxes);
      if (from >= 0 && to >= 0 && to !== from) moveTo(from, to, null, false);
    };
    const stop = () => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', end);
      removeEventListener('pointercancel', end);
    };
    const end = () => {
      dragging = null;
      endDrag = null;
      stop();
      // Said once, on the drop: not at every row the pointer crossed.
      const now = rows.findIndex((r) => r.key === key);
      if (now >= 0 && now !== startAt) said = movedNote(rows[now].text.trim() || `Reason ${now + 1}`, now, rows.length);
    };
    endDrag = stop;
    addEventListener('pointermove', move);
    addEventListener('pointerup', end);
    addEventListener('pointercancel', end);
  }
  function reset() {
    rows = saved.map((text) => ({ key: ++seq, text }));
  }
  async function save(ev: SubmitEvent) {
    ev.preventDefault();
    if (busy || !dirty || blank) return;
    busy = true;
    try {
      const r = (await gql(SET_REVIEW_REASONS, { reasons: cleaned })).setReviewReasons;
      saved = r;
      rows = r.map((text) => ({ key: ++seq, text }));
      notify('Rejection reasons saved.');
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Rejection reasons - Admin - cyex.tv</title></svelte:head>

<Bar title="Rejection reasons" back={{ href: '/admin/review', label: 'Review queue' }} count={L.data ? `${count(rows.length)} of ${MAX}` : null}>
  {#snippet actions()}
    {#if editable}
      {#if dirty}<button class="ui-btn secondary small" type="button" disabled={busy} onclick={reset}>Discard changes</button>{/if}
      <button class="ui-btn primary small" type="submit" form="reasons-form" disabled={busy || !dirty || blank}>Save</button>
    {/if}
  {/snippet}
</Bar>

<LoadGate source={L} label="Loading reasons…">
{#snippet children()}
  <form id="reasons-form" class="reasons" onsubmit={save}>
    {#if rows.length === 0}
      <State bare title="No preset reasons yet.">Reviewers currently enter custom reasons manually.{#if editable} Add one to offer it in the rejection dialog.{/if}</State>
    {:else}
      <ol class="adm-rows rows" aria-label="Rejection reasons" bind:this={list}>
        {#each rows as r, i (r.key)}
          <li class:drag={dragging === r.key}>
            {#if editable}
              <button class="grip" type="button" aria-label="Move reason {i + 1}: drag, or use the arrow keys" title="Drag to reorder" onpointerdown={(e) => startDrag(e, r.key)} onkeydown={(e) => gripKey(e, i)}><Icon name="grip" size={15} /></button>
            {/if}
            <span class="no ui-num" aria-hidden="true">{i + 1}</span>
            <label class="field">
              <span class="sr-only">Reason {i + 1}</span>
              <input class="ui-input" type="text" bind:value={r.text} maxlength={LEN} readonly={!editable} spellcheck="true" autocomplete="off"
                aria-invalid={!r.text.trim() || undefined} />
            </label>
            {#if editable}
              <Popover label="Reason {i + 1}" kind="menu" align="end" width="200px" sheet dense open={menu === i} onclose={() => menu === i && (menu = null)}>
                {#snippet trigger(props)}
                  <button class="ui-icon more" type="button" {...props} onclick={() => (menu = menu === i ? null : i)} aria-label="More for reason {i + 1}" title="More"><Icon name="more" size={16} /></button>
                {/snippet}
                <div class="menu">
                  <button class="item" type="button" role="menuitem" tabindex="-1" disabled={i === 0} onclick={() => fromMenu(i, 'up')}><Icon name="arrow-up" size={14} />Move up</button>
                  <button class="item" type="button" role="menuitem" tabindex="-1" disabled={i === rows.length - 1} onclick={() => fromMenu(i, 'down')}><Icon name="arrow-down" size={14} />Move down</button>
                  <button class="item" type="button" role="menuitem" tabindex="-1" disabled={i === 0} onclick={() => fromMenu(i, 'top')}><Icon name="chevrons-left" size={14} />Move to top</button>
                  <button class="item" type="button" role="menuitem" tabindex="-1" disabled={i === rows.length - 1} onclick={() => fromMenu(i, 'bottom')}><Icon name="chevrons-right" size={14} />Move to bottom</button>
                  <hr />
                  <button class="item danger" type="button" role="menuitem" tabindex="-1" onclick={() => removeFromMenu(i)}><Icon name="trash" size={14} />Remove</button>
                </div>
              </Popover>
            {/if}
          </li>
        {/each}
      </ol>
    {/if}
    <p class="sr-only" aria-live="polite">{said}</p>
    {#if editable}
      <footer>
        <button class="ui-btn secondary small" type="button" disabled={rows.length >= MAX} onclick={add}><Icon name="plus" size={15} />Add reason</button>
        {#if blank || repeats}<span class="ui-hint count">{#if blank}Fill in or remove the empty one{:else}Repeats are kept once{/if}</span>{/if}
      </footer>
    {:else}
      <p class="ui-hint ro">Requires the “Edit rejection reasons” permission.</p>
    {/if}
  </form>
{/snippet}
</LoadGate>

<style>
  .reasons { display: grid; gap: 12px; margin: 0; }
  .rows li { display: grid; grid-template-columns: auto 28px minmax(0, 1fr) auto; align-items: center; min-height: 44px; }
  .rows li:focus-within { box-shadow: inset 0 0 0 1px var(--accent-border); }
  /* The row being dragged: one step up and a rail, so the eye keeps it while its neighbours make room. */
  .rows li.drag { background: var(--row-hover); box-shadow: inset 2px 0 0 var(--border-strong); }
  .grip { display: inline-grid; place-items: center; width: var(--ctl-s); height: var(--ctl-h); padding: 0; border: 0; border-radius: var(--radius); background: none;
    color: var(--dim); cursor: grab; touch-action: none; transition: color var(--fast); }
  .drag .grip { cursor: grabbing; color: var(--text); }
  .grip:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (hover: hover) { .grip:hover { color: var(--text); } }
  @media (hover: none) and (pointer: coarse) { .grip { width: 44px; } }
  .no { color: var(--dim); font-size: var(--t-fine); text-align: center; }
  .field input { width: 100%; height: var(--ctl-h); border: 0; border-radius: 0; background: transparent; padding-inline: 4px; }
  .field input:focus-visible { outline-offset: -2px; }
  /* The row menu: the site's menu rows (one height, an icon, the words). */
  .menu { display: grid; gap: 1px; }
  .menu hr { margin: 4px 0; border: 0; border-top: 1px solid var(--border); }
  .item { display: flex; align-items: center; gap: 9px; min-height: var(--menu-row); padding: 0 var(--menu-row-pad); border: 0; border-radius: var(--radius); background: none; color: var(--text);
    font: inherit; font-size: var(--t-small); text-align: left; cursor: pointer; transition: background-color var(--fast); }
  .item :global(svg) { flex: none; color: var(--muted); }
  .item.danger, .item.danger :global(svg) { color: var(--red); }
  .item:disabled { opacity: .5; cursor: not-allowed; }
  .item:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .item:active { opacity: .6; transition: none; }
  @media (hover: hover) { .item:not(:disabled):hover { background: var(--row-hover); } }
  @media (hover: none) and (pointer: coarse) { .item { min-height: var(--menu-row-touch); } }
  footer { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .ro { margin: 0; }
  @media (max-width: 639.98px) { .rows li { grid-template-columns: auto 0 minmax(0, 1fr) auto; } .no { display: none; } }
</style>
