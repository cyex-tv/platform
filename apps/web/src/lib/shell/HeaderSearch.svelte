<script lang="ts">
  import { platformLabel } from '$lib/shell/account';
  // The header search: the field itself is the search (no popup, no dialog). Typing shows a list
  // attached under the field with the top 5 emotes (the API's name matcher: exact, prefix, word
  // and initials prefix, substring, then near misses) and the top 3 people. Signed in, emotes you
  // hid for yourself are left out. Focusing the empty field lists everyone whose channel you own or edit,
  // once each, by your role (owner, editor, set editor) then name, in a list capped in height that scrolls inside
  // itself (an editor can have many). Nothing about past searches is kept (the old recent searches
  // key is removed on load).
  //
  // An ARIA 1.2 combobox: the input owns a listbox, ↑ ↓ move the active row (aria-activedescendant,
  // focus stays in the field), Enter opens the active row or, with none, /search for the text,
  // Escape closes the list (a second Escape clears the text), Tab leaves. Requests wait 150ms
  // after the last key and a newer one aborts the older. The active row is bold with an accent
  // icon, never a filled box (owner rule). `phone`: the field sits in the header row and the list
  // spans the screen under it; `onclose` hands control back to the header.
  import { goto } from '$app/navigation';
  import { fetchWith, gql } from '$lib/api';
  import type { Snippet } from 'svelte';
  import { avifFailed, hasStill, pictureFor, ready, size } from '$lib/emote';
  import { reduced } from '$lib/cosmetics/reduced.svelte';
  import { pauseEmotes } from './pause-emotes.svelte';
  import { avifSupported } from '$lib/avif-support';
  import { display } from '$lib/dpr.svelte';
  import { clean, count } from '$lib/format';
  import type { EditableChannelsQuery, QuickSearchQuery } from '$lib/gql/graphql';
  import { EDITABLE_CHANNELS, QUICK_SEARCH } from '$lib/queries';
  import { personal } from '$lib/personal/lists.svelte';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { can, session } from '$lib/tool/session.svelte';
  import { editableAccounts, onlyLabel, type EditableAccount } from './nav';
  import { announce, emptyText, move, searchHref } from './search';
  import { onMount } from 'svelte';
  import { headerSearch } from './search.svelte';
  import { activeHref } from '$lib/profile/active';

  type Props = { phone?: boolean; onclose?: () => void };
  let { phone = false, onclose }: Props = $props();

  type Emote = QuickSearchQuery['quickSearch']['emotes'][number];
  type Person = QuickSearchQuery['quickSearch']['users'][number];
  type Managed = EditableChannelsQuery['myEditableChannels'][number];
  type Row =
    | { kind: 'emote'; id: string; href: string; emote: Emote }
    | { kind: 'user'; id: string; href: string; person: Person }
    | { kind: 'channel'; id: string; href: string; item: EditableAccount }
    | { kind: 'all'; id: string; href: string };

  const uid = $props.id();
  const listId = `${uid}-list`;
  let input = $state<HTMLInputElement>();
  let root = $state<HTMLDivElement>();
  let focused = $state(false);
  let dismissed = $state(false); // Escape closed the list; typing or ↓ opens it again
  let active = $state(-1);

  // The results for `shownFor`; they stay up while the next ones load, so the list never blinks.
  let emotes = $state<Emote[]>([]);
  let people = $state<Person[]>([]);
  let shownFor = $state('');
  let searching = $state(false);
  let failed = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let inflight: AbortController | null = null;

  // The channels you can manage, asked once per account and again when older than a minute.
  let channels = $state<Managed[] | null>(null);
  let channelsFor = '';
  let channelsAt = 0;
  let channelsFailed = $state(false);

  const me = $derived(session.me);
  const text = $derived(headerSearch.query.trim());
  // Staff with emotes.view_deleted can let deleted emotes into the suggestions: a switch under the
  // list, off by default, remembered on this device.
  const DELETED_KEY = 'cyex.search.deleted';
  const staff = $derived(can('emotes.view_deleted'));
  let deletedOn = $state(false);
  onMount(() => {
    try {
      deletedOn = localStorage.getItem(DELETED_KEY) === '1';
    } catch {
      /* not remembered */
    }
  });
  const withDeleted = $derived(staff && deletedOn);
  function setDeleted(on: boolean) {
    deletedOn = on;
    try {
      localStorage.setItem(DELETED_KEY, on ? '1' : '0');
    } catch {
      /* not remembered */
    }
  }
  const rows = $derived.by<Row[]>(() => {
    if (!text) {
      const out: Row[] = [];
      if (me && channels) {
        for (const a of editableAccounts(channels)) out.push({ kind: 'channel', id: `${uid}-c-${a.id}`, href: activeHref(a.id), item: a });
      }
      return out;
    }
    if (shownFor !== text && !emotes.length && !people.length) return [];
    const out: Row[] = [];
    for (const e of emotes) out.push({ kind: 'emote', id: `${uid}-e-${e.id}`, href: `/emotes/${e.id}`, emote: e });
    for (const p of people) out.push({ kind: 'user', id: `${uid}-u-${p.account.id}`, href: activeHref(p.account.id), person: p });
    out.push({ kind: 'all', id: `${uid}-all`, href: searchHref(text) + (withDeleted ? '&deleted=1' : '') });
    return out;
  });
  const emoteRows = $derived(rows.filter((r) => r.kind === 'emote'));
  const userRows = $derived(rows.filter((r) => r.kind === 'user'));
  const channelRows = $derived(rows.filter((r) => r.kind === 'channel'));
  const allRow = $derived(rows.find((r) => r.kind === 'all'));
  const nothing = $derived(!!text && shownFor === text && !searching && !failed && !emotes.length && !people.length);
  /** Something to show under the field: rows, a state line or the signed-out hint. */
  const content = $derived(!!text || !!me || session.known);
  const open = $derived(focused && !dismissed && content);
  const activeId = $derived(open && active >= 0 ? rows[active]?.id : undefined);

  // One status line for screen readers, read 300ms after results settle (not on every key).
  let status = $state('');
  $effect(() => {
    const t = text;
    const n = [emotes.length, people.length] as const;
    status = '';
    if (!open || searching || !t || shownFor !== t) return;
    const s = setTimeout(() => (status = failed ? 'Search isn’t available right now.' : announce(n[0], n[1], t)), 300);
    return () => clearTimeout(s);
  });

  // Live search, 150ms after the last key; a newer request aborts the one before.
  $effect(() => {
    const q = text;
    const includeDeleted = withDeleted;
    clearTimeout(timer);
    active = -1;
    if (!q) {
      inflight?.abort();
      inflight = null;
      emotes = [];
      people = [];
      shownFor = '';
      searching = false;
      failed = false;
      return;
    }
    searching = true;
    failed = false; // a new request: the last one's error is not this one's
    timer = setTimeout(async () => {
      inflight?.abort();
      const ctl = new AbortController();
      inflight = ctl;
      try {
        const signal = fetchWith(ctl.signal);
        const r = await gql(QUICK_SEARCH, includeDeleted ? { query: q, includeDeleted: true } : { query: q }, signal);
        if (ctl.signal.aborted) return;
        emotes = personal.visible(r.quickSearch.emotes).slice(0, 5);
        people = r.quickSearch.users.slice(0, 3);
        failed = false;
      } catch {
        if (ctl.signal.aborted) return;
        emotes = [];
        people = [];
        failed = true;
      }
      shownFor = q;
      searching = false;
      if (inflight === ctl) inflight = null;
    }, 150);
    return () => clearTimeout(timer);
  });

  async function loadChannels() {
    const id = me?.id;
    if (!id) return;
    if (channelsFor === id && channels && Date.now() - channelsAt < 60_000) return;
    if (channelsFor !== id) channels = null;
    channelsFor = id;
    try {
      const r = await gql(EDITABLE_CHANNELS, {});
      if (session.me?.id !== id) return;
      channels = r.myEditableChannels;
      channelsAt = Date.now();
      channelsFailed = false;
    } catch {
      if (session.me?.id === id) channelsFailed = true;
    }
  }

  // Signed out (or someone else signed in): forget the last account's channels.
  $effect(() => {
    if (me?.id !== channelsFor) {
      channels = null;
      channelsFor = '';
    }
  });

  // focusSearch() from anywhere.
  $effect(() => {
    if (headerSearch.focusTick) input?.focus({ preventScroll: true });
  });

  $effect(() => personal.ensure());

  // Recent searches were once kept on this device: drop what an older build left behind.
  onMount(() => {
    try {
      localStorage.removeItem('cyex.search.recent');
    } catch {}
  });

  function onfocus() {
    focused = true;
    dismissed = false;
    void loadChannels();
  }

  function onfocusout(e: FocusEvent) {
    if (root?.contains(e.relatedTarget as Node | null)) return;
    focused = false;
    active = -1;
    if (phone && !text) onclose?.();
  }

  async function go(row: Row | undefined) {
    const href = row ? row.href : text ? searchHref(text) : null;
    if (!href) return;
    headerSearch.query = '';
    focused = false;
    input?.blur();
    onclose?.();
    await goto(href);
  }

  function scrollActive() {
    const id = rows[active]?.id;
    if (id) document.getElementById(id)?.scrollIntoView({ block: 'nearest' });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!open) {
        dismissed = false;
        active = e.key === 'ArrowDown' ? 0 : rows.length - 1;
      } else {
        active = move(active, e.key === 'ArrowDown' ? 1 : -1, rows.length);
      }
      scrollActive();
    } else if (e.key === 'Enter') {
      if (e.isComposing) return;
      e.preventDefault();
      void go(open && active >= 0 ? rows[active] : undefined);
    } else if (e.key === 'Escape') {
      if (open && (rows.length || text)) {
        e.preventDefault();
        dismissed = true;
        active = -1;
      } else if (text) {
        e.preventDefault();
        headerSearch.query = '';
      } else if (phone) {
        e.preventDefault();
        input?.blur();
        onclose?.();
      } else {
        input?.blur();
      }
    } else if (e.key === 'Tab') {
      dismissed = true;
    }
  }

  function oninput() {
    dismissed = false;
  }

  function emoteWidth(e: Emote) {
    const s = size(e);
    return Math.min(56, Math.round((28 * s.width) / s.height));
  }
</script>

{#snippet option(r: Row, inner: Snippet)}
  {@const i = rows.indexOf(r)}
  <a
    class="row"
    class:wide={r.kind === 'all'}
    id={r.id}
    href={r.href}
    role="option"
    aria-selected={i === active}
    tabindex="-1"
    onpointermove={() => (active = i)}
    onpointerdown={(e) => e.preventDefault()}
    onclick={(e) => {
      if (e.ctrlKey || e.metaKey || e.shiftKey || e.button !== 0) return;
      e.preventDefault();
      void go(r);
    }}
  >
    {@render inner()}
  </a>
{/snippet}

<div class="hs" class:phone class:open bind:this={root} {onfocusout}>
  <div class="field">
    <Icon name="search" />
    <input
      bind:this={input}
      bind:value={headerSearch.query}
      type="search"
      data-header-search
      role="combobox"
      aria-expanded={open}
      aria-controls={listId}
      aria-activedescendant={activeId}
      aria-autocomplete="list"
      aria-label="Search"
      placeholder="Search"
      autocomplete="off"
      autocapitalize="none"
      autocorrect="off"
      spellcheck="false"
      enterkeyhint="search"
      maxlength="100"
      {onfocus}
      {onkeydown}
      {oninput}
    />
    {#if searching && text}<span class="spin" aria-hidden="true"></span>{/if}
  </div>

  <!-- data-lenis-prevent: on the front page the wheel over the list scrolls the list, not the page behind it. -->
  <div class="drop" hidden={!open} data-lenis-prevent>
    <div class="list" id={listId} role="listbox" aria-label={text ? 'Search results' : me ? 'Channels you edit' : 'Search…'}>
      {#if text}
        {#if emoteRows.length}
          <div class="group" role="group" aria-labelledby="{uid}-ge">
            <p class="group-name" id="{uid}-ge" role="presentation">Emotes</p>
            {#each emoteRows as r (r.id)}
              {#snippet emoteInner()}
                {#if r.kind === 'emote'}
                  <span class="art emote-art">
                    {#if ready(r.emote)}
                      {@const pic = pictureFor(r.emote, display.dpr, hasStill(r.emote) && (reduced.on || pauseEmotes.on), emoteWidth(r.emote), avifSupported())}
                      <img src={pic.src} srcset={pic.srcset} sizes={pic.srcset ? `${emoteWidth(r.emote)}px` : undefined} width={emoteWidth(r.emote)} height="28" alt="" decoding="async" onerror={(ev) => avifFailed(ev, pic.fallback)} />
                    {/if}
                  </span>
                  <span class="label"><bdi>{clean(r.emote.name)}</bdi></span>
                  {#if r.emote.deleted}<span class="gone" title="Deleted: only staff can see it"><Icon name="trash" size={13} /><span>Deleted</span></span>{/if}
                  {#if r.emote.owner}<span class="hint"><span>by <bdi>{clean(r.emote.owner.displayName)}</bdi></span></span>{/if}
                {/if}
              {/snippet}
              {@render option(r, emoteInner)}
            {/each}
          </div>
        {/if}
        {#if userRows.length}
          <div class="group" role="group" aria-labelledby="{uid}-gu">
            <p class="group-name" id="{uid}-gu" role="presentation">People</p>
            {#each userRows as r (r.id)}
              {#snippet userInner()}
                {#if r.kind === 'user'}
                  <span class="art"><Avatar src={r.person.account.avatar} name={r.person.account.displayName} size={28} /></span>
                  <span class="label"><bdi>{clean(r.person.account.displayName)}</bdi></span>
                  {#if r.person.identities[0]}<span class="hint"><span><bdi>{clean(r.person.identities[0].login)}</bdi> on {platformLabel(r.person.identities[0].platform)}</span></span>{/if}
                {/if}
              {/snippet}
              {@render option(r, userInner)}
            {/each}
          </div>
        {/if}
        {#if nothing}
          <p class="line">{emptyText(text)}</p>
        {:else if failed && !emotes.length && !people.length}
          <p class="line">Suggestions aren’t available. Press Enter to search.</p>
        {:else if !rows.length}
          <p class="line">Searching…</p>
        {/if}
        {#if allRow}
          <div class="group foot" role="group" aria-label="More">
            {#snippet allInner()}
              <span class="art"><Icon name="arrow-right" /></span>
              <span class="label">All results for “<bdi>{text}</bdi>”</span>
            {/snippet}
            {@render option(allRow, allInner)}
          </div>
        {/if}
      {:else if me}
        <div class="group" role="group" aria-labelledby="{uid}-gc">
          <p class="group-name stick" id="{uid}-gc" role="presentation">Channels you edit{#if channelRows.length}<span class="n">{count(channelRows.length)}</span>{/if}</p>
          {#each channelRows as r (r.id)}
            {#snippet channelInner()}
              {#if r.kind === 'channel'}
                {@const only = onlyLabel(r.item.only)}
                <span class="art"><Avatar src={r.item.avatar} name={r.item.name} size={28} /></span>
                <span class="label"><bdi>{clean(r.item.name)}</bdi></span>
                {#if only}<span class="hint only"><Icon name="layers" size={13} /><span><span class="sr-only">Only </span><bdi>{clean(only)}</bdi></span></span>{/if}
              {/if}
            {/snippet}
            {@render option(r, channelInner)}
          {/each}
          {#if channels === null && !channelsFailed}
            <p class="line">Loading…</p>
          {:else if channels === null}
            <p class="line">Couldn’t load your channels. Try again in a moment.</p>
          {:else if !channelRows.length}
            <p class="line">Channels you own or edit appear here.</p>
          {/if}
        </div>
      {:else}
        <p class="line">Search emotes by name or people by login.</p>
      {/if}
    </div>
    {#if staff && text}
      <label class="deleted-switch">
        <input type="checkbox" role="switch" checked={deletedOn} onchange={(e) => setDeleted(e.currentTarget.checked)} />
        <span>Include deleted</span>
      </label>
    {/if}
  </div>
  <p class="sr-only" role="status">{status}</p>
</div>

<style>
  /* The sticky input already sits inside the top bar. Applying the page's anchor
     offset to its caret makes Chromium scroll the document on each keystroke. */
  :global(html:has([data-header-search]:focus)) { scroll-padding-top: 0; }
  .hs { position: relative; width: 100%; min-width: 0; }
  .field { display: flex; align-items: center; gap: 10px; height: var(--ctl-h); padding: 0 10px 0 12px; border: 1px solid var(--border);
    border-radius: var(--radius-btn); background: var(--surface); color: var(--muted); cursor: text;
    transition: border-color var(--fast), color var(--fast); }
  .field:focus-within { border-color: var(--border-strong); color: var(--text); outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  input { flex: 1; min-width: 0; height: 100%; padding: 0; border: 0; background: none; color: var(--text); font: inherit; font-size: var(--t-nav); }
  input:focus, input:focus-visible { outline: none; }
  input::placeholder { color: var(--muted); opacity: 1; }
  input::-webkit-search-cancel-button { display: none; }
  .spin { flex: none; width: 14px; height: 14px; border: 2px solid var(--border-strong); border-top-color: var(--muted); border-radius: 50%;
    animation: ui-spin .8s linear infinite; }

  /* Attached to the field: the same width (at least 380px, centred on it), straight under it. */
  .drop { position: absolute; top: calc(100% + 6px); left: 50%; transform: translateX(-50%); width: max(100%, min(380px, calc(100vw - 32px)));
    z-index: var(--z-pop); border: 1px solid var(--border-strong); border-radius: var(--radius-m); background: var(--surface);
    box-shadow: var(--shadow-pop); overflow: hidden; transform-origin: 50% 0; }
  .drop[hidden] { display: none; }
  .gone { flex: none; display: inline-flex; align-items: center; gap: 4px; margin-left: 8px; color: var(--red); font-size: var(--t-fine); font-weight: 500; }
  .deleted-switch { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 0 12px; border-top: 1px solid var(--border);
    color: var(--muted); font-size: var(--t-fine); cursor: pointer; }
  .deleted-switch input { flex: none; width: 16px; height: 16px; margin: 0; accent-color: var(--accent); }
  /* Menu density (the menu tokens in tokens.css): 36px rows around a 28px picture, 13px text; finger sizes behind the coarse-pointer query. */
  .list { max-height: min(520px, calc(100dvh - var(--top-h) - 24px)); overflow-y: auto; overscroll-behavior: contain; padding: var(--menu-pad); }
  .group + .group { margin-top: var(--menu-gap); padding-top: var(--menu-gap); border-top: 1px solid var(--border); }
  .group-name { margin: 0; padding: 6px var(--menu-row-pad) 4px; font-size: 12px; font-weight: 500; line-height: 16px; color: var(--muted); }
  /* The channels heading stays in view while a long list scrolls under it. */
  .stick { position: sticky; top: calc(-1 * var(--menu-pad)); z-index: 1; background: var(--surface); }
  .group-name .n { margin-left: 6px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .row { display: flex; align-items: center; gap: 10px; min-height: var(--menu-row-art); padding: 2px var(--menu-row-pad); border-radius: var(--radius-btn);
    color: var(--text); font-size: var(--menu-text); text-decoration: none; cursor: pointer; }
  /* The active row: bold with an accent icon; no fill, border or bar (owner rule). */
  .row[aria-selected='true'] .label { font-weight: 700; }
  .row[aria-selected='true'] .art :global(svg) { color: var(--accent-text); }
  .row[aria-selected='true'] .hint { color: var(--text); }
  .art { flex: none; display: inline-grid; place-items: center; min-width: 32px; height: 28px; color: var(--muted); }
  .emote-art img { display: block; height: 28px; width: auto; max-width: 56px; object-fit: contain; }
  .label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; }
  .hint { margin-left: auto; padding-left: 12px; flex: none; display: inline-flex; align-items: center; gap: 6px; max-width: 50%;
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--muted); }
  .hint :global(svg) { flex: none; color: var(--dim); }
  .hint > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  /* The sets you are limited to give way first; the name is cut only when they have no room left. */
  .hint.only { flex: 0 1 auto; min-width: 0; max-width: none; }
  .row:has(.only) .label { flex: none; max-width: calc(100% - 64px); }
  .line { margin: 0; padding: 6px var(--menu-row-pad) 8px; color: var(--muted); font-size: var(--t-fine); overflow-wrap: anywhere; }
  .foot .row { min-height: var(--menu-row); color: var(--muted); }
  .foot .row[aria-selected='true'] { color: var(--text); }

  /* Phones: the field fills the header row, the list spans the screen under the header. */
  .phone .field { height: var(--ctl-h); }
  .phone input { font-size: 16px; } /* no zoom on focus (iOS) */
  .phone .drop { position: fixed; top: calc(var(--top-h) + 1px + env(safe-area-inset-top, 0px)); left: 0; right: 0; width: auto; transform: none;
    border-width: 0 0 1px; border-radius: 0; box-shadow: var(--shadow-pop); }
  .phone .list { max-height: calc(100dvh - var(--top-h) - env(safe-area-inset-top, 0px) - 1px); padding: 6px 10px calc(10px + env(safe-area-inset-bottom, 0px)); }
  :global(html[data-input='touch']) .row, :global(html[data-input='touch']) .foot .row { min-height: 48px; font-size: var(--t-ui); }
  :global(html[data-input='touch']) .deleted-switch { min-height: 44px; }

  @media (hover: hover) { .field:hover { border-color: var(--border-strong); } }
  @media (forced-colors: active) {
    .row[aria-selected='true'] { outline: 2px solid Highlight; outline-offset: -2px; }
    .drop { border-color: CanvasText; }
  }
</style>
