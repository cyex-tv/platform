<script lang="ts">
  // "Add as…" (lib/sets/add-as.svelte.ts; one for the whole site, in the root layout): one name
  // field, checked as you type against the name rules (and the set's names when the opener knows
  // them), then the add. A refusal (the name is taken, this emote already has it there, the set
  // is full) shows under the field, where it is seen.
  import { tick, untrack } from 'svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import LimitNote from '$lib/components/LimitNote.svelte';
  import { clean } from '$lib/format';
  import { liveNameProblem } from '$lib/name-rules.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { addAs, addToSet, closeAddAs, slotProblem } from './add-as.svelte';

  const uid = $props.id();
  let dlg: Dialog;
  let input = $state<HTMLInputElement>();
  let name = $state('');
  let busy = $state(false);
  let failure = $state('');
  let tried = $state(false);

  const req = $derived(addAs.request);
  // What the dialog shows: the last request, kept while it fades out after closing.
  let view = $state<{ own: string; setLabel: string } | null>(null);
  const own = $derived(req ? req.emote.name : '');
  const local = $derived.by(() => {
    if (!req) return null;
    const n = name.trim();
    const problem = liveNameProblem(n);
    if (problem) return problem;
    if (req.names?.has(n)) return `This set already has an emote called ${n}.`;
    return null;
  });
  const shown = $derived(failure || (tried || name.trim() !== (req?.start ?? own) ? local : null));

  async function begin() {
    name = req?.start ?? own;
    view = req ? { own, setLabel: req.setLabel } : null;
    failure = '';
    tried = false;
    busy = false;
    dlg.open();
    await tick();
    input?.select();
  }

  $effect(() => {
    if (addAs.request && !dlg.isOpen()) untrack(() => void begin());
    else if (!addAs.request && dlg.isOpen()) dlg.close();
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (busy || !req) return;
    tried = true;
    failure = '';
    if (local) return;
    const n = name.trim();
    busy = true;
    try {
      if (req.send) await req.send(n);
      else await addToSet(req.setId, req.emote.id, n);
      const done = req.onadded;
      const label = req.setLabel;
      closeAddAs();
      notify(n === own ? `Added ${clean(n)} to ${label}.` : `Added ${clean(own)} to ${label} as ${clean(n)}.`);
      done?.(n);
    } catch (err) {
      failure = slotProblem(err, clean(n));
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:this={dlg} title="Add as…" titleId="{uid}-title" {busy} onsubmit={save} onclose={closeAddAs}>
  {#if view}
    <p class="lead">Add <bdi>{clean(view.own)}</bdi> to <bdi>{view.setLabel}</bdi> under a name of your own. The same emote can be in a set several times under different names; each takes a slot.</p>
    <label class="ui-field">
      <span class="ui-label">Name in this set</span>
      <input
        class="ui-input"
        bind:this={input}
        bind:value={name}
        oninput={() => (failure = '')}
        maxlength="100"
        autocomplete="off"
        spellcheck="false"
        aria-invalid={shown ? 'true' : undefined}
        aria-describedby={shown ? `${uid}-err` : undefined}
      />
      {#if shown}<span class="ui-error" id="{uid}-err" role="alert">{shown}</span>{:else}<LimitNote value={name} max={100} />{/if}
    </label>
  {/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={closeAddAs}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy}>{busy ? 'Adding…' : 'Add'}</button>
  {/snippet}
</Dialog>

<style>
  .lead { margin: 0 0 12px; font-size: var(--t-small); color: var(--muted); overflow-wrap: anywhere; }
</style>
