<script lang="ts">
  // The sign-up prompt (ADR 0043): once signed in, when the import prompt wasn't dismissed yet and
  // some platform has emotes of yours to bring in, a small dialog offers to import them. Import
  // opens the import dialog; Not now, Esc or a click outside only close it. Either way it is
  // dismissed for good (`dismissImportPrompt`): the profile's "Import from other platforms" stays.
  // Nothing to import: it never shows (and isn't dismissed, so it can show once there is).
  import { onMount, tick } from 'svelte';
  import { gql } from '$lib/api';
  import Dialog from '$lib/components/Dialog.svelte';
  import { DISMISS_IMPORT_PROMPT, IMPORT_SOURCES } from '$lib/queries';
  import { session } from '$lib/tool/session.svelte';
  import { promptAllowedOn, promptText, shouldPrompt } from './flow';
  import { openImport } from './import.svelte';

  // `path` is where the visitor is. The prompt waits (it does not give up) while the page is one where it
  // would be in the way, or another dialog is open, and shows on the next navigation that allows it.
  let { path = '/' }: { path?: string } = $props();

  let dlg = $state<Dialog>();
  let text = $state('');
  let wanted = $state(false);
  let shown = false;
  let dismissed = false;

  onMount(() => {
    let gone = false;
    (async () => {
      // Whether it was dismissed already comes with the account (`Me`): no request of its own.
      const seen = session.me?.importPromptSeen ?? true;
      if (seen || gone) return;
      const sources = (await gql(IMPORT_SOURCES, {})).importSources;
      if (gone || !shouldPrompt(seen, sources)) return;
      text = promptText(sources);
      wanted = true;
    })().catch(() => {});
    return () => (gone = true);
  });

  $effect(() => {
    if (!wanted || shown || !promptAllowedOn(path)) return;
    let stale = false;
    void tick().then(() => {
      // Another pop-up is open (the upload dialog, sign-in): not now; it asks again on the next page.
      if (stale || shown || document.querySelector('dialog[open]')) return;
      shown = true;
      dlg?.open();
    });
    return () => (stale = true);
  });

  function dismiss() {
    if (dismissed) return;
    dismissed = true;
    if (session.me) session.me.importPromptSeen = true;
    void gql(DISMISS_IMPORT_PROMPT, {}).catch(() => {});
  }

  function accept() {
    dismiss();
    dlg?.close();
    openImport();
  }
</script>

<Dialog bind:this={dlg} title="Import your emotes" describedby="import-prompt-text" onclose={dismiss}>
  <p id="import-prompt-text" class="text">{text} Bring them over?</p>
  <p class="fine">You pick what comes. Their statuses on those platforms carry over where they can.</p>
  {#snippet footer()}
    <button class="ui-btn ghost" type="button" onclick={() => dlg?.close()}>Not now</button>
    <button class="ui-btn primary" type="button" onclick={accept}>Import</button>
  {/snippet}
</Dialog>

<style>
  .text { margin: 0; line-height: 1.5; }
  .fine { margin: 0; color: var(--muted); font-size: var(--t-small); }
</style>
