<script lang="ts">
  import Dialog from '$lib/components/Dialog.svelte';
  // The emotes of a set, a page at a time (a set can hold a thousand): the first 120, Load more
  // for the next, and Filter asks the API, so it looks through the whole set and not just what
  // is drawn. Rename and remove are on every tile.
  import { onDestroy, tick, untrack } from 'svelte';
  import Capacity from '$lib/components/Capacity.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Meter from '$lib/components/Meter.svelte';
  import { ApiError, gql } from '$lib/api';
  import type { SetEmotesQuery } from '$lib/gql/graphql';
  import { REMOVE_SET_EMOTE, SET_EMOTES, UPDATE_SET_EMOTE } from '$lib/queries';
  import { nameProblem } from '$lib/rules';
  import EmoteGrid from '$lib/components/EmoteGrid.svelte';
  import LoadMore from '$lib/components/LoadMore.svelte';
  import type { CardEmote } from '$lib/components/EmoteTile.svelte';
  import { clean, iso } from '$lib/format';
  import State from '$lib/components/State.svelte';
  import { session } from './session.svelte';
  import { STATE_LABEL } from './state';
  import { fail, notify } from './notices.svelte';
  import { SET_PAGE, appendPage, pagesAfter, pagesFor, type MemberChange } from './set-paging';

  type Member = SetEmotesQuery['setEmotes']['items'][number];
  type Props = {
    setId: string;
    capacity: number;
    used: number;
    /** Bumped when emotes were added from outside: the pages are read again. */
    rev?: number;
    /** The set changed here; `change` says how, so the page can follow without reading it all again. */
    onchange: (change?: MemberChange) => unknown;
    /** A personal set: members not approved for personal use are flagged (ADR 0039; they stay). */
    personal?: boolean;
  };
  let { setId, capacity, used, rev = 0, onchange, personal = false }: Props = $props();
  let gridEl = $state<HTMLElement>();
  let heading = $state<HTMLElement>();
  /** Emotes with a remove on its way: one request per row, however often it is pressed. */
  let removing = $state(new Set<string>());

  let items = $state<Member[]>([]);
  /** The last page read, and how many emotes were removed since (they shift the pages after them up). */
  let pageNo = 1;
  let removedSince = 0;
  let total = $state(0);
  /** The first page is on its way (or the filter changed). */
  let loading = $state(true);
  let more = $state(false);
  let problem = $state('');
  let moreProblem = $state('');
  let filter = $state('');
  /** What the list was read with: the filter, a moment after typing stops. */
  let asked = $state('');
  let editing = $state<string | null>(null);
  let alias = $state('');
  let zeroWidth = $state(false);
  /** The rename is on its way: a second press sends nothing. */
  let saving = $state(false);
  /** Why the rename failed, in the dialog (a toast would sit behind it). */
  let failure = $state('');
  let dialog: Dialog;
  const aliasError = $derived(nameProblem(alias));

  let token = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(timer));

  /** Reads the list from the first page: one page, or as many as are on screen when `keep`. */
  async function read(keep: boolean) {
    const mine = ++token;
    more = false; // a page of the old list no longer holds the button
    moreProblem = '';
    const pages = keep ? pagesFor(items.length) : 1;
    problem = '';
    if (!keep) loading = true;
    try {
      const got = await Promise.all(
        Array.from({ length: pages }, (_, i) => gql(SET_EMOTES, { id: setId, query: asked || null, page: i + 1, perPage: SET_PAGE })),
      );
      if (mine !== token) return;
      items = got.flatMap((r) => r.setEmotes.items);
      pageNo = pages;
      removedSince = 0;
      total = got[0].setEmotes.total;
    } catch (err) {
      if (mine !== token) return;
      problem = err instanceof ApiError && err.code === 'rate_limited' ? err.message : 'Check your connection and try again.';
    } finally {
      if (mine === token) loading = false;
    }
  }

  async function loadMore() {
    if (more) return;
    const mine = token;
    more = true;
    moreProblem = '';
    try {
      const asking = pagesAfter(pageNo, removedSince);
      const got = await Promise.all(asking.map((n) => gql(SET_EMOTES, { id: setId, query: asked || null, page: n, perPage: SET_PAGE })));
      if (mine !== token) return;
      for (const r of got) items = appendPage(items, r.setEmotes.items);
      total = got[got.length - 1].setEmotes.total;
      pageNo += 1;
      removedSince = 0;
    } catch {
      if (mine !== token) return;
      moreProblem = 'Couldn’t load more.';
    } finally {
      if (mine === token) more = false;
    }
  }

  // The filter asks the API a moment after typing stops.
  $effect(() => {
    const q = filter.trim();
    untrack(() => {
      clearTimeout(timer);
      if (q === asked) return;
      timer = setTimeout(() => {
        asked = q;
        void read(false);
      }, 250);
    });
  });
  // The first read, and a read again when emotes were added elsewhere (the pages on screen stay).
  let seen = -1;
  $effect(() => {
    void setId;
    const r = rev;
    untrack(() => {
      if (seen === r) return;
      const again = seen !== -1;
      seen = r;
      void read(again);
    });
  });

  const byId = $derived(new Map(items.map((m) => [m.emote.id, m])));
  const aliasChanged = $derived.by(() => {
    const m = byId.get(editing ?? '');
    return !!m && (alias !== m.name || zeroWidth !== m.zeroWidth);
  });
  const aliasFor = $derived(clean(byId.get(editing ?? '')?.emote.name ?? ''));
  /** An emote as this set shows it: its set name when renamed, zero-width as set here. */
  const tiles = $derived<CardEmote[]>(
    items.map((m) => ({ ...m.emote, shownName: m.name !== m.emote.name ? m.name : undefined, flags: { ...m.emote.flags, zeroWidth: m.zeroWidth } })),
  );

  function edit(m: Member) {
    editing = m.emote.id;
    alias = m.name;
    zeroWidth = m.zeroWidth;
    failure = '';
    dialog.open();
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!editing || aliasError || saving) return;
    saving = true;
    failure = '';
    try {
      await gql(UPDATE_SET_EMOTE, { setId, emoteId: editing, input: { name: alias.trim(), zeroWidth } });
      const id = editing;
      const from = items.find((m) => m.emote.id === id)?.name ?? '';
      items = items.map((m) => (m.emote.id === id ? { ...m, name: alias.trim(), zeroWidth } : m));
      dialog.close();
      notify('Saved.');
      void onchange({ kind: 'rename', id, from, to: alias.trim() });
    } catch (err) {
      failure = err instanceof ApiError && err.message ? err.message : 'Couldn’t save. Try again.';
    } finally {
      saving = false;
    }
  }

  async function remove(m: Member) {
    const id = m.emote.id;
    if (removing.has(id)) return;
    removing = new Set([...removing, id]);
    // Focus goes to the row that takes this one's place (the next, or the last), not the page.
    const at = tiles.findIndex((t) => t.id === id);
    try {
      await gql(REMOVE_SET_EMOTE, { setId, emoteId: id });
      notify(`${iso(m.name)} removed.`);
      items = items.filter((x) => x.emote.id !== id);
      total = Math.max(0, total - 1);
      removedSince += 1;
      await onchange({ kind: 'remove', id, name: m.name });
      await tick();
      const rows = gridEl?.querySelectorAll<HTMLElement>('.below .danger');
      const next = rows?.length ? rows[Math.min(at, rows.length - 1)] : null;
      (next ?? heading)?.focus();
    } catch (err) {
      fail(err);
    } finally {
      const left = new Set(removing);
      left.delete(id);
      removing = left;
    }
  }
</script>

<!-- Flat (redesign round 2): a slim bar (label, filter, mono capacity and its meter) over the
     set's emotes in the same grid as everywhere else; no panel box. -->
<section class="set-emotes">
  <div class="bar-row">
    <h2 class="lbl" bind:this={heading} tabindex="-1">In this set</h2>
    <span class="cap ui-mono"><Capacity {used} {capacity} /></span>
    <span class="mtr"><Meter used={used} capacity={capacity} /></span>
    <label class="find">
      <Icon name="search" size={15} />
      <input class="ui-input filter" type="search" bind:value={filter} placeholder="Filter this set…" aria-label="Filter emotes in this set" />
    </label>
  </div>
  {#if loading && items.length === 0}
    <State bare kind="loading" title="Loading emotes…" />
  {:else if problem}
    <State bare kind="error" title="Couldn’t load emotes">
      {problem}
      {#snippet actions()}<button class="ui-btn secondary small" type="button" onclick={() => read(false)}>Try again</button>{/snippet}
    </State>
  {:else if items.length === 0 && !asked}
    <State bare title="No emotes in this set yet">Search below to add emotes.</State>
  {:else if items.length === 0}
    <State bare title="No matches">No emotes match “{asked}”.</State>
  {:else}
    <div class="grid" bind:this={gridEl}>
      <EmoteGrid
        items={tiles}
        label="Emotes in this set"
        eager={12}
        href={(e) => (byId.get(e.id)?.emote.owner?.id === session.me?.id ? `/me/emotes/${e.id}` : `/emotes/${e.id}`)}
        note={(e) => {
          const em = byId.get(e.id)?.emote;
          const st = em?.state;
          if (st && st !== 'APPROVED') return STATE_LABEL[st].toLowerCase();
          // Added before personal sets took approved-for-personal-use emotes only: kept, but flagged.
          const pu = em?.approvals?.personalUse;
          if (personal && pu && pu !== 'APPROVED') return pu === 'DENIED' ? 'not for personal use' : 'personal use pending';
          return undefined;
        }}
      >
        {#snippet below(e)}
          {@const m = byId.get(e.id)}
          {#if m}
            <button class="ui-icon" type="button" aria-label="Rename {iso(m.name)}" title="Rename" onclick={() => edit(m)}>
              <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16v4ZM14 6l4 4" /></svg>
            </button>
            <button class="ui-icon danger" type="button" aria-label="Remove {iso(m.name)}" title="Remove"
              aria-disabled={removing.has(m.emote.id) ? 'true' : undefined} onclick={() => remove(m)}>
              <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M5 7h14M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
            </button>
          {/if}
        {/snippet}
      </EmoteGrid>
      <div class="foot"><LoadMore hasMore={items.length < total} busy={more} error={moreProblem} {total} onmore={loadMore} /></div>
    </div>
  {/if}
</section>

<Dialog bind:this={dialog} titleId="alias-title" busy={saving} guard={aliasChanged} onsubmit={save}>
  {#snippet heading()}Rename {#if aliasFor}<bdi>{aliasFor}</bdi>{:else}the emote{/if} in this set{/snippet}
  <label class="ui-field">
    <span class="ui-label">Name in this set</span>
    <input class="ui-input" bind:value={alias} maxlength="100" spellcheck="false" aria-invalid={aliasError ? 'true' : undefined} />
    {#if aliasError}<span class="ui-error">{aliasError}</span>{:else if failure}<span class="ui-error" role="alert">{failure}</span>{:else}<span class="ui-hint">Only applies to this set. The emote’s original name won’t change.</span>{/if}
  </label>
  <label class="ui-row">
    <div><strong>Zero-width</strong><span class="ui-hint">Drawn over the emote before it.</span></div>
    <input class="ui-switch" type="checkbox" bind:checked={zeroWidth} />
  </label>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={!!aliasError || saving}>{saving ? 'Saving…' : 'Save'}</button>
  {/snippet}
</Dialog>

<style>
  .bar-row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; min-height: 52px; padding: 6px 0; margin-bottom: 16px;
    border-bottom: 1px solid var(--border); }
  .lbl { margin: 0; font-size: var(--t-label, 12px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .lbl:focus { outline: none; }
  .cap { font-size: 12px; color: var(--muted); }
  .mtr { display: block; width: 120px; }
  .find { position: relative; display: block; flex: 0 1 260px; min-width: 0; margin-left: auto; }
  .find :global(svg) { position: absolute; left: 11px; top: 50%; translate: 0 -50%; color: var(--dim); pointer-events: none; }
  .filter { width: 100%; height: var(--ctl-h); min-height: var(--ctl-h); padding-left: 34px; }
  @media (max-width: 639.98px) { .find { flex-basis: 100%; margin-left: 0; } }
  .grid :global(.below) { min-height: 36px; }
  .foot { margin-top: 16px; }
  @media (hover: hover) { .danger:hover { color: var(--red); } }
  .danger[aria-disabled='true'] { opacity: .5; cursor: progress; }
  .ui-row .ui-hint { display: block; }
</style>
