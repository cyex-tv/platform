// Press and hold, for the cosmetic tiles (ADR 0052): 450 ms with the pointer down, cancelled by
// moving more than 10 px, by a scroll, by letting go early or by the pointer being taken over (a
// touch that turns into a scroll). Once it fires, the click that follows the release is swallowed
// so the hold never also equips, however long the press is held before letting go, and the context
// menu (long touch, right click) is not shown on the tile, which is what the hold replaces there.
// Mouse, touch and pen all count.
import type { Attachment } from 'svelte/attachments';

export const HOLD_MS = 450;
export const HOLD_SLOP = 10;

/** Whether a pointer that went down at `from` and is now at `to` has moved far enough to cancel the hold. */
export function movedAway(from: { x: number; y: number }, to: { x: number; y: number }, slop = HOLD_SLOP): boolean {
  return Math.hypot(to.x - from.x, to.y - from.y) > slop;
}

/** `{@attach holdToPreview(fn)}` on the tile (not on a control inside it). */
export function holdToPreview(onhold: (ev: PointerEvent) => void, ms = HOLD_MS, slop = HOLD_SLOP): Attachment<HTMLElement> {
  return (node) => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let from: { x: number; y: number } | null = null;
    let fired = false;

    const stop = () => {
      clearTimeout(timer);
      timer = undefined;
      from = null;
    };
    const down = (ev: PointerEvent) => {
      if (ev.button !== 0 || !ev.isPrimary) return;
      // Controls inside the tile (the preview button) have their own click.
      if ((ev.target as Element | null)?.closest('button, a')) return;
      stop();
      fired = false;
      from = { x: ev.clientX, y: ev.clientY };
      timer = setTimeout(() => {
        timer = undefined;
        fired = true;
        onhold(ev);
      }, ms);
    };
    const move = (ev: PointerEvent) => {
      if (from && movedAway(from, { x: ev.clientX, y: ev.clientY }, slop)) stop();
    };
    // The click that ends a held press comes right after its release, before any timer: past that
    // (it was let go somewhere else, so no click came), the hold is forgotten. Never on a clock
    // while still held, so looking at the preview for a while never turns into a pick.
    const released = () => {
      if (fired) setTimeout(() => (fired = false), 0);
    };
    const click = (ev: MouseEvent) => {
      if (!fired) return;
      fired = false;
      ev.preventDefault();
      ev.stopPropagation();
    };
    const menu = (ev: Event) => ev.preventDefault();

    node.addEventListener('pointerdown', down);
    node.addEventListener('pointermove', move);
    node.addEventListener('pointerup', stop);
    node.addEventListener('pointercancel', stop);
    node.addEventListener('pointerleave', stop);
    node.addEventListener('click', click, true);
    node.addEventListener('contextmenu', menu);
    // A scroll anywhere (the page or a list) cancels it.
    addEventListener('scroll', stop, { passive: true, capture: true });
    // Let go anywhere: the preview may have opened over the tile.
    addEventListener('pointerup', released, true);
    addEventListener('pointercancel', released, true);
    return () => {
      stop();
      node.removeEventListener('pointerdown', down);
      node.removeEventListener('pointermove', move);
      node.removeEventListener('pointerup', stop);
      node.removeEventListener('pointercancel', stop);
      node.removeEventListener('pointerleave', stop);
      node.removeEventListener('click', click, true);
      node.removeEventListener('contextmenu', menu);
      removeEventListener('scroll', stop, { capture: true });
      removeEventListener('pointerup', released, true);
      removeEventListener('pointercancel', released, true);
    };
  };
}
