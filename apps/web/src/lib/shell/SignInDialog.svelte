<script lang="ts">
  // The sign-in pop-up (lib/shell/signin.svelte.ts): the title, a close button and the two
  // platforms. Opens when `signin.open` is set, and sets it back when closed any way.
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

<Dialog bind:this={dlg} class="signin-dialog" label="Sign in" bare onclose={() => (signin.open = false)}>
  <div class="body">
    <div class="head">
      <h2>Sign in</h2>
      <button type="button" class="x" aria-label="Close" title="Close" onclick={() => dlg.close()}><Icon name="x" size={16} /></button>
    </div>
    <SignInChoices back={signin.back} />
  </div>
</Dialog>

<style>
  :global(.ui-dialog.signin-dialog) { width: min(360px, calc(100vw - 24px)); }
  .body { display: grid; gap: 20px; padding: 20px; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  h2 { margin: 0; font-size: 1.05rem; font-weight: 700; }
  .x { display: inline-grid; place-items: center; width: 30px; height: 30px; margin: -6px -6px -6px 0; padding: 0; border: 0; border-radius: var(--radius-btn);
    background: none; color: var(--muted); cursor: pointer; }
  .x:active { opacity: .6; transition: none; }
  @media (hover: hover) and (pointer: fine) { .x:hover { background: var(--surface-hover); color: var(--text); } }
</style>
