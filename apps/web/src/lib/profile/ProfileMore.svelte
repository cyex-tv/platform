<script lang="ts">
  // The profile header's More menu on someone else's profile: Report profile picture, offered only
  // while the account shows a custom picture (ADR 0054). The report opens in the same panel, as on
  // an emote (More → Report), with the same form. A sheet on phones. Nothing renders when there is
  // nothing to offer (your own profile, no custom picture).
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import ReportForm from '$lib/components/emote/ReportForm.svelte';
  import { roving } from '$lib/components/roving';
  import { PictureReporter } from './picture-report.svelte';

  type Props = { accountId: string; name: string; picture: boolean; mine: boolean };
  let { accountId, name, picture, mine }: Props = $props();

  let open = $state(false);
  let mode = $state<'menu' | 'report'>('menu');
  // One reporter per account: moving to another profile starts a fresh form.
  const reporter = $derived(new PictureReporter(accountId));
</script>

{#if picture && !mine}
  <Popover label="More actions" bind:open align="end" width={mode === 'report' ? '340px' : '220px'} sheet onclose={() => (mode = 'menu')}>
    {#snippet trigger(props)}
      <button class="btn btn-s more" type="button" {...props}><span class="word">More</span><Icon name="chevron-down" size={16} /></button>
    {/snippet}
    {#if mode === 'menu'}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <ul class="menu" onkeydown={roving}>
        <li><button type="button" class="item" onclick={() => (mode = 'report')}><Icon name="flag" />Report profile picture</button></li>
      </ul>
    {:else}
      <ReportForm viewer={reporter} {name} what="picture" oncancel={() => (open = false)} />
    {/if}
  </Popover>
{/if}

<style>
  .btn :global(.icon) { flex: none; }
  .more { gap: 6px; padding-right: 10px; }
  .more :global(.icon) { color: var(--muted); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 2px; grid-template-columns: minmax(0, 1fr); }
  /* The menu's rows: compact, like every cyex menu (28px rows; 44px on touch), as the emote's More menu. */
  .item { width: 100%; display: flex; align-items: center; gap: 8px; min-height: 28px; padding: 0 8px; border: 0; border-radius: var(--radius);
    background: none; color: var(--text); font: inherit; font-size: var(--t-fine); text-align: left; cursor: pointer;
    transition: background-color var(--dur-color), transform var(--dur-press) ease-out; touch-action: manipulation; user-select: none; -webkit-user-select: none; }
  .item :global(svg) { width: 14px; height: 14px; }
  .item :global(.icon) { color: var(--muted); }
  .item:active { transform: scale(var(--press)); }
  .item:focus-visible { outline-offset: -2px; }
  @media (hover: none) and (pointer: coarse) { .item { min-height: 44px; font-size: var(--t-ui); } }
  @media (hover: hover) { .item:hover { background: var(--surface-2); } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .item { transition: background-color var(--dur-color); } }
</style>
