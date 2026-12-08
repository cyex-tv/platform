<script lang="ts">
  // The More menu's "Copy image link" step: the emote's own files on the CDN, by format and size,
  // so a link pasted in Discord (or anywhere) shows just the emote, moving if it moves. Animated
  // emotes also choose Animated or Still frame. GIF isn't offered: the CDN has none (Download makes
  // one in the browser).
  import { tick } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { useCopied } from '$lib/clipboard.svelte';
  import { fileUrl, formatsOf, hasBoth, pick, sizesIn } from './download';
  import type { PageEmote } from './emote-page';

  type Props = { emote: Pick<PageEmote, 'host' | 'animated' | 'files'>; onback: () => void };
  let { emote, onback }: Props = $props();

  const id = $props.id();
  const both = $derived(hasBoth(emote.files));
  let still = $state(false);
  const fmts = $derived(formatsOf(emote.files, still).filter((f) => f !== 'GIF'));
  const label = (f: string) => (f === 'WEBP' ? 'WebP' : f);
  const copied = useCopied();
  // The link last copied, so its row says so.
  let last = $state('');
  let listEl = $state<HTMLElement>();

  async function copyLink(url: string) {
    last = url;
    await copied.copy(url);
  }

  $effect(() => {
    void tick().then(() => listEl?.querySelector<HTMLButtonElement>('button.opt')?.focus());
  });
</script>

<div class="links">
  <button type="button" class="back" onclick={onback}><Icon name="chevron-left" size={16} />Copy image link</button>
  {#if both}
    <div class="seg" role="radiogroup" aria-label="Type">
      {#each [{ v: false, l: 'Animated' }, { v: true, l: 'Still frame' }] as o (o.l)}
        <label class:on={still === o.v}>
          <input type="radio" name="{id}-kind" checked={still === o.v} onchange={() => (still = o.v)} />{o.l}
        </label>
      {/each}
    </div>
  {/if}
  <div bind:this={listEl}>
    {#each fmts as f (f)}
      <p class="fine head">{label(f)}</p>
      <ul>
        {#each sizesIn(emote.files, still, f) as s (s)}
          {@const file = pick(emote.files, { scale: s, format: f, still })}
          {#if file}
            {@const url = fileUrl(emote.host, file)}
            {@const done = last === url && copied.copied}
            <li>
              <button type="button" class="opt" data-url={url} onclick={() => copyLink(url)}>
                <span class="t">{s}x</span>
                <span class="d fine">{done ? 'Copied' : last === url && copied.failed ? 'Couldn’t copy' : `${file.width} × ${file.height}`}</span>
                <Icon name={done ? 'check' : 'link'} size={14} />
              </button>
            </li>
          {/if}
        {/each}
      </ul>
    {/each}
  </div>
  <span class="sr-only" role="status">{copied.copied ? 'Link copied' : copied.failed ? 'Couldn’t copy' : ''}</span>
</div>

<style>
  p { margin: 0; }
  /* Menu density (the menu tokens in tokens.css), like the download menu beside it. */
  .links { display: grid; gap: 2px; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; }
  .head { padding: 6px var(--menu-row-pad) 2px; color: var(--dim); font-size: 12px; }
  .opt, .back { width: 100%; display: flex; align-items: center; gap: 8px; min-height: var(--menu-row); padding: 0 var(--menu-row-pad);
    border: 0; border-radius: var(--radius-btn); background: none; color: var(--text); font: inherit; font-size: var(--menu-text);
    text-align: left; cursor: pointer; touch-action: manipulation; user-select: none; -webkit-user-select: none;
    transition: background-color var(--dur-color), transform var(--dur-press) ease-out; }
  .opt .t { font-weight: 600; }
  .opt .d { margin-left: auto; color: var(--dim); font-size: 12px; font-variant-numeric: tabular-nums; }
  .opt :global(.icon), .back :global(.icon) { flex: none; color: var(--muted); }
  .back { gap: 6px; padding-left: 4px; font-weight: 600; }
  .opt:active, .back:active { transform: scale(var(--press)); }
  .opt:focus-visible, .back:focus-visible { outline-offset: -2px; }
  .seg { display: grid; grid-template-columns: 1fr 1fr; gap: 2px; padding: 2px; margin: 2px 0; border: 1px solid var(--border); border-radius: var(--radius-btn); }
  .seg label { position: relative; display: grid; place-items: center; min-height: 24px; border-radius: var(--radius-sm); color: var(--muted);
    font-size: var(--menu-text); cursor: pointer; transition: background-color var(--dur-color); }
  .seg label.on { background: var(--surface-2); color: var(--text); font-weight: 600; }
  .seg input { position: absolute; inset: 0; opacity: 0; margin: 0; cursor: pointer; }
  .seg label:has(input:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  :global(html[data-input='touch']) .opt, :global(html[data-input='touch']) .back { min-height: var(--menu-row-touch); font-size: var(--t-ui); }
  :global(html[data-input='touch']) .seg label { min-height: 36px; font-size: var(--t-ui); }
  @media (hover: hover) { .opt:hover, .back:hover { background: var(--surface-2); } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .opt, :global(html:not([data-motion='full'])) .back { transition: background-color var(--dur-color); } }
</style>
