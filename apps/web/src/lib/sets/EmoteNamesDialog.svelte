<script lang="ts">
  // "Names in <set>" (lib/sets/names.svelte.ts; one for the whole site, in the root layout): every
  // name one emote has in one set, a row each (rename inline: Save shows once the text changed and
  // is valid, Enter saves, Escape puts the row back; remove with Undo in a toast), then one field to
  // add another name. Names are checked as you type against the name rules and the set's names,
  // which the dialog reads when it opens. It stays open for several changes; Done closes it.
  import { tick, untrack } from 'svelte';
  import { gql } from '$lib/api';
  import Capacity from '$lib/components/Capacity.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean } from '$lib/format';
  import { liveNameProblem } from '$lib/name-rules.svelte';
  import { ADD_SET_EMOTE, REMOVE_SET_EMOTE, SET_SLOTS, UPDATE_SET_EMOTE } from '$lib/queries';
  import Thumb from '$lib/tool/Thumb.svelte';
  import { dismiss, notify } from '$lib/tool/notices.svelte';
  import { closeNames, emoteNames, nameUsed, slotProblem, type NamesRequest } from './names.svelte';

  const PAGE = 200;
  const uid = $props.id();
  let dlg: Dialog;
  let addEl = $state<HTMLInputElement>();
  let listEl = $state<HTMLElement>();

  type Row = { name: string; draft: string; busy: boolean; failure: string };
  /** What the dialog shows: the last request, kept while it fades out after closing. */
  let view = $state.raw<NamesRequest | null>(null);
  let loading = $state(false);
  let loadProblem = $state('');
  /** Every slot of the set: its name and whose it is. */
  let slots = $state<{ name: string; id: string }[]>([]);
  let capacity = $state<number | null>(null);
  let used = $state(0);
  let rows = $state<Row[]>([]);
  let addText = $state('');
  let addBusy = $state(false);
  let addFailure = $state('');
  /** The name removed last, with Undo in the dialog too (a toast behind an open dialog can't be pressed). */
  let removed = $state<string | null>(null);
  /** The toasts with Undo, by name: an Undo used in one place leaves the other. */
  const undoToasts = new Map<string, number>();
  /** For screen readers: what the last change did. */
  let said = $state('');
  let token = 0;

  const own = $derived(view?.emote.name ?? '');
  const setLabel = $derived(view?.set.label ?? '');
  const busy = $derived(addBusy || rows.some((r) => r.busy));
  const holder = (name: string) => slots.find((s) => s.name === name);
  const isMine = (name: string) => holder(name)?.id === view?.emote.id;

  /** A new name's problem here: the name rules, then a name the set already uses. */
  function problemOf(raw: string, except?: string): string | null {
    const n = raw.trim();
    if (!n) return null;
    const rule = liveNameProblem(n);
    if (rule) return rule;
    const h = holder(n);
    if (h && n !== except) return nameUsed(clean(n), h.id === view?.emote.id);
    return null;
  }
  const dirty = (r: Row) => r.draft.trim() !== r.name;
  const rowProblem = (r: Row) => r.failure || (dirty(r) ? problemOf(r.draft, r.name) : null);
  const addProblem = $derived(
    addFailure || problemOf(addText) || (capacity !== null && used >= capacity && addText.trim() ? 'This set is full. Remove an emote first.' : null),
  );
  const editing = $derived(rows.some(dirty));

  async function read(req: NamesRequest) {
    const mine = ++token;
    loading = true;
    loadProblem = '';
    try {
      const first = await gql(SET_SLOTS, { id: req.set.id, page: 1, perPage: PAGE });
      const pages = Math.ceil(first.setEmotes.total / PAGE);
      const rest = await Promise.all(Array.from({ length: Math.max(0, pages - 1) }, (_, i) => gql(SET_SLOTS, { id: req.set.id, page: i + 2, perPage: PAGE })));
      if (mine !== token) return;
      slots = [first, ...rest].flatMap((r) => r.setEmotes.items.map((m) => ({ name: m.name, id: m.emote.id })));
      capacity = first.set?.capacity ?? null;
      used = first.set?.slotsUsed ?? first.setEmotes.total;
      rows = slots.filter((s) => s.id === req.emote.id).map((s) => ({ name: s.name, draft: s.name, busy: false, failure: '' }));
      // Not in the set yet: the emote's own name (or the clashing one) is ready to add.
      if (!addText && (!rows.length || req.start)) addText = req.start ?? req.emote.name;
    } catch (err) {
      if (mine !== token) return;
      loadProblem = err instanceof Error && err.message ? err.message : 'Couldn’t load the set’s names.';
    } finally {
      if (mine === token) loading = false;
    }
    await tick();
    focusStart();
  }

  function focusStart() {
    if (!dlg?.isOpen()) return;
    if (rows.length && !view?.start) listEl?.querySelector<HTMLInputElement>('input')?.focus();
    else {
      addEl?.focus();
      addEl?.select();
    }
  }

  async function begin(req: NamesRequest) {
    view = req;
    slots = [];
    rows = [];
    capacity = null;
    used = 0;
    addText = req.start ?? '';
    addFailure = '';
    said = '';
    removed = null;
    loading = true;
    loadProblem = '';
    if (!dlg.isOpen()) dlg.open();
    await tick();
    addEl?.focus();
    await read(req);
  }

  $effect(() => {
    const req = emoteNames.request;
    untrack(() => {
      if (req && (req !== view || !dlg.isOpen())) void begin(req);
      else if (!req && dlg.isOpen()) dlg.close();
    });
  });

  function onclose() {
    token++;
    closeNames();
  }

  function follow(change: Parameters<NonNullable<NamesRequest['onchange']>>[0], req: NamesRequest) {
    void req.onchange?.(change);
  }

  async function add() {
    const req = view;
    if (!req || addBusy || addProblem) return;
    const n = addText.trim();
    if (!n) return;
    addBusy = true;
    addFailure = '';
    try {
      const r = await gql(ADD_SET_EMOTE, { setId: req.set.id, emoteId: req.emote.id, input: { name: n } });
      const name = r.addSetEmote.name;
      slots = [...slots, { name, id: req.emote.id }];
      used += 1;
      rows = [...rows, { name, draft: name, busy: false, failure: '' }];
      addText = '';
      removed = null;
      said = name === req.emote.name ? `Added ${clean(name)} to ${setLabel}.` : `Added as ${clean(name)}.`;
      follow({ kind: 'add', id: req.emote.id, name }, req);
    } catch (err) {
      addFailure = slotProblem(err, clean(n), isMine(n));
    } finally {
      addBusy = false;
      await tick();
      addEl?.focus();
    }
  }

  async function save(row: Row) {
    const req = view;
    if (!req || row.busy || !dirty(row) || rowProblem(row)) return;
    const from = row.name;
    const to = row.draft.trim();
    if (!to) return;
    row.busy = true;
    row.failure = '';
    try {
      const r = await gql(UPDATE_SET_EMOTE, { setId: req.set.id, emoteId: req.emote.id, name: from, input: { name: to } });
      const name = r.updateSetEmote.name;
      slots = slots.map((s) => (s.name === from ? { ...s, name } : s));
      row.name = name;
      row.draft = name;
      removed = null;
      said = `Renamed ${clean(from)} to ${clean(name)}.`;
      follow({ kind: 'rename', id: req.emote.id, from, to: name }, req);
    } catch (err) {
      row.failure = slotProblem(err, clean(to), isMine(to));
    } finally {
      row.busy = false;
    }
  }

  async function remove(row: Row) {
    const req = view;
    if (!req || row.busy) return;
    const name = row.name;
    const at = rows.indexOf(row);
    row.busy = true;
    row.failure = '';
    try {
      await gql(REMOVE_SET_EMOTE, { setId: req.set.id, emoteId: req.emote.id, name });
      slots = slots.filter((s) => s.name !== name);
      used = Math.max(0, used - 1);
      rows = rows.filter((r) => r !== row);
      const stillIn = rows.length > 0;
      said = `Removed ${clean(name)}.`;
      removed = name;
      undoToasts.set(name, notify(`Removed ${clean(name)} from ${req.set.label}.`, false, { ms: 6000, action: { label: 'Undo', run: () => void undo(req, name) } }));
      follow({ kind: 'remove', id: req.emote.id, name, stillIn }, req);
      await tick();
      const inputs = listEl?.querySelectorAll<HTMLInputElement>('input');
      (inputs?.length ? inputs[Math.min(at, inputs.length - 1)] : addEl)?.focus();
    } catch (err) {
      row.failure = err instanceof Error && err.message ? err.message : 'Couldn’t remove the name. Try again.';
      row.busy = false;
    }
  }

  /** Puts a removed name back, also after the dialog closed. */
  async function undo(req: NamesRequest, name: string) {
    if (removed === name) removed = null;
    const toast = undoToasts.get(name);
    if (toast !== undefined) dismiss(toast);
    undoToasts.delete(name);
    try {
      await gql(ADD_SET_EMOTE, { setId: req.set.id, emoteId: req.emote.id, input: { name } });
      if (view === req && dlg.isOpen() && !rows.some((r) => r.name === name)) {
        slots = [...slots, { name, id: req.emote.id }];
        used += 1;
        rows = [...rows, { name, draft: name, busy: false, failure: '' }];
      }
      follow({ kind: 'add', id: req.emote.id, name }, req);
    } catch (err) {
      notify(slotProblem(err, clean(name), true), true);
    }
  }

  function rowKey(e: KeyboardEvent, row: Row) {
    if (e.key === 'Enter') {
      e.preventDefault();
      void save(row);
    } else if (e.key === 'Escape' && dirty(row)) {
      // The row goes back first; the next Escape closes the dialog.
      e.preventDefault();
      e.stopPropagation();
      row.draft = row.name;
      row.failure = '';
    }
  }

  function addKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      void add();
    }
  }

  // Escape closes only when no row is being edited (a row being edited goes back first).
  function oncancel(e: Event) {
    if (editing) e.preventDefault();
  }
</script>

<Dialog bind:this={dlg} titleId="{uid}-title" class="names-dialog" {busy} {oncancel} {onclose}>
  {#snippet heading()}Names in <bdi>{setLabel}</bdi>{/snippet}
  {#if view}
    <div class="head">
      {#if view.emote.picture}<Thumb emote={view.emote.picture} name={clean(own)} box={48} />{:else}<span class="pic-none" aria-hidden="true"></span>{/if}
      <p class="sub">
        <bdi class="own">{clean(own)}</bdi>{#if view.emote.owner}<span class="by">{` by `}<bdi>{clean(view.emote.owner)}</bdi></span>{/if}
      </p>
      {#if capacity !== null}<span class="count ui-mono"><Capacity {used} {capacity} /></span>{/if}
    </div>

    <p class="lbl" id="{uid}-names">Names in this set</p>
    {#if loading && !rows.length}
      <p class="note">Loading names…</p>
    {:else if loadProblem}
      <p class="note">
        {loadProblem}
        <button class="ui-btn secondary small" type="button" onclick={() => view && read(view)}>Try again</button>
      </p>
    {:else if !rows.length}
      <p class="note">Not in this set yet.</p>
    {:else}
      <ul class="rows" bind:this={listEl} aria-labelledby="{uid}-names">
        {#each rows as row, i (row)}
          {@const problem = rowProblem(row)}
          {@const canSave = dirty(row) && !!row.draft.trim() && !problem}
          <li>
            <div class="row">
              <span class="field">
              <input
                class="ui-input"
                class:own={row.name === own}
                bind:value={row.draft}
                oninput={() => (row.failure = '')}
                onkeydown={(e) => rowKey(e, row)}
                maxlength="100"
                autocomplete="off"
                spellcheck="false"
                aria-label="Name {clean(row.name)}{row.name === own ? ', original name' : ''}"
                aria-invalid={problem ? 'true' : undefined}
                aria-describedby={problem ? `${uid}-row${i}` : undefined}
                disabled={row.busy}
              />
              {#if row.name === own}<span class="chip" aria-hidden="true">Original name</span>{/if}
              </span>
              {#if canSave}
                <button class="ui-btn primary small" type="button" disabled={row.busy} onclick={() => save(row)}>{row.busy ? 'Saving…' : 'Save'}</button>
              {/if}
              <button class="ui-icon remove" type="button" aria-label="Remove {clean(row.name)}" title="Remove {clean(row.name)}" disabled={row.busy} onclick={() => remove(row)}>
                <Icon name="trash" size={16} />
              </button>
            </div>
            {#if problem}<span class="ui-error" id="{uid}-row{i}" role="alert">{problem}</span>{/if}
          </li>
        {/each}
      </ul>
    {/if}

    {#if removed}
      {@const back = removed}
      <p class="undo">Removed <bdi>{clean(back)}</bdi>. <button class="link" type="button" onclick={() => view && undo(view, back)}>Undo</button></p>
    {/if}

    <label class="lbl" for="{uid}-add">{rows.length ? 'Add another name' : 'Add to this set'}</label>
    <div class="row add">
      <input
        id="{uid}-add"
        class="ui-input"
        bind:this={addEl}
        bind:value={addText}
        oninput={() => (addFailure = '')}
        onkeydown={addKey}
        maxlength="100"
        autocomplete="off"
        spellcheck="false"
        aria-invalid={addProblem ? 'true' : undefined}
        aria-describedby="{uid}-add-note"
        disabled={loading && !rows.length && !loadProblem}
      />
      <button class="ui-btn secondary" type="button" disabled={addBusy || !addText.trim() || !!addProblem || loading} onclick={add}>
        {addBusy ? 'Adding…' : rows.length ? 'Add' : `Add to ${setLabel}`}
      </button>
    </div>
    {#if addProblem}
      <span class="ui-error" id="{uid}-add-note" role="alert">{addProblem}</span>
    {:else}
      <span class="ui-hint" id="{uid}-add-note">Each name takes a slot.</span>
    {/if}
    <p class="sr-only" role="status">{said}</p>
  {/if}
  {#snippet footer()}
    <button class="ui-btn primary" type="button" onclick={() => dlg.close()}>Done</button>
  {/snippet}
</Dialog>

<style>
  .head { display: flex; align-items: center; gap: 12px; margin: 0 0 16px; min-width: 0; }
  .pic-none { width: 48px; height: 48px; flex: none; border-radius: var(--radius); background: var(--surface-2); }
  .sub { flex: 1; min-width: 0; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-small); color: var(--muted); }
  .own { font-weight: 600; color: var(--text); }
  .count { flex: none; font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; }
  .lbl { display: block; margin: 0 0 6px; font-size: var(--text-label, .68rem); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .note { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 0 0 16px; font-size: var(--t-small); color: var(--muted); }
  .rows { list-style: none; margin: 0 0 16px; padding: 0; display: grid; gap: 8px; max-height: min(320px, 40dvh); overflow-y: auto; overscroll-behavior: contain; }
  .rows li { display: grid; gap: 4px; min-width: 0; }
  .row { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .row input { flex: 1; min-width: 0; }
  .row .ui-btn { flex: none; }
  .field { position: relative; flex: 1; min-width: 0; display: flex; }
  .field input { flex: 1; min-width: 0; }
  .field input.own { padding-right: 112px; }
  .chip { position: absolute; right: 6px; top: 50%; transform: translateY(-50%); pointer-events: none; padding: 2px 6px; border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface-2);
    font-size: var(--t-fine); color: var(--muted); white-space: nowrap; }
  .remove { flex: none; }
  .remove:disabled { opacity: .5; cursor: progress; }
  @media (hover: hover) { .remove:not(:disabled):hover { color: var(--red); } }
  .add { margin-bottom: 4px; }
  .undo { margin: 0 0 12px; font-size: var(--t-small); color: var(--muted); overflow-wrap: anywhere; }
  .undo .link { padding: 0; border: 0; background: none; font: inherit; color: var(--accent-text); text-decoration: underline; cursor: pointer; }
  .rows { padding: 3px; margin: -3px -3px 13px; }
</style>
