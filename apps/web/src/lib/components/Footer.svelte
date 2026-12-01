<script lang="ts">
  // The one footer, on every route: slim, in the full-width wrapper. Two rows: the mark and the
  // places people go (browse, download, shop, help, developers, changelog), then the small print:
  // the non-affiliation note and the year on the left, the policy links and the source on the
  // right. Phones: each row wraps, the small print under the places. It never changes with the
  // session or the route. `slim` (the docs at /developers, from the page's load) also drops the
  // gap above it, so a long page ends where its content does instead of running into the footer.
  import Mark from './Mark.svelte';

  let { slim = false }: { slim?: boolean } = $props();
  const year = new Date().getFullYear();

  const places = [
    { href: '/search', label: 'Browse emotes' },
    { href: '/download', label: 'Download' },
    { href: '/shop', label: 'Shop' },
    { href: '/help', label: 'Help' },
    { href: '/developers', label: 'Developers' },
    { href: '/changelog', label: 'Changelog' },
  ];
  const fine = [
    { href: '/guidelines', label: 'Guidelines' },
    { href: '/terms', label: 'Terms' },
    { href: '/privacy', label: 'Privacy' },
    { href: '/takedowns', label: 'Takedowns' },
    { href: 'https://github.com/cyex-tv/platform', label: 'Source' },
  ];
</script>

<footer class="footer" class:slim>
  <div class="wrap">
    <div class="row">
      <a class="brand" href="/"><Mark size={16} /><span>cyex.tv</span></a>
      <nav class="places" aria-label="Footer">
        {#each places as l (l.href)}<a href={l.href}>{l.label}</a>{/each}
      </nav>
    </div>
    <div class="base">
      <p class="note"><span>© {year} cyex</span><span>Not affiliated with, endorsed by, or sponsored by Twitch or Kick.</span></p>
      <nav class="fine" aria-label="Policies">
        {#each fine as l (l.href)}<a href={l.href}>{l.label}</a>{/each}
      </nav>
    </div>
  </div>
</footer>

<style>
  .footer { flex: none; margin-top: var(--footer-gap); border-top: 1px solid var(--border);
    padding-bottom: env(safe-area-inset-bottom, 0px); font-size: var(--t-fine); color: var(--muted); }
  .slim { margin-top: 0; }
  .row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 32px; padding-top: 16px; }
  .brand { display: inline-flex; align-items: center; gap: 8px; min-height: 40px; font-size: var(--t-small); font-weight: 600;
    letter-spacing: -.01em; color: var(--text); }
  nav { display: flex; flex-wrap: wrap; }
  .places { gap: 0 24px; }
  nav a { display: inline-flex; align-items: center; min-height: 40px; color: var(--muted); transition: color var(--fast); }
  nav a:active { opacity: .6; transition: none; }
  .base { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 32px;
    margin-top: 8px; padding: 8px 0 20px; border-top: 1px solid var(--border); color: var(--dim); }
  .note { display: flex; flex-wrap: wrap; gap: 2px 16px; margin: 0; }
  .fine { gap: 0 18px; }
  .fine a { min-height: 32px; color: var(--dim); }
  @media (hover: hover) and (pointer: fine) { nav a:hover, .fine a:hover { color: var(--text); } }
  /* Touch: 44px to hit; short words get their width from a hit area that reaches into the gap. */
  @media (hover: none) and (pointer: coarse) { .brand, nav a, .fine a { min-height: 44px; } nav a { position: relative; } nav a::after { content: ''; position: absolute; inset: 0 -8px; } }
  @media (max-width: 719.98px) { .places { gap: 0 18px; } .row, .base { gap: 0; } .base { flex-direction: column-reverse; align-items: flex-start; } }
</style>
