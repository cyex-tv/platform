<script lang="ts">
  // An article's text: paragraphs and lists (./text.ts).
  import Inline from '$lib/docs/Inline.svelte';
  import type { Segment } from '$lib/docs/example';
  import type { Block } from './text';
  import { onMount } from 'svelte';
  import { fillSlots } from '$lib/sets/slots';
  import { loadSlotRules, slotRules } from '$lib/sets/slots-live.svelte';
  let { body }: { body: Block[] } = $props();
  onMount(() => void loadSlotRules());
  const live = (line: Segment[]) => line.map((s) => ({ ...s, text: fillSlots(s.text, slotRules()) }));
</script>

{#each body as b}
  {#if b.kind === 'p'}<p><Inline paras={[live(b.line)]} /></p>
  {:else}<svelte:element this={b.kind}>{#each b.items as item}<li><Inline paras={[live(item)]} /></li>{/each}</svelte:element>{/if}
{/each}
