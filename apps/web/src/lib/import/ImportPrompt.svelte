<script lang="ts">
  // The sign-up prompt (ADR 0043): on an account's first sign-in ever, when some platform has
  // emotes of theirs to bring in, a small dialog offers to import them. It is asked once per
  // account, not per browser (owner rule, 2026/12/05): the account keeps that it was settled
  // (`dismissImportPrompt`) from the moment the dialog opens, and also when every platform
  // answered and there is nothing to import, so another device, cleared cookies or emotes
  // uploaded elsewhere later never bring it up. The API also counts it as seen for any account
  // older than a day. The profile's "Import from other platforms" stays.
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
      if (gone) return;
      if (!shouldPrompt(seen, sources)) {
        // Every platform answered and has nothing: settled. One that couldn't be reached may still have some.
        if (!sources.some((s) => s.reason === 'PROVIDER_UNAVAILABLE')) dismiss();
        return;
      }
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
      // Settled as it opens: closing the tab on it doesn't bring it back on the next sign-in.
      dismiss();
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

<Dialog bind:this={dlg} title="Import your emotes" describedby="import-prompt-text">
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
