<script lang="ts">
  // The sign-in page's word to a browser whose account is restricted as a whole. The times are the
  // reader's own: drawn again once mounted, as LocalTime does.
  import { onMount } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { SUPPORT } from '$lib/help/articles';
  import { endTime, type SignInRestriction } from './restriction';
  import RestrictionCountdown from './RestrictionCountdown.svelte';

  let { restriction }: { restriction: SignInRestriction } = $props();
  let mounted = $state(false);
  onMount(() => {
    mounted = true;
  });
  // The end reached while reading: the words change, the box keeps its lines.
  let ranOut = $state<number | null>(null);
  let height = $state(0);
  let held = $state(0);
  const over = $derived(restriction.kind === 'until' && ranOut === restriction.at);
</script>

<div class="held" role="status" bind:clientHeight={height} style:min-height={over && held ? `${held}px` : undefined}>
  <Icon name="lock" size={16} />
  <div class="text">
    {#if restriction.kind === 'until'}
      {@const at = restriction.at}
      {#if over}
        <p class="main">The restriction on your account has ended. You can sign in again.</p>
      {:else}
        {#key mounted}
          <p class="main">Your account is restricted until <time datetime={new Date(at).toISOString()}>{endTime(at)}</time>.</p>
        {/key}
        <p class="sub"><RestrictionCountdown {at} onend={() => ((held = height), (ranOut = at))} /></p>
      {/if}
    {:else if restriction.kind === 'indefinite'}
      <p class="main">Your account is restricted indefinitely.</p>
    {:else}
      <p class="main">The restriction on your account has ended. You can sign in again.</p>
    {/if}
    {#if !over && restriction.kind !== 'ended'}
      <p class="sub">If you think this is a mistake, write to <a href="mailto:{SUPPORT}">{SUPPORT}</a>.</p>
    {/if}
  </div>
</div>

<style>
  .held { box-sizing: border-box; display: flex; gap: 10px; margin-bottom: 24px; padding: 14px 16px; background: var(--surface); border: 1px solid var(--border);
    border-radius: var(--radius-card); font-size: var(--t-small); line-height: 1.5; color: var(--text); }
  .held > :global(svg) { flex: none; margin-top: 2px; color: var(--dim); }
  .text { display: grid; gap: 4px; min-width: 0; align-content: start; }
  p { margin: 0; overflow-wrap: anywhere; }
  .main { font-weight: 600; }
  .sub { color: var(--muted); font-size: var(--t-fine); }
  a { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 2px; }
</style>
