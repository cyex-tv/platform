<script lang="ts">
  // The event's details: title, address, description, claim window (to the minute, in your time zone), banner, claim role and the
  // badges and paints it gives; Publish (draft to live), End (live to ended, holders keep their
  // set) and Delete (only while nobody holds the set). Without events.edit it only reads; Delete needs events.delete.
  import { untrack } from 'svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import DateInput from '$lib/components/DateInput.svelte';
  import { goto } from '$app/navigation';
  import { gql } from '$lib/api';
  import BannerPicker from '$lib/admin/BannerPicker.svelte';
  import { DESCRIPTION_MAX, eventMessage, TITLE_MAX, validSlug, type EventState } from '$lib/admin/events';
  import { zoneLabel } from '$lib/admin/zone';
  import { loadCatalog, type Catalog } from '$lib/cosmetics/store.svelte';
  import { clean, fromLocalInput, iso, toLocalInput } from '$lib/format';
  import type { AdminEventFieldsFragment } from '$lib/gql/graphql';
  import { ALL_ROLES, DELETE_EVENT, UPDATE_EVENT } from '$lib/queries';
  import CosmeticsPick from '$lib/shop/CosmeticsPick.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LeaveGuard from '$lib/tool/LeaveGuard.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { canAny } from '$lib/tool/can-any';
  const dateId = $props.id();

  type Props = { event: AdminEventFieldsFragment; onchange: (e: AdminEventFieldsFragment) => void };
  let { event, onchange }: Props = $props();

  const canManage = canAny('events.manage', 'events.edit');
  const canDelete = canAny('events.manage', 'events.delete');
  // The form starts from the event as loaded; the page remounts it (a key) when the event changes.
  const first = untrack(() => event);
  let title = $state(first.title);
  let slug = $state(first.slug);
  let description = $state(first.description);
  let from = $state(toLocalInput(first.claimFrom));
  let until = $state(toLocalInput(first.claimUntil));
  let bannerId = $state(first.banner?.id ?? '');
  let bannerBusy = $state(false);
  let roleId = $state(first.claimRoleId ?? '');
  let badgeIds = $state(first.badges.map((b) => b.id));
  let paintIds = $state(first.paints.map((p) => p.id));
  let catalog = $state<Catalog | null>(null);
  let roles = $state<{ id: string; name: string }[]>([]);
  let tried = $state(false);
  let busy = $state(false);
  let problem = $state<string | null>(null);
  let gone = $state(false);

  // Unsaved edits: the form against what it started from (Save remounts it from the saved event).
  const sign = () => JSON.stringify([title, slug, description, from, until, bannerId, roleId, badgeIds, paintIds]);
  const started = sign();
  const dirty = $derived(canManage && !gone && sign() !== started);

  $effect(() => {
    void loadCatalog({ unreleased: true }).then((c) => (catalog = c)).catch(() => {});
    if (canManage) void gql(ALL_ROLES, {}).then((r) => (roles = r.roles.map((x) => ({ id: x.id, name: x.name })))).catch(() => {});
  });

  const errors = $derived({
    title: tried && (!title.trim() || title.trim().length > TITLE_MAX) ? 'Enter a title (1 to 64 characters).' : null,
    slug: tried && !validSlug(slug) ? 'Use 1 to 48 lowercase letters, digits and dashes, not starting or ending with a dash.' : null,
    description: description.length > DESCRIPTION_MAX ? 'Up to 1.000 characters.' : null,
    window: from && until && from >= until ? 'The claim must end after it starts.' : null,
  });
  const invalid = $derived(Object.values(errors).some(Boolean));

  async function update(input: Record<string, unknown>, done: string) {
    busy = true;
    problem = null;
    try {
      onchange((await gql(UPDATE_EVENT, { id: event.id, input })).updateEvent);
      notify(done);
    } catch (e) {
      problem = eventMessage(e);
    } finally {
      busy = false;
    }
  }

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (busy || bannerBusy) return;
    tried = true;
    if (invalid || !title.trim() || !validSlug(slug)) return;
    void update(
      {
        title: title.trim(),
        slug,
        description: description.trim(),
        bannerImageId: bannerId,
        claimFrom: fromLocalInput(from) ?? '',
        claimUntil: fromLocalInput(until) ?? '',
        claimRoleId: roleId,
        badgeIds,
        paintIds,
      },
      'Event saved.',
    );
  }

  const setState = (state: EventState, done: string) => update({ state }, done);

  async function remove() {
    busy = true;
    try {
      await gql(DELETE_EVENT, { id: event.id });
      gone = true;
      notify(`${iso(event.title)} deleted.`);
      await goto('/admin/events');
    } catch (e) {
      problem = eventMessage(e);
      fail(e);
    } finally {
      busy = false;
    }
  }
</script>

<LeaveGuard {dirty} what="your changes to this event" />

<form onsubmit={save} novalidate aria-label="Event details">
  <section class="adm-flat" aria-labelledby="ev-d">
    <h2 class="adm-label" id="ev-d">Event</h2>
    <label class="adm-lv">
      <span class="l">Title</span>
      <span class="v"><input class="ui-input" bind:value={title} maxlength={TITLE_MAX} disabled={!canManage} aria-invalid={errors.title ? 'true' : undefined} />{#if errors.title}<span class="ui-error" role="alert">{errors.title}</span>{/if}</span>
    </label>
    <label class="adm-lv">
      <span class="l">Address<small>/events/…</small></span>
      <span class="v"><input class="ui-input mono" bind:value={slug} maxlength="48" autocapitalize="none" autocomplete="off" spellcheck="false" disabled={!canManage} aria-invalid={errors.slug ? 'true' : undefined} />{#if errors.slug}<span class="ui-error" role="alert">{errors.slug}</span>{/if}</span>
    </label>
    <label class="adm-lv top">
      <span class="l">Description<small>Up to 1.000 characters</small></span>
      <span class="v"><textarea class="ui-input" rows="4" bind:value={description} disabled={!canManage} aria-invalid={errors.description ? 'true' : undefined}></textarea>{#if errors.description}<span class="ui-error" role="alert">{errors.description}</span>{/if}</span>
    </label>
  </section>

  <section class="adm-flat" aria-labelledby="ev-c">
    <h2 class="adm-label" id="ev-c">Claim</h2>
    <p class="ui-hint">Times are in {zoneLabel()}. Leave both empty for no claim.</p>
    <div class="adm-lv">
      <label class="l" for="{dateId}-from">Opens<small>Empty: when live</small></label>
      <span class="v"><DateInput id="{dateId}-from" class="ui-input mono" type="datetime-local" bind:value={from} disabled={!canManage} /></span>
    </div>
    <div class="adm-lv">
      <label class="l" for="{dateId}-until">Closes<small>Empty: open-ended</small></label>
      <span class="v"><DateInput id="{dateId}-until" class="ui-input mono" type="datetime-local" bind:value={until} disabled={!canManage} aria-invalid={errors.window ? 'true' : undefined} />{#if errors.window}<span class="ui-error" role="alert">{errors.window}</span>{/if}</span>
    </div>
    <label class="adm-lv">
      <span class="l">Claim role<small>Empty: anyone signed in</small></span>
      <span class="v">
        <select class="ui-input" bind:value={roleId} disabled={!canManage}>
          <option value="">Anyone</option>
          {#if event.claimRoleId && !roles.some((r) => r.id === event.claimRoleId)}<option value={event.claimRoleId}>{clean(event.claimRoleName ?? event.claimRoleId)}</option>{/if}
          {#each roles as r (r.id)}<option value={r.id}>{clean(r.name)}</option>{/each}
        </select>
      </span>
    </label>
  </section>

  <section class="adm-flat" aria-labelledby="ev-b">
    <h2 class="adm-label" id="ev-b">Banner</h2>
    <BannerPicker bind:bannerId bind:busy={bannerBusy} initial={first.banner ?? null} {catalog} disabled={!canManage} />
  </section>

  <section class="adm-flat" aria-labelledby="ev-g">
    <h2 class="adm-label" id="ev-g">Also gives</h2>
    {#if catalog && canManage}
      <CosmeticsPick badges={[...catalog.badges.values()]} paints={[...catalog.paints.values()]} bind:badgeIds bind:paintIds />
    {:else}
      <p class="ui-hint">{[...event.badges.map(badgeName), ...event.paints.map((p) => p.name)].map(clean).join(', ') || 'No badges or paints.'}</p>
    {/if}
  </section>

  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}

  {#if canManage || canDelete}
    <div class="adm-acts row">
      {#if canManage}
        <button class="ui-btn primary" type="submit" disabled={busy || bannerBusy}>Save</button>
        {#if event.state === 'DRAFT'}
          <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => setState('LIVE', 'Event is live.')}>Publish</button>
        {/if}
        {#if event.state === 'LIVE'}
          <Confirm label="End event" confirm="Click again to end the event" {busy} onconfirm={() => setState('ENDED', 'Event ended.')} />
        {/if}
      {/if}
      {#if canDelete}
        {#if event.holderCount === 0}
          <Confirm label="Delete" confirm="Click again to delete the event and its set" {busy} onconfirm={remove} />
        {:else}
          <span class="ui-hint">Can’t be deleted while people hold its set.</span>
        {/if}
      {/if}
    </div>
  {/if}
</form>

<style>
  form { display: grid; }
  .mono { font-family: var(--font-mono); }
  .adm-lv.top { align-items: start; }
  .adm-lv .v .ui-input { flex: 1 1 200px; min-width: 0; }
  .adm-lv .v .ui-error { flex-basis: 100%; }
  textarea.ui-input { resize: vertical; width: 100%; }
  .problem { margin: 0; font-size: var(--t-small); color: var(--red); }
  .ui-hint { margin: 0; }
  .adm-lv .v :global(.di) { flex: 1 1 200px; min-width: 0; }
  .adm-lv .v :global(.di.mono) { font-family: var(--font-mono); }
</style>
