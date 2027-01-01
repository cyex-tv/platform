// Panels glide from where they stood to where they stand after a change: measured before and after,
// then moved with a transform only. A block carries its items, so those move by what is left. Nothing
// moves under reduced motion.
import { stillNow } from '$lib/media.svelte';
import type { Box } from './hit';

export type Boxes = Map<string, Box>;
const PARTS = '[data-bar], [data-block], [data-item]';
const idOf = (el: HTMLElement) => (el.dataset.item ? `i:${el.dataset.item}` : el.dataset.block ? `b:${el.dataset.block}` : `r:${el.dataset.bar}`);
export const boxes = (root: HTMLElement): Boxes => new Map([...root.querySelectorAll<HTMLElement>(PARTS)].map((el) => [idOf(el), el.getBoundingClientRect()]));

/** `from`: where the panel that was just let go hung, by its middle; it comes down above the others. */
export function glide(root: HTMLElement, was: Boxes, from?: Boxes) {
  if (stillNow() || typeof root.animate !== 'function') return;
  const shifts = new Map<Element, { x: number; y: number }>();
  const now = [...root.querySelectorAll<HTMLElement>(PARTS)].map((el) => ({ el, id: idOf(el), box: el.getBoundingClientRect() }));
  for (const { el, id, box } of now) {
    const old = was.get(id);
    if (!old) continue;
    const dropped = !!from?.has(id);
    const own = dropped
      ? { x: old.left + old.width / 2 - box.left - box.width / 2, y: old.top + old.height / 2 - box.top - box.height / 2 }
      : { x: old.left - box.left, y: old.top - box.top };
    const parent = el.dataset.item ? shifts.get(el.closest('[data-block]') ?? root) : undefined;
    const x = own.x - (parent?.x ?? 0);
    const y = own.y - (parent?.y ?? 0);
    shifts.set(el, own);
    if (Math.abs(x) < 1 && Math.abs(y) < 1) continue;
    const layer = dropped ? { zIndex: '5' } : {};
    el.animate([{ transform: `translate(${x}px, ${y}px)`, ...layer }, { transform: 'none', ...layer }], { duration: 260, easing: 'cubic-bezier(.22, 1, .36, 1)' });
  }
}
