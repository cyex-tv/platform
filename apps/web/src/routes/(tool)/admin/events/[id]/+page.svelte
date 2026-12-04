<script lang="ts">
  // One event for staff, in tabs (?s=): Details (edit, publish, end, delete), Set (the event set's
  // emotes and the set editor), Grant (one account or a pasted list, a link to make a code batch),
  // Gift goals (what gifting subscriptions during the event unlocks) and Holders (who holds the set, revoke). The page loads the event by ID (or slug) once; the
  // tabs tell it what changed.
  import { page as route } from '$app/state';
  import { gql } from '$lib/api';
  import { STATE_LABEL } from '$lib/admin/events';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { withParam } from '$lib/admin/ui/pick';
  import LinkTabs from '$lib/components/LinkTabs.svelte';
  import { clean, count } from '$lib/format';
  import type { AdminEventFieldsFragment } from '$lib/gql/graphql';
  import { ADMIN_EVENT } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { can } from '$lib/tool/session.svelte';
  import DetailsTab from './DetailsTab.svelte';
  import GiftGoalsTab from './GiftGoalsTab.svelte';
  import GrantTab from './GrantTab.svelte';
  import HoldersTab from './HoldersTab.svelte';
  import SetTab from './SetTab.svelte';

  const L = loader(async ({ fetch }) => {
    const e = (await gql(ADMIN_EVENT, { slug: route.params.id ?? '' }, fetch)).event;
    if (!e) throw Object.assign(new Error('Not found.'), { code: 'not_found' });
    return e;
  });
  // Bumped when holders change, so the Holders tab asks again.
  let holdersVersion = $state(0);

  const tabs = $derived(
    [
      { id: 'details', label: 'Details', show: true },
      { id: 'set', label: 'Set', show: true },
      { id: 'grant', label: 'Grant', show: can('events.grant') },
      { id: 'goals', label: 'Gift goals', show: canAny('events.manage', 'events.gift_goals', 'events.grant') },
      { id: 'holders', label: 'Holders', show: can('events.grant') || can('events.revoke') },
    ].filter((t) => t.show),
  );
  const section = $derived(tabs.find((t) => t.id === route.url.searchParams.get('s'))?.id ?? 'details');
  const items = $derived(tabs.map((t) => ({ href: withParam(route.url, 's', t.id === 'details' ? null : t.id), label: t.label, current: t.id === section })));

  function changed(e: AdminEventFieldsFragment) {
    L.set(e);
  }
</script>

<svelte:head><title>{L.data ? clean(L.data.title) : 'Event'} - Events - Admin - cyex.tv</title></svelte:head>

<LoadGate source={L} label="Loading event…" home={{ href: '/admin/events', label: 'Back to events' }} missing={{ title: 'Event not found.', body: 'It may have been deleted, or the link may be invalid.' }}>
  {#snippet children(event)}
    <Bar title={event.title} name back={{ href: '/admin/events', label: 'Events' }} count={`${STATE_LABEL[event.state]} · ${count(event.holderCount)} ${event.holderCount === 1 ? 'holder' : 'holders'}`}>
      {#snippet actions()}
        {#if event.state !== 'DRAFT'}<a class="ui-btn secondary small" href="/events/{encodeURIComponent(event.slug)}">View page</a>{/if}
      {/snippet}
      {#snippet tools()}
        <LinkTabs label="Event sections" {items} />
      {/snippet}
    </Bar>
    <div class="stack">
      {#if section === 'details'}
        {#key event.updatedAt}<DetailsTab {event} onchange={changed} />{/key}
      {:else if section === 'set'}
        <SetTab {event} />
      {:else if section === 'grant'}
        <GrantTab {event} ongranted={() => { holdersVersion += 1; void L.reload(); }} />
      {:else if section === 'goals'}
        <GiftGoalsTab {event} />
      {:else}
        <HoldersTab {event}version={holdersVersion} onrevoked={() => void L.reload()} />
      {/if}
    </div>
  {/snippet}
</LoadGate>

<style>
  .stack { display: grid; gap: 0; }
</style>
