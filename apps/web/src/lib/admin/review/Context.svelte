<script lang="ts">
  // What a reviewer weighs beside the picture: the uploader's history here (earlier uploads, how
  // many were approved, denied or still wait), possible duplicates (the same file, then pictures 90% alike, then close
  // names) and the upload's own Activity and Notes, plus Approvals once it is resolved (staff
  // change either approval there, ADR 0039). Three side loads per upload; each keeps only its
  // latest answer. Used by the inspector and by the focus view.
  import PanelState from '../ui/PanelState.svelte';
  import { gql } from '$lib/api';
  import { clean, count, dateTime } from '$lib/format';
  import type { AccountEmotesQuery, EmoteDuplicatesQuery, EmoteFieldsFragment, EmoteHistoryQuery } from '$lib/gql/graphql';
  import { ACCOUNT_EMOTES, ADD_EMOTE_NOTE, DELETE_EMOTE_NOTE, EMOTE_DUPLICATES, EMOTE_HISTORY, EMOTE_NOTES } from '$lib/queries';
  import Thumb from '$lib/tool/Thumb.svelte';
  import { STATE_LABEL } from '$lib/tool/state';
  import Segmented from '$lib/components/Segmented.svelte';
  import { can } from '$lib/tool/session.svelte';
  import AccountLink from '../AccountLink.svelte';
  import NoteList from '../NoteList.svelte';
  import ApprovalsPanel from '../ApprovalsPanel.svelte';
  import { describe, type Approvals } from '../queue';

  import type { Only } from './origin';

  type Props = {
    /** false: other uploads (history, duplicates) are listed by name only, so one picture is on screen (the focus view). */
    pictures?: boolean;
    emote: EmoteFieldsFragment & { approvals?: Approvals | null };
    resolved: boolean;
    /** A resolved upload's approvals were changed in the Approvals tab: the API's answer. */
    onapprovals?: (id: string, a: Approvals) => void;
    onreload?: (id: string) => void;
    /** Ids for the section heads, unique on the page. */
    idp?: string;
    /** The queue's address for just one uploader's uploads. */
    only?: Only;
  };
  let { emote, resolved, onapprovals, onreload, idp = 'rc', pictures = true, only }: Props = $props();
  const e = $derived(emote);
  // The inspector can be on the page twice (wide and narrow layouts): ids carry the instance.
  const inst = $props.id();
  const uid = $derived(`${idp}-${inst}`);

  let tab = $state<'activity' | 'notes' | 'approvals'>('activity');
  const approvalTab = $derived(resolved && (can('emotes.review') || can('emotes.review_personal')));
  $effect(() => {
    if (!approvalTab && tab === 'approvals') tab = 'activity';
  });
  let noteCount = $state<number | null>(null);

  let history = $state<EmoteHistoryQuery['emoteHistory'] | null>(null);
  let historyProblem = $state(false);
  let dupes = $state<EmoteDuplicatesQuery['emoteDuplicates'] | null>(null);
  let dupesProblem = $state(false);
  type Earlier = AccountEmotesQuery['accountEmotes'];
  let earlier = $state<Earlier | null>(null);
  let earlierProblem = $state(false);
  let seq = 0;
  async function loadHistory(id: string, mine: number) {
    history = null;
    historyProblem = false;
    try {
      const r = (await gql(EMOTE_HISTORY, { emoteId: id })).emoteHistory;
      if (mine === seq) history = r;
    } catch {
      if (mine === seq) historyProblem = true;
    }
  }
  async function loadDupes(id: string, mine: number) {
    dupes = null;
    dupesProblem = false;
    try {
      const r = (await gql(EMOTE_DUPLICATES, { emoteId: id })).emoteDuplicates;
      if (mine === seq) dupes = r;
    } catch {
      if (mine === seq) dupesProblem = true;
    }
  }
  // The uploader's latest uploads (this one left out), in every state; kept per uploader.
  const EARLIER = 24;
  const owners = new Map<string, Earlier>();
  async function loadEarlier(accountId: string, mine: number) {
    earlierProblem = false;
    const known = owners.get(accountId);
    earlier = known ?? null;
    if (known) return;
    try {
      const r = (await gql(ACCOUNT_EMOTES, { accountId, page: 1, perPage: EARLIER })).accountEmotes;
      owners.set(accountId, r);
      if (mine === seq) earlier = r;
    } catch {
      if (mine === seq) earlierProblem = true;
    }
  }
  $effect(() => {
    const id = e.id;
    const owner = e.owner?.id;
    const mine = ++seq;
    noteCount = null;
    loadHistory(id, mine);
    loadDupes(id, mine);
    if (owner) loadEarlier(owner, mine);
    else earlier = null;
  });
  const others = $derived(earlier ? earlier.items.filter((x) => x.id !== e.id) : []);
  const tally = $derived.by(() => {
    // An unlisted emote whose listing was denied counts as denied (ADR 0113), not as approved.
    const t = { APPROVED: 0, REJECTED: 0, PENDING: 0, TAKEN_DOWN: 0 } as Record<string, number>;
    for (const x of others) {
      const s = x.state === 'APPROVED' && x.approvals?.publicListing === 'DENIED' ? 'REJECTED' : x.state;
      t[s] = (t[s] ?? 0) + 1;
    }
    return t;
  });
  const sameFile = $derived(dupes?.filter((d) => d.sameFile).length ?? 0);
</script>

<section class="adm-sec" aria-labelledby="{uid}-up">
  <h3 id="{uid}-up" class="adm-label">Uploader history{#if earlier}<span class="n">{count(Math.max(0, earlier.total - (earlier.items.some((x) => x.id === e.id) ? 1 : 0)))} earlier</span>{/if}</h3>
  {#if !e.owner}
    <p class="hint">No uploader on record.</p>
  {:else if earlierProblem}
    <p class="hint">Couldn’t load uploader history. <button class="retry" type="button" onclick={() => e.owner && loadEarlier(e.owner.id, seq)}>Try again</button></p>
  {:else if !earlier}
    <p class="hint" aria-busy="true">Loading…</p>
  {:else if !others.length}
    <p class="hint">First upload.</p>
  {:else}
    <ul class="adm-flags tally">
      <li class="ok"><span class="adm-num">{count(tally.APPROVED)}</span> approved</li>
      <li class:warn={tally.REJECTED > 0}><span class="adm-num">{count(tally.REJECTED)}</span> denied</li>
      <li><span class="adm-num">{count(tally.PENDING)}</span> waiting</li>
      {#if tally.TAKEN_DOWN}<li class="warn"><span class="adm-num">{count(tally.TAKEN_DOWN)}</span> taken down</li>{/if}
      {#if only && !resolved && tally.PENDING && e.owner}<li><a class="retry" href={only({ uploader: e.owner.id })}>Show only their uploads</a></li>{/if}
      {#if earlier.total > earlier.items.length}<li>of the latest <span class="adm-num">{count(others.length)}</span></li>{/if}
    </ul>
    <ul class="adm-strip small" aria-label="Earlier uploads">
      {#each others.slice(0, 12) as x (x.id)}
        <li>
          <a class="mini" class:nopic={!pictures} href="/emotes/{encodeURIComponent(x.id)}" target="_blank" rel="noopener" title="{clean(x.name)}: {STATE_LABEL[x.state]}">
            {#if pictures}<span class="mpic"><Thumb emote={x} name="" box={32} /></span>{/if}
            <span class="mname"><bdi>{clean(x.name)}</bdi></span>
            <span class="mstate" class:ok={x.state === 'APPROVED'} class:bad={x.state === 'REJECTED' || x.state === 'TAKEN_DOWN'}>{STATE_LABEL[x.state]}</span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<section class="adm-sec" aria-labelledby="{uid}-dupes">
  <h3 id="{uid}-dupes" class="adm-label">
    Possible duplicates
    {#if sameFile}<span class="same">{sameFile === 1 ? 'Same file as 1 other' : `Same file as ${count(sameFile)} others`}</span>{/if}
    {#if dupes?.length}<span class="n">{count(dupes.length)}</span>{/if}
  </h3>
  {#if dupesProblem}
    <p class="hint">Couldn’t check for duplicates. <button class="retry" type="button" onclick={() => loadDupes(e.id, seq)}>Try again</button></p>
  {:else if dupes === null}
    <p class="hint" aria-busy="true">Checking…</p>
  {:else if dupes.length === 0}
    <p class="hint">No matching files, pictures or similar names found.</p>
  {:else}
    <ul class="adm-strip" aria-label="Possible duplicates">
      {#each dupes as d (d.emote.id)}
        <li>
          <a class="mini" class:nopic={!pictures} href="/emotes/{encodeURIComponent(d.emote.id)}" target="_blank" rel="noopener" title="{clean(d.emote.name)} by {clean(d.emote.owner?.displayName) || 'unknown'}">
            {#if pictures}<span class="mpic"><Thumb emote={d.emote} name="" box={32} /></span>{/if}
            <span class="mname"><bdi>{clean(d.emote.name)}</bdi></span>
            <span class="mstate">
              {#if d.sameFile}<b class="bad">Same file</b>{:else if d.picture}<b class="bad">Picture <span class="adm-num">{d.picture}%</span></b>{:else}Name <span class="adm-num">{Math.round(d.similarity * 100)}%</span>{/if}
              · <bdi>{clean(d.emote.owner?.displayName) || 'Unknown'}</bdi>
            </span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<section class="adm-sec lower">
  <Segmented label="Show" size="s" value={tab} onchange={(v) => (tab = v)}
    options={[
      { value: 'activity', label: history ? `Activity ${history.length + 1}` : 'Activity', icon: 'activity' },
      { value: 'notes', label: noteCount === null ? 'Notes' : `Notes ${noteCount}`, icon: 'message-square' },
      ...(approvalTab ? [{ value: 'approvals' as const, label: 'Approvals', icon: 'check' as const }] : []),
    ]} />
  <div class="pane">
    <div hidden={tab !== 'activity'}>
      {#if historyProblem || !history}
        <PanelState problem={historyProblem} what="activity" onretry={() => loadHistory(e.id, seq)} />
      {:else}
        <ol class="log">
          {#each history as h (h.id)}
            {@const d = describe(h)}
            <li>
              <span class="line"><span>{d.text} · <AccountLink id={h.actorId} /></span>{#if d.detail}<span class="more">{d.detail}</span>{/if}</span>
              <time class="adm-num" datetime={h.createdAt}>{dateTime(h.createdAt)}</time>
            </li>
          {/each}
          <li>
            <span class="line"><span>Uploaded · <AccountLink id={e.owner?.id} name={e.owner?.displayName} /></span></span>
            <time class="adm-num" datetime={e.createdAt}>{dateTime(e.createdAt)}</time>
          </li>
        </ol>
      {/if}
    </div>
    <div hidden={tab !== 'notes'}>
      <NoteList
        key={e.id}
        load={async () => (await gql(EMOTE_NOTES, { emoteId: e.id })).emoteNotes}
        add={async (body) => (await gql(ADD_EMOTE_NOTE, { emoteId: e.id, body })).addEmoteNote}
        remove={(id) => gql(DELETE_EMOTE_NOTE, { id })}
        placeholder="Note for other reviewers: hold reason, comparisons, or context."
        oncount={(n) => (noteCount = n)}
      />
    </div>
    {#if approvalTab}
      <div hidden={tab !== 'approvals'}>
        <ApprovalsPanel emote={e} id="{uid}-approvals" onsaved={(a, id) => { onapprovals?.(id, a); if (id === e.id) void loadHistory(id, seq); }} {onreload} />
      </div>
    {/if}
  </div>
</section>

<style>
  p, h3 { margin: 0; }
  .adm-label { display: flex; align-items: center; gap: 8px; }
  .adm-label .n { margin-left: auto; font-family: var(--font-mono); font-weight: 500; letter-spacing: 0; text-transform: none; color: var(--dim); }
  .same { color: var(--red); letter-spacing: 0; text-transform: none; font-weight: 600; }
  .hint { min-height: 20px; font-size: var(--t-small); color: var(--muted); }
  a.retry { text-decoration: none; }
  .retry { padding: 0; border: 0; background: none; font: inherit; color: var(--accent-text); cursor: pointer; }
  .tally { gap: 2px 12px; }
  .adm-strip { grid-auto-columns: minmax(140px, 170px); }
  .adm-strip.small { grid-auto-columns: minmax(118px, 136px); }
  .mini { display: grid; grid-template-columns: 34px minmax(0, 1fr); grid-template-rows: auto auto; column-gap: 8px; align-items: center; min-height: 52px; padding: 6px 8px;
    color: var(--text); text-decoration: none; transition: background-color var(--fast); }
  .mini.nopic { grid-template-columns: minmax(0, 1fr); min-height: 44px; }
  .mpic { grid-row: 1 / 3; display: grid; place-items: center; width: 34px; height: 34px; }
  .mname, .mstate { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mname { font-size: var(--t-fine); font-weight: 600; }
  .mstate { font-size: 12px; color: var(--muted); }
  .ok { color: var(--green); }
  .bad { color: var(--red); }
  .mini:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (hover: hover) { .mini:hover { background: var(--row-hover); } }

  .pane { min-height: 120px; }
  .log { list-style: none; margin: 0; padding: 0; }
  .log > li { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; padding: 8px 0; border-bottom: 1px solid var(--border); }
  .log > li:last-child { border-bottom: 0; }
  .line { display: grid; gap: 2px; min-width: 0; font-size: var(--t-small); }
  .more { color: var(--muted); white-space: pre-wrap; overflow-wrap: anywhere; }
  .log time { flex: none; font-size: 12px; color: var(--dim); }
</style>
