<script lang="ts">
  // Admin: arrange the shop (shop.items_arrange, part of shop.manage; ADR 0118). The page is the shop
  // in small: the large item on top, then a shelf for each kind. Drag an item by its handle along its
  // shelf or onto the top; without dragging, the arrow keys on the handle or the item's "..." menu do
  // the same. Shelves move with their arrows. Save sends the whole order at once.
  import { onDestroy, tick } from 'svelte';
  import { gql } from '$lib/api';
  // Renamed: under test, Vite rewrites an import called target inside Svelte's own new.target.
  import { movedNote, target as placeFor } from '$lib/admin/reorder';
  import { boxAt, layoutOf, moveOnShelf, moveShelf, onTop, putOnTop, settledOrder } from '$lib/admin/shop-layout';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import State from '$lib/components/State.svelte';
  import { clean } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { ARRANGE_SHOP_ITEMS, SHOP_ITEMS } from '$lib/queries';
  import Gate from '$lib/shop/Gate.svelte';
  import ItemArt from '$lib/shop/ItemArt.svelte';
  import { daysLine, ITEM_STATE_TEXT, itemState, price, sortItems, type ShopKind } from '$lib/shop/shop';
  import LeaveGuard from '$lib/tool/LeaveGuard.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { session } from '$lib/tool/session.svelte';

  type Item = ShopItemFieldsFragment;
  const TITLE: Record<ShopKind, string> = { all: 'All', bundles: 'Bundles', paints: 'Paints', badges: 'Badges' };

  let list = $state.raw<Item[]>([]);
  let saved = $state.raw<Item[]>([]);
  let busy = $state(false);
  let said = $state('');
  let menu = $state<string | null>(null);
  let root = $state<HTMLElement>();

  const take = (items: Item[]) => (list = saved = settledOrder(sortItems(items, 'featured')));
  const L = loader(async ({ fetch }) => take((await gql(SHOP_ITEMS, { all: true }, fetch)).shopItems));

  const order = (l: Item[]) => l.map((i) => i.id).join();
  const dirty = $derived(order(list) !== order(saved));
  const lay = $derived(layoutOf(list));
  const top = $derived(onTop(list));
  const name = $derived(clean(session.me?.identities[0]?.displayName) || 'lumen_fox');
  const named = (id: string | null) => clean(list.find((i) => i.id === id)?.name ?? '');

  function along(kind: ShopKind, from: number, to: number | null, focus: string | null = null, say = true) {
    if (to === null) return;
    const shelf = lay.shelves.find((s) => s.kind === kind);
    if (!shelf) return;
    const item = shelf.items[from];
    list = moveOnShelf(list, kind, from, to);
    if (say) said = movedNote(clean(item.name), to, shelf.items.length);
    if (focus) void tick().then(() => root?.querySelector<HTMLElement>(`[data-id="${CSS.escape(item.id)}"] .${focus}`)?.focus());
  }
  function lead(id: string) {
    menu = null;
    list = putOnTop(list, id);
    said = `${named(id)} is the large item on top now.`;
  }
  function shelfTo(from: number, to: number | null) {
    if (to === null) return;
    const s = lay.shelves[from];
    list = moveShelf(list, from, to);
    said = movedNote(TITLE[s.kind], to, lay.shelves.length);
  }
  function gripKey(e: KeyboardEvent, kind: ShopKind, i: number, n: number) {
    const how = ({ ArrowLeft: 'up', ArrowUp: 'up', ArrowRight: 'down', ArrowDown: 'down', Home: 'top', End: 'bottom' } as const)[e.key];
    if (!how || e.ctrlKey || e.metaKey || e.altKey) return;
    e.preventDefault();
    along(kind, i, placeFor(i, n, how), 'grip');
  }

  // The drag, by hand: the pointer is followed on the window (a card that moves in the list would drop a
  // capture). The card takes the place of the one under the pointer; over the top it waits for the drop.
  let dragging = $state<string | null>(null);
  let overTop = $state(false);
  let endDrag: (() => void) | null = null;
  onDestroy(() => endDrag?.());
  function startDrag(e: PointerEvent, kind: ShopKind, id: string) {
    if (e.button !== 0 || busy) return;
    e.preventDefault();
    endDrag?.();
    dragging = id;
    const place = () => lay.shelves.find((s) => s.kind === kind)?.items.findIndex((i) => i.id === id) ?? -1;
    const began = place();
    const move = (ev: PointerEvent) => {
      if (ev.clientY < 90) scrollBy(0, -16);
      else if (ev.clientY > innerHeight - 50) scrollBy(0, 16);
      const box = (el: Element) => el.getBoundingClientRect();
      const t = root?.querySelector('.lead');
      overTop = !!t && boxAt(ev.clientX, ev.clientY, [box(t)]) === 0;
      const cards = [...(root?.querySelectorAll(`[data-shelf="${kind}"] > li`) ?? [])].map(box);
      const from = place();
      const to = boxAt(ev.clientX, ev.clientY, cards);
      if (from >= 0 && to >= 0 && to !== from) along(kind, from, to, null, false);
    };
    const stop = () => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', drop);
      removeEventListener('pointercancel', cancel);
      endDrag = null;
      dragging = null;
      overTop = false;
    };
    const drop = () => {
      const up = overTop;
      const at = place();
      stop();
      if (up) lead(id);
      else if (at >= 0 && at !== began) said = movedNote(named(id), at, lay.shelves.find((s) => s.kind === kind)?.items.length ?? 0);
    };
    const cancel = () => stop();
    endDrag = stop;
    addEventListener('pointermove', move);
    addEventListener('pointerup', drop);
    addEventListener('pointercancel', cancel);
  }

  async function save() {
    if (busy || !dirty) return;
    endDrag?.();
    busy = true;
    try {
      take((await gql(ARRANGE_SHOP_ITEMS, { ids: list.map((i) => i.id) })).arrangeShopItems);
      notify('The shop has its new order.');
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Arrange the shop - Admin - cyex.tv</title></svelte:head>

{#snippet flag(i: Item)}
  {@const st = itemState(i)}
  {#if st !== 'on_sale'}<span class="flag">{ITEM_STATE_TEXT[st]}</span>{:else if top.next.includes(i.id)}<span class="flag">Also on top</span>{/if}
{/snippet}

<Gate permission="shop.manage" any={['shop.items_arrange']}>
  <LeaveGuard {dirty} />
  <Bar title="Arrange the shop" back={{ href: '/admin/shop/items', label: 'Shop items' }}>
    {#snippet actions()}
      <button class="ui-btn secondary small" type="button" disabled={busy || !dirty} onclick={() => (list = saved)}>Discard changes</button>
      <button class="ui-btn primary small" type="button" disabled={busy || !dirty} onclick={save}>{busy ? 'Saving…' : 'Save'}</button>
    {/snippet}
  </Bar>

  <LoadGate source={L} label="Loading items…">
    {#snippet children()}
      {#if !lay.lead}
        <State title="No shop items yet.">Make an item first, then arrange the shop here.</State>
      {:else}
        <div class="shop" bind:this={root}>
          <section aria-labelledby="top-h">
            <div class="hd"><h2 id="top-h">Large on top</h2><p>Drop an item here, or pick “Put on top” in its menu.</p></div>
            <div class="lead" class:over={overTop}>
              <div class="pic"><ItemArt badges={lay.lead.badges} paints={lay.lead.paints} days={daysLine(lay.lead)} {name} /></div>
              <div class="info">
                <b><bdi>{clean(lay.lead.name)}</bdi></b>
                <span class="pr">{price(lay.lead.priceCents, lay.lead.currency)}</span>
                {@render flag(lay.lead)}
                {#if top.lead !== lay.lead.id}<p>Not listed right now. {#if top.lead}Until it is, visitors see {named(top.lead)} here.{/if}</p>{/if}
              </div>
            </div>
          </section>
          {#each lay.shelves as s, n (s.kind)}
            <section aria-labelledby="sh-{s.kind}">
              <div class="hd">
                <h2 id="sh-{s.kind}">{TITLE[s.kind]}</h2>
                <span class="mv">
                  <IconButton icon="arrow-up" label="Move {TITLE[s.kind]} up" size="s" disabled={busy || n === 0} onclick={() => shelfTo(n, placeFor(n, lay.shelves.length, 'up'))} />
                  <IconButton icon="arrow-down" label="Move {TITLE[s.kind]} down" size="s" disabled={busy || n === lay.shelves.length - 1} onclick={() => shelfTo(n, placeFor(n, lay.shelves.length, 'down'))} />
                </span>
              </div>
              <ol class="cards {s.kind}" data-shelf={s.kind}>
                {#each s.items as i, at (i.id)}
                  {@const label = clean(i.name)}
                  <li class:drag={dragging === i.id} data-id={i.id}>
                    <div class="pic"><ItemArt badges={i.badges} paints={i.paints} days={daysLine(i)} {name} /></div>
                    <div class="row">
                      <button class="grip" type="button" disabled={busy} aria-label="Move {label}: drag, or use the arrow keys" title="Drag to move" onpointerdown={(e) => startDrag(e, s.kind, i.id)} onkeydown={(e) => gripKey(e, s.kind, at, s.items.length)}><Icon name="grip" size={15} /></button>
                      <span class="nm"><bdi>{label}</bdi>{@render flag(i)}</span>
                      <Popover label={label} kind="menu" align="end" width="200px" sheet dense open={menu === i.id} onclose={() => menu === i.id && (menu = null)}>
                        {#snippet trigger(props)}
                          <button class="ui-icon more" type="button" disabled={busy} {...props} onclick={() => (menu = menu === i.id ? null : i.id)} aria-label="More for {label}" title="More"><Icon name="more" size={16} /></button>
                        {/snippet}
                        <div class="menu">
                          <button class="item" type="button" role="menuitem" tabindex="-1" onclick={() => lead(i.id)}><Icon name="star" size={14} />Put on top</button>
                          <hr />
                          {#each [['up', 'arrow-left', 'Move left'], ['down', 'arrow-right', 'Move right'], ['top', 'chevrons-left', 'Move to start'], ['bottom', 'chevrons-right', 'Move to end']] as const as [how, icon, text] (how)}
                            <button class="item" type="button" role="menuitem" tabindex="-1" disabled={placeFor(at, s.items.length, how) === null} onclick={() => { menu = null; along(s.kind, at, placeFor(at, s.items.length, how), 'more'); }}><Icon name={icon} size={14} />{text}</button>
                          {/each}
                        </div>
                      </Popover>
                    </div>
                  </li>
                {/each}
              </ol>
            </section>
          {/each}
          <p class="sr-only" aria-live="polite">{said}</p>
        </div>
      {/if}
    {/snippet}
  </LoadGate>
</Gate>

<style>
  p, h2, ol { margin: 0; }
  .shop { display: grid; gap: 28px; }
  .hd { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; min-height: 36px; margin-bottom: 8px; }
  .hd h2 { font-size: var(--t-ui); font-weight: 600; }
  .hd p { font-size: var(--t-small); color: var(--muted); }
  .mv { display: inline-flex; gap: 2px; }
  .lead { display: grid; grid-template-columns: minmax(0, 1.7fr) minmax(200px, 1fr); max-width: 900px; border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); overflow: hidden; }
  .lead .pic { height: 220px; }
  /* An item is held over it: a fill and an even ring. */
  .lead.over { border-color: var(--text); background: var(--accent-dim); }
  .info { display: grid; align-content: center; justify-items: start; gap: 6px; min-width: 0; padding: 16px 20px; overflow-wrap: anywhere; }
  .info b { font-size: 18px; font-weight: 600; color: var(--text); }
  .info p { font-size: var(--t-small); color: var(--muted); }
  .pr { color: var(--text); font-family: var(--font-mono); font-variant-numeric: tabular-nums; }
  .cards { list-style: none; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(min(var(--min, 220px), 100%), 1fr)); gap: 10px; }
  .paints { --min: 260px; }
  .badges { --min: min(170px, calc(50% - 5px)); }
  .cards li { display: grid; min-width: 0; border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); }
  .cards .pic { height: 176px; min-width: 0; overflow: hidden; border-radius: calc(var(--radius) - 1px) calc(var(--radius) - 1px) 0 0; }
  .cards li.drag { border-color: var(--text); background: var(--row-hover); }
  .row { display: flex; align-items: center; min-width: 0; min-height: 52px; }
  .nm { flex: 1; display: grid; justify-items: start; gap: 2px; min-width: 0; font-size: var(--t-small); font-weight: 600; }
  .nm bdi { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .flag { font-size: var(--t-fine); font-weight: 500; color: var(--muted); }
  .grip { flex: none; display: inline-grid; place-items: center; width: var(--ctl-s); height: var(--ctl-h); padding: 0; border: 0; border-radius: var(--radius); background: none; color: var(--dim); cursor: grab; touch-action: none; transition: color var(--fast); }
  .drag .grip { cursor: grabbing; color: var(--text); }
  .grip:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  :global(html[data-input='touch']) .grip { width: 44px; height: 44px; }
  .menu { display: grid; gap: 1px; }
  .menu hr { width: 100%; margin: 4px 0; border: 0; border-top: 1px solid var(--border); }
  .item { display: flex; align-items: center; gap: 9px; min-height: var(--menu-row); padding: 0 var(--menu-row-pad); border: 0; border-radius: var(--radius); background: none; color: var(--text); font: inherit; font-size: var(--t-small); text-align: left; cursor: pointer; }
  .item :global(svg) { flex: none; color: var(--muted); }
  .item:disabled { opacity: .5; cursor: not-allowed; }
  .item:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  :global(html[data-input='touch']) .item { min-height: var(--menu-row-touch); }
  @media (hover: hover) { .grip:hover { color: var(--text); } .item:not(:disabled):hover { background: var(--row-hover); } }
  @media (max-width: 639.98px) { .lead { grid-template-columns: minmax(0, 1fr); } .lead .pic { height: 200px; } }
</style>
