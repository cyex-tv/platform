// Dragging, by hand: a panel is grabbed anywhere, follows the pointer as a small copy, and the place it
// would land is shown. The page itself doesn't change until it is let go, so places never move away from
// under the pointer. A mouse starts after 5px, so a click stays a click; a finger holds for a moment, so a
// swipe still scrolls. Near the window's edge the page scrolls along. Escape puts it back.
import { attempt, asBlock, type Thing } from './board';
import type { Editor } from './editor.svelte';
import { glide, type Boxes } from './glide';
import { hit, type Box, type Geo, type Hit } from './hit';
import { whereText } from './moves';

const START_PX = 5;
const HOLD_MS = 280;
const SLACK_PX = 10;
/** How near the window's edge the page starts to scroll; at the top, from under the header and the tools. */
const EDGE = 80;
const HEAD = 110;

const boxOf = (el: Element): Box => {
  const r = el.getBoundingClientRect();
  return { left: r.left, top: r.top, width: r.width, height: r.height };
};
const all = (root: ParentNode, sel: string) => [...root.querySelectorAll<HTMLElement>(sel)];

/** The places on the page right now. */
function measure(root: HTMLElement, stacked: boolean): Geo {
  const rows = all(root, '[data-row]').map((r) => {
    const area = r.querySelector('[data-area]')!;
    return {
      key: r.dataset.row!,
      box: boxOf(area),
      blocks: all(area, '[data-block]').map((b) => ({
        key: b.dataset.block!,
        box: boxOf(b),
        columns: Number(b.dataset.columns),
        cells: all(b, '[data-cell]').map((c) => ({ id: c.dataset.cell || null, box: boxOf(c) })),
      })),
    };
  });
  const rest = root.querySelector('[data-rest]')!;
  return {
    rows,
    stacked,
    top: root.querySelector('[data-rows]')!.getBoundingClientRect().top,
    rest: {
      box: boxOf(rest),
      shelves: all(rest, '[data-shelf]').map((s) => ({ kind: s.dataset.shelf || null, box: boxOf(s), items: all(s, '[data-item]').map((i) => ({ id: i.dataset.item!, box: boxOf(i) })) })),
    },
  };
}

/** The innermost thing under a press; null on a control, which keeps its own press. */
function thingAt(t: Element): { what: Thing; el: HTMLElement } | null {
  if (t.closest('[data-nograb], [popover], dialog, input, [role="separator"]')) return null;
  const el = t.closest<HTMLElement>('[data-item], [data-group], [data-row]');
  if (!el) return null;
  const { item, block, row } = el.dataset;
  return item ? { what: { item }, el } : block ? { what: { block }, el } : row ? { what: { row }, el } : null;
}

export class Drag {
  /** The copy under the pointer, and its size. */
  card = $state.raw<{ what: Thing; width: number; height: number } | null>(null);
  x = $state(0);
  y = $state(0);
  mark = $state.raw<{ box: Box; label: string; no: boolean } | null>(null);
  #ed: Editor;
  #hit: Hit | null = null;
  #grab = { x: 0, y: 0 };
  #at = { x: 0, y: 0 };
  #frame = 0;
  #end: (() => void) | null = null;

  constructor(ed: Editor) {
    this.#ed = ed;
  }

  press = (e: PointerEvent) => {
    if (e.button !== 0 || !e.isPrimary || this.#ed.busy || this.#end) return;
    const found = thingAt(e.target as Element);
    if (!found) return;
    const touch = e.pointerType !== 'mouse';
    const start = { x: e.clientX, y: e.clientY };
    this.#at = start;
    let hold: ReturnType<typeof setTimeout> | undefined;
    const begin = () => this.#begin(found.what, found.el, start);
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      this.#at = { x: ev.clientX, y: ev.clientY };
      if (this.card) return;
      const far = Math.hypot(ev.clientX - start.x, ev.clientY - start.y);
      if (touch ? far > SLACK_PX : ev.buttons === 0) stop();
      else if (!touch && far >= START_PX) begin();
    };
    const up = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      this.#at = { x: ev.clientX, y: ev.clientY };
      if (!this.card) return stop();
      this.#look();
      // The press that ended a drag isn't also a click on what lies there.
      const eat = (c: Event) => {
        c.stopPropagation();
        c.preventDefault();
      };
      addEventListener('click', eat, { capture: true, once: true });
      setTimeout(() => removeEventListener('click', eat, { capture: true }));
      const { what } = this.card;
      const landed = this.#hit;
      const from = this.#hanging(what);
      stop();
      this.#drop(what, landed, from);
    };
    const cancel = () => {
      const what = this.card?.what;
      const from = what && this.#hanging(what);
      stop();
      if (!from) return;
      if (this.#ed.root) glide(this.#ed.root, from, from);
      this.#ed.said = 'Put back.';
    };
    const key = (ev: KeyboardEvent) => {
      if (!this.card) return;
      // While something is in the hand the keys are the drag's: nothing else changes under it.
      ev.stopPropagation();
      if (ev.key !== 'Escape') return;
      ev.preventDefault();
      cancel();
    };
    const still = (ev: Event) => {
      if (this.card && ev.cancelable) ev.preventDefault();
    };
    const stop = () => {
      clearTimeout(hold);
      cancelAnimationFrame(this.#frame);
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      removeEventListener('pointercancel', cancel);
      removeEventListener('blur', cancel);
      removeEventListener('keydown', key, { capture: true });
      removeEventListener('touchmove', still);
      removeEventListener('contextmenu', still);
      this.#end = this.#hit = this.card = this.mark = null;
      this.#ed.lifted = null;
    };
    this.#end = stop;
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
    addEventListener('pointercancel', cancel);
    addEventListener('blur', cancel);
    addEventListener('keydown', key, { capture: true });
    addEventListener('touchmove', still, { passive: false }); // a held panel moves instead of the page
    addEventListener('contextmenu', still);
    if (touch) hold = setTimeout(begin, HOLD_MS);
  };
  stop = () => this.#end?.();

  #begin(what: Thing, el: HTMLElement, start: { x: number; y: number }) {
    const box = boxOf(el);
    const many = !('item' in what);
    const width = Math.min(box.width, many ? 280 : 230);
    const height = Math.min(box.height, many ? 180 : 160);
    // Held at the same spot of the panel, in the copy's smaller size.
    this.#grab = { x: ((start.x - box.left) / box.width) * width, y: ((start.y - box.top) / box.height) * height };
    getSelection()?.removeAllRanges();
    this.#ed.lifted = what;
    this.card = { what, width, height };
    const frame = () => {
      const over = this.#at.y < HEAD + EDGE ? this.#at.y - HEAD - EDGE : this.#at.y > innerHeight - EDGE ? this.#at.y - innerHeight + EDGE : 0;
      if (over) scrollBy({ top: Math.max(-1, Math.min(1, over / EDGE)) * 18, behavior: 'instant' });
      this.#look();
      this.#frame = requestAnimationFrame(frame);
    };
    frame();
  }
  /** Moves the copy, and works out and shows where it would land. */
  #look() {
    const ed = this.#ed;
    if (!this.card || !ed.root) return;
    const { what } = this.card;
    this.x = this.#at.x - this.#grab.x;
    this.y = this.#at.y - this.#grab.y;
    const id = 'item' in what ? what.item : '';
    const h = hit(this.#at.x, this.#at.y, measure(ed.root, ed.stacked), what, { kind: ed.kindOf(id), inRest: ed.now.restIds.includes(id) });
    const tried = h && attempt(ed.now, what, h.to, ed.kindOf);
    this.#hit = tried && tried.board !== ed.now ? h : null;
    this.mark = h && tried && (this.#hit || tried.why) ? { box: h.box, label: tried.why ?? h.label, no: !!tried.why } : null;
  }
  /** Where the copy hangs, as the place its panel comes from. */
  #hanging(what: Thing): Boxes {
    const box = { left: this.x, top: this.y, width: this.card!.width, height: this.card!.height };
    return new Map([what, asBlock(this.#ed.now, what)].map((t) => ['item' in t ? `i:${t.item}` : 'block' in t ? `b:${t.block}` : `r:${t.row}`, box]));
  }
  #drop(what: Thing, h: Hit | null, from: Boxes) {
    const ed = this.#ed;
    const name = ed.nameOf(what);
    const next = h ? attempt(ed.now, what, h.to, ed.kindOf).board : ed.now;
    if (next !== ed.now) void ed.apply(next, { say: whereText(next, what, name, ed.kindOf), focus: what, glide: true, from });
    else if (ed.root) glide(ed.root, from, from);
  }
}
