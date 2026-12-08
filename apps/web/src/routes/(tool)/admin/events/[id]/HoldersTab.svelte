<script lang="ts">
  // Who holds the event's set, newest first: a search by login or name, where it came from, who
  // granted it and when, and the event's badges and paints each holder still has. Revoke
  // (events.revoke) takes the set back and leaves the badges and paints; Take back on a badge or
  // paint (cosmetics.grant) takes that one; Take back everything (events.revoke, and
  // cosmetics.grant while the holder has event cosmetics) takes the set and all of them.
  import { tick } from 'svelte';
  import { gql } from '$lib/api';
  import AccountLink from '$lib/admin/AccountLink.svelte';
  import { eventMessage, sourceLabel } from '$lib/admin/events';
  import Dialog from '$lib/components/Dialog.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, dateTime, iso } from '$lib/format';
  import type { AdminEventFieldsFragment, EventHoldersQuery } from '$lib/gql/graphql';
  import { EVENT_HOLDERS, REVOKE_COSMETIC, REVOKE_EVENT_EVERYTHING, REVOKE_EVENT_SET } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';

  type Holder = EventHoldersQuery['eventHolders']['items'][number];
  let { event, version = 0, onrevoked }: { event: AdminEventFieldsFragment; version?: number; onrevoked: () => void } = $props();
  const eventId = $derived(event.id);

  const PER = 25;
  const canRevoke = can('events.revoke');
  const canCosmetics = can('cosmetics.grant');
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

  const held = (h: Holder) => h.badgeIds.length + h.paintIds.length;
  // The names come from the event; an ID it no longer lists is shown as it is.
  const badgeName = (id: string) => event.badges.find((b) => b.id === id)?.name ?? id;
  const paintName = (id: string) => event.paints.find((p) => p.id === id)?.name ?? id;

  // After an action the list asks again, and the page learns the holder count may have changed.
  async function refresh() {
    await L.reload();
    onrevoked();
  }

  let taking = $state<string | null>(null);
  async function takeBack(h: Holder, kind: 'BADGE' | 'PAINT', cosmeticId: string, name: string) {
    if (taking) return;
    taking = `${kind}${cosmeticId}${h.account.id}`;
    try {
      const took = (await gql(REVOKE_COSMETIC, { accountId: h.account.id, kind, cosmeticId, reason: null })).revokeCosmetic;
      notify(took ? `${iso(name)} taken back from ${iso(h.account.displayName)}.` : `${iso(h.account.displayName)} didn’t hold ${iso(name)}.`);
      await refresh();
    } catch (err) {
      notify(eventMessage(err), true);
    } finally {
      taking = null;
    }
  }

  let dialog: Dialog;
  let target = $state<Holder | null>(null);
  let everything = $state(false);
  let why = $state('');
  let busy = $state(false);
  let problem = $state<string | null>(null);

  async function ask(h: Holder, all = false) {
    target = h;
    everything = all;
    why = '';
    problem = null;
    dialog.open();
    await tick();
    dialog.element().querySelector<HTMLElement>('button.danger, button[type="submit"]')?.focus();
  }

  async function revoke(e: SubmitEvent) {
    e.preventDefault();
    if (!target || busy) return;
    busy = true;
    problem = null;
    try {
      const name = iso(target.account.displayName);
      const reason = why.trim() || null;
      if (everything) {
        const out = (await gql(REVOKE_EVENT_EVERYTHING, { eventId, accountId: target.account.id, reason })).revokeEventEverything;
        const n = out.badgeIds.length + out.paintIds.length;
        const parts = [out.set ? 'the set' : '', n ? `${count(n)} ${n === 1 ? 'badge or paint' : 'badges and paints'}` : ''].filter(Boolean);
        notify(parts.length ? `Taken back from ${name}: ${parts.join(' and ')}.` : `${name} held nothing from this event.`);
      } else {
        const took = (await gql(REVOKE_EVENT_SET, { eventId, accountId: target.account.id, reason })).revokeEventSet;
        notify(took ? `Set taken back from ${name}.` : `${name} didn’t hold the set.`);
      }
      dialog.close();
      await refresh();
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
        <State title={applied ? 'No holder matches.' : 'Nobody holds this set yet.'}>
          {applied ? 'Try another login or name.' : 'Grant it on the Grant tab, or open the claim.'}
          {#snippet actions()}{#if applied}<button class="ui-btn secondary" type="button" onclick={() => { search = ''; applied = ''; pageNo = 1; }}>Clear filters</button>{/if}{/snippet}
        </State>
      {:else}
        <table class="adm-table stack">
          <thead>
            <tr><th>Account</th><th style="width:96px">Source</th><th>Granted by</th><th style="width:140px">When</th><th>Badges and paints held</th>{#if canRevoke}<th style="width:190px"><span class="sr-only">Actions</span></th>{/if}</tr>
          </thead>
          <tbody>
            {#each d.items as h (h.account.id)}
              <tr data-row>
                <td class="ell" data-l="Account"><AccountLink id={h.account.id} name={h.account.displayName} />{#if h.reason}<span class="sub"><bdi>{clean(h.reason)}</bdi></span>{/if}</td>
                <td data-l="Source">{sourceLabel(h.source)}</td>
                <td class="ell" data-l="Granted by">{#if h.grantedBy}<AccountLink id={h.grantedBy.id} name={h.grantedBy.displayName} />{:else}<span class="dim">Not recorded</span>{/if}</td>
                <td class="dim mono" data-l="When">{dateTime(h.grantedAt)}</td>
                <td data-l="Held">
                  {#if held(h)}
                    <ul class="held" aria-label="Held from this event">
                      {#each h.badgeIds as id (id)}
                        {@const name = badgeName(id)}
                        <li><span class="kind">Badge</span><bdi>{clean(name)}</bdi>{#if canCosmetics}<button class="ui-btn ghost small" type="button" disabled={taking !== null} aria-label="Take back badge {clean(name)}" onclick={() => takeBack(h, 'BADGE', id, name)}>Take back</button>{/if}</li>
                      {/each}
                      {#each h.paintIds as id (id)}
                        {@const name = paintName(id)}
                        <li><span class="kind">Paint</span><bdi>{clean(name)}</bdi>{#if canCosmetics}<button class="ui-btn ghost small" type="button" disabled={taking !== null} aria-label="Take back paint {clean(name)}" onclick={() => takeBack(h, 'PAINT', id, name)}>Take back</button>{/if}</li>
                      {/each}
                    </ul>
                  {:else}<span class="dim">None</span>{/if}
                </td>
                {#if canRevoke}
                  <td data-l="Actions">
                    <div class="acts">
                      <button class="ui-btn ghost small" type="button" onclick={() => ask(h)}>Revoke</button>
                      <button class="ui-btn ghost small" type="button" disabled={held(h) > 0 && !canCosmetics} aria-describedby={held(h) > 0 && !canCosmetics ? 'h-need' : undefined} onclick={() => ask(h, true)}>Take back everything</button>
                    </div>
                  </td>
                {/if}
              </tr>
            {/each}
          </tbody>
        </table>
        {#if canRevoke && !canCosmetics && d.items.some((h) => held(h) > 0)}
          <p class="ui-hint" id="h-need">Taking back everything needs the cosmetics.grant permission while a holder still has the event’s badges or paints.</p>
        {/if}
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

<Dialog bind:this={dialog} title={everything ? 'Take back everything' : 'Revoke event set'} {busy} guard={!!why.trim()} onsubmit={revoke}>
      {#if everything}
        <p>Take everything this event gave <strong><bdi>{target ? clean(target.account.displayName) : ''}</bdi></strong> back? The emotes leave their chat.</p>
        <ul class="goes" aria-label="What goes">
          <li>The event set</li>
          {#each target?.badgeIds ?? [] as id (id)}<li>Badge <bdi>{clean(badgeName(id))}</bdi></li>{/each}
          {#each target?.paintIds ?? [] as id (id)}<li>Paint <bdi>{clean(paintName(id))}</bdi></li>{/each}
        </ul>
        <p class="ui-hint">Badges and paints they also hold another way stay.</p>
      {:else}
        <p>Take the set back from <strong><bdi>{target ? clean(target.account.displayName) : ''}</bdi></strong>? The emotes leave their chat. The event’s badges and paints stay.</p>
      {/if}
      <label class="adm-lv">
        <span class="l">Reason<small>Optional</small></span>
        <span class="v"><input class="ui-input" bind:value={why} maxlength="500" /></span>
      </label>
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn danger" type="submit" disabled={busy}>{busy ? 'Revoking…' : everything ? 'Take back everything' : 'Revoke'}</button>
  {/snippet}
</Dialog>

<style>
  .n { margin-left: 8px; font-family: var(--font-mono); color: var(--dim); }
  .find { display: flex; gap: 8px; margin-bottom: 8px; max-width: 420px; }
  .find .ui-input { flex: 1; min-width: 0; }
  .stack { table-layout: fixed; }
  .sub { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); color: var(--dim); }
  .mono { font-family: var(--font-mono); }
  .held { display: grid; gap: 2px; margin: 0; padding: 0; list-style: none; }
  .held li { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .held bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .kind { flex: none; font-size: var(--t-fine); color: var(--dim); }
  .acts { display: grid; justify-items: start; gap: 2px; }
  .goes { margin: 0; padding-left: 18px; }
  .problem { margin: 0; font-size: var(--t-small); color: var(--red); }
  .ui-hint { margin: 8px 0 0; }
</style>
