import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { installKeepFocus } from './keep-focus';

let stop = () => {};
beforeEach(() => {
  document.body.innerHTML = '<form id="f"><input id="i" /><button id="b" type="submit">Save</button></form>';
  stop = installKeepFocus();
});
afterEach(() => stop());

const tick = () => new Promise((r) => setTimeout(r, 0));

describe('keep focus', () => {
  it('holds focus on the form while its focused button is disabled, then gives it back', async () => {
    const b = document.getElementById('b') as HTMLButtonElement;
    b.focus();
    b.disabled = true;
    await tick();
    expect(document.activeElement).toBe(document.getElementById('f'));
    b.disabled = false;
    await tick();
    expect(document.activeElement).toBe(b);
  });

  it('does not take focus back from where the user went', async () => {
    const b = document.getElementById('b') as HTMLButtonElement;
    const i = document.getElementById('i') as HTMLInputElement;
    b.focus();
    b.disabled = true;
    await tick();
    i.focus();
    b.disabled = false;
    await tick();
    expect(document.activeElement).toBe(i);
  });

  it('leaves a button that was not focused alone', async () => {
    const b = document.getElementById('b') as HTMLButtonElement;
    const i = document.getElementById('i') as HTMLInputElement;
    i.focus();
    b.disabled = true;
    await tick();
    expect(document.activeElement).toBe(i);
  });
});
