<script lang="ts" generics="T extends string | number">
  // A few short options side by side, the picked one filled. Every option is as tall as the buttons
  // beside it. `short` shows on phones, the label stays the name.
  type Props = { label: string; options: readonly { value: T; label: string; short?: string }[]; value: T; disabled?: boolean; onpick: (v: T) => void };
  let { label, options, value, disabled = false, onpick }: Props = $props();
</script>

<span class="choice" role="group" aria-label={label} data-nograb>
  {#each options as o (o.value)}
    <button type="button" aria-pressed={o.value === value} aria-label={o.label} title={o.short ? o.label : undefined} {disabled} onclick={() => o.value !== value && onpick(o.value)}>
      {#if o.short}<span class="long">{o.label}</span><span class="short">{o.short}</span>{:else}{o.label}{/if}
    </button>
  {/each}
</span>

<style>
  .choice { flex: none; display: inline-flex; gap: 2px; }
  button { height: 32px; min-width: 30px; padding: 0 9px; border: 0; border-radius: var(--radius); background: none; color: var(--muted); font: inherit; font-size: var(--t-fine); font-weight: 500; font-variant-numeric: tabular-nums; cursor: pointer; transition: background-color var(--fast), color var(--fast); }
  button[aria-pressed='true'] { background: var(--accent-dim); color: var(--accent-text); }
  button:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  button:disabled { opacity: .5; cursor: not-allowed; }
  .short { display: none; }
  :global(html[data-input='touch']) button { height: 44px; min-width: 44px; }
  @media (forced-colors: active) { button[aria-pressed='true'] { outline: 1px solid Highlight; outline-offset: -2px; } }
  @media (max-width: 639.98px) { .long { display: none; } .short { display: inline; } }
  @media (hover: hover) { button:not([aria-pressed='true'], :disabled):hover { background: var(--surface-hover); color: var(--text); } }
</style>
