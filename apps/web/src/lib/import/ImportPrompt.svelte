<script lang="ts">
  // The sign-up prompt (ADR 0043): on an account's first day a dialog offers to bring over emotes
  // uploaded on 7TV, BTTV or FFZ. It says which of your user IDs goes to whom, and nobody is asked about
  // you before you say yes, so it can't know whether there is anything to bring. It is asked once per
  // account, not per browser (owner rule, 2026/12/05): the account keeps that it was settled
  // (`dismissImportPrompt`) from the moment the dialog opens, so another device or cleared cookies never
  // bring it up. The API also counts it as seen for any account older than a day. The profile's "Import
  // from other platforms" stays.
  import { tick } from 'svelte';
  import { gql } from '$lib/api';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { DISMISS_IMPORT_PROMPT } from '$lib/queries';
  import SubArt from '$lib/subscription/SubArt.svelte';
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

<Dialog bind:this={dlg} bare class="import-prompt-dlg" titleId="import-prompt-title" describedby="import-prompt-text import-prompt-sent">
  <div class="grid">
    <div class="stage"><div class="piece"><SubArt kind="import" /></div></div>
    <div class="copy">
      <p class="kicker">Welcome to cyex.tv</p>
      <h2 class="ui-dialog-title big" id="import-prompt-title">Bring your emotes with you</h2>
      <p class="text" id="import-prompt-text">Did you upload emotes on other platforms? Copy them to cyex.tv in one go instead of uploading each one again.</p>
      <ul class="facts" aria-label="How it works">
        <li><Icon name="check" size={15} />You pick which ones come</li>
        <li><Icon name="shield" size={15} />Only your own uploads, and some wait for review</li>
        <li><Icon name="user" size={15} />You can also do it later from your profile</li>
      </ul>
      <p class="sent" id="import-prompt-sent">{sent}</p>
    </div>
  </div>
  <footer>
    <button class="ui-btn ghost" type="button" onclick={() => dlg?.close()}>Not now</button>
    <button class="ui-btn primary" type="button" onclick={accept}>Look for my emotes</button>
  </footer>
</Dialog>

<style>
  /* Laid out as the campaign pop-up (CampaignPopup.svelte): the picture beside the words, above them on phones. */
  :global(.ui-dialog.import-prompt-dlg) { width: min(760px, calc(100vw - 24px)); }
  .grid { display: grid; grid-template-columns: minmax(0, 320px) minmax(0, 1fr); }
  .stage { display: grid; place-items: center; min-height: 360px; background: var(--bg); border-right: 1px solid var(--border); overflow: hidden; }
  .piece { width: min(100%, 320px); aspect-ratio: 1; }
  .copy { display: grid; align-content: center; justify-items: start; gap: 10px; padding: 28px 24px 24px; min-width: 0; }
  p { margin: 0; }
  .kicker { font-size: var(--t-small); font-weight: 500; color: var(--muted); }
  .big { font-size: clamp(22px, 2.4vw, 28px); line-height: 1.15; letter-spacing: -.02em; text-wrap: balance; }
  .text { font-size: var(--t-ui); line-height: 1.5; color: var(--muted); max-width: 46ch; text-wrap: pretty; }
  .facts { list-style: none; margin: 6px 0; padding: 0; display: grid; gap: 8px; }
  .facts li { display: flex; align-items: flex-start; gap: 8px; font-size: var(--t-small); font-weight: 600; line-height: 1.4; }
  .facts li :global(svg) { flex: none; margin-top: 2px; color: var(--dim); }
  .sent { font-size: var(--t-small); line-height: 1.45; color: var(--muted); }
  @media (max-width: 639.98px) {
    .grid { grid-template-columns: minmax(0, 1fr); }
    .stage { min-height: 0; height: 200px; border-right: 0; border-bottom: 1px solid var(--border); }
    .piece { width: 200px; }
    .copy { padding: 18px 16px 16px; }
  }
  /* A short phone: a smaller picture, and the buttons side by side, so the text gets the room (the dialog scrolls, its footer stays in view). */
  @media (max-width: 639.98px) and (max-height: 640px) {
    .stage { height: 120px; }
    .piece { width: 120px; }
    .copy { padding: 14px 16px 12px; gap: 8px; }
    footer { flex-wrap: nowrap; }
    footer :global(.ui-btn) { flex: 1 1 auto; padding-inline: 12px; }
  }
</style>
