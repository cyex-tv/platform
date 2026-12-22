<script lang="ts">
  // Admin: seasons (ADR 0063, seasons.manage). Every season, retired ones too, by default start:
  // its key, its default window (month and day, every year) or "Moving" (Easter, Lunar New Year:
  // staff enter each year's dates), the years with their own dates, and whether it is retired.
  // New season and Edit share one form: name, key (made once, never changed), fixed or moving, and
  // the default days. Edit also sets or clears a year's own dates (these save at once), and a row
  // retires a season (no new links; its links stay) or brings it back, or deletes it for good
  // (confirmed; its links go with it, the emotes stay).
  import { tick } from 'svelte';
  import DateInput from '$lib/components/DateInput.svelte';
  import { gql } from '$lib/api';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { seasonalMessage } from '$lib/admin/seasonal/links';
  import { dateText, keyFrom, NAME_MAX, seasonProblems, windowText, yearProblem, type Season } from '$lib/admin/seasonal/seasons';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count } from '$lib/format';
  import { CLEAR_SEASON_YEAR, CREATE_SEASON, DELETE_SEASON, SEASONS, SET_SEASON_YEAR, UPDATE_SEASON } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  const dateId = $props.id();

  const allowed = can('seasons.manage');
  const L = loader(async ({ fetch }) => (allowed ? (await gql(SEASONS, { includeRetired: true }, fetch)).seasons : null));
  const rows = $derived(L.data ?? []);
  const live = $derived(rows.filter((s) => !s.retired).length);

  /** Put a changed season in the list in place. */
  function put(s: Season) {
    const list = L.data ?? [];
    L.set(list.some((x) => x.id === s.id) ? list.map((x) => (x.id === s.id ? s : x)) : [...list, s]);
  }

  // The form: new (editing null) or an existing season.
  let dialog = $state<Dialog>();
  let editing = $state<Season | null>(null);
  let name = $state('');
  let key = $state('');
  let keyEdited = $state(false);
  let moving = $state(false);
  let start = $state('');
  let end = $state('');
  let tried = $state(false);
  let saving = $state(false);
  let problem = $state<string | null>(null);
  const creating = $derived(editing === null);
  const shown = $derived(seasonProblems({ name, key, moving, start: start.trim(), end: end.trim() }, creating));
  const errors = $derived(tried ? shown : { name: null, key: null, days: null });
  const dirty = $derived(
    creating
      ? !!(name || key || start || end || moving)
      : !!editing && (name !== editing.name || moving !== editing.moving || start !== (editing.defaultStart ?? '') || end !== (editing.defaultEnd ?? '')),
  );

  function open(s: Season | null) {
    editing = s;
    name = s?.name ?? '';
    key = s?.key ?? '';
    keyEdited = false;
    moving = s?.moving ?? false;
    start = s?.defaultStart ?? '';
    end = s?.defaultEnd ?? '';
    tried = false;
    problem = null;
    yearForm = { year: String(new Date().getFullYear() + 1), startsOn: '', endsOn: '' };
    yearProblemText = null;
    dialog?.open();
  }
  function onName() {
    if (creating && !keyEdited) key = keyFrom(name);
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    if (Object.values(shown).some(Boolean)) {
      await tick();
      dialog?.element().querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
      return;
    }
    saving = true;
    problem = null;
    try {
      const days = moving ? { defaultStart: null, defaultEnd: null } : { defaultStart: start.trim(), defaultEnd: end.trim() };
      if (editing) {
        const s = (await gql(UPDATE_SEASON, { id: editing.id, input: { name: name.trim(), moving, ...(moving ? {} : days) } })).updateSeason;
        put(s);
        notify(`Saved ${clean(s.name)}.`);
      } else {
        const s = (await gql(CREATE_SEASON, { input: { name: name.trim(), key, ...days } })).createSeason;
        put(s);
        notify(`Added ${clean(s.name)}.${s.moving ? ' Set its dates for each year under Edit.' : ''}`);
      }
      dialog?.close();
    } catch (err) {
      problem = seasonalMessage(err);
    } finally {
      saving = false;
    }
  }

  // A year's own dates (Edit): saved at once.
  let yearForm = $state({ year: '', startsOn: '', endsOn: '' });
  let yearBusy = $state(false);
  let yearProblemText = $state<string | null>(null);
  async function setYear() {
    const s = editing;
    if (!s || yearBusy) return;
    const y = Number(yearForm.year);
    const why = yearProblem(y, yearForm.startsOn, yearForm.endsOn);
    if (why) return void (yearProblemText = why);
    yearBusy = true;
    yearProblemText = null;
    try {
      const out = (await gql(SET_SEASON_YEAR, { id: s.id, year: y, startsOn: yearForm.startsOn, endsOn: yearForm.endsOn })).setSeasonYear;
      editing = out;
      put(out);
      notify(`${clean(out.name)} ${y}: ${dateText(yearForm.startsOn)} to ${dateText(yearForm.endsOn)}.`);
      yearForm = { year: String(y + 1), startsOn: '', endsOn: '' };
    } catch (err) {
      yearProblemText = seasonalMessage(err);
    } finally {
      yearBusy = false;
    }
  }
  async function clearYear(year: number) {
    const s = editing;
    if (!s || yearBusy) return;
    yearBusy = true;
    yearProblemText = null;
    try {
      const out = (await gql(CLEAR_SEASON_YEAR, { id: s.id, year })).clearSeasonYear;
      editing = out;
      put(out);
      notify(`Cleared the ${year} dates of ${clean(out.name)}.`);
    } catch (err) {
      yearProblemText = seasonalMessage(err);
    } finally {
      yearBusy = false;
    }
  }

  let retiring = $state<string | null>(null);
  async function retire(s: Season, retired: boolean) {
    if (retiring) return;
    retiring = s.id;
    try {
      const out = (await gql(UPDATE_SEASON, { id: s.id, input: { retired } })).updateSeason;
      put(out);
      notify(retired ? `Retired ${clean(out.name)}. It takes no new links; the ones it has stay.` : `${clean(out.name)} is back.`);
    } catch (err) {
      notify(seasonalMessage(err), true);
    } finally {
      retiring = null;
    }
  }

  let deleting = $state<string | null>(null);
  async function remove(s: Season) {
    if (deleting) return;
    deleting = s.id;
    try {
      const links = (await gql(DELETE_SEASON, { id: s.id })).deleteSeason;
      L.set(rows.filter((x) => x.id !== s.id));
      notify(`Deleted ${clean(s.name)}${links ? ` and its ${count(links)} ${links === 1 ? 'link' : 'links'}` : ''}.`);
    } catch (err) {
      notify(seasonalMessage(err), true);
    } finally {
      deleting = null;
    }
  }
</script>

<svelte:head><title>Seasons - Admin - cyex.tv</title></svelte:head>

{#if !allowed}
  <State level={1} role="status" title="Access denied">
    This page requires <code>seasons.manage</code>.
    {#snippet actions()}<a class="ui-btn secondary" href="/admin">Back to admin</a>{/snippet}
  </State>
{:else}
  <Bar title="Seasons" count={L.data ? (rows.length > live ? `${count(live)} active, ${count(rows.length - live)} retired` : `${count(live)} ${live === 1 ? 'season' : 'seasons'}`) : null}>
    {#snippet actions()}<button class="ui-btn primary small" type="button" onclick={() => open(null)}><Icon name="plus" size={15} />New season</button>{/snippet}
  </Bar>

  <LoadGate source={L} label="Loading seasons…">
    {#snippet children()}
      {#if !rows.length}
        <State title="No seasons yet.">A season names when seasonal versions of emotes show, like Christmas or Halloween.
          {#snippet actions()}<button class="ui-btn primary" type="button" onclick={() => open(null)}>New season</button>{/snippet}
        </State>
      {:else}
        <table class="adm-table stack">
          <thead><tr><th>Season</th><th style="width:150px">Every year</th><th>Own dates</th><th style="width:84px">State</th><th style="width:270px"><span class="sr-only">Actions</span></th></tr></thead>
          <tbody>
            {#each rows as s (s.id)}
              <tr data-row class:retired={s.retired}>
                <td class="ell pk"><span class="txt"><span class="nm"><bdi>{clean(s.name)}</bdi></span><span class="sub mono">{s.key}</span></span></td>
                <td class="mono" data-l="Every year">{windowText(s)}</td>
                <td data-l="Own dates">
                  {#if s.years.length}
                    <ul class="years">{#each s.years as y (y.year)}<li class="mono">{y.year}: {dateText(y.startsOn)} to {dateText(y.endsOn)}</li>{/each}</ul>
                  {:else}<span class="dim">{s.moving ? 'None set: it shows in no year yet' : 'None'}</span>{/if}
                </td>
                <td data-l="State"><span class="adm-flags">{#if s.retired}<span>Retired</span>{:else}<span class="ok">Active</span>{/if}</span></td>
                <td class="acts">
                  <button class="ui-btn secondary small" type="button" onclick={() => open(s)} aria-label="Edit {s.name}">Edit</button>
                  <button class="ui-btn ghost small" type="button" disabled={retiring === s.id} onclick={() => retire(s, !s.retired)} aria-label="{s.retired ? 'Bring back' : 'Retire'} {s.name}">{s.retired ? 'Bring back' : 'Retire'}</button>
                  <Confirm small label="Delete" name={clean(s.name)} confirm="Click again: its links go too" busy={deleting === s.id} onconfirm={() => remove(s)} />
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {/snippet}
  </LoadGate>

  <Dialog bind:this={dialog} title={editing ? `Edit ${clean(editing.name)}` : 'New season'} busy={saving} guard={dirty} onsubmit={save}>
    <div>
      <label class="adm-lv">
        <span class="l">Name</span>
        <span class="v"><input class="ui-input" bind:value={name} oninput={onName} maxlength={NAME_MAX} aria-invalid={errors.name ? 'true' : undefined} />{#if errors.name}<span class="ui-error" role="alert">{errors.name}</span>{/if}</span>
      </label>
      <label class="adm-lv">
        <span class="l">Key<small>{creating ? 'Can’t change later' : 'Can’t change'}</small></span>
        <span class="v"><input class="ui-input mono" bind:value={key} oninput={() => (keyEdited = true)} readonly={!creating} maxlength="32" autocapitalize="none" autocomplete="off" spellcheck="false" aria-invalid={errors.key ? 'true' : undefined} />{#if errors.key}<span class="ui-error" role="alert">{errors.key}</span>{/if}</span>
      </label>
      <div class="adm-lv" role="radiogroup" aria-labelledby="kind-l">
        <span class="l" id="kind-l">Dates</span>
        <span class="v">
          <label class="ui-check"><input type="radio" name="kind" checked={!moving} onchange={() => (moving = false)} /> <span>Same days every year</span></label>
          <label class="ui-check"><input type="radio" name="kind" checked={moving} onchange={() => (moving = true)} /> <span>Moving: set each year</span></label>
        </span>
      </div>
      {#if !moving}
        <div class="adm-lv">
          <span class="l" id="days-l">Every year<small>MM-DD, from and to</small></span>
          <span class="v">
            <span class="days">
              <input class="ui-input mono day" bind:value={start} placeholder="MM-DD" inputmode="numeric" maxlength="5" aria-label="Starts on (MM-DD)" aria-invalid={errors.days ? 'true' : undefined} />
              <span class="dim">to</span>
              <input class="ui-input mono day" bind:value={end} placeholder="MM-DD" inputmode="numeric" maxlength="5" aria-label="Ends on (MM-DD)" aria-invalid={errors.days ? 'true' : undefined} />
            </span>
            {#if errors.days}<span class="ui-error" role="alert">{errors.days}</span>{/if}
          </span>
        </div>
      {/if}
    </div>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}

    {#if editing}
      <h3 class="adm-label sect">Own dates for a year</h3>
      <p class="ui-hint">{editing.moving ? 'A moving season shows only in the years with dates here.' : 'Dates here replace the usual days in that year.'} These save at once.</p>
      {#if editing.years.length}
        <ul class="yrows">
          {#each editing.years as y (y.year)}
            <li><span class="mono">{y.year}</span><span class="mono">{dateText(y.startsOn)} to {dateText(y.endsOn)}</span>
              <button class="ui-btn ghost small" type="button" disabled={yearBusy} onclick={() => clearYear(y.year)} aria-label="Clear the {y.year} dates">Clear</button></li>
          {/each}
        </ul>
      {/if}
      <div class="yadd">
        <label><span class="ui-label">Year</span><input class="ui-input mono" inputmode="numeric" maxlength="4" bind:value={yearForm.year} /></label>
        <div class="yf"><label class="ui-label" for="{dateId}-starts">Starts</label><DateInput id="{dateId}-starts" class="ui-input mono" bind:value={yearForm.startsOn} /></div>
        <div class="yf"><label class="ui-label" for="{dateId}-ends">Ends</label><DateInput id="{dateId}-ends" class="ui-input mono" bind:value={yearForm.endsOn} /></div>
        <button class="ui-btn secondary" type="button" disabled={yearBusy} onclick={setYear}>Set dates</button>
      </div>
      {#if yearProblemText}<p class="problem" role="alert">{yearProblemText}</p>{/if}
    {/if}
    {#snippet footer()}
      <button class="ui-btn secondary" type="button" onclick={() => dialog?.close()}>Cancel</button>
      <button class="ui-btn primary" type="submit" disabled={saving}>{saving ? 'Saving…' : editing ? 'Save' : 'Add season'}</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .stack { table-layout: fixed; }
  .pk { font-weight: 600; }
  .txt { display: grid; line-height: 1.25; }
  .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); font-weight: 400; color: var(--dim); }
  .mono { font-family: var(--font-mono); font-variant-numeric: tabular-nums; }
  .dim { color: var(--dim); }
  .retired .nm { color: var(--muted); }
  .years { list-style: none; margin: 0; padding: 0; display: grid; gap: 2px; font-size: var(--t-fine); }
  .acts { text-align: right; white-space: nowrap; }
  .acts .ui-btn + .ui-btn { margin-left: 6px; }
  .sect { padding-top: 12px; border-top: 1px solid var(--border); }
  .ui-hint, .problem { margin: 0; }
  .problem { font-size: var(--t-small); color: var(--red); }
  /* From, "to" and until stay on one line. */
  .days { display: inline-flex; flex: none; align-items: center; gap: 6px; }
  .day { width: 72px; flex: none; }
  .adm-lv .v > .ui-input:not(.day) { flex: 1 1 180px; min-width: 0; }
  .adm-lv .v .ui-error { flex-basis: 100%; }
  .yrows { list-style: none; margin: 0; padding: 0; display: grid; }
  .yrows li { display: flex; align-items: center; gap: 12px; min-height: 36px; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .yrows li button { margin-left: auto; }
  .yadd { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px; }
  .yadd label { display: grid; gap: 4px; }
  .yadd label:first-child .ui-input { width: 80px; }
  @media (max-width: 639.98px) { .acts { text-align: left; } }
  .yadd .yf { display: grid; gap: 4px; }
  .yadd :global(.di.mono) { font-family: var(--font-mono); font-variant-numeric: tabular-nums; }
</style>
