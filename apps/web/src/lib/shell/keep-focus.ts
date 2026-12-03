// A button that goes disabled while it has focus (a form's submit while it sends) would drop the
// focus to the page, and a keyboard user loses their place. This keeps it: while such a button is
// disabled, focus rests on the form or dialog around it, and goes back to the button when it
// is enabled again, unless the user moved on meanwhile. Set up once by the root layout.

const holder = (b: HTMLElement) => b.closest<HTMLElement>('dialog, form, main') ?? null;

export function installKeepFocus(): () => void {
  if (typeof MutationObserver === 'undefined') return () => {};
  let last: HTMLButtonElement | null = null;
  let waiting: { button: HTMLButtonElement; rest: HTMLElement } | null = null;

  const onFocusIn = (e: FocusEvent) => {
    const t = e.target;
    if (waiting && t !== waiting.rest) waiting = null; // the user moved on
    last = t instanceof HTMLButtonElement && !t.disabled ? t : null;
  };

  const seen = new MutationObserver((list) => {
    for (const m of list) {
      const b = m.target;
      if (!(b instanceof HTMLButtonElement)) continue;
      if (b.disabled && b === last) {
        const active = document.activeElement;
        const rest = holder(b);
        if (rest && (!active || active === b || active === document.body)) {
          if (!rest.hasAttribute('tabindex')) rest.tabIndex = -1;
          rest.focus({ preventScroll: true });
          waiting = { button: b, rest };
        }
      } else if (!b.disabled && waiting?.button === b) {
        const active = document.activeElement;
        const w = waiting;
        waiting = null;
        if (active === w.rest || active === document.body || !active) b.focus({ preventScroll: true });
      }
    }
  });

  document.addEventListener('focusin', onFocusIn);
  seen.observe(document.body, { attributes: true, attributeFilter: ['disabled'], subtree: true });
  return () => {
    document.removeEventListener('focusin', onFocusIn);
    seen.disconnect();
  };
}
