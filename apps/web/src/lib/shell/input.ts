// Which pointer the person is using right now: a finger or a mouse. Controls and menus size by it
// (44px for a finger, the compact sizes for a mouse), on `html[data-input]`. The device's own
// answer, `(hover: none) and (pointer: coarse)`, is only the starting guess: a laptop with a
// touchscreen, a tablet with a mouse or a remote session can report a finger while a mouse is in
// the hand, and a right-click menu then opened with finger-sized rows (owner, 2026/12/04).
// The pointer last seen is kept on this device (`cyexInput`) and beats that guess on the next page
// load, in app.html before the first paint: on such a device every button drew at 44px, then
// dropped to 36px once the mouse moved (owner, 2026/12/22).
export type Input = 'touch' | 'mouse';

/** The localStorage key for the pointer last used on this device (read by app.html too). */
export const INPUT_KEY = 'cyexInput';

/** The input a pointer event stands for; a pen points as precisely as a mouse. */
export const inputOf = (pointerType: string): Input => (pointerType === 'touch' ? 'touch' : 'mouse');

/** The first guess before any pointer is seen: the one last used here, else the device's answer. */
export const firstInput = (stored: string | null, coarse: boolean): Input =>
  stored === 'touch' || stored === 'mouse' ? stored : coarse ? 'touch' : 'mouse';

let watching = false;

/** Starts following the pointer (the root layout calls it once mounted; the browser only). */
export function watchInput() {
  if (watching || typeof window === 'undefined') return;
  watching = true;
  const root = document.documentElement;
  const set = (v: Input) => {
    if (root.dataset.input === v) return;
    root.dataset.input = v;
    try {
      localStorage.setItem(INPUT_KEY, v);
    } catch {
      /* storage off: the next load starts from the device's answer */
    }
  };
  let stored: string | null = null;
  try {
    stored = localStorage.getItem(INPUT_KEY);
  } catch {
    /* storage off */
  }
  // The same first guess as app.html, so mounting never changes the sizes the page painted with.
  const first = firstInput(stored, matchMedia('(hover: none) and (pointer: coarse)').matches);
  if (root.dataset.input !== first) root.dataset.input = first;
  // Capture, so it is known before the menu that this press opens is drawn. A mouse that only
  // moves counts too, so the page is at its mouse sizes before the first click.
  const seen = (e: PointerEvent) => set(inputOf(e.pointerType));
  addEventListener('pointerdown', seen, { capture: true, passive: true });
  addEventListener('pointermove', (e: PointerEvent) => e.pointerType === 'mouse' && set('mouse'), { capture: true, passive: true });
}
