// Which pointer the person is using right now: a finger or a mouse. Controls and menus size by it
// (44px for a finger, the compact sizes for a mouse), on `html[data-input]`. The device's own
// answer, `(hover: none) and (pointer: coarse)`, is only the starting guess: a laptop with a
// touchscreen, a tablet with a mouse or a remote session can report a finger while a mouse is in
// the hand, and a right-click menu then opened with finger-sized rows (owner, 2026/12/04).
export type Input = 'touch' | 'mouse';

/** The input a pointer event stands for; a pen points as precisely as a mouse. */
export const inputOf = (pointerType: string): Input => (pointerType === 'touch' ? 'touch' : 'mouse');

let watching = false;

/** Starts following the pointer (the root layout calls it once mounted; the browser only). */
export function watchInput() {
  if (watching || typeof window === 'undefined') return;
  watching = true;
  const root = document.documentElement;
  const set = (v: Input) => {
    if (root.dataset.input !== v) root.dataset.input = v;
  };
  set(matchMedia('(hover: none) and (pointer: coarse)').matches ? 'touch' : 'mouse');
  // Capture, so it is known before the menu that this press opens is drawn. A mouse that only
  // moves counts too, so the page is at its mouse sizes before the first click.
  const seen = (e: PointerEvent) => set(inputOf(e.pointerType));
  addEventListener('pointerdown', seen, { capture: true, passive: true });
  addEventListener('pointermove', (e: PointerEvent) => e.pointerType === 'mouse' && set('mouse'), { capture: true, passive: true });
}
