<script lang="ts">
  // A channel set's themes (ADR 0063), the Themes tab of its editor: the looks the set can show
  // (its normal emotes, one theme per season, themes of the owner's own) as a list to pick from,
  // and beside it the picked theme: show it or go back, follow its season's dates, and what it
  // shows for each emote. A row's options are the normal emote, its approved versions and an emote
  // picked by hand; the picked one is filled. `onchange` runs when the set's emotes changed.
  import { untrack } from 'svelte';
  import { ApiError, gql } from '$lib/api';
  import Dialog from '$lib/components/Dialog.svelte';
  import EmotePicker, { type PickedEmote } from '$lib/components/EmotePicker.svelte';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import State from '$lib/components/State.svelte';
  import { seasonDates, type Season } from '$lib/components/emote/seasonal.svelte';
  import { serverMessage } from '$lib/components/problem';
  import { browserZone } from '$lib/channels/schedules';
  import { ready, size } from '$lib/emote';
  import { clean, count } from '$lib/format';
  import type { SetThemeSlotsQuery, SetThemesFieldsFragment } from '$lib/gql/graphql';
  import { CREATE_SET_THEME, DELETE_SET_THEME, PICK_SET_THEME_VERSION, SEASONS, SET_THEMES, SET_THEME_SLOTS, SWITCH_SET_THEME, UPDATE_SET_THEME } from '$lib/queries';
  import Confirm from './Confirm.svelte';
  import { fail, notify } from './notices.svelte';
  import { lookLine, options, themeDate } from './set-themes';

  type Slot = SetThemeSlotsQuery['setThemeSlots'][number];
  let { setId, names, onchange }: {
    setId: string;
    /** The names in the set, for "Change another emote". */
    names: string[];
    onchange: () => Promise<void>;
  } = $props();
  const uid = $props.id();

  let data = $state<SetThemesFieldsFragment | null>(null);
  let failed = $state(false);
  let busy = $state(false);
  /** The look on the right: a theme's ID, '' for the normal emotes. */
  let picked = $state('');
  let slots = $state<{ of: string; list: Slot[] | null; failed: boolean }>({ of: '', list: null, failed: false });
  let untilEnd = $state(true);

  const theme = $derived(data?.themes.find((t) => t.id === picked) ?? null);
  const on = $derived((data?.activeId ?? '') === picked);

  async function load() {
    failed = false;
    try {
      data = (await gql(SET_THEMES, { setId })).setThemes;
      if (!data.themes.some((t) => t.id === picked)) picked = data.activeId ?? '';
    } catch {
      failed = true;
    }
  }
  async function loadSlots(of: string) {
    if (slots.of !== of) slots = { of, list: null, failed: false };
    if (!of) return;
    try {
      const list = (await gql(SET_THEME_SLOTS, { themeId: of })).setThemeSlots;
      if (picked === of) slots = { of, list, failed: false };
    } catch {
      if (picked === of) slots = { of, list: null, failed: true };
    }
  }
  $effect(() => {
    void setId;
    untrack(load);
  });
  $effect(() => {
    const of = picked;
    untrack(() => loadSlots(of));
  });

  /** Runs one change; false when it was refused (a notice says why). */
  async function act(run: () => Promise<SetThemesFieldsFragment>, done?: string): Promise<boolean> {
    if (busy) return false;
    busy = true;
    try {
      const before = data?.activeId ?? null;
      data = await run();
      if (done) notify(done);
      if ((data.activeId ?? null) !== before) await onchange();
      return true;
    } catch (err) {
      fail(err);
      return false;
    } finally {
      busy = false;
    }
  }

  const show = (id: string | null) =>
    act(
      async () => (await gql(SWITCH_SET_THEME, { setId, themeId: id, untilSeasonEnds: !!id && !!theme?.runningUntil && untilEnd })).switchSetTheme,
      id ? `${clean(theme?.name ?? '')} is on.` : 'Your normal emotes are back.',
    );
  /** Whether it ends with its season: kept for when it is shown, saved at once while it is on. */
  async function ending(until: boolean) {
    if (!on) untilEnd = until;
    else await act(async () => (await gql(SWITCH_SET_THEME, { setId, themeId: picked, untilSeasonEnds: until })).switchSetTheme);
  }
  const follow = (automatic: boolean) =>
    act(async () => (await gql(UPDATE_SET_THEME, { id: picked, automatic, timeZone: browserZone() })).updateSetTheme);
  async function remove() {
    const id = picked;
    if (await act(async () => (await gql(DELETE_SET_THEME, { id })).deleteSetTheme, 'Theme deleted.')) picked = data?.activeId ?? '';
  }

  async function pick(slot: Slot, emote: Slot['emote'] | null) {
    const id = picked;
    const ok = await act(async () => (await gql(PICK_SET_THEME_VERSION, { themeId: id, name: slot.name, emoteId: emote?.id ?? null })).pickSetThemeVersion);
    if (!ok) return;
    // The row stays where it is, also when nothing is left to change in it.
    if (slots.of === id) slots.list = slots.list?.map((s) => (s.name === slot.name ? { ...s, version: emote } : s)) ?? null;
    if (data?.activeId === id) await onchange();
  }

  // ---- Add theme ----
  let addDlg: Dialog;
  let seasons = $state<Season[]>([]);
  let kind = $state('');
  let name = $state('');
  let problem = $state('');
  const free = $derived(seasons.filter((s) => !data?.themes.some((t) => t.season?.id === s.id)));
  async function openAdd() {
    if (busy) return;
    problem = '';
    name = '';
    try {
      seasons = (await gql(SEASONS, { includeRetired: false })).seasons;
    } catch {
      seasons = []; // a theme of your own still works
    }
    kind = free[0]?.key ?? '';
    addDlg.open();
  }
  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    problem = !kind && !name.trim() ? 'Enter a name.' : '';
    if (problem) return;
    busy = true;
    try {
      const had = new Set(data?.themes.map((t) => t.id));
      data = (await gql(CREATE_SET_THEME, { setId, season: kind || null, name: kind ? null : name.trim() })).createSetTheme;
      picked = data.themes.find((t) => !had.has(t.id))?.id ?? picked;
      addDlg.close();
      notify('Theme added. It’s off until you show it.');
    } catch (err) {
      problem = err instanceof ApiError ? err.message : serverMessage();
    } finally {
      busy = false;
    }
  }

  // ---- Change another emote ----
  let otherDlg: Dialog;
  let slotName = $state('');
  let version = $state<PickedEmote | null>(null);
  let otherProblem = $state('');
  function openOther(slot = '') {
    slotName = slot;
    version = null;
    otherProblem = '';
    otherDlg.open();
  }
  async function saveOther(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    const want = slotName.trim();
    otherProblem = !names.includes(want) ? 'Pick a name that is in this set.' : !version ? 'Pick the emote to show.' : '';
    if (otherProblem || !version) return;
    const id = picked;
    busy = true;
    try {
      data = (await gql(PICK_SET_THEME_VERSION, { themeId: id, name: want, emoteId: version.id })).pickSetThemeVersion;
      otherDlg.close();
      await loadSlots(id);
      if (data.activeId === id) await onchange();
    } catch (err) {
      otherProblem = err instanceof ApiError ? err.message : serverMessage();
    } finally {
      busy = false;
    }
  }

  /** The width of a 28 px high picture. */
  function shown(e: Slot['emote']) {
    const s = size(e);
    return Math.min(56, Math.round((28 * s.width) / s.height));
  }
</script>

{#if data === null}
  <div class="wait">
    {#if failed}<State kind="error" title="Themes couldn’t load" /><button class="ui-btn secondary" type="button" onclick={load}>Try again</button>
    {:else}<State kind="loading" title="Loading themes…" />{/if}
  </div>
{:else}
  <p class="lead">Show other versions of your emotes for a season or an event, and switch back whenever you like. The names in chat stay the same.</p>
  <div class="cols">
    <div class="looks" role="group" aria-label="Looks">
      {#each [null, ...data.themes] as t (t?.id ?? '')}
        <button class="look" type="button" aria-pressed={picked === (t?.id ?? '')} onclick={() => (picked = t?.id ?? '')}>
          <span class="nm"><bdi>{t ? clean(t.name) : 'Normal emotes'}</bdi></span>
          {#if (data.activeId ?? null) === (t?.id ?? null)}<span class="on">On</span>{/if}
          <span class="sub">{lookLine(t)}</span>
        </button>
      {/each}
      <button class="ui-btn secondary" type="button" disabled={busy} onclick={openAdd}>Add theme</button>
    </div>

    <section class="detail" aria-labelledby="{uid}-h">
      <div class="head">
        <h2 id="{uid}-h"><bdi>{theme ? clean(theme.name) : 'Normal emotes'}</bdi></h2>
        {#if !on}
          <button class="ui-btn primary" type="button" disabled={busy} onclick={() => show(picked || null)}>{theme ? 'Show this theme' : 'Show normal emotes'}</button>
        {:else if theme}
          <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => show(null)}>Back to normal</button>
        {/if}
      </div>
      <p class="hint state" role="status">
        {#if !on}Off.{:else if theme && data.endsWithSeason && theme.runningUntil}On until {themeDate(theme.runningUntil)}, then your normal emotes come back.{:else if theme}On until you switch back.{:else}On.{/if}
      </p>

      {#if theme}
        {#if theme.season}
          {@const dates = seasonDates(theme.season)}
          {#if theme.runningUntil}
            <label class="ui-check"><input type="checkbox" checked={on ? data.endsWithSeason : untilEnd} disabled={busy}
              onchange={async (e) => { const box = e.currentTarget; await ending(box.checked); box.checked = on ? !!data?.endsWithSeason : untilEnd; }} />Switch back when the season ends ({themeDate(theme.runningUntil)})</label>
          {/if}
          <label class="ui-check"><input class="ui-switch" type="checkbox" role="switch" checked={theme.automatic} disabled={busy}
            onchange={async (e) => { const box = e.currentTarget; await follow(box.checked); box.checked = !!theme?.automatic; }} />Switch on and off with the season</label>
          <p class="hint">{dates ? `${clean(theme.season.name)}: ${dates}. ` : ''}Dates follow {(theme.automatic ? theme.timeZone : browserZone()).replace(/_/g, ' ')}.</p>
        {/if}

        <div class="head sub-head">
          <h3>Emotes</h3>
          <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => openOther()}>Change an emote</button>
        </div>
        {#if slots.failed}
          <p class="hint">The emotes couldn’t load. <button class="link" type="button" onclick={() => loadSlots(picked)}>Try again</button></p>
        {:else if !slots.list}
          <p class="hint">Loading emotes…</p>
        {:else}
          <ul class="slots">
            {#each slots.list as s (s.name)}
              <li>
                <bdi class="slot">{clean(s.name)}</bdi>
                <span class="opts" role="group" aria-label="Emote for {clean(s.name)}">
                  {#each options(s) as o (o.emote.id)}
                    <button class="opt" type="button" aria-pressed={o.on} disabled={busy} title={o.normal ? 'Normal emote' : clean(o.emote.name)}
                      aria-label={o.normal ? 'Normal emote' : clean(o.emote.name)} onclick={() => !o.on && pick(s, o.normal ? null : o.emote)}>
                      {#if ready(o.emote)}<EmotePicture emote={o.emote} shown={shown(o.emote)} />{/if}
                    </button>
                  {/each}
                  <button class="ui-btn secondary small" type="button" disabled={busy} aria-label="Pick another emote for {clean(s.name)}" onclick={() => openOther(s.name)}>Other</button>
                </span>
              </li>
            {:else}
              <li class="hint">{theme.season ? 'None of this set’s emotes has an approved version for this season yet.' : 'This theme doesn’t change any emote yet.'} Pick one yourself with Change an emote.</li>
            {/each}
          </ul>
        {/if}
        <div class="del"><Confirm label="Delete theme" confirm="Click again to delete" {busy} onconfirm={remove} /></div>
      {:else}
        <p class="hint">The {count(names.length)} {names.length === 1 ? 'emote' : 'emotes'} you added to this set. Edit them in the Emotes tab.</p>
      {/if}
    </section>
  </div>
{/if}

<Dialog bind:this={addDlg} title="Add theme" {busy} guard={!!name.trim()} onsubmit={create}>
  <div class="form">
    <label class="field"><span class="ui-label">Theme</span>
      <select class="ui-input" bind:value={kind}>
        {#each free as s (s.id)}<option value={s.key}>{clean(s.name)}</option>{/each}
        <option value="">Your own</option>
      </select>
    </label>
    <label class="field"><span class="ui-label">Name</span>
      <input class="ui-input" bind:value={name} maxlength="50" disabled={!!kind} placeholder={kind ? 'Named after the season' : 'Subathon'} />
    </label>
    <p class="hint">{kind ? 'Starts with the approved versions of the emotes in this set. You can change each one.' : 'Starts empty. You pick which emotes it changes.'}</p>
    {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  </div>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => addDlg.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy}>Add theme</button>
  {/snippet}
</Dialog>

<Dialog bind:this={otherDlg} title="Change an emote" {busy} guard={!!version} onsubmit={saveOther}>
  <div class="form">
    <label class="field"><span class="ui-label">Emote in this set</span>
      <input class="ui-input" bind:value={slotName} list="{uid}-names" autocomplete="off" autocapitalize="none" spellcheck="false" />
    </label>
    <datalist id="{uid}-names">{#each names as n (n)}<option value={n}></option>{/each}</datalist>
    <EmotePicker bind:value={version} label="Show instead" />
    {#if otherProblem}<p class="ui-error" role="alert">{otherProblem}</p>{/if}
  </div>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => otherDlg.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy}>Save</button>
  {/snippet}
</Dialog>

<style>
  .wait { display: grid; justify-items: center; gap: 12px; padding: 32px 0; }
  .lead { margin: 14px 0; max-width: 70ch; font-size: var(--t-small); color: var(--muted); }
  .cols { display: grid; grid-template-columns: minmax(200px, 260px) minmax(0, 1fr); gap: 24px; align-items: start; }
  .looks { display: grid; grid-template-columns: minmax(0, 1fr); gap: 4px; min-width: 0; }
  .looks .ui-btn { margin-top: 6px; }
  .look { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 0 8px; padding: 8px 10px; border: 0; border-radius: var(--radius-btn); background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; }
  .look[aria-pressed='true'] { background: var(--accent-dim); color: var(--accent-text); }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-small); font-weight: 600; }
  .on { font-size: var(--t-fine); font-weight: 600; }
  .sub { grid-column: 1 / -1; font-size: var(--t-fine); color: var(--muted); }
  .look[aria-pressed='true'] .sub { color: inherit; }
  .detail { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; min-width: 0; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px 14px; min-height: 36px; }
  .head h2, .head h3 { min-width: 0; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-body); font-weight: 600; }
  .head h3 { font-size: var(--t-small); }
  .head .ui-btn { flex: none; }
  .sub-head { margin-top: 8px; }
  .hint { margin: 0; font-size: var(--t-small); color: var(--muted); overflow-wrap: anywhere; }
  .link { padding: 0; border: 0; background: none; font: inherit; color: var(--text); text-decoration: underline; text-underline-offset: 3px; cursor: pointer; }
  .slots { margin: 0; padding: 0; list-style: none; }
  .slots li { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 14px; min-height: 48px; padding: 5px 0; border-top: 1px solid var(--border); }
  .slot { flex: 1 1 140px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-small); font-weight: 600; }
  .opts { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
  .opt { display: inline-grid; place-items: center; min-width: 40px; height: 36px; padding: 0 5px; border: 0; border-radius: var(--radius-btn); background: none; cursor: pointer; }
  .opt :global(img) { display: block; height: 28px; width: auto; max-width: 56px; object-fit: contain; }
  .opt[aria-pressed='true'] { background: var(--accent-dim); }
  .opts .ui-btn { margin-left: 4px; }
  .del { margin-top: 8px; }
  .form { display: grid; gap: 14px; width: 100%; min-width: 0; }
  .field { display: grid; gap: 6px; min-width: 0; }
  @media (hover: hover) { .look:not([aria-pressed='true']):hover, .opt:not([aria-pressed='true']):hover { background: var(--row-hover); } }
  :global(html[data-input='touch']) .opt { min-width: 44px; height: 44px; }
  @media (max-width: 899.98px) { .cols { grid-template-columns: minmax(0, 1fr); } }
  /* Two lines on a phone, so switching a theme moves nothing. */
  @media (max-width: 479.98px) { .state { min-height: 2lh; } }
  @media (forced-colors: active) { .look[aria-pressed='true'], .opt[aria-pressed='true'] { background: Highlight; color: HighlightText; } }
</style>
