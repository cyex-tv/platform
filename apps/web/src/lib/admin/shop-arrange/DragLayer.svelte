<script lang="ts">
  // What shows while something is dragged: the place it would land, and the copy in the hand. Over the
  // page and never in the way of the pointer.
  import Art from './Art.svelte';
  import type { Drag } from './drag.svelte';
  import type { Editor } from './editor.svelte';

  let { ed, drag }: { ed: Editor; drag: Drag } = $props();
  const ids = $derived(drag.card ? ed.idsOf(drag.card.what) : []);
</script>

{#if drag.mark}
  {@const { box, no, label } = drag.mark}
  <div class="mark" class:no class:big={box.width > 180 && box.height > 90} style:left="{box.left}px" style:top="{box.top}px" style:width="{box.width}px" style:height="{box.height}px">{#if !no}<span>{label}</span>{/if}</div>
{/if}
{#if drag.card}
  <div class="card" class:many={ids.length > 1} style:width="{drag.card.width}px" style:height="{drag.card.height}px" style:transform="translate3d({drag.x}px, {drag.y}px, 0)" aria-hidden="true">
    <div class="in">
      <div class="arts">
        {#each ids.slice(0, 4) as id (id)}{@const item = ed.items.get(id)}{#if item}<div class="a"><Art {item} /></div>{/if}{/each}
      </div>
      <b><bdi>{ed.nameOf(drag.card.what)}</bdi></b>
    </div>
  </div>
  <!-- Why it can't go there stays with the hand, inside the window. -->
  {#if drag.mark?.no}<p class="why" style:left="{Math.max(8, Math.min(drag.x, innerWidth - 330))}px" style:top="{Math.max(8, drag.y - 38)}px">{drag.mark.label}</p>{/if}
{/if}

<style>
  .mark, .card, .why { position: fixed; z-index: var(--z-pop); pointer-events: none; }
  .mark { container-type: size; display: grid; place-items: center; border: 1px solid var(--accent-2); border-radius: var(--radius); background: color-mix(in srgb, var(--accent-2) 45%, var(--bg)); color: var(--text); font-size: var(--t-fine); font-weight: 600; text-align: center; }
  .mark.no { border-color: var(--red); background: color-mix(in srgb, var(--red) 26%, var(--bg)); }
  .mark span { padding: 0 6px; }
  /* A large place stays readable through its fill, with the words on top, clear of the hand. */
  .mark.big { place-items: start center; padding-top: 10px; background: color-mix(in srgb, var(--accent-2) 26%, transparent); }
  .mark.big span { padding: 5px 9px; border-radius: var(--radius); background: var(--accent); color: var(--accent-ink); }
  .mark.big.no { background: color-mix(in srgb, var(--red) 16%, transparent); }
  /* Too narrow for the words: the fill says it. */
  @container (max-width: 72px) { .mark span { display: none; } }
  .why { margin: 0; padding: 6px 10px; border: 1px solid var(--red); border-radius: var(--radius); background: var(--elevated); color: var(--text); font-size: var(--t-fine); font-weight: 600; white-space: nowrap; }
  .card { top: 0; left: 0; will-change: transform; }
  .in { display: grid; grid-template-rows: minmax(0, 1fr) auto; height: 100%; overflow: hidden; border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--elevated); box-shadow: var(--shadow-pop); opacity: .96; transition: scale var(--dur-pop) var(--ease), opacity var(--dur-pop) var(--ease); }
  @starting-style { .in { scale: 1.06; opacity: .5; } }
  .arts { display: grid; gap: 2px; min-height: 0; }
  .many .arts { grid-template-columns: 1fr 1fr; grid-auto-rows: minmax(0, 1fr); }
  .a { position: relative; min-width: 0; overflow: hidden; }
  b { overflow: hidden; padding: 6px 10px; font-size: var(--t-fine); font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
  @media (prefers-reduced-motion: reduce) { .in { transition: none; } }
</style>
