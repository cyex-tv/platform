<script lang="ts">
  // Your profile's dashboard (Overview, ?s=overview; the account menu and the owner's first tab
  // open it, never the rail, which is public). It links on to what only you open: Active
  // emotes, Channels and Notifications. The crucial
  // things at a glance, each tile a short list that links on to the detailed tab. Channels and the
  // set each shows, notifications, your latest uploads with their state, the latest activity,
  // editors (names), cosmetics (what you show, how many you own), your sets, and your upload
  // standing (karma, ADR 0041: points, streak, the way to instant approval). Every tile loads on
  // its own and fails on its own (one tile's error never empties the page).
  // Staff with users.view open it on someone else's profile (`mine` false): the same tiles with
  // that account's data (public sets, uploads, channels' active sets, names of editors, karma
  // through accountKarma, activity); what is only the owner's (notifications, owned cosmetics)
  // is left out.
  // Laid out as a dashboard for the full-width site (2026/11/22): a strip of numbers on top (each a
  // link to its tab), then the tiles in balanced columns (CSS columns: as many 360px columns as
  // fit, at most four, hairlines between), so no tile leaves a gap beside a taller one.
  import { onMount } from 'svelte';
  import { gql } from '$lib/api';
  import FactRows from '$lib/components/FactRows.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Section from '$lib/components/Section.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { loadOwned, looks, NO_LOOK, wantLooks } from '$lib/cosmetics/store.svelte';
  import { inbox, loadInbox } from '$lib/account/inbox.svelte';
  import NotificationRow from '$lib/account/NotificationRow.svelte';
  import { ready, src } from '$lib/emote';
  import { clean, count, dateTime } from '$lib/format';
  import type { KarmaFieldsFragment, MyEmotesQuery } from '$lib/gql/graphql';
  import { ACCOUNT_KARMA, MY_EMOTES, MY_KARMA, SEARCH_BY_OWNER } from '$lib/queries';
  import KarmaStanding from '../KarmaStanding.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { STATE_LABEL } from '$lib/tool/state';
  import { loadActivity, type ActivityItem } from '../activity';
  import ActivityRows from '../ActivityRows.svelte';
  import { editorsOf, libraryOf, profileOf, publicSetsOf, type Channel, type Editor, type ProfileSet } from '../data.svelte';
  import { notificationsHref, sectionHref } from '../rows';

  let { accountId, mine = true }: { accountId: string; mine?: boolean } = $props();

  type Tile<T> = { data: T | null; failed: boolean };
  const tile = <T,>(): Tile<T> => ({ data: null, failed: false });

  let library = $state<Tile<{ channels: Channel[]; sets: ProfileSet[] }>>(tile());
  let uploads = $state<Tile<MyEmotesQuery['myEmotes']>>(tile());
  let activity = $state<Tile<ActivityItem[]>>(tile());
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
          const channels = (p?.identities ?? []).map((i) => ({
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

<PageHead title="Overview" line={mine ? 'Your channels, uploads, editors and what happened lately, at a glance. Only you see this page.' : 'Their channels, uploads, editors and what happened lately, at a glance. Only you and other staff see this page.'}>
  {#snippet actions()}
    {#if mine}<a class="btn btn-s" href={sectionHref(accountId, 'active')}><Icon name="zap" size={15} />Active emotes</a>{/if}
  {/snippet}
</PageHead>

{#snippet stat(label: string, value: number | null | undefined, href: string, failed = false)}
  <li><a {href}><span class="st-l">{label}</span><span class="st-n">{#if value != null}{count(value)}{:else if failed}–{:else}<span class="st-sk ui-skeleton" aria-hidden="true"></span><span class="sr-only">Loading</span>{/if}</span></a></li>
{/snippet}

<div class="stats-box"><ul class="stats" aria-label="Stats">
  {@render stat('Uploads', uploads.data?.total, sectionHref(accountId, 'uploads'), uploads.failed)}
  {@render stat('Channels', library.data?.channels.length, '/me/channels', library.failed)}
  {@render stat('Emote sets', library.data?.sets.length, sectionHref(accountId, 'sets'), library.failed)}
  {@render stat('Editors', editors.data?.length, sectionHref(accountId, 'editors'), editors.failed)}
  {#if mine}
    {@render stat('Unread', inbox.items ? inbox.count : null, notificationsHref(accountId), !!inbox.error)}
    {@render stat('Paints owned', owned.data?.paints, sectionHref(accountId, 'cosmetics'), owned.failed)}
  {:else}
    {@render stat('Activity', activity.data?.length, sectionHref(accountId, 'activity'), activity.failed)}
    {@render stat('Karma', karma.data?.points, sectionHref(accountId, 'standing'), karma.failed)}
  {/if}
</ul></div>

<div class="tiles">
    <Section title="Channels" count={library.data ? count(library.data.channels.length) : undefined} id="ov-ch">
      {#snippet actions()}{#if mine}{@render more('/me/channels', 'Manage')}{/if}{/snippet}
      {#if library.data}
        {#if library.data.channels.length}
          <ul class="rows">
            {#each library.data.channels as c (c.platform + c.platformChannelId)}
              {@const set = setName(c.activeSetId)}
              <li>
                <Icon name={c.platform === 'KICK' ? 'kick' : 'twitch'} size={16} />
                <strong class="nm"><bdi>{clean(c.login)}</bdi></strong>
                <span class="sub">{#if set}<a href="/sets/{encodeURIComponent(c.activeSetId ?? '')}"><bdi>{clean(set)}</bdi></a>{:else}No active set{/if}</span>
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
                <span class="thumb">{#if ready(pic)}<img src={src(pic, 1)} alt="" loading="lazy" />{/if}</span>
                <a class="nm" href="{mine ? '/me/emotes/' : '/emotes/'}{encodeURIComponent(e.id)}"><bdi>{clean(e.name)}</bdi></a>
                <span class="sub ui-mono">{dateTime(e.createdAt)}</span>
                <span class="ui-chip {e.state.toLowerCase()}">{STATE_LABEL[e.state]}</span>
              </li>
            {/each}
          </ul>
        {:else if mine}<p class="ui-hint pad">No uploads yet. <a href="/me/upload">Upload your first emote</a>.</p>{:else}<p class="ui-hint pad">No uploads yet.</p>{/if}
      {:else}{@render waiting(uploads)}{/if}
    </Section>

    <Section title="Upload standing" count={karma.data?.instantApproval ? 'Instant approval' : undefined} id="ov-ka">
      {#if karma.data}<KarmaStanding karma={karma.data} own={mine} breakdown={sectionHref(accountId, 'standing')} />
      {:else}{@render waiting(karma)}{/if}
    </Section>

    <Section title="Editors" count={editors.data ? count(editors.data.length) : undefined} id="ov-ed">
      {#snippet actions()}{@render more(sectionHref(accountId, 'editors'), 'Manage')}{/snippet}
      {#if editors.data}
        {#if editors.data.length}
          <ul class="rows">
            {#each editors.data.slice(0, 5) as ed (ed.account.id)}
              <li><a class="nm" href="/users/{encodeURIComponent(ed.account.id)}"><PaintedName name={ed.account.displayName} paint={looks[ed.account.id]?.paint} badge={looks[ed.account.id]?.badge} /></a></li>
            {/each}
          </ul>
        {:else}<p class="ui-hint pad">{mine ? 'No editors yet. Editors can manage your sets and emotes for you.' : 'No editors.'}</p>{/if}
      {:else}{@render waiting(editors)}{/if}
    </Section>
    {#if mine}
    <Section title="Notifications" count={inbox.count ? `${count(inbox.count)} unread` : undefined} id="ov-no">
      {#snippet actions()}{@render more(notificationsHref(accountId), 'All')}{/snippet}
      {#if inbox.items}
        {#if latestNotes.length}
          <ul class="notes">{#each latestNotes as n (n.id)}<li><NotificationRow note={n} variant="dense" /></li>{/each}</ul>
        {:else}<p class="ui-hint pad">No new notifications. Review updates, editor changes, and cosmetics appear here.</p>{/if}
      {:else}{@render waiting({ failed: !!inbox.error })}{/if}
    </Section>
    {/if}

    <Section title="Recent activity" id="ov-ac">
      {#snippet actions()}{@render more(sectionHref(accountId, 'activity'), 'See all')}{/snippet}
      {#if activity.data}
        {#if activity.data.length}<div class="feed"><ActivityRows items={activity.data} subject={accountId} /></div>
        {:else}<p class="ui-hint pad">No activity yet. Changes to {mine ? 'your' : 'their'} sets, emotes, cosmetics, and editors appear here.</p>{/if}
      {:else}{@render waiting(activity)}{/if}
    </Section>

    <Section title="Cosmetics" id="ov-co">
      {#snippet actions()}{@render more(sectionHref(accountId, 'cosmetics'), mine ? 'Change' : 'See')}{/snippet}
      {#if owned.data || !mine}
        <FactRows items={[
          { label: 'Paint', key: 'paint' },
          { label: 'Badge', value: look.badge ? clean(look.badge.name) : 'None' },
          ...(owned.data ? [{ label: 'Owned', value: `${plural(owned.data.paints, 'paint')}, ${plural(owned.data.badges, 'badge')}`, mono: false }] : []),
        ]}>
          {#snippet value(k)}{#if k === 'paint'}{#if look.paint}<PaintedName name={look.paint.name} paint={look.paint} />{:else}None{/if}{/if}{/snippet}
        </FactRows>
      {:else}{@render waiting(owned)}{/if}
    </Section>

    <Section title="Emote sets" count={library.data ? count(library.data.sets.length) : undefined} id="ov-se">
      {#snippet actions()}{@render more(sectionHref(accountId, 'sets'), 'Sets')}{/snippet}
      {#if library.data}
        {#if library.data.sets.length}
          <ul class="rows">
            {#each library.data.sets.slice(0, 5) as s (s.id)}
              <li><a class="nm" href="/sets/{encodeURIComponent(s.id)}"><bdi>{clean(s.name)}</bdi></a></li>
            {/each}
          </ul>
        {:else}<p class="ui-hint pad">No sets yet.</p>{/if}
      {:else}{@render waiting(library)}{/if}
    </Section>
</div>

<style>
  /* The numbers: one sheet of cells sharing hairlines. Six cells, so the rows always come out
     even: six in a row when they fit at 150px each, else three, else two (never five and one). */
  .stats-box { container-type: inline-size; margin: 0 0 24px; }
  .stats { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr));
    border-top: 1px solid var(--border); border-left: 1px solid var(--border); }
  @container (min-width: 450px) { .stats { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  @container (min-width: 900px) { .stats { grid-template-columns: repeat(6, minmax(0, 1fr)); } }
  .stats li { min-width: 0; border-right: 1px solid var(--border); border-bottom: 1px solid var(--border); }
  .stats a { display: grid; gap: 6px; padding: 12px 14px; color: var(--text); }
  @media (hover: hover) and (pointer: fine) { .stats a:hover { background: var(--surface-hover); } }
  .stats a:focus-visible { outline-offset: -2px; }
  .st-l { font-size: var(--t-label, 12px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .st-n { font-size: 22px; font-weight: 600; line-height: 1; font-variant-numeric: tabular-nums; min-height: 22px; }
  .st-sk { display: block; width: 48px; height: 18px; border-radius: var(--radius); }
  /* The tiles: balanced columns of flat Sections, each opened by a hairline (the tops line up). */
  /* 24px of air each side of the rule, as the two columns of Account and Editors. */
  .tiles { columns: 4 360px; column-gap: 48px; column-rule: 1px solid var(--border); }
  .tiles > :global(.sec) { break-inside: avoid; border-top: 1px solid var(--border); }
  .more { display: inline-flex; align-items: center; gap: 2px; min-height: 32px; padding: 0 2px 0 8px; border-radius: var(--radius);
    font-size: var(--t-fine); font-weight: 500; color: var(--muted); white-space: nowrap; }
  @media (hover: hover) and (pointer: fine) { .more:hover { color: var(--text); } }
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
  /* One look for every key/value row here: labels muted and regular, values sans at 600 with
     tabular numbers (mono stays for IDs and dates, which set it themselves). */
  .tiles :global(dt) { font-weight: 400; color: var(--muted); }
  .tiles :global(dd) { font-family: var(--font-ui, var(--font)); font-weight: 600; font-variant-numeric: tabular-nums; }
  .tiles :global(dd .ui-mono), .tiles :global(dd .mono) { font-family: var(--font-mono); }
  .feed :global(.item:last-child) { border-bottom: 0; }
</style>
