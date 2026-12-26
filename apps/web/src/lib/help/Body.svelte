<script lang="ts">
  // An article's text: paragraphs and lists (./text.ts).
  import Inline from '$lib/docs/Inline.svelte';
  import type { Block } from './text';
  let { body }: { body: Block[] } = $props();
</script>

{#each body as b}
  {#if b.kind === 'p'}<p><Inline paras={[b.line]} /></p>
  {:else}<svelte:element this={b.kind}>{#each b.items as item}<li><Inline paras={[item]} /></li>{/each}</svelte:element>{/if}
{/each}
