<script lang="ts">
  // Your profile's dashboard (Overview, ?s=overview; the account menu and the owner's first tab
  // open it, never the rail, which is public). The crucial
  // things at a glance, each tile a short list that links on to the detailed tab. Channels and the
  // set each shows, notifications, your latest uploads with their state, the latest activity,
  // editors (names), cosmetics (what you show, how many you own), your sets, and your upload
  // standing (karma, ADR 0041: points, streak, the way to instant approval). Every tile loads on
  // its own and fails on its own (one tile's error never empties the page).
  // Staff with accounts.view_private open it on someone else's profile (`mine` false): the same tiles with
  // that account's data (public sets, uploads, channels' active sets, names of editors, karma
  // through accountKarma, activity); what is only the owner's (notifications, owned cosmetics)
  // is left out.
  // Laid out as a dashboard for the full-width site (2026/11/22): the tiles in balanced columns (CSS
  // columns: as many 360px columns as fit, at most four, hairlines between), so no tile leaves a gap
  // beside a taller one. Editors, Notifications, Activity and Sets show only when they hold
  // something (their tabs stay); the others keep an empty hint.
  import { onMount } from 'svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import { gql } from '$lib/api';
  import FactRows from '$lib/components/FactRows.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Section from '$lib/components/Section.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { loadCatalog, loadOwned, looks, NO_LOOK, wantLooks, type Catalog } from '$lib/cosmetics/store.svelte';
  import { inbox, loadInbox } from '$lib/account/inbox.svelte';
  import NotificationRow from '$lib/account/NotificationRow.svelte';
  import { avifFailed, ready, src, stillAvif } from '$lib/emote';
  import { avifSupported } from '$lib/avif-support';
  import { clean, count, dateTime } from '$lib/format';
  import type { KarmaFieldsFragment, MyEmotesQuery } from '$lib/gql/graphql';
  import { ACCOUNT_KARMA, MY_EMOTES, MY_KARMA, SEARCH_BY_OWNER } from '$lib/queries';
  import KarmaStanding from '../KarmaStanding.svelte';
  import { STATE_LABEL } from '$lib/tool/state';
  import { loadActivity, type ActivityItem } from '../activity';
  import ActivityRows from '../ActivityRows.svelte';
  import { isChannel, platformParam } from '../active';
  import SwapSetDialog from '../SwapSetDialog.svelte';
  import { forgetProfile } from '../data.svelte';
  let picker = $state<SwapSetDialog>();
  import { editorsOf, libraryOf, profileOf, publicSetsOf, type Channel, type Editor, type ProfileSet } from '../data.svelte';
  import { notificationsHref, sectionHref } from '../rows';
  import { channelPanelHref } from '$lib/channels/panels';

  let { accountId, mine = true }: { accountId: string; mine?: boolean } = $props();

  type Tile<T> = { data: T | null; failed: boolean };
  const tile = <T,>(): Tile<T> => ({ data: null, failed: false });

  let library = $state<Tile<{ channels: Channel[]; sets: ProfileSet[] }>>(tile());
  let uploads = $state<Tile<MyEmotesQuery['myEmotes']>>(tile());
  let activity = $state<Tile<ActivityItem[]>>(tile());
  // Paints and badges named in the activity open their preview; the catalog is only asked for when one is.
  let catalog = $state<Catalog | null>(null);
  $effect(() => {
    if (!catalog && activity.data?.some((i) => i.kind === 'cosmetics')) loadCatalog().then((c) => (catalog = c), () => {});
  });
  let editors = $state<Tile<{ account: { id: string; displayName: string } }[]>>(tile());
  let owned = $state<Tile<{ badges: number; paints: number }>>(tile());
  let karma = $state<Tile<KarmaFieldsFragment>>(tile());

  const look = $derived(looks[accountId] ?? NO_LOOK);
  // A channel's set by name: from the sets, else (staff) from the profile's active sets.
  let setNames = $state<Record<string, string>>({});
  const setName = (id: string | null | undefined) => library.data?.sets.find((s) => s.id === id)?.name ?? (id ? setNames[id] : null) ?? null;
  const plural = (n: number, word: string) => `${count(n)} ${n === 1 ? word : `${word}s`}`;
  const latestNotes = $derived((inbox.items ?? []).slice(0, 4));

  function load<T>(t: Tile<T>, p: Promise<T>) {
    p.then((d) => {
      t.data = d;
    }).catch(() => {
      t.failed = true;
    });
  }
  onMount(() => {
    if (mine) {
      load(library, libraryOf(accountId, true));
      load(uploads, gql(MY_EMOTES, { page: 1, perPage: 6 }).then((r) => r.myEmotes));
      load(editors, editorsOf(accountId, true));
      load(owned, loadOwned(accountId, true).then((o) => ({ badges: o.badges.length, paints: o.paints.length })));
      load(karma, gql(MY_KARMA, {}).then((r) => r.myKarma));
      if (!inbox.items && !inbox.loading) loadInbox();
    } else {
      // Someone else's account: what the API gives staff for another account.
      const profile = profileOf(accountId);
      load(
        library,
        Promise.all([profile, publicSetsOf(accountId)]).then(([p, sets]) => {
          const active = p?.activeSets ?? [];
          setNames = Object.fromEntries(active.filter((a) => a.setId).map((a) => [a.setId as string, a.setName ?? '']));
          const channels = (p?.identities ?? []).filter(isChannel).map((i) => ({
            platform: i.platform,
            platformChannelId: `${i.platform}:${i.login}`,
            login: i.login,
            activeSetId: active.find((a) => a.platform === i.platform && a.login.toLowerCase() === i.login.toLowerCase())?.setId ?? null,
          }));
          return { channels, sets: sets as unknown as ProfileSet[] };
        }),
      );
      load(uploads, gql(SEARCH_BY_OWNER, { owner: accountId, page: 1, perPage: 6, sort: 'NEW' }).then((r) => r.searchEmotes));
      // Names only, and the manager's full list when the API allows it.
      load(editors, editorsOf(accountId, false).catch(() => profile.then((p) => (p?.editors ?? []).map((e) => ({ account: e })))));
      load(karma, gql(ACCOUNT_KARMA, { accountId }).then((r) => r.accountKarma));
      wantLooks([accountId]);
    }
    load(activity, loadActivity(accountId, null, fetch, {}).then((p) => p.items.slice(0, 5)));
  });
</script>

{#snippet waiting(t: { failed: boolean })}
  {#if t.failed}<p class="ui-hint pad">Couldn’t load this section. Open the tab to try again.</p>
  {:else}<div class="pad" aria-busy="true"><span class="line ui-skeleton"></span><span class="line short ui-skeleton"></span></div>{/if}
{/snippet}

{#snippet more(href: string, label: string)}<a class="more" {href}>{label}<Icon name="chevron-right" size={14} /></a>{/snippet}

<h2 class="sr-only">Overview</h2>

<div class="tiles">
    <Section title="Channels" count={library.data ? count(library.data.channels.length) : undefined} id="ov-ch">
      {#snippet actions()}{#if mine}{@render more(channelPanelHref('settings'), 'Manage')}{/if}{/snippet}
      {#if library.data}
        {#if library.data.channels.length}
          {#if mine}
            <SwapSetDialog bind:this={picker} name="Your channels" channels={library.data.channels.map((c) => ({
              platform: c.platform, login: c.login, set: c.activeSetId ? { id: c.activeSetId, name: setName(c.activeSetId) ?? '' } : null,
            }))} onchanged={() => { forgetProfile(); load(library, libraryOf(accountId, true)); }} />
          {/if}
          <ul class="rows">
            {#each library.data.channels as c (c.platform + c.platformChannelId)}
              {@const set = setName(c.activeSetId)}
              <li>
                <Icon name={platformParam(c.platform)} size={16} />
                <strong class="nm"><bdi>{clean(c.login)}</bdi></strong>
                <span class="sub">{#if set}<a href="/sets/{encodeURIComponent(c.activeSetId ?? '')}"><bdi>{clean(set)}</bdi></a>{:else}No active set{/if}</span>
                {#if mine}<button type="button" class="ui-btn secondary small" aria-label="Change set for {c.login} on {c.platform}" onclick={() => picker?.open(c.platform)}>Change set</button>{/if}
              </li>
            {/each}
          </ul>
        {:else}<p class="ui-hint pad">{mine ? 'No channels yet. Connect Twitch or Kick in Account settings.' : 'No connected channels.'}</p>{/if}
      {:else}{@render waiting(library)}{/if}
    </Section>

    <Section title="Recent uploads" count={uploads.data ? count(uploads.data.total) : undefined} id="ov-up">
      {#snippet actions()}{@render more(sectionHref(accountId, 'uploads'), 'All emotes')}{/snippet}
      {#if uploads.data}
        {#if uploads.data.items.length}
          <ul class="rows">
            {#each uploads.data.items as e (e.id)}
              {@const pic = { host: e.host, animated: e.animated, files: e.files }}
              <li>
                <span class="thumb">{#if ready(pic)}<img src={stillAvif(pic, src(pic, 1), avifSupported())} alt="" width="32" height="32" loading="lazy" decoding="async" onerror={(ev) => avifFailed(ev, src(pic, 1))} />{/if}</span>
                <a class="nm" href="/emotes/{encodeURIComponent(e.id)}"><bdi>{clean(e.name)}</bdi></a>
                <span class="sub ui-mono">{dateTime(e.createdAt)}</span>
                <span class="ui-chip {e.state.toLowerCase()}">{STATE_LABEL[e.state]}</span>
              </li>
            {/each}
          </ul>
        {:else if mine}<p class="ui-hint pad">Your first emote goes here. <a href="/me/upload">Upload an emote</a>.</p>{:else}<p class="ui-hint pad">No uploads yet.</p>{/if}
      {:else}{@render waiting(uploads)}{/if}
    </Section>

    <Section title="Upload standing" count={karma.data?.instantApproval ? 'Instant approval' : undefined} id="ov-ka">
      {#if karma.data}<KarmaStanding karma={karma.data} own={mine} breakdown={sectionHref(accountId, 'standing')} />
      {:else}{@render waiting(karma)}{/if}
    </Section>

    {#if !editors.data || editors.data.length}
    <Section title="Editors" count={editors.data ? count(editors.data.length) : undefined} id="ov-ed">
      {#snippet actions()}{@render more(mine ? '/me/settings/editors' : sectionHref(accountId, 'editors'), 'Manage')}{/snippet}
      {#if editors.data}
        {#if editors.data.length}
          <ul class="rows">
            {#each editors.data.slice(0, 5) as ed (ed.account.id)}
              <li><a class="nm" href="/users/{encodeURIComponent(ed.account.id)}"><PaintedName name={ed.account.displayName} paint={looks[ed.account.id]?.paint} font={looks[ed.account.id]?.fontId} badge={looks[ed.account.id]?.badge} color={looks[ed.account.id]?.nameColor} /></a></li>
            {/each}
          </ul>
        {/if}
      {:else}{@render waiting(editors)}{/if}
    </Section>
    {/if}
    {#if mine && (!inbox.items || latestNotes.length)}
    <Section title="Notifications" count={inbox.count ? `${count(inbox.count)} unread` : undefined} id="ov-no">
      {#snippet actions()}{@render more(notificationsHref(accountId), 'All')}{/snippet}
      {#if inbox.items}
        {#if latestNotes.length}
          <ul class="notes">{#each latestNotes as n (n.id)}<li><NotificationRow note={n} /></li>{/each}</ul>
        {/if}
      {:else}{@render waiting({ failed: !!inbox.error })}{/if}
    </Section>
    {/if}

    {#if !activity.data || activity.data.length}
    <Section title="Recent activity" id="ov-ac">
      {#snippet actions()}{@render more(sectionHref(accountId, 'activity'), 'See all')}{/snippet}
      {#if activity.data}
        {#if activity.data.length}<div class="feed"><ActivityRows items={activity.data} {catalog} /></div>
        {/if}
      {:else}{@render waiting(activity)}{/if}
    </Section>
    {/if}

    <Section title="Cosmetics" id="ov-co">
      {#snippet actions()}{@render more(sectionHref(accountId, 'cosmetics'), mine ? 'Change' : 'See')}{/snippet}
      {#if owned.data || !mine}
        <FactRows items={[
          { label: 'Paint', key: 'paint' },
          { label: 'Badge', value: look.badge ? clean(badgeName(look.badge)) : 'None' },
          ...(owned.data ? [{ label: 'Owned', value: `${plural(owned.data.paints, 'paint')}, ${plural(owned.data.badges, 'badge')}` }] : []),
        ]}>
          {#snippet value(k)}{#if k === 'paint'}{#if look.paint}<PaintedName name={look.paint.name} paint={look.paint} />{:else}None{/if}{/if}{/snippet}
        </FactRows>
      {:else}{@render waiting(owned)}{/if}
    </Section>

    {#if !library.data || library.data.sets.length}
    <Section title="Emote sets" count={library.data ? count(library.data.sets.length) : undefined} id="ov-se">
      {#snippet actions()}{@render more(sectionHref(accountId, 'sets'), 'Sets')}{/snippet}
      {#if library.data}
        {#if library.data.sets.length}
          <ul class="rows">
            {#each library.data.sets.slice(0, 5) as s (s.id)}
              <li><a class="nm" href="/sets/{encodeURIComponent(s.id)}"><bdi>{clean(s.name)}</bdi></a></li>
            {/each}
          </ul>
        {/if}
      {:else}{@render waiting(library)}{/if}
    </Section>
    {/if}
</div>

<style>
  /* The tiles: balanced columns of flat Sections, each opened by a hairline (the tops line up). */
  /* 24px of air each side of the rule, as the two columns of Account and Editors. */
  .tiles { columns: 4 360px; column-gap: 48px; column-rule: 1px solid var(--border); }
  .tiles > :global(.sec) { break-inside: avoid; padding: 14px 16px; margin-bottom: 16px;
    background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card); }
  .more { display: inline-flex; align-items: center; gap: 2px; min-height: 32px; padding: 0 2px 0 8px; border-radius: var(--radius);
    font-size: var(--t-fine); font-weight: 500; color: var(--muted); white-space: nowrap; }
  @media (hover: hover) { .more:hover { color: var(--text); } }
  .rows, .notes { list-style: none; margin: 0; padding: 0; }
  .rows li { display: flex; align-items: center; gap: 12px; min-height: 44px; padding: 4px 0; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .rows li > :global(svg) { color: var(--dim); flex: none; }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; color: var(--text); }
  .sub { flex: none; max-width: 50%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--muted); }
  .sub a { color: var(--muted); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; }
  .thumb { flex: none; display: grid; place-items: center; width: 32px; height: 32px; }
  .thumb img { max-width: 32px; max-height: 32px; width: auto; height: auto; }
  .pad { margin: 0; padding: 12px 0 14px; }
  .pad a { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; }
  .line { display: block; height: 12px; width: 70%; border-radius: var(--radius); }
  .line + .line { margin-top: 8px; }
  .line.short { width: 40%; }
  .notes { border-top: 1px solid var(--border); }
  .feed :global(.feed) { border-top: 0; }
  .feed :global(.item:last-child) { border-bottom: 0; }
</style>
