<script lang="ts">
  // Admin: offline screens (ADR 0093), for offline_screens.remove or .restrict. Three tabs (?tab=): Recent
  // (finished uploads, newest first), Reported (open reports, the longest waiting first) and Removed (what
  // staff took down, from the audit log). A card has the still and the six frames across the clip, so most can
  // be judged without playing; a click on either plays it. Pages load by cursor under what is there.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { gql } from '$lib/api';
  import AccountLink from '$lib/admin/AccountLink.svelte';
  import OfflineScreenActions from '$lib/admin/OfflineScreenActions.svelte';
  import { adminCounts } from '$lib/admin/shell/counts';
  import OfflineScreenPlay from '$lib/admin/OfflineScreenPlay.svelte';
  import { OFFLINE_SCREEN_PERMISSIONS } from '$lib/admin/permissions';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { withParam } from '$lib/admin/ui/pick';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import LoadMore from '$lib/components/LoadMore.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { bytes, clean, count, dateTime } from '$lib/format';
  import type { OfflineScreenQueueQuery, OfflineScreenTab } from '$lib/gql/graphql';
  import { factsLine } from '$lib/offline-screens/check';
  import { LIFT_OFFLINE_SCREEN_BLOCK, OFFLINE_SCREEN_QUEUE } from '$lib/queries';
  import Gate from '$lib/shop/Gate.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can, session } from '$lib/tool/session.svelte';

  type Page = OfflineScreenQueueQuery['offlineScreenQueue'];
  type Entry = Page['items'][number];
  type Tab = 'recent' | 'reported' | 'removed';
  const PER = 24;
  const TABS: { value: Tab; label: string }[] = [
    { value: 'recent', label: 'Recent' },
    { value: 'reported', label: 'Reported' },
    { value: 'removed', label: 'Removed' },
  ];
  const EMPTY: Record<Tab, [string, string]> = {
    recent: ['No offline screens yet.', 'They appear here once one is uploaded.'],
    reported: ['No reported offline screens.', 'Reports from viewers appear here.'],
    removed: ['Nothing removed.', 'Offline screens removed by staff appear here.'],
  };

  const open = $derived(OFFLINE_SCREEN_PERMISSIONS.some((p) => can(p)));
  const mayRemove = $derived(can('offline_screens.remove'));
  const mayRestrict = $derived(can('offline_screens.restrict'));
  const tab = $derived<Tab>(TABS.find((t) => t.value === page.url.searchParams.get('tab'))?.value ?? 'recent');
  const pickTab = (v: Tab) => void goto(withParam(page.url, 'tab', v === 'recent' ? null : v), { replaceState: true, keepFocus: true, noScroll: true });

  const ask = async (t: Tab, after: string | null, f?: typeof fetch): Promise<Page> =>
    (await gql(OFFLINE_SCREEN_QUEUE, { tab: t.toUpperCase() as OfflineScreenTab, after, perPage: PER }, f)).offlineScreenQueue;
  const L = loader(async ({ fetch }) => (open ? ask(tab, null, fetch) : { items: [] as Entry[], next: null }));

  let moreBusy = $state(false);
  let moreError = $state('');
  $effect(() => {
    void tab;
    moreError = '';
  });
  async function more() {
    const at = L.data;
    if (!at?.next || moreBusy) return;
    moreBusy = true;
    moreError = '';
    try {
      const r = await ask(tab, at.next);
      // Another tab, or a fresh list, came in meanwhile: this page belongs to neither.
      if (L.data !== at) return;
      const have = new Set(at.items.map((x) => x.id));
      L.set({ items: [...at.items, ...r.items.filter((x) => !have.has(x.id))], next: r.next });
    } catch (e) {
      if (L.data === at) moreError = e instanceof Error ? e.message : 'Couldn’t load more.';
    } finally {
      moreBusy = false;
    }
  }

  const shared = adminCounts();
  let actions = $state<ReturnType<typeof OfflineScreenActions>>();
  let play = $state<ReturnType<typeof OfflineScreenPlay>>();
  const nameOf = (e: Entry) => clean(e.account?.displayName) || 'Deleted account';
  const target = (e: Entry) => ({ accountId: e.account!.id, name: nameOf(e), id: e.screen?.id ?? null });
  const mine = (e: Entry) => e.account?.id === session.me?.id;

  let lifting = $state<string | null>(null);
  async function lift(e: Entry) {
    if (lifting || !e.sha256) return;
    lifting = e.id;
    try {
      await gql(LIFT_OFFLINE_SCREEN_BLOCK, { sha256: e.sha256 });
      notify('Block lifted. That file can be uploaded again.');
      // The same file may be on several rows; the lines stay where they are.
      if (L.data) L.set({ ...L.data, items: L.data.items.map((x) => (x.sha256 === e.sha256 ? { ...x, blocked: false } : x)) });
    } catch (err) {
      fail(err);
    } finally {
      lifting = null;
    }
  }
  const largest = (e: Entry) => Math.max(0, ...(e.screen?.files ?? []).map((f) => f.bytes));
</script>

<svelte:head><title>Offline screens - Admin - cyex.tv</title></svelte:head>

<Gate permission="offline_screens.remove" any={['offline_screens.restrict']}>
  <Bar title="Offline screens">
    {#snippet tools()}<Segmented label="List" size="s" options={TABS} value={tab} onchange={pickTab} />{/snippet}
  </Bar>

  <LoadGate source={L} label="Loading offline screens…">
    {#snippet children(list)}
      {#if list.items.length === 0}
        <State title={EMPTY[tab][0]}>{EMPTY[tab][1]}</State>
      {:else if tab === 'removed'}
        <table class="adm-table stack">
          <thead><tr><th>Account</th><th>Removed</th><th>By</th><th>Reason</th><th>File</th><th><span class="sr-only">Actions</span></th></tr></thead>
          <tbody>
            {#each list.items as e (e.id)}
              <tr>
                <td class="pk">{#if e.account}<AccountLink id={e.account.id} name={e.account.displayName} />{:else}Deleted account{/if}</td>
                <td data-l="Removed" class="mono when">{dateTime(e.at)}</td>
                <td data-l="By">{#if e.removedBy}<AccountLink id={e.removedBy.id} name={e.removedBy.displayName} />{:else}Unknown{/if}</td>
                <td data-l="Reason" class="reason"><bdi>{e.reasons.map(clean).join(', ')}</bdi></td>
                <td data-l="File" class="file">{e.blocked ? 'Blocked' : 'Not blocked'}</td>
                <td class="act">{#if mayRemove && e.blocked && e.sha256}<Confirm small tone="plain" label="Lift block" name={nameOf(e)} confirm="Click again to lift" busy={lifting === e.id} onconfirm={() => lift(e)} />{/if}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <ul class="cards" aria-label={tab === 'recent' ? 'Recent offline screens' : 'Reported offline screens'}>
          {#each list.items as e (e.id)}
            {@const s = e.screen}
            <li class="card">
              <button class="look" type="button" data-theme="dark" disabled={!s} aria-label="{s?.animated ? 'Play' : 'Open'} the offline screen of {nameOf(e)}" onclick={() => s && play?.open(s, nameOf(e))}>
                <span class="half">{#if s?.posterUrl}<img src={s.posterUrl} alt="" loading="lazy" decoding="async" />{/if}{#if s?.animated}<span class="go"><Icon name="play" size={16} /></span>{/if}</span>
                <span class="half">{#if e.framesUrl}<img src={e.framesUrl} alt="" loading="lazy" decoding="async" />{:else}<span class="still">{s ? 'Still picture' : 'Gone'}</span>{/if}</span>
              </button>
              <div class="body">
                <p class="who"><Avatar src={e.account?.avatar} name={nameOf(e)} size={24} />{#if e.account}<AccountLink id={e.account.id} name={e.account.displayName} />{:else}Deleted account{/if}<span class="at">{dateTime(e.at)}</span></p>
                <p class="facts">{s ? factsLine(s) : ''}{#if largest(e)}{' · '}{bytes(largest(e))}{/if}</p>
                <ul class="adm-flags">
                  <li class:on={e.shown}>{e.shown ? 'Shows now' : 'Not shown now'}</li>
                  {#if s?.flashing}<li class="warn"><Icon name="zap" size={13} />Flashes</li>{/if}
                  {#if e.openReports}<li class="warn"><Icon name="flag" size={13} />{count(e.openReports)} {e.openReports === 1 ? 'report' : 'reports'}</li>{/if}
                </ul>
                {#if tab === 'reported'}
                  <ul class="reasons">{#each e.reasons.slice(0, 3) as r, i (i)}<li title={clean(r)}>“<bdi>{clean(r)}</bdi>”</li>{/each}{#if e.reasons.length > 3}<li class="rest">and {count(e.reasons.length - 3)} more</li>{/if}</ul>
                {/if}
                <div class="acts">
                  {#if e.account && !mine(e)}
                    {#if mayRemove && s}<button class="ui-btn danger small" type="button" onclick={() => actions?.remove(target(e))}>Remove</button>{/if}
                    {#if mayRestrict}<button class="ui-btn secondary small" type="button" onclick={() => actions?.stop(target(e))}>Stop uploads</button>{/if}
                  {:else if mine(e)}<span class="ui-hint">Yours: another member of staff has to act on it.</span>{/if}
                </div>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
      {#if list.items.length}<div class="tail"><LoadMore hasMore={!!list.next} busy={moreBusy} error={moreError} total={list.items.length} onmore={more} /></div>{/if}
    {/snippet}
  </LoadGate>
</Gate>

<OfflineScreenActions bind:this={actions} ondone={() => { shared?.reload(); return L.reload(); }} />
<OfflineScreenPlay bind:this={play} />

<style>
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(380px, 100%), 1fr)); gap: 16px; margin: 0; padding: 0; list-style: none; }
  .card { display: grid; grid-template-rows: auto 1fr; min-width: 0; border: 1px solid var(--border); border-radius: var(--radius-card); overflow: hidden; background: var(--surface); }
  .look { display: grid; grid-template-columns: 1fr 1fr; gap: 1px; width: 100%; padding: 0; border: 0; background: var(--border); color: var(--text); cursor: pointer; }
  .look:disabled { cursor: default; }
  .look:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .half { position: relative; display: grid; place-items: center; aspect-ratio: 16 / 9; min-width: 0; background: var(--bg); }
  .half img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .go { position: relative; display: grid; place-items: center; width: 36px; height: 36px; border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--elevated); }
  @media (hover: hover) { .look:not(:disabled):hover .go { background: var(--elevated-2); } }
  .still { font-size: var(--t-fine); color: var(--muted); }
  .body { display: grid; align-content: start; grid-template-rows: auto auto auto 1fr; gap: 6px; min-width: 0; padding: 12px; }
  .who { display: flex; align-items: center; gap: 8px; min-width: 0; margin: 0; font-size: var(--t-small); font-weight: 600; }
  .who :global(a) { min-width: 0; }
  .at { flex: none; margin-left: auto; font-family: var(--font-mono); font-size: var(--t-fine); font-weight: 400; color: var(--muted); }
  .facts { margin: 0; font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; }
  .reasons { display: grid; align-content: start; gap: 2px; margin: 0; padding: 0; list-style: none; font-size: var(--t-small); color: var(--muted); }
  .reasons li { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .reasons .rest { color: var(--dim); }
  .acts { display: flex; flex-wrap: wrap; align-items: end; gap: 8px; min-height: 36px; }
  .tail { margin-top: 20px; }
  .adm-table { border-top: 0; }
  .when, .file { white-space: nowrap; }
  .reason { overflow-wrap: anywhere; }
  .act { width: 1%; min-width: 96px; text-align: right; white-space: nowrap; }
</style>
