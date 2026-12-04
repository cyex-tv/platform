<script lang="ts">
  // Pick the badge and paint an account shows in chat (yours, or one you edit with PROFILE), from
  // what it owns. Two radio groups (7TV's cosmetics page): None first, then each owned badge
  // (picture + name) or paint (its name drawn in the paint, or your name with "Your name"). Each
  // has a search; the options sit in one grid (no layout switch). The current pick is bold with the accent radio, never a
  // filled box. Picking saves at once (selectCosmetics); a failure puts the old pick back.
  // Subscriber-only ones (ADR 0047) stay listed when the account isn't a subscriber, locked with a
  // short reason: they can't be picked, and one picked before shows as none until they subscribe.
  import { gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import PickTile from './PickTile.svelte';
  import CosmeticFilters from '$lib/cosmetics/CosmeticFilters.svelte';
  import { BADGE_OPTIONS, PAINT_OPTIONS, badgeFacts, offered, paintFacts, passes } from '$lib/cosmetics/filters';
  import { loadOwned, picked, type Owned } from '$lib/cosmetics/store.svelte';
  import { clean, iso } from '$lib/format';
  import { SELECT_COSMETICS } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail } from '$lib/tool/notices.svelte';

  type Props = { accountId: string; mine: boolean; name: string };
  let { accountId, mine, name }: Props = $props();

  const owner = $derived(clean(name));
  const L = loader(() => loadOwned(accountId, mine));

  let badgeFind = $state('');
  let paintFind = $state('');
  // Filters (lib/cosmetics/filters): the picked options of each list.
  let badgePick = $state<ReadonlySet<string>>(new Set());
  let paintPick = $state<ReadonlySet<string>>(new Set());
  let preview = $state<'paint' | 'name'>('paint');
  let saving = $state(false);
  // Picks go one after the other, and a failure puts back only its own field, and only while no
  // later pick of that field has been made.
  let queue: Promise<unknown> = Promise.resolve();
  const latest = { badge: 0, paint: 0 };
  let pending = 0;

  const match = (q: string) => (n: string) => n.toLowerCase().includes(q.trim().toLowerCase());
  // Locked: the API's own lists (subscriber-only ones and subscriber rewards, without a running
  // subscription). An answer without the lists falls back to the subscriber-only rule.
  const isLocked = (owned: Owned, kind: 'badge' | 'paint', c: { id: string; requiresSubscription?: boolean | null }) => {
    const list = kind === 'badge' ? owned.lockedBadgeIds : owned.lockedPaintIds;
    return list ? list.includes(c.id) : Boolean(c.requiresSubscription) && !owned.subscribed;
  };
  const LOCKED = 'Needs a running subscription';

  function choose(owned: Owned, kind: 'badge' | 'paint', id: string | null) {
    const cur = L.data ?? owned;
    const before = kind === 'badge' ? (cur.badgeId ?? null) : (cur.paintId ?? null);
    if (before === id) return;
    const mineSeq = ++latest[kind];
    const set = (c: Owned, v: string | null) =>
      kind === 'badge' ? picked(accountId, c, v, c.paintId ?? null) : picked(accountId, c, c.badgeId ?? null, v);
    L.set(set(cur, id));
    pending++;
    saving = true;
    queue = queue.then(async () => {
      try {
        const vars = kind === 'badge' ? { badgeId: id ?? '' } : { paintId: id ?? '' };
        await gql(SELECT_COSMETICS, { ...vars, ownerId: mine ? null : accountId });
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

<PageHead title="Cosmetics" line={mine ? 'Choose the badge and name paint shown in Twitch and Kick chat for everyone using cyex.tv.' : `Cosmetics shown for ${iso(clean(name))} in chat. You’re editing their profile.`}>
  {#snippet actions()}
    {#if mine}<a class="btn btn-s" href="/shop"><Icon name="shopping-bag" size={15} />Browse the shop</a>{/if}
  {/snippet}
</PageHead>

<LoadGate source={L} label="Loading cosmetics…">
  {#snippet children(owned)}
    <p class="hint">
      {mine ? 'Click one to wear it.' : `Click one to change what ${iso(owner)} wears; you’re asked first.`}
      Press and hold it, or use its eye button, to preview<span class="kb">{' '}(Shift+Enter on a keyboard)</span>.
    </p>
    {@const badgeIs = new Map(owned.badges.map((b) => [b.id, badgeFacts(b, { locked: isLocked(owned, 'badge', b), reward: owned.rewardBadgeIds?.includes(b.id) ?? false })]))}
    {@const paintIs = new Map(owned.paints.map((p) => [p.id, paintFacts(p, { locked: isLocked(owned, 'paint', p), reward: owned.rewardPaintIds?.includes(p.id) ?? false })]))}
    {@const badges = owned.badges.filter((b) => match(badgeFind)(b.name) && passes(BADGE_OPTIONS, badgeIs.get(b.id)!, badgePick))}
    {@const paints = owned.paints.filter((p) => match(paintFind)(p.name) && passes(PAINT_OPTIONS, paintIs.get(p.id)!, paintPick))}
    <section class="panel" aria-labelledby="badge-h">
      <header class="bar">
        <h2 id="badge-h">Badge</h2>
        {#if owned.badges.length}
          <div class="tools">
            {@render find('badges', badgeFind, (v) => (badgeFind = v))}
          </div>
        {/if}
      </header>
      {#if !owned.badges.length}
        <State bare title="No badges yet.">{#if mine}Get badges in <a href="/shop">the shop</a> or redeem a <a href="/redeem">code</a>.{:else}Badges are currently granted by the cyex.tv team.{/if}</State>
      {:else}
        <CosmeticFilters what="badges" options={offered(BADGE_OPTIONS, [...badgeIs.values()], badgePick)} picked={badgePick} onchange={(v) => (badgePick = v)}
          shown={badges.length} total={owned.badges.length} />
        <div class="opts" role="radiogroup" aria-labelledby="badge-h" aria-busy={saving}>
          {#if !badgeFind.trim() && !badgePick.size}
            <PickTile kind="badge" item={null} {owner} {mine} on={!owned.badgeId} locked={false} busy={saving} why={LOCKED} onchoose={(id) => choose(owned, 'badge', id)} />
          {/if}
          {#each badges as b (b.id)}
            {@const locked = isLocked(owned, 'badge', b)}
            <PickTile kind="badge" item={b} {owner} {mine} on={owned.badgeId === b.id} {locked} busy={saving} why={LOCKED} onchoose={(id) => choose(owned, 'badge', id)} />
          {:else}
            <p class="none">{badgeFind.trim() ? `No badge matches “${badgeFind.trim()}”${badgePick.size ? ' with these filters' : ''}.` : 'No badge matches these filters.'}</p>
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
            {@render find('paints', paintFind, (v) => (paintFind = v))}
          </div>
        {/if}
      </header>
      {#if !owned.paints.length}
        <State bare title="No paints yet.">{#if mine}Get paints in <a href="/shop">the shop</a> or redeem a <a href="/redeem">code</a>.{:else}Paints are currently granted by the cyex.tv team.{/if}</State>
      {:else}
        <CosmeticFilters what="paints" options={offered(PAINT_OPTIONS, [...paintIs.values()], paintPick)} picked={paintPick} onchange={(v) => (paintPick = v)}
          shown={paints.length} total={owned.paints.length} />
        <div class="opts" role="radiogroup" aria-labelledby="paint-h" aria-busy={saving}>
          {#if !paintFind.trim() && !paintPick.size}
            <PickTile kind="paint" item={null} {owner} {mine} on={!owned.paintId} locked={false} busy={saving} why={LOCKED} onchoose={(id) => choose(owned, 'paint', id)} />
          {/if}
          {#each paints as p (p.id)}
            {@const locked = isLocked(owned, 'paint', p)}
            <PickTile kind="paint" item={p} {owner} {mine} on={owned.paintId === p.id} {locked} busy={saving} why={LOCKED}
              sample={preview === 'paint' ? p.name : name} onchoose={(id) => choose(owned, 'paint', id)} />
          {:else}
            <p class="none">{paintFind.trim() ? `No paint matches “${paintFind.trim()}”${paintPick.size ? ' with these filters' : ''}.` : 'No paint matches these filters.'}</p>
          {/each}
        </div>
      {/if}
    </section>
    {#if owned.badges.some((b) => isLocked(owned, 'badge', b)) || owned.paints.some((p) => isLocked(owned, 'paint', p))}
      <p class="lock-note" id="cos-locked"><Icon name="lock" size={13} />Locked ones show in chat only with a running subscription. {mine ? 'You keep them' : 'They keep them'}.</p>
    {/if}
  {/snippet}
</LoadGate>

<style>
  .panel { margin-bottom: 16px; padding: 14px 16px 16px; background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card); }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 16px; margin-bottom: 12px; }
  .bar h2 { flex: 1; margin: 0; font-size: 15px; font-weight: 600; }
  .tools { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .find { position: relative; display: block; width: 200px; }
  .find :global(svg) { position: absolute; left: 10px; top: 50%; translate: 0 -50%; color: var(--muted); pointer-events: none; }
  .find .input { width: 100%; height: var(--ctl-s, 32px); padding-left: 32px; font-size: var(--t-small); }

  .opts { display: grid; gap: 2px 8px; grid-template-columns: repeat(auto-fill, minmax(min(240px, 100%), 1fr)); }
  .hint { margin: 0 0 12px; font-size: var(--t-small); color: var(--muted); }
  @media (pointer: coarse) { .kb { display: none; } }
  .none { margin: 0; padding: 10px; color: var(--dim); font-size: var(--t-small); }
  .lock-note { display: flex; align-items: center; gap: 6px; margin: 0 0 16px; font-size: var(--t-small); color: var(--muted); }
  .lock-note :global(svg) { flex: none; color: var(--dim); }
  @media (max-width: 639.98px) {
    .tools { width: 100%; }
    .find { order: 3; flex: 1 1 100%; width: auto; }
  }
</style>
