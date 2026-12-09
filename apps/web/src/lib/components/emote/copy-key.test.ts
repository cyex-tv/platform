import { describe, expect, it } from 'vitest';
import { copyKey } from './copy-key';

const ev = (o: Partial<Parameters<typeof copyKey>[0]> = {}) => ({ key: 'c', ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, repeat: false, defaultPrevented: false, ...o });

describe('copy key', () => {
  it('is a bare C outside fields and dialogs', () => {
    expect(copyKey(ev(), false, false)).toBe(true);
    expect(copyKey(ev({ key: 'C' }), false, false)).toBe(true);
    expect(copyKey(ev({ key: 'C', shiftKey: true }), false, false)).toBe(false);
  });
  it('leaves copy shortcuts, typing and dialogs alone', () => {
    expect(copyKey(ev({ ctrlKey: true }), false, false)).toBe(false);
    expect(copyKey(ev({ metaKey: true }), false, false)).toBe(false);
    expect(copyKey(ev(), true, false)).toBe(false);
    expect(copyKey(ev(), false, true)).toBe(false);
    expect(copyKey(ev({ key: 'x' }), false, false)).toBe(false);
    expect(copyKey(ev({ defaultPrevented: true }), false, false)).toBe(false);
  });
});
