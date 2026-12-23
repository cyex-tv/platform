<script lang="ts">
  // An emote's editor, in the Inspector shape: the picture at its sizes and the details form on
  // the left; on the right its status, facts and id, adding it to a set and deleting it. The owner,
  // the account's editors with Manage, and staff with the matching permissions. Only zero-width and
  // private are the owner's to set (listing is decided in review, ADR 0039), and nobody hands an
  // emote over here: staff transfer it from the emote page's Edit emote pop-up.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { ApiError, gql, type EmoteVisibility } from '$lib/api';
  import { problemTitle } from '$lib/components/problem';
  import { failed, ready, size } from '$lib/emote';
  import { making, Processing } from '$lib/components/emote/processing.svelte';
  import ProcessingNote from '$lib/components/emote/ProcessingNote.svelte';
  import CopyLink from '$lib/components/CopyLink.svelte';
  import { clean, count, date, iso } from '$lib/format';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import { ADD_SET_EMOTE, DELETE_EMOTE, EMOTE, MY_SETS, UPDATE_EMOTE } from '$lib/queries';
  import { editorOf, type Grant } from '$lib/profile/data.svelte';
  import { emoteCan } from '$lib/tool/editors';
  import { sectionHref } from '$lib/profile/rows';
  import { TAG_MAX, cleanTag, tagsProblem } from '$lib/rules';
  import { liveNameProblem } from '$lib/name-rules.svelte';
  import { isNameClash, openNames, type NamesChange } from '$lib/sets/names.svelte';
  import RetryNote from '$lib/components/RetryNote.svelte';
  import { quiet } from '$lib/quiet';
  import TagInput from '$lib/components/TagInput.svelte';
  import LeaveGuard from '$lib/tool/LeaveGuard.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { can, session } from '$lib/tool/session.svelte';
  import { STATE_HINT, STATE_LABEL } from '$lib/tool/state';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import PanelBlock from '$lib/components/PanelBlock.svelte';
  import MeFrame from '$lib/profile/MeFrame.svelte';
  import Section from '$lib/components/Section.svelte';
  import Row from '$lib/components/Row.svelte';
  import FactRows from '$lib/components/FactRows.svelte';
  import LinkRows from '$lib/components/LinkRows.svelte';
  import ContactSheet from '$lib/components/ContactSheet.svelte';
  import { reduced } from '$lib/cosmetics/reduced.svelte';
  import { scaleFiles } from '$lib/components/emote/emote-page';
  import PageHead from '$lib/tool/PageHead.svelte';
  import EmoteFlags from '$lib/tool/EmoteFlags.svelte';
  import LimitNote from '$lib/components/LimitNote.svelte';
  import { personalBlock, PERSONAL_NOT_APPROVED } from '$lib/components/emote/approvals';

  let emote = $state<EmoteFieldsFragment | null>(null);
  /** Your sets, each with the names this emote has in it (none, one, or several aliases). */
  let sets = $state<{ id: string; name: string; kind: string; names: string[]; all: Set<string> }[]>([]);
  let target = $state('');

  let name = $state('');
  let tags = $state<string[]>([]);
  let zeroWidth = $state(false);
  let visibility = $state<EmoteVisibility>('PUBLIC');
  let saving = $state(false);
  let deleting = $state(false);
  let adding = $state(false);
  /** Sets this emote was added to here: they stay in the list, marked, so the picker doesn't jump to another set. */
  let addedTo = $state(new Set<string>());
  let grants = $state<readonly Grant[] | null>(null);
  // Only a changed name is held to the live rules (a switched-off script blocks new names only).
  const nameError = $derived(name.trim() === (emote?.name ?? '') ? null : liveNameProblem(name));
  const tagError = $derived(tagsProblem(tags));
  const mine = $derived(emote?.owner?.id === session.me?.id);
  // Editors of the owner's account with Manage on every set edit and delete as the owner does
  // (ADR 0014). Staff edit and delete anyone's emote with emotes.edit_any / emotes.delete_any.
  // The API checks and audits.
  const manages = $derived(!mine && emoteCan(grants, emote?.owner?.id, session.me?.id, 'EMOTE_MANAGE'));
  const canEdit = $derived(mine || manages || can('emotes.edit_any'));
  const canDelete = $derived(mine || manages || can('emotes.delete_any'));
  let grantsFailed = $state(false);
  function loadGrants() {
    grantsFailed = false;
    void quiet(editorOf().then((g) => (grants = g)), 'editor grants', () => (grantsFailed = true));
  }
  $effect(() => {
    if (session.me) loadGrants();
  });
  // Only private matters to the owner; unlisted just means the listing isn't approved yet.
  const visibilityNow = (e: EmoteFieldsFragment): EmoteVisibility => (e.flags.private ? 'PRIVATE' : 'PUBLIC');
  const ownerHome = $derived(emote?.owner ? `/users/${encodeURIComponent(emote.owner.id)}` : '/me');
  const changed = $derived(
    emote !== null &&
      (name.trim() !== emote.name ||
        [...tags].sort().join(',') !== [...emote.tags].sort().join(',') ||
        zeroWidth !== emote.flags.zeroWidth ||
        visibility !== visibilityNow(emote)),
  );

  function fill(e: EmoteFieldsFragment) {
    emote = e;
    name = e.name;
    tags = [...e.tags];
    zeroWidth = e.flags.zeroWidth;
    visibility = visibilityNow(e);
  }

  const L = loader(async ({ fetch }) => {
    const id = page.params.id ?? '';
    const r = await gql(EMOTE, { id }, fetch);
    if (!r.emote) throw new ApiError('This emote doesn’t exist, or you don’t have access to it.', 'not_found');
    if (id === page.params.id) fill(r.emote);
    return r.emote;
  });

  // While the worker is still making the files, the page looks for them and shows them itself.
  const processing = new Processing();
  const pending = $derived(emote && making(emote) ? emote.id : null);
  $effect(() => {
    const id = pending;
    if (id) return processing.watch(id, (made) => {
      if (emote?.id === id) Object.assign(emote, made);
    });
  });

  let setsFailed = $state(false);
  function loadSets() {
    const id = page.params.id ?? '';
    setsFailed = false;
    void quiet(
      gql(MY_SETS, {}).then((r) => {
        sets = r.mySets
          .filter((s) => s.kind !== 'GLOBAL')
          .map((s) => ({ id: s.id, name: s.name, kind: s.kind, names: s.emotes.filter((m) => m.emote.id === id).map((m) => m.name), all: new Set(s.emotes.map((m) => m.name)) }));
        addedTo = new Set();
        target = (sets.find((s) => !blocked(s.kind) && !s.names.length) ?? sets.find((s) => !blocked(s.kind)) ?? sets[0])?.id ?? '';
      }),
      'your sets',
      () => (setsFailed = true),
    );
  }
  $effect(() => {
    void page.params.id;
    loadSets();
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!emote || nameError || tagError || saving) return;
    saving = true;
    try {
      const r = await gql(UPDATE_EMOTE, {
        id: emote.id,
        input: { name: name.trim(), tags, zeroWidth, private: visibility === 'PRIVATE' },
      });
      fill(r.updateEmote);
      notify('Saved.');
    } catch (err) {
      fail(err);
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!emote) return;
    deleting = true;
    try {
      await gql(DELETE_EMOTE, { id: emote.id });
      notify(`${iso(emote.name)} deleted.`);
      await goto(mine || !emote.owner ? '/me' : manages ? ownerHome : `/admin/users/${encodeURIComponent(emote.owner.id)}`);
    } catch (err) {
      fail(err);
      deleting = false;
    }
  }

  // A personal set takes only emotes approved for personal use.
  const blocked = (kind: string) => (kind === 'PERSONAL' ? personalBlock(emote?.approvals) : null);
  // One short line per set: its name, its kind unless the name already says it ("Personal"), and
  // why it can't take the emote in two words (a hint under the picker says the rest).
  function optionLabel(s: { id: string; name: string; kind: string; names: string[] }): string {
    const kind = s.kind === 'PERSONAL' ? 'personal' : 'channel';
    const name = iso(s.name);
    const base = s.name.trim().toLowerCase() === kind ? name : `${name} (${kind})`;
    if (s.names.length) return `${base} · as ${s.names.map((n) => iso(n)).join(', ')}`;
    if (addedTo.has(s.id)) return `${base} · added`;
    if (!blocked(s.kind)) return base;
    return `${base} · ${emote?.approvals?.personalUse === 'DENIED' ? 'not approved' : 'awaiting approval'}`;
  }
  const chosen = $derived(sets.find((s) => s.id === target));
  /** The quick add (under the emote's own name) can't go in: added here, in the set already, or not approved for it. */
  const quickOff = $derived(!chosen || addedTo.has(chosen.id) || chosen.names.length > 0 || !!blocked(chosen.kind));
  function slotAdded(setId: string, as: string) {
    sets = sets.map((s) => (s.id === setId ? { ...s, names: [...s.names, as], all: new Set([...s.all, as]) } : s));
    addedTo = new Set([...addedTo, setId]);
  }
  async function addTo() {
    if (!emote || !target || adding || quickOff) return;
    adding = true;
    const setId = target;
    try {
      const r = await gql(ADD_SET_EMOTE, { setId, emoteId: emote.id });
      const set = sets.find((s) => s.id === setId);
      notify(`Added to ${set ? iso(set.name) : 'the set'}.`);
      slotAdded(setId, r.addSetEmote.name);
    } catch (err) {
      if (err instanceof ApiError && err.code === 'personal_use_not_approved') notify(PERSONAL_NOT_APPROVED, true);
      else if (isNameClash(err)) {
        namesIn(setId, emote.name);
      } else fail(err);
    } finally {
      adding = false;
    }
  }
  /** "Names in <set>": every name the emote has in a set, and more (also one that doesn't hold it yet). */
  function namesIn(setId = target, start?: string) {
    const set = sets.find((s) => s.id === setId);
    if (!emote || !set || (blocked(set.kind) && !set.names.length)) return;
    openNames({
      set: { id: setId, label: clean(set.name) },
      emote: { id: emote.id, name: emote.name, owner: emote.owner?.displayName ?? null, picture: emote },
      start,
      onchange: (c) => namesChanged(setId, c),
    });
  }
  function namesChanged(setId: string, c: NamesChange) {
    if (c.kind === 'add') return slotAdded(setId, c.name);
    sets = sets.map((s) => {
      if (s.id !== setId) return s;
      const all = new Set(s.all);
      if (c.kind === 'rename') {
        all.delete(c.from);
        all.add(c.to);
        return { ...s, names: s.names.map((n) => (n === c.from ? c.to : n)), all };
      }
      all.delete(c.name);
      return { ...s, names: s.names.filter((n) => n !== c.name), all };
    });
    if (c.kind === 'remove' && !c.stillIn) {
      const left = new Set(addedTo);
      left.delete(setId);
      addedTo = left;
    }
  }
  const one = $derived(emote ? size(emote) : { width: 0, height: 0 });
  const files = $derived(emote ? scaleFiles(emote.files) : []);
  const biggest = $derived(files.at(-1));
  // Animated emotes play; under reduced motion they show their still frame.
  const frozen = $derived(!!emote && emote.animated && emote.files.some((f) => f.name === '1x_static.webp') && reduced.on);
  const fileUrl = (f: { scale: number; name: string }) => (emote ? (frozen ? `${emote.host}/${f.scale}x_static.webp` : `${emote.host}/${f.name}`) : '');
</script>

<svelte:head><title>{L.cause ? problemTitle(L.cause, true, 'Emote not found') : `${emote?.name ?? 'Emote'} - cyex.tv`}</title></svelte:head>

{#snippet side()}
  {#if emote}
    <PanelBlock title="Details">
      <FactRows
        label="Details"
        items={[
          { label: 'Status', value: STATE_LABEL[emote.state], tone: emote.state === 'APPROVED' ? 'ok' : emote.state === 'PENDING' ? 'warn' : 'bad' },
          { label: 'Uploaded', value: date(emote.createdAt), mono: true },
          { label: 'ID', value: emote.id, mono: true },
          { label: 'Channels', value: count(emote.channelCount) },
          ...(emote.files.length ? [{ label: 'Size at 1x', value: `${one.width} × ${one.height} px` }] : []),
          ...(emote.owner && !mine ? [{ label: 'Owner', value: clean(emote.owner.displayName), href: ownerHome }] : []),
        ]}
      />
      <p class="pb-hint">{STATE_HINT[emote.state]}</p>
    </PanelBlock>

    {#if emote.state !== 'REJECTED' && emote.state !== 'TAKEN_DOWN'}
      <PanelBlock title="Add to set">
        {#if sets.length}
          <div class="add">
            <select class="ui-input" bind:value={target} aria-label="Set">
              {#each sets as s}<option value={s.id} disabled={!!blocked(s.kind)}>{optionLabel(s)}</option>{/each}
            </select>
            <button class="ui-btn secondary" type="button" disabled={adding || quickOff} onclick={addTo}>Add</button>
            <button class="ui-btn secondary" type="button" aria-haspopup="dialog" disabled={adding || !chosen || (!!blocked(chosen.kind) && !chosen.names.length)} onclick={() => namesIn()}>Names…</button>
          </div>
          <p class="pb-hint">Names… shows its names in the set and adds more: a set can hold it several times under different names.</p>
          {#if sets.some((s) => blocked(s.kind))}<p class="pb-hint">Personal sets take it once it’s approved for personal use.</p>{/if}
        {:else if setsFailed}
          <RetryNote onretry={loadSets}>Couldn’t load your sets.</RetryNote>
        {:else}
          <p class="pb-hint">You don’t have any sets yet.</p>
        {/if}
      </PanelBlock>
    {/if}

    <PanelBlock title="Related">
      <LinkRows
        label="Related"
        items={[
          ...(emote.state === 'APPROVED' ? [{ href: `/emotes/${emote.id}`, label: 'Open public page', icon: 'arrow-right' as const }] : []),
          { href: '/me/sets', label: 'Your sets', icon: 'grid' as const },
        ]}
      />
    </PanelBlock>

    {#if grantsFailed}
      <RetryNote onretry={loadGrants}>Couldn’t load the accounts you edit, so some actions may be unavailable.</RetryNote>
    {/if}
  {/if}
{/snippet}

<LeaveGuard dirty={canEdit && changed && !saving && !deleting} what="your changes to this emote" />

<LoadGate
  source={L}
  label="Loading emote…"
  level={1}
  home={{ href: sectionHref(session.me?.id ?? '', 'uploads'), label: 'Your emotes' }}
  missing={{ title: 'Emote not found', body: 'It may have been deleted, or you don’t have access to it.' }}
>
{#snippet children()}
{#if emote}
  <MeFrame title="Emote" label="About this emote" panel={side}>
    <div class="col">
      <PageHead
        name
        title={clean(emote.name)}
        back={mine ? { href: sectionHref(session.me?.id ?? '', 'uploads'), label: 'Your emotes' } : manages ? { href: ownerHome, label: `${clean(emote.owner?.displayName ?? '')}’s emotes` } : can('emotes.review') ? { href: '/admin', label: 'Admin' } : { href: '/search', label: 'Emotes' }}
      >
        {#snippet line()}
          <span class="ui-chip {emote!.state.toLowerCase()}">{STATE_LABEL[emote!.state]}</span> Uploaded <span class="ui-mono">{date(emote!.createdAt)}</span>{#if !mine && emote!.owner && manages}{' · '}<bdi>{clean(emote!.owner.displayName)}</bdi>’s emote (editor access){/if}
        {/snippet}
        {#snippet actions()}
          {#if emote!.state === 'APPROVED' || emote!.state === 'PENDING'}<CopyLink url={() => `${page.url.origin}/emotes/${encodeURIComponent(emote!.id)}`} />{/if}
        {/snippet}
      </PageHead>

      <section class="picture" aria-label="Picture">
        {#if ready(emote) && biggest}
          <div class="stage" data-testid="emote-stage">
            <img src={fileUrl(biggest)} width={biggest.width} height={biggest.height} alt={emote.name} />
          </div>
          <ContactSheet label="Sizes" min={120}>
            {#each files as f (f.name)}
              <li class="cell">
                <span class="pic"><img src={fileUrl(f)} width={f.width} height={f.height} alt="" /></span>
                <span class="cap"><span class="x">{f.scale}x</span><span class="dm ui-mono">{f.width} × {f.height}</span></span>
              </li>
            {/each}
          </ContactSheet>
        {:else}
          <div class="stage wait">{#if making(emote)}<ProcessingNote state={processing} />{:else}<p class="ui-hint">{failed(emote) ? 'Couldn’t process this emote. The file may be damaged or in an unsupported format. Delete it and upload it again.' : 'This emote’s files are missing.'}</p>{/if}</div>
        {/if}
      </section>

      {#if canEdit}
        <form onsubmit={save} novalidate>
          <Section title="Name">
            <Row label="Name" for="edit-name" hint={nameError ? undefined : 'Shown on the emote’s page and typed in chat.'}>
              <input id="edit-name" class="ui-input name-in" bind:value={name} maxlength="100" spellcheck="false" aria-invalid={nameError ? 'true' : undefined} />
              <button class="ui-btn secondary" type="submit" disabled={saving || name.trim() === emote.name || !!nameError || !!tagError}>Rename</button>
            </Row>
            {#if nameError}<p class="ui-error err">{nameError}</p>{:else}<LimitNote value={name} max={100} />{/if}
          </Section>
          <Section title="Tags">
            <Row label="Tags" hint="Press Enter or comma to add a tag. Up to {TAG_MAX}.">
              <div class="tags">
                <TagInput label="Tags" {tags} onchange={(t) => (tags = t)} max={TAG_MAX} clean={cleanTag} placeholder="cat, dance" disabled={saving} id="edit-tags" />
              </div>
            </Row>
            {#if tagError}<p class="ui-error err">{tagError}</p>{/if}
          </Section>
          <Section title="Flags">
            <div class="flags"><EmoteFlags id="edit" bind:zeroWidth bind:visibility disabled={saving} /></div>
            <div class="ui-actions save">
              <button class="ui-btn primary" type="submit" disabled={saving || !changed || !!nameError || !!tagError}>
                {saving ? 'Saving…' : 'Save'}
              </button>
            </div>
          </Section>
        </form>
      {/if}

      {#if canDelete}
        <Section title="Danger zone" tone="danger">
          <Row label="Delete this emote" hint="Removes it from every set it’s in. This can’t be undone.">
            <Confirm label="Delete emote" confirm="Click again to delete" busy={deleting} onconfirm={remove} />
          </Row>
        </Section>
      {/if}
    </div>
  </MeFrame>
{/if}
{/snippet}
</LoadGate>

<style>
  .col { max-width: 820px; min-width: 0; }
  .picture { display: grid; gap: 16px; margin-bottom: 24px; min-width: 0; }
  .stage { display: grid; place-items: center; min-height: 220px; padding: 32px 16px; border: 1px solid var(--border); background: var(--surface); min-width: 0; }
  .stage img { display: block; max-width: 100%; height: auto; max-height: 320px; object-fit: contain; }
  /* As tall as the picture and its sizes will be, so nothing below moves when they come in. */
  .wait { min-height: 446px; }
  .wait p { margin: 0; text-align: center; }
  .cell { display: grid; grid-template-rows: 1fr auto; justify-items: center; align-items: end; gap: 10px; padding: 16px 8px 10px; }
  .pic { display: grid; place-items: end center; max-width: 100%; }
  .pic img { display: block; max-width: 100%; height: auto; }
  .cap { display: grid; justify-items: center; gap: 1px; font-size: var(--t-fine); color: var(--muted); }
  .x { font-size: var(--t-small); font-weight: 600; color: var(--text); font-variant-numeric: tabular-nums; }
  .dm { white-space: nowrap; }
  .picture :global(.cs) { grid-template-columns: repeat(auto-fit, minmax(min(120px, 100%), 1fr)); }
  .name-in { width: min(220px, 100%); }
  .tags { flex: 1; min-width: min(280px, 100%); text-align: left; }
  .err { margin: 6px 0 0; }
  .flags { padding: 4px 0 0; }
  .save { margin-top: 12px; }
  .add { display: flex; flex-wrap: wrap; gap: 8px; }
  .add select { flex: 1 1 140px; min-width: 0; }
  @media (max-width: 639.98px) { .name-in { width: 100%; } .wait { min-height: 586px; } }
</style>
