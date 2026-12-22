<script lang="ts">
  import RoadmapExport from './RoadmapExport.svelte';
  import DateInput from '$lib/components/DateInput.svelte';
  import { tick } from 'svelte';
  import { ApiError, gql } from '$lib/api';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import State from '$lib/components/State.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { clean } from '$lib/format';
  import type { PlannerFieldsFragment as Task, PlannerTaskInput } from '$lib/gql/graphql';
  import { PLANNER_TASKS, SAVE_PLANNER_TASK, DELETE_PLANNER_TASK } from '$lib/queries';
  import RecipientPicker, { type Picked } from '$lib/subscription/RecipientPicker.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  const dateId = $props.id();

  const manage = can('planner.manage');
  const allowed = manage || can('planner.view');
  const L = loader(async ({fetch}) => allowed ? (await gql(PLANNER_TASKS, {}, fetch)).plannerTasks : null);
  const tasks = $derived(L.data ?? []);
  const statuses = { todo: 'To do', doing: 'In progress', blocked: 'Blocked', done: 'Done' };
  const labels: Record<string,string> = statuses;
  const views = [{value:'list',label:'Tasks'},{value:'roadmap',label:'Roadmap'}];
  let view = $state('list');
  let search = $state('');
  let filter = $state('');
  let editing = $state<Task | null | undefined>(undefined);
  let busy = $state(false);
  let error = $state('');
  let titleInput = $state<HTMLInputElement>();
  let title = $state('');
  let notes = $state('');
  let milestone = $state('');
  let deadline = $state('');
  let status = $state('todo');
  let account = $state(false);
  let picked = $state<Picked | null>(null);
  let name = $state('');
  const milestones = $derived([...new Set(tasks.map(t => t.milestone).filter(Boolean))]);
  const done = $derived(tasks.filter(t => t.status === 'done').length);
  const visible = $derived(tasks.filter(t => (!filter || filter === t.status) &&
    [t.title,t.notes,t.milestone,t.assigneeName].some(v => v.toLowerCase().includes(search.trim().toLowerCase()))));
  // The server orders by deadline. Each milestone appears at its earliest matching deadline.
  const groups = $derived.by(() => {
    const map = new Map<string,Task[]>();
    for (const task of visible) {
      const key = view === 'list' ? '' : task.milestone;
      if (!map.has(key)) map.set(key, []);
      map.get(key)!.push(task);
    }
    return [...map];
  });
  const today = $derived.by(() => {
    // Refresh the local calendar day when the task list reloads.
    if (!L.data) return '';
    const d = new Date();
    return new Date(d.getTime() - d.getTimezoneOffset()*60000).toISOString().slice(0,10);
  });

  async function open(t: Task | null) {
    editing = t;
    title = t?.title ?? '';
    notes = t?.notes ?? '';
    milestone = t?.milestone ?? '';
    status = t?.status ?? 'todo';
    deadline = t?.deadline ?? '';
    account = !!t?.assigneeId;
    picked = t?.assigneeId ? { id:t.assigneeId,displayName:t.assigneeName,login:'',platform:'',avatar:null } : null;
    name = account ? '' : t?.assigneeName ?? '';
    error = '';
    await tick();
    titleInput?.focus();
  }

  async function write(t: Task | null, input?: PlannerTaskInput) {
    if (!manage || busy || L.loading) return;
    busy = true;
    error = '';
    try {
      if (input) L.set((await gql(SAVE_PLANNER_TASK, {input,id:t?.id,revision:t?.revision})).savePlannerTask);
      else if (t) L.set((await gql(DELETE_PLANNER_TASK,{id:t.id,revision:t.revision})).deletePlannerTask);
      editing = undefined;
      notify(input ? t ? 'Task updated.' : 'Task added.' : 'Task deleted.');
    } catch (e) {
      error = e instanceof ApiError ? e.message : 'Couldn’t save the change. Try again.';
    } finally {
      busy = false;
    }
  }
  function save(e: SubmitEvent) {
    e.preventDefault();
    if (editing === undefined || !title.trim() || (account && !picked)) return;
    void write(editing,{title,notes,milestone,status,deadline:deadline || null,assigneeId:account ? picked?.id : null,assigneeName:account ? '' : name});
  }
  function toggle(t: Task) {
    const {title,notes,milestone,deadline,assigneeId,assigneeName} = t;
    void write(t,{title,notes,milestone,deadline,assigneeId,assigneeName:assigneeId ? '' : assigneeName,status:t.status === 'done' ? 'todo' : 'done'});
  }
</script>

<svelte:head><title>Planner · cyex.tv</title></svelte:head>
{#if !allowed}
  <State level={1} title="Access denied">You need permission to view the planner.</State>
{:else}
  <Bar title="Planner" count={L.data ? `${done} of ${tasks.length} done` : null}>
    {#snippet actions()}
      {#if manage && view === 'roadmap' && visible.length && editing === undefined && !L.loading}
        <RoadmapExport tasks={visible}/>
      {/if}
      <button class="ui-btn secondary small" disabled={busy || L.loading} onclick={() => L.reload()}>Refresh</button>
      {#if manage}<button class="ui-btn primary small new" disabled={!L.data || busy || editing !== undefined} onclick={() => open(null)}><Icon name="plus" size={15}/>New task</button>{/if}
    {/snippet}
    {#snippet tools()}
      <div class="tools">
        <Segmented label="View" size="s" value={view} options={views} onchange={v => view = v}/>
        <input class="ui-input" type="search" aria-label="Search tasks" placeholder="Search tasks, people or milestones" bind:value={search}/>
        <select class="ui-input" aria-label="Filter by status" bind:value={filter}>
          <option value="">All statuses</option>
          {#each Object.entries(statuses) as [v,l]}<option value={v}>{l}</option>{/each}
        </select>
      </div>
    {/snippet}
  </Bar>
  <LoadGate source={L} label="Loading tasks…">
    {#snippet children()}
      {#if manage && editing !== undefined}
        <form onsubmit={save}>
          <fieldset disabled={busy || L.loading}>
            <legend>{editing ? 'Edit task' : 'New task'}</legend>
            <label class="wide">Task<input class="ui-input" required maxlength="160" bind:this={titleInput} bind:value={title}/></label>
            <label>Milestone<input list="milestones" class="ui-input" maxlength="80" placeholder="e.g. Spring release" bind:value={milestone}/></label>
            <datalist id="milestones">{#each milestones as m}<option value={m}></option>{/each}</datalist>
            <div class="fld"><label for="{dateId}-deadline">Deadline</label><DateInput id="{dateId}-deadline" class="ui-input" max="9999-12-31" bind:value={deadline}/></div>
            <label>Status<select class="ui-input" bind:value={status}>{#each Object.entries(statuses) as [v,l]}<option value={v}>{l}</option>{/each}</select></label>
            <div class="wide assign">
              <label>Assign by<select class="ui-input" value={account ? 'account' : 'name'} onchange={e => account = e.currentTarget.value === 'account'}>
                <option value="name">Name</option><option value="account">cyex.tv account</option>
              </select></label>
              {#if account}
                <RecipientPicker label="Assignee" meId={null} bind:value={picked}/>
              {:else}
                <label>Assignee<input class="ui-input" maxlength="80" placeholder="Unassigned" bind:value={name}/></label>
              {/if}
            </div>
            <label class="wide">Notes<textarea rows="3" maxlength="4000" class="ui-input" bind:value={notes}></textarea></label>
            <div class="wide actions">
              {#if editing}<Confirm small label="Delete" name={clean(editing.title)} confirm="Delete task" {busy} onconfirm={() => editing && write(editing)}/>{/if}
              <button type="button" class="ui-btn secondary small" onclick={() => {editing = undefined; error = '';}}>Cancel</button>
              <button type="submit" class="ui-btn primary small" disabled={!title.trim() || (account && !picked)}>{editing ? 'Save changes' : 'Add task'}</button>
            </div>
          </fieldset>
        </form>
      {/if}
      {#if error}<p role="alert">{error}</p>{/if}
      {#if view === 'roadmap' && visible.length}
        <p class="summary">Internal roadmap · {groups.length} {groups.length === 1 ? 'group' : 'groups'} · {visible.length} of {tasks.length} tasks shown{search || filter ? ' · Progress reflects filtered tasks' : ''}</p>
      {/if}
      <div class:board={view === 'roadmap' && visible.length > 0}>
      {#each groups as [group,rows] (group)}
        <section class:road={view === 'roadmap'}>
          {#if view === 'roadmap'}
            {@const n = rows.filter(t => t.status === 'done').length}
            <h2 class:complete={n === rows.length}><bdi>{clean(group) || 'No milestone'}</bdi><progress aria-label="Milestone progress" value={n} max={rows.length}></progress><small>{n}/{rows.length}</small></h2>
          {/if}
          {#each rows as task (task.id)}
            <article class:done={task.status === 'done'}>
              {#if manage}<input type="checkbox" aria-label="Complete {clean(task.title)}" checked={task.status === 'done'} disabled={busy || L.loading || editing !== undefined} onchange={e => {e.currentTarget.checked = task.status === 'done'; toggle(task);}}/>{/if}
              <div class="task">
                <strong><bdi>{clean(task.title)}</bdi></strong>
                {#if view === 'list' && task.milestone}<small>{clean(task.milestone)}</small>{/if}
                {#if task.notes}<details><summary>Notes</summary><p>{clean(task.notes)}</p></details>{/if}
              </div>
              <span class="status" class:danger={task.status === 'blocked'}>{labels[task.status]}</span>
              <span class="person">{#if task.assigneeId}<a href="/users/{encodeURIComponent(task.assigneeId)}"><bdi>{clean(task.assigneeName) || task.assigneeId}</bdi></a>{:else}<bdi>{clean(task.assigneeName) || 'Unassigned'}</bdi>{/if}</span>
              {#if task.deadline}<time datetime={task.deadline} class:danger={task.status !== 'done' && task.deadline < today}>{task.deadline.replaceAll('-','/')}</time>{:else}<small>No deadline</small>{/if}
              {#if manage}<button class="ui-btn ghost small" aria-label="Edit {clean(task.title)}" disabled={busy || L.loading || editing !== undefined} onclick={() => open(task)}>Edit</button>{/if}
            </article>
          {/each}
        </section>
      {:else}
        <State title={tasks.length ? 'No matching tasks' : 'No tasks yet'}>{tasks.length ? 'Try another search or status.' : manage ? 'Add a task and give it a milestone to start your roadmap.' : 'Team tasks will appear here.'}</State>
      {/each}
      </div>
    {/snippet}
  </LoadGate>
{/if}

<style>
  .tools,.actions,article,h2 { display:flex; align-items:center; flex-wrap:wrap; gap:10px; }
  .tools { width:100%; }
  .tools input { flex:1 1 230px; }
  .tools select,.new { width:9rem; }
  :global(html[data-input='touch']) .new.ui-btn.small { height:var(--ctl-h); }
  .tools select { min-width:0; }
  .assign :global(.rp) { gap:5px; }
  .assign :global(.ui-label) { font:inherit; font-size:var(--t-small); text-transform:none; letter-spacing:normal; color:inherit; margin:0; }
  .assign :global(.picked) { min-height:0; height:var(--ctl-h); padding:0 4px 0 8px; gap:6px; }
  .assign :global(.picked .who) { display:flex; align-items:baseline; gap:6px; }
  .assign :global(.picked .sub) { flex:1; }
  @media(max-width:719.98px) { .assign :global(.picked .sub) { display:none; } }
  .assign :global(.picked .ui-btn) { height:calc(var(--ctl-h) - 8px); padding:0 8px; }
  .assign :global(.picked .ui-btn::after) { inset:-3px 0; }
  fieldset,.assign { display:grid; grid-template-columns:repeat(3,minmax(0,1fr)); gap:12px; min-width:0; }
  fieldset { padding:16px; border:1px solid var(--border); margin:12px 0; }
  legend,h2 { font-size:var(--t-body); font-weight:600; }
  label { display:grid; gap:5px; min-width:0; font-size:var(--t-small); }
  .wide { grid-column:1/-1; }
  .assign { grid-template-columns:minmax(0,1fr) minmax(0,2fr); align-items:end; }
  textarea { height:auto; resize:vertical; }
  .actions { justify-content:flex-end; }
  section { margin-bottom:18px; }
  h2 { margin:0; padding:10px 12px; overflow-wrap:anywhere; }
  progress { margin-left:auto; width:110px; height:6px; accent-color:var(--accent); }
  .summary { margin:16px 0; font-size:var(--t-small); color:var(--muted); }
  .board { display:grid; grid-template-columns:repeat(auto-fill,minmax(min(100%,360px),1fr)); gap:16px; align-items:start; }
  .road { margin:0; padding:0 14px; background:var(--surface); border:1px solid var(--border); border-radius:var(--radius-card); }
  .road h2 { display:grid; grid-template-columns:1fr auto; padding:18px 0; gap:12px; }
  .road h2 bdi { font-size:var(--t-body); }
  .road h2 small { grid-area:1/2; font-variant-numeric:tabular-nums; }
  .road progress { width:100%; grid-column:1/-1; accent-color:var(--muted); }
  .road .complete progress { accent-color:var(--text); }
  .road article { position:relative; padding:14px 0 14px 20px; gap:6px 12px; }
  .road article::before { content:''; position:absolute; left:3px; top:0; bottom:0; border-left:1px solid var(--border); }
  .road article:last-child::before { bottom:auto; height:24px; }
  .road article::after { content:''; position:absolute; top:21px; left:0; width:7px; height:7px; background:var(--muted); border-radius:50%; }
  .road article.done::after { background:var(--text); }
  .road .task { flex-basis:calc(100% - 40px); }
  .road .status,.road .person,.road time,.road article > small { font-size:var(--t-fine); min-width:0; width:auto; }
  .road .person { flex:1; }
  .road article > button { margin-left:auto; }
  article { padding:10px 12px; border-top:1px solid var(--border); font-size:var(--t-small); overflow-wrap:anywhere; }
  .task { flex:1 1 200px; min-width:0; }
  .task small { display:block; }
  .status { min-width:105px; }
  .person { flex:0 1 155px; }
  .task strong { font-weight:600; }
  article input[type=checkbox] { accent-color:var(--accent); width:16px; height:16px; }
  @media (hover:hover) { article:hover { background:var(--surface); } }
  time,article > small { width:95px; font-variant-numeric:tabular-nums; }
  .done strong { text-decoration:line-through; color:var(--muted); }
  small,summary { font-size:var(--t-fine); color:var(--muted); }
  summary { cursor:pointer; width:fit-content; }
  details p { white-space:pre-wrap; }
  .danger,[role=alert] { color:var(--red); }
  @media(max-width:719.98px) {
    fieldset,.assign { grid-template-columns:minmax(0,1fr); }
    .task { flex-basis:calc(100% - 40px); }
    .tools { display:grid; grid-template-columns:minmax(0,1fr) auto; }
    .tools input { grid-row:2; grid-column:1/-1; min-width:0; }
    .status { min-width:0; }
    .person { flex:1 1 70px; }
    article { gap:8px; padding:10px 4px; }
    .tools select { width:auto; }
  }
  .fld { display:grid; gap:5px; min-width:0; font-size:var(--t-small); }
</style>
