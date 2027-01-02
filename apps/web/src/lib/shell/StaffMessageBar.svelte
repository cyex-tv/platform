<script lang="ts">
  // A staff message's banner: in the announcement bar's place and at its height (the root layout
  // shows one of the two, never both). "Read" opens the full text, × puts it away. With `hold` it is
  // only the empty place, while the browser asks and this device showed one last time.
  import Icon from '$lib/components/Icon.svelte';
  import { clean } from '$lib/format';
  import { staffMessages } from './staff-messages.svelte';

  let { hold = false }: { hold?: boolean } = $props();
  const m = $derived(hold ? null : staffMessages.banner);
</script>

{#if hold}
  <div class="staffbar" aria-hidden="true"></div>
{:else if m}
  {@const warning = m.tone === 'WARNING'}
  <aside class="staffbar" class:warning aria-label="Message from cyex.tv staff">
    <div class="wrap row">
      <span class="kind"><Icon name={warning ? 'flag' : 'message-square'} size={15} /><span class="word">{warning ? 'Warning' : 'Message'}</span></span>
      <p class="text" dir="auto"><bdi>{clean(m.title)}</bdi></p>
      <button class="read" type="button" aria-haspopup="dialog" onclick={() => (staffMessages.reading = m)}>Read</button>
      <button class="close" type="button" aria-label="Dismiss message" title="Dismiss" onclick={() => staffMessages.close(m.id, 'BANNER')}><Icon name="x" size={14} /></button>
    </div>
  </aside>
{/if}

<style>
  /* One line at every width, so its height is the announcement bar's usual one. */
  :global(:root:has(.staffbar)) { --announce-h: 45px; }
  .staffbar { box-sizing: border-box; min-height: 45px; background: var(--surface); border-bottom: 1px solid var(--border); }
  .warning { background: color-mix(in srgb, var(--yellow) 9%, var(--surface)); }
  .row { display: flex; align-items: center; gap: 12px; min-height: 44px; padding-block: 6px; }
  .kind { flex: none; display: inline-flex; align-items: center; gap: 6px; color: var(--muted); font-size: var(--t-fine); font-weight: 600; }
  .kind :global(svg) { color: var(--dim); }
  .warning .kind :global(svg) { color: var(--yellow); }
  .text { flex: 1; min-width: 0; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-nav); font-weight: 500; line-height: 1.4; color: var(--text); }
  .read, .close { position: relative; flex: none; height: 32px; padding: 0; border: 0; border-radius: var(--radius); background: none; cursor: pointer; }
  .read { padding: 0 8px; color: var(--accent-text); font: inherit; font-size: var(--t-nav); font-weight: 600; }
  .close { display: grid; place-items: center; width: 32px; margin-right: -6px; color: var(--dim); }
  .read::after, .close::after { content: ''; position: absolute; inset: -6px 0; }
  .read:active, .close:active { opacity: .6; }
  @media (hover: hover) {
    .read:hover { background: var(--row-hover); }
    .close:hover { color: var(--text); background: var(--row-hover); }
  }
  @media (max-width: 639.98px) {
    .word { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
    .row { gap: 8px; }
  }
  @media (forced-colors: active) { .staffbar { border-bottom-color: CanvasText; } }
</style>
