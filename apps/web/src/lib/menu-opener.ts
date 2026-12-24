// A menu closes on a press outside it. The button that opened it is left out: its own click closes the
// menu, and a press that closed it first would make that click open it again. The button says it is the
// one with aria-expanded="true".
export const onOpener = (target: EventTarget | null): boolean =>
  target instanceof Element && !!target.closest('[aria-haspopup="menu"][aria-expanded="true"]');
