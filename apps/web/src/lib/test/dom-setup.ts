// What jsdom lacks and the components use: matchMedia (reduced motion on, so no transitions run;
// phones off), ResizeObserver, the popover API and its :popover-open selector, and the modal dialog.
import { afterEach } from 'vitest';

window.matchMedia = ((query: string) => ({
  matches: query.includes('prefers-reduced-motion'),
  media: query,
  onchange: null,
  addEventListener() {},
  removeEventListener() {},
  addListener() {},
  removeListener() {},
  dispatchEvent: () => false,
})) as typeof window.matchMedia;

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

const OPEN = 'data-popover-open';
HTMLElement.prototype.showPopover = function () {
  this.setAttribute(OPEN, '');
};
HTMLElement.prototype.hidePopover = function () {
  this.removeAttribute(OPEN);
};
const matches = Element.prototype.matches;
Element.prototype.matches = function (selector: string) {
  return selector === ':popover-open' ? this.hasAttribute(OPEN) : matches.call(this, selector);
};
Element.prototype.scrollIntoView = () => {};
// The modal <dialog>: open while the attribute is there, and close fires its event.
HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
  this.setAttribute('open', '');
};
HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
  if (!this.hasAttribute('open')) return;
  this.removeAttribute('open');
  this.dispatchEvent(new Event('close'));
};
// Escape on an open modal dialog: its cancel event, then it closes unless that was prevented.
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.defaultPrevented) return;
  const top = [...document.querySelectorAll<HTMLDialogElement>('dialog[open]')].at(-1);
  if (!top) return;
  const cancel = new Event('cancel', { cancelable: true });
  top.dispatchEvent(cancel);
  if (!cancel.defaultPrevented) top.close();
});

afterEach(() => {
  document.body.innerHTML = '';
});
Element.prototype.getAnimations = () => [];
(globalThis as { CSS?: unknown }).CSS ??= { escape: (s: string) => s.replace(/(["\\])/g, '\\$1') };
