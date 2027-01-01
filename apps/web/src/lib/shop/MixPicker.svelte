<script lang="ts">
  // "Mix with yours" in the item pop-up: the badges and paints you own, to see the item together
  // with them. Trying something on changes nothing: what you wear stays what you picked in Cosmetics.
  // One kind at a time (Paints, Badges), "None" first, a name filter once there are many. What the
  // item itself holds is left out: that is picked in "What's inside".
  import { untrack } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import RetryNote from '$lib/components/RetryNote.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { badgeMatches, badgeName } from '$lib/cosmetics/site-name.svelte';
  import { loadOwned, type Badge, type Owned, type Paint } from '$lib/cosmetics/store.svelte';
  import { clean } from '$lib/format';
  import ItemThumb from './ItemThumb.svelte';

  type Props = {
    meId: string;
    item: { badges: readonly Badge[]; paints: readonly Paint[] };
    badge: Badge | null;
    paint: Paint | null;
    onbadge: (b: Badge | null) => void;
    onpaint: (p: Paint | null) => void;
  };
  let { meId, item, badge, paint, onbadge, onpaint }: Props = $props();

  /** From this many of a kind on there is a filter. */
  const MANY = 18;

  let owned = $state.raw<Owned | null>(null);
  let failed = $state(false);
  function load() {
    failed = false;
    const id = meId;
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
  let kind = $state<'paint' | 'badge'>(untrack(() => (item.paints.length && !item.badges.length ? 'badge' : 'paint')));
  let find = $state('');
  const q = $derived(find.trim().toLowerCase());
  const paints = $derived((owned?.paints ?? []).filter((p) => !item.paints.some((x) => x.id === p.id)));
  const badges = $derived((owned?.badges ?? []).filter((b) => !item.badges.some((x) => x.id === b.id)));
  // The room follows the bigger of the two kinds, so switching between them moves nothing.
  const room = $derived(Math.max(paints.length, badges.length) > 6 ? 164 : 88);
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
  function turn(v: 'paint' | 'badge') {
    kind = v;
    find = '';
  }
</script>

<section class="mix" aria-labelledby="shop-mix-h">
  <div class="hd">
    <h3 id="shop-mix-h">Mix with yours</h3>
    <Segmented label="What to mix in" size="s" value={kind} onchange={turn} options={[{ value: 'paint', label: 'Paints' }, { value: 'badge', label: 'Badges' }]} />
  </div>
  <div class="box" style:height="{room}px">
    {#if failed}
      <div class="say"><RetryNote onretry={load}>Couldn’t load your cosmetics.</RetryNote></div>
    {:else if !owned}
      <p class="say" role="status">Loading your cosmetics…</p>
    {:else}
      {#if many}
        <label class="find"><span class="sr-only">Search your {word}s</span><Icon name="search" size={14} /><input class="ui-input" type="search" placeholder="Search…" autocomplete="off" bind:value={find} /></label>
      {/if}
      <ul aria-label="Your {word}s">
        <li><button class="tile" type="button" aria-pressed={on === null} aria-label="No {word}" title="No {word}" onclick={() => pick(null)}><Icon name="ban" size={18} /></button></li>
        {#each rows as r (r.id)}
          <li><button class="tile" type="button" aria-pressed={on === r.id} aria-label={clean(r.name)} title={clean(r.name)} onclick={() => pick(r)}><ItemThumb badges={r.badge ? [r.badge] : []} paints={r.paint ? [r.paint] : []} size={34} /></button></li>
        {/each}
      </ul>
      {#if !rows.length}<p class="none">{q && many ? `No matching ${word}s.` : `You don’t own ${item[kind === 'paint' ? 'paints' : 'badges'].length ? 'another' : 'a'} ${word} yet.`}</p>{/if}
    {/if}
  </div>
</section>

<style>
  p, h3, ul { margin: 0; }
  .mix { display: grid; gap: 4px; min-width: 0; }
  .hd { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 36px; }
  h3 { font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  /* A set height (`room`): filtering or an empty list moves nothing. */
  .box { display: grid; grid-template-rows: auto minmax(0, 1fr); align-content: start; gap: 8px; }
  ul { list-style: none; padding: 2px; display: grid; grid-template-columns: repeat(auto-fill, minmax(48px, 1fr)); align-content: start; gap: 4px; overflow-y: auto; scrollbar-gutter: stable; }
  .tile { display: grid; place-items: center; width: 100%; height: 48px; padding: 0; border: 1px solid transparent; border-radius: var(--radius-btn); background: none; color: var(--dim); cursor: pointer; transition: background-color var(--fast); }
  .tile[aria-pressed='true'] { background: var(--accent-dim); border-color: var(--accent-border); color: var(--accent-text); }
  .tile:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .find { position: relative; display: block; }
  .find :global(svg) { position: absolute; left: 10px; top: 50%; translate: 0 -50%; color: var(--muted); pointer-events: none; }
  .find .ui-input { width: 100%; padding-left: 32px; }
  .say, .none { font-size: var(--t-small); color: var(--muted); }
  .none { padding: 2px; }
  @media (hover: hover) { .tile:hover:not([aria-pressed='true']) { background: var(--row-hover); } }
  @media (forced-colors: active) { .tile[aria-pressed='true'] { outline: 2px solid Highlight; outline-offset: -2px; } }
</style>
