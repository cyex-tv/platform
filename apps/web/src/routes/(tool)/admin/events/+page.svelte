<script lang="ts">
  // Admin: events (events.manage, or events.grant to look). A dense table of every event, newest
  // first, filtered by state (draft, live, ended) with the holder and emote counts; a row opens
  // the event. New event (events.manage) makes a draft with an empty event set: title, address
  // (suggested from the title until it is edited), description, a claim window to the minute, a banner picture, an
  // optional claim role, how many emotes the set holds and the badges and paints it gives.
  import { tick } from 'svelte';
  import DateInput from '$lib/components/DateInput.svelte';
  import { goto } from '$app/navigation';
  import { page as route } from '$app/state';
  import { gql } from '$lib/api';
  import BannerPicker from '$lib/admin/BannerPicker.svelte';
  import { DESCRIPTION_MAX, eventMessage, slugify, STATE_LABEL, TITLE_MAX, validSlug, type EventState } from '$lib/admin/events';
  import { zoneLabel } from '$lib/admin/zone';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import { withParam } from '$lib/admin/ui/pick';
  import Icon from '$lib/components/Icon.svelte';
  import State from '$lib/components/State.svelte';
  import { loadCatalog, type Catalog } from '$lib/cosmetics/store.svelte';
  import { clean, count, dateTime, fromLocalInput } from '$lib/format';
  import { ADMIN_EVENTS, ALL_ROLES, CREATE_EVENT } from '$lib/queries';
  import CosmeticsPick from '$lib/shop/CosmeticsPick.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { canAny } from '$lib/tool/can-any';
  const dateId = $props.id();

  const STATES: EventState[] = ['DRAFT', 'LIVE', 'ENDED'];
  const asked = $derived(route.url.searchParams.get('state') ?? '');
  const filter = $derived((STATES as string[]).includes(asked) ? (asked as EventState) : null);
  const canManage = canAny('events.manage', 'events.edit');

  const L = loader(async ({ fetch }) => (await gql(ADMIN_EVENTS, { state: filter }, fetch)).events);
  const tabHref = (s: EventState | null) => withParam(route.url, 'state', s);

  // The new-event form.
  let dialog: Dialog;
  let catalog = $state<Catalog | null>(null);
  let roles = $state<{ id: string; name: string }[]>([]);
  let title = $state('');
  let slug = $state('');
  let slugEdited = $state(false);
  let description = $state('');
  let from = $state('');
  let until = $state('');
  let roleId = $state('');
  let capacity = $state('20');
  let badgeIds = $state<string[]>([]);
  let paintIds = $state<string[]>([]);
  let bannerId = $state('');
  let bannerBusy = $state(false);
  let tried = $state(false);
  let saving = $state(false);
  let problem = $state<string | null>(null);

  const cap = $derived(/^\d{1,3}$/.test(capacity.trim()) ? Number(capacity.trim()) : NaN);
  const errors = $derived({
    title: tried && (!title.trim() || title.trim().length > TITLE_MAX) ? 'Enter a title (1 to 64 characters).' : null,
    slug: tried && !validSlug(slug) ? 'Use 1 to 48 lowercase letters, digits and dashes, not starting or ending with a dash.' : null,
    description: description.length > DESCRIPTION_MAX ? 'Up to 1.000 characters.' : null,
    window: from && until && from >= until ? 'The claim must end after it starts.' : null,
    capacity: tried && !(cap >= 1 && cap <= 100) ? 'Enter between 1 and 100.' : null,
  });
  const invalid = $derived(Object.values(errors).some(Boolean));

  // Anything typed or picked: Escape and a click outside ask before throwing it away.
  const dirty = $derived(!!(title || slug || description || from || until || roleId || bannerId || badgeIds.length || paintIds.length || capacity !== '20'));

  async function make() {
    title = slug = description = from = until = roleId = '';
    slugEdited = false;
    capacity = '20';
    badgeIds = [];
    paintIds = [];
    bannerId = '';
    tried = false;
    problem = null;
    dialog.open();
    // The pickers load when the form opens; the form works without them.
    try {
      const [c, r] = await Promise.all([loadCatalog({ unreleased: true }), gql(ALL_ROLES, {}).then((x) => x.roles).catch(() => [])]);
      catalog = c;
      roles = r.map((x) => ({ id: x.id, name: x.name }));
    } catch {
      /* the pickers stay empty */
    }
  }

  function onTitle() {
    if (!slugEdited) slug = slugify(title);
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving || bannerBusy) return;
    tried = true;
    if (invalid) {
      await tick();
      dialog.element().querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
      return;
    }
    saving = true;
    problem = null;
    try {
      const made = (
        await gql(CREATE_EVENT, {
          input: {
            title: title.trim(),
            slug,
            description: description.trim() || null,
            bannerImageId: bannerId || null,
            claimFrom: fromLocalInput(from),
            claimUntil: fromLocalInput(until),
            claimRoleId: roleId || null,
            capacity: cap,
            badgeIds,
            paintIds,
          },
        })
      ).createEvent;
      dialog.close();
      await goto(`/admin/events/${encodeURIComponent(made.id)}`);
    } catch (err) {
      problem = eventMessage(err);
    } finally {
      saving = false;
    }
  }

  const claimWindow = (e: { claimFrom?: string | null; claimUntil?: string | null }) =>
    e.claimFrom || e.claimUntil ? `${e.claimFrom ? dateTime(e.claimFrom) : 'Live'} to ${e.claimUntil ? dateTime(e.claimUntil) : 'open'}` : 'No claim';
</script>

<svelte:head><title>Events - Admin - cyex.tv</title></svelte:head>

<Bar title="Events" count={L.data ? `${count(L.data.length)} ${L.data.length === 1 ? 'event' : 'events'}` : null}>
  {#snippet tools()}
    <nav class="tabs" aria-label="State">
      {#each [null, ...STATES] as s (s ?? 'all')}
        <a href={tabHref(s)} aria-current={s === filter ? 'page' : undefined} data-sveltekit-noscroll data-sveltekit-keepfocus><span class="tl" data-t={s ? STATE_LABEL[s] : 'All'}>{s ? STATE_LABEL[s] : 'All'}</span></a>
      {/each}
    </nav>
  {/snippet}
  {#snippet actions()}
    {#if canManage}<button class="ui-btn primary small" type="button" onclick={make}><Icon name="plus" size={15} />New event</button>{/if}
  {/snippet}
</Bar>

<LoadGate source={L} label="Loading events…">
  {#snippet children(rows)}
    {#if !rows.length}
      <State title={filter ? `No ${STATE_LABEL[filter].toLowerCase()} events.` : 'No events yet.'}>
        An event gives its holders one emote set, and optionally badges and paints.
        {#snippet actions()}{#if filter}<a class="ui-btn secondary" href={tabHref(null)}>Clear filters</a>{/if}{#if canManage}<button class="ui-btn primary" type="button" onclick={make}>New event</button>{/if}{/snippet}
      </State>
    {:else}
      <table class="adm-table stack">
        <thead>
          <tr><th>Event</th><th style="width:84px">State</th><th class="num" style="width:84px">Holders</th><th class="num" style="width:96px">Emotes</th><th style="width:300px">Claim window</th></tr>
        </thead>
        <tbody>
          {#each rows as e (e.id)}
            <tr data-row>
              <td class="ell pk"><a href="/admin/events/{encodeURIComponent(e.id)}"><span class="txt"><span class="nm"><bdi>{clean(e.title)}</bdi></span><span class="sub mono">/events/{e.slug}</span></span></a></td>
              <td data-l="State"><span class="adm-flags"><span class:ok={e.state === 'LIVE'}>{STATE_LABEL[e.state]}</span></span></td>
              <td class="num" data-l="Holders">{count(e.holderCount)}</td>
              <td class="num" data-l="Emotes">{count(e.set.slotsUsed)} of {count(e.set.capacity)}</td>
              <td class="dim mono" data-l="Claim window">{claimWindow(e)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  {/snippet}
</LoadGate>

<Dialog bind:this={dialog} title="New event" wide busy={saving} guard={dirty} onsubmit={save}>
      <h3 class="adm-label">Event</h3>
      <div>
        <label class="adm-lv">
          <span class="l">Title</span>
          <span class="v"><input class="ui-input" bind:value={title} oninput={onTitle} maxlength={TITLE_MAX} aria-invalid={errors.title ? 'true' : undefined} />{#if errors.title}<span class="ui-error" role="alert">{errors.title}</span>{/if}</span>
        </label>
        <label class="adm-lv">
          <span class="l">Address<small>/events/…</small></span>
          <span class="v"><input class="ui-input mono" bind:value={slug} oninput={() => (slugEdited = true)} maxlength="48" autocapitalize="none" autocomplete="off" spellcheck="false" aria-invalid={errors.slug ? 'true' : undefined} />{#if errors.slug}<span class="ui-error" role="alert">{errors.slug}</span>{/if}</span>
        </label>
        <label class="adm-lv top">
          <span class="l">Description<small>Up to 1.000 characters</small></span>
          <span class="v"><textarea class="ui-input" rows="3" bind:value={description} aria-invalid={errors.description ? 'true' : undefined}></textarea>{#if errors.description}<span class="ui-error" role="alert">{errors.description}</span>{/if}</span>
        </label>
      </div>
      <h3 class="adm-label sect">Claim</h3>
      <p class="ui-hint">Anyone allowed can claim the set from the event page during this window, while the event is live. Times are in {zoneLabel()}. Leave both empty for no claim; staff grants and codes still work.</p>
      <div>
        <div class="adm-lv">
          <label class="l" for="{dateId}-from">Opens<small>Empty: when live</small></label>
          <span class="v"><DateInput id="{dateId}-from" class="ui-input mono" type="datetime-local" bind:value={from} /></span>
        </div>
        <div class="adm-lv">
          <label class="l" for="{dateId}-until">Closes<small>Empty: open-ended</small></label>
          <span class="v"><DateInput id="{dateId}-until" class="ui-input mono" type="datetime-local" bind:value={until} aria-invalid={errors.window ? 'true' : undefined} />{#if errors.window}<span class="ui-error" role="alert">{errors.window}</span>{/if}</span>
        </div>
        <label class="adm-lv">
          <span class="l">Claim role<small>Empty: anyone signed in</small></span>
          <span class="v">
            <select class="ui-input" bind:value={roleId}>
              <option value="">Anyone</option>
              {#each roles as r (r.id)}<option value={r.id}>{clean(r.name)}</option>{/each}
            </select>
          </span>
        </label>
        <label class="adm-lv">
          <span class="l">Set size<small>1 to 100 emotes</small></span>
          <span class="v"><input class="ui-input adm-num" inputmode="numeric" bind:value={capacity} aria-invalid={errors.capacity ? 'true' : undefined} />{#if errors.capacity}<span class="ui-error" role="alert">{errors.capacity}</span>{/if}</span>
        </label>
      </div>
      <h3 class="adm-label sect">Banner</h3>
      <BannerPicker bind:bannerId bind:busy={bannerBusy} {catalog} />
      <h3 class="adm-label sect">Also gives</h3>
      {#if catalog}
        <CosmeticsPick badges={[...catalog.badges.values()]} paints={[...catalog.paints.values()]} bind:badgeIds bind:paintIds />
      {/if}
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={saving || bannerBusy}>{saving ? 'Creating…' : 'Create draft'}</button>
  {/snippet}
</Dialog>

<style>
  .stack { table-layout: fixed; }
  .pk { font-weight: 600; }
  .pk a { color: inherit; text-decoration: none; }
  @media (hover: hover) { .pk a:hover .nm { text-decoration: underline; } }
  .txt { display: grid; line-height: 1.25; }
  .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); font-weight: 400; color: var(--dim); }
  .mono { font-family: var(--font-mono); }
  .tabs { display: flex; gap: 4px; overflow-x: auto; scrollbar-width: none; margin: 0 -10px; }
  .tabs a { flex: none; display: inline-flex; align-items: center; height: 40px; padding: 0 10px; color: var(--muted); font-size: var(--t-ui); font-weight: 500; white-space: nowrap; text-decoration: none; transition: color var(--fast); }
  .tabs a[aria-current='page'] { color: var(--text); font-weight: 700; }
  .tabs a:focus-visible { outline-offset: -2px; }
  .tl { display: inline-grid; }
  .tl::after { content: attr(data-t); font-weight: 700; height: 0; overflow: hidden; visibility: hidden; user-select: none; }
  @media (hover: hover) { .tabs a:hover { color: var(--text); } }
  :global(html[data-input='touch']) .tabs a { height: 44px; }
  .sect { padding-top: 12px; border-top: 1px solid var(--border); }
  .ui-hint { margin: 0; }
  .adm-lv.top { align-items: start; }
  .adm-lv .v .ui-input { flex: 1 1 180px; min-width: 0; }
  .adm-lv .v .ui-error { flex-basis: 100%; }
  textarea.ui-input { resize: vertical; width: 100%; }
  .problem { margin: 0; font-size: var(--t-small); color: var(--red); }
  .adm-lv .v :global(.di) { flex: 1 1 180px; min-width: 0; }
  .adm-lv .v :global(.di.mono) { font-family: var(--font-mono); }
</style>
