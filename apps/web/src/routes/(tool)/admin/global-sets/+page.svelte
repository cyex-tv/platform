<script lang="ts">
  // Admin: switchable global sets (ADR 0045): global_set.edit makes, edits and deletes them,
  // global_set.switch picks the active one. Every global set with its emotes and
  // which one is active; Set active switches now (every chat shows it from then on), Schedule
  // switches at a set time and optionally back, Edit opens the normal set editor, Delete removes
  // one that is neither active nor scheduled. New global set makes an empty one or a copy of the
  // active set's emotes. Every change is audited by the API.
  import { tick } from 'svelte';
  import DateInput from '$lib/components/DateInput.svelte';
  import { gql } from '$lib/api';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { zoneLabel } from '$lib/admin/zone';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, dateTime, fromLocalInput, iso } from '$lib/format';
  import type { GlobalSetsFieldsFragment } from '$lib/gql/graphql';
  import { CANCEL_GLOBAL_SET_SCHEDULE, CREATE_GLOBAL_SET, DELETE_SET, GLOBAL_SETS, SCHEDULE_GLOBAL_SET, SET_ACTIVE_GLOBAL_SET } from '$lib/queries';
  import Gate from '$lib/shop/Gate.svelte';
  import { staffMessage } from '$lib/shop/shop';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  const dateId = $props.id();

  type Sets = GlobalSetsFieldsFragment;
  type Entry = Sets['sets'][number];

  const L = loader(async ({ fetch }) => {
    const r = (await gql(GLOBAL_SETS, {}, fetch)).globalSets;
    return r as Sets;
  });
  let busy = $state(false);
  // Editing and making global sets is `global_set.edit`; picking the active one is its own
  // permission, `global_set.switch` (ADR 0045).
  const mayEdit = can('global_set.edit');
  const maySwitch = can('global_set.switch');

  const nameOf = (d: Sets, id: string | null | undefined) => (id ? clean(d.sets.find((s) => s.id === id)?.name ?? '') || 'a deleted set' : '');
  const locked = (d: Sets, s: Entry) => s.id === d.activeId || s.id === d.returnSetId || d.schedule?.setId === s.id || d.schedule?.revertSetId === s.id;

  // The three switching mutations answer with the whole state: it replaces the list.
  function take(next: Sets) {
    L.set(next);
  }

  // Switch now.
  let activeDialog: Dialog;
  let activeTarget = $state<Entry | null>(null);
  let activeProblem = $state<string | null>(null);
  let disabling = $state(false);
  function askActive(s: Entry, disable = false) {
    disabling = disable;
    activeTarget = s;
    activeProblem = null;
    activeDialog.open();
  }
  async function makeActive() {
    if (!activeTarget || busy) return;
    busy = true;
    activeProblem = null;
    try {
      take((await gql(SET_ACTIVE_GLOBAL_SET, { id: activeTarget.id })).setActiveGlobalSet as Sets);
      notify(`${iso(activeTarget.name)} is the active global set.`);
      activeDialog.close();
    } catch (e) {
      activeProblem = staffMessage(e);
    } finally {
      busy = false;
    }
  }

  // Switch at a set time, and optionally back.
  let schedDialog: Dialog;
  let schedTarget = $state<Entry | null>(null);
  let starts = $state('');
  let ends = $state('');
  let tried = $state(false);
  let schedProblem = $state<string | null>(null);
  const schedErrors = $derived({
    starts: tried && (!starts ? 'Choose when the switch happens.' : Date.parse(starts) <= Date.now() ? 'Choose a time in the future.' : null),
    ends: tried && ends && starts && Date.parse(ends) <= Date.parse(starts) ? 'Choose a time after the start, or leave empty.' : null,
  });
  function askSchedule(s: Entry) {
    schedTarget = s;
    starts = '';
    ends = '';
    tried = false;
    schedProblem = null;
    schedDialog.open();
  }
  async function schedule(e: SubmitEvent) {
    e.preventDefault();
    if (!schedTarget || busy) return;
    tried = true;
    if (!starts || schedErrors.starts || schedErrors.ends) return;
    busy = true;
    schedProblem = null;
    try {
      take((await gql(SCHEDULE_GLOBAL_SET, { id: schedTarget.id, startsAt: fromLocalInput(starts)!, endsAt: fromLocalInput(ends) })).scheduleGlobalSet as Sets);
      notify(`${iso(schedTarget.name)} is scheduled.`);
      schedDialog.close();
    } catch (err) {
      schedProblem = staffMessage(err);
    } finally {
      busy = false;
    }
  }
  async function cancelSchedule(setId: string) {
    busy = true;
    let cancelled = false;
    try {
      take((await gql(CANCEL_GLOBAL_SET_SCHEDULE, {})).cancelGlobalSetSchedule as Sets);
      notify('Schedule cancelled.');
      cancelled = true;
    } catch (e) {
      notify(staffMessage(e), true);
    } finally {
      busy = false;
    }
    if (!cancelled) return;
    // The Cancel button is gone: focus goes to the set's own Schedule button (or the first row action).
    await tick();
    const row = document.querySelector<HTMLElement>(`tr[data-item="${CSS.escape(setId)}"]`);
    (row?.querySelector<HTMLElement>('button[aria-label^="Schedule "]') ?? document.querySelector<HTMLElement>('table.adm-table .acts .ui-btn'))?.focus();
  }

  async function remove(s: Entry) {
    busy = true;
    try {
      await gql(DELETE_SET, { id: s.id });
      notify(`${iso(s.name)} deleted.`);
      await L.reload();
    } catch (e) {
      notify(staffMessage(e), true);
    } finally {
      busy = false;
    }
  }

  // The make-one form.
  let newDialog: Dialog;
  let newName = $state('');
  let copy = $state(true);
  let newTried = $state(false);
  let newProblem = $state<string | null>(null);
  const newError = $derived(newTried && (!newName.trim() || newName.trim().length > 100) ? 'Enter a name (1 to 100 characters).' : null);
  function askNew() {
    newName = '';
    copy = true;
    newTried = false;
    newProblem = null;
    newDialog.open();
  }
  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (busy || !L.data) return;
    newTried = true;
    if (!newName.trim() || newName.trim().length > 100) return;
    busy = true;
    newProblem = null;
    try {
      await gql(CREATE_GLOBAL_SET, { name: newName.trim(), copyFrom: copy ? L.data.activeId : null });
      notify(`${iso(newName.trim())} created.`);
      newDialog.close();
      await L.reload();
    } catch (err) {
      newProblem = staffMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Global sets - Admin - cyex.tv</title></svelte:head>

<Gate permission="global_set.edit" any={['global_set.switch']}>
  <Bar title="Global sets" count={L.data ? `${count(L.data.sets.length)} ${L.data.sets.length === 1 ? 'set' : 'sets'}` : null}>
    {#snippet actions()}
      {#if mayEdit}<button class="ui-btn primary small" type="button" disabled={!L.data} onclick={askNew}><Icon name="plus" size={15} />New global set</button>{/if}
    {/snippet}
  </Bar>

  <LoadGate source={L} label="Loading global sets…">
    {#snippet children(d)}
      {#if d.returnAt && d.returnSetId}
        <section class="pending" aria-label="Running schedule">
          <Icon name="calendar" size={16}/>
          <p><bdi>{nameOf(d,d.returnSetId)}</bdi> comes back on {dateTime(d.returnAt)}.</p>
        </section>
      {/if}
      {#if d.schedule}
        <section class="pending" aria-label="Pending schedule">
          <Icon name="calendar" size={16} />
          <p>
            <bdi>{nameOf(d, d.schedule.setId)}</bdi> becomes active on <span class="mono">{dateTime(d.schedule.startsAt)}</span>{#if d.schedule.endsAt}, then <bdi>{nameOf(d, d.schedule.revertSetId)}</bdi> comes back on <span class="mono">{dateTime(d.schedule.endsAt)}</span>{/if}.
          </p>
          {#if maySwitch}<Confirm small tone="plain" label="Cancel schedule" name={nameOf(d, d.schedule.setId)} confirm="Click again to cancel the schedule" {busy} onconfirm={() => cancelSchedule(d.schedule!.setId)} />{/if}
        </section>
      {/if}
      {#if !d.sets.length}
        <State title="No global sets.">Create one to get started.</State>
      {:else}
        <table class="adm-table stack" aria-label="Global sets">
          <thead>
            <tr><th>Set</th><th class="num" style="width:150px">Emotes</th><th style="width:100px">State</th><th style="width:340px"><span class="sr-only">Actions</span></th></tr>
          </thead>
          <tbody>
            {#each d.sets as s (s.id)}
              {@const sched = d.schedule?.setId === s.id}
              <tr data-item={s.id}>
                <td class="ell pk"><bdi>{clean(s.name)}</bdi></td>
                <td class="num" data-l="Emotes">{count(s.emoteCount)} of {count(s.capacity)}</td>
                <td data-l="State">
                  <span class="adm-flags">
                    {#if s.id === d.activeId}<span class="ok">Active</span>{:else if sched}<span>Scheduled</span>{:else}<span class="off">Inactive</span>{/if}
                  </span>
                </td>
                <td>
                  <div class="acts">
                    {#if mayEdit}<a class="ui-btn secondary small" href="/me/sets/{encodeURIComponent(s.id)}" aria-label="Edit {clean(s.name)}">Edit</a>{/if}
                    {#if maySwitch && s.id === d.activeId}
                      {@const fallback = d.sets.find(x => x.id === d.returnSetId && x.id !== s.id) ?? d.sets.find(x => x.id !== s.id)}
                      {#if fallback}
                        <button class="ui-btn secondary small" type="button" disabled={busy} aria-label="Disable {clean(s.name)} now" onclick={() => askActive(fallback,true)}>Disable now</button>
                      {:else}
                        <span class="hint">Create another set to switch.</span>
                      {/if}
                    {/if}
                    {#if maySwitch && s.id !== d.activeId}
                      <button class="ui-btn secondary small" type="button" disabled={busy} aria-label="Set {clean(s.name)} active" onclick={() => askActive(s)}>Set active</button>
                      <button class="ui-btn secondary small" type="button" disabled={busy} aria-label="Schedule {clean(s.name)}" onclick={() => askSchedule(s)}>Schedule</button>
                    {/if}
                    {#if mayEdit && !locked(d, s)}
                      <Confirm small label="Delete" name={clean(s.name)} confirm="Click again to delete" {busy} onconfirm={() => remove(s)} />
                    {/if}
                  </div>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {/snippet}
  </LoadGate>

  <Dialog
    bind:this={activeDialog}
    title={disabling ? 'Disable active set' : 'Set active'}
    {busy}
    onsubmit={(e) => {
      e.preventDefault();
      void makeActive();
    }}
  >
        {#if disabling && L.data}
          <label class="adm-lv"><span class="l">Switch every chat to</span>
            <select class="ui-input" value={activeTarget?.id} onchange={e => activeTarget = L.data?.sets.find(s => s.id === e.currentTarget.value) ?? null}>
              {#each L.data.sets.filter(s => !s.active) as option}<option value={option.id}>{iso(option.name)}</option>{/each}
            </select>
          </label>
        {:else if activeTarget}
          <p class="hint">Every chat switches to this global set now.</p>
          <p class="what"><bdi>{clean(activeTarget.name)}</bdi></p>
        {/if}
        {#if L.data?.returnAt}
          <p class="hint">This ends the current schedule and cancels its automatic return.</p>
        {:else if L.data?.schedule}
          {@const plan = L.data.schedule}
          <p class="hint">{plan.setId === activeTarget?.id ? (plan.endsAt ? 'Starts early and switches back on ' + dateTime(plan.endsAt) + '.' : 'Starts now instead of the scheduled time.') : 'The next scheduled switch stays in place.'}</p>
        {/if}
        {#if activeProblem}<p class="problem" role="alert">{activeProblem}</p>{/if}
    {#snippet footer()}
      <button class="ui-btn secondary" type="button" onclick={() => activeDialog.close()}>Cancel</button>
      <button class="ui-btn primary" type="submit" disabled={busy}>Set active</button>
    {/snippet}
  </Dialog>

  <Dialog bind:this={schedDialog} title={`Schedule ${schedTarget ? clean(schedTarget.name) : ''}`} {busy} guard={!!(starts || ends)} onsubmit={schedule}>
        <div class="adm-lv">
          <label class="l" for="{dateId}-starts">Starts at<small>Becomes active · {zoneLabel()}</small></label>
          <span class="v"><DateInput id="{dateId}-starts" class="ui-input" type="datetime-local" bind:value={starts} aria-invalid={schedErrors.starts ? 'true' : undefined} />{#if schedErrors.starts}<span class="ui-error" role="alert">{schedErrors.starts}</span>{/if}</span>
        </div>
        <div class="adm-lv">
          <label class="l" for="{dateId}-ends">Switch back at<small>Empty: it stays · {zoneLabel()}</small></label>
          <span class="v"><DateInput id="{dateId}-ends" class="ui-input" type="datetime-local" bind:value={ends} aria-invalid={schedErrors.ends ? 'true' : undefined} />{#if schedErrors.ends}<span class="ui-error" role="alert">{schedErrors.ends}</span>{/if}</span>
        </div>
        <p class="hint">Scheduling replaces a pending schedule. Switching back returns to the set that is active when you schedule.</p>
        {#if schedProblem}<p class="problem" role="alert">{schedProblem}</p>{/if}
    {#snippet footer()}
      <button class="ui-btn secondary" type="button" onclick={() => schedDialog.close()}>Cancel</button>
      <button class="ui-btn primary" type="submit" disabled={busy}>Schedule</button>
    {/snippet}
  </Dialog>

  <Dialog bind:this={newDialog} title="New global set" {busy} guard={!!newName.trim()} onsubmit={create}>
        <label class="adm-lv">
          <span class="l">Name</span>
          <span class="v"><input class="ui-input" bind:value={newName} maxlength="100" aria-invalid={newError ? 'true' : undefined} />{#if newError}<span class="ui-error" role="alert">{newError}</span>{/if}</span>
        </label>
        <label class="ui-check"><input type="checkbox" bind:checked={copy} />Copy the active set’s emotes</label>
        <p class="hint">The new set isn’t active until you set it active or schedule it.</p>
        {#if newProblem}<p class="problem" role="alert">{newProblem}</p>{/if}
    {#snippet footer()}
      <button class="ui-btn secondary" type="button" onclick={() => newDialog.close()}>Cancel</button>
      <button class="ui-btn primary" type="submit" disabled={busy}>Create</button>
    {/snippet}
  </Dialog>
</Gate>

<style>
  .stack { table-layout: fixed; }
  .pk { font-weight: 600; }
  .pending { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; padding: 10px 0; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .pending :global(svg) { flex: none; color: var(--accent-text); }
  .pending p { margin: 0; flex: 1 1 260px; min-width: 0; }
  .mono { font-family: var(--font-mono); font-size: var(--t-fine); }
  .off { color: var(--dim); }
  /* A box inside the cell: a cell that is itself a flex box no longer fills its row or centres in it. */
  .acts { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 6px; white-space: nowrap; }
  .acts .hint { margin-left: 6px; }
  .what, .hint, .problem { margin: 0; font-size: var(--t-small); }
  .what { font-weight: 700; overflow-wrap: anywhere; }
  .hint { color: var(--dim); }
  .problem { color: var(--red); }
  .adm-lv .v .ui-input { flex: 1 1 180px; min-width: 0; }
  .adm-lv .v .ui-error { flex-basis: 100%; }
  .adm-lv > .v :global(.ui-input.di) { flex: 1 1 180px; min-width: 0; font-family: var(--font-mono); font-size: var(--t-small); }
</style>
