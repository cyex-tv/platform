<script lang="ts">
  // "Edit" on a set's page (ADR 0107): its name, its slots and its tags in one dialog, for whoever
  // may change them. Every personal set keeps its name, and only staff change its slots. The slots
  // go up to what the owner has unlocked: a set at the most grows with them, a smaller one stays.
  //   <EditSetDialog bind:this={dlg} set={…} canName canTags range={range} onsaved={(now) => …} />  dlg.open()
  import { onMount } from 'svelte';
  import { ApiError, gql } from '$lib/api';
  import Dialog from '$lib/components/Dialog.svelte';
  import LimitNote from '$lib/components/LimitNote.svelte';
  import TagInput from '$lib/components/TagInput.svelte';
  import { count } from '$lib/format';
  import type { UpdateSetInput, UpdateSetMutation } from '$lib/gql/graphql';
  import { UPDATE_SET } from '$lib/queries';
  import { cleanTag, TAG_MAX, tagsProblem } from '$lib/rules';
  import { capacityProblem, capacityValue, rangeHint, slotsLine, slotsNote, type CapacityRange } from './capacity';
  import { loadSlotRules, slotRules } from './slots-live.svelte';

  type EditSet = { id: string; name: string; kind: string; capacity: number; capacityOverride?: number | null; used: number; tags: readonly string[] };
  type Props = {
    set: EditSet;
    canName: boolean;
    canTags: boolean;
    /** What the slots may be set to; null when they aren't yours to change. */
    range: CapacityRange | null;
    onsaved: (now: UpdateSetMutation['updateSet']) => void;
  };
  let { set, canName, canTags, range, onsaved }: Props = $props();

  const uid = $props.id();
  let dialog: Dialog;
  let name = $state('');
  let slots = $state('');
  let tags = $state<string[]>([]);
  let tried = $state(false);
  let busy = $state(false);
  let failure = $state('');
  onMount(() => void loadSlotRules());

  export function open() {
    name = set.name;
    slots = String(set.capacity);
    tags = [...set.tags];
    tried = false;
    failure = '';
    dialog.open();
  }

  const nameError = $derived(canName && !name.trim() ? 'Enter a name.' : null);
  const slotsValue = $derived(capacityValue(slots));
  const slotsChanged = $derived(!!range && slotsValue !== set.capacity);
  const slotsError = $derived(range && slotsChanged ? capacityProblem(slots, range) : null);
  const tagError = $derived(canTags ? tagsProblem(tags) : null);
  const nameChanged = $derived(canName && name.trim() !== set.name);
  const tagsChanged = $derived(canTags && [...tags].sort().join(',') !== [...set.tags].sort().join(','));
  const changed = $derived(nameChanged || slotsChanged || tagsChanged);
  const personal = $derived(set.kind === 'PERSONAL');
  const note = $derived(personal ? slotsNote({ used: set.used, capacity: set.capacity, override: set.capacityOverride ?? null }) : null);

  async function send(input: UpdateSetInput) {
    busy = true;
    failure = '';
    try {
      const { updateSet } = await gql(UPDATE_SET, { id: set.id, input });
      dialog.close();
      onsaved(updateSet);
    } catch (err) {
      failure = err instanceof ApiError && err.message ? err.message : 'Couldn’t save the set. Try again.';
    } finally {
      busy = false;
    }
  }

  function save(e: SubmitEvent) {
    e.preventDefault();
    tried = true;
    if (busy || nameError || slotsError || tagError) return;
    if (!changed) return dialog.close();
    void send({
      ...(nameChanged ? { name: name.trim() } : {}),
      ...(slotsChanged && slotsValue != null ? { capacity: slotsValue } : {}),
      ...(tagsChanged ? { tags: $state.snapshot(tags) } : {}),
    });
  }
</script>

<Dialog bind:this={dialog} title="Edit set" {busy} guard={changed} onsubmit={save}>
  {#if canName}
    <label class="ui-field">
      <span class="ui-label">Name</span>
      <input class="ui-input" bind:value={name} maxlength="100" autocomplete="off" disabled={busy}
        aria-invalid={tried && nameError ? 'true' : undefined} aria-describedby={tried && nameError ? `${uid}-name-err` : undefined} />
      {#if tried && nameError}<span class="ui-error" id="{uid}-name-err" role="alert">{nameError}</span>{:else}<LimitNote value={name} max={100} />{/if}
    </label>
  {/if}
  {#if range}
    <div class="ui-field">
      <label class="ui-label" for="{uid}-slots">{personal ? 'Slots (staff override)' : 'Capacity'}</label>
      <div class="row">
        <input id="{uid}-slots" class="ui-input ui-num" inputmode="numeric" autocomplete="off" bind:value={slots} disabled={busy}
          aria-invalid={slotsError ? 'true' : undefined} aria-describedby="{uid}-slots-hint" />
        {#if personal && set.capacityOverride != null}
          <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => void send({ resetCapacity: true })}>Reset</button>
        {:else if !personal}
          <button class="ui-btn secondary" type="button" disabled={busy || slotsValue === range.ownerMax} onclick={() => (slots = String(range.ownerMax))}>Use {count(range.ownerMax)}</button>
        {/if}
      </div>
      <!-- One line for the hint and the problem, so typing doesn't move the form. -->
      <span class="under {slotsError ? 'ui-error' : 'ui-hint'}" id="{uid}-slots-hint" aria-live="polite">{slotsError ?? rangeHint(range, slotRules())}</span>
      {#if range.unlocked != null}<span class="ui-hint">A set at your maximum grows when you unlock more slots. A smaller one stays as it is.</span>{/if}
    </div>
  {:else if personal}
    <div class="ui-field">
      <span class="ui-label">Slots</span>
      <span class="num">{slotsLine(set.used, set.capacity)}</span>
    </div>
  {/if}
  {#if note}<p class="ui-hint">{note}</p>{/if}
  {#if canTags}
    <div class="ui-field">
      <span class="ui-label" aria-hidden="true">Tags</span>
      <TagInput label="Tags" {tags} onchange={(t) => (tags = t)} max={TAG_MAX} clean={cleanTag} placeholder="cats, dance" id="{uid}-tags" disabled={busy} />
      {#if tagError}<span class="ui-error" role="alert">{tagError}</span>{/if}
    </div>
  {/if}
  {#if failure}<p class="ui-error" role="alert">{failure}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy || !changed}>{busy ? 'Saving…' : 'Save'}</button>
  {/snippet}
</Dialog>

<style>
  p { margin: 0; }
  .row { display: flex; align-items: center; gap: 8px; }
  .row input { flex: 1 1 120px; min-width: 0; }
  .row .ui-btn { flex: none; }
  .under { min-height: 2.9em; line-height: 1.45; }
  .num { font-weight: 600; font-variant-numeric: tabular-nums; }
</style>
