<script lang="ts">
  // The emote import (ADR 0043), one large dialog for the whole site (import.svelte.ts opens it;
  // phones: a full-height sheet, like the upload dialog). Its steps:
  //   Choose     which platforms to import from: only those with emotes of yours to bring in, with
  //              their counts and notes (BTTV's); the others in a quiet line saying why not.
  //   Platforms  one step per chosen platform, in order, with tabs to jump between them freely and
  //              Skip this platform / Skip all at any point. Each: Import all (everything not
  //              imported before, private ones too, which come in private) or Customize, a grid or
  //              list of the emotes picked the browse grid's way (ImportGrid).
  //   Summary    per platform how many and with which statuses; skipped ones can come back.
  //   Progress   the platforms start one after another (one import runs at a time), each read
  //              until done: imported, left out with the reason, failed; links to what came in.
  //              It can be closed: the run carries on, and a toast and the notification say when.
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
  import { closeImport, finished, importFlow, resetRun, resumeRun, startRun } from './import.svelte';

  useToolButtons();
  let dialog: HTMLDialogElement;
  let opener: Element | null = null;

  type Phase = 'loading' | 'failed' | 'choose' | 'steps' | 'run';
  let phase = $state<Phase>('loading');
  let sources = $state<F.Source[]>([]);
  let loadProblem = $state<F.Problem | null>(null);
  let chosen = $state<F.Provider[]>([]);
  let plan = $state<F.Plan>(F.startPlan([]));

  type Part = {
    preview: F.Preview | null;
    loading: boolean;
    problem: F.Problem | null;
    mode: 'all' | 'custom';
    sel: S.Selection;
    view: 'grid' | 'list';
    note: string;
  };
  let parts = $state<Partial<Record<F.Provider, Part>>>({});

  const offered = $derived(F.offered(sources));
  const others = $derived(sources.filter((s) => !offered.includes(s)));
  const nameOf = (p: F.Provider) => sources.find((s) => s.provider === p)?.name ?? p;
  const MAX = 1000;

  async function load() {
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
    chosen = F.offered(sources).map((s) => s.provider);
    phase = 'choose';
  }

  $effect(() => {
    if (importFlow.open && !dialog.open) {
      opener = document.activeElement;
      dialog.showModal();
      if (importFlow.parts.length && !finished()) phase = 'run';
      else if (phase === 'run' || phase === 'loading' || phase === 'failed') {
        resetRun();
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
  function backdrop(e: MouseEvent) {
    if (e.target === dialog) close();
  }

  // ---- Choose.
  function toggleChosen(p: F.Provider, on: boolean) {
    chosen = on ? offered.map((s) => s.provider).filter((x) => x === p || chosen.includes(x)) : chosen.filter((x) => x !== p);
  }
  async function begin() {
    plan = F.startPlan(chosen);
    phase = 'steps';
    for (const p of plan.order) void preview(p);
    await tick();
    focusTop();
  }

  async function preview(p: F.Provider) {
    const was = parts[p];
    parts[p] = { preview: null, mode: 'all', sel: S.EMPTY, view: 'grid', note: '', ...was, loading: true, problem: null };
    try {
      const got = (await gql(IMPORT_PREVIEW, { provider: p })).importPreview;
      parts[p] = { ...parts[p]!, preview: got, loading: false, sel: was?.preview ? parts[p]!.sel : { ids: F.defaults(got.emotes), anchor: null } };
    } catch (e) {
      parts[p] = { ...parts[p]!, loading: false, problem: F.problem(e) };
    }
  }

  // ---- Steps.
  const at = $derived(plan.at);
  const part = $derived(at === 'summary' ? undefined : parts[at]);
  const max = (p?: Part) => p?.preview?.maxPerImport ?? MAX;

  async function moveTo(next: F.Plan) {
    plan = next;
    await tick();
    dialog?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus();
  }
  function tabKey(e: KeyboardEvent) {
    const tabs = [...plan.order, 'summary' as const];
    const i = tabs.indexOf(at);
    const to = e.key === 'ArrowRight' ? Math.min(tabs.length - 1, i + 1) : e.key === 'ArrowLeft' ? Math.max(0, i - 1) : e.key === 'Home' ? 0 : e.key === 'End' ? tabs.length - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    void moveTo(F.jump(plan, tabs[to]));
  }

  function step(p: F.Provider, s: S.Step) {
    const cur = parts[p];
    if (!cur) return;
    parts[p] = { ...cur, sel: s.sel, note: s.refused ? `One import takes up to ${count(max(cur))} emotes.` : '' };
  }
  function selectAll(p: F.Provider) {
    const cur = parts[p];
    if (cur?.preview) step(p, S.all(cur.sel, F.selectable(cur.preview.emotes), max(cur)));
  }
  function selectNone(p: F.Provider) {
    const cur = parts[p];
    if (cur) parts[p] = { ...cur, sel: S.EMPTY, note: '' };
  }

  /** What each platform sends now. */
  const plannedIds = (p: F.Provider) => {
    const cur = parts[p];
    if (!cur?.preview) return [];
    return F.sending(cur.preview.emotes, { mode: cur.mode, ids: cur.sel.ids }, max(cur));
  };
  const plannedCount = $derived(Object.fromEntries(plan.order.map((p) => [p, plannedIds(p).length])) as Record<F.Provider, number>);
  const keptList = $derived(F.kept(plan).filter((p) => plannedCount[p] > 0));
  const grand = $derived(keptList.reduce((n, p) => n + plannedCount[p], 0));
  const nextLabel = $derived.by(() => {
    if (at === 'summary') return '';
    const after = F.next(plan).at;
    return after === 'summary' ? 'Review' : `Next: ${nameOf(after)}`;
  });

  // ---- Run.
  async function start() {
    const list = keptList.map((p) => ({ provider: p, name: nameOf(p), ids: plannedIds(p) }));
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

  const outcomeWord = { IMPORTED: 'Imported', SKIPPED: 'Left out', FAILED: 'Failed' } as const;
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog class="ui-dialog import-dialog" bind:this={dialog} aria-labelledby="import-title" aria-describedby="import-line" oncancel={cancel} onclose={closed} onclick={backdrop}>
  <div class="panel">
    <header class="top">
      <div class="text">
        <h2 id="import-title" tabindex="-1" data-focus>Import your emotes</h2>
        <p id="import-line">Bring the emotes you uploaded on 7TV, BTTV and FFZ to cyex.tv.</p>
      </div>
      <button class="ui-icon close" type="button" aria-label="Close" onclick={close}><Icon name="x" size={18} /></button>
    </header>

    {#if phase === 'steps'}
      <div class="tabs" role="tablist" aria-label="Platforms">
        {#each plan.order as p (p)}
          {@const st = plan.status[p]}
          <button type="button" role="tab" id="itab-{p}" aria-selected={at === p} aria-controls="ipanel" tabindex={at === p ? 0 : -1} class="tab" class:skipped={st === 'skipped'}
            onclick={() => moveTo(F.jump(plan, p))} onkeydown={tabKey}>
            {#if st === 'done'}<Icon name="check" size={14} />{/if}<span class="tab-name">{nameOf(p)}</span>
            {#if st === 'skipped'}<span class="n off">skipped</span>{:else if parts[p]?.preview}<span class="n">{count(plannedCount[p])}</span>{/if}
          </button>
        {/each}
        <button type="button" role="tab" id="itab-summary" aria-selected={at === 'summary'} aria-controls="ipanel" tabindex={at === 'summary' ? 0 : -1} class="tab sum"
          onclick={() => moveTo(F.jump(plan, 'summary'))} onkeydown={tabKey}><span class="tab-name">Summary</span>{#if grand}<span class="n">{count(grand)}</span>{/if}</button>
      </div>
    {/if}

    <div class="scroll" data-scroll>
      {#if phase === 'loading'}
        <State kind="loading" title="Looking for your emotes…" bare />
      {:else if phase === 'failed' && loadProblem}
        <State kind="error" title={loadProblem.title} bare>
          {loadProblem.text}
          {#snippet actions()}<button class="ui-btn secondary" type="button" onclick={load}>Try again</button>{/snippet}
        </State>
      {:else if phase === 'choose'}
        <section class="pad" aria-labelledby="choose-h">
          <h3 id="choose-h">Where from?</h3>
          {#if offered.length}
            <p class="lead">Only emotes you uploaded yourself can come over. Pick the platforms to import from.</p>
            <ul class="sources">
              {#each offered as s (s.provider)}
                <li>
                  <label class="source">
                    <input type="checkbox" checked={chosen.includes(s.provider)} onchange={(e) => toggleChosen(s.provider, e.currentTarget.checked)} />
                    <span class="src-text">
                      <span class="src-name">{s.name}</span>
                      <span class="src-n">{F.emotes(s.importable)} to bring in{s.alreadyImported ? `, ${count(s.alreadyImported)} already here` : ''}</span>
                      {#if s.note}<span class="src-note">{s.note}</span>{/if}
                    </span>
                  </label>
                </li>
              {/each}
            </ul>
          {:else}
            <State title="Nothing to import" bare>We didn’t find any emotes of yours to bring over.</State>
          {/if}
          {#if others.length}
            <ul class="why" aria-label="Not available">
              {#each others as s (s.provider)}<li><b>{s.name}</b>: {F.whyNot(s)}</li>{/each}
            </ul>
          {/if}
        </section>
      {:else if phase === 'steps'}
        <div id="ipanel" role="tabpanel" aria-labelledby="itab-{at}" class="pad">
          {#if at === 'summary'}
            <h3>Before you start</h3>
            <ul class="summary">
              {#each plan.order as p (p)}
                {@const skipped = plan.status[p] === 'skipped'}
                {@const pv = parts[p]?.preview}
                <li>
                  <div class="sum-head">
                    <b>{nameOf(p)}</b>
                    {#if skipped}
                      <span class="muted">Skipped</span>
                      <button class="ui-btn ghost small" type="button" onclick={() => moveTo(F.include(plan, p))}>Include again</button>
                    {:else if pv}
                      <span class="mono">{F.emotes(plannedCount[p])}</span>
                      <button class="ui-btn ghost small" type="button" onclick={() => moveTo(F.jump(plan, p))}>Change</button>
                    {:else if parts[p]?.problem}
                      <span class="err">{parts[p]?.problem?.title}</span>
                    {:else}
                      <span class="muted">Loading…</span>
                    {/if}
                  </div>
                  {#if !skipped && pv}
                    {#each F.tallyLines(F.tally(pv.emotes, plannedIds(p))) as line (line)}<p class="sum-line">{line}</p>{/each}
                  {/if}
                </li>
              {/each}
            </ul>
            {#if !grand}<p class="lead">Nothing is picked to import.</p>{/if}
            <p class="fine">Imported emotes are normal emotes here: rename, tag or delete them as usual.</p>
          {:else if part?.loading && !part.preview}
            <State kind="loading" title="Loading your emotes on {nameOf(at)}…" bare />
          {:else if part?.problem}
            <State kind="error" title={part.problem.title} bare>
              {part.problem.text}
              {#snippet actions()}
                {#if part.problem?.retry}<button class="ui-btn secondary" type="button" onclick={() => preview(at)}>Try again</button>{/if}
                <button class="ui-btn ghost" type="button" onclick={() => moveTo(F.skip(plan))}>Skip {nameOf(at)}</button>
              {/snippet}
            </State>
          {:else if part?.preview}
            {@const pv = part.preview}
            {@const all = F.defaults(pv.emotes).length}
            {@const here = pv.emotes.filter((e) => e.alreadyImported).length}
            {@const pickable = F.selectable(pv.emotes).length}
            {#if plan.status[at] === 'skipped'}
              <p class="skipnote" role="status">
                {nameOf(at)} is skipped: nothing comes from it.
                <button class="ui-btn secondary small" type="button" onclick={() => moveTo(F.include(plan, at))}>Include it again</button>
              </p>
            {/if}
            <div class="mode">
              <Segmented label="What to import from {nameOf(at)}" size="s" options={[{ value: 'all', label: `Import all (${count(Math.min(all, max(part)))})` }, { value: 'custom', label: 'Customize' }]}
                value={part.mode} onchange={(m) => (parts[at] = { ...part, mode: m })} />
            </div>
            {#if pv.note}<p class="note">{pv.note}</p>{/if}
            {#if part.mode === 'all'}
              <div class="all">
                <p><b>{F.emotes(Math.min(all, max(part)))}</b> come in from {nameOf(at)}.</p>
                {#if all > max(part)}<p class="muted">One import takes up to {count(max(part))}. Import the rest after it.</p>{/if}
                {#if here}<p class="muted">{here === 1 ? '1 is' : `${count(here)} are`} here already and won’t come again.</p>{/if}
                {#each F.tallyLines(F.tally(pv.emotes, plannedIds(at))) as line (line)}<p class="muted">{line}</p>{/each}
              </div>
            {:else}
              <div class="tools">
                <p class="count" aria-live="polite">
                  {#if part.note}<span class="warn">{part.note}</span>{:else}<b>{count(part.sel.ids.length)}</b> of {count(pickable)} selected{/if}
                </p>
                <div class="tool-acts">
                  <button class="ui-btn ghost small" type="button" disabled={part.sel.ids.length >= Math.min(pickable, max(part))} onclick={() => selectAll(at)}>Select all</button>
                  <button class="ui-btn ghost small" type="button" disabled={!part.sel.ids.length} onclick={() => selectNone(at)}>Select none</button>
                  <Segmented label="View" size="s" height={32} compact options={[{ value: 'grid', label: 'Grid', icon: 'grid' }, { value: 'list', label: 'List', icon: 'list' }]}
                    value={part.view} onchange={(v) => (parts[at] = { ...part, view: v })} />
                </div>
              </div>
              <ImportGrid emotes={pv.emotes} sel={part.sel} view={part.view} max={max(part)} from={nameOf(at)} onstep={(s) => step(at, s)} />
              <p class="fine hint">Click to pick, Shift+click for a range, or drag over several. Space and Shift+Space work too; Ctrl+A picks all.</p>
            {/if}
          {/if}
        </div>
      {:else if phase === 'run'}
        <section class="pad" aria-labelledby="run-h">
          <h3 id="run-h">{runDone ? 'Import finished' : 'Importing…'}</h3>
          {#if !importFlow.parts.length}
            <State kind="loading" title="Picking up your import…" bare />
          {/if}
          <ul class="runs">
            {#each importFlow.parts as r (r.provider + (r.job?.id ?? ''))}
              {@const j = r.job}
              {@const pct = j && j.total ? Math.round((j.done / j.total) * 100) : r.state === 'done' ? 100 : 0}
              <li>
                <div class="run-head">
                  <b>{r.name}</b>
                  <span class="mono" aria-live="polite">
                    {#if r.state === 'queued'}Waiting for the one before
                    {:else if j}{count(j.done)} / {count(j.total)}{r.state === 'done' ? ' · done' : r.state === 'failed' ? ' · stopped' : ''}
                    {:else if r.state === 'failed'}Didn’t start
                    {:else}Starting…{/if}
                  </span>
                </div>
                <span class="progress" class:bad={r.state === 'failed'} role="progressbar" aria-label="{r.name} import" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}><i style:width="{pct}%"></i></span>
                {#if j}
                  <p class="sum-line">{count(j.imported)} imported · {count(j.skipped)} left out · {count(j.failed)} failed</p>
                {/if}
                {#if r.error}<p class="err" role="alert">{r.error}</p>{/if}
                {#if j?.items.length && r.state !== 'running'}
                  <details open={j.items.some((i) => i.outcome !== 'IMPORTED')}>
                    <summary>Each emote</summary>
                    <ul class="items">
                      {#each j.items as it (it.externalId)}
                        <li class={it.outcome.toLowerCase()}>
                          <span class="o">{outcomeWord[it.outcome]}</span>
                          {#if it.emoteId}<a class="link" href="/emotes/{encodeURIComponent(it.emoteId)}" onclick={close}><bdi>{clean(it.name)}</bdi></a>{:else}<bdi>{clean(it.name)}</bdi>{/if}
                          {#if it.reason}<span class="muted">{it.reason}</span>{/if}
                        </li>
                      {/each}
                    </ul>
                  </details>
                {/if}
              </li>
            {/each}
          </ul>
          {#if runDone}
            <p class="fine">Imported emotes are normal emotes here: rename, tag or delete them as usual.</p>
          {:else if importFlow.parts.length}
            <p class="fine">You can close this. The import carries on, and you’ll get a notification when it’s done. Keep this tab open until every platform has started.</p>
          {/if}
        </section>
      {/if}
    </div>

    <footer>
      {#if phase === 'choose'}
        <button class="ui-btn ghost" type="button" onclick={close}>Cancel</button>
        {#if offered.length}<button class="ui-btn primary" type="button" disabled={!chosen.length} onclick={begin}>Continue</button>{/if}
      {:else if phase === 'steps' && at !== 'summary'}
        <button class="ui-btn ghost" type="button" onclick={() => moveTo(F.skipAll(plan))}>Skip all</button>
        <span class="grow"></span>
        {#if plan.status[at] !== 'skipped'}<button class="ui-btn secondary" type="button" onclick={() => moveTo(F.skip(plan))}>Skip this platform</button>{/if}
        <button class="ui-btn primary" type="button" disabled={!!part?.loading && !part.preview} onclick={() => moveTo(plan.status[at] === 'skipped' ? F.jump(plan, F.skip(plan).at) : F.next(plan))}>{nextLabel}</button>
      {:else if phase === 'steps'}
        <button class="ui-btn ghost" type="button" onclick={() => moveTo(F.jump(plan, plan.order[plan.order.length - 1]))}>Back</button>
        <span class="grow"></span>
        <button class="ui-btn primary" type="button" disabled={!grand} onclick={start}>Start import{grand ? ` (${count(grand)})` : ''}</button>
      {:else if phase === 'run'}
        {#if runDone}<button class="ui-btn secondary" type="button" onclick={again}>Import more</button>{/if}
        <span class="grow"></span>
        <button class="ui-btn {runDone ? 'primary' : 'secondary'}" type="button" onclick={close}>{runDone ? 'Done' : 'Close'}</button>
      {:else}
        <button class="ui-btn secondary" type="button" onclick={close}>Close</button>
      {/if}
    </footer>
  </div>
</dialog>

<style>
  /* As large as the window allows, up to 1100 × 820; the same size on every step, so nothing jumps. */
  .import-dialog { width: min(1100px, calc(100vw - 32px)); max-width: calc(100vw - 32px); height: min(820px, calc(100dvh - 32px)); max-height: calc(100dvh - 32px);
    overflow: clip; padding: 0; transition-property: opacity, scale, overlay, display; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .import-dialog { transition-property: opacity, overlay, display; } }
  .panel { display: grid; grid-template-rows: auto auto minmax(0, 1fr) auto; height: 100%; }
  .top { grid-row: 1; }
  .tabs { grid-row: 2; }
  .scroll { grid-row: 3; }
  footer { grid-row: 4; }
  /* The head: the title and its one line on the left, × on the right, the same 16px sides as the
     body; under it the platform tabs, on the same left edge, Summary at the far end. */
  .top { display: flex; align-items: flex-start; gap: 12px; padding: 14px 10px 12px 16px; border-bottom: 1px solid var(--border); }
  .text { flex: 1; min-width: 0; display: grid; gap: 2px; padding-top: 2px; }
  h2 { margin: 0; font-size: 17px; font-weight: 600; letter-spacing: -.01em; line-height: 24px; outline: none; }
  .top p { margin: 0; font-size: var(--t-small); line-height: 20px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .close { flex: none; }
  .top:has(+ .tabs) { border-bottom: 0; padding-bottom: 4px; }

  .tabs { display: flex; align-items: stretch; gap: 20px; padding: 0 16px; border-bottom: 1px solid var(--border); overflow-x: auto; scrollbar-width: none; }
  .tab { position: relative; display: inline-flex; align-items: center; gap: 6px; height: 40px; padding: 0; border: 0; background: none;
    color: var(--muted); font: inherit; font-size: var(--t-ui); font-weight: 500; line-height: 1; white-space: nowrap; cursor: pointer; touch-action: manipulation; }
  .tab.sum { margin-left: auto; }
  .tab[aria-selected='true'] { color: var(--text); }
  /* The chosen tab: an accent bar on the row's hairline (the name keeps its weight, so nothing shifts). */
  .tab[aria-selected='true']::after { content: ''; position: absolute; left: 0; right: 0; bottom: -1px; height: 2px; border-radius: 1px; background: var(--primary); }
  .tab :global(svg) { flex: none; color: var(--accent-text); }
  /* The count: a small neutral badge on the name's middle line. */
  .tab .n { display: inline-grid; place-items: center; min-width: 20px; height: 18px; padding: 0 6px; border-radius: 999px; background: var(--surface);
    border: 1px solid var(--border); color: var(--muted); font-size: 11px; font-weight: 600; font-variant-numeric: tabular-nums; line-height: 1; }
  .tab[aria-selected='true'] .n { color: var(--text); border-color: var(--border-strong); }
  .tab .n.off { font-weight: 500; color: var(--dim); }
  .tab.skipped .tab-name { color: var(--dim); text-decoration: line-through; text-decoration-color: var(--border-strong); }
  .tab:focus-visible { outline-offset: 2px; border-radius: var(--radius); }
  @media (hover: hover) and (pointer: fine) { .tab:hover:not([aria-selected='true']) { color: var(--text); } }
  @media (forced-colors: active) { .tab[aria-selected='true']::after { background: Highlight; } }

  .scroll { min-height: 0; overflow: auto; overscroll-behavior: contain; scrollbar-gutter: stable; }
  .pad { padding: 16px; }
  h3 { margin: 0 0 8px; font-size: var(--t-ui); font-weight: 600; }
  .lead { margin: 0 0 12px; color: var(--muted); font-size: var(--t-small); }
  .fine { margin: 16px 0 0; color: var(--dim); font-size: var(--text-hint); }
  .hint { margin-top: 10px; }
  .muted { color: var(--muted); }
  .mono { font-family: var(--font-mono); font-variant-numeric: tabular-nums; font-size: var(--t-small); color: var(--muted); }
  .err { margin: 6px 0 0; color: var(--red); font-size: var(--t-small); }
  .warn { color: var(--text); }

  .sources, .summary, .runs, .why, .items { list-style: none; margin: 0; padding: 0; }
  .sources { border-top: 1px solid var(--border); max-width: 640px; }
  .sources li { border-bottom: 1px solid var(--border); }
  .source { display: flex; align-items: flex-start; gap: 12px; padding: 12px 4px; cursor: pointer; }
  .source input { width: 16px; height: 16px; margin: 3px 0 0; accent-color: var(--primary); flex: none; }
  .src-text { display: grid; gap: 2px; min-width: 0; }
  .src-name { font-weight: 600; }
  .src-n { color: var(--muted); font-size: var(--t-small); font-variant-numeric: tabular-nums; }
  .src-note { color: var(--dim); font-size: var(--text-hint); max-width: 60ch; }
  .why { margin-top: 16px; display: grid; gap: 4px; color: var(--dim); font-size: var(--text-hint); max-width: 640px; }
  .why b { color: var(--muted); font-weight: 600; }

  .mode { margin-bottom: 12px; }
  .note { margin: 0 0 12px; color: var(--dim); font-size: var(--text-hint); max-width: 70ch; }
  .all p { margin: 0 0 6px; font-size: var(--t-small); }
  .all p:first-child { font-size: var(--t-ui); }
  .skipnote { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; margin: 0 0 12px; padding: 8px 12px; border: 1px solid var(--border-strong);
    border-radius: var(--radius); background: var(--surface); font-size: var(--t-small); }
  .tools { position: sticky; top: -16px; z-index: 3; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 12px;
    margin: -16px -16px 0; padding: 8px 16px; background: var(--elevated); border-bottom: 1px solid var(--border); }
  .count { margin: 0; font-size: var(--t-small); color: var(--muted); font-variant-numeric: tabular-nums; }
  .count b { color: var(--text); }
  .tool-acts { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; }
  .tools + :global(.area) { margin-top: 12px; }

  .summary { border-top: 1px solid var(--border); max-width: 720px; }
  .summary > li, .runs > li { padding: 12px 0; border-bottom: 1px solid var(--border); }
  .sum-head, .run-head { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; min-height: 32px; }
  .sum-head :global(.ui-btn), .run-head .mono { margin-left: auto; }
  .sum-line { margin: 4px 0 0; color: var(--muted); font-size: var(--t-small); }
  .runs { max-width: 720px; }
  .progress { display: block; height: 3px; margin-top: 8px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .progress i { display: block; height: 100%; background: var(--primary); transition: width var(--base) var(--ease); }
  .progress.bad i { background: var(--red); }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .progress i { transition: none; } }
  :global(html[data-motion='reduce']) .progress i { transition: none; }
  @media (forced-colors: active) { .progress i { background: Highlight; } }
  details { margin-top: 8px; }
  summary { cursor: pointer; min-height: 32px; display: flex; align-items: center; color: var(--accent-text); font-size: var(--t-small); width: fit-content; }
  .items { display: grid; gap: 2px; margin-top: 4px; font-size: var(--t-small); }
  .items li { display: flex; flex-wrap: wrap; gap: 2px 10px; padding: 4px 0; border-bottom: 1px solid var(--border); }
  .items .o { min-width: 8ch; color: var(--dim); font-size: var(--text-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; padding-top: 2px; }
  .items .failed .o { color: var(--red); }
  .link { color: var(--accent-text); }

  footer { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 12px 16px; border-top: 1px solid var(--border); background: var(--elevated); }
  .grow { flex: 1; }

  @media (max-width: 719.98px) { .top p { display: none; } .top { align-items: center; } .text { padding-top: 0; } }
  /* Phones: a full-height sheet; the title, tabs and buttons stay put while the step scrolls. */
  @media (max-width: 639.98px) {
    .import-dialog { width: 100vw; max-width: 100vw; height: 100dvh; max-height: 100dvh; margin: 0; border: 0; border-radius: 0;
      transition-property: opacity, overlay, display; scale: 1; }
    .top { padding-top: calc(10px + env(safe-area-inset-top, 0px)); }
    h2 { font-size: 16px; }
    .tabs { gap: 16px; }
    footer { padding-bottom: calc(12px + env(safe-area-inset-bottom, 0px)); }
    footer .grow { display: none; }
    footer :global(.ui-btn.primary) { flex: 1 1 100%; order: -1; }
    footer :global(.ui-btn) { flex: 1 1 auto; }
  }
</style>
