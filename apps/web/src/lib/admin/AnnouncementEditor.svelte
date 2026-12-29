<script lang="ts">
  // The announcement form in the inspector: types (banner, pop-up, inbox), kind, line, link, emote or badge, start and end, with
  // a live preview of the bar on top. For a new one (row null) or a change; saving hands back to
  // the page. Every field keeps its check (one line of 1 to 200 characters, a safe link, an emote
  // link or ID, an end in the future and after the start).
  import { tick, untrack } from 'svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import DateInput from '$lib/components/DateInput.svelte';
  import { gql } from '$lib/api';
  import { zoneLabel } from '$lib/admin/zone';
  import Segmented from '$lib/components/Segmented.svelte';
  import type { Catalog } from '$lib/cosmetics/store.svelte';
  import { clean, fromLocalInput, toLocalInput } from '$lib/format';
  import type { AnnouncementFieldsFragment, AnnouncementKind, AnnouncementType } from '$lib/gql/graphql';
  import { CREATE_ANNOUNCEMENT, UPDATE_ANNOUNCEMENT } from '$lib/queries';
  import { KIND, TYPES, TYPE_ORDER, emoteIdFrom, safeLink } from '$lib/shell/announcement';
  import { staffMessage } from '$lib/shop/shop';
  import AnnouncementPreview from './AnnouncementPreview.svelte';
  const dateId = $props.id();

  type Row = AnnouncementFieldsFragment;
  type Props = { row: Row | null; catalog: Catalog | null; onsaved: (changed: boolean) => void };
  let { row, catalog, onsaved }: Props = $props();

  const TEXT_MAX = 200;
  const TITLE_MAX = 80;
  const DETAILS_MAX = 1000;
  const KINDS = (['INFO', 'MAINTENANCE', 'CAMPAIGN'] as const).map((k) => ({ value: k, label: KIND[k].label, icon: KIND[k].icon }));
  const HINT: Record<AnnouncementKind, string> = {
    INFO: 'News, tips, or product updates.',
    MAINTENANCE: 'Planned downtime or active service issues.',
    CAMPAIGN: 'Events or sales. Optionally add an emote or badge beside the message.',
  };

  // The form starts from the row once; the page keys this component on the row's id.
  const start = untrack(() => row);
  let kind = $state<AnnouncementKind>(start?.kind ?? 'INFO');
  let types = $state<AnnouncementType[]>(start?.types?.length ? [...start.types] : ['BANNER']);
  let title = $state(start?.title ?? '');
  let details = $state(start?.details ?? '');
  let text = $state(start?.text ?? '');
  let linkUrl = $state(start?.linkUrl ?? '');
  let linkLabel = $state(start?.linkLabel ?? '');
  let emote = $state(start?.emote?.id ?? '');
  let badgeId = $state(start?.badgeId ?? '');
  let starts = $state(start?.startsAt ? toLocalInput(start.startsAt) : '');
  let ends = $state(start?.endsAt ? toLocalInput(start.endsAt) : '');
  let tried = $state(false);
  let saving = $state(false);
  let problem = $state<string | null>(null);
  let form: HTMLFormElement;

  const needsTitle = $derived(types.includes('POPUP') || types.includes('INBOX'));
  function toggle(t: AnnouncementType) {
    types = types.includes(t) ? types.filter((x) => x !== t) : TYPE_ORDER.filter((x) => x === t || types.includes(x));
  }

  const errors = $derived({
    types: tried && !types.length ? 'Choose at least one type.' : null,
    title: tried && needsTitle && (!title.trim() || [...title.trim()].length > TITLE_MAX) ? `Enter 1 to ${TITLE_MAX} characters.` : null,
    details: tried && [...details.trim()].length > DETAILS_MAX ? `Use up to ${DETAILS_MAX} characters.` : null,
    text: tried && (!text.trim() || [...text.trim()].length > TEXT_MAX) ? `Enter 1 to ${TEXT_MAX} characters.` : null,
    link: tried && linkUrl.trim() && !safeLink(linkUrl) ? 'Use an https:// URL or a cyex.tv path like /shop.' : null,
    label: tried && linkLabel.trim() && !linkUrl.trim() ? 'Add a link for these words, or leave them empty.' : null,
    emote: tried && emote.trim() && !emoteIdFrom(emote) ? 'Enter a valid emote link or ID.' : null,
    ends:
      tried && ends && Date.parse(ends) <= Date.now()
        ? 'Choose a future time, or leave empty.'
        : tried && ends && starts && Date.parse(ends) <= Date.parse(starts)
          ? 'Choose an end time after the start.'
          : null,
  });
  const invalid = $derived(Object.values(errors).some(Boolean));

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    if (invalid) {
      await tick();
      form.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
      return;
    }
    saving = true;
    problem = null;
    const input = {
      kind,
      types,
      title: needsTitle ? title.trim() || null : null,
      details: needsTitle ? details.trim() || null : null,
      text: text.trim(),
      linkUrl: linkUrl.trim() || null,
      linkLabel: linkLabel.trim() || null,
      emoteId: emoteIdFrom(emote),
      badgeId: badgeId || null,
      startsAt: fromLocalInput(starts),
      endsAt: fromLocalInput(ends),
    };
    try {
      if (row) await gql(UPDATE_ANNOUNCEMENT, { id: row.id, input });
      else await gql(CREATE_ANNOUNCEMENT, { input });
      onsaved(!!row);
    } catch (err) {
      problem = staffMessage(err);
    } finally {
      saving = false;
    }
  }

  const badge = $derived(badgeId && catalog ? (catalog.badges.get(badgeId) ?? null) : null);
  const emoteId = $derived(emoteIdFrom(emote));
  const emotePic = $derived(row?.emote && emoteId === row.emote.id ? row.emote : null);
</script>

<form bind:this={form} onsubmit={save} novalidate>
  <section class="adm-sec">
    <h3 class="adm-label">Preview</h3>
    <AnnouncementPreview {kind} {types} title={needsTitle ? title : ''} details={needsTitle ? details : ''} {text} href={safeLink(linkUrl)} {linkLabel} emote={emotePic} emoteSet={!!emote.trim()} badge={emote.trim() ? null : badge} />
  </section>
  <section class="adm-sec">
    <h3 class="adm-label">Message</h3>
    <div class="adm-lv" role="group" aria-label="Where it shows">
      <span class="l">Shows as<small>One or more</small></span>
      <div class="v checks">
        {#each TYPE_ORDER as t (t)}
          <label class="ui-check"><input type="checkbox" checked={types.includes(t)} onchange={() => toggle(t)} /><span class="tl">{TYPES[t].label}<small>{TYPES[t].hint}</small></span></label>
        {/each}
        {#if errors.types}<span class="ui-error">{errors.types}</span>{/if}
      </div>
    </div>
    {#if needsTitle}
      <label class="adm-lv">
        <span class="l">Title<small><span class="adm-num">{[...title.trim()].length}</span> of {TITLE_MAX}</small></span>
        <div class="v">
          <input class="ui-input" bind:value={title} aria-invalid={errors.title ? 'true' : undefined} />
          {#if errors.title}<span class="ui-error">{errors.title}</span>{/if}
        </div>
      </label>
      <label class="adm-lv">
        <span class="l">Details<small>Pop-up and inbox · optional</small></span>
        <div class="v">
          <textarea class="ui-input" rows="4" bind:value={details} aria-invalid={errors.details ? 'true' : undefined}></textarea>
          <span class="ui-hint">Shown instead of the line in the pop-up and inbox. Up to {DETAILS_MAX} characters.</span>
          {#if errors.details}<span class="ui-error">{errors.details}</span>{/if}
        </div>
      </label>
    {/if}
    <div class="adm-lv">
      <span class="l">Type</span>
      <div class="v"><Segmented label="Type" options={KINDS} value={kind} onchange={(v) => (kind = v)} size="s" /><span class="ui-hint">{HINT[kind]}</span></div>
    </div>
    <label class="adm-lv">
      <span class="l">Text<small><span class="adm-num">{[...text.trim()].length}</span> of {TEXT_MAX}</small></span>
      <div class="v">
        <input class="ui-input" bind:value={text} aria-invalid={errors.text ? 'true' : undefined} />
        {#if errors.text}<span class="ui-error">{errors.text}</span>{/if}
      </div>
    </label>
    <label class="adm-lv">
      <span class="l">Link<small>Optional</small></span>
      <div class="v">
        <input class="ui-input" bind:value={linkUrl} placeholder="/shop" autocomplete="off" aria-invalid={errors.link ? 'true' : undefined} />
        {#if errors.link}<span class="ui-error">{errors.link}</span>{/if}
      </div>
    </label>
    <label class="adm-lv">
      <span class="l">Link words<small>Empty: Learn more</small></span>
      <div class="v">
        <input class="ui-input" bind:value={linkLabel} maxlength="40" placeholder="Learn more" aria-invalid={errors.label ? 'true' : undefined} />
        {#if errors.label}<span class="ui-error">{errors.label}</span>{/if}
      </div>
    </label>
  </section>
  <section class="adm-sec">
    <h3 class="adm-label">Emote or badge</h3>
    <label class="adm-lv">
      <span class="l">Emote<small>Link or ID, approved only</small></span>
      <div class="v">
        <input class="ui-input" bind:value={emote} placeholder="Emote link or ID" autocomplete="off" aria-invalid={errors.emote ? 'true' : undefined} />
        {#if errors.emote}<span class="ui-error">{errors.emote}</span>{/if}
      </div>
    </label>
    <label class="adm-lv">
      <span class="l">Badge<small>{emote.trim() ? 'The emote shows instead' : 'Optional'}</small></span>
      <div class="v">
        <select class="ui-input" bind:value={badgeId} disabled={!!emote.trim()}>
          <option value="">No badge</option>
          {#each [...(catalog?.badges.values() ?? [])] as b (b.id)}<option value={b.id}>{clean(badgeName(b))}</option>{/each}
        </select>
      </div>
    </label>
  </section>
  <section class="adm-sec">
    <h3 class="adm-label">Schedule</h3>
    <div class="adm-lv">
      <label class="l" for="{dateId}-starts">Starts<small>Empty: when saved · {zoneLabel()}</small></label>
      <div class="v"><DateInput id="{dateId}-starts" class="ui-input" type="datetime-local" bind:value={starts} /></div>
    </div>
    <div class="adm-lv">
      <label class="l" for="{dateId}-ends">Ends<small>Empty: until you end it · {zoneLabel()}</small></label>
      <div class="v">
        <DateInput id="{dateId}-ends" class="ui-input" type="datetime-local" bind:value={ends} aria-invalid={errors.ends ? 'true' : undefined} />
        {#if errors.ends}<span class="ui-error">{errors.ends}</span>{/if}
      </div>
    </div>
  </section>
  <section class="adm-sec">
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <div class="adm-acts row">
      <button class="ui-btn primary" type="submit" disabled={saving}>{saving ? 'Saving…' : row ? 'Save' : 'Publish'}</button>
    </div>
  </section>
</form>

<style>
  form { display: grid; }
  form .adm-sec { gap: 0; }
  form .adm-sec > .adm-label { margin-bottom: 6px; }
  .adm-lv { grid-template-columns: 112px minmax(0, 1fr); align-items: start; padding: 8px 0; }
  .adm-lv > .l { padding-top: 7px; }
  .adm-lv > .v { display: grid; gap: 4px; }
  .adm-lv > .v :global(.ui-input) { width: 100%; }
  .adm-lv > .v :global(.ui-input.di) { font-family: var(--font-mono); font-size: var(--t-small); }
  @media (max-width: 639.98px) { .adm-lv { grid-template-columns: minmax(0, 1fr); } .adm-lv > .l { padding-top: 0; } }
  .checks { gap: 6px; }
  .tl { display: grid; gap: 1px; }
  .tl small { font-size: var(--t-fine); font-weight: 400; color: var(--dim); }
  textarea.ui-input { resize: vertical; min-height: 84px; }
  .problem { margin: 0 0 8px; font-size: var(--t-small); color: var(--red); }
</style>
