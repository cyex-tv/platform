<script lang="ts">
  // The one modal dialog (the .ui-dialog look from tool.css): a native <dialog>, so focus stays
  // inside, the page behind is inert, Escape closes it and focus goes back to what opened it.
  // `busy` locks it while something is being sent: Escape and a click outside do nothing. A click
  // outside closing it, its size holding from the moment it opens and the page behind not
  // scrolling are the same for every pop-up (lib/shell/dialogs.ts and app.css).
  //   <Dialog bind:this={dlg} title="New set" {busy} onsubmit={save}>
  //     …fields…
  //     {#snippet footer()}<button …>Cancel</button>…{/snippet}
  //   </Dialog>      dlg.open()   dlg.close()
  // With `onsubmit` the content sits in a <form novalidate>. Without `title` pass `label`
  // (the accessible name). `bare` leaves out the .body wrapper (content that brings its own).
  // `guard` is "this form has unsaved changes": the first Escape or click outside then asks
  // (Keep editing / Discard) in the footer's place instead of closing; a second one discards.
  // The caller's own Cancel button still closes at once: pressing it is the answer. In a `bare`
  // dialog the question comes after the content and hides the content's own footer while it shows.
  import { tick, type Snippet } from 'svelte';

  type Props = {
    title?: string;
    /** A title with markup in it, in place of `title`; it is wrapped in the h2. */
    heading?: Snippet;
    /** The accessible name when there is no visible `title`. */
    label?: string;
    /** Id for the title (aria-labelledby); one is made when left out. */
    titleId?: string;
    describedby?: string;
    wide?: boolean;
    /** Extra class on the <dialog>, for the caller's own styles (via :global). */
    class?: string;
    busy?: boolean;
    /** There are unsaved changes: Escape and a click outside ask once before closing. */
    guard?: boolean;
    /** Esc was pressed. Call `event.preventDefault()` to keep the dialog open. */
    oncancel?: (e: Event) => void;
    onclose?: () => void;
    onsubmit?: (e: SubmitEvent) => void;
    bare?: boolean;
    children?: Snippet;
    footer?: Snippet;
  };
  let { title, heading, label, titleId, describedby, wide = false, class: className = '', busy = false, guard = false, oncancel, onclose, onsubmit, bare = false, children, footer }: Props = $props();

  const generated = $props.id();
  const headingId = $derived(titleId ?? `${generated}-title`);
  let dialog: HTMLDialogElement;

  let opener: HTMLElement | null = null;
  let asking = $state(false);
  let keep = $state<HTMLButtonElement>();

  export function open() {
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    asking = false;
    dialog.showModal();
  }
  export function close() {
    dialog.close();
  }
  /**
   * What Escape does, asked from code: nothing while busy, the discard question first when `guard`
   * is on, otherwise it closes. For a field that handles Escape itself (closing its own list first)
   * and passes the next one on: a browser lets only one Escape through without a click or key in
   * between, so the second would otherwise be swallowed.
   */
  export function requestClose() {
    if (busy || !dialog?.open) return;
    if (guard && !asking) {
      asking = true;
      void tick().then(() => keep?.focus());
      return;
    }
    close();
  }
  /** The <dialog> itself, for queries inside it. */
  export function element() {
    return dialog;
  }
  export function isOpen() {
    return !!dialog?.open;
  }

  function closed() {
    // The browser returns focus on its own; this covers the ones that don't (and a test DOM).
    if (opener?.isConnected && document.activeElement !== opener) opener.focus();
    opener = null;
    asking = false;
    onclose?.();
  }

  function cancel(e: Event) {
    if (busy) {
      e.preventDefault();
      return;
    }
    if (guard && !asking) {
      e.preventDefault();
      asking = true;
      void tick().then(() => keep?.focus());
      return;
    }
    oncancel?.(e);
  }
  function stay() {
    asking = false;
    // Back to the first field, where the typing was.
    dialog.querySelector<HTMLElement>('.body input, .body textarea, .body select, .body button')?.focus();
  }
</script>

<dialog
  class={['ui-dialog', className]}
  class:wide
  class:asking-bare={asking && bare}
  bind:this={dialog}
  aria-labelledby={title || heading ? headingId : titleId}
  aria-label={title || heading ? undefined : label}
  aria-describedby={describedby}
  oncancel={cancel}
  onclose={closed}
>
  {#snippet content()}
    {#if bare}
      {@render children?.()}
    {:else}
      <div class="body">
        {#if title}<h2 class="ui-dialog-title" id={headingId}>{title}</h2>{:else if heading}<h2 class="ui-dialog-title" id={headingId}>{@render heading()}</h2>{/if}
        {@render children?.()}
      </div>
    {/if}
    {#if asking}
      <footer class="ask" role="alert">
        <span class="q">Discard your changes?</span>
        <button class="ui-btn secondary" type="button" bind:this={keep} onclick={stay}>Keep editing</button>
        <button class="ui-btn danger" type="button" onclick={close}>Discard</button>
      </footer>
    {:else if footer}<footer>{@render footer()}</footer>{/if}
  {/snippet}
  {#if onsubmit}
    <form {onsubmit} novalidate>{@render content()}</form>
  {:else}
    {@render content()}
  {/if}
</dialog>

<style>
  .wide { width: min(640px, calc(100vw - 24px)); }
  .ask { align-items: center; }
  /* A bare dialog's content brings its own footer: while the question shows, it takes that footer's place. */
  .asking-bare :global(footer:not(.ask)) { display: none; }
  .q { flex: 1 1 auto; min-width: 0; font-size: var(--t-small); font-weight: 600; }
</style>
