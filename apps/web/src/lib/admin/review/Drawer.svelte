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
  .drawer[open] { animation: in-right var(--slow) var(--ease); }
  .drawer::backdrop { background: var(--overlay); }
  .body { height: 100%; overflow: auto; overscroll-behavior: contain; }
  /* The inspector's head sticks to the drawer's top, not under the site header. */
  .body :global(.adm-ip-head) { top: 0; background: var(--surface); }
  @keyframes in-right { from { transform: translateX(24px); opacity: 0; } }
  @keyframes in-up { from { transform: translateY(24px); opacity: 0; } }
  @media (max-width: 719.98px) {
    .drawer { inset: auto 0 0 0; width: 100vw; height: min(92dvh, 100dvh - 24px); border-left: 0; border-top: 1px solid var(--border-strong);
      border-radius: var(--radius-card) var(--radius-card) 0 0; }
    .drawer[open] { animation-name: in-up; }
  }
  @media (prefers-reduced-motion: reduce) { .drawer[open] { animation: fade var(--base) ease-out; } }
  @keyframes fade { from { opacity: 0; } }
</style>
