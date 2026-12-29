<script lang="ts">
  // The sign-up prompt (ADR 0043): on an account's first day a small dialog offers to bring over emotes
  // uploaded on 7TV, BTTV or FFZ. It says which of your user IDs goes to whom, and nobody is asked about
  // you before you say yes, so it can't know whether there is anything to bring. It is asked once per
  // account, not per browser (owner rule, 2026/12/05): the account keeps that it was settled
  // (`dismissImportPrompt`) from the moment the dialog opens, so another device or cleared cookies never
  // bring it up. The API also counts it as seen for any account older than a day. The profile's "Import
  // from other platforms" stays.
  import { tick } from 'svelte';
  import { gql } from '$lib/api';
  import Dialog from '$lib/components/Dialog.svelte';
  import { DISMISS_IMPORT_PROMPT } from '$lib/queries';
  import { session } from '$lib/tool/session.svelte';
  import { lookupText, promptAllowedOn } from './flow';
  import { openImport } from './import.svelte';

  // `path` is where the visitor is. The prompt waits (it does not give up) while the page is one where it
  // would be in the way, or another dialog is open, and shows on the next navigation that allows it.
  let { path = '/' }: { path?: string } = $props();

  let dlg = $state<Dialog>();
  let shown = false;
  let dismissed = false;
  const sent = $derived(lookupText((session.me?.identities ?? []).map((i) => i.platform)));

  $effect(() => {
    // Whether it was dismissed already comes with the account (`Me`): no request of its own.
    if (shown || !sent || (session.me?.importPromptSeen ?? true) || !promptAllowedOn(path)) return;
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
    dlg?.close();
    openImport(true);
  }
</script>

<Dialog bind:this={dlg} title="Import your emotes" describedby="import-prompt-text import-prompt-sent">
  <p id="import-prompt-text" class="text">Did you upload emotes on other platforms? You can bring them here and pick what comes.</p>
  <p id="import-prompt-sent" class="fine">{sent}</p>
  {#snippet footer()}
    <button class="ui-btn ghost" type="button" onclick={() => dlg?.close()}>Not now</button>
    <button class="ui-btn primary" type="button" onclick={accept}>Look for my emotes</button>
  {/snippet}
</Dialog>

<style>
  .text { margin: 0; line-height: 1.5; }
  .fine { margin: 0; color: var(--muted); font-size: var(--t-small); }
</style>
