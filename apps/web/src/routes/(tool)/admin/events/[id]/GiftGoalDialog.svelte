<script lang="ts">
  // Add or edit one gift goal: how many gifts unlock it (a 1-year gift counts as 12), when counting
  // starts and ends (prefilled from the event's claim window, in your time zone), the badges and
  // paints it gives (the same picker the Subscribers page uses) and a staff note. The footer says
  // what saving will do before it does it.
  import { tick } from 'svelte';
  import { cosmeticName } from '$lib/cosmetics/site-name.svelte';
  import DateInput from '$lib/components/DateInput.svelte';
  import { gql } from '$lib/api';
  import { DEFAULT_DAYS, defaultWindow, goalLabel, goalMessage, goalPhrase, NEEDED_MAX, NOTE_MAX } from '$lib/admin/gift-goals';
  import { zoneLabel } from '$lib/admin/zone';
  import CosmeticPicker from '$lib/admin/subscribers/CosmeticPicker.svelte';
  import { holders, type Item } from '$lib/admin/subscriber-rewards';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import type { Catalog } from '$lib/cosmetics/store.svelte';
  import { clean, fromLocalInput, toLocalInput } from '$lib/format';
  import type { AdminEventFieldsFragment, EventGiftGoalFieldsFragment } from '$lib/gql/graphql';
  import { CREATE_EVENT_GIFT_GOAL, UPDATE_EVENT_GIFT_GOAL } from '$lib/queries';
  const dateId = $props.id();

  type Goal = EventGiftGoalFieldsFragment;
  type Props = {
    event: AdminEventFieldsFragment;
    goals: Goal[];
    catalog: Catalog | null;
    catalogFailed?: boolean;
    onsaved: (g: Goal) => void;
  };
  let { event, goals, catalog, catalogFailed = false, onsaved }: Props = $props();

  const QUICK = [1, 3, 5, 10, 25, 50];
  let dialog: Dialog;
  let picker: CosmeticPicker;
  let editing = $state<Goal | null>(null);
  let neededText = $state('');
  let from = $state('');
  let until = $state('');
  let items = $state<Item[]>([]);
  let note = $state('');
  let tried = $state(false);
  let saving = $state(false);
  let problem = $state<string | null>(null);
  let initial = '';
  let neededInput = $state<HTMLInputElement>();

  const snapshot = () => JSON.stringify([neededText, from, until, items, note]);
  const dirty = $derived(snapshot() !== initial);

  const used = $derived(new Map(goals.filter((g) => g.id !== editing?.id).map((g) => [g.giftsNeeded, g])));
  const needed = $derived(/^\d{1,4}$/.test(neededText.trim()) ? Number(neededText.trim()) : NaN);
  const neededOk = $derived(needed >= 1 && needed <= NEEDED_MAX);
  const neededError = $derived.by(() => {
    if (!neededOk) return neededText.trim() || tried ? 'Enter 1 to 1.000 gifts.' : null;
    return used.has(needed) ? `There is a ${goalLabel(needed)} goal already. Edit that one.` : null;
  });
  const fromIso = $derived(fromLocalInput(from));
  const untilIso = $derived(fromLocalInput(until));
  const windowError = $derived(!fromIso || !untilIso ? (tried ? 'Set when counting starts and ends.' : null) : Date.parse(untilIso) <= Date.parse(fromIso) ? 'Counting must end after it starts.' : null);
  const itemsError = $derived(tried && !items.length ? 'Pick at least one cosmetic.' : null);
  const noteError = $derived(note.length > NOTE_MAX ? `Up to ${NOTE_MAX} characters.` : null);
  const taken = $derived(holders(goals.map((g) => ({ id: g.id, minMonths: g.giftsNeeded, items: g.items.map((i) => ({ kind: i.kind as Item['kind'], id: i.id })) })), editing?.id ?? null));
  const claimWindow = $derived(!!(event.claimFrom || event.claimUntil));

  export function start(goal: Goal | null) {
    editing = goal;
    const w = defaultWindow(event.claimFrom ?? null, event.claimUntil ?? null);
    neededText = goal ? String(goal.giftsNeeded) : '';
    from = toLocalInput(goal ? goal.countsFrom : w.from);
    until = toLocalInput(goal ? goal.countsUntil : w.until);
    items = goal ? goal.items.map((i) => ({ kind: i.kind as Item['kind'], id: i.id })) : [];
    note = goal?.note ?? '';
    tried = false;
    problem = null;
    initial = snapshot();
    dialog.open();
    if (!goal) void tick().then(() => neededInput?.focus());
  }

  const lookup = (i: Item) => {
    const held = editing?.items.find((x) => x.kind === i.kind && x.id === i.id);
    return i.kind === 'BADGE'
      ? { name: catalog?.badges.get(i.id)?.name ?? held?.name ?? 'Badge', badge: catalog?.badges.get(i.id) ?? held?.badge ?? null, paint: null }
      : { name: catalog?.paints.get(i.id)?.name ?? held?.name ?? 'Paint', badge: null, paint: catalog?.paints.get(i.id) ?? held?.paint ?? null };
  };
  const drop = (i: Item) => (items = items.filter((x) => !(x.kind === i.kind && x.id === i.id)));
  const useClaim = () => {
    const w = defaultWindow(event.claimFrom ?? null, event.claimUntil ?? null);
    from = toLocalInput(w.from);
    until = toLocalInput(w.until);
  };

  const sentence = $derived.by(() => {
    if (!neededOk) return 'Everyone who gifts this many inside the window gets what you pick.';
    return editing
      ? `Saving counts everyone’s gifts again. A goal made harder takes back what only it gave.`
      : `Everyone who already gifted ${goalLabel(needed)} inside the window gets it when you save.`;
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    if (!neededOk || neededError || windowError || noteError || !items.length || !fromIso || !untilIso) return;
    saving = true;
    problem = null;
    try {
      const input = {
        giftsNeeded: needed,
        countsFrom: fromIso,
        countsUntil: untilIso,
        note: note.trim() || null,
        items: items.map((i) => ({ kind: i.kind, id: i.id })),
      };
      const done = editing
        ? (await gql(UPDATE_EVENT_GIFT_GOAL, { id: editing.id, input })).updateEventGiftGoal
        : (await gql(CREATE_EVENT_GIFT_GOAL, { eventId: event.id, input })).createEventGiftGoal;
      dialog.close();
      onsaved(done);
    } catch (err) {
      problem = goalMessage(err);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:this={dialog} class="gg-dialog" title={editing ? `Edit ${goalPhrase(editing.giftsNeeded)}` : 'New gift goal'} wide busy={saving} guard={dirty} onsubmit={save}>
  <div class="form">
    <section aria-labelledby="gg-n">
      <h3 class="adm-label" id="gg-n">Gifts needed</h3>
      <div class="row">
        <label class="mf">
          <span class="sr-only">Gifts needed</span>
          <input class="ui-input adm-num" inputmode="numeric" maxlength="4" placeholder="Gifts" bind:this={neededInput} bind:value={neededText} aria-invalid={neededError ? 'true' : undefined} aria-describedby={neededError ? 'gg-n-err' : undefined} />
        </label>
        <div class="picks" role="group" aria-label="Quick picks">
          {#each QUICK as q (q)}
            {@const gone = used.has(q)}
            <button class="ui-btn secondary pick" class:on={needed === q} type="button" disabled={gone} aria-pressed={needed === q} onclick={() => (neededText = String(q))}>
              {q}{#if gone}<small>exists</small>{/if}
            </button>
          {/each}
        </div>
      </div>
      {#if neededError}<p class="ui-error" id="gg-n-err" role="alert">{neededError}</p>{/if}
      <p class="ui-hint">One gift is one month. A 1-year gift counts as 12, and anonymous gifts count too.</p>
    </section>

    <section aria-labelledby="gg-w">
      <h3 class="adm-label" id="gg-w">Counting window</h3>
      <div class="row">
        <div class="mf"><label class="ui-label" for="{dateId}-from">From</label><DateInput id="{dateId}-from" class="ui-input adm-num" type="datetime-local" bind:value={from} aria-invalid={windowError ? 'true' : undefined} /></div>
        <div class="mf"><label class="ui-label" for="{dateId}-until">Until</label><DateInput id="{dateId}-until" class="ui-input adm-num" type="datetime-local" bind:value={until} aria-invalid={windowError ? 'true' : undefined} aria-describedby={windowError ? 'gg-w-err' : undefined} /></div>
      </div>
      {#if windowError}<p class="ui-error" id="gg-w-err" role="alert">{windowError}</p>{/if}
      <p class="ui-hint">
        Gifts paid inside this window count. Times are in {zoneLabel()}.
        {#if claimWindow}<button class="link" type="button" onclick={useClaim}>Use the claim window</button>{:else}No claim window is set; it starts now and runs {DEFAULT_DAYS} days.{/if}
      </p>
    </section>

    <section aria-labelledby="gg-c">
      <h3 class="adm-label" id="gg-c">What it gives</h3>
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
        <button class="ui-btn secondary small" type="button" onclick={() => picker.open()}><Icon name="plus" size={14} />Pick cosmetics</button>
        {#if itemsError}<span class="ui-error" role="alert">{itemsError}</span>{/if}
      </div>
    </section>

    <label class="ui-field">
      <span class="ui-label">Staff note</span>
      <input class="ui-input" bind:value={note} maxlength={NOTE_MAX + 20} aria-invalid={noteError ? 'true' : undefined} />
      {#if noteError}<span class="ui-error" role="alert">{noteError}</span>{/if}
    </label>
    {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  </div>
  {#snippet footer()}
    <p class="says" aria-live="polite">{sentence}</p>
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={saving}>{saving ? 'Saving…' : editing ? 'Save' : 'Create goal'}</button>
  {/snippet}
</Dialog>

<CosmeticPicker bind:this={picker} {catalog} failed={catalogFailed} {taken} bind:items phrase={goalPhrase} />

<style>
  /* Pinned by its top edge: a validation line appearing grows the dialog downwards instead of
     re-centring it, so nothing under the pointer moves. */
  :global(.ui-dialog.gg-dialog) { --gg-top: clamp(12px, 8dvh, 72px); margin-block: var(--gg-top) auto; max-height: calc(100dvh - var(--gg-top) - 12px); }
  .form { display: grid; gap: 16px; }
  section { display: grid; gap: 8px; min-width: 0; }
  .row { display: flex; flex-wrap: wrap; align-items: end; gap: 8px 12px; }
  .mf { display: grid; gap: 4px; }
  .mf .ui-input { width: 120px; }
  .mf :global(.di) { width: auto; min-width: 200px; }
  .picks { display: flex; flex-wrap: wrap; gap: 6px; }
  .pick { gap: 6px; }
  .pick small { font-size: 11px; color: var(--dim); }
  .pick.on { border-color: var(--accent-border); color: var(--accent-text); font-weight: 600; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin: 0; padding: 0; list-style: none; }
  .chip { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; min-height: var(--ctl-s, 32px); padding: 2px 4px 2px 6px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--elevated-2); font-size: var(--t-small); font-weight: 500; min-width: 0; }
  .chip .cn { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .x { display: inline-grid; place-items: center; width: 22px; height: 22px; padding: 0; border: 0; border-radius: 50%; background: none; color: var(--muted); cursor: pointer; }
  .x:focus-visible, .link:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
  @media (hover: hover) { .x:hover { background: var(--surface-hover); color: var(--text); } }
  :global(html[data-input='touch']) .x { width: 32px; height: 32px; }
  .link { padding: 0; border: 0; background: none; color: var(--accent-text); font: inherit; cursor: pointer; text-decoration: underline; }
  .ui-hint { margin: 0; }
  .says { flex: 1 1 100%; margin: 0; font-size: var(--t-small); color: var(--muted); }
</style>
