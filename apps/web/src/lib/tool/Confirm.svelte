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
  // the props to spread on it. A caller that decides itself when to ask (a tile whose click is
  // not always a question) spreads only the attachment from those props and calls `ask()`.
  // `tone="plain"` is for a question that isn't a deletion (the action is a plain primary
  // button, not red); `wide` lets the note wrap over two lines instead of cutting a long name;
  // `compact` keeps the action small whatever the trigger's height (a tile).
  import { tick, type Snippet } from 'svelte';
  import { createAttachmentKey } from 'svelte/attachments';
  import { pop } from '$lib/motion';
  import { boxOn, bubbleText, placeBubble, visibleArea, type Box, type BubbleSide, type Clip } from './confirm';

  let {
    label,
    name = '',
    confirm,
    busy = false,
    small = false,
    tone = 'danger',
    wide = false,
    compact = false,
    onconfirm,
    trigger,
  }: {
    label: string;
    /** What the button acts on: the accessible name becomes "label name" when a page repeats the button. */
    name?: string;
    confirm: string;
    busy?: boolean;
    small?: boolean;
    tone?: 'danger' | 'plain';
    wide?: boolean;
    compact?: boolean;
    onconfirm: () => void;
    trigger?: Snippet<[Record<string | symbol, unknown>]>;
  } = $props();

  const id = $props.id();
  const text = $derived(bubbleText(confirm, label));
  let open = $state(false);
  let button = $state<HTMLElement>();
  let bubble = $state<HTMLDivElement>();
  let yes = $state<HTMLButtonElement>();
  let side = $state<BubbleSide>('below');
  let top = $state(0);
  let left = $state(0);
  let tail = $state(20);
  // Which physical edge the tail sits on when the bubble is beside the trigger ('' otherwise).
  let wing = $state<'' | 'left' | 'right'>('');

  /** Opens the bubble from code (see the top of the file). */
  export function ask() {
    if (!open && !busy) void show();
  }

  const EDGE = 8;
  const GAP = 8;
  const topLayer = typeof HTMLElement !== 'undefined' && 'showPopover' in HTMLElement.prototype;

  function close(refocus = false) {
    if (!open) return;
    open = false;
    if (refocus) button?.focus({ preventScroll: true });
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
    // The action is as tall as the trigger when that is a standard control height, else the small one.
    if (flip) bubble.style.setProperty('--yes-h', `${compact ? (document.documentElement.dataset.input === 'touch' ? 40 : 28) : t.height >= 32 && t.height <= 44 ? Math.round(t.height) : 32}px`);
    const w = bubble.offsetWidth;
    const h = bubble.offsetHeight;
    const rtl = getComputedStyle(bubble).direction === 'rtl';
    const vw = document.documentElement.clientWidth;
    const vh = document.documentElement.clientHeight;
    const area = visibleArea(vw, vh, clips(), w, h, EDGE);
    if (!flip) {
      // Scrolling or resizing keeps the side chosen on open; only the coordinates follow.
      ({ left, top, tail } = boxOn(side, t, w, h, vw, vh, GAP, EDGE, rtl, area));
      return;
    }
    const p = placeBubble(t, w, h, vw, vh, GAP, EDGE, rtl, neighbours(t), area);
    side = p.side;
    ({ left, top, tail } = p);
    wing = side === 'start' || side === 'end' ? ((side === 'start') !== rtl ? 'left' : 'right') : '';
  }

  /** The scroll boxes (and clipping boxes) around the trigger: the bubble stays inside what they show. */
  function clips(): Clip[] {
    const out: Clip[] = [];
    for (let el = button?.parentElement; el && el !== document.documentElement; el = el.parentElement) {
      const s = getComputedStyle(el);
      const x = s.overflowX !== 'visible';
      const y = s.overflowY !== 'visible';
      if (!x && !y) continue;
      const r = el.getBoundingClientRect();
      out.push({ box: { left: r.left + el.clientLeft, top: r.top + el.clientTop, right: r.left + el.clientLeft + el.clientWidth, bottom: r.top + el.clientTop + el.clientHeight }, x, y });
    }
    return out;
  }

  /** Boxes of the other visible controls near the trigger, which the bubble should not sit on. */
  function neighbours(t: DOMRect): Box[] {
    const near = 260;
    const out: Box[] = [];
    for (const el of document.querySelectorAll<HTMLElement>('button, a[href], input, select, textarea, [role="button"], [role="menuitem"]')) {
      if (el === button || button?.contains(el) || el.contains(button ?? null) || bubble?.contains(el)) continue;
      const r = el.getBoundingClientRect();
      if (!r.width || !r.height || r.right < t.left - near || r.left > t.right + near || r.bottom < t.top - near || r.top > t.bottom + near) continue;
      out.push(r);
    }
    return out;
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
    <button class="ui-btn danger" class:small type="button" disabled={busy} aria-label={name ? `${label} ${name}` : undefined} {...triggerProps}>{label}</button>
  {/if}
  {#if open}
    <div class="bubble" class:wide class:above={side === 'above'} class:wing-left={wing === 'left'} class:wing-right={wing === 'right'} class:bare={!text.note} class:plain={tone === 'plain'} {id} role="alertdialog" aria-label="Confirm: {label}" tabindex="-1" popover="manual"
      bind:this={bubble} style:top="{top}px" style:left="{left}px" style:--tail="{tail}px" in:pop out:pop={{ duration: 100 }}>
      {#if text.note}<p class="note">{text.note}</p>{/if}
      <button class="ui-btn small yes" class:danger={tone === 'danger'} class:armed={tone === 'danger'} class:primary={tone === 'plain'} type="button" bind:this={yes} onclick={go}>{text.action}</button>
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
  .bubble.wing-left { transform-origin: 100% var(--tail); }
  .bubble.wing-right { transform-origin: 0 var(--tail); }
  .bubble:focus { outline: none; }
  /* With no note the button is the whole bubble: no outer box, just the opaque red-tinted action
     and its tail in the same colours. */
  .bubble.bare { padding: 0; border: 0; background: none; --tint: color-mix(in srgb, var(--red) 14%, var(--elevated)); }
  .bubble.bare .yes.yes { background: var(--tint); border-color: var(--red); }
  .bare .tail { background: var(--tint); border-color: var(--red); z-index: 1; }
  /* A plain question keeps the primary button's own colours, not the deletion tint. */
  .bubble.bare.plain { --tint: var(--primary); }
  .bubble.bare.plain .yes.yes, .bare.plain .tail { border-color: var(--primary); }
  .note { margin: 0; padding-left: 6px; font-size: var(--t-fine); color: var(--muted); max-width: 220px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bubble.wide .note { max-width: 240px; white-space: normal; overflow: visible; overflow-wrap: anywhere; padding: 3px 0 3px 6px; line-height: 1.35; }
  .bubble .yes.yes { height: var(--yes-h, 32px); padding: 0 10px; border-color: transparent; white-space: nowrap; }
  .bubble .yes.yes::after { inset: -6px -3px; }
  /* The site's one focus ring: 2px in the text colour, offset 2px. */
  .bubble .yes:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  /* The tail: a small square turned 45 degrees, its two outer edges drawn, on the side facing the button. */
  .tail { position: absolute; left: var(--tail); top: -5px; width: 8px; height: 8px; translate: -50% 0; rotate: 45deg;
    background: var(--elevated); border-left: 1px solid var(--border-strong); border-top: 1px solid var(--border-strong); }
  .above .tail { top: auto; bottom: -5px; border: 0; border-right: 1px solid var(--border-strong); border-bottom: 1px solid var(--border-strong); }
  /* Beside the trigger: the tail sits on the edge facing it, at the trigger's height. */
  .wing-left .tail, .wing-right .tail { top: var(--tail); translate: 0 -50%; border: 0; }
  .wing-left .tail { left: auto; right: -5px; border-top: 1px solid var(--border-strong); border-right: 1px solid var(--border-strong); }
  .wing-right .tail { left: -5px; border-left: 1px solid var(--border-strong); border-bottom: 1px solid var(--border-strong); }
  .bare.wing-left .tail, .bare.wing-right .tail { border-color: var(--red); }
  @media (prefers-reduced-transparency: reduce), (prefers-contrast: more) { .bubble { border-color: var(--muted); } .bubble .yes.yes { border-color: var(--red); } }
</style>
