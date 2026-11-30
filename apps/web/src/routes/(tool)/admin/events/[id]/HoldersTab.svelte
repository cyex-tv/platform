<script lang="ts">
  // Who holds the event's set, newest first: a search by login or name, where it came from, who
  // granted it and when, and Revoke (events.revoke) behind a confirm dialog. Revoking takes the set
  // back; the event's badges and paints stay (revoke those like any cosmetic).
  import { tick } from 'svelte';
  import { gql } from '$lib/api';
  import AccountLink from '$lib/admin/AccountLink.svelte';
  import { eventMessage, sourceLabel } from '$lib/admin/events';
  import State from '$lib/components/State.svelte';
  import { clean, count, dateTime, iso } from '$lib/format';
  import type { EventHoldersQuery } from '$lib/gql/graphql';
  import { EVENT_HOLDERS, REVOKE_EVENT_SET } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';

  type Holder = EventHoldersQuery['eventHolders']['items'][number];
  let { eventId, version = 0, onrevoked }: { eventId: string; version?: number; onrevoked: () => void } = $props();

  const PER = 25;
  const canRevoke = can('events.revoke');
  let search = $state('');
  let applied = $state('');
  let pageNo = $state(1);

  const L = loader(async ({ fetch }) => {
    void version;
    return (await gql(EVENT_HOLDERS, { eventId, search: applied || null, page: pageNo, perPage: PER }, fetch)).eventHolders;
  });
  const pages = $derived(L.data ? Math.max(1, Math.ceil(L.data.total / PER)) : 1);

  function find(e: SubmitEvent) {
    e.preventDefault();
    applied = search.trim();
    pageNo = 1;
  }

  let dialog: HTMLDialogElement;
  let target = $state<Holder | null>(null);
  let why = $state('');
  let busy = $state(false);
  let problem = $state<string | null>(null);

  async function ask(h: Holder) {
    target = h;
    why = '';
    problem = null;
    dialog.showModal();
    await tick();
    dialog.querySelector<HTMLElement>('button.danger, button[type="submit"]')?.focus();
  }

  async function revoke(e: SubmitEvent) {
    e.preventDefault();
    if (!target || busy) return;
    busy = true;
    problem = null;
    try {
      const took = (await gql(REVOKE_EVENT_SET, { eventId, accountId: target.account.id, reason: why.trim() || null })).revokeEventSet;
      notify(took ? `Set taken back from ${iso(target.account.displayName)}.` : `${iso(target.account.displayName)} didn’t hold the set.`);
      dialog.close();
      await L.reload();
      onrevoked();
    } catch (err) {
      problem = eventMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<section class="adm-flat" aria-labelledby="h-t">
  <h2 class="adm-label" id="h-t">Holders <span class="n">{L.data ? count(L.data.total) : ''}</span></h2>
  <form class="find" onsubmit={find} role="search">
    <input class="ui-input" type="search" aria-label="Search holders" placeholder="Login or name" bind:value={search} />
    <button class="ui-btn secondary small" type="submit">Search</button>
  </form>

  <LoadGate source={L} label="Loading holders…">
    {#snippet children(d)}
      {#if !d.items.length}
        <State title={applied ? 'No holder matches.' : 'Nobody holds this set yet.'}>Grant it on the Grant tab, or open the claim.</State>
      {:else}
        <table class="adm-table stack">
          <thead>
            <tr><th>Account</th><th style="width:100px">Source</th><th>Granted by</th><th style="width:150px">When</th>{#if canRevoke}<th style="width:84px"><span class="sr-only">Actions</span></th>{/if}</tr>
          </thead>
          <tbody>
            {#each d.items as h (h.account.id)}
              <tr data-row>
                <td class="ell" data-l="Account"><AccountLink id={h.account.id} name={h.account.displayName} />{#if h.reason}<span class="sub"><bdi>{clean(h.reason)}</bdi></span>{/if}</td>
                <td data-l="Source">{sourceLabel(h.source)}</td>
                <td class="ell" data-l="Granted by">{#if h.grantedBy}<AccountLink id={h.grantedBy.id} name={h.grantedBy.displayName} />{:else}<span class="dim">Not recorded</span>{/if}</td>
                <td class="dim mono" data-l="When">{dateTime(h.grantedAt)}</td>
                {#if canRevoke}<td><button class="ui-btn ghost small" type="button" onclick={() => ask(h)}>Revoke</button></td>{/if}
              </tr>
            {/each}
          </tbody>
        </table>
        {#if pages > 1}
          <div class="adm-pager">
            <button class="ui-btn secondary small" type="button" disabled={pageNo <= 1} onclick={() => (pageNo -= 1)}>Previous</button>
            <span>Page {count(pageNo)} of {count(pages)}</span>
            <button class="ui-btn secondary small" type="button" disabled={pageNo >= pages} onclick={() => (pageNo += 1)}>Next</button>
          </div>
        {/if}
      {/if}
    {/snippet}
  </LoadGate>
</section>

<dialog class="ui-dialog" bind:this={dialog} aria-labelledby="rv-title">
  <form onsubmit={revoke}>
    <div class="body">
      <h2 id="rv-title">Revoke event set</h2>
      <p>Take the set back from <strong><bdi>{target ? clean(target.account.displayName) : ''}</bdi></strong>? The emotes leave their chat. The event’s badges and paints stay.</p>
      <label class="adm-lv">
        <span class="l">Reason<small>Optional</small></span>
        <span class="v"><input class="ui-input" bind:value={why} maxlength="500" /></span>
      </label>
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    </div>
    <footer>
      <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
      <button class="ui-btn danger" type="submit" disabled={busy}>{busy ? 'Revoking…' : 'Revoke'}</button>
    </footer>
  </form>
</dialog>

<style>
  .n { margin-left: 8px; font-family: var(--font-mono); color: var(--dim); }
  .find { display: flex; gap: 8px; margin-bottom: 8px; max-width: 420px; }
  .find .ui-input { flex: 1; min-width: 0; }
  .stack { table-layout: fixed; }
  .sub { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); color: var(--dim); }
  .mono { font-family: var(--font-mono); }
  #rv-title { margin: 0; font-size: 18px; }
  .problem { margin: 0; font-size: var(--t-small); color: var(--red); }
</style>
