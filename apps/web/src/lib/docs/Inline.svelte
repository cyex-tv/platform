<script lang="ts">
  // One run of text: plain, `code` or a link. Paragraph breaks become spaces. The extension's
  // store listings open beside the page, as they do from the front page.
  import { STORES } from '$lib/home/stores';
  import type { Segment } from './example';
  let { paras }: { paras: Segment[][] } = $props();
  const runs = $derived(paras.flatMap((p, i) => (i ? [{ code: false, text: ' ' } as Segment, ...p] : p)));
</script>

{#each runs as s}{#if s.code}<code>{s.text}</code>{:else if s.href}<a href={s.href} {...(STORES.some((x) => x.url === s.href) ? { target: '_blank', rel: 'noopener' } : {})}>{s.text}</a>{:else}{s.text}{/if}{/each}
