<script lang="ts">
  // "Names in <set>" (lib/sets/names.svelte.ts; one for the whole site, in the root layout): every
  // name one emote has in one set, a row each (rename inline: Save shows once the text changed and
  // is valid, Enter saves, Escape puts the row back; remove with Undo in a toast), then one field to
  // add another name. Names are checked as you type against the name rules and the set's names,
  // which the dialog reads when it opens. It stays open for several changes; Done closes it.
  import { tick, untrack } from 'svelte';
  import { ApiError, fetchWith, gql } from '$lib/api';
  import { EMOTE } from '$lib/queries';
  import Capacity from '$lib/components/Capacity.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean } from '$lib/format';
  import { liveNameProblem } from '$lib/name-rules.svelte';
  import { ADD_SET_EMOTE, REMOVE_SET_EMOTE, SET_SLOTS, UPDATE_SET_EMOTE } from '$lib/queries';
  import Thumb from '$lib/tool/Thumb.svelte';
  import { dismiss, notify } from '$lib/tool/notices.svelte';
  import { closeNames, emoteNames, nameUsed, slotProblem, type NamesRequest } from './names.svelte';
  import { PAGES_AT_ONCE, SET_PAGE, twice } from './whole';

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
  /** Stops the pages of a read that nobody waits for any more. */
  let reading: AbortController | undefined;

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
  const clash = $derived.by(() => {
    const n = addText.trim();
    const h = holder(n);
    return h && h.id !== view?.emote.id && !liveNameProblem(n) ? h : null;
  });
  const full = $derived(capacity !== null && used >= capacity);
  const quick = $derived(!!view?.start && !rows.length && !!clash && !loading && !loadProblem);
  let editNew = $state(false);
  let cancelEl = $state<HTMLButtonElement>();
  let keepText = $state('');
  let keepEl = $state<HTMLInputElement>();
  let renaming = $state(false);
  let previous = $state.raw<NamesRequest['emote'] | null>(null);
  const keepProblem = $derived(problemOf(keepText));

  // Read one preview on demand. Don't download artwork for every page of a large set.
  $effect(() => {
    const id = clash?.id;
    previous = null;
    renaming = false;
    keepText = '';
    if (!id) return;
    let active = true;
    const timer = setTimeout(async () => {
      try {
        const { emote } = await gql(EMOTE, { id });
        if (active && emote) previous = { id, name: emote.name, owner: emote.owner?.displayName, picture: emote };
      } catch { /* The slot and its id are still known. */ }
    }, 120);
    return () => { active = false; clearTimeout(timer); };
  });

  async function resolveClash(keep: boolean) {
    const req = view;
    const old = clash;
    if (!req || !old || busy || editing || loading || loadProblem || (keep && (full || !keepText.trim() || keepProblem))) return;
    const { id, name } = old;
    const next = keep ? keepText.trim() : null;
    const mine = token;
    addBusy = true;
    addFailure = '';
    try {
      await gql(ADD_SET_EMOTE, { setId: req.set.id, emoteId: req.emote.id,
        input: { name, replaceEmoteId: id, keepAs: next } });
      const stillIn = slots.some((s) => s.id === id && s.name !== name);
      follow(next ? { kind: 'rename', id, from: name, to: next } : { kind: 'remove', id, name, stillIn }, req);
      follow({ kind: 'add', id: req.emote.id, name }, req);
      notify(next ? `Kept both in ${req.set.label}.` : `Replaced ${clean(name)} in ${req.set.label}.`);
      if (mine === token) advance(req);
    } catch (err) {
      if (mine !== token) return;
      if (err instanceof ApiError && ['slot_changed', 'name_taken', 'set_full'].includes(err.code)) await read(req);
      if (view === req) addFailure = slotProblem(err, clean(next ?? name));
    } finally {
      if (view === req) addBusy = false;
    }
  }

  /** Every page of the set's names, in order, a few at a time; a page that fails is asked once more. */
  async function namePages(setId: string, signal: AbortSignal) {
    const ask = (page: number) => twice(() => gql(SET_SLOTS, { id: setId, page, perPage: SET_PAGE }, fetchWith(signal)), signal);
    const all = [await ask(1)];
    const last = Math.ceil(all[0].setEmotes.total / SET_PAGE);
    let next = 2;
    await Promise.all(
      Array.from({ length: PAGES_AT_ONCE }, async () => {
        while (next <= last && !signal.aborted) {
          const page = next++;
          all[page - 1] = await ask(page);
        }
      }),
    );
    return all;
  }

  async function read(req: NamesRequest) {
    const mine = ++token;
    reading?.abort();
    const ctl = (reading = new AbortController());
    loading = true;
    loadProblem = '';
    try {
      const pages = await namePages(req.set.id, ctl.signal);
      if (mine !== token) return;
      const first = pages[0];
      slots = pages.flatMap((r) => r.setEmotes.items.map((m) => ({ name: m.name, id: m.emote.id })));
      capacity = first.set?.capacity ?? null;
      used = first.set?.slotsUsed ?? first.setEmotes.total;
      rows = slots.filter((s) => s.id === req.emote.id).map((s) => ({ name: s.name, draft: s.name, busy: false, failure: '' }));
      // Not in the set yet: the emote's own name (or the clashing one) is ready to add.
      if (!addText && (!rows.length || req.start)) addText = req.start ?? req.emote.name;
    } catch (err) {
      // The pages still on their way when one failed twice.
      ctl.abort();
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
    if (quick && !editNew) { cancelEl?.focus(); return; }
    if (rows.length && !view?.start) listEl?.querySelector<HTMLInputElement>('input')?.focus();
    else {
      addEl?.focus();
      addEl?.select();
    }
  }

  async function begin(req: NamesRequest) {
    view = req;
    editNew = false;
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
    reading?.abort();
    closeNames();
  }

  function follow(change: Parameters<NonNullable<NamesRequest['onchange']>>[0], req: NamesRequest) {
    void req.onchange?.(change);
  }

  function advance(req: NamesRequest) {
    if (req.next) req.next();
    else dlg.close();
  }

  async function add() {
    const req = view;
    if (!req || busy || loading || addProblem) return;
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
      editNew = false;
      removed = null;
      said = name === req.emote.name ? `Added ${clean(name)} to ${setLabel}.` : `Added as ${clean(name)}.`;
      follow({ kind: 'add', id: req.emote.id, name }, req);
      if (req.start && view === req) {
        notify(said);
        advance(req);
      }
    } catch (err) {
      if (err instanceof ApiError && err.code === 'name_taken' && view === req) await read(req);
      addFailure = slotProblem(err, clean(n), isMine(n));
    } finally {
      addBusy = false;
      await tick();
      addEl?.focus();
    }
  }

  async function save(row: Row) {
    const req = view;
    if (!req || busy || !dirty(row) || rowProblem(row)) return;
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
    if (!req || busy) return;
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
  {#snippet heading()}
    {#if quick && clash}<bdi>{clean(clash.name)}</bdi> is taken in <bdi>{setLabel}</bdi>
    {:else if editNew && view?.start}Add to <bdi>{setLabel}</bdi>
    {:else}Names in <bdi>{setLabel}</bdi>{/if}
  {/snippet}
  {#if view}
    <div class="head">
      {#if view.emote.picture}<Thumb emote={view.emote.picture} name={clean(own)} box={48} />{:else}<span class="pic-none" aria-hidden="true"></span>{/if}
      <p class="sub">
        {#if quick || editNew}<span class="lbl">New emote</span>{/if}
        <bdi class="own">{clean(own)}</bdi>{#if view.emote.owner}<span class="by">{` by `}<bdi>{clean(view.emote.owner)}</bdi></span>{/if}
      </p>
      {#if capacity !== null}<span class="count ui-mono"><Capacity {used} {capacity} /></span>{/if}
    </div>

    {#if !quick && !(editNew && view.start && !rows.length && !loadProblem)}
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
                aria-label="Name {clean(row.name)}"
                aria-invalid={problem ? 'true' : undefined}
                aria-describedby={problem ? `${uid}-row${i}` : undefined}
                disabled={row.busy || addBusy}
              />
              {#if row.name === own}<span class="chip">Original name</span>{/if}
              </span>
              {#if canSave}
                <button class="ui-btn primary" type="button" disabled={busy} onclick={() => save(row)}>{row.busy ? 'Saving…' : 'Save'}</button>
              {/if}
              <button class="ui-icon remove" type="button" aria-label="Remove {clean(row.name)}" title="Remove {clean(row.name)}" disabled={busy} onclick={() => remove(row)}>
                <Icon name="trash" size={16} />
              </button>
            </div>
            {#if problem}<span class="ui-error" id="{uid}-row{i}" role="alert">{problem}</span>{/if}
          </li>
        {/each}
      </ul>
    {/if}

    {/if}
    {#if removed}
      {@const back = removed}
      <p class="undo">Removed <bdi>{clean(back)}</bdi>. <button class="link" type="button" onclick={() => view && undo(view, back)}>Undo</button></p>
    {/if}

    {#if !quick || editNew}
    <label class="lbl" for="{uid}-add">{rows.length ? 'Add another name' : editNew ? 'Add under this name' : 'Add to this set'}</label>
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
        disabled={addBusy || (loading && !rows.length && !loadProblem)}
      />
      <button class="ui-btn secondary" type="button" disabled={busy || !addText.trim() || !!addProblem || loading} onclick={add}>
        {addBusy ? 'Adding…' : rows.length || editNew ? 'Add' : `Add to ${setLabel}`}
      </button>
    </div>
    {#if addProblem}
      <span class="ui-error" id="{uid}-add-note" role="alert">{addProblem}</span>
    {:else}
      <span class="ui-hint" id="{uid}-add-note">Each name takes a slot.</span>
    {/if}
    {:else if addFailure}
      <span class="ui-error" role="alert">{addFailure}</span>
    {/if}
    {#if clash && !loading && !loadProblem}
      <section class="conflict" aria-label="Name conflict">
        <div class="head">
          {#if previous?.picture}<Thumb emote={previous.picture} name="" box={40} />{:else}<span class="pic-none small" aria-hidden="true"></span>{/if}
          <div class="current">
            <span class="lbl">In this set</span>
            <bdi class="own">{clean(previous?.name ?? clash.name)}</bdi>
            {#if previous?.owner} by <bdi>{clean(previous.owner)}</bdi>{/if}
          </div>
          <button type="button" class="ui-btn secondary small" disabled={busy || editing}
            onclick={() => resolveClash(false)}>Replace</button>
        </div>
        {#if full}
          <span class="ui-hint">This set is full. Free a slot to keep both.</span>
        {:else}
          <div class="choices">
            <button class="ui-btn secondary small" type="button" disabled={busy}
              onclick={async () => { renaming = false; editNew = quick; await tick(); addEl?.focus(); addEl?.select(); }}>Rename new</button>
            <button class="ui-btn secondary small" type="button" disabled={busy || editing} aria-expanded={renaming}
              onclick={async () => { editNew = false; renaming = !renaming; await tick(); keepEl?.focus(); }}>Rename existing</button>
          </div>
          {#if renaming}
            <label for="{uid}-keep" class="ui-hint">Keep the existing emote as</label>
            <div class="row">
              <input id="{uid}-keep" class="ui-input" bind:this={keepEl} bind:value={keepText} maxlength="100"
                disabled={busy} autocomplete="off" spellcheck="false" oninput={() => (addFailure = '')}
                onkeydown={(e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); void resolveClash(true); } }} />
              <button class="ui-btn primary small" type="button" disabled={busy || editing || !keepText.trim() || !!keepProblem}
                onclick={() => resolveClash(true)}>Keep both</button>
            </div>
            {#if keepProblem}<span class="ui-error" role="alert">{keepProblem}</span>{/if}
          {/if}
        {/if}
      </section>
    {/if}
    <p class="sr-only" role="status">{said}</p>
  {/if}
  {#snippet footer()}
    {#if view?.next}<button class="ui-btn secondary" type="button" disabled={busy} onclick={view.next}>Skip</button>{/if}
    <button bind:this={cancelEl} class="ui-btn {clash || editNew ? 'secondary' : 'primary'}" type="button" disabled={busy} onclick={() => dlg.close()}>{clash || editNew ? 'Cancel' : 'Done'}</button>
  {/snippet}
</Dialog>

<style>
  :global(.names-dialog .ui-dialog-title) { overflow-wrap: anywhere; }
  .conflict { display: grid; gap: 10px; margin-top: 12px; padding: 12px; border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface-2); }
  .conflict .head { margin: 0; }
  .pic-none.small { width: 40px; height: 40px; background: var(--border); }
  .current { flex: 1; min-width: 0; overflow-wrap: anywhere; font-size: var(--t-small); color: var(--muted); }
  .choices { display: flex; flex-wrap: wrap; gap: 6px; }
  .choices button { flex: 1 1 auto; }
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
