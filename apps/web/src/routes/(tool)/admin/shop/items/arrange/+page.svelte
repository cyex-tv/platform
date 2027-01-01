<script lang="ts">
  // Admin: arrange the shop (shop.items_arrange, part of shop.manage; ADR 0119). The page is the shop in
  // small: rows of items and groups at their real proportions, and the rest under them. Everything is
  // dragged by its panel, resized between two panels, or moved from menus and with the keys; the parts
  // are in lib/admin/shop-arrange. Save sends the whole layout and the order of every item at once.
  import { onDestroy } from 'svelte';
  import { ApiError, gql } from '$lib/api';
  import AddMenu from '$lib/admin/shop-arrange/AddMenu.svelte';
  import { Drag } from '$lib/admin/shop-arrange/drag.svelte';
  import DragLayer from '$lib/admin/shop-arrange/DragLayer.svelte';
  import { Editor } from '$lib/admin/shop-arrange/editor.svelte';
  import RestArea from '$lib/admin/shop-arrange/RestArea.svelte';
  import RowCard from '$lib/admin/shop-arrange/RowCard.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import State from '$lib/components/State.svelte';
  import { media, SMALL } from '$lib/media.svelte';
  import { SAVE_SHOP_LAYOUT, SHOP_ITEMS, SHOP_LAYOUT } from '$lib/queries';
  import Gate from '$lib/shop/Gate.svelte';
  import LeaveGuard from '$lib/tool/LeaveGuard.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';

  const ed = new Editor();
  const drag = new Drag(ed);
  onDestroy(() => drag.stop());
  let root = $state<HTMLElement>();
  let saving = $state(false);
  let older: Dialog;

  async function load(f: typeof fetch = fetch, keep = false) {
    const [items, layout] = await Promise.all([gql(SHOP_ITEMS, { all: true }, f), gql(SHOP_LAYOUT, { all: true }, f)]);
    ed.load(items.shopItems, layout.shopLayout, keep);
    return true;
  }
  const L = loader(({ fetch }) => load(fetch));
  const narrow = $derived(media(SMALL).matches);
  $effect(() => {
    ed.stacked = narrow;
    ed.root = root;
  });

  async function save() {
    if (ed.busy || !ed.dirty) return;
    drag.stop();
    const sent = ed.now;
    ed.busy = saving = true;
    try {
      const { saveShopLayout } = await gql(SAVE_SHOP_LAYOUT, { input: ed.payload() });
      ed.markSaved(sent, saveShopLayout.version);
      notify('The shop has its new layout.');
    } catch (e) {
      if (e instanceof ApiError && e.code === 'layout_changed') older.open();
      else fail(e);
    } finally {
      ed.busy = saving = false;
    }
  }
  async function loadNew() {
    older.close();
    ed.busy = true;
    try {
      await load(fetch, true);
      notify('This is the new layout. Undo brings yours back.');
    } catch (e) {
      fail(e);
    } finally {
      ed.busy = false;
    }
  }

  function shortcut(e: KeyboardEvent) {
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const k = e.key.toLowerCase();
    const back = k === 'z' && !e.shiftKey;
    if (!back && !(k === 'z' && e.shiftKey) && k !== 'y') return;
    if ((e.target as Element | null)?.closest?.('input, textarea, select, [contenteditable], dialog')) return;
    e.preventDefault();
    if (back) ed.undo();
    else ed.redo();
  }
  const status = $derived(ed.empty ? 'Empty places aren’t saved.' : ed.dirty ? 'Not saved yet.' : '');
</script>

<svelte:head><title>Arrange the shop - Admin - cyex.tv</title></svelte:head>
<svelte:window onkeydown={shortcut} />

<Gate permission="shop.manage" any={['shop.items_arrange']}>
  <LeaveGuard dirty={ed.dirty} what="what you arranged" />
  <Bar title="Arrange the shop" back={{ href: '/admin/shop/items', label: 'Shop items' }} />

  <LoadGate source={L} label="Loading items…">
    {#snippet children()}
      {#if !ed.items.size}
        <State title="No shop items yet.">Make an item first, then arrange the shop here.</State>
      {:else}
        <div class="tools">
          <AddMenu {ed} />
          <IconButton icon="undo" label="Undo" size="s" disabled={ed.busy || !ed.canUndo} onclick={ed.undo} />
          <span class="redo"><IconButton icon="undo" label="Redo" size="s" disabled={ed.busy || !ed.canRedo} onclick={ed.redo} /></span>
          <p class="status">{status}</p>
          <button class="ui-btn secondary small" type="button" aria-label="Discard changes" disabled={ed.busy || !ed.touched} onclick={ed.discard}><span>Discard<span class="wide">&nbsp;changes</span></span></button>
          <button class="ui-btn primary small save" type="button" disabled={ed.busy || !ed.dirty} onclick={save}>{saving ? 'Saving…' : 'Save'}</button>
        </div>
        <p class="sr-only" id="arrange-keys">Drag to move, or use the arrow keys. Enter opens more moves.</p>
        <!-- A press anywhere on a panel starts a drag; every move is also in the panels' menus and on the keys. -->
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="shop" class:dragging={!!ed.lifted} bind:this={root} onpointerdown={drag.press} ondragstart={(e) => e.preventDefault()}>
          <div class="rows" data-rows>
            {#each ed.board.rows as r, n (r.key)}
              <RowCard {ed} row={r} at={n} />
            {:else}
              <p class="none">No rows yet. Drag an item here, or add a row.</p>
            {/each}
          </div>
          <RestArea {ed} />
        </div>
        <DragLayer {ed} {drag} />
        <p class="sr-only" aria-live="polite">{ed.said}</p>
      {/if}
    {/snippet}
  </LoadGate>

  <Dialog bind:this={older} title="Someone else arranged the shop">
    <p>It was saved while you worked here, so yours isn’t saved. Load the new layout and go on from there. One undo brings yours back.</p>
    {#snippet footer()}
      <button class="ui-btn secondary" type="button" onclick={() => older.close()}>Keep looking at mine</button>
      <button class="ui-btn primary" type="button" onclick={loadNew}>Load the new layout</button>
    {/snippet}
  </Dialog>
</Gate>

<style>
  p { margin: 0; }
  /* Stays in reach while a long shop scrolls under it. */
  .tools { position: sticky; top: var(--top-h); z-index: var(--z-panel); display: flex; align-items: center; gap: 8px; min-height: 52px; margin-bottom: 8px; border-bottom: 1px solid var(--border); background: var(--bg); }
  .tools :global(.ib:disabled) { opacity: .4; cursor: not-allowed; }
  .redo { display: inline-flex; margin-left: -6px; }
  .redo :global(.ib svg) { transform: scaleX(-1); }
  .status { flex: 1; min-width: 0; overflow: hidden; font-size: var(--t-fine); color: var(--muted); text-align: right; text-overflow: ellipsis; white-space: nowrap; }
  .save { min-width: 72px; }
  .shop { display: grid; grid-template-columns: minmax(0, 1fr); gap: 28px; user-select: none; -webkit-user-select: none; }
  .shop :global([data-face]) { scroll-margin: 130px 0 32px; }
  .dragging, .dragging :global(*) { cursor: grabbing !important; }
  .rows { display: grid; grid-template-columns: minmax(0, 1fr); gap: 20px; }
  .none { display: grid; place-items: center; min-height: 160px; padding: 16px; border: 1px dashed var(--border-strong); border-radius: var(--radius); font-size: var(--t-small); color: var(--muted); text-align: center; }
  @media (max-width: 639.98px) {
    .wide { display: none; }
    .tools { flex-wrap: wrap; gap: 0 6px; padding: 6px 0 0; }
    /* A line of its own, kept also when it has nothing to say. */
    .status { order: 1; flex: 1 0 100%; height: 22px; line-height: 22px; text-align: left; }
    .redo { margin-right: auto; }
    .save { min-width: 64px; }
  }
</style>
