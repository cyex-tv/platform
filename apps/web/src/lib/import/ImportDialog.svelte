<script lang="ts">
  // The emote import (ADR 0043), one dialog for the whole site (import.svelte.ts opens it). It
  // grows with the window (up to 1440 × 1000; phones: a full-height sheet) and has two screens, after a question
  // the first time: which of your user IDs goes to which platform. Nobody is asked about you before that yes.
  //   Pick   every platform with emotes of yours loads at once, everything not here yet picked, so
  //          Import works straight away. On wide windows a side column lists the platforms (picked
  //          of total, a box that picks all or none), the filters with their counts (not here yet,
  //          everything, picked, name clashes, animated, wide, private), what the pick comes in as,
  //          and the platforms that can't be used and why; on narrow ones the platforms and filters
  //          are chip rows over the grid. The grid (ImportGrid) has a section per platform; search by
  //          name, grid or list, click, Shift+click, drag, Space, and Ctrl/⌘+A (every emote shown).
  //          Names two of your emotes share are marked, and "Keep one of each" unpicks the extras.
  //          The footer keeps the count and the Import button in view.
  //   Run    the platforms start one after another (one import runs at a time), each read until
  //          done: progress per platform at the side; what needs a look (failed, left out, with
  //          the reason) first, then what came in, each linking to it. It can be closed: the run
  //          carries on, and a toast and the notification say when.
  import { tick } from 'svelte';
  import { gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { useToolButtons } from '$lib/components/btn';
  import * as S from '$lib/components/browse/selection';
  import { clean, count } from '$lib/format';
  import { IMPORT_PREVIEW, IMPORT_SOURCES } from '$lib/queries';
  import * as F from './flow';
  import ImportGrid from './ImportGrid.svelte';
  import ProviderPicture from './ProviderPicture.svelte';
  import { closeImport, finished, importFlow, resetRun, resumeRun, startRun } from './import.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { noteImport } from '$lib/campaigns/campaigns.svelte';

  useToolButtons();
  let dialog: HTMLDialogElement;
  let opener: Element | null = null;

  type Phase = 'ask' | 'loading' | 'failed' | 'pick' | 'run';
  let phase = $state<Phase>('loading');
  let sources = $state<F.Source[]>([]);
  let loadProblem = $state<F.Problem | null>(null);

  type Part = { preview: F.Preview | null; loading: boolean; problem: F.Problem | null; sel: S.Selection };
  let parts = $state<Partial<Record<F.Provider, Part>>>({});
  let view = $state<'grid' | 'list'>('grid');
  let show = $state<F.Show>('new');
  let only = $state<F.Provider | null>(null);
  let query = $state('');
  /** The last pick the cap refused, said in the footer until the next change. */
  let capNote = $state('');

  // Narrow windows put the platforms and filters in chip rows over the grid (no side column).
  let narrow = $state(false);
  $effect(() => {
    if (typeof matchMedia !== 'function') return;
    const mq = matchMedia('(max-width: 899.98px)');
    const set = () => (narrow = mq.matches);
    set();
    mq.addEventListener?.('change', set);
    return () => mq.removeEventListener?.('change', set);
  });

  const offered = $derived(F.offered(sources));
  const others = $derived(sources.filter((s) => !offered.includes(s)));
  const nameOf = (p: F.Provider) => sources.find((s) => s.provider === p)?.name ?? p;
  const MAX = 1000;
  const line = $derived(`Only emotes you uploaded yourself can come over: ${F.listJoin(sources.map((s) => s.name)) || '7TV, BTTV and FFZ'}.`);

  /** What looking for your emotes tells the other platforms. */
  const sent = $derived(F.lookupText((session.me?.identities ?? []).map((i) => i.platform)));
  async function look() {
    importFlow.agreed = true;
    void load();
    await tick();
    focusTop();
  }

  async function load() {
    if (sent && !importFlow.agreed) {
      phase = 'ask';
      return;
    }
    phase = 'loading';
    loadProblem = null;
    try {
      sources = (await gql(IMPORT_SOURCES, {})).importSources;
    } catch (e) {
      loadProblem = F.problem(e);
      phase = 'failed';
      return;
    }
    // An import of yours still running (another tab, or before a reload): follow it.
    const busy = sources.find((s) => s.runningJobId);
    if (busy && !importFlow.parts.length) {
      phase = 'run';
      void resumeRun(busy.provider, busy.name, busy.runningJobId!).catch(() => {});
      return;
    }
    show = 'new';
    only = null;
    query = '';
    capNote = '';
    phase = 'pick';
    for (const s of F.offered(sources)) void preview(s.provider);
  }

  async function preview(p: F.Provider) {
    const was = parts[p];
    parts[p] = { preview: null, sel: S.EMPTY, ...was, loading: true, problem: null };
    try {
      const got = (await gql(IMPORT_PREVIEW, { provider: p })).importPreview;
      const max = got.maxPerImport ?? MAX;
      parts[p] = { ...parts[p]!, preview: got, loading: false, sel: was?.preview ? parts[p]!.sel : { ids: F.defaults(got.emotes).slice(0, max), anchor: null } };
    } catch (e) {
      parts[p] = { ...parts[p]!, loading: false, problem: F.problem(e) };
    }
  }

  $effect(() => {
    if (importFlow.open && !dialog.open) {
      opener = document.activeElement;
      dialog.showModal();
      if (importFlow.parts.length && !finished()) phase = 'run';
      else if (phase !== 'pick') {
        resetRun();
        parts = {};
        void load();
      }
      void tick().then(focusTop);
    } else if (!importFlow.open && dialog.open) dialog.close();
  });


  function focusTop() {
    dialog?.querySelector<HTMLElement>('[data-focus]')?.focus();
  }
  function close() {
    closeImport();
  }
  function closed() {
    importFlow.open = false;
    if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
    opener = null;
  }
  function cancel(e: Event) {
    e.preventDefault();
    close();
  }

  // ---- Pick.
  const max = (p: F.Provider) => parts[p]?.preview?.maxPerImport ?? MAX;
  const emotesOf = (p: F.Provider) => parts[p]?.preview?.emotes ?? [];
  const names = $derived(F.clashNames(offered.map((s) => emotesOf(s.provider))));
  const inView = $derived(offered.filter((s) => !only || s.provider === only).map((s) => s.provider));
  const pickedSet = (p: F.Provider) => new Set(parts[p]?.sel.ids ?? []);
  /** The emotes a platform shows now (filter and search). */
  const shownOf = (p: F.Provider) => {
    const on = pickedSet(p);
    return emotesOf(p).filter((e) => F.shown(e, show, on.has(e.externalId), names, query));
  };
  const shown = $derived(Object.fromEntries(offered.map((s) => [s.provider, shownOf(s.provider)])) as Record<F.Provider, F.PreviewEmote[]>);
  const shownTotal = $derived(inView.reduce((n, p) => n + (shown[p]?.length ?? 0), 0));

  const SHOWS: { value: F.Show; label: string }[] = [
    { value: 'new', label: 'Not here yet' },
    { value: 'picked', label: 'Picked' },
    { value: 'clash', label: 'Name clashes' },
    { value: 'animated', label: 'Animated' },
    { value: 'wide', label: 'Wide' },
    { value: 'private', label: 'Private' },
    { value: 'all', label: 'Everything' },
  ];
  /** How many each filter shows over the platforms in view (the search left aside). */
  const showCounts = $derived.by(() => {
    const out = Object.fromEntries(SHOWS.map((s) => [s.value, 0])) as Record<F.Show, number>;
    for (const p of inView) {
      const on = pickedSet(p);
      for (const e of emotesOf(p)) for (const s of SHOWS) if (F.shown(e, s.value, on.has(e.externalId), names, '')) out[s.value] += 1;
    }
    return out;
  });

  function step(p: F.Provider, s: S.Step) {
    const cur = parts[p];
    if (!cur) return;
    parts[p] = { ...cur, sel: s.sel };
    capNote = s.refused ? `One import takes up to ${count(max(p))} emotes from ${nameOf(p)}. Import the rest after it.` : '';
  }
  const selectableShown = (p: F.Provider) => (shown[p] ?? []).filter((e) => !e.alreadyImported).map((e) => e.externalId);
  function pickShown(p: F.Provider) {
    const cur = parts[p];
    if (cur?.preview) step(p, S.all(cur.sel, selectableShown(p), max(p)));
  }
  function dropShown(p: F.Provider) {
    const cur = parts[p];
    if (!cur) return;
    const drop = new Set(selectableShown(p));
    step(p, { sel: { ...cur.sel, ids: cur.sel.ids.filter((id) => !drop.has(id)) }, refused: 0 });
  }
  /** The platform's box: everything it has (up to the cap), or nothing. */
  function togglePlatform(p: F.Provider) {
    const cur = parts[p];
    if (!cur?.preview) return;
    if (cur.sel.ids.length) step(p, { sel: S.EMPTY, refused: 0 });
    else step(p, S.all(S.EMPTY, F.selectable(cur.preview.emotes), max(p)));
  }
  function pickAllShown() {
    for (const p of inView) pickShown(p);
  }
  function keepOne() {
    const drop = F.extraNames(offered.map((s) => ({ provider: s.provider, emotes: emotesOf(s.provider), ids: parts[s.provider]?.sel.ids ?? [] })));
    for (const [p, ids] of Object.entries(drop) as [F.Provider, string[]][]) {
      const cur = parts[p];
      if (cur) parts[p] = { ...cur, sel: { ...cur.sel, ids: cur.sel.ids.filter((id) => !ids.includes(id)) } };
    }
  }
  const extras = $derived(Object.values(F.extraNames(offered.map((s) => ({ provider: s.provider, emotes: emotesOf(s.provider), ids: parts[s.provider]?.sel.ids ?? [] })))).reduce((n, l) => n + (l?.length ?? 0), 0));

  // Ctrl/⌘+A picks every emote shown; Esc in the search clears it before it closes anything.
  function pickKeys(ev: KeyboardEvent) {
    const t = ev.target as HTMLElement;
    if (t.closest('input, textarea, [contenteditable]')) return;
    if ((ev.key === 'a' || ev.key === 'A') && (ev.ctrlKey || ev.metaKey) && !ev.altKey) {
      ev.preventDefault();
      pickAllShown();
    }
  }
  function searchKeys(ev: KeyboardEvent) {
    if (ev.key === 'Escape' && query) {
      ev.preventDefault();
      ev.stopPropagation();
      query = '';
    }
  }
  function clearFilters() {
    query = '';
    show = 'new';
    only = null;
  }

  /** What each platform sends now. */
  const plannedIds = (p: F.Provider) => {
    const cur = parts[p];
    if (!cur?.preview) return [];
    return F.sending(cur.preview.emotes, { mode: 'custom', ids: cur.sel.ids }, max(p));
  };
  const planned = $derived(Object.fromEntries(offered.map((s) => [s.provider, plannedIds(s.provider)])) as Record<F.Provider, string[]>);
  const keptList = $derived(offered.map((s) => s.provider).filter((p) => (planned[p]?.length ?? 0) > 0));
  const grand = $derived(keptList.reduce((n, p) => n + planned[p].length, 0));
  const busy = $derived(offered.some((s) => parts[s.provider]?.loading));
  const tallyLines = $derived(F.tallyLines(F.addTallies(keptList.map((p) => F.tally(emotesOf(p), planned[p])))));
  const pickLine = $derived(grand ? `${F.emotes(grand)} picked from ${F.listJoin(keptList.map(nameOf))}` : busy ? 'Looking for your emotes…' : 'Nothing picked yet');

  // ---- Run.
  async function start() {
    const list = keptList.map((p) => ({ provider: p, name: nameOf(p), ids: planned[p] }));
    if (!list.length) return;
    phase = 'run';
    void startRun(list);
    await tick();
    focusTop();
  }
  function again() {
    resetRun();
    parts = {};
    void load();
  }
  const runDone = $derived(importFlow.parts.length > 0 && importFlow.parts.every((p) => p.state === 'done' || p.state === 'failed'));
  const items = $derived(importFlow.parts.flatMap((r) => (r.job?.items ?? []).map((it) => ({ ...it, provider: r.provider, from: r.name }))));
  const problems = $derived(items.filter((i) => i.outcome !== 'IMPORTED'));
  const imported = $derived(items.filter((i) => i.outcome === 'IMPORTED'));
  const totals = $derived(importFlow.parts.reduce((t, r) => ({ imported: t.imported + (r.job?.imported ?? 0), skipped: t.skipped + (r.job?.skipped ?? 0), failed: t.failed + (r.job?.failed ?? 0) }), { imported: 0, skipped: 0, failed: 0 }));
  // A run that brought emotes in may have given a campaign's days (ADR 0081): the offers are read
  // again, and the campaign pop-up thanks for them once this dialog is closed. Once per run (the dialog stays
  // built, so this runs whether it is open or not).
  let noted: unknown = null;
  $effect(() => {
    if (!runDone || totals.imported < 1 || noted === importFlow.parts) return;
    noted = importFlow.parts;
    void noteImport();
  });
  // A new screen (loading, picking, nothing to import, running, done) fits its own content: drop the
  // height dialogs.ts kept from the screen before; it keeps the new one from here on.
  const screen = $derived(`${phase}:${phase === 'pick' ? offered.length > 0 : ''}:${phase === 'run' ? runDone : ''}`);
  $effect(() => {
    void screen;
    dialog?.style.removeProperty('min-height');
  });

  /** What was sent and hasn't been read back yet, so the run shows every emote from the start. */
  const waiting = $derived(
    importFlow.parts.flatMap((r) => {
      const got = new Set((r.job?.items ?? []).map((i) => i.externalId));
      return r.state === 'failed' ? [] : r.ids.filter((id) => !got.has(id)).map((id) => ({ provider: r.provider, id }));
    }),
  );
  const pictureOf = (p: F.Provider, id: string) => parts[p]?.preview?.emotes.find((e) => e.externalId === id);
</script>

{#snippet platformBox(p: F.Provider)}
  {@const cur = parts[p]}
  {@const all = cur?.preview ? Math.min(F.selectable(cur.preview.emotes).length, max(p)) : 0}
  {@const n = cur?.sel.ids.length ?? 0}
  <button type="button" class="box" role="checkbox" aria-checked={n === 0 ? 'false' : n >= all ? 'true' : 'mixed'} aria-label="Import from {nameOf(p)}"
    disabled={!cur?.preview || !all} onclick={() => togglePlatform(p)}>
    {#if n > 0 && n >= all}<Icon name="check" size={12} stroke={2.4} />{:else if n > 0}<Icon name="minus" size={12} stroke={2.4} />{/if}
  </button>
{/snippet}

{#snippet platformCount(p: F.Provider)}
  {@const cur = parts[p]}
  {#if cur?.problem}<span class="err-s">Didn’t load</span>
  {:else if !cur?.preview}<span class="dim">Loading…</span>
  {:else}<span class="mono">{count(planned[p]?.length ?? 0)}/{count(F.selectable(cur.preview.emotes).length)}</span>{/if}
{/snippet}

{#snippet sideExtra()}
  <section class="side-sec" aria-labelledby="sum-h">
    <h3 class="label" id="sum-h">Comes in as</h3>
    {#if tallyLines.length}
      <ul class="lines">{#each tallyLines as l (l)}<li>{l}</li>{/each}</ul>
    {:else}
      <p class="lines dim">Nothing picked yet.</p>
    {/if}
    <p class="fine">Imported emotes are normal emotes here: rename, tag or delete them as usual.</p>
  </section>
  {#if others.length}
    <section class="side-sec" aria-labelledby="na-h">
      <h3 class="label" id="na-h">Not available</h3>
      <ul class="lines why" aria-label="Not available">
        {#each others as s (s.provider)}<li><b>{s.name}</b>: {F.whyNot(s)}</li>{/each}
      </ul>
    </section>
  {/if}
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog class="ui-dialog import-dialog" bind:this={dialog} aria-labelledby="import-title" aria-describedby="import-line" oncancel={cancel} onclose={closed}>
  <div class="panel">
    <header class="top">
      <div class="text">
        <h2 id="import-title" tabindex="-1" data-focus>Import your emotes</h2>
        <p id="import-line">{line}</p>
      </div>
      <button class="ui-icon close" type="button" aria-label="Close" onclick={close}><Icon name="x" size={18} /></button>
    </header>

    {#if phase === 'ask'}
      <div class="whole">
        <State title="Look for your emotes?" bare>
          {sent} Nothing is sent until you press the button.
          {#snippet actions()}<button class="ui-btn primary" type="button" onclick={look}>Look for my emotes</button>{/snippet}
        </State>
      </div>
    {:else if phase === 'loading'}
      <div class="whole"><State kind="loading" title="Looking for your emotes…" bare /></div>
    {:else if phase === 'failed' && loadProblem}
      <div class="whole">
        <State kind="error" title={loadProblem.title} bare>
          {loadProblem.text}
          {#snippet actions()}<button class="ui-btn secondary" type="button" onclick={load}>Try again</button>{/snippet}
        </State>
      </div>
    {:else if phase === 'pick' && !offered.length}
      <div class="whole">
        <State title="Nothing to import" bare>
          We didn’t find any emotes of yours to bring over.
          {#if others.length}
            <ul class="lines why center" aria-label="Not available">
              {#each others as s (s.provider)}<li><b>{s.name}</b>: {F.whyNot(s)}</li>{/each}
            </ul>
          {/if}
        </State>
      </div>
    {:else if phase === 'pick'}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="layout" class:narrow onkeydown={pickKeys}>
        <aside class="side" aria-label="Platforms and filters">
          <section class="side-sec" aria-labelledby="plat-h">
            <h3 class="label" id="plat-h">Platforms</h3>
            <ul class="rows plats">
              {#if offered.length > 1}
                <li class="row" class:on={!only}>
                  <span class="box-gap" aria-hidden="true"></span>
                  <button type="button" class="row-btn" aria-pressed={!only} onclick={() => (only = null)}><span class="row-name">All platforms</span><span class="mono">{count(grand)}</span></button>
                </li>
              {/if}
              {#each offered as s (s.provider)}
                <li class="row" class:on={only === s.provider}>
                  {@render platformBox(s.provider)}
                  <button type="button" class="row-btn" aria-pressed={only === s.provider} onclick={() => (only = only === s.provider ? null : s.provider)}>
                    <span class="row-name">{s.name}</span>{@render platformCount(s.provider)}
                  </button>
                </li>
              {/each}
            </ul>
          </section>
          <section class="side-sec" aria-labelledby="show-h">
            <h3 class="label" id="show-h">Show</h3>
            <ul class="rows shows">
              {#each SHOWS as s (s.value)}
                {#if s.value === 'new' || s.value === 'all' || s.value === 'picked' || showCounts[s.value] > 0}
                  <li class="row" class:on={show === s.value}>
                    <button type="button" class="row-btn" aria-pressed={show === s.value} onclick={() => (show = show === s.value && s.value !== 'new' ? 'new' : s.value)}>
                      <span class="row-name">{s.label}</span><span class="mono">{count(showCounts[s.value])}</span>
                    </button>
                  </li>
                {/if}
              {/each}
            </ul>
          </section>
          {#if !narrow}{@render sideExtra()}{/if}
        </aside>

        <div class="main">
          <div class="toolbar">
            <label class="search">
              <Icon name="search" size={15} />
              <input class="search-in" type="search" placeholder="Search by name" aria-label="Search your emotes by name" autocomplete="off" spellcheck="false"
                bind:value={query} onkeydown={searchKeys} />
            </label>
            <span class="shown-n dim" aria-live="polite">{count(shownTotal)} shown</span>
            <Segmented label="View" size="s" height={32} compact options={[{ value: 'grid', label: 'Grid', icon: 'grid' }, { value: 'list', label: 'List', icon: 'list' }]}
              value={view} onchange={(v) => (view = v)} />
          </div>
          <div class="scroll" data-scroll>
            {#if show === 'clash'}
              <div class="callout" role="note">
                <p>Both emotes can be imported. To use both in one set, give one a different name in that set.</p>
                <button class="ui-btn secondary small" type="button" disabled={!extras} onclick={keepOne}>Keep one of each{extras ? ` (unpick ${count(extras)})` : ''}</button>
              </div>
            {/if}
            {#each inView as p (p)}
              {@const cur = parts[p]}
              {@const list = shown[p] ?? []}
              {#if cur?.problem}
                <section class="src" aria-labelledby="src-{p}">
                  <header class="src-head"><h3 id="src-{p}">{nameOf(p)}</h3></header>
                  <div class="src-state">
                    <State kind="error" title={cur.problem.title} bare>
                      {cur.problem.text}
                      {#snippet actions()}{#if cur.problem?.retry}<button class="ui-btn secondary" type="button" onclick={() => preview(p)}>Try again</button>{/if}{/snippet}
                    </State>
                  </div>
                </section>
              {:else if !cur?.preview}
                <section class="src" aria-labelledby="src-{p}">
                  <header class="src-head"><h3 id="src-{p}">{nameOf(p)}</h3></header>
                  <div class="src-state"><State kind="loading" title="Loading your emotes on {nameOf(p)}…" bare /></div>
                </section>
              {:else if list.length}
                {@const sel = selectableShown(p)}
                {@const on = pickedSet(p)}
                {@const pickedHere = sel.filter((id) => on.has(id)).length}
                <section class="src" aria-labelledby="src-{p}">
                  <header class="src-head">
                    <h3 id="src-{p}">{nameOf(p)}</h3>
                    <span class="src-n">{count(planned[p]?.length ?? 0)} of {count(F.selectable(cur.preview.emotes).length)} picked</span>
                    <span class="grow"></span>
                    {#if sel.length}
                      <button class="ui-btn ghost small" type="button" disabled={pickedHere >= Math.min(sel.length, max(p))} onclick={() => pickShown(p)}>Select all</button>
                      <button class="ui-btn ghost small" type="button" disabled={!pickedHere} onclick={() => dropShown(p)}>Select none</button>
                    {/if}
                  </header>
                  {#if cur.preview.note}<p class="src-note">{cur.preview.note}</p>{/if}
                  {#if F.selectable(cur.preview.emotes).length > max(p)}<p class="src-note">One import takes up to {count(max(p))} emotes from {nameOf(p)}. Import the rest after it.</p>{/if}
                  <ImportGrid emotes={list} sel={cur.sel} {view} max={max(p)} from={nameOf(p)} {names} onstep={(s) => step(p, s)} />
                </section>
              {/if}
            {/each}
            {#if !busy && !shownTotal && inView.every((p) => parts[p]?.preview)}
              <div class="src-state">
                <State title={query ? `Nothing matches “${query}”` : 'Nothing to show here'} bare>
                  {query ? 'Try another part of the name.' : 'No emotes of yours fit this filter.'}
                  {#snippet actions()}<button class="ui-btn secondary" type="button" onclick={clearFilters}>Show everything new</button>{/snippet}
                </State>
              </div>
            {/if}
            {#if narrow}<div class="narrow-extra">{@render sideExtra()}</div>{/if}
            <p class="fine hint">Click to pick, Shift+click for a range, or drag over several. Space and Shift+Space work too; Ctrl+A picks every emote shown.</p>
          </div>
        </div>
      </div>
    {:else if phase === 'run'}
      <div class="layout" class:narrow>
        <aside class="side run-side" aria-label="Progress">
          <section class="side-sec" aria-labelledby="prog-h">
            <h3 class="label" id="prog-h">Progress</h3>
            <ul class="runs">
              {#each importFlow.parts as r (r.provider + (r.job?.id ?? ''))}
                {@const j = r.job}
                {@const pct = j && j.total ? Math.round((j.done / j.total) * 100) : r.state === 'done' ? 100 : 0}
                <li>
                  <div class="run-head">
                    <b>{r.name}</b>
                    <span class="mono dim" aria-live="polite">
                      {#if r.state === 'queued'}Waiting
                      {:else if j}{count(j.done)} / {count(j.total)}{r.state === 'done' ? ' · done' : r.state === 'failed' ? ' · stopped' : ''}
                      {:else if r.state === 'failed'}Didn’t start
                      {:else}Starting…{/if}
                    </span>
                  </div>
                  <span class="progress" class:bad={r.state === 'failed'} role="progressbar" aria-label="{r.name} import" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}><i style:width="{pct}%"></i></span>
                  {#if j}<p class="small dim">{count(j.imported)} imported · {count(j.skipped)} left out · {count(j.failed)} failed</p>{/if}
                  {#if r.error}<p class="err" role="alert">{r.error}</p>{/if}
                </li>
              {/each}
            </ul>
          </section>
          {#if !narrow}
            <section class="side-sec">
              <p class="fine">{runDone ? 'Imported emotes are normal emotes here: rename, tag or delete them as usual.' : 'You can close this. The import carries on, and you’ll get a notification when it’s done. Keep this tab open until every platform has started.'}</p>
            </section>
          {/if}
        </aside>
        <div class="main">
          <div class="scroll" data-scroll>
            <div class="run-top">
              <h3 id="run-h">{runDone ? 'Import finished' : 'Importing…'}</h3>
              {#if items.length || runDone}
                <p class="dim" aria-live="polite">{F.emotes(totals.imported)} imported{totals.skipped ? `, ${count(totals.skipped)} left out` : ''}{totals.failed ? `, ${count(totals.failed)} failed` : ''}.
                  {#if runDone}<a class="link" href="/me" onclick={close}>Open your uploads</a>{/if}
                </p>
              {/if}
              {#if narrow}<p class="fine">{runDone ? 'Imported emotes are normal emotes here: rename, tag or delete them as usual.' : 'You can close this. The import carries on, and you’ll get a notification when it’s done.'}</p>{/if}
            </div>
            {#if !importFlow.parts.length}
              <State kind="loading" title="Picking up your import…" bare />
            {/if}
            {#if problems.length}
              <section class="out" aria-labelledby="look-h">
                <h4 id="look-h" class="label">Needs a look</h4>
                <ul class="items">
                  {#each problems as it (it.provider + it.externalId)}
                    <li class={it.outcome.toLowerCase()}>
                      <span class="o">{F.OUTCOME_WORD[it.outcome]}</span>
                      <bdi class="nm">{clean(it.name)}</bdi>
                      <span class="dim">{it.from}</span>
                      {#if it.reason}<span class="why-l">{it.reason}</span>{/if}
                    </li>
                  {/each}
                </ul>
              </section>
            {/if}
            {#if imported.length}
              <section class="out" aria-labelledby="in-h">
                <h4 id="in-h" class="label">Imported</h4>
                <ul class="came">
                  {#each imported as it (it.provider + it.externalId)}
                    {@const pv = pictureOf(it.provider, it.externalId)}
                    <li>
                      {#if it.emoteId}
                        <a class="came-a" href="/emotes/{encodeURIComponent(it.emoteId)}" onclick={close}>
                          {#if pv}<ProviderPicture src={pv.previewUrl} name={it.name} animated={pv.animated} size={40} />{:else}<span class="letter" aria-hidden="true">{it.name.slice(0, 1)}</span>{/if}
                          <bdi>{clean(it.name)}</bdi>
                        </a>
                      {:else}
                        <span class="came-a"><span class="letter" aria-hidden="true">{it.name.slice(0, 1)}</span><bdi>{clean(it.name)}</bdi></span>
                      {/if}
                    </li>
                  {/each}
                </ul>
              </section>
            {/if}
            {#if waiting.length}
              <section class="out" aria-labelledby="wait-h">
                <h4 id="wait-h" class="label">Still to come ({count(waiting.length)})</h4>
                <ul class="came waiting">
                  {#each waiting as w (w.provider + w.id)}
                    {@const pv = pictureOf(w.provider, w.id)}
                    <li>
                      <span class="came-a">
                        {#if pv}<ProviderPicture src={pv.previewUrl} name={pv.name} animated={pv.animated} size={40} />{:else}<span class="letter" aria-hidden="true">?</span>{/if}
                        <bdi>{clean(pv?.name ?? w.id)}</bdi>
                      </span>
                    </li>
                  {/each}
                </ul>
              </section>
            {/if}
          </div>
        </div>
      </div>
    {/if}

    <footer>
      {#if phase === 'pick' && offered.length}
        <p class="status" aria-live="polite">{#if capNote}<span class="warn">{capNote}</span>{:else}<b>{pickLine}</b>{/if}</p>
        <button class="ui-btn ghost" type="button" onclick={close}>Cancel</button>
        <button class="ui-btn primary" type="button" disabled={!grand || busy} onclick={start}>{grand ? `Import ${F.emotes(grand)}` : 'Import'}</button>
      {:else if phase === 'run'}
        <span class="status"></span>
        {#if runDone}<button class="ui-btn secondary" type="button" onclick={again}>Import more</button>{/if}
        <button class="ui-btn {runDone ? 'primary' : 'secondary'}" type="button" onclick={close}>{runDone ? 'Done' : 'Close'}</button>
      {:else}
        <span class="status"></span>
        <button class="ui-btn secondary" type="button" onclick={close}>Close</button>
      {/if}
    </footer>
  </div>
</dialog>

<style>
  /* Grows with the window, up to 1440 wide, 24px clear of every edge; as tall as what it shows
     needs, up to 1000. Within one screen it never shrinks (dialogs.ts keeps the size, so filtering
     doesn't jump); a new screen starts from its own height (fitScreen). */
  .import-dialog { --cap-h: min(1000px, calc(100dvh - 48px)); width: min(1440px, calc(100vw - 48px)); max-width: calc(100vw - 48px);
    min-height: min(320px, var(--cap-h)); max-height: var(--cap-h); overflow: clip; padding: 0; transition-property: opacity, scale, overlay, display; }
  .import-dialog[open] { display: grid; grid-template-columns: minmax(0, 1fr); }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .import-dialog { transition-property: opacity, overlay, display; } }
  .panel { display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr) auto; min-height: 0; max-height: var(--cap-h); }

  .top { display: flex; align-items: center; gap: 12px; padding: 10px 8px 10px 16px; border-bottom: 1px solid var(--border); }
  .text { flex: 1; min-width: 0; display: flex; align-items: baseline; gap: 4px 12px; flex-wrap: wrap; }
  h2 { margin: 0; font-size: 17px; font-weight: 600; letter-spacing: -.01em; line-height: 24px; outline: none; }
  .top p { margin: 0; font-size: var(--t-small); line-height: 20px; color: var(--muted); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .close { flex: none; }

  .whole { display: grid; place-items: center; min-height: 0; padding: 24px 16px; overflow: auto; overscroll-behavior: contain; }

  /* Two columns: the side column (platforms, filters, the pick's summary) and the grid. */
  .layout { display: grid; grid-template-columns: 248px minmax(0, 1fr); min-height: 0; }
  .side { min-height: 0; overflow: auto; overscroll-behavior: contain; border-right: 1px solid var(--border); background: var(--surface); padding: 12px 8px 16px; display: grid; align-content: start; gap: 16px; }
  /* While running and when done the side column ends where its progress ends. */
  .run-side { align-self: start; max-height: 100%; border-bottom: 1px solid var(--border); }
  .side-sec { display: grid; gap: 4px; min-width: 0; }
  .label { margin: 0 8px 2px; font-size: var(--text-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .rows { list-style: none; margin: 0; padding: 0; display: grid; gap: 1px; }
  .row { display: flex; align-items: center; gap: 2px; border-radius: var(--radius); min-width: 0; }
  .row.on { background: var(--accent-dim); }
  .row-btn { flex: 1; min-width: 0; display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 0 8px; border: 0; border-radius: var(--radius); background: none;
    color: var(--muted); font: inherit; font-size: var(--t-small); text-align: left; cursor: pointer; transition: background-color var(--fast), color var(--fast); }
  .row.on .row-btn { color: var(--accent-text); font-weight: 600; }
  .row-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .row-btn .mono { color: inherit; opacity: .85; }
  @media (hover: hover) { .row:not(.on) .row-btn:hover { background: var(--surface-hover); color: var(--text); } }
  .row-btn:focus-visible, .box:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .plats .row { padding-left: 8px; }
  .box-gap { width: 16px; flex: none; }
  .box { display: inline-grid; place-items: center; width: 16px; height: 16px; flex: none; padding: 0; border: 1px solid var(--border-strong); border-radius: var(--radius-sm);
    background: var(--bg); color: var(--primary-ink); cursor: pointer; position: relative; }
  .box::after { content: ''; position: absolute; inset: -8px; }
  .box[aria-checked='true'], .box[aria-checked='mixed'] { background: var(--primary); border-color: var(--primary); }
  .box:disabled { opacity: .5; cursor: default; }
  .lines { list-style: none; margin: 0 8px; padding: 0; display: grid; gap: 4px; font-size: var(--t-small); color: var(--muted); }
  .why { color: var(--dim); font-size: var(--text-hint); }
  .why b { color: var(--muted); font-weight: 600; }
  .why.center { margin: 12px auto 0; max-width: 56ch; text-align: left; }
  .fine { margin: 8px 8px 0; color: var(--dim); font-size: var(--text-hint); }

  .main { display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); min-height: 0; min-width: 0; }
  .toolbar { display: flex; align-items: center; gap: 8px 12px; padding: 8px 16px; border-bottom: 1px solid var(--border); }
  .search { flex: 1; min-width: 0; max-width: 420px; display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; border: 1px solid var(--field-border, var(--border-strong));
    border-radius: var(--radius); background: var(--bg); color: var(--dim); }
  .search:focus-within { border-color: var(--accent-border); }
  .search-in { flex: 1; min-width: 0; height: 100%; border: 0; background: none; color: var(--text); font: inherit; font-size: var(--t-small); outline: none; }
  .search-in::placeholder { color: var(--dim); }
  .search:has(.search-in:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .shown-n { margin-left: auto; font-size: var(--t-small); font-variant-numeric: tabular-nums; white-space: nowrap; }

  .scroll { min-height: 0; overflow: auto; overscroll-behavior: contain; scrollbar-gutter: stable; padding: 0 16px 16px; }
  .src + .src { margin-top: 8px; }
  /* Each platform's head stays at the top while its emotes scroll under it. */
  .src-head { position: sticky; top: 0; z-index: 3; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; min-height: 44px; margin: 0 -16px 8px; padding: 6px 16px;
    background: var(--elevated); border-bottom: 1px solid var(--border); }
  .src-head h3 { margin: 0; font-size: var(--t-ui); font-weight: 600; }
  .src-n { color: var(--dim); font-size: var(--t-small); font-variant-numeric: tabular-nums; }
  .grow { flex: 1; }
  .src-note { margin: 0 0 8px; color: var(--dim); font-size: var(--text-hint); max-width: 90ch; }
  .src-state { padding: 4px 0 12px; }
  .src-state :global(.state) { min-height: 0; padding-block: 12px; }
  .callout { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; margin: 12px 0 4px; padding: 10px 12px; border: 1px solid var(--border-strong);
    border-radius: var(--radius); background: var(--surface); font-size: var(--t-small); }
  .callout p { margin: 0; flex: 1 1 320px; color: var(--muted); }
  .hint { margin: 16px 0 0; }
  .narrow-extra { display: grid; gap: 16px; margin-top: 20px; padding-top: 12px; border-top: 1px solid var(--border); }
  .narrow-extra .label, .narrow-extra .lines, .narrow-extra .fine { margin-left: 0; margin-right: 0; }

  .dim { color: var(--dim); }
  .small { font-size: var(--t-small); margin: 4px 0 0; }
  .mono { font-family: var(--font-mono); font-variant-numeric: tabular-nums; font-size: var(--t-small); }
  .err, .err-s { color: var(--red); font-size: var(--t-small); }
  .err { margin: 6px 0 0; }
  .warn { color: var(--text); }
  .link { color: var(--accent-text); }

  /* Run: progress at the side; what needs a look first, then what came in. */
  .runs { list-style: none; margin: 0; padding: 0 8px; display: grid; gap: 12px; }
  .run-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .progress { display: block; height: 3px; margin-top: 6px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .progress i { display: block; height: 100%; background: var(--primary); transition: width var(--base) var(--ease); }
  .progress.bad i { background: var(--red); }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .progress i { transition: none; } }
  :global(html[data-motion='reduce']) .progress i { transition: none; }
  @media (forced-colors: active) { .progress i { background: Highlight; } }
  .run-top { padding: 14px 0 4px; display: grid; gap: 4px; }
  .run-top h3 { margin: 0; font-size: var(--t-ui); font-weight: 600; }
  .run-top p { margin: 0; font-size: var(--t-small); }
  .run-top .fine { margin: 0; }
  .out { margin-top: 16px; }
  .out .label { margin: 0 0 6px; }
  .items { list-style: none; margin: 0; padding: 0; border-top: 1px solid var(--border); font-size: var(--t-small); }
  .items li { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 10px; padding: 6px 0; border-bottom: 1px solid var(--border); }
  .items .o { min-width: 8ch; color: var(--dim); font-size: var(--text-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; }
  .items .failed .o { color: var(--red); }
  .items .nm { font-weight: 600; }
  .items .why-l { flex-basis: 100%; padding-left: calc(8ch + 10px); color: var(--muted); }
  .came { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(112px, 1fr)); gap: 8px; }
  .came-a { display: grid; justify-items: center; gap: 6px; padding: 12px 8px 10px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface);
    color: var(--text); font-size: var(--t-small); font-weight: 500; text-decoration: none; min-width: 0; }
  .came-a bdi { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  a.came-a:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (hover: hover) { a.came-a:hover { background: var(--surface-hover); } }
  .letter { display: grid; place-items: center; width: 40px; height: 40px; border: 1px solid var(--border); border-radius: var(--radius); color: var(--dim); font-weight: 600; text-transform: uppercase; }
  /* Not read back yet: the same tile, quieter. */
  .waiting .came-a { background: none; border-style: dashed; color: var(--dim); }

  footer { display: flex; align-items: center; gap: 8px; padding: 10px 16px; border-top: 1px solid var(--border); background: var(--elevated); }
  .status { flex: 1; min-width: 0; margin: 0; font-size: var(--t-small); color: var(--muted); font-variant-numeric: tabular-nums; }
  .status b { color: var(--text); font-weight: 600; }

  /* Narrow windows: no side column; the platforms and filters become chip rows over the grid. */
  .layout.narrow { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
  .narrow .side { display: flex; flex-direction: column; gap: 6px; padding: 8px 16px; border-right: 0; border-bottom: 1px solid var(--border); overflow: visible; background: none; }
  .narrow .side .label { display: none; }
  .narrow .rows { display: flex; gap: 6px; overflow-x: auto; scrollbar-width: none; margin: 0 -16px; padding: 0 16px; }
  .narrow .row { flex: none; border: 1px solid var(--border); padding: 0; }
  .narrow .row.on { border-color: var(--accent-border); }
  .narrow .plats .row { padding-left: 8px; }
  .narrow .plats .row:first-child:has(.box-gap) { padding-left: 0; }
  .narrow .box-gap { display: none; }
  .narrow .row-btn { min-height: 30px; white-space: nowrap; }
  .narrow .runs { padding: 0; }
  .narrow .run-top { padding-top: 10px; }

  @media (max-width: 719.98px) { .top p { display: none; } }
  /* Phones: a full-height sheet; the title, filters and buttons stay put while the grid scrolls. */
  @media (max-width: 639.98px) {
    .import-dialog { --cap-h: 100dvh; width: 100vw; max-width: 100vw; height: 100dvh; min-height: 100dvh; max-height: 100dvh; margin: 0; border: 0; border-radius: 0;
      transition-property: opacity, overlay, display; scale: 1; }
    .top { padding-top: calc(8px + env(safe-area-inset-top, 0px)); }
    h2 { font-size: 16px; }
    .toolbar { padding: 8px 16px; }
    .shown-n { display: none; }
    .src-head { flex-wrap: nowrap; gap: 4px 8px; }
    .src-n { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .src-head :global(.ui-btn) { flex: none; padding: 0 8px; }
    .search { max-width: none; }
    footer { flex-wrap: wrap; padding-bottom: calc(10px + env(safe-area-inset-bottom, 0px)); }
    footer .status { flex-basis: 100%; }
    footer :global(.ui-btn) { flex: 1 1 auto; }
    footer :global(.ui-btn.primary) { flex: 2 1 auto; }
    .hint { display: none; }
  }
</style>
