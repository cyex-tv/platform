<script lang="ts">
  // The audit log's action filter: a field that opens a small popover (a search box over a list
  // of checkboxes, 240px tall at most with its own scrollbar). Picking one keeps it open, so
  // several can be picked; a click outside or Escape closes it. The field shows the first
  // pick's words and "+2" for the rest. Options read in words and are found by words or raw name.
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { actionMatches, actionText, pickedSummary } from './audit';

  type Props = { options: string[]; value: string[]; onchange: (actions: string[]) => void };
  let { options, value, onchange }: Props = $props();

  let open = $state(false);
  let find = $state('');
  // Picked actions the list doesn't know (an old address) stay visible, so they can be unpicked.
  const all = $derived([...options, ...value.filter((a) => !options.includes(a))]);
  const shown = $derived(all.filter((a) => actionMatches(a, find)));
  const toggle = (a: string) => onchange(value.includes(a) ? value.filter((x) => x !== a) : [...value, a]);
</script>

<Popover label="Actions" bind:open width="280px" sheet onclose={() => (find = '')}>
  {#snippet trigger(props)}
    <button class="ui-input pick" type="button" {...props} aria-label="Actions: {value.length ? pickedSummary(value) : 'any'}">
      <span class="pv" class:none={!value.length}>{value.length ? pickedSummary(value) : 'Any action'}</span>
      <Icon name="chevron-down" size={14} />
    </button>
  {/snippet}
  <div class="ap">
    <input class="ui-input find" bind:value={find} placeholder="Find an action" aria-label="Find an action" spellcheck="false" autocomplete="off" />
    <div class="opts" role="group" aria-label="Actions">
      {#each shown as a (a)}
        <label class="opt">
          <input type="checkbox" checked={value.includes(a)} onchange={() => toggle(a)} />
          <span>{actionText(a)}</span><span class="raw">{a}</span>
        </label>
      {:else}
        <p class="ui-hint none-found">No action matches.</p>
      {/each}
    </div>
    {#if value.length}<button class="clear" type="button" onclick={() => onchange([])}>Clear {value.length} picked</button>{/if}
  </div>
</Popover>

<style>
  :global(.pop-root:has(> .pick)) { display: flex; width: 100%; }
  .pick { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding-block: 0; text-align: left; cursor: pointer; }
  .pick :global(svg) { flex: none; color: var(--dim); fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .pv { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pv.none { color: var(--dim); }
  .ap { display: grid; gap: 8px; }
  .find { height: 36px; min-height: 36px; font-size: var(--t-small); }
  .opts { display: grid; max-height: 240px; overflow-y: auto; overscroll-behavior: contain; }
  .opt { display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: center; column-gap: 10px; min-height: 36px; padding: 4px 8px;
    border-radius: var(--radius-btn); cursor: pointer; font-size: var(--t-small); }
  .opt:hover { background: var(--row-hover); }
  .opt:has(input:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .opt input { grid-row: span 2; width: 16px; height: 16px; margin: 0; accent-color: var(--accent); }
  .raw { grid-column: 2; font-family: var(--font-mono); font-size: var(--t-fine); color: var(--dim); overflow-wrap: anywhere; }
  .none-found { margin: 0; padding: 8px; }
  .clear { justify-self: start; min-height: 32px; padding: 0 8px; border: 0; background: none; font: inherit; font-size: var(--t-small); color: var(--accent-text); cursor: pointer; }
  .clear:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
</style>
