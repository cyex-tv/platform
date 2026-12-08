<script lang="ts">
  // Admin: the bug reports people sent (ADR 0062), newest first (bugs.view or bugs.manage). A status
  // tab (Open, In progress, Done, Closed, each with its count), a priority and an assignee filter, and
  // the picked report in the inspector: what was said, the page and the browser it came from, who sent
  // it. With bugs.manage the inspector also sets the status, the priority and the assignee. The tab, the
  // filters, the page and the picked report (?status= ?priority= ?assignee= ?page= ?bug=) live in the
  // address. A change is sent when it is made, the controls wait while it saves, and the report is
  // replaced by what the API answers (no guessing ahead); a failure is said in the inspector.
  import { goto } from '$app/navigation';
  import { page as route } from '$app/state';
  import { tick } from 'svelte';
  import { gql } from '$lib/api';
  import { adminCounts } from '$lib/admin/shell/counts';
  import { age } from '$lib/admin/reports';
  import { bugFilterInput, bugFilters, bugsHref, PRIORITIES, priorityLabel, STATUSES, statusLabel } from '$lib/admin/bugs';
  import { pageRange } from '$lib/admin/shop-orders';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Split from '$lib/admin/ui/Split.svelte';
  import { gridKeys } from '$lib/admin/ui/pick';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, dateTime } from '$lib/format';
  import type { BugReportQuery, BugReportsQuery, BugReportStatus, BugReportPriority } from '$lib/gql/graphql';
  import { BUG_ASSIGNEES, BUG_REPORT, BUG_REPORT_COUNTS, BUG_REPORTS, UPDATE_BUG_REPORT } from '$lib/queries';
  import Gate from '$lib/shop/Gate.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { can, session } from '$lib/tool/session.svelte';

  type Bug = BugReportsQuery['bugReports']['items'][number];
  const PER = 30;
  const manage = $derived(can('bugs.manage'));
  // The loaders below start with the page, before the gate decides: without a permission they ask for nothing.
  const view = $derived(can('bugs.view') || manage);
  const shared = adminCounts();

  const f = $derived(bugFilters(route.url.searchParams));
  const status = $derived(f.status);
  const priority = $derived(f.priority);
  const assignee = $derived(f.assignee);
  const pageNo = $derived(f.page);
  const pickedId = $derived(route.url.searchParams.get('bug'));
  function go(patch: Parameters<typeof bugsHref>[1]) {
    void goto(bugsHref(route.url, patch), { replaceState: true, keepFocus: true, noScroll: true });
  }

  const L = loader(async ({ fetch }) =>
    !view ? { items: [] as Bug[], total: 0, page: 1, perPage: PER } : (await gql(BUG_REPORTS, { page: pageNo, perPage: PER, filter: bugFilterInput({ status, priority, assignee, page: pageNo }) }, fetch)).bugReports,
  );
  const counts = loader(async ({ fetch }) => (view ? (await gql(BUG_REPORT_COUNTS, {}, fetch)).bugReportCounts : null));
  // Who a report can be assigned to (bugs.manage); the filter lists them too.
  const people = loader(async ({ fetch }) => (manage ? (await gql(BUG_ASSIGNEES, {}, fetch)).bugAssignees : []));
  // The picked report on its own: a link to one that is on another tab or page still opens it, and it stays after a change moves it out of the list.
  const direct = loader<BugReportQuery['bugReport']>(async ({ fetch }) => (pickedId && view ? (await gql(BUG_REPORT, { id: pickedId }, fetch)).bugReport : null));

  const picked = $derived<Bug | null>(L.data?.items.find((b) => b.id === pickedId) ?? (pickedId && direct.data?.id === pickedId ? (direct.data as Bug) : null));
  const filtered = $derived(!!priority || !!assignee);

  const tabs = $derived(
    STATUSES.map((s) => {
      const n = counts.data ? { OPEN: counts.data.open, IN_PROGRESS: counts.data.inProgress, DONE: counts.data.done, CLOSED: counts.data.closed }[s.value] : null;
      return { value: s.param, label: n === null ? s.label : `${s.label} ${count(n)}` };
    }),
  );
  const tab = $derived(STATUSES.find((s) => s.value === status)?.param ?? 'open');

  let body = $state<HTMLElement>();
  const pick = (id: string | null) => go({ bug: id });
  // Closing the inspector puts focus back on the report's row.
  function unpick() {
    const id = pickedId;
    pick(null);
    void tick().then(() => body?.querySelector<HTMLElement>(`[data-item="${CSS.escape(id ?? '')}"]`)?.focus());
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !pickedId || e.defaultPrevented || document.querySelector('dialog[open]')) return;
    if ((e.target as HTMLElement | null)?.closest('input, textarea, select')) return;
    e.preventDefault();
    unpick();
  }

  // Saving one change: the controls wait, the answer replaces the report, the counts follow.
  let saving = $state(false);
  let problem = $state('');
  $effect(() => {
    void pickedId;
    problem = '';
  });
  type Patch = { status?: BugReportStatus; priority?: BugReportPriority; clearPriority?: boolean; assigneeId?: string; unassign?: boolean };
  async function save(b: Bug, patch: Patch): Promise<boolean> {
    if (saving) return false;
    saving = true;
    problem = '';
    try {
      const r = (await gql(UPDATE_BUG_REPORT, { id: b.id, input: patch })).updateBugReport as Bug;
      if (L.data) L.set({ ...L.data, items: L.data.items.map((x) => (x.id === r.id ? r : x)) });
      direct.set(r);
      void counts.reload();
      shared?.reload();
      void L.reload();
      return true;
    } catch (e) {
      problem = e instanceof Error && e.message ? e.message : 'Couldn’t save that. Try again.';
      return false;
    } finally {
      saving = false;
    }
  }
  // A failed save puts the control back on the value the server kept.
  const setStatus = async (b: Bug, el: HTMLSelectElement) => {
    if (!(await save(b, { status: el.value as BugReportStatus }))) el.value = b.status;
  };
  const setPriority = async (b: Bug, el: HTMLSelectElement) => {
    if (!(await save(b, el.value ? { priority: el.value as BugReportPriority } : { clearPriority: true }))) el.value = b.priority ?? '';
  };
  const setAssignee = async (b: Bug, el: HTMLSelectElement) => {
    if (!(await save(b, el.value ? { assigneeId: el.value } : { unassign: true }))) el.value = b.assignee?.id ?? '';
  };

  // The assignee select lists everyone assignable, and the current assignee even if they no longer are.
  function assigneeOptions(b: Bug) {
    const list = people.data ?? [];
    return b.assignee && !list.some((p) => p.id === b.assignee!.id) ? [...list, b.assignee] : list;
  }
  const mine = $derived(session.me?.id ?? null);
  /** A report's page as a link, only when it stays on this site (a `//host` or a scheme isn't one). */
  const local = (p: string) => /^\/(?![/\\])/.test(p);
  const now = Date.now();
  const gone = 'Deleted account';
</script>

<svelte:head><title>{picked ? `${clean(picked.summary).slice(0, 60)} - Bug reports` : 'Bug reports'} - Admin - cyex.tv</title></svelte:head>

<svelte:window {onkeydown} />

<Gate permission="bugs.view" any={['bugs.manage']}>
  <Split label="Bug report" size="l" open={!!picked} onclose={() => pick(null)}>
    <Bar title="Bug reports" count={L.data ? `${count(L.data.total)} ${L.data.total === 1 ? 'report' : 'reports'}` : null}>
      {#snippet tools()}
        <Segmented label="Status" size="s" options={tabs} value={tab} onchange={(v) => go({ status: v })} />
        <label class="tb">
          <span class="sr-only">Priority</span>
          <select class="ui-input" value={priority} onchange={(e) => go({ priority: e.currentTarget.value })}>
            <option value="">Any priority</option>
            {#each PRIORITIES as p (p.value)}<option value={p.value}>{p.label}</option>{/each}
          </select>
        </label>
        <label class="tb">
          <span class="sr-only">Assignee</span>
          <select class="ui-input" value={assignee} onchange={(e) => go({ assignee: e.currentTarget.value })}>
            <option value="">Anyone</option>
            <option value="me">Assigned to me</option>
            <option value="none">Unassigned</option>
            {#each (people.data ?? []).filter((p) => p.id !== mine) as p (p.id)}<option value={p.id}>{clean(p.displayName)}</option>{/each}
            {#if assignee && assignee !== 'me' && assignee !== 'none' && !(people.data ?? []).some((p) => p.id === assignee)}<option value={assignee}>Another account</option>{/if}
          </select>
        </label>
      {/snippet}
    </Bar>

    <LoadGate source={L} label="Loading bug reports…">
      {#snippet children(r)}
        {#if !r.items.length}
          <State title={filtered ? 'No bug reports match.' : `No ${statusLabel(status).toLowerCase()} bug reports.`}>
            {filtered ? 'Try another priority or assignee.' : 'Bugs people report from the site’s header show up here.'}
            {#snippet actions()}{#if filtered}<button class="ui-btn secondary" type="button" onclick={() => go({ priority: '', assignee: '', page: 1 })}>Clear filters</button>{/if}{#if pageNo > 1}<button class="ui-btn secondary" type="button" onclick={() => go({ page: 1 })}>First page</button>{/if}{/snippet}
          </State>
        {:else}
          {@const rg = pageRange(pageNo, PER, r.total, r.items.length)}
          <ul class="adm-rows sheet" bind:this={body} use:gridKeys aria-label="{statusLabel(status)} bug reports">
            {#each r.items as b, n (b.id)}
              <li class="row">
                <button class="item" type="button" data-item={b.id} aria-current={b.id === pickedId ? 'true' : undefined} tabindex={(picked ? b.id === pickedId : n === 0) ? 0 : -1} onclick={() => pick(b.id)}>
                  <span class="sum"><bdi>{clean(b.summary)}</bdi></span>
                  <span class="by">
                    {#if b.reporter}<Avatar src={b.reporter.avatar} name={b.reporter.displayName} size={16} tone="tool" /><span class="nm"><bdi>{clean(b.reporter.displayName)}</bdi></span>{:else}<span class="nm dim">{gone}</span>{/if}
                  </span>
                  <span class="pr">{#if b.priority}<span class="ui-chip" class:crit={b.priority === 'CRITICAL'}>{priorityLabel(b.priority)}</span>{/if}</span>
                  <span class="as">
                    {#if b.assignee}<Avatar src={b.assignee.avatar} name={b.assignee.displayName} size={24} tone="tool" /><span class="sr-only">Assigned to {clean(b.assignee.displayName)}</span>{:else}<span class="sr-only">Unassigned</span>{/if}
                  </span>
                  <span class="ago adm-num" title={dateTime(b.createdAt)}>{age(b.createdAt, now)}</span>
                </button>
              </li>
            {/each}
          </ul>
          {#if rg.pages > 1}
            <nav class="adm-pager" aria-label="Pages">
              <button class="ui-btn secondary small" type="button" disabled={pageNo <= 1} onclick={() => go({ page: pageNo - 1 })}><Icon name="chevron-left" size={14} />Previous</button>
              <span>{count(rg.from)}-{count(rg.to)} of {count(r.total)}</span>
              <button class="ui-btn secondary small" type="button" disabled={pageNo >= rg.pages} onclick={() => go({ page: pageNo + 1 })}>Next<Icon name="chevron-right" size={14} /></button>
            </nav>
          {/if}
        {/if}
      {/snippet}
    </LoadGate>

    {#snippet empty()}
      <div class="adm-ip-head"><span class="adm-label">Bug report</span></div>
      <p class="none">Select a bug report to read it{manage ? ', assign it, set its priority and close it' : ''}.</p>
    {/snippet}

    {#snippet panel()}
      {#if picked}
        {@const b = picked}
        <div class="adm-ip-head">
          <span class="adm-label">Bug report</span>
          <IconButton label="Close" icon="x" size="s" tip="bottom-end" onclick={unpick} />
        </div>
        <div class="adm-ip-body">
          <section class="adm-sec">
            <h2 class="adm-name"><bdi>{clean(b.summary)}</bdi></h2>
            <p class="adm-flags">
              <span class:ok={b.status === 'DONE'}>{statusLabel(b.status)}</span>
              {#if b.priority}<span class="ui-chip" class:crit={b.priority === 'CRITICAL'}>{priorityLabel(b.priority)}</span>{/if}
            </p>
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">What happened</h3>
            {#if b.details}<p class="details"><bdi>{clean(b.details)}</bdi></p>{:else}<p class="details dim">Nothing more was said.</p>{/if}
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">Where</h3>
            <dl class="adm-kv">
              <dt>Page</dt>
              <dd class="mono">{#if local(b.page)}<a href={b.page} target="_blank" rel="noopener">{b.page}</a>{:else}{b.page}{/if}</dd>
              <dt>Browser</dt>
              <dd class="mono">{b.client}</dd>
            </dl>
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">People and dates</h3>
            <dl class="adm-kv">
              <dt>Reporter</dt>
              <dd class="txt">{#if b.reporter}<a href="/admin/users/{encodeURIComponent(b.reporter.id)}"><bdi>{clean(b.reporter.displayName)}</bdi></a>{:else}{gone}{/if}</dd>
              <dt>Assigned to</dt>
              <dd class="txt">{#if b.assignee}<bdi>{clean(b.assignee.displayName)}</bdi>{:else}Nobody{/if}</dd>
              <dt>Sent</dt><dd class="mono">{dateTime(b.createdAt)}</dd>
              <dt>Updated</dt><dd class="mono">{dateTime(b.updatedAt)}</dd>
              {#if b.doneAt}<dt>{b.status === 'CLOSED' ? 'Closed' : 'Done'}</dt><dd class="mono">{dateTime(b.doneAt)}</dd>{/if}
            </dl>
          </section>
          {#if manage}
            <section class="adm-sec">
              <h3 class="adm-label">Manage</h3>
              <label class="ui-field">
                <span class="ui-label">Status</span>
                <select class="ui-input" value={b.status} disabled={saving} onchange={(e) => setStatus(b, e.currentTarget)}>
                  {#each STATUSES as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
                </select>
              </label>
              <label class="ui-field">
                <span class="ui-label">Priority</span>
                <select class="ui-input" value={b.priority ?? ''} disabled={saving} onchange={(e) => setPriority(b, e.currentTarget)}>
                  <option value="">Not set</option>
                  {#each PRIORITIES as p (p.value)}<option value={p.value}>{p.label}</option>{/each}
                </select>
              </label>
              <label class="ui-field">
                <span class="ui-label">Assignee</span>
                <select class="ui-input" value={b.assignee?.id ?? ''} disabled={saving} onchange={(e) => setAssignee(b, e.currentTarget)}>
                  <option value="">Unassigned</option>
                  {#each assigneeOptions(b) as p (p.id)}<option value={p.id}>{clean(p.displayName)}</option>{/each}
                </select>
              </label>
              {#if mine && b.assignee?.id !== mine}
                <div class="adm-acts row">
                  <button class="ui-btn secondary small" type="button" disabled={saving} onclick={() => save(b, { assigneeId: mine })}>Assign to me</button>
                </div>
              {/if}
              {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
            </section>
          {/if}
        </div>
      {/if}
    {/snippet}
  </Split>
</Gate>

<style>
  .sheet { border-top: 0; }
  .row { height: 56px; }
  /* The summary gets the row's width; the reporter sits under it in small type. */
  .item { display: grid; grid-template-columns: minmax(0, 1fr) 76px 24px 76px; grid-template-areas: 'sum pr as ago' 'by pr as ago'; align-items: center; gap: 2px 12px; width: 100%; height: 100%;
    padding: 0 12px; border: 0; background: none; color: var(--text); font: inherit; font-size: var(--t-small); text-align: left; cursor: pointer; }
  .item:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .item:active { opacity: .6; }
  .item[aria-current='true'] { box-shadow: inset 0 0 0 1px var(--accent-border); }
  .item[aria-current='true'] .sum { font-weight: 700; }
  @media (hover: hover) { .row:hover { background: var(--row-hover); } }
  .sum, .nm { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sum { grid-area: sum; align-self: end; font-weight: 600; }
  .by { grid-area: by; align-self: start; display: flex; align-items: center; gap: 6px; min-width: 0; color: var(--muted); font-size: var(--t-fine); }
  .pr { grid-area: pr; }
  .as { grid-area: as; }
  .ago { grid-area: ago; }
  .dim { color: var(--dim); }
  .pr, .as { display: flex; align-items: center; }
  .as { justify-content: center; }
  .ago { text-align: right; color: var(--dim); }
  /* Priority is a neutral chip; only the worst one is in the danger text colour. */
  .ui-chip { height: 20px; padding: 0 6px; font-size: 11px; letter-spacing: .04em; }
  .ui-chip.crit { color: var(--red); }
  .tb { display: block; min-width: 0; }
  .tb select { width: auto; min-width: 150px; max-width: 100%; }
  .none { margin: 0; padding: 16px; font-size: var(--t-small); color: var(--dim); }
  .details { margin: 0; font-size: var(--t-small); line-height: 1.5; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  .details.dim { color: var(--dim); }
  .adm-flags { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin: 0; }
  .adm-kv a { overflow-wrap: anywhere; }
  .adm-acts.row { display: flex; }
  @media (max-width: 719.98px) {
    /* The summary gets the whole first line; priority, assignee and age sit under it. */
    .row { height: auto; }
    .item { grid-template-columns: auto auto minmax(0, 1fr) auto; grid-template-areas: 'sum sum sum sum' 'pr as . ago'; gap: 6px 10px; height: auto; min-height: 64px; padding: 10px 12px; }
    .sum { grid-area: sum; }
    .pr { grid-area: pr; }
    .as { grid-area: as; }
    .ago { grid-area: ago; }
    .by { display: none; }
    .tb, .tb select { width: 100%; }
  }
</style>
