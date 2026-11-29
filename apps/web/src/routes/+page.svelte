<script lang="ts">
  // The front page: the hero (copy beside the cyex.tv logo, in 3D where the device can take it),
  // then the ways in, one under the other in a zig-zag: the extension, cyex deck, the API and
  // cosmetics. Each has a small picture in the logo's language (ShowcaseArt) in its own mount, a
  // short heading and a sentence or two. No emotes here: browsing them is one click away.
  // Nothing loads before first paint that the page doesn't need.
  // The app is full width (2026/11/22); this page is read, not operated, so its hero and zig-zag
  // keep a 1480px column, centred, as cyex-web lays out landing pages. The hero fills the first
  // screen (a cue at its foot points down), so the rest only shows once you scroll. Scrolling here
  // is smoothed with Lenis (this page only: the docs, emote and profile pages keep the browser's
  // own, snappier scroll), and not at all under reduced motion.
  import { onMount } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';
  import ExtensionMenu from '$lib/home/ExtensionMenu.svelte';
  import LogoHero from '$lib/home/LogoHero.svelte';
  import ShowcaseArt from '$lib/home/ShowcaseArt.svelte';
  import { reveal } from '$lib/home/reveal';
  import { deck, refreshDeck } from '$lib/home/deck.svelte';
  import { still } from '$lib/motion';
  import 'lenis/dist/lenis.css';

  onMount(() => {
    refreshDeck();
    if (still()) return;
    let lenis: { destroy(): void } | null = null;
    let gone = false;
    import('lenis').then(({ default: Lenis }) => {
      if (gone) return;
      // In-page links (the hero's Get the extension, the cue) land under the stuck header and bar.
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
    <div class="copy">
      <h1 id="hero-title">Emotes for every chat</h1>
      <p class="hero-lead">Upload your own, add them to your channel’s set, and use them in Twitch and Kick chat.</p>
      <div class="actions">
        <a class="btn btn-primary flat" href="/search">Explore emotes <span class="arrow"><Icon name="arrow-right" /></span></a>
        <a class="btn" href="#start">Get the extension</a>
      </div>
    </div>
    <div class="art">
      <LogoHero />
      <!-- Around the logo, three small cards in the site's own UI language hint at what it does:
           a name in a paint with a badge, an emote going into a set, and the two platforms. They
           are decoration (the copy says it all), so they're hidden from screen readers, float
           slowly, stand still under reduced motion, and only show where there's room beside the copy. -->
      <div class="float name" aria-hidden="true"><span class="badge"></span><span class="painted">lumen_fox</span></div>
      <div class="float added" aria-hidden="true"><span class="ok"><Icon name="check" size={14} /></span>Added to your set</div>
      <div class="float platforms" aria-hidden="true"><Icon name="twitch" size={15} /><Icon name="kick" size={15} /><span>Twitch · Kick</span></div>
    </div>
    <a class="cue" href="#start" aria-label="Where to start"><Icon name="chevron-down" size={20} /></a>
  </section>

  <section class="block" id="start" aria-labelledby="start-title">
    <div class="block-head"><h2 class="block-title" id="start-title">Where to start</h2></div>
    <ul class="shows">
      <li class="show" use:reveal>
        <div class="mount"><ShowcaseArt kind="extension" /></div>
        <div class="text">
          <h3>Browser extension</h3>
          <p>Adds cyex.tv emotes, badges, and name paints to Twitch and Kick chat in your browser. Install it once and every channel’s set appears as you chat.</p>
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
          <p>A lightweight Windows app for Twitch. Built-in cyex.tv emote support is coming in an update, with no setup needed.</p>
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
          <p>A badge beside your name and a paint on it, seen by everyone in chat with cyex.tv. Pick yours in your account and change it whenever you like.</p>
          <div class="foot">
            <a class="btn btn-s" href="/shop">Open the shop <span class="arrow"><Icon name="arrow-right" size={16} /></span></a>
            <p class="fine">Badges and paints for sale</p>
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
            <p class="fine"><a class="quiet" href="/developers/reference">API reference</a></p>
          </div>
        </div>
      </li>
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
  .landing { max-width: 1480px; margin-inline: auto; }
  /* Hero: copy beside the logo, straight on the page (the logo above the copy on phones). */
  .hero { position: relative; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 580px); align-content: center; align-items: center; gap: 24px 64px;
    min-height: calc(100svh - var(--top-h) - var(--rail-gap)); padding-block: 48px 96px; }
  /* The way down: centred at the hero's foot, a slow nudge while it waits (none under reduced motion). */
  .cue { position: absolute; left: 50%; bottom: 24px; translate: -50% 0; display: grid; place-items: center; width: 44px; height: 44px;
    border-radius: 50%; color: var(--dim); transition: color var(--fast); animation: cue 2.4s var(--ease) infinite; }
  .cue:active { opacity: .6; }
  @media (hover: hover) and (pointer: fine) { .cue:hover { color: var(--text); } }
  @keyframes cue { 0%, 60%, 100% { transform: translateY(0); } 30% { transform: translateY(6px); } }
  @media (prefers-reduced-motion: reduce) { .cue { animation: none; } }
  :global(html[data-motion='reduce']) .cue { animation: none; }
  .hero h1 { font-size: clamp(30px, 4.6vw, 76px); line-height: 1.1; max-width: 12ch; }
  .hero-lead { margin: 20px 0 0; font-size: clamp(18px, 1.35vw, 22px); line-height: 1.5; color: var(--muted); max-width: 42ch; }
  .actions { margin-top: 28px; }
  .actions .btn { height: 44px; }
  /* The logo carries the page's one glow, so the call to action stays flat. */
  .flat, .flat:hover { box-shadow: none; }
  .art { position: relative; width: 100%; justify-self: end; }
  /* The cards around the logo: small floating UI pieces (popover surface, hairline, pop shadow). */
  .float { position: absolute; z-index: 1; display: inline-flex; align-items: center; gap: 8px; height: 42px; padding: 0 14px;
    border: 1px solid var(--border-strong); border-radius: var(--radius-btn); background: var(--elevated); box-shadow: var(--shadow-pop);
    font-size: var(--t-ui); font-weight: 600; color: var(--text); white-space: nowrap; pointer-events: none;
    animation: drift 7s var(--ease) infinite alternate; }
  .name { top: 10%; left: -4%; }
  .added { right: -2%; bottom: 20%; animation-delay: -2.4s; animation-duration: 8s; }
  .platforms { left: 4%; bottom: 6%; gap: 6px; color: var(--muted); animation-delay: -4.6s; animation-duration: 9s; }
  .platforms :global(svg:nth-of-type(1)) { color: var(--twitch); }
  .platforms :global(svg:nth-of-type(2)) { color: var(--kick); }
  .platforms span { margin-left: 2px; }
  .badge { width: 18px; height: 18px; border-radius: 3px; background: linear-gradient(135deg, var(--cyan), var(--purple)); }
  .painted { background: linear-gradient(90deg, var(--cyan), var(--purple)); -webkit-background-clip: text; background-clip: text; color: transparent; }
  .ok { display: inline-grid; place-items: center; width: 20px; height: 20px; border-radius: 50%; background: var(--green); color: var(--bg); }
  @keyframes drift { from { transform: translateY(-5px); } to { transform: translateY(5px); } }
  @media (prefers-reduced-motion: reduce) { .float { animation: none; } }
  :global(html[data-motion='reduce']) .float { animation: none; }
  @media (forced-colors: active) { .painted { color: CanvasText; background: none; } }
  /* Only where the logo has room beside the copy. */
  @media (max-width: 1099.98px) { .float { display: none; } }
  @media (min-width: 1440px) { .hero { grid-template-columns: minmax(0, 1fr) minmax(0, 660px); } }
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
  @media (hover: hover) and (pointer: fine) { .quiet:hover { color: var(--text); } }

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
