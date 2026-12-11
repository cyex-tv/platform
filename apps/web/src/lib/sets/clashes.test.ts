import { describe, expect, it } from 'vitest';
import { alsoOn } from './clashes';

describe('alsoOn', () => {
  it('names where the name is used too', () => {
    expect(alsoOn([{ provider: 'SEVEN_TV', scope: 'CHANNEL' }])).toBe('also on 7TV channel set');
    expect(alsoOn([{ provider: 'BTTV', scope: 'GLOBAL' }])).toBe('also on BTTV global set');
    expect(alsoOn([{ provider: 'SEVEN_TV', scope: 'CHANNEL' }, { provider: 'FFZ', scope: 'GLOBAL' }])).toBe('also on 7TV channel set and FFZ global set');
    expect(alsoOn([{ provider: 'SEVEN_TV', scope: 'CHANNEL' }, { provider: 'BTTV', scope: 'CHANNEL' }, { provider: 'FFZ', scope: 'GLOBAL' }])).toBe('also on 7TV channel set, BTTV channel set and FFZ global set');
  });
});
