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
  import { tick } from 'svelte';
  import { pop } from '$lib/motion';
  import { bubbleText } from './confirm';

  let {
    label,
    confirm,
    busy = false,
    small = false,
    onconfirm,
  }: { label: string; confirm: string; busy?: boolean; small?: boolean; onconfirm: () => void } = $props();

  const id = $props.id();
  const text = $derived(bubbleText(confirm, label));
  let open = $state(false);
  let button = $state<HTMLButtonElement>();
  let bubble = $state<HTMLDivElement>();
  let yes = $state<HTMLButtonElement>();
  let above = $state(false);
  let top = $state(0);
  let left = $state(0);
  let tail = $state(20);

  const EDGE = 8;
  const GAP = 10;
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
    tail = Math.round(Math.min(Math.max(t.left + t.width / 2 - x, 14), Math.max(14, w - 14)));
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
  <button class="ui-btn danger" class:small type="button" disabled={busy} aria-haspopup="dialog" aria-expanded={open}
    aria-controls={open ? id : undefined} bind:this={button} onclick={() => (open ? close() : void show())}>{label}</button>
  {#if open}
    <div class="bubble" class:above {id} role="alertdialog" aria-label="Confirm: {label}" tabindex="-1" popover="manual"
      bind:this={bubble} style:top="{top}px" style:left="{left}px" style:--tail="{tail}px" in:pop out:pop={{ duration: 100 }}>
      {#if text.note}<p class="note">{text.note}</p>{/if}
      <button class="ui-btn danger armed small yes" type="button" bind:this={yes} onclick={go}>{text.action}</button>
      <span class="tail" aria-hidden="true"></span>
    </div>
  {/if}
</span>

<style>
  .cf { display: inline-flex; }
  .bubble { position: fixed; inset: auto; margin: 0; padding: 8px; z-index: var(--z-pop); display: grid; gap: 8px; justify-items: stretch;
    max-width: calc(100vw - 16px); overflow: visible; border: 1px solid var(--border-strong); border-radius: var(--radius-card);
    background: var(--elevated); box-shadow: var(--shadow-pop); color: var(--text); transform-origin: var(--tail) 0; }
  .bubble.above { transform-origin: var(--tail) 100%; }
  .bubble:focus { outline: none; }
  .note { margin: 0; padding: 2px 4px 0; font-size: var(--t-fine); color: var(--muted); max-width: 240px; }
  /* The tail: a square turned 45 degrees, its two outer edges drawn, on the side facing the button. */
  .tail { position: absolute; left: var(--tail); top: -6px; width: 10px; height: 10px; translate: -50% 0; rotate: 45deg;
    background: var(--elevated); border-left: 1px solid var(--border-strong); border-top: 1px solid var(--border-strong); }
  .above .tail { top: auto; bottom: -6px; border: 0; border-right: 1px solid var(--border-strong); border-bottom: 1px solid var(--border-strong); }
  @media (prefers-reduced-transparency: reduce), (prefers-contrast: more) { .bubble { border-color: var(--muted); } }
</style>
