<script lang="ts">
  import { media, PANEL } from '$lib/media.svelte';
  // The one profile page, for everyone, in the Inspector layout (redesign, 2026/11/21): the person
  // (ProfileHeader, flat: name, roles as flags, member since, the owner's or an editor's buttons;
  // the roles replaced the link-copy button, owner rule) heads the left column, then the
  // section tabs (the same public rows for every viewer, rows.ts) and the section. On the right a
  // panel (lib/shell/InspectorLayout, the frame every Inspector page shares; tabs are LinkTabs) shows
  // About (ProfileAbout: connections and editors, collapsed; public, the
  // same for everyone) until an emote tile is picked in Active emotes: then that emote (EmoteInspector, ?e=<id>),
  // and Escape, the close button or back return to About; ← → step through the grid. Under 1100px
  // About sits under the person and tiles open the emote page as anywhere else (in Uploads they always do). The server renders the public
  // page (Uploaded emotes; Emote sets, Cosmetics and Activity are a tab away). In the browser the
  // owner also opens Overview (/overview, the dashboard: the account menu and the first of the
  // owner's tabs), the owner and the account's editors Active emotes (from the dashboard, or
  // the band's button for editors), and the Cosmetics tab becomes the picker for the owner and
  // editors with PROFILE. /editors is the Manage editors page (ManageEditors; the owner's own editors are Settings → Editors). The owner alone also has Account (/account;
  // they moved here from Settings, owner rule 2026/11/22) and Notifications (/notifications, the
  // old /me/notifications: the list on the left, the picked one or the numbers in the panel), tabs
  // nobody else is shown. Sections are paths (/users/<id>/<tab>); the old ?s=<tab> addresses redirect to them (the old ?s=collection to Cosmetics).
  import { setContext } from 'svelte';
  import { afterNavigate, goto, invalidateAll } from '$app/navigation';
  import { page } from '$app/state';
  import Problem from '$lib/components/Problem.svelte';
  import { problemTitle } from '$lib/components/problem';
  import State from '$lib/components/State.svelte';
  import { clean } from '$lib/format';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';
  import InspectorLayout from '$lib/shell/InspectorLayout.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import LinkTabs from '$lib/components/LinkTabs.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { ACTIVITY_READY } from '$lib/profile/activity';
  import { relationState } from '$lib/profile/data.svelte';
  import ProfileHeader from '$lib/profile/ProfileHeader.svelte';
  import ProfileMore from '$lib/profile/ProfileMore.svelte';
  import ProfileAbout from '$lib/profile/ProfileAbout.svelte';
  import EmoteInspector from '$lib/profile/EmoteInspector.svelte';
  import { gql } from '$lib/api';
  import { EMOTE } from '$lib/queries';
  import { count } from '$lib/format';
  import type { PageEmote } from '$lib/components/emote/emote-page';
  import Icon from '$lib/components/Icon.svelte';
  import { adminUserHref, canOpenInAdmin } from '$lib/profile/admin-link';
  import { askedTab, canonicalProfile, canProfile, canSets, holdsDefaultTab, holdsTabStrip, manages, manageEditorsHref, profileTabs, sectionFrom, sectionHref, sectionsFor, staffEditors, type SectionKey } from '$lib/profile/rows';
  import { lazyFailed, lazyKeyFor, lazySection, loadSection } from '$lib/profile/sections/lazy.svelte';
  import { activeHref, channelsOf, pickChannel } from '$lib/profile/active';
  import SwapSetDialog from '$lib/profile/SwapSetDialog.svelte';
  import RestrictionPanel from '$lib/profile/RestrictionPanel.svelte';
  import { can } from '$lib/tool/session.svelte';
  import Uploads from './Uploads.svelte';

  let { data } = $props();
  // The page's h1 is the person's name (below); the sections are h2s.
  setContext('heading-level', 2);
  const name = $derived(clean(data.creator?.displayName ?? ''));
  // Restricted as a whole: the load brings nothing of the account, only whether it ends by itself.
  const whole = $derived(!data.creator && data.restriction?.wholeAccount ? data.restriction : null);
  const wholeTitle = $derived(whole && `This account is ${whole.temporary ? 'temporarily' : 'indefinitely'} restricted.`);
  const rel = relationState(() => data.id);
  const relation = $derived(rel.value);
  const allowed = $derived(sectionsFor(relation, ACTIVITY_READY));
  // The tab in the address (/users/<id>/<tab>); null for the bare address and for a tab the profile doesn't have.
  const asked = $derived(askedTab(page.url.pathname));
  const section = $derived<SectionKey>(sectionFrom(asked, allowed));
  // The load redirects an old ?s= address or an unknown tab on a fresh load; following one inside the app
  // doesn't run it again, so the address is put right here (replacing the entry, nothing scrolls).
  $effect(() => {
    const to = canonicalProfile(page.url);
    if (to) void goto(to, { replaceState: true, noScroll: true, keepFocus: true });
  });
  // The section's chunk: the page's own Uploaded emotes is null; the rest load when first asked for
  // (the page's load already fetched the one in the address) and ahead of time on tab hover or focus.
  const lazyView = $derived({ mine: relation.mine, canProfile: canProfile(relation), manage: relation.perms.has('EMOTE_MANAGE'), signedIn: !!session.me, staff: staffEditors(relation), grant: can('cosmetics.grant') });
  const notes = $derived(section === 'notifications' && relation.mine);
  const lazyKey = $derived(lazyKeyFor(section, lazyView));
  const Lazy = $derived(lazyKey ? lazySection(lazyKey) : undefined);
  $effect(() => {
    if (lazyKey) void loadSection(lazyKey);
  });
  const Panel = $derived(notes ? lazySection('notificationsPanel') : undefined);
  $effect(() => {
    if (notes) void loadSection('notificationsPanel');
  });
  function ahead(ev: Event) {
    const a = (ev.target as Element | null)?.closest?.('nav[aria-label$="profile"] a');
    if (!(a instanceof HTMLAnchorElement)) return;
    const want = sectionFrom(askedTab(new URL(a.href, page.url).pathname), allowed);
    const key = lazyKeyFor(want, lazyView);
    if (key) void loadSection(key);
  }
  // Grants load after the session; give them a moment before falling back to Uploaded emotes.
  let granted = $state(false);
  $effect(() => {
    void data.id;
    granted = false;
    const t = setTimeout(() => (granted = true), 1500);
    return () => clearTimeout(t);
  });
  // A section only the owner or an editor has, asked for before the session is known: wait for it.
  const waiting = $derived(!!asked && asked !== section && (!session.known || (!!session.me && !granted)));

  // ---- The channel's active set (owner rule 2026/12/02): the header's button names it, and opens
  // the set picker for whoever may change it (the owner, editors with sets or channel settings,
  // staff with channels.manage_any); for everyone else it opens the Active emotes tab.
  const chans = $derived(channelsOf(data.profile));
  const chan = $derived(pickChannel(chans, page.url.searchParams));
  const canSwap = $derived(!!session.me && chans.length > 0 && (relation.mine || relation.perms.has('SETS') || relation.perms.has('CHANNELS') || can('channels.manage_any')));
  let swapper = $state<SwapSetDialog>();
  const swap = (p?: string) => swapper?.open(p === 'KICK' ? 'KICK' : p === 'TWITCH' ? 'TWITCH' : chan?.platform);

  const TITLE: Record<SectionKey, string> = { overview: 'Overview', uploads: 'Uploaded emotes', standing: 'Upload standing', active: 'Active emotes', sets: 'Emote sets', cosmetics: 'Cosmetics', activity: 'Activity', notifications: 'Notifications', editors: 'Editors' };

  // The section tabs: the profile's public rows, the off-row section you are on, and the owner's own tabs.
  const tabList = $derived(
    profileTabs(data.id, relation, section, page.url.pathname, ACTIVITY_READY).map((t) =>
      // The public count; whoever manages the account sees pending uploads too, so theirs has none.
      t.href === sectionHref(data.id, 'uploads') && !data.error && !manages(relation) ? { ...t, count: count(data.total) } : t,
    ),
  );

  // ---- The panel's emote: a tile picked in the grid shows on the right (wide screens only). Not in Uploads:
  // there a tile opens the emote's page (owner, 2026/12/24).
  const wide = $derived(media(PANEL).matches && section !== 'uploads');
  const pickedId = $derived(page.url.searchParams.get('e'));
  let picked = $state<{ id: string; emote: PageEmote | null; failed: boolean } | null>(null);
  const cache = new Map<string, PageEmote>();
  $effect(() => {
    const id = pickedId;
    if (!id || !wide) return;
    const known = cache.get(id);
    if (known) {
      picked = { id, emote: known, failed: false };
      return;
    }
    picked = { id, emote: null, failed: false };
    let gone = false;
    gql(EMOTE, { id })
      .then((r) => {
        if (gone) return;
        if (r.emote) cache.set(id, r.emote);
        picked = { id, emote: r.emote ?? null, failed: !r.emote };
      })
      .catch(() => {
        if (!gone) picked = { id, emote: null, failed: true };
      });
    return () => (gone = true);
  });
  let body = $state<HTMLElement>();
  const tileLinks = () => [...(body?.querySelectorAll<HTMLAnchorElement>('a.tile[href^="/emotes/"]') ?? [])];
  const idOf = (a: Element) => decodeURIComponent((a.getAttribute('href') ?? '').match(/^\/emotes\/([^/?#]+)/)?.[1] ?? '');
  // Mark the picked tile (aria-current) while it shows in the panel.
  $effect(() => {
    const id = wide ? pickedId : null;
    void section;
    void picked;
    for (const a of tileLinks()) {
      if (id && idOf(a) === id) a.setAttribute('aria-current', 'true');
      else a.removeAttribute('aria-current');
    }
  });
  let pushed = false;
  function show(id: string | null) {
    const url = new URL(page.url);
    if (id) url.searchParams.set('e', id);
    else url.searchParams.delete('e');
    const replace = !!pickedId;
    if (!pickedId && id) pushed = true;
    void goto(`${url.pathname}${url.search}`, { noScroll: true, keepFocus: true, replaceState: replace });
  }
  function pick(ev: MouseEvent) {
    if (!wide || ev.defaultPrevented || ev.button !== 0 || ev.metaKey || ev.ctrlKey || ev.shiftKey || ev.altKey) return;
    const a = (ev.target as Element | null)?.closest?.('a.tile');
    if (!(a instanceof HTMLAnchorElement) || a.getAttribute('role') === 'checkbox') return;
    const id = idOf(a);
    if (!id) return;
    ev.preventDefault();
    show(id);
  }
  // Focus goes back to the tile the emote came from once About is back (after the navigation,
  // which would otherwise leave focus on the page).
  let refocus: string | null = null;
  afterNavigate(() => {
    const id = refocus;
    refocus = null;
    if (id) requestAnimationFrame(() => tileLinks().find((a) => idOf(a) === id)?.focus());
  });
  function unpick() {
    refocus = pickedId;
    if (pushed) {
      pushed = false;
      history.back();
    } else show(null);
  }
  function onkeydown(ev: KeyboardEvent) {
    if (!pickedId || !wide || ev.defaultPrevented || ev.ctrlKey || ev.metaKey || ev.altKey) return;
    const t = ev.target as HTMLElement;
    if (t.closest('input, textarea, select, [contenteditable="true"], [role="menu"], [role="dialog"], [role="tablist"], nav')) return;
    if (ev.key === 'Escape') {
      ev.preventDefault();
      unpick();
    } else if (ev.key === 'ArrowLeft' || ev.key === 'ArrowRight') {
      const list = tileLinks();
      const i = list.findIndex((a) => idOf(a) === pickedId);
      const next = list[i + (ev.key === 'ArrowRight' ? 1 : -1)];
      if (i < 0 || !next) return;
      ev.preventDefault();
      show(idOf(next));
      next.focus({ preventScroll: false });
    }
  }
</script>

<svelte:window {onkeydown} onpointerover={ahead} onfocusin={ahead} />

{#snippet actions()}
  {#if canSwap}
    <button class="btn btn-s set-btn" type="button" aria-haspopup="dialog" title="Change the active set" onclick={() => swap()}>
      <Icon name="emote" size={15} /><span class="set-name"><bdi>{chan?.set ? clean(chan.set.name) : 'No active set'}</bdi></span><Icon name="chevron-down" size={14} />
    </button>
  {:else if chan?.set}
    <a class="btn btn-s set-btn" href={activeHref(data.id, chan.platform)} aria-current={section === 'active' ? 'page' : undefined} title="Active emotes"><Icon name="emote" size={15} /><span class="set-name"><bdi>{clean(chan.set.name)}</bdi></span></a>
  {/if}
  {#if canOpenInAdmin(session.me)}
    <!-- Staff: straight to this account's admin page, from every tab. Its tooltip opens leftward: centred, it ran under the About column. -->
    <IconButton icon="wrench" label="Open in admin" size="m" variant="outline" tip="bottom-end" href={adminUserHref(data.id)} />
  {/if}
  {#if relation.mine}
    <a class="btn btn-s" href="/me/settings"><Icon name="settings" size={15} />Settings</a>
  {:else if data.creator}
    <ProfileMore accountId={data.id} {name} picture={!!data.creator.avatarCustom} mine={relation.mine} />
  {/if}
{/snippet}

<svelte:head>
  <title>{whole ? 'Account restricted - cyex.tv' : data.creator ? `${section === 'uploads' ? name : `${TITLE[section]} · ${name}`} - cyex.tv` : data.error ? problemTitle('server') : 'Profile not found - cyex.tv'}</title>
  {#if whole}<meta name="robots" content="noindex" />{/if}
</svelte:head>

{#if data.error}
  <ColumnLayout>
    <div class="pad">
      <Problem cause="server" level={1} onretry={() => invalidateAll()} />
    </div>
  </ColumnLayout>
{:else if whole}
  <ColumnLayout>
    <div class="pad">
      <State level={1} role="status" title={wholeTitle ?? ''}>
        {#snippet mark()}<Icon name="lock" size={20} />{/snippet}
        {whole.temporary ? 'Its profile is hidden for the time being.' : 'Its profile stays hidden until staff lift the restriction.'}
        {#snippet actions()}
          <a class="btn btn-s btn-primary" href="/search">Browse emotes</a>
        {/snippet}
      </State>
    </div>
  </ColumnLayout>
{:else if !data.creator}
  <ColumnLayout>
    <div class="pad">
      <State level={1} role="status" title="Profile not found.">
        This account doesn’t exist or has been deleted. Check the link, or browse emotes instead.
        {#snippet actions()}
          <a class="btn btn-s btn-primary" href="/search">Browse emotes</a>
        {/snippet}
      </State>
    </div>
  </ColumnLayout>
{:else}
  {@const account = { id: data.id, displayName: data.creator.displayName, avatar: data.creator.avatar }}
  {@const showing = !!pickedId && wide && section !== 'notifications'}
  <InspectorLayout
    title={notes ? 'Notification' : showing ? 'Selected emote' : 'About'}
    label={notes ? 'Notification details' : showing ? 'Selected emote' : `About ${name}`}
    fold={!showing}
    headPad={false}
    testid="profile-panel"
  >
    {#snippet head()}
      <ProfileHeader {account} {relation} profile={data.profile} seed={data.look} {actions} restriction={relation.mine ? null : data.restriction} facts={false} flat />
      {#if relation.mine}{#key data.id}<RestrictionPanel />{/key}{/if}
    {/snippet}
    {#snippet tabs()}
      <div class="strip" class:deciding={holdsTabStrip(session.known)}><LinkTabs label="{name}’s profile" items={tabList} /></div>
    {/snippet}

    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="body" class:deciding={holdsDefaultTab(asked, session.known)} bind:this={body} onclickcapture={pick}>
      {#if waiting}
        <State kind="loading" title="Loading…" />
      {:else if lazyKey && lazyFailed(lazyKey)}
        <Problem cause="server" level={2} onretry={() => loadSection(lazyKey)} />
      {:else if lazyKey && !Lazy}
        <State kind="loading" title="Loading…" />
      {:else if Lazy && lazyKey === 'overview'}
        {#key data.id}<Lazy accountId={data.id} mine={relation.mine} />{/key}
      {:else if Lazy && lazyKey === 'standing'}
        {#key data.id}<Lazy accountId={data.id} mine={relation.mine} />{/key}
      {:else if Lazy && lazyKey === 'active'}
        {#key data.id}<Lazy accountId={data.id} mine={relation.mine} profile={data.profile} {name} canEdit={relation.mine || relation.perms.has('EMOTES') || relation.perms.has('SETS')} onswap={canSwap ? swap : undefined} />{/key}
      {:else if Lazy && lazyKey === 'sets'}
        {#key data.id}<Lazy accountId={data.id} mine={relation.mine} canCreate={canSets(relation)} {name} />{/key}
      {:else if Lazy && lazyKey === 'picker'}
        {#key data.id}<Lazy accountId={data.id} mine={relation.mine} {name} />{/key}
      {:else if Lazy && lazyKey === 'shown'}
        {#key data.id}<Lazy accountId={data.id} {name} seed={data.look} />{/key}
      {:else if Lazy && lazyKey === 'editors'}
        {#key data.id}<Lazy accountId={data.id} name={data.creator.displayName} {relation} known={rel.known} unread={rel.failed} onretry={rel.retry} />{/key}
      {:else if Lazy && lazyKey === 'notifications'}
        <Lazy />
      {:else if Lazy && lazyKey === 'activity'}
        {#key data.id}<Lazy accountId={data.id} name={data.creator.displayName} full={relation.mine || !!session.me?.permissions.includes('users.view')} />{/key}
      {:else if Lazy && relation.mine}
        <Lazy />
      {:else if Lazy}
        {#key data.id}<Lazy accountId={data.id} name={data.creator.displayName} canUpload={relation.perms.has('EMOTE_UPLOAD')} />{/key}
      {:else}
        {#key data.id}
          <Uploads id={data.id} {name} first={data.items} total={data.total} firstPage={data.uploadsPage} firstPerPage={data.uploadsPerPage} />
        {/key}
      {/if}
    </div>

    {#snippet panelActions()}
      {#if showing && pickedId}
        {#if picked?.id === pickedId && picked.emote}<IconButton icon="open" label="Open full page" size="s" variant="ghost" href="/emotes/{encodeURIComponent(pickedId)}" />{/if}
        <IconButton icon="x" label="Close" size="s" variant="ghost" onclick={unpick} />
      {/if}
    {/snippet}
    {#snippet panel()}
      {#if notes}
        {#if Panel}<Panel />{/if}
      {:else if showing}
        <EmoteInspector head={false} emote={picked?.id === pickedId ? picked.emote : null} failed={picked?.id === pickedId && picked.failed} onclose={unpick} />
      {:else}
        <ProfileAbout accountId={data.id} profile={data.profile} mine={relation.mine && !!session.me} manage={rel.known ? manageEditorsHref(data.id, relation) : null} />
      {/if}
    {/snippet}
  </InspectorLayout>
{/if}

{#if canSwap}<SwapSetDialog bind:this={swapper} {name} channels={chans} onchanged={() => invalidateAll()} />{/if}

<style>
  .set-btn { max-width: 260px; }
  .set-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pad { padding-top: var(--rail-gap); }

  /* The picked emote's tile is ringed in the accent while it shows in the panel. */
  .body :global(a.tile[aria-current='true']) { border-color: var(--accent-border); }

  /* The owner's and staff's own tabs (Overview first) only exist once the session answers, so on a device that was signed in
     the strip keeps its row but shows nothing until then, instead of swapping its tabs under the reader. */
  /* A bare address opens Overview for the owner and staff and Active emotes for everyone else, and only the browser
     knows which: for someone who was signed in last time (app.html's hint) the tab area waits, as a quiet block of
     the tab's usual size, until the session answers. Signed-out visitors can't be either, so they never wait. */
  :global(html[data-signed]) .body.deciding { position: relative; min-height: 70svh; }
  :global(html[data-signed]) .body.deciding > :global(*), :global(html[data-signed]) .strip.deciding { visibility: hidden; }
  :global(html[data-signed]) .body.deciding::before { content: ''; position: absolute; inset: 0 0 auto 0; height: 240px; background: var(--surface-hover);
    border-radius: var(--radius-card); animation: deciding-pulse 1.4s ease-in-out infinite alternate; }
  @keyframes deciding-pulse { from { opacity: .45; } to { opacity: .9; } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .body.deciding::before { animation: none; } }
  :global(html[data-motion='reduce']) .body.deciding::before { animation: none; }
</style>
