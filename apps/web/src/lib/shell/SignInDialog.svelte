<script lang="ts">
  // The sign-in pop-up (lib/shell/signin.svelte.ts): a close button over SignInChoices (the mark,
  // the heading, the two platforms and the notes). Opens when `signin.open` is set, and sets it back when closed any way.
  import { afterNavigate } from '$app/navigation';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import SignInChoices from './SignInChoices.svelte';
  import { signin } from './signin.svelte';

  let dlg: Dialog;
  // Following one of its links (the terms, account settings) leaves the pop-up behind.
  afterNavigate(() => {
    signin.open = false;
  });
  $effect(() => {
    if (signin.open && !dlg.isOpen()) dlg.open();
    else if (!signin.open && dlg.isOpen()) dlg.close();
  });
</script>

<Dialog bind:this={dlg} class="signin-dialog" titleId="signin-dialog-h" bare onclose={() => (signin.open = false)}>
  <div class="body">
    <button type="button" class="x" aria-label="Close" title="Close" onclick={() => dlg.close()}><Icon name="x" size={16} /></button>
    <SignInChoices back={signin.back} titleId="signin-dialog-h" />
  </div>
</Dialog>

<style>
  :global(.ui-dialog.signin-dialog) { width: min(400px, calc(100vw - 24px)); }
  .body { position: relative; padding: 32px 24px 20px; }
  .x { position: absolute; top: 10px; right: 10px; display: inline-grid; place-items: center; width: 32px; height: 32px; padding: 0; border: 0;
    border-radius: var(--radius-btn); background: none; color: var(--muted); cursor: pointer; }
  .x:active { opacity: .6; transition: none; }
  @media (hover: hover) and (pointer: fine) { .x:hover { background: var(--surface-hover); color: var(--text); } }
</style>
