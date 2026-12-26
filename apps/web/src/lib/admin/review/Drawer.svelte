<script lang="ts">
  // The inspector where the window has no room for it beside the queue: a panel sliding in from
  // the right (a sheet from the bottom on phones). A native modal <dialog>: focus stays inside,
  // Escape and a click on the backdrop close it, focus goes back to the card or row that opened
  // it. The page's keys (J/K, A, B, R, U) keep working while it is open.
  //   <Drawer bind:open label="Upload" onclose={…}>…</Drawer>
  // The content brings its own head with a close button (it calls `open = false` via its parent).
  import type { Snippet } from 'svelte';

  type Props = { open: boolean; label: string; onclose?: () => void; children: Snippet };
  let { open = $bindable(false), label, onclose, children }: Props = $props();

  let dialog = $state<HTMLDialogElement>();
  let opener: HTMLElement | null = null;
  $effect(() => {
    const d = dialog;
    if (!d) return;
    if (open && !d.open) {
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      d.showModal?.();
      if (!d.open) d.setAttribute('open', '');
    } else if (!open && d.open) {
      if (typeof d.close === 'function') d.close();
      else d.removeAttribute('open');
    }
  });
  function closed() {
    open = false;
    if (opener?.isConnected) opener.focus({ preventScroll: true });
    opener = null;
    onclose?.();
  }
  function onclick(ev: MouseEvent) {
    // A click on the backdrop (the dialog box itself, outside its content) closes it.
    if (ev.target === dialog) open = false;
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog class="drawer" bind:this={dialog} aria-label={label} onclose={closed} {onclick} data-drawer>
  <div class="body">{@render children()}</div>
</dialog>

<style>
  .drawer { position: fixed; inset: 0 0 0 auto; width: min(600px, 100vw); max-width: none; height: 100dvh; max-height: none; margin: 0; padding: 0;
    border: 0; border-left: 1px solid var(--border-strong); border-radius: 0; background: var(--surface); color: var(--text); box-shadow: var(--shadow-dialog);
    overscroll-behavior: contain; }
  /* In from the side over --base, out a little faster; allow-discrete on display and overlay lets the exit
     play before the dialog leaves the top layer, and the backdrop fades with it. */
  .drawer, .drawer::backdrop { --out: calc(var(--base) * .7);
    transition: opacity var(--out) ease-out, translate var(--out) ease-out, overlay var(--out) allow-discrete, display var(--out) allow-discrete; }
  .drawer { opacity: 0; translate: 24px 0; }
  .drawer::backdrop { background: var(--overlay); opacity: 0; }
  .drawer[open], .drawer[open]::backdrop { opacity: 1; transition-duration: var(--slow); }
  .drawer[open] { translate: 0 0; transition-timing-function: var(--ease), var(--ease), linear, linear; }
  @starting-style {
    .drawer[open] { opacity: 0; translate: 24px 0; }
    .drawer[open]::backdrop { opacity: 0; }
  }
  .body:focus-visible { outline: none; } /* the panel itself takes focus on opening; a ring down its sides says nothing */
  .body { height: 100%; overflow: auto; overscroll-behavior: contain; }
  /* The inspector's head sticks to the drawer's top, not under the site header. */
  .body :global(.adm-ip-head) { top: 0; background: var(--surface); }
  @media (max-width: 719.98px) {
    .drawer { inset: auto 0 0 0; width: 100vw; height: min(92dvh, 100dvh - 24px); border-left: 0; border-top: 1px solid var(--border-strong);
      border-radius: var(--radius-card) var(--radius-card) 0 0; }
    .drawer { translate: 0 24px; }
    @starting-style { .drawer[open] { translate: 0 24px; } }
  }
  /* Reduced motion: no travel, just the fade. */
  @media (prefers-reduced-motion: reduce) {
    :global(html:not([data-motion='full'])) .drawer, :global(html:not([data-motion='full'])) .drawer[open] { translate: 0 0; transition-duration: var(--base); }
    :global(html:not([data-motion='full'])) .drawer::backdrop { transition-duration: var(--base); }
  }
</style>
