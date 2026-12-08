<script lang="ts">
  // The one view of a new batch's plain codes (the server keeps only hashes). Until the codes were
  // copied or downloaded, Esc does nothing, the way out asks first ("Close without saving") and
  // closing or reloading the tab asks the browser's own question; after that it closes normally.
  //   <CodesDialog bind:this={d} />   d.show('Launch giveaway', ['LAUNCH-AAAA-…'], csv)
  // With `csv` (codesCsv), Download .csv saves one row per code with what it gives. A custom code
  // (`custom`) stays on its batch, so the warning says it can be seen again; so do codes kept encrypted
  // (`revealable`, ADR 0059), which staff with codes.reveal can show again on the batch.
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { copy } from '$lib/clipboard.svelte';
  import { clean, count } from '$lib/format';
  import { codesFilename, codesText } from './shop';
  import { redeemLink } from '$lib/admin/shop-codes';

  let dialog: Dialog;
  let codesBox = $state<HTMLTextAreaElement>();
  let shown = $state<{ name: string; codes: string[]; csv: string | null; custom: boolean; revealable: boolean } | null>(null);
  let copied = $state<'idle' | 'copied' | 'failed'>('idle');
  let saved = $state(false);
  let asking = $state(false);

  export function show(name: string, codes: string[], csv: string | null = null, custom = false, revealable = false) {
    shown = { name, codes, csv, custom, revealable };
    copied = 'idle';
    linked = 'idle';
    // A custom code can be seen again on its batch, and kept codes by codes.reveal: closing needs no warning.
    saved = custom || revealable;
    asking = false;
    dialog.open();
  }

  function cancel(e: Event) {
    if (saved) return;
    e.preventDefault();
    asking = true;
  }

  async function copyAll() {
    if (!shown) return;
    let ok = await copy(codesText(shown.codes));
    if (!ok && codesBox) {
      // The clipboard API is off (an insecure address, a denied permission): copy the visible box, which a modal can focus.
      codesBox.focus();
      codesBox.select();
      try {
        ok = document.execCommand('copy');
      } catch {
        ok = false;
      }
    }
    copied = ok ? 'copied' : 'failed';
    if (ok) saved = true;
  }

  /** Links that share the codes, /redeem?code=XXXX, one per line. */
  let linked = $state<'idle' | 'copied' | 'failed'>('idle');
  async function copyLinks() {
    if (!shown) return;
    const ok = await copy(shown.codes.map((c) => redeemLink(c)).join('\n'));
    linked = ok ? 'copied' : 'failed';
    if (ok) saved = true;
  }

  function download(kind: 'txt' | 'csv' = 'txt') {
    if (!shown) return;
    const csv = kind === 'csv' && shown.csv;
    const url = URL.createObjectURL(
      new Blob([csv ? shown.csv ?? '' : codesText(shown.codes)], { type: csv ? 'text/csv;charset=utf-8' : 'text/plain;charset=utf-8' }),
    );
    const a = document.createElement('a');
    a.href = url;
    a.download = csv ? codesFilename(shown.name).replace(/\.txt$/, '.csv') : codesFilename(shown.name);
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    saved = true;
  }
</script>

<svelte:window
  onbeforeunload={(e) => {
    if (!shown || saved) return;
    e.preventDefault();
    e.returnValue = '';
  }}
/>

<Dialog wide bare bind:this={dialog} titleId="codes-title" oncancel={cancel} onclose={() => { shown = null; }}>
  {#if shown}
    <div class="body">
      <h2 id="codes-title">{count(shown.codes.length)} {shown.codes.length === 1 ? 'code' : 'codes'} for <bdi>{clean(shown.name)}</bdi></h2>
      {#if shown.custom}
        <p class="note">This is your own code. It stays on the batch, so you can copy it again later.</p>
      {:else if shown.revealable}
        <p class="note">These codes are kept encrypted: staff with Reveal codes can show them again on the batch. Copy or download them now to share them.</p>
      {:else}
        <p class="warn" role="alert"><strong>You won’t be able to view these codes again.</strong> Copy or download them before closing this window.</p>
      {/if}
      <label class="ui-field">
        <span class="ui-label">Codes</span>
        <textarea class="ui-input mono codes" bind:this={codesBox} readonly rows="10" wrap="off" onfocus={(e) => e.currentTarget.select()} value={shown.codes.join('\n')}></textarea>
      </label>
      <div class="ui-actions">
        <button class="ui-btn primary" type="button" onclick={copyAll}><Icon name={copied === 'copied' ? 'check' : 'copy'} size={15} />{copied === 'copied' ? 'Copied' : copied === 'failed' ? 'Couldn’t copy. Select the codes instead' : 'Copy all'}</button>
        <button class="ui-btn secondary" type="button" onclick={copyLinks}><Icon name={linked === 'copied' ? 'check' : 'link'} size={15} />{linked === 'copied' ? 'Copied' : linked === 'failed' ? 'Couldn’t copy' : shown.codes.length === 1 ? 'Copy link' : 'Copy links'}</button>
        <button class="ui-btn secondary" type="button" onclick={() => download('txt')}><Icon name="download" size={15} />Download .txt</button>
        {#if shown.csv}<button class="ui-btn secondary" type="button" onclick={() => download('csv')}><Icon name="download" size={15} />Download .csv</button>{/if}
      </div>
    </div>
    <footer>
      {#if saved}
        <button class="ui-btn primary" type="button" onclick={() => dialog.close()}>Done</button>
      {:else if asking}
        <p class="ask" role="alert">Close without saving? These codes can’t be shown again.</p>
        <button class="ui-btn secondary" type="button" onclick={() => (asking = false)}>Go back</button>
        <button class="ui-btn danger" type="button" onclick={() => dialog.close()}>Close anyway</button>
      {:else}
        <button class="ui-btn secondary" type="button" onclick={() => (asking = true)}>Close without saving</button>
      {/if}
    </footer>
  {/if}
</Dialog>

<style>
  .body { overflow-y: auto; overscroll-behavior: contain; }
  h2 { margin: 0; font-size: 18px; overflow-wrap: anywhere; }
  .mono { font-family: var(--font-mono); }
  .codes { resize: vertical; min-height: 160px; font-size: var(--t-small); white-space: pre; }
  .warn { margin: 0; padding: 10px 12px; border: 1px solid var(--red); border-radius: var(--radius); font-size: var(--t-small); line-height: 1.5; }
  .ask { margin: 0 auto 0 0; font-size: var(--t-small); color: var(--red); }
  .note { margin: 0; font-size: var(--t-small); line-height: 1.5; color: var(--muted); }
</style>
