<script lang="ts">
  // A set, for anyone with the link (ADR 0017): listed and unlisted sets open signed out, a
  // private one answers like a missing one. The Inspector shape (redesign, 2026/11/21): the name,
  // owner and size head the left column, then search inside the set and the emotes in the browse
  // grid (BrowseGrid: the same tiles, tile menu, Select mode with its bar, + to add to the set
  // you are adding to, drag to a set). On the right a panel: the actions (clone it into your own
  // sets, copy the link, edit it when it is yours), its facts and its editors (for whoever may see
  // them: the owner, its editors, staff). Under 1100px the actions sit in the head and the rest of
  // the panel folds above the grid. The ⋯ next to the name, or a right-click on it, opens the set
  // menu (SetActions): copy link, copy ID, set active, delete. This is the one page a set has (ADR
  // 0107): whoever may change it also gets Edit (name, capacity, tags) and the tabs Add emotes,
  // Themes and Activity next to its emotes; `?tab=add` opens one of them.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { untrack } from 'svelte';
  import { ApiError, gql } from '$lib/api';
  import Avatar from '$lib/components/Avatar.svelte';
  import LoadMore from '$lib/components/LoadMore.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import PanelBlock from '$lib/components/PanelBlock.svelte';
  import State from '$lib/components/State.svelte';
  import CopyLink from '$lib/components/CopyLink.svelte';
  import BrowseGrid from '$lib/components/browse/BrowseGrid.svelte';
  import SelectBar from '$lib/components/browse/SelectBar.svelte';
  import SelectSwitch from '$lib/components/browse/SelectSwitch.svelte';
  import { all, CAP, EMPTY, toggle, type Selection, type Step } from '$lib/components/browse/selection';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks, wantLooks } from '$lib/cosmetics/store.svelte';
  import { clean, count, date } from '$lib/format';
  import { legacyRedirect } from '$lib/ids';
  import { PUBLIC_SET, REMOVE_SET_EDITOR, REMOVE_SET_EMOTE, SET_EDITORS, SET_MENU } from '$lib/queries';
  import Capacity from '$lib/components/Capacity.svelte';
  import FactRows from '$lib/components/FactRows.svelte';
  import { filterMembers, fillPercent } from '$lib/sets/public';
  import RestNote from '$lib/sets/RestNote.svelte';
  import SetSort from '$lib/sets/SetSort.svelte';
  import { sortMembers, type SetSort as Sort } from '$lib/sets/sort';
  import { isBig, isCut, publicSet, readSet, wholeSet } from '$lib/sets/whole';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';
  import InspectorLayout from '$lib/shell/InspectorLayout.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import AddEmotes from '$lib/tool/AddEmotes.svelte';
  import { canAny } from '$lib/tool/can-any';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { covers, grantOn, scopeOf, setAccess } from '$lib/tool/editors';
  import SetHistory from '$lib/tool/SetHistory.svelte';
  import SetThemes from '$lib/tool/SetThemes.svelte';
  import { session } from '$lib/tool/session.svelte';
  import type { EditorPermission, PublicSetQuery, SetEditorsQuery, SetMenuQuery, UpdateSetMutation } from '$lib/gql/graphql';
  import CloneDialog from './CloneDialog.svelte';
  import NameClashes from '$lib/sets/NameClashes.svelte';
  import EditSetDialog from '$lib/sets/EditSetDialog.svelte';
  import { openNames } from '$lib/sets/names.svelte';
  import SetActions, { forgetSetMenus, type SetChange } from '$lib/sets/SetActions.svelte';
  import { sectionHref } from '$lib/profile/rows';
  import { forgetProfile } from '$lib/profile/data.svelte';
  import { deleteRule, staffEditsSet, type MenuExtras } from '$lib/components/browse/menu-extras.svelte';
  import type { CardEmote } from '$lib/components/EmoteTile.svelte';
  import { target as sets } from '$lib/components/browse/target.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { SvelteSet } from 'svelte/reactivity';

  type PageSet = NonNullable<PublicSetQuery['set']>;
  let { data } = $props();

  // The server can't see a private set (no session cookie), so when it found nothing the browser
  // asks once more: its owner and editors get the page.
  let late = $state<{ id: string; set: PageSet | null; error: string } | null>(null);
  let rereads = $state(0);
  $effect(() => {
    void rereads;
    if (data.set) return;
    const id = data.id;
    let gone = false;
    (async () => {
      let set: PageSet | null = null;
      let error = '';
      late = null;
      try {
        set = (await gql(PUBLIC_SET, publicSet(id))).set ?? null;
      } catch (e) {
        error = e instanceof ApiError ? e.message : 'Couldn’t load the set. Try again.';
      }
      if (gone) return;
      late = { id, set, error };
      // Found only now (the server could not see it): an old ULID link still ends on the snowflake address.
      const moved = legacyRedirect('sets', id, set?.id, page.url.search);
      if (moved) void goto(moved, { replaceState: true });
    })();
    return () => (gone = true);
  });
  const asked = $derived(data.set ? null : late?.id === data.id ? late : undefined);
  // Read again in the browser after a change made here.
  let fresh = $state.raw<{ id: string; set: PageSet } | null>(null);
  const read = $derived(data.set ?? asked?.set ?? null);
  const base = $derived(fresh && fresh.id === read?.id ? fresh.set : read);
  // A very big set comes without its emotes: they are read here in pages, and show as they come.
  const cut = $derived(base && isCut(base) ? `${base.id}:${base.version}` : '');
  let rest = $state.raw<{ id: string; emotes: PageSet['emotes']; done: boolean; error: string } | null>(null);
  let tries = $state(0);
  $effect(() => {
    void tries;
    const set = cut ? untrack(() => base) : null;
    if (!set) return;
    const ctl = new AbortController();
    const { id } = set;
    let had = untrack(() => (rest?.id === id ? rest.emotes : []));
    rest = { id, emotes: had, done: false, error: '' };
    wholeSet(set, {
      signal: ctl.signal,
      onpart: (emotes) => {
        if (emotes.length > had.length) rest = { id, emotes: (had = emotes), done: false, error: '' };
      },
    }).then(
      ({ emotes }) => {
        if (!ctl.signal.aborted) rest = { id, emotes, done: true, error: '' };
      },
      (e) => {
        if (!ctl.signal.aborted) rest = { id, emotes: had, done: false, error: e instanceof ApiError ? e.message : 'Couldn’t load the emotes. Try again.' };
      },
    );
    return () => ctl.abort();
  });
  const s = $derived(base && cut && rest?.id === base.id ? { ...base, emotes: rest.emotes } : base);
  const big = $derived(!!base && isBig(base));
  /** Not all of its emotes are here; `restError`: and the rest didn't come. */
  const partial = $derived(!!cut && !(rest?.id === base?.id && rest?.done));
  const restError = $derived(partial && rest?.id === base?.id ? (rest?.error ?? '') : '');
  const sid = $derived(s?.id);
  const rawName = $derived(s?.name ?? '');
  const capacity = $derived(s?.capacity ?? 0);
  const name = $derived(s ? clean(rawName) : '');
  const owner = $derived(s?.owner ?? null);
  const mine = $derived(!!s && !!session.me && session.me.id === s.owner?.id);
  const used = $derived(s ? Math.max(s.slotsUsed, s.emotes.length) : 0);
  const pct = $derived(s ? fillPercent(used, capacity) : 0);
  // Every set is public; staff can still take one off the listings (moderation).
  const unlisted = $derived(s?.visibility === 'UNLISTED');
  const KIND: Record<string, string> = { CHANNEL: 'Channel set', PERSONAL: 'Personal set', GLOBAL: 'Global set', EVENT: 'Event set' };

  // Emotes taken out of the set or deleted from the tile menu, until the page is read again.
  const gone = new SvelteSet<string>();
  /** Slots (names in the set) taken out: one emote can be in the set under several names. */
  const goneNames = new SvelteSet<string>();
  let again: AbortController | null = null;
  $effect(() => {
    void sid;
    return () => again?.abort();
  });
  /** Reads the set again: emotes were added, restored or renamed here. */
  async function reload() {
    const id = s?.id;
    if (!id) return;
    again?.abort();
    const { signal } = (again = new AbortController());
    try {
      const set = await readSet(id, { signal });
      if (!set || signal.aborted || s?.id !== id) return;
      fresh = { id, set };
      gone.clear();
      goneNames.clear();
    } catch {
      if (signal.aborted) return;
      notify('Couldn’t refresh the set. Reload the page to see the change.', true);
    }
    forgetProfile('library:');
    if (sets.sets) void sets.refresh();
  }
  const members = $derived((s?.emotes ?? []).filter((m) => !gone.has(m.emote.id) && !goneNames.has(m.name)));
  let query = $state('');
  const needle = $derived(query.trim());
  // View only: the sort changes what is drawn, not the set.
  let sortBy = $state<Sort>('default');
  // Until all of a big set is here it keeps its own order: more emotes only come after the ones shown.
  const shown = $derived(sortMembers(filterMembers(members, query), partial ? 'default' : sortBy));
  const total = $derived(partial ? used : members.length);
  const doing = $derived(needle ? 'search' : sortBy === 'name' || sortBy === 'newest' ? 'sort' : 'load');
  // Tiles show the name in the set (and the emote's own name stays in its page). A set can hold
  // a thousand emotes: the page draws them a step at a time (the search above still looks
  // through all of them), so a big set doesn't put a thousand tiles in at once.
  const STEP = 120;
  let limit = $state(STEP);
  $effect(() => {
    void needle;
    limit = STEP;
  });
  const drawn = $derived(shown.slice(0, limit));
  const cards = $derived(drawn.map((m) => ({ ...m.emote, shownName: m.name !== m.emote.name ? m.name : undefined, addedAt: m.addedAt })));

  // ---- What you may change: the API says it (nothing is asked signed out). `range` comes back only
  // for people who may change the set, a per-set editor included.
  let menuFor = $state.raw<{ id: string; data: SetMenuQuery } | null>(null);
  let asks = $state(0);
  $effect(() => {
    const id = s?.id;
    void asks;
    if (!id || !session.me) return;
    let stop = false;
    gql(SET_MENU, { id })
      .then((r) => {
        if (!stop) menuFor = { id, data: r };
      })
      .catch(() => {});
    return () => (stop = true);
  });
  const rights = $derived(session.me && menuFor && menuFor.id === s?.id ? menuFor.data : null);
  const range = $derived(rights?.setCapacityRange ?? null);

  // ---- Its editors: the API answers the owner, the set's editors and staff; anyone else sees no block.
  let editors = $state<{ id: string; list: SetEditorsQuery['setEditors'] } | null>(null);
  $effect(() => {
    const id = s?.id;
    if (!id || !session.me) return;
    if (!mine && !range && !canAny('sets.edit_any', 'sets.edit_entries')) return;
    let gone = false;
    gql(SET_EDITORS, { id })
      .then((r) => {
        if (!gone) editors = { id, list: r.setEditors };
      })
      .catch(() => {});
    return () => (gone = true);
  });
  const editorList = $derived(editors && editors.id === s?.id ? editors.list : null);
  $effect(() => {
    if (editorList?.length) wantLooks(editorList.slice(0, 10).map((e) => e.id));
  });

  // ---- The tile menu here: "Remove from this set" for whoever may change its emotes (the owner,
  // its editors: the set is among the ones you can add to; staff with the set's permission), and
  // "Delete emote" for who may delete the emote. The API checks both again.
  const mayDelete = deleteRule();
  const asTarget = $derived(s ? sets.sets?.find((x) => x.id === s.id) : undefined);
  $effect(() => {
    if (session.me) sets.ensure();
  });
  const staff = $derived(!!s && (canAny('sets.edit_any') || (s.kind === 'GLOBAL' && canAny('global_set.edit')) || (s.kind === 'EVENT' && canAny('events.manage', 'events.edit'))));
  const setEditor = $derived(!!editorList?.some((e) => e.id === session.me?.id));
  const held = $derived.by<ReadonlySet<EditorPermission>>(() => {
    const grant = rights?.editorOf?.find((g) => g.account.id === s?.owner?.id);
    return s && !mine && grant && covers(scopeOf(grant), s.id) ? grantOn(rights?.editorOf ?? [], s.owner?.id, session.me?.id) : new Set();
  });
  const access = $derived(setAccess({ owner: mine, setEditor, staff, held, entries: canAny('sets.edit_entries') }));
  const canChange = $derived(!!s && !!session.me && (access.emotes || !!asTarget || staffEditsSet(s.kind)));
  // An account's own personal set keeps its name; further ones have their own.
  const canName = $derived(access.rename && (s?.kind !== 'PERSONAL' || s.isExtra));
  const canEdit = $derived(!!s && !!session.me && (access.rename || !!range));
  const personalOnly = $derived(s?.kind === 'PERSONAL' || s?.kind === 'EVENT');

  // ---- The tabs, for whoever may change the emotes.
  type Tab = 'emotes' | 'add' | 'themes' | 'activity';
  let picked = $state<Tab>((page.url.searchParams.get('tab') as Tab | null) ?? 'emotes');
  const tabs = $derived<{ value: Tab; label: string }[]>([
    { value: 'emotes', label: 'Emotes' },
    { value: 'add', label: 'Add emotes' },
    ...(s?.kind === 'CHANNEL' ? [{ value: 'themes' as const, label: 'Themes' }] : []),
    { value: 'activity', label: 'Activity' },
  ]);
  const tab = $derived<Tab>(canChange && tabs.some((t) => t.value === picked) ? picked : 'emotes');
  function show(t: Tab) {
    if (t !== 'emotes') setSelecting(false);
    picked = t;
  }
  const taken = $derived(new Set(members.map((m) => m.emote.id)));
  const names = $derived(new Set(members.map((m) => m.name)));

  function namesHere(e: CardEmote) {
    if (!s) return;
    openNames({ set: { id: s.id, label: name }, emote: { id: e.id, name: e.name, owner: e.owner?.displayName, picture: e }, onchange: () => void reload() });
  }

  // ---- Edit: the name, the capacity and the tags.
  let editor = $state<EditSetDialog>();
  function saved(now: UpdateSetMutation['updateSet']) {
    if (!s) return;
    fresh = { id: s.id, set: { ...(cut && base ? base : s), name: now.name, capacity: now.capacity, capacityOverride: now.capacityOverride, tags: now.tags } };
    forgetProfile('library:');
    forgetSetMenus();
    asks += 1;
    if (sets.sets) void sets.refresh();
    notify('Set saved.');
  }

  async function leave() {
    if (!s || !session.me) return;
    try {
      await gql(REMOVE_SET_EDITOR, { setId: s.id, accountId: session.me.id });
      notify(`You’re no longer an editor of ${name}.`);
      editors = null;
      forgetSetMenus();
      asks += 1;
      if (sets.sets) void sets.refresh();
    } catch (e) {
      notify(e instanceof ApiError ? e.message : 'Couldn’t leave the set. Try again.', true);
    }
  }
  async function removeHere(_ids: string[], tiles: CardEmote[]) {
    if (!s) return;
    // Each tile is one slot: its name in the set.
    const slots = tiles.map((e) => ({ id: e.id, name: e.shownName ?? e.name }));
    if (asTarget) {
      for (const out of await sets.takeSlots(asTarget, slots.map((x) => x.name))) goneNames.add(out.name);
      return;
    }
    let failed = '';
    let n = 0;
    for (const slot of slots) {
      try {
        await gql(REMOVE_SET_EMOTE, { setId: s.id, emoteId: slot.id, name: slot.name });
        goneNames.add(slot.name);
        n += 1;
      } catch (e) {
        failed = e instanceof ApiError ? e.message : 'Couldn’t remove the emote. Try again.';
      }
    }
    if (n) notify(n === 1 ? `Removed from ${name}.` : `Removed ${count(n)} from ${name}.`);
    if (failed) notify(failed, true);
  }
  const extras = $derived<MenuExtras>({
    here: canChange && s ? { id: s.id, remove: removeHere, names: namesHere } : null,
    deletable: mayDelete,
    ondeleted: (id) => gone.add(id),
  });

  // ---- Select mode (the browse grid's): picked ids in the order picked, up to CAP.
  let selecting = $state(false);
  let sel = $state.raw<Selection>(EMPTY);
  const order = $derived(cards.map((e) => e.id));
  let note = $state('');
  let noteTimer: ReturnType<typeof setTimeout> | undefined;
  function step(x: Step) {
    if (x.sel !== sel && !x.refused) note = '';
    sel = x.sel;
    if (x.refused) {
      note = `You can select up to ${CAP} emotes at a time. Add these first, then select more.`;
      clearTimeout(noteTimer);
      noteTimer = setTimeout(() => (note = ''), 4000);
    }
  }
  function setSelecting(on: boolean, id?: string) {
    selecting = on;
    if (!on) sel = EMPTY;
    else if (id && !sel.ids.includes(id)) step(toggle(sel, id));
  }
  function unpick(done: string[]) {
    note = '';
    sel = { ...sel, ids: sel.ids.filter((id) => !done.includes(id)) };
    return sel.ids;
  }
  // Escape clears the picks (then leaves Select mode); Ctrl/⌘+A picks what is shown.
  function onkeydown(e: KeyboardEvent) {
    if (!selecting || e.defaultPrevented) return;
    const t = e.target as HTMLElement;
    if (t.closest('input, textarea, select, [contenteditable="true"], [role="menu"], [role="dialog"]')) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      note = '';
      if (sel.ids.length) sel = EMPTY;
      else setSelecting(false);
    } else if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      step(all(sel, order));
    }
  }

  let dlg = $state<CloneDialog>();
  let acts = $state<SetActions>();
  const menuSet = $derived(s ? { id: s.id, name: rawName, kind: s.kind, ownerId: s.owner?.id ?? null, isDefault: s.isDefault, isExtra: s.isExtra } : null);
  function changed(c: SetChange) {
    if (!s) return;
    forgetProfile('library:');
    if (c.kind === 'deleted') void goto(sectionHref(s.owner?.id ?? session.me?.id ?? '', 'sets'));
  }
  function menuAt(e: MouseEvent) {
    if (!menuSet) return;
    e.preventDefault();
    acts?.open(menuSet, e);
  }
  const back = $derived(`/signin?back=${encodeURIComponent(page.url.pathname)}`);
  const signin = $derived(`/signin?back=${encodeURIComponent(page.url.pathname + page.url.search)}`);
</script>

<svelte:window {onkeydown} />

<svelte:head>
  {#if s}
    <title>{name} - cyex.tv</title>
  {:else}
    <title>{asked?.error ? 'Set' : 'Set not found'} - cyex.tv</title>
  {/if}
</svelte:head>

{#snippet clone()}
  {#if session.me}
    <button class="btn btn-s btn-primary" type="button" onclick={() => dlg?.open()}><Icon name="layers" size={16} />Clone to my sets</button>
  {:else if session.known}
    <a class="btn btn-s btn-primary" href={back}><Icon name="layers" size={16} />Sign in to clone</a>
  {:else}
    <button class="btn btn-s btn-primary" type="button" disabled><Icon name="layers" size={16} />Clone to my sets</button>
  {/if}
{/snippet}

{#snippet edit()}
  {#if canEdit}<button class="btn btn-s" type="button" aria-haspopup="dialog" onclick={() => editor?.open()}><Icon name="pencil" size={16} />Edit</button>{/if}
{/snippet}

{#snippet side()}
  {#if s}
    <div class="wide-only">
      <PanelBlock title="Actions">
        <div class="pb-actions">
          {@render clone()}
          <div class:pair={canEdit}><CopyLink url={() => page.url.origin + page.url.pathname} />{@render edit()}</div>
        </div>
      </PanelBlock>
    </div>
    <PanelBlock title="Details">
      <FactRows label="Details" items={[
        ...(owner ? [{ label: 'Owner', key: 'owner' }] : []),
        { label: 'Type', value: KIND[s.kind] ?? 'Set' },
        { label: 'Emotes', key: 'cap' },
        ...(s.tags.length ? [{ label: 'Tags', value: s.tags.map((t) => `#${t}`).join(' ') }] : []),
        ...(s.createdAt ? [{ label: 'Created', key: 'made' }] : []),
      ]}>
        {#snippet value(k)}
          {#if k === 'owner' && owner}<a class="owner" href="/users/{owner.id}"><Avatar src={owner.avatar} name={owner.displayName} size={20} /><bdi>{clean(owner.displayName)}</bdi></a>
          {:else if k === 'cap'}
            <span class="cap">
              <span class="ui-mono"><Capacity {used} {capacity} /></span>
              <span class="bar" role="meter" aria-label="How full" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
                <span class="fill" class:full={pct >= 90} style:width="{pct}%"></span>
              </span>
            </span>
          {:else if k === 'made' && s.createdAt}<time class="ui-mono" datetime={s.createdAt}>{date(s.createdAt)}</time>{/if}
        {/snippet}
      </FactRows>
    </PanelBlock>
    {#if canChange && s.kind === 'EVENT'}
      <PanelBlock title="Event set">
        <p class="pb-hint">Only emotes approved for personal use can be added. Holders see changes in chat.</p>
      </PanelBlock>
    {/if}
    {#if canChange && (s.kind === 'CHANNEL' || s.kind === 'PERSONAL')}
      <PanelBlock title="Name clashes">
        <NameClashes setId={s.id} />
      </PanelBlock>
    {/if}
    <!-- Editors come last: the block arrives after the session (owner and staff only), so nothing under it can move. -->
    {#if editorList && (editorList.length || mine)}
      <PanelBlock title="Editors" count={editorList.length ? count(editorList.length) : undefined} more={mine ? { href: '/me/settings/editors', label: 'Manage' } : undefined}>
        {#if editorList.length}
          <ul class="eds">
            {#each editorList.slice(0, 10) as e (e.id)}
              <li><Avatar src={e.avatar} name={clean(e.displayName)} size={24} /><a href="/users/{encodeURIComponent(e.id)}"><PaintedName name={e.displayName} paint={looks[e.id]?.paint} font={looks[e.id]?.fontId} color={looks[e.id]?.nameColor} /></a></li>
            {/each}
          </ul>
          {#if editorList.length > 10}<p class="pb-hint">And {count(editorList.length - 10)} more.</p>{/if}
        {:else}
          <p class="pb-hint">No other editors. Only you can see this.</p>
        {/if}
        {#if setEditor && !mine}
          <div class="pb-actions"><Confirm label="Stop editing" confirm="Click again to leave" onconfirm={leave} /></div>
        {/if}
      </PanelBlock>
    {/if}
  {/if}
{/snippet}

<!-- A big set whose emotes aren't all here, where a part of them would say something wrong. -->
{#snippet waiting()}
  {#if restError}
    <State kind="error" title="Couldn’t load this set’s emotes.">
      {restError}
      {#snippet actions()}<button class="btn btn-s" type="button" onclick={() => (tries += 1)}>Try again</button>{/snippet}
    </State>
  {:else}
    <State kind="loading" title={needle && tab === 'emotes' ? 'Searching the set…' : 'Loading the set’s emotes…'} />
  {/if}
{/snippet}

{#if s}
  {#key s.id}
    <InspectorLayout title="Set" label="About {name}" panel={side} fold testid="set-panel">
      {#snippet head()}
        <header class="head" aria-labelledby="set-h">
          <div class="title-row">
            <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
            <h1 class="page-title" id="set-h" title={name} oncontextmenu={menuAt}><bdi>{name}</bdi></h1>
            <button class="ui-icon set-more" type="button" aria-label="Set actions for {name}" aria-haspopup="menu" aria-expanded={(menuSet && acts?.openFor(menuSet.id)) ?? false}
              onclick={(e) => menuSet && acts?.open(menuSet, e.currentTarget)} oncontextmenu={menuAt}><Icon name="more" size={18} /></button>
          </div>
          <p class="meta">
            {#if owner}
              <a class="owner" href="/users/{owner.id}">
                <Avatar src={owner.avatar} name={owner.displayName} size={24} />
                <span><span class="sr-only">By </span><bdi>{clean(owner.displayName)}</bdi></span>
              </a>
            {/if}
            {#if unlisted}
              <span class="mark" title="Only people with the link can open this set"><Icon name="link" size={15} />Unlisted</span>
            {/if}
          </p>
          <div class="actions narrow-only">
            {@render clone()}
            <CopyLink url={() => page.url.origin + page.url.pathname} />
            {@render edit()}
          </div>
        </header>
      {/snippet}

      {#if canChange}
        <div class="tabs"><Segmented label="Set view" options={tabs} value={tab} onchange={show} /></div>
      {/if}
      {#if partial && (tab === 'add' || tab === 'themes')}
        {@render waiting()}
      {:else if tab === 'add'}
        <AddEmotes setId={s.id} setName={rawName} personal={personalOnly} {taken} {names} full={used >= capacity} onadded={reload} onnames={reload} />
      {:else if tab === 'themes'}
        <SetThemes setId={s.id} names={[...names]} onchange={reload} />
      {:else if tab === 'activity'}
        <SetHistory setId={s.id} setName={rawName} owner={mine} onchange={reload} />
      {:else}
      {#if members.length || partial}
        <div class="tools" class:big>
          <label class="find">
            <span class="sr-only">Search this set</span>
            <Icon name="search" size={16} />
            <input class="input" type="search" placeholder="Search this set…" bind:value={query} autocomplete="off" data-page-search />
          </label>
          <p class="total" aria-live="polite">
            {needle ? `${count(shown.length)} of ${count(total)}` : count(total)}
            <span class="unit">{total === 1 ? 'emote' : 'emotes'}</span>
          </p>
          <SetSort class="input sort" value={sortBy} onchange={(by) => (sortBy = by)} />
          <span class="sw"><SelectSwitch on={selecting} onchange={(v) => setSelecting(v)} /></span>
          {#if partial && (members.length || !restError)}<RestNote loaded={members.length} total={used} {doing} failed={!!restError} onretry={() => (tries += 1)} />{/if}
        </div>
      {/if}

      {#if partial && !shown.length && (needle || restError)}
        {@render waiting()}
      {:else if members.length === 0 && !partial}
        <State title="This set is empty.">
          {#if canChange}Add emotes and they show in chat right away.{:else}No emotes have been added yet.{/if}
          {#snippet actions()}
            {#if canChange}<button class="btn btn-s btn-primary" type="button" onclick={() => show('add')}>Add emotes</button>{:else}<a class="btn btn-s" href="/search">Browse emotes</a>{/if}
          {/snippet}
        </State>
      {:else if shown.length === 0 && !partial}
        <State title="Nothing matches “{needle}”.">
          No emotes in this set match that name.
          {#snippet actions()}
            <button class="btn btn-s" type="button" onclick={() => (query = '')}>Clear search</button>
          {/snippet}
        </State>
      {:else}
        <BrowseGrid items={cards} loading={partial && !members.length} skeletons={STEP} eager={12} label="Emotes in {name}" {extras} {selecting} {sel} onstep={step} onstart={(id) => setSelecting(true, id)} onstop={() => setSelecting(false)} />
      {/if}
      {#if shown.length > STEP || (partial && (shown.length || !(needle || restError)))}
        {@const end = shown.length <= limit}
        <div class="more"><LoadMore hasMore={!end || partial} busy={partial && end} error={end ? restError : ''} total={shown.length}
          onmore={() => (restError && end ? (tries += 1) : (limit += STEP))} /></div>
      {/if}
      {#if selecting && shown.length}
        <SelectBar
          items={cards}
          ids={sel.ids}
          shown={cards.length}
          {signin}
          {note}
          onall={() => step(all(sel, order))}
          onclear={() => ((sel = EMPTY), (note = ''))}
          onexit={() => setSelecting(false)}
          onadded={unpick}
        />
      {/if}
      {/if}
    </InspectorLayout>
    {#if canEdit}
      <EditSetDialog bind:this={editor} set={{ id: s.id, name: rawName, kind: s.kind, capacity, capacityOverride: s.capacityOverride, used, tags: s.tags }} {canName} canTags={access.rename} {range} onsaved={saved} />
    {/if}
    <CloneDialog bind:this={dlg} id={s.id} name={s.name} />
    <SetActions bind:this={acts} here="page" onchanged={changed} />
  {/key}
{:else if asked === undefined}
  <ColumnLayout top>
    <div class="missing"><State kind="loading" title="Loading set…" /></div>
  </ColumnLayout>
{:else if asked?.error}
  <ColumnLayout top>
    <div class="missing">
      <State level={1} role="alert" title="Couldn’t load this set.">
        {asked.error}
        {#snippet actions()}<button class="btn btn-s btn-primary" type="button" onclick={() => (rereads += 1)}>Try again</button>{/snippet}
      </State>
    </div>
  </ColumnLayout>
{:else}
  <ColumnLayout top>
    <div class="missing">
      <a class="back" href="/search"><Icon name="arrow-left" />All emotes</a>
      <State level={1} role="status" title="Set not found.">
        It may be private or deleted, or the link may be wrong.
        {#snippet actions()}
          <a class="btn btn-s btn-primary" href="/search">Browse emotes</a>
          <a class="btn btn-s" href="/">Home</a>
        {/snippet}
      </State>
    </div>
  </ColumnLayout>
{/if}

<style>
  .head { display: grid; gap: 10px; margin-bottom: 20px; }
  .head h1 { margin: 0; min-width: 0; }
  .title-row { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .title-row h1 { flex: 0 1 auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tabs { margin-bottom: 12px; }
  .set-more { flex: none; color: var(--muted); }
  .meta { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 20px; margin: 0; font-size: var(--t-small); color: var(--muted); }
  .owner { display: inline-flex; align-items: center; gap: 8px; min-width: 0; max-width: 100%; min-height: 32px; color: var(--text); font-weight: 500; }
  .owner span, .owner bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .owner :global(.av) { flex: none; }
  :global(html[data-input='touch']) .owner { min-height: 44px; }
  @media (hover: hover) { .owner:hover bdi { text-decoration: underline; text-underline-offset: 3px; } }
  .mark { display: inline-flex; align-items: center; gap: 6px; }
  .mark :global(svg) { color: var(--accent-text); }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 4px; }

  /* The actions: in the panel on wide screens, in the head under 1100px (one place at a time). */
  .narrow-only { display: none; }
  @media (max-width: 1099.98px) {
    .narrow-only { display: flex; }
    /* A phone: cloning over the whole width, Copy link and Edit side by side under it. */
    @media (max-width: 479.98px) {
      .actions.narrow-only > :global(*) { flex: 1 1 40%; justify-content: center; }
      .actions.narrow-only > :global(:first-child) { flex-basis: 100%; }
    }
    .wide-only { display: none; }
  }

  .wide-only :global(.pb-actions .btn) { width: 100%; }
  .cap .owner, :global(.facts) .owner { justify-content: flex-end; min-height: 0; font-weight: 600; }
  .cap { display: grid; justify-items: end; gap: 6px; }
  .bar { display: block; width: 120px; height: 3px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .fill { display: block; height: 100%; background: var(--primary); }
  .fill.full { background: var(--yellow); }
  @media (forced-colors: active) { .fill { background: Highlight; } }
  .eds { list-style: none; margin: 0; padding: 0; display: grid; }
  .eds li { display: flex; align-items: center; gap: 10px; height: 40px; min-width: 0; font-size: var(--t-small); font-weight: 600; }
  .eds li + li { border-top: 1px solid var(--border); }
  .eds a { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }

  /* The slim bar over the sheet (redesign round 2): search, mono count, Select; a hairline under it. */
  .tools { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; min-height: 52px; padding: 6px 0; margin-bottom: 16px;
    border-bottom: 1px solid var(--border); }
  /* A big set: room for the line that says more is loading (it stays, so nothing moves when that is done). */
  .tools.big { position: relative; margin-bottom: 28px; }
  .big .total { min-width: 21ch; }
  .total { margin: 0; font-family: var(--font-mono); font-size: 12px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .sw { margin-left: auto; }
  .find { position: relative; display: block; flex: 0 1 280px; min-width: 0; }
  .find :global(svg) { position: absolute; left: 12px; top: 50%; translate: 0 -50%; color: var(--muted); pointer-events: none; }
  .find .input { width: 100%; height: 36px; padding-left: 36px; }
  .tools :global(.sort) { flex: none; width: auto; height: var(--ctl-h); font-size: var(--t-nav); }
  :global(html[data-input='touch']) .tools :global(.sort) { height: 44px; font-size: 16px; }
  :global(html[data-input='touch']) .find .input { height: 44px; }
  @media (max-width: 639.98px) {
    .find { flex-basis: 100%; }
    /* A big set's numbers are long: they take what the sort and Select leave, two lines at most, so the row keeps its height. */
    .tools.big { column-gap: 8px; }
    .big .total { flex: 1 1 0; min-width: 0; line-height: 16px; }
    .big .unit { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  }
  .more { margin-top: 24px; }
  .missing { display: grid; gap: 16px; min-height: 50svh; align-content: start; padding-bottom: 40px; }
  .back { justify-self: start; display: inline-flex; align-items: center; gap: 8px; min-height: 40px; color: var(--muted); font-size: var(--t-small); }
  @media (hover: hover) { .back:hover { color: var(--text); } }
</style>
