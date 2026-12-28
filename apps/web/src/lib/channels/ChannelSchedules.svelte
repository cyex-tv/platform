<script lang="ts">
  // A channel's set schedules (ADR 0065), in the dashboard's Schedules pop-up: a line on
  // what is active now and what happens next, the schedules as sentences with Remove, and Add
  // schedule opening a small dialog (set, once or every week, times). Times are in the viewer's
  // time zone, which is stored with the schedule. Reports the active set back when a schedule
  // changed it, so the set picker above stays true; reloads itself when the next change is due.
  import { target as setTarget } from '$lib/components/browse/target.svelte';
  import { ApiError, gql } from '$lib/api';
  import DateInput from '$lib/components/DateInput.svelte';
  import { serverMessage } from '$lib/components/problem';
  import Dialog from '$lib/components/Dialog.svelte';
  import Row from '$lib/components/Row.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { iso } from '$lib/format';
  import type { Platform, SetScheduleKind } from '$lib/gql/graphql';
  import { ADD_SET_SCHEDULE, CHANNEL_SET_SCHEDULES, REMOVE_SET_SCHEDULE, UPDATE_CHANNEL } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { browserZone, DAY_NAMES, MAX_SCHEDULES, nextHourLocal, scheduleSentence, statusLine, type Schedules } from './schedules';
  const dateId = $props.id();

  type Props = {
    platform: Platform;
    id: string;
    key: string;
    /** The sets that may be scheduled: the owner's channel sets. */
    sets: { id: string; name: string }[];
    /** The channel's active set as the page knows it; a change (a hand pick) reloads the block. */
    activeSetId: string | null | undefined;
    onactive: (setId: string | null) => void;
    /** Activate now and Switch back: switching the set by hand needs Sets or Channel settings from an editor (owner, 2026/12/22). */
    canActivate?: boolean;
    /** Add schedule and Remove: the owner, or an editor with Set schedules; Sets and Channel settings only read them (owner, 2026/12/22). */
    canEdit?: boolean;
  };
  let { platform, id, key, sets, activeSetId, onactive, canActivate = true, canEdit = true }: Props = $props();

  let data = $state<Schedules | null>(null);
  let failed = $state(false);
  let busy = $state(false);
  let now = $state(new Date());
  const zone = browserZone();

  function take(d: Schedules) {
    data = d;
    now = new Date();
    if ((d.activeSetId ?? null) !== (activeSetId ?? null)) onactive(d.activeSetId ?? null);
  }

  async function load() {
    try {
      take((await gql(CHANNEL_SET_SCHEDULES, { platform, id })).channelSetSchedules);
      failed = false;
    } catch {
      failed = true;
    }
  }

  // First load, and again after a hand pick changed the active set.
  $effect(() => {
    if (data === null || (activeSetId ?? null) !== (data.activeSetId ?? null)) load();
  });

  // Reload a moment after the next change is due, so the line and the picker follow it.
  $effect(() => {
    const at = data?.next ? Date.parse(data.next.at) : NaN;
    if (!Number.isFinite(at)) return;
    const wait = Math.min(Math.max(at - Date.now() + 2_000, 2_000), 6 * 3_600_000);
    const t = setTimeout(load, wait);
    return () => clearTimeout(t);
  });

  async function switchNow(target: string | null) {
    if (busy) return;
    busy = true;
    try {
      const { updateChannelSettings } = await gql(UPDATE_CHANNEL, { platform, id, input: { activeSetId: target ?? '' } });
      const next = updateChannelSettings.activeSetId ?? null;
      if (data) data = { ...data, activeSetId: next };
      onactive(next);
      if (setTarget.sets) void setTarget.refresh();
      await load();
      notify('Active set updated. Your schedule is unchanged.');
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }

  async function remove(scheduleId: string) {
    busy = true;
    try {
      take((await gql(REMOVE_SET_SCHEDULE, { platform, id, scheduleId })).removeSetSchedule);
      notify('Schedule removed.');
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }

  // ---- The dialog ----
  let dlg: Dialog;
  let kind = $state<SetScheduleKind>('WEEKLY');
  let setId = $state('');
  let startsAt = $state('');
  let endsAt = $state('');
  let days = $state<number[]>([1, 2, 3, 4, 5, 6, 7]);
  let startTime = $state('23:00');
  let endTime = $state('07:00');
  let problem = $state('');
  let touched = $state(false);

  function openAdd() {
    const n = new Date();
    kind = 'WEEKLY';
    setId = (sets.find((s) => s.id !== activeSetId) ?? sets[0])?.id ?? '';
    startsAt = nextHourLocal(n);
    endsAt = nextHourLocal(n, 4);
    days = [1, 2, 3, 4, 5, 6, 7];
    startTime = '23:00';
    endTime = '07:00';
    problem = '';
    touched = false;
    dlg.open();
  }

  const toggleDay = (d: number, on: boolean) => {
    touched = true;
    days = on ? [...days, d].sort() : days.filter((x) => x !== d);
  };

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    problem = !setId
      ? 'Pick a set.'
      : kind === 'WEEKLY' && days.length === 0
        ? 'Pick at least one day.'
        : kind === 'WEEKLY' && (!startTime || !endTime)
          ? 'Pick a start and an end time.'
          : kind === 'ONCE' && (!startsAt || !endsAt)
            ? 'Pick when it starts and ends.'
            : '';
    if (problem) return;
    busy = true;
    try {
      const input = kind === 'WEEKLY' ? { setId, kind, timeZone: zone, days, startTime, endTime } : { setId, kind, timeZone: zone, startsAt, endsAt };
      take((await gql(ADD_SET_SCHEDULE, { platform, id, input })).addSetSchedule);
      dlg.close();
      notify('Schedule added.');
    } catch (err) {
      problem = err instanceof ApiError ? err.message : serverMessage();
    } finally {
      busy = false;
    }
  }

  const overnight = $derived(kind === 'WEEKLY' && startTime && endTime && endTime <= startTime);
  const full = $derived((data?.schedules.length ?? 0) >= MAX_SCHEDULES);
</script>

<Row label="Schedule" hint={canEdit ? 'Switch sets temporarily, then return to your usual set.' : 'View only. Changing schedules needs the Set schedules permission.'}>
  {#if canEdit}<button class="ui-btn secondary" type="button" disabled={data === null || full} onclick={openAdd}>Add schedule</button>{/if}
</Row>

<div class="sch" id="sch-{key}">
  {#if data === null}
    {#if failed}
      <p class="line">Schedules couldn’t load. <button class="link" type="button" onclick={load}>Try again</button></p>
    {:else}
      <div class="skel" aria-hidden="true"></div>
    {/if}
  {:else if data.schedules.length === 0}
    <p class="line">No schedules yet.</p>
  {:else}
    <p class="line now" role="status">{statusLine(data, now, zone)}</p>
    <p class="line">Manual changes last until the next scheduled start. Removing a schedule also removes future repeats.</p>
    <ul class="list">
      {#each data.schedules as s (s.id)}
        <li class:on={data.runningId === s.id}>
          <span class="what">{scheduleSentence(s, now, zone)}</span>
          {#if data.runningId === s.id}<span class="tag">Running</span>{/if}
          {#if !canActivate}
            <!-- Switching by hand needs Sets or Channel settings: the schedule still runs. -->
          {:else if data.activeSetId === s.setId}
            {@const back = data.returnSetId === s.setId ? null : data.returnSetId ?? null}
            <button class="ui-btn secondary small" type="button" disabled={busy} aria-label="Disable {iso(s.setName)} now" onclick={() => switchNow(back)}>{back ? 'Switch back' : 'Disable now'}</button>
          {:else}
            <button class="ui-btn secondary small" type="button" disabled={busy} aria-label="Activate {iso(s.setName)} now" onclick={() => switchNow(s.setId)}>Activate now</button>
          {/if}
          {#if canEdit}<Confirm small label="Remove" name={iso(s.setName)} confirm="Click again to remove" {busy} onconfirm={() => remove(s.id)} />{/if}
        </li>
      {/each}
    </ul>
    {#if full}<p class="line">That’s the most a channel can have ({MAX_SCHEDULES}).</p>{/if}
  {/if}
</div>

<Dialog bind:this={dlg} class="sched-dialog" title="Add schedule" {busy} guard={touched} onsubmit={save}>
  <div class="form">
    <label class="field">
      <span class="lbl">Set</span>
      <select class="ui-input" bind:value={setId} onchange={() => (touched = true)}>
        {#each sets as s (s.id)}<option value={s.id}>{iso(s.name)}</option>{/each}
      </select>
    </label>
    <div class="field">
      <span class="lbl">Repeat</span>
      <Segmented label="Repeat" size="s" value={kind} options={[{ value: 'WEEKLY', label: 'Every week' }, { value: 'ONCE', label: 'One time' }]} onchange={(v) => { kind = v; touched = true; }} />
    </div>
    {#if kind === 'WEEKLY'}
      <fieldset class="field days">
        <legend class="lbl">Days</legend>
        <div class="chips">
          {#each DAY_NAMES as name, i (name)}
            <label class="day"><input type="checkbox" checked={days.includes(i + 1)} onchange={(e) => toggleDay(i + 1, e.currentTarget.checked)} />{name}</label>
          {/each}
        </div>
      </fieldset>
      <div class="pair">
        <label class="field"><span class="lbl">From</span><input class="ui-input t" type="time" bind:value={startTime} oninput={() => (touched = true)} /></label>
        <label class="field"><span class="lbl">Until</span><input class="ui-input t" type="time" bind:value={endTime} oninput={() => (touched = true)} /></label>
      </div>
      {#if overnight}<p class="hint">Ends the next morning.</p>{/if}
    {:else}
      <div class="pair">
        <div class="field"><label class="lbl" for="{dateId}-from">From</label><DateInput id="{dateId}-from" class="ui-input t" type="datetime-local" bind:value={startsAt} oninput={() => (touched = true)} /></div>
        <div class="field"><label class="lbl" for="{dateId}-until">Until</label><DateInput id="{dateId}-until" class="ui-input t" type="datetime-local" bind:value={endsAt} oninput={() => (touched = true)} /></div>
      </div>
    {/if}
    <p class="hint">Times shown in {zone.replace(/_/g, ' ')}. When the schedule ends, your channel switches back to the set you picked.</p>
    {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  </div>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dlg.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy}>Add schedule</button>
  {/snippet}
</Dialog>

<style>
  .sch { padding: 0 0 8px; border-bottom: 1px solid var(--border); min-width: 0; }
  .line { margin: 0; padding: 6px 0 0; font-size: var(--t-small); color: var(--muted); }
  .now { color: var(--text); }
  .list { list-style: none; margin: 6px 0 0; padding: 0; }
  .list li { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-height: 36px; border-top: 1px solid var(--border); min-width: 0; }
  .what { flex: 1 1 160px; min-width: 0; overflow-wrap: anywhere; font-size: var(--t-small); }
  .tag { flex: none; font-size: var(--t-fine); color: var(--muted); }
  .link { padding: 0; border: 0; background: none; font: inherit; color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; cursor: pointer; }
  .skel { height: 22px; margin-top: 6px; background: var(--surface-2); border-radius: 3px; }
  /* Wide enough for the seven days on one line; a phone still wraps them. */
  :global(.ui-dialog.sched-dialog) { width: min(520px, calc(100vw - 24px)); }
  .form { display: grid; gap: 12px; width: 100%; min-width: 0; }
  .field { display: grid; gap: 4px; min-width: 0; margin: 0; padding: 0; border: 0; }
  .lbl { padding: 0; font-size: var(--t-small); font-weight: 600; }
  .pair { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
  .t, .pair :global(.di.t) { font-family: var(--font-mono); font-size: var(--t-small); font-variant-numeric: tabular-nums; }
  .chips { display: flex; flex-wrap: wrap; gap: 4px 10px; }
  .day { display: inline-flex; align-items: center; gap: 6px; min-height: 32px; font-size: var(--t-small); }
  .hint { margin: 0; font-size: var(--t-fine); color: var(--muted); }
  @media (max-width: 639.98px) {
    .pair { grid-template-columns: minmax(0, 1fr); }
    .t, .pair :global(.di.t), select { font-size: 16px; }
    .day { min-height: 44px; }
  }
</style>
