<script lang="ts">
  // The rest of the shop, under the rows: every item that isn't in one, by category or in one grid.
  // Drag to order them; a category moves with its arrows.
  import IconButton from '$lib/components/IconButton.svelte';
  import type { Rest } from '$lib/shop/layout';
  import { moveShelf, restShelves } from '../shop-layout';
  import { movedNote } from '../reorder';
  import { setRest, setRestOrder } from './board';
  import Choice from './Choice.svelte';
  import type { Editor } from './editor.svelte';
  import Panel from './Panel.svelte';

  let { ed }: { ed: Editor } = $props();
  const TITLE: Record<string, string> = { bundles: 'Bundles', paints: 'Paints', badges: 'Badges' };
  const WAYS: { value: Rest; label: string }[] = [{ value: 'SHELVES', label: 'By category' }, { value: 'GRID', label: 'One grid' }];
  const byKind = $derived(ed.board.rest === 'SHELVES');
  const shelves = $derived(byKind ? restShelves(ed.board.restIds, ed.kindOf) : ed.board.restIds.length ? [{ kind: '', ids: ed.board.restIds }] : []);
  let el: HTMLElement;

  function shift(kind: string, from: number, to: number) {
    void ed.apply(setRestOrder(ed.now, moveShelf(ed.now.restIds, ed.kindOf, from, to)), {
      say: movedNote(TITLE[kind], to, shelves.length),
      glide: true,
      focus: () => {
        const own = el.querySelector(`[data-shelf="${kind}"]`);
        return own?.querySelector<HTMLElement>(`[data-way="${to < from ? 'up' : 'down'}"]:not(:disabled)`) ?? own?.querySelector<HTMLElement>('[data-way]:not(:disabled)');
      },
    });
  }
</script>

<section class="rest" data-rest aria-labelledby="rest-h" bind:this={el}>
  <div class="hd">
    <div class="t">
      <h2 id="rest-h">The rest</h2>
      <p>{byKind ? 'Items that aren’t in a row, on a shelf for each category.' : 'Items that aren’t in a row, all together in one grid.'}</p>
    </div>
    <Choice label="How the rest is shown" options={WAYS} value={ed.board.rest} disabled={ed.busy} onpick={(v) => void ed.apply(setRest(ed.now, v, ed.kindOf), { say: v === 'GRID' ? 'The rest is one grid.' : 'The rest is shown by category.', glide: true })} />
  </div>
  {#each shelves as s, n (s.kind)}
    <div class="shelf" data-shelf={s.kind} role="group" aria-label={TITLE[s.kind] ?? 'All items in the rest'}>
      {#if byKind}
        <div class="sh">
          <h3>{TITLE[s.kind]}</h3>
          {#if shelves.length > 1}
            <IconButton icon="arrow-up" label="Move {TITLE[s.kind]} up" size="s" data-way="up" disabled={ed.busy || n === 0} onclick={() => shift(s.kind, n, n - 1)} />
            <IconButton icon="arrow-down" label="Move {TITLE[s.kind]} down" size="s" data-way="down" disabled={ed.busy || n === shelves.length - 1} onclick={() => shift(s.kind, n, n + 1)} />
          {/if}
        </div>
      {/if}
      <div class="cards">{#each s.ids as id (id)}<Panel {ed} {id} />{/each}</div>
    </div>
  {:else}
    <p class="none">Every item is in a row. Drag one here to take it out.</p>
  {/each}
</section>

<style>
  h2, h3, p { margin: 0; }
  .rest { display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; min-height: 180px; align-content: start; padding-top: 20px; border-top: 1px solid var(--border); }
  .hd { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; }
  .t { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 12px; }
  h2 { font-size: var(--t-ui); font-weight: 600; }
  .hd p { font-size: var(--t-fine); color: var(--muted); }
  .sh { display: flex; align-items: center; gap: 2px; min-height: 36px; }
  h3 { margin-right: 6px; font-size: var(--t-small); font-weight: 600; color: var(--muted); }
  .sh :global(.ib:disabled) { opacity: .4; cursor: not-allowed; }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(190px, calc(50% - 5px)), 1fr)); grid-auto-rows: 168px; gap: 10px; }
  .none { display: grid; place-items: center; min-height: 110px; padding: 16px; border: 1px dashed var(--border-strong); border-radius: var(--radius); font-size: var(--t-small); color: var(--muted); text-align: center; }
</style>
