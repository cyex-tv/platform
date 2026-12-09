import { afterEach, describe, expect, it } from 'vitest';
import { popoverOpen } from './popover-open';

afterEach(() => document.body.replaceChildren());

function panel(cls: string, mode: string, open: boolean) {
  const el = document.createElement('div');
  el.className = cls;
  el.setAttribute('popover', mode);
  document.body.append(el);
  if (open) el.showPopover();
  return el;
}

describe('popoverOpen', () => {
  it('counts the app’s own manual popover panel when it is open', () => {
    panel('pop end', 'manual', false);
    expect(popoverOpen()).toBe(false);
    panel('pop start', 'manual', true);
    expect(popoverOpen()).toBe(true);
  });
  it('counts an open auto popover but not the toast stacks', () => {
    panel('stack notices', 'manual', true);
    expect(popoverOpen()).toBe(false);
    panel('menu', 'auto', true);
    expect(popoverOpen()).toBe(true);
  });
});
