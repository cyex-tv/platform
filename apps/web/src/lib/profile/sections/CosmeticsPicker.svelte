<script lang="ts">
  // Pick the badge, paint and name font (ADR 0094) an account shows in chat (yours, or one you edit with PROFILE), from
  // what it owns. The fonts come first, drawn on the account's name as it looks now (its paint, else its
  // role colour, else plain text). Then two radio groups (7TV's cosmetics page): None first, then each owned badge
  // (picture + name) or paint (its name drawn in the paint, or your name with "Your name"). Each
  // has a search; the options sit in one grid (no layout switch). The current pick is bold with the accent radio, never a
  // filled box. Picking saves at once (selectCosmetics); a failure puts the old pick back.
  // Subscriber-only ones (ADR 0047) stay listed when the account isn't a subscriber, locked with a
  // short reason: they can't be picked, and one picked before shows as none until they subscribe.
  // On your own profile, a `cyex.tv | cyex deck` switch sits on top when the API has the cyex deck
  // link set up (ADR 0064, like the deck's own cosmetics page): cyex.tv first, the default; the
  // deck side is DeckCosmetics, for one of your linked Twitch accounts.
  import { gql } from '$lib/api';
  import DeckCosmetics from './DeckCosmetics.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import PickTile from './PickTile.svelte';
  import CosmeticFilters from '$lib/cosmetics/CosmeticFilters.svelte';
  import { NO_FILTER, badgeFacts, countOf, huesOf, monthsOf, paintFacts, passes, type Filter } from '$lib/cosmetics/filters';
  import { fontFits } from '$lib/cosmetics/name-font.svelte';
  import { loadCatalog, loadOwned, picked, type Catalog, type Owned } from '$lib/cosmetics/store.svelte';
  import { clean, iso } from '$lib/format';
  import { SELECT_BADGE, SELECT_FONT, SELECT_PAINT } from '$lib/queries';
  import { deckAvailable } from './deck';
  import { session } from '$lib/tool/session.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail } from '$lib/tool/notices.svelte';

  type Props = { accountId: string; mine: boolean; name: string };
  let { accountId, mine, name }: Props = $props();

  const owner = $derived(clean(name));
  const L = loader(() => loadOwned(accountId, mine));
  // The fonts are the same for everyone; without them (a failed request) their section stays away.
  let fonts = $state<Catalog['fonts']>([]);
  $effect(() => {
    loadCatalog().then((c) => (fonts = c.fonts), () => {});
  });

  // The cyex deck side (ADR 0064): only on your own profile, and only when the API has it set up.
  let deckOn = $state(false);
  let side = $state<'tv' | 'deck'>('tv');
  const deckShown = $derived(mine && deckOn && side === 'deck');
  let twitchChoice = $state<string | null>(null);
  const SIDES = [
    { value: 'tv' as const, label: 'cyex.tv' },
    { value: 'deck' as const, label: 'cyex deck' },
  ];
  const twitches = $derived((session.me?.identities ?? []).filter((i) => i.platform === 'TWITCH'));
  const twitchId = $derived(twitches.find((i) => i.platformUserId === twitchChoice)?.platformUserId ?? twitches[0]?.platformUserId ?? null);
  $effect(() => {
    if (!mine) return;
    void deckAvailable().then((on) => (deckOn = on));
  });
  /** The cyex.tv look for the deck side's chat preview: the badge and paint worn now. */
  const tvLook = $derived.by(() => {
    const o = L.data;
    return {
      badge: o?.badges.find((b) => b.id === o.badgeId) ?? null,
      paint: o?.paints.find((p) => p.id === o.paintId) ?? null,
      fontId: o?.fontId ?? null,
    };
  });

  let badgeFind = $state('');
  let paintFind = $state('');
  // Each list's filter menu (lib/cosmetics/filters), beside its search.
  let badgePick = $state<Filter>(NO_FILTER);
  let paintPick = $state<Filter>(NO_FILTER);
  let preview = $state<'paint' | 'name'>('paint');
  let saving = $state(false);
  // Picks go one after the other, and a failure puts back only its own field, and only while no
  // later pick of that field has been made.
  let queue: Promise<unknown> = Promise.resolve();
  const latest = { badge: 0, paint: 0, font: 0 };
  const FIELD = { badge: 'badgeId', paint: 'paintId', font: 'fontId' } as const;
  let pending = 0;

  const match = (q: string) => (n: string) => n.toLowerCase().includes(q.trim().toLowerCase());
  // Locked: the API's own lists (subscriber-only ones and subscriber rewards, without a running
  // subscription). An answer without the lists falls back to the subscriber-only rule.
  const isLocked = (owned: Owned, kind: 'badge' | 'paint', c: { id: string; requiresSubscription?: boolean | null }) => {
    const list = kind === 'badge' ? owned.lockedBadgeIds : owned.lockedPaintIds;
    return list ? list.includes(c.id) : Boolean(c.requiresSubscription) && !owned.subscribed;
  };
  const LOCKED = 'Needs a running subscription';

  function choose(owned: Owned, kind: 'badge' | 'paint' | 'font', id: string | null) {
    const cur = L.data ?? owned;
    const before = cur[FIELD[kind]] ?? null;
    if (before === id) return;
    const mineSeq = ++latest[kind];
    const set = (c: Owned, v: string | null) => picked(accountId, c, { [FIELD[kind]]: v });
    L.set(set(cur, id));
    pending++;
    saving = true;
    queue = queue.then(async () => {
      try {
        // One operation per field: the API reads a declared variable that isn't sent as null, so
        // an operation naming both would clear the other pick.
        const ownerId = mine ? null : accountId;
        if (kind === 'badge') await gql(SELECT_BADGE, { badgeId: id ?? '', ownerId });
        else if (kind === 'font') await gql(SELECT_FONT, { fontId: id ?? '', ownerId });
        else await gql(SELECT_PAINT, { paintId: id ?? '', ownerId });
        // Picking is its own feedback (the radio and the preview change): no toast.
      } catch (e) {
        if (mineSeq === latest[kind] && L.data) L.set(set(L.data, before));
        fail(e);
      } finally {
        if (--pending === 0) saving = false;
      }
    });
  }
</script>

{#snippet find(label: string, value: string, set: (v: string) => void)}
  <label class="find">
    <span class="sr-only">Search {label}</span>
    <Icon name="search" size={15} />
    <input class="input" type="search" placeholder="Search…" {value} oninput={(e) => set(e.currentTarget.value)} autocomplete="off" />
  </label>
{/snippet}

<PageHead title="Cosmetics" line={!mine ? `Cosmetics shown for ${iso(clean(name))} in chat. You’re editing their profile.` : deckShown ? 'Choose the cyex deck badge shown next to your name in Twitch chat, in cyex deck and the cyex.tv extension.' : 'Choose the name font, badge and paint shown in Twitch and Kick chat for everyone using cyex.tv.'}>
  {#snippet actions()}
    {#if mine && !deckShown}<a class="btn btn-s" href="/shop"><Icon name="shopping-bag" size={15} />Browse the shop</a>{/if}
  {/snippet}
</PageHead>

{#if mine && deckOn}
  <div class="sides">
    <Segmented label="Which cosmetics" options={SIDES} value={side} onchange={(v) => (side = v)} />
    {#if side === 'deck' && twitches.length > 1}
      <label class="who-pick">
        <span class="sr-only">Twitch account</span>
        <select class="ui-input" value={twitchId} onchange={(e) => (twitchChoice = e.currentTarget.value)}>
          {#each twitches as t (t.platformUserId)}<option value={t.platformUserId}>{clean(t.displayName)}</option>{/each}
        </select>
      </label>
    {/if}
  </div>
{/if}

{#if mine && deckOn && side === 'deck'}
  {#key twitchId}<DeckCosmetics {twitchId} name={twitches.find((t) => t.platformUserId === twitchId)?.displayName ?? name} look={tvLook} />{/key}
{:else}
<LoadGate source={L} label="Loading cosmetics…">
  {#snippet children(owned)}
    <p class="hint">
      {mine ? 'Click one to wear it.' : `Click one to change what ${iso(owner)} wears; you’re asked first.`}
      Press and hold it to preview<span class="kb">{' '}(Shift+Enter on a keyboard)</span>.
    </p>
    {@const badgeIs = new Map(owned.badges.map((b) => [b.id, badgeFacts(b)]))}
    {@const paintIs = new Map(owned.paints.map((p) => [p.id, paintFacts(p)]))}
    {@const badges = owned.badges.filter((b) => match(badgeFind)(b.name) && passes(badgeIs.get(b.id)!, badgePick))}
    {@const paints = owned.paints.filter((p) => match(paintFind)(p.name) && passes(paintIs.get(p.id)!, paintPick))}
    {#if fonts.length}
      {@const worn = owned.paints.find((p) => p.id === owned.paintId) ?? null}
      <section class="panel" aria-labelledby="font-h">
        <header class="bar">
          <h2 id="font-h">Name font</h2>
          {#if !owned.canUseFonts}<span class="lock-note bare"><Icon name="lock" size={13} />{#if mine}For subscribers. <a href="/me/subscription">Subscribe</a>{:else}Needs a running subscription{/if}</span>{/if}
        </header>
        {#if !fontFits(clean(name))}
          <p class="none">{mine ? 'Your' : 'Their'} display name has characters these fonts don’t have, so it shows in the normal font.</p>
        {/if}
        <div class="opts" role="radiogroup" aria-labelledby="font-h" aria-busy={saving}>
          <PickTile kind="font" item={null} {owner} {mine} on={!owned.fontId} locked={false} busy={saving} why={LOCKED} onchoose={(id) => choose(owned, 'font', id)} />
          {#each fonts as f (f.id)}
            <PickTile kind="font" item={f} {owner} {mine} on={owned.fontId === f.id} locked={!owned.canUseFonts} busy={saving} why={LOCKED}
              sample={fontFits(clean(name)) ? name : f.name} paint={worn} {accountId} onchoose={(id) => choose(owned, 'font', id)} />
          {/each}
        </div>
      </section>
    {/if}

    <section class="panel" aria-labelledby="badge-h">
      <header class="bar">
        <h2 id="badge-h">Badge</h2>
        {#if owned.badges.length}
          <div class="tools">
            <div class="seek">
              {@render find('badges', badgeFind, (v) => (badgeFind = v))}
              <CosmeticFilters what="badges" filter={badgePick} onchange={(v) => (badgePick = v)} hues={[]} months={monthsOf([...badgeIs.values()])}
                shown={badges.length} total={owned.badges.length} />
            </div>
          </div>
        {/if}
      </header>
      {#if !owned.badges.length}
        <State bare title="No badges yet.">{#if mine}Get badges in <a href="/shop">the shop</a> or redeem a <a href="/redeem">code</a>.{:else}Badges are currently granted by the cyex.tv team.{/if}</State>
      {:else}
        <div class="opts" role="radiogroup" aria-labelledby="badge-h" aria-busy={saving}>
          {#if !badgeFind.trim() && !countOf(badgePick)}
            <PickTile kind="badge" item={null} {owner} {mine} on={!owned.badgeId} locked={false} busy={saving} why={LOCKED} onchoose={(id) => choose(owned, 'badge', id)} />
          {/if}
          {#each badges as b (b.id)}
            {@const locked = isLocked(owned, 'badge', b)}
            <PickTile kind="badge" item={b} {owner} {mine} on={owned.badgeId === b.id} {locked} busy={saving} why={LOCKED} onchoose={(id) => choose(owned, 'badge', id)} />
          {:else}
            <p class="none">{badgeFind.trim() ? `No badge matches “${badgeFind.trim()}”${countOf(badgePick) ? ' with these filters' : ''}.` : 'No badge matches these filters.'}</p>
          {/each}
        </div>
      {/if}
    </section>

    <section class="panel" aria-labelledby="paint-h">
      <header class="bar">
        <h2 id="paint-h">Paint</h2>
        {#if owned.paints.length}
          <div class="tools">
            <Segmented label="Preview" size="s" options={[{ value: 'paint', label: 'Paint name', icon: 'brush' }, { value: 'name', label: mine ? 'Your name' : 'Their name', icon: 'user' }]}
              value={preview} onchange={(v) => (preview = v)} />
            <div class="seek">
              {@render find('paints', paintFind, (v) => (paintFind = v))}
              <CosmeticFilters what="paints" filter={paintPick} onchange={(v) => (paintPick = v)} hues={huesOf([...paintIs.values()])} months={monthsOf([...paintIs.values()])}
                shown={paints.length} total={owned.paints.length} />
            </div>
          </div>
        {/if}
      </header>
      {#if !owned.paints.length}
        <State bare title="No paints yet.">{#if mine}Get paints in <a href="/shop">the shop</a> or redeem a <a href="/redeem">code</a>.{:else}Paints are currently granted by the cyex.tv team.{/if}</State>
      {:else}
        <div class="opts" role="radiogroup" aria-labelledby="paint-h" aria-busy={saving}>
          {#if !paintFind.trim() && !countOf(paintPick)}
            <PickTile kind="paint" item={null} {owner} {mine} on={!owned.paintId} locked={false} busy={saving} why={LOCKED} onchoose={(id) => choose(owned, 'paint', id)} />
          {/if}
          {#each paints as p (p.id)}
            {@const locked = isLocked(owned, 'paint', p)}
            <PickTile kind="paint" item={p} {owner} {mine} on={owned.paintId === p.id} {locked} busy={saving} why={LOCKED}
              sample={preview === 'paint' ? p.name : name} onchoose={(id) => choose(owned, 'paint', id)} />
          {:else}
            <p class="none">{paintFind.trim() ? `No paint matches “${paintFind.trim()}”${countOf(paintPick) ? ' with these filters' : ''}.` : 'No paint matches these filters.'}</p>
          {/each}
        </div>
      {/if}
    </section>
    {#if owned.badges.some((b) => isLocked(owned, 'badge', b)) || owned.paints.some((p) => isLocked(owned, 'paint', p))}
      <p class="lock-note" id="cos-locked"><Icon name="lock" size={13} />Locked ones show in chat only with a running subscription. {mine ? 'You keep them' : 'They keep them'}.</p>
    {/if}
  {/snippet}
</LoadGate>
{/if}

<style>
  .sides { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-bottom: 16px; }
  .who-pick .ui-input { height: var(--ctl-s, 32px); font-size: var(--t-small); }
  .panel { margin-bottom: 16px; padding: 14px 16px 16px; background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card); }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 16px; margin-bottom: 12px; }
  .bar h2 { flex: 1; margin: 0; font-size: 15px; font-weight: 600; }
  .tools { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  /* The search and its filter button: one unit, on a row of its own on phones. */
  .seek { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .find { position: relative; display: block; width: 200px; }
  .find :global(svg) { position: absolute; left: 10px; top: 50%; translate: 0 -50%; color: var(--muted); pointer-events: none; }
  .find .input { width: 100%; height: var(--ctl-s, 32px); padding-left: 32px; font-size: var(--t-small); }

  .opts { display: grid; gap: 2px 8px; grid-template-columns: repeat(auto-fill, minmax(min(240px, 100%), 1fr)); }
  .hint { margin: 0 0 12px; font-size: var(--t-small); color: var(--muted); }
  @media (pointer: coarse) { .kb { display: none; } }
  .none { margin: 0; padding: 10px; color: var(--dim); font-size: var(--t-small); }
  .lock-note { display: flex; align-items: center; gap: 6px; margin: 0 0 16px; font-size: var(--t-small); color: var(--muted); }
  .lock-note.bare { margin: 0; }
  .lock-note :global(svg) { flex: none; color: var(--dim); }
  @media (max-width: 639.98px) {
    .tools { width: 100%; }
    .seek { flex: 1 1 100%; }
    .find { flex: 1; width: auto; }
  }
</style>
