<script lang="ts">
  // The large way into a subscription, across the top of the shop and of the subscription page while
  // none is running: what it is in a line, what the caller puts under it (the plans, or the buttons)
  // and the 3D coin with a badge and a paint floating round it. `list` names the four benefits.
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Mark from '$lib/components/Mark.svelte';
  import { loadSlotRules, slotRules } from '$lib/sets/slots-live.svelte';
  import { benefits } from './benefits';
  import SubArt from './SubArt.svelte';

  type Props = { title: string; line: string; level?: 1 | 2; list?: boolean; children: Snippet };
  let { title, line, level = 2, list = false, children }: Props = $props();
  onMount(() => void loadSlotRules());
</script>

<section class="hero" class:tall={level === 1} aria-labelledby="sub-hero-h">
  <div class="copy">
    <p class="kicker"><Mark size={18} lit="middle" />Subscription</p>
    <svelte:element this={level === 1 ? 'h1' : 'h2'} class="big" id="sub-hero-h">{title}</svelte:element>
    <p class="line">{line}</p>
    {#if list}
      <ul aria-label="What you get">
        {#each benefits(slotRules()) as b (b.key)}<li><Icon name={b.icon} size={18} /><b>{b.title}</b><span>{b.short}</span></li>{/each}
      </ul>
    {/if}
    <div class="buy">{@render children()}</div>
  </div>
  <div class="stage" aria-hidden="true">
    <div class="piece main"><SubArt kind="coin" /></div>
    <div class="piece sat a"><SubArt kind="badge" /></div>
    <div class="piece sat b"><SubArt kind="paint" /></div>
  </div>
</section>

<style>
  p, ul { margin: 0; }
  .hero { display: grid; grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr); min-height: 400px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); overflow: hidden; }
  .hero.tall { min-height: 460px; }
  .copy { display: grid; align-content: center; justify-items: start; gap: 12px; min-width: 0; padding: 40px; }
  .kicker { display: flex; align-items: center; gap: 10px; font-size: var(--t-ui); font-weight: 500; color: var(--muted); }
  .big { margin: 0; max-width: 16ch; font-size: var(--t-h2); font-weight: 600; line-height: 1.04; letter-spacing: -.04em; text-wrap: balance; }
  .line { max-width: 52ch; font-size: var(--t-ui); line-height: 1.55; color: var(--muted); text-wrap: pretty; }
  ul { list-style: none; padding: 0; display: grid; grid-template-columns: repeat(2, auto); gap: 14px clamp(20px, 2.5vw, 40px); margin-top: 8px; font-size: var(--t-small); line-height: 1.35; }
  li { display: grid; align-content: start; grid-template-columns: 18px minmax(0, 1fr); column-gap: 10px; min-width: 0; }
  li :global(svg) { grid-row: 1 / span 2; margin-top: 1px; color: var(--accent-text); }
  li b { font-weight: 600; }
  li span { color: var(--muted); font-size: var(--t-fine); }
  .buy { margin-top: 12px; max-width: 100%; }
  .stage { position: relative; min-height: 360px; border-left: 1px solid var(--border); background: var(--bg); overflow: hidden; }
  .piece { position: absolute; }
  .main { left: 50%; top: 50%; width: min(330px, 74%); aspect-ratio: 1; translate: -50% -50%; }
  .sat { opacity: .9; }
  .a { right: 6%; top: 8%; width: 118px; height: 118px; }
  .b { left: 5%; bottom: 8%; width: 132px; height: 104px; }
  @media (max-width: 899.98px) {
    .hero, .hero.tall { grid-template-columns: minmax(0, 1fr); min-height: 0; }
    .copy { padding: 24px 20px 28px; }
    .stage { order: -1; min-height: 220px; border-left: 0; border-bottom: 1px solid var(--border); }
    .main { width: 190px; }
    .a { right: 10%; width: 84px; height: 84px; }
    .b { left: 8%; width: 96px; height: 76px; }
  }
  @media (max-width: 479.98px) { ul { grid-template-columns: minmax(0, 1fr); gap: 10px; } }
</style>
