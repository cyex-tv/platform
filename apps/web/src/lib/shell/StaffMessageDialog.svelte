<script lang="ts">
  // A staff message in full. Pop-ups open by themselves, oldest first, one at a time, as soon as the
  // site is open (never over another dialog, the sign-in pages or a checkout return); the banner's
  // "Read" and the inbox open the same window. Closing it any way closes every place it showed in.
  import { tick, untrack } from 'svelte';
  import { page } from '$app/state';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean, date } from '$lib/format';
  import { staffMessages, type StaffMessage } from './staff-messages.svelte';

  let dlg = $state<Dialog>();
  /** On screen: kept while it shows, so a fresh read doesn't swap it under the reader. */
  let shown = $state.raw<StaffMessage | null>(null);
  let owner: string | null = null;
  let another = false;
  let gotIt = $state<HTMLButtonElement>();

  const blocked = $derived(/^\/(signin|authorize|activate|restore|redeem)(\/|$)/.test(page.url.pathname) || page.url.searchParams.has('checkout'));
  const candidate = $derived(staffMessages.reading ?? (blocked ? null : (staffMessages.popups[0] ?? null)));
  const warning = $derived(shown?.tone === 'WARNING');

  // Another dialog, or Polar's checkout window (no <dialog>, it marks the body).
  const busy = () => !!document.querySelector('dialog[open]') || document.body.classList.contains('polar-no-scroll');

  $effect(() => {
    if (!candidate || shown) return;
    const m = candidate;
    let stale = false;
    let settle: ReturnType<typeof setTimeout> | undefined;
    const tryOpen = () => {
      if (stale || shown || busy()) return;
      shown = m;
      owner = untrack(() => staffMessages.account);
      another = true;
      void tick().then(() => {
        dlg?.open();
        gotIt?.focus();
      });
    };
    const look = () => {
      clearTimeout(settle);
      if (!busy()) settle = setTimeout(tryOpen, 450);
    };
    const opens = new MutationObserver(look);
    opens.observe(document.body, { subtree: true, attributes: true, attributeFilter: ['open'] });
    const checkout = new MutationObserver(look);
    checkout.observe(document.body, { attributes: true, attributeFilter: ['class'] });
    // The next one waits for the last one's exit.
    settle = setTimeout(tryOpen, another ? 450 : 0);
    return () => {
      stale = true;
      clearTimeout(settle);
      opens.disconnect();
      checkout.disconnect();
    };
  });

  // Signed out or another account: gone from the screen, and nothing is closed for them.
  $effect(() => {
    if (shown && staffMessages.account !== owner) {
      shown = null;
      dlg?.close();
    }
  });

  function closed() {
    const m = shown;
    shown = null;
    if (!m || staffMessages.account !== owner) return;
    if (staffMessages.reading?.id === m.id) staffMessages.reading = null;
    staffMessages.closeAll(m);
  }
</script>

<Dialog bind:this={dlg} bare class={warning ? 'staff-dlg warning' : 'staff-dlg'} titleId="staff-msg-title" describedby="staff-msg-text" onclose={closed}>
  {#if shown}
    <div class="head">
      {#if warning}<span class="warn"><Icon name="flag" size={18} /><span class="sr-only">Warning</span></span>{/if}
      <h2 class="ui-dialog-title" id="staff-msg-title" dir="auto"><bdi>{clean(shown.title)}</bdi></h2>
    </div>
    <p class="from">
      {#if shown.senderName}From <bdi>{clean(shown.senderName)}</bdi>{:else}From cyex.tv{/if}
      {#if date(shown.createdAt)}<time datetime={shown.createdAt}>{date(shown.createdAt)}</time>{/if}
    </p>
    <!-- A long text scrolls here, by keyboard too. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <p class="text" id="staff-msg-text" dir="auto" tabindex="0">{shown.text}</p>
    <footer>
      <button class="ui-btn primary" type="button" bind:this={gotIt} onclick={() => dlg?.close()}>Got it</button>
    </footer>
  {/if}
</Dialog>

<style>
  :global(.ui-dialog.staff-dlg) { width: min(460px, calc(100vw - 24px)); }
  /* A warning tints the whole window. */
  :global(.ui-dialog.staff-dlg.warning), :global(.ui-dialog.staff-dlg.warning footer) { background: color-mix(in srgb, var(--yellow) 9%, var(--elevated)); }
  .head { display: flex; align-items: flex-start; gap: 10px; padding: 16px 16px 0; }
  .head h2 { flex: 1; min-width: 0; }
  .warn { flex: none; display: inline-flex; margin-top: 2px; color: var(--yellow); }
  .from { display: flex; flex-wrap: wrap; gap: 4px 12px; margin: 0; padding: 6px 16px 0; font-size: var(--t-fine); color: var(--muted); overflow-wrap: anywhere; }
  .text { margin: 0; max-height: min(320px, 50dvh); overflow-y: auto; overscroll-behavior: contain; padding: 12px 16px 16px; font-size: var(--t-ui); line-height: 1.5; color: var(--text); white-space: pre-line; overflow-wrap: anywhere; }
  .text:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
</style>
