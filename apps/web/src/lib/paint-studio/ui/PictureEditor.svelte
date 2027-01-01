<script lang="ts">
  import { onMount } from 'svelte';
  import { LIMITS } from '../format';
  import Confirm from '$lib/tool/Confirm.svelte';
  let { file, apply, cancel }: {
    file: File;
    apply: (file: File) => Promise<void>;
    cancel: () => void;
  } = $props();
  let dialog: HTMLDialogElement;
  let editor = $state<{ dirty(): boolean; open(file: File): void }>();
  let saving = $state(false);
  let error = $state('');
  const module = import('$lib/editor/Editor.svelte');
  onMount(() => dialog.showModal());

  async function finish(result: File) {
    if (saving) return;
    saving = true;
    try {
      await apply(result);
      cancel();
    } catch {
      error = 'Couldn’t apply that picture. Try a smaller size.';
    } finally {
      saving = false;
    }
  }
</script>

<dialog class="ui-dialog picture-editor" bind:this={dialog} aria-label="Edit paint picture"
  oncancel={(e) => { e.preventDefault(); if (!saving && !editor?.dirty()) cancel(); }}>
  <header>
    <strong>Edit paint picture</strong>
    <!-- Why it opened here, for a file too big to take as it is. -->
    {#if file.size > LIMITS.imageMaxBytes}<span>This file is over 8 MB. Save a smaller one here.</span>{/if}
    {#if error}<span role="alert">{error}</span>{/if}
    {#if editor?.dirty()}
      <Confirm label="Cancel" confirm="Click again: Discard edits" onconfirm={cancel} busy={saving} />
    {:else}
      <button class="ui-btn secondary" type="button" disabled={saving} onclick={cancel}>Cancel</button>
    {/if}
  </header>
  <div class="body" inert={saving}>
    {#await module}
      <p role="status">Opening editor…</p>
    {:then m}
      <m.default bind:this={editor} paint initial={file} oncontinue={finish} />
    {:catch}
      <p role="alert">Couldn’t load the editor. Close it and try again.</p>
    {/await}
  </div>
</dialog>

<style>
  dialog.picture-editor { width: min(1500px, 96vw); max-width: 96vw; height: 94dvh; max-height: 94dvh; padding: 0; }
  dialog[open] { display: grid; grid-template-rows: auto minmax(0, 1fr); }
  header { display: flex; align-items: center; justify-content: space-between; padding: 8px 14px; gap: 10px; border-bottom: 1px solid var(--border); }
  .body { min-width: 0; min-height: 0; overflow: auto; overscroll-behavior: contain; }
</style>
