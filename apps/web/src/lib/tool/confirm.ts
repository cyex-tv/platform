// What a Confirm bubble says, from the `confirm` text callers already pass.

/**
 * The bubble's action and optional note: "Click again to delete" is the action "Delete",
 * "Click again: 3 owners" the note "3 owners" under the button's own label, and a bare
 * "Click again" the button's label.
 */
export function bubbleText(confirm: string, label: string): { action: string; note: string } {
  const text = confirm.trim();
  const to = /^click again to\s+(.+)$/i.exec(text);
  if (to) return { action: to[1][0].toUpperCase() + to[1].slice(1), note: '' };
  const colon = /^click again:\s*(.+)$/i.exec(text);
  if (colon) return { action: label, note: colon[1][0].toUpperCase() + colon[1].slice(1) };
  return { action: !text || /^click again\.?$/i.test(text) ? label : text, note: '' };
}

export type BubbleSide = 'below' | 'above' | 'start' | 'end';
export type Box = { left: number; right: number; top: number; bottom: number };
export type Placed = { side: BubbleSide; left: number; top: number; tail: number };

/** The room the bubble may use: the visible part of the window and of the scroll boxes around its trigger. */
export type Area = Box;
const within = (vw: number, vh: number, area?: Area): Area => area ?? { left: 0, top: 0, right: vw, bottom: vh };

/** A box that clips what is inside it, on the axes it clips. */
export type Clip = { box: Box; x: boolean; y: boolean };

/**
 * The window narrowed to what the scroll boxes around the trigger show. A bubble that would not fit
 * inside a box on an axis (a short row, a narrow cell) uses the window on that axis instead.
 */
export function visibleArea(vw: number, vh: number, clips: Clip[], w: number, h: number, edge: number): Area {
  const a = { left: 0, top: 0, right: vw, bottom: vh };
  const inner = { ...a };
  for (const c of clips) {
    if (c.x) {
      inner.left = Math.max(inner.left, c.box.left);
      inner.right = Math.min(inner.right, c.box.right);
    }
    if (c.y) {
      inner.top = Math.max(inner.top, c.box.top);
      inner.bottom = Math.min(inner.bottom, c.box.bottom);
    }
  }
  if (inner.right - inner.left >= w + 2 * edge) {
    a.left = inner.left;
    a.right = inner.right;
  }
  if (inner.bottom - inner.top >= h + 2 * edge) {
    a.top = inner.top;
    a.bottom = inner.bottom;
  }
  return a;
}

const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), Math.max(lo, hi));

/** The bubble's box on one side of the trigger, kept `edge` inside the area (the window by default); `tail` is where it points back. */
export function boxOn(side: BubbleSide, t: Box, w: number, h: number, vw: number, vh: number, gap: number, edge: number, rtl = false, area?: Area): Placed {
  const a = within(vw, vh, area);
  if (side === 'start' || side === 'end') {
    const physicalLeft = (side === 'start') !== rtl;
    const top = clamp((t.top + t.bottom) / 2 - h / 2, a.top + edge, a.bottom - edge - h);
    const left = clamp(physicalLeft ? t.left - gap - w : t.right + gap, a.left + edge, a.right - edge - w);
    return { side, left: Math.round(left), top: Math.round(top), tail: Math.round(clamp((t.top + t.bottom) / 2 - top, 8, h - 8)) };
  }
  const cx = (t.left + t.right) / 2;
  const left = clamp(cx - w / 2, a.left + edge, a.right - edge - w);
  const top = clamp(side === 'above' ? t.top - gap - h : t.bottom + gap, a.top + edge, a.bottom - edge - h);
  return { side, left: Math.round(left), top: Math.round(top), tail: Math.round(clamp(cx - left, 10, w - 10)) };
}

const apart = (a: Box, b: Box) => a.right <= b.left || a.left >= b.right || a.bottom <= b.top || a.top >= b.bottom;

/**
 * Where the bubble goes: below the trigger when it fits there (always); otherwise to its start side (left
 * in LTR), then its end side, then above (which would sit on the neighbouring row). A side only
 * counts when the whole bubble fits there and, if `others` (the boxes of nearby controls) is
 * given, covers none of them. When nothing qualifies the other sides are tried without the
 * neighbour check, and last the side with the most room wins. Never covers the trigger.
 */
export function placeBubble(t: Box, w: number, h: number, vw: number, vh: number, gap: number, edge: number, rtl = false, others: Box[] = [], area?: Area): Placed {
  const a = within(vw, vh, area);
  const room = { below: a.bottom - t.bottom - gap - edge, above: t.top - a.top - gap - edge, start: (rtl ? a.right - t.right : t.left - a.left) - gap - edge, end: (rtl ? t.left - a.left : a.right - t.right) - gap - edge };
  const fits = (side: BubbleSide) => (side === 'start' || side === 'end' ? w <= room[side] && h <= a.bottom - a.top - 2 * edge : h <= room[side]);
  // Room below always wins (the long-standing behaviour); the neighbour check only steers the rest.
  if (fits('below')) return boxOn('below', t, w, h, vw, vh, gap, edge, rtl, area);
  const order: BubbleSide[] = ['start', 'end', 'above'];
  const fitting = order.filter(fits);
  const free = fitting.filter((side) => {
    const p = boxOn(side, t, w, h, vw, vh, gap, edge, rtl, area);
    const box = { left: p.left, top: p.top, right: p.left + w, bottom: p.top + h };
    return others.every((o) => apart(box, o));
  });
  const side = free[0] ?? fitting[0] ?? order.reduce((a, b) => (room[b] > room[a] ? b : a), 'below' as BubbleSide);
  return boxOn(side, t, w, h, vw, vh, gap, edge, rtl, area);
}

/** Just the side {@link placeBubble} picks. */
export function chooseSide(t: Box, w: number, h: number, vw: number, vh: number, gap: number, edge: number, rtl = false, others: Box[] = [], area?: Area): BubbleSide {
  return placeBubble(t, w, h, vw, vh, gap, edge, rtl, others, area).side;
}
