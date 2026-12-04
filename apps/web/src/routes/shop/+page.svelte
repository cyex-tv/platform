<script lang="ts">
  import { media, PANEL } from '$lib/media.svelte';
  // /shop, in the Inspector shape (like a profile): the page head, a kind filter and the grid of
  // items on the left; on the right a panel that shows how buying works until an item is open,
  // then that item in full (ItemBuy: on your own name, what it holds, buy it or give it). Each item
  // is drawn on your own name (or a made-up one signed out) in a contact sheet, under a one-line
  // toolbar (kinds, order). Public, signed out too.
  // The address holds the state: ?item=<id> is the open item (to share, and to come back to after
  // signing in), ?kind= the filter. Under 1100px there is no panel: the item opens in a dialog and
  // the "how it works" panel follows the grid. Paying happens in the payment provider's window; CheckoutStatus
  // shows the wait and the result above the grid.
  import { tick } from 'svelte';
  import { goto, invalidateAll } from '$app/navigation';
  import { page } from '$app/state';
  import { gql } from '$lib/api';
  import FactList from '$lib/components/FactList.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import LinkRows from '$lib/components/LinkRows.svelte';
  import PanelBlock from '$lib/components/PanelBlock.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import RetryNote from '$lib/components/RetryNote.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { quiet } from '$lib/quiet';
  import { loadOwned } from '$lib/cosmetics/store.svelte';
  import { clean, count } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { SHOP_ITEM, SHOP_ITEMS } from '$lib/queries';
  import { flow } from '$lib/shop/checkout.svelte';
  import CheckoutStatus from '$lib/shop/CheckoutStatus.svelte';
  import ItemBuy from '$lib/shop/ItemBuy.svelte';
  import ItemCard from '$lib/shop/ItemCard.svelte';
  import ItemDialog from '$lib/shop/ItemDialog.svelte';
  import { ofKind, SHOP_KINDS, shopKind, shopSort, sortItems, type ShopKind, type ShopSort } from '$lib/shop/shop';
  import { session } from '$lib/tool/session.svelte';
  import type { PageProps } from './$types';

  let { data }: PageProps = $props();

  const me = $derived(session.me);
  const name = $derived(clean(me?.identities[0]?.displayName) || 'lumen_fox');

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
  $effect(() => {
    if (flow.phase === 'paid') refresh();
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
  let giftFirst = $state(false);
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

  // Wide windows show the item in the right panel; narrow ones in a dialog.
  const wide = $derived(media(PANEL).matches);

  let buyPanel = $state<ItemBuy>();
  let panel = $state<HTMLElement>();
  // Where focus goes back to when the panel closes: the card the item was opened from.
  let from: string | null = null;

  function itemHref(id: string | null) {
    const u = new URL(page.url);
    if (id) u.searchParams.set('item', id);
    else u.searchParams.delete('item');
    return u.pathname + u.search;
  }

  async function show(item: ShopItemFieldsFragment, gift: boolean) {
    giftFirst = gift;
    from = item.id;
    await goto(itemHref(item.id), { noScroll: true, keepFocus: true });
    if (!wide) return;
    await tick();
    panel?.scrollTo({ top: 0 });
    buyPanel?.focusStart();
  }
  function closed() {
    if (page.url.searchParams.has('item')) goto(itemHref(null), { noScroll: true, keepFocus: true, replaceState: true });
  }
  async function closePanel() {
    const back = from ?? wanted;
    closed();
    await tick();
    if (back) document.querySelector<HTMLElement>(`a[data-item="${CSS.escape(back)}"]`)?.focus();
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !wide || !open || e.defaultPrevented) return;
    // Escape inside a field of the panel or anywhere on the page closes the panel (no menu is open here).
    e.preventDefault();
    closePanel();
  }

  const failed = $derived(data.error && !items.length);
  const panelItem = $derived(wide ? open : null);
</script>

<svelte:window {onkeydown} />

<svelte:head>
  <title>{open ? `${clean(open.name)} · Shop` : 'Shop'} - cyex.tv</title>
  <meta name="description" content="Chat badges and name paints for Twitch and Kick, seen by everyone with the cyex.tv extension." />
  <meta property="og:title" content="Shop" />
</svelte:head>

{#snippet about()}
  <PanelBlock title="How it works">
    <FactList
      items={[
        { label: 'Visible', value: 'In Twitch and Kick chat for everyone with the extension' },
        { label: 'Payments', value: 'Polar' },
        { label: 'Delivery', value: 'Right after payment is confirmed' },
        { label: 'Gifts', value: 'Available for any Twitch or Kick account that has signed in to cyex.tv' },
      ]}
    />
  </PanelBlock>
  <PanelBlock title="More">
    <LinkRows
      items={[
        { href: '/redeem', label: 'Redeem a code', icon: 'ticket' },
        me
          ? { href: '/me/settings/billing', label: 'Your orders', icon: 'list' }
          : { href: `/signin?back=${encodeURIComponent('/shop')}`, label: 'Sign in to preview with your name', icon: 'enter' },
        { href: '/help#what-are-cosmetics', label: 'About badges and paints', icon: 'scroll' },
      ]}
    />
  </PanelBlock>
{/snippet}

<div class="wrap shop">
  <div class="main">
    <header class="page-head head">
      <div>
        <h1 class="page-title">Shop</h1>
        <p class="line">Chat badges and name paints for Twitch and Kick. Buy for yourself or send as a gift.</p>
      </div>
      <a class="btn btn-s" href="/redeem"><Icon name="ticket" size={15} />Redeem a code</a>
    </header>

    <CheckoutStatus />

    <!-- Subscribing and gifting live on their own page. -->
    <a class="subcard" href={me ? '/me/subscription' : `/signin?back=${encodeURIComponent('/me/subscription')}`}>
      <Icon name="star" size={18} />
      <span class="st"><span class="sl">Subscribe or gift</span><span class="sh">Larger personal emote set, animated profile pictures, subscriber badges and namepaints, for you or as a gift.</span></span>
      <Icon name="chevron-right" size={16} />
    </a>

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
      {#if shown.length}
        <ul class="sheet" aria-label="Shop items">
          {#each shown as item (item.id)}
            <ItemCard {item} {name} current={!!panelItem && panelItem.id === item.id} onopen={show} />
          {/each}
        </ul>
      {:else}
        <State title="No {KIND_LABEL[kind].toLowerCase()} available right now">
          {#snippet actions()}<a class="btn btn-s" href={kindHref('all')}>Show all</a>{/snippet}
        </State>
      {/if}
    {/if}

    <div class="about-narrow">{@render about()}</div>
  </div>

  <aside class="panel" bind:this={panel} aria-label={panelItem ? clean(panelItem.name) : 'About the shop'} data-testid="shop-panel">
    {#if panelItem}
      <div class="ip-head">
        <h2 class="label">Item</h2>
        <IconButton icon="x" label="Close" size="s" tip="bottom-end" onclick={closePanel} />
      </div>
      {#key `${panelItem.id}:${giftFirst}`}
        <ItemBuy bind:this={buyPanel} item={panelItem} gift={giftFirst} {name} signedIn={!!me} variant="panel" headingId="shop-panel-title"
          onclose={closePanel} onstarted={closed} showing={() => !!wide && page.url.searchParams.get('item') === panelItem?.id} />
      {/key}
    {:else}
      <div class="ip-head"><h2 class="label">About the shop</h2></div>
      <div class="ip-body">
        {@render about()}
        <p class="pick">Select an item to preview it with your name in both themes and in chat.</p>
      </div>
    {/if}
  </aside>
</div>

<ItemDialog item={wide ? null : open} gift={giftFirst} {name} signedIn={!!me} onclose={closed} />

<style>
  p { margin: 0; }
  /* Workspace / Inspector: the sheet on the left, the inspector on the right (360, full height,
     flush, its own ground, sticky). */
  .shop { display: grid; grid-template-columns: minmax(0, 1fr) 360px; column-gap: 24px; align-items: start; }
  .main { min-width: 0; padding-bottom: 48px; }
  .head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
  .head > div { min-width: 0; }
  .head .btn { flex: none; }
  @media (max-width: 639.98px) { .head { flex-direction: column; gap: 12px; } }
  .line { margin-top: 6px; max-width: 62ch; font-size: var(--t-ui); line-height: 1.55; color: var(--muted); }
  .head .btn :global(svg) { color: var(--muted); }

  .subcard { display: flex; align-items: center; gap: 12px; min-height: 56px; margin: 0 0 16px; padding: 10px 14px; border: 1px solid var(--border);
    border-radius: var(--radius-card); background: var(--surface); color: var(--text); text-decoration: none; }
  .subcard > :global(svg) { flex: none; color: var(--muted); }
  .subcard .st { flex: 1; min-width: 0; display: grid; line-height: 1.4; }
  .sl { font-size: var(--t-ui); font-weight: 600; }
  .sh { font-size: var(--t-small); color: var(--muted); }
  @media (hover: hover) { .subcard:hover { border-color: var(--border-strong); background: var(--surface-2); } }

  /* The toolbar: one line, a hairline under it, flush with the sheet. */
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 0 12px; min-height: 48px; border-top: 1px solid var(--border); }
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

  /* The contact sheet: cells share hairlines, no gaps, no rounded frame. */
  .sheet { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(min(250px, 100%), 1fr));
    border-top: 1px solid var(--border); border-left: 1px solid var(--border); }

  .panel { position: sticky; top: var(--top-h); height: calc(100svh - var(--top-h)); overflow-y: auto; overscroll-behavior: contain;
    margin-right: calc(-1 * var(--page-pad)); border-left: 1px solid var(--border); background: var(--surface);
    }
  .ip-head { position: sticky; top: 0; z-index: 1; display: flex; align-items: center; justify-content: space-between; gap: 8px; height: 48px; padding: 0 8px 0 16px;
    border-bottom: 1px solid var(--border); background: var(--surface); }
  .ip-body { display: grid; gap: 4px; padding: 8px 16px 16px; }
  .label { margin: 0; font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .pick { padding-top: 12px; border-top: 1px solid var(--border); font-size: var(--t-small); color: var(--muted); }
  .about-narrow { display: none; }

  @media (hover: hover) {
    .kinds a:hover { color: var(--text); }
  }

  /* Narrower: one column; no panel (items open in a dialog), "how it works" follows the sheet, flat. */
  @media (max-width: 1099.98px) {
    .shop { grid-template-columns: minmax(0, 1fr); }
    .panel { display: none; }
    .about-narrow { display: grid; gap: 4px; margin-top: 32px; padding-top: 8px; border-top: 1px solid var(--border); }
  }
</style>
