<script lang="ts">
  // Add or edit one step (one column): Who (every subscriber, or from N months with quick picks),
  // What (the cosmetics as removable chips and a picker) and When (draft, now, or at a Berlin
  // time; a live step shows "Live since" and can't go back). The footer says before saving what
  // will happen, counted by SubscriberRewardPreview (asked a moment after the last change).
  import { gql } from '$lib/api';
  import { cosmeticName } from '$lib/cosmetics/site-name.svelte';
  import DateInput from '$lib/components/DateInput.svelte';
  import { tick } from 'svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import type { Catalog } from '$lib/cosmetics/store.svelte';
  import { clean } from '$lib/format';
  import type { SubscriberRewardFieldsFragment } from '$lib/gql/graphql';
  import { CREATE_SUBSCRIBER_REWARD, SUBSCRIBER_REWARD_PREVIEW, UPDATE_SUBSCRIBER_REWARD } from '$lib/queries';
  import CosmeticPicker from './CosmeticPicker.svelte';
  import {
    berlinDate, BERLIN, consequence, lastDay, fromBerlinInput, holders, MAX_MONTHS, monthEndBerlin, NOTE_MAX, QUICK_MONTHS, replaceCandidate, rewardMessage, rewardName, stepLabel, toBerlinInput,
    type Item, type Launch,
  } from '../subscriber-rewards';

  type EndMode = 'MONTH' | 'AT' | 'NONE';

  type Reward = SubscriberRewardFieldsFragment;
  type Props = {
    rewards: Reward[];
    catalog: Catalog | null;
    catalogFailed?: boolean;
    onsaved: (r: Reward, added: boolean) => void;
  };
  let { rewards, catalog, catalogFailed = false, onsaved }: Props = $props();

  let dialog: Dialog;
  let picker: CosmeticPicker;
  let editing = $state<Reward | null>(null);
  let mode = $state<'all' | 'from'>('from');
  let monthsText = $state('');
  let items = $state<Item[]>([]);
  let launch = $state<Launch>('DRAFT');
  let at = $state('');
  let note = $state('');
  let tried = $state(false);
  let saving = $state(false);
  let problem = $state<string | null>(null);
  let initial = '';

  let endMode = $state<EndMode>('MONTH');
  let endAt = $state('');
  let replace = $state(true);

  const snapshot = () => JSON.stringify([mode, monthsText, items, launch, at, note, endMode, endAt, replace]);
  const dirty = $derived(snapshot() !== initial);
  /** A step that gave already (live, or ended after it ran): its launch is settled and can't be changed here. */
  const launched = $derived(!!editing?.launchedAt && (editing.state === 'LIVE' || editing.state === 'ENDED'));
  const live = $derived(editing?.state === 'LIVE');

  // Only steps with no end are one per month count: timed steps of one audience may follow each other.
  const noEnd = $derived(endMode === 'NONE');
  const used = $derived(new Map(rewards.filter((r) => r.id !== editing?.id && !r.endsAt).map((r) => [r.minMonths, r])));
  const blocked = (m: number) => noEnd && used.has(m);
  const months = $derived(mode === 'all' ? 0 : /^\d{1,4}$/.test(monthsText.trim()) ? Number(monthsText.trim()) : NaN);
  const monthsError = $derived.by(() => {
    if (mode === 'all') return blocked(0) ? 'There is an every-subscriber step with no end already. Edit that one, or give this one an end.' : null;
    if (!(months >= 1 && months <= MAX_MONTHS)) return monthsText.trim() || tried ? 'Enter 1 to 1.200 months.' : null;
    return blocked(months) ? `There is a ${stepLabel(months)} step with no end already. Edit that one, or give this one an end.` : null;
  });
  const monthsOk = $derived(mode === 'all' ? !blocked(0) : months >= 1 && months <= MAX_MONTHS && !blocked(months));
  const atIso = $derived(launch === 'AT' ? fromBerlinInput(at) : null);
  const atError = $derived(launch !== 'AT' || launched ? null : !atIso ? (tried || at ? 'Pick a date and a time.' : null) : Date.parse(atIso) <= Date.now() ? 'Pick a time in the future.' : null);

  // ---- Ends ----
  // An end at midnight reads as the last whole day it gives: "until the end of 2026/12/31".
  const endText = $derived.by(() => {
    const d = endIso ? lastDay(endIso) : null;
    return !d ? '' : d.length === 10 ? `Gives until the end of ${d}` : `Gives until ${d}`;
  });
  // When the step starts giving, in ms, or null while that is open (a draft, or a schedule not filled in).
  const startAt = $derived.by(() => {
    if (launched) return Date.parse(editing!.launchedAt!);
    if (launch === 'NOW') return Date.now();
    if (launch === 'AT') return atIso ? Date.parse(atIso) : null;
    return null;
  });
  const endIso = $derived(endMode === 'NONE' ? null : endMode === 'AT' ? fromBerlinInput(endAt) : monthEndBerlin(startAt ?? Date.now()));
  // The end is sent only when it differs from what the step had (omitted keeps it); a new step always sends it.
  const endChanged = $derived.by(() => {
    if (!editing) return true;
    const was = editing.endsAt ?? null;
    if (endMode === 'NONE') return was !== null;
    return !endIso || was === null || Date.parse(endIso) !== Date.parse(was);
  });
  const endError = $derived.by(() => {
    if (endMode === 'NONE' || !endChanged) return null;
    if (!endIso) return tried || endAt ? 'Pick a date and a time.' : null;
    if (Date.parse(endIso) <= Date.now()) return 'Pick a time in the future.';
    if (startAt !== null && Date.parse(endIso) <= startAt) return 'Choose an end time after the start.';
    return null;
  });

  // ---- Replace ----
  // A new (or not yet launched) step that starts while another of the same months is still running can end it.
  const candidate = $derived(!launched && launch !== 'DRAFT' && monthsOk && months >= 0 && startAt !== null ? replaceCandidate(rewards, months, startAt, editing?.id ?? null) : null);
  const itemsError = $derived(tried && !items.length ? 'Pick at least one cosmetic.' : null);
  const noteError = $derived(note.length > NOTE_MAX ? `Up to ${NOTE_MAX} characters.` : null);
  const taken = $derived(holders(rewards, editing?.id ?? null));

  export function start(reward: Reward | null, preset?: number) {
    editing = reward;
    mode = reward ? (reward.minMonths === 0 ? 'all' : 'from') : preset === 0 ? 'all' : 'from';
    monthsText = reward ? (reward.minMonths ? String(reward.minMonths) : '') : preset ? String(preset) : '';
    items = reward ? reward.items.map((i) => ({ kind: i.kind as Item['kind'], id: i.id })) : [];
    launch = reward?.state === 'SCHEDULED' ? 'AT' : 'DRAFT';
    at = reward?.state === 'SCHEDULED' ? toBerlinInput(reward.launchAt) : '';
    // A new step ends at the end of its month; an existing one shows the end it has (none: No end).
    endMode = !reward ? 'MONTH' : reward.endsAt ? 'AT' : 'NONE';
    endAt = reward?.endsAt ? toBerlinInput(reward.endsAt) : '';
    replace = true;
    note = reward?.note ?? '';
    tried = false;
    problem = null;
    initial = snapshot();
    preview = null;
    dialog.open();
    // A new step starts at its months: the cursor goes there, so a number and Enter is nearly all it takes.
    if (!reward) void tick().then(() => monthsInput?.focus());
  }

  // ---- What it will do ----
  let monthsInput = $state<HTMLInputElement>();
  let preview = $state<{ accounts: number; cosmetics: number } | null>(null);
  let seq = 0;
  $effect(() => {
    const ready = dialog?.isOpen() && monthsOk && items.length > 0;
    const m = months;
    const list = items.map((i) => ({ kind: i.kind, id: i.id }));
    preview = null;
    if (!ready) return;
    const mine = ++seq;
    const t = setTimeout(async () => {
      try {
        const r = (await gql(SUBSCRIBER_REWARD_PREVIEW, { minMonths: m, items: list })).subscriberRewardPreview;
        if (mine === seq) preview = r;
      } catch {
        /* the dash stays: saving still works */
      }
    }, 300);
    return () => clearTimeout(t);
  });
  const sentence = $derived(consequence(launch, launched, preview, !items.length));

  // ---- Chips ----
  const lookup = (i: Item) => {
    const held = editing?.items.find((x) => x.kind === i.kind && x.id === i.id);
    return i.kind === 'BADGE'
      ? { name: catalog?.badges.get(i.id)?.name ?? held?.name ?? 'Badge', badge: catalog?.badges.get(i.id) ?? held?.badge ?? null, paint: null }
      : { name: catalog?.paints.get(i.id)?.name ?? held?.name ?? 'Paint', badge: null, paint: catalog?.paints.get(i.id) ?? held?.paint ?? null };
  };
  const drop = (i: Item) => (items = items.filter((x) => !(x.kind === i.kind && x.id === i.id)));

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    if (!monthsOk || monthsError || noteError || atError || endError || !items.length || (launch === 'AT' && !launched && !atIso)) return;
    if (endMode === 'AT' && endChanged && !endIso) return;
    saving = true;
    problem = null;
    try {
      const input = {
        minMonths: months,
        note: note.trim() || null,
        items: items.map((i) => ({ kind: i.kind, id: i.id })),
        ...(launched ? {} : { launch, launchAt: launch === 'AT' ? atIso : null }),
        ...(!endChanged ? {} : endMode === 'NONE' ? { end: 'NONE' as const } : { end: 'AT' as const, endsAt: endIso }),
        ...(candidate && replace ? { replacesId: candidate.id } : {}),
      };
      const done = editing
        ? (await gql(UPDATE_SUBSCRIBER_REWARD, { id: editing.id, input })).updateSubscriberReward
        : (await gql(CREATE_SUBSCRIBER_REWARD, { input })).createSubscriberReward;
      const added = !editing;
      dialog.close();
      onsaved(done, added);
    } catch (err) {
      problem = rewardMessage(err);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:this={dialog} title={editing ? `Edit ${stepLabel(editing.minMonths)}` : 'New step'} wide class="step-dialog" busy={saving} guard={dirty} onsubmit={save}>
  <div class="form">
    <section aria-labelledby="sd-who">
      <h3 class="adm-label" id="sd-who">Who</h3>
      <Segmented label="Who gets it" size="m" value={mode} onchange={(v) => (mode = v)}
        options={[{ value: 'all', label: 'Every subscriber', disabled: blocked(0) }, { value: 'from', label: 'From N months' }]} />
      {#if mode === 'from'}
        <div class="months">
          <label class="mf">
            <span class="sr-only">Months of subscription</span>
            <input class="ui-input adm-num" inputmode="numeric" maxlength="4" placeholder="Months" bind:this={monthsInput} bind:value={monthsText} aria-invalid={monthsError ? 'true' : undefined} aria-describedby={monthsError ? 'sd-months-err' : undefined} />
          </label>
          <div class="picks" role="group" aria-label="Quick picks">
            {#each QUICK_MONTHS as m (m)}
              {@const taken = blocked(m)}
              <button class="ui-btn secondary pick" class:on={months === m} type="button" disabled={taken} aria-pressed={months === m} onclick={() => (monthsText = String(m))}>
                {m}{#if taken}<small>exists</small>{/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}
      {#if monthsError}<p class="ui-error" id="sd-months-err" role="alert">{monthsError}</p>{/if}
      <p class="ui-hint">The first reward unlocks when a subscription starts. Every 30 days of subscription counts as another month. Breaks don’t reset progress.</p>
    </section>

    <section aria-labelledby="sd-what">
      <h3 class="adm-label" id="sd-what">What</h3>
      {#if items.length}
        <ul class="chips" aria-label="Selected cosmetics">
          {#each items as i (i.kind + i.id)}
            {@const c = lookup(i)}
            <li class="chip">
              {#if c.badge}<BadgeIcon badge={c.badge} size={20} />{/if}
              {#if c.paint}<PaintedName name={clean(cosmeticName(c))} paint={c.paint} />{:else}<span class="cn"><bdi>{clean(cosmeticName(c))}</bdi></span>{/if}
              <button class="x" type="button" aria-label="Remove {clean(cosmeticName(c))}" onclick={() => drop(i)}><Icon name="x" size={12} /></button>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="row">
        <button class="ui-btn secondary" type="button" onclick={() => picker.open()}><Icon name="plus" size={14} />Pick cosmetics</button>
        {#if itemsError}<span class="ui-error" role="alert">{itemsError}</span>{/if}
      </div>
    </section>

    <section aria-labelledby="sd-when">
      <h3 class="adm-label" id="sd-when">When</h3>
      {#if launched && editing?.launchedAt}
        {#if live}
          <p class="live">Live since {berlinDate(editing.launchedAt)}. A live step stays live; what you change here is given at the next run.</p>
        {:else}
          <p class="live">Live since {berlinDate(editing.launchedAt)}, now ended. Give it an end in the future to open it again.</p>
        {/if}
      {:else}
        <Segmented label="When it launches" size="m" value={launch} onchange={(v) => (launch = v)}
          options={[{ value: 'DRAFT', label: 'Draft' }, { value: 'NOW', label: 'Launch now' }, { value: 'AT', label: 'Schedule' }]} />
        {#if launch === 'AT'}
          <div class="at">
            <span class="mf">
              <DateInput class="ui-input adm-num" type="datetime-local" bind:value={at} aria-label="Launch date and time" aria-invalid={atError ? 'true' : undefined} aria-describedby={atError ? 'sd-at-err' : undefined} />
            </span>
            <span class="ui-hint">{BERLIN}</span>
          </div>
          {#if atError}<p class="ui-error" id="sd-at-err" role="alert">{atError}</p>{/if}
        {/if}
      {/if}
    </section>

    <section aria-labelledby="sd-ends">
      <h3 class="adm-label" id="sd-ends">Ends</h3>
      <Segmented label="When it ends" size="m" value={endMode} onchange={(v) => (endMode = v)}
        options={[{ value: 'MONTH', label: 'End of this month' }, { value: 'AT', label: 'Custom date and time' }, { value: 'NONE', label: 'No end' }]} />
      {#if endMode === 'AT'}
        <div class="at">
          <span class="mf">
            <DateInput class="ui-input adm-num" type="datetime-local" bind:value={endAt} aria-label="End date and time" aria-invalid={endError ? 'true' : undefined} aria-describedby={endError ? 'sd-end-err' : undefined} />
          </span>
          <span class="ui-hint">{BERLIN}</span>
        </div>
      {:else if endMode === 'MONTH' && endIso}
        <p class="ui-hint ui-num">{endText}, {BERLIN} time.</p>
      {:else if endMode === 'NONE'}
        <p class="ui-hint">The step gives until you end it.</p>
      {/if}
      {#if endError}<p class="ui-error" id="sd-end-err" role="alert">{endError}</p>{/if}
      {#if candidate}
        <label class="ui-check replace">
          <input type="checkbox" bind:checked={replace} />
          <span>End “{rewardName(candidate)}” when this one starts</span>
        </label>
      {/if}
    </section>

    <label class="ui-field">
      <span class="ui-label">Staff note</span>
      <input class="ui-input" bind:value={note} maxlength={NOTE_MAX} aria-invalid={noteError ? 'true' : undefined} />
      {#if noteError}<span class="ui-error" role="alert">{noteError}</span>{/if}
    </label>
    {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  </div>
  {#snippet footer()}
    <p class="says" aria-live="polite">{sentence}</p>
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={saving}>{saving ? 'Saving…' : editing ? 'Save' : 'Create step'}</button>
  {/snippet}
</Dialog>

<CosmeticPicker bind:this={picker} {catalog} failed={catalogFailed} {taken} bind:items />

<style>
  .form { display: grid; gap: 16px; }
  section { display: grid; gap: 8px; min-width: 0; }
  .months, .at { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .mf { display: block; }
  .mf .ui-input { width: 120px; }
  .at .mf :global(.di) { width: auto; min-width: 200px; }
  .picks { display: flex; flex-wrap: wrap; gap: 6px; }
  .pick { gap: 6px; }
  .pick small { font-size: 11px; color: var(--dim); }
  .pick.on { border-color: var(--accent-border); color: var(--accent-text); font-weight: 600; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin: 0; padding: 0; list-style: none; }
  .chip { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; min-height: var(--ctl-s, 32px); padding: 2px 4px 2px 6px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--elevated-2); font-size: var(--t-small); font-weight: 500; min-width: 0; }
  .chip .cn { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .x { position: relative; display: inline-grid; place-items: center; width: 24px; height: 24px; padding: 0; border: 0; border-radius: 50%; background: none; color: var(--muted); cursor: pointer; }
  .x::after { content: ''; position: absolute; inset: -4px; } /* a 32px hit area around the 24px button */
  .x:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
  @media (hover: hover) { .x:hover { background: var(--surface-hover); color: var(--text); } }
  :global(html[data-input='touch']) .x { width: 32px; height: 32px; }
  :global(html[data-input='touch']) .x::after { inset: -6px; }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .replace { justify-self: start; }
  .live { margin: 0; font-size: var(--t-small); color: var(--muted); }
  .ui-hint { margin: 0; }
  /* The dialog's top stays put: a validation line or the Schedule row grows it downwards instead of re-centring it. */
  :global(.ui-dialog.step-dialog) { --pin: clamp(12px, 8vh, 72px); margin-block: var(--pin) auto; max-height: calc(100dvh - var(--pin) - 12px); }
  .says { flex: 1 1 100%; margin: 0; font-size: var(--t-small); color: var(--muted); font-variant-numeric: tabular-nums; }
</style>
