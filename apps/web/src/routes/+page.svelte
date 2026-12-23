<script lang="ts">
  // The front page: the hero (copy beside the cyex.tv logo, in 3D where the device can take it),
  // then the ways in, one under the other in a zig-zag: the extension, cyex deck, the API and
  // cosmetics, and last where to find us (X, Discord, GitHub: their logos in the shop's metal and
  // neon, art.ts). Each way in has a small picture in the logo's language (ShowcaseArt) in its own mount, a
  // short heading and a sentence or two. No emotes here: browsing them is one click away.
  // Nothing loads before first paint that the page doesn't need.
  // The app is full width (2026/11/22), but the hero's copy and logo keep the centred 1480px
  // column with the zig-zag under it (owner, 2026/12/07: at the window's rails they sat too far
  // apart), as cyex-web lays out landing pages. Behind the hero, across the
  // whole window, pieces of the logo float in 3D at different depths (HeroField). The hero fills the first
  // screen (a cue at its foot points down), so the rest only shows once you scroll. Scrolling here
  // is smoothed with Lenis (this page only: the docs, emote and profile pages keep the browser's
  // own, snappier scroll), and not at all under reduced motion.
  import { onMount } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';
  import ExtensionMenu from '$lib/home/ExtensionMenu.svelte';
  import HeroField from '$lib/home/HeroField.svelte';
  import LogoHero from '$lib/home/LogoHero.svelte';
  import ShowcaseArt from '$lib/home/ShowcaseArt.svelte';
  import { reveal } from '$lib/home/reveal';
  import { deck, refreshDeck } from '$lib/home/deck.svelte';
  import { still } from '$lib/motion';
  import SubArt from '$lib/subscription/SubArt.svelte';
  import 'lenis/dist/lenis.css';

  // The field's pieces stay off the copy and the logo (HeroField).
  let copyEl = $state<HTMLElement>();
  let artEl = $state<HTMLElement>();

  const PLACES = [
    { art: 'x', icon: 'x-brand', href: 'https://x.com/cyexapp', name: 'X', text: 'News and updates from cyex.', go: '@cyexapp' },
    { art: 'discord', icon: 'discord', href: 'https://discord.cyex.tv', name: 'Discord', text: 'Get help, share ideas, and meet other people using cyex.tv.', go: 'Join the server' },
    { art: 'github', icon: 'github', href: 'https://github.com/cyex-tv', name: 'GitHub', text: 'cyex.tv is open source. Read the code or report a bug.', go: 'cyex-tv' },
  ] as const;

  onMount(() => {
    refreshDeck();
    if (still()) return;
    let lenis: { destroy(): void } | null = null;
    let gone = false;
    import('lenis').then(({ default: Lenis }) => {
      if (gone) return;
      // In-page links (the hero's Get the extension, the cue) land under the stuck header.
      const top = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--top-h')) || 56;
      lenis = new Lenis({ autoRaf: true, lerp: 0.12, anchors: { offset: -(top() + 20) } });
    });
    return () => {
      gone = true;
      lenis?.destroy();
    };
  });
</script>

<svelte:head>
  <link rel="preload" href="/fonts/Panchang-Bold.woff2" as="font" type="font/woff2" crossorigin="anonymous" />
  <title>cyex.tv · Emotes for Twitch and Kick chat</title>
  <meta name="description" content="Upload emotes, put them in your channel's set, and see them in chat on Twitch and Kick." />
</svelte:head>

<ColumnLayout top>
<div class="landing">
  <section class="hero" aria-labelledby="hero-title">
    <div class="field"><HeroField avoid={[{ el: copyEl }, { el: artEl, shrink: 0.14 }]} /></div>
    <div class="copy" bind:this={copyEl}>
      <h1 id="hero-title">Emotes for every chat</h1>
      <p class="hero-lead">Pick emotes from the community or upload your own. Add them to your Twitch or Kick channel.</p>
      <div class="actions">
        <a class="btn btn-primary flat" href="/search">Explore emotes <span class="arrow"><Icon name="arrow-right" /></span></a>
        <a class="btn" href="#start">Get the extension</a>
      </div>
    </div>
    <div class="art" bind:this={artEl}><LogoHero /></div>
    <a class="cue" href="#start" aria-label="Where to start"><Icon name="chevron-down" size={20} /></a>
  </section>

  <section class="block" id="start" aria-labelledby="start-title">
    <div class="block-head"><h2 class="block-title" id="start-title">Where to start</h2></div>
    <ul class="shows">
      <li class="show" use:reveal>
        <div class="mount"><ShowcaseArt kind="extension" /></div>
        <div class="text">
          <h3>Browser extension</h3>
          <p>See each channel’s emotes, badges and name paints in your browser.</p>
          <div class="foot">
            <ExtensionMenu />
            <p class="fine">Chrome, Edge, Firefox, Opera, and Brave · Early testing</p>
          </div>
        </div>
      </li>
      <li class="show" use:reveal>
        <div class="mount"><ShowcaseArt kind="deck" /></div>
        <div class="text">
          <h3>cyex deck</h3>
          <p>A lightweight Windows app for Twitch with cyex.tv built in: emotes, badges, and paints, live as they change. Sign in to cyex.tv from the app to pick your own.</p>
          <div class="foot">
            <a class="btn btn-s" href={deck.url}><Icon name="download" size={16} />Download for Windows</a>
            <p class="fine">Version {deck.version}{deck.prerelease ? ' · Pre-release' : ''} · <a class="quiet" href="https://cyex.app/deck">About cyex deck</a></p>
          </div>
        </div>
      </li>
      <li class="show" use:reveal>
        <div class="mount"><ShowcaseArt kind="cosmetics" /></div>
        <div class="text">
          <h3>Badges and paints</h3>
          <p>Pick a badge and a name paint in your account. Anyone using cyex.tv can see them in chat.</p>
          <div class="foot">
            <a class="btn btn-s" href="/shop">Open the shop <span class="arrow"><Icon name="arrow-right" size={16} /></span></a>
            <p class="fine">Badges and paints for sale</p>
          </div>
        </div>
      </li>
      <li class="show" use:reveal>
        <div class="mount"><ShowcaseArt kind="personal" /></div>
        <div class="text">
          <h3>Personal emotes</h3>
          <p>Take your favorite emotes from chat to chat. Pick emotes approved for personal use and give them names you’ll remember.</p>
          <div class="foot">
            <a class="btn btn-s" href="/help#personal-set">How it works <span class="arrow"><Icon name="arrow-right" size={16} /></span></a>
            <p class="fine">Channels can turn personal emotes off</p>
          </div>
        </div>
      </li>
      <li class="show" use:reveal>
        <div class="mount"><ShowcaseArt kind="modifiers" /></div>
        <div class="text">
          <h3>Emote modifiers</h3>
          <p>Add a short code after an emote to change how it shows: <code>KEKW+w</code> makes it wide, <code>+f</code> flips it, <code>+rb</code> makes it a rainbow. Up to three at once, in every channel that allows them.</p>
          <div class="foot">
            <a class="btn btn-s" href="/help#emote-modifiers">See every modifier <span class="arrow"><Icon name="arrow-right" size={16} /></span></a>
            <p class="fine">In the cyex.tv extension</p>
          </div>
        </div>
      </li>
      <li class="show" use:reveal>
        <div class="mount"><ShowcaseArt kind="api" /></div>
        <div class="text">
          <h3>Open API</h3>
          <p>GraphQL and REST for bots, overlays, and chat clients. Public data needs no key, so you can make your first request right away.</p>
          <div class="foot">
            <a class="btn btn-s" href="/developers">Read the guide <span class="arrow"><Icon name="arrow-right" size={16} /></span></a>
            <p class="fine"><a class="quiet" href="/developers">API reference</a></p>
          </div>
        </div>
      </li>
    </ul>
  </section>

  <section class="block" aria-labelledby="places-title">
    <div class="block-head"><h2 class="block-title" id="places-title">Find us</h2></div>
    <ul class="places">
      {#each PLACES as p, i (p.art)}
        <li use:reveal style:--i={i}>
          <a class="place" href={p.href}>
            <span class="logo"><SubArt kind={p.art} icon={p.icon} still={p.art} /></span>
            <span class="about">
              <span class="name">{p.name}</span>
              <span class="what">{p.text}</span>
              <span class="go">{p.go}<Icon name="arrow-right" size={15} /></span>
            </span>
          </a>
        </li>
      {/each}
    </ul>
  </section>
</div>
</ColumnLayout>

<style>
  /* Panchang (Indian Type Foundry, ITF Free Font License) for this page's headlines only; every
     other page stays Geist, so this file's CSS is the only place that loads it. The fallback is
     Arial Bold scaled to Panchang's widths (measured 1.50 to 1.65x; 156% is the mean) so the swap moves nothing. */
  @font-face { font-family: 'Panchang'; font-style: normal; font-weight: 700; font-display: swap; src: url(/fonts/Panchang-Bold.woff2) format('woff2'); }
  @font-face { font-family: 'Panchang Fallback'; font-weight: 700; src: local('Arial Bold'), local('Arial-BoldMT'); size-adjust: 156%; ascent-override: 62%; descent-override: 17%; line-gap-override: 0%; }
  .landing { --display: 'Panchang', 'Panchang Fallback', var(--font); }
  .hero h1, .block-title, .show h3 { font-family: var(--display); font-weight: 700; letter-spacing: .01em; word-spacing: .12em; }
  /* The hero's copy and logo and the reading sections keep one centred column; only the 3D backdrop spans the window. */
  .landing > .hero, .landing > .block { max-width: 1480px; margin-inline: auto; }
  /* Hero: copy beside the logo, straight on the page (the logo above the copy on phones). */
  .hero { position: relative; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 580px); align-content: center; align-items: center; gap: 24px 64px;
    min-height: calc(100svh - var(--top-h) - var(--announce-h) - var(--rail-gap)); padding-block: 48px 96px; }
  /* The way down: centred at the hero's foot, a slow nudge while it waits (none under reduced motion). */
  .cue { position: absolute; left: 50%; bottom: 24px; translate: -50% 0; display: grid; place-items: center; width: 44px; height: 44px;
    border-radius: 50%; color: var(--dim); transition: color var(--fast); animation: cue 2.4s var(--ease) infinite; }
  .cue:active { opacity: .6; }
  @media (hover: hover) { .cue:hover { color: var(--text); } }
  @keyframes cue { 0%, 60%, 100% { transform: translateY(0); } 30% { transform: translateY(6px); } }
  @media (prefers-reduced-motion: reduce) { .cue { animation: none; } }
  :global(html[data-motion='reduce']) .cue { animation: none; }
  .hero h1 { font-size: clamp(30px, 4.6vw, 76px); line-height: 1.1; max-width: 12ch; }
  .hero-lead { margin: 20px 0 0; font-size: clamp(18px, 1.35vw, 22px); line-height: 1.5; color: var(--muted); max-width: 42ch; }
  .actions { margin-top: 28px; }
  .actions .btn { height: 44px; }
  /* The logo carries the page's one glow, so the call to action stays flat. */
  .flat { box-shadow: none; }
  @media (hover: hover) { .flat:hover { box-shadow: none; } }
  .art { position: relative; z-index: 1; width: 100%; justify-self: end; }
  .copy { position: relative; z-index: 1; }
  /* The 3D backdrop (HeroField): the hero's full height across the whole window, behind the copy
     and the logo. The page clips it at the window's edges so it never adds a sideways scroll. */
  .field { position: absolute; top: 0; bottom: 0; left: 50%; width: 100vw; translate: -50% 0; pointer-events: none; }
  :global(main:has(.landing)) { overflow-x: clip; }
  /* Phones: the copy fills the width, so there's no dead space to fill; the backdrop stays off. */
  @media (max-width: 719.98px) { .field { display: none; } }
  @media (min-width: 1600px) { .hero { grid-template-columns: minmax(0, 1fr) minmax(0, 660px); } }
  @media (max-width: 1099.98px) { .hero { grid-template-columns: minmax(0, 1fr) minmax(0, 360px); gap: 24px 32px; } }
  @media (max-width: 719.98px) {
    .hero { grid-template-columns: minmax(0, 1fr); }
    .art { order: -1; justify-self: center; max-width: 240px; }
  }
  @media (max-width: 639.98px) {
    .hero-lead { font-size: 16px; }
    .actions { margin-top: 20px; grid-template-columns: minmax(0, 1fr); }
  }
  .arrow { display: inline-flex; }

  .block-title { font-size: 20px; line-height: 1.2; }
  .block { margin-top: clamp(40px, 4vw, 56px); scroll-margin-top: calc(var(--top-h) + 20px); }

  /* The ways in: one under the other, the picture and the text trading sides each row. */
  .shows { list-style: none; margin: 0; padding: 0; display: grid; gap: clamp(32px, 4.5vw, 64px); }
  .show { display: grid; grid-template-columns: minmax(0, 5fr) minmax(0, 6fr); align-items: center; gap: 24px clamp(32px, 5vw, 72px); }
  .show:nth-child(even) { grid-template-columns: minmax(0, 6fr) minmax(0, 5fr); }
  .show:nth-child(even) .mount { order: 2; }
  /* The picture straight on the page, no box around it. */
  .mount { display: grid; place-items: center; min-width: 0; }
  /* The same picture in every row, at the same size. */
  .mount :global(.art) { width: clamp(180px, 62%, 320px); height: auto; }
  .text { min-width: 0; max-width: 46ch; }
  .show:nth-child(even) .text { justify-self: end; }
  .show h3 { font-size: calc(var(--t-h3-sub) * .72); line-height: 1.2; text-wrap: balance; }
  .text > p { margin: 14px 0 0; font-size: var(--t-body); line-height: 1.6; color: var(--muted); text-wrap: pretty; }
  .foot { display: grid; justify-items: start; gap: 10px; margin-top: 24px; }
  .fine { margin: 0; font-size: var(--t-fine); color: var(--dim); }
  .quiet { display: inline-flex; align-items: center; min-height: 24px; color: var(--muted); text-decoration: underline; text-underline-offset: 3px; }
  @media (hover: hover) { .quiet:hover { color: var(--text); } }

  /* Where to find us: three logos side by side, each the link itself, straight on the page. */
  .places { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 32px clamp(16px, 3vw, 48px); }
  .places li { display: grid; min-width: 0; }
  .place { display: grid; grid-template-rows: auto 1fr; justify-items: center; gap: 12px; padding: 16px 16px 24px; border-radius: var(--radius-btn); color: var(--text); text-align: center; text-decoration: none; }
  .logo { display: block; width: clamp(160px, 17vw, 240px); aspect-ratio: 1; }
  /* The text takes up the slack, so the three links sit on one line however it wraps. */
  .about { display: grid; grid-template-rows: auto 1fr auto; justify-items: center; gap: 10px; min-width: 0; }
  .name { font-family: var(--display); font-weight: 700; font-size: calc(var(--t-h3-sub) * .6); line-height: 1.2; letter-spacing: .01em; }
  .what { max-width: 30ch; font-size: var(--t-body); line-height: 1.5; color: var(--muted); text-wrap: balance; }
  .go { display: inline-flex; align-items: center; gap: 6px; margin-top: 2px; font-size: var(--t-ui); font-weight: 500; color: var(--accent-text); }
  .go :global(svg) { transition: transform var(--dur-move) var(--ease); }
  .place:active { opacity: .7; }
  @media (hover: hover) { .place:hover .go :global(svg) { transform: translateX(3px); } }
  .places li:global([data-reveal]) { transition: opacity var(--dur-reveal) var(--ease), translate var(--dur-reveal) var(--ease); transition-delay: calc(var(--i) * var(--stagger)); }
  .places li:global([data-reveal='wait']) { opacity: 0; translate: 0 28px; }
  :global(html[data-motion='reduce']) .places li { transition: none; opacity: 1; translate: none; }
  /* Phones: one under the other, the logo beside its text. */
  @media (max-width: 719.98px) {
    .places { grid-template-columns: minmax(0, 1fr); gap: 8px; }
    .place { grid-template: auto / 112px minmax(0, 1fr); align-items: center; gap: 16px; padding: 8px 0; text-align: left; }
    .logo { width: 112px; }
    .about { justify-items: start; gap: 6px; }
    .what { font-size: 16px; text-wrap: pretty; }
  }

  /* Phones: one column, the picture above its text in every row. */
  @media (max-width: 719.98px) {
    .show, .show:nth-child(even) { grid-template-columns: minmax(0, 1fr); }
    .show:nth-child(even) .mount { order: 0; }
    .show:nth-child(even) .text { justify-self: start; }
    .mount :global(.art) { width: clamp(140px, 44%, 200px); }
    .text > p { font-size: 16px; }
  }

  /* Reveal once on scroll (reveal.ts marks a row while it waits). Under reduced motion: none. */
  .show:global([data-reveal]) > * { transition: opacity var(--dur-reveal) var(--ease), translate var(--dur-reveal) var(--ease); }
  .show:global([data-reveal]) > .text { transition-delay: var(--stagger); }
  .show:global([data-reveal='wait']) > * { opacity: 0; translate: 0 28px; }
  :global(html[data-motion='reduce']) .show > * { transition: none; opacity: 1; translate: none; }
</style>
