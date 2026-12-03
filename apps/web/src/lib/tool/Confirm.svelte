<script lang="ts">
  // A destructive button that asks first: the click opens a small speech bubble beside it (a
  // tail points back at the button) holding the danger action, so the pointer has to move to
  // confirm and a double click can't. Escape, a click outside or focus leaving cancels (focus
  // back on the button); opened, focus lands on the action, so Enter confirms.
  //
  // The bubble is in the top layer (popover="manual") and placed with fixed coordinates from the
  // button's box, so it works inside dialogs and is never clipped; it opens on the side with
  // room and stays inside the window. The `confirm` text keeps its old form ("Click again to
  // delete"): the bubble shows its action ("Delete"), or the note after "Click again:".
  // `trigger` swaps the default button for the caller's own (a menu item with an icon): it gets
  // the props to spread on it.
  import { tick, type Snippet } from 'svelte';
  import { createAttachmentKey } from 'svelte/attachments';
  import { pop } from '$lib/motion';
  import { bubbleText } from './confirm';

  let {
    label,
    confirm,
    busy = false,
    small = false,
    onconfirm,
    trigger,
  }: { label: string; confirm: string; busy?: boolean; small?: boolean; onconfirm: () => void; trigger?: Snippet<[Record<string | symbol, unknown>]> } = $props();

  const id = $props.id();
  const text = $derived(bubbleText(confirm, label));
  let open = $state(false);
  let button = $state<HTMLElement>();
  let bubble = $state<HTMLDivElement>();
  let yes = $state<HTMLButtonElement>();
  let above = $state(false);
  let top = $state(0);
  let left = $state(0);
  let tail = $state(20);

  const EDGE = 8;
  const GAP = 8;
  const topLayer = typeof HTMLElement !== 'undefined' && 'showPopover' in HTMLElement.prototype;

  function close(refocus = false) {
    if (!open) return;
    open = false;
    if (refocus) button?.focus();
  }

  async function show() {
    open = true;
    await tick();
    if (!bubble) return;
    if (topLayer) {
      try {
        bubble.showPopover();
      } catch {}
    }
    place(true);
    yes?.focus({ preventScroll: true });
  }

  /** Fixed coordinates from the button's box; `flip` re-decides above or below (only on open). */
  function place(flip: boolean) {
    if (!bubble || !button || !open) return;
    const t = button.getBoundingClientRect();
    if (!flip && (t.bottom < 0 || t.top > innerHeight)) {
      close();
      return;
    }
    const w = bubble.offsetWidth;
    const h = bubble.offsetHeight;
    if (flip) {
      const below = innerHeight - t.bottom - GAP - EDGE;
      above = h > below && t.top - GAP - EDGE > below;
    }
    const x = Math.min(Math.max(t.left + t.width / 2 - w / 2, EDGE), Math.max(EDGE, innerWidth - EDGE - w));
    left = Math.round(x);
    tail = Math.round(Math.min(Math.max(t.left + t.width / 2 - x, 10), Math.max(10, w - 10)));
    top = Math.round(Math.max(EDGE, Math.min(above ? t.top - GAP - h : t.bottom + GAP, innerHeight - EDGE - h)));
  }

  $effect(() => {
    if (!open) return;
    let frame = 0;
    const follow = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => place(false));
    };
    addEventListener('scroll', follow, { passive: true, capture: true });
    addEventListener('resize', follow, { passive: true });
    return () => {
      cancelAnimationFrame(frame);
      removeEventListener('scroll', follow, { capture: true });
      removeEventListener('resize', follow);
    };
  });

  $effect(() => {
    if (busy) close();
  });

  const triggerProps = $derived({
    'aria-haspopup': 'dialog' as const,
    'aria-expanded': open,
    'aria-controls': open ? id : undefined,
    onclick: () => (open ? close() : void show()),
    [createAttachmentKey()]: (el: HTMLElement) => {
      button = el as HTMLButtonElement;
    },
  });

  function go() {
    close(true);
    onconfirm();
  }
  function onkeydown(e: KeyboardEvent) {
    if (open && e.key === 'Escape') {
      // Not the dialog's own Escape: this one only closes the bubble.
      e.preventDefault();
      e.stopPropagation();
      close(true);
    }
  }
  function onpointerdown(e: PointerEvent) {
    const t = e.target as Node;
    if (open && !bubble?.contains(t) && !button?.contains(t)) close();
  }
  function onfocusout(e: FocusEvent) {
    const next = e.relatedTarget as Node | null;
    if (open && next && !bubble?.contains(next) && !button?.contains(next)) close();
  }
</script>

<svelte:document {onpointerdown} />

<span class="cf" {onkeydown} {onfocusout} role="presentation">
  {#if trigger}
    {@render trigger(triggerProps)}
  {:else}
    <button class="ui-btn danger" class:small type="button" disabled={busy} {...triggerProps}>{label}</button>
  {/if}
  {#if open}
    <div class="bubble" class:above class:bare={!text.note} {id} role="alertdialog" aria-label="Confirm: {label}" tabindex="-1" popover="manual"
      bind:this={bubble} style:top="{top}px" style:left="{left}px" style:--tail="{tail}px" in:pop out:pop={{ duration: 100 }}>
      {#if text.note}<p class="note">{text.note}</p>{/if}
      <button class="ui-btn danger armed small yes" type="button" bind:this={yes} onclick={go}>{text.action}</button>
      <span class="tail" aria-hidden="true"></span>
    </div>
  {/if}
</span>

<style>
  .cf { display: inline-flex; }
  /* Sleek: one hairline box that just fits its one line (the note, if any, then the action), 3px
     around the button, which has no frame of its own inside it (only its red tint), and the tail. */
  .bubble { position: fixed; inset: auto; margin: 0; padding: 3px; z-index: var(--z-pop); display: flex; align-items: center; gap: 8px;
    max-width: calc(100vw - 16px); overflow: visible; border: 1px solid var(--border-strong); border-radius: var(--radius);
    background: var(--elevated); box-shadow: var(--shadow-pop); color: var(--text); transform-origin: var(--tail) 0; }
  .bubble.above { transform-origin: var(--tail) 100%; }
  .bubble:focus { outline: none; }
  /* With no note the button is the whole bubble: no outer box, just the opaque red-tinted action
     and its tail in the same colours. */
  .bubble.bare { padding: 0; border: 0; background: none; --tint: color-mix(in srgb, var(--red) 14%, var(--elevated)); }
  .bubble.bare .yes.yes { background: var(--tint); border-color: var(--red); }
  .bare .tail { background: var(--tint); border-color: var(--red); z-index: 1; }
  .note { margin: 0; padding-left: 6px; font-size: var(--t-fine); color: var(--muted); max-width: 220px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bubble .yes.yes { height: 28px; padding: 0 10px; border-color: transparent; white-space: nowrap; }
  .bubble .yes.yes::after { inset: -6px -3px; }
  .yes:focus-visible { outline-offset: 2px; }
  /* The tail: a small square turned 45 degrees, its two outer edges drawn, on the side facing the button. */
  .tail { position: absolute; left: var(--tail); top: -5px; width: 8px; height: 8px; translate: -50% 0; rotate: 45deg;
    background: var(--elevated); border-left: 1px solid var(--border-strong); border-top: 1px solid var(--border-strong); }
  .above .tail { top: auto; bottom: -5px; border: 0; border-right: 1px solid var(--border-strong); border-bottom: 1px solid var(--border-strong); }
  @media (prefers-reduced-transparency: reduce), (prefers-contrast: more) { .bubble { border-color: var(--muted); } .bubble .yes.yes { border-color: var(--red); } }
</style>
