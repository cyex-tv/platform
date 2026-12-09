<script lang="ts">
  // Page tabs that are links (each its own address, so the URL holds the tab): words on a hairline,
  // the current one bold, never a bar or a fill (owner rule). The profile's section tabs; the
  // /me pages use the same row. Arrow keys move between them; the row scrolls sideways on a phone.
  // A tab with an `icon` leads with it: icon and words, the row scrolling sideways on a phone; in a
  // row too narrow for every label (not a phone) only the current tab keeps its words and the rest
  // turn into a tooltip. Whether the labelled row fits is measured, so a wide row keeps its words.
  //   <LinkTabs label="lumen_fox's profile" items={[{ href, label, icon, count, current }]} />
  import { untrack } from 'svelte';
  import Icon, { type IconName } from '$lib/components/Icon.svelte';
  import { arrowNav } from '$lib/shell/rail';

  type Tab = { href: string; label: string; name?: string; icon?: IconName; count?: string | number; current?: boolean };
  let { label, items }: { label: string; items: Tab[] } = $props();

  // On a phone the row scrolls: keep the current tab in view (the owner's Account and Editors sit
  // at its end). Only the row scrolls sideways, never the page.
  let row = $state<HTMLElement>();
  $effect(() => {
    const at = items.findIndex((t) => t.current);
    const el = row;
    if (!el || at < 0) return;
    const a = el.children[at] as HTMLElement | undefined;
    if (!a || el.scrollWidth <= el.clientWidth) return;
    // The row only, never the page: scrollIntoView could move the window too.
    const left = a.offsetLeft - el.offsetLeft;
    if (left < el.scrollLeft || left + a.offsetWidth > el.scrollLeft + el.clientWidth) el.scrollLeft = Math.max(0, left - 16);
    // Untracked: the fades change as the reader scrolls, and that must not pull the row back.
    untrack(edges);
  });

  // Edge fades: a soft mask on a side only while the row can scroll further that way.
  let more = $state({ start: false, end: false });
  function edges() {
    const el = row;
    if (!el) return;
    const start = el.scrollLeft > 1;
    const end = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
    if (start !== more.start || end !== more.end) more = { start, end };
  }

  // Fit: with every label shown, does the row overflow? Measured in one go (labelled, read, then
  // compact only if it overflows), so no frame is painted in between and the switch depends on the
  // words' real width, not a fixed breakpoint. Before this runs (server render, first paint) the
  // CSS falls back to a container width; the label widths don't depend on which tab is current.
  let fitted = $state<'full' | 'compact'>();
  function fit() {
    if (!row) return;
    row.dataset.fit = 'full';
    fitted = row.scrollWidth > row.clientWidth ? 'compact' : 'full';
    row.dataset.fit = fitted;
    edges();
  }
  $effect(() => {
    void items;
    const el = row;
    if (!el) return;
    fit();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  });

  // Icon-only tabs (a phone) name themselves in a tooltip. It sits outside the scrolling row, so the
  // row never clips it; shown on hover (after the tooltip delay) and at once on keyboard focus.
  let tip = $state<{ text: string; x: number; y: number } | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  function showTip(ev: Event) {
    clearTimeout(timer);
    const a = (ev.target as Element | null)?.closest?.('a.icon');
    // Only a tab whose words are hidden (a phone, or a narrow row) needs the tooltip.
    const words = a instanceof HTMLElement ? a.querySelector('.tl') : null;
    if (!(a instanceof HTMLElement) || !words || getComputedStyle(words).display !== 'none') return (tip = null);
    const r = a.getBoundingClientRect();
    const text = a.dataset.tip ?? '';
    const put = () => (tip = { text, x: Math.min(Math.max(r.left + r.width / 2, 40), document.documentElement.clientWidth - 40), y: r.bottom + 6 });
    if (ev.type === 'focusin') put();
    else timer = setTimeout(put, 300);
  }
  function hideTip() {
    clearTimeout(timer);
    tip = null;
  }
</script>

<div class="row">
<nav class="tabs" aria-label={label} use:arrowNav={'horizontal'} bind:this={row} data-fit={fitted} class:fade-start={more.start} class:fade-end={more.end} onscroll={edges} onpointerover={showTip} onfocusin={showTip} onpointerout={hideTip} onfocusout={hideTip}>
  {#each items as t (t.href)}
    <a href={t.href} class:icon={!!t.icon} data-tip={t.name ?? t.label} aria-current={t.current ? 'page' : undefined} aria-label={t.icon ? (t.count !== undefined ? `${t.name ?? t.label}, ${t.count}` : (t.name ?? t.label)) : undefined}>
      {#if t.icon}<Icon name={t.icon} size={18} />{/if}
      <span class="tl" data-t={t.label} aria-hidden={t.icon ? 'true' : undefined}>{t.label}</span>{#if t.count !== undefined}<span class="n" aria-hidden={t.icon ? 'true' : undefined}>{t.count}</span>{/if}
    </a>
  {/each}
</nav>
</div>
{#if tip}<span class="tip" aria-hidden="true" style:left="{tip.x}px" style:top="{tip.y}px">{tip.text}</span>{/if}

<style>
  /* The row is a size container: until the fit is measured, a narrow row keeps only the current
     tab's words; then data-fit (set from the real label widths) decides. */
  .row { container-type: inline-size; }
  .tabs { display: flex; gap: 4px; overflow-x: auto; scrollbar-width: none; border-bottom: 1px solid var(--border); margin-inline: -10px; }
  .tabs.fade-start { mask-image: linear-gradient(to right, transparent, #000 24px); }
  .tabs.fade-end { mask-image: linear-gradient(to left, transparent, #000 24px); }
  .tabs.fade-start.fade-end { mask-image: linear-gradient(to right, transparent, #000 24px, #000 calc(100% - 24px), transparent); }
  .tabs a { position: relative; flex: none; display: inline-flex; align-items: center; gap: 6px; height: 44px; padding: 0 10px; color: var(--muted);
    font-size: var(--t-ui); font-weight: 500; white-space: nowrap; text-decoration: none; transition: color var(--fast); }
  .tabs a[aria-current='page'] { color: var(--text); font-weight: 700; }
  .tabs a:focus-visible { outline-offset: -2px; }
  /* The bold width is reserved, so the row never shifts when the current tab changes. */
  .tl { display: inline-grid; }
  .tl::after { content: attr(data-t); font-weight: 700; height: 0; overflow: hidden; visibility: hidden; user-select: none; }
  .n { font-size: var(--t-small); color: var(--dim); font-weight: 500; font-variant-numeric: tabular-nums; }
  @media (hover: hover) { .tabs a:hover { color: var(--text); } }
  /* Each tab already has 10px of padding each side; on a phone the extra gap only made the row a few
     pixels wider than the screen, so it scrolled sideways by 2px with nothing to reach. */
  @media (max-width: 719.98px) { .tabs { gap: 0; } }

  @media (min-width: 720px) {
    @container (max-width: 1000px) {
      .tabs:not([data-fit]) a.icon:not([aria-current='page']) { justify-content: center; min-width: 40px; padding: 0 6px; }
      .tabs:not([data-fit]) a.icon:not([aria-current='page']) .tl, .tabs:not([data-fit]) a.icon:not([aria-current='page']) .n { display: none; }
    }
    .tabs[data-fit='compact'] a.icon:not([aria-current='page']) { justify-content: center; min-width: 40px; padding: 0 6px; }
    .tabs[data-fit='compact'] a.icon:not([aria-current='page']) .tl, .tabs[data-fit='compact'] a.icon:not([aria-current='page']) .n { display: none; }
  }
  /* Icon tabs: icon first, then the words. On a phone the row keeps every label and scrolls sideways
     (the current tab is brought into view), so no tab is an unlabelled icon. */
  @media (max-width: 719.98px) {
    .tabs a.icon, .tabs a.icon:not([aria-current='page']) { justify-content: flex-start; min-width: 44px; padding: 0 10px; }
    .tabs a.icon .tl, .tabs a.icon:not([aria-current='page']) .tl { display: inline-grid; }
    .tabs a.icon .n, .tabs a.icon:not([aria-current='page']) .n { display: inline; }
  }
  .tip { position: fixed; z-index: var(--z-tip); transform: translateX(-50%); padding: 5px 8px; border-radius: var(--radius-btn);
    background: var(--text); color: var(--bg); font-size: var(--t-fine); font-weight: 500; line-height: 1.2; white-space: nowrap; pointer-events: none; }
</style>
