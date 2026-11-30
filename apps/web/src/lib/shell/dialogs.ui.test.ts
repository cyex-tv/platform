// A pop-up closes on a click outside it only when the press started outside too (2026/11/30): a
// drag that starts inside (selecting emotes in the import grid, selecting text) and is let go
// past the edge keeps it open.
import { afterEach, beforeEach, expect, it } from 'vitest';
import { installDialogRules } from './dialogs';

let undo: () => void;
let d: HTMLDialogElement;
let inner: HTMLElement;

beforeEach(() => {
  undo = installDialogRules();
  d = document.createElement('dialog');
  inner = document.createElement('div');
  d.append(inner);
  document.body.append(d);
  d.setAttribute('open', '');
  // The test DOM has no dialog methods of its own.
  d.close = () => d.removeAttribute('open');
  // The panel sits at 100,100 to 300,300.
  d.getBoundingClientRect = () => ({ left: 100, top: 100, right: 300, bottom: 300, width: 200, height: 200, x: 100, y: 100, toJSON: () => ({}) });
});
afterEach(() => {
  undo();
  d.remove();
});

const press = (target: Element, x: number, y: number) =>
  target.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: x, clientY: y }));
// A press inside and a release outside: the click lands on the dialog (their common ancestor).
const click = (x: number, y: number) => d.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: x, clientY: y, detail: 1 }));

it('a press inside let go outside keeps it open', () => {
  press(inner, 150, 150);
  click(20, 20);
  expect(d.open).toBe(true);
});

it('a press and a release outside closes it', () => {
  press(d, 20, 20);
  click(20, 20);
  expect(d.open).toBe(false);
});

it('a press outside let go inside keeps it open', () => {
  press(d, 20, 20);
  click(150, 150);
  expect(d.open).toBe(true);
});
