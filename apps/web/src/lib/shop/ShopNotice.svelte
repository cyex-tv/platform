<script lang="ts">
  // The top of /shop (ADR 0076): the paused notice while staff pause the shop (fixed, it can't be
  // closed: every buy control is off while it shows), and the shop banner staff write in the shop
  // admin (a line, an optional link, a tone). The banner closes with × on this device: a cookie
  // keeps its version, which the page's server load reads, so a closed banner is never drawn
  // again until its text, link or tone changes. Flat rows with a hairline and a tone rail, like
  // the site announcement, never a coloured block.
  import { fade } from 'svelte/transition';
  import Icon, { type IconName } from '$lib/components/Icon.svelte';
  import type { ShopBannerFieldsFragment, ShopBannerTone } from '$lib/gql/graphql';
  import { dur } from '$lib/motion';
  import { external, safeLink } from '$lib/shell/announcement';
  import { PAUSED_TEXT, PAUSED_TITLE, bannerClosed, bannerCookie } from './status';

  type Props = {
    paused: boolean;
    banner: ShopBannerFieldsFragment | null;
    /** The banner version this device closed (the cookie, read by the server). */
    closed: number | null;
    /** The admin's preview: drawn as on the shop, without the close button. */
    preview?: boolean;
  };
  let { paused, banner, closed, preview = false }: Props = $props();

  let closedNow = $state<number | null>(null);
  const shown = $derived(banner && !bannerClosed(banner.version, closedNow ?? closed) ? banner : null);
  const href = $derived(safeLink(shown?.linkUrl));
  const TONE: Record<ShopBannerTone, { icon: IconName; label: string }> = {
    NEUTRAL: { icon: 'message-square', label: 'Note' },
    INFO: { icon: 'bell', label: 'News' },
    WARNING: { icon: 'flag', label: 'Heads up' },
  };

  function close() {
    if (!shown) return;
    // Read the version before hiding: `shown` turns null once `closedNow` is set.
    const version = shown.version;
    closedNow = version;
    try {
      document.cookie = bannerCookie(version, location.protocol === 'https:');
    } catch {
      /* it shows again on the next visit */
    }
  }
</script>

{#if paused || shown}
  <div class="notices">
    {#if paused}
      <div class="note paused" role="status" data-testid="shop-paused">
        <Icon name="pause" size={16} />
        <p class="text"><strong>{PAUSED_TITLE}.</strong> {PAUSED_TEXT}</p>
      </div>
    {/if}
    {#if shown}
      {@const tone = TONE[shown.tone]}
      <aside class="note {shown.tone.toLowerCase()}" aria-label="Shop news" out:fade={{ duration: dur(140) }} data-testid="shop-banner">
        <Icon name={tone.icon} size={16} />
        <p class="text">
          <span class="sr-only">{tone.label}: </span><bdi>{shown.text}</bdi>
          {#if href}
            <a class="go" {href} target={external(href) ? '_blank' : undefined} rel={external(href) ? 'noopener noreferrer' : undefined}
              >Learn more<Icon name="chevron-right" size={14} /></a
            >
          {/if}
        </p>
        {#if !preview}<button class="close" type="button" aria-label="Dismiss shop news" title="Dismiss" onclick={close}><Icon name="x" size={14} /></button>{/if}
      </aside>
    {/if}
  </div>
{/if}

<style>
  p { margin: 0; }
  .notices { display: grid; margin-bottom: 20px; border-top: 1px solid var(--border); }
  /* One row each: a rail in the tone, the icon, the line; flat on the page with a hairline under it. */
  .note { display: flex; align-items: flex-start; gap: 10px; min-height: 44px; padding: 11px 8px 11px 14px; border-bottom: 1px solid var(--border);
    background: var(--surface); box-shadow: inset 3px 0 0 var(--border-strong); }
  .note > :global(svg) { flex: none; margin-top: 2px; color: var(--dim); }
  .note.info { box-shadow: inset 3px 0 0 var(--accent); }
  .note.info > :global(svg) { color: var(--accent-text); }
  .note.warning, .note.paused { box-shadow: inset 3px 0 0 var(--yellow, var(--border-strong)); }
  .note.warning > :global(svg), .note.paused > :global(svg) { color: var(--yellow, var(--text)); }
  .text { flex: 1; min-width: 0; padding-right: 6px; font-size: var(--t-small); line-height: 1.5; color: var(--text); overflow-wrap: anywhere; }
  .text bdi { margin-right: 4px; }
  .paused .text { color: var(--muted); }
  .paused strong { color: var(--text); font-weight: 600; }
  .go { position: relative; display: inline-flex; align-items: center; gap: 2px; color: var(--accent-text); font-weight: 600; white-space: nowrap; }
  .go::after { content: ''; position: absolute; inset: -4px 0; }
  @media (hover: none) and (pointer: coarse) { .go::after { inset: -12px -6px; } }
  .go:active { opacity: .6; }
  .close { position: relative; flex: none; display: grid; place-items: center; width: 28px; height: 28px; margin-top: -4px; padding: 0;
    border: 0; border-radius: var(--radius); background: none; color: var(--dim); cursor: pointer; transition: color var(--fast), background-color var(--fast); }
  .close::after { content: ''; position: absolute; inset: -8px; }
  .close:active { opacity: .6; transition: none; }
  @media (hover: hover) {
    .go:hover { text-decoration: underline; text-underline-offset: 3px; }
    .close:hover { color: var(--text); background: var(--row-hover); }
  }
  @media (forced-colors: active) { .note { border-left: 3px solid CanvasText; } }
</style>
