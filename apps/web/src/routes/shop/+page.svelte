<script lang="ts">
  // /shop, top to bottom: the title row; the subscription (SubscribeHero: the offer, or for subscribers where
  // theirs stands and the way to manage it); then the offers: a toolbar, the rows staff arranged
  // (ShopRows, ADR 0119) and the items that are in none of them, on a shelf for each kind or in one grid. A
  // kind or another sort from the toolbar shows one grid of all that fits. While the offers start below the
  // window, a button at its bottom takes you to them (ScrollCue). Every item is a ShopTile: press its picture
  // to try it on in a pop-up (ItemDialog), or buy it right there. Every item is drawn on your own name (or a
  // made-up one signed out). Public, signed out too. Gifts go through the one gift dialog (GiftItemDialog).
  // The address holds the state: ?item=<id> is the open item (to share, and to come back to after
  // signing in), ?kind= and ?sort= the toolbar. Paying happens in the payment provider's window; CheckoutStatus
  // shows the wait and the result. The Cart button (title row) opens the cart sheet
  // (CartDialog): items picked with the cart button on a tile or in the item view, paid at once.
  import { goto, invalidateAll } from '$app/navigation';
  import { page } from '$app/state';
  import { gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import RetryNote from '$lib/components/RetryNote.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { GUEST } from '$lib/chatters';
  import { quiet } from '$lib/quiet';
  import { loadOwned } from '$lib/cosmetics/store.svelte';
  import { clean, count } from '$lib/format';
  import type { ShopItemFieldsFragment, ShopStatusQuery } from '$lib/gql/graphql';
  import { HUB_PROGRESS, MY_RECEIVED_GIFTS, MY_SUBSCRIPTION, SHOP_ITEM, SHOP_ITEMS, SHOP_STATUS } from '$lib/queries';
  import { flow, pausedSeen } from '$lib/shop/checkout.svelte';
  import ShopNotice from '$lib/shop/ShopNotice.svelte';
  import { providePaused } from '$lib/shop/status';
  import CheckoutStatus from '$lib/shop/CheckoutStatus.svelte';
  import GiftItemDialog from '$lib/shop/GiftItemDialog.svelte';
  import CartDialog from '$lib/shop/CartDialog.svelte';
  import { bindCart, cart } from '$lib/shop/cart.svelte';
  import ItemDialog from '$lib/shop/ItemDialog.svelte';
  import { arrange } from '$lib/shop/layout';
  import ScrollCue from '$lib/shop/ScrollCue.svelte';
  import ShopRows from '$lib/shop/ShopRows.svelte';
  import ShopTile from '$lib/shop/ShopTile.svelte';
  import { ofKind, SHOP_KINDS, shelvesOf, shopKind, shopSort, sortItems, type ShopKind, type ShopSort } from '$lib/shop/shop';
  import { hasPrice, headline, hubOf, offerOf, offerPrice } from '$lib/subscription/hub';
  import SubscribeHero from '$lib/subscription/SubscribeHero.svelte';
  import { watchAccount } from '$lib/tool/same-account';
  import { session } from '$lib/tool/session.svelte';
  import type { PageProps } from './$types';

  let { data }: PageProps = $props();

  const me = $derived(session.me);
  const name = $derived(clean(me?.identities[0]?.displayName) || GUEST);
  // Signed in as someone else in another tab: the page loads again before anything is bought, but not under an open payment window.
  $effect(() => watchAccount(() => session.me?.id, () => flow.phase === 'paying'));

  // The list the server drew, replaced by one asked with the session once we know who is here
  // (owned flags), and again after a purchase.
  let fresh = $state<ShopItemFieldsFragment[] | null>(null);
  const items = $derived(fresh ?? data.items);

  async function refresh() {
    try {
      fresh = (await gql(SHOP_ITEMS, { all: false })).shopItems;
    } catch {
      // The server's list stays.
    }
  }
  $effect(() => {
    if (me) refresh();
  });

  // Paused by staff, and the shop banner (ADR 0076): from the load, asked again when a checkout
  // was refused as paused. Paused turns every buy control on the page off (context).
  let liveStatus = $state<ShopStatusQuery['shopStatus'] | null>(null);
  const status = $derived(liveStatus ?? data.status);
  const paused = $derived(!!status?.paused);
  providePaused(() => paused);
  $effect(() => {
    if (!pausedSeen.count) return;
    void quiet(
      gql(SHOP_STATUS, {}).then((r) => (liveStatus = r.shopStatus)),
      'shop status',
    );
  });
  // The cart is kept per account on this device; signed out it is the guest's, taken over on sign-in.
  $effect(() => {
    if (session.known) bindCart(me?.id ?? null);
  });
  let cartDialog = $state<CartDialog>();
  $effect(() => {
    if (flow.phase === 'paid' || flow.phase === 'undelivered') refresh();
  });
  // Your look (for the account menu) doesn't change here, but a bought paint should show at once in Cosmetics.
  $effect(() => {
    if (flow.phase === 'paid' && me) loadOwned(me.id, true, true).catch(() => {});
  });

  // The kind filter: only when the shop has more than one kind to tell apart.
  const KIND_LABEL: Record<ShopKind, string> = { all: 'All', paints: 'Paints', badges: 'Badges', bundles: 'Bundles' };
  const kind = $derived(shopKind(page.url.searchParams.get('kind')));
  const kinds = $derived(SHOP_KINDS.map((k) => ({ k, n: items.filter((i) => ofKind(i, k)).length })));
  const filterable = $derived(kinds.filter((x) => x.k !== 'all' && x.n > 0).length > 1);
  // The order (toolbar): the shop's own, cheapest first or newest first; ?sort= holds it.
  const sort = $derived(shopSort(page.url.searchParams.get('sort')));
  const shown = $derived(sortItems(filterable ? items.filter((i) => ofKind(i, kind)) : items, sort));
  // The shop as staff arranged it: the rows, then the rest. Picking a kind or a sort shows one grid of all that fits.
  const arranged = $derived(arrange(data.layout, sortItems(items, 'featured')));
  const asArranged = $derived((!filterable || kind === 'all') && sort === 'featured');
  const shelves = $derived(arranged.layout.rest === 'SHELVES' ? shelvesOf(arranged.rest) : []);
  const SHELF_LINE = { bundles: 'Several pieces for one price.', paints: 'Colour for your name in chat.', badges: 'Shown in front of your name.' };

  // The subscription leads the shop: the offer, or where yours stands. Signed in, which of the two is known
  // a moment after the page is drawn: until then the page waits unseen instead of moving under you.
  const unsure = $derived(!!page.data.signedIn && !session.known);
  const subscribed = $derived(!!me?.subscribed);
  const subTo = (path: string) => (me ? path : `/signin?back=${encodeURIComponent(path)}`);
  let monthly = $state<string | null>(null);
  let standing = $state<string | null>(null);
  $effect(() => {
    if (!me) return;
    const mine = me.id;
    const had = !!me.subscribed;
    monthly = standing = null;
    void quiet(
      Promise.all([gql(MY_SUBSCRIPTION, {}), had ? gql(HUB_PROGRESS, {}) : null, had ? gql(MY_RECEIVED_GIFTS, { limit: 20 }) : null]).then(([{ mySubscription: b }, p, g]) => {
        if (session.me?.id !== mine) return;
        const o = offerOf(b, 'MONTHLY');
        monthly = hasPrice(o) ? offerPrice(o) : null;
        if (!had) return;
        const now = headline(hubOf(b, p?.mySubscriberProgress ?? null, g?.myReceivedGifts ?? []), b);
        standing = `${now.title}. ${now.line}.`;
      }),
      'subscription',
    );
  });
  let offers = $state<HTMLElement>();

  function sortTo(v: ShopSort) {
    const u = new URL(page.url);
    if (v === 'featured') u.searchParams.delete('sort');
    else u.searchParams.set('sort', v);
    goto(u.pathname + u.search, { noScroll: true, keepFocus: true, replaceState: true });
  }
  function kindHref(k: ShopKind) {
    const u = new URL(page.url);
    if (k === 'all') u.searchParams.delete('kind');
    else u.searchParams.set('kind', k);
    u.searchParams.delete('item');
    return u.pathname + u.search;
  }

  // The open item: from the address. A hidden or scheduled item (staff) isn't in the list, so it is asked for.
  const wanted = $derived(page.url.searchParams.get('item'));
  let extra = $state<ShopItemFieldsFragment | null>(null);
  let extraFailed = $state(false);
  const open = $derived(wanted ? (items.find((i) => i.id === wanted) ?? (extra?.id === wanted ? extra : null)) : null);
  $effect(() => {
    const id = wanted;
    if (!id || items.some((i) => i.id === id)) return;
    loadExtra(id);
  });
  function loadExtra(id: string) {
    extraFailed = false;
    void quiet(
      gql(SHOP_ITEM, { id }).then((r) => {
        if (page.url.searchParams.get('item') === id) extra = r.shopItem ?? null;
      }),
      'shop item',
      () => (extraFailed = true),
    );
  }

  function itemHref(id: string | null) {
    const u = new URL(page.url);
    if (id) u.searchParams.set('item', id);
    else u.searchParams.delete('item');
    return u.pathname + u.search;
  }

  const show = (item: ShopItemFieldsFragment) => goto(itemHref(item.id), { noScroll: true, keepFocus: true });
  function closed() {
    if (page.url.searchParams.has('item')) goto(itemHref(null), { noScroll: true, keepFocus: true, replaceState: true });
  }

  const failed = $derived(data.error && !items.length);
</script>

<svelte:head>
  <title>{open ? `${clean(open.name)} · Shop` : 'Shop'} - cyex.tv</title>
  <meta name="description" content="Chat badges and name paints for Twitch and Kick, seen by everyone with the cyex.tv extension." />
  <meta property="og:title" content="Shop" />
</svelte:head>

<div class="wrap shop" class:unsure>
  <header class="head">
    <div class="hcopy">
      <h1 class="title">Shop</h1>
      <p class="line">
        <strong>Paints and badges for Twitch and Kick chat.</strong><br />
        Treat yourself or surprise a friend. Buy one or several at once.
      </p>
    </div>
    <nav class="hlinks" aria-label="Shop">
      <button class="btn btn-s cartb" type="button" aria-haspopup="dialog" aria-label="Cart, {count(cart.lines.length)} {cart.lines.length === 1 ? 'item' : 'items'}" onclick={() => cartDialog?.open()}>
        <Icon name="shopping-bag" size={15} />Cart<span class="cnt" class:some={cart.lines.length > 0}>{count(cart.lines.length)}</span>
      </button>
      <a class="btn btn-s" href="/redeem"><Icon name="ticket" size={15} />Redeem a code</a>
      {#if me}<a class="btn btn-s" href="/me/settings/billing"><Icon name="list" size={15} />Your orders</a>{/if}
    </nav>
  </header>

  <ShopNotice {paused} banner={status?.banner ?? null} closed={data.bannerClosed} />

  <CheckoutStatus />

  <div class="sub">
    {#if subscribed}
      <SubscribeHero title="You’re a subscriber" line={standing ?? 'Thank you for keeping cyex.tv going.'} list>
        <div class="acts">
          <a class="btn btn-primary" href="/me/subscription">Manage subscription</a>
          <a class="btn" href="/me/subscription?give"><Icon name="gift" size={16} />Gift a subscription</a>
        </div>
      </SubscribeHero>
    {:else}
      <SubscribeHero title="Subscribe to cyex.tv" line="More room for your emotes, and badges and paints for your name that grow with your months." list>
        <div class="acts">
          <a class="btn btn-primary" href={subTo('/me/subscription')}>Subscribe</a>
          <a class="btn" href={subTo('/me/subscription?give')}><Icon name="gift" size={16} />Gift a subscription</a>
        </div>
        <p class="fine">{#if monthly}{monthly} a month. Cancel any time.{:else}Cancel any time.{/if}</p>
      </SubscribeHero>
    {/if}
  </div>

  {#if extraFailed && wanted}
    <RetryNote onretry={() => loadExtra(wanted)}>Couldn’t load that item.</RetryNote>
  {/if}

  {#if failed}
    <Problem cause="server" onretry={() => invalidateAll()} />
  {:else if !items.length}
    <State title="No items available right now">
      New items will appear here when they’re available. Have a code?
      {#snippet actions()}<a class="btn btn-s" href="/redeem">Redeem a code</a>{/snippet}
    </State>
  {:else}
    <section class="offers" aria-label="Offers" tabindex="-1" bind:this={offers}>
    <!-- The slim toolbar: kinds (links, the URL holds them) on the left, the order on the right. -->
    <div class="bar">
      {#if filterable}
        <nav class="kinds" aria-label="Categories">
          {#each kinds as x (x.k)}
            {#if x.k === 'all' || x.n}
              <a href={kindHref(x.k)} aria-current={kind === x.k ? 'page' : undefined} data-sveltekit-noscroll data-sveltekit-keepfocus>
                <span class="tick" aria-hidden="true">{#if kind === x.k}<Icon name="check" size={13} stroke={2.6} />{/if}</span><span class="tl" data-t={KIND_LABEL[x.k]}>{KIND_LABEL[x.k]}</span><span class="n">{count(x.n)}</span>
              </a>
            {/if}
          {/each}
        </nav>
      {:else}
        <p class="total"><span class="n">{count(items.length)}</span> {items.length === 1 ? 'item' : 'items'}</p>
      {/if}
      <div class="sort">
        <Segmented label="Sort by" size="s" compact value={sort} onchange={sortTo}
          options={[{ value: 'featured', label: 'Featured', icon: 'star' }, { value: 'price', label: 'Price', icon: 'tag' }, { value: 'new', label: 'New', icon: 'sparkles' }]} />
      </div>
    </div>
    {#if asArranged}
      <ShopRows layout={arranged.layout} {items} {name} signedIn={!!me} onopen={show} />
      {#each shelves as s (s.kind)}
        <section class="shelf" aria-labelledby="shelf-{s.kind}">
          <div class="hd"><h2 id="shelf-{s.kind}">{KIND_LABEL[s.kind]}</h2><p>{SHELF_LINE[s.kind]}</p></div>
          <ul class="sheet {s.kind}">
            {#each s.items as item (item.id)}<li><ShopTile {item} {name} signedIn={!!me} onopen={show} /></li>{/each}
          </ul>
        </section>
      {:else}
        {#if arranged.rest.length}
          <ul class="sheet" class:next={arranged.layout.rows.length > 0} aria-label="More items">
            {#each arranged.rest as item (item.id)}<li><ShopTile {item} {name} signedIn={!!me} onopen={show} /></li>{/each}
          </ul>
        {/if}
      {/each}
    {:else if shown.length}
      <ul class="sheet" aria-label="Shop items">
        {#each shown as item (item.id)}
          <li><ShopTile {item} {name} signedIn={!!me} onopen={show} /></li>
        {/each}
      </ul>
    {:else}
      <State title="No {KIND_LABEL[kind].toLowerCase()} available right now">
        {#snippet actions()}<a class="btn btn-s" href={kindHref('all')}>Show all</a>{/snippet}
      </State>
    {/if}
    </section>
    <ScrollCue to={offers} label="See the offers" />
  {/if}

  <ul class="info" aria-label="Good to know">
    <li><Icon name="message-square" size={18} /><b>Seen in chat</b><span>On Twitch and Kick, by everyone with the cyex.tv extension or cyex deck.</span></li>
    <li><Icon name="gift" size={18} /><a href={subTo('/me/subscription?give')}>Gift a subscription</a><span>A month or a year, for anyone on cyex.tv.</span></li>
    <li><Icon name="ticket" size={18} /><a href="/redeem">Redeem a code</a><span>From a giveaway or an event.</span></li>
    <li><Icon name="scroll" size={18} /><a href="/help/what-are-cosmetics">About badges and paints</a><span>What they are and how to wear them.</span></li>
  </ul>
</div>

<ItemDialog item={open} {name} signedIn={!!me} onclose={closed} />
<GiftItemDialog meId={me?.id ?? null} />
<CartDialog bind:this={cartDialog} {items} loaded={!failed} signedIn={!!me} onrefresh={refresh} />

<style>
  p { margin: 0; }
  .shop { padding-bottom: 48px; }
  .unsure { visibility: hidden; }
  /* The title row: the title and its line on the left, the ways to a code and your orders on the right. */
  .head { display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; gap: 12px 24px; margin: var(--rail-gap) 0 20px; }
  .hcopy { display: grid; gap: 6px; min-width: 0; }
  .title { margin: 0; font-size: var(--t-h2-band); font-weight: 600; line-height: 1.05; letter-spacing: -.035em; }
  .line { max-width: 52ch; font-size: var(--t-ui); line-height: 1.55; color: var(--muted); text-wrap: pretty; }
  .hlinks { display: flex; flex-wrap: wrap; gap: 8px; }
  .hlinks .btn :global(svg) { color: var(--muted); }
  /* The count sits in a box of its own width (two digits), so it changing never moves the buttons. */
  .cnt { display: inline-block; min-width: 2ch; padding: 0 4px; border-radius: var(--radius-sm, 3px); text-align: center; font-family: var(--font-mono); font-size: var(--t-fine); font-weight: 600;
    font-variant-numeric: tabular-nums; color: var(--dim); }
  .cnt.some { background: var(--accent); color: var(--accent-ink); }

  .sub { margin-bottom: 24px; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; }
  .acts .btn:not(.btn-primary) :global(svg) { color: var(--muted); }
  .fine { min-height: 1.5em; margin-top: 12px; font-size: var(--t-small); line-height: 1.5; color: var(--muted); }

  /* Where the scroll button goes: the window's header stays clear of it. */
  .offers { scroll-margin-top: 84px; }
  .offers:focus { outline: none; }
  /* The toolbar: one line over the items. */
  .bar { margin-bottom: 16px; background: var(--surface); padding: 0 12px; border-radius: var(--radius-card); display: flex; flex-wrap: wrap; align-items: center; gap: 0 12px; min-height: 48px; border: 1px solid var(--border); }
  .kinds { display: flex; align-items: center; gap: 2px; min-width: 0; overflow-x: auto; scrollbar-width: none; }
  .kinds a { flex: none; display: inline-flex; align-items: center; gap: 4px; height: 44px; padding: 0 10px 0 4px; color: var(--muted);
    font-size: var(--t-small); font-weight: 500; white-space: nowrap; transition: color var(--fast); }
  .kinds a:first-child { padding-left: 0; }
  .kinds a[aria-current='page'] { color: var(--text); font-weight: 700; }
  .kinds a:focus-visible { outline-offset: -2px; }
  .tick { display: inline-flex; width: 14px; color: var(--accent-text); }
  .tl { display: inline-grid; }
  .tl::after { content: attr(data-t); font-weight: 700; height: 0; overflow: hidden; visibility: hidden; user-select: none; }
  .n { font-family: var(--font-mono); font-size: var(--t-fine); color: var(--dim); font-weight: 500; font-variant-numeric: tabular-nums; }
  .total { font-size: var(--t-small); color: var(--muted); }
  .sort { margin-left: auto; flex: none; }

  /* A shelf per kind, each as wide as its items suit. */
  .shelf { padding-top: 48px; }
  .hd { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 12px; margin-bottom: 16px; }
  .hd h2 { margin: 0; font-size: 26px; font-weight: 600; line-height: 1.2; letter-spacing: -.03em; }
  .hd p { font-size: var(--t-ui); color: var(--muted); }
  .sheet { list-style: none; margin: 16px 0 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(min(var(--min, 300px), 100%), 1fr)); gap: 12px; }
  .hd + .sheet { margin-top: 0; }
  .sheet.next { margin-top: 12px; }
  .sheet li { display: grid; min-width: 0; }
  .sheet.bundles { --min: 380px; --pic: 250px; }
  .sheet.paints { --min: 460px; }
  .sheet.badges { --min: 260px; }

  /* Four to a shelf stand in one row, or two and two: never three and one alone. */
  @media (min-width: 640px) { .sheet.bundles:has(> :nth-child(4):last-child) { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1100px) { .sheet.bundles:has(> :nth-child(4):last-child) { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .info { list-style: none; margin: 64px 0 0; padding: 0; display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); border-block: 1px solid var(--border); }
  .info li { display: grid; grid-template-columns: 18px minmax(0, 1fr); align-content: start; gap: 2px 12px; padding: 22px 20px; border-left: 1px solid var(--border); font-size: var(--t-ui); line-height: 1.45; }
  .info li:first-child { padding-left: 0; border-left: 0; }
  .info li > :global(svg) { grid-row: 1 / span 2; margin-top: 2px; color: var(--muted); }
  .info b { font-weight: 600; }
  .info a { justify-self: start; color: var(--text); font-weight: 600; text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; }
  .info span { font-size: var(--t-small); color: var(--muted); }

  @media (hover: hover) {
    .kinds a:hover { color: var(--text); }
  }

  @media (max-width: 1099.98px) {
    .info { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .info li { padding: 16px 16px 16px 0; border-left: 0; }
  }
  @media (max-width: 639.98px) { .info { grid-template-columns: minmax(0, 1fr); } .info li { padding: 12px 0; } .shelf { padding-top: 36px; } }
</style>
