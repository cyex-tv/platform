<script lang="ts">
  // "Mix with yours" in the item pop-up: the badges and paints you own, and every name font, to see the
  // item together with them. Fonts can be tried by everyone; wearing one is for subscribers, which a line
  // says to anyone who isn't one. Signed out there are only the fonts (`meId` null). Trying something on changes nothing: what you wear stays what you picked in Cosmetics.
  // One kind at a time (Paints, Badges, Fonts), "None" first, a name filter once there are many. What the
  // item itself holds is left out: that is picked in "What's inside".
  import { onDestroy, tick, untrack } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import RetryNote from '$lib/components/RetryNote.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { badgeMatches, badgeName } from '$lib/cosmetics/site-name.svelte';
  import { fontFits } from '$lib/cosmetics/name-font.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { loadCatalog, loadOwned, type Badge, type NameFont, type Owned, type Paint } from '$lib/cosmetics/store.svelte';
  import { clean } from '$lib/format';
  import { session } from '$lib/tool/session.svelte';
  import ItemThumb from './ItemThumb.svelte';

  type Props = {
    meId: string | null;
    /** The name the fonts are shown on. */
    name: string;
    item: { badges: readonly Badge[]; paints: readonly Paint[] };
    badge: Badge | null;
    paint: Paint | null;
    font: string | null;
    onbadge: (b: Badge | null) => void;
    onpaint: (p: Paint | null) => void;
    onfont: (id: string | null) => void;
  };
  let { meId, name, item, badge, paint, font, onbadge, onpaint, onfont }: Props = $props();

  /** From this many of a kind on there is a filter. */
  const MANY = 18;

  let owned = $state.raw<Owned | null>(null);
  let failed = $state(false);
  function load() {
    failed = false;
    const id = meId;
    if (!id) return;
    loadOwned(id, true).then(
      (o) => id === meId && (owned = o),
      () => id === meId && (failed = true),
    );
  }
  $effect(() => {
    void meId;
    untrack(load);
  });

  // What goes with the item first: paints for a badge, badges for a paint.
  type Kind = 'paint' | 'badge' | 'font';
  let kind = $state<Kind>(untrack(() => (!meId ? 'font' : item.paints.length && !item.badges.length ? 'badge' : 'paint')));
  let fonts = $state.raw<NameFont[] | null>(null);
  let fontsFailed = $state(false);
  function loadFonts() {
    fontsFailed = false;
    loadCatalog().then((c) => (fonts = c.fonts), () => (fontsFailed = true));
  }
  // The fonts' files are only asked for once someone looks at them.
  $effect(() => {
    if (kind === 'font') untrack(() => fonts || loadFonts());
  });
  const subscribed = $derived(!!meId && !!session.me?.subscribed);
  const plans = $derived(meId ? '/me/subscription' : `/signin?back=${encodeURIComponent('/me/subscription')}`);
  // The fonts hold letters, numbers and _ only: a name with anything else is shown on a made-up one.
  const shown = $derived(fontFits(clean(name)) ? clean(name) : 'lumen_fox');
  let find = $state('');
  const q = $derived(find.trim().toLowerCase());
  const paints = $derived((owned?.paints ?? []).filter((p) => !item.paints.some((x) => x.id === p.id)));
  const badges = $derived((owned?.badges ?? []).filter((b) => !item.badges.some((x) => x.id === b.id)));
  // The list takes all the room the pop-up has left, and its rows stretch or shrink a little to fill it exactly,
  // so none is ever cut off half way (`ROW`: a tile and the gap under it, in px; the list's own edge is one gap).
  const ROW = 52;
  const GAP = 4;
  let room = $state(0);
  const row = $derived(room >= ROW ? room / Math.round(room / ROW) - GAP : ROW - GAP);
  const many = $derived((kind === 'paint' ? paints : badges).length > MANY);
  const rows = $derived(
    kind === 'paint'
      ? paints.filter((p) => !many || !q || p.name.toLowerCase().includes(q)).map((p) => ({ id: p.id, name: p.name, badge: null, paint: p as Paint | null }))
      : badges.filter((b) => !many || !q || badgeMatches(b, q)).map((b) => ({ id: b.id, name: badgeName(b), badge: b as Badge | null, paint: null })),
  );
  const on = $derived(kind === 'paint' ? (paint?.id ?? null) : (badge?.id ?? null));
  const word = $derived(kind === 'paint' ? 'paint' : 'badge');
  function pick(r: (typeof rows)[number] | null) {
    if (kind === 'paint') onpaint(r?.paint ?? null);
    else onbadge(r?.badge ?? null);
  }
  // The name of the tile under the mouse or the keyboard's focus. One for the whole list, outside of it:
  // the list scrolls and would cut it off. The first waits a moment, the next ones show at once.
  let mix = $state<HTMLElement>();
  let tipEl = $state<HTMLElement>();
  let tip = $state.raw<{ text: string; x: number; y: number } | null>(null);
  let wait: ReturnType<typeof setTimeout> | undefined;
  let hidden = 0;
  onDestroy(() => clearTimeout(wait));
  const tileOf = (e: Event) => (e.target as Element).closest<HTMLElement>('.tile');
  async function show(tile: HTMLElement) {
    if (!mix || !tile.isConnected) return;
    const [t, m] = [tile.getBoundingClientRect(), mix.getBoundingClientRect()];
    const mid = t.left + t.width / 2 - m.left;
    tip = { text: tile.getAttribute('aria-label') ?? '', x: mid, y: t.top - m.top };
    await tick();
    const half = (tipEl?.offsetWidth ?? 0) / 2;
    if (tip) tip = { ...tip, x: Math.max(half, Math.min(mid, m.width - half)) };
  }
  function hide() {
    clearTimeout(wait);
    if (tip) hidden = performance.now();
    tip = null;
  }
  const over = (e: PointerEvent) => {
    if (e.pointerType === 'touch') return;
    const tile = tileOf(e);
    const warm = !!tip || performance.now() - hidden < 500;
    hide();
    if (tile) wait = setTimeout(() => void show(tile), warm ? 0 : 400);
  };
  const focus = (e: FocusEvent) => {
    const tile = tileOf(e);
    if (tile?.matches(':focus-visible')) void show(tile);
  };
  function turn(v: Kind) {
    hide();
    kind = v;
    find = '';
  }
</script>

<section class="mix" bind:this={mix} aria-labelledby="shop-mix-h">
  <div class="hd">
    <h3 id="shop-mix-h">{meId ? 'Mix with yours' : 'Mix with a font'}</h3>
    <Segmented label="What to mix in" size="s" value={kind} onchange={turn} options={[...(meId ? [{ value: 'paint' as const, label: 'Paints' }, { value: 'badge' as const, label: 'Badges' }] : []), { value: 'font' as const, label: 'Fonts' }]} />
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="box" onpointerover={over} onpointerleave={hide} onfocusin={focus} onfocusout={hide} onscrollcapture={hide}>
    {#if kind === 'font'}
      {#if !subscribed}<p class="subs"><Icon name="sparkles" size={14} /><span>Name fonts are for active subscribers. <a href={plans}>See the subscription</a></span></p>{/if}
      {#if fontsFailed}
        <div class="say"><RetryNote onretry={loadFonts}>Couldn’t load the fonts.</RetryNote></div>
      {:else if !fonts}
        <p class="say" role="status">Loading the fonts…</p>
      {:else}
        <div class="list" bind:clientHeight={room} style:--row="{row}px"><ul class="fonts" aria-label="Name fonts">
          <li><button class="tile" type="button" aria-pressed={font === null} aria-label="Normal font" onclick={() => onfont(null)}><bdi>{shown}</bdi></button></li>
          {#each fonts as f (f.id)}
            <li><button class="tile" type="button" aria-pressed={font === f.id} aria-label={clean(f.name)} onclick={() => onfont(f.id)}><PaintedName name={shown} font={f.id} paint={null} badge={null} /></button></li>
          {/each}
        </ul></div>
        {#if shown !== clean(name)}<p class="none">Name fonts have letters, numbers and _ only, so your name keeps the normal one.</p>{/if}
      {/if}
    {:else if failed}
      <div class="say"><RetryNote onretry={load}>Couldn’t load your cosmetics.</RetryNote></div>
    {:else if !owned}
      <p class="say" role="status">Loading your cosmetics…</p>
    {:else}
      {#if many}
        <label class="find"><span class="sr-only">Search your {word}s</span><Icon name="search" size={14} /><input class="ui-input" type="search" placeholder="Search…" autocomplete="off" bind:value={find} /></label>
      {/if}
      <div class="list" bind:clientHeight={room} style:--row="{row}px"><ul aria-label="Your {word}s">
        <li><button class="tile" type="button" aria-pressed={on === null} aria-label="No {word}" onclick={() => pick(null)}><Icon name="ban" size={18} /></button></li>
        {#each rows as r (r.id)}
          <li><button class="tile" type="button" aria-pressed={on === r.id} aria-label={clean(r.name)} onclick={() => pick(r)}><ItemThumb badges={r.badge ? [r.badge] : []} paints={r.paint ? [r.paint] : []} size={34} /></button></li>
        {/each}
        {#if !rows.length}<li class="none">{q && many ? `No matching ${word}s.` : `You don’t own ${item[kind === 'paint' ? 'paints' : 'badges'].length ? 'another' : 'a'} ${word} yet.`}</li>{/if}
      </ul></div>
    {/if}
  </div>
  {#if tip}<span class="tip" aria-hidden="true" bind:this={tipEl} style:left="{tip.x}px" style:top="{tip.y}px">{tip.text}</span>{/if}
</section>

<style>
  p, h3, ul { margin: 0; }
  /* Takes what the pop-up has left, and never less than two rows: then the pop-up's side scrolls. */
  .mix { position: relative; flex: 1 0 216px; display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .hd { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0 12px; min-height: 36px; }
  h3 { white-space: nowrap; font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  /* Its height never comes from what is in it: filtering, an empty list or another kind moves nothing. */
  .box { flex: 1 1 0; display: flex; flex-direction: column; gap: 8px; min-height: 0; }
  .box > :not(.list) { flex: none; }
  .list { flex: 1 1 0; min-height: 0; }
  .fonts { grid-template-columns: repeat(auto-fill, minmax(132px, 1fr)); }
  .fonts .tile { padding: 0 8px; overflow: hidden; color: var(--text); font-size: 15px; font-weight: 700; }
  .subs { display: flex; gap: 8px; padding: 8px 10px; border-radius: var(--radius-btn); background: var(--accent-dim); font-size: var(--t-small); line-height: 1.4; color: var(--text); }
  .subs :global(svg) { flex: none; margin-top: 3px; color: var(--accent-text); }
  .subs a { color: var(--text); font-weight: 600; text-decoration: underline; text-underline-offset: 2px; }
  /* Scrolling rests on whole rows too. */
  ul { max-height: 100%; list-style: none; padding: 2px; scroll-padding: 2px; scroll-snap-type: y mandatory; display: grid; grid-template-columns: repeat(auto-fill, minmax(48px, 1fr)); align-content: start; gap: 4px; overflow-y: auto; overscroll-behavior: contain; scrollbar-gutter: stable; }
  li { scroll-snap-align: start; }
  li.none { grid-column: 1 / -1; }
  .tile { display: grid; place-items: center; width: 100%; height: var(--row, 48px); padding: 0; border: 1px solid transparent; border-radius: var(--radius-btn); background: none; color: var(--dim); cursor: pointer; transition: background-color var(--fast); }
  .tile[aria-pressed='true'] { background: var(--accent-dim); border-color: var(--accent-border); color: var(--accent-text); }
  .tile:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  /* As an icon button's tooltip (IconButton), over the tile. */
  .tip { position: absolute; z-index: var(--z-tip); translate: -50% calc(-100% - 4px); max-width: 100%; padding: 5px 8px; border-radius: var(--radius-btn); background: var(--text); color: var(--bg);
    font-size: var(--t-fine); font-weight: 500; line-height: 1.2; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; pointer-events: none; }
  .find { position: relative; display: block; }
  .find :global(svg) { position: absolute; left: 10px; top: 50%; translate: 0 -50%; color: var(--muted); pointer-events: none; }
  .find .ui-input { width: 100%; padding-left: 32px; }
  .say, .none { font-size: var(--t-small); color: var(--muted); }
  .none { padding: 2px; }
  /* Stacked, the whole pop-up scrolls: five rows or so. */
  @media (max-width: 899.98px) { .mix { flex-basis: 346px; } }
  @media (hover: hover) { .tile:hover:not([aria-pressed='true']) { background: var(--row-hover); } }
  @media (forced-colors: active) { .tile[aria-pressed='true'] { outline: 2px solid Highlight; outline-offset: -2px; } }
</style>
