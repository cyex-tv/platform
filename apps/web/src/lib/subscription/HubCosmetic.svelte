<script lang="ts">
  // One badge or paint in the subscription page's lists ("This month's cosmetics" and the ladder's
  // Reached and Next): its picture or painted name, its name and kind. With the cosmetic's data
  // it is a button that opens the large preview (CosmeticPreview, the one profiles use), the paint
  // drawn on the signed-in account's name; without it, plain text.
  import Icon from '$lib/components/Icon.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import CosmeticPreview from '$lib/cosmetics/CosmeticPreview.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { clean } from '$lib/format';
  import type { CurrentCosmetic } from '$lib/queries/subscription';
  import { session } from '$lib/tool/session.svelte';

  type Props = { c: CurrentCosmetic; size?: number };
  let { c, size = 24 }: Props = $props();

  const kind = $derived(c.kind === 'BADGE' ? 'badge' : 'paint');
  const word = $derived(c.kind === 'BADGE' ? 'Badge' : 'Paint');
  // The name the account shows (its display platform's), so the paint is seen on it.
  const me = $derived.by(() => {
    const m = session.me;
    if (!m) return '';
    const id = m.identities.find((i) => i.platform === m.displayPlatform) ?? m.identities[0];
    return clean(id?.displayName ?? '');
  });
  const has = $derived(c.kind === 'BADGE' ? !!c.badge : !!c.paint);
</script>

{#snippet body()}
  {#if c.kind === 'BADGE' && c.badge}
    <BadgeIcon badge={c.badge} {size} /><span class="nm"><bdi>{clean(c.name)}</bdi></span>
  {:else if c.paint}
    <span class="sw" style:--s="{size}px" aria-hidden="true"><Icon name="brush" size={Math.round(size * 0.66)} /></span><span class="nm"><PaintedName name={c.name} paint={c.paint} /></span>
  {:else}
    <span class="nm"><bdi>{clean(c.name)}</bdi></span>
  {/if}
  <span class="kind">{word}</span>
{/snippet}

{#if has}
  <CosmeticPreview {kind} badge={c.badge ?? null} paint={c.paint ?? null} name={me || clean(c.name)}>
    {#snippet trigger(p)}
      <button class="row btn-row" type="button" {...p} aria-label="Preview {word.toLowerCase()}: {clean(c.name)}">{@render body()}</button>
    {/snippet}
  </CosmeticPreview>
{:else}
  <span class="row">{@render body()}</span>
{/if}

<style>
  .row { flex: 1; min-width: 0; display: flex; align-items: center; gap: inherit; min-height: inherit; }
  .btn-row { margin: 0 -6px; padding: 0 6px; border: 0; border-radius: var(--radius-btn); background: none; color: inherit; font: inherit;
    text-align: left; cursor: pointer; touch-action: manipulation; user-select: none; -webkit-user-select: none;
    transition: background-color var(--dur-color), transform var(--dur-press) ease-out; }
  .btn-row:active { transform: scale(var(--press)); }
  .btn-row:focus-visible { outline-offset: -2px; }
  @media (hover: hover) { .btn-row:hover { background: var(--surface-2); } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .btn-row { transition: background-color var(--dur-color); } }
  .sw { flex: none; display: inline-grid; place-items: center; width: var(--s); height: var(--s); color: var(--muted); }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  .kind { flex: none; font-size: var(--t-fine); color: var(--muted); }
</style>
