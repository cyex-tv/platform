<script lang="ts">
  // A set's first emotes on its card (animated ones playing), empty slots drawn as quiet squares. A set shows as many
  // slots as it holds, up to two rows of 5: a personal set with 3 slots shows 3, spread across the card and centred, and
  // with a subscription's 10 it fills both rows exactly, like every larger set.
  // The block keeps the height of two full rows either way, so every card in the sheet lines up. Decorative: the
  // card's name and count are the text.
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import { ready, type Picture } from '$lib/emote';

  let { emotes, per = 5, capacity = Infinity }: { emotes: Picture[]; per?: number; capacity?: number } = $props();
  const total = $derived(Math.max(0, Math.min(per * 2, Number.isFinite(capacity) ? capacity : per * 2)));
  const slots = $derived(Array.from({ length: total }, (_, i) => emotes[i] ?? null));
</script>

{#snippet slot(e: Picture | null)}
  <span class="slot" class:empty={!e}>
    {#if e && ready(e)}<EmotePicture emote={e} class="pic" />{/if}
  </span>
{/snippet}

{#if total < per * 2}
  <!-- Fewer slots than two full rows: a block as tall as two rows (the spacer), the slots spread evenly across it at
       the size they have in a full row. -->
  <span class="thumbs few" style:--per={per} aria-hidden="true">
    <span class="spacer"></span>
    <span class="spread">{#each slots as e, i (i)}{@render slot(e)}{/each}</span>
  </span>
{:else}
  <span class="thumbs" style:--per={per} aria-hidden="true">{#each slots as e, i (i)}{@render slot(e)}{/each}</span>
{/if}

<style>
  .thumbs { display: grid; grid-template-columns: repeat(var(--per), minmax(0, 1fr)); gap: 6px; }
  /* One column's width, two rows and the gap between them tall (padding in % follows the column's width). */
  .spacer { grid-area: 1 / 1 / 3 / 2; padding-top: calc(200% + 6px); }
  .spread { grid-area: 1 / 1 / 3 / -1; display: flex; flex-wrap: wrap; align-content: center; justify-content: space-evenly; gap: 6px 0; }
  .spread .slot { width: calc((100% - (var(--per) - 1) * 6px) / var(--per)); }
  .slot { display: grid; place-items: center; aspect-ratio: 1; min-width: 0; }
  .slot.empty { border-radius: var(--radius); background: var(--elevated-2); }
  .slot :global(.pic) { max-width: 100%; max-height: 100%; width: auto; height: auto; object-fit: contain; }
</style>
