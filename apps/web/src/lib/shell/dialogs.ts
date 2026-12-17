// What every pop-up (a modal <dialog>) does, wherever it comes from (Dialog.svelte, BottomSheet,
// the editor, upload and paint dialogs), set up once by the root layout:
// - It keeps its size: the size it opened at is its least, so picking options inside never makes
//   it shrink and jump (content that has to grow still can). When the window itself gets
//   narrower (a phone turned, a window resized), that least is measured again, so it never
//   stays wider than the window.
// - A click outside it closes it, the way Esc does: through the dialog's own cancel, so a dialog
//   that refuses Esc (busy saving, codes not saved yet) refuses the click too. Only a click that
//   also started outside counts, so selecting text and letting go past the edge closes nothing.
// - The page behind doesn't scroll while one is open (app.css: html:has(dialog:modal)); Lenis on
//   the front page is told to leave the dialog's wheel alone (data-lenis-prevent).

function outside(d: HTMLDialogElement, x: number, y: number): boolean {
  const r = d.getBoundingClientRect();
  return x < r.left || x > r.right || y < r.top || y > r.bottom;
}

/** Asks the dialog to close as Esc would; its cancel handler may say no. */
export function requestClose(d: HTMLDialogElement) {
  const ask = (d as HTMLDialogElement & { requestClose?: () => void }).requestClose;
  if (typeof ask === 'function') {
    ask.call(d);
    return;
  }
  const e = new Event('cancel', { cancelable: true });
  if (d.dispatchEvent(e)) d.close();
}

const watched = new Map<HTMLDialogElement, { ro: ResizeObserver; keep: () => void }>();

function opened(d: HTMLDialogElement) {
  if (watched.has(d)) return;
  d.setAttribute('data-lenis-prevent', '');
  // After the first layout: its size then is its least from now on.
  const keep = () => {
    if (!d.open) return;
    const h = d.offsetHeight;
    const w = d.offsetWidth;
    if (h > (parseFloat(d.style.minHeight) || 0)) d.style.minHeight = `${h}px`;
    if (w > (parseFloat(d.style.minWidth) || 0)) d.style.minWidth = `${Math.min(w, window.innerWidth - 24)}px`;
  };
  if (typeof ResizeObserver === 'undefined') return;
  const ro = new ResizeObserver(keep);
  watched.set(d, { ro, keep });
  requestAnimationFrame(() => {
    keep();
    ro.observe(d);
  });
}

function closed(d: HTMLDialogElement) {
  watched.get(d)?.ro.disconnect();
  watched.delete(d);
  forget(d);
}

function forget(d: HTMLDialogElement) {
  d.style.removeProperty('min-height');
  d.style.removeProperty('min-width');
}

/** The window got narrower: every open pop-up measures its least size again at the new width. */
export function remeasureOpenDialogs() {
  for (const [d, { keep }] of watched) {
    // A pop-up taken off the page while open never fired its close: let it go here.
    if (!d.isConnected || !d.open) {
      closed(d);
      continue;
    }
    forget(d);
    requestAnimationFrame(keep);
  }
}

/** Sets the rules up for the whole page; returns the undo. */
export function installDialogRules(): () => void {
  const sync = (d: HTMLDialogElement) => (d.open ? opened(d) : closed(d));
  for (const d of document.querySelectorAll('dialog')) sync(d);
  const mo = new MutationObserver((records) => {
    for (const r of records) {
      if (r.target instanceof HTMLDialogElement) sync(r.target);
      for (const n of r.addedNodes) if (n instanceof HTMLElement) for (const d of n.querySelectorAll('dialog')) sync(d);
    }
  });
  mo.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['open'] });

  // The press that started the click: a click only closes when it began outside too. A pointer
  // event, so a press whose mouse events were cancelled (drag-select in a grid) still counts.
  let start: { d: HTMLDialogElement; out: boolean } | null = null;
  const down = (e: PointerEvent) => {
    const d = e.target instanceof HTMLDialogElement && e.target.open ? e.target : null;
    start = d ? { d, out: outside(d, e.clientX, e.clientY) } : null;
  };
  const click = (e: MouseEvent) => {
    const d = e.target;
    // Every dialog on the site opens with showModal(), so an open one is a pop-up.
    if (!(d instanceof HTMLDialogElement) || !d.open) return;
    const began = start;
    start = null;
    if (!began || began.d !== d || !began.out || !outside(d, e.clientX, e.clientY)) return;
    if (e.detail === 0) return; // a keyboard "click" (Enter/Space) has no place on the page
    requestClose(d);
  };
  // Only a narrower window: the height changes all the time on phones as the address bar comes
  // and goes, and a wider window never makes a pop-up overflow.
  let width = window.innerWidth;
  const resize = () => {
    const narrower = window.innerWidth < width;
    width = window.innerWidth;
    if (narrower) remeasureOpenDialogs();
  };
  document.addEventListener('pointerdown', down, true);
  document.addEventListener('click', click, true);
  window.addEventListener('resize', resize);
  return () => {
    mo.disconnect();
    window.removeEventListener('resize', resize);
    document.removeEventListener('pointerdown', down, true);
    document.removeEventListener('click', click, true);
  };
}
