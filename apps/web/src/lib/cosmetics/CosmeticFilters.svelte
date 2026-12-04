<script lang="ts">
  // The filter row of one cosmetics list (filters.ts): colour swatches, then toggles for how it is
  // drawn, whether it moves and how it is held. Each is a toggle button; picks in one group widen
  // the list, groups narrow each other. Only options that would change the list are passed in.
  import Icon from '$lib/components/Icon.svelte';
  import { toggled, type Group, type Option } from './filters';

  type Props = {
    /** What is filtered, for the row's name ("badges", "paints"). */
    what: string;
    options: Option[];
    picked: ReadonlySet<string>;
    onchange: (next: Set<string>) => void;
    /** How many of the list pass, and how many there are. */
    shown: number;
    total: number;
  };
  let { what, options, picked, onchange, shown, total }: Props = $props();

  const NAMES: Record<Group, string> = { color: 'Colour', style: 'Style', effect: 'Effect', access: 'Access' };
  const groups = $derived(
    (Object.keys(NAMES) as Group[]).map((id) => ({ id, name: NAMES[id], items: options.filter((o) => o.group === id) })).filter((g) => g.items.length),
  );
</script>

{#if groups.length}
  <div class="filters" role="group" aria-label="Filter {what}">
    {#each groups as g (g.id)}
      <div class="grp" role="group" aria-label={g.name}>
        {#each g.items as o (o.id)}
          {#if o.swatch}
            <button type="button" class="sw" title={o.label} aria-label={o.label} aria-pressed={picked.has(o.id)} onclick={() => onchange(toggled(picked, o.id))}>
              <span class="ink" style="background: {o.swatch}"></span>
            </button>
          {:else}
            <button type="button" class="tag" aria-pressed={picked.has(o.id)} onclick={() => onchange(toggled(picked, o.id))}>
              {#if picked.has(o.id)}<Icon name="check" size={14} />{/if}{o.label}
            </button>
          {/if}
        {/each}
      </div>
    {/each}
    {#if picked.size}
      <span class="end">
        <span class="n ui-num" aria-live="polite">{shown} of {total}</span>
        <button type="button" class="clear" onclick={() => onchange(new Set())}>Clear</button>
      </span>
    {/if}
  </div>
{/if}

<style>
  .filters { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; margin-bottom: 12px; }
  .grp { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; min-width: 0; }
  /* Same toggle as the emote browser's flags: bold with a tick when on, never filled. */
  .tag { position: relative; display: inline-flex; align-items: center; gap: 5px; height: var(--ctl-s, 32px); padding: 0 9px;
    border: 1px solid var(--border); border-radius: var(--radius); background: var(--bg); color: var(--muted);
    font: inherit; font-size: 13px; font-weight: 500; white-space: nowrap; cursor: pointer;
    transition: background-color var(--fast), border-color var(--fast), color var(--fast); }
  .tag :global(svg) { color: var(--accent-text); }
  .tag[aria-pressed='true'] { color: var(--text); font-weight: 700; border-color: var(--border-strong); }
  /* A swatch: a 3px square of the colour in a same-height button; on, it gets a ring in the text colour. */
  .sw { position: relative; display: inline-grid; place-items: center; width: 26px; height: var(--ctl-s, 32px); padding: 0; border: 0; background: none; cursor: pointer; }
  .ink { width: 20px; height: 20px; border-radius: var(--radius); box-shadow: inset 0 0 0 1px var(--border-strong); transition: transform var(--fast); }
  .sw[aria-pressed='true'] .ink { box-shadow: 0 0 0 2px var(--surface), 0 0 0 4px var(--text); transform: scale(.8); }
  .tag::after, .sw::after { content: ''; position: absolute; inset: -4px 0; }
  .tag:active, .sw:active, .clear:active { opacity: .6; transition: none; }
  .tag:focus-visible, .sw:focus-visible, .clear:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .end { display: inline-flex; align-items: center; gap: 8px; margin-left: auto; }
  .n { font-size: var(--t-fine); color: var(--dim); }
  .clear { height: var(--ctl-s, 32px); padding: 0 6px; border: 0; border-radius: var(--radius-btn); background: none; color: var(--muted); font: inherit; font-size: var(--t-small); font-weight: 500; cursor: pointer; }
  :global(html[data-input='touch']) .tag::after, :global(html[data-input='touch']) .sw::after { inset: -6px 0; }
  :global(html[data-input='touch']) .sw { width: 32px; }
  @media (hover: hover) { .tag:hover, .clear:hover { color: var(--text); } .tag:hover { border-color: var(--border-strong); } }
  @media (forced-colors: active) {
    .ink { forced-color-adjust: none; }
    .tag[aria-pressed='true'], .sw[aria-pressed='true'] { outline: 1px solid Highlight; outline-offset: -2px; }
  }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .ink { transition: none; } }
</style>
