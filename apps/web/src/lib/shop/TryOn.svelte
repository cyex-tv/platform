<script lang="ts">
  // The item pop-up's left side: one look (a badge, a paint, your name font) on your name, on a
  // ground of its own. The name large with the badge above it, and under it the same look in a
  // chat at real chat size, between made-up chatters. The switch turns both to the dark or the light
  // chat; it starts in the theme the page is in (`data-theme` scopes the tokens, as in Sample).
  // Every look fills the same room, so nothing moves while someone tries things on. `caption` names
  // what is worn; the drawings themselves are decorative.
  import { onMount } from 'svelte';
  import { CHATTERS } from '$lib/chatters';
  import Segmented from '$lib/components/Segmented.svelte';
  import BadgeOriginal from '$lib/cosmetics/BadgeOriginal.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import type { Badge, Paint } from '$lib/cosmetics/store.svelte';

  type Props = {
    name: string;
    badge: Badge | null;
    paint: Paint | null;
    font?: string | null;
    color?: string | null;
    caption: string;
    dim?: boolean;
  };
  let { name, badge, paint, font = null, color = null, caption, dim = false }: Props = $props();

  let ground = $state<'dark' | 'light'>('dark');
  onMount(() => {
    if (document.documentElement.dataset.theme === 'light') ground = 'light';
  });

  // Made-up people (chatters.ts), in colours a chat would give them.
  const CHAT = [
    { who: CHATTERS[0], color: '#3fa55b', says: 'hey, new look?' },
    { says: 'yes, just got it' },
    { who: CHATTERS[1], color: '#c2569b', says: 'that looks so good on you' },
    { says: 'thank you!' },
  ];
</script>

<section class="try" data-theme={ground} aria-label="Preview">
  <div class="top">
    <p class="cap" role="status"><bdi>{caption}</bdi></p>
    <Segmented label="Chat background" size="s" value={ground} onchange={(v) => (ground = v)}
      options={[{ value: 'dark', label: 'Dark', icon: 'moon' }, { value: 'light', label: 'Light', icon: 'sun' }]} />
  </div>
  <div class="big" class:dim class:solo={!badge} aria-hidden="true" style:--n={Math.max(6, [...name].length)}>
    {#if badge}<span class="pic"><BadgeOriginal {badge} /></span>{/if}
    <span class="nm"><PaintedName {name} {paint} {font} {color} badge={null} /></span>
  </div>
  <div class="chat" aria-hidden="true">
    {#each CHAT as l, i (i)}
      <p class="ln">
        {#if l.who}<PaintedName name={l.who} color={l.color} paint={null} badge={null} font={null} />{:else}<PaintedName {name} {paint} {badge} {font} {color} />{/if}<span class="msg">: {l.says}</span>
      </p>
    {/each}
  </div>
</section>

<style>
  p { margin: 0; }
  .try { container-type: inline-size; display: grid; grid-template-rows: auto minmax(0, 1fr) auto; min-width: 0; background: var(--bg); color: var(--text); color-scheme: dark; }
  .try[data-theme='light'] { color-scheme: light; }
  .top { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-width: 0; height: 52px; padding: 0 8px 0 20px; }
  .cap { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-small); color: var(--muted); }
  /* The badge over the name, in the middle of the room that is left. The name gets as big as its length allows. */
  .big { display: grid; grid-template-rows: auto auto; align-content: center; justify-items: center; gap: 24px; min-width: 0; min-height: 280px; padding: 16px 24px 24px; overflow: hidden; }
  .pic { display: grid; place-items: center; height: 136px; }
  .pic :global(.orig) { width: auto; height: 136px; max-width: 100%; aspect-ratio: 1; object-fit: contain; }
  .nm { display: flex; justify-content: center; max-width: 100%; min-width: 0; font-size: min(60px, calc((100cqi - 48px) / var(--n) * 1.5)); font-weight: 700; line-height: 1.25; letter-spacing: -.02em; }
  .solo .nm { font-size: min(76px, calc((100cqi - 48px) / var(--n) * 1.5)); }
  .dim > * { opacity: .55; }
  /* A chat at the size it has on Twitch and Kick. */
  .chat { display: grid; gap: 8px; min-width: 0; padding: 16px 20px 20px; border-top: 1px solid var(--border); background: var(--surface); }
  .ln { display: flex; align-items: center; min-width: 0; height: 22px; font-size: 14px; font-weight: 700; }
  .ln > :global(.pn) { flex: 0 1 auto; }
  .msg { flex: none; font-weight: 400; color: var(--text); white-space: nowrap; }
  /* The pop-up's close button sits over this corner once the two sides stack (ItemDialog). */
  @media (max-width: 899.98px) { .top { padding-right: 52px; } }
  @container (max-width: 479.98px) {
    .big { min-height: 200px; gap: 12px; padding: 8px 16px 20px; }
    .pic, .pic :global(.orig) { height: 88px; }
    .top { padding-left: 16px; }
    .chat { padding-inline: 16px; }
  }
</style>
