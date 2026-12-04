<script lang="ts">
  // Download an emote's picture: an icon button beside More that opens a popover (a bottom sheet on
  // phones) in two steps. First the format (GIF, WebP or AVIF, as the emote's files allow; animated
  // emotes also choose Animated or Still frame there), then the size (1x to 4x, with its pixels and
  // file size): choosing a size saves the file. The CDN has no GIF, so a GIF is made in this browser
  // from the WebP of that size (see `makeGif`), with 1-bit transparency. No sign-in. Files come from
  // the CDN, so they are fetched and saved from a Blob (see `save`).
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { bytes, fileName, fileUrl, formatsOf, hasBoth, makeGif, pick, save, saveBlob, sizesIn } from './download';
  import { onDestroy, tick } from 'svelte';
  import type { PageEmote } from './emote-page';

  type Props = { emote: Pick<PageEmote, 'host' | 'animated' | 'files'> & { name: string }; variant?: 'head' | 'bar' };
  let { emote, variant = 'head' }: Props = $props();

  const id = $props.id();
  const both = $derived(hasBoth(emote.files));
  let open = $state(false);
  let step = $state<'format' | 'size'>('format');
  let still = $state(false);
  let format = $state('WEBP');
  // The size being saved or made, and how it went.
  let busy = $state<number | null>(null);
  let saying = $state<'' | 'saved' | 'opened'>('');
  let failed = $state(false);
  let working: AbortController | null = null;
  let sizesEl = $state<HTMLElement>();
  let formatsEl = $state<HTMLElement>();

  const fmts = $derived(formatsOf(emote.files, still));
  const scales = $derived(sizesIn(emote.files, still, format));
  const fileAt = (scale: number) => pick(emote.files, { scale, format, still });
  const label = (f: string) => (f === 'WEBP' ? 'WebP' : f === 'AVIF' ? 'AVIF' : f);
  const hint = (f: string) => (f === 'GIF' ? 'Converted in your browser' : f === 'AVIF' ? 'Smallest file' : 'Works everywhere');

  /** Stops a GIF still being made (the menu closed or the step changed). */
  function stop() {
    working?.abort();
    working = null;
    busy = null;
  }
  onDestroy(stop);

  async function choose(f: string) {
    format = f;
    step = 'size';
    failed = false;
    saying = '';
    await tick();
    sizesEl?.querySelector<HTMLButtonElement>('button.opt')?.focus();
  }
  async function back() {
    stop();
    step = 'format';
    failed = false;
    saying = '';
    await tick();
    formatsEl?.querySelector<HTMLButtonElement>(`button.opt[data-format="${format}"]`)?.focus();
  }

  function finish(ok: boolean) {
    saying = ok ? 'saved' : 'opened';
    if (ok) setTimeout(() => (open = false), 500);
  }

  async function go(scale: number) {
    const file = fileAt(scale);
    if (!file || busy !== null) return;
    const name = fileName(emote.name, file, emote.animated, format);
    failed = false;
    saying = '';
    busy = scale;
    if (format === 'GIF') {
      const ctl = (working = new AbortController());
      try {
        const blob = await makeGif(fileUrl(emote.host, file), ctl.signal);
        if (ctl.signal.aborted) return;
        saveBlob(blob, name);
        finish(true);
      } catch {
        if (!ctl.signal.aborted) failed = true;
      } finally {
        if (working === ctl) {
          working = null;
          busy = null;
        }
      }
      return;
    }
    const ok = await save(fileUrl(emote.host, file), name);
    busy = null;
    finish(ok);
  }

  // Each opening starts at the first step.
  $effect(() => {
    if (!open) {
      stop();
      step = 'format';
      saying = '';
      failed = false;
    }
  });
</script>

<Popover label="Download emote" bind:open sheet dense width="248px" align="end">
  {#snippet trigger(props)}
    <button class="btn btn-s dl-btn" class:bar={variant === 'bar'} type="button" aria-label="Download" title="Download" {...props}><Icon name="download" /></button>
  {/snippet}
  <div class="dl">
    {#if step === 'format'}
      {#if both}
        <div class="seg" role="radiogroup" aria-label="Type">
          {#each [{ v: false, l: 'Animated' }, { v: true, l: 'Still frame' }] as o (o.l)}
            <label class:on={still === o.v}>
              <input type="radio" name="{id}-kind" checked={still === o.v} onchange={() => (still = o.v)} />{o.l}
            </label>
          {/each}
        </div>
      {/if}
      <p class="fine head">Format</p>
      <ul bind:this={formatsEl}>
        {#each fmts as f (f)}
          <li>
            <button type="button" class="opt" data-format={f} onclick={() => choose(f)}>
              <span class="t">{label(f)}</span><span class="d fine">{hint(f)}</span><Icon name="chevron-right" size={16} />
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <button type="button" class="back" onclick={back}><Icon name="chevron-left" size={16} />{label(format)}{#if both}<span class="fine kind">{still ? 'Still frame' : 'Animated'}</span>{/if}</button>
      <p class="fine head">Size</p>
      <ul bind:this={sizesEl}>
        {#each scales as s (s)}
          {@const f = fileAt(s)}
          <li>
            <button type="button" class="opt" aria-disabled={busy !== null} onclick={() => go(s)}>
              <span class="t">{s}x</span>
              <span class="d fine">{busy === s ? (format === 'GIF' ? 'Making GIF…' : 'Saving…') : f ? `${f.width} × ${f.height}${format !== 'GIF' && bytes(f.size) ? ` · ${bytes(f.size)}` : ''}` : ''}</span>
              <Icon name="download" size={16} />
            </button>
          </li>
        {/each}
      </ul>
      {#if format === 'GIF'}<p class="fine note">Converted in your browser from WebP. GIF doesn’t support semi-transparent edges.</p>{/if}
      {#if failed}<p class="fine say err" role="alert">Couldn’t create the GIF. Try WebP instead.</p>{/if}
      {#if saying}<p class="fine say">{saying === 'saved' ? 'Saved.' : 'Opened in a new tab. Save it from there.'}</p>{/if}
    {/if}
    <span class="sr-only" role="status">{saying === 'saved' ? 'Saved' : saying === 'opened' ? 'Opened in a new tab' : ''}</span>
  </div>
</Popover>

<style>
  p { margin: 0; }
  /* Menu density (the menu tokens in tokens.css): 28px rows, 13px text; finger sizes behind the coarse-pointer query. */
  .dl { display: grid; gap: 2px; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; }
  .head { padding: 4px var(--menu-row-pad) 2px; color: var(--dim); font-size: 12px; }
  .opt, .back { width: 100%; display: flex; align-items: center; gap: 8px; min-height: var(--menu-row); padding: 0 var(--menu-row-pad);
    border: 0; border-radius: var(--radius-btn); background: none; color: var(--text); font: inherit; font-size: var(--menu-text);
    text-align: left; cursor: pointer; touch-action: manipulation; user-select: none; -webkit-user-select: none;
    transition: background-color var(--dur-color), transform var(--dur-press) ease-out; }
  .opt .t { font-weight: 600; }
  .opt .d { margin-left: auto; color: var(--dim); font-size: 12px; font-variant-numeric: tabular-nums; }
  .opt :global(.icon), .back :global(.icon) { flex: none; color: var(--muted); }
  .opt[aria-disabled='true'] { cursor: progress; }
  .back { gap: 6px; padding-left: 4px; font-weight: 600; }
  .kind { margin-left: auto; color: var(--dim); font-size: 12px; font-weight: 400; }
  .opt:active:not([aria-disabled='true']), .back:active { transform: scale(var(--press)); }
  .opt:focus-visible, .back:focus-visible { outline-offset: -2px; }
  .seg { display: grid; grid-template-columns: 1fr 1fr; gap: 2px; padding: 2px; margin-bottom: 2px; border: 1px solid var(--border); border-radius: var(--radius-btn); }
  .seg label { position: relative; display: grid; place-items: center; min-height: 24px; border-radius: var(--radius-sm); color: var(--muted);
    font-size: var(--menu-text); cursor: pointer; transition: background-color var(--dur-color); }
  .seg label.on { background: var(--surface-2); color: var(--text); font-weight: 600; }
  .seg input { position: absolute; inset: 0; opacity: 0; margin: 0; cursor: pointer; }
  .seg label:has(input:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .note { padding: 4px var(--menu-row-pad) 2px; color: var(--dim); font-size: 12px; line-height: 16px; }
  .err { color: var(--text); }
  .say { padding: 4px var(--menu-row-pad) 2px; text-align: center; color: var(--muted); font-size: 12px; line-height: 16px; }
  .dl-btn { width: var(--ctl-s, 32px); padding: 0; justify-content: center; }
  .dl-btn.bar { width: 44px; height: 44px; }
  :global(html[data-input='touch']) .opt, :global(html[data-input='touch']) .back { min-height: var(--menu-row-touch); font-size: var(--t-ui); }
  :global(html[data-input='touch']) .seg label { min-height: 36px; font-size: var(--t-ui); }
  @media (hover: hover) { .opt:hover:not([aria-disabled='true']), .back:hover { background: var(--surface-2); } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .opt, :global(html:not([data-motion='full'])) .back { transition: background-color var(--dur-color); } }
</style>
