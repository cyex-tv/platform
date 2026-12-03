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
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { loadOwned, picked, type Owned } from '$lib/cosmetics/store.svelte';
  import { clean, iso } from '$lib/format';
  import { SELECT_COSMETICS } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail } from '$lib/tool/notices.svelte';

  type Props = { accountId: string; mine: boolean; name: string };
  let { accountId, mine, name }: Props = $props();

  const L = loader(() => loadOwned(accountId, mine));

  let badgeFind = $state('');
  let paintFind = $state('');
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
    {@const badges = owned.badges.filter((b) => match(badgeFind)(b.name))}
    {@const paints = owned.paints.filter((p) => match(paintFind)(p.name))}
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
        <div class="opts" role="radiogroup" aria-labelledby="badge-h" aria-busy={saving}>
          {#if !badgeFind.trim()}
            <label class="opt" class:on={!owned.badgeId}>
              <input type="radio" name="badge" disabled={saving} checked={!owned.badgeId} onchange={() => choose(owned, 'badge', null)} />
              <span class="dot" aria-hidden="true"></span><Icon name="ban" size={18} /><span class="lb">None</span>
            </label>
          {/if}
          {#each badges as b (b.id)}
            {@const locked = isLocked(owned, 'badge', b)}
            <label class="opt" class:on={owned.badgeId === b.id} class:locked title={locked ? `${LOCKED}: you own it, and can show it again once you subscribe.` : undefined}>
              <input type="radio" name="badge" disabled={saving || locked} checked={owned.badgeId === b.id} onchange={() => choose(owned, 'badge', b.id)}
                aria-label={locked ? `${b.name}, ${LOCKED.toLowerCase()}` : undefined} aria-describedby={locked ? 'cos-locked' : undefined} />
              <span class="dot" aria-hidden="true"></span><BadgeIcon badge={b} size={28} />
              <span class="lb"><bdi>{clean(b.name)}</bdi>{#if locked}<span class="why"><Icon name="lock" size={12} />{LOCKED}</span>{/if}</span>
            </label>
          {:else}
            <p class="none">No badge matches “{badgeFind.trim()}”.</p>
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
        <div class="opts" role="radiogroup" aria-labelledby="paint-h" aria-busy={saving}>
          {#if !paintFind.trim()}
            <label class="opt" class:on={!owned.paintId}>
              <input type="radio" name="paint" disabled={saving} checked={!owned.paintId} onchange={() => choose(owned, 'paint', null)} />
              <span class="dot" aria-hidden="true"></span><Icon name="ban" size={18} /><span class="lb">None</span>
            </label>
          {/if}
          {#each paints as p (p.id)}
            {@const locked = isLocked(owned, 'paint', p)}
            <label class="opt" class:on={owned.paintId === p.id} class:locked title={locked ? `${LOCKED}: you own it, and can show it again once you subscribe.` : undefined}>
              <input type="radio" name="paint" disabled={saving || locked} checked={owned.paintId === p.id} onchange={() => choose(owned, 'paint', p.id)}
                aria-label={locked ? `${p.name}, ${LOCKED.toLowerCase()}` : p.name} aria-describedby={locked ? 'cos-locked' : undefined} />
              <span class="dot" aria-hidden="true"></span>
              <span class="lb paint" aria-hidden="true">
                <PaintedName name={preview === 'paint' ? p.name : name} paint={p} />
                {#if locked}<span class="why"><Icon name="lock" size={12} />{LOCKED}</span>{/if}
              </span>
            </label>
          {:else}
            <p class="none">No paint matches “{paintFind.trim()}”.</p>
          {/each}
        </div>
      {/if}
    </section>
    {#if owned.badges.some((b) => isLocked(owned, 'badge', b)) || owned.paints.some((p) => isLocked(owned, 'paint', p))}
      <p class="lock-note" id="cos-locked"><Icon name="lock" size={13} />Locked ones need a running subscription to show in chat. {mine ? 'You keep them' : 'They keep them'}, and can pick them once subscribed.</p>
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

  .opts { display: grid; gap: 2px 8px; grid-template-columns: repeat(auto-fill, minmax(min(200px, 100%), 1fr)); }
  .opt { position: relative; display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 4px 10px; border-radius: var(--radius);
    cursor: pointer; color: var(--muted); font-size: var(--t-small); font-weight: 500; transition: background-color var(--fast), color var(--fast); }
  .opt input { position: absolute; opacity: 0; width: 1px; height: 1px; pointer-events: none; }
  .opt > :global(svg) { flex: none; color: var(--dim); }
  .dot { flex: none; width: 16px; height: 16px; border-radius: 50%; border: 1.5px solid var(--field-border); display: grid; place-items: center; }
  .on { color: var(--text); font-weight: 700; }
  .on .dot { border-color: var(--accent-text); }
  .on .dot::after { content: ''; width: 8px; height: 8px; border-radius: 50%; background: var(--accent-text); }
  .opt:has(input:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .lb { display: grid; min-width: 0; line-height: 1.3; }
  .lb > bdi { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .paint { font-size: var(--t-ui); }
  .none { margin: 0; padding: 10px; color: var(--dim); font-size: var(--t-small); }
  .locked { cursor: not-allowed; }
  .locked :global(.badge) { opacity: .55; }
  .locked .paint { opacity: .7; }
  .why { display: inline-flex; align-items: center; gap: 4px; font-size: var(--t-fine); font-weight: 500; color: var(--dim); white-space: nowrap; }
  .why :global(svg) { flex: none; }
  .lock-note { display: flex; align-items: center; gap: 6px; margin: 0 0 16px; font-size: var(--t-small); color: var(--muted); }
  .lock-note :global(svg) { flex: none; color: var(--dim); }
  @media (hover: hover) { .opt:hover { color: var(--text); } }
  @media (max-width: 639.98px) {
    .tools { width: 100%; }
    .find { order: 3; flex: 1 1 100%; width: auto; }
  }
  @media (forced-colors: active) { .on .dot::after { background: Highlight; } .on .dot { border-color: Highlight; } }
</style>
