<script lang="ts">
  // The "..." menu of a panel, a group or an item: every move that does something, so nothing needs
  // dragging. On a phone it also has the widths, as there is no divider between blocks there.
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import type { Move } from './moves';
  import type { Extra } from './widths';

  type Props = { label: string; open: boolean; busy?: boolean; moves: () => Move[]; extras?: () => Extra[]; onmove: (m: Move) => void };
  let { label, open = $bindable(), busy = false, moves, extras, onmove }: Props = $props();

  // Plain directions first, then the ways into and out of rows and groups, then taking it out.
  const PLAIN = ['left', 'right', 'up', 'down', 'start', 'end'];
  const list = $derived(open ? moves() : []);
  const parts = $derived([list.filter((m) => PLAIN.includes(m.how)), list.filter((m) => !PLAIN.includes(m.how) && m.how !== 'out'), list.filter((m) => m.how === 'out')]
    .map((p) => p.map((m): Extra => ({ label: m.label, icon: m.icon, run: () => onmove(m) }))));
  const groups = $derived([parts[0], parts[1], open ? (extras?.() ?? []) : [], parts[2]].filter((p) => p.length));
</script>

<span class="more" data-nograb>
  <Popover {label} kind="menu" align="end" width="230px" sheet dense bind:open>
    {#snippet trigger(props)}
      <button class="btn" type="button" disabled={busy} {...props} aria-label="Moves for {label}" title="Moves"><Icon name="more" size={16} /></button>
    {/snippet}
    <div class="menu">
      {#each groups as g, n (n)}
        {#if n}<hr />{/if}
        {#each g as m (m.label)}
          <button class="item" type="button" role="menuitem" tabindex="-1" onclick={() => { open = false; m.run(); }}><Icon name={m.icon} size={14} />{m.label}</button>
        {/each}
      {:else}
        <p>There’s nowhere else to put it yet.</p>
      {/each}
    </div>
  </Popover>
</span>

<style>
  .more { flex: none; display: inline-flex; }
  .btn { display: inline-grid; place-items: center; width: 32px; height: 32px; padding: 0; border: 0; border-radius: var(--radius); background: none; color: var(--muted); cursor: pointer; transition: background-color var(--fast), color var(--fast); }
  .btn[aria-expanded='true'] { background: var(--surface-hover); color: var(--text); }
  .btn:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .btn:active { opacity: .6; transition: none; }
  :global(html[data-input='touch']) .btn { width: 44px; height: 44px; }
  .menu { display: grid; gap: 1px; }
  .menu hr { width: 100%; margin: var(--menu-gap) 0; border: 0; border-top: 1px solid var(--border); }
  .menu p { margin: 0; padding: 6px var(--menu-row-pad); font-size: var(--menu-text); color: var(--muted); }
  .item { display: flex; align-items: center; gap: 9px; min-height: var(--menu-row); padding: 0 var(--menu-row-pad); border: 0; border-radius: var(--radius); background: none; color: var(--text); font: inherit; font-size: var(--menu-text); text-align: left; cursor: pointer; }
  .item :global(svg) { flex: none; color: var(--muted); }
  .item:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  :global(html[data-input='touch']) .item { min-height: var(--menu-row-touch); }
  @media (hover: hover) { .btn:hover { background: var(--surface-hover); color: var(--text); } .item:hover { background: var(--row-hover); } }
</style>
